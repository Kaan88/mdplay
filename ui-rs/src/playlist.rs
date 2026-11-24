//! The playlist view: the active playlist's rows, drawn with the Painter (D-016), in columns
//! (D-017) under a header row per album group (D-018).
//!
//! Virtualised: [`Playlist::load`] asks foobar2000 for the rows a view of a given rectangle shows
//! and nothing else — no cell is formatted before it can be seen, and a 100 000-track playlist
//! costs the same as a ten-track one. The cells are kept until the playlist itself changes
//! (`invalidate`), so scrolling back over a row costs no host call at all. The album groups are
//! read once per change (`invalidate`, or `groups_changed` when a build off the main thread is
//! done), never per load: the row map turns them into rows with a binary search per lookup.
//!
//! Everything here is state and geometry in logical px; the only host access is `load`. Painting
//! reads what `load` read, so a paint never calls into foobar2000. foobar2000 owns the playlist:
//! this draws it, selects in it and plays from it, and stores nothing (D-001, D-008).

pub mod columns;
pub mod rows;

use crate::host::{self, Groups};
use crate::theme::{self, ACCENT, BG, LINE, MUTED, TEXT};
use columns::{COLUMNS, GROUP, PAD, SCRIPTS};
use mdshared_ui::gfx::{Face, Painter, Rect};
use mdshared_ui::scroll;
use mdshared_ui::theme::Palette;
use rows::{Row, RowMap};
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;

/// The element id the layout names this view by.
pub const ELEMENT: &str = "playlist";
/// One row's height in logical px; a header row is one row too, so all the arithmetic is uniform.
pub const ROW_H: f32 = 22.0;
/// Rows one wheel notch moves.
pub const WHEEL_ROWS: f32 = 3.0;
/// What the empty playlist says.
pub const EMPTY: &str = "The active playlist is empty.";
/// Formatted rows (and, apart, headers) kept at once: several screens' worth, so scrolling back
/// is free, and bounded, so a long scroll cannot grow the view.
const MAX_TEXT: usize = 256;
/// The right-hand band the scrollbar is drawn in, which the text keeps clear of.
const GUTTER: f32 = 16.0;

/// One formatted cell, with its width once a paint has measured it (NaN until then). `paint` is
/// `&self`, hence the `Cell`; a steady repaint measures nothing.
struct Cached {
    s: String,
    w: Cell<f32>,
}

impl Cached {
    fn new(s: String) -> Cached {
        Cached {
            s,
            w: Cell::new(f32::NAN),
        }
    }
}

/// The playlist view's own state: where it is scrolled to, and what foobar2000 last said.
pub struct Playlist {
    /// Pixels scrolled above the first row.
    scroll: f32,
    /// Items in the active playlist.
    count: usize,
    /// The focused item, and the one that is playing; both from foobar2000.
    focus: Option<usize>,
    playing: Option<usize>,
    /// One selection flag per item from `sel_first`, read for the items on screen.
    sel_first: usize,
    sel: Vec<bool>,
    /// The rows: which is a header and which an item. Used only while built for `count` items.
    map: RowMap,
    /// The groups must be asked for again on the next load that has a view.
    groups_stale: bool,
    /// Header texts already formatted, by the group's first item.
    heads: HashMap<usize, String>,
    /// Cells already formatted, one per text column, by item index.
    text: HashMap<usize, Vec<Cached>>,
    /// The Painter scale the cached widths were measured at.
    wscale: Cell<f32>,
    /// A selection made here that the host has not confirmed yet: while it is set, that row alone
    /// is drawn selected and focused, so a click shows at once instead of after the round trip.
    overlay: Option<usize>,
    /// A scrollbar drag in progress: the pointer's distance from the thumb's top.
    drag: Option<f32>,
}

impl Default for Playlist {
    fn default() -> Playlist {
        Playlist {
            scroll: 0.0,
            count: 0,
            focus: None,
            playing: None,
            sel_first: 0,
            sel: Vec::new(),
            map: RowMap::default(),
            groups_stale: true,
            heads: HashMap::new(),
            text: HashMap::new(),
            wscale: Cell::new(f32::NAN),
            overlay: None,
            drag: None,
        }
    }
}

/// An item index from a host value: anything outside the playlist is none.
fn index(v: i32, count: usize) -> Option<usize> {
    usize::try_from(v).ok().filter(|i| *i < count)
}

impl Playlist {
    /// Reads the active playlist for the rows a view of `rect` shows, and returns whether anything
    /// drawn changed. Only those rows are formatted. `None` means the view is not in the layout,
    /// so only the count, focus and playing item are read (and the groups stay as they are).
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
        // Whatever moved the count without an event, a map built for another count is not used,
        // and the next visible load (this one) asks for the groups again.
        if self.map.count() != self.count {
            self.groups_stale = true;
        }
        if self.groups_stale {
            // Asked once per change, never per load: a pending build is announced by EV_GROUPS,
            // which sets this again, so nothing polls while it runs (D-011).
            self.groups_stale = false;
            let new = match host::pl_groups(GROUP) {
                Groups::Ready(starts) => {
                    RowMap::grouped(self.count, starts).unwrap_or_else(|| RowMap::flat(self.count))
                }
                // The headers already drawn stay while the item count is the same (re-formatted
                // for the new items): an info burst on a large playlist moves no row.
                Groups::Pending if self.map.count() == self.count => self.map.clone(),
                Groups::Pending | Groups::Off => RowMap::flat(self.count),
            };
            if self.set_map(new) {
                changed = true;
            }
        }
        let top = max_scroll(self.rows(), rect);
        if self.scroll > top || self.scroll < 0.0 || !self.scroll.is_finite() {
            self.scroll = if self.scroll.is_finite() {
                self.scroll.clamp(0.0, top)
            } else {
                0.0
            };
            changed = true;
        }
        let (first, shown) = self.window(rect);
        let (items, _) = self.contents(first, shown);
        if items.is_empty() {
            self.sel_first = 0;
            self.sel.clear();
        } else {
            match host::pl_selection(items.start, items.len()) {
                Some((total, sel)) => {
                    if total != self.count {
                        self.count = total;
                        self.groups_stale = true;
                        changed = true;
                    }
                    if self.sel_first != items.start || self.sel != sel {
                        self.sel_first = items.start;
                        self.sel = sel;
                        changed = true;
                    }
                }
                // The read failed. The count `pl_count` answered stands, and the flags are
                // dropped rather than drawn: a failed selection read must not turn the playlist
                // into an empty one. Only a row that was drawn selected changes a pixel.
                None => {
                    let had = self.sel.iter().any(|s| *s);
                    self.sel_first = items.start;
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

    /// Installs a new row map, keeping the item at the top of the window where it was: the anchor
    /// is the top row's item (a header's group's first item), and the scroll moves by the headers
    /// that came or went above it. When the anchor is the first item of an album and the old map
    /// drew no header above it, its new header becomes the top row instead, so groups arriving
    /// under a view at the top (or at an album's first track) do not hide that album's header
    /// above the window. Returns whether the map changed.
    fn set_map(&mut self, new: RowMap) -> bool {
        if new == self.map {
            return false;
        }
        let old = &self.map;
        if old.count() > 0 && new.count() > 0 && self.scroll.is_finite() {
            let top = (self.scroll.max(0.0) / ROW_H).floor() as usize;
            let anchor = match old.row(top) {
                Some(Row::Item(i)) => i,
                Some(Row::Header(g)) => old.group_start(g).unwrap_or(0),
                None => old.count() - 1,
            };
            let i = anchor.min(new.count() - 1);
            let shown_head = i == anchor
                && old.row(top) == Some(Row::Item(i))
                && new.is_start(i)
                && !old.is_start(i);
            let head = if shown_head { 1.0 } else { 0.0 };
            self.scroll += (new.row_of(i) as f32 - old.row_of(i) as f32 - head) * ROW_H;
            self.scroll = self.scroll.max(0.0);
        }
        self.map = new;
        true
    }

    /// Forgets the formatted cells and headers, and the groups: the playlist's items changed, so
    /// nothing cached can be trusted. Selection survives, since it is about items, not their text.
    pub fn invalidate(&mut self) {
        self.text.clear();
        self.heads.clear();
        self.groups_stale = true;
    }

    /// The groups a pending build was making are ready (EV_GROUPS): only they are read again. No
    /// item changed (that would have been its own EV_PLAYLIST), so the cells stay.
    pub fn groups_changed(&mut self) {
        self.groups_stale = true;
    }

    /// The row map as it applies now: a map built for another item count is never used.
    fn map(&self) -> Cow<'_, RowMap> {
        if self.map.count() == self.count {
            Cow::Borrowed(&self.map)
        } else {
            Cow::Owned(RowMap::flat(self.count))
        }
    }

    /// Rows in the view: items and headers.
    pub fn rows(&self) -> usize {
        self.map().rows()
    }

    /// The rows a view of `rect` shows at the current scroll: the first row and how many.
    fn window(&self, rect: Rect) -> (usize, usize) {
        let (first, shown) = visible_rows(rect, self.scroll);
        let shown = shown.min(self.rows().saturating_sub(first));
        (first, shown)
    }

    /// What `shown` rows from `first` hold: the items of their item rows (contiguous), and the
    /// groups whose header rows are among them.
    fn contents(&self, first: usize, shown: usize) -> (Range<usize>, Range<usize>) {
        let map = self.map();
        let (mut items, mut groups): (Option<Range<usize>>, Option<Range<usize>>) = (None, None);
        for r in first..first + shown {
            match map.row(r) {
                Some(Row::Item(i)) => {
                    items = Some(items.map_or(i..i + 1, |a| a.start..i + 1));
                }
                Some(Row::Header(g)) => {
                    groups = Some(groups.map_or(g..g + 1, |a| a.start..g + 1));
                }
                None => break,
            }
        }
        (items.unwrap_or(0..0), groups.unwrap_or(0..0))
    }

    /// Formats the cells of the item rows and the texts of the header rows among `shown` rows
    /// from `first` that are not known yet; returns whether any was. Each cache is trimmed
    /// *before* the rows are formatted: dropping it afterwards would throw away the very window
    /// that is about to be drawn, leaving every visible row blank.
    fn format(&mut self, first: usize, shown: usize) -> bool {
        let (items, groups) = self.contents(first, shown);
        let starts: Vec<usize> = {
            let map = self.map();
            groups.filter_map(|g| map.group_start(g)).collect()
        };
        if self.text.len() + items.len() > MAX_TEXT {
            self.text.retain(|i, _| items.contains(i));
        }
        if self.heads.len() + starts.len() > MAX_TEXT {
            self.heads.retain(|s, _| starts.contains(s));
        }
        let mut fresh = false;
        for i in items {
            if let std::collections::hash_map::Entry::Vacant(e) = self.text.entry(i) {
                // A row the host could not answer is stored blank, so it is not asked for again
                // until the playlist changes.
                let cells = host::pl_format_row(i, &SCRIPTS)
                    .unwrap_or_else(|| vec![String::new(); SCRIPTS.len()]);
                e.insert(cells.into_iter().map(Cached::new).collect());
                fresh = true;
            }
        }
        for s in starts {
            if let std::collections::hash_map::Entry::Vacant(e) = self.heads.entry(s) {
                e.insert(host::pl_group_text(s, GROUP).unwrap_or_default());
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

    /// The first text column's cell already formatted for `item` (empty until the row has been
    /// on screen).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn title(&self, item: usize) -> &str {
        self.cell(item, 0)
    }

    /// Text column `k`'s cell already formatted for `item` (empty until it has been on screen).
    pub fn cell(&self, item: usize, k: usize) -> &str {
        self.text
            .get(&item)
            .and_then(|v| v.get(k))
            .map_or("", |c| c.s.as_str())
    }

    /// The header text already formatted for the group starting at item `start`.
    pub fn head(&self, start: usize) -> &str {
        self.heads.get(&start).map_or("", String::as_str)
    }

    /// Shows `item` as the selected and focused one at once; the caller asks the host to match.
    pub fn mark_selected(&mut self, item: usize) {
        if item < self.count {
            self.overlay = Some(item);
            self.focus = Some(item);
        }
    }

    /// What the row at a point shows, if the view has one there.
    pub fn row_kind_at(&self, rect: Rect, x: f32, y: f32) -> Option<Row> {
        if !rect.contains(x, y) || y < rect.y || y >= rect.bottom() {
            return None;
        }
        let offset = y - rect.y + self.scroll;
        if offset.is_nan() || offset < 0.0 {
            return None;
        }
        self.map().row((offset / ROW_H).floor() as usize)
    }

    /// The item at a point, if the view has one there: none on a header.
    pub fn row_at(&self, rect: Rect, x: f32, y: f32) -> Option<usize> {
        match self.row_kind_at(rect, x, y)? {
            Row::Item(i) => Some(i),
            Row::Header(_) => None,
        }
    }

    /// Scrolls by `rows` (positive is down), keeping the view inside the playlist; returns whether
    /// it moved, so a wheel at an end asks for no repaint.
    pub fn scroll_by(&mut self, rows: f32, rect: Rect) -> bool {
        let want = (self.scroll + rows * ROW_H).clamp(0.0, max_scroll(self.rows(), rect));
        if !want.is_finite() || (want - self.scroll).abs() < 0.01 {
            return false;
        }
        self.scroll = want;
        true
    }

    /// Scrolls so the focused row is whole (and, when it is the first of its album, the header
    /// above it too, unless the view is too short for both: then the item row wins), then formats
    /// the rows that came into view. Returns whether anything drawn changed.
    pub fn reveal(&mut self, rect: Rect) -> bool {
        let mut changed = false;
        if let Some(i) = self.focus() {
            let map = self.map();
            let r = map.row_of(i);
            let head = if map.is_start(i) { 1 } else { 0 };
            let bottom = (r + 1) as f32 * ROW_H;
            let mut top = (r - head.min(r)) as f32 * ROW_H;
            if bottom - top > rect.h {
                top = r as f32 * ROW_H;
            }
            let want = if top < self.scroll {
                top
            } else if bottom > self.scroll + rect.h {
                bottom - rect.h
            } else {
                self.scroll
            };
            let want = want.clamp(0.0, max_scroll(map.rows(), rect));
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

    /// The scrollbar's track and thumb, when the rows are longer than the view.
    fn bar(&self, rect: Rect) -> Option<(Rect, Rect)> {
        scroll::scrollbar(rect, self.rows() as f32 * ROW_H, rect.h, self.scroll)
    }

    /// Whether a point is on the scrollbar rather than on a row.
    pub fn on_scrollbar(&self, rect: Rect, x: f32, y: f32) -> bool {
        self.bar(rect).is_some_and(|(track, _)| {
            x >= track.x && x <= track.right() && y >= track.y && y <= track.bottom()
        })
    }

    /// The items group `g` holds: its first item and how many. None when there is no such group
    /// (a flat view has none). A right press on a header selects exactly this, as Default UI does
    /// (D-020).
    pub fn group_range(&self, g: usize) -> Option<(usize, usize)> {
        let map = self.map();
        let start = map.group_start(g)?;
        let end = map.group_start(g + 1).unwrap_or(self.count);
        Some((start, end.saturating_sub(start)))
    }

    /// The rectangle item `item` is drawn in, in logical px, when it is whole inside a view of
    /// `rect`: where the keyboard's menu opens (`context_key`), and nothing is asked of a row the
    /// view does not show.
    pub fn item_rect(&self, rect: Rect, item: usize) -> Option<Rect> {
        if item >= self.count {
            return None;
        }
        let y = rect.y + self.map().row_of(item) as f32 * ROW_H - self.scroll;
        let r = Rect::new(rect.x, y, rect.w, ROW_H);
        let whole = y >= rect.y - 0.01 && r.bottom() <= rect.bottom() + 0.01;
        whole.then_some(r)
    }

    /// A press inside the view. On the scrollbar it starts a drag and returns None; on an item
    /// row it returns the item the caller should select; on a header, None.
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
        let rows = self.rows();
        let want = scroll::offset_for_thumb(track, thumb.h, y - grab, rows as f32 * ROW_H, rect.h)
            .clamp(0.0, max_scroll(rows, rect));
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

    /// Draws the rows this view has read: the headers, the cells in their columns, the playing
    /// mark, the selection and the focus, and the scrollbar. No host call: everything drawn was
    /// read by [`Playlist::load`].
    pub fn paint(&self, p: &mut Painter, r: Rect, pal: &Palette) {
        if r.w < 2.0 || r.h < 2.0 {
            return;
        }
        p.fill(r, BG);
        if self.count == 0 {
            p.text_center(Face::Ui, 13.0, r, EMPTY, MUTED);
            return;
        }
        // Widths are measured in the Painter's units: a new scale measures them again.
        if self.wscale.get() != p.scale {
            for c in self.text.values().flatten() {
                c.w.set(f32::NAN);
            }
            self.wscale.set(p.scale);
        }
        let bar = self.bar(r);
        let gutter = if bar.is_some() { GUTTER } else { 0.0 };
        // Pure geometry, so a resize re-formats nothing.
        let spans = columns::spans(&COLUMNS, r.x, (r.w - gutter).max(0.0));
        let map = self.map();
        let (first, shown) = visible_rows(r, self.scroll);
        let last = (first + shown).min(map.rows());
        let clip = p.clip(r);
        for ri in first..last {
            let y = r.y + ri as f32 * ROW_H - self.scroll;
            let row = Rect::new(r.x, y, r.w, ROW_H);
            match map.row(ri) {
                Some(Row::Header(g)) => {
                    let start = map.group_start(g).unwrap_or(0);
                    self.paint_header(p, row, gutter, self.head(start));
                }
                Some(Row::Item(i)) => self.paint_item(p, row, i, &spans, gutter),
                None => break,
            }
        }
        p.restore(clip);
        if let Some((track, thumb)) = bar {
            scroll::draw_scrollbar(p, pal, track, thumb, self.is_dragging());
        }
    }

    /// A group's header row: its text in semibold, then a hairline to the right edge. Never
    /// selected, focused or marked playing.
    fn paint_header(&self, p: &mut Painter, row: Rect, gutter: f32, text: &str) {
        let x = row.x + PAD;
        let drawn = p.text(
            Face::Semibold,
            13.0,
            x,
            row.cy(),
            text,
            TEXT,
            (row.w - gutter - 2.0 * PAD).max(0.0),
        );
        let x0 = if text.is_empty() { x } else { x + drawn + 8.0 };
        let x1 = row.right() - gutter - PAD;
        if x1 - x0 >= 16.0 {
            let hair = p.px();
            p.fill(Rect::new(x0, row.cy().round(), x1 - x0, hair), LINE);
        }
    }

    /// An item row: the playing fill and mark, the selection tint, each text cell inside its own
    /// span (so nothing spills into a neighbour), and the focus frame.
    fn paint_item(&self, p: &mut Painter, row: Rect, i: usize, spans: &[(f32, f32)], gutter: f32) {
        if self.playing == Some(i) {
            p.fill(row, theme::PLAYING);
            let (cx, cy) = (row.x + 11.0, row.cy());
            p.polygon(
                &[(cx - 3.5, cy - 4.5), (cx - 3.5, cy + 4.5), (cx + 4.5, cy)],
                ACCENT,
            );
        }
        if self.is_selected(i) {
            p.fill_a(row, ACCENT, 0.16);
        }
        if let Some(cells) = self.text.get(&i) {
            let texts = COLUMNS
                .iter()
                .zip(spans)
                .filter(|(c, _)| matches!(c.cell, columns::Cell::Text(_)));
            for ((col, &(sx, sw)), cell) in texts.zip(cells) {
                if sw <= 0.0 || cell.s.is_empty() {
                    continue;
                }
                let mut w = cell.w.get();
                if w.is_nan() {
                    w = p.measure(Face::Ui, 13.0, &cell.s);
                    cell.w.set(w);
                }
                let (x, max) = columns::text_x(col.align, sx, sw, w);
                // A text that fits is drawn without measuring it again.
                let max = if w <= max { f32::INFINITY } else { max };
                let old = p.clip(Rect::new(sx, row.y, sw, row.h));
                p.text(Face::Ui, 13.0, x, row.cy(), &cell.s, TEXT, max);
                p.restore(old);
            }
        }
        if self.focus() == Some(i) {
            focus_frame(p, row, gutter);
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

/// The rows a view of `rect` covers from `scroll`: the first row and how many (a partly visible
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

/// How far a view of `rows` rows (items and headers) can scroll before its last row reaches the
/// bottom.
pub fn max_scroll(rows: usize, rect: Rect) -> f32 {
    (rows as f32 * ROW_H - rect.h).max(0.0)
}

/// Rows one page key moves: a whole view, at least one row.
pub fn page(rect: Rect) -> usize {
    (rect.h / ROW_H).floor().max(1.0) as usize
}

#[cfg(test)]
mod tests;
