//! The playlist view: the active playlist's rows, drawn with the Painter (D-016), in columns
//! (D-017) under a header row per album group (D-018), below a column header that sorts the
//! playlist and whose menu chooses the grouping (D-058).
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
mod tip;
pub mod view;

use crate::art::{ArtCache, REQUESTS_PER_LOAD};
use crate::host::{self, Groups};
use crate::theme::{Rows, Scrollbars, Skin};
use columns::{COLUMNS, Col, Columns, Kind, PAD, SCRIPTS};
use mdshared_ui::anim::Animator;
use mdshared_ui::gfx::{Face, LIGHT_SHADOW, Painter, Path, Rect, Rgb, Shade, mix};
use mdshared_ui::scroll;
use mdshared_ui::theme::Palette;
use rows::{Row, RowMap};
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::ops::Range;
use std::time::Instant;
use view::{GroupSpec, Grouping};

/// The element id the layout names this view by.
pub const ELEMENT: &str = "playlist";
/// One row's height in logical px; a header row is one row too, so all the arithmetic is uniform.
pub const ROW_H: f32 = 22.0;
/// How far a subgroup's header text starts in from a group's, in logical px (D-190).
const SUB_INDENT: f32 = 12.0;
/// The column header's height over the rows, in logical px (D-058).
pub const HEAD_H: f32 = 24.0;
/// The column header's text size: the layout chips' 12 px, a step under the rows' 13.
const HEAD_TEXT: f32 = 12.0;
/// The sort arrow's width, over the middle of its column's name, in logical px.
const ARROW_W: f32 = 8.0;

/// The playlist element's area split into its column header and its rows (D-058): the header
/// across the top when the area has room for it and a row, else no header and every pixel rows.
pub fn split_head(r: Rect) -> (Option<Rect>, Rect) {
    if r.w <= 0.0 || r.h < HEAD_H + ROW_H || !r.h.is_finite() {
        return (None, r);
    }
    (
        Some(Rect::new(r.x, r.y, r.w, HEAD_H)),
        Rect::new(r.x, r.y + HEAD_H, r.w, r.h - HEAD_H),
    )
}
/// Rows one wheel notch moves.
pub const WHEEL_ROWS: f32 = 3.0;
/// What the empty playlist says.
pub const EMPTY: &str = "The active playlist is empty.";
/// Formatted rows (and, apart, headers) kept at once: several screens' worth, so scrolling back
/// is free, and bounded, so a long scroll cannot grow the view.
const MAX_TEXT: usize = 256;
/// The right-hand band the scrollbar is drawn in, which the text keeps clear of.
const GUTTER: f32 = 16.0;
/// The blank margin around an album's cover, inside its column (logical px, D-021).
pub const ART_PAD: f32 = 6.0;
/// The square a cover is fitted inside (logical px), unless the look sets another (D-076).
pub const ART_SIZE: f32 = 88.0;
/// What the cover column takes from the left of every track and pad row, at [`ART_SIZE`].
pub const ART_COL: f32 = ART_SIZE + 2.0 * ART_PAD;
/// The width the five columns need before they are cut: their fixed widths, the two flexible ones
/// at their minimum and the scrollbar's band. A view narrower than this plus [`ART_COL`] keeps the
/// columns and shows no covers: the art column never takes room the columns need (D-021 §4.3).
#[cfg_attr(not(test), allow(dead_code))]
fn columns_min() -> f32 {
    cols_min(&COLUMNS)
}

/// The width columns `cols` need before they are cut (D-180): what [`columns_min`] is for any
/// model, each flexible one at its minimum.
fn cols_min<C: columns::HasWidth>(cols: &[C]) -> f32 {
    let (fixed, flex) = cols
        .iter()
        .fold((0.0f32, 0.0f32), |(f, n), c| match c.width() {
            columns::Width::Fixed(w) => (f + w.max(0.0), n),
            columns::Width::Flex(_) => (f, n + 1.0),
        });
    fixed + flex * columns::FLEX_MIN + GUTTER
}

/// Whether a view `w` wide (less the scrollbar's band) has room for a cover column `col` wide
/// beside columns needing `min`. The one test both the map (pad rows) and the paint use; a hidden
/// column (0) never has room.
fn art_room(w: f32, gutter: f32, col: f32, min: f32) -> bool {
    col > 0.0 && w - gutter >= col + min
}

/// The rows a cover column `col` wide asks of an album at least under its header.
fn art_rows(col: f32) -> usize {
    (col.max(0.0) / ROW_H).ceil() as usize
}

/// Rows a group has under its header at least, so a cover is never cut by the next album's
/// header: the column's height over a row, rounded up.
/// A soft cover's shadow ([`Skin::soft_covers`]): the prototype's `0 2px 8px` at half, times
/// the look's strength.
pub const COVER_SHADOW: [Shade; 1] = [Shade::new(0.0, 2.0, 8.0, 0.5)];
/// A soft cover's corners at most: the prototype's `min(var(--r), 6px)`.
pub const COVER_RADIUS: f32 = 6.0;
#[cfg_attr(not(test), allow(dead_code))]
pub const ART_ROWS: usize = (ART_COL as usize).div_ceil(ROW_H as usize);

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

/// Where a drop would land (D-036): before item `to` (the item count: at the end), the marker
/// drawn at the top edge of row `line`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Insert {
    pub to: usize,
    pub line: usize,
}

/// How far from the view's top or bottom edge a dragged row starts scrolling it, in logical px.
pub const EDGE: f32 = ROW_H;

/// How far the drop marker stops short of the selection band's ends, in logical px.
const MARK_INSET: f32 = 2.0;

/// The playlist view's own state: where it is scrolled to, and what foobar2000 last said.
pub struct Playlist {
    /// Pixels scrolled above the first row.
    scroll: f64,
    /// Items in the active playlist.
    count: usize,
    /// The focused item, and the one that is playing; both from foobar2000.
    focus: Option<usize>,
    playing: Option<usize>,
    /// The item that was playing before the last read: whether its row was on screen is what lets
    /// a new track's row follow it, as Default UI does (D-050).
    prev_playing: Option<usize>,
    /// Selection flags in consecutive visible item ranges.
    singleton: bool,
    sel: Vec<(usize, Vec<bool>)>,
    /// Selected tracks as of the last selection callback or structural change.
    fold_mask: Option<FoldSelection>,
    /// Selection in collapsed headers already seen with the current map and mask.
    selected_folds: HashMap<Row, bool>,
    /// The rows: which is a header and which an item. Used only while built for `count` items.
    map: RowMap,
    /// Fold state to reuse if a pending metadata rebuild returns the same group boundaries.
    pending_folds: Option<RowMap>,
    /// The groups must be asked for again on the next load that has a view.
    groups_stale: bool,
    /// The last group answer was "not ready yet": the rows drawn are the flat ones or a map built
    /// for another state, so a row is not where it will be (D-050).
    groups_pending: bool,
    /// Where the top track was before a structural refresh temporarily hid the headers.
    rebuild_anchor: Option<TrackAnchor>,
    /// Header texts already formatted, by the group's first item.
    heads: HashMap<usize, String>,
    /// Subgroup header texts already formatted, by the subgroup's first item (D-190).
    subs: HashMap<usize, String>,
    /// The keys covers are kept under where a header's text is not one (`GroupSpec::cover_keyed`),
    /// by the cover unit's first item (D-190).
    cover_keys: HashMap<usize, String>,
    /// Cells already formatted, one per text column, by item index.
    text: HashMap<usize, Vec<Cached>>,
    /// The Painter scale the cached widths were measured at.
    wscale: Cell<f32>,
    /// A selection made here that the host has not confirmed yet: a click's one item, Shift's
    /// range, a Ctrl+click's toggle or a header's album, drawn as the host's own reply will be, so
    /// the press or the key shows at once instead of after the round trip (D-052, D-085).
    overlay: Option<Overlay>,
    /// The playback queue's marks: each queued item of the active playlist and its first place in
    /// the queue (0 next), read on the queue's own event and on a change of the items (D-085).
    queue: HashMap<usize, usize>,
    /// The scrollbar's hover, thumb grab or held track press.
    bar_pointer: scroll::BarPointer,
    /// Last idle pointer position in the playlist's viewport, in logical pixels.
    bar_hover_point: Option<(f32, f32)>,
    /// Wheel or keys took over scrolling while the track was held.
    track_repeat_interrupted: bool,
    /// The drop marker a row drag shows, while one is moving.
    insert: Option<Insert>,
    /// The album covers, by album key, and the jobs still waiting for one (D-021).
    art: ArtCache,
    /// The Painter scale the art size is asked in (a DPI change asks for the new size).
    scale: f32,
    /// The cover column's square, logical px; 0 hides the column (D-076).
    art_side: f32,
    /// How the rows are grouped (D-059): the key script the groups are asked for by.
    grouping: Grouping,
    /// What that grouping asks and draws: its scripts and its levels (D-190, D-191). None is the
    /// flat list.
    spec: Option<GroupSpec>,
    /// The grouping changed and its groups have not arrived: the headers drawn are the old key's,
    /// so a build still running draws the rows flat rather than keep them (D-059).
    regrouping: bool,
    /// The column the playlist was last sorted by here and whether descending, drawn as an arrow
    /// in its header until the playlist's items change (D-058).
    sorted: Option<(usize, bool)>,
    /// The columns drawn, in order (D-180): the model's shown ones.
    cols: Vec<Col>,
    /// The scripts of the columns that have one, in order: what one row's format call takes.
    scripts: Vec<CString>,
}

impl Default for Playlist {
    fn default() -> Playlist {
        Playlist {
            scroll: 0.0,
            count: 0,
            focus: None,
            playing: None,
            prev_playing: None,
            singleton: false,
            sel: Vec::new(),
            fold_mask: None,
            selected_folds: HashMap::new(),
            map: RowMap::default(),
            pending_folds: None,
            groups_stale: true,
            groups_pending: false,
            rebuild_anchor: None,
            heads: HashMap::new(),
            subs: HashMap::new(),
            cover_keys: HashMap::new(),
            text: HashMap::new(),
            wscale: Cell::new(f32::NAN),
            overlay: None,
            queue: HashMap::new(),
            bar_pointer: scroll::BarPointer::new(),
            bar_hover_point: None,
            track_repeat_interrupted: false,
            insert: None,
            art: ArtCache::default(),
            scale: 1.0,
            art_side: ART_SIZE,
            grouping: Grouping::ArtistAlbum,
            spec: Grouping::ArtistAlbum.spec(),
            regrouping: false,
            sorted: None,
            cols: Vec::new(),
            scripts: Vec::new(),
        }
        .with_columns(Columns::default().shown())
    }
}

/// Type-to-find's columns: their places in [`SCRIPTS`] (artist/album and title) and their scripts.
/// Matched from a row's cells while the columns drawn hold these scripts, else formatted apart.
const FIND_CELLS: [usize; 2] = [0, 2];
const FIND_SCRIPTS: [&std::ffi::CStr; 2] = [SCRIPTS[FIND_CELLS[0]], SCRIPTS[FIND_CELLS[1]]];

/// `s` folded for type-to-find, a character at a time: lower case, the Turkish dotted and dotless
/// i both `i` (the dot above that `İ` lowers to dropped), a final sigma a sigma. Used on what is
/// typed and on the cells alike, so İ, I, ı and i match each other.
pub fn fold(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars()
        .map(|c| match c {
            'ı' | 'İ' => 'i',
            'ς' => 'σ',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .filter(|c| *c != '\u{307}')
}

/// Whether `cell`, leading spaces skipped and folded, starts with `needle` (already folded).
pub fn starts_with(cell: &str, needle: &str) -> bool {
    let mut cell = fold(cell.trim_start());
    needle.chars().all(|n| cell.next() == Some(n))
}

/// An item index from a host value: anything outside the playlist is none.
fn index(v: i32, count: usize) -> Option<usize> {
    usize::try_from(v).ok().filter(|i| *i < count)
}

#[derive(Clone, Copy)]
struct TrackAnchor {
    item: usize,
    offset: f64,
    pending_scroll: f64,
}

struct FoldSelection {
    words: Vec<u64>,
    sole_item: Option<usize>,
}

impl FoldSelection {
    fn new(words: Vec<u64>) -> Self {
        let mut nonzero = words
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, word)| word != 0);
        let sole_item = nonzero
            .next()
            .filter(|&(_, word)| word.is_power_of_two() && nonzero.next().is_none())
            .map(|(index, word)| index * 64 + word.trailing_zeros() as usize);
        Self { words, sole_item }
    }
}

fn selection_in(mask: &[u64], first: usize, count: usize) -> bool {
    let Some(last) = count.checked_sub(1).map(|n| first + n) else {
        return false;
    };
    let start_mask = u64::MAX << (first % 64);
    let end_mask = u64::MAX >> (63 - last % 64);
    match mask.get(first / 64..=last / 64) {
        Some([word]) => word & start_mask & end_mask != 0,
        Some([start, middle @ .., end]) => {
            start & start_mask != 0 || end & end_mask != 0 || middle.iter().any(|&word| word != 0)
        }
        _ => false,
    }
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
        self.singleton = false;
        let mut changed = (count, focus, playing) != (self.count, self.focus, self.playing);
        // The item that played before the one read now, whatever came between: a stop leaves the
        // one that was playing (A, stop, B still answers for A's row), and so does the next track
        // (D-050). Nothing is recorded until something has played.
        if playing != self.playing
            && let Some(old) = self.playing
        {
            self.prev_playing = Some(old);
        }
        if count != self.count {
            self.scrollbar_cancel_hold();
            self.selection_changed();
        }
        self.count = count;
        self.focus = focus;
        self.playing = playing;
        let Some(rect) = rect else {
            self.sel.clear();
            return changed | self.scrollbar_leave();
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
            // Pads exist for the covers alone: a view with no room for the column has none either.
            let gutter = if self.bar(rect).is_some() {
                GUTTER
            } else {
                0.0
            };
            let col = self.art_col_width();
            let min_rows = if art_room(rect.w, gutter, col, cols_min(&self.cols)) {
                art_rows(col)
            } else {
                0
            };
            // No grouping asks the shim for nothing: the rows are the flat list (D-058).
            let answer = match &self.spec {
                Some(spec) => host::pl_groups(&spec.ask),
                None => Groups::Off,
            };
            let shape = self.spec.as_ref().map(|s| s.shape).unwrap_or_default();
            // A build still running means the rows drawn are not the ones that will be: a row
            // asked to be shown now would land elsewhere when they arrive (D-050).
            self.groups_pending = matches!(answer, Groups::Pending);
            let regrouping = self.regrouping;
            self.regrouping = self.groups_pending && regrouping;
            let new = match answer {
                Groups::Ready(starts, flags) => {
                    let shape =
                        if shape.two && !flags.iter().any(|flag| flag & rows::RUN_SUB_BLANK == 0) {
                            rows::Shape::default()
                        } else {
                            shape
                        };
                    let mut map = RowMap::leveled(self.count, starts, &flags, shape, min_rows)
                        .unwrap_or_else(|| RowMap::flat(self.count));
                    let pending_folds = self.pending_folds.take();
                    if !regrouping {
                        map.inherit_folds(pending_folds.as_ref().unwrap_or(&self.map));
                    }
                    map
                }
                // The metadata callback does not identify which fields changed. A changed key
                // can invalidate a header's range even if the item count stayed the same.
                Groups::Pending => {
                    if !regrouping && self.map.has_folds() {
                        self.pending_folds = Some(self.map.clone());
                    }
                    RowMap::flat(self.count)
                }
                Groups::Off => RowMap::flat(self.count),
            };
            changed |= if self.groups_pending && !regrouping {
                self.set_flat_rebuild_map(new)
            } else {
                self.set_map(new)
            };
            if !self.groups_pending {
                self.rebuild_anchor = None;
            }
        }
        let top = max_scroll(self.rows(), rect);
        if self.scroll > top || self.scroll < 0.0 || !self.scroll.is_finite() {
            let before_clamp = self.scroll;
            self.scroll = if self.scroll.is_finite() {
                self.scroll.clamp(0.0, top)
            } else {
                0.0
            };
            // Fewer rows can clamp the flat view before the groups arrive. Keep the original
            // anchor unless the viewport had already moved independently of the rebuild.
            if let Some(anchor) = &mut self.rebuild_anchor
                && anchor.pending_scroll == before_clamp
            {
                anchor.pending_scroll = self.scroll;
            }
            changed = true;
        }
        let (first, shown) = self.window(rect);
        let (items, _) = self.contents(first, shown);
        let mut selection = Vec::new();
        for items in items {
            match host::pl_selection(items.start, items.len()) {
                Some((total, sel, singleton)) => {
                    self.singleton = singleton;
                    if total != self.count {
                        self.scrollbar_cancel_hold();
                        self.selection_changed();
                        self.count = total;
                        self.groups_stale = true;
                        changed = true;
                        selection.clear();
                        break;
                    }
                    selection.push((items.start, sel));
                }
                None => continue,
            }
        }
        if selection != self.sel {
            // When a read fails, dropping unselected flags changes no pixels.
            changed |= !selection.is_empty()
                || self.sel.iter().any(|(_, flags)| flags.iter().any(|&on| on));
            self.sel = selection;
        }
        if self.format(first, shown) {
            changed = true;
        }
        self.singleton |= self.focus.is_some_and(|focus| {
            self.fold_mask.as_ref().and_then(|mask| mask.sole_item) == Some(focus)
        });
        if self.art_step(rect, first, shown, true) {
            changed = true;
        }
        if let Some((x, y)) = self.bar_hover_point {
            changed |= self.scrollbar_move(Some(rect), x, y).changed;
        }
        changed
    }

    /// The art column's turn in a load (D-021): install the thumbnails that finished, then, when
    /// `ask`, ask for the covers of the albums with a row on screen that still want one, top to
    /// bottom, at most [`REQUESTS_PER_LOAD`] of them. Returns whether a finished thumbnail went into
    /// a key of an album on screen, which is what a repaint is for.
    fn art_step(&mut self, rect: Rect, first: usize, shown: usize, ask: bool) -> bool {
        if shown == 0 || self.art_col(rect) == 0.0 {
            return false;
        }
        let size = match self.art_size_checked() {
            Some(s) => s,
            None => return false,
        };
        let vis: Vec<_> = Self::visible_units(&self.map(), first, shown).collect();
        // Room for every album on screen at this size, the playing one and two more (D-079).
        let albums = vis.len() + 3;
        self.art
            .set_budget(albums.saturating_mul(size as usize * size as usize * 4));
        let playing = self.playing_start();
        let installed = {
            let art = &mut self.art;
            let keys = if self.spec.as_ref().is_some_and(GroupSpec::cover_keyed) {
                &self.cover_keys
            } else {
                &self.heads
            };
            let map = &self.map;
            let playing_key = playing.and_then(|s| keys.get(&s));
            art.take_finished(&|key: &str| {
                playing_key.is_some_and(|k| k == key)
                    || vis.iter().any(|u| {
                        map.group_start(*u)
                            .and_then(|s| keys.get(&s))
                            .is_some_and(|h| h == key)
                    })
            })
        };
        if !ask {
            return installed;
        }
        let mut asked = 0usize;
        // The playing album first, on screen or not: the accent may be taken from its cover.
        let starts: Vec<usize> = {
            let map = &self.map;
            playing
                .into_iter()
                .chain(vis.iter().filter_map(|u| map.group_start(*u)))
                .collect()
        };
        let mut seen = Vec::with_capacity(starts.len());
        for start in starts {
            if asked >= REQUESTS_PER_LOAD {
                break;
            }
            if seen.contains(&start) {
                continue;
            }
            seen.push(start);
            let wants = {
                let key = self.cover_key(start);
                !key.is_empty() && self.art.wants(key, size)
            };
            if !wants {
                continue;
            }
            let key = self.cover_key(start).to_string();
            if let Some(id) = host::art_request(start, size) {
                self.art.asked(id, key, size);
                asked += 1;
            }
        }
        installed
    }

    /// The width the art column takes in a view of `rect`: its own when the view is grouped and the
    /// columns still fit beside it, else none.
    fn art_col(&self, rect: Rect) -> f32 {
        if !self.map().has_groups() {
            return 0.0;
        }
        let gutter = if self.bar(rect).is_some() {
            GUTTER
        } else {
            0.0
        };
        let col = self.art_col_width();
        if art_room(rect.w, gutter, col, cols_min(&self.cols)) {
            col
        } else {
            0.0
        }
    }

    /// The cover column's width as set (its square and the margin either side), 0 when hidden.
    fn art_col_width(&self) -> f32 {
        if self.art_side > 0.0 {
            self.art_side + 2.0 * ART_PAD
        } else {
            0.0
        }
    }

    /// The cover's square as set, logical px; 0 when the column is hidden.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn art_side(&self) -> f32 {
        self.art_side
    }

    /// Sets the cover column's square (logical px; 0 or less hides it, D-076). True when it
    /// changed: the groups are mapped again for the pads the new size needs, and the covers are
    /// asked for again at it.
    pub fn set_art_side(&mut self, side: f32) -> bool {
        let side = if side.is_finite() && side > 0.0 {
            side
        } else {
            0.0
        };
        if side == self.art_side {
            return false;
        }
        self.art_side = side;
        self.groups_stale = true;
        true
    }

    /// Every cover held is asked for again when it is next on screen, drawn as it is meanwhile:
    /// a cover changed on disk shows (D-077).
    pub fn art_reread(&mut self) {
        self.art.mark_stale();
    }

    pub fn retry_failed_art(&mut self) {
        self.art.retry_failures();
    }

    /// Walk on-screen runs by their row offsets. Folded runs are skipped by the map's search.
    fn visible_units(map: &RowMap, first: usize, shown: usize) -> impl Iterator<Item = usize> + '_ {
        let mut row = first;
        std::iter::from_fn(move || {
            while row < first.saturating_add(shown) {
                let unit = map.unit_of(map.group_of_row(row)?);
                row = map.group_rows(map.unit_end(unit) - 1).end;
                if map.cover_start(unit).is_some() {
                    return Some(unit);
                }
            }
            None
        })
    }

    /// The key the cover of the unit starting at item `start` is kept under: its header's text,
    /// or a key of its own where that text is not one (D-190). Empty until it has been formatted.
    fn cover_key(&self, start: usize) -> &str {
        let keys = if self.spec.as_ref().is_some_and(GroupSpec::cover_keyed) {
            &self.cover_keys
        } else {
            &self.heads
        };
        keys.get(&start).map_or("", String::as_str)
    }

    /// The side, in device px, a cover is asked for: the logical square times the Painter scale,
    /// clamped to what the shim accepts.
    fn art_size_checked(&self) -> Option<u32> {
        let s = if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        };
        let px = (self.art_side * s).round();
        (px >= 1.0).then(|| (px as u32).min(host::ART_SIZE_MAX))
    }

    /// The size a cover is asked for now, in device px (a test reads it).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn art_size_for_test(&self) -> u32 {
        self.art_size_checked().unwrap_or(0)
    }

    /// Tells the view the Painter scale, so the next load asks for covers at the new size (a DPI
    /// change; thumbnails already held draw scaled meanwhile).
    pub fn set_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            if let Some((x, y)) = self.bar_hover_point {
                let ratio = self.scale / scale;
                self.bar_hover_point = Some((x * ratio, y * ratio));
            }
            self.scale = scale;
        }
    }

    /// Installs finished thumbnails (EV_ART), asking for nothing: a repaint follows only if one
    /// belongs to an album with a row on screen.
    pub fn art_finished(&mut self, rect: Option<Rect>) -> bool {
        if self.art.pending().is_empty() {
            return false;
        }
        let Some(rect) = rect else {
            return false;
        };
        let (first, shown) = self.window(rect);
        self.art_step(rect, first, shown, false)
    }

    /// Forgets every job asked for and every untaken result (the window is going, before the
    /// shim's own cancel).
    pub fn art_cancel(&mut self) {
        self.art.clear_pending();
    }

    /// Installs a new row map, keeping the item at the top of the window where it was: the anchor
    /// is the top row's item (a header's group's first item), and the scroll moves by the headers
    /// that came or went above it. When the anchor is the first item of an album and the old map
    /// drew no header above it, its new header normally becomes the top row. A scrolled viewport
    /// waiting for a structural rebuild keeps that track at the same offset as the headers return.
    /// Returns whether the map changed.
    fn set_map(&mut self, new: RowMap) -> bool {
        if new == self.map {
            return false;
        }
        if new.rows() != self.map.rows() {
            self.scrollbar_cancel_hold();
        }
        let old = &self.map;
        let rebuild_anchor = self
            .rebuild_anchor
            .filter(|_| new.has_groups())
            .and_then(|anchor| {
                if anchor.pending_scroll == self.scroll {
                    Some(anchor)
                } else {
                    self.top_track_anchor()
                }
            });
        if let Some(anchor) = rebuild_anchor {
            let row = new.row_of(anchor.item.min(new.count() - 1));
            self.scroll = (row as f64 * f64::from(ROW_H) - anchor.offset).max(0.0);
        } else if old.count() > 0 && new.count() > 0 && self.scroll.is_finite() {
            let top = (self.scroll.max(0.0) / f64::from(ROW_H)).floor() as usize;
            let top_row = old.row(top);
            let anchor = match top_row {
                Some(Row::Item(i)) => i,
                Some(Row::Header(g)) | Some(Row::Sub(g)) | Some(Row::Pad(g)) => {
                    old.group_start(g).unwrap_or(0)
                }
                None => old.count() - 1,
            };
            let i = anchor.min(new.count() - 1);
            let headers = new.heads_above(i);
            let (from, above) = match top_row {
                Some(Row::Header(_)) => (top, headers),
                Some(Row::Sub(_)) => (top, headers.min(1)),
                Some(Row::Item(item)) if item == i && !old.is_start(i) => (top, headers),
                _ => (old.row_of(i), 0),
            };
            let to = new.row_of(i).saturating_sub(above);
            self.scroll += (to as f64 - from as f64) * f64::from(ROW_H);
            self.scroll = self.scroll.max(0.0);
        }
        self.map = new;
        self.selected_folds.clear();
        true
    }

    /// Forgets the formatted cells and headers, and the groups: the playlist's items changed, so
    /// nothing cached can be trusted. Selection survives, since it is about items, not their text.
    pub fn invalidate(&mut self) {
        self.text.clear();
        self.heads.clear();
        self.subs.clear();
        self.cover_keys.clear();
        self.groups_stale = true;
    }

    /// A structural event invalidates every header's item range, including on a same-count change.
    pub fn discard_group_map(&mut self) -> bool {
        self.pending_folds = None;
        self.selection_changed() | self.set_flat_rebuild_map(RowMap::flat(self.count))
    }

    /// Remembers the viewport before showing flat rows during a structural or metadata rebuild.
    fn set_flat_rebuild_map(&mut self, flat: RowMap) -> bool {
        let keep_track = self.map.has_groups() || self.rebuild_anchor.is_some();
        let anchor = self
            .rebuild_anchor
            .take()
            .filter(|anchor| anchor.pending_scroll == self.scroll)
            .or_else(|| {
                if keep_track {
                    self.top_track_anchor()
                } else {
                    None
                }
            });
        let changed = self.set_map(flat);
        self.rebuild_anchor = anchor.map(|anchor| TrackAnchor {
            pending_scroll: self.scroll,
            ..anchor
        });
        changed
    }

    fn top_track_anchor(&self) -> Option<TrackAnchor> {
        let pitch = f64::from(ROW_H);
        let top = (self.scroll.max(0.0) / pitch).floor() as usize;
        let map = self.map();
        let item = match map.row(top)? {
            Row::Item(item) => item,
            Row::Header(g) | Row::Sub(g) => map.group_start(g)?,
            Row::Pad(_) => map.nearest_item(top, true)?,
        };
        Some(TrackAnchor {
            item,
            offset: map.row_of(item) as f64 * pitch - self.scroll,
            pending_scroll: self.scroll,
        })
    }

    /// A host selection event invalidates the folded ranges as well as the visible tracks.
    pub fn selection_changed(&mut self) -> bool {
        self.fold_mask = None;
        let had_tint = self.selected_folds.values().any(|&selected| selected);
        self.selected_folds.clear();
        had_tint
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

    /// Visible item ranges and headers. A folded run can leave a gap between adjacent rows.
    fn contents(&self, first: usize, shown: usize) -> (Vec<Range<usize>>, Vec<Row>) {
        let map = self.map();
        let mut items: Vec<Range<usize>> = Vec::new();
        let mut headers = Vec::new();
        for r in first..first + shown {
            match map.row(r) {
                Some(Row::Item(i)) => {
                    if let Some(last) = items.last_mut().filter(|last| last.end == i) {
                        last.end += 1;
                    } else {
                        items.push(i..i + 1);
                    }
                }
                Some(row @ (Row::Header(_) | Row::Sub(_))) => headers.push(row),
                // A pad row shows nothing and holds no group text.
                Some(Row::Pad(_)) => {}
                None => break,
            }
        }
        (items, headers)
    }

    /// Formats the cells of the item rows and the texts of the header rows among `shown` rows
    /// from `first` that are not known yet; returns whether any was. Each cache is trimmed
    /// *before* the rows are formatted: dropping it afterwards would throw away the very window
    /// that is about to be drawn, leaving every visible row blank.
    fn format(&mut self, first: usize, shown: usize) -> bool {
        let (items, headers) = self.contents(first, shown);
        let new_folds: Vec<_> = {
            let map = self.map();
            headers
                .iter()
                .copied()
                .filter(|header| {
                    map.collapsed(*header) && !self.selected_folds.contains_key(header)
                })
                .filter_map(|header| {
                    let (first, count) = map.header_items(header)?;
                    Some((header, first, count))
                })
                .collect()
        };
        let mut fresh = false;
        if !new_folds.is_empty() {
            if self.fold_mask.is_none() {
                self.fold_mask = host::pl_selection_mask(self.count).map(FoldSelection::new);
            }
            if let Some(mask) = &self.fold_mask {
                for (header, first, count) in new_folds {
                    let selected = selection_in(&mask.words, first, count);
                    self.selected_folds.insert(header, selected);
                    fresh |= selected;
                }
            }
        }
        let keyed = self.spec.as_ref().is_some_and(GroupSpec::cover_keyed);
        // The group headers' items, the subgroup headers', and the cover units' (D-190).
        let (starts, subs, covers): (Vec<usize>, Vec<usize>, Vec<usize>) = {
            let map = self.map();
            // The playing album's text too, on screen or not: it is the key its cover, and so the
            // accent taken from it (D-024), is fetched by.
            // A blank group has no header and no key to show or fetch a cover by (D-058).
            let mut v: Vec<usize> = Vec::new();
            let mut subs: Vec<usize> = Vec::new();
            let mut covers: Vec<usize> = Vec::new();
            for row in headers {
                match row {
                    Row::Header(g) => v.extend(map.group_start(g)),
                    Row::Sub(g) => subs.extend(map.group_start(g)),
                    _ => {}
                }
            }
            let visible =
                Self::visible_units(&map, first, shown).filter_map(|u| map.cover_start(u));
            let to = if keyed { &mut covers } else { &mut v };
            for s in visible.chain(self.playing_start()) {
                if !to.contains(&s) {
                    to.push(s);
                }
            }
            (v, subs, covers)
        };
        if self.text.len() + shown > MAX_TEXT {
            self.text.retain(|i, _| items.iter().any(|r| r.contains(i)));
        }
        if self.heads.len() + starts.len() > MAX_TEXT {
            self.heads.retain(|s, _| starts.contains(s));
        }
        if self.subs.len() + subs.len() > MAX_TEXT {
            self.subs.retain(|s, _| subs.contains(s));
        }
        if self.cover_keys.len() + covers.len() > MAX_TEXT {
            self.cover_keys.retain(|s, _| covers.contains(s));
        }
        for i in items.into_iter().flatten() {
            if let std::collections::hash_map::Entry::Vacant(e) = self.text.entry(i) {
                // A row the host could not answer is stored blank, so it is not asked for again
                // until the playlist changes.
                let scripts: Vec<&CStr> = self.scripts.iter().map(CString::as_c_str).collect();
                let cells = host::pl_format_row(i, &scripts)
                    .unwrap_or_else(|| vec![String::new(); scripts.len()]);
                e.insert(cells.into_iter().map(Cached::new).collect());
                fresh = true;
            }
        }
        let Some(spec) = &self.spec else {
            return fresh;
        };
        for s in starts {
            if let std::collections::hash_map::Entry::Vacant(e) = self.heads.entry(s) {
                e.insert(host::pl_group_text(s, &spec.head).unwrap_or_default());
                fresh = true;
            }
        }
        if let Some((sub_key, sub_head)) = &spec.sub {
            for s in subs {
                if let std::collections::hash_map::Entry::Vacant(e) = self.subs.entry(s) {
                    e.insert(host::pl_group_text(s, sub_head).unwrap_or_default());
                    fresh = true;
                }
            }
            for s in &covers {
                if let std::collections::hash_map::Entry::Vacant(e) = self.cover_keys.entry(*s) {
                    // The group's key, and the subgroup's where the cover is the subgroup's: an
                    // album's name alone would give two artists' "Greatest Hits" one cover.
                    let mut key = host::pl_group_text(*s, &spec.key).unwrap_or_default();
                    if spec.shape.art_sub {
                        key.push(view::GROUP_SEP);
                        key.push_str(&host::pl_group_text(*s, sub_key).unwrap_or_default());
                    }
                    e.insert(key);
                    fresh = true;
                }
            }
        } else {
            for s in covers {
                if let std::collections::hash_map::Entry::Vacant(e) = self.cover_keys.entry(s) {
                    e.insert(host::pl_group_text(s, &spec.key).unwrap_or_default());
                    fresh = true;
                }
            }
        }
        fresh
    }

    /// How the rows are grouped (D-058).
    pub fn grouping(&self) -> Grouping {
        self.grouping
    }

    /// Groups the rows by the preset `g` from the next load on (`Custom`, whose scripts are the
    /// view's, is the flat list here: [`set_group_spec`](Self::set_group_spec) takes them).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_grouping(&mut self, g: Grouping) -> bool {
        self.set_group_spec(g, g.spec())
    }

    /// Groups the rows by `g`, asked and drawn as `spec` says (D-190, D-191), from the next load
    /// on; the header texts formatted for the old scripts are dropped (the covers, kept by key,
    /// stay). Returns whether it changed anything.
    pub fn set_group_spec(&mut self, g: Grouping, spec: Option<GroupSpec>) -> bool {
        if self.grouping == g && self.spec == spec {
            return false;
        }
        let map_changed = self.spec.as_ref().map(|s| (&s.ask, s.shape))
            != spec.as_ref().map(|s| (&s.ask, s.shape));
        self.grouping = g;
        self.spec = spec;
        self.heads.clear();
        self.subs.clear();
        self.cover_keys.clear();
        if map_changed {
            self.pending_folds = None;
            self.groups_stale = true;
            self.regrouping = true;
        }
        true
    }

    /// The column the playlist was sorted by here, and whether descending (D-058).
    pub fn sorted(&self) -> Option<(usize, bool)> {
        self.sorted
    }

    /// Records the sort the header's arrow shows (None: no arrow); whether that changed it.
    pub fn set_sorted(&mut self, sorted: Option<(usize, bool)>) -> bool {
        std::mem::replace(&mut self.sorted, sorted) != sorted
    }

    /// The columns drawn, in order (D-180).
    pub fn columns(&self) -> &[Col] {
        &self.cols
    }

    fn with_columns(mut self, cols: Vec<Col>) -> Playlist {
        self.set_columns(cols);
        self
    }

    /// Draws `cols` from now on (the model's shown columns, D-180). The cells are formatted
    /// again only when the scripts changed (a width, an order of the same scripts or a name
    /// costs no host call: the cells are moved to their new places); the sort arrow follows its
    /// column by id. Returns whether anything drawn changed.
    pub fn set_columns(&mut self, cols: Vec<Col>) -> bool {
        if cols == self.cols {
            return false;
        }
        let scripts: Vec<CString> = cols
            .iter()
            .filter(|c| c.has_script())
            .map(|c| c.script.clone())
            .collect();
        if scripts != self.scripts {
            // Each new cell from where the same script was, when it was there: a reorder moves
            // the cells, a new script empties the cache.
            let from: Option<Vec<usize>> = scripts
                .iter()
                .map(|s| self.scripts.iter().position(|o| o == s))
                .collect();
            // Duplicate scripts are legal. A cached cell can only be moved once.
            let from = from.filter(|indices| {
                !indices
                    .iter()
                    .enumerate()
                    .any(|(i, k)| indices[..i].contains(k))
            });
            match from {
                Some(from) => {
                    for cells in self.text.values_mut() {
                        let mut old: Vec<Option<Cached>> =
                            std::mem::take(cells).into_iter().map(Some).collect();
                        *cells = from
                            .iter()
                            .map(|&k| {
                                old.get_mut(k)
                                    .and_then(Option::take)
                                    .unwrap_or_else(|| Cached::new(String::new()))
                            })
                            .collect();
                    }
                }
                None => self.text.clear(),
            }
            self.scripts = scripts;
        }
        // Reordering preserves the arrow, changing its sort expression does not.
        self.sorted = self.sorted.and_then(|(k, d)| {
            let old = self.cols.get(k)?;
            cols.iter()
                .position(|c| c.id == old.id && c.sort_script() == old.sort_script())
                .map(|i| (i, d))
        });
        self.cols = cols;
        // The cover column's room depends on the columns' least width.
        self.groups_stale = true;
        true
    }

    /// The Playing column's span among `spans`, when it is shown and not cut to nothing.
    fn mark_span<'a>(&self, spans: &'a [(f32, f32)]) -> Option<&'a (f32, f32)> {
        let k = self.cols.iter().position(|c| c.kind == Kind::Playing)?;
        spans.get(k).filter(|s| s.1 > 0.0)
    }

    /// The column spans over a view of `list` (the geometry the header and the rows share).
    pub fn spans(&self, list: Rect) -> Vec<(f32, f32)> {
        self.column_layout(list).2
    }

    /// The cover column's width, the scrollbar's band and the columns' spans in a view of `list`:
    /// the one geometry the rows and the column header share, so a header sits over its cells.
    fn column_layout(&self, list: Rect) -> (f32, f32, Vec<(f32, f32)>) {
        let gutter = if self.bar(list).is_some() {
            GUTTER
        } else {
            0.0
        };
        let art_col = self.art_col(list);
        let spans = columns::spans(
            &self.cols,
            list.x + art_col,
            (list.w - art_col - gutter).max(0.0),
        );
        (art_col, gutter, spans)
    }

    /// The column whose header is at `x`, over a view of `list`: none over the cover column, the
    /// scrollbar's band or a column cut to nothing.
    pub fn head_column_at(&self, list: Rect, x: f32) -> Option<usize> {
        let (_, _, spans) = self.column_layout(list);
        spans
            .iter()
            .position(|&(sx, sw)| sw > 0.0 && x >= sx && x < sx + sw)
    }

    /// The column header in `head`, over the rows of `list` (D-058): each column's name sized and
    /// aligned as its cells, a hairline between columns and under the header, the pressed column
    /// shaded and the sorted one's name in the text colour under an arrow, up for ascending.
    pub fn paint_head(
        &self,
        p: &mut Painter,
        head: Rect,
        list: Rect,
        skin: &Skin,
        pressed: Option<usize>,
    ) {
        let pal = &skin.pal;
        if head.w < 2.0 || head.h < 2.0 {
            return;
        }
        p.fill(head, pal.page);
        let hair = p.px();
        let (_, _, spans) = self.column_layout(list);
        let clip = p.clip(head);
        for (k, (col, &(sx, sw))) in self.cols.iter().zip(&spans).enumerate() {
            if sw <= 0.0 {
                continue;
            }
            let cell = Rect::new(sx, head.y, sw, head.h - hair);
            if pressed == Some(k) && col.sort_script().is_some() {
                p.fill(cell, mix(pal.page, pal.text, 0.08));
            }
            if k + 1 < self.cols.len() {
                p.fill(
                    Rect::new(sx + sw - hair, head.y + 5.0, hair, (head.h - 10.0).max(0.0)),
                    pal.line,
                );
            }
            // The playing mark's column has no name to show: Default UI's is blank too.
            if col.kind == Kind::Playing {
                continue;
            }
            let arrow = self.sorted.filter(|s| s.0 == k).map(|s| s.1);
            let colour = if arrow.is_some() { pal.text } else { pal.muted };
            let w = p.measure(Face::Ui, HEAD_TEXT, &col.name);
            let (x, max) = columns::text_x(col.align, sx, sw, w);
            let old = p.clip(Rect::new(sx, head.y, sw, head.h));
            p.text(
                Face::Ui,
                HEAD_TEXT,
                x,
                head.cy() + 1.0,
                &col.name,
                colour,
                max,
            );
            // The sort arrow sits over the name, in the middle of the column's top edge, as
            // Windows' own list headers draw it: it takes none of the name's width.
            if let Some(desc) = arrow {
                let (cx, top) = (sx + sw / 2.0, head.y + 1.5);
                let tri = if desc {
                    [
                        (cx - ARROW_W / 2.0, top),
                        (cx + ARROW_W / 2.0, top),
                        (cx, top + 4.0),
                    ]
                } else {
                    [
                        (cx - ARROW_W / 2.0, top + 4.0),
                        (cx + ARROW_W / 2.0, top + 4.0),
                        (cx, top),
                    ]
                };
                p.polygon(&tri, pal.text);
            }
            p.restore(old);
        }
        p.restore(clip);
        p.fill(
            Rect::new(head.x, head.bottom() - hair, head.w, hair),
            pal.line,
        );
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The focused item as drawn: a click's or a Shift range's own focus until the host confirms
    /// it.
    pub fn focus(&self) -> Option<usize> {
        self.overlay.map(|o| o.focus).or(self.focus)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn playing(&self) -> Option<usize> {
        self.playing
    }

    /// Whether the rows drawn are waiting for a group build off the main thread: the map in hand is
    /// the flat one or the one before, so nothing should be centred on it yet (D-050).
    pub fn groups_pending(&self) -> bool {
        self.groups_pending
    }

    /// The first item of the playing item's album, in a grouped view.
    fn playing_start(&self) -> Option<usize> {
        let i = self.playing?;
        let map = self.map();
        if !map.has_groups() {
            return None;
        }
        let g = map.group_of_item(i)?;
        map.cover_item(map.unit_of(g))
    }

    /// The playing album's key and cover (D-024's accent from the album art): the thumbnail once
    /// it is in the cache, or None inside when the album is known to have no art. None in a flat
    /// view, with nothing playing, or while its cover is on its way.
    /// Whether the column's cover of the playing album is on its way (the accent waits for it).
    pub fn playing_cover_asked(&self) -> bool {
        self.playing_start()
            .is_some_and(|s| self.art.is_pending(self.cover_key(s)))
    }

    /// The cover cache's byte bound now (a test reads it).
    #[cfg(test)]
    pub fn art_budget(&self) -> usize {
        self.art.budget()
    }

    pub fn playing_cover(&self) -> Option<(&str, Option<&crate::art::Art>)> {
        let key = self.cover_key(self.playing_start()?);
        if key.is_empty() {
            return None;
        }
        if self.art.missing(key) {
            return Some((key, None));
        }
        Some((key, Some(self.art.get(key)?)))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn scroll(&self) -> f64 {
        self.scroll
    }

    pub fn is_sole_selection(&self, item: usize) -> bool {
        match self.overlay {
            Some(o) if !o.keep => o.first == item && o.count == 1,
            // A selection added to or toggled here is not known to be one item until the host
            // answers.
            Some(_) => false,
            None => self.singleton && self.focus == Some(item),
        }
    }

    pub fn is_selected(&self, item: usize) -> bool {
        if let Some(o) = self.overlay {
            if item >= o.first && item - o.first < o.count {
                return o.on;
            }
            if !o.keep {
                return false;
            }
        }
        self.read_selected(item)
    }

    /// Whether `item` was selected at the last read (the rows on screen only).
    fn read_selected(&self, item: usize) -> bool {
        self.selection_flag(item).unwrap_or(false)
    }

    fn selection_flag(&self, item: usize) -> Option<bool> {
        let r = self
            .sel
            .partition_point(|&(first, _)| first <= item)
            .checked_sub(1)?;
        let (first, flags) = &self.sel[r];
        flags.get(item - first).copied()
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

    /// The first item from `from` on, round past the end, whose artist/album or title starts
    /// with `needle` (folded, [`fold`]; the cells are folded too, leading spaces skipped):
    /// type-to-find. Rows on screen are matched from their cells; the others are formatted by
    /// foobar2000 now, the two columns only, and not kept.
    pub fn find(&self, from: usize, needle: &str) -> Option<usize> {
        if self.count == 0 || needle.is_empty() {
            return None;
        }
        let from = from % self.count;
        // Where the two scripts are among the cells kept, when the columns drawn hold both.
        let kept = FIND_SCRIPTS.map(|f| self.scripts.iter().position(|s| s.as_c_str() == f));
        let kept = match kept {
            [Some(a), Some(b)] => Some([a, b]),
            _ => None,
        };
        (from..self.count).chain(0..from).find(|&i| {
            let fresh;
            let cells: [&str; 2] = match (self.text.get(&i), kept) {
                (Some(v), Some(at)) => at.map(|k| v.get(k).map_or("", |c| c.s.as_str())),
                _ => {
                    fresh = host::pl_format_row(i, &FIND_SCRIPTS).unwrap_or_default();
                    [0, 1].map(|k| fresh.get(k).map_or("", String::as_str))
                }
            };
            cells.iter().any(|c| starts_with(c, needle))
        })
    }

    /// The header text already formatted for the group starting at item `start`.
    pub fn head(&self, start: usize) -> &str {
        self.heads.get(&start).map_or("", String::as_str)
    }

    /// The subgroup header text already formatted for the subgroup starting at item `start`.
    pub fn sub_head(&self, start: usize) -> &str {
        self.subs.get(&start).map_or("", String::as_str)
    }

    /// Shows `item` as the selected and focused one at once; the caller asks the host to match.
    pub fn mark_selected(&mut self, item: usize) {
        if item < self.count {
            self.overlay = Some(Overlay::only(item, 1, item));
            self.focus = Some(item);
        }
    }

    /// Shows the items `first..first + count` as selected and `focus` as focused at once; the
    /// caller asks the host to match. What Shift with the keys and a Shift click draw before
    /// foobar2000's reply comes back (D-052).
    pub fn mark_range(&mut self, first: usize, count: usize, focus: usize) {
        if first < self.count && count > 0 && focus < self.count {
            self.overlay = Some(Overlay::only(first, count, focus));
            self.focus = Some(focus);
        }
    }

    /// Shows the items `first..first + count` selected (`on`) or not over the selection as read,
    /// the rest as they were, and `focus` focused: a Ctrl+click's toggle, Ctrl+Shift's added range,
    /// a Ctrl or Shift press on a header (D-085). The caller asks the host to match.
    pub fn mark_mod(&mut self, first: usize, count: usize, on: bool, focus: usize) {
        if first < self.count && count > 0 && focus < self.count {
            let count = count.min(self.count - first);
            self.overlay = Some(Overlay {
                first,
                count,
                focus,
                keep: true,
                on,
            });
            self.focus = Some(focus);
        }
    }

    /// Whether any of the items `first..first + count` is selected, when every one of them is
    /// known here (read with the rows on screen, or drawn by an overlay); None when one is not.
    pub fn known_any_selected(&self, first: usize, count: usize) -> Option<bool> {
        let end = first.saturating_add(count).min(self.count);
        let known = |i: usize| {
            self.selection_flag(i).is_some()
                || self
                    .overlay
                    .is_some_and(|o| !o.keep || (i >= o.first && i - o.first < o.count))
        };
        if (first..end).all(known) {
            Some((first..end).any(|i| self.is_selected(i)))
        } else {
            None
        }
    }

    /// The album whose header is at a point: its first item and how many items it holds. None off
    /// a header (an item, a pad, the scrollbar, outside the view).
    pub fn header_at(&self, rect: Rect, x: f32, y: f32) -> Option<(usize, usize)> {
        if self.on_scrollbar(rect, x, y) {
            return None;
        }
        let row = self.row_kind_at(rect, x, y)?;
        if matches!(row, Row::Sub(_))
            && self.map().sub_beside_cover()
            && x < rect.x + self.art_col(rect)
        {
            return None;
        }
        self.header_range(row)
    }

    /// Takes the playback queue's entries in the active playlist, (item, place) in queue order, as
    /// the marks drawn: each item marked with its first place. Whether a mark changed.
    pub fn set_queue(&mut self, entries: &[(usize, usize)]) -> bool {
        let mut queue: HashMap<usize, usize> = HashMap::new();
        for &(item, place) in entries {
            let at = queue.entry(item).or_insert(place);
            *at = (*at).min(place);
        }
        let changed = queue != self.queue;
        self.queue = queue;
        changed
    }

    /// Item `item`'s place in the playback queue (0 next), if it is queued.
    pub fn queue_place(&self, item: usize) -> Option<usize> {
        self.queue.get(&item).copied()
    }

    /// What the row at a point shows, if the view has one there.
    pub fn row_kind_at(&self, rect: Rect, x: f32, y: f32) -> Option<Row> {
        if !rect.contains(x, y) || y < rect.y || y >= rect.bottom() {
            return None;
        }
        let offset = f64::from(y - rect.y) + self.scroll;
        if offset.is_nan() || offset < 0.0 {
            return None;
        }
        self.map().row((offset / f64::from(ROW_H)).floor() as usize)
    }

    /// The first item of the album whose cover is drawn at a point (D-120): inside the cover's
    /// picture in the art column, for an album with a cover held; None anywhere else.
    pub fn cover_at(&self, rect: Rect, x: f32, y: f32) -> Option<usize> {
        if self.art_col(rect) <= 0.0 || !rect.contains(x, y) {
            return None;
        }
        let map = self.map();
        let (first, shown) = visible_rows(rect, self.scroll);
        Self::visible_units(&map, first, shown).find_map(|g| {
            let start = map.cover_start(g)?;
            let rows = map.cover_rows(g);
            if rows.is_empty() {
                return None;
            }
            let art = self.art.get(self.cover_key(start))?;
            let side = self.art_side;
            let (fw, fh) = crate::art::contain(art.w, art.h, side);
            // The square as `paint_cover` places it, cut at the album's rows and the list.
            let top = self.row_y(rect, rows.start) + ART_PAD;
            let pic = Rect::new(
                rect.x + ART_PAD + (side - fw) / 2.0,
                top + (side - fh) / 2.0,
                fw,
                fh,
            );
            let bottom = self.row_y(rect, rows.end);
            (pic.contains(x, y) && y < bottom).then_some(start)
        })
    }

    /// The item at a point, if the view has one there: none on a header.
    pub fn row_at(&self, rect: Rect, x: f32, y: f32) -> Option<usize> {
        match self.row_kind_at(rect, x, y)? {
            Row::Item(i) => Some(i),
            Row::Header(_) | Row::Sub(_) | Row::Pad(_) => None,
        }
    }

    /// Where a drop at height `y` lands, the height held inside the view (a drag above or below
    /// it drops at its first or last row on screen). On an item, before it in its upper half and
    /// after it in its lower; on a header, before its first item, or after its last item in the
    /// lower half of a collapsed header. Pad rows land after the album. An empty playlist takes it at 0.
    pub fn insert_at(&self, rect: Rect, y: f32) -> Option<Insert> {
        if self.count == 0 {
            return Some(Insert { to: 0, line: 0 });
        }
        if rect.h <= 0.0 || !y.is_finite() {
            return None;
        }
        let y = y.clamp(rect.y, rect.bottom() - 0.01);
        let pos = (f64::from(y - rect.y) + self.scroll) / f64::from(ROW_H);
        if !pos.is_finite() || pos < 0.0 {
            return None;
        }
        let map = self.map();
        let r = pos.floor() as usize;
        Some(match map.row(r) {
            Some(Row::Item(i)) if pos - (r as f64) < 0.5 => Insert { to: i, line: r },
            Some(Row::Item(i)) => Insert {
                to: i + 1,
                line: r + 1,
            },
            Some(header @ (Row::Header(_) | Row::Sub(_)))
                if map.collapsed(header) && pos - r as f64 >= 0.5 =>
            {
                let (first, len) = map.header_items(header)?;
                Insert {
                    to: first + len,
                    line: r + 1,
                }
            }
            Some(Row::Header(g)) | Some(Row::Sub(g)) => Insert {
                to: map.group_start(g).unwrap_or(0),
                line: r,
            },
            Some(Row::Pad(g)) => {
                let end = map.group_start(g + 1).unwrap_or(self.count);
                Insert {
                    to: end,
                    line: end.checked_sub(1).map_or(r, |last| map.row_of(last) + 1),
                }
            }
            None => Insert {
                to: self.count,
                line: map.rows(),
            },
        })
    }

    /// Shows or hides the drop marker; returns whether that changed what is drawn.
    pub fn set_insert(&mut self, insert: Option<Insert>) -> bool {
        std::mem::replace(&mut self.insert, insert) != insert
    }

    /// The drop marker the view shows, if any: a row drag's or a file drag's (D-036, D-051). The
    /// app asks it whether the user is holding the view (D-050).
    pub fn insert(&self) -> Option<Insert> {
        self.insert
    }

    /// How fast a row dragged at height `y` scrolls the view, in rows a second (negative is up):
    /// 0 away from the edges, from 6 at the edge band's inner side to 40 well past the edge.
    pub fn edge_speed(&self, rect: Rect, y: f32) -> f32 {
        if !y.is_finite() || rect.h < 3.0 * EDGE {
            return 0.0;
        }
        let speed = |depth: f32| (6.0 + depth / EDGE * 12.0).min(40.0);
        // The same 0.01 px `scroll_by` ignores: an end it cannot move past asks for no steps.
        if y < rect.y + EDGE && self.scroll > 0.01 {
            -speed(rect.y + EDGE - y)
        } else if y > rect.bottom() - EDGE && self.scroll < max_scroll(self.rows(), rect) - 0.01 {
            speed(y - (rect.bottom() - EDGE))
        } else {
            0.0
        }
    }

    /// Scrolls by `rows` (positive is down), keeping the view inside the playlist; returns whether
    /// it moved, so a wheel at an end asks for no repaint.
    pub fn scroll_by(&mut self, rows: impl Into<f64>, rect: Rect) -> bool {
        let want = (self.scroll + rows.into() * f64::from(ROW_H))
            .clamp(0.0, max_scroll(self.rows(), rect));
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
            let head = map.heads_above(i);
            let pitch = f64::from(ROW_H);
            let view = f64::from(rect.h);
            let bottom = (r + 1) as f64 * pitch;
            let mut top = (r - head.min(r)) as f64 * pitch;
            if bottom - top > view {
                top = r as f64 * pitch;
            }
            let want = if top < self.scroll {
                top
            } else if bottom > self.scroll + view {
                bottom - view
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

    /// Moves by `rows` display rows and finds the nearest track or collapsed header.
    pub fn page_item(&self, at: usize, rows: usize, down: bool) -> Option<usize> {
        self.map().page_item(at, rows, down)
    }

    pub fn edge_item(&self, end: bool) -> Option<usize> {
        self.map().edge_item(end)
    }

    /// Whether the previous playing track's visible row, or its enclosing folded header, is
    /// whole on screen. A read that already saw the new track answers for the old row (D-050).
    pub fn was_playing_visible(&self, rect: Rect) -> bool {
        self.prev_playing
            .is_some_and(|p| p < self.count && self.row_rect(rect, self.map().row_of(p)).is_some())
    }

    /// Scrolls the least that brings the playing row whole, as a key's move does: the row that
    /// follows a new track, when the one before it was on screen (D-050). Returns whether anything
    /// drawn changed; nothing when nothing plays.
    pub fn reveal_playing(&mut self, rect: Rect) -> bool {
        match self.playing {
            Some(p) => self.show_item(rect, p, false, false),
            None => false,
        }
    }

    /// Scrolls the playing row to the middle of the view when it was not whole on screen, and
    /// leaves the view as it is when it was: what showing the playing item does (D-050).
    pub fn show_playing(&mut self, rect: Rect) -> bool {
        match self.playing {
            Some(p) => self.show_item(rect, p, true, false),
            None => false,
        }
    }

    /// Centres the playing row whatever the view holds: what a request answered again once the
    /// groups arrived does, since the row it was centred on has moved by the headers (D-050).
    pub fn centre_playing(&mut self, rect: Rect) -> bool {
        match self.playing {
            Some(p) => self.show_item(rect, p, true, true),
            None => false,
        }
    }

    /// Scrolls item `item`'s row into a view of `rect`, whole: in the middle when `centre` and it
    /// was not there already (or `force`), else the least scroll that brings it in. The rows the
    /// scroll brought into view are formatted. Returns whether anything drawn changed.
    fn show_item(&mut self, rect: Rect, item: usize, centre: bool, force: bool) -> bool {
        // Following playback scrolls to the closed header. Show Now Playing opens the track.
        let mut changed = centre && self.expand_to(item);
        let map = self.map();
        if item < self.count && rect.h > 0.0 {
            let pitch = f64::from(ROW_H);
            let view = f64::from(rect.h);
            let top = map.row_of(item) as f64 * pitch;
            let bottom = top + pitch;
            if force || top < self.scroll || bottom > self.scroll + view {
                let want = if centre {
                    top - ((view - pitch) / 2.0).max(0.0)
                } else if top < self.scroll {
                    top
                } else {
                    bottom - view
                };
                let want = want.clamp(0.0, max_scroll(map.rows(), rect));
                if (want - self.scroll).abs() > 0.01 {
                    self.scroll = want;
                    changed = true;
                }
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
        scroll::scrollbar(rect, self.rows() as f32 * ROW_H, rect.h, self.scroll as f32)
    }

    /// Whether a point is on the scrollbar rather than on a row.
    pub fn on_scrollbar(&self, rect: Rect, x: f32, y: f32) -> bool {
        scroll::bar_at((self.bar(rect), None), x, y).is_some()
    }

    /// The items a header row stands for (D-190): a group header's whole group, a subgroup
    /// header's subgroup; their first item and how many. None for a row that is no header. A right
    /// press on a header selects exactly this, as Default UI does (D-020).
    pub fn header_range(&self, row: Row) -> Option<(usize, usize)> {
        self.map().header_items(row).filter(|(_, n)| *n > 0)
    }

    /// Only the disclosure takes a header click away from selection or playback.
    pub fn disclosure_at(&self, rect: Rect, x: f32, y: f32) -> Option<Row> {
        if self.on_scrollbar(rect, x, y) {
            return None;
        }
        let row = self.row_kind_at(rect, x, y)?;
        let left = rect.x
            + match row {
                Row::Header(_) => 0.0,
                Row::Sub(_) if self.map().sub_beside_cover() => self.art_col(rect) + SUB_INDENT,
                Row::Sub(_) => SUB_INDENT,
                _ => return None,
            };
        (x >= left && x < left + ROW_H).then_some(row)
    }

    pub fn toggle_header(&mut self, row: Row) -> bool {
        let changed = self.map.count() == self.count && self.map.toggle(row);
        if changed {
            self.scrollbar_cancel_hold();
        }
        changed
    }

    pub fn fold_focused(&mut self, rect: Rect, expand: bool) -> bool {
        let Some(row) = self.focus().and_then(|i| self.map().fold_target(i, expand)) else {
            return false;
        };
        if !self.toggle_header(row) {
            return false;
        }
        if let Some(line) = self.map().header_row(row) {
            let pitch = f64::from(ROW_H);
            let top = line as f64 * pitch;
            let first = (top + pitch - f64::from(rect.h)).min(top);
            let want = self.scroll.clamp(first, top);
            self.scroll_by((want - self.scroll) / pitch, rect);
        }
        true
    }

    fn expand_to(&mut self, item: usize) -> bool {
        let changed = self.map.count() == self.count && self.map.expand_to(item);
        if changed {
            self.scrollbar_cancel_hold();
        }
        changed
    }

    /// The item's display row, even outside the viewport. Folded items have no track row.
    pub(crate) fn item_row(&self, item: usize) -> Option<usize> {
        let map = self.map();
        (item < self.count && map.item_visible(item)).then(|| map.row_of(item))
    }

    /// The rectangle item `item` is drawn in, in logical px, when it is whole inside a view of
    /// `rect`: where the keyboard's menu opens (`context_key`), and nothing is asked of a row the
    /// view does not show.
    pub fn item_rect(&self, rect: Rect, item: usize) -> Option<Rect> {
        self.row_rect(rect, self.item_row(item)?)
    }

    pub fn focus_rect(&self, rect: Rect) -> Option<Rect> {
        self.row_rect(rect, self.map().row_of(self.focus()?))
    }

    fn row_rect(&self, rect: Rect, row: usize) -> Option<Rect> {
        let y = self.row_y(rect, row);
        let r = Rect::new(rect.x, y, rect.w, ROW_H);
        let whole = y >= rect.y - 0.01 && r.bottom() <= rect.bottom() + 0.01;
        whole.then_some(r)
    }

    /// Logical position of a row edge after subtracting the scroll offset in f64.
    fn row_y(&self, rect: Rect, row: usize) -> f32 {
        rect.y + (row as f64 * f64::from(ROW_H) - self.scroll) as f32
    }

    fn scrollbar_view(
        &self,
        rect: Option<Rect>,
    ) -> (mdshared_ui::viewport::Viewport, scroll::Bars) {
        let mut view = mdshared_ui::viewport::Viewport::new(
            (0.0, self.rows() as f64 * f64::from(ROW_H)),
            (0.0, rect.map_or(0.0, |r| f64::from(r.h))),
        );
        view.offset.1 = self.scroll;
        (view, (rect.and_then(|r| self.bar(r)), None))
    }

    pub fn scrollbar_press(
        &mut self,
        rect: Rect,
        x: f32,
        y: f32,
        now: Instant,
    ) -> scroll::BarOutcome {
        let (mut view, bars) = self.scrollbar_view(Some(rect));
        if scroll::bar_at(bars, x, y).is_none() {
            // Other presses and moves are owned by the playlist's rows or the window.
            return scroll::BarOutcome::default();
        }
        self.bar_hover_point = None;
        self.track_repeat_interrupted = false;
        let out = self.bar_pointer.press(&mut view, bars, x, y, now);
        if out.scrolled {
            self.scroll = view.at().1;
        }
        out
    }

    pub fn scrollbar_move(&mut self, rect: Option<Rect>, x: f32, y: f32) -> scroll::BarOutcome {
        if !self.scrollbar_held() {
            self.bar_hover_point = rect.filter(|r| r.contains(x, y)).map(|_| (x, y));
        }
        let (mut view, bars) = self.scrollbar_view(rect);
        let out = self.bar_pointer.pointer_move(&mut view, bars, x, y);
        if out.scrolled {
            self.scroll = view.at().1;
        }
        out
    }

    pub fn scrollbar_release(&mut self, rect: Option<Rect>, x: f32, y: f32) -> bool {
        let bars = (rect.and_then(|r| self.bar(r)), None);
        let taken = self.bar_pointer.release(bars, x, y).over;
        if taken {
            self.bar_hover_point = rect.filter(|r| r.contains(x, y)).map(|_| (x, y));
        }
        taken
    }

    /// Wheel and navigation keys take over the offset. Keep the track held until release
    /// and discard its repeat so the old pointer target cannot undo the new scroll.
    pub fn interrupt_track_repeat(&mut self) {
        self.track_repeat_interrupted |= self.bar_pointer.deadline().is_some();
    }

    pub fn scrollbar_deadline(&self) -> Option<Instant> {
        if self.track_repeat_interrupted {
            None
        } else {
            self.bar_pointer.deadline()
        }
    }

    pub fn scrollbar_tick(&mut self, rect: Option<Rect>, now: Instant) -> bool {
        if self.scrollbar_deadline().is_none_or(|due| now < due) {
            return false;
        }
        let (mut view, bars) = self.scrollbar_view(rect);
        let out = self.bar_pointer.tick(&mut view, bars, now);
        if out.scrolled {
            self.scroll = view.at().1;
        }
        out.scrolled
    }

    pub fn scrollbar_held(&self) -> bool {
        self.bar_pointer.held().is_some()
    }

    pub fn scrollbar_cancel(&mut self) -> bool {
        self.bar_hover_point = None;
        self.bar_pointer.cancel()
    }

    /// Model changes invalidate a grab. Idle hover is rechecked once the rows are loaded.
    pub fn scrollbar_cancel_hold(&mut self) -> bool {
        self.scrollbar_held() && self.scrollbar_cancel()
    }

    #[cfg(test)]
    pub fn scrollbar_hovered(&self) -> bool {
        self.bar_pointer.hovered().is_some()
    }

    pub fn scrollbar_leave(&mut self) -> bool {
        self.bar_hover_point = None;
        self.bar_pointer.leave()
    }

    #[cfg(test)]
    pub fn is_dragging(&self) -> bool {
        self.bar_pointer.dragging().is_some()
    }

    /// Draws the rows this view has read: the headers, the cells in their columns, the playing
    /// mark, the selection and the focus, and the scrollbar. No host call: everything drawn was
    /// read by [`Playlist::load`].
    /// As [`paint_moving`](Self::paint_moving), everything at rest (the tests').
    #[cfg(test)]
    pub fn paint(&self, p: &mut Painter, r: Rect, skin: &Skin) {
        self.paint_moving(p, r, skin, &mut Animator::new());
    }

    /// The rows in `r`; what moves (the scrollbar's thumb) asks `anim`.
    pub fn paint_moving(&self, p: &mut Painter, r: Rect, skin: &Skin, anim: &mut Animator) {
        let pal = &skin.pal;
        if r.w < 2.0 || r.h < 2.0 {
            return;
        }
        p.fill(r, pal.page);
        if self.count == 0 {
            p.text_center(Face::Ui, 13.0, r, EMPTY, pal.muted);
            // A file drag over an empty playlist still shows where its files would land (D-051).
            self.paint_insert(p, r, 0.0, 0.0, skin);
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
        let map = self.map();
        // A grouped view keeps a column at the left for the album covers; every track and pad row
        // starts its five columns right of it, and nothing selected or played crosses into it.
        // Pure geometry, so a resize re-formats nothing.
        let (art_col, gutter, spans) = self.column_layout(r);
        let (first, shown) = visible_rows(r, self.scroll);
        let last = (first + shown).min(map.rows());
        let folded_focus = self
            .focus()
            .filter(|&i| !map.item_visible(i))
            .map(|i| map.row_of(i));
        let clip = p.clip(r);
        for ri in first..last {
            let y = self.row_y(r, ri);
            let row = Rect::new(r.x, y, r.w, ROW_H);
            match map.row(ri) {
                Some(Row::Header(g)) => {
                    let start = map.group_start(g).unwrap_or(0);
                    if map.collapsed(Row::Header(g)) {
                        self.paint_folded_state(
                            p,
                            pal,
                            row,
                            &map,
                            Row::Header(g),
                            folded_focus == Some(ri),
                        );
                    }
                    Self::paint_disclosure(p, pal, row, map.collapsed(Row::Header(g)));
                    self.paint_header(p, pal, row, gutter, self.head(start));
                }
                Some(Row::Sub(g)) => {
                    let start = map.group_start(g).unwrap_or(0);
                    // Beside the cover when the cover is the group's, across the view otherwise.
                    let inset = if map.sub_beside_cover() { art_col } else { 0.0 };
                    let row = Rect::new(row.x + inset, row.y, (row.w - inset).max(0.0), row.h);
                    if map.collapsed(Row::Sub(g)) {
                        self.paint_folded_state(
                            p,
                            pal,
                            row,
                            &map,
                            Row::Sub(g),
                            folded_focus == Some(ri),
                        );
                    }
                    let glyph = Rect::new(row.x + SUB_INDENT, row.y, row.w, row.h);
                    Self::paint_disclosure(p, pal, glyph, map.collapsed(Row::Sub(g)));
                    self.paint_subheader(p, pal, row, gutter, self.sub_head(start));
                }
                Some(Row::Item(i)) => self.paint_item(p, skin, row, i, &spans, gutter, art_col),
                // A pad row is a blank row: nothing is drawn in it, and its place keeps the next
                // album's header from cutting the cover beside this one.
                Some(Row::Pad(_)) => {}
                None => break,
            }
        }
        // The covers last, over the art column alone: each is cut at the list's edges and at its
        // own album's rows, so it scrolls with the album and never covers a header.
        if art_col > 0.0 {
            for g in Self::visible_units(&map, first, shown) {
                self.paint_cover(p, r, &map, g, skin);
            }
        }
        // A drag's drop marker: a row's, or files dragged over from Explorer (D-036, D-051).
        self.paint_insert(p, r, art_col, gutter, skin);
        p.restore(clip);
        if let Some((track, thumb)) = bar {
            // Full scrollbars show the track and the wide thumb at rest too.
            let active = self.bar_pointer.active().0 || skin.scroll == Scrollbars::Full;
            // A thin thumb widens as it is taken and narrows after (L4).
            scroll::draw_scrollbar_animated(p, pal, anim, "playlist-scroll", track, thumb, active);
        }
    }

    fn paint_folded_state(
        &self,
        p: &mut Painter,
        pal: &Palette,
        row: Rect,
        map: &RowMap,
        header: Row,
        focused: bool,
    ) {
        let mut selected = self.selected_folds.get(&header).copied().unwrap_or(false);
        if let Some(overlay) = self.overlay
            && let Some((first, count)) = map.header_items(header)
        {
            let end = first + count;
            let overlay_end = overlay.first + overlay.count;
            let overlaps = overlay.first < end && first < overlay_end;
            if !overlay.keep || (overlay.first <= first && end <= overlay_end) {
                selected = overlaps && overlay.on;
            } else if overlaps && overlay.on {
                selected = true;
            }
        }
        if selected {
            p.fill_a(row, pal.accent, 0.16);
        }
        if focused {
            focus_frame(p, pal, row, 0.0, 1.0);
        }
    }

    /// The drop marker (D-036, D-051): a 2 px accent line with rounded ends, as the prototype's
    /// accent lines, across the selection band (right of the covers), on the row edge a drop
    /// would land at, held inside the view. `art_col` is the cover column's width and `gutter`
    /// the scrollbar's, both 0 where there is none.
    fn paint_insert(&self, p: &mut Painter, r: Rect, art_col: f32, gutter: f32, skin: &Skin) {
        let Some(ins) = self.insert else {
            return;
        };
        let pal = &skin.pal;
        let y = self.row_y(r, ins.line);
        let y = y.clamp(r.y + 1.0, r.bottom() - 1.0) - 1.0;
        // Under the selection band exactly: the columns, or the rounded rows' box.
        let cells = Rect::new(r.x + art_col, y, (r.w - art_col).max(0.0), 2.0);
        let band = if skin.rows == Rows::Rounded {
            rounded_box(cells, gutter)
        } else {
            cells
        };
        let w = (band.w - 2.0 * MARK_INSET).max(2.0);
        let x = band.x + MARK_INSET;
        // Solid between half-tone end pixels: a rounded end at this size, kept full strength
        // (a 2 px rounded box would be antialiased to a dimmer line).
        p.fill(Rect::new(x + 1.0, y, w - 2.0, 2.0), pal.accent);
        p.fill_a(Rect::new(x, y, 1.0, 2.0), pal.accent, 0.5);
        p.fill_a(Rect::new(x + w - 1.0, y, 1.0, 2.0), pal.accent, 0.5);
    }

    /// Group `g`'s cover, fitted to its square (a small one scaled up, D-078) and centred in it,
    /// clipped to the list and to the group's own rows below its header. Nothing is drawn without
    /// art: no frame, no placeholder. `Bitmap::image` writes straight into the frame and knows
    /// nothing of the Painter's clip, so the visible band is cut out of the thumbnail's own rows
    /// here.
    ///
    /// A skin with [`Skin::soft_covers`] draws it with rounded corners over a soft shadow
    /// instead, both cut to the art column and the album's rows below its header.
    fn paint_cover(&self, p: &mut Painter, list: Rect, map: &RowMap, g: usize, skin: &Skin) {
        let Some(start) = map.cover_start(g) else {
            return;
        };
        let art = match self.art.get(self.cover_key(start)) {
            Some(a) => a,
            None => return,
        };
        let side = self.art_side;
        let (fw, fh) = crate::art::contain(art.w, art.h, side);
        if fw <= 0.0 || fh <= 0.0 {
            return;
        }
        // The unit's rows under its own header.
        let rows = map.cover_rows(g);
        if rows.is_empty() {
            return;
        }
        // The square: beside the first track row, never under the header.
        let top = self.row_y(list, rows.start) + ART_PAD;
        let boxr = Rect::new(list.x + ART_PAD, top, side, side);
        // Fitted and centred inside the square.
        let dst = Rect::new(
            boxr.x + (boxr.w - fw) / 2.0,
            boxr.y + (boxr.h - fh) / 2.0,
            fw,
            fh,
        );
        if skin.soft_covers {
            self.paint_soft_cover(p, list, &rows, dst, art, skin);
            return;
        }
        // The band that survives: the list, the album's rows below its header, and the square.
        let y0 = dst.y.max(top).max(list.y);
        let y1 = dst
            .bottom()
            .min(self.row_y(list, rows.end))
            .min(list.bottom());
        if y1 <= y0 || dst.x < list.x || dst.right() > list.right() {
            return;
        }
        let scale = if p.scale > 0.0 && p.scale.is_finite() {
            p.scale
        } else {
            1.0
        };
        let (dx, dw) = ((dst.x * scale).round(), (dst.w * scale).round().max(1.0));
        let (dy, dh) = ((dst.y * scale).round(), (dst.h * scale).round().max(1.0));
        let (by, bh) = (
            (y0 * scale).round(),
            ((y1 * scale).round() - (y0 * scale).round()).max(0.0),
        );
        if bh <= 0.0 {
            return;
        }
        // The thumbnail rows that fill the band, as the same fraction of its height.
        let tw = art.w as usize;
        let th = art.h as usize;
        let sy0 = (((by - dy) / dh) * th as f32).round().clamp(0.0, th as f32) as usize;
        let sy1 = (((by + bh - dy) / dh) * th as f32)
            .round()
            .clamp(sy0 as f32, th as f32) as usize;
        if sy1 <= sy0 {
            return;
        }
        let stride = tw * 4;
        let band = &art.rgba[sy0 * stride..sy1 * stride];
        p.bmp
            .image(band, tw as u32, (sy1 - sy0) as u32, dx, by, dw, bh);
    }

    /// A soft cover ([`Skin::soft_covers`]) at `dst`, for the album whose rows under its header
    /// are map rows `rows`: its
    /// shadow and then the picture with rounded corners, both clipped to the art column and to
    /// the album's rows below its header (the Painter's clip, which `Painter::image` honours),
    /// so neither reaches a header, a track's columns or past the list.
    fn paint_soft_cover(
        &self,
        p: &mut Painter,
        list: Rect,
        rows: &Range<usize>,
        dst: Rect,
        art: &crate::art::Art,
        skin: &Skin,
    ) {
        let top = self.row_y(list, rows.start);
        let bottom = self.row_y(list, rows.end);
        let area = Rect::new(list.x, top, self.art_col_width(), bottom - top);
        let clip = p.clip(area);
        let radius = if skin.radius.is_finite() {
            skin.radius.clamp(0.0, COVER_RADIUS)
        } else {
            0.0
        };
        let k = skin.shadow * if skin.pal.dark { 1.0 } else { LIGHT_SHADOW };
        p.soft_shadow(dst, radius, &COVER_SHADOW, k);
        p.image(&art.rgba, art.w, art.h, dst, radius, 1.0);
        p.restore(clip);
    }

    /// A group's header row: its text in semibold, then a hairline to the right edge. Never
    /// selected, focused or marked playing.
    fn paint_disclosure(p: &mut Painter, pal: &Palette, row: Rect, collapsed: bool) {
        if row.w >= ROW_H {
            mdshared_ui::glyph::draw_disclosure(
                p,
                row.x + ROW_H / 2.0,
                row.cy(),
                9.0,
                if collapsed { 0.0 } else { 1.0 },
                pal.muted,
            );
        }
    }

    fn paint_header(&self, p: &mut Painter, pal: &Palette, row: Rect, gutter: f32, text: &str) {
        let x = row.x + ROW_H;
        let drawn = p.text(
            Face::Semibold,
            13.0,
            x,
            row.cy(),
            text,
            pal.text,
            (row.w - gutter - ROW_H - PAD).max(0.0),
        );
        let x0 = if text.is_empty() { x } else { x + drawn + 8.0 };
        let x1 = row.right() - gutter - PAD;
        if x1 - x0 >= 16.0 {
            let hair = p.px();
            p.fill(Rect::new(x0, row.cy().round(), x1 - x0, hair), pal.line);
        }
    }

    /// A subgroup's header row (D-190): quieter than a group's, its text muted and a step in from
    /// the group's, then the same hairline.
    fn paint_subheader(&self, p: &mut Painter, pal: &Palette, row: Rect, gutter: f32, text: &str) {
        let x = row.x + ROW_H + SUB_INDENT;
        let drawn = p.text(
            Face::Semibold,
            12.0,
            x,
            row.cy(),
            text,
            pal.muted,
            (row.w - gutter - ROW_H - PAD - SUB_INDENT).max(0.0),
        );
        let x0 = if text.is_empty() { x } else { x + drawn + 8.0 };
        let x1 = row.right() - gutter - PAD;
        if x1 - x0 >= 16.0 {
            let hair = p.px();
            p.fill(Rect::new(x0, row.cy().round(), x1 - x0, hair), pal.line);
        }
    }

    /// An item row: the playing fill and mark, the selection tint, each text cell inside its own
    /// span (so nothing spills into a neighbour), and the focus frame.
    #[allow(clippy::too_many_arguments)]
    fn paint_item(
        &self,
        p: &mut Painter,
        skin: &Skin,
        row: Rect,
        i: usize,
        spans: &[(f32, f32)],
        gutter: f32,
        art_col: f32,
    ) {
        let pal = &skin.pal;
        // The five columns only: the cover column keeps the background, whatever the row's state.
        let cells = Rect::new(row.x + art_col, row.y, (row.w - art_col).max(0.0), row.h);
        // The box the playing fill and the selection take: the columns, or with rounded rows a
        // box inside them, clear of the scrollbar's gutter.
        let rounded = skin.rows == Rows::Rounded;
        let (fill, radius) = if rounded {
            (rounded_box(cells, gutter), skin.radius)
        } else {
            (cells, 0.0)
        };
        if self.playing == Some(i) {
            p.rbox(fill, radius, skin.playing);
            if skin.rows == Rows::Bar {
                // The bar at the row's left end, inside the columns.
                let bar = Rect::new(cells.x, row.y + 3.0, 3.0, (row.h - 6.0).max(0.0));
                p.rbox(bar, 1.5, pal.accent);
            }
            // In the Playing column, where it is shown (D-180); never over the cover column.
            if !skin.prototype
                && let Some(&(sx, _)) = self.mark_span(spans)
            {
                let (cx, cy) = (sx + 11.0, row.cy());
                p.polygon(
                    &[(cx - 3.5, cy - 4.5), (cx - 3.5, cy + 4.5), (cx + 4.5, cy)],
                    pal.accent,
                );
            }
        }
        // A queued item that is not playing shows its place in foobar2000's queue (1 next) where the
        // playing mark would be: the Playing column, inside the columns (D-085).
        if self.playing != Some(i)
            && let Some(place) = self.queue_place(i)
            && let Some(&(sx, sw)) = self.mark_span(spans)
        {
            paint_queue_mark(p, pal, Rect::new(sx, row.y, sw, row.h), place + 1);
        }
        let selected = self.is_selected(i);
        if selected {
            let a = if skin.prototype { SELECTED } else { 0.16 };
            p.rbox_a(fill, radius, pal.accent, a);
        }
        let playing = self.playing == Some(i);
        if let Some(cells) = self.text.get(&i) {
            let texts = self.cols.iter().zip(spans).filter(|(c, _)| c.has_script());
            for ((col, &(sx, sw)), cell) in texts.zip(cells) {
                if col.is_rating() && sw > 0. {
                    let value = cell.s.trim().parse::<u8>().unwrap_or(0).min(5);
                    let step = sw / 5.;
                    let d = (step - 3.).clamp(1., 10.);
                    let old = p.clip(Rect::new(sx, row.y, sw, row.h));
                    for k in 0..5 {
                        let dot = Rect::new(
                            sx + (k as f32 + 0.5) * step - d / 2.,
                            row.cy() - d / 2.,
                            d,
                            d,
                        );
                        p.rbox_a(
                            dot,
                            d / 2.,
                            if k < value { pal.accent } else { pal.muted },
                            if k < value { 1. } else { 0.35 },
                        );
                    }
                    p.restore(old);
                    continue;
                }
                if sw <= 0.0 || cell.s.is_empty() {
                    continue;
                }
                let (face, color) = if skin.prototype {
                    cell_style(&col.id, playing, pal)
                } else {
                    (Face::Ui, pal.text)
                };
                let mut w = cell.w.get();
                if face != Face::Ui {
                    // The playing title alone is semibold: measured as drawn, not cached.
                    w = p.measure(face, 13.0, &cell.s);
                } else if w.is_nan() {
                    w = p.measure(Face::Ui, 13.0, &cell.s);
                    cell.w.set(w);
                }
                let (x, max) = columns::text_x(col.align, sx, sw, w);
                // A text that fits is drawn without measuring it again.
                let max = if w <= max { f32::INFINITY } else { max };
                let old = p.clip(Rect::new(sx, row.y, sw, row.h));
                p.text(face, 13.0, x, row.cy(), &cell.s, color, max);
                p.restore(old);
            }
        }
        if self.focus() == Some(i) && !(skin.prototype && selected) {
            let a = if skin.prototype { FOCUS } else { 1.0 };
            if rounded {
                round_frame(p, pal, fill, radius, a);
            } else {
                focus_frame(p, pal, cells, gutter, a);
            }
        }
    }
}

/// The queue mark: the place in the queue in the accent, semibold, centred in the Playing column's
/// span and cut to it (a place past 99 is elided at the column's width) (D-085).
fn paint_queue_mark(p: &mut Painter, pal: &Palette, span: Rect, place: usize) {
    let text = place.to_string();
    let w = p.measure(Face::Semibold, QUEUE_TEXT, &text);
    let x = span.x + ((span.w - w) / 2.0).max(1.0);
    let old = p.clip(span);
    p.text(
        Face::Semibold,
        QUEUE_TEXT,
        x,
        span.cy(),
        &text,
        pal.accent,
        span.w - 2.0,
    );
    p.restore(old);
}

/// The queue mark's size: smaller than a cell's 13 so two digits fit the 24 px Playing column.
const QUEUE_TEXT: f32 = 11.0;

/// A selection drawn before the host has answered (D-052, D-085): items `first..first + count`
/// are drawn `on` (selected) or not; the rest are drawn unselected (`keep` false: the range is the
/// whole selection) or as they were read (`keep` true: Ctrl's toggle and added ranges).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Overlay {
    first: usize,
    count: usize,
    focus: usize,
    keep: bool,
    on: bool,
}

impl Overlay {
    /// The range as the whole selection.
    fn only(first: usize, count: usize, focus: usize) -> Overlay {
        Overlay {
            first,
            count,
            focus,
            keep: false,
            on: true,
        }
    }
}

/// The selection's strength over the page in the prototype's rows.
const SELECTED: f32 = 0.30;
/// The focus frame's strength in the prototype's rows.
const FOCUS: f32 = 0.55;

/// How the prototype draws the `n`th text column (artist/album, number, title, duration): the
/// number and the duration muted, the playing row's number in the accent and its title in the
/// accent and semibold.
fn cell_style(id: &str, playing: bool, pal: &Palette) -> (Face, Rgb) {
    // By the stock column's id, wherever it now stands (D-180).
    match (id, playing) {
        ("track", true) => (Face::Ui, pal.accent),
        ("title", true) => (Face::Semibold, pal.accent),
        ("track", false) | ("duration", _) => (Face::Ui, pal.muted),
        _ => (Face::Ui, pal.text),
    }
}

/// A rounded row's box inside its columns: clear of the scrollbar's gutter, a pixel off its
/// neighbours above and below.
fn rounded_box(cells: Rect, gutter: f32) -> Rect {
    Rect::new(
        cells.x + 2.0,
        cells.y + 1.0,
        (cells.w - gutter - 6.0).max(0.0),
        (cells.h - 2.0).max(0.0),
    )
}

/// The focus frame of a rounded row: a hairline round its box.
fn round_frame(p: &mut Painter, pal: &Palette, r: Rect, radius: f32, alpha: f32) {
    let hair = p.px();
    let f = Rect::new(
        r.x + hair / 2.0,
        r.y + hair / 2.0,
        (r.w - hair).max(0.0),
        (r.h - hair).max(0.0),
    );
    let k = radius.min(f.w / 2.0).min(f.h / 2.0).max(0.0);
    let path = Path::new()
        .move_to(f.x + k, f.y)
        .line_to(f.right() - k, f.y)
        .quad_to(f.right(), f.y, f.right(), f.y + k)
        .line_to(f.right(), f.bottom() - k)
        .quad_to(f.right(), f.bottom(), f.right() - k, f.bottom())
        .line_to(f.x + k, f.bottom())
        .quad_to(f.x, f.bottom(), f.x, f.bottom() - k)
        .line_to(f.x, f.y + k)
        .quad_to(f.x, f.y, f.x + k, f.y)
        .close();
    p.stroke_path(&path, hair, pal.accent, alpha);
}

/// A focus frame just inside a row, drawn as four hairlines so the selection under it shows.
fn focus_frame(p: &mut Painter, pal: &Palette, row: Rect, gutter: f32, alpha: f32) {
    let hair = p.px();
    let w = (row.w - gutter).max(2.0 * hair);
    let f = Rect::new(row.x, row.y + hair, w, (row.h - 2.0 * hair).max(hair));
    let mut line = |r: Rect| {
        if alpha >= 1.0 {
            p.fill(r, pal.accent);
        } else {
            p.fill_a(r, pal.accent, alpha);
        }
    };
    line(Rect::new(f.x, f.y, f.w, hair));
    line(Rect::new(f.x, f.bottom() - hair, f.w, hair));
    // The sides between the top and the bottom, so no corner is blended twice.
    line(Rect::new(
        f.x,
        f.y + hair,
        hair,
        (f.h - 2.0 * hair).max(0.0),
    ));
    line(Rect::new(
        f.right() - hair,
        f.y + hair,
        hair,
        (f.h - 2.0 * hair).max(0.0),
    ));
}

/// The rows a view of `rect` covers from `scroll`: the first row and how many (a partly visible
/// row at either end counts).
pub fn visible_rows(rect: Rect, scroll: impl Into<f64>) -> (usize, usize) {
    let scroll = scroll.into();
    if rect.h <= 0.0 {
        return (0, 0);
    }
    let scroll = if scroll.is_finite() {
        scroll.max(0.0)
    } else {
        0.0
    };
    let first = (scroll / f64::from(ROW_H)).floor() as usize;
    let end = ((scroll + f64::from(rect.h)) / f64::from(ROW_H)).ceil() as usize;
    (first, end.saturating_sub(first))
}

/// How far a view of `rows` rows (items and headers) can scroll before its last row reaches the
/// bottom.
pub fn max_scroll(rows: usize, rect: Rect) -> f64 {
    (rows as f64 * f64::from(ROW_H) - f64::from(rect.h)).max(0.0)
}

/// Rows one page key moves: a whole view, at least one row.
pub fn page(rect: Rect) -> usize {
    (rect.h / ROW_H).floor().max(1.0) as usize
}

#[cfg(test)]
mod levels_tests;
#[cfg(test)]
mod tests;
