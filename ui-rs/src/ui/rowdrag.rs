//! Dragging in the playlist view (Phase 3's drag and drop, D-036): a press on an item and a move
//! past a few pixels drags the selection; a marker shows where it would land and the release asks
//! foobar2000 to move it there, as one undo step. Near the view's top or bottom edge the view
//! scrolls, on the window's one-shot frame timer and only while a drag is held there. Files
//! dragged from Explorer show the same marker while they are over the view (D-051) and go into
//! the playlist where they are dropped: both ask `files_insert_at`, so they cannot disagree.
//! A drag that leaves mdplay's own surface goes on as OLE's, out to Explorer and other programs
//! (D-200): the window runs it, and tells the drag here how it ended.

use super::*;
use std::time::Instant;

/// How far the pointer moves, in logical px, before a press on a row becomes a drag (the system's
/// own drag rectangle is 4 px a side at 96 dpi).
pub(super) const START: f32 = 4.0;

/// The time between two scroll steps while a drag is held at an edge, in ms.
pub(super) const STEP_MS: u64 = 16;

/// A press on an item, and the drag it may become.
pub(super) struct RowDrag {
    /// The item pressed.
    item: usize,
    /// Where the press was, in logical px.
    from: (f32, f32),
    /// The pointer has moved past [`START`]: the selection is being dragged.
    started: bool,
    /// The item was selected already: the click's single selection waits for the release, so a
    /// drag can take the whole selection.
    defer: bool,
    /// The pointer at the last move, in logical px.
    x: f32,
    y: f32,
    /// When the view last scrolled at an edge; none while the pointer is away from them.
    pub(super) stepped: Option<Instant>,
    /// The drag is OLE's for now, out of mdplay's window (D-200): no marker, no edge steps.
    out: bool,
    payload: Option<host::DragPayload>,
}

/// How a row drag that went out of the window as OLE's came to an end (D-200), told by the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragOutEnd {
    /// The pointer came back over mdplay's own surface at a physical client point: the drag goes
    /// on inside the window, or, `released`, is dropped there (a move in the view, a copy onto a
    /// tab), as D-036 and D-037 drop it.
    Back { x: i32, y: i32, released: bool },
    /// Dropped on another program or window; `moved` when its target moved the items, which then
    /// leave this playlist (the window has asked the shim already).
    Dropped { moved: bool },
    /// Escape, the right button, or a release where nothing would take the items.
    Cancelled,
    /// OLE's drag could not start or finish. The press is over.
    Failed,
}

impl App {
    /// A press on item `item` at a logical point: it is selected now, unless it already is; then
    /// the release selects it alone, if no drag came between. A playing row asked for earlier is
    /// no longer wanted: the user has taken hold of the view (D-050).
    pub(super) fn row_press(&mut self, item: usize, x: f32, y: f32) {
        self.cancel_show_playing();
        let defer = self.playlist.is_selected(item);
        if !defer {
            self.select_row(item);
        }
        self.row_drag = Some(RowDrag {
            item,
            from: (x, y),
            started: false,
            defer,
            x,
            y,
            stepped: None,
            out: false,
            payload: None,
        });
    }

    pub(crate) fn take_payload(&mut self) -> Option<host::DragPayload> {
        self.row_drag.as_mut()?.payload.take()
    }

    pub(crate) fn keep_payload(&mut self, payload: host::DragPayload) {
        if let Some(d) = self.row_drag.as_mut().filter(|d| d.out) {
            d.payload = Some(payload);
        }
    }

    /// Whether a row drag is moving (past [`START`]).
    pub fn row_dragging(&self) -> bool {
        self.row_drag.as_ref().is_some_and(|d| d.started)
    }

    /// The pointer moved with a row pressed. False when no row is pressed.
    pub(super) fn row_drag_move(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = self.row_drag.as_mut() else {
            return false;
        };
        if !d.started {
            let (dx, dy) = (x - d.from.0, y - d.from.1);
            if dx.abs() < START && dy.abs() < START {
                return true;
            }
            d.started = true;
        }
        (d.x, d.y) = (x, y);
        self.row_drag_mark();
        true
    }

    /// Where a drop at a logical point lands: only with the pointer inside the view. Elsewhere,
    /// as in Default UI's list, there is no marker and a release drops nothing.
    fn row_drop_at(&self, rect: Rect, x: f32, y: f32) -> Option<playlist::Insert> {
        if rect.contains(x, y) {
            self.playlist.insert_at(rect, y)
        } else {
            None
        }
    }

    /// Whether the pointer may scroll the view at its edges: over its columns, inside the window
    /// (above or below the view too, faster the further out).
    fn row_scroll_zone(&self, rect: Rect, x: f32, y: f32) -> bool {
        x >= rect.x && x < rect.right() && y >= 0.0 && y < self.h
    }

    /// Puts the drop marker where a moving drag now is, and starts or stops the edge steps: a
    /// step newly due asks for a paint, which arms the frame timer.
    pub(super) fn row_drag_mark(&mut self) {
        if !self.row_dragging() || self.row_drag_out() {
            return;
        }
        let rect = self.playlist_rect();
        let Some(d) = self.row_drag.as_ref() else {
            return;
        };
        let (x, y) = (d.x, d.y);
        // Over another playlist's tab or manager row the rows would be copied there instead.
        let to_pls = self.pls_drop_at(x, y);
        let at = rect
            .filter(|_| to_pls.is_none())
            .and_then(|r| self.row_drop_at(r, x, y));
        if to_pls != self.row_drop_pls {
            self.row_drop_pls = to_pls;
            self.dirty = true;
        }
        // Aiming at a tab or a manager row (the strip sits on the rows' top edge) scrolls nothing.
        let at_edge = !self.popup_open()
            && to_pls.is_none()
            && self.pls_hit(x, y).is_none()
            && rect.is_some_and(|r| {
                self.row_scroll_zone(r, x, y) && self.playlist.edge_speed(r, y) != 0.0
            });
        let now = anim::Clock::now(&self.moving.clock);
        let Some(d) = self.row_drag.as_mut() else {
            return;
        };
        if !at_edge {
            d.stepped = None;
        } else if d.stepped.is_none() {
            d.stepped = Some(now);
            self.dirty = true;
        }
        if self.playlist.set_insert(at) {
            self.dirty = true;
        }
    }

    /// The release of a row press: a drag asks for the move, a click on a selected item selects
    /// it alone. False when no row was pressed.
    pub(super) fn row_release(&mut self) -> bool {
        let Some(d) = self.row_drag.take() else {
            return false;
        };
        if d.out {
            // OLE's drag ends by its own answer, never by a release seen here.
            self.row_drop_pls = None;
            self.dirty = true;
            return true;
        }
        if d.started {
            let rect = self.playlist_rect();
            let to = rect.and_then(|r| self.row_drop_at(r, d.x, d.y));
            self.playlist.set_insert(None);
            if let Some(target) = self.row_drop_pls.take() {
                self.pending.push(Action::PlsSend(target));
            } else if let Some(ins) = to {
                self.pending.push(Action::PlMove(ins.to));
            }
        } else if d.defer {
            self.select_row(d.item);
        }
        self.dirty = true;
        true
    }

    /// A row press or drag ends with nothing done (Escape, a lost capture). True when one did.
    pub(super) fn row_drag_cancel(&mut self) -> bool {
        self.row_drop_pls = None;
        if self.row_drag.take().is_none() {
            return false;
        }
        self.playlist.set_insert(None);
        self.dirty = true;
        true
    }

    /// When the next edge step is due: while a drag is held at an edge.
    pub(super) fn row_drag_next(&self) -> Option<Instant> {
        let d = self.row_drag.as_ref().filter(|d| d.started && !d.out)?;
        d.stepped
            .map(|t| t + std::time::Duration::from_millis(STEP_MS))
    }

    /// A frame came: a drag held at an edge scrolls the view by the time since the last step.
    pub(super) fn row_drag_frame(&mut self) {
        let rect = self.playlist_rect();
        let popup = self.popup_open();
        let Some(d) = self.row_drag.as_mut().filter(|d| d.started && !d.out) else {
            return;
        };
        // No view (the layout changed under the drag) or a popup over it: no more steps, so the
        // frame timer is not asked for again.
        let Some(rect) = rect.filter(|_| !popup) else {
            d.stepped = None;
            return;
        };
        let Some(last) = d.stepped else {
            return;
        };
        let now = anim::Clock::now(&self.moving.clock);
        // A frame late by a lot (the window was busy) scrolls as if it had been on time.
        let dt = now.saturating_duration_since(last).as_secs_f32().min(0.1);
        d.stepped = Some(now);
        let speed = self.playlist.edge_speed(rect, d.y);
        // The reload puts the marker on the rows that came in.
        if speed != 0.0 && self.playlist.scroll_by(speed * dt, rect) {
            self.reload_playlist();
            self.dirty = true;
        }
        self.row_drag_mark();
    }

    /// Whether the row drag is OLE's now, out of the window (D-200).
    pub fn row_drag_out(&self) -> bool {
        self.row_drag.as_ref().is_some_and(|d| d.out)
    }

    /// The pointer of a moving row drag has left mdplay's own surface (the window, or onto a
    /// hosted element's window inside it): true when the drag is to go on as OLE's, out to other
    /// programs (D-200). Its marker, a lit tab and the edge steps go; it waits for
    /// [`row_drag_out_end`](Self::row_drag_out_end). False without a moving local drag or while a
    /// popup, the Look dialog, the palette or Layout Editing Mode has the pointer.
    pub fn row_drag_leaving(&mut self) -> bool {
        if self.files_blocked() || self.popup_open() {
            return false;
        }
        let Some(d) = self.row_drag.as_mut().filter(|d| d.started && !d.out) else {
            return false;
        };
        d.out = true;
        d.stepped = None;
        self.row_drop_pls = None;
        self.playlist.set_insert(None);
        self.dirty = true;
        true
    }

    /// The OLE drag a row drag became has ended (D-200): see [`DragOutEnd`]. A drag that ended
    /// meanwhile (a change under it, D-036) stays ended; the window's own removal after a move
    /// does not depend on it.
    pub fn row_drag_out_end(&mut self, end: DragOutEnd) {
        let DragOutEnd::Back { x, y, released } = end else {
            self.cancel_drag();
            return;
        };
        let Some(d) = self.row_drag.as_mut().filter(|d| d.out) else {
            return;
        };
        d.out = false;
        self.dirty = true;
        let point = (x as f32 / self.scale, y as f32 / self.scale);
        (d.x, d.y) = point;
        self.last_pointer = point;
        self.row_drag_mark();
        if released {
            self.mouse_up(x, y);
        }
    }

    /// A drag out was moved by its target, and the window asked the shim to take the items out
    /// (D-200): a refusal (the playlist locked meanwhile) or a failure says so as a removal's does.
    pub fn row_drag_moved_out(&mut self, answer: host::Edited) {
        self.edit_done(pledit::EditKind::Remove, answer);
    }

    /// Where files dropped at a physical point would go in the view, and the row edge the marker
    /// is drawn on (D-051): only with the point inside the playlist, as `row_drop_at` is.
    /// Elsewhere a drop adds them at the end.
    fn files_insert_at(&self, px: i32, py: i32) -> Option<playlist::Insert> {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        self.playlist_rect()
            .filter(|r| r.contains(x, y))
            .and_then(|r| self.playlist.insert_at(r, y))
    }

    /// Whether a file drop would be refused here: the Look dialog and the command palette have
    /// every input while open, and Layout Editing Mode edits the panes, not the playlist. The
    /// drop target asks it too, so OLE is told nothing may be copied (D-051).
    pub(crate) fn files_blocked(&self) -> bool {
        self.modal_form_open() || self.palette.is_some() || self.editing
    }

    /// Files dragged from Explorer are over the window at a physical point (D-051): the marker
    /// shows where the drop would insert them, as a row drag's does. False when nothing would be
    /// added, and so no marker is shown.
    pub fn files_drag_over(&mut self, px: i32, py: i32) -> bool {
        self.files_drag_point = Some((px, py));
        self.files_drag_mark()
    }

    pub(super) fn files_drag_mark(&mut self) -> bool {
        let at = self
            .files_drag_point
            .filter(|_| !self.files_blocked())
            .and_then(|(px, py)| self.files_insert_at(px, py));
        if self.playlist.set_insert(at) {
            self.dirty = true;
        }
        at.is_some()
    }

    /// Where the marker is drawn, if anywhere: a row drag's or a file drag's (the tests' and the
    /// shots').
    #[cfg(test)]
    pub fn insert_marker(&self) -> Option<playlist::Insert> {
        self.playlist.insert()
    }

    /// The file drag left the window, or its source cancelled it: the marker goes.
    pub fn files_drag_leave(&mut self) {
        self.files_drag_point = None;
        if self.playlist.set_insert(None) {
            self.dirty = true;
        }
    }

    /// Clears the marker and finds the insertion point for a drop the shim handles directly.
    pub(crate) fn native_drop_at(&mut self, px: i32, py: i32) -> Option<usize> {
        self.files_drag_leave();
        (!self.files_blocked()).then(|| self.files_destination(px, py))
    }

    fn files_destination(&self, px: i32, py: i32) -> usize {
        self.files_insert_at(px, py)
            .map_or(usize::MAX, |ins| ins.to)
    }

    /// Files or folders dropped from Explorer at a physical point: added where they are dropped
    /// in the playlist view, or at its end anywhere else. False when there is nothing to add.
    pub fn files_dropped(&mut self, paths: Vec<String>, px: i32, py: i32) -> bool {
        self.files_drag_leave();
        if paths.is_empty() || self.files_blocked() {
            return false;
        }
        // The same insert the marker was shown for, so the two cannot disagree.
        let to = self.files_destination(px, py);
        self.pending.push(Action::PlAdd(paths, to));
        self.dirty = true;
        true
    }
}

#[cfg(test)]
#[path = "rowdrag_tests.rs"]
mod tests;
