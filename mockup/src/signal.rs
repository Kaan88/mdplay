//! Made-up audio for the meters, the spectrum and the waveform (written by the DeepSeek job).
//!
//! There is no audio engine here: everything is a deterministic function of the time into the
//! track and a per-track `seed`. All of it is `std` only, cheap, and no input can make it panic.

// `f32::clamp` passes a NaN straight through; `max`/`min` read NaN as the bound, so the two
// range helpers below must stay as they are.
#![allow(clippy::manual_clamp)]

/// Samples per second that [`bins`] assumes when it places a bin at a frequency.
pub const SAMPLE_RATE: f32 = 44100.0;

/// Size of the transform [`bins`] describes; it has `FFT_SIZE / 2 + 1` bins.
pub const FFT_SIZE: usize = 2048;

const TAU: f64 = std::f64::consts::TAU;

/// Bass roots in 60..250 Hz, one per bar.
const BASS: [f64; 6] = [65.41, 73.42, 82.41, 98.0, 110.0, 130.81];
/// Chord roots in 300 Hz..3 kHz, one per two bars.
const CHORDS: [f64; 4] = [523.25, 392.0, 440.0, 349.23];
/// Semitones of the three chord tones above the chord root.
const CHORD_SHAPE: [f64; 3] = [0.0, 4.0, 7.0];
/// Loudness over the track as (position 0..1, level) knots: quiet ends, a breakdown in the middle.
const KNOTS: [(f64, f64); 8] = [
    (0.00, 0.06),
    (0.08, 0.50),
    (0.33, 0.62),
    (0.50, 0.88),
    (0.60, 0.20),
    (0.70, 0.20),
    (0.78, 0.95),
    (1.00, 0.05),
];

/// An integer avalanche hash: a small, well-spread pseudo-random `u32` from two `u32`s.
fn hash(a: u32, b: u32) -> u32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

/// A pseudo-random value in `0..1` from two integers.
fn rnd(a: u32, b: u32) -> f32 {
    (hash(a, b) >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Smoothly interpolated value noise in `0..1`, so per-frame movement wanders instead of hissing.
fn value_noise(seed: u32, key: u32, x: f64) -> f32 {
    let x = x.max(0.0).min(1e9);
    let f = (x - x.floor()) as f32;
    let s = f * f * (3.0 - 2.0 * f);
    let k = seed ^ key.wrapping_mul(0x9E37_79B9);
    let i = x.floor() as u32;
    let a = rnd(k, i);
    a + (rnd(k, i.wrapping_add(1)) - a) * s
}

/// Time as the module uses it: finite, and not before the start of the track.
fn secs(t: f64) -> f64 {
    if t.is_finite() { t.max(0.0) } else { 0.0 }
}

/// A value forced into `0..=1`; `max`/`min` read NaN as the bound, so this cannot yield NaN.
fn unit(v: f32) -> f32 {
    v.max(0.0).min(1.0)
}

/// A value forced into `-1..=1`; `max`/`min` read NaN as the bound, so this cannot yield NaN.
fn signed(v: f32) -> f32 {
    v.max(-1.0).min(1.0)
}

/// Tempo of the fake track, 118..128 BPM, chosen by the seed.
fn bpm(seed: u32) -> f64 {
    118.0 + 10.0 * rnd(seed, 0x5EED) as f64
}

/// Where `t` sits in the beat grid: the fraction through this beat, its bar and its beat in the bar.
fn grid(t: f64, seed: u32) -> (f64, u32, u32) {
    let p = (secs(t) * bpm(seed) / 60.0).min(1e12);
    let beat = p.floor() as u32;
    (p - p.floor(), beat / 4, beat % 4)
}

/// Kick pulse: full on the beat, gone within it; beats 0 and 2 of the bar are the strong ones.
fn kick_env(frac: f64, beat_in_bar: u32) -> f32 {
    let strength = if beat_in_bar.is_multiple_of(2) {
        1.0
    } else {
        0.55
    };
    strength * (0.15 + 0.85 * (-(frac * 6.5)).exp() as f32)
}

/// Hi-hat burst straddling the off-beat.
fn hat_env(frac: f64) -> f32 {
    let x = (frac - 0.5) * 9.0;
    (-(x * x)).exp() as f32
}

/// A Gaussian bump `oct` octaves wide around `hz`, read at log-frequency `lf`.
fn peak_at(lf: f64, hz: f64, oct: f64) -> f64 {
    let d = (lf - hz.max(1.0).ln()) / oct;
    (-0.5 * d * d).exp()
}

/// Magnitudes of the `FFT_SIZE / 2 + 1` linear frequency bins (bin `i` is at
/// `i * SAMPLE_RATE / FFT_SIZE` Hz) at `t` seconds into a track. Linear scale: 1.0 is full scale
/// (0 dB), 0.0 is silence. `seed` varies the character per track.
pub fn bins(t: f64, seed: u32) -> Vec<f32> {
    let (frac, bar, beat_in_bar) = grid(t, seed);
    let now = secs(t);
    let kick = kick_env(frac, beat_in_bar) as f64;
    let bass_env = 0.55 + 0.45 * (-(frac * 3.0)).exp();
    let hat_gain = 0.20 * hat_env(frac) as f64 * (0.6 + 0.4 * rnd(seed ^ 0xA17, bar) as f64);
    let root = BASS[(bar as usize) % BASS.len()];
    let chord_root = CHORDS[((bar / 2) as usize) % CHORDS.len()];
    (0..FFT_SIZE / 2 + 1)
        .map(|i| {
            let f = i as f64 * SAMPLE_RATE as f64 / FFT_SIZE as f64;
            let lf = f.max(20.0).ln();
            // A pink floor (about -3 dB per octave) with a gentle roll-off above 12 kHz.
            let mut v =
                0.02 * (1000.0 / f.max(20.0)).sqrt() / (1.0 + (f - 12000.0).max(0.0) / 7000.0);
            // The kick.
            v += 0.46 * kick * (0.9 + 0.2 * rnd(seed, bar) as f64) * peak_at(lf, 62.0, 0.55);
            // This bar's bass note and harmonics, kept inside 60..250 Hz.
            let mut h = 1.0;
            let mut amp = 0.28 * bass_env;
            while h <= 3.0 && root * h <= 250.0 {
                v += amp * peak_at(lf, root * h, 0.22);
                h += 1.0;
                amp *= 0.45;
            }
            // Chords, a new one every two bars, with faint octaves up to about 3 kHz.
            for (k, semi) in CHORD_SHAPE.iter().enumerate() {
                let detune = 1.0 + 0.5 * rnd(seed ^ k as u32, bar / 2) as f64;
                let hz = chord_root * 2.0f64.powf(*semi / 12.0) * detune;
                let gain = 0.11 * (0.7 + 0.6 * rnd(seed ^ 0x3C00 ^ k as u32, bar) as f64);
                v += gain * peak_at(lf, hz, 0.30);
                v += 0.5 * gain * peak_at(lf, hz * 2.0, 0.30);
                if hz * 4.0 <= 3000.0 {
                    v += 0.22 * gain * peak_at(lf, hz * 4.0, 0.30);
                }
            }
            // Hi-hats, up where they live.
            v += hat_gain * peak_at(lf, 8600.0, 0.75);
            let shim = 0.86 + 0.28 * value_noise(seed ^ 0x51ED, i as u32, now * 5.0) as f64;
            unit((v * shim) as f32)
        })
        .collect()
}

/// Left and right peak levels, linear `0..=1`, at `t` seconds into a track.
pub fn peaks(t: f64, seed: u32) -> (f32, f32) {
    let (frac, bar, beat_in_bar) = grid(t, seed);
    let kick = kick_env(frac, beat_in_bar);
    let hat = hat_env(frac);
    let base = 0.30 + 0.10 * value_noise(seed, 0x77, secs(t) * 2.0);
    let mut l = (base + 0.42 * kick + 0.05 * hat) * (0.97 + 0.06 * rnd(seed ^ 0x11, bar));
    let mut r = (base + 0.40 * kick + 0.06 * hat) * (0.97 + 0.06 * rnd(seed ^ 0x22, bar));
    // Now and then a bar clips, so there is something for a clip indicator to show.
    if kick > 0.55 && rnd(seed ^ 0xBEEF, bar) < 0.10 {
        let top = 0.97 + 0.03 * rnd(seed ^ 0x33, bar);
        l = l.max(top);
        r = r.max(top * 0.995);
    }
    (unit(l), unit(r))
}

/// The loudness shape of a whole track, from [`KNOTS`], linearly between them.
fn track_env(p: f64) -> f32 {
    let p = p.max(0.0).min(1.0);
    let mut out = 0.0;
    for (a, b) in KNOTS.iter().zip(KNOTS.iter().skip(1)) {
        if p >= a.0 && p <= b.0 {
            let w = if b.0 > a.0 {
                (p - a.0) / (b.0 - a.0)
            } else {
                0.0
            };
            out = a.1 + (b.1 - a.1) * w;
        }
    }
    out as f32
}

/// A mono overview of a whole track for drawing its waveform: `secs` seconds at `rate` samples a
/// second (rate is small, e.g. 100..400), each sample in `-1..=1`. Capped at 2_000_000 samples.
pub fn overview(secs: u32, rate: u32, seed: u32) -> Vec<f32> {
    if rate == 0 || secs == 0 {
        return Vec::new();
    }
    let total = ((secs as u64) * (rate as u64)).min(2_000_000) as usize;
    let tempo = bpm(seed);
    let dur = secs as f64;
    let tone_hz = 90.0 + 60.0 * rnd(seed, 0x1234) as f64;
    (0..total)
        .map(|i| {
            let t = i as f64 / rate as f64;
            let frac = t * tempo / 60.0;
            let pulse = (0.55 + 0.45 * (-((frac - frac.floor()) * 7.0)).exp()) as f32;
            let noise = rnd(seed ^ 0x5F5, i as u32) * 2.0 - 1.0;
            let tone = (TAU * tone_hz * t).sin() as f32;
            signed(track_env(t / dur) * pulse * (0.55 * noise + 0.45 * tone))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPREAD: [f64; 10] = [
        f64::NEG_INFINITY,
        -5.0,
        0.0,
        0.37,
        1.0,
        7.5,
        1e12,
        1e300,
        f64::NAN,
        f64::INFINITY,
    ];

    #[test]
    fn lengths_are_right() {
        assert_eq!(bins(1.0, 3).len(), FFT_SIZE / 2 + 1);
        assert_eq!(overview(10, 100, 3).len(), 1000);
        assert_eq!(overview(10, 400, 3).len(), 4000);
        assert!(overview(10, 0, 3).is_empty());
        assert!(overview(0, 100, 3).is_empty());
    }

    #[test]
    fn values_are_sane_everywhere() {
        // `contains` is false for NaN and for either infinity, so this covers finiteness too.
        let ok = |v: f32| (-1.0..=1.0).contains(&v);
        for seed in [0, 1, 7, 0xDEAD_BEEF, u32::MAX] {
            for t in SPREAD {
                let b = bins(t, seed);
                assert_eq!(b.len(), FFT_SIZE / 2 + 1);
                assert!(b.iter().all(|v| (0.0..=1.0).contains(v)), "bin at {t}");
                let (l, r) = peaks(t, seed);
                assert!(ok(l) && ok(r), "{l}, {r} at {t}");
            }
            assert!(overview(3, 200, seed).iter().all(|v| ok(*v)));
        }
    }

    #[test]
    fn overview_respects_the_cap() {
        for (secs, rate) in [(u32::MAX, 400), (u32::MAX, u32::MAX), (100_000, 500)] {
            let o = overview(secs, rate, 1);
            assert_eq!(o.len(), 2_000_000);
            assert!(o.iter().all(|v| (-1.0..=1.0).contains(v)));
        }
    }

    #[test]
    fn same_inputs_same_output() {
        assert_eq!(bins(3.5, 9), bins(3.5, 9));
        assert_eq!(peaks(3.5, 9), peaks(3.5, 9));
        assert_eq!(overview(2, 100, 4), overview(2, 100, 4));
        assert_ne!(bins(3.5, 9), bins(3.5, 10));
        assert_ne!(bins(3.5, 9), bins(3.6, 9));
        assert_ne!(peaks(3.5, 9), peaks(3.5, 10));
    }

    #[test]
    fn spectrum_has_a_shape() {
        let on_beat = bins(0.0, 5);
        let max = on_beat.iter().fold(0.0f32, |m, v| m.max(*v));
        assert!((0.45..=0.95).contains(&max), "loudest bin {max}");
        assert!(
            on_beat[FFT_SIZE / 2] < 0.05,
            "Nyquist bin {}",
            on_beat[FFT_SIZE / 2]
        );
        let later = bins(0.25, 5);
        assert!(later.iter().all(|v| *v < 0.9));
        assert_ne!(on_beat, later);
    }

    #[test]
    fn peaks_pulse_and_occasionally_clip() {
        let mut hot = 0.0f32;
        let mut in_band = 0usize;
        let frames = 200 * 60;
        for i in 0..frames {
            let (l, r) = peaks(i as f64 / 60.0, 1);
            hot = hot.max(l).max(r);
            if (0.28..=0.88).contains(&l) && (0.28..=0.88).contains(&r) {
                in_band += 1;
            }
        }
        assert!(hot >= 0.95, "never clipped: {hot}");
        assert!(
            in_band * 5 > frames * 4,
            "only {in_band} of {frames} in band"
        );
    }
}
