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
pub(super) const NO_POINTER: (f32, f32) = (-1.0e6, -1.0e6);
const CHIP_FONT: f32 = 12.0;
const CHIP_PAD: f32 = 7.0;
const CHIP_TEXT_X: f32 = CHIP_PAD + 7.0 + CHIP_PAD;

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
/// Names the tab holding the pane (D-103), or gives it mdplay's name back.
pub const CMD_RENAME_TAB: u32 = 0x15;
pub const CMD_TAB_DEFAULT_NAME: u32 = 0x16;
/// Lets the window's backdrop through a hosted element, or not (D-268).
pub const CMD_BACKDROP: u32 = 0x17;
/// The playlist's "Group by" item `k` of `Grouping::ALL` is `CMD_GROUP + k` (D-058).
pub const CMD_GROUP: u32 = 0x40;
/// The playlist's "Hide tabs with one playlist" (D-132).
pub const CMD_SINGLE_TAB: u32 = 0x130;
pub const KIND_REPLACE: u32 = 1;
pub const KIND_LEFT: u32 = 2;
pub const KIND_RIGHT: u32 = 3;
pub const KIND_ABOVE: u32 = 4;
pub const KIND_BELOW: u32 = 5;
pub const KIND_TAB: u32 = 6;
/// The tab that is this pane alone splits, the new element beside it inside the tab (D-100).
pub const KIND_IN_TAB_LEFT: u32 = 11;
pub const KIND_IN_TAB_RIGHT: u32 = 12;
pub const KIND_IN_TAB_ABOVE: u32 = 13;
pub const KIND_IN_TAB_BELOW: u32 = 14;

/// The command that puts element `index` somewhere (`kind` is one of the `KIND_`s): mdplay's own
/// catalog first, then foobar2000's elements (D-039) from `CATALOG.len()` on.
pub const fn element_cmd(kind: u32, index: usize) -> u32 {
    kind << 16 | (index as u32 & 0xFFFF)
}
/// The "Group by" submenu: every preset, the one in use checked, each run as `base + k`.
pub(super) fn grouping_menu(now: crate::playlist::view::Grouping, base: u32) -> Level {
    Level {
        nodes: crate::playlist::view::Grouping::ALL
            .iter()
            .enumerate()
            .map(|(k, g)| MenuNode {
                label: g.label().to_string(),
                hint: String::new(),
                enabled: true,
                checked: *g == now,
                // One grouping of several: the radio dot (D-063).
                radio: true,
                danger: false,

                sep_before: k == 1,
                access: None,
                kind: Entry::Command(base + k as u32),
            })
            .collect(),
    }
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
    /// The saved layouts' menu (D-070).
    Layouts,
    /// A saved layout's name or deletion asked for: yes.
    Accept,
    Undo,
    Redo,
    Reset,
    Done,
    ConfirmReset,
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChipState {
    Rest,
    Hover,
    Held,
}

/// What `paint` needs of the mode, gathered before the painter borrows the bitmap.
pub struct EditView {
    pub banner: Rect,
    pub text: String,
    pub buttons: Vec<(BannerBtn, Rect, &'static str, bool)>,
    pub hover: Option<BannerBtn>,
    pub pressed: Option<BannerBtn>,
    pub frames: Vec<Rect>,
    pub chips: Vec<(Rect, String, ChipState)>,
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
        self.close_edit_menu();
        self.menu = None;
        self.pressed = Hit::None;
        self.row_drag_cancel();
        // A file drag over the view shows no marker while the panes are edited (D-051).
        self.files_drag_leave();
        self.pls_cancel();
        self.rename_cancel();
        self.editing = true;
        self.layouts_forget();
        self.measure_playlist_chip();
        // The panes of hosted elements show their names while the elements are hidden.
        self.dui.catalog();
        self.playlist_keys = false;
        self.hover_split = None;
        self.hover_tab = None;
        self.edit_chip_hover = None;
        self.relayout();
        // The chip takes the strip's start: the active tab may have been pushed off its end.
        self.reveal_active_tab();
        // The pointer did not move to enter the mode: a chip under it lights at once.
        self.edit_chip_refresh();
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
        self.edit_tab = None;
        self.edit_drag = None;
        self.edit_press = None;
        self.edit_hover = None;
        self.edit_chip_hover = None;
        self.confirm_reset = false;
        self.layouts_forget();
        self.right_armed = false;
        self.clipboard = None;
        self.history.clear();
        // No undo can bring a deleted instance back now: its saved settings go (D-106).
        self.dui_prune();
        self.hover_split = None;
        self.hover_tab = None;
        self.relayout();
    }

    /// The viewport moved, not its scroll offset: read the new visible range from the same top.
    fn relayout(&mut self) {
        self.reload_playlist();
        self.dirty = true;
    }

    /// Raw element rect, and whether it uses a chip band instead of layout tab handles.
    pub(super) fn edit_element(&self, element: &str) -> Option<(Rect, bool)> {
        let r = self.lay.element_rect(self.main_rect(), element)?;
        Some((r, self.editing && self.lay.stack_of(element).is_none()))
    }

    /// The fixed title's width is also used by playlist-tab hit testing, before the next paint.
    pub(super) fn measure_playlist_chip(&mut self) {
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        self.edit_playlist_width = chip_width(&mut p, Slot::new(crate::playlist::ELEMENT).title());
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
        let accept = self.layouts_accept_label();
        let asked;
        let specs: &[(BannerBtn, &'static str, f32, bool)] = if let Some(label) = accept {
            asked = [
                (BannerBtn::Accept, label, 70.0, true),
                (BannerBtn::Cancel, "Cancel", 64.0, true),
            ];
            &asked
        } else if self.confirm_reset {
            &[
                (BannerBtn::ConfirmReset, "Reset", 60.0, true),
                (BannerBtn::Cancel, "Cancel", 64.0, true),
            ]
        } else {
            &[
                (BannerBtn::Layouts, "Layouts", 72.0, true),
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

    pub(super) fn run_banner(&mut self, b: BannerBtn) {
        match b {
            BannerBtn::Layouts => self.open_layouts_menu(),
            BannerBtn::Accept => self.layouts_accept(),
            BannerBtn::Undo => self.edit_undo(),
            BannerBtn::Redo => self.edit_redo(),
            BannerBtn::Reset => self.ask_reset(),
            BannerBtn::Done => {
                self.leave_edit();
                return;
            }
            BannerBtn::ConfirmReset => {
                self.confirm_reset = false;
                self.reset_layout();
            }
            BannerBtn::Cancel => {
                self.confirm_reset = false;
                self.layouts_cancel();
            }
        }
        self.dirty = true;
    }

    /// Asks whether to reset in the banner: a saved layout's question open there goes first
    /// (D-070), so the banner asks one thing.
    fn ask_reset(&mut self) {
        self.layouts_cancel();
        self.confirm_reset = true;
    }

    // ---- the edits ----

    /// Applies one tree edit: the text before it goes to the history, the tree is replaced and
    /// saved. False (and nothing recorded, nothing saved) when the edit refused.
    pub(super) fn apply_edit(&mut self, edit: impl FnOnce(&mut Layout) -> bool) -> bool {
        let before = self.lay.to_text();
        let mut next = self.lay.clone();
        if !edit(&mut next) {
            return false;
        }
        self.lays.note = None;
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
        self.lays.note = None;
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
        self.lays.note = None;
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
        // The saved layouts', the panes' and the lock's (D-070 to D-072).
        if self.layouts_command(id) {
            return;
        }
        let place = |side| Place::Side(side);
        match id {
            CMD_CUT => {
                let el = element.to_string();
                let backdrop = self.lay.backdrop_of(&el);
                if self.apply_edit(|l| l.remove(&el)) {
                    self.clipboard = Some(el);
                    self.clip_backdrop = backdrop;
                }
            }
            CMD_REMOVE => {
                self.apply_edit(|l| l.remove(element));
            }
            CMD_UNDO => self.edit_undo(),
            CMD_REDO => self.edit_redo(),
            // The playlist view's own choice, not the layout's: no step is recorded for it.
            CMD_GROUP..0x50 => {
                if let Some(g) = crate::playlist::view::Grouping::ALL.get((id - CMD_GROUP) as usize)
                {
                    self.set_grouping(*g);
                }
            }
            // The view's choice too (D-132).
            CMD_SINGLE_TAB => self.set_hide_single_tab(!self.playlists.hides_single()),
            CMD_RESET => self.ask_reset(),
            CMD_DONE => self.leave_edit(),
            id if super::panes::is_pane_cmd(id) => {
                self.pane_command(id);
                return;
            }
            CMD_RENAME_TAB => {
                if let Some((path, i)) = self.menu_tab(element) {
                    self.ask_tab_name(path, i);
                }
                return;
            }
            CMD_TAB_DEFAULT_NAME => {
                if let Some((path, i)) = self.menu_tab(element) {
                    self.apply_edit(|l| l.set_tab_name_at(&path, i, None));
                }
            }
            CMD_BACKDROP => {
                let on = !dui::takes_glass(&self.lay, element);
                let choice = (!on).then_some(false);
                self.apply_edit(|l| l.set_backdrop(element, choice));
            }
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
                let backdrop = self.clip_backdrop;
                let paste = |l: &mut Layout| {
                    let pasted = l.insert(element, &clip, at);
                    if pasted {
                        l.set_backdrop(&clip, backdrop);
                    }
                    pasted
                };
                if self.apply_edit(paste) {
                    self.clipboard = None;
                }
            }
            _ => {
                let kind = id >> 16;
                let index = (id & 0xFFFF) as usize;
                let base = match CATALOG.get(index) {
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
                // A hosted or empty element already in the tree gets another instance (D-101,
                // D-104); there is one of each of mdplay's own.
                let new = if base == crate::layout::edit::EMPTY || dui::guid_of(&base).is_some() {
                    match self.lay.fresh_id(&base) {
                        Some(id) => id,
                        None => return,
                    }
                } else {
                    base
                };
                let new = new.as_str();
                // A new instance starts from its element's default, not from what one of its
                // number deleted before it saved (D-106).
                self.dui.new_instance(new);
                let in_tab = match kind {
                    KIND_IN_TAB_LEFT => Some(Side::Left),
                    KIND_IN_TAB_RIGHT => Some(Side::Right),
                    KIND_IN_TAB_ABOVE => Some(Side::Top),
                    KIND_IN_TAB_BELOW => Some(Side::Bottom),
                    _ => None,
                };
                if let Some(side) = in_tab {
                    self.apply_edit(|l| l.insert_in_tab(element, new, side));
                    self.dirty = true;
                    return;
                }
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
    pub fn build_edit_menu(&self, element: &str) -> Level {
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
            radio: false,
            danger: false,

            sep_before: sep,
            access: None,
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
            radio: false,
            danger: false,

            sep_before: sep,
            access: None,
            kind: Entry::Sub(level),
        };
        // foobar2000's elements, a submenu per group, after mdplay's own. One already in the tree
        // is added as another instance (D-101), so every one is listed while one is left.
        let theirs: Vec<(usize, &host::DuiElement)> = self
            .dui
            .catalog_read()
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .filter(|(_, e)| self.lay.fresh_id(&dui::slot_id(&e.guid)).is_some())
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
        let mut nodes = vec![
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
        ];
        // The playlist's pane also chooses its grouping, as its header's menu does (D-058).
        if element == playlist::ELEMENT {
            let group = grouping_menu(self.playlist.grouping(), CMD_GROUP);
            nodes.insert(9, sub("Group by", group, true, true));
            nodes.insert(
                10,
                MenuNode {
                    checked: self.playlists.hides_single(),
                    ..cmd(
                        "Hide tabs with one playlist",
                        "",
                        true,
                        CMD_SINGLE_TAB,
                        false,
                    )
                },
            );
        }
        // The pane's own settings (D-076): before the history.
        let at = nodes.len() - 4;
        nodes.splice(at..at, self.pane_menu_nodes(element));
        // A hosted element's: only the backdrop over the whole window reaches the panes, and not
        // one the Look makes solid (D-268) or an element whose window stays opaque (D-269).
        if dui::guid_of(element).is_some() {
            let reaches = self.look.reach == Reach::Window
                && self.look.backdrop != mdshared_app::backdrop::Backdrop::Off
                && self.hosted_veil(element) != 255
                && !self.dui.is_solid(element);
            nodes.insert(
                at,
                MenuNode {
                    checked: dui::takes_glass(&self.lay, element),
                    ..cmd("Show backdrop", "", reaches, CMD_BACKDROP, true)
                },
            );
        }
        // A pane that is a tab's whole content can be split inside the tab (D-100), and a pane
        // in a tab names the tab (D-103).
        let mut tab_rows = Vec::new();
        if self.lay.stack_of(element).is_some() {
            let sides = Level {
                nodes: vec![
                    with_free("Left", KIND_IN_TAB_LEFT, false),
                    with_free("Right", KIND_IN_TAB_RIGHT, false),
                    with_free("Above", KIND_IN_TAB_ABOVE, false),
                    with_free("Below", KIND_IN_TAB_BELOW, false),
                ],
            };
            tab_rows.push(sub("Split inside the tab", sides, any_free, false));
        }
        if let Some((path, i)) = self.menu_tab(element) {
            tab_rows.push(cmd("Rename tab...", "", true, CMD_RENAME_TAB, false));
            tab_rows.push(cmd(
                "Default tab name",
                "",
                self.lay.tab_name_at(&path, i).is_some(),
                CMD_TAB_DEFAULT_NAME,
                false,
            ));
        }
        if let Some(cut) = nodes.iter().position(|n| n.label == "Cut") {
            nodes.splice(cut..cut, tab_rows);
        }
        Level { nodes }
    }

    /// The tab a tab command names (D-103): the one the menu was opened on, else the innermost
    /// tab holding `element`. Its stack's path in the whole tree and its index.
    pub(super) fn menu_tab(&self, element: &str) -> Option<(Vec<usize>, usize)> {
        self.edit_tab
            .clone()
            .filter(|(path, i)| {
                matches!(crate::layout::node_at(self.lay.full(), path),
                    Some(Node::Tabs(t)) if *i < t.children.len())
            })
            .or_else(|| self.lay.innermost_tab(element))
    }

    /// Opens the layout menu for the pane at a logical point; false when no pane is there.
    fn open_edit_menu(&mut self, x: f32, y: f32) -> bool {
        let Some(element) = self.element_at(x, y) else {
            return false;
        };
        // foobar2000's elements are listed too: read them once, now.
        self.dui.catalog();
        // On a tab strip, the tab commands name the tab clicked, which may hold a whole
        // sub-layout (D-100, D-103); elsewhere the pane's innermost tab.
        self.edit_tab = self.tab_at(x, y).and_then(|h| self.lay.tab_full(&h));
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
        self.edit_tab = None;
        if self.edit_menu.take().is_some() {
            self.dirty = true;
            // The hover was held while the menu was open: find it again where the pointer is.
            self.edit_chip_refresh();
        }
        self.right_armed = false;
    }

    fn run_edit_menu(&mut self, id: u32) {
        let Some((_, element)) = self.edit_menu.take() else {
            return;
        };
        self.edit_command(&element, id);
        self.edit_tab = None;
        // A command refused or changing nothing moved no pane: the hover is found here all the
        // same, as the menu is gone.
        self.edit_chip_refresh();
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
            // Not the menu's key (Ctrl+Z, say): it closes and the mode's own keys see it. Out of
            // the mode (the main menu's Panes), it closes and the key goes on.
            Pick::Pass => {
                self.close_edit_menu();
                self.editing && self.edit_key(vk, mods)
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
                if self.edit_drag.take().is_some() {
                    // The pane was let go where the pointer still is: its chip is lit again.
                    self.edit_chip_refresh();
                    self.dirty = true;
                } else if self.abort_split_drag() {
                    // The divider went back, and the hover with it.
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
        self.edit_chip_refresh();
    }

    /// Finds the chip under the pointer's last place, and repaints only when it changes (D-011).
    /// Called on a move, at a release, after a drag ends or is abandoned, on entering the mode
    /// and whenever the panes move under a still pointer: an edit, an undo or redo, a resize
    /// (D-055). While a pane, a divider, the volume, the seek bar or the scrollbar is held, or
    /// a dialog is open, no chip is lit: the release finds it again. While the layout menu is
    /// open the hover is held as it was, and closing the menu, however, finds it again.
    pub(super) fn edit_chip_refresh(&mut self) {
        if !self.editing || self.edit_menu.is_some() {
            return;
        }
        let (x, y) = self.last_pointer;
        let over = if self.edit_pointer_modal()
            || self.edit_drag.is_some()
            || self.split_drag.is_some()
            || self.vol_drag
            || self.seek_drag.is_some()
            || self.playlist.scrollbar_held()
            || !self.main_rect().contains(x, y)
        {
            None
        } else {
            self.edit_handles()
                .into_iter()
                .find(|(h, _)| !h.tab && h.rect.contains(x, y))
                .map(|(h, _)| h.element)
        };
        if over != self.edit_chip_hover {
            self.edit_chip_hover = over;
            self.dirty = true;
        }
    }

    /// Identical geometry for input and paint: measure the visible names with the window's font.
    pub(super) fn edit_handles(&mut self) -> Vec<(Handle, String)> {
        let handles = dock::handles(&self.lay, self.main_rect());
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        handles
            .into_iter()
            .map(|mut h| {
                let title = if h.tab {
                    String::new()
                } else {
                    let title = dui::slot_title(&self.dui, &Slot::new(h.element.clone()));
                    let width = if h.element == crate::playlist::ELEMENT {
                        self.edit_playlist_width
                    } else {
                        chip_width(&mut p, &title)
                    };
                    h.rect.w = h.rect.w.min(width);
                    title
                };
                (h, title)
            })
            .collect()
    }

    /// A left press while editing. True when the mode took it; false lets the toolbar, the seekbar
    /// or a divider have it, as they always do.
    pub(super) fn edit_mouse_down(&mut self, x: f32, y: f32, mods: Mods) -> bool {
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
        // A saved layout's name being typed takes a press in its field (D-070).
        if self.name_press(x, y, mods) {
            return true;
        }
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
        if let Some((h, _)) = self
            .edit_handles()
            .into_iter()
            .find(|(h, _)| h.rect.contains(x, y))
        {
            self.edit_drag = Some(EditDrag {
                element: h.element,
                press: (x, y),
                active: false,
                target: None,
                tab: solved.tab_at(x, y),
            });
            self.hover_tab = None;
            self.dirty = true;
            return true;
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
    pub(super) fn edit_view(&mut self) -> Option<EditView> {
        if !self.editing {
            return None;
        }
        let main = self.main_rect();
        let solved = self.lay.solve(main);
        let mut frames = Vec::new();
        pane_frames(self.lay.root(), &solved, &mut frames);
        let chips = self
            .edit_handles()
            .into_iter()
            .filter(|(h, _)| !h.tab)
            .map(|(h, title)| (h.rect, title, self.edit_chip_state(&h.element)))
            .collect();
        let preview = self
            .edit_drag
            .as_ref()
            .filter(|d| d.active)
            .and_then(|d| d.target.as_ref())
            .map(|t| t.preview);
        Some(EditView {
            banner: self.banner_rect(),
            text: match self.layouts_line() {
                Some(line) => line,
                None if self.confirm_reset => CONFIRM_TEXT.to_string(),
                None => BANNER_TEXT.to_string(),
            },
            buttons: self.banner_buttons(),
            hover: self.edit_hover,
            pressed: self.edit_press,
            frames,
            chips,
            preview,
        })
    }

    pub(super) fn edit_chip_state(&self, element: &str) -> ChipState {
        if self.edit_pointer_modal() {
            return ChipState::Rest;
        }
        match &self.edit_drag {
            Some(d) if d.element == element => ChipState::Held,
            None if self.edit_chip_hover.as_deref() == Some(element) => ChipState::Hover,
            _ => ChipState::Rest,
        }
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
                inner,
                ..
            },
        ) => {
            if !s.rect.contains(x, y) {
                return None;
            }
            // A tab holding a sub-layout stands for its first element (D-100).
            if strip.contains(x, y)
                && let Some(i) = tabs.iter().position(|r| r.contains(x, y))
            {
                return t.children.get(i)?.first_element().map(str::to_string);
            }
            let c = t.children.get(*active)?;
            match c.element() {
                Some(e) => Some(e.to_string()),
                None => element_under(&c.node, inner, x, y),
            }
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
        (Node::Slot(_), SolvedKind::Slot) => out.push(s.rect),
        // A stack showing a sub-layout (D-100): its panes have their own frames.
        (Node::Tabs(t), SolvedKind::Tabs { active, inner, .. }) => match t.children.get(*active) {
            Some(c) if c.element().is_none() => pane_frames(&c.node, inner, out),
            _ => out.push(s.rect),
        },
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

pub(super) fn chip_width(p: &mut Painter, title: &str) -> f32 {
    CHIP_TEXT_X + p.measure(Face::Ui, CHIP_FONT, title).ceil() + CHIP_PAD
}

fn paint_chip(p: &mut Painter, r: Rect, title: &str, state: ChipState, pal: &Palette, radius: f32) {
    let (fill, ink) = match state {
        ChipState::Rest => (pal.press, pal.muted),
        ChipState::Hover => (mix(pal.press, pal.accent, 0.18), pal.text),
        ChipState::Held => (pal.accent, pal.on_accent),
    };
    p.rbox(r, radius, fill);
    // Draw dots, not a glyph; start the name a full pad after the grip.
    for col in 0..2 {
        for row in 0..3 {
            let x = r.x + CHIP_PAD + col as f32 * 4.0;
            let y = r.cy() - 5.5 + row as f32 * 4.0;
            p.rbox(Rect::new(x, y, 3.0, 3.0), 1.5, ink);
        }
    }
    let clip = p.clip(Rect::new(
        r.x + CHIP_TEXT_X,
        r.y,
        (r.w - CHIP_TEXT_X - CHIP_PAD).max(0.0),
        r.h,
    ));
    p.text(
        Face::Ui,
        CHIP_FONT,
        r.x + CHIP_TEXT_X,
        r.cy(),
        title,
        ink,
        (r.w - CHIP_TEXT_X - CHIP_PAD).max(0.0),
    );
    p.restore(clip);
}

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
pub(super) fn paint_edit(p: &mut Painter, v: &EditView, pal: &Palette, round: f32, radius: f32) {
    for f in &v.frames {
        if round > 0.0 {
            round_stroke(p, f.inset(1.0), (round - 1.0).max(0.0), 2.0, pal.accent);
        } else {
            stroke(p, f.inset(1.0), 2.0, pal.accent);
        }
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

    // Labels stay legible even over the drop preview.
    for (r, title, state) in &v.chips {
        paint_chip(p, *r, title, *state, pal, radius);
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
        &v.text,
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
