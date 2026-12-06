//! The row map (D-018, D-021): which row of the view is which item, where the group headers are,
//! and how many blank rows follow a short album. Pure: built from the group start items the shim
//! answered, and nothing is kept per item, so a 100 000-item playlist in 8 000 albums is the 8 000
//! starts plus one row number per group. Every lookup is a binary search.
//!
//! A group whose key formatted empty (a run of streams, of untagged files) is *blank* (D-060): it
//! has no header row and no pad rows, its items follow the group before it directly.
//!
//! Two levels (D-190): a group may be divided into subgroups, each under a header of its own; the
//! shim's starts are then the subgroups' and a byte each says which of them start a group.

/// What a row of the view shows.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Row {
    /// The header above the group that run `g` starts (its index among the runs, not an item).
    Header(usize),
    /// The subgroup header above run `g` (D-190): the second level, under the group's header.
    Sub(usize),
    /// Item `i` of the playlist.
    Item(usize),
    /// A blank pad row after run `g`'s last item: what keeps the next album's header from
    /// cutting the cover drawn beside this one (D-021).
    Pad(usize),
}

/// The shim's bits for a run (`MDP_GROUP_*`, D-190): its group key formatted empty; it continues
/// the group of the run before it (only the subgroup key changed); its subgroup key formatted
/// empty.
pub const RUN_BLANK: u8 = 1;
pub const RUN_SUB_ONLY: u8 = 2;
pub const RUN_SUB_BLANK: u8 = 4;

/// How the runs are drawn (D-190): one level of headers or two, which level the cover column
/// follows, and whether a group's only subgroup goes without its header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    /// A second level: a run whose subgroup key is not empty gets a subgroup header.
    pub two: bool,
    /// The cover (and its pads) belongs to the subgroup, not the group: artist, then album.
    pub art_sub: bool,
    /// A group with one subgroup shows no subgroup header: an album on one disc.
    pub lone_hidden: bool,
}

const HEAD: u8 = 1;
const SUB: u8 = 2;
/// The run starts a cover unit; that unit has a cover (and pads).
const UNIT: u8 = 4;
const COVER: u8 = 8;
/// The run starts a group (its group key differs from the run before it), header or not.
const TOP: u8 = 16;
const CLOSED_HEAD: u8 = 32;
const CLOSED_SUB: u8 = 64;
const HIDDEN: u8 = 128;
const FOLD_BITS: u8 = CLOSED_HEAD | CLOSED_SUB | HIDDEN;

/// The rows of a playlist of `count` items: a header row above each group, its items, and enough
/// blank pad rows for every group to be `min_rows` rows tall under its header. `starts` empty is
/// the flat view: row r is item r, no headers, no pads.
///
/// With two levels (D-190) a *run* is what the shim's starts divide the items into: a group's
/// subgroup. A run has a group header above it when it starts a group whose key is not empty, then
/// a subgroup header when its subgroup key is not empty, then its items, then pads when it ends a
/// cover unit that is short. With one level a run is a group, as before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowMap {
    count: usize,
    starts: Vec<usize>,
    /// The first row of each run, so a run's rows are one range lookup. One entry per run.
    first: Vec<usize>,
    /// What each run has: `HEAD`, `SUB`, `UNIT`, `COVER`, `TOP`. One entry per run.
    kind: Vec<u8>,
    /// The pad rows after each run; empty when no run has any.
    pads: Vec<u16>,
    /// The runs that start a cover unit, ascending, when a unit can hold several runs (two levels
    /// with the cover on the group); empty when every run is its own unit.
    units: Vec<usize>,
    /// Top-level starts for a map with two levels.
    tops: Vec<usize>,
    /// Rows every cover unit has under its header at least: 0 is the map of a view without covers.
    min_rows: usize,
    shape: Shape,
}

impl RowMap {
    /// No headers: row r is item r.
    pub fn flat(count: usize) -> RowMap {
        RowMap {
            count,
            ..RowMap::default()
        }
    }

    /// Headers above the groups starting at `starts`, each group `1 + max(items, min_rows)` rows
    /// tall. None unless the first starts at item 0, they strictly ascend and all are items of the
    /// playlist; an empty playlist has no groups. `min_rows == 0` is the map of a view without an
    /// art column, exactly as before D-021.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn grouped(count: usize, starts: Vec<usize>, min_rows: usize) -> Option<RowMap> {
        let blank = vec![false; starts.len()];
        RowMap::with_blanks(count, starts, &blank, min_rows)
    }

    /// As [`grouped`](Self::grouped), with the groups `blank` marks drawn with no header and no
    /// pads (D-060): a blank group's items follow the rows before it. `blank` holds one flag per
    /// start (a missing one is not blank, an extra one is ignored). A map whose every group is blank
    /// is the flat view, so a playlist of streams has no headers and no cover column at all.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn with_blanks(
        count: usize,
        starts: Vec<usize>,
        blank: &[bool],
        min_rows: usize,
    ) -> Option<RowMap> {
        let flags: Vec<u8> = blank.iter().map(|b| u8::from(*b) * RUN_BLANK).collect();
        RowMap::leveled(count, starts, &flags, Shape::default(), min_rows)
    }

    /// The map of the runs starting at `starts`, each with the shim's `flags` (`RUN_*`; a missing
    /// one is 0, an extra one is ignored), drawn as `shape` says (D-190). With one level only
    /// `RUN_BLANK` is read, and the map is [`with_blanks`](Self::with_blanks)'s. A cover unit (the
    /// group, or the subgroup when `shape.art_sub`) is `min_rows` rows tall under its header at
    /// least, its pads after its last run. A map with no header of either level is the flat view.
    pub fn leveled(
        count: usize,
        starts: Vec<usize>,
        flags: &[u8],
        shape: Shape,
        min_rows: usize,
    ) -> Option<RowMap> {
        if count == 0 {
            return starts.is_empty().then(|| RowMap::flat(0));
        }
        if starts.first() != Some(&0)
            || !starts.windows(2).all(|w| w[0] < w[1])
            || starts.last().is_some_and(|s| *s >= count)
        {
            return None;
        }
        let n = starts.len();
        let art_sub = shape.two && shape.art_sub;
        let mut kind: Vec<u8> = Vec::with_capacity(n);
        for g in 0..n {
            let f = flags.get(g).copied().unwrap_or(0);
            // With one level every run is a group, whatever the byte says.
            let top = g == 0 || !shape.two || f & RUN_SUB_ONLY == 0;
            let mut k = 0u8;
            if top {
                k |= TOP;
                if f & RUN_BLANK == 0 {
                    k |= HEAD;
                }
            }
            if shape.two && f & RUN_SUB_BLANK == 0 {
                k |= SUB;
            }
            if art_sub {
                k |= UNIT;
                if f & RUN_SUB_BLANK == 0 {
                    k |= COVER;
                }
            } else if top {
                k |= UNIT;
                if f & RUN_BLANK == 0 {
                    k |= COVER;
                }
            }
            kind.push(k);
        }
        if shape.two && shape.lone_hidden {
            // A group of one run: its subgroup header says nothing the group's does not.
            for g in 0..n {
                let lone = kind[g] & TOP != 0 && kind.get(g + 1).is_none_or(|k| k & TOP != 0);
                if lone {
                    kind[g] &= !SUB;
                }
            }
        }
        if !kind.iter().any(|k| k & (HEAD | SUB) != 0) {
            return Some(RowMap::flat(count));
        }
        let mut map = RowMap {
            count,
            starts,
            kind,
            min_rows,
            shape,
            ..RowMap::default()
        };
        if shape.two {
            map.tops = (0..n).filter(|&g| map.kind(g) & TOP != 0).collect();
            if !art_sub {
                map.units = map.tops.clone();
            }
        }
        map.reflow();
        Some(map)
    }

    /// Rebuild the visible row offsets and cover padding once, after a change to the map.
    fn reflow(&mut self) {
        let mut parent_closed = false;
        for kind in &mut self.kind {
            if *kind & TOP != 0 {
                parent_closed = *kind & CLOSED_HEAD != 0;
            }
            *kind &= !HIDDEN;
            if parent_closed {
                *kind |= HIDDEN;
            }
        }
        self.pads.clear();
        if self.min_rows > 0 {
            self.pads.resize(self.starts.len(), 0);
            let mut unit = 0;
            while unit < self.starts.len() {
                let mut end = unit + 1;
                while end < self.starts.len() && self.kind(end) & UNIT == 0 {
                    end += 1;
                }
                if self.cover_start(unit).is_some() {
                    let mut body = 0;
                    for g in unit..end {
                        body += self.visible_items(g);
                        if !self.shape.art_sub && self.has_sub(g) {
                            body += 1;
                        }
                    }
                    self.pads[end - 1] =
                        u16::try_from(self.min_rows.saturating_sub(body)).unwrap_or(u16::MAX);
                }
                unit = end;
            }
            if self.pads.iter().all(|&pad| pad == 0) {
                self.pads.clear();
            }
        }
        self.first.clear();
        let mut row = 0;
        for g in 0..self.starts.len() {
            self.first.push(row);
            row += self.run_rows(g);
        }
    }

    pub fn has_folds(&self) -> bool {
        self.kind.iter().any(|k| k & FOLD_BITS != 0)
    }

    /// Transfer view state only when the new map describes the same runs.
    pub fn inherit_folds(&mut self, old: &Self) {
        if self.count == old.count
            && self.starts == old.starts
            && self
                .kind
                .iter()
                .zip(&old.kind)
                .all(|(&a, &b)| a == b & !FOLD_BITS)
            && old.has_folds()
        {
            for (new, old) in self.kind.iter_mut().zip(&old.kind) {
                *new |= old & (CLOSED_HEAD | CLOSED_SUB);
            }
            self.reflow();
        }
    }

    pub fn toggle(&mut self, row: Row) -> bool {
        let (run, flag) = match row {
            Row::Header(g) if self.is_headed(g) => (g, CLOSED_HEAD),
            Row::Sub(g) if self.has_sub(g) => (g, CLOSED_SUB),
            _ => return false,
        };
        self.kind[run] ^= flag;
        self.reflow();
        true
    }

    pub fn collapsed(&self, row: Row) -> bool {
        match row {
            Row::Header(g) => self.kind(g) & CLOSED_HEAD != 0,
            Row::Sub(g) => self.kind(g) & CLOSED_SUB != 0,
            _ => false,
        }
    }

    pub fn fold_target(&self, item: usize, expand: bool) -> Option<Row> {
        let g = self.group_of_item(item)?;
        let top = self.top_of(g);
        let head = Row::Header(top);
        let sub = Row::Sub(g);
        if expand {
            [head, sub].into_iter().find(|&r| self.collapsed(r))
        } else if self.has_sub(g) && !self.collapsed(sub) {
            Some(sub)
        } else {
            (self.is_headed(top) && !self.collapsed(head)).then_some(head)
        }
    }

    fn top_of(&self, run: usize) -> usize {
        self.tops
            .partition_point(|&top| top <= run)
            .checked_sub(1)
            .map_or(run, |i| self.tops[i])
    }

    pub fn item_visible(&self, item: usize) -> bool {
        self.group_of_item(item)
            .is_none_or(|g| self.kind(g) & (HIDDEN | CLOSED_SUB) == 0)
    }

    /// Expand both ancestors of a track explicitly revealed by the user.
    pub fn expand_to(&mut self, item: usize) -> bool {
        let Some(g) = self
            .group_of_item(item)
            .filter(|_| !self.item_visible(item))
        else {
            return false;
        };
        let top = self.top_of(g);
        self.kind[top] &= !CLOSED_HEAD;
        self.kind[g] &= !CLOSED_SUB;
        self.reflow();
        true
    }

    fn kind(&self, g: usize) -> u8 {
        self.kind.get(g).copied().unwrap_or(0)
    }

    /// Whether run `g` has a group header row above it: false for a blank group, a run that
    /// continues a group, and no run.
    pub fn is_headed(&self, g: usize) -> bool {
        self.kind(g) & HEAD != 0
    }

    /// Whether run `g` has a subgroup header row (D-190).
    pub fn has_sub(&self, g: usize) -> bool {
        self.kind(g) & (SUB | HIDDEN) == SUB
    }

    pub fn header_row(&self, header: Row) -> Option<usize> {
        match header {
            Row::Header(g) if self.is_headed(g) => Some(self.first[g]),
            Row::Sub(g) if self.has_sub(g) => Some(self.first[g] + usize::from(self.is_headed(g))),
            _ => None,
        }
    }

    /// The header rows above run `g`'s first item: 0, 1 or 2.
    fn heads(&self, g: usize) -> usize {
        usize::from(self.is_headed(g)) + usize::from(self.has_sub(g))
    }

    fn visible_items(&self, g: usize) -> usize {
        if self.kind(g) & (HIDDEN | CLOSED_SUB) != 0 {
            0
        } else {
            Self::items_in(&self.starts, self.count, g)
        }
    }

    /// The rows run `g` takes: its headers, items and pads.
    fn run_rows(&self, g: usize) -> usize {
        self.heads(g) + self.visible_items(g) + self.pads.get(g).map_or(0, |p| usize::from(*p))
    }

    /// How many items run `g` holds.
    fn items_in(starts: &[usize], count: usize, g: usize) -> usize {
        let start = starts[g];
        let end = starts.get(g + 1).copied().unwrap_or(count);
        end.saturating_sub(start)
    }

    /// Rows in the view: every header, every item and every pad.
    pub fn rows(&self) -> usize {
        match self.first.last() {
            Some(&first_last) => first_last + self.run_rows(self.starts.len() - 1),
            None => self.count,
        }
    }

    /// Whether this map has album groups at all (and so an art column, D-021).
    pub fn has_groups(&self) -> bool {
        !self.starts.is_empty()
    }

    /// The run whose rows include row `r`, None on a flat map or past the last row.
    pub fn group_of_row(&self, r: usize) -> Option<usize> {
        if !self.has_groups() || r >= self.rows() {
            return None;
        }
        Some(self.first.partition_point(|&f| f <= r).saturating_sub(1))
    }

    /// The run item `item` is in, None on a flat map.
    pub fn group_of_item(&self, item: usize) -> Option<usize> {
        if !self.has_groups() || item >= self.count {
            return None;
        }
        Some(
            self.starts
                .partition_point(|&s| s <= item)
                .saturating_sub(1),
        )
    }

    /// Run `g`'s rows: its first header row through its last pad row (empty for no such run).
    pub fn group_rows(&self, g: usize) -> std::ops::Range<usize> {
        let Some(&start) = self.first.get(g) else {
            return 0..0;
        };
        let end = self
            .first
            .get(g + 1)
            .copied()
            .unwrap_or_else(|| self.rows());
        start..end
    }

    /// Rows run `g` takes, headers and pads included.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn group_len(&self, g: usize) -> usize {
        let r = self.group_rows(g);
        r.end - r.start
    }

    /// The run that starts the cover unit run `g` is in: `g` itself unless the cover follows a
    /// group of several subgroups (D-190).
    pub fn unit_of(&self, g: usize) -> usize {
        if self.units.is_empty() {
            return g;
        }
        let k = self.units.partition_point(|&u| u <= g).saturating_sub(1);
        self.units.get(k).copied().unwrap_or(g)
    }

    /// The run after the last one of the unit starting at run `u`.
    pub fn unit_end(&self, u: usize) -> usize {
        if self.units.is_empty() {
            return (u + 1).min(self.starts.len());
        }
        let k = self.units.partition_point(|&x| x <= u);
        self.units.get(k).copied().unwrap_or(self.starts.len())
    }

    /// The first item of the cover unit starting at run `u`, when that unit has a cover: a group
    /// or subgroup whose key is not empty.
    pub fn cover_start(&self, u: usize) -> Option<usize> {
        if self.kind(u) & COVER == 0
            || self.kind(u) & HIDDEN != 0
            || self.shape.art_sub && self.kind(u) & CLOSED_SUB != 0
        {
            return None;
        }
        self.cover_item(u)
    }

    pub fn cover_item(&self, u: usize) -> Option<usize> {
        if self.kind(u) & COVER == 0 {
            return None;
        }
        self.starts.get(u).copied()
    }

    /// The rows the cover of the unit starting at run `u` may be drawn beside: from the row under
    /// the unit's own header through its last pad row. Empty for no such unit.
    pub fn cover_rows(&self, u: usize) -> std::ops::Range<usize> {
        let Some(&start) = self.first.get(u) else {
            return 0..0;
        };
        let end = self
            .first
            .get(self.unit_end(u))
            .copied()
            .unwrap_or_else(|| self.rows());
        // The unit's header is the last header row of its first run when the cover follows the
        // subgroup, the group's header otherwise.
        let above = if self.shape.two && self.shape.art_sub {
            self.heads(u)
        } else {
            usize::from(self.kind(u) & HEAD != 0)
        };
        (start + above).min(end)..end
    }

    /// Whether a subgroup header is drawn right of the cover column rather than across it: the
    /// cover follows the group, and runs beside its subgroups' headers.
    pub fn sub_beside_cover(&self) -> bool {
        self.shape.two && !self.shape.art_sub
    }

    /// The items a header row stands for: run `g`'s for a subgroup header, the whole group's
    /// (every run up to the next group) for a group header. Their first item and how many.
    pub fn header_items(&self, row: Row) -> Option<(usize, usize)> {
        let (g, end) = match row {
            Row::Sub(g) => (g, g + 1),
            Row::Header(g) => {
                let end = if self.tops.is_empty() {
                    g + 1
                } else {
                    let next = self.tops.partition_point(|&top| top <= g);
                    self.tops.get(next).copied().unwrap_or(self.starts.len())
                };
                (g, end)
            }
            Row::Item(_) | Row::Pad(_) => return None,
        };
        let start = self.starts.get(g).copied()?;
        let stop = self.starts.get(end).copied().unwrap_or(self.count);
        Some((start, stop.saturating_sub(start)))
    }

    /// What row `r` shows, None past the last row.
    pub fn row(&self, r: usize) -> Option<Row> {
        if r >= self.rows() {
            return None;
        }
        let Some(g) = self.group_of_row(r) else {
            return Some(Row::Item(r));
        };
        let mut at = r - self.first[g];
        if self.kind(g) & HEAD != 0 {
            if at == 0 {
                return Some(Row::Header(g));
            }
            at -= 1;
        }
        if self.has_sub(g) {
            if at == 0 {
                return Some(Row::Sub(g));
            }
            at -= 1;
        }
        if at < self.visible_items(g) {
            Some(Row::Item(self.starts[g] + at))
        } else {
            Some(Row::Pad(g))
        }
    }

    /// Whether row `r` is a header row, of either level.
    #[cfg(test)]
    pub fn is_header(&self, r: usize) -> bool {
        matches!(self.row(r), Some(Row::Header(_) | Row::Sub(_)))
    }

    /// The row item `item` is drawn in: under its run's headers, then the rows above its own run.
    pub fn row_of(&self, item: usize) -> usize {
        let Some(g) = self.group_of_item(item) else {
            return item;
        };
        if self.kind(g) & HIDDEN != 0 {
            return self.first[self.top_of(g)];
        }
        if self.kind(g) & CLOSED_SUB != 0 {
            return self.first[g] + usize::from(self.is_headed(g));
        }
        self.first[g] + self.heads(g) + (item - self.starts[g])
    }

    /// Whether `item` is the first of a group with a header, so a header row is right above it (a
    /// blank group's first item has none, D-060).
    pub fn is_start(&self, item: usize) -> bool {
        self.heads_above(item) > 0
    }

    /// The header rows right above `item`: 2 for the first item of a group and of its first
    /// subgroup, 1 under one header, 0 for any other item.
    pub fn heads_above(&self, item: usize) -> usize {
        self.starts.binary_search(&item).map_or(0, |g| {
            if self.item_visible(item) {
                self.heads(g)
            } else {
                0
            }
        })
    }

    /// The first item of group `g`, None when there is no such group.
    pub fn group_start(&self, g: usize) -> Option<usize> {
        self.starts.get(g).copied()
    }

    /// The nearest keyboard stop, looking in the requested direction first. A closed header
    /// represents its first track. Expanded headers and pads are skipped (D-050, D-199).
    pub fn nearest_item(&self, row: usize, down: bool) -> Option<usize> {
        let last = self.rows().checked_sub(1)?;
        if row > last {
            return None;
        }
        let scan = |down: bool| {
            let mut r = row;
            loop {
                match self.row(r)? {
                    Row::Item(i) => return Some(i),
                    header if self.collapsed(header) => {
                        return self.header_items(header).map(|(first, _)| first);
                    }
                    _ => {}
                }
                let next = if down {
                    (r + 1).min(last)
                } else {
                    r.saturating_sub(1)
                };
                if next == r {
                    return None;
                }
                r = next;
            }
        };
        scan(down).or_else(|| scan(!down))
    }

    /// The first or last keyboard stop in the view.
    pub fn edge_item(&self, end: bool) -> Option<usize> {
        let r = if end { self.rows().checked_sub(1)? } else { 0 };
        self.nearest_item(r, !end)
    }

    /// The item a page key lands on from item `at`: the row of `at` moved `rows` rows down (or up,
    /// `down` false), held inside the playlist, then the nearest item row that way. This is what
    /// makes a page a page of rows — the headers and the pads between albums take rows too — and
    /// not a page of items (D-050). None when `at` is no item.
    pub fn page_item(&self, at: usize, rows: usize, down: bool) -> Option<usize> {
        if at >= self.count {
            return None;
        }
        let last = self.rows().checked_sub(1)?;
        let from = self.row_of(at).min(last);
        let to = if down {
            from.saturating_add(rows).min(last)
        } else {
            from.saturating_sub(rows)
        };
        self.nearest_item(to, down)
    }

    /// The items the map was built for.
    pub fn count(&self) -> usize {
        self.count
    }
}
