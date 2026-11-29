//! mdplay's own visualizer pane (Phase 4, D-040, D-141): the Spectrum pane of the prototype
//! (`mockup/html`, `drawSpec`), drawn with the Painter so it shows under Wine as anywhere, from
//! mdplay's own analysis of the audio heard (`vispro`). Pure: the bars' levels and how they move,
//! and the drawing. When it reads and when it is drawn is `ui/vis.rs`.

#[cfg(test)]
use crate::theme::Skin;
use mdshared_ui::gfx::{Painter, Rect, Rgb};

pub mod settings;
pub mod spectrogram;
pub mod view;

/// The slot that shows it (the default layout's Spectrum tab).
pub const ELEMENT: &str = "spectrum";
/// Bars across the pane by default, as the prototype's.
pub const BANDS: usize = 48;
/// The most bars a pane draws.
pub const MAX_BARS: usize = 256;
/// The lowest and highest frequency the bars cover by default, log-spaced between.
pub const LO_HZ: f32 = 30.0;
pub const HI_HZ: f32 = 16_000.0;
/// The bars' range by default: a band this loud or quieter is no bar, this loud or louder a full
/// one (dBFS of its band power, D-142).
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

/// The bars' heights, 0 to 1, from the engine's band powers (dBFS, D-142) between `floor` and
/// `top`, with a tilt of `tilt` dB an octave about 1 kHz at each band's middle; the rest of `out`
/// empty. A band that is not a number is no bar.
pub fn bar_levels(
    bands: &[f32],
    layout: &[(f32, f32)],
    floor: f32,
    top: f32,
    tilt: f32,
    out: &mut [f32; MAX_BARS],
) {
    out.iter_mut().for_each(|v| *v = 0.0);
    let span = top - floor;
    if span.is_nan() || span <= 0.0 {
        return;
    }
    for (i, (o, db)) in out.iter_mut().zip(bands).enumerate() {
        let hz = layout.get(i).map_or(1000.0, |(lo, hi)| (lo * hi).sqrt());
        let db = crate::vispro::bands::tilted(*db, hz, tilt);
        if db.is_finite() {
            *o = ((db - floor) / span).clamp(0.0, 1.0);
        }
    }
}

/// A channel's peak (0 to 1) as the meter's height.
pub fn meter_level(peak: f32) -> f32 {
    db_level(peak, METER_FLOOR_DB, 0.0)
}

/// How the bars move (D-040's, a setting since D-147): a bar rises a share of the way to its
/// level each 60th of a second and falls steadily; a cap holds, then falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// The share of the way a bar rises in a 60th of a second.
    pub rise: f32,
    /// Heights a second a bar falls.
    pub fall: f32,
    /// Seconds a cap holds.
    pub hold: f32,
    /// Heights a second a cap falls.
    pub cap_fall: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            rise: RISE,
            fall: FALL,
            hold: HOLD_S,
            cap_fall: CAP_FALL,
        }
    }
}

/// What is drawn: the bars and their caps (the first `count`), the two meters and theirs, each 0
/// to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Levels {
    pub bars: [f32; MAX_BARS],
    pub caps: [f32; MAX_BARS],
    hold: [f32; MAX_BARS],
    pub meters: [f32; 2],
    pub meter_caps: [f32; 2],
    /// Bars drawn.
    pub count: usize,
}

impl Default for Levels {
    fn default() -> Self {
        Levels::with_bars(BANDS)
    }
}

impl Levels {
    /// At rest, with `count` bars (1 to [`MAX_BARS`]).
    pub fn with_bars(count: usize) -> Levels {
        Levels {
            bars: [0.0; MAX_BARS],
            caps: [0.0; MAX_BARS],
            hold: [0.0; MAX_BARS],
            meters: [0.0; 2],
            meter_caps: [0.0; 2],
            count: count.clamp(1, MAX_BARS),
        }
    }

    /// One step of `dt` seconds toward `target` (the bars' levels and the meters'), or toward
    /// nothing (stopped, paused, no data yet), with D-040's motion. Whether anything is still up,
    /// so still moving.
    #[cfg(test)]
    pub fn step(&mut self, target: Option<(&[f32], [f32; 2])>, dt: f32) -> bool {
        self.step_with(target, dt, &Motion::default())
    }

    /// [`step`](Self::step) with a motion of the settings'.
    pub fn step_with(&mut self, target: Option<(&[f32], [f32; 2])>, dt: f32, mo: &Motion) -> bool {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, MAX_STEP_S)
        } else {
            0.0
        };
        // The share of the way a bar rises in this step, the same in a given time at any rate.
        let rise = 1.0 - (1.0 - mo.rise.clamp(0.01, 1.0)).powf(dt * RISE_HZ);
        let (bars, meters) = target.unwrap_or((&[], [0.0; 2]));
        let mut moving = false;
        for b in 0..self.count {
            let t = bars.get(b).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let v = &mut self.bars[b];
            *v = if t > *v {
                *v + (t - *v) * rise
            } else {
                t.max(*v - mo.fall * dt)
            };
            if self.bars[b] >= self.caps[b] {
                self.caps[b] = self.bars[b];
                self.hold[b] = mo.hold;
            } else if self.hold[b] > 0.0 {
                self.hold[b] -= dt;
            } else {
                self.caps[b] = (self.caps[b] - mo.cap_fall * dt).max(0.0);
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

/// The peak meters' column at the right, its bars' width and step (D-040).
pub const METERS_W: f32 = 40.0;
pub const METER_W: f32 = 9.0;

/// The pane with D-040's look: the bars over the frequencies and the left and right peak meters at
/// the right, from the levels alone. The window draws the pane by [`view::paint_pane`] with its
/// settings' views.
#[cfg(test)]
pub fn paint(p: &mut Painter, r: Rect, lv: &Levels, skin: &Skin) {
    let settings = settings::VisSettings {
        column: settings::Column::Peaks,
        ..settings::VisSettings::default()
    };
    let out = crate::vispro::engine::Output::default();
    let readout = crate::vispro::loudness::Readout::default();
    let scene = view::Scene {
        levels: lv,
        out: &out,
        readout: &readout,
        settings: &settings,
        spectrogram: None,
        note: None,
        hover: None,
    };
    view::paint_pane(p, r, &scene, skin);
}

/// A bar standing on the baseline: its top corners rounded by up to `radius` (no more than half
/// its width or height), its foot square, as the prototype's `roundRect`.
pub(crate) fn stand(p: &mut Painter, r: Rect, radius: f32, c: Rgb, alpha: f32) {
    let rr = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let clip = p.clip(r);
    p.rbox_a(Rect::new(r.x, r.y, r.w, r.h + rr), rr, c, alpha);
    p.restore(clip);
}

#[cfg(test)]
mod tests;
