//! The playlist rebuilt on the shared crates' list models, shown in the mockup as an alternative
//! to mdplay's real playlist in the `playlist` slot. It keeps the real one's look (22 px rows, a
//! semibold album header with a hairline after it, the 100 px art column with an 88 px cover
//! beside each album and blank pad rows under a short one, the playing row's fill and mark, the
//! selection tint and the focus frame) and adds what the new pieces allow:
//!
//! - `sections::Sections` holds the rows: one group per album with its header as the group's
//!   heading. The heading of the album at the top sticks there while its tracks scroll under
//!   it, and an album collapses to its header (the chevron at the header's left, or a double
//!   click on the header).
//! - `table::Table` holds the columns and draws the column title bar above the rows; a column's
//!   right edge drags to resize it, and `cursor` names the resize cursor there.
//! - `viewport::Viewport` and `scroll::scrollbars` scroll both ways: the columns (and their
//!   title bar) move sideways, the art column and the album headers stay where they are.
//! - `scroll::SmoothScroll` glides both offsets on the shared animator; `next_frame` says when
//!   the next frame of a glide is due and is None at rest, so the window sleeps.
//!
//! Everything shown comes from `crate::data` (the mockup's made-up library); nothing here calls
//! the host. Text read from the data is only formatted and drawn, so no path can panic on it.

use crate::data::{self, Item};
use crate::playlist::columns::{self as pcols, PAD};
use crate::playlist::{ART_COL, ART_PAD, ART_ROWS, ART_SIZE, ROW_H, WHEEL_ROWS};
use crate::theme::{ACCENT, BG, HOVER, LINE, MUTED, PLAYING, TEXT};
use mdshared_text::image::Image;
use mdshared_ui::anim::Animator;
use mdshared_ui::cursor::Cursor;
use mdshared_ui::gfx::{Face, Painter, Rect};
use mdshared_ui::glyph;
use mdshared_ui::scroll::{self, SmoothScroll};
use mdshared_ui::sections::{Anchor, Entry, Sections};
use mdshared_ui::table::{self, Column, HeaderHit, Table};
use mdshared_ui::theme::Palette;
use mdshared_ui::viewport::{self, Viewport};
use std::collections::HashMap;
use std::time::Instant;

/// The column title bar's height, in logical px.
const HEAD_H: f32 = 26.0;
/// The band at the right that the vertical scrollbar is drawn in, which the text keeps clear of.
const GUTTER: f32 = 16.0;
/// The band at the bottom the horizontal scrollbar is drawn in, which no row is left under.
const HGUTTER: f32 = 14.0;
/// The width at the left of an album header that a click takes as a click on its chevron.
const CHEVRON_W: f32 = 22.0;
/// The chevron's size.
const CHEVRON: f32 = 12.0;
/// The narrowest view that still shows the art column. The columns scroll sideways, so they
/// never need the room the covers take; a very narrow pane drops the covers all the same.
const ART_MIN_W: f32 = 360.0;
/// The size of the rows' text, as the real playlist's.
const TEXT_SIZE: f32 = 13.0;
/// The animator's names for the two glides.
const ID_X: &str = "sections_list.x";
const ID_Y: &str = "sections_list.y";

/// One column of the model: the real playlist's five, then wider ones that make the table wider
/// than the pane. No column takes a share of spare width: the table is wider than the pane, and
/// a shared column would give up its width (down to its minimum) before the table scrolls.
struct Spec {
    title: &'static str,
    width: f32,
    min: f32,
    right: bool,
}

const fn spec(title: &'static str, width: f32, min: f32, right: bool) -> Spec {
    Spec {
        title,
        width,
        min,
        right,
    }
}

/// The index of the playing indicator's column: it has a mark, not text.
const PLAYING_COL: usize = 0;
const NCOLS: usize = 11;
const SPECS: [Spec; NCOLS] = [
    // Playing: the mark alone, too narrow for a title.
    spec("", 24.0, 24.0, false),
    spec("Artist/album", 220.0, 80.0, false),
    spec("Track no", 72.0, 36.0, true),
    spec("Title / track artist", 300.0, 80.0, false),
    spec("Duration", 72.0, 48.0, true),
    spec("Genre", 110.0, 48.0, false),
    spec("Year", 60.0, 40.0, true),
    spec("Codec", 70.0, 40.0, false),
    spec("Bitrate", 90.0, 48.0, true),
    spec("Sample rate", 100.0, 48.0, true),
    spec("Path", 440.0, 80.0, false),
];

/// The table model of [`SPECS`]: nothing sorts (the playlist's order is foobar2000's), every
/// edge but the playing mark's resizes.
fn columns() -> Vec<Column> {
    SPECS
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let align = if s.right {
                table::Align::Right
            } else {
                table::Align::Left
            };
            let c = Column::new(k as u32, s.title, s.width)
                .min(s.min)
                .align(align)
                .unsortable();
            if k == PLAYING_COL { c.fixed() } else { c }
        })
        .collect()
}

/// One cell's text, its width once measured (NaN until then, and again after a scale change),
/// and the elided text last drawn for a column too narrow for it, with the width it was cut to.
struct CellText {
    s: String,
    w: f32,
    cut: Option<(f32, String)>,
}

impl CellText {
    fn new(s: String) -> CellText {
        CellText {
            s,
            w: f32::NAN,
            cut: None,
        }
    }
}

/// Item `i`'s cells, one per column, made up from the library as foobar2000's title formatting
/// would answer them.
fn cells(i: Item) -> Vec<CellText> {
    let al = data::album(i);
    let tr = data::track(i);
    let n = i.track + 1;
    let title = match tr.artist {
        Some(a) => format!("{} // {a}", tr.title),
        None => tr.title.to_string(),
    };
    let kbps = 600 + (i.album * 131 + i.track * 57) % 400;
    let hz = match i.album % 3 {
        0 => 44_100,
        1 => 48_000,
        _ => 96_000,
    };
    let path = format!(
        "D:\\Music\\{}\\{}\\{n:02} - {}.flac",
        al.artist, al.title, tr.title
    );
    [
        String::new(),
        format!("{} - {}", al.artist, al.title),
        format!("{n:02}"),
        title,
        data::length(tr.secs),
        al.genre.to_string(),
        al.year.to_string(),
        "FLAC".to_string(),
        format!("{kbps} kbps"),
        format!("{hz} Hz"),
        path,
    ]
    .into_iter()
    .map(CellText::new)
    .collect()
}

/// One album group: the album, its first item and how many it holds, and its header's text.
struct Group {
    album: usize,
    first: usize,
    len: usize,
    head: String,
}

/// The groups of a playlist: a new one wherever the album changes from one item to the next.
fn groups_of(items: &[Item]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        match out.last_mut() {
            Some(g) if g.album == it.album => g.len += 1,
            _ => {
                let al = data::album(*it);
                out.push(Group {
                    album: it.album,
                    first: i,
                    len: 1,
                    head: format!("{} - [{}] {}", al.artist, al.year, al.title),
                });
            }
        }
    }
    out
}

/// The rows of `groups`: a heading row and the album's items each, and, with the art column,
/// blank pad rows enough that every album is [`ART_ROWS`] rows tall under its header.
fn sections_of(groups: &[Group], view: f32, art: bool) -> Sections {
    let mut s = Sections::new(view, ROW_H);
    for g in groups {
        let rows = if art { g.len.max(ART_ROWS) } else { g.len };
        s.add_group(rows, Some(ROW_H));
    }
    s
}

/// What a point is on.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Title(HeaderHit),
    Chevron(usize),
    Heading(usize),
    Item(usize),
    Pad,
    VBar,
    HBar,
}

/// What the pointer is over that draws differently for it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hot {
    None,
    Edge(usize),
    Chevron(usize),
    VBar,
    HBar,
}

/// A drag in progress: a scrollbar's thumb (the pointer's distance from the thumb's start), or a
/// column's edge (held by the table itself).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    None,
    VBar(f32),
    HBar(f32),
    Column,
}

/// Where everything was laid out by the last paint, in logical px: what input is tested against.
#[derive(Clone, Copy, Default, Debug)]
struct Geom {
    r: Rect,
    /// The column title bar.
    title: Rect,
    /// The columns' part of the rows area, right of the art column, its full height.
    cols: Rect,
    /// Where the rows are laid out: the full width, as tall as the vertical view.
    list: Rect,
    /// The columns' visible width: less the vertical scrollbar's band when it shows.
    cols_view_w: f32,
    /// The vertical scrollbar's band (0 or [`GUTTER`]).
    gutter: f32,
    table_w: f64,
}

/// The playlist on `sections`, `table`, `viewport` and `SmoothScroll`.
pub struct SectionsList {
    items: Vec<Item>,
    groups: Vec<Group>,
    /// One `Vec` of [`NCOLS`] cells per item, formatted once.
    text: Vec<Vec<CellText>>,
    /// The Painter scale the cached widths were measured at.
    wscale: f32,
    sections: Sections,
    /// Whether the sections were built with the art column's pad rows.
    art: bool,
    table: Table,
    /// The sizes and the drawn offsets of the last paint, both ways.
    vp: Viewport,
    g: Geom,
    hx: SmoothScroll,
    vy: SmoothScroll,
    anim: Animator,
    next: Option<Instant>,
    /// The covers, fitted to the device size they are drawn at, by album; `cover_side` is that
    /// size. Made once per size, never per frame.
    covers: HashMap<usize, Option<Image>>,
    cover_side: u32,
    playing: Option<usize>,
    selected: Option<usize>,
    hot: Hot,
    drag: Drag,
}

impl Default for SectionsList {
    fn default() -> SectionsList {
        SectionsList::new()
    }
}

impl SectionsList {
    pub fn new() -> SectionsList {
        let items = data::playlist();
        let groups = groups_of(&items);
        let text = items.iter().map(|i| cells(*i)).collect();
        let sections = sections_of(&groups, 0.0, true);
        SectionsList {
            items,
            groups,
            text,
            wscale: f32::NAN,
            sections,
            art: true,
            table: Table::new(columns()),
            vp: Viewport::default(),
            g: Geom::default(),
            hx: SmoothScroll::new(),
            vy: SmoothScroll::new(),
            anim: Animator::new(),
            next: None,
            covers: HashMap::new(),
            cover_side: 0,
            playing: None,
            selected: None,
            hot: Hot::None,
            drag: Drag::None,
        }
    }

    /// Builds the rows again for the art column shown or not (its pad rows come and go), keeping
    /// the collapsed albums and the row at the top of the view.
    fn rebuild(&mut self, art: bool) {
        let old = &self.sections;
        let anchor = old
            .anchor()
            .and_then(|a| Some((old.entry(a.entry)?, a.offset)));
        let mut s = sections_of(&self.groups, old.view, art);
        for g in 0..self.groups.len() {
            if old.is_collapsed(g) {
                s.set_collapsed(g, true);
            }
        }
        if let Some((e, offset)) = anchor {
            // A pad row that is gone is the album's last row now.
            let e = match e {
                Entry::Row { group, row } => Entry::Row {
                    group,
                    row: row.min(s.rows_of(group).len().saturating_sub(1)),
                },
                h => h,
            };
            if let Some(entry) = s.index(e) {
                s.restore(Anchor { entry, offset });
            }
        }
        self.sections = s;
        self.art = art;
        self.vy.jump_to(
            self.sections.scroll,
            self.sections.content(),
            self.sections.view,
        );
    }

    /// Lays the view out in `r`: whether the art column shows, the table's columns for the width
    /// they have, which scrollbars show and so how tall and wide the views are. Sets the
    /// sections' view height and the viewport's sizes; the offsets are the paint's.
    fn layout(&mut self, r: Rect) {
        let art = r.w >= ART_MIN_W;
        if art != self.art {
            self.rebuild(art);
        }
        let art_col = if art { ART_COL } else { 0.0 };
        let rows_y = r.y + HEAD_H;
        let rows_h = (r.h - HEAD_H).max(0.0);
        let cols_x = r.x + art_col;
        let cols_w = (r.w - art_col).max(0.0);
        let content_h = self.sections.content();
        // Each bar takes a band from the other's view, so the second is decided after the first.
        let mut down = content_h > f64::from(rows_h) + 0.5;
        let gut = |down: bool| if down { GUTTER } else { 0.0 };
        let mut table_w = self.table.layout((cols_w - gut(down)).max(0.0));
        let across = table_w > cols_w - gut(down) + 0.5;
        if across && !down && content_h > f64::from(rows_h - HGUTTER) + 0.5 {
            down = true;
            table_w = self.table.layout((cols_w - GUTTER).max(0.0));
        }
        let gutter = gut(down);
        let view_h = (rows_h - if across { HGUTTER } else { 0.0 }).max(0.0);
        let cols_view_w = (cols_w - gutter).max(0.0);
        self.sections.view = view_h;
        self.vp.content = (f64::from(table_w), content_h);
        self.vp.view = (f64::from(cols_view_w), f64::from(view_h));
        self.g = Geom {
            r,
            title: Rect::new(r.x, r.y, r.w, HEAD_H.min(r.h)),
            cols: Rect::new(cols_x, rows_y, cols_w, rows_h),
            list: Rect::new(r.x, rows_y, r.w, view_h),
            cols_view_w,
            gutter,
            table_w: f64::from(table_w),
        };
    }

    /// Move the hit areas before the next paint, keeping the current scroll offsets.
    pub fn set_rect(&mut self, r: Rect) {
        if self.g.r != r {
            let (x, y) = self.vp.at();
            self.layout(r);
            self.place(x, y);
        }
    }

    /// Puts the drawn offsets in place: the sections' and the viewport's.
    fn place(&mut self, x: f64, y: f64) {
        self.sections.scroll = y;
        self.vp.offset = (x, y);
        self.vp.offset = self.vp.at();
        self.sections.scroll = self.sections.clamp_scroll(self.sections.scroll);
    }

    /// The header the table is drawn and hit in: its left edge where the table's left edge is,
    /// moved by the sideways scroll.
    fn header_rect(&self) -> Rect {
        let g = &self.g;
        Rect::new(
            g.cols.x - self.vp.at().0 as f32,
            g.title.y,
            (g.table_w as f32).max(g.cols.w),
            g.title.h,
        )
    }

    /// Both scrollbars as last laid out: over the columns' area, so the horizontal one runs under
    /// the columns alone, and each clear of the corner.
    #[allow(clippy::type_complexity)]
    fn bars(&self) -> (Option<(Rect, Rect)>, Option<(Rect, Rect)>) {
        self.vp.bars(self.g.cols)
    }

    /// What a point is on, by the last paint's layout and offsets (what is drawn there now,
    /// also during a glide).
    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let g = &self.g;
        if !g.r.contains(x, y) {
            return None;
        }
        let (down, across) = self.bars();
        if down.is_some_and(|(t, _)| t.contains(x, y)) {
            return Some(Hit::VBar);
        }
        if across.is_some_and(|(t, _)| t.contains(x, y)) {
            return Some(Hit::HBar);
        }
        if g.title.contains(x, y) {
            if x < g.cols.x || x >= g.cols.x + g.cols_view_w {
                return None;
            }
            return self.table.hit(self.header_rect(), x, y).map(Hit::Title);
        }
        let i = self.sections.entry_at(g.list, x, y)?;
        match self.sections.entry(i)? {
            Entry::Heading(gr) if x < g.r.x + CHEVRON_W => Some(Hit::Chevron(gr)),
            Entry::Heading(gr) => Some(Hit::Heading(gr)),
            Entry::Row { group, row } => match self.groups.get(group) {
                Some(gp) if row < gp.len => Some(Hit::Item(gp.first + row)),
                _ => Some(Hit::Pad),
            },
        }
    }

    /// Collapses an open album or opens a collapsed one; the glide stops where the list is now.
    fn toggle(&mut self, group: usize) -> bool {
        if !self.sections.toggle(group) {
            return false;
        }
        self.vp.content.1 = self.sections.content();
        self.vy.jump_to(
            self.sections.scroll,
            self.sections.content(),
            self.sections.view,
        );
        true
    }

    /// The covers fitted to `side` device px, made from the full-size pictures once per size.
    fn ensure_covers(&mut self, side: u32) {
        if side == self.cover_side {
            return;
        }
        self.cover_side = side;
        self.covers.clear();
        for g in &self.groups {
            self.covers.entry(g.album).or_insert_with(|| {
                let (rgba, w, h) = crate::shim::cover_rgba(g.album)?;
                Image::new(w, h, rgba)?.scaled_to_fit(side, side)
            });
        }
    }

    /// Draws into `r` (logical px). `playing` is the playlist item index playing, if any.
    pub fn paint(
        &mut self,
        p: &mut Painter,
        r: Rect,
        pal: &Palette,
        now: Instant,
        playing: Option<usize>,
    ) {
        self.anim.begin_frame(now);
        self.playing = playing;
        if r.w < 2.0 || r.h < 2.0 || !r.w.is_finite() || !r.h.is_finite() {
            self.g = Geom::default();
            self.next = self.anim.end_frame();
            return;
        }
        self.layout(r);
        let g = self.g;
        let y = self
            .vy
            .offset_f64(&mut self.anim, ID_Y, self.vp.content.1, self.vp.view.1);
        let x = self
            .hx
            .offset_f64(&mut self.anim, ID_X, self.vp.content.0, self.vp.view.0);
        self.place(x, y);
        let scale = if p.scale.is_finite() && p.scale > 0.0 {
            p.scale
        } else {
            1.0
        };
        // Widths are measured in the Painter's units: a new scale measures them again.
        if self.wscale != scale {
            for c in self.text.iter_mut().flatten() {
                c.w = f32::NAN;
                c.cut = None;
            }
            self.wscale = scale;
        }
        if self.art {
            self.ensure_covers((ART_SIZE * scale).round().max(1.0) as u32);
        }

        p.fill(r, BG);
        let rows_clip = p.clip(Rect::new(r.x, g.list.y, r.w, g.list.h));
        let visible = self.sections.visible();
        let left = g.cols.x - x as f32;
        for &i in &visible {
            let row = self.sections.rect(g.list, i);
            match self.sections.entry(i) {
                Some(Entry::Heading(gr)) => self.paint_heading(p, row, gr),
                Some(Entry::Row { group, row: k }) => {
                    let Some(gp) = self.groups.get(group) else {
                        continue;
                    };
                    if k < gp.len {
                        self.paint_item(p, row, gp.first + k, left);
                    }
                }
                None => {}
            }
        }
        // The covers over the art column, each beside its own album's rows and cut at the list's
        // edges; then the sticky header over whatever scrolled under it.
        if self.art {
            let mut last = None;
            for &i in &visible {
                let gr = match self.sections.entry(i) {
                    Some(Entry::Heading(gr)) | Some(Entry::Row { group: gr, .. }) => gr,
                    None => continue,
                };
                if last != Some(gr) {
                    last = Some(gr);
                    self.paint_cover(p, gr, scale);
                }
            }
        }
        if let Some((hi, hr)) = self.sections.sticky(g.list)
            && let Some(Entry::Heading(gr)) = self.sections.entry(hi)
        {
            p.fill(hr, BG);
            self.paint_heading(p, hr, gr);
        }
        p.restore(rows_clip);

        // The column title bar: the shared header over the columns, moved by the sideways
        // scroll and cut at the art column; the art column's part is a plain bar.
        p.fill(g.title, pal.bar);
        let clip = p.clip(Rect::new(g.cols.x, g.title.y, g.cols_view_w, g.title.h));
        let hot = match (self.table.dragging(), self.hot) {
            (Some(k), _) | (None, Hot::Edge(k)) => Some(HeaderHit::Edge(k)),
            _ => None,
        };
        table::draw_header(p, pal, &self.table, self.header_rect(), hot, false);
        p.restore(clip);
        let px = p.px();
        p.fill(
            Rect::new(g.title.x, g.title.bottom() - px, g.title.w, px),
            pal.line,
        );

        let (down, across) = self.bars();
        if let Some((track, thumb)) = down {
            let active = self.hot == Hot::VBar || matches!(self.drag, Drag::VBar(_));
            scroll::draw_scrollbar(p, pal, track, thumb, active);
        }
        if let Some((track, thumb)) = across {
            let active = self.hot == Hot::HBar || matches!(self.drag, Drag::HBar(_));
            scroll::draw_hscrollbar(p, pal, track, thumb, active);
        }
        self.next = self.anim.end_frame();
    }

    /// An album header: the chevron (down while open, right while collapsed), the text in
    /// semibold, then a hairline to the right edge. It stays put while the columns scroll.
    fn paint_heading(&self, p: &mut Painter, row: Rect, gr: usize) {
        let Some(gp) = self.groups.get(gr) else {
            return;
        };
        let (cx, cy) = (row.x + PAD + 5.0, row.cy());
        let hot = self.hot == Hot::Chevron(gr);
        if hot {
            p.rbox(Rect::new(cx - 8.0, cy - 8.0, 16.0, 16.0), 3.0, HOVER);
        }
        let icon = if self.sections.is_collapsed(gr) {
            glyph::RIGHT
        } else {
            glyph::DOWN
        };
        p.icon(icon, CHEVRON, cx, cy, if hot { TEXT } else { MUTED });
        let x = row.x + CHEVRON_W;
        let max = (row.right() - self.g.gutter - PAD - x).max(0.0);
        let drawn = p.text(Face::Semibold, TEXT_SIZE, x, cy, &gp.head, TEXT, max);
        let x0 = x + drawn + 8.0;
        let x1 = row.right() - self.g.gutter - PAD;
        if x1 - x0 >= 16.0 {
            let hair = p.px();
            p.fill(Rect::new(x0, cy.round(), x1 - x0, hair), LINE);
        }
    }

    /// A track row: the playing fill and mark, the selection tint, each cell inside its own
    /// column moved by the sideways scroll (cut at the art column), and the focus frame. Nothing
    /// is drawn over the art column, whatever the row's state.
    fn paint_item(&mut self, p: &mut Painter, row: Rect, item: usize, left: f32) {
        let g = self.g;
        let cells_r = Rect::new(g.cols.x, row.y, g.cols.w, row.h);
        let playing = self.playing == Some(item);
        if playing {
            p.fill(cells_r, PLAYING);
        }
        let selected = self.selected == Some(item);
        if selected {
            p.fill_a(cells_r, ACCENT, 0.16);
        }
        let view = Rect::new(g.cols.x, row.y, g.cols_view_w, row.h);
        let clip = p.clip(view);
        let line = Rect::new(left, row.y, 0.0, row.h);
        let Self { table, text, .. } = self;
        if let Some(cells) = text.get_mut(item) {
            for (k, cell) in cells.iter_mut().enumerate() {
                let span = table.cell(line, k);
                if span.w <= 0.0 || span.right() <= view.x || span.x >= view.right() {
                    continue;
                }
                if k == PLAYING_COL {
                    if playing {
                        let (cx, cy) = (span.x + 11.0, row.cy());
                        p.polygon(
                            &[(cx - 3.5, cy - 4.5), (cx - 3.5, cy + 4.5), (cx + 4.5, cy)],
                            ACCENT,
                        );
                    }
                    continue;
                }
                let right = SPECS.get(k).is_some_and(|s| s.right);
                let old = p.clip(span);
                draw_cell(p, cell, right, span, row.cy());
                p.restore(old);
            }
        }
        p.restore(clip);
        if selected {
            focus_frame(p, cells_r, g.gutter);
        }
    }

    /// Album `gr`'s cover, centred in the art column's square beside its first track, cut to
    /// the list and to the album's own rows. `Bitmap::image` knows nothing of the Painter's
    /// clip, so the visible band is cut out of the picture's own rows here, as the real
    /// playlist does; the picture is already at the device size, so a row is a row.
    fn paint_cover(&self, p: &mut Painter, gr: usize, scale: f32) {
        if self.sections.is_collapsed(gr) {
            return;
        }
        let Some(gp) = self.groups.get(gr) else {
            return;
        };
        let Some(Some(img)) = self.covers.get(&gp.album) else {
            return;
        };
        let rows = self.sections.rows_of(gr);
        if rows.is_empty() {
            return;
        }
        let list = self.g.list;
        let top = self.sections.rect(list, rows.start).y + ART_PAD;
        let end = self.sections.rect(list, rows.end - 1).bottom();
        let (fw, fh) = (img.width as f32 / scale, img.height as f32 / scale);
        let dst = Rect::new(
            list.x + ART_PAD + (ART_SIZE - fw) / 2.0,
            top + (ART_SIZE - fh) / 2.0,
            fw,
            fh,
        );
        let y0 = dst.y.max(list.y);
        let y1 = dst.bottom().min(end).min(list.bottom());
        if y1 <= y0 {
            return;
        }
        let (dx, dy) = ((dst.x * scale).round(), (dst.y * scale).round());
        let (by, be) = ((y0 * scale).round(), (y1 * scale).round());
        let th = img.height as usize;
        let sy0 = ((by - dy).max(0.0) as usize).min(th);
        let sy1 = ((be - dy).max(0.0) as usize).clamp(sy0, th);
        if sy1 <= sy0 {
            return;
        }
        let stride = img.width as usize * 4;
        let Some(band) = img.rgba.get(sy0 * stride..sy1 * stride) else {
            return;
        };
        let n = (sy1 - sy0) as u32;
        p.bmp.image(
            band,
            img.width,
            n,
            dx,
            dy + sy0 as f32,
            img.width as f32,
            n as f32,
        );
    }

    /// Pointer input in logical px, in the same coordinates as `r`. Returns true when something
    /// drawn changed.
    pub fn mouse_move(&mut self, x: f32, y: f32, left_down: bool) -> bool {
        match self.drag {
            Drag::Column if left_down => return self.table.drag(x),
            Drag::VBar(grab) if left_down => return self.drag_v(y, grab),
            Drag::HBar(grab) if left_down => return self.drag_h(x, grab),
            Drag::None => {}
            // The button came up somewhere this view did not hear of: the drag is over.
            _ => {
                self.end_drag();
            }
        }
        let hot = match self.hit(x, y) {
            Some(Hit::Title(HeaderHit::Edge(k))) => Hot::Edge(k),
            Some(Hit::Chevron(g)) => Hot::Chevron(g),
            Some(Hit::VBar) => Hot::VBar,
            Some(Hit::HBar) => Hot::HBar,
            _ => Hot::None,
        };
        let changed = hot != self.hot;
        self.hot = hot;
        changed
    }

    pub fn mouse_down(&mut self, x: f32, y: f32) -> bool {
        match self.hit(x, y) {
            Some(Hit::Title(HeaderHit::Edge(_))) => {
                let header = self.header_rect();
                let held = matches!(self.table.press(header, x, y), Some(HeaderHit::Edge(_)));
                if held {
                    self.drag = Drag::Column;
                }
                held
            }
            Some(Hit::VBar) => {
                let Some((_, thumb)) = self.bars().0 else {
                    return false;
                };
                let grab = if y >= thumb.y && y <= thumb.bottom() {
                    y - thumb.y
                } else {
                    thumb.h / 2.0
                };
                self.drag = Drag::VBar(grab);
                self.drag_v(y, grab);
                true
            }
            Some(Hit::HBar) => {
                let Some((_, thumb)) = self.bars().1 else {
                    return false;
                };
                let grab = if x >= thumb.x && x <= thumb.right() {
                    x - thumb.x
                } else {
                    thumb.w / 2.0
                };
                self.drag = Drag::HBar(grab);
                self.drag_h(x, grab);
                true
            }
            Some(Hit::Chevron(g)) => self.toggle(g),
            Some(Hit::Item(i)) => {
                let changed = self.selected != Some(i);
                self.selected = Some(i);
                changed
            }
            _ => false,
        }
    }

    pub fn mouse_up(&mut self, _x: f32, _y: f32) -> bool {
        self.end_drag()
    }

    /// Ends whatever drag was running; returns whether one was (its bar or edge narrows again).
    fn end_drag(&mut self) -> bool {
        let was = self.drag != Drag::None;
        self.table.release();
        self.drag = Drag::None;
        was
    }

    /// Moves the vertical thumb so its top is `grab` above the pointer: no glide.
    fn drag_v(&mut self, y: f32, grab: f32) -> bool {
        let Some((track, thumb)) = self.bars().0 else {
            return false;
        };
        let (content, view) = (self.vp.content.1, self.vp.view.1);
        let to = scroll::offset_for_thumb(track, thumb.h, y - grab, content as f32, view as f32);
        let moved = (f64::from(to) - self.vy.target_f64()).abs() > 0.01;
        self.vy.jump_to(to, content, view);
        moved
    }

    /// Moves the horizontal thumb so its left edge is `grab` left of the pointer: no glide.
    fn drag_h(&mut self, x: f32, grab: f32) -> bool {
        let Some((track, thumb)) = self.bars().1 else {
            return false;
        };
        let (content, view) = (self.vp.content.0, self.vp.view.0);
        let to = scroll::offset_for_hthumb(track, thumb.w, x - grab, content as f32, view as f32);
        let moved = (f64::from(to) - self.hx.target_f64()).abs() > 0.01;
        self.hx.jump_to(to, content, view);
        moved
    }

    /// A double click: Some(item) when it was on a track row (the caller plays it, and it is
    /// selected here); on an album header it toggles that album and answers None.
    pub fn double_click(&mut self, x: f32, y: f32) -> Option<usize> {
        match self.hit(x, y)? {
            Hit::Heading(g) | Hit::Chevron(g) => {
                self.toggle(g);
                None
            }
            Hit::Item(i) => {
                self.selected = Some(i);
                Some(i)
            }
            _ => None,
        }
    }

    /// Wheel notches (positive = up/away), `shift` for sideways; `horizontal` true for a tilt
    /// wheel (WM_MOUSEHWHEEL, where positive is to the right). The offsets glide there.
    pub fn wheel(&mut self, _x: f32, _y: f32, notches: f32, shift: bool, horizontal: bool) -> bool {
        if !notches.is_finite() {
            return false;
        }
        let step = f64::from(WHEEL_ROWS * ROW_H);
        let n = f64::from(notches);
        let (across, down) = if horizontal {
            (n * step, 0.0)
        } else {
            viewport::wheel_delta(0.0, -n * step, shift)
        };
        let mut moved = false;
        if down != 0.0 {
            moved |= self.vy.scroll_by(down, self.vp.content.1, self.vp.view.1);
        }
        if across != 0.0 {
            moved |= self.hx.scroll_by(across, self.vp.content.0, self.vp.view.0);
        }
        moved
    }

    pub fn mouse_leave(&mut self) -> bool {
        let changed = self.hot != Hot::None;
        self.hot = Hot::None;
        changed
    }

    /// The cursor the pointer should have here: the east-west resize cursor on a column's edge
    /// and while one is dragged; no opinion elsewhere.
    pub fn cursor(&self) -> Option<Cursor> {
        let edge = self.table.dragging().is_some() || matches!(self.hot, Hot::Edge(_));
        edge.then_some(Cursor::ResizeEw)
    }

    /// When the next frame is needed for a glide in progress; None at rest.
    pub fn next_frame(&self) -> Option<Instant> {
        self.next
    }
}

/// One cell's text in its column, as the real playlist places it (left, or right-aligned when
/// it fits), elided when the column is too narrow. The width and the elided text are kept, so
/// a steady repaint measures and elides nothing.
fn draw_cell(p: &mut Painter, cell: &mut CellText, right: bool, span: Rect, cy: f32) {
    if cell.s.is_empty() {
        return;
    }
    if cell.w.is_nan() {
        cell.w = p.measure(Face::Ui, TEXT_SIZE, &cell.s);
    }
    let align = if right {
        pcols::Align::Right
    } else {
        pcols::Align::Left
    };
    let (x, max) = pcols::text_x(align, span.x, span.w, cell.w);
    if cell.w <= max {
        p.text(Face::Ui, TEXT_SIZE, x, cy, &cell.s, TEXT, f32::INFINITY);
        return;
    }
    if max <= 0.0 {
        return;
    }
    if cell.cut.as_ref().is_none_or(|(m, _)| *m != max) {
        cell.cut = Some((max, p.elide(Face::Ui, TEXT_SIZE, &cell.s, max)));
    }
    if let Some((_, s)) = &cell.cut {
        p.text(Face::Ui, TEXT_SIZE, x, cy, s, TEXT, f32::INFINITY);
    }
}

/// A focus frame just inside a row, drawn as four hairlines so the selection under it shows (the
/// real playlist's).
fn focus_frame(p: &mut Painter, row: Rect, gutter: f32) {
    let hair = p.px();
    let w = (row.w - gutter).max(2.0 * hair);
    let f = Rect::new(row.x, row.y + hair, w, (row.h - 2.0 * hair).max(hair));
    p.fill(Rect::new(f.x, f.y, f.w, hair), ACCENT);
    p.fill(Rect::new(f.x, f.bottom() - hair, f.w, hair), ACCENT);
    p.fill(Rect::new(f.x, f.y, hair, f.h), ACCENT);
    p.fill(Rect::new(f.right() - hair, f.y, hair, f.h), ACCENT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::Gfx;
    use std::time::Duration;

    const R: Rect = Rect::new(0.0, 0.0, 820.0, 420.0);

    /// A list laid out in `R` at the offsets its glides are heading to, as a paint would leave
    /// it once they arrive; no Painter.
    fn laid() -> SectionsList {
        let mut s = SectionsList::new();
        s.layout(R);
        s.settle();
        s
    }

    impl SectionsList {
        fn settle(&mut self) {
            self.layout(self.g.r);
            self.place(self.hx.target_f64(), self.vy.target_f64());
        }
    }

    #[test]
    fn collapsing_an_album_leaves_its_header_alone() {
        let mut s = laid();
        let before = s.sections.content();
        let rows = s.sections.visible().len();
        // The first album: a header and six tracks (no pads: it is longer than the cover).
        assert_eq!(s.sections.rows_of(0).len(), 6);
        assert!(s.mouse_down(5.0, R.y + HEAD_H + ROW_H / 2.0), "the chevron");
        s.settle();
        assert!(s.sections.is_collapsed(0));
        assert_eq!(s.sections.content(), before - 6.0 * f64::from(ROW_H));
        // The second album's header is now right under the first's.
        let second = s.sections.index(Entry::Heading(1)).unwrap();
        assert_eq!(s.sections.visible()[..2], [0, second]);
        assert!(s.sections.visible().len() >= rows);
        // A double click on the header opens it again.
        assert_eq!(s.double_click(300.0, R.y + HEAD_H + ROW_H / 2.0), None);
        s.settle();
        assert!(!s.sections.is_collapsed(0));
        assert_eq!(s.sections.content(), before);
    }

    #[test]
    fn a_short_album_keeps_pad_rows_for_its_cover_and_loses_them_without_the_column() {
        let mut s = laid();
        // Marisol Vega's four tracks, padded to the cover's five rows; the long mix's one.
        let mix = s.groups.iter().position(|g| g.len == 1).unwrap();
        assert_eq!(s.sections.rows_of(mix).len(), ART_ROWS);
        s.layout(Rect::new(0.0, 0.0, 300.0, 420.0));
        assert!(!s.art);
        assert_eq!(s.sections.rows_of(mix).len(), 1);
    }

    #[test]
    fn the_heading_of_the_album_under_the_top_sticks() {
        let mut s = laid();
        let h1 = s.sections.index(Entry::Heading(1)).unwrap();
        let to = s.sections.top(h1) + 2.5 * f64::from(ROW_H);
        s.vy.jump_to(to, s.vp.content.1, s.vp.view.1);
        s.settle();
        let (hi, hr) = s.sections.sticky(s.g.list).expect("a sticky heading");
        assert_eq!(hi, h1);
        assert_eq!(hr.y, s.g.list.y);
        // A click on it is a click on its header, not on the track under it.
        assert_eq!(s.hit(300.0, hr.cy()), Some(Hit::Heading(1)));
        // The row below it is the album's third track, under the sticky header's band.
        let third = s.groups[1].first + 2;
        assert_eq!(s.hit(300.0, hr.bottom() + 5.0), Some(Hit::Item(third)));
    }

    #[test]
    fn sideways_scrolling_is_kept_inside_the_table() {
        let mut s = laid();
        let max = s.vp.content.0 - s.vp.view.0;
        assert!(max > 0.0, "the table is wider than the pane");
        assert!(
            !s.wheel(0.0, 0.0, -1.0, false, true),
            "nothing left of the start"
        );
        assert!(s.wheel(0.0, 0.0, 1000.0, false, true));
        assert_eq!(s.hx.target_f64(), max);
        // Shift and the wheel turned towards the user go right too; away goes back left.
        assert!(!s.wheel(0.0, 0.0, -1.0, true, false));
        assert!(s.wheel(0.0, 0.0, 1000.0, true, false));
        assert_eq!(s.hx.target_f64(), 0.0);
        // Down never goes sideways.
        assert!(s.wheel(0.0, 0.0, -1.0, false, false));
        assert_eq!(s.hx.target_f64(), 0.0);
        assert!(s.vy.target_f64() > 0.0);
    }

    #[test]
    fn points_map_to_items_headers_edges_and_bars() {
        let mut s = laid();
        let y0 = R.y + HEAD_H;
        assert_eq!(s.hit(5.0, y0 + 5.0), Some(Hit::Chevron(0)));
        assert_eq!(s.hit(200.0, y0 + 5.0), Some(Hit::Heading(0)));
        assert_eq!(s.hit(200.0, y0 + ROW_H + 5.0), Some(Hit::Item(0)));
        assert_eq!(s.hit(200.0, y0 + 3.0 * ROW_H + 5.0), Some(Hit::Item(2)));
        // In the art column too: the row is the row.
        assert_eq!(s.hit(40.0, y0 + 2.0 * ROW_H + 5.0), Some(Hit::Item(1)));
        assert_eq!(s.hit(R.right() + 1.0, y0 + 5.0), None);
        // The long mix's last pad row: no item.
        let mix = s.groups.iter().position(|g| g.len == 1).unwrap();
        let pad = s.sections.rows_of(mix).end - 1;
        let head = s.sections.index(Entry::Heading(mix)).unwrap();
        s.vy.jump_to(s.sections.top(head) - 60.0, s.vp.content.1, s.vp.view.1);
        s.settle();
        let pr = s.sections.rect(s.g.list, pad);
        assert_eq!(s.hit(300.0, pr.cy()), Some(Hit::Pad));
        // A click on its one track selects it; a second click there changes nothing.
        let track = pr.y - 4.0 * ROW_H + 5.0;
        assert_eq!(s.hit(300.0, track), Some(Hit::Item(s.groups[mix].first)));
        assert!(s.mouse_down(300.0, track));
        assert_eq!(s.selected, Some(s.groups[mix].first));
        assert!(!s.mouse_down(300.0, track));
        // The edge of Artist/album in the title bar: the resize cursor, a drag widens it.
        let s = &mut laid();
        let edge = s.g.cols.x + s.table.spans()[1].x + s.table.spans()[1].w;
        let ty = R.y + HEAD_H / 2.0;
        assert_eq!(s.hit(edge, ty), Some(Hit::Title(HeaderHit::Edge(1))));
        assert!(s.mouse_move(edge, ty, false));
        assert_eq!(s.cursor(), Some(Cursor::ResizeEw));
        let w = s.table.spans()[1].w;
        assert!(s.mouse_down(edge, ty));
        assert!(s.mouse_move(edge + 40.0, ty, true));
        assert_eq!(s.table.spans()[1].w, w + 40.0);
        assert!(s.mouse_up(edge + 40.0, ty));
        assert!(s.mouse_leave());
        assert_eq!(s.cursor(), None);
        // The bars: the vertical at the right, the horizontal under the columns, apart.
        let (down, across) = s.bars();
        let ((dt, _), (at, _)) = (down.unwrap(), across.unwrap());
        assert_eq!(s.hit(dt.cx(), dt.cy()), Some(Hit::VBar));
        assert_eq!(s.hit(at.cx(), at.cy()), Some(Hit::HBar));
        assert!(at.x >= s.g.cols.x && at.right() <= dt.x);
    }

    /// Paints the list as the owner would see it in the mockup, scrolled into the middle with an
    /// album collapsed and the columns moved sideways, and times a steady repaint. With
    /// `SECTIONS_LIST_PNG` set to a path it writes the picture there.
    #[test]
    fn paints_scrolled_both_ways_with_an_album_collapsed() {
        let pal = crate::theme::palette();
        let mut bmp = Bitmap::new(R.w as u32, R.h as u32);
        let mut gfx = Gfx::new();
        let mut s = SectionsList::new();
        let t0 = Instant::now();
        {
            let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
            s.paint(&mut p, R, &pal, t0, Some(9));
        }
        assert_eq!(s.next_frame(), None, "at rest, no frame is asked for");
        assert!(s.toggle(2));
        s.selected = Some(8);
        let h1 = s.sections.index(Entry::Heading(1)).unwrap();
        let to = s.sections.top(h1) + 2.5 * f64::from(ROW_H);
        s.vy.jump_to(to, s.vp.content.1, s.vp.view.1);
        s.hx.jump_to(150.0, s.vp.content.0, s.vp.view.0);
        let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
        s.paint(&mut p, R, &pal, t0, Some(9));
        assert_eq!(s.vp.offset.0, 150.0);
        assert_eq!(s.next_frame(), None);
        // A wheel notch glides: frames are asked for until it arrives, then none.
        assert!(s.wheel(0.0, 0.0, -1.0, false, false));
        let mut at = t0;
        let mut frames = 0;
        loop {
            at += Duration::from_millis(16);
            s.paint(&mut p, R, &pal, at, Some(9));
            frames += 1;
            if s.next_frame().is_none() {
                break;
            }
            assert!(frames < 100, "the glide never ends");
        }
        assert!(frames > 2);
        s.vy.jump_to(to, s.vp.content.1, s.vp.view.1);
        let n = 50u32;
        let start = Instant::now();
        for _ in 0..n {
            s.paint(&mut p, R, &pal, at, Some(9));
        }
        let each = start.elapsed() / n;
        eprintln!("sections_list paint at 820x420: {each:?} a frame");
        if let Some(path) = std::env::var_os("SECTIONS_LIST_PNG") {
            bmp.write_png(std::path::Path::new(&path)).unwrap();
        }
    }
}
