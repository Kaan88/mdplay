//! Audio processing between the decoder and the output: graphic equalizer and a sample tap for the
//! visualizer.
use rodio::source::SeekError;
use rodio::Source;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Equalizer band centres in Hz (ISO octave bands).
pub const EQ_FREQS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const EQ_RANGE_DB: f32 = 12.0;
const EQ_Q: f32 = 1.41;
const TAP_LEN: usize = 4096;

pub const PRESETS: [(&str, [f32; 10]); 9] = [
    ("Flat", [0.0; 10]),
    ("Rock", [4.0, 3.0, 2.0, 0.0, -1.0, -1.0, 1.0, 2.5, 3.5, 4.0]),
    ("Pop", [-1.0, 1.0, 3.0, 4.0, 3.0, 0.0, -1.0, -1.0, 0.0, 1.0]),
    ("Jazz", [3.0, 2.0, 1.0, 2.0, -1.5, -1.5, 0.0, 1.5, 3.0, 3.5]),
    ("Classical", [4.0, 3.0, 2.0, 1.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0]),
    ("Bass boost", [7.0, 6.0, 4.5, 2.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 2.0, 4.0, 5.5, 6.5]),
    ("Vocal", [-2.0, -2.0, -1.0, 1.0, 3.5, 3.5, 2.5, 1.0, 0.0, -1.0]),
    ("Loudness", [5.0, 4.0, 2.0, 0.0, -1.0, 0.0, 0.0, 1.0, 3.0, 4.5]),
];

fn f2u(v: f32) -> u32 { v.to_bits() }
fn u2f(v: u32) -> f32 { f32::from_bits(v) }

/// Settings shared between the window and the audio thread.
pub struct DspShared {
    gains: [AtomicU32; 10],
    preamp: AtomicU32,
    pub enabled: AtomicBool,
    version: AtomicU32,
    tap: Mutex<VecDeque<f32>>,
    side: Mutex<VecDeque<f32>>,
    pub rate: AtomicU32,
}

impl DspShared {
    pub fn new() -> Arc<Self> {
        Arc::new(DspShared {
            gains: Default::default(),
            preamp: AtomicU32::new(f2u(0.0)),
            enabled: AtomicBool::new(false),
            version: AtomicU32::new(1),
            tap: Mutex::new(VecDeque::with_capacity(TAP_LEN)),
            side: Mutex::new(VecDeque::with_capacity(TAP_LEN)),
            rate: AtomicU32::new(44100),
        })
    }
    pub fn set_gain(&self, band: usize, db: f32) {
        if band < 10 { self.gains[band].store(f2u(db.clamp(-EQ_RANGE_DB, EQ_RANGE_DB)), Ordering::Relaxed); self.bump(); }
    }
    pub fn gain(&self, band: usize) -> f32 { u2f(self.gains[band].load(Ordering::Relaxed)) }
    pub fn gains(&self) -> [f32; 10] { std::array::from_fn(|i| self.gain(i)) }
    pub fn set_preamp(&self, db: f32) { self.preamp.store(f2u(db.clamp(-EQ_RANGE_DB, EQ_RANGE_DB)), Ordering::Relaxed); self.bump(); }
    pub fn preamp(&self) -> f32 { u2f(self.preamp.load(Ordering::Relaxed)) }
    pub fn set_enabled(&self, on: bool) { self.enabled.store(on, Ordering::Relaxed); self.bump(); }
    fn bump(&self) { self.version.fetch_add(1, Ordering::Relaxed); }

    /// The most recent mono samples (oldest first).
    pub fn recent(&self, n: usize) -> Vec<f32> {
        let t = self.tap.lock().unwrap();
        let skip = t.len().saturating_sub(n);
        t.iter().skip(skip).copied().collect()
    }
    pub fn clear_tap(&self) { self.tap.lock().unwrap().clear(); self.side.lock().unwrap().clear(); }
    /// Latest side (L-R)/2 samples; empty for mono sources.
    pub fn recent_side(&self, n: usize) -> Vec<f32> {
        let t = self.side.lock().unwrap();
        let skip = t.len().saturating_sub(n);
        t.iter().skip(skip).copied().collect()
    }
}

/// RBJ peaking biquad.
#[derive(Clone, Copy, Default)]
struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, z1: f32, z2: f32 }

impl Biquad {
    fn peaking(rate: f32, freq: f32, db: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let w = 2.0 * std::f32::consts::PI * freq.min(rate * 0.45) / rate;
        let alpha = w.sin() / (2.0 * EQ_Q);
        let cw = w.cos();
        let a0 = 1.0 + alpha / a;
        Biquad {
            b0: (1.0 + alpha * a) / a0, b1: -2.0 * cw / a0, b2: (1.0 - alpha * a) / a0,
            a1: -2.0 * cw / a0, a2: (1.0 - alpha / a) / a0, z1: 0.0, z2: 0.0,
        }
    }
    fn set_coeffs(&mut self, o: &Biquad) { self.b0 = o.b0; self.b1 = o.b1; self.b2 = o.b2; self.a1 = o.a1; self.a2 = o.a2; }
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

pub struct Dsp<S: Source<Item = f32>> {
    src: S,
    shared: Arc<DspShared>,
    ch: usize,
    rate: u32,
    filters: Vec<[Biquad; 10]>,
    active: [bool; 10],
    pre: f32,
    on: bool,
    ver: u32,
    pos: usize,
    tap_buf: Vec<f32>,
    mono: f32,
    sidev: f32,
    side_buf: Vec<f32>,
}

impl<S: Source<Item = f32>> Dsp<S> {
    pub fn new(src: S, shared: Arc<DspShared>) -> Self {
        let ch = src.channels().max(1) as usize;
        let rate = src.sample_rate();
        shared.rate.store(rate, Ordering::Relaxed);
        shared.clear_tap();
        let mut d = Dsp { src, shared, ch, rate, filters: vec![[Biquad::default(); 10]; ch], active: [false; 10], pre: 1.0, on: false, ver: 0, pos: 0, tap_buf: Vec::with_capacity(1024), mono: 0.0, sidev: 0.0, side_buf: Vec::with_capacity(1024) };
        d.refresh();
        d
    }

    fn refresh(&mut self) {
        self.ver = self.shared.version.load(Ordering::Relaxed);
        self.on = self.shared.enabled.load(Ordering::Relaxed);
        self.pre = 10f32.powf(self.shared.preamp() / 20.0);
        for b in 0..10 {
            let db = self.shared.gain(b);
            self.active[b] = db.abs() > 0.01;
            let q = Biquad::peaking(self.rate as f32, EQ_FREQS[b], db);
            for c in self.filters.iter_mut() { c[b].set_coeffs(&q); }
        }
    }

    fn flush_tap(&mut self) {
        let mut t = self.shared.tap.lock().unwrap();
        for &s in &self.tap_buf { if t.len() >= TAP_LEN { t.pop_front(); } t.push_back(s); }
        self.tap_buf.clear();
        drop(t);
        let mut t = self.shared.side.lock().unwrap();
        for &s in &self.side_buf { if t.len() >= TAP_LEN { t.pop_front(); } t.push_back(s); }
        self.side_buf.clear();
    }
}

impl<S: Source<Item = f32>> Iterator for Dsp<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let x = self.src.next()?;
        let c = self.pos % self.ch;
        if c == 0 && self.pos % (1024 * self.ch) == 0 && self.shared.version.load(Ordering::Relaxed) != self.ver { self.refresh(); }
        self.pos = self.pos.wrapping_add(1);
        let y = if self.on {
            let mut v = x * self.pre;
            for b in 0..10 { if self.active[b] { v = self.filters[c][b].run(v); } }
            v.clamp(-1.0, 1.0)
        } else { x };
        self.mono += y;
        if c == 0 { self.sidev += y * 0.5; } else if c == 1 { self.sidev -= y * 0.5; }
        if c + 1 == self.ch {
            self.tap_buf.push(self.mono / self.ch as f32);
            self.mono = 0.0;
            if self.ch >= 2 { self.side_buf.push(self.sidev); }
            self.sidev = 0.0;
            if self.tap_buf.len() >= 512 { self.flush_tap(); }
        }
        Some(y)
    }
}

impl<S: Source<Item = f32>> Source for Dsp<S> {
    fn current_frame_len(&self) -> Option<usize> { self.src.current_frame_len() }
    fn channels(&self) -> u16 { self.src.channels() }
    fn sample_rate(&self) -> u32 { self.src.sample_rate() }
    fn total_duration(&self) -> Option<Duration> { self.src.total_duration() }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        for c in self.filters.iter_mut() { for b in c.iter_mut() { b.z1 = 0.0; b.z2 = 0.0; } }
        self.src.try_seek(pos)
    }
}

/// Spectrum of the latest samples: `bands` log-spaced levels in 0..1 (Goertzel per band).
pub fn spectrum(samples: &[f32], rate: u32, bands: usize) -> Vec<f32> {
    let n = samples.len();
    if n < 64 { return vec![0.0; bands]; }
    let lo: f32 = 40.0;
    let hi: f32 = (rate as f32 * 0.45).min(16000.0);
    (0..bands).map(|b| {
        let f = lo * (hi / lo).powf((b as f32 + 0.5) / bands as f32);
        let w = 2.0 * std::f32::consts::PI * f / rate as f32;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for (i, &x) in samples.iter().enumerate() {
            // Hann window
            let win = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos();
            let s0 = x * win + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
        let mag = power.sqrt() / (n as f32 / 4.0);
        let db = 20.0 * mag.max(1e-6).log10();
        ((db + 60.0) / 60.0).clamp(0.0, 1.0)
    }).collect()
}

/// Peak level (0..1) of the latest samples.
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, &s| m.max(s.abs())).min(1.0)
}
