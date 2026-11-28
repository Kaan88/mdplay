//! Loudness after ITU-R BS.1770-4 and EBU R 128 (Tech 3341 for the meter, Tech 3342 for the
//! loudness range), plus true peak, PSR and DR14 (D-143).
//!
//! - **K weighting**: the standard's two stages, their coefficients for any rate from the
//!   analytic form (at 48 kHz they are the standard's table), in f64.
//! - **Channels**: weights from the channel mask: 1.0 for the front channels, 1.41 for the
//!   surrounds, the LFE left out.
//! - **Windows**: 10 ms sub-blocks, so the momentary (400 ms) and short-term (3 s) values slide
//!   100 times a second; the gating blocks are every 100 ms with 75% overlap as the standard says.
//! - **Integrated and LRA** come from histograms of fixed size: the integrated one holds each
//!   0.1 LU step's count and energy (the means are exact; only a block in the step that holds the
//!   relative gate may be gated on the wrong side), the LRA one each 0.05 LU step's count and
//!   energy (the percentiles are a step's middle).
//! - **Readouts are the measured values**, never eased.

use super::dr::Dr14;
use super::truepeak::{self, TAPS, TruePeak};

/// LUFS of a mean square energy.
pub fn lufs(energy: f64) -> Option<f64> {
    (energy > 0.0 && energy.is_finite()).then(|| -0.691 + 10.0 * energy.log10())
}

fn energy_of(l: f64) -> f64 {
    10f64.powf((l + 0.691) / 10.0)
}

/// A biquad's coefficients, a0 = 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

/// The K filter at `rate`: the high shelf (stage 1) and the high pass (stage 2), from the
/// analytic form whose constants reproduce the standard's 48 kHz table.
pub fn k_filter(rate: u32) -> [Coeffs; 2] {
    let fs = rate.max(1) as f64;
    let pi = std::f64::consts::PI;
    // Stage 1: a high shelf.
    let f0 = 1_681.974_450_955_533;
    let g = 3.999_843_853_973_347;
    let q = 0.707_175_236_955_419_6;
    let k = (pi * f0 / fs).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let s1 = Coeffs {
        b0: (vh + vb * k / q + k * k) / a0,
        b1: 2.0 * (k * k - vh) / a0,
        b2: (vh - vb * k / q + k * k) / a0,
        a1: 2.0 * (k * k - 1.0) / a0,
        a2: (1.0 - k / q + k * k) / a0,
    };
    // Stage 2: a high pass whose numerator is the table's 1, -2, 1.
    let f0 = 38.135_470_876_024_44;
    let q = 0.500_327_037_323_877_3;
    let k = (pi * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    let s2 = Coeffs {
        b0: 1.0,
        b1: -2.0,
        b2: 1.0,
        a1: 2.0 * (k * k - 1.0) / a0,
        a2: (1.0 - k / q + k * k) / a0,
    };
    [s1, s2]
}

/// A biquad's state (direct form I).
#[derive(Clone, Copy, Default)]
struct Biquad {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    #[inline]
    fn run(&mut self, c: &Coeffs, x: f64) -> f64 {
        let y = c.b0 * x + c.b1 * self.x1 + c.b2 * self.x2 - c.a1 * self.y1 - c.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// foobar2000's channel bits (`audio_chunk::channel_*`).
pub mod mask {
    pub const FRONT_LEFT: u32 = 1 << 0;
    pub const FRONT_RIGHT: u32 = 1 << 1;
    pub const FRONT_CENTER: u32 = 1 << 2;
    pub const LFE: u32 = 1 << 3;
    pub const BACK_LEFT: u32 = 1 << 4;
    pub const BACK_RIGHT: u32 = 1 << 5;
    pub const SIDE_LEFT: u32 = 1 << 9;
    pub const SIDE_RIGHT: u32 = 1 << 10;
    pub const STEREO: u32 = FRONT_LEFT | FRONT_RIGHT;
}

/// Each channel's weight for `channels` in the order of `mask`'s bits: 1.41 for the surrounds
/// (back and side left and right), 0 for the LFE, 1 for every other. A mask that does not name
/// `channels` channels weighs each 1, as BS.1770 does mono and stereo.
pub fn weights(channels: usize, chmask: u32) -> Vec<f64> {
    if chmask.count_ones() as usize != channels {
        return vec![1.0; channels];
    }
    (0..32)
        .map(|b| 1u32 << b)
        .filter(|bit| chmask & bit != 0)
        .map(|bit| match bit {
            mask::LFE => 0.0,
            mask::BACK_LEFT | mask::BACK_RIGHT | mask::SIDE_LEFT | mask::SIDE_RIGHT => 1.41,
            _ => 1.0,
        })
        .collect()
}

/// What the meter reads now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Readout {
    /// LUFS over the last 400 ms; none until 400 ms are measured.
    pub momentary: Option<f64>,
    /// LUFS over the last 3 s; none until 3 s are measured.
    pub short_term: Option<f64>,
    /// Gated LUFS over what was measured of the track.
    pub integrated: Option<f64>,
    /// LU, EBU Tech 3342.
    pub lra: Option<f64>,
    pub momentary_max: Option<f64>,
    pub short_term_max: Option<f64>,
    /// dBTP, the track's largest.
    pub true_peak_max: Option<f64>,
    /// Peak to short-term loudness ratio: the largest true peak of the last 3 s less S.
    pub psr: Option<f64>,
    pub dr14: Option<f64>,
    /// Part of the track was not measured (a seek, a gap, measured from its middle).
    pub partial: bool,
    /// Seconds measured.
    pub seconds: f64,
}

const SUBS_M: usize = 40;
const SUBS_S: usize = 300;
const GATE_ABS: f64 = -70.0;

/// A histogram of loudness values: each step's count and summed energy.
#[derive(Clone)]
struct Hist {
    step: f64,
    count: Vec<u32>,
    energy: Vec<f64>,
    n: u64,
    sum: f64,
}

impl Hist {
    const LO: f64 = GATE_ABS;
    const HI: f64 = 10.0;

    fn new(step: f64) -> Hist {
        let steps = ((Self::HI - Self::LO) / step).ceil() as usize;
        Hist {
            step,
            count: vec![0; steps],
            energy: vec![0.0; steps],
            n: 0,
            sum: 0.0,
        }
    }

    fn clear(&mut self) {
        self.count.iter_mut().for_each(|c| *c = 0);
        self.energy.iter_mut().for_each(|e| *e = 0.0);
        self.n = 0;
        self.sum = 0.0;
    }

    /// Adds a value of `energy`; one at or under the absolute gate is not kept.
    fn add(&mut self, energy: f64) {
        let Some(l) = lufs(energy) else { return };
        if l <= GATE_ABS {
            return;
        }
        let i = (((l - Self::LO) / self.step).floor() as usize).min(self.count.len() - 1);
        self.count[i] += 1;
        self.energy[i] += energy;
        self.n += 1;
        self.sum += energy;
    }

    fn mid(&self, i: usize) -> f64 {
        Self::LO + (i as f64 + 0.5) * self.step
    }

    /// The first step whose values are all above `gate` (a step holding it is taken when its
    /// middle is above it).
    fn from(&self, gate: f64) -> usize {
        (0..self.count.len())
            .find(|i| self.mid(*i) > gate)
            .unwrap_or(self.count.len())
    }

    /// The gated mean: the absolute gate, then `rel` LU under the mean of what passed it.
    fn gated(&self, rel: f64) -> Option<(usize, u64, f64)> {
        if self.n == 0 {
            return None;
        }
        let gate = lufs(self.sum / self.n as f64)? + rel;
        let from = self.from(gate);
        let n: u64 = self.count[from..].iter().map(|c| *c as u64).sum();
        let e: f64 = self.energy[from..].iter().sum();
        (n > 0).then_some((from, n, e))
    }

    fn integrated(&self) -> Option<f64> {
        let (_, n, e) = self.gated(-10.0)?;
        lufs(e / n as f64)
    }

    /// EBU Tech 3342: the 10th to the 95th percentile of the values above the gate 20 LU under
    /// their mean.
    fn range(&self) -> Option<f64> {
        let (from, n, _) = self.gated(-20.0)?;
        let at = |p: f64| {
            let rank = (p * (n - 1) as f64).round() as u64;
            let mut seen = 0u64;
            for i in from..self.count.len() {
                seen += self.count[i] as u64;
                if seen > rank {
                    return self.mid(i);
                }
            }
            self.mid(self.count.len() - 1)
        };
        Some((at(0.95) - at(0.10)).max(0.0))
    }
}

/// The meter: fed interleaved frames, it reads what [`Readout`] holds.
pub struct Meter {
    rate: u32,
    channels: usize,
    weights: Vec<f64>,
    k: [Coeffs; 2],
    filters: Vec<[Biquad; 2]>,
    phases: Vec<[f32; TAPS]>,
    peaks: Vec<TruePeak>,
    /// Frames since the windows started (the last reset or discontinuity).
    frames: u64,
    /// The current sub-block's weighted energy sum, its frames, its largest true peak.
    sub_e: f64,
    sub_n: u32,
    sub_tp: f32,
    /// Where the current sub-block ends (frames since the windows started).
    sub_end: u64,
    subs_done: u64,
    /// The last 300 sub-blocks: energy sum, frames, true peak.
    ring: Vec<(f64, u32, f32)>,
    ring_at: usize,
    integrated: Hist,
    lra: Hist,
    m_max: Option<f64>,
    s_max: Option<f64>,
    tp_max: f32,
    dr: Dr14,
    partial: bool,
    measured: u64,
    momentary: Option<f64>,
    short_term: Option<f64>,
    tp_window: f32,
}

impl Default for Meter {
    fn default() -> Self {
        Meter::new(48_000, 2, mask::STEREO)
    }
}

impl Meter {
    pub fn new(rate: u32, channels: usize, chmask: u32) -> Meter {
        let channels = channels.max(1);
        let rate = rate.max(1);
        Meter {
            rate,
            channels,
            weights: weights(channels, chmask),
            k: k_filter(rate),
            filters: vec![[Biquad::default(); 2]; channels],
            phases: truepeak::design(truepeak::factor(rate)),
            peaks: vec![TruePeak::default(); channels],
            frames: 0,
            sub_e: 0.0,
            sub_n: 0,
            sub_tp: 0.0,
            sub_end: Self::boundary(rate, 1),
            subs_done: 0,
            ring: vec![(0.0, 0, 0.0); SUBS_S],
            ring_at: 0,
            integrated: Hist::new(0.1),
            lra: Hist::new(0.05),
            m_max: None,
            s_max: None,
            tp_max: 0.0,
            dr: Dr14::new(rate, channels),
            partial: false,
            measured: 0,
            momentary: None,
            short_term: None,
            tp_window: 0.0,
        }
    }

    /// Where sub-block `j` ends, in frames: j·rate/100, rounded, so 10 ms blocks at any rate.
    fn boundary(rate: u32, j: u64) -> u64 {
        (j * rate as u64 + 50) / 100
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// A new track: everything starts again (the format stays).
    pub fn new_track(&mut self, chmask: u32) {
        *self = Meter::new(self.rate, self.channels, chmask);
    }

    /// The audio jumps (a seek, a gap): the windows start again and the track's figures are
    /// marked partial; the filters keep their state.
    pub fn discontinuity(&mut self) {
        self.partial = true;
        self.restart_windows();
    }

    /// Marks the track's figures partial (it was not measured from its start).
    pub fn mark_partial(&mut self) {
        self.partial = true;
    }

    fn restart_windows(&mut self) {
        self.frames = 0;
        self.sub_e = 0.0;
        self.sub_n = 0;
        self.sub_tp = 0.0;
        self.sub_end = Self::boundary(self.rate, 1);
        self.subs_done = 0;
        self.ring.iter_mut().for_each(|s| *s = (0.0, 0, 0.0));
        self.ring_at = 0;
        self.momentary = None;
        self.short_term = None;
        self.tp_window = 0.0;
    }

    /// Interleaved frames of [`channels`](Self::channels) samples; a sample that is not a
    /// number counts as silence. A partial frame at the end is dropped.
    pub fn push(&mut self, samples: &[f32]) {
        let ch = self.channels;
        for frame in samples.chunks_exact(ch) {
            let mut e = 0.0;
            for (c, x) in frame.iter().enumerate() {
                let x = if x.is_finite() { *x } else { 0.0 };
                let f = &mut self.filters[c];
                let shelf = f[0].run(&self.k[0], x as f64);
                let y = f[1].run(&self.k[1], shelf);
                e += self.weights[c] * y * y;
                let tp = self.peaks[c].push(x, &self.phases);
                if tp > self.sub_tp {
                    self.sub_tp = tp;
                }
            }
            self.dr.push(frame);
            self.sub_e += e;
            self.sub_n += 1;
            self.frames += 1;
            self.measured += 1;
            if self.frames >= self.sub_end {
                self.end_sub();
            }
        }
    }

    fn end_sub(&mut self) {
        self.ring[self.ring_at] = (self.sub_e, self.sub_n, self.sub_tp);
        self.ring_at = (self.ring_at + 1) % SUBS_S;
        self.tp_max = self.tp_max.max(self.sub_tp);
        self.subs_done += 1;
        self.sub_e = 0.0;
        self.sub_n = 0;
        self.sub_tp = 0.0;
        self.sub_end = Self::boundary(self.rate, self.subs_done + 1);
        let last = |n: usize| {
            let (mut e, mut f) = (0.0, 0u64);
            for i in 0..n {
                let s = self.ring[(self.ring_at + SUBS_S - 1 - i) % SUBS_S];
                e += s.0;
                f += s.1 as u64;
            }
            if f > 0 { e / f as f64 } else { 0.0 }
        };
        let done = self.subs_done;
        if done >= SUBS_M as u64 {
            let m = last(SUBS_M);
            self.momentary = lufs(m);
            if let Some(l) = self.momentary {
                self.m_max = Some(self.m_max.map_or(l, |x: f64| x.max(l)));
            }
            // A gating block every 100 ms (75% overlap).
            if done.is_multiple_of(10) {
                self.integrated.add(m);
            }
        }
        let filled = (done as usize).min(SUBS_S);
        self.tp_window = (0..filled)
            .map(|i| self.ring[(self.ring_at + SUBS_S - 1 - i) % SUBS_S].2)
            .fold(0.0, f32::max);
        if done >= SUBS_S as u64 {
            let s = last(SUBS_S);
            self.short_term = lufs(s);
            if let Some(l) = self.short_term {
                self.s_max = Some(self.s_max.map_or(l, |x: f64| x.max(l)));
            }
            if done.is_multiple_of(10) {
                self.lra.add(s);
            }
        }
    }

    pub fn readout(&self) -> Readout {
        let db = |v: f32| (v > 0.0).then(|| 20.0 * (v as f64).log10());
        let tp_window = db(self.tp_window);
        Readout {
            momentary: self.momentary,
            short_term: self.short_term,
            integrated: self.integrated.integrated(),
            lra: self.lra.range(),
            momentary_max: self.m_max,
            short_term_max: self.s_max,
            true_peak_max: db(self.tp_max.max(self.sub_tp)),
            psr: match (tp_window, self.short_term) {
                (Some(p), Some(s)) => Some(p - s),
                _ => None,
            },
            dr14: self.dr.value(),
            partial: self.partial,
            seconds: self.measured as f64 / self.rate as f64,
        }
    }

    /// Clears the whole-track figures (integrated, LRA, maxima, DR14) but not the windows.
    pub fn clear_track_figures(&mut self) {
        self.integrated.clear();
        self.lra.clear();
        self.m_max = None;
        self.s_max = None;
        self.tp_max = 0.0;
        self.dr = Dr14::new(self.rate, self.channels);
        self.partial = false;
        self.measured = 0;
    }
}

/// The energy of a loudness, for tests and for drawing a target line.
pub fn energy(l: f64) -> f64 {
    energy_of(l)
}

#[cfg(test)]
mod tests;
