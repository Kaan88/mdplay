//! The playlist view's columns (D-017): the shipped model, Default UI's stock five, and the pure
//! geometry that lays them out across a row. Nothing here calls the host or draws.
//!
//! The model is fixed in this slice: there is no editor, so nothing is stored.

use std::ffi::CStr;

/// What a column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// foobar2000's playing indicator, drawn by mdplay: no script.
    Playing,
    /// A title-format script, formatted by foobar2000 for each item.
    Text(&'static CStr),
}

/// Where a cell's text sits in its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

/// How wide a column is: a fixed width in logical px, or a weight of what the fixed ones leave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    Fixed(f32),
    Flex(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    #[allow(dead_code)] // the column title bar is a later slice (§10); the name is the model's
    pub name: &'static str,
    pub cell: Cell,
    pub width: Width,
    pub align: Align,
}

/// The shipped model: Default UI's five columns.
pub const COLUMNS: [Column; 5] = [
    Column {
        name: "Playing",
        cell: Cell::Playing,
        width: Width::Fixed(24.0),
        align: Align::Left,
    },
    Column {
        name: "Artist/album",
        cell: Cell::Text(c"[%album artist%][ - %album%]"),
        width: Width::Flex(1.0),
        align: Align::Left,
    },
    Column {
        name: "Track no",
        cell: Cell::Text(c"[%discnumber%.]%tracknumber%"),
        width: Width::Fixed(44.0),
        align: Align::Right,
    },
    Column {
        name: "Title / track artist",
        cell: Cell::Text(c"%title%[ // %track artist%]"),
        width: Width::Flex(1.4),
        align: Align::Left,
    },
    Column {
        name: "Duration",
        cell: Cell::Text(c"[%length%]"),
        width: Width::Fixed(56.0),
        align: Align::Right,
    },
];

/// The `Text` scripts of [`COLUMNS`] in order: what one `pl_format_row` call takes per row.
pub const SCRIPTS: [&CStr; 4] = [
    c"[%album artist%][ - %album%]",
    c"[%discnumber%.]%tracknumber%",
    c"%title%[ // %track artist%]",
    c"[%length%]",
];

/// The album group key and the header's text, one script (D-018).
pub const GROUP: &CStr = c"[%album artist% - ]['['%date%']' ]%album%";

/// The space between a cell's text and its column's edges, in logical px.
pub const PAD: f32 = 6.0;
/// The narrowest a flexible column is ever made.
pub const FLEX_MIN: f32 = 48.0;

/// The columns' spans `(x, width)` across a row from `x`, `w` wide (the scrollbar gutter already
/// taken off): fixed columns take their width, the rest of `w` is shared by flex weight with each
/// at least [`FLEX_MIN`], laid out left to right. A span running past `x + w` is cut there, and
/// one wholly past it is `(x + w, 0.0)`. No width is ever negative.
pub fn spans(cols: &[Column], x: f32, w: f32) -> Vec<(f32, f32)> {
    let w = if w.is_finite() { w.max(0.0) } else { 0.0 };
    let fixed: f32 = cols
        .iter()
        .map(|c| match c.width {
            Width::Fixed(f) => f.max(0.0),
            Width::Flex(_) => 0.0,
        })
        .sum();
    let weights: f32 = cols
        .iter()
        .map(|c| match c.width {
            Width::Flex(k) => k.max(0.0),
            Width::Fixed(_) => 0.0,
        })
        .sum();
    let rest = (w - fixed).max(0.0);
    let end = x + w;
    let mut at = x;
    cols.iter()
        .map(|c| {
            let want = match c.width {
                Width::Fixed(f) => f.max(0.0),
                Width::Flex(k) if weights > 0.0 => (rest * k.max(0.0) / weights).max(FLEX_MIN),
                Width::Flex(_) => FLEX_MIN,
            };
            let start = at;
            at += want;
            if start >= end {
                (end, 0.0)
            } else {
                (start, (at.min(end) - start).max(0.0))
            }
        })
        .collect()
}

/// Where a cell's text of width `text_w` starts in its span, and the most it may take before it
/// is elided (infinite when it fits). Right-aligned text ends at the padding; right-aligned text
/// too wide for its span is laid out as left-aligned text, so it is elided from the left edge and
/// never drawn over the column to its left.
pub fn text_x(align: Align, span_x: f32, span_w: f32, text_w: f32) -> (f32, f32) {
    let max = (span_w - 2.0 * PAD).max(0.0);
    match align {
        Align::Right if text_w <= max => (span_x + span_w - PAD - text_w, f32::INFINITY),
        _ => (span_x + PAD, max),
    }
}
