//! The analysis every view draws from (D-142): fed the audio heard, in order and by its own
//! clock (the samples), it keeps the spectrum's bands, the spectrogram's columns, the channels'
//! peaks and the loudness meter. Pure: the worker (`worker.rs`) runs it off the main thread, the
//! tests and shots run it inline.

use super::bands::{self, Band};
use super::fft::{C32, RealFft, hann};
use super::loudness::{Meter, Readout};

/// Which channels the spectrum is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Channel {
    /// Every channel's spectrum, their powers averaged: out-of-phase content stays.
    #[default]
    All,
    Left,
    Right,
    /// (L + R) / 2.
    Mid,
    /// (L − R) / 2.
    Side,
}

impl Channel {
    pub const ALL: [Channel; 5] = [
        Channel::All,
        Channel::Left,
        Channel::Right,
        Channel::Mid,
        Channel::Side,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Channel::All => "stereo",
            Channel::Left => "left",
            Channel::Right => "right",
            Channel::Mid => "mid",
            Channel::Side => "side",
        }
    }

    pub fn from_name(s: &str) -> Option<Channel> {
        Channel::ALL.into_iter().find(|c| c.name() == s)
    }
}

/// What the engine works out.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Bars across; 0 makes none.
    pub bars: usize,
    pub lo_hz: f32,
    pub hi_hz: f32,
    /// The transform's size at 48 kHz (and 44.1); doubled at 88.2 and 96, again at 176.4 and 192,
    /// so a bin stays as wide.
    pub fft: usize,
    pub channel: Channel,
    /// Analyses a second.
    pub analyses: u32,
    /// The spectrogram's rows (its plot's device pixels); 0 makes no columns.
    pub rows: usize,
    /// The spectrogram's columns a second.
    pub px_per_s: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            bars: 48,
            lo_hz: 30.0,
            hi_hz: 16_000.0,
            fft: DEFAULT_FFT,
            channel: Channel::All,
            analyses: DEFAULT_ANALYSES,
            rows: 0,
            px_per_s: 100,
        }
    }
}

pub const DEFAULT_FFT: usize = 8192;
pub const DEFAULT_ANALYSES: u32 = 100;
/// The sizes offered.
pub const FFT_SIZES: [usize; 4] = [2048, 4096, 8192, 16384];
/// The largest transform at any rate.
pub const MAX_FFT: usize = 1 << 15;
/// Channels kept for the spectrum (the meter takes all).
const MAX_CHANNELS: usize = 8;
/// Spectrogram columns held for the main thread to take, at most.
pub const MAX_PENDING_COLUMNS: usize = 2048;

/// The transform's size at `rate` for a size of `base` at 48 kHz.
pub fn fft_size(base: usize, rate: u32) -> usize {
    let mut n = base.clamp(super::fft::MIN_N, MAX_FFT).next_power_of_two();
    let mut r = rate;
    while r >= 72_000 && n < MAX_FFT {
        n *= 2;
        r /= 2;
    }
    n
}

/// A spectrogram value as a byte: dBFS in half-dB steps, 0 at -127.5 or less, 255 at 0 or more.
pub fn db_byte(db: f32) -> u8 {
    ((db + 127.5) * 2.0).round().clamp(0.0, 255.0) as u8
}

/// A byte's dBFS (the middle of its step).
pub fn byte_db(b: u8) -> f32 {
    b as f32 / 2.0 - 127.5
}

/// A piece of audio: interleaved, after the last one fed (or after a jump the fields say).
#[derive(Clone, Copy, Debug)]
pub struct Pcm<'a> {
    pub samples: &'a [f32],
    pub rate: u32,
    pub channels: usize,
    pub mask: u32,
    /// Changes with each new track.
    pub track: u32,
    /// Changes with each jump in the same track (a seek, a playback start).
    pub epoch: u32,
    /// Audio was missed just before these samples.
    pub gap: bool,
    /// The track's position at the first sample, seconds.
    pub track_time: f64,
}

/// What the views draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub rate: u32,
    /// Each bar's band power, dBFS (a sine's peak); [`bands::SILENT_DB`] for nothing.
    pub bands: Vec<f32>,
    /// The bars' bands (frequencies), for the hover readout.
    pub layout: Vec<(f32, f32)>,
    /// The first two channels' largest sample over the last 1/30 s or so, 0 to 1.
    pub peaks: [f32; 2],
    pub meter: Readout,
    /// Analyses made since the start.
    pub analyses: u64,
    /// Spectrogram columns not yet taken, `rows` bytes each, oldest first.
    pub columns: Vec<u8>,
    pub rows: usize,
}

struct History {
    n: usize,
    chans: Vec<Vec<f32>>,
    at: usize,
}

impl History {
    fn new(n: usize, channels: usize) -> History {
        History {
            n,
            chans: vec![vec![0.0; n]; channels.min(MAX_CHANNELS)],
            at: 0,
        }
    }

    fn clear(&mut self) {
        for c in &mut self.chans {
            c.iter_mut().for_each(|v| *v = 0.0);
        }
        self.at = 0;
    }

    fn push(&mut self, frame: &[f32]) {
        for (c, ch) in self.chans.iter_mut().enumerate() {
            let x = frame.get(c).copied().unwrap_or(0.0);
            ch[self.at] = if x.is_finite() { x } else { 0.0 };
        }
        self.at = (self.at + 1) % self.n;
    }

    /// Channel `c`'s last `n` samples, oldest first, times `w`.
    fn windowed(&self, c: usize, w: &[f32], out: &mut [f32]) {
        let ch = &self.chans[c];
        let (newer, older) = ch.split_at(self.at);
        for ((o, x), w) in out.iter_mut().zip(older.iter().chain(newer)).zip(w) {
            *o = x * w;
        }
    }
}

/// The analysis state.
pub struct Engine {
    cfg: Config,
    rate: u32,
    channels: usize,
    mask: u32,
    track: Option<u32>,
    epoch: u32,
    n: usize,
    fft: Option<RealFft>,
    window: Vec<f32>,
    scratch: Vec<f32>,
    spectra: [Vec<C32>; 2],
    power: Vec<f32>,
    bars: Vec<Band>,
    rows: Vec<Band>,
    hist: History,
    meter: Meter,
    /// Frames to the next analysis and the next column (fractional, so the time is exact).
    to_analysis: f64,
    to_column: f64,
    column: Vec<f32>,
    column_fresh: bool,
    last_column: Vec<u8>,
    peak_block: [f32; 2],
    peak_last: [f32; 2],
    peak_n: usize,
    out: Output,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new(Config::default())
    }
}

impl Engine {
    pub fn new(cfg: Config) -> Engine {
        let mut e = Engine {
            cfg,
            rate: 0,
            channels: 0,
            mask: 0,
            track: None,
            epoch: 0,
            n: 0,
            fft: None,
            window: Vec::new(),
            scratch: Vec::new(),
            spectra: [Vec::new(), Vec::new()],
            power: Vec::new(),
            bars: Vec::new(),
            rows: Vec::new(),
            hist: History::new(1, 1),
            meter: Meter::default(),
            to_analysis: 0.0,
            to_column: 0.0,
            column: Vec::new(),
            column_fresh: false,
            last_column: Vec::new(),
            peak_block: [0.0; 2],
            peak_last: [0.0; 2],
            peak_n: 0,
            out: Output::default(),
        };
        e.format(48_000, 2, super::loudness::mask::STEREO);
        e
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// A new configuration: the layouts follow; a new size of transform starts the history again.
    pub fn set_config(&mut self, cfg: Config) {
        if cfg == self.cfg {
            return;
        }
        let refft = cfg.fft != self.cfg.fft;
        self.cfg = cfg;
        if refft {
            self.format(self.rate, self.channels, self.mask);
        } else {
            self.layouts();
        }
    }

    fn format(&mut self, rate: u32, channels: usize, mask: u32) {
        self.rate = rate.max(1);
        self.channels = channels.max(1);
        self.mask = mask;
        self.n = fft_size(self.cfg.fft, self.rate);
        self.fft = RealFft::new(self.n);
        self.window = hann(self.n);
        self.scratch = vec![0.0; self.n];
        let bins = self.n / 2 + 1;
        self.spectra = [vec![C32::ZERO; bins], vec![C32::ZERO; bins]];
        self.power = vec![0.0; bins];
        self.hist = History::new(self.n, self.channels);
        self.meter = Meter::new(self.rate, self.channels, mask);
        self.to_analysis = self.hop();
        self.to_column = self.column_len();
        self.layouts();
        self.out.rate = self.rate;
    }

    fn layouts(&mut self) {
        let c = &self.cfg;
        self.bars = bands::layout(c.bars, c.lo_hz, c.hi_hz, self.n, self.rate);
        self.out.bands = vec![bands::SILENT_DB; c.bars];
        self.out.layout = self.bars.iter().map(|b| (b.lo_hz, b.hi_hz)).collect();
        // The spectrogram's rows, top (high) to bottom (low).
        let mut rows = bands::layout(c.rows, c.lo_hz, c.hi_hz, self.n, self.rate);
        rows.reverse();
        self.rows = rows;
        self.column = vec![0.0; c.rows];
        self.column_fresh = false;
        self.last_column = vec![0; c.rows];
        if self.out.rows != c.rows {
            self.out.columns.clear();
            self.out.rows = c.rows;
        }
        self.to_column = self.column_len();
        self.to_analysis = self.to_analysis.min(self.hop());
    }

    fn hop(&self) -> f64 {
        self.rate as f64 / self.cfg.analyses.clamp(10, 1000) as f64
    }

    fn column_len(&self) -> f64 {
        self.rate as f64 / self.cfg.px_per_s.clamp(1, 1000) as f64
    }

    /// The transform's size now.
    pub fn fft_len(&self) -> usize {
        self.n
    }

    /// Takes a piece of audio, in order.
    pub fn feed(&mut self, pcm: &Pcm) {
        let channels = pcm.channels.max(1);
        if pcm.rate != self.rate || channels != self.channels || pcm.mask != self.mask {
            self.format(pcm.rate, channels, pcm.mask);
            self.track = None;
        }
        if self.track != Some(pcm.track) {
            let first = self.track.is_none();
            self.track = Some(pcm.track);
            self.epoch = pcm.epoch;
            self.meter.new_track(pcm.mask);
            if !first {
                self.hist.clear();
            }
            if pcm.track_time > 0.5 {
                self.meter.mark_partial();
            }
        } else if pcm.epoch != self.epoch || pcm.gap {
            self.epoch = pcm.epoch;
            self.meter.discontinuity();
            self.hist.clear();
        }
        if self.cfg.analyses == 0 {
            return;
        }
        let ch = channels;
        let total = pcm.samples.len() / ch;
        let mut i = 0;
        while i < total {
            // Up to the next event: an analysis or a column.
            let next = self.to_analysis.min(self.to_column).ceil().max(1.0) as usize;
            let taken = next.min(total - i);
            let piece = &pcm.samples[i * ch..(i + taken) * ch];
            for frame in piece.chunks_exact(ch) {
                self.hist.push(frame);
                self.peaks(frame);
            }
            self.meter.push(piece);
            i += taken;
            self.to_analysis -= taken as f64;
            self.to_column -= taken as f64;
            if self.to_analysis <= 0.0 {
                self.to_analysis += self.hop();
                self.analyse();
            }
            if self.to_column <= 0.0 {
                self.to_column += self.column_len();
                self.emit_column();
            }
        }
    }

    fn peaks(&mut self, frame: &[f32]) {
        for (k, p) in self.peak_block.iter_mut().enumerate() {
            let x = frame.get(k.min(frame.len() - 1)).copied().unwrap_or(0.0);
            if x.is_finite() {
                *p = p.max(x.abs());
            }
        }
        self.peak_n += 1;
        if self.peak_n >= (self.rate as usize / 60).max(1) {
            self.peak_last = self.peak_block;
            self.peak_block = [0.0; 2];
            self.peak_n = 0;
        }
    }

    fn analyse(&mut self) {
        let Some(fft) = self.fft.as_mut() else { return };
        let chans = self.hist.chans.len();
        let (a, b) = match self.cfg.channel {
            Channel::Left => (0, None),
            Channel::Right => (1.min(chans - 1), None),
            Channel::All if chans == 1 => (0, None),
            Channel::All | Channel::Mid | Channel::Side => (0, Some(1.min(chans - 1))),
        };
        let scale = (4.0 / self.n as f32).powi(2);
        self.hist.windowed(a, &self.window, &mut self.scratch);
        fft.forward(&self.scratch, &mut self.spectra[0]);
        match (self.cfg.channel, b) {
            (Channel::All, Some(_)) => {
                // Every channel's power, averaged.
                for (p, x) in self.power.iter_mut().zip(&self.spectra[0]) {
                    *p = x.norm_sqr();
                }
                for c in 1..chans {
                    self.hist.windowed(c, &self.window, &mut self.scratch);
                    fft.forward(&self.scratch, &mut self.spectra[1]);
                    for (p, x) in self.power.iter_mut().zip(&self.spectra[1]) {
                        *p += x.norm_sqr();
                    }
                }
                let k = scale / chans as f32;
                self.power.iter_mut().for_each(|p| *p *= k);
            }
            (Channel::Mid | Channel::Side, Some(b)) => {
                self.hist.windowed(b, &self.window, &mut self.scratch);
                fft.forward(&self.scratch, &mut self.spectra[1]);
                let side = self.cfg.channel == Channel::Side;
                for ((p, l), r) in self
                    .power
                    .iter_mut()
                    .zip(&self.spectra[0])
                    .zip(&self.spectra[1])
                {
                    let (re, im) = if side {
                        (l.re - r.re, l.im - r.im)
                    } else {
                        (l.re + r.re, l.im + r.im)
                    };
                    *p = (re * re + im * im) * 0.25 * scale;
                }
            }
            _ => {
                for (p, x) in self.power.iter_mut().zip(&self.spectra[0]) {
                    *p = x.norm_sqr() * scale;
                }
            }
        }
        for (o, b) in self.out.bands.iter_mut().zip(&self.bars) {
            *o = bands::power_db(bands::band_power(&self.power, b));
        }
        for (acc, b) in self.column.iter_mut().zip(&self.rows) {
            let p = bands::band_power(&self.power, b);
            if p > *acc || !self.column_fresh {
                *acc = p;
            }
        }
        self.column_fresh = true;
        self.out.analyses += 1;
    }

    fn emit_column(&mut self) {
        let rows = self.cfg.rows;
        if rows == 0 {
            return;
        }
        if self.column_fresh {
            for (b, p) in self.last_column.iter_mut().zip(&self.column) {
                *b = db_byte(bands::power_db(*p));
            }
            self.column_fresh = false;
        }
        let cols = &mut self.out.columns;
        if cols.len() / rows >= MAX_PENDING_COLUMNS {
            cols.drain(..rows);
        }
        cols.extend_from_slice(&self.last_column);
    }

    /// What the views draw now (the columns stay until [`take_columns`](Self::take_columns)).
    pub fn output(&mut self) -> &Output {
        self.out.peaks = [
            self.peak_last[0].max(self.peak_block[0]),
            self.peak_last[1].max(self.peak_block[1]),
        ];
        self.out.meter = self.meter.readout();
        &self.out
    }

    /// The columns made since the last take, into `into` (cleared first).
    pub fn take_columns(&mut self, into: &mut Vec<u8>) {
        into.clear();
        std::mem::swap(into, &mut self.out.columns);
    }

    /// Nothing plays: the bars read nothing (the meter keeps its figures).
    pub fn silence(&mut self) {
        self.out
            .bands
            .iter_mut()
            .for_each(|b| *b = bands::SILENT_DB);
        self.peak_block = [0.0; 2];
        self.peak_last = [0.0; 2];
    }
}

#[cfg(test)]
mod tests;
