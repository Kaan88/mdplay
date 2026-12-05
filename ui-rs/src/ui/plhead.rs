//! The playlist's column header in the window (D-058): a click on a column's name sorts the
//! playlist by it through foobar2000 (a second click descending), and its right-click menu sorts
//! and chooses how the rows are grouped. The grouping is the view's own choice, saved in its own
//! configuration key; the sort is foobar2000's, one undo step, refused for a locked playlist.

use super::edit::grouping_menu;
use super::*;
use crate::ctxmenu::{Entry, Level, Node as MenuNode};
use crate::host::Sorted;
use crate::playlist::columns::COLUMNS;
use crate::playlist::view::Grouping;

/// What the status bar says while a sort is refused, until the next press or playlist change.
pub const LOCKED_NOTE: &str = "This playlist is locked: foobar2000 does not let it be sorted.";

// The header menu's commands.
const CMD_ASC: u32 = 1;
const CMD_DESC: u32 = 2;
/// "Group by" item `k` of [`Grouping::ALL`] is `CMD_GROUP + k`.
pub(super) const CMD_GROUP: u32 = 100;

/// Sorts by column `col` the one way win.rs and the tests both run it: the events latched before
/// it delivered first (so none of them is taken for the sort's own reorder), `sort` (foobar2000's,
/// which reports the reorder from inside the call), then what was latched during it delivered. The
/// caller hands the answer to [`App::sort_done`] only after this returns, so the arrow is set after
/// the sort's own playlist event and that event does not take it away (D-058).
pub fn run_sort(
    col: usize,
    desc: bool,
    mut deliver: impl FnMut(),
    sort: impl FnOnce(&std::ffi::CStr, bool) -> Sorted,
) -> Sorted {
    deliver();
    let answer = COLUMNS
        .get(col)
        .and_then(|c| c.sort)
        .map_or(Sorted::Failed, |s| sort(s, desc));
    deliver();
    answer
}

impl App {
    // ---- where it is ----

    /// The column header over the playlist's rows, while the view has room for it.
    pub(super) fn playlist_head_rect(&self) -> Option<Rect> {
        self.playlist_areas()
            .and_then(|(_, rows)| playlist::split_head(rows).0)
    }

    /// The column a logical point is over in the header: `Some(None)` on the header but over no
    /// column (the cover column, the scrollbar's band), `None` off the header.
    pub(super) fn head_at(&self, x: f32, y: f32) -> Option<Option<usize>> {
        let head = self.playlist_head_rect()?;
        if !head.contains(x, y) {
            return None;
        }
        let list = self.playlist_rect()?;
        Some(self.playlist.head_column_at(list, x))
    }

    // ---- the left button: sorting ----

    /// A press on the header: held on its column for the release. True when it was the header's.
    pub(super) fn head_mouse_down(&mut self, x: f32, y: f32) -> bool {
        let Some(col) = self.head_at(x, y) else {
            return false;
        };
        // The list keys stay with the playlist, as a press on its rows gives them.
        self.playlist_keys = true;
        self.head_press = col.filter(|c| COLUMNS[*c].sort.is_some());
        self.sort_note = None;
        self.dirty = true;
        true
    }

    /// The release of a header press: a sort when it is still over the column it was pressed on.
    /// True when there was a header press.
    pub(super) fn head_release(&mut self, x: f32, y: f32) -> bool {
        let Some(col) = self.head_press.take() else {
            return false;
        };
        self.dirty = true;
        if self.head_at(x, y) == Some(Some(col)) {
            self.sort_by(col, None);
        }
        true
    }

    /// Asks foobar2000 to sort the playlist by column `col`: descending when `desc` says so, and
    /// otherwise ascending unless it is already sorted ascending by it here, as a second click on a
    /// header sorts the other way.
    pub(super) fn sort_by(&mut self, col: usize, desc: Option<bool>) {
        if COLUMNS.get(col).and_then(|c| c.sort).is_none() {
            return;
        }
        let desc = desc.unwrap_or(self.playlist.sorted() == Some((col, false)));
        self.pending.push(Action::PlSort(col, desc));
        self.dirty = true;
    }

    /// What foobar2000 made of a sort (win.rs calls this once the sort's own playlist event has
    /// been delivered): the arrow on its column when it sorted, the status bar's note when the
    /// playlist is locked, nothing else otherwise.
    pub fn sort_done(&mut self, col: usize, desc: bool, answer: Sorted) {
        match answer {
            Sorted::Done => {
                self.playlist.set_sorted(Some((col, desc)));
                self.sort_note = None;
            }
            Sorted::Locked => self.sort_note = Some(LOCKED_NOTE),
            Sorted::Nothing | Sorted::Failed => {}
        }
        self.dirty = true;
    }

    // ---- the right button: its menu ----

    /// A right press on the header, kept for its release. True when it was the header's.
    pub(super) fn head_right_down(&mut self, x: f32, y: f32) -> bool {
        let Some(col) = self.head_at(x, y) else {
            return false;
        };
        self.head_right = Some(col);
        true
    }

    /// The right release: the header's menu, for the column the press was on, when the release is
    /// still on the header. True when the right press was the header's.
    pub(super) fn head_right_up(&mut self, x: f32, y: f32) -> bool {
        let Some(col) = self.head_right.take() else {
            return false;
        };
        if self.head_at(x, y).is_some() {
            self.open_head_menu(col, x, y);
        }
        true
    }

    /// Opens the header's menu at a logical point, for column `col` (none: no column there): sort
    /// by it either way, then the grouping.
    pub(super) fn open_head_menu(&mut self, col: Option<usize>, x: f32, y: f32) {
        let sortable = col.filter(|c| COLUMNS.get(*c).is_some_and(|c| c.sort.is_some()));
        let level = self.head_menu_level(col);
        let Some(cascade) =
            ctxmenu::Cascade::new(level, x, y, false).map(|c| c.with_look(self.skin.menu))
        else {
            return;
        };
        self.menu = None;
        self.bar_menu = None;
        self.forget_pls_menu();
        self.tool_menu = None;
        self.pane_menu = false;
        self.ctx = Some(cascade);
        self.head_menu_gen = self.head_menu_gen.wrapping_add(1);
        self.head_menu = Some(sortable);
        self.dirty = true;
    }

    /// The header's menu for column `col`: sort by it either way, then Group by.
    pub(super) fn head_menu_level(&self, col: Option<usize>) -> Level {
        let sortable = col.filter(|c| COLUMNS.get(*c).is_some_and(|c| c.sort.is_some()));
        let name = sortable.map_or("", |c| COLUMNS[c].name);
        let node = |label: String, enabled: bool, sep: bool, kind: Entry| MenuNode {
            label,
            hint: String::new(),
            enabled,
            checked: false,
            radio: false,
            danger: false,

            sep_before: sep,
            access: None,
            kind,
        };
        let any = self.playlist.count() > 1;
        Level {
            nodes: vec![
                node(
                    format!("Sort by {name}"),
                    sortable.is_some() && any,
                    false,
                    Entry::Command(CMD_ASC),
                ),
                node(
                    format!("Sort by {name}, descending"),
                    sortable.is_some() && any,
                    false,
                    Entry::Command(CMD_DESC),
                ),
                node(
                    "Group by".into(),
                    true,
                    true,
                    Entry::Sub(grouping_menu(self.playlist.grouping(), CMD_GROUP)),
                ),
            ],
        }
    }

    /// Runs a command of the header's menu, for the column it was opened on.
    pub(super) fn run_head_menu(&mut self, col: Option<usize>, id: u32) {
        match (id, col) {
            (CMD_ASC, Some(c)) => self.sort_by(c, Some(false)),
            (CMD_DESC, Some(c)) => self.sort_by(c, Some(true)),
            (CMD_GROUP.., _) => {
                if let Some(g) = Grouping::ALL.get((id - CMD_GROUP) as usize) {
                    self.set_grouping(*g);
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    // ---- the grouping ----

    /// Groups the playlist's rows by `g`, saves the choice and reads the rows again: the shim
    /// builds the groups for the new key as it does after a change of the playlist (D-018).
    ///
    /// "Custom..." groups by the owner's own scripts and opens their form (D-191); with none
    /// typed yet they start as the scripts of the grouping in use.
    pub fn set_grouping(&mut self, g: Grouping) {
        if g == Grouping::Custom {
            self.view.custom = self.view.custom_seed();
        }
        if self.playlist.grouping() != g {
            self.view.set_grouping(g);
            self.apply_grouping();
        }
        if g == Grouping::Custom {
            self.open_group_form();
        }
    }

    /// The view's grouping as it is now, given to the playlist; saved and the rows read again
    /// when that changed what is asked or drawn.
    pub(super) fn apply_grouping(&mut self) {
        if !self
            .playlist
            .set_group_spec(self.view.grouping, self.view.spec())
        {
            return;
        }
        host::view_set(&self.view.to_text());
        self.reload_playlist();
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "plhead_tests.rs"]
mod tests;
