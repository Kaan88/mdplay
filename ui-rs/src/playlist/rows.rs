//! The row map (D-018, D-021): which row of the view is which item, where the group headers are,
//! and how many blank rows follow a short album. Pure: built from the group start items the shim
//! answered, and nothing is kept per item, so a 100 000-item playlist in 8 000 albums is the 8 000
//! starts plus one row number per group. Every lookup is a binary search.
//!
//! A group whose key formatted empty (a run of streams, of untagged files) is *blank* (D-060): it
//! has no header row and no pad rows, its items follow the group before it directly.

/// What a row of the view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// The header above group `g` (its index among the groups, not an item).
    Header(usize),
    /// Item `i` of the playlist.
    Item(usize),
    /// A blank pad row after group `g`'s last item: what keeps the next album's header from
    /// cutting the cover drawn beside this one (D-021).
    Pad(usize),
}

/// The rows of a playlist of `count` items: a header row above each group, its items, and enough
/// blank pad rows for every group to be `min_rows` rows tall under its header. `starts` empty is
/// the flat view: row r is item r, no headers, no pads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowMap {
    count: usize,
    starts: Vec<usize>,
    /// The first row of each group, so a group's rows are one range lookup. One entry per group.
    first: Vec<usize>,
    /// Whether each group has a header (and pads): false for a blank group. One entry per group.
    headed: Vec<bool>,
    /// Rows every group has under its header at least: 0 is the map of a view without covers.
    min_rows: usize,
}

impl RowMap {
    /// No headers: row r is item r.
    pub fn flat(count: usize) -> RowMap {
        RowMap {
            count,
            starts: Vec::new(),
            first: Vec::new(),
            headed: Vec::new(),
            min_rows: 0,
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
    pub fn with_blanks(
        count: usize,
        starts: Vec<usize>,
        blank: &[bool],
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
        let headed: Vec<bool> = (0..starts.len())
            .map(|g| !blank.get(g).copied().unwrap_or(false))
            .collect();
        if !headed.iter().any(|h| *h) {
            return Some(RowMap::flat(count));
        }
        let mut first = Vec::with_capacity(starts.len());
        let mut row = 0usize;
        for (g, head) in headed.iter().enumerate() {
            first.push(row);
            let items = Self::items_in(&starts, count, g);
            row += if *head {
                1 + items.max(min_rows)
            } else {
                items
            };
        }
        Some(RowMap {
            count,
            starts,
            first,
            headed,
            min_rows,
        })
    }

    /// Whether group `g` has a header row (and pads): false for a blank group and for no group.
    pub fn is_headed(&self, g: usize) -> bool {
        self.headed.get(g).copied().unwrap_or(false)
    }

    /// The rows group `g` takes below its header row (none for a blank group): its items and pads.
    fn body_rows(&self, g: usize) -> usize {
        let items = Self::items_in(&self.starts, self.count, g);
        if self.is_headed(g) {
            1 + items.max(self.min_rows)
        } else {
            items
        }
    }

    /// How many items group `g` holds.
    fn items_in(starts: &[usize], count: usize, g: usize) -> usize {
        let start = starts[g];
        let end = starts.get(g + 1).copied().unwrap_or(count);
        end.saturating_sub(start)
    }

    /// Rows in the view: every header, every item and every pad.
    pub fn rows(&self) -> usize {
        match self.first.last() {
            Some(&first_last) => first_last + self.body_rows(self.starts.len() - 1),
            None => self.count,
        }
    }

    /// Whether this map has album groups at all (and so an art column, D-021).
    pub fn has_groups(&self) -> bool {
        !self.starts.is_empty()
    }

    /// The group whose rows include row `r`, None on a flat map or past the last row.
    pub fn group_of_row(&self, r: usize) -> Option<usize> {
        if !self.has_groups() || r >= self.rows() {
            return None;
        }
        Some(self.first.partition_point(|&f| f <= r).saturating_sub(1))
    }

    /// Group `g`'s rows: its header row through its last pad row (empty for no such group).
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

    /// Rows group `g` takes, header and pads included.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn group_len(&self, g: usize) -> usize {
        let r = self.group_rows(g);
        r.end - r.start
    }

    /// What row `r` shows, None past the last row.
    pub fn row(&self, r: usize) -> Option<Row> {
        if r >= self.rows() {
            return None;
        }
        let Some(g) = self.group_of_row(r) else {
            return Some(Row::Item(r));
        };
        let at = r - self.first[g];
        if !self.is_headed(g) {
            return Some(Row::Item(self.starts[g] + at));
        }
        if at == 0 {
            return Some(Row::Header(g));
        }
        let n = Self::items_in(&self.starts, self.count, g);
        if at <= n {
            Some(Row::Item(self.starts[g] + at - 1))
        } else {
            Some(Row::Pad(g))
        }
    }

    /// Whether row `r` is a header row.
    pub fn is_header(&self, r: usize) -> bool {
        matches!(self.row(r), Some(Row::Header(_)))
    }

    /// The row item `item` is drawn in: its group's header, then the rows above its own group.
    pub fn row_of(&self, item: usize) -> usize {
        if !self.has_groups() {
            return item;
        }
        let g = self
            .starts
            .partition_point(|&s| s <= item)
            .saturating_sub(1);
        self.first[g] + usize::from(self.is_headed(g)) + (item - self.starts[g])
    }

    /// Whether `item` is the first of a group with a header, so a header row is right above it (a
    /// blank group's first item has none, D-060).
    pub fn is_start(&self, item: usize) -> bool {
        self.starts
            .binary_search(&item)
            .is_ok_and(|g| self.is_headed(g))
    }

    /// The first item of group `g`, None when there is no such group.
    pub fn group_start(&self, g: usize) -> Option<usize> {
        self.starts.get(g).copied()
    }

    /// The item row nearest `row` looking down (or up, `down` false) first, and the other way when
    /// nothing is that way: a header or a pad row is stepped over, as a key steps over a header, so
    /// a page key always lands on an item (D-050). None for a row past the end or no items.
    pub fn nearest_item(&self, row: usize, down: bool) -> Option<usize> {
        let last = self.rows().checked_sub(1)?;
        if row > last {
            return None;
        }
        let scan = |down: bool| {
            let mut r = row;
            loop {
                if let Row::Item(i) = self.row(r)? {
                    return Some(i);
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
