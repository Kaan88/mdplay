//! The playlist's column header in the window (D-058): a click on a column's name sorts the
//! playlist by it through foobar2000 (a second click descending), and its right-click menu sorts
//! and chooses how the rows are grouped. The grouping is the view's own choice, saved in its own
//! configuration key; the sort is foobar2000's, one undo step, refused for a locked playlist.

use super::edit::grouping_menu;
use super::*;
use crate::ctxmenu::{Entry, Level, Node as MenuNode};
use crate::host::Sorted;
use crate::playlist::columns::{MAX_WIDTH, MIN_WIDTH};
use crate::playlist::view::Grouping;

const REORDER_SLOP: f32 = 5.0;

pub(super) enum HeadDrag {
    Resize {
        col: usize,
        press_x: f32,
        left: f32,
        width: f32,
    },
    Reorder {
        col: usize,
        press_at: (f32, f32),
        gap: Option<(usize, f32)>,
        moved: bool,
    },
}

fn resized_width(press_x: f32, width: f32, x: f32) -> f32 {
    (width + x - press_x).round().clamp(MIN_WIDTH, MAX_WIDTH)
}

/// What the status bar says while a sort is refused, until the next press or playlist change.
pub const LOCKED_NOTE: &str = "This playlist is locked: foobar2000 does not let it be sorted.";

// The header menu's commands.
const CMD_ASC: u32 = 1;
const CMD_DESC: u32 = 2;
const CMD_EDIT_COLUMNS: u32 = 3;
/// "Group by" item `k` of [`Grouping::ALL`] is `CMD_GROUP + k`.
pub(super) const CMD_GROUP: u32 = 100;

/// Sorts by column `col` the one way win.rs and the tests both run it: the events latched before
/// it delivered first (so none of them is taken for the sort's own reorder), `sort` (foobar2000's,
/// which reports the reorder from inside the call), then what was latched during it delivered. The
/// caller hands the answer to [`App::sort_done`] only after this returns, so the arrow is set after
/// the sort's own playlist event and that event does not take it away (D-058).
/// `script` is the column's sort script as the app answered it ([`App::sort_script`]), None for a
/// column that does not sort (D-180).
pub fn run_sort(
    script: Option<&std::ffi::CStr>,
    desc: bool,
    mut deliver: impl FnMut(),
    sort: impl FnOnce(&std::ffi::CStr, bool) -> Sorted,
) -> Sorted {
    deliver();
    let answer = script.map_or(Sorted::Failed, |s| sort(s, desc));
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

    fn head_edge(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        if !self.playlist_head_rect()?.contains(x, y) {
            return None;
        }
        self.playlist
            .spans(self.playlist_rect()?)
            .into_iter()
            .enumerate()
            .filter(|&(_, (_, w))| w > 0.0)
            .filter(|&(_, (left, w))| (x - left - w).abs() <= mdshared_ui::table::EDGE_GRIP)
            .min_by(|&(_, (a, aw)), &(_, (b, bw))| {
                (x - a - aw).abs().total_cmp(&(x - b - bw).abs())
            })
            .map(|(col, (left, width))| (col, left, width))
    }

    pub(super) fn head_resize_cursor(&self, x: f32, y: f32) -> bool {
        match self.head_drag {
            Some(HeadDrag::Resize { .. }) => true,
            Some(HeadDrag::Reorder { .. }) => false,
            None => !self.editing && !self.popup_open() && self.head_edge(x, y).is_some(),
        }
    }

    fn head_gap(&self, x: f32, y: f32) -> Option<(usize, f32)> {
        let head = self.playlist_head_rect()?;
        if !head.contains(x, y) {
            return None;
        }
        let spans = self.playlist.spans(self.playlist_rect()?);
        let mut cols = spans
            .into_iter()
            .enumerate()
            .filter(|&(_, (_, w))| w > 0.0)
            .peekable();
        let &(_, (first, _)) = cols.peek()?;
        if x < first {
            return None;
        }
        let mut last = None;
        for (i, (left, w)) in cols {
            if x < left + w / 2.0 {
                return Some((i, left));
            }
            last = Some((i + 1, left + w));
        }
        last
    }

    pub(super) fn head_move(&mut self, x: f32, y: f32) -> bool {
        let gap = if matches!(self.head_drag, Some(HeadDrag::Reorder { .. })) {
            self.head_gap(x, y)
        } else {
            None
        };
        match &mut self.head_drag {
            Some(HeadDrag::Resize { .. }) => self.dirty = true,
            Some(HeadDrag::Reorder {
                col,
                press_at,
                gap: target,
                moved,
            }) => {
                *moved |= (x - press_at.0).abs().max((y - press_at.1).abs()) >= REORDER_SLOP;
                if *moved {
                    self.dirty |= self.head_press.take().is_some();
                    let gap = gap.filter(|&(i, _)| i != *col && i != *col + 1);
                    self.dirty |= *target != gap;
                    *target = gap;
                }
            }
            None => return false,
        }
        true
    }

    pub(super) fn head_drag_marker(&self) -> Option<f32> {
        match self.head_drag.as_ref()? {
            HeadDrag::Resize {
                press_x,
                left,
                width,
                ..
            } => Some(left + resized_width(*press_x, *width, self.last_pointer.0)),
            HeadDrag::Reorder { gap, .. } => gap.map(|(_, x)| x),
        }
    }

    pub(super) fn head_cancel(&mut self) {
        self.dirty |= self.head_press.take().is_some() | self.head_drag.take().is_some();
    }

    // ---- the left button: size, move or sort ----

    /// A press on the header: held on its column for the release. True when it was the header's.
    pub(super) fn head_mouse_down(&mut self, x: f32, y: f32) -> bool {
        let Some(col) = self.head_at(x, y) else {
            return false;
        };
        // The list keys stay with the playlist, as a press on its rows gives them.
        self.playlist_keys = true;
        self.head_drag = if let Some((col, left, width)) = self.head_edge(x, y) {
            Some(HeadDrag::Resize {
                col,
                press_x: x,
                left,
                width,
            })
        } else {
            col.map(|col| HeadDrag::Reorder {
                col,
                press_at: (x, y),
                gap: None,
                moved: false,
            })
        };
        self.head_press = col.filter(|c| {
            !matches!(self.head_drag, Some(HeadDrag::Resize { .. }))
                && self.sort_script(*c).is_some()
        });
        self.playlist_note = None;
        self.dirty = true;
        true
    }

    /// The release of a header press: a sort when it is still over the column it was pressed on.
    /// True when there was a header press.
    pub(super) fn head_release(&mut self, x: f32, y: f32) -> bool {
        if self.head_drag.is_some() {
            self.head_move(x, y);
        }
        let drag = self.head_drag.take();
        let change = match drag {
            Some(HeadDrag::Resize {
                col,
                press_x,
                width,
                ..
            }) if (x - press_x).abs() >= 1.0 => {
                let id = &self.playlist.columns()[col].id;
                self.columns.set_width(id, resized_width(press_x, width, x))
            }
            Some(HeadDrag::Reorder {
                col,
                gap: Some((gap, _)),
                ..
            }) => {
                let id = &self.playlist.columns()[col].id;
                self.columns.move_shown(id, gap)
            }
            _ => false,
        };
        if change {
            self.playlist.set_columns(self.columns.shown());
            host::columns_set(&self.columns.to_text());
            self.reload_playlist();
        }
        let Some(col) = self.head_press.take() else {
            self.dirty |= drag.is_some();
            return drag.is_some();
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
        if self.sort_script(col).is_none() {
            return;
        }
        let desc = desc.unwrap_or(self.playlist.sorted() == Some((col, false)));
        self.pending.push(Action::PlSort(col, desc));
        self.dirty = true;
    }

    /// The sort script of shown column `col`, None when it does not sort (the playing mark, a
    /// column with no script) or there is no such column.
    pub fn sort_script(&self, col: usize) -> Option<std::ffi::CString> {
        self.playlist
            .columns()
            .get(col)
            .and_then(|c| c.sort_script())
            .map(Into::into)
    }

    /// What foobar2000 made of a sort (win.rs calls this once the sort's own playlist event has
    /// been delivered): the arrow on its column when it sorted, the status bar's note when the
    /// playlist is locked, nothing else otherwise.
    pub fn sort_done(&mut self, col: usize, desc: bool, answer: Sorted) {
        match answer {
            Sorted::Done => {
                self.playlist.set_sorted(Some((col, desc)));
                self.playlist_note = None;
            }
            Sorted::Locked => self.playlist_note = Some(LOCKED_NOTE),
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
        let sortable = col.filter(|c| self.sort_script(*c).is_some());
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
        let sortable = col.filter(|c| self.sort_script(*c).is_some());
        let cols = self.playlist.columns();
        let name = sortable
            .and_then(|c| cols.get(c))
            .map_or("", |c| c.name.as_str());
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
                node(
                    "Edit columns…".into(),
                    true,
                    false,
                    Entry::Command(CMD_EDIT_COLUMNS),
                ),
            ],
        }
    }

    /// Runs a command of the header's menu, for the column it was opened on.
    pub(super) fn run_head_menu(&mut self, col: Option<usize>, id: u32) {
        match (id, col) {
            (CMD_ASC, Some(c)) => self.sort_by(c, Some(false)),
            (CMD_DESC, Some(c)) => self.sort_by(c, Some(true)),
            (CMD_EDIT_COLUMNS, _) => self.open_columns(col),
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
    /// "Custom..." opens a draft seeded by the current preset or the last saved custom scripts.
    pub fn set_grouping(&mut self, g: Grouping) {
        if g == Grouping::Custom {
            self.open_group_form();
            return;
        }
        if self.playlist.grouping() != g {
            self.view.set_grouping(g);
            self.apply_grouping();
        }
    }

    /// The view's grouping as it is now, given to the playlist; saved and the rows read again
    /// when that changed what is asked or drawn.
    pub(super) fn apply_grouping(&mut self) {
        self.save_view();
        if !self
            .playlist
            .set_group_spec(self.view.grouping, self.view.spec())
        {
            return;
        }
        self.reload_playlist();
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "plhead_tests.rs"]
mod tests;

impl App {
    pub(super) fn save_view(&mut self) {
        let text = self.view.to_text();
        if self.view_oversized || text.len() > crate::playlist::view::MAX_TEXT {
            self.playlist_note = Some("Playlist view exceeds 64 KiB. Changes are temporary.");
            self.dirty = true;
            return;
        }
        host::view_set(&text);
    }
}
