//! True peak (ITU-R BS.1770-4 Annex 2): the largest magnitude of the signal oversampled 4 times
//! (2 at 88.2 and 96 kHz, none from 176.4 kHz), by a polyphase interpolator. The standard's
//! table is an example filter; this one is of the same kind (a windowed sinc, here 24 taps a
//! phase under a Kaiser window, β = 7), designed here: each phase's taps sum to 1 and phase 0
//! is the sample itself, so the true peak is never below the sample peak.

/// Taps of each phase: the samples either side of the point interpolated.
pub const TAPS: usize = 24;
const BETA: f64 = 7.0;

/// How many times a signal at `rate` is oversampled.
pub fn factor(rate: u32) -> usize {
    if rate < 88_200 {
        4
    } else if rate < 176_400 {
        2
    } else {
        1
    }
}

/// I₀, the modified Bessel function of the first kind, by its series.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..64 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// The interpolator's taps for `factor`: `phases[φ][m]` weighs sample `m` of the [`TAPS`] in the
/// history (oldest first) for the point φ/factor of a sample past the middle one.
pub fn design(factor: usize) -> Vec<[f32; TAPS]> {
    let half = (TAPS / 2) as f64;
    (1..factor)
        .map(|phi| {
            let frac = phi as f64 / factor as f64;
            let mut taps = [0.0_f64; TAPS];
            for (m, t) in taps.iter_mut().enumerate() {
                // Sample m sits at m - (half - 1) samples from the middle one; the point at frac.
                let x = m as f64 - (half - 1.0) - frac;
                let sinc = if x.abs() < 1e-12 {
                    1.0
                } else {
                    (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
                };
                let u = x / half;
                let w = if u.abs() >= 1.0 {
                    0.0
                } else {
                    bessel_i0(BETA * (1.0 - u * u).sqrt()) / bessel_i0(BETA)
                };
                *t = sinc * w;
            }
            let sum: f64 = taps.iter().sum();
            let mut out = [0.0_f32; TAPS];
            for (o, t) in out.iter_mut().zip(taps) {
                *o = (t / sum) as f32;
            }
            out
        })
        .collect()
}

/// One channel's true-peak follower.
#[derive(Clone)]
pub struct TruePeak {
    /// The last [`TAPS`] samples, a ring.
    hist: [f32; TAPS],
    at: usize,
}

impl Default for TruePeak {
    fn default() -> Self {
        TruePeak {
            hist: [0.0; TAPS],
            at: 0,
        }
    }
}

impl TruePeak {
    pub fn reset(&mut self) {
        *self = TruePeak::default();
    }

    /// Takes sample `x` and answers the largest magnitude among it and the points between the
    /// two samples at the history's middle (the interpolator looks `TAPS / 2` samples ahead).
    pub fn push(&mut self, x: f32, phases: &[[f32; TAPS]]) -> f32 {
        self.hist[self.at] = x;
        self.at = (self.at + 1) % TAPS;
        let mut peak = x.abs();
        for taps in phases {
            let mut acc = 0.0_f32;
            // hist[(at + m) % TAPS] is the m-th oldest.
            let (newer, older) = self.hist.split_at(self.at);
            for (v, t) in older.iter().chain(newer.iter()).zip(taps.iter()) {
                acc += v * t;
            }
            peak = peak.max(acc.abs());
        }
        peak
    }
}

#[cfg(test)]
mod tests;
