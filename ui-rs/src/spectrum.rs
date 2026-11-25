//! mdplay's own spectrum and peak meter (Phase 4, D-040): the Spectrum pane of the prototype
//! (`mockup/html`, `drawSpec`), drawn with the Painter so it shows under Wine as anywhere, from
//! foobar2000's visualisation stream (`host::vis_read`). Pure: the bands, the levels and how they
//! move, and the drawing. When it reads and when it is drawn is `ui/vis.rs`.

use crate::theme::Skin;
use mdshared_ui::gfx::{Face, Painter, Rect, Rgb};

/// The slot that shows it (the default layout's Spectrum tab).
pub const ELEMENT: &str = "spectrum";
/// Bars across the pane, as the prototype's.
pub const BANDS: usize = 48;
/// The lowest and highest frequency the bars cover, log-spaced between.
pub const LO_HZ: f32 = 30.0;
pub const HI_HZ: f32 = 16_000.0;
/// The bars' range: a bin this loud or quieter is no bar, this loud or louder a full one (dB of
/// the stream's 0-to-1 magnitudes).
pub const FLOOR_DB: f32 = -72.0;
pub const TOP_DB: f32 = -12.0;
/// The meter's range: a peak this quiet or quieter is an empty meter, 0 dB a full one.
pub const METER_FLOOR_DB: f32 = -48.0;
/// A frame while it moves: 60 a second (D-043), as the prototype's `requestAnimationFrame`.
pub const FRAME_MS: u64 = 16;

/// The prototype's motion: a bar rises 60% of the way to its level each 60th of a second (each of
/// its frames at 60 Hz; any other step rises as far in the same time) and falls 1.6 of its
/// height a second; a cap holds half a second, then falls 0.7 a second; a meter falls 1.2 a second,
/// its cap 0.4. A step is never longer than `MAX_STEP_S`, as the prototype's.
const RISE: f32 = 0.6;
/// The rate `RISE` is a share of the way at: the prototype's frames.
const RISE_HZ: f32 = 60.0;
const FALL: f32 = 1.6;
const HOLD_S: f32 = 0.5;
const CAP_FALL: f32 = 0.7;
const METER_FALL: f32 = 1.2;
const METER_CAP_FALL: f32 = 0.4;
/// Below this a level is nothing, and nothing moves.
const STILL: f32 = 0.001;
/// The longest step: a frame late by more moves no further.
pub const MAX_STEP_S: f32 = 0.05;

/// Where frequency `hz` sits across the bars: 0 at `LO_HZ`, 1 at `HI_HZ`, on a log scale.
pub fn freq_pos(hz: f32) -> f32 {
    ((hz / LO_HZ).ln() / (HI_HZ / LO_HZ).ln()).clamp(0.0, 1.0)
}

/// `v` (a magnitude, 0 to 1) in decibels, as a height from 0 at `floor` to 1 at `top`. Nothing for
/// 0, a negative number, NaN or an infinity.
pub fn db_level(v: f32, floor: f32, top: f32) -> f32 {
    if !(v > 0.0 && v.is_finite()) {
        return 0.0;
    }
    ((20.0 * v.log10() - floor) / (top - floor)).clamp(0.0, 1.0)
}

/// The bars' levels from the stream's bins (`bins[i]` the magnitude at `i` of `bins.len()` steps
/// from 0 Hz to half of `rate`): each bar the loudest bin of its range of frequencies, at least
/// the one bin its range starts in. A bar above half the rate stays empty.
pub fn bands(bins: &[f32], rate: u32) -> [f32; BANDS] {
    let mut out = [0.0; BANDS];
    let n = bins.len();
    if n == 0 || rate == 0 {
        return out;
    }
    let nyquist = rate as f32 / 2.0;
    let per_bin = nyquist / n as f32;
    let ratio = HI_HZ / LO_HZ;
    for (b, level) in out.iter_mut().enumerate() {
        let f0 = LO_HZ * ratio.powf(b as f32 / BANDS as f32);
        let f1 = LO_HZ * ratio.powf((b + 1) as f32 / BANDS as f32);
        let i0 = (f0 / per_bin) as usize;
        if i0 >= n {
            break;
        }
        // `f1` is past `f0`, so this is past `i0`: at least the bin the bar starts in.
        let i1 = ((f1 / per_bin).ceil() as usize).min(n);
        // `f32::max` passes a bin that is not a number over.
        let loudest = bins[i0..i1].iter().copied().fold(0.0_f32, f32::max);
        *level = db_level(loudest, FLOOR_DB, TOP_DB);
    }
    out
}

/// A channel's peak (0 to 1) as the meter's height.
pub fn meter_level(peak: f32) -> f32 {
    db_level(peak, METER_FLOOR_DB, 0.0)
}

/// What is drawn: the bars and their caps, the two meters and theirs, each 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Levels {
    pub bars: [f32; BANDS],
    pub caps: [f32; BANDS],
    hold: [f32; BANDS],
    pub meters: [f32; 2],
    pub meter_caps: [f32; 2],
}

impl Default for Levels {
    fn default() -> Self {
        Levels {
            bars: [0.0; BANDS],
            caps: [0.0; BANDS],
            hold: [0.0; BANDS],
            meters: [0.0; 2],
            meter_caps: [0.0; 2],
        }
    }
}

impl Levels {
    /// One step of `dt` seconds toward `target` (the bars' levels and the meters'), or toward
    /// nothing (stopped, paused, no data yet). Whether anything is still up, so still moving.
    pub fn step(&mut self, target: Option<(&[f32; BANDS], [f32; 2])>, dt: f32) -> bool {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, MAX_STEP_S)
        } else {
            0.0
        };
        // The share of the way a bar rises in this step, the same in a given time at any rate.
        let rise = 1.0 - (1.0 - RISE).powf(dt * RISE_HZ);
        let zero = [0.0; BANDS];
        let (bars, meters) = target.unwrap_or((&zero, [0.0; 2]));
        let mut moving = false;
        for (b, target) in bars.iter().enumerate() {
            let t = target.clamp(0.0, 1.0);
            let v = &mut self.bars[b];
            *v = if t > *v {
                *v + (t - *v) * rise
            } else {
                t.max(*v - FALL * dt)
            };
            if self.bars[b] >= self.caps[b] {
                self.caps[b] = self.bars[b];
                self.hold[b] = HOLD_S;
            } else if self.hold[b] > 0.0 {
                self.hold[b] -= dt;
            } else {
                self.caps[b] = (self.caps[b] - CAP_FALL * dt).max(0.0);
            }
            moving |= self.bars[b] > STILL || self.caps[b] > STILL;
        }
        for (k, target) in meters.iter().enumerate() {
            let t = target.clamp(0.0, 1.0);
            let m = &mut self.meters[k];
            *m = if t > *m {
                t
            } else {
                t.max(*m - METER_FALL * dt)
            };
            self.meter_caps[k] = self.meters[k].max(self.meter_caps[k] - METER_CAP_FALL * dt);
            moving |= self.meters[k] > STILL || self.meter_caps[k] > STILL;
        }
        moving
    }
}

/// The frequencies written under the bars, as the prototype's.
const LABELS: [(f32, &str); 4] = [
    (30.0, "30"),
    (100.0, "100"),
    (1000.0, "1k"),
    (10_000.0, "10k"),
];
/// The meters' column at the right, its bars' width and step.
const METERS_W: f32 = 40.0;
const METER_W: f32 = 9.0;
const METER_STEP: f32 = 14.0;

/// The pane: the page (the prototype's `.pane`, which joins the active tab), then the bars with
/// their caps over the frequencies, and the left and right meters at the right, as the prototype's
/// `drawSpec`. With Cards the card's corners and border are laid over it after (`ui.rs`).
pub fn paint(p: &mut Painter, r: Rect, lv: &Levels, skin: &Skin) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let pal = &skin.pal;
    p.fill(r, pal.page);
    // The prototype's canvas sits 16 px in from the sides and 10 from the top and bottom.
    let c = Rect::new(r.x + 16.0, r.y + 10.0, r.w - 32.0, r.h - 20.0);
    if c.w < METERS_W + 14.0 + BANDS as f32 || c.h < 30.0 {
        return;
    }
    let base = c.bottom() - 14.0;
    let span = base - (c.y + 4.0);
    let bw = (c.w - METERS_W - 14.0) / BANDS as f32;
    let radius = if skin.radius.is_finite() {
        (skin.radius / 2.0).clamp(0.0, 3.0)
    } else {
        3.0
    };
    let label_y = c.bottom() - 5.0;
    for (hz, text) in LABELS {
        let x = c.x + freq_pos(hz) * BANDS as f32 * bw;
        p.text(Face::Ui, 10.0, x, label_y, text, pal.muted, 40.0);
    }
    for b in 0..BANDS {
        let x = c.x + b as f32 * bw;
        let h = lv.bars[b] * span;
        if h > 0.5 {
            let b = Rect::new(x + 1.0, base - h, bw - 2.0, h);
            stand(p, b, radius, pal.accent, 0.9);
        }
        let cap = base - lv.caps[b] * span - 2.0;
        p.fill_a(Rect::new(x + 1.0, cap, bw - 2.0, 2.0), pal.muted, 0.75);
    }
    let track = if pal.dark { [255, 255, 255] } else { [0, 0, 0] };
    let mx = c.right() - METERS_W + 6.0;
    for k in 0..2 {
        let x = mx + k as f32 * METER_STEP;
        stand(
            p,
            Rect::new(x, c.y + 4.0, METER_W, span),
            radius,
            track,
            0.06,
        );
        let h = lv.meters[k] * span;
        if h > 0.5 {
            stand(
                p,
                Rect::new(x, base - h, METER_W, h),
                radius,
                pal.accent,
                1.0,
            );
        }
        let cap = base - lv.meter_caps[k] * span - 2.0;
        p.fill(Rect::new(x, cap, METER_W, 2.0), pal.muted);
        p.text(
            Face::Ui,
            10.0,
            x + 1.0,
            label_y,
            if k == 0 { "L" } else { "R" },
            pal.muted,
            METER_STEP,
        );
    }
}

/// A bar standing on the baseline: its top corners rounded by up to `radius` (no more than half
/// its width or height), its foot square, as the prototype's `roundRect`.
fn stand(p: &mut Painter, r: Rect, radius: f32, c: Rgb, alpha: f32) {
    let rr = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let clip = p.clip(r);
    p.rbox_a(Rect::new(r.x, r.y, r.w, r.h + rr), rr, c, alpha);
    p.restore(clip);
}

#[cfg(test)]
mod tests;
