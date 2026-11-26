//! Layout Editing Mode in the window (D-022): the banner, the pane frames and name chips, the
//! drag of a pane onto another, the layout menu, undo and the keys. The tree edits themselves are
//! `layout::edit`'s; this file asks for them, records the history around them and saves.
//!
//! No timer and no host call of its own: everything here runs from the input the window already
//! delivers, so idle CPU is untouched.

use super::*;
use crate::ctxmenu::{Cascade, Entry, Level, Node as MenuNode, Pick};
use crate::layout::dock::{self, DockTarget, Handle};
use crate::layout::edit::{CATALOG, Place, Side};

/// Height of the banner above the main area, logical px.
pub const BANNER_H: f32 = 30.0;
/// How far the pointer must move from a handle's press before it is a drag, logical px.
pub const DRAG_THRESHOLD: f32 = 4.0;

const BANNER_TEXT: &str =
    "Editing layout: right-click a pane to change it, drag its name to move it";
const CONFIRM_TEXT: &str = "Reset to the default layout? Undo can bring this one back.";

// ---- the layout menu's commands ----
// The simple ones are small numbers; one that names a catalog element is `kind << 8 | index`.
pub const CMD_CUT: u32 = 1;
pub const CMD_REMOVE: u32 = 2;
pub const CMD_UNDO: u32 = 3;
pub const CMD_REDO: u32 = 4;
pub const CMD_RESET: u32 = 5;
pub const CMD_DONE: u32 = 6;
pub const CMD_PASTE_LEFT: u32 = 0x10;
pub const CMD_PASTE_RIGHT: u32 = 0x11;
pub const CMD_PASTE_ABOVE: u32 = 0x12;
pub const CMD_PASTE_BELOW: u32 = 0x13;
pub const CMD_PASTE_TAB: u32 = 0x14;
pub const KIND_REPLACE: u32 = 1;
pub const KIND_LEFT: u32 = 2;
pub const KIND_RIGHT: u32 = 3;
pub const KIND_ABOVE: u32 = 4;
pub const KIND_BELOW: u32 = 5;
pub const KIND_TAB: u32 = 6;

/// The command that puts element `index` somewhere (`kind` is one of the `KIND_`s): mdplay's own
/// catalog first, then foobar2000's elements (D-039) from `CATALOG.len()` on.
pub const fn element_cmd(kind: u32, index: usize) -> u32 {
    kind << 16 | (index as u32 & 0xFFFF)
}
/// A pane being dragged by its handle.
#[derive(Clone, Debug)]
pub struct EditDrag {
    pub element: String,
    /// Where the button went down, logical px.
    pub press: (f32, f32),
    /// The pointer has moved past the threshold: this is a drag, not a click.
    pub active: bool,
    /// What a drop here would do; None over a divider, outside, or where it changes nothing.
    pub target: Option<DockTarget>,
    /// The tab the press was on, if it was on one: a press that never becomes a drag activates it.
    pub tab: Option<TabHit>,
}

/// The banner's buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BannerBtn {
    Undo,
    Redo,
    Reset,
    Done,
    ConfirmReset,
    Cancel,
}

/// What `paint` needs of the mode, gathered before the painter borrows the bitmap.
pub struct EditView {
    pub banner: Rect,
    pub text: &'static str,
    pub buttons: Vec<(BannerBtn, Rect, &'static str, bool)>,
    pub hover: Option<BannerBtn>,
    pub pressed: Option<BannerBtn>,
    pub frames: Vec<Rect>,
    /// Each chip's rect and title, and whether it is drawn full (hovered, pressed or dragged)
    /// rather than faint.
    pub chips: Vec<(Rect, String, bool)>,
    pub preview: Option<Rect>,
}

impl App {
    // ---- entering and leaving ----

    /// Turns the mode on or off (the main menu's item).
    pub fn toggle_edit(&mut self) {
        if self.editing {
            self.leave_edit();
        } else {
            self.enter_edit();
        }
    }

    pub fn enter_edit(&mut self) {
        if self.editing {
            return;
        }
        self.close_context();
        self.menu = None;
        self.pressed = Hit::None;
        self.row_drag_cancel();
        // A file drag over the view shows no marker while the panes are edited (D-051).
        self.files_drag_leave();
        self.pls_cancel();
        self.rename_cancel();
        self.editing = true;
        // The panes of hosted elements show their names while the elements are hidden.
        self.dui.catalog();
        self.playlist_keys = false;
        self.hover_split = None;
        self.hover_tab = None;
        self.edit_chip_hover = None;
        self.relayout();
    }

    /// Leaves the mode and forgets everything it held: the menu, a drag, the confirmation, the
    /// cut element (gone, as a Remove would have it; the catalog offers it again) and the history.
    pub fn leave_edit(&mut self) {
        if !self.editing {
            return;
        }
        self.abort_split_drag();
        self.editing = false;
        self.edit_menu = None;
        self.edit_drag = None;
        self.edit_press = None;
        self.edit_hover = None;
        self.edit_chip_hover = None;
        self.confirm_reset = false;
        self.right_armed = false;
        self.clipboard = None;
        self.history.clear();
        self.hover_split = None;
        self.hover_tab = None;
        self.relayout();
    }

    /// The main area moved (the banner came or went): the playlist reads the rows it now shows.
    fn relayout(&mut self) {
        self.reload_playlist();
        self.dirty = true;
    }

    /// The area the banner takes.
    pub fn banner_rect(&self) -> Rect {
        let m = self.geom().main;
        Rect::new(m.x, m.y, m.w, BANNER_H.min(m.h))
    }

    // ---- the banner ----

    /// The banner's buttons, right to left from the edge: rect, label, and whether it acts.
    pub(super) fn banner_buttons(&self) -> Vec<(BannerBtn, Rect, &'static str, bool)> {
        let b = self.banner_rect();
        let specs: &[(BannerBtn, &'static str, f32, bool)] = if self.confirm_reset {
            &[
                (BannerBtn::ConfirmReset, "Reset", 60.0, true),
                (BannerBtn::Cancel, "Cancel", 64.0, true),
            ]
        } else {
            &[
                (BannerBtn::Undo, "Undo", 52.0, self.history.can_undo()),
                (BannerBtn::Redo, "Redo", 52.0, self.history.can_redo()),
                (BannerBtn::Reset, "Reset...", 74.0, true),
                (BannerBtn::Done, "Done", 56.0, true),
            ]
        };
        let h = BANNER_H - 8.0;
        let mut x = b.right() - 10.0;
        let mut out = Vec::new();
        for (kind, label, w, on) in specs.iter().rev() {
            x -= w;
            out.push((*kind, Rect::new(x, b.y + 4.0, *w, h), *label, *on));
            x -= 6.0;
        }
        out.reverse();
        out
    }

    /// The enabled banner button under a point.
    fn banner_button_at(&self, x: f32, y: f32) -> Option<BannerBtn> {
        if !self.editing {
            return None;
        }
        self.banner_buttons()
            .into_iter()
            .find(|(_, r, _, on)| *on && r.contains(x, y))
            .map(|(k, ..)| k)
    }

    fn run_banner(&mut self, b: BannerBtn) {
        match b {
            BannerBtn::Undo => self.edit_undo(),
            BannerBtn::Redo => self.edit_redo(),
            BannerBtn::Reset => self.confirm_reset = true,
            BannerBtn::Done => {
                self.leave_edit();
                return;
            }
            BannerBtn::ConfirmReset => {
                self.confirm_reset = false;
                self.reset_layout();
            }
            BannerBtn::Cancel => self.confirm_reset = false,
        }
        self.dirty = true;
    }

    // ---- the edits ----

    /// Applies one tree edit: the text before it goes to the history, the tree is replaced and
    /// saved. False (and nothing recorded, nothing saved) when the edit refused.
    fn apply_edit(&mut self, edit: impl FnOnce(&mut Layout) -> bool) -> bool {
        let before = self.lay.to_text();
        let mut next = self.lay.clone();
        if !edit(&mut next) {
            return false;
        }
        self.history.record(before);
        self.set_layout(next);
        self.save_layout();
        true
    }

    fn reset_layout(&mut self) {
        let next = Layout::default_layout();
        if next.to_text() == self.lay.to_text() {
            return;
        }
        let before = self.lay.to_text();
        self.history.record(before);
        self.set_layout(next);
        self.save_layout();
    }

    pub fn edit_undo(&mut self) {
        self.confirm_reset = false;
        let now = self.lay.to_text();
        if let Some(text) = self.history.undo(now)
            && let Some(tree) = Layout::parse(&text)
        {
            self.set_layout(tree);
            self.save_layout();
        }
        self.dirty = true;
    }

    pub fn edit_redo(&mut self) {
        self.confirm_reset = false;
        let now = self.lay.to_text();
        if let Some(text) = self.history.redo(now)
            && let Some(tree) = Layout::parse(&text)
        {
            self.set_layout(tree);
            self.save_layout();
        }
        self.dirty = true;
    }

    /// Runs a layout-menu command on `element`'s pane.
    pub fn edit_command(&mut self, element: &str, id: u32) {
        let place = |side| Place::Side(side);
        match id {
            CMD_CUT => {
                let el = element.to_string();
                if self.apply_edit(|l| l.remove(&el)) {
                    self.clipboard = Some(el);
                }
            }
            CMD_REMOVE => {
                self.apply_edit(|l| l.remove(element));
            }
            CMD_UNDO => self.edit_undo(),
            CMD_REDO => self.edit_redo(),
            CMD_RESET => self.confirm_reset = true,
            CMD_DONE => self.leave_edit(),
            CMD_PASTE_LEFT | CMD_PASTE_RIGHT | CMD_PASTE_ABOVE | CMD_PASTE_BELOW
            | CMD_PASTE_TAB => {
                let Some(clip) = self.clipboard.clone() else {
                    return;
                };
                let at = match id {
                    CMD_PASTE_LEFT => place(Side::Left),
                    CMD_PASTE_RIGHT => place(Side::Right),
                    CMD_PASTE_ABOVE => place(Side::Top),
                    CMD_PASTE_BELOW => place(Side::Bottom),
                    _ => Place::Tab,
                };
                if self.apply_edit(|l| l.insert(element, &clip, at)) {
                    self.clipboard = None;
                }
            }
            _ => {
                let kind = id >> 16;
                let index = (id & 0xFFFF) as usize;
                let new = match CATALOG.get(index) {
                    Some(own) => own.to_string(),
                    None => match self
                        .dui
                        .catalog_read()
                        .and_then(|c| c.get(index - CATALOG.len()))
                    {
                        Some(e) => dui::slot_id(&e.guid),
                        None => return,
                    },
                };
                let new = new.as_str();
                let at = match kind {
                    KIND_LEFT => place(Side::Left),
                    KIND_RIGHT => place(Side::Right),
                    KIND_ABOVE => place(Side::Top),
                    KIND_BELOW => place(Side::Bottom),
                    KIND_TAB => Place::Tab,
                    KIND_REPLACE => {
                        self.apply_edit(|l| l.replace(element, new));
                        return;
                    }
                    _ => return,
                };
                self.apply_edit(|l| l.insert(element, new, at));
            }
        }
        self.dirty = true;
    }

    // ---- the layout menu ----

    /// The menu for `element`'s pane, as a tree of levels.
    pub fn build_edit_menu(&self, _element: &str) -> Level {
        let free = self.lay.free_elements();
        let only = self.lay.elements().len() <= 1;
        let can_paste = self
            .clipboard
            .as_deref()
            .is_some_and(|c| !self.lay.contains(c));
        let cmd = |label: &str, hint: &str, enabled: bool, id: u32, sep: bool| MenuNode {
            label: label.to_string(),
            hint: hint.to_string(),
            enabled,
            checked: false,
            sep_before: sep,
            kind: Entry::Command(id),
        };
        let free_list = |kind: u32| Level {
            nodes: free
                .iter()
                .filter_map(|id| {
                    let index = CATALOG.iter().position(|c| c == id)?;
                    Some(cmd(
                        Slot::new(*id).title(),
                        "",
                        true,
                        element_cmd(kind, index),
                        false,
                    ))
                })
                .collect(),
        };
        let sub = |label: &str, level: Level, enabled: bool, sep: bool| MenuNode {
            label: label.to_string(),
            hint: String::new(),
            enabled,
            checked: false,
            sep_before: sep,
            kind: Entry::Sub(level),
        };
        // foobar2000's elements the tree does not show, a submenu per group, after mdplay's own.
        let theirs: Vec<(usize, &host::DuiElement)> = self
            .dui
            .catalog_read()
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .filter(|(_, e)| !self.lay.contains(&dui::slot_id(&e.guid)))
            .collect();
        let free_list = |kind: u32| {
            let mut level = free_list(kind);
            let mut groups: Vec<&str> = Vec::new();
            for (_, e) in &theirs {
                if !groups.contains(&e.group.as_str()) {
                    groups.push(&e.group);
                }
            }
            for (g, group) in groups.iter().enumerate() {
                let nodes = theirs
                    .iter()
                    .filter(|(_, e)| e.group == *group)
                    .map(|(i, e)| {
                        cmd(
                            &e.name,
                            "",
                            true,
                            element_cmd(kind, CATALOG.len() + i),
                            false,
                        )
                    })
                    .collect();
                level.nodes.push(sub(
                    group,
                    Level { nodes },
                    true,
                    g == 0 && !free.is_empty(),
                ));
            }
            level
        };
        let any_free = !free.is_empty() || !theirs.is_empty();
        let with_free =
            |label: &str, kind: u32, sep: bool| sub(label, free_list(kind), any_free, sep);
        let paste = Level {
            nodes: vec![
                cmd("Left", "", true, CMD_PASTE_LEFT, false),
                cmd("Right", "", true, CMD_PASTE_RIGHT, false),
                cmd("Above", "", true, CMD_PASTE_ABOVE, false),
                cmd("Below", "", true, CMD_PASTE_BELOW, false),
                cmd("As tab", "", true, CMD_PASTE_TAB, false),
            ],
        };
        Level {
            nodes: vec![
                with_free("Replace with", KIND_REPLACE, false),
                with_free("Split left", KIND_LEFT, false),
                with_free("Split right", KIND_RIGHT, false),
                with_free("Split above", KIND_ABOVE, false),
                with_free("Split below", KIND_BELOW, false),
                with_free("Add as tab", KIND_TAB, false),
                cmd("Cut", "", !only, CMD_CUT, true),
                sub("Paste", paste, can_paste, false),
                cmd("Remove", "", !only, CMD_REMOVE, false),
                cmd("Undo", "Ctrl+Z", self.history.can_undo(), CMD_UNDO, true),
                cmd("Redo", "Ctrl+Y", self.history.can_redo(), CMD_REDO, false),
                cmd("Reset to default layout...", "", true, CMD_RESET, false),
                cmd("Done editing", "", true, CMD_DONE, false),
            ],
        }
    }

    /// Opens the layout menu for the pane at a logical point; false when no pane is there.
    fn open_edit_menu(&mut self, x: f32, y: f32) -> bool {
        let Some(element) = self.element_at(x, y) else {
            return false;
        };
        // foobar2000's elements are listed too: read them once, now.
        self.dui.catalog();
        let level = self.build_edit_menu(&element);
        let Some(cascade) = Cascade::new(level, x, y, false).map(|c| c.with_look(self.skin.menu))
        else {
            return false;
        };
        self.edit_menu = Some((cascade, element));
        self.dirty = true;
        true
    }

    pub fn close_edit_menu(&mut self) {
        if self.edit_menu.take().is_some() {
            self.dirty = true;
        }
        self.right_armed = false;
    }

    fn run_edit_menu(&mut self, id: u32) {
        let Some((_, element)) = self.edit_menu.take() else {
            return;
        };
        self.edit_command(&element, id);
        self.dirty = true;
    }

    /// The element whose pane is under a point of the main area: a stack's active slot, or the
    /// tab's own element when the point is on a tab.
    pub fn element_at(&self, x: f32, y: f32) -> Option<String> {
        let main = self.main_rect();
        if !main.contains(x, y) {
            return None;
        }
        element_under(self.lay.root(), &self.lay.solve(main), x, y)
    }

    /// The menu is open: the pointer moved over it.
    pub(super) fn edit_menu_pointer(&mut self, x: f32, y: f32) {
        if let Some((c, _)) = &mut self.edit_menu
            && c.pointer(x, y)
        {
            self.dirty = true;
        }
    }

    pub(super) fn edit_menu_press(&mut self, x: f32, y: f32) {
        let inside = self.edit_menu.as_mut().is_some_and(|(c, _)| c.press(x, y));
        if !inside {
            self.close_edit_menu();
        }
        self.dirty = true;
    }

    pub(super) fn edit_menu_release(&mut self, x: f32, y: f32) {
        let pick = self.edit_menu.as_mut().map(|(c, _)| c.release(x, y));
        match pick {
            Some(Pick::Run(id)) => self.run_edit_menu(id),
            Some(Pick::Changed) => self.dirty = true,
            _ => {}
        }
    }

    pub(super) fn edit_menu_key(&mut self, vk: u32, mods: Mods) -> bool {
        let pick = self
            .edit_menu
            .as_mut()
            .map_or(Pick::Pass, |(c, _)| c.key(vk, mods));
        match pick {
            Pick::Run(id) => {
                self.run_edit_menu(id);
                true
            }
            Pick::Close => {
                self.close_edit_menu();
                true
            }
            // Not the menu's key (Ctrl+Z, say): it closes and the mode's own keys see it.
            Pick::Pass => {
                self.close_edit_menu();
                self.edit_key(vk, mods)
            }
            Pick::None | Pick::Changed => {
                self.dirty = true;
                true
            }
        }
    }

    pub(super) fn edit_menu_char(&mut self, ch: char) -> bool {
        let pick = self
            .edit_menu
            .as_mut()
            .map_or(Pick::None, |(c, _)| c.char_in(ch));
        match pick {
            Pick::Run(id) => {
                self.run_edit_menu(id);
                true
            }
            Pick::Close => {
                self.close_edit_menu();
                true
            }
            Pick::Pass => false,
            Pick::None | Pick::Changed => {
                self.dirty = true;
                true
            }
        }
    }

    // ---- keys ----

    /// Keys of the mode, with no menu open. True when consumed.
    pub(super) fn edit_key(&mut self, vk: u32, mods: Mods) -> bool {
        const VK_ESCAPE: u32 = 0x1B;
        const VK_Y: u32 = 0x59;
        const VK_Z: u32 = 0x5A;
        match vk {
            VK_ESCAPE => {
                if self.edit_drag.take().is_some() || self.abort_split_drag() {
                    self.dirty = true;
                } else if self.confirm_reset {
                    self.confirm_reset = false;
                    self.dirty = true;
                } else {
                    self.leave_edit();
                }
                true
            }
            VK_Z | VK_Y if mods.ctrl && !mods.alt => {
                // A drag in progress owns the tree.
                if self.edit_drag.is_none() && self.split_drag.is_none() {
                    if vk == VK_Y || mods.shift {
                        self.edit_redo();
                    } else {
                        self.edit_undo();
                    }
                }
                true
            }
            _ => false,
        }
    }

    // ---- the pointer ----

    /// The pointer moved with no drag of the mode: banner buttons light up.
    pub(super) fn edit_hover_update(&mut self, x: f32, y: f32) {
        let over = self.banner_button_at(x, y);
        if over != self.edit_hover {
            self.edit_hover = over;
            self.dirty = true;
        }
        self.edit_chip_update(x, y);
    }

    /// The chip under the pointer, if any; a repaint only when it changes (D-011).
    fn edit_chip_update(&mut self, x: f32, y: f32) {
        let main = self.main_rect();
        let over = if self.banner_rect().contains(x, y) {
            None
        } else {
            dock::handles(&self.lay, main)
                .into_iter()
                .find(|h| !h.tab && h.rect.contains(x, y))
                .map(|h| h.element)
        };
        if over != self.edit_chip_hover {
            self.edit_chip_hover = over;
            self.dirty = true;
        }
    }

    /// A left press while editing. True when the mode took it; false lets the toolbar, the seekbar
    /// or a divider have it, as they always do.
    pub(super) fn edit_mouse_down(&mut self, x: f32, y: f32) -> bool {
        match self.hit(x, y) {
            Hit::Button(_)
            | Hit::Order
            | Hit::Volume
            | Hit::Menu
            | Hit::Title(_)
            | Hit::Seek
            | Hit::Cap(_) => {
                return false;
            }
            Hit::None | Hit::Playlist => {}
        }
        let banner = self.banner_rect();
        if banner.contains(x, y) {
            self.edit_press = self.banner_button_at(x, y);
            self.dirty = true;
            return true;
        }
        let main = self.main_rect();
        if !main.contains(x, y) {
            return false;
        }
        let solved = self.lay.solve(main);
        if solved.splitter_at(x, y).is_some() {
            return false;
        }
        if let Some(element) = dock::handle_at(&self.lay, main, x, y) {
            self.edit_drag = Some(EditDrag {
                element,
                press: (x, y),
                active: false,
                target: None,
                tab: solved.tab_at(x, y),
            });
            self.hover_tab = None;
            self.dirty = true;
        }
        // Anything else in a pane is the mode's too: the playlist selects nothing.
        true
    }

    /// The pointer moved with a pane held.
    pub(super) fn edit_drag_move(&mut self, x: f32, y: f32) {
        let main = self.main_rect();
        let Some(drag) = self.edit_drag.as_mut() else {
            return;
        };
        if !drag.active {
            let (dx, dy) = (x - drag.press.0, y - drag.press.1);
            if dx.abs().max(dy.abs()) < DRAG_THRESHOLD {
                return;
            }
            drag.active = true;
            drag.tab = None;
            self.dirty = true;
        }
        let target = dock::dock_at(&self.lay, main, &drag.element, x, y);
        if target != drag.target {
            drag.target = target;
            self.dirty = true;
        }
    }

    /// The left button came up while editing, with no menu open. True when it was the mode's.
    pub(super) fn edit_mouse_up(&mut self, x: f32, y: f32) -> bool {
        if let Some(drag) = self.edit_drag.take() {
            self.dirty = true;
            if drag.active {
                if let Some(t) = drag.target {
                    let el = drag.element;
                    self.apply_edit(|l| l.move_element(&el, &t.target, t.place));
                }
            } else if let Some(tab) = drag.tab {
                self.activate_tab(&tab);
            }
            // The hover was not followed during the drag, and Windows sends no move after a
            // release in place: find the chip under the pointer here.
            self.edit_chip_update(x, y);
            return true;
        }
        if let Some(pressed) = self.edit_press.take() {
            self.dirty = true;
            if self.banner_button_at(x, y) == Some(pressed) {
                self.run_banner(pressed);
            }
            return true;
        }
        false
    }

    /// The right button went down while editing.
    pub(super) fn edit_right_down(&mut self, x: f32, y: f32) {
        if self.edit_menu.is_some() {
            let inside = self.edit_menu.as_mut().is_some_and(|(c, _)| c.press(x, y));
            if inside {
                self.dirty = true;
                return;
            }
            self.close_edit_menu();
        }
        if self.edit_drag.is_some()
            || self.split_drag.is_some()
            || self.vol_drag
            || self.seek_drag.is_some()
        {
            return;
        }
        if self.element_at(x, y).is_some() && !self.banner_rect().contains(x, y) {
            self.right_armed = true;
        }
    }

    /// The right button came up while editing: the menu choice, or the layout menu itself.
    pub(super) fn edit_right_up(&mut self, x: f32, y: f32) {
        let armed = std::mem::replace(&mut self.right_armed, false);
        if self.edit_menu.is_some() {
            self.edit_menu_release(x, y);
            return;
        }
        if armed {
            self.open_edit_menu(x, y);
        }
    }

    // ---- painting ----

    /// Everything `paint` draws for the mode, as owned data.
    pub(super) fn edit_view(&self) -> Option<EditView> {
        if !self.editing {
            return None;
        }
        let main = self.main_rect();
        let solved = self.lay.solve(main);
        let mut frames = Vec::new();
        pane_frames(self.lay.root(), &solved, &mut frames);
        let chips = dock::handles(&self.lay, main)
            .into_iter()
            .filter(|h: &Handle| !h.tab)
            .map(|h| {
                let title = dui::slot_title(&self.dui, &Slot::new(h.element.clone()));
                let full = match &self.edit_drag {
                    Some(d) => d.element == h.element,
                    None => self.edit_chip_hover.as_deref() == Some(h.element.as_str()),
                };
                (h.rect, title, full)
            })
            .collect();
        let preview = self
            .edit_drag
            .as_ref()
            .filter(|d| d.active)
            .and_then(|d| d.target.as_ref())
            .map(|t| t.preview);
        Some(EditView {
            banner: self.banner_rect(),
            text: if self.confirm_reset {
                CONFIRM_TEXT
            } else {
                BANNER_TEXT
            },
            buttons: self.banner_buttons(),
            hover: self.edit_hover,
            pressed: self.edit_press,
            frames,
            chips,
            preview,
        })
    }

    /// The level `k` of the layout menu, for the tests and shots.
    #[cfg(test)]
    pub fn edit_cascade(&self) -> &Cascade {
        &self.edit_menu.as_ref().expect("the layout menu is open").0
    }
}

/// The element whose pane holds a point.
fn element_under(node: &Node, s: &Solved, x: f32, y: f32) -> Option<String> {
    match (node, &s.kind) {
        (Node::Slot(slot), SolvedKind::Slot) => s.rect.contains(x, y).then(|| slot.element.clone()),
        (
            Node::Tabs(t),
            SolvedKind::Tabs {
                strip,
                tabs,
                active,
                ..
            },
        ) => {
            if !s.rect.contains(x, y) {
                return None;
            }
            if strip.contains(x, y)
                && let Some(i) = tabs.iter().position(|r| r.contains(x, y))
            {
                return t.children.get(i).map(|c| c.element.clone());
            }
            t.children.get(*active).map(|c| c.element.clone())
        }
        (Node::Split(sp), SolvedKind::Split { children, .. }) => sp
            .children
            .iter()
            .zip(children.iter())
            .find_map(|(c, sc)| element_under(c, sc, x, y)),
        _ => None,
    }
}

/// The rect of every pane: a plain slot, or a whole tab stack.
fn pane_frames(node: &Node, s: &Solved, out: &mut Vec<Rect>) {
    match (node, &s.kind) {
        (Node::Slot(_), SolvedKind::Slot) | (Node::Tabs(_), SolvedKind::Tabs { .. }) => {
            out.push(s.rect)
        }
        (Node::Split(sp), SolvedKind::Split { children, .. }) => {
            for (c, sc) in sp.children.iter().zip(children.iter()) {
                pane_frames(c, sc, out);
            }
        }
        _ => {}
    }
}

/// A border of `w` logical px inside `r`.
fn stroke(p: &mut Painter, r: Rect, w: f32, c: Rgb) {
    if r.w <= 2.0 * w || r.h <= 2.0 * w {
        p.fill(r, c);
        return;
    }
    p.fill(Rect::new(r.x, r.y, r.w, w), c);
    p.fill(Rect::new(r.x, r.bottom() - w, r.w, w), c);
    p.fill(Rect::new(r.x, r.y + w, w, r.h - 2.0 * w), c);
    p.fill(Rect::new(r.right() - w, r.y + w, w, r.h - 2.0 * w), c);
}

/// A faint chip's background alpha, and its outline's.
const CHIP_FAINT_BG: f32 = 0.35;
const CHIP_FAINT_LINE: f32 = 0.45;

/// A border of `w` logical px inside `r`, its corners rounded to `radius` (the card's, with
/// Cards): rings one device pixel wide, each inside the last.
fn round_stroke(p: &mut Painter, r: Rect, radius: f32, w: f32, c: Rgb) {
    let px = p.px();
    let n = (w / px).round().max(1.0) as i32;
    for k in 0..n {
        let d = k as f32 * px;
        p.outline(r.inset(d), (radius - d).max(0.0), c);
    }
}

/// The frames, chips and preview over the panes, then the banner. `round` is the panes'
/// corner radius: 0 for square panes, the card's with Cards, which the frames follow.
pub(super) fn paint_edit(p: &mut Painter, v: &EditView, pal: &Palette, round: f32) {
    for f in &v.frames {
        if round > 0.0 {
            round_stroke(p, f.inset(1.0), (round - 1.0).max(0.0), 2.0, pal.accent);
        } else {
            stroke(p, f.inset(1.0), 2.0, pal.accent);
        }
    }
    for (r, title, full) in &v.chips {
        if *full {
            p.frame(*r, 4.0, pal.bar, pal.accent);
        } else {
            // Faint: the pane reads through it. The fill is rounded like the full chip's; the
            // outline is straight strips between the corners (no alpha ring in the painter).
            p.rbox_a(*r, 4.0, pal.bar, CHIP_FAINT_BG);
            let (w, k) = (p.px(), 4.0);
            let a = CHIP_FAINT_LINE;
            p.fill_a(Rect::new(r.x + k, r.y, r.w - 2.0 * k, w), pal.accent, a);
            p.fill_a(
                Rect::new(r.x + k, r.bottom() - w, r.w - 2.0 * k, w),
                pal.accent,
                a,
            );
            p.fill_a(Rect::new(r.x, r.y + k, w, r.h - 2.0 * k), pal.accent, a);
            p.fill_a(
                Rect::new(r.right() - w, r.y + k, w, r.h - 2.0 * k),
                pal.accent,
                a,
            );
        }
        // The grip: two columns of three dots.
        for col in 0..2 {
            for row in 0..3 {
                let (x, y) = (
                    r.x + 7.0 + col as f32 * 4.0,
                    r.cy() - 5.0 + row as f32 * 4.0,
                );
                p.rbox(Rect::new(x, y, 2.0, 2.0), 1.0, pal.muted);
            }
        }
        p.text(
            Face::Ui,
            12.0,
            r.x + 20.0,
            r.cy(),
            title,
            if *full { pal.text } else { pal.muted },
            (r.w - 26.0).max(0.0),
        );
    }
    if let Some(r) = v.preview {
        if round > 0.0 {
            // Over cards the preview takes their corners: a half or a whole pane shares them.
            p.rbox_a(r, round, pal.accent, 0.28);
            round_stroke(p, r, round, 2.0, pal.accent);
        } else {
            p.fill_a(r, pal.accent, 0.28);
            stroke(p, r, 2.0, pal.accent);
        }
    }

    let b = v.banner;
    p.fill(b, pal.bar);
    p.fill_a(b, pal.accent, 0.16);
    p.fill(Rect::new(b.x, b.bottom() - p.px(), b.w, p.px()), pal.line);
    let left = v.buttons.first().map_or(b.right(), |(_, r, ..)| r.x);
    p.text(
        Face::Ui,
        12.0,
        b.x + 12.0,
        b.cy(),
        v.text,
        pal.text,
        (left - b.x - 24.0).max(0.0),
    );
    for (kind, r, label, on) in &v.buttons {
        if *on {
            if v.pressed == Some(*kind) && v.hover == Some(*kind) {
                p.rbox(*r, 6.0, pal.press);
            } else if v.hover == Some(*kind) {
                p.rbox(*r, 6.0, pal.hover);
            }
        }
        let col = if *on {
            pal.text
        } else {
            mix(pal.text, pal.bar, 0.65)
        };
        p.text_center(Face::Ui, 12.0, *r, label, col);
    }
}
