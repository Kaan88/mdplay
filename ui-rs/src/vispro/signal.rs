//! Test signals, made as EBU Tech 3341 and 3342 describe theirs: sines at a level in dBFS (the
//! sine's peak), sequences of them, noise. Tests and shots only.

use std::f64::consts::PI;

pub fn amp(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// `secs` of a sine of `hz` at `db` dBFS (its peak), the same in each of `channels`, starting
/// at `phase` radians, interleaved.
pub fn sine_at(rate: u32, secs: f64, hz: f64, db: f64, channels: usize, phase: f64) -> Vec<f32> {
    let n = (secs * rate as f64).round() as usize;
    let a = amp(db);
    let mut out = Vec::with_capacity(n * channels);
    for j in 0..n {
        let v = (a * (2.0 * PI * hz * j as f64 / rate as f64 + phase).sin()) as f32;
        out.extend(std::iter::repeat_n(v, channels));
    }
    out
}

pub fn sine(rate: u32, secs: f64, hz: f64, db: f64, channels: usize) -> Vec<f32> {
    sine_at(rate, secs, hz, db, channels, 0.0)
}

/// A sequence of `(seconds, dBFS)` pieces of one sine, its phase continuous.
pub fn sequence(rate: u32, hz: f64, pieces: &[(f64, f64)], channels: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut j = 0usize;
    for (secs, db) in pieces {
        let n = (secs * rate as f64).round() as usize;
        let a = amp(*db);
        for _ in 0..n {
            let v = (a * (2.0 * PI * hz * j as f64 / rate as f64).sin()) as f32;
            out.extend(std::iter::repeat_n(v, channels));
            j += 1;
        }
    }
    out
}

/// Each channel its own sine level (dBFS), one frequency: the 5-channel case.
pub fn sine_channels(rate: u32, secs: f64, hz: f64, dbs: &[f64]) -> Vec<f32> {
    let n = (secs * rate as f64).round() as usize;
    let mut out = Vec::with_capacity(n * dbs.len());
    for j in 0..n {
        let s = (2.0 * PI * hz * j as f64 / rate as f64).sin();
        for db in dbs {
            out.push((amp(*db) * s) as f32);
        }
    }
    out
}

/// A repeatable white noise source, uniform in -1..1.
pub struct Noise(u64);

impl Noise {
    pub fn new(seed: u64) -> Noise {
        Noise(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// White noise at `scale`, each channel its own.
pub fn white(rate: u32, secs: f64, channels: usize, scale: f64, seed: u64) -> Vec<f32> {
    let n = (secs * rate as f64).round() as usize * channels;
    let mut g = Noise::new(seed);
    (0..n).map(|_| (g.next() * scale) as f32).collect()
}

/// Pink noise (Paul Kellet's refined filter of white noise, made for 44.1 kHz; within a fraction
/// of a dB of -3 dB an octave from about 10 Hz), each channel its own.
pub fn pink(rate: u32, secs: f64, channels: usize, scale: f64, seed: u64) -> Vec<f32> {
    let n = (secs * rate as f64).round() as usize;
    let mut gens: Vec<(Noise, [f64; 7])> = (0..channels)
        .map(|c| (Noise::new(seed + c as u64 * 7919), [0.0; 7]))
        .collect();
    let mut out = Vec::with_capacity(n * channels);
    for _ in 0..n {
        for (g, b) in gens.iter_mut() {
            let w = g.next();
            b[0] = 0.99886 * b[0] + w * 0.055_517_9;
            b[1] = 0.99332 * b[1] + w * 0.075_075_9;
            b[2] = 0.96900 * b[2] + w * 0.153_852_0;
            b[3] = 0.86650 * b[3] + w * 0.310_485_6;
            b[4] = 0.55000 * b[4] + w * 0.532_952_2;
            b[5] = -0.7616 * b[5] - w * 0.016_898_0;
            let p = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362;
            b[6] = w * 0.115_926;
            out.push((p * scale * 0.11) as f32);
        }
    }
    out
}
