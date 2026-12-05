//! The playlist view's columns (D-017): the shipped model, Default UI's stock five, the column
//! model the owner edits (D-170: [`Columns`], kept as one text in its own configuration key), and
//! the pure geometry that lays them out across a row. Nothing here calls the host or draws.
//!
//! Each column has a name the column header shows and a sort script a click on that header sorts
//! the playlist by (D-058). A stored text that is absent or unreadable is the stock five, drawn
//! exactly as before the model existed.

use mdshared_ui::appearance;
use std::ffi::{CStr, CString};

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
    /// Centred in its column (D-170); too wide, laid out as left-aligned text.
    Center,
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
    /// What the column header shows (D-058).
    pub name: &'static str,
    pub cell: Cell,
    pub width: Width,
    pub align: Align,
    /// What a click on its header sorts the playlist by, formatted from each item's own info; None
    /// for a column that does not sort (the playing mark).
    pub sort: Option<&'static CStr>,
}

/// The shipped model: Default UI's five columns.
pub const COLUMNS: [Column; 5] = [
    Column {
        name: "Playing",
        cell: Cell::Playing,
        width: Width::Fixed(24.0),
        align: Align::Left,
        sort: None,
    },
    Column {
        name: "Artist/album",
        cell: Cell::Text(c"[%album artist%][ - %album%]"),
        width: Width::Flex(1.0),
        align: Align::Left,
        // As shown, then an album's own order: its disc and track numbers.
        sort: Some(
            c"[%album artist%] | [%album%] | [%discnumber%] | $num(%tracknumber%,4) | [%title%]",
        ),
    },
    Column {
        name: "Track no",
        cell: Cell::Text(TRACK),
        width: Width::Fixed(60.0),
        align: Align::Right,
        // As numbers, so 10 comes after 9.
        sort: Some(c"[%discnumber%] | $num(%tracknumber%,4)"),
    },
    Column {
        name: "Title / track artist",
        cell: Cell::Text(c"%title%[ '//' %track artist%]"),
        width: Width::Flex(1.4),
        align: Align::Left,
        sort: Some(c"%title%[ '//' %track artist%]"),
    },
    Column {
        name: "Duration",
        cell: Cell::Text(c"[%length%]"),
        width: Width::Fixed(64.0),
        align: Align::Right,
        // In seconds, as numbers; a stream's unknown length sorts first.
        sort: Some(c"$num(%length_seconds%,8)"),
    },
];

/// The track number column: nothing for an item with no track number (a stream, an untagged
/// file), where Default UI's `[%discnumber%.]%tracknumber%` shows `?` (D-060).
pub const TRACK: &CStr = c"$if(%tracknumber%,[%discnumber%.]%tracknumber%)";

/// The `Text` scripts of [`COLUMNS`] in order: what one `pl_format_row` call takes per row.
pub const SCRIPTS: [&CStr; 4] = [
    c"[%album artist%][ - %album%]",
    TRACK,
    c"%title%[ '//' %track artist%]",
    c"[%length%]",
];

/// The space between a cell's text and its column's edges, in logical px.
pub const PAD: f32 = 6.0;
/// The narrowest a flexible column is ever made.
pub const FLEX_MIN: f32 = 48.0;

/// The columns' spans `(x, width)` across a row from `x`, `w` wide (the scrollbar gutter already
/// taken off): fixed columns take their width, the rest of `w` is shared by flex weight with each
/// at least [`FLEX_MIN`], laid out left to right. A span running past `x + w` is cut there, and
/// one wholly past it is `(x + w, 0.0)`. No width is ever negative.
pub fn spans<C: HasWidth>(cols: &[C], x: f32, w: f32) -> Vec<(f32, f32)> {
    let w = if w.is_finite() { w.max(0.0) } else { 0.0 };
    let fixed: f32 = cols
        .iter()
        .map(|c| match c.width() {
            Width::Fixed(f) => f.max(0.0),
            Width::Flex(_) => 0.0,
        })
        .sum();
    let weights: f32 = cols
        .iter()
        .map(|c| match c.width() {
            Width::Flex(k) => k.max(0.0),
            Width::Fixed(_) => 0.0,
        })
        .sum();
    let rest = (w - fixed).max(0.0);
    let end = x + w;
    let mut at = x;
    cols.iter()
        .map(|c| {
            let want = match c.width() {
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
        Align::Center if text_w <= max => (span_x + (span_w - text_w) / 2.0, f32::INFINITY),
        _ => (span_x + PAD, max),
    }
}

/// What [`spans`] lays out: anything with a [`Width`].
pub trait HasWidth {
    fn width(&self) -> Width;
}

impl HasWidth for Column {
    fn width(&self) -> Width {
        self.width
    }
}

impl HasWidth for Col {
    fn width(&self) -> Width {
        self.width
    }
}

// ---- the column model (D-170) ----

/// The stored text's name, version and size at most; a longer text is read as the default.
const NAME: &str = "mdplay-columns";
const VERSION: u32 = 1;
pub const MAX_TEXT: usize = 64 * 1024;
/// Columns kept at most; more in a stored text are left out.
pub const MAX_COLUMNS: usize = 32;
/// Text and rating columns shown at most: what one `pl_format_row` call takes
/// (`MDP_ROW_SCRIPTS_MAX`). Shown columns past it are drawn as hidden.
pub const MAX_SHOWN_TEXT: usize = 16;
/// The narrowest a fixed column is made by a drag or a typed width, logical px.
pub const MIN_WIDTH: f32 = 16.0;
/// The widest, so a typed or stored number cannot make a column millions of px wide.
pub const MAX_WIDTH: f32 = 4000.0;
/// The ids of the stock five, in [`COLUMNS`]'s order.
pub const STOCK_IDS: [&str; 5] = ["playing", "artist-album", "track", "title", "duration"];
/// The rating column's id (D-174).
pub const RATING_ID: &str = "rating";
/// The rating column's script: foo_playcount's field, nothing when there is none.
pub const RATING: &CStr = c"[%rating%]";

/// What a column of the model shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// foobar2000's playing indicator, drawn by mdplay: no script.
    Playing,
    /// Its script's text.
    Text,
    /// Stars from its script's number (1 to 5), set by a click through the play-count
    /// component's own commands; plain text when that component is not installed (D-174).
    Rating,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Kind::Playing => "playing",
            Kind::Text => "text",
            Kind::Rating => "rating",
        }
    }
}

impl Align {
    fn key(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
        }
    }

    fn from_key(s: &str) -> Option<Align> {
        match s.trim() {
            "left" => Some(Align::Left),
            "center" | "centre" => Some(Align::Center),
            "right" => Some(Align::Right),
            _ => None,
        }
    }
}

/// One column of the model: its id (what the stored text and the sort arrow know it by), the
/// name its header shows, what it shows, its script and sort script, width, alignment, and
/// whether it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Col {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The display script; empty for the playing mark.
    pub script: CString,
    /// The sort script when it is not the display script.
    pub sort: Option<CString>,
    pub width: Width,
    pub align: Align,
    pub shown: bool,
}

/// `s` as a C string, with any NUL (which no script can hold) dropped.
pub fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

impl Col {
    /// The stock column of id `id` (one of [`STOCK_IDS`] or [`RATING_ID`]), as shipped.
    pub fn stock(id: &str) -> Option<Col> {
        if id == RATING_ID {
            return Some(Col {
                id: RATING_ID.into(),
                name: "Rating".into(),
                kind: Kind::Rating,
                script: RATING.into(),
                sort: None,
                width: Width::Fixed(84.0),
                align: Align::Left,
                shown: false,
            });
        }
        let k = STOCK_IDS.iter().position(|s| *s == id)?;
        let c = &COLUMNS[k];
        let (kind, script) = match c.cell {
            Cell::Playing => (Kind::Playing, CString::default()),
            Cell::Text(t) => (Kind::Text, t.into()),
        };
        Some(Col {
            id: id.into(),
            name: c.name.into(),
            kind,
            script,
            sort: match (c.cell, c.sort) {
                (Cell::Text(t), Some(s)) if s != t => Some(s.into()),
                _ => None,
            },
            width: c.width,
            align: c.align,
            shown: true,
        })
    }

    /// A new column of the owner's: a text column sharing the room left, showing nothing yet.
    pub fn custom(id: &str) -> Col {
        Col {
            id: id.into(),
            name: "New column".into(),
            kind: Kind::Text,
            script: CString::default(),
            sort: None,
            width: Width::Flex(1.0),
            align: Align::Left,
            shown: true,
        }
    }

    /// What a click on its header sorts by: its sort script, else its display script; nothing
    /// for the playing mark or a column with no script.
    pub fn sort_script(&self) -> Option<&CStr> {
        if self.kind == Kind::Playing {
            return None;
        }
        match &self.sort {
            Some(s) if !s.is_empty() => Some(s),
            _ => (!self.script.is_empty()).then_some(self.script.as_c_str()),
        }
    }

    /// Whether it has a script formatted for each row (text and rating columns).
    pub fn has_script(&self) -> bool {
        self.kind != Kind::Playing
    }

    /// The tag F2 edits in this column (D-173): the stock Title and Track no columns' own
    /// fields while their scripts are the stock ones, and for any other text column the field its
    /// script names when the script is one field alone (`%field%` or `[%field%]`) that is a tag
    /// (not a field foobar2000 makes up, such as `%length%` or `%path%`). None otherwise.
    pub fn edit_field(&self) -> Option<String> {
        if self.kind != Kind::Text {
            return None;
        }
        let stock = Col::stock(&self.id).map(|c| c.script);
        match self.id.as_str() {
            "title" if stock.as_deref() == Some(self.script.as_c_str()) => {
                return Some("title".into());
            }
            "track" if stock.as_deref() == Some(self.script.as_c_str()) => {
                return Some("tracknumber".into());
            }
            _ => {}
        }
        single_field(self.script.to_str().ok()?)
    }
}

/// Fields foobar2000 makes up rather than reads from a tag (and `%track artist%`, made from two
/// tags; `%rating%`, a play-count component's database): F2 does not edit them.
const NOT_TAGS: [&str; 44] = [
    "length",
    "length_ex",
    "length_seconds",
    "length_seconds_fp",
    "length_samples",
    "filesize",
    "filesize_natural",
    "filesize_raw",
    "last_modified",
    "path",
    "path_raw",
    "filename",
    "filename_ext",
    "directory",
    "directoryname",
    "subsong",
    "codec",
    "codec_profile",
    "bitrate",
    "samplerate",
    "channels",
    "bitspersample",
    "encoding",
    "tool",
    "tagtype",
    "cue_embedded",
    "list_index",
    "list_total",
    "playlist_name",
    "queue_index",
    "queue_indexes",
    "queue_total",
    "isplaying",
    "ispaused",
    "playback_time",
    "playback_time_seconds",
    "playback_time_remaining",
    "playback_time_remaining_seconds",
    "track artist",
    "rating",
    "play_count",
    "first_played",
    "last_played",
    "added",
];

/// The field a script that is one field alone names (`%album%` or `[%album%]`, spaces around
/// it allowed), lower case, when it is a tag; None for anything else.
pub fn single_field(script: &str) -> Option<String> {
    let s = script.trim();
    let s = s
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .map_or(s, str::trim);
    let name = s.strip_prefix('%')?.strip_suffix('%')?;
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with(['_', ' '])
        && !name.ends_with(' ')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-'));
    let name = name.to_ascii_lowercase();
    (ok && !NOT_TAGS.contains(&name.as_str())).then_some(name)
}

/// The whole column model: every column, in order, shown or not, and the stored text's keys this
/// version does not know.
#[derive(Clone, Debug, PartialEq)]
pub struct Columns {
    cols: Vec<Col>,
    extra: Vec<(String, String)>,
}

impl Default for Columns {
    /// The stock five, then the rating column hidden.
    fn default() -> Columns {
        let mut cols: Vec<Col> = STOCK_IDS.iter().filter_map(|id| Col::stock(id)).collect();
        cols.extend(Col::stock(RATING_ID));
        Columns {
            cols,
            extra: Vec::new(),
        }
    }
}

impl Columns {
    pub fn all(&self) -> &[Col] {
        &self.cols
    }

    pub fn get(&self, id: &str) -> Option<&Col> {
        self.cols.iter().find(|c| c.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Col> {
        self.cols.iter_mut().find(|c| c.id == id)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.cols.iter().position(|c| c.id == id)
    }

    /// The columns drawn, in order: the shown ones, at most [`MAX_SHOWN_TEXT`] of them with a
    /// script (the rest drawn as hidden).
    pub fn shown(&self) -> Vec<Col> {
        let mut texts = 0;
        self.cols
            .iter()
            .filter(|c| c.shown)
            .filter(|c| {
                if !c.has_script() {
                    return true;
                }
                texts += 1;
                texts <= MAX_SHOWN_TEXT
            })
            .cloned()
            .collect()
    }

    /// Shows or hides column `id`; the last shown column is never hidden. True when it changed.
    pub fn set_shown(&mut self, id: &str, on: bool) -> bool {
        let shown = self.cols.iter().filter(|c| c.shown).count();
        match self.get_mut(id) {
            Some(c) if c.shown != on && (on || shown > 1) => {
                c.shown = on;
                true
            }
            _ => false,
        }
    }

    /// Moves column `id` to stand before shown column `gap` of the shown ones (`gap` past the
    /// last: after the last shown one), the hidden ones keeping their places among the rest.
    /// True when the order changed.
    pub fn move_shown(&mut self, id: &str, gap: usize) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let shown: Vec<usize> = (0..self.cols.len()).filter(|&i| self.cols[i].shown).collect();
        // Where in the whole list the gap is: before that shown column, or after the last one.
        let to = match shown.get(gap) {
            Some(&i) => i,
            None => shown.last().map_or(self.cols.len(), |&i| i + 1),
        };
        if to == from || to == from + 1 {
            return false;
        }
        let col = self.cols.remove(from);
        let to = if to > from { to - 1 } else { to };
        self.cols.insert(to.min(self.cols.len()), col);
        true
    }

    /// Column `id` is `px` logical px wide, fixed, within [`MIN_WIDTH`] and [`MAX_WIDTH`]: what a
    /// drag of its edge or a double click on it makes it. As the toolkit's table does, the column
    /// whose edge is taken stops sharing the room left; the others share it. True when it
    /// changed.
    pub fn set_width(&mut self, id: &str, px: f32) -> bool {
        if !px.is_finite() {
            return false;
        }
        let w = Width::Fixed(px.round().clamp(MIN_WIDTH, MAX_WIDTH));
        match self.get_mut(id) {
            Some(c) if c.width != w => {
                c.width = w;
                true
            }
            _ => false,
        }
    }

    /// Adds a new column of the owner's after the last, shown; its id. None at [`MAX_COLUMNS`].
    pub fn add(&mut self) -> Option<String> {
        if self.cols.len() >= MAX_COLUMNS {
            return None;
        }
        let id = (1..=MAX_COLUMNS)
            .map(|n| format!("c{n}"))
            .find(|id| self.get(id).is_none())?;
        self.cols.push(Col::custom(&id));
        Some(id)
    }

    /// Removes column `id`; the last column is never removed, and something always stays shown.
    /// True when it went.
    pub fn remove(&mut self, id: &str) -> bool {
        match self.index_of(id) {
            Some(i) if self.cols.len() > 1 => {
                self.cols.remove(i);
                if !self.cols.iter().any(|c| c.shown) {
                    self.cols[0].shown = true;
                }
                true
            }
            _ => false,
        }
    }

    /// The text foobar2000 keeps: each column by id, then only what differs from its base (the
    /// stock column of that id, or a new column of the owner's).
    pub fn to_text(&self) -> String {
        let mut pairs: Vec<(String, String)> = self.extra.clone();
        let pair = |k: &str, v: String| (k.to_string(), v);
        for c in &self.cols {
            pairs.push(pair("column", c.id.clone()));
            let base = Col::stock(&c.id).unwrap_or_else(|| Col::custom(&c.id));
            if c.name != base.name {
                pairs.push(pair("name", c.name.clone()));
            }
            if c.kind != base.kind {
                pairs.push(pair("kind", c.kind.key().into()));
            }
            if c.script != base.script {
                pairs.push(pair("script", c.script.to_string_lossy().into_owned()));
            }
            if c.sort != base.sort {
                let s = c
                    .sort
                    .as_deref()
                    .map_or(String::new(), |s| s.to_string_lossy().into_owned());
                pairs.push(pair("sort", s));
            }
            if c.width != base.width {
                match c.width {
                    Width::Fixed(px) => pairs.push(pair("width", fmt_num(px))),
                    Width::Flex(k) => pairs.push(pair("flex", fmt_num(k))),
                }
            }
            if c.align != base.align {
                pairs.push(pair("align", c.align.key().into()));
            }
            if c.shown != base.shown {
                pairs.push(pair("shown", if c.shown { "yes" } else { "no" }.into()));
            }
        }
        appearance::to_text(NAME, VERSION, &pairs)
    }

    /// The model in `text`; an absent, unreadable or columnless text is the default. Pure, with
    /// no path that can panic: keys this version does not know before the first column are kept,
    /// a value it cannot read leaves the column's own, a repeated id is left out.
    pub fn parse(text: &str) -> Columns {
        if text.len() > MAX_TEXT {
            return Columns::default();
        }
        let Some((_version, pairs)) = appearance::parse(text, NAME) else {
            return Columns::default();
        };
        let mut out = Columns {
            cols: Vec::new(),
            extra: Vec::new(),
        };
        // Whether the keys now apply to a column (false after a repeated or surplus one).
        let mut current = false;
        for (k, v) in pairs {
            if k == "column" {
                let id = v.trim();
                current = !id.is_empty()
                    && id.len() <= 64
                    && !id.contains(char::is_whitespace)
                    && out.get(id).is_none()
                    && out.cols.len() < MAX_COLUMNS;
                if current {
                    out.cols
                        .push(Col::stock(id).unwrap_or_else(|| Col::custom(id)));
                }
                continue;
            }
            if out.cols.is_empty() {
                if out.extra.len() < 32 {
                    out.extra.push((k, v));
                }
                continue;
            }
            let Some(c) = out.cols.last_mut().filter(|_| current) else {
                continue;
            };
            match k.as_str() {
                "name" => c.name = v.chars().take(256).collect(),
                "kind" => match v.trim() {
                    "text" => c.kind = Kind::Text,
                    "rating" => c.kind = Kind::Rating,
                    "playing" => c.kind = Kind::Playing,
                    _ => {}
                },
                "script" => c.script = cstring(&v),
                "sort" => c.sort = (!v.is_empty()).then(|| cstring(&v)),
                "width" => {
                    if let Some(px) = number(&v) {
                        c.width = Width::Fixed(px.clamp(MIN_WIDTH, MAX_WIDTH));
                    }
                }
                "flex" => {
                    if let Some(k) = number(&v).filter(|k| *k > 0.0) {
                        c.width = Width::Flex(k.min(100.0));
                    }
                }
                "align" => {
                    if let Some(a) = Align::from_key(&v) {
                        c.align = a;
                    }
                }
                "shown" => match v.trim() {
                    "yes" => c.shown = true,
                    "no" => c.shown = false,
                    _ => {}
                },
                _ => {}
            }
        }
        if out.cols.is_empty() {
            return Columns {
                extra: out.extra,
                ..Columns::default()
            };
        }
        if !out.cols.iter().any(|c| c.shown) {
            out.cols[0].shown = true;
        }
        out
    }
}

/// A finite number from a stored value.
fn number(v: &str) -> Option<f32> {
    v.trim().parse::<f32>().ok().filter(|n| n.is_finite())
}

/// A width or weight as written: whole numbers without a fraction.
fn fmt_num(n: f32) -> String {
    if n.fract() == 0.0 && n.abs() < 1e7 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}
