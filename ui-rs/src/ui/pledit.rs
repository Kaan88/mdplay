//! Editing the playlist as Default UI's list does (D-085): Delete removes the selection, Ctrl+X,
//! Ctrl+C and Ctrl+V cut, copy and paste items in foobar2000's own clipboard format, Ctrl+A
//! selects all, Ctrl+Z and Ctrl+Y undo and redo, each only when foobar2000's keyboard shortcuts
//! left the key alone; Ctrl+click toggles a row and Ctrl+Shift+click adds a range from the anchor;
//! a press on an album's header selects the album and a double click plays it; the right-click
//! menu starts with Default UI's own Play, Remove, Crop, Cut, Copy and Paste; queued rows show
//! their place in foobar2000's playback queue. foobar2000 does every change (its undo, its locks,
//! its clipboard data object); mdplay only asks.

use super::*;
use crate::host::{CtxKind, Edited, SelMode};

/// What the status bar says while a removal (or a cut) is refused, until the next press or
/// structural playlist change, as the sort's note does (D-058).
pub const REMOVE_LOCKED: &str =
    "This playlist is locked: foobar2000 does not let items be removed.";
/// The same for a paste.
pub const ADD_LOCKED: &str = "This playlist is locked: foobar2000 does not let items be added.";
/// A copy or cut whose data foobar2000 could not put on the clipboard (another program holds it).
pub const CLIP_FAILED: &str = "The items could not be put on the clipboard.";
/// A removal or a paste foobar2000 failed inside (an error the shim caught, never a lock).
pub const EDIT_FAILED: &str = "foobar2000 could not change the playlist.";

const VK_DELETE: u32 = 0x2E;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;
const VK_Y: u32 = 0x59;
const VK_Z: u32 = 0x5A;

/// The commands mdplay adds at the top of foobar2000's playlist menu, as Default UI's list does.
/// Their ids sit above any the shim answers (those are a nonnegative `i32`).
const OWN_BASE: u32 = 0xFFFF_FF00;
const OWN_PLAY: u32 = OWN_BASE;
pub(super) const OWN_REMOVE: u32 = OWN_BASE + 1;
const OWN_CROP: u32 = OWN_BASE + 2;
const OWN_CUT: u32 = OWN_BASE + 3;
const OWN_COPY: u32 = OWN_BASE + 4;
const OWN_PASTE: u32 = OWN_BASE + 5;

/// The rows `with_own_rows` puts above foobar2000's while the clipboard holds no items (the rules
/// fold away): what a test adds to a row of the fixture's menu to find it.
#[cfg(test)]
pub(super) const OWN_ROWS: usize = 5;

/// Which edit a host answer is about, for the note a refusal leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Remove,
    Copy,
    Cut,
    Paste,
}

/// Runs an editing action's host call: the one place win.rs and the tests both run them, so the
/// answer is read the same way. None for an action that is not an edit, or one with no answer.
pub fn run_edit(act: &Action) -> Option<(EditKind, Edited)> {
    match *act {
        Action::PlSelectMod(first, count, mode, focus) => {
            host::pl_select_mod(first, count, mode, focus);
            None
        }
        Action::PlRemove(crop) => Some((EditKind::Remove, host::pl_remove(crop))),
        Action::PlCopy(cut) => Some((
            if cut { EditKind::Cut } else { EditKind::Copy },
            host::pl_copy(cut),
        )),
        Action::PlPaste => Some((EditKind::Paste, host::pl_paste())),
        Action::PlUndo(redo) => {
            host::pl_undo(redo);
            None
        }
        _ => None,
    }
}

/// The rows Default UI's playlist menu starts with, before foobar2000's own (`rows`): Play, a rule,
/// Remove and Crop, a rule, Cut, Copy and Paste (Paste only while the clipboard holds items), a
/// rule. Its Sort... (a dialog of Default UI's own) is left out. When foobar2000 built no menu (an
/// empty playlist, nothing selected), Paste alone while the clipboard holds items, else nothing.
pub fn with_own_rows(rows: Vec<CtxRow>, can_paste: bool) -> Vec<CtxRow> {
    let cmd = |id: u32, label: &str| CtxRow {
        kind: CtxKind::Command(id),
        depth: 0,
        enabled: true,
        checked: false,
        radio: false,
        label: label.to_string(),
    };
    let rule = || CtxRow {
        kind: CtxKind::Separator,
        depth: 0,
        enabled: true,
        checked: false,
        radio: false,
        label: String::new(),
    };
    if rows.is_empty() {
        return if can_paste {
            vec![cmd(OWN_PASTE, "Paste	Ctrl+V")]
        } else {
            rows
        };
    }
    let mut out = vec![
        cmd(OWN_PLAY, "Play"),
        rule(),
        cmd(OWN_REMOVE, "Remove"),
        cmd(OWN_CROP, "Crop"),
        rule(),
        cmd(OWN_CUT, "Cut\tCtrl+X"),
        cmd(OWN_COPY, "Copy\tCtrl+C"),
    ];
    if can_paste {
        out.push(cmd(OWN_PASTE, "Paste\tCtrl+V"));
    }
    out.push(rule());
    out.extend(rows);
    out
}

impl App {
    /// The editing keys, after foobar2000's shortcuts passed on them (`key_unclaimed`): only while
    /// the playlist has the keyboard, with no popup open at the key and nothing else holding it.
    /// True when the key was used.
    pub(super) fn edit_keys(&mut self, vk: u32, mods: Mods) -> bool {
        if mods.alt
            || mods.shift
            || self.popup_at_key
            || self.popup_open()
            || self.editing
            || self.rename.is_some()
            || self.row_dragging()
            || self.pls_dragging()
            || !self.playlist_keys
            // Tab put the keyboard on a tab strip: its keys are the strip's, and the selection
            // the edit would act on is not the one in view of the keys (D-065).
            || self.focused_strip().is_some()
        {
            return false;
        }
        let act = match (vk, mods.ctrl) {
            (VK_DELETE, false) => Action::PlRemove(false),
            (VK_X, true) => Action::PlCopy(true),
            (VK_C, true) => Action::PlCopy(false),
            (VK_V, true) => Action::PlPaste,
            (VK_Z, true) => Action::PlUndo(false),
            (VK_Y, true) => Action::PlUndo(true),
            (VK_A, true) => {
                let n = self.playlist.count();
                if n == 0 {
                    return true;
                }
                if let Some(f) = self.playlist.focus() {
                    self.playlist.mark_mod(0, n, true, f);
                }
                Action::PlSelectMod(0, n, SelMode::Add, None)
            }
            _ => return false,
        };
        self.pending.push(act);
        self.dirty = true;
        true
    }

    /// A Ctrl press on item `item`: its selection toggled and the focus and anchor moved to it, or
    /// with Shift the range from the anchor added to the selection, the anchor kept, as Default
    /// UI's list does (libPPUI's `OnButtonDown`). No drag starts from it.
    pub(super) fn ctrl_press(&mut self, item: usize, shift: bool) {
        self.cancel_show_playing();
        if shift {
            let anchor = self
                .sel_anchor
                .or_else(|| self.playlist.focus())
                .unwrap_or(item);
            let first = anchor.min(item);
            let count = anchor.max(item) - first + 1;
            self.playlist.mark_mod(first, count, true, item);
            self.sel_anchor = Some(anchor);
            self.pending
                .push(Action::PlSelectMod(first, count, SelMode::Add, Some(item)));
        } else {
            let on = !self.playlist.is_selected(item);
            self.playlist.mark_mod(item, 1, on, item);
            self.sel_anchor = Some(item);
            self.pending
                .push(Action::PlSelectMod(item, 1, SelMode::Toggle, Some(item)));
        }
        self.md_focus = Some(item);
        self.dirty = true;
    }

    /// A press on the header of the album of `count` items from `first`: the album becomes the
    /// selection (Shift: is added to it; Ctrl: is toggled), its first item focused and the anchor,
    /// as Default UI's list selects a group.
    pub(super) fn header_press(&mut self, first: usize, count: usize, mods: Mods) {
        self.cancel_show_playing();
        let mode = if mods.ctrl {
            // The toggle depends on every item of the album; drawn at once only when every one of
            // them was read (on screen), else foobar2000's answer is the first thing drawn.
            if let Some(any) = self.playlist.known_any_selected(first, count) {
                self.playlist.mark_mod(first, count, !any, first);
            }
            SelMode::Toggle
        } else if mods.shift {
            self.playlist.mark_mod(first, count, true, first);
            SelMode::Add
        } else {
            self.playlist.mark_range(first, count, first);
            SelMode::Replace
        };
        self.sel_anchor = Some(first);
        self.md_focus = Some(first);
        self.pending
            .push(Action::PlSelectMod(first, count, mode, Some(first)));
        self.dirty = true;
    }

    /// The second click of a double click on an album's header: its first item plays, through
    /// foobar2000's default action. True when the point was a header.
    pub(super) fn header_double_click(&mut self, r: Rect, x: f32, y: f32) -> bool {
        let Some((first, _)) = self.playlist.header_at(r, x, y) else {
            return false;
        };
        self.pending.push(Action::PlPlay(first));
        self.dirty = true;
        true
    }

    /// A command of the playlist menu that is mdplay's own (with_own_rows): its action. None for
    /// foobar2000's.
    pub(super) fn own_command(&self, id: u32) -> Option<Action> {
        Some(match id {
            OWN_PLAY => Action::PlPlay(self.playlist.focus()?),
            OWN_REMOVE => Action::PlRemove(false),
            OWN_CROP => Action::PlRemove(true),
            OWN_CUT => Action::PlCopy(true),
            OWN_COPY => Action::PlCopy(false),
            OWN_PASTE => Action::PlPaste,
            _ => return None,
        })
    }

    /// An edit's answer: a refusal leaves a note in the status bar until the next press or
    /// structural playlist change, as a refused sort does (D-058); anything else clears one.
    pub fn edit_done(&mut self, kind: EditKind, answer: Edited) {
        let note = match (kind, answer) {
            (EditKind::Remove | EditKind::Cut, Edited::Locked) => Some(REMOVE_LOCKED),
            (EditKind::Paste, Edited::Locked) => Some(ADD_LOCKED),
            (EditKind::Copy | EditKind::Cut, Edited::Failed) => Some(CLIP_FAILED),
            (EditKind::Remove | EditKind::Paste, Edited::Failed) => Some(EDIT_FAILED),
            _ => None,
        };
        if note.is_some() || self.playlist_note.is_some() {
            self.playlist_note = note;
            self.dirty = true;
        }
    }

    /// Reads the playback queue's marks again: on its own event and when the items or the active
    /// playlist change, never on a paint or a timer (D-085).
    pub(super) fn read_queue(&mut self) {
        if self.playlist.set_queue(&host::pl_queue()) {
            self.dirty = true;
        }
    }
}

#[cfg(test)]
#[path = "pledit_tests.rs"]
mod tests;
