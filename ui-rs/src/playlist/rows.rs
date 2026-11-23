//! The row map (D-018): which row of the view is which item, and where the group headers are.
//! Pure: built from the group start items the shim answered, and nothing is kept per item, so a
//! 100 000-item playlist in 8 000 albums is the 8 000 starts. Every lookup is a binary search.

/// What a row of the view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// The header above group `g` (its index among the groups, not an item).
    Header(usize),
    /// Item `i` of the playlist.
    Item(usize),
}

/// The rows of a playlist of `count` items with a header row above each group. `starts` empty is
/// the flat view: row r is item r.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowMap {
    count: usize,
    starts: Vec<usize>,
}

impl RowMap {
    /// No headers: row r is item r.
    pub fn flat(count: usize) -> RowMap {
        RowMap {
            count,
            starts: Vec::new(),
        }
    }

    /// Headers above the groups starting at `starts`. None unless the first starts at item 0,
    /// they strictly ascend and all are items of the playlist; an empty playlist has no groups.
    pub fn grouped(count: usize, starts: Vec<usize>) -> Option<RowMap> {
        if count == 0 {
            return starts.is_empty().then(|| RowMap::flat(0));
        }
        if starts.first() != Some(&0)
            || !starts.windows(2).all(|w| w[0] < w[1])
            || starts.last().is_some_and(|s| *s >= count)
        {
            return None;
        }
        Some(RowMap { count, starts })
    }

    /// Rows in the view: every item and every header.
    pub fn rows(&self) -> usize {
        self.count.saturating_add(self.starts.len())
    }

    /// What row `r` shows, None past the last row.
    pub fn row(&self, r: usize) -> Option<Row> {
        if r >= self.rows() {
            return None;
        }
        // g: the groups whose header row is at or above r. The header of group k is row
        // starts[k] + k, which strictly ascends with k, so the predicate is monotone.
        let (mut lo, mut hi) = (0usize, self.starts.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.starts[mid] + mid <= r {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let g = lo;
        if g == 0 {
            return Some(Row::Item(r));
        }
        if r == self.starts[g - 1] + (g - 1) {
            Some(Row::Header(g - 1))
        } else {
            Some(Row::Item(r - g))
        }
    }

    /// The row item `item` is drawn in: itself plus the headers above it.
    pub fn row_of(&self, item: usize) -> usize {
        item + self.starts.partition_point(|&s| s <= item)
    }

    /// Whether `item` is the first of its group (so a header row is right above it).
    pub fn is_start(&self, item: usize) -> bool {
        self.starts.binary_search(&item).is_ok()
    }

    /// The first item of group `g`, None when there is no such group.
    pub fn group_start(&self, g: usize) -> Option<usize> {
        self.starts.get(g).copied()
    }

    /// The items the map was built for.
    pub fn count(&self) -> usize {
        self.count
    }
}
