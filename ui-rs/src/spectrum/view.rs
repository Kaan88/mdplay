//! The pane's views over the one analysis (D-141, D-145): a main view (the bars, the spectrogram)
//! and a column at the right (the loudness meter, the peak meters). Each is a [`View`] in
//! [`MAIN_VIEWS`] or [`COLUMNS`]: another view is another entry, drawn from the same [`Scene`].

use super::settings::{Badge, Column, Mode, VisSettings};
use super::{Levels, freq_pos, stand};
use crate::theme::Skin;
use crate::vispro::engine::Output;
use crate::vispro::loudness::Readout;
use mdshared_ui::gfx::{Face, Painter, Rect};

/// What every view draws from.
pub struct Scene<'a> {
    pub levels: &'a Levels,
    pub out: &'a Output,
    /// The loudness figures shown (refreshed ten times a second, D-145).
    pub readout: &'a Readout,
    pub settings: &'a VisSettings,
    /// The spectrogram's picture, when it has one (D-146).
    pub spectrogram: Option<&'a super::spectrogram::Picture>,
    /// A line about the source, when it is not what was asked for.
    pub note: Option<&'a str>,
    /// The pointer, for the hover readout (D-147).
    pub hover: Option<(f32, f32)>,
}

/// Where things are in the pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geom {
    /// The canvas: 16 px in from the sides, 10 from the top and bottom (the prototype's).
    pub canvas: Rect,
    /// The bars' baseline and their full height.
    pub base: f32,
    pub span: f32,
    /// The main view's area (above the frequencies' labels).
    pub plot: Rect,
    /// The column's area (empty with none).
    pub col: Rect,
    /// The labels' line.
    pub label_y: f32,
}

/// The column's width, by kind.
pub fn column_w(c: Column) -> f32 {
    match c {
        Column::Loudness => 118.0,
        Column::Peaks => super::METERS_W,
        Column::None => 0.0,
    }
}

const GAP: f32 = 14.0;

/// The pane's geometry for `r` with `count` bars and `col`; None when it is too small to draw.
pub fn geom(r: Rect, _count: usize, col: Column) -> Option<Geom> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let c = Rect::new(r.x + 16.0, r.y + 10.0, r.w - 32.0, r.h - 20.0);
    let cw = column_w(col);
    let gap = if cw > 0.0 { GAP } else { 0.0 };
    if c.w < cw + gap + 1.0 || c.h < 30.0 {
        return None;
    }
    let base = c.bottom() - 14.0;
    let top = c.y + 4.0;
    Some(Geom {
        canvas: c,
        base,
        span: base - top,
        plot: Rect::new(c.x, top, c.w - cw - gap, base - top),
        col: Rect::new(c.right() - cw, top, cw, base - top),
        label_y: c.bottom() - 5.0,
    })
}

impl Geom {
    /// What the column draws in: a cap at full level stands 2 px above its area, and a figure's
    /// smoothed edge can fall 1 px beside it.
    fn col_drawn(&self) -> Rect {
        let y = self.canvas.y;
        Rect::new(self.col.x - 1.0, y, self.col.w + 2.0, self.base - y)
    }
}

/// A view of the pane.
pub trait View: Sync {
    /// Draws into `g`'s area for it.
    fn paint(&self, p: &mut Painter, g: &Geom, s: &Scene, skin: &Skin);
    /// The part of the pane a step from `before` to `after` changed, for a frame of it alone;
    /// None for nothing. The whole of its area unless it can say less.
    fn changed(&self, g: &Geom, before: &Levels, after: &Levels, scale: f32) -> Option<Rect>;
}

pub struct Bars;
pub struct Spectrogram;
pub struct Loudness;
pub struct Peaks;

/// The horizontal range of one bar, snapped and contained in the plot.
fn bar_horizontal(g: &Geom, b: usize, count: usize, scale: f32) -> (f32, f32) {
    let bw = g.plot.w / count as f32;
    let x = g.plot.x + b as f32 * bw;
    let pixel = 1.0 / scale;
    if bw - 2.0 < pixel {
        let left = (g.plot.x * scale).round();
        let right = (g.plot.right() * scale).round();
        let snapped = (x * scale).round().clamp(left, (right - 1.0).max(left));
        (snapped / scale, pixel)
    } else {
        (x + 1.0, bw - 2.0)
    }
}

/// The main views, in the menu's order; [`Mode`] names one.
pub static MAIN_VIEWS: [&dyn View; 2] = [&Bars, &Spectrogram];
/// The columns; [`Column`] names one (None draws none).
pub static COLUMNS: [&dyn View; 2] = [&Loudness, &Peaks];

pub fn main_view(m: Mode) -> &'static dyn View {
    match m {
        Mode::Bars => MAIN_VIEWS[0],
        Mode::Spectrogram => MAIN_VIEWS[1],
    }
}

pub fn column_view(c: Column) -> Option<&'static dyn View> {
    match c {
        Column::Loudness => Some(COLUMNS[0]),
        Column::Peaks => Some(COLUMNS[1]),
        Column::None => None,
    }
}

/// The frequencies written under the bars, as the prototype's.
const LABELS: [(f32, &str); 4] = [
    (30.0, "30"),
    (100.0, "100"),
    (1000.0, "1k"),
    (10_000.0, "10k"),
];

fn radius(skin: &Skin) -> f32 {
    if skin.radius.is_finite() {
        (skin.radius / 2.0).clamp(0.0, 3.0)
    } else {
        3.0
    }
}

/// Where frequency `hz` sits across the plot.
pub fn freq_x(g: &Geom, s: &VisSettings, hz: f32) -> f32 {
    let lo = s.lo_hz.max(1.0);
    let hi = s.hi_hz;
    if !hi.is_finite() || hi <= lo {
        return g.plot.x;
    }
    let t = ((hz / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0);
    g.plot.x + t * g.plot.w
}

/// The frequencies' labels under the plot: D-040's 30, 100, 1k and 10k, where they fall on the
/// scale; those outside the range left out.
fn freq_labels(p: &mut Painter, g: &Geom, s: &VisSettings, skin: &Skin) {
    if !s.labels {
        return;
    }
    for (hz, text) in LABELS {
        if hz < s.lo_hz || hz > s.hi_hz {
            continue;
        }
        let x = if s.lo_hz == super::LO_HZ && s.hi_hz == super::HI_HZ {
            g.plot.x + freq_pos(hz) * g.plot.w
        } else {
            freq_x(g, s, hz)
        };
        p.text(Face::Ui, 10.0, x, g.label_y, text, skin.pal.muted, 40.0);
    }
}

/// Faint lines at the labels' frequencies and at every 12 dB, behind the bars.
fn grid(p: &mut Painter, g: &Geom, s: &VisSettings, skin: &Skin) {
    if !s.grid {
        return;
    }
    let line = skin.pal.muted;
    for (hz, _) in LABELS {
        if hz > s.lo_hz && hz < s.hi_hz {
            let x = freq_x(g, s, hz).round();
            p.fill_a(Rect::new(x, g.plot.y, 1.0, g.plot.h), line, 0.12);
        }
    }
    let span = s.top_db - s.floor_db;
    if span > 0.0 {
        let mut db = (s.top_db / 12.0).floor() * 12.0;
        while db > s.floor_db {
            let y = (g.base - (db - s.floor_db) / span * g.span).round();
            p.fill_a(Rect::new(g.plot.x, y, g.plot.w, 1.0), line, 0.12);
            db -= 12.0;
        }
    }
}

impl View for Bars {
    fn paint(&self, p: &mut Painter, g: &Geom, s: &Scene, skin: &Skin) {
        let lv = s.levels;
        grid(p, g, s.settings, skin);
        freq_labels(p, g, s.settings, skin);
        let r = radius(skin);
        // Keep all bar and cap pixels inside the plot even at fractional DPI or tiny widths.
        let clip = p.clip(Rect::new(g.plot.x, g.canvas.y, g.plot.w, g.canvas.h));
        for b in 0..lv.count {
            let (bar_x, bar_w) = bar_horizontal(g, b, lv.count, p.scale);
            let h = lv.bars[b] * g.span;
            if h > 0.5 {
                stand(
                    p,
                    Rect::new(bar_x, g.base - h, bar_w, h),
                    r,
                    skin.pal.accent,
                    0.9,
                );
            }
            if s.settings.caps {
                let cap = g.base - lv.caps[b] * g.span - 2.0;
                p.fill_a(Rect::new(bar_x, cap, bar_w, 2.0), skin.pal.muted, 0.75);
            }
        }
        p.restore(clip);
    }

    /// The bars that moved, from the lowest of their tops (and caps) to the highest.
    fn changed(&self, g: &Geom, before: &Levels, after: &Levels, scale: f32) -> Option<Rect> {
        if before.count != after.count {
            return Some(g.plot);
        }
        let (mut x0, mut x1, mut lo, mut hi) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for b in 0..after.count {
            let moved = before.bars[b] != after.bars[b] || before.caps[b] != after.caps[b];
            if !moved {
                continue;
            }
            let (x, width) = bar_horizontal(g, b, after.count, scale);
            let left = (g.plot.x * scale).round() / scale;
            let right = (g.plot.right() * scale).round() / scale;
            x0 = x0.min(((x * scale).round() / scale).max(left));
            x1 = x1.max((((x + width) * scale).round() / scale).min(right));
            let top = before.bars[b]
                .max(after.bars[b])
                .max(before.caps[b])
                .max(after.caps[b]);
            let bottom = before.bars[b]
                .min(after.bars[b])
                .min(before.caps[b])
                .min(after.caps[b]);
            hi = hi.max(top);
            lo = lo.min(bottom);
        }
        if x0 > x1 {
            return None;
        }
        // A cap stands 2 px above its level; a rounded top reaches 3 px into the bar.
        let y0 = (g.base - hi * g.span - 3.0).max(g.canvas.y);
        let y1 = (g.base - lo * g.span + 4.0).min(g.base);
        Some(Rect::new(x0, y0, x1 - x0, (y1 - y0).max(1.0)))
    }
}

impl View for Spectrogram {
    fn paint(&self, p: &mut Painter, g: &Geom, s: &Scene, skin: &Skin) {
        super::spectrogram::paint(p, g, s, skin);
    }

    /// Its picture says when it changed (new columns, a new colour table), not the levels.
    fn changed(&self, _: &Geom, _: &Levels, _: &Levels, _: f32) -> Option<Rect> {
        None
    }
}

/// LUFS as a meter's height: -46 to -6 (the page's).
pub fn lufs_level(l: Option<f64>) -> f32 {
    l.map_or(0.0, |l| (((l + 46.0) / 40.0) as f32).clamp(0.0, 1.0))
}

fn value(v: Option<f64>, digits: usize) -> String {
    match v {
        // A loudness of near silence (-673 LUFS for a click a second) reads as none.
        Some(v) if v.is_finite() && v > -99.0 => format!("{v:.digits$}"),
        _ => "\u{2013}".into(),
    }
}

impl View for Loudness {
    fn paint(&self, p: &mut Painter, g: &Geom, s: &Scene, skin: &Skin) {
        let pal = &skin.pal;
        let lv = s.levels;
        let rd = s.readout;
        let r = radius(skin);
        let x0 = g.col.x + 6.0;
        let track = if pal.dark { [255, 255, 255] } else { [0, 0, 0] };
        for (k, name) in ["M", "S"].into_iter().enumerate() {
            let x = x0 + k as f32 * 14.0;
            stand(
                p,
                Rect::new(x, g.col.y, super::METER_W, g.span),
                r,
                track,
                0.06,
            );
            let h = lv.meters[k] * g.span;
            if h > 0.5 {
                stand(
                    p,
                    Rect::new(x, g.base - h, super::METER_W, h),
                    r,
                    pal.accent,
                    1.0,
                );
            }
            let cap = g.base - lv.meter_caps[k] * g.span - 2.0;
            p.fill(Rect::new(x, cap, super::METER_W, 2.0), pal.muted);
            p.text(Face::Ui, 10.0, x + 1.0, g.label_y, name, pal.muted, 14.0);
        }
        if let Some(t) = s.settings.target {
            let y = (g.base - lufs_level(Some(t as f64)) * g.span).round();
            p.fill_a(Rect::new(x0 - 2.0, y, 27.0, 1.0), pal.text, 0.7);
        }
        // The figures, measured (refreshed ten times a second): what was not heard whole is muted
        // and marked with a tilde (D-143).
        let tx = x0 + 34.0;
        let right = g.col.right();
        let part = rd.partial;
        let rows: [(&str, String, bool); 4] = [
            ("M", value(rd.momentary, 1), false),
            ("S", value(rd.short_term, 1), false),
            ("I", value(rd.integrated, 1), part),
            ("LRA", value(rd.lra, 1), part),
        ];
        let mut y = g.col.y + 6.0;
        let step = 14.0;
        let row = |p: &mut Painter, name: &str, v: &str, muted: bool, y: f32| {
            if y + 6.0 > g.base {
                return;
            }
            p.text(Face::Ui, 10.0, tx, y, name, pal.muted, 30.0);
            let c = if muted { pal.muted } else { pal.text };
            let shown = if muted {
                format!("~{v}")
            } else {
                v.to_string()
            };
            p.text_right(Face::Ui, 11.0, right, y, &shown, c);
        };
        for (name, v, muted) in &rows {
            row(p, name, v, *muted, y);
            y += step;
        }
        y += 4.0;
        match s.settings.badge {
            Badge::Dr => {
                let dr = rd.dr14.map(|d| d.round());
                row(p, "DR", &value(dr, 0), part, y);
            }
            Badge::PsrTp => {
                row(p, "PSR", &value(rd.psr, 1), false, y);
                row(p, "TP", &value(rd.true_peak_max, 1), part, y + step);
            }
        }
    }

    fn changed(&self, g: &Geom, _: &Levels, _: &Levels, _: f32) -> Option<Rect> {
        Some(g.col_drawn())
    }
}

impl View for Peaks {
    fn paint(&self, p: &mut Painter, g: &Geom, s: &Scene, skin: &Skin) {
        let pal = &skin.pal;
        let lv = s.levels;
        let r = radius(skin);
        let track = if pal.dark { [255, 255, 255] } else { [0, 0, 0] };
        let mx = g.col.x + 6.0;
        for k in 0..2 {
            let x = mx + k as f32 * 14.0;
            stand(
                p,
                Rect::new(x, g.col.y, super::METER_W, g.span),
                r,
                track,
                0.06,
            );
            let h = lv.meters[k] * g.span;
            if h > 0.5 {
                stand(
                    p,
                    Rect::new(x, g.base - h, super::METER_W, h),
                    r,
                    pal.accent,
                    1.0,
                );
            }
            let cap = g.base - lv.meter_caps[k] * g.span - 2.0;
            p.fill(Rect::new(x, cap, super::METER_W, 2.0), pal.muted);
            p.text(
                Face::Ui,
                10.0,
                x + 1.0,
                g.label_y,
                if k == 0 { "L" } else { "R" },
                pal.muted,
                14.0,
            );
        }
    }

    fn changed(&self, g: &Geom, before: &Levels, after: &Levels, _: f32) -> Option<Rect> {
        (before.meters != after.meters || before.meter_caps != after.meter_caps)
            .then_some(g.col_drawn())
    }
}

/// The pane: the page (the prototype's `.pane`, which joins the active tab), the main view, the
/// column, and the note about the source. With Cards the card's corners and border are laid over
/// it after (`ui.rs`).
pub fn paint_pane(p: &mut Painter, r: Rect, s: &Scene, skin: &Skin) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    p.fill(r, skin.pal.page);
    let Some(g) = geom(r, s.levels.count, s.settings.column) else {
        return;
    };
    main_view(s.settings.mode).paint(p, &g, s, skin);
    if let Some(c) = column_view(s.settings.column) {
        c.paint(p, &g, s, skin);
    }
    if let Some(note) = s.note {
        p.text(
            Face::Ui,
            10.0,
            g.plot.x,
            g.canvas.y + 5.0,
            note,
            skin.pal.muted,
            g.plot.w,
        );
    }
    paint_hover(p, &g, s, skin);
}

/// What a step changed in the pane: the main view's part and the column's, as one rectangle;
/// None for nothing. `readout` says whether the loudness figures were refreshed.
#[cfg(test)]
pub fn changed(
    r: Rect,
    s: &VisSettings,
    before: &Levels,
    after: &Levels,
    readout: bool,
) -> Option<Rect> {
    changed_scaled(r, s, before, after, readout, 1.0)
}

pub fn changed_scaled(
    r: Rect,
    s: &VisSettings,
    before: &Levels,
    after: &Levels,
    readout: bool,
    scale: f32,
) -> Option<Rect> {
    let g = geom(r, after.count, s.column)?;
    let mut out: Option<Rect> = main_view(s.mode).changed(&g, before, after, scale);
    if let Some(c) = column_view(s.column) {
        let col = match s.column {
            // Its M and S bars move with the levels' meters; its figures with the readout.
            Column::Loudness => {
                (readout || before.meters != after.meters || before.meter_caps != after.meter_caps)
                    .then_some(g.col_drawn())
            }
            _ => c.changed(&g, before, after, scale),
        };
        out = match (out, col) {
            (Some(a), Some(b)) => Some(union(a, b)),
            (a, b) => a.or(b),
        };
    }
    // The labels under the column ("M", "S") and the plot do not move; the rectangle stays
    // within the pane.
    out.map(|o| {
        let x0 = o.x.max(r.x);
        let y0 = o.y.max(r.y);
        let x1 = o.right().min(r.right());
        let y1 = o.bottom().min(r.bottom());
        Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    })
}

pub fn union(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = a.right().max(b.right());
    let y1 = a.bottom().max(b.bottom());
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Whether two readouts show the same figures (the seconds measured are not shown).
pub fn same_figures(a: &Readout, b: &Readout) -> bool {
    a.momentary == b.momentary
        && a.short_term == b.short_term
        && a.integrated == b.integrated
        && a.lra == b.lra
        && a.dr14 == b.dr14
        && a.psr == b.psr
        && a.true_peak_max == b.true_peak_max
        && a.partial == b.partial
}

/// What the readout says at `(x, y)` in the plot: the frequency, its note, the level there (and,
/// on the spectrogram, how long ago); None outside the plot or with nothing measured.
pub fn hover_text(g: &Geom, s: &Scene, x: f32, y: f32, scale: f32) -> Option<String> {
    use crate::ui::vismenu::{hz_text, note};
    let pixel = (x * scale).round();
    let row = (y * scale).round();
    if pixel < (g.plot.x * scale).round()
        || pixel >= (g.plot.right() * scale).round()
        || row < (g.plot.y * scale).round()
        || row >= (g.plot.bottom() * scale).round()
    {
        return None;
    }
    let set = s.settings;
    let (hz, db, ago, silent) = match set.mode {
        Mode::Bars => {
            let n = s.out.bands.len();
            if n == 0 {
                return None;
            }
            let covers_x = |i| {
                let (left, width) = bar_horizontal(g, i, s.levels.count, scale);
                let first = (left * scale).round();
                let last = ((left + width) * scale).round();
                pixel >= first && pixel < last
            };
            let active = |i| s.levels.bars[i] * g.span > 0.5;
            let painted = (0..n.min(s.levels.count))
                .rev()
                .find(|&i| {
                    let top = ((g.base - s.levels.bars[i] * g.span) * scale).round();
                    let bottom = (g.base * scale).round();
                    let cap = ((g.base - s.levels.caps[i] * g.span - 2.0) * scale).round();
                    let cap_end = ((g.base - s.levels.caps[i] * g.span) * scale).round();
                    covers_x(i)
                        && ((active(i) && row >= top && row < bottom)
                            || (set.caps && row >= cap && row < cap_end))
                })
                .or_else(|| {
                    (0..n.min(s.levels.count))
                        .rev()
                        .find(|&i| covers_x(i) && active(i))
                });
            let b = painted.unwrap_or_else(|| {
                ((((x - g.plot.x) / g.plot.w) * n as f32).floor() as usize).min(n - 1)
            });
            let (lo, hi) = *s.out.layout.get(b)?;
            (
                (lo * hi).sqrt(),
                s.out.bands[b],
                None,
                s.out.bands[b] <= crate::vispro::bands::SILENT_DB,
            )
        }
        Mode::Spectrogram => {
            let pic = s.spectrogram?;
            let (rows, _) = pic.size();
            if rows == 0 {
                return None;
            }
            let r = (row - (g.plot.y * scale).round()).max(0.0) as usize;
            // Painting aligns the newest column with the last pixel before the
            // rounded, exclusive right edge of the plot.
            let back = ((g.plot.right() * scale).round() - 1.0 - pixel).max(0.0) as usize;
            let t = (r as f32 + 0.5) / rows as f32;
            let hz = set.hi_hz * (set.lo_hz / set.hi_hz).powf(t);
            let byte = pic.byte_at(r, back)?;
            let ago = back as f32 / set.px_per_s.max(1) as f32;
            (
                hz,
                crate::vispro::engine::byte_db(byte),
                Some(ago),
                byte == 0,
            )
        }
    };
    let level = if silent {
        "silence".to_string()
    } else {
        format!("{db:.1} dBFS")
    };
    let note = note(hz).map_or(String::new(), |(n, c)| format!("  {n} {c:+}\u{a2}"));
    let ago = ago.map_or(String::new(), |a| format!("  -{a:.1} s"));
    Some(format!("{}{note}  {level}{ago}", hz_text(hz)))
}

/// The hover readout over the plot: a hairline at the pointer and the text in a box beside it.
fn paint_hover(p: &mut Painter, g: &Geom, s: &Scene, skin: &Skin) {
    let Some((x, y)) = s.hover else { return };
    if !s.settings.hover {
        return;
    }
    let Some(text) = hover_text(g, s, x, y, p.scale) else {
        return;
    };
    let pal = &skin.pal;
    p.fill_a(
        Rect::new(x.round(), g.plot.y, 1.0, g.plot.h),
        pal.text,
        0.35,
    );
    let w = p.measure(Face::Ui, 11.0, &text) + 12.0;
    let bx = if x + 8.0 + w <= g.plot.right() {
        x + 8.0
    } else {
        (x - 8.0 - w).max(g.plot.x)
    };
    let b = Rect::new(bx, g.plot.y, w, 18.0);
    p.rbox_a(b, 4.0, pal.popup, 0.94);
    p.text(Face::Ui, 11.0, b.x + 6.0, b.cy(), &text, pal.text, w);
}
