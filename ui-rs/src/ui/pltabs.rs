//! The playlists in the window (D-037): the tab strip over the playlist view, shown with two
//! playlists or more, and the playlist manager element. A press makes a playlist active, a double
//! click renames it in place, a double click on the empty part makes a new one, the middle button
//! removes one, a drag moves one, the right button opens their menu, and rows dragged from the
//! view onto another playlist's tab or row are copied there. Everything goes through foobar2000's
//! playlist manager; nothing here runs without input or an event, so idle CPU is untouched.

use super::*;
use crate::ctxmenu::{Entry, Level, Node as MenuNode};
use crate::playlists::{self, Playlists};
use mdshared_ui::keys::KeyName;
use mdshared_ui::textfield::{EditLabels, FieldArea, FieldColors, FieldHit, FieldInput, TextField};

/// What a point of the strip or the manager is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PlsHit {
    /// A tab of the strip.
    Tab(usize),
    /// The strip right of the last tab.
    Strip,
    /// A row of the manager.
    Row(usize),
    /// The manager below the last row.
    List,
}

impl PlsHit {
    /// The playlist it is over, if any.
    pub(super) fn index(self) -> Option<usize> {
        match self {
            PlsHit::Tab(i) | PlsHit::Row(i) => Some(i),
            PlsHit::Strip | PlsHit::List => None,
        }
    }

    fn in_strip(self) -> bool {
        matches!(self, PlsHit::Tab(_) | PlsHit::Strip)
    }
}

/// A press on a tab or a row of the manager, and the move it may become.
pub(super) struct PlsPress {
    index: usize,
    from: (f32, f32),
    strip: bool,
    started: bool,
    /// Where a release would move it (a gap of the list), when that is somewhere new.
    gap: Option<usize>,
}

/// A playlist's name being edited in place.
pub(super) struct Rename {
    pub(super) index: usize,
    pub(super) strip: bool,
    pub(super) field: TextField,
    /// The field's pointer, keys and edit menu.
    pub(super) input: FieldInput,
    /// The field's box and its text area as last drawn, for the pointer; `None` before the
    /// first paint.
    area: Option<FieldArea>,
    /// What of the field can be seen, inside the strip or the manager: a press elsewhere is not
    /// the field's.
    shown: Rect,
}

/// What the strip and the manager draw beyond the list itself.
#[derive(Clone, Copy, Default)]
pub(super) struct PlsView {
    pub(super) hover: Option<PlsHit>,
    /// The playlist rows dragged from the view would be copied to.
    pub(super) drop: Option<usize>,
    /// A moving tab's or row's gap: in the strip (true) or the manager.
    pub(super) gap: Option<(bool, usize)>,
    /// The playlist whose name is being edited, in the strip (true) or the manager.
    pub(super) renaming: Option<(bool, usize)>,
}

/// A playlists' menu asked for and not yet open (D-080): where, for which playlist as it was
/// when clicked (its index, its name, and the list's edit count then), so a change before it opens
/// is refused rather than shown for another playlist.
#[derive(Clone, Debug)]
pub struct PlsMenuAsk {
    pub(super) target: Option<usize>,
    pub(super) strip: bool,
    pub(super) x: f32,
    pub(super) y: f32,
    name: String,
    edits: u32,
}

impl PlsMenuAsk {
    /// The playlist as the shim is asked to check it: index and name.
    pub fn named(&self) -> Option<(usize, &str)> {
        self.target.map(|i| (i, self.name.as_str()))
    }
}

/// The playlists' menu while it is open (D-080).
#[derive(Debug)]
pub(super) struct PlsMenu {
    /// The playlist it was opened on; none for the empty part.
    pub(super) target: Option<usize>,
    /// Opened in the strip (true) or the manager.
    pub(super) strip: bool,
    /// The generation of the contents menu the shim keeps for it; 0 for none.
    contents: u32,
    /// The removed playlists its Restore lists, by foobar2000's id, in the menu's order.
    recycled: Vec<u32>,
}

// The menu's commands. Restore's rows are `CMD_RESTORE` and on; the contents menu's are its own
// ids (the shim's, under 2^31) with `CMD_CONTENTS` set.
const CMD_NEW: u32 = 1;
const CMD_RENAME: u32 = 2;
const CMD_REMOVE: u32 = 3;
const CMD_ACTIVATE: u32 = 4;
const CMD_LEFT: u32 = 5;
const CMD_RIGHT: u32 = 6;
const CMD_SAVE_ALL: u32 = 7;
const CMD_SAVE: u32 = 8;
const CMD_LOAD: u32 = 9;
const CMD_ORDER_LOCK: u32 = 10;
const CMD_LOCK_SHOW: u32 = 11;
const CMD_CLEAR: u32 = 12;
const CMD_RESTORE: u32 = 0x100;
const CMD_CONTENTS: u32 = 0x8000_0000;

/// A row of the playlists' menu.
fn pls_cmd(label: &str, enabled: bool, checked: bool, id: u32, sep: bool) -> MenuNode {
    MenuNode {
        label: label.to_string(),
        hint: String::new(),
        enabled,
        checked,
        radio: false,
        danger: false,

        sep_before: sep,
        access: None,
        kind: Entry::Command(id),
    }
}

fn pls_sub(label: &str, level: Level, sep: bool) -> MenuNode {
    MenuNode {
        label: label.to_string(),
        hint: String::new(),
        enabled: !level.nodes.is_empty(),
        checked: false,
        radio: false,
        danger: false,

        sep_before: sep,
        access: None,
        kind: Entry::Sub(level),
    }
}

/// The shim's command ids of a contents menu, marked as the contents' own.
fn mark_contents(level: &mut Level) {
    for n in &mut level.nodes {
        match &mut n.kind {
            Entry::Command(id) => *id |= CMD_CONTENTS,
            Entry::Sub(l) => mark_contents(l),
        }
    }
}

/// The tabs and the rows share this geometry in paint and input. In a chipped slot
/// the tabs start beside the label; the rows start below the entire label band.
pub(super) fn strip_split(
    r: Rect,
    pls: &Playlists,
    chip_width: Option<f32>,
) -> (Option<Rect>, Rect) {
    let tab = crate::layout::TAB_H;
    let chip = chip_width.and_then(|width| {
        let mut chip = crate::layout::dock::chip_rect(r)?;
        chip.w = chip.w.min(width);
        Some(chip)
    });
    let strip = (pls.strip_shown() && r.h > tab).then(|| match chip {
        // Beside the chip, the tabs' middle on the chip's (D-055): the strip still ends inside
        // the band, so the rows below it start where every other pane's body does.
        Some(c) => {
            let x = (c.right() + crate::layout::dock::CHIP_INSET).min(r.right());
            let y = (c.cy() - tab / 2.0).max(r.y);
            Rect::new(x, y, r.right() - x, tab)
        }
        None => Rect::new(r.x, r.y, r.w, tab),
    });
    let body = if chip.is_some() {
        crate::layout::dock::slot_body(r)
    } else {
        r
    };
    let y = strip.map_or(body.y, |s| body.y.max(s.bottom()));
    (
        strip.filter(|s| s.w > 0.0),
        Rect::new(r.x, y, r.w, (r.bottom() - y).max(0.0)),
    )
}

impl App {
    // ---- where things are ----

    /// The strip narrowed or moved (the mode's chip came, a resize while editing): the active
    /// playlist's tab is scrolled back into it whole (D-055).
    pub(super) fn reveal_active_tab(&mut self) {
        if let (Some(s), Some(a)) = (self.pls_strip_rect(), self.playlists.active()) {
            self.playlists.reveal_tab(s, a);
        }
    }

    #[cfg(test)]
    pub(super) fn playlist_element_rect(&self) -> Option<Rect> {
        self.lay.element_rect(self.main_rect(), playlist::ELEMENT)
    }

    /// The playlist element split into its strip, when it shows, and its rows; while editing,
    /// beside and under its chip (D-055).
    pub(super) fn playlist_areas(&self) -> Option<(Option<Rect>, Rect)> {
        let (r, band) = self.edit_element(playlist::ELEMENT)?;
        Some(strip_split(
            r,
            &self.playlists,
            band.then_some(self.edit_playlist_width),
        ))
    }

    /// The tab strip over the playlist view, while it shows.
    pub(super) fn pls_strip_rect(&self) -> Option<Rect> {
        self.playlist_areas().and_then(|(strip, _)| strip)
    }

    /// The playlist manager's rect, when the layout has one.
    pub(super) fn pls_list_rect(&self) -> Option<Rect> {
        self.edit_element(playlists::ELEMENT).map(|(r, band)| {
            if band {
                crate::layout::dock::slot_body(r)
            } else {
                r
            }
        })
    }

    /// What a logical point is over, in the strip or the manager.
    pub(super) fn pls_hit(&self, x: f32, y: f32) -> Option<PlsHit> {
        if let Some(s) = self.pls_strip_rect().filter(|s| s.contains(x, y)) {
            return Some(match self.playlists.tab_at(s, x, y) {
                Some(i) => PlsHit::Tab(i),
                None => PlsHit::Strip,
            });
        }
        let v = self.pls_list_rect().filter(|v| v.contains(x, y))?;
        Some(match self.playlists.row_at(v, x, y) {
            Some(i) => PlsHit::Row(i),
            None => PlsHit::List,
        })
    }

    /// What `paint` draws of the strip and the manager beyond the list.
    pub(super) fn pls_view(&self) -> PlsView {
        PlsView {
            hover: self.pls_hover.filter(|_| !self.editing),
            drop: self.row_drop_pls,
            gap: self
                .pls_press
                .as_ref()
                .filter(|p| p.started)
                .and_then(|p| p.gap.map(|g| (p.strip, g))),
            renaming: self.rename.as_ref().map(|r| (r.strip, r.index)),
        }
    }

    // ---- reading ----

    /// Hides the tab strip over one playlist, or shows it there (D-132): saved with the view's
    /// other choices; the strip coming or going moves the rows, which are read again.
    pub fn set_hide_single_tab(&mut self, on: bool) {
        if self.view.hide_single_tab == on {
            return;
        }
        self.view.set_hide_single_tab(on);
        host::view_set(&self.view.to_text());
        let strip = self.playlists.strip_shown();
        self.playlists.set_hide_single(on);
        if strip != self.playlists.strip_shown() {
            self.reveal_active_tab();
            self.reload_playlist();
        }
        self.dirty = true;
    }

    /// Reads the playlists when an event made them stale. An edit of the list (a playlist made,
    /// removed, renamed or moved) ends whatever was aimed at one by its index: the menu, a moving
    /// tab, a rename. The strip showing or going moves the rows, which are read again.
    pub(super) fn sync_playlists(&mut self) {
        let names: Vec<String> = self
            .playlists
            .names()
            .iter()
            .map(|s| s.to_string())
            .collect();
        let strip = self.playlists.strip_shown();
        if !self.playlists.load() {
            return;
        }
        self.dirty = true;
        if self.playlists.names() != names {
            if self.pls_menu.is_some() {
                self.close_context();
            }
            self.pls_press = None;
            self.pls_right = None;
            self.pls_middle = None;
            self.rename = None;
            self.row_drop_pls = None;
        }
        // The strip came or went: the rows moved, and those it uncovered were never read (this
        // event may be the only one, a playlist removed by its tab's middle click).
        if strip != self.playlists.strip_shown() {
            // After the names: a row drag re-marked by it keeps the target it finds.
            self.reload_playlist();
        }
        if self.playlists.take_reveal()
            && let Some(a) = self.playlists.active()
        {
            // Another playlist made active from elsewhere scrolls the strip: a name being edited
            // is kept rather than left to scroll out of sight with its keys.
            self.rename_commit();
            if let Some(s) = self.pls_strip_rect() {
                self.playlists.reveal_tab(s, a);
            }
            if let Some(v) = self.pls_list_rect() {
                self.playlists.reveal_row(v, a);
            }
        }
    }

    // ---- the pointer ----

    /// A left press on the strip or the manager: the playlist pressed becomes active at once and
    /// may then be dragged. True when the press was theirs.
    pub(super) fn pls_mouse_down(&mut self, x: f32, y: f32) -> bool {
        let Some(hit) = self.pls_hit(x, y) else {
            return false;
        };
        self.playlist_keys = false;
        self.pressed = Hit::None;
        if let Some(i) = hit.index() {
            if self.playlists.active() != Some(i) {
                self.pending.push(Action::PlsActivate(i));
            }
            self.pls_press = Some(PlsPress {
                index: i,
                from: (x, y),
                strip: hit.in_strip(),
                started: false,
                gap: None,
            });
        }
        self.dirty = true;
        true
    }

    /// A double click on the strip or the manager: a playlist's name is edited in place, the
    /// empty part makes a new playlist at the end. True when it was theirs.
    pub(super) fn pls_double_click(&mut self, x: f32, y: f32) -> bool {
        let Some(hit) = self.pls_hit(x, y) else {
            return false;
        };
        self.pls_press = None;
        match hit.index() {
            Some(i) => self.start_rename(i, hit.in_strip()),
            None => self.pending.push(Action::PlsCreate(usize::MAX)),
        }
        self.dirty = true;
        true
    }

    /// The pointer moved with a tab or a manager row pressed. False when none is.
    pub(super) fn pls_drag_move(&mut self, x: f32, y: f32) -> bool {
        let strip = self.pls_strip_rect();
        let list = self.pls_list_rect();
        let count = self.playlists.count();
        let Some(p) = self.pls_press.as_mut() else {
            return false;
        };
        if !p.started {
            // Lock reordering (D-080): a press activates, and never becomes a move.
            if self.view.reorder_locked {
                return true;
            }
            let (dx, dy) = (x - p.from.0, y - p.from.1);
            if dx.abs() < rowdrag::START && dy.abs() < rowdrag::START {
                return true;
            }
            p.started = true;
        }
        let gap = if p.strip {
            strip
                .filter(|s| s.contains(x, y))
                .map(|s| self.playlists.tab_gap_at(s, x))
        } else {
            list.filter(|v| v.contains(x, y))
                .map(|v| self.playlists.row_gap_at(v, y))
        }
        .and_then(|g| playlists::move_to(p.index, g, count));
        if gap != p.gap {
            p.gap = gap;
            self.dirty = true;
        }
        true
    }

    /// The release of a tab or a manager row: a drag that found a new place asks for the move.
    /// False when none was pressed.
    pub(super) fn pls_release(&mut self, x: f32, y: f32) -> bool {
        // A button-up can carry a different point from the last move. Use its actual gap only
        // once a drag has started, and honour a lock that changed while it was held.
        if self.pls_dragging() && !self.view.reorder_locked {
            self.pls_drag_move(x, y);
        }
        let Some(p) = self.pls_press.take() else {
            return false;
        };
        if p.started
            && !self.view.reorder_locked
            && let Some(to) = p.gap
        {
            self.pending.push(Action::PlsMove(p.index, to));
        }
        self.dirty = true;
        true
    }

    /// A moving tab or row is dropped where it was (Escape, a lost capture). True when one was.
    pub(super) fn pls_cancel(&mut self) -> bool {
        if self.pls_press.take().is_none() {
            return false;
        }
        self.dirty = true;
        true
    }

    /// Whether a tab or a manager row is being moved.
    pub(super) fn pls_dragging(&self) -> bool {
        self.pls_press.as_ref().is_some_and(|p| p.started)
    }

    /// A middle click (its release) on a playlist removes it, as on Default UI's tabs.
    pub fn middle_up(&mut self, px: i32, py: i32) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        let pressed = self.pls_middle.take();
        if self.modal_form_open()
            || self.editing
            || self.popup_open()
            || self.row_dragging()
            || self.pls_dragging()
        {
            return;
        }
        if let Some(i) = self.pls_hit(x, y).and_then(PlsHit::index)
            && pressed == Some(i)
        {
            self.pending.push(Action::PlsRemove(i));
            self.dirty = true;
        }
    }

    /// A middle or side button press goes to the open form or edit menu first.
    pub fn other_button_down(&mut self, px: i32, py: i32) -> bool {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        self.tip_press(x, y);
        self.tab_focus_pointer();
        if self.modal_form_open() {
            if !self.group_other_press((x, y)) {
                self.look_close_text_menu();
                self.look_cancel();
            }
            return true;
        }
        if self.tag_other_press((x, y)) {
            return true;
        }
        // The palette has the pointer: a press outside its card closes it;
        // inside, it closes the query box's edit menu, as a press of another button does.
        if self.palette.is_some() {
            if self.palette_covers(x, y) {
                self.palette_cancel();
            } else {
                self.palette_close();
            }
            return true;
        }
        if let Some(r) = &mut self.rename
            && r.input.other_press((x, y)).taken()
        {
            self.dirty = true;
            return true;
        }
        self.name_other_press(x, y)
    }

    /// A middle press over a playlist arms its removal on release.
    pub fn middle_down(&mut self, px: i32, py: i32) {
        self.pls_middle = None;
        if self.other_button_down(px, py) {
            return;
        }
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        if self.rename_hit(x, y).is_none() {
            self.rename_commit();
        }
        self.pls_middle = self.pls_hit(x, y).and_then(PlsHit::index);
    }

    /// The wheel over the strip scrolls its tabs, over the manager its rows. True when it was
    /// theirs.
    pub(super) fn pls_wheel(&mut self, x: f32, y: f32, notches: f32) -> bool {
        if let Some(s) = self.pls_strip_rect().filter(|s| s.contains(x, y)) {
            let step = self.playlists.tab_w(s);
            if self.playlists.scroll_strip(s, -notches * step) {
                self.dirty = true;
            }
            return true;
        }
        if let Some(v) = self.pls_list_rect().filter(|v| v.contains(x, y)) {
            let step = playlists::ROW_H * playlist::WHEEL_ROWS;
            if self.playlists.scroll_list(v, -notches * step) {
                self.dirty = true;
            }
            return true;
        }
        false
    }

    /// The hover, after a move: true when what it is over changed.
    pub(super) fn pls_hover_update(&mut self, x: f32, y: f32) -> bool {
        let h = if self.editing {
            None
        } else {
            self.pls_hit(x, y)
        };
        if h != self.pls_hover {
            self.pls_hover = h;
            self.dirty = true;
            return true;
        }
        false
    }

    /// The playlist rows dragged from the view would be copied to at a logical point: another
    /// playlist's tab or manager row, one that takes items.
    pub(super) fn pls_drop_at(&self, x: f32, y: f32) -> Option<usize> {
        let i = self.pls_hit(x, y)?.index()?;
        let p = self.playlists.get(i)?;
        (Some(i) != self.playlists.active() && p.locks & host::PLS_NO_ADD == 0).then_some(i)
    }

    // ---- the menu ----

    /// A right press on the strip or the manager: the release opens their menu. True when it
    /// was theirs.
    pub(super) fn pls_right_down(&mut self, x: f32, y: f32) -> bool {
        let Some(hit) = self.pls_hit(x, y) else {
            return false;
        };
        self.pls_right = Some(hit);
        self.dirty = true;
        true
    }

    /// The right release: their menu, for the playlist the press was on (or none for the empty
    /// part), if the release is still over it. True when a right press was theirs.
    pub(super) fn pls_right_up(&mut self, x: f32, y: f32) -> bool {
        let Some(pressed) = self.pls_right.take() else {
            return false;
        };
        if self.pls_hit(x, y) == Some(pressed) {
            self.open_pls_menu(pressed.index(), pressed.in_strip(), x, y);
        }
        true
    }

    /// Asks for the playlists' menu at a logical point, for playlist `target` (none: the empty
    /// part): what foobar2000 adds to it (the contents menu, the lock, the removed playlists) is
    /// read with the app unborrowed, then `show_pls_menu` opens it (D-080).
    pub(super) fn open_pls_menu(&mut self, target: Option<usize>, strip: bool, x: f32, y: f32) {
        let name = target
            .and_then(|i| self.playlists.get(i))
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.pending.push(Action::PlsMenu(PlsMenuAsk {
            target,
            strip,
            x,
            y,
            name,
            edits: self.playlists.edits(),
        }));
        self.dirty = true;
    }

    /// The playlists' menu as Default UI's tabs (`strip`) or playlist manager offer it, with what
    /// foobar2000 gave for it (D-080).
    pub(super) fn pls_menu_level(
        &self,
        target: Option<usize>,
        strip: bool,
        data: &host::PlsMenuData,
    ) -> (Level, bool) {
        let pls = &self.playlists;
        let info = target.and_then(|i| pls.get(i));
        let rename = target.is_some_and(|i| pls.can_rename(i));
        let remove = target.is_some_and(|i| pls.can_remove(i));
        let mut nodes = Vec::new();
        if strip {
            if let Some(i) = target {
                nodes.push(pls_cmd("Rename playlist", rename, false, CMD_RENAME, false));
                nodes.push(pls_cmd("Remove playlist", remove, false, CMD_REMOVE, false));
                nodes.push(pls_cmd("Add new playlist", true, false, CMD_NEW, false));
                // Greyed too while the order is locked: a lock that a menu row walks round is none.
                let free = !self.view.reorder_locked;
                nodes.push(pls_cmd("Move left", free && i > 0, false, CMD_LEFT, true));
                nodes.push(pls_cmd(
                    "Move right",
                    free && i + 1 < pls.count(),
                    false,
                    CMD_RIGHT,
                    false,
                ));
            } else {
                nodes.push(pls_cmd("Add new playlist", true, false, CMD_NEW, false));
            }
            nodes.push(pls_cmd(
                "Save all playlists...",
                true,
                false,
                CMD_SAVE_ALL,
                true,
            ));
            // Default UI offers it only for a playlist with something in it.
            if info.is_some_and(|p| p.items > 0) {
                nodes.push(pls_cmd("Save playlist...", true, false, CMD_SAVE, false));
            }
            nodes.push(pls_cmd("Load playlist...", true, false, CMD_LOAD, false));
        } else {
            let on = target.is_some();
            nodes.push(pls_cmd("Activate", on, false, CMD_ACTIVATE, false));
            nodes.push(pls_cmd("Rename", rename, false, CMD_RENAME, false));
            nodes.push(pls_cmd("Remove", remove, false, CMD_REMOVE, false));
            nodes.push(pls_cmd("Create new", true, false, CMD_NEW, false));
        }
        if !data.recycled.is_empty() {
            let mut level = Level {
                nodes: data
                    .recycled
                    .iter()
                    .enumerate()
                    .map(|(k, (_, name))| pls_cmd(name, true, false, CMD_RESTORE + k as u32, false))
                    .collect(),
            };
            level
                .nodes
                .push(pls_cmd("Clear history", true, false, CMD_CLEAR, true));
            nodes.push(pls_sub("Restore", level, !strip));
        }
        let mut order = pls_cmd(
            "Lock reordering",
            true,
            self.view.reorder_locked,
            CMD_ORDER_LOCK,
            true,
        );
        // One key in the strip's, the empty part's and the manager's menus alike, whatever the
        // rows around it take: K, which no other row of them uses.
        order.access = Some(b'k');
        nodes.push(order);
        // The lock a component put on it: checked, and its row opens the lock's own interface. A
        // lock whose name cannot be read is still shown, as the padlock on its tab shows it.
        let marked = info.is_some_and(|p| p.locks & host::PLS_LOCKED != 0);
        let lock = target.and(data.lock.as_deref()).or(marked.then_some(""));
        if let Some(name) = lock {
            let label = if name.is_empty() {
                "Locked".to_string()
            } else {
                format!("Locked: {name}")
            };
            nodes.push(pls_cmd(&label, true, true, CMD_LOCK_SHOW, true));
        }
        let mut contents = false;
        if let (Some(p), Some((_, rows))) = (info, data.contents.as_ref())
            && let Some(mut level) = ctxmenu::tree(rows).filter(|l| !l.nodes.is_empty())
        {
            mark_contents(&mut level);
            let label = if strip {
                format!("\u{201c}{}\u{201d} contents", p.name)
            } else {
                "Contents".to_string()
            };
            nodes.push(pls_sub(&label, level, lock.is_none()));
            contents = true;
        }
        (Level { nodes }, contents)
    }

    /// Opens the playlists' menu with what foobar2000 gave for it. False when it was not opened
    /// (the playlist is gone, or nothing could be shown): the caller releases the contents menu.
    pub fn show_pls_menu(&mut self, ask: &PlsMenuAsk, data: host::PlsMenuData) -> bool {
        let PlsMenuAsk {
            target,
            strip,
            x,
            y,
            ..
        } = *ask;
        // A change between the click and now (a playlist made, removed, renamed or moved) may
        // have put another playlist at that index: the menu is not shown for it.
        if target.is_some()
            && (self.playlists.edits() != ask.edits
                || target
                    .and_then(|i| self.playlists.get(i))
                    .map(|p| p.name.as_str())
                    != Some(ask.name.as_str()))
        {
            return false;
        }
        let (level, contents) = self.pls_menu_level(target, strip, &data);
        let Some(cascade) =
            ctxmenu::Cascade::new(level, x, y, false).map(|c| c.with_look(self.skin.menu))
        else {
            return false;
        };
        // A contents menu built but not shown (its rows were not a menu) is let go of here.
        let generation = data.contents.as_ref().map_or(0, |c| c.0);
        if generation != 0 && !contents {
            self.pending.push(Action::CtxClose(generation));
        }
        self.menu = None;
        self.bar_menu = None;
        self.tool_menu = None;
        self.head_menu = None;
        self.pane_menu = false;
        self.forget_pls_menu();
        self.ctx = Some(cascade);
        self.pls_menu_gen = self.pls_menu_gen.wrapping_add(1);
        self.pls_menu = Some(PlsMenu {
            target,
            strip,
            contents: if contents { generation } else { 0 },
            recycled: data.recycled.iter().map(|(id, _)| *id).collect(),
        });
        self.dirty = true;
        true
    }

    /// Lets go of the contents menu the shim keeps for a playlists' menu that closes.
    pub(super) fn release_pls_menu(&mut self, m: &PlsMenu) {
        if m.contents != 0 {
            self.pending.push(Action::CtxClose(m.contents));
        }
    }

    /// Forgets the playlists' menu, another menu taking its place.
    pub(super) fn forget_pls_menu(&mut self) {
        if let Some(m) = self.pls_menu.take() {
            self.release_pls_menu(&m);
        }
    }

    /// Runs a command of the playlists' menu.
    pub(super) fn run_pls_menu(&mut self, m: PlsMenu, id: u32) {
        self.dirty = true;
        if id & CMD_CONTENTS != 0 {
            // The shim's own: it lets go of its menu as the command runs.
            if m.contents != 0 {
                self.pending.push(Action::CtxRun {
                    generation: m.contents,
                    id: id & !CMD_CONTENTS,
                });
            }
            return;
        }
        self.release_pls_menu(&m);
        let (index, strip) = (m.target, m.strip);
        if let Some(id) = id.checked_sub(CMD_RESTORE)
            && let Some(rid) = m.recycled.get(id as usize)
        {
            self.pending.push(Action::PlsRestore(*rid));
            return;
        }
        let count = self.playlists.count();
        match (id, index) {
            // After the playlist it was opened on, as Default UI's tabs do; at the end otherwise.
            (CMD_NEW, Some(i)) => self.pending.push(Action::PlsCreate(i + 1)),
            (CMD_NEW, None) => self.pending.push(Action::PlsCreate(usize::MAX)),
            (CMD_RENAME, Some(i)) => self.start_rename(i, strip),
            (CMD_REMOVE, Some(i)) => self.pending.push(Action::PlsRemove(i)),
            (CMD_ACTIVATE, Some(i)) => self.pending.push(Action::PlsActivate(i)),
            (CMD_LEFT, Some(i)) if i > 0 && !self.view.reorder_locked => {
                self.pending.push(Action::PlsMove(i, i - 1))
            }
            (CMD_RIGHT, Some(i)) if i + 1 < count && !self.view.reorder_locked => {
                self.pending.push(Action::PlsMove(i, i + 2))
            }
            (CMD_SAVE_ALL, _) => self.pending.push(Action::PlsSaveAll),
            (CMD_SAVE, Some(i)) => self.pending.push(Action::PlsSave(i)),
            (CMD_LOAD, _) => self.pending.push(Action::PlsLoad),
            (CMD_CLEAR, _) => self.pending.push(Action::PlsRecycledClear),
            (CMD_LOCK_SHOW, Some(i)) => self.pending.push(Action::PlsLockShow(i)),
            (CMD_ORDER_LOCK, _) => {
                let on = !self.view.reorder_locked;
                self.view.reorder_locked = on;
                host::view_set(&self.view.to_text());
                // A press held on a tab or a row does not start moving any more.
                if on {
                    self.pls_press = None;
                }
            }
            _ => {}
        }
    }

    // ---- renaming in place ----

    /// Starts editing playlist `i`'s name in its tab or its manager row, all of it selected.
    pub(super) fn start_rename(&mut self, i: usize, strip: bool) {
        let Some(p) = self
            .playlists
            .get(i)
            .filter(|_| self.playlists.can_rename(i))
        else {
            return;
        };
        let mut field = TextField::new();
        field.set_text(&p.name);
        field.select_all();
        field.set_undo(true);
        // Edited where it can be seen whole: a tab or row cut by the edge comes in first.
        if strip {
            if let Some(s) = self.pls_strip_rect() {
                self.playlists.reveal_tab(s, i);
            }
        } else if let Some(v) = self.pls_list_rect() {
            self.playlists.reveal_row(v, i);
        }
        self.rename = Some(Rename {
            index: i,
            strip,
            field,
            input: FieldInput::new().labels(EditLabels::ENGLISH),
            area: None,
            shown: Rect::new(0.0, 0.0, 0.0, 0.0),
        });
        self.dirty = true;
    }

    /// Ends the edit and asks for the new name, when there is one: an empty name, or the one the
    /// playlist has, changes nothing.
    pub(super) fn rename_commit(&mut self) {
        let Some(r) = self.rename.take() else {
            return;
        };
        self.dirty = true;
        let text = r.field.text();
        let name = text.trim();
        if !name.is_empty()
            && self
                .playlists
                .get(r.index)
                .is_some_and(|p| p.name != text && p.name != name)
        {
            self.pending
                .push(Action::PlsRename(r.index, name.to_string()));
        }
    }

    /// Ends the edit with the name as it was.
    pub(super) fn rename_cancel(&mut self) -> bool {
        if self.rename.take().is_none() {
            return false;
        }
        self.dirty = true;
        true
    }

    /// The field's area as last drawn when a press at `(x, y)` lands on what of it is shown.
    fn rename_hit(&self, x: f32, y: f32) -> Option<FieldArea> {
        let r = self.rename.as_ref()?;
        r.area
            .filter(|a| r.shown.contains(x, y) && a.contains((x, y)))
    }

    /// A left press (or the second press of a double click) while a name is edited: inside the
    /// field's box it is the field's (true): a click places the caret, Shift extends the
    /// selection, a double click selects a word and a triple one the whole name, a press in the
    /// box's padding goes to the nearer end, and a press held is a drag. Anywhere else it ends
    /// the edit, keeping the name typed, and the press goes on (false).
    pub(super) fn rename_press(&mut self, x: f32, y: f32, mods: Mods) -> bool {
        let hit = self.rename_hit(x, y);
        let Some(r) = self.rename.as_mut() else {
            return false;
        };
        let Some(area) = hit.or_else(|| r.area.filter(|_| r.input.menu_open())) else {
            self.rename_commit();
            return false;
        };
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        self.closing_click = r.input.menu_open();
        r.input.press(
            &mut r.field,
            &mut self.gfx,
            area,
            (x, y),
            lookform::key_mods(mods),
            now,
        );
        self.dirty = true;
        true
    }

    /// A right press on the visible field opens its edit menu. With a menu open, a press
    /// elsewhere just dismisses it; otherwise a press elsewhere commits the rename.
    pub(super) fn rename_right_press(&mut self, x: f32, y: f32) -> bool {
        let Some(area) = self.rename_hit(x, y) else {
            if let Some(r) = &mut self.rename
                && r.input.close_menu()
            {
                self.dirty = true;
                return true;
            }
            self.rename_commit();
            return false;
        };
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if let Some(r) = self.rename.as_mut() {
            r.input
                .secondary_press(&mut r.field, &mut self.gfx, area, (x, y), now);
        }
        self.dirty = true;
        true
    }

    /// The pointer moved while a press in the field is held: the selection follows it, wherever
    /// it is. True when it was the field's.
    pub(super) fn rename_drag_move(&mut self, x: f32, y: f32) -> bool {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(r) = self
            .rename
            .as_mut()
            .filter(|r| r.input.is_dragging() || r.input.menu_open())
        else {
            return false;
        };
        let Some(area) = r.area else {
            return false;
        };
        if r.input
            .pointer_move(&mut r.field, &mut self.gfx, area, (x, y), now)
            .redraw()
        {
            self.dirty = true;
        }
        true
    }

    /// The button went up while a press in the field was held: the drag ends there. True when
    /// it was the field's.
    pub(super) fn rename_release(&mut self, x: f32, y: f32) -> bool {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(r) = self
            .rename
            .as_mut()
            .filter(|r| r.input.is_dragging() || r.input.menu_open())
        else {
            return false;
        };
        let Some(area) = r.area else {
            return false;
        };
        if r.input
            .release(&mut r.field, &mut self.gfx, area, (x, y), now)
            .redraw()
        {
            self.dirty = true;
        }
        true
    }

    /// A press the window lost: a drag in the field ends where it is (the name, caret and
    /// selection stay).
    pub(super) fn rename_let_go(&mut self) {
        if let Some(r) = self.rename.as_mut().filter(|r| r.input.is_dragging()) {
            r.input.cancel();
            self.dirty = true;
        }
    }

    pub(super) fn rename_cursor(&self, at: (f32, f32)) -> Option<Cursor> {
        let r = self.rename.as_ref()?;
        if r.input.menu_open() {
            return Some(Cursor::Arrow);
        }
        if r.input.is_dragging() || self.rename_hit(at.0, at.1).is_some() {
            return Some(Cursor::Text);
        }
        None
    }

    pub(super) fn rename_menu_wheel(&mut self, x: f32, y: f32, notches: f32) -> bool {
        let Some(r) = &mut self.rename else {
            return false;
        };
        let out = r.input.wheel((x, y), -notches * 32.0);
        self.dirty |= out.redraw();
        out.taken()
    }

    pub(super) fn rename_menu_open(&self) -> bool {
        self.rename.as_ref().is_some_and(|r| r.input.menu_open())
    }

    pub fn rename_open(&self) -> bool {
        self.rename.is_some()
    }

    /// When a drag held past an end of the field scrolls its text next (a frame, D-043); none
    /// while nothing is held.
    pub(super) fn rename_next(&self) -> Option<std::time::Instant> {
        self.rename.as_ref()?.input.deadline()
    }

    /// A frame came: a drag held past an end of the field scrolls a step when one is due.
    pub(super) fn rename_frame(&mut self, now: std::time::Instant) {
        let Some(r) = self.rename.as_mut() else {
            return;
        };
        let Some(area) = r.area else {
            return;
        };
        if r.input
            .tick(&mut r.field, &mut self.gfx, area, now)
            .redraw()
        {
            self.dirty = true;
        }
    }

    /// A key while a name is edited: Enter keeps it, Escape drops it, the field takes the editing
    /// keys and Ctrl with a letter (select all and the clipboard). Every other key is held, so
    /// foobar2000's shortcuts wait. F10 and Alt chords end the edit, keeping the name, and return
    /// false: they then do what they do anywhere (the menu bar, a shortcut of foobar2000's).
    pub(super) fn rename_key(&mut self, vk: u32, mods: Mods) -> bool {
        const VK_F10: u32 = 0x79;
        const VK_APPS: u32 = 0x5D;
        let open_menu = (vk == VK_F10 && mods.shift || vk == VK_APPS) && !mods.ctrl && !mods.alt;
        if (vk == VK_F10 && !open_menu && !self.rename_menu_open()) || (mods.alt && !mods.ctrl) {
            self.rename_commit();
            return false;
        }
        let name = if open_menu {
            Some(KeyName::F(10))
        } else if mods.ctrl && (0x41..=0x5A).contains(&vk) {
            Some(KeyName::Char(char::from(vk as u8).to_ascii_lowercase()))
        } else {
            lookform::key_name(vk)
        };
        if let Some(r) = &mut self.rename
            && let Some(area) = r.area
            && let Some(name) = &name
        {
            let mut shared_mods = lookform::key_mods(mods);
            shared_mods.shift |= open_menu;
            let out = r
                .input
                .key(&mut r.field, &mut self.gfx, area, name, shared_mods, None);
            self.dirty |= out.redraw();
            if out.taken() {
                return true;
            }
        }
        match name {
            Some(KeyName::Enter) => self.rename_commit(),
            Some(KeyName::Escape) => {
                self.rename_cancel();
            }
            // The edit can start before its first frame, so it has no FieldArea yet.
            Some(name) if !open_menu => {
                if let Some(r) = &mut self.rename
                    && r.area.is_none()
                {
                    self.dirty |= r
                        .field
                        .handle_key(&name, lookform::key_mods(mods), None, true)
                        .is_some();
                }
            }
            _ => {}
        }
        true
    }

    /// A typed character while a name is edited: text for the field.
    pub(super) fn rename_char(&mut self, ch: char) -> bool {
        let Some(r) = self.rename.as_mut() else {
            return false;
        };
        if !ch.is_control() && r.input.text(&mut r.field, &ch.to_string()).redraw() {
            self.dirty = true;
        }
        true
    }

    /// The field's box: inside the tab or the manager row it edits, while that is shown.
    pub(super) fn rename_rect(&self) -> Option<(Rect, Rect)> {
        let r = self.rename.as_ref()?;
        let at = if r.strip {
            let s = self.pls_strip_rect()?;
            let t = self.playlists.tab_rect(s, r.index);
            let at = Rect::new(
                t.x + 3.0,
                t.y + 3.0,
                (t.w - 6.0).max(0.0),
                (t.h - 6.0).max(0.0),
            );
            (at, s)
        } else {
            let v = self.pls_list_rect()?;
            let t = self.playlists.row_rect(v, r.index);
            let at = Rect::new(
                t.x + 20.0,
                t.y + 1.0,
                (t.w - 24.0).max(0.0),
                (t.h - 2.0).max(0.0),
            );
            (at, v)
        };
        Some(at)
    }
}

/// Where two rectangles overlap; empty when they do not.
fn meet(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect::new(
        x,
        y,
        (a.right().min(b.right()) - x).max(0.0),
        (a.bottom().min(b.bottom()) - y).max(0.0),
    )
}

/// The rename field drawn over its tab or row: a page-coloured box framed in the accent, the
/// name with its selection and caret. The box and its text area are kept for the pointer.
pub(super) fn paint_rename(
    p: &mut Painter,
    r: &mut Rename,
    (at, within): (Rect, Rect),
    skin: &Skin,
    caret_on: bool,
) {
    let pal = &skin.pal;
    // Never over the pane beside it: held to the strip or the manager.
    let shown = meet(at, within);
    let clip = p.clip(shown);
    r.shown = shown;
    p.frame(at, skin.radius.min(4.0), pal.page, pal.accent);
    let area = Rect::new(at.x + 6.0, at.y, (at.w - 12.0).max(0.0), at.h);
    let colors = FieldColors {
        text: pal.text,
        placeholder: pal.muted,
        selection: pal.accent,
        caret: pal.text,
    };
    r.field
        .draw(p, area, Face::Ui, 12.0, &colors, "", true, caret_on);
    // The whole box takes a press (its padding at the nearer end of the text), the text placed
    // as it was just shaped.
    r.area = Some(FieldArea::new(
        at,
        FieldHit {
            area,
            face: Face::Ui,
            size: 12.0,
            scale: p.scale,
        },
    ));
    p.restore(clip);
}

/// Where a tab's name starts in tab `r` (after the playing triangle when it plays), and the most
/// it may take before it is cut: `paint_strip`'s, and the tooltip's (D-064).
pub(super) fn tab_label(r: Rect, playing: bool, locked: bool) -> (f32, f32) {
    let x = r.x + 10.0 + if playing { 12.0 } else { 0.0 };
    let end = r.right() - 6.0 - if locked { LOCK_ROOM } else { 0.0 };
    (x, (end - x).max(0.0))
}

/// The room a lock mark takes at the end of a tab or before a manager row's count (D-080).
const LOCK_ROOM: f32 = 14.0;

/// A small padlock centred on `cx, cy`: the mark of a playlist a component has locked (D-080).
fn paint_lock(p: &mut Painter, cx: f32, cy: f32, c: Rgb) {
    p.arc(cx, cy - 1.5, 2.6, 1.3, -0.25, 0.25, c, 1.0);
    p.rbox(Rect::new(cx - 4.0, cy - 1.0, 8.0, 6.0), 1.5, c);
}

/// Where a manager row's name starts in row `r`, and the most it may take before it is cut, its
/// item count `count_w` wide at the right: `paint_list`'s, and the tooltip's (D-064).
pub(super) fn list_label(r: Rect, count_w: f32, locked: bool) -> (f32, f32) {
    let lock = if locked { LOCK_ROOM } else { 0.0 };
    (r.x + 24.0, (r.w - 24.0 - count_w - 20.0 - lock).max(0.0))
}

/// The tab strip over the playlist view, drawn as the layout's tab strips are: the active tab on
/// the page's tone with the accent under it, the hover's shade following the pointer, hairlines
/// between the others; the playing playlist marked with the accent's triangle; a playlist rows
/// would be copied to lit; a moving tab's place as an accent line.
pub(super) fn paint_strip(
    p: &mut Painter,
    strip: Rect,
    pls: &Playlists,
    v: &PlsView,
    skin: &Skin,
    m: &mut Moved,
) {
    let pal = &skin.pal;
    p.fill(
        strip,
        if skin.depth == Depth::Cards {
            pal.page
        } else {
            pal.bar
        },
    );
    let clip = p.clip(strip);
    let tabs = pls.tab_rects(strip);
    let active = pls.active();
    let hovered = match v.hover {
        Some(PlsHit::Tab(i)) => Some(i),
        _ => None,
    };
    let over = hovered.filter(|h| Some(*h) != active);
    let a = m.anim.toggle("pls-tab-hover", over.is_some(), m.mo.fade);
    let at = |f: f32| tab_between(&tabs, f);
    let shade = match over {
        Some(h) => Some(m.anim.value("pls-tab-hover-at", h as f32, m.mo.travel)),
        None => m.anim.get::<f32>("pls-tab-hover-at"),
    }
    .and_then(at);
    if let Some(r) = shade.filter(|_| a > 0.0) {
        m.anim.keep("pls-tab-hover-at");
        p.rbox_a(r, 0.0, pal.hover, a);
    }
    if let Some(i) = active
        && let Some(ind) = at(m.anim.value("pls-tab-on", i as f32, m.mo.travel))
    {
        p.fill(ind, pal.page);
        p.fill(Rect::new(ind.x, ind.bottom() - 2.0, ind.w, 2.0), pal.accent);
    }
    if let Some(r) = v.drop.and_then(|i| tabs.get(i)) {
        p.rbox_a(*r, 0.0, pal.accent, 0.16);
    }
    for (i, r) in tabs.iter().enumerate() {
        if r.right() < strip.x || r.x > strip.right() {
            continue;
        }
        let on = Some(i) == active;
        let lit = on || hovered == Some(i) || v.drop == Some(i);
        if !lit && i > 0 && Some(i - 1) != active && hovered != Some(i - 1) {
            let hair = p.px();
            p.fill(
                Rect::new(r.x, r.y + 7.0, hair, (r.h - 14.0).max(0.0)),
                pal.line,
            );
        }
        if v.renaming == Some((true, i)) {
            continue;
        }
        let Some(info) = pls.get(i) else {
            continue;
        };
        if pls.playing() == Some(i) {
            let (cx, cy) = (r.x + 13.0, r.cy());
            p.polygon(
                &[(cx - 3.0, cy - 4.0), (cx - 3.0, cy + 4.0), (cx + 4.0, cy)],
                pal.accent,
            );
        }
        let color = m.anim.value(
            ("pls-tab-text", i),
            if lit { pal.text } else { pal.muted },
            m.mo.fade_fast,
        );
        let locked = info.locks & host::PLS_LOCKED != 0;
        let (x, room) = tab_label(*r, pls.playing() == Some(i), locked);
        p.text(Face::Ui, 12.0, x, r.cy(), &info.name, color, room);
        if locked {
            paint_lock(p, r.right() - 6.0 - LOCK_ROOM / 2.0, r.cy(), color);
        }
    }
    if let Some((true, g)) = v.gap {
        let gx = playlists::held(pls.tab_gap_x(strip, g), strip.x + 1.0, strip.right() - 1.0);
        p.rbox(
            Rect::new(gx - 1.0, strip.y + 4.0, 2.0, strip.h - 8.0),
            1.0,
            pal.accent,
        );
    }
    p.restore(clip);
    let hair = p.px();
    p.fill(
        Rect::new(strip.x, strip.bottom() - hair, strip.w, hair),
        pal.line,
    );
}

/// The playlist manager: one row per playlist, its name and its item count, the active one
/// selected as the view's rows are, the playing one with the accent's triangle, the hover's
/// shade, a playlist rows would be copied to lit, a moving row's place as an accent line.
pub(super) fn paint_list(
    p: &mut Painter,
    view: Rect,
    pls: &Playlists,
    v: &PlsView,
    skin: &Skin,
    m: &mut Moved,
) {
    let pal = &skin.pal;
    p.fill(view, pal.page);
    let clip = p.clip(view);
    let rounded = skin.rows == theme::Rows::Rounded;
    let band = |r: Rect| {
        if rounded {
            Rect::new(
                r.x + 4.0,
                r.y + 1.0,
                (r.w - 8.0).max(0.0),
                (r.h - 2.0).max(0.0),
            )
        } else {
            r
        }
    };
    let radius = if rounded { skin.radius } else { 0.0 };
    let selected = if skin.prototype { 0.30 } else { 0.16 };
    for i in 0..pls.count() {
        let r = pls.row_rect(view, i);
        if r.bottom() < view.y || r.y > view.bottom() {
            continue;
        }
        let Some(info) = pls.get(i) else {
            continue;
        };
        let hover = m.anim.toggle(
            ("pls-row-hover", i),
            v.hover == Some(PlsHit::Row(i)),
            m.mo.fade,
        );
        if hover > 0.0 {
            p.rbox_a(band(r), radius, pal.hover, hover);
        }
        if pls.active() == Some(i) {
            p.rbox_a(band(r), radius, pal.accent, selected);
        }
        if v.drop == Some(i) {
            p.rbox_a(band(r), radius, pal.accent, 0.30);
        }
        if pls.playing() == Some(i) {
            let (cx, cy) = (r.x + 11.0, r.cy());
            p.polygon(
                &[(cx - 3.5, cy - 4.5), (cx - 3.5, cy + 4.5), (cx + 4.5, cy)],
                pal.accent,
            );
        }
        let count = info.items.to_string();
        let cw = p.measure(Face::Ui, 12.0, &count);
        p.text(
            Face::Ui,
            12.0,
            r.right() - 10.0 - cw,
            r.cy(),
            &count,
            pal.muted,
            f32::INFINITY,
        );
        let locked = info.locks & host::PLS_LOCKED != 0;
        if locked {
            paint_lock(
                p,
                r.right() - 10.0 - cw - 6.0 - LOCK_ROOM / 2.0,
                r.cy(),
                pal.muted,
            );
        }
        if v.renaming != Some((false, i)) {
            let (x, room) = list_label(r, cw, locked);
            p.text(Face::Ui, 13.0, x, r.cy(), &info.name, pal.text, room);
        }
    }
    if let Some((false, g)) = v.gap {
        let gy = playlists::held(pls.row_gap_y(view, g), view.y + 1.0, view.bottom() - 1.0) - 1.0;
        let w = (view.w - 8.0).max(0.0);
        p.fill(
            Rect::new(view.x + 5.0, gy, (w - 2.0).max(0.0), 2.0),
            pal.accent,
        );
        p.fill_a(Rect::new(view.x + 4.0, gy, 1.0, 2.0), pal.accent, 0.5);
        p.fill_a(
            Rect::new(view.x + 4.0 + w - 1.0, gy, 1.0, 2.0),
            pal.accent,
            0.5,
        );
    }
    p.restore(clip);
}

#[cfg(test)]
#[path = "pltabs_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "plsmenu_tests.rs"]
mod menu_tests;
