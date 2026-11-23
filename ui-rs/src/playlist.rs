//! The playlist view: the active playlist's rows, drawn with the Painter (D-015).
//!
//! Virtualised: [`Playlist::load`] asks foobar2000 for the rows a view of a given rectangle shows
//! and nothing else — no title is formatted before it can be seen, and a 100 000-track playlist
//! costs the same as a ten-track one. The titles are kept until the playlist itself changes
//! (`invalidate`), so scrolling back over a row costs no host call at all.
//!
//! Everything here is state and geometry in logical px; the only host access is `load`. Painting
//! reads what `load` read, so a paint never calls into foobar2000. foobar2000 owns the playlist:
//! this draws it, selects in it and plays from it, and stores nothing (D-001, D-008).

use crate::host;
use crate::theme::{self, ACCENT, BG, MUTED, TEXT};
use mdshared_ui::gfx::{Face, Painter, Rect};
use mdshared_ui::scroll;
use mdshared_ui::theme::Palette;
use std::collections::HashMap;

/// The element id the layout names this view by.
pub const ELEMENT: &str = "playlist";
/// One row's height in logical px.
pub const ROW_H: f32 = 22.0;
/// The title format the one default column is drawn from. `%list_index%` is 1-based, as
/// foobar2000 formats it, so the view numbers its rows without counting anything itself.
pub const FORMAT: &str = "%list_index%. %artist% - %title%";
/// Rows one wheel notch moves.
pub const WHEEL_ROWS: f32 = 3.0;
/// What the empty playlist says.
pub const EMPTY: &str = "The active playlist is empty.";
/// Formatted titles kept at once: several screens' worth, so scrolling back is free, and bounded,
/// so a long scroll cannot grow the view.
const MAX_TEXT: usize = 256;
/// The right-hand band the scrollbar is drawn in, which the text keeps clear of.
const GUTTER: f32 = 16.0;

/// The playlist view's own state: where it is scrolled to, and what foobar2000 last said.
#[derive(Default)]
pub struct Playlist {
    /// Pixels scrolled above the first row.
    scroll: f32,
    /// Items in the active playlist.
    count: usize,
    /// The focused item, and the one that is playing; both from foobar2000.
    focus: Option<usize>,
    playing: Option<usize>,
    /// One selection flag per item from `sel_first`, read for the window on screen.
    sel_first: usize,
    sel: Vec<bool>,
    /// Titles already formatted, by item index.
    text: HashMap<usize, String>,
    /// A selection made here that the host has not confirmed yet: while it is set, that row alone
    /// is drawn selected and focused, so a click shows at once instead of after the round trip.
    overlay: Option<usize>,
    /// A scrollbar drag in progress: the pointer's distance from the thumb's top.
    drag: Option<f32>,
}

/// An item index from a host value: anything outside the playlist is none.
fn index(v: i32, count: usize) -> Option<usize> {
    usize::try_from(v).ok().filter(|i| *i < count)
}

impl Playlist {
    /// Reads the active playlist for the rows a view of `rect` shows, and returns whether anything
    /// drawn changed. Only those rows are formatted. `None` means the view is not in the layout,
    /// so only the count, focus and playing item are read.
    pub fn load(&mut self, rect: Option<Rect>) -> bool {
        let count = usize::try_from(host::pl_count()).unwrap_or(0);
        let focus = index(host::pl_focus(), count);
        let playing = index(host::pl_playing(), count);
        // The host has had its say: a click's own selection is done.
        self.overlay = None;
        let mut changed = (count, focus, playing) != (self.count, self.focus, self.playing);
        self.count = count;
        self.focus = focus;
        self.playing = playing;
        let Some(rect) = rect else {
            self.sel_first = 0;
            self.sel.clear();
            return changed;
        };
        let top = max_scroll(self.count, rect);
        if self.scroll > top {
            self.scroll = top;
            changed = true;
        }
        let (first, shown) = self.window(rect);
        if shown == 0 {
            self.sel_first = 0;
            self.sel.clear();
        } else {
            match host::pl_selection(first, shown) {
                Some((total, sel)) => {
                    if total != self.count {
                        self.count = total;
                        changed = true;
                    }
                    if self.sel_first != first || self.sel != sel {
                        self.sel_first = first;
                        self.sel = sel;
                        changed = true;
                    }
                }
                // The read failed. The count `pl_count` answered stands, and the flags are
                // dropped rather than drawn: a failed selection read must not turn the playlist
                // into an empty one. Only a row that was drawn selected changes a pixel.
                None => {
                    let had = self.sel.iter().any(|s| *s);
                    self.sel_first = first;
                    self.sel.clear();
                    changed |= had;
                }
            }
        }
        if self.format(first, shown) {
            changed = true;
        }
        changed
    }

    /// Forgets the formatted titles: the playlist's items changed, so nothing cached can be
    /// trusted. Selection survives, since it is about items rather than their text.
    pub fn invalidate(&mut self) {
        self.text.clear();
    }

    /// The rows a view of `rect` shows at the current scroll: the first item and how many.
    fn window(&self, rect: Rect) -> (usize, usize) {
        let (first, shown) = visible_rows(rect, self.scroll);
        let shown = shown.min(self.count.saturating_sub(first));
        (first, shown)
    }

    /// Formats the titles of `shown` items from `first` that are not known yet; returns whether
    /// any was. The cache is trimmed *before* the rows are formatted: dropping it afterwards would
    /// throw away the very window that is about to be drawn, leaving every visible row blank.
    fn format(&mut self, first: usize, shown: usize) -> bool {
        if self.text.len() + shown > MAX_TEXT {
            let keep = first..first + shown;
            self.text.retain(|i, _| keep.contains(i));
        }
        let mut fresh = false;
        for i in first..first + shown {
            if let std::collections::hash_map::Entry::Vacant(e) = self.text.entry(i) {
                let title = host::pl_format_item(FORMAT, i).unwrap_or_default();
                e.insert(title);
                fresh = true;
            }
        }
        fresh
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The focused item as drawn: a click's own selection until the host confirms it.
    pub fn focus(&self) -> Option<usize> {
        self.overlay.or(self.focus)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn playing(&self) -> Option<usize> {
        self.playing
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    pub fn is_selected(&self, item: usize) -> bool {
        if let Some(o) = self.overlay {
            return o == item;
        }
        item.checked_sub(self.sel_first)
            .and_then(|k| self.sel.get(k))
            .copied()
            .unwrap_or(false)
    }

    /// The title already formatted for `item` (empty until the row has been on screen).
    pub fn title(&self, item: usize) -> &str {
        self.text.get(&item).map_or("", String::as_str)
    }

    /// Shows `item` as the selected and focused one at once; the caller asks the host to match.
    pub fn mark_selected(&mut self, item: usize) {
        if item < self.count {
            self.overlay = Some(item);
            self.focus = Some(item);
        }
    }

    /// The row at a point, if the view has one there.
    pub fn row_at(&self, rect: Rect, x: f32, y: f32) -> Option<usize> {
        if !rect.contains(x, y) || y < rect.y || y >= rect.bottom() {
            return None;
        }
        let offset = y - rect.y + self.scroll;
        if offset < 0.0 {
            return None;
        }
        let item = (offset / ROW_H).floor() as usize;
        (item < self.count).then_some(item)
    }

    /// Scrolls by `rows` (positive is down), keeping the view inside the playlist; returns whether
    /// it moved, so a wheel at an end asks for no repaint.
    pub fn scroll_by(&mut self, rows: f32, rect: Rect) -> bool {
        let want = (self.scroll + rows * ROW_H).clamp(0.0, max_scroll(self.count, rect));
        if !want.is_finite() || (want - self.scroll).abs() < 0.01 {
            return false;
        }
        self.scroll = want;
        true
    }

    /// Scrolls so the focused row is whole, then formats the rows that came into view. Returns
    /// whether anything drawn changed.
    pub fn reveal(&mut self, rect: Rect) -> bool {
        let mut changed = false;
        if let Some(i) = self.focus() {
            let top = i as f32 * ROW_H;
            let want = if top < self.scroll {
                top
            } else if top + ROW_H > self.scroll + rect.h {
                top + ROW_H - rect.h
            } else {
                self.scroll
            };
            let want = want.clamp(0.0, max_scroll(self.count, rect));
            if (want - self.scroll).abs() > 0.01 {
                self.scroll = want;
                changed = true;
            }
        }
        let (first, shown) = self.window(rect);
        if self.format(first, shown) {
            changed = true;
        }
        changed
    }

    /// The scrollbar's track and thumb, when the playlist is longer than the view.
    fn bar(&self, rect: Rect) -> Option<(Rect, Rect)> {
        scroll::scrollbar(rect, self.count as f32 * ROW_H, rect.h, self.scroll)
    }

    /// Whether a point is on the scrollbar rather than on a row.
    pub fn on_scrollbar(&self, rect: Rect, x: f32, y: f32) -> bool {
        self.bar(rect).is_some_and(|(track, _)| {
            x >= track.x && x <= track.right() && y >= track.y && y <= track.bottom()
        })
    }

    /// A press inside the view. On the scrollbar it starts a drag and returns None; on a row it
    /// returns the row the caller should select.
    pub fn press(&mut self, rect: Rect, x: f32, y: f32) -> Option<usize> {
        if self.on_scrollbar(rect, x, y) {
            let (_, thumb) = self.bar(rect)?;
            // On the thumb it follows the pointer from where it was grabbed; elsewhere the thumb
            // jumps to the pointer so the drag starts from there.
            let grab = if y >= thumb.y && y <= thumb.bottom() {
                y - thumb.y
            } else {
                thumb.h / 2.0
            };
            self.drag = Some(grab);
            self.drag_to(rect, y);
            return None;
        }
        self.row_at(rect, x, y)
    }

    /// Moves a scrollbar drag to the pointer; returns whether the view scrolled.
    pub fn drag_to(&mut self, rect: Rect, y: f32) -> bool {
        let (Some(grab), Some((track, thumb))) = (self.drag, self.bar(rect)) else {
            return false;
        };
        let want =
            scroll::offset_for_thumb(track, thumb.h, y - grab, self.count as f32 * ROW_H, rect.h)
                .clamp(0.0, max_scroll(self.count, rect));
        if (want - self.scroll).abs() < 0.01 {
            return false;
        }
        self.scroll = want;
        true
    }

    /// Ends a scrollbar drag; returns whether one was running.
    pub fn end_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Draws the rows this view has read, the playing mark, the selection and the focus, and the
    /// scrollbar. No host call: everything drawn was read by [`Playlist::load`].
    pub fn paint(&self, p: &mut Painter, r: Rect, pal: &Palette) {
        if r.w < 2.0 || r.h < 2.0 {
            return;
        }
        p.fill(r, BG);
        if self.count == 0 {
            p.text_center(Face::Ui, 13.0, r, EMPTY, MUTED);
            return;
        }
        let bar = self.bar(r);
        let gutter = if bar.is_some() { GUTTER } else { 0.0 };
        let (first, shown) = visible_rows(r, self.scroll);
        let last = (first + shown).min(self.count);
        let clip = p.clip(r);
        for i in first..last {
            let y = r.y + i as f32 * ROW_H - self.scroll;
            let row = Rect::new(r.x, y, r.w, ROW_H);
            if self.playing == Some(i) {
                p.fill(row, theme::PLAYING);
                let (cx, cy) = (r.x + 11.0, row.cy());
                p.polygon(
                    &[(cx - 3.5, cy - 4.5), (cx - 3.5, cy + 4.5), (cx + 4.5, cy)],
                    ACCENT,
                );
            }
            if self.is_selected(i) {
                p.fill_a(row, ACCENT, 0.16);
            }
            let max = (row.w - 24.0 - gutter).max(0.0);
            p.text(
                Face::Ui,
                13.0,
                r.x + 24.0,
                row.cy(),
                self.title(i),
                TEXT,
                max,
            );
            if self.focus() == Some(i) {
                focus_frame(p, row, gutter);
            }
        }
        p.restore(clip);
        if let Some((track, thumb)) = bar {
            scroll::draw_scrollbar(p, pal, track, thumb, self.is_dragging());
        }
    }
}

/// A focus frame just inside a row, drawn as four hairlines so the selection under it shows.
fn focus_frame(p: &mut Painter, row: Rect, gutter: f32) {
    let hair = p.px();
    let w = (row.w - gutter).max(2.0 * hair);
    let f = Rect::new(row.x, row.y + hair, w, (row.h - 2.0 * hair).max(hair));
    p.fill(Rect::new(f.x, f.y, f.w, hair), ACCENT);
    p.fill(Rect::new(f.x, f.bottom() - hair, f.w, hair), ACCENT);
    p.fill(Rect::new(f.x, f.y, hair, f.h), ACCENT);
    p.fill(Rect::new(f.right() - hair, f.y, hair, f.h), ACCENT);
}

/// The rows a view of `rect` covers from `scroll`: the first item and how many (a partly visible
/// row at either end counts).
pub fn visible_rows(rect: Rect, scroll: f32) -> (usize, usize) {
    if rect.h <= 0.0 {
        return (0, 0);
    }
    let scroll = if scroll.is_finite() {
        scroll.max(0.0)
    } else {
        0.0
    };
    let first = (scroll / ROW_H).floor() as usize;
    let end = ((scroll + rect.h) / ROW_H).ceil() as usize;
    (first, end.saturating_sub(first))
}

/// How far the view can scroll before its last row reaches the bottom.
pub fn max_scroll(count: usize, rect: Rect) -> f32 {
    (count as f32 * ROW_H - rect.h).max(0.0)
}

/// Rows one page key moves: a whole view, at least one row.
pub fn page(rect: Rect) -> usize {
    (rect.h / ROW_H).floor().max(1.0) as usize
}

#[cfg(test)]
mod tests;
