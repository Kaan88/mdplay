//! foobar2000's playlists as mdplay shows them (D-037): the tabs over the playlist view and the
//! playlist manager element. The list is foobar2000's own, read whole after `EV_PLAYLISTS` says it
//! changed; this keeps only what the last read gave, the strip's and the manager's scroll, and
//! the geometry both draw and hit-test with. No Win32, no painter: tested without a window.

use crate::host::{self, PlaylistInfo};
use mdshared_ui::gfx::Rect;

/// The playlist manager's element id in the layout.
pub const ELEMENT: &str = "playlists";
/// A tab's width at most, logical px; tabs share a narrower strip evenly.
pub const TAB_W: f32 = 160.0;
/// A tab's width at least; past that the strip scrolls (the wheel, and to the active tab).
pub const TAB_MIN: f32 = 72.0;
/// The manager's row height, the playlist view's.
pub const ROW_H: f32 = crate::playlist::ROW_H;

pub struct Playlists {
    list: Vec<PlaylistInfo>,
    active: Option<usize>,
    playing: Option<usize>,
    /// The list is to be read again before it is next used.
    stale: bool,
    /// The active playlist changed at the last read: the strip and the manager scroll to it.
    reveal: bool,
    /// How far the strip is scrolled, logical px from its left edge.
    strip_scroll: f32,
    /// How far the manager is scrolled, logical px from its top.
    list_scroll: f32,
    /// Counts the reads that changed the list's names or their order (a playlist made, removed,
    /// renamed or moved): what an index taken before one no longer names (D-080).
    edits: u32,
    /// The strip is hidden while there is one playlist (Default UI's option; D-132).
    hide_single: bool,
}

impl Default for Playlists {
    fn default() -> Self {
        Playlists::new()
    }
}

impl Playlists {
    pub fn new() -> Playlists {
        Playlists {
            list: Vec::new(),
            active: None,
            playing: None,
            stale: true,
            reveal: false,
            strip_scroll: 0.0,
            list_scroll: 0.0,
            edits: 0,
            hide_single: true,
        }
    }

    /// The playlists changed (`EV_PLAYLISTS`, a track starting or stopping): read them again.
    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    /// Reads the playlists when they are stale. True when anything shown changed.
    pub fn load(&mut self) -> bool {
        if !self.stale {
            return false;
        }
        self.stale = false;
        let (list, active, playing) = host::pls_read();
        let changed = list != self.list || active != self.active || playing != self.playing;
        if !list
            .iter()
            .map(|p| &p.name)
            .eq(self.list.iter().map(|p| &p.name))
        {
            self.edits = self.edits.wrapping_add(1);
        }
        if active != self.active {
            self.reveal = true;
        }
        self.list = list;
        self.active = active;
        self.playing = playing;
        changed
    }

    /// Whether the last read moved the active playlist (once: the caller scrolls to it).
    pub fn take_reveal(&mut self) -> bool {
        std::mem::take(&mut self.reveal)
    }

    /// The count of edits of the list read so far (see `edits`).
    pub fn edits(&self) -> u32 {
        self.edits
    }

    pub fn count(&self) -> usize {
        self.list.len()
    }

    pub fn get(&self, i: usize) -> Option<&PlaylistInfo> {
        self.list.get(i)
    }

    /// The names in order, to tell an edit of the list from a change of counts alone.
    pub fn names(&self) -> Vec<&str> {
        self.list.iter().map(|p| p.name.as_str()).collect()
    }

    pub fn active(&self) -> Option<usize> {
        self.active
    }

    pub fn playing(&self) -> Option<usize> {
        self.playing
    }

    /// Whether playlist `i` takes a rename / its removal / items, as its locks say.
    pub fn can_rename(&self, i: usize) -> bool {
        self.get(i)
            .is_some_and(|p| p.locks & host::PLS_NO_RENAME == 0)
    }
    pub fn can_remove(&self, i: usize) -> bool {
        self.count() > 1
            && self
                .get(i)
                .is_some_and(|p| p.locks & host::PLS_NO_REMOVE == 0)
    }

    // ---- the tab strip over the playlist view ----

    /// The strip shows with two playlists or more: with one there is nothing to choose between,
    /// and the view looks as the prototype draws it. With the option off (D-132) it shows over
    /// one playlist too, as Default UI's tabs do.
    pub fn strip_shown(&self) -> bool {
        let least = if self.hide_single { 2 } else { 1 };
        self.list.len() >= least
    }

    /// Whether the strip is hidden while there is one playlist.
    pub fn hides_single(&self) -> bool {
        self.hide_single
    }

    /// Hides the strip over one playlist, or shows it there (D-132).
    pub fn set_hide_single(&mut self, on: bool) {
        self.hide_single = on;
    }

    /// One tab's width in `strip`: an even share, between `TAB_MIN` and `TAB_W`.
    pub fn tab_w(&self, strip: Rect) -> f32 {
        let n = self.list.len().max(1) as f32;
        (strip.w / n).clamp(TAB_MIN, TAB_W)
    }

    fn strip_max(&self, strip: Rect) -> f32 {
        (self.list.len() as f32 * self.tab_w(strip) - strip.w).max(0.0)
    }

    /// Tab `i`'s rectangle, scrolled; it may lie outside the strip.
    pub fn tab_rect(&self, strip: Rect, i: usize) -> Rect {
        let w = self.tab_w(strip);
        let s = self.strip_scroll.clamp(0.0, self.strip_max(strip));
        Rect::new(strip.x + i as f32 * w - s, strip.y, w, strip.h)
    }

    pub fn tab_rects(&self, strip: Rect) -> Vec<Rect> {
        (0..self.list.len())
            .map(|i| self.tab_rect(strip, i))
            .collect()
    }

    /// The tab at a point of the strip; none off the strip or right of the last tab.
    pub fn tab_at(&self, strip: Rect, x: f32, y: f32) -> Option<usize> {
        if !strip.contains(x, y) {
            return None;
        }
        (0..self.list.len()).find(|&i| self.tab_rect(strip, i).contains(x, y))
    }

    /// Where a tab dragged to `x` goes: before the tab whose middle is right of it, else at the
    /// end. Held to the strip's ends.
    pub fn tab_gap_at(&self, strip: Rect, x: f32) -> usize {
        let x = x.clamp(strip.x, strip.right());
        (0..self.list.len())
            .find(|&i| x < self.tab_rect(strip, i).cx())
            .unwrap_or(self.list.len())
    }

    /// The x of the edge a tab moved to `gap` lands at.
    pub fn tab_gap_x(&self, strip: Rect, gap: usize) -> f32 {
        self.tab_rect(strip, gap).x
    }

    /// Scrolls the strip by `dx` logical px; true when it moved.
    pub fn scroll_strip(&mut self, strip: Rect, dx: f32) -> bool {
        let max = self.strip_max(strip);
        let old = self.strip_scroll.clamp(0.0, max);
        let new = (old + dx).clamp(0.0, max);
        self.strip_scroll = new;
        (new - old).abs() > 0.01
    }

    /// Scrolls the strip so tab `i` is whole in it; true when it moved.
    pub fn reveal_tab(&mut self, strip: Rect, i: usize) -> bool {
        if i >= self.list.len() {
            return false;
        }
        let r = self.tab_rect(strip, i);
        if r.x < strip.x {
            self.scroll_strip(strip, r.x - strip.x)
        } else if r.right() > strip.right() {
            self.scroll_strip(strip, r.right() - strip.right())
        } else {
            false
        }
    }

    // ---- the playlist manager ----

    fn list_max(&self, view: Rect) -> f32 {
        (self.list.len() as f32 * ROW_H - view.h).max(0.0)
    }

    /// Row `i`'s rectangle in the manager, scrolled; it may lie outside the view.
    pub fn row_rect(&self, view: Rect, i: usize) -> Rect {
        let s = self.list_scroll.clamp(0.0, self.list_max(view));
        Rect::new(view.x, view.y + i as f32 * ROW_H - s, view.w, ROW_H)
    }

    /// The playlist at a point of the manager; none off it or below the last row.
    pub fn row_at(&self, view: Rect, x: f32, y: f32) -> Option<usize> {
        if !view.contains(x, y) {
            return None;
        }
        (0..self.list.len()).find(|&i| self.row_rect(view, i).contains(x, y))
    }

    /// Where a playlist dragged to `y` goes in the manager: before the row whose middle is below
    /// it, else at the end. Held to the view.
    pub fn row_gap_at(&self, view: Rect, y: f32) -> usize {
        let y = y.clamp(view.y, view.bottom());
        (0..self.list.len())
            .find(|&i| y < self.row_rect(view, i).cy())
            .unwrap_or(self.list.len())
    }

    /// The y of the edge a playlist moved to `gap` lands at.
    pub fn row_gap_y(&self, view: Rect, gap: usize) -> f32 {
        self.row_rect(view, gap).y
    }

    /// Scrolls the manager by `dy` logical px; true when it moved.
    pub fn scroll_list(&mut self, view: Rect, dy: f32) -> bool {
        let max = self.list_max(view);
        let old = self.list_scroll.clamp(0.0, max);
        let new = (old + dy).clamp(0.0, max);
        self.list_scroll = new;
        (new - old).abs() > 0.01
    }

    /// Scrolls the manager so row `i` is whole in it; true when it moved.
    pub fn reveal_row(&mut self, view: Rect, i: usize) -> bool {
        if i >= self.list.len() {
            return false;
        }
        let r = self.row_rect(view, i);
        if r.y < view.y {
            self.scroll_list(view, r.y - view.y)
        } else if r.bottom() > view.bottom() {
            self.scroll_list(view, r.bottom() - view.bottom())
        } else {
            false
        }
    }
}

/// `v` held to `lo..=hi`, `lo` winning when a view too small leaves `hi` below it (where `clamp`
/// would panic): a gap line's place in a strip or manager of a pixel or two.
pub fn held(v: f32, lo: f32, hi: f32) -> f32 {
    v.min(hi).max(lo)
}

/// Where a playlist dragged from `from` to the gap `to` ends up, for the shim's move: None when it
/// stays where it is (its own gap or the one after it).
pub fn move_to(from: usize, to: usize, count: usize) -> Option<usize> {
    (from < count && to <= count && to != from && to != from + 1).then_some(to)
}

#[cfg(test)]
mod tests;
