//! Saved layouts, a layout file, hidden panes and locked dividers in the window (D-070 to
//! D-072). The list and the tree's options are `layout::presets`' and `layout`'s; this file
//! builds their menus, asks for a name or a confirmation in Layout Editing Mode's banner, and
//! saves.
//!
//! The saved layouts are switched, saved, renamed, deleted, exported and imported in Layout
//! Editing Mode, from its banner's Layouts button, where a switch or an import is one undo step. A pane is hidden or shown, and the dividers locked, from
//! the main menu's Panes at any time; in the mode that too is an undo step.
//!
//! No timer and no host call at rest: the list is read once at start and written only when it
//! changes; nothing here runs without input.

use super::*;
use crate::ctxmenu::{Cascade, Entry, Level, Node as MenuNode};
use crate::layout::presets::{self, Presets, Refused};
use mdshared_ui::keys::KeyName;
use mdshared_ui::textfield::{EditLabels, FieldArea, FieldColors, FieldHit, FieldInput, TextField};

// ---- the commands, in the layout menu's numbering (`edit::element_cmd`) ----
pub const CMD_SAVE_AS: u32 = 0x20;
pub const CMD_EXPORT: u32 = 0x21;
pub const CMD_IMPORT: u32 = 0x22;
pub const CMD_LOCK: u32 = 0x23;
/// Switches to saved layout `index`.
pub const KIND_USE: u32 = 7;
pub const KIND_RENAME: u32 = 8;
pub const KIND_DELETE: u32 = 9;
/// Hides or shows the tree's element `index` (`Layout::elements`' order).
pub const KIND_PANE: u32 = 10;

/// The widest the name field is drawn, logical px.
const FIELD_W: f32 = 240.0;

/// What the banner asks while a saved layout is named or deleted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ask {
    /// A name for the layout as it is (`None`), or a new name for saved layout `Some(old)`.
    Name(Option<String>),
    /// Whether to delete the saved layout of that name.
    Delete(String),
    /// A name for tab `.1` of the stack at path `.0` of the whole tree (D-103).
    TabName(Vec<usize>, usize),
}

/// The name typed in the banner: the shared field, wired whole (`FieldInput`).
pub struct NameField {
    field: TextField,
    pub(super) input: FieldInput,
    /// The box and its text area as last drawn, for the pointer; `None` before the first paint.
    area: Option<FieldArea>,
}

/// The window's part of the saved layouts.
#[derive(Default)]
pub struct Layouts {
    pub presets: Presets,
    pub ask: Option<Ask>,
    pub field: Option<NameField>,
    /// What the banner says in place of its usual line until the next change: a refusal, a
    /// file written.
    pub note: Option<String>,
}

impl Layouts {
    /// The list as foobar2000 stores it: one bounded read and parse at start.
    pub fn load() -> Layouts {
        Layouts {
            presets: Presets::parse_or_empty(&host::layout_presets_get()),
            ..Layouts::default()
        }
    }
}

fn quoted(name: &str) -> String {
    format!("\u{201c}{name}\u{201d}")
}

/// A row of the layout's menus, its label as it reads (the cascade escapes a name's `&`).
fn cmd(label: &str, enabled: bool, checked: bool, id: u32, sep: bool) -> MenuNode {
    MenuNode {
        label: label.to_string(),
        hint: String::new(),
        enabled,
        checked,
        // A toggle's check (a pane shown, Lock dividers); a saved layout's row sets its own.
        radio: false,
        danger: false,

        sep_before: sep,
        access: None,
        kind: Entry::Command(id),
    }
}

fn sub(label: &str, level: Level, enabled: bool, sep: bool) -> MenuNode {
    MenuNode {
        label: label.to_string(),
        hint: String::new(),
        enabled,
        checked: false,
        radio: false,
        danger: false,

        sep_before: sep,
        access: None,
        kind: Entry::Sub(level),
    }
}

impl App {
    // ---- the menus ----

    /// The panes' menu: one row per element of the tree, checked while it shows, then the lock.
    /// The last pane shown cannot be hidden.
    pub(super) fn panes_level(&self) -> Level {
        let shown = self.lay.shown_elements().len();
        let mut nodes: Vec<MenuNode> = self
            .lay
            .elements()
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let on = !self.lay.is_hidden(e);
                let title = dui::slot_title(&self.dui, &Slot::new(e.clone()));
                cmd(
                    &title,
                    !on || shown > 1,
                    on,
                    edit::element_cmd(KIND_PANE, i),
                    false,
                )
            })
            .collect();
        nodes.push(cmd(
            "Lock dividers",
            true,
            self.lay.locked(),
            CMD_LOCK,
            true,
        ));
        Level { nodes }
    }

    /// The saved layouts' menu: each one (checked when the layout is it), then what is done with
    /// them, the layout file and the panes.
    pub(super) fn layouts_level(&self) -> Level {
        let p = &self.lays.presets;
        let current = p.matching(&self.lay);
        let mut nodes: Vec<MenuNode> = p
            .names()
            .iter()
            .enumerate()
            .map(|(i, n)| {
                // One saved layout of several is the current one: the radio dot (D-063).
                MenuNode {
                    radio: true,
                    ..cmd(
                        n,
                        true,
                        current == Some(i),
                        edit::element_cmd(KIND_USE, i),
                        false,
                    )
                }
            })
            .collect();
        if nodes.is_empty() {
            nodes.push(cmd("No saved layouts", false, false, 0, false));
        }
        let each = |kind: u32| Level {
            nodes: p
                .names()
                .iter()
                .enumerate()
                .map(|(i, n)| cmd(n, true, false, edit::element_cmd(kind, i), false))
                .collect(),
        };
        let any = !p.is_empty();
        nodes.push(cmd("Save as...", true, false, CMD_SAVE_AS, true));
        nodes.push(sub("Rename", each(KIND_RENAME), any, false));
        nodes.push(sub("Delete", each(KIND_DELETE), any, false));
        nodes.push(cmd("Export...", true, false, CMD_EXPORT, true));
        nodes.push(cmd("Import...", true, false, CMD_IMPORT, false));
        nodes.push(sub("Panes", self.panes_level(), true, true));
        Level { nodes }
    }

    /// Opens a menu of the layout's own hung from `control`, in the layout menu's place.
    fn open_layout_cascade(&mut self, level: Level, control: Rect) {
        self.close_edit_menu();
        // foobar2000's elements are named in the panes' rows: read them once, now.
        self.dui.catalog();
        let Some(c) = Cascade::new(level, control.x, control.bottom(), false)
            .map(|c| c.around(control).with_look(self.skin.menu))
        else {
            return;
        };
        self.edit_menu = Some((c, String::new()));
        self.edit_tab = None;
        self.dirty = true;
    }

    /// The main menu's Panes: hung from the menu button, open in or out of the mode.
    pub(super) fn open_panes_menu(&mut self) {
        let control = self.geom().menu;
        let level = self.panes_level();
        self.open_layout_cascade(level, control);
    }

    /// The banner's Layouts button.
    pub(super) fn open_layouts_menu(&mut self) {
        let Some(r) = self
            .banner_buttons()
            .into_iter()
            .find(|(b, ..)| *b == BannerBtn::Layouts)
            .map(|(_, r, ..)| r)
        else {
            return;
        };
        let level = self.layouts_level();
        self.open_layout_cascade(level, r);
    }

    /// Runs one of this file's commands; false when `id` is not one of them.
    pub(super) fn layouts_command(&mut self, id: u32) -> bool {
        let index = (id & 0xFFFF) as usize;
        match (id, id >> 16) {
            (CMD_SAVE_AS, _) => self.ask_name(None),
            (CMD_EXPORT, _) => self.pending.push(Action::LayoutFile(true)),
            (CMD_IMPORT, _) => self.pending.push(Action::LayoutFile(false)),
            (CMD_LOCK, _) => {
                let on = !self.lay.locked();
                self.change_options(|l| l.set_locked(on));
            }
            (_, KIND_USE) => {
                if let Some(next) = self.lays.presets.layout(index) {
                    self.install(next);
                }
            }
            (_, KIND_RENAME) => {
                if let Some(n) = self.lays.presets.name(index).map(str::to_string) {
                    self.ask_name(Some(n));
                }
            }
            (_, KIND_DELETE) => {
                if let Some(n) = self.lays.presets.name(index).map(str::to_string) {
                    self.ask(Ask::Delete(n));
                }
            }
            (_, KIND_PANE) => {
                if let Some(e) = self.lay.elements().get(index).cloned() {
                    let hide = !self.lay.is_hidden(&e);
                    self.change_options(|l| l.set_hidden(&e, hide));
                }
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    // ---- the changes ----

    /// A change of the tree's options: in the mode an undo step like any edit, outside it saved
    /// as it is (D-071, D-072).
    pub(super) fn change_options(&mut self, change: impl FnOnce(&mut Layout) -> bool) {
        if self.editing {
            self.apply_edit(change);
            return;
        }
        let mut next = self.lay.clone();
        if change(&mut next) {
            self.set_layout(next);
            self.save_layout();
        }
    }

    /// Makes `next` the layout, as one undo step (a saved layout switched to, a file imported).
    /// False when it is the layout already.
    fn install(&mut self, next: Layout) -> bool {
        if next.to_text() == self.lay.to_text() {
            return false;
        }
        self.lays.note = None;
        self.history.record(self.lay.to_text());
        self.set_layout(next);
        self.save_layout();
        true
    }

    /// A layout file's text, as the import dialog read it: installed as one undo step when it
    /// reads, refused plainly (in the banner) when it does not. True when it read.
    pub fn import_layout(&mut self, text: &str) -> bool {
        match Layout::parse_file(text) {
            Some((next, settings)) => {
                // The elements' settings first (D-102, D-106): each hosted element the file has
                // them for, and foobar2000 has, is saved and closed, and the next sync makes it
                // with them. Nothing is stored until it was made with them.
                let mut applied = 0;
                let mut missing = 0;
                for (id, bytes) in settings {
                    let Some((guid, _)) = dui::hosted(&id) else {
                        continue;
                    };
                    if self.dui.catalog().iter().any(|e| e.guid == guid) {
                        self.dui.import(&id, bytes);
                        applied += 1;
                    } else {
                        missing += 1;
                    }
                }
                let installed = self.install(next);
                if installed && !self.editing {
                    self.dui_prune();
                }
                let mut note = match (installed, applied > 0) {
                    (true, _) => None,
                    (false, true) => Some(
                        "That file holds the layout already shown; its elements' settings were \
                         read."
                            .to_string(),
                    ),
                    (false, false) => Some("That file holds the layout already shown.".to_string()),
                };
                if missing > 0 {
                    let left = format!(
                        "Settings for {missing} element{} foobar2000 does not have were left out.",
                        if missing == 1 { "" } else { "s" }
                    );
                    note = Some(match note {
                        Some(n) => format!("{n} {left}"),
                        None => left,
                    });
                }
                if note.is_some() {
                    self.lays.note = note;
                }
                self.dirty = true;
                true
            }
            None => {
                self.note(
                    "That file is not a layout mdplay can read (or is from a newer mdplay): \
                     nothing was changed.",
                );
                false
            }
        }
    }

    /// The saved settings of element instances past the first that neither the layout nor a
    /// saved layout holds are forgotten (D-106). Run where no undo can bring one back: leaving
    /// Layout Editing Mode, or a change made outside it.
    pub(super) fn dui_prune(&mut self) {
        let shown = self.lay.elements();
        let mut kept = shown.clone();
        for i in 0..self.lays.presets.len() {
            if let Some(l) = self.lays.presets.layout(i) {
                kept.extend(l.elements());
            }
        }
        self.dui.prune(&shown, &kept);
    }

    /// The layout file's dialog failed (the shim's -1, or a path too long): said in the banner.
    pub fn layout_dialog_failed(&mut self, save: bool) {
        self.note(if save {
            "The file dialog failed: nothing was exported."
        } else {
            "The file dialog failed: nothing was changed."
        });
    }

    /// A file picked for import could not be read as text: said in the banner.
    pub fn layout_file_unreadable(&mut self, file: &str) {
        self.note(&format!(
            "{file} could not be read as a layout (unreadable, over 1 MiB or not UTF-8): \
             nothing was changed."
        ));
    }

    /// The text an export writes: the layout as it is stored (D-014's format), with each hosted
    /// element's settings as it would start from now (D-102).
    pub fn export_layout_text(&self) -> String {
        let settings: Vec<(String, Vec<u8>)> = self
            .lay
            .elements()
            .into_iter()
            .filter_map(|id| {
                let (guid, n) = dui::hosted(&id)?;
                let bytes = host::dui_config_get(guid, n)?;
                Some((id, bytes))
            })
            .collect();
        self.lay.to_file_text(&settings)
    }

    /// Says something in the banner until the next change.
    pub fn note(&mut self, text: &str) {
        self.lays.note = Some(text.to_string());
        self.dirty = true;
    }

    fn save_presets(&self) {
        host::layout_presets_set(&self.lays.presets.to_text());
    }

    // ---- the banner's questions ----

    fn ask(&mut self, ask: Ask) {
        self.confirm_reset = false;
        self.lays.note = None;
        self.lays.field = None;
        self.lays.ask = Some(ask);
        self.dirty = true;
    }

    /// Asks for a name in the banner: a new one for the layout as it is, or for `old`.
    fn ask_name(&mut self, old: Option<String>) {
        let mut field = TextField::new();
        let start = match &old {
            Some(n) => n.clone(),
            None => self
                .lays
                .presets
                .matching(&self.lay)
                .and_then(|i| self.lays.presets.name(i))
                .map_or_else(
                    || format!("Layout {}", self.lays.presets.len() + 1),
                    str::to_string,
                ),
        };
        field.set_text(&start);
        field.select_all();
        field.set_undo(true);
        self.ask(Ask::Name(old));
        self.lays.field = Some(NameField {
            field,
            input: FieldInput::new().labels(EditLabels::ENGLISH),
            area: None,
        });
    }

    /// Asks for a name for tab `i` of the stack at `path` of the whole tree (D-103), the field
    /// holding the name it shows now.
    pub(super) fn ask_tab_name(&mut self, path: Vec<usize>, i: usize) {
        let Some(Node::Tabs(t)) = crate::layout::node_at(self.lay.full(), &path) else {
            return;
        };
        let Some(tab) = t.children.get(i) else {
            return;
        };
        let mut field = TextField::new();
        field.set_text(&dui::tab_title(&self.dui, tab));
        field.select_all();
        field.set_undo(true);
        self.ask(Ask::TabName(path, i));
        self.lays.field = Some(NameField {
            field,
            input: FieldInput::new().labels(EditLabels::ENGLISH),
            area: None,
        });
    }

    /// Drops the question, whatever it was. True when there was one.
    pub(super) fn layouts_cancel(&mut self) -> bool {
        self.lays.field = None;
        let had = self.lays.ask.take().is_some();
        if had {
            self.dirty = true;
        }
        had
    }

    /// Everything the mode held of the saved layouts goes when it is entered or left.
    pub(super) fn layouts_forget(&mut self) {
        self.layouts_cancel();
        self.lays.note = None;
    }

    /// The banner's accept button, or Enter in the field.
    pub(super) fn layouts_accept(&mut self) {
        let Some(ask) = self.lays.ask.clone() else {
            return;
        };
        self.dirty = true;
        match ask {
            Ask::TabName(path, i) => {
                let typed = self
                    .lays
                    .field
                    .as_ref()
                    .map(|f| f.field.text().to_string())
                    .unwrap_or_default();
                // An unchanged automatic title can be longer than the override limit.
                let unchanged_auto = matches!(crate::layout::node_at(self.lay.full(), &path),
                    Some(Node::Tabs(t)) if t.children.get(i).is_some_and(|tab| tab.name.is_none() && typed == dui::tab_title(&self.dui, tab)));
                if unchanged_auto {
                    self.layouts_cancel();
                    self.lays.note = None;
                    return;
                }
                let blank = typed.trim().is_empty();
                if !blank && crate::layout::clean_tab_name(&typed).is_none() {
                    self.lays.note = Some(format!(
                        "A tab's name has at most {} characters and no control characters.",
                        crate::layout::MAX_TAB_NAME
                    ));
                    return;
                }
                self.layouts_cancel();
                // An empty name gives the tab mdplay's own back.
                let name = (!blank).then_some(typed.as_str());
                self.apply_edit(|l| l.set_tab_name_at(&path, i, name));
            }
            Ask::Delete(name) => {
                self.layouts_cancel();
                if self.lays.presets.delete(&name) {
                    self.save_presets();
                    if !self.editing {
                        self.dui_prune();
                    }
                    self.lays.note = Some(format!("Deleted {}.", quoted(&name)));
                }
            }
            Ask::Name(old) => {
                let typed = self
                    .lays
                    .field
                    .as_ref()
                    .map(|f| f.field.text().to_string())
                    .unwrap_or_default();
                let lay = self.lay.clone();
                let done = match &old {
                    None => self.lays.presets.save(&typed, &lay),
                    Some(o) => self.lays.presets.rename(o, &typed),
                };
                match done {
                    Ok(name) => {
                        self.layouts_cancel();
                        self.save_presets();
                        self.lays.note = Some(match old {
                            None => format!("Saved as {}.", quoted(&name)),
                            Some(o) if o == name => return,
                            Some(_) => format!("Renamed to {}.", quoted(&name)),
                        });
                    }
                    // The field stays, with what was typed, for another try.
                    Err(Refused::BadName) => {
                        self.lays.note = Some(format!(
                            "A name needs at least one letter, at most {} characters.",
                            presets::MAX_NAME
                        ));
                    }
                    Err(Refused::Taken) => {
                        let n = presets::clean_name(&typed).unwrap_or_default();
                        self.lays.note =
                            Some(format!("{} is another saved layout's name.", quoted(&n)));
                    }
                    Err(Refused::Full) => {
                        self.lays.note = Some(format!(
                            "{} layouts are saved, the most there can be: delete one first.",
                            presets::MAX_PRESETS
                        ));
                    }
                    Err(Refused::Missing) => {
                        self.layouts_cancel();
                    }
                }
            }
        }
    }

    /// The banner's line: the question, a note, or the mode's own.
    pub(super) fn layouts_line(&self) -> Option<String> {
        // A name refused says why in the question's place, the field kept beside it.
        if let Some(note) = &self.lays.note {
            return Some(note.clone());
        }
        if let Some(ask) = &self.lays.ask {
            return Some(match ask {
                Ask::Name(None) => "Save the layout as".to_string(),
                Ask::Name(Some(o)) => format!("Rename {} to", quoted(o)),
                Ask::TabName(..) => "Name the tab (empty for its element's name)".to_string(),
                Ask::Delete(n) => format!(
                    "Delete the saved layout {}? It cannot be undone.",
                    quoted(n)
                ),
            });
        }
        None
    }

    /// The accept button's label while a question is asked.
    pub(super) fn layouts_accept_label(&self) -> Option<&'static str> {
        Some(match self.lays.ask.as_ref()? {
            Ask::Name(Some(_)) | Ask::TabName(..) => "Rename",
            Ask::Name(None) => {
                let typed = self.lays.field.as_ref().map(|f| f.field.text());
                let taken = typed
                    .and_then(presets::clean_name)
                    .is_some_and(|n| self.lays.presets.contains(&n));
                if taken { "Replace" } else { "Save" }
            }
            Ask::Delete(_) => "Delete",
        })
    }

    // ---- the name field ----

    /// The field's box in the banner: after the question, before the buttons.
    pub(super) fn name_field_rect(&mut self) -> Option<Rect> {
        self.lays.field.as_ref()?;
        let line = self.layouts_line()?;
        let b = self.banner_rect();
        let left = {
            let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
            b.x + 12.0 + p.measure(Face::Ui, 12.0, &line).ceil() + 10.0
        };
        let end = self
            .banner_buttons()
            .first()
            .map_or(b.right(), |(_, r, ..)| r.x)
            - 10.0;
        let w = (end - left).clamp(0.0, FIELD_W);
        Some(Rect::new(left, b.y + 4.0, w, (b.h - 8.0).max(0.0)))
    }

    fn name_hit(&self, x: f32, y: f32) -> Option<FieldArea> {
        self.lays
            .field
            .as_ref()?
            .area
            .filter(|a| a.contains((x, y)))
    }

    /// A left press while a name is asked for: inside the field, or anywhere while its edit menu
    /// is open (the menu takes it), it is the field's (true).
    pub(super) fn name_press(&mut self, x: f32, y: f32, mods: Mods) -> bool {
        let hit = self.name_hit(x, y);
        let Some(f) = self.lays.field.as_mut() else {
            return false;
        };
        let Some(area) = hit.or_else(|| f.area.filter(|_| f.input.menu_open())) else {
            return false;
        };
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        self.closing_click = f.input.menu_open();
        f.input.press(
            &mut f.field,
            &mut self.gfx,
            area,
            (x, y),
            lookform::key_mods(mods),
            now,
        );
        self.dirty = true;
        true
    }

    /// A right press while a name is asked for: on the field it opens the edit menu (Cut, Copy,
    /// Paste, Select all); elsewhere with the menu open it only closes it. True when it was the
    /// field's.
    pub(super) fn name_right_press(&mut self, x: f32, y: f32) -> bool {
        let hit = self.name_hit(x, y);
        let Some(f) = self.lays.field.as_mut() else {
            return false;
        };
        let Some(area) = hit else {
            if f.input.close_menu() {
                self.dirty = true;
                return true;
            }
            return false;
        };
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        f.input
            .secondary_press(&mut f.field, &mut self.gfx, area, (x, y), now);
        self.dirty = true;
        true
    }

    /// A middle press: it closes the field's edit menu, as a press of another button does.
    pub(super) fn name_middle_press(&mut self, x: f32, y: f32) -> bool {
        let Some(f) = self.lays.field.as_mut() else {
            return false;
        };
        let out = f.input.other_press((x, y));
        self.dirty |= out.redraw() || out.taken();
        out.taken()
    }

    /// The pointer moved with a press in the field held, or over its open edit menu. True when
    /// it was the field's.
    pub(super) fn name_drag_move(&mut self, x: f32, y: f32) -> bool {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(f) = self
            .lays
            .field
            .as_mut()
            .filter(|f| f.input.is_dragging() || f.input.menu_open())
        else {
            return false;
        };
        let Some(area) = f.area else {
            return false;
        };
        if f.input
            .pointer_move(&mut f.field, &mut self.gfx, area, (x, y), now)
            .redraw()
        {
            self.dirty = true;
        }
        true
    }

    /// The button went up with a press in the field held, or on its open edit menu (a choice).
    /// True when it was the field's.
    pub(super) fn name_release(&mut self, x: f32, y: f32) -> bool {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(f) = self
            .lays
            .field
            .as_mut()
            .filter(|f| f.input.is_dragging() || f.input.menu_open())
        else {
            return false;
        };
        let Some(area) = f.area else {
            return false;
        };
        if f.input
            .release(&mut f.field, &mut self.gfx, area, (x, y), now)
            .redraw()
        {
            self.dirty = true;
        }
        true
    }

    /// A press the window lost, or the keyboard gone: a drag ends where it is and the edit menu
    /// closes; the name typed stays.
    pub(super) fn name_let_go(&mut self) {
        if let Some(f) = self.lays.field.as_mut() {
            self.dirty |= f.input.is_dragging();
            self.dirty |= f.input.cancel();
        }
    }

    /// The I-beam over the field and through a drag in it, the arrow over its open edit menu.
    pub(super) fn name_cursor(&self, at: (f32, f32)) -> Option<Cursor> {
        let f = self.lays.field.as_ref()?;
        if f.input.menu_open() {
            return Some(Cursor::Arrow);
        }
        if f.input.is_dragging() || self.name_hit(at.0, at.1).is_some() {
            return Some(Cursor::Text);
        }
        None
    }

    /// The wheel over the field's open edit menu scrolls it. True when it was the menu's.
    pub(super) fn name_menu_wheel(&mut self, x: f32, y: f32, notches: f32) -> bool {
        let Some(f) = &mut self.lays.field else {
            return false;
        };
        let out = f.input.wheel((x, y), -notches * 32.0);
        self.dirty |= out.redraw();
        out.taken()
    }

    pub(super) fn name_menu_open(&self) -> bool {
        self.lays
            .field
            .as_ref()
            .is_some_and(|f| f.input.menu_open())
    }

    pub(super) fn name_field_open(&self) -> bool {
        self.lays.field.is_some()
    }

    /// Whether the field shows a blinking caret: open, drawn, with no selection and no menu.
    pub(super) fn name_caret_shown(&self) -> bool {
        self.lays
            .field
            .as_ref()
            .is_some_and(|f| f.area.is_some() && !f.input.menu_open() && !f.field.has_selection())
    }

    /// When a drag held past an end of the field scrolls its text next.
    pub(super) fn name_next(&self) -> Option<std::time::Instant> {
        self.lays.field.as_ref()?.input.deadline()
    }

    /// A frame came: a drag held past an end of the field scrolls a step when one is due.
    pub(super) fn name_frame(&mut self, now: std::time::Instant) {
        let Some(f) = self.lays.field.as_mut() else {
            return;
        };
        let Some(area) = f.area else {
            return;
        };
        if f.input
            .tick(&mut f.field, &mut self.gfx, area, now)
            .redraw()
        {
            self.dirty = true;
        }
    }

    /// A key while the banner asks something: the field and its edit menu first (Shift+F10 and
    /// the menu key open the menu, Escape closes it, Ctrl+A, C, X, V, the editing keys), then
    /// Enter accepts and Escape drops the question. Every other key is held while a name is
    /// typed, so foobar2000's shortcuts wait. False when no question is asked.
    pub(super) fn layouts_key(&mut self, vk: u32, mods: Mods) -> bool {
        const VK_F10: u32 = 0x79;
        const VK_APPS: u32 = 0x5D;
        if self.lays.ask.is_none() {
            return false;
        }
        let open_menu = (vk == VK_F10 && mods.shift || vk == VK_APPS) && !mods.ctrl && !mods.alt;
        let name = if open_menu {
            Some(KeyName::F(10))
        } else if mods.ctrl && (0x41..=0x5A).contains(&vk) {
            Some(KeyName::Char(char::from(vk as u8).to_ascii_lowercase()))
        } else {
            lookform::key_name(vk)
        };
        if let Some(f) = &mut self.lays.field
            && let Some(area) = f.area
            && let Some(name) = &name
        {
            let mut shared = lookform::key_mods(mods);
            shared.shift |= open_menu;
            let out = f
                .input
                .key(&mut f.field, &mut self.gfx, area, name, shared, None);
            self.dirty |= out.redraw();
            if out.taken() {
                return true;
            }
        }
        let ends = matches!(name, Some(KeyName::Enter | KeyName::Escape));
        match name {
            Some(KeyName::Enter) => self.layouts_accept(),
            Some(KeyName::Escape) => {
                self.layouts_cancel();
            }
            // Asked before its first frame, the field has no area yet: the keys go to it alone.
            Some(name) if !open_menu => {
                if let Some(f) = self.lays.field.as_mut()
                    && f.area.is_none()
                {
                    self.dirty |= f
                        .field
                        .handle_key(&name, lookform::key_mods(mods), None, true)
                        .is_some();
                }
            }
            _ => {}
        }
        // A question with no field (a delete) holds only Enter and Escape.
        self.lays.field.is_some() || ends
    }

    /// A typed character while a name is asked for. False when there is no field.
    pub(super) fn layouts_char(&mut self, ch: char) -> bool {
        let Some(f) = self.lays.field.as_mut() else {
            return false;
        };
        if !ch.is_control() && f.input.text(&mut f.field, &ch.to_string()).redraw() {
            self.dirty = true;
        }
        true
    }

    /// The typed name, for the tests.
    #[cfg(test)]
    pub fn name_typed(&self) -> Option<&str> {
        self.lays.field.as_ref().map(|f| f.field.text())
    }
}

/// The name field drawn in the banner: a page-coloured box framed in the accent, the name with
/// its selection and caret (`caret_on`, the shared blink). The box and its text area are kept
/// for the pointer.
pub(super) fn paint_name(
    p: &mut Painter,
    f: &mut NameField,
    at: Rect,
    skin: &Skin,
    caret_on: bool,
) {
    let pal = &skin.pal;
    let clip = p.clip(at);
    p.frame(at, skin.radius.min(4.0), pal.page, pal.accent);
    let area = Rect::new(at.x + 6.0, at.y, (at.w - 12.0).max(0.0), at.h);
    let colors = FieldColors {
        text: pal.text,
        placeholder: pal.muted,
        selection: pal.accent,
        caret: pal.text,
    };
    f.field
        .draw(p, area, Face::Ui, 12.0, &colors, "", true, caret_on);
    f.area = Some(FieldArea::new(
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

#[cfg(test)]
#[path = "layouts_tests.rs"]
mod tests;
