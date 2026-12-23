//! The spectrogram view (D-146): time running right to left, the newest column at the plot's
//! right edge, frequency on a log scale from the bottom up, one byte a device row and a column a
//! device pixel. The analysis makes a column every `rate / px_per_s` samples exactly (so the time
//! axis is true); the picture keeps them as pixels through a 256-entry colour table, which is
//! made again when the palette, the range, the gamma or the scheme changes: the whole picture is
//! recoloured from the bytes it keeps, nothing is analysed again. Pause freezes it, stop leaves
//! it; a new size of plot starts it empty.
//!
//! It moves by time, not by the columns' arrival (D-262): 60 columns a second on a 144 Hz display
//! would step on some frames and stand on others. The columns made wait in [`Picture::feed`]'s
//! short queue, and [`Picture::advance`] moves the picture by the part of a column each frame is
//! worth, drawn between its two neighbours. The queue takes up the unevenness of the reads.

use super::settings::{Palette, VisSettings};
use super::view::{Geom, Scene};
use crate::theme::Skin;
use crate::vispro::engine::byte_db;
use mdshared_text::Bitmap;
use mdshared_ui::gfx::{Face, Painter, Rect, Rgb};

/// The most device rows and columns a picture holds.
pub const MAX_ROWS: usize = 2000;
pub const MAX_COLS: usize = 4000;

/// The columns held back, in seconds of them: what the reads' and the worker's unevenness needs.
const LEAD_S: f32 = 0.05;
/// The fewest columns held back, whatever the speed.
const LEAD_MIN: f32 = 2.0;
/// A queue this many seconds over its lead (a restore, a stall) is laid in at once.
const SNAP_S: f32 = 0.35;
/// How fast the queue is brought back to its lead: the time a difference would take to go, and
/// the most the speed changes for it.
const SETTLE_S: f32 = 1.0;
const TRIM: f32 = 0.25;

/// What the colour table was made from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TableKey {
    palette: Palette,
    floor: f32,
    top: f32,
    gamma: f32,
    page: Rgb,
    accent: Rgb,
    text: Rgb,
}

/// The spectrogram's picture: the bytes of its columns and the pixels made from them.
#[derive(Default)]
pub struct Picture {
    rows: usize,
    cols: usize,
    /// The bytes, column after column, oldest first, `rows` each: at most `cols` columns.
    bytes: Vec<u8>,
    /// How many columns are filled (from the right).
    filled: usize,
    /// The pixels (BGRA), `cols` wide and `rows` high, the newest column at the right.
    pub image: Option<Bitmap>,
    table: Vec<[u8; 4]>,
    key: Option<TableKey>,
    /// Columns made and not laid in yet, oldest first, `rows` bytes each (D-262).
    ahead: Vec<u8>,
    /// How much of the first of them shows at the right edge, 0 up to 1.
    part: f32,
    /// The picture moves: the queue reached its lead and has not run out since.
    rolling: bool,
    /// The picture as it is drawn between two columns; not kept while it stands on one.
    between: Option<Bitmap>,
}

/// The spectrogram's colours at `t` (0 to 1) in `palette`, the page's and accent's for Accent
/// and Mono.
pub fn colour(palette: Palette, t: f32, page: Rgb, accent: Rgb, text: Rgb) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let stops: &[Rgb] = match palette {
        Palette::Accent => &[page, accent, [255, 255, 255]],
        Palette::Mono => &[page, text],
        Palette::Spek => &[
            [0, 0, 0],
            [0, 0, 76],
            [75, 0, 130],
            [180, 0, 125],
            [255, 36, 0],
            [255, 150, 0],
            [255, 230, 0],
            [255, 255, 255],
        ],
        Palette::Fire => &[
            [0, 0, 0],
            [128, 0, 0],
            [230, 60, 0],
            [255, 170, 0],
            [255, 255, 200],
        ],
        Palette::Ice => &[
            [0, 0, 0],
            [0, 20, 80],
            [0, 120, 200],
            [100, 230, 255],
            [255, 255, 255],
        ],
    };
    let n = stops.len() - 1;
    let x = t * n as f32;
    let i = (x.floor() as usize).min(n - 1);
    let f = x - i as f32;
    let (a, b) = (stops[i], stops[i + 1]);
    [0, 1, 2].map(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * f).round() as u8)
}

impl Picture {
    /// Device rows and columns it holds now.
    pub fn size(&self) -> (usize, usize) {
        (self.rows, self.cols)
    }

    /// Columns held.
    #[cfg(test)]
    pub fn filled(&self) -> usize {
        self.filled
    }

    /// Makes it `rows` high and `cols` wide; a new size starts it empty. Whether it changed.
    pub fn resize(&mut self, rows: usize, cols: usize) -> bool {
        let (rows, cols) = (rows.min(MAX_ROWS), cols.min(MAX_COLS));
        if (rows, cols) == (self.rows, self.cols) {
            return false;
        }
        self.rows = rows;
        self.cols = cols;
        self.bytes = vec![0; rows * cols];
        self.filled = 0;
        self.image = (rows > 0 && cols > 0).then(|| Bitmap::new(cols as u32, rows as u32));
        self.key = None;
        self.ahead = Vec::new();
        self.part = 0.0;
        self.rolling = false;
        self.between = None;
        true
    }

    /// Queues `columns` (`rows` bytes each, oldest first) for [`advance`](Self::advance).
    /// Columns of another height (the analysis has not followed a resize yet) are left out.
    pub fn feed(&mut self, columns: &[u8], rows: usize) {
        if rows == self.rows && rows > 0 {
            let whole = columns.len() / rows * rows;
            self.ahead.extend_from_slice(&columns[..whole]);
        }
    }

    /// Moves the picture on by `dt` seconds at `speed` columns a second, a little faster or
    /// slower while the queue is longer or shorter than its lead. Whether anything is to be
    /// drawn again.
    pub fn advance(&mut self, dt: f32, speed: u32, s: &VisSettings, skin: &Skin) -> bool {
        let h = self.rows;
        if h == 0 || self.image.is_none() {
            return false;
        }
        let speed = speed.max(1) as f32;
        let lead = (LEAD_S * speed).max(LEAD_MIN);
        let queued = self.ahead.len() / h;
        let over = queued as f32 - self.part - lead;
        if !self.rolling {
            // Started once the lead is there, so the first uneven read does not stop it again.
            self.rolling = over >= 0.0;
        }
        let mut whole = 0;
        let was = self.part;
        if self.rolling {
            if over > SNAP_S * speed {
                whole = over as usize;
            }
            let trim = (over / (SETTLE_S * speed)).clamp(-TRIM, TRIM);
            let dt = if dt.is_finite() {
                dt.clamp(0.0, 0.1)
            } else {
                0.0
            };
            self.part += dt * speed * (1.0 + trim);
            whole += self.part as usize;
            self.part = self.part.fract();
            if whole >= queued {
                // Run out: it stands on the last column until there is a lead again.
                whole = queued;
                self.part = 0.0;
                self.rolling = false;
            }
        }
        let mut redraw = false;
        if whole > 0 {
            let laid: Vec<u8> = self.ahead.drain(..whole * h).collect();
            redraw = self.lay(&laid, h, s, skin);
        }
        redraw |= self.part != was;
        if redraw {
            self.draw_between();
        }
        redraw
    }

    /// The picture as it shows now, the plot's size.
    pub fn shown(&self) -> Option<&Bitmap> {
        self.between
            .as_ref()
            .filter(|_| self.part > 0.0)
            .or(self.image.as_ref())
    }

    /// Draws `between`: each pixel `part` of the way to its right neighbour, the queue's first
    /// column coming in at the right edge.
    fn draw_between(&mut self) {
        let (h, w) = (self.rows, self.cols);
        let share = (self.part * 256.0) as u32;
        let Some(img) = self.image.as_ref().filter(|_| share > 0) else {
            return;
        };
        if self.ahead.len() < h || self.table.len() != 256 || w == 0 {
            return;
        }
        let out = self
            .between
            .get_or_insert_with(|| Bitmap::new(w as u32, h as u32));
        let mix = |a: u8, b: u8| ((u32::from(a) * (256 - share) + u32::from(b) * share) >> 8) as u8;
        for (r, (to, from)) in out
            .pixels
            .chunks_exact_mut(w * 4)
            .zip(img.pixels.chunks_exact(w * 4))
            .enumerate()
        {
            let (inner, edge) = to.split_at_mut((w - 1) * 4);
            for ((o, a), b) in inner.iter_mut().zip(from).zip(&from[4..]) {
                *o = mix(*a, *b);
            }
            let next = self.table[self.ahead[r] as usize];
            for ((o, a), b) in edge.iter_mut().zip(&from[(w - 1) * 4..]).zip(next) {
                *o = mix(*a, b);
            }
        }
    }

    /// The colour table for the settings and the skin, made again when either changed: whether
    /// it was (the picture is then recoloured whole).
    fn table(&mut self, s: &VisSettings, skin: &Skin) -> bool {
        let key = TableKey {
            palette: s.palette,
            floor: s.spec_floor_db,
            top: s.spec_top_db,
            gamma: s.gamma,
            page: skin.pal.page,
            accent: skin.pal.accent,
            text: skin.pal.text,
        };
        if self.key == Some(key) && self.table.len() == 256 {
            return false;
        }
        self.key = Some(key);
        let span = (key.top - key.floor).max(f32::MIN_POSITIVE);
        let gamma = if key.gamma.is_finite() {
            key.gamma.clamp(0.2, 5.0)
        } else {
            1.0
        };
        self.table = (0..=255u8)
            .map(|b| {
                let t = if b == 0 {
                    0.0
                } else {
                    ((byte_db(b) - key.floor) / span)
                        .clamp(0.0, 1.0)
                        .powf(gamma)
                };
                let c = colour(key.palette, t, key.page, key.accent, key.text);
                [c[2], c[1], c[0], 255]
            })
            .collect();
        true
    }

    /// Lays in `columns` (`rows` bytes each, oldest first), keeping the newest; recolours the
    /// picture if the table changed. Whether anything is to be drawn again.
    pub fn add(&mut self, columns: &[u8], rows: usize, s: &VisSettings, skin: &Skin) -> bool {
        let redraw = self.lay(columns, rows, s, skin);
        if redraw {
            self.draw_between();
        }
        redraw
    }

    fn lay(&mut self, columns: &[u8], rows: usize, s: &VisSettings, skin: &Skin) -> bool {
        let recolour = self.table(s, skin);
        let Some(img) = self.image.as_mut() else {
            return false;
        };
        let (h, w) = (self.rows, self.cols);
        let fits = rows == h && rows > 0;
        let n = if fits { columns.len() / rows } else { 0 };
        let k = n.min(w);
        let new = &columns[(n - k) * rows..n * rows];
        if k > 0 {
            // The bytes: drop the oldest k columns, lay the new ones at the end.
            self.bytes.copy_within(k * h.., 0);
            let at = (w - k) * h;
            self.bytes[at..].copy_from_slice(new);
            self.filled = (self.filled + k).min(w);
        }
        if recolour {
            for c in 0..w {
                for r in 0..h {
                    let px = self.table[self.bytes[c * h + r] as usize];
                    let i = (r * w + c) * 4;
                    img.pixels[i..i + 4].copy_from_slice(&px);
                }
            }
            return true;
        }
        if k == 0 {
            return false;
        }
        // The pixels: each row moves k to the left, the new columns at its right end.
        for r in 0..h {
            let row = r * w * 4;
            img.pixels.copy_within(row + k * 4..row + w * 4, row);
            for j in 0..k {
                let px = self.table[new[j * h + r] as usize];
                let i = row + (w - k + j) * 4;
                img.pixels[i..i + 4].copy_from_slice(&px);
            }
        }
        true
    }

    /// The byte at device row `r`, `back` columns from the newest (hover readouts and tests).
    pub fn byte_at(&self, r: usize, back: usize) -> Option<u8> {
        if r >= self.rows || back >= self.filled.min(self.cols) {
            return None;
        }
        let c = self.cols - 1 - back;
        self.bytes.get(c * self.rows + r).copied()
    }
}

/// The view: the page, the picture's filled columns at the plot's right, the frequencies on the
/// scale at the left.
pub fn paint(p: &mut Painter, g: &Geom, s: &Scene, skin: &Skin) {
    let Some(pic) = s.spectrogram else { return };
    if let Some(img) = pic.shown() {
        let (x0, y0, x1, y1) = p.dev_rect(g.plot);
        // The picture is the plot's size in device pixels; a stale size (a resize not yet
        // followed by a frame) is drawn at the plot's top right, cut by its clip.
        let clip = p.clip(g.plot);
        let filled = pic.filled.min(img.width as usize) as i32;
        let dx = x1 - img.width as i32;
        let dy = y0;
        let _ = (x0, y1);
        if filled > 0 {
            // Only the filled columns: the rest is the page, already drawn.
            let clip2 = p.clip(Rect::new(
                ((x1 - filled) as f32) / p.scale,
                g.plot.y,
                filled as f32 / p.scale,
                g.plot.h,
            ));
            p.blit(img, 0, img.height as i32, dx, dy);
            p.restore(clip2);
        }
        p.restore(clip);
    }
    if s.settings.labels {
        let set = s.settings;
        for (hz, text) in [(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
            if hz <= set.lo_hz || hz >= set.hi_hz {
                continue;
            }
            let t = (hz / set.lo_hz).ln() / (set.hi_hz / set.lo_hz).ln();
            let y = g.plot.bottom() - t * g.plot.h;
            // On a backing of the page, so a bright picture leaves it readable.
            let w = p.measure(Face::Ui, 10.0, text);
            p.fill_a(
                Rect::new(g.plot.x, y - 7.0, w + 12.0, 14.0),
                skin.pal.page,
                0.7,
            );
            p.fill_a(
                Rect::new(g.plot.x, y.round(), 6.0, 1.0),
                skin.pal.muted,
                0.8,
            );
            p.text(
                Face::Ui,
                10.0,
                g.plot.x + 8.0,
                y,
                text,
                skin.pal.muted,
                40.0,
            );
        }
        // The time axis: seconds back from now.
        let px_s = set.px_per_s.max(1) as f32 / p.scale;
        let mut sec = 5.0;
        while g.plot.w > 0.0 && sec * px_s < g.plot.w {
            let x = g.plot.right() - sec * px_s;
            p.text(
                Face::Ui,
                10.0,
                x - 6.0,
                g.label_y,
                &format!("-{sec:.0}s"),
                skin.pal.muted,
                40.0,
            );
            sec += 5.0;
        }
    }
}

#[cfg(test)]
mod tests;
