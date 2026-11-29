//! Bands of a spectrum, log-spaced, and the level of each as band power (D-142): the sum of its
//! bins' powers over the window's noise bandwidth, so a tone reads its own level in dBFS (the
//! peak of a sine) in any band that holds it, and pink noise reads flat across bands of equal
//! width in octaves. A band narrower than the window's main lobe is widened to [`MIN_SPAN`] bins
//! about its centre, so a tone in it still reads whole; neighbours that narrow then share bins.

use super::fft::HANN_ENBW;

/// The fewest bins a band spans: a Hann tone's power lies within two bins either side of it.
pub const MIN_SPAN: f32 = 4.0;

/// One band: its frequencies and the bins it takes, the first and last in part.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub lo_hz: f32,
    pub hi_hz: f32,
    /// Bins `k0..k1` (none when the band lies past half the rate).
    pub k0: usize,
    pub k1: usize,
    /// The share of the first and the last bin inside the band (1 for a whole one).
    pub w0: f32,
    pub w1: f32,
}

impl Band {
    pub fn is_empty(&self) -> bool {
        self.k1 <= self.k0
    }

    /// Where the band's middle is, on the log scale.
    #[cfg(test)]
    pub fn centre_hz(&self) -> f32 {
        (self.lo_hz * self.hi_hz).sqrt()
    }
}

/// The edge `i` of `count` bands log-spaced from `lo` to `hi`.
pub fn edge(i: usize, count: usize, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(i as f32 / count.max(1) as f32)
}

/// `count` bands from `lo` to `hi` Hz over the `n / 2 + 1` bins of an `n`-point transform at
/// `rate`. A bin `k` stands for `k ± 0.5` bins of frequency.
pub fn layout(count: usize, lo: f32, hi: f32, n: usize, rate: u32) -> Vec<Band> {
    let bins = n / 2 + 1;
    let df = rate as f32 / n.max(1) as f32;
    let sane = lo > 0.0 && hi > lo && df > 0.0 && lo.is_finite() && hi.is_finite();
    (0..count)
        .map(|b| {
            let (f0, f1) = if sane {
                (edge(b, count, lo, hi), edge(b + 1, count, lo, hi))
            } else {
                (0.0, 0.0)
            };
            let mut band = Band {
                lo_hz: f0,
                hi_hz: f1,
                k0: 0,
                k1: 0,
                w0: 0.0,
                w1: 0.0,
            };
            if !sane {
                return band;
            }
            let (mut b0, mut b1) = (f0 / df, f1 / df);
            if b1 - b0 < MIN_SPAN {
                let c = (b0 + b1) / 2.0;
                b0 = c - MIN_SPAN / 2.0;
                b1 = c + MIN_SPAN / 2.0;
            }
            // Bin k covers [k - 0.5, k + 0.5).
            let k0 = (b0 + 0.5).floor().max(0.0) as usize;
            let k1 = ((b1 + 0.5).ceil().max(0.0) as usize).min(bins);
            if k0 >= k1 {
                return band;
            }
            let share = |k: usize| {
                let (lo, hi) = (k as f32 - 0.5, k as f32 + 0.5);
                (hi.min(b1) - lo.max(b0)).clamp(0.0, 1.0)
            };
            band.k0 = k0;
            band.k1 = k1;
            band.w0 = share(k0);
            band.w1 = share(k1 - 1);
            band
        })
        .collect()
}

/// A band's power, in the square of a sine's amplitude, from the bins' powers (each the square
/// of the amplitude a sine on that bin would have: `(2|X|/Σw)²`).
pub fn band_power(power: &[f32], b: &Band) -> f32 {
    if b.is_empty() || b.k0 >= power.len() {
        return 0.0;
    }
    let k1 = b.k1.min(power.len());
    let mut sum = 0.0_f32;
    for (k, p) in power.iter().enumerate().take(k1).skip(b.k0) {
        let w = if k == b.k0 {
            b.w0
        } else if k + 1 == b.k1 {
            b.w1
        } else {
            1.0
        };
        sum += w * p;
    }
    sum / HANN_ENBW
}

/// The level in dB of a power (the square of an amplitude); [`SILENT_DB`] for nothing.
pub fn power_db(p: f32) -> f32 {
    if p > 1e-20 && p.is_finite() {
        10.0 * p.log10()
    } else {
        SILENT_DB
    }
}

/// What nothing reads.
pub const SILENT_DB: f32 = -200.0;

/// A level in dB with a tilt of `db_per_oct` about 1 kHz applied at frequency `hz`.
pub fn tilted(db: f32, hz: f32, db_per_oct: f32) -> f32 {
    if db <= SILENT_DB || hz <= 0.0 {
        return db;
    }
    db + db_per_oct * (hz / 1000.0).log2()
}

#[cfg(test)]
mod tests;
