//! The visualizer's settings (D-147): what the pane draws and how, kept in the look's text as
//! `vis-*` keys (D-042) and changed from the pane's right-click menu. The defaults are today's
//! look (D-141): 48 bars from 30 Hz to 16 kHz, D-040's motion, the loudness column at the right.

use super::{BANDS, FLOOR_DB, HI_HZ, LO_HZ, Motion, TOP_DB};
use crate::host::VisSource;
use crate::vispro::engine::{Channel, Config, DEFAULT_ANALYSES, DEFAULT_FFT};

/// The minimum spans, checked on the stored f32 endpoints.
pub const MIN_HZ_RATIO: f64 = 101.0 / 100.0;
pub const MIN_DB_SPAN: f64 = 1.0;

fn decimal(value: f32) -> f64 {
    // Display is the shortest decimal that round-trips to the stored f32. Check
    // that same representation so decimal boundaries survive saving and loading.
    value.to_string().parse().unwrap_or(f64::NAN)
}

pub fn valid_hz_span(low: f32, high: f32) -> bool {
    let (low, high) = (decimal(low), decimal(high));
    high + high.abs().max(1.0) * 1e-12 >= low * MIN_HZ_RATIO
}

pub fn valid_db_span(low: f32, high: f32) -> bool {
    decimal(high) - decimal(low) + 1e-10 >= MIN_DB_SPAN
}

/// The main view: what fills the pane left of its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Bars,
    Spectrogram,
}

/// The column at the pane's right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Column {
    #[default]
    Loudness,
    /// D-040's left and right peak meters.
    Peaks,
    None,
}

/// The loudness column's last row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Badge {
    #[default]
    Dr,
    /// PSR and the track's true peak.
    PsrTp,
}

/// The spectrogram's colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Palette {
    /// The page to the accent to white.
    #[default]
    Accent,
    Spek,
    Fire,
    Ice,
    Mono,
}

/// The frame rate's cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RateCap {
    /// The display's own rate (the owner's answer 4).
    #[default]
    Display,
    Half,
    Sixty,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VisSettings {
    pub mode: Mode,
    pub column: Column,
    pub source: VisSource,
    pub bars: usize,
    pub lo_hz: f32,
    pub hi_hz: f32,
    pub floor_db: f32,
    pub top_db: f32,
    pub fft: usize,
    pub channel: Channel,
    pub tilt: f32,
    pub motion: Motion,
    pub caps: bool,
    pub grid: bool,
    pub labels: bool,
    pub hover: bool,
    pub palette: Palette,
    /// The spectrogram's range, dBFS of each row's band power.
    pub spec_floor_db: f32,
    pub spec_top_db: f32,
    pub gamma: f32,
    pub px_per_s: u32,
    pub badge: Badge,
    /// The loudness column's target line, LUFS; none by default.
    pub target: Option<f32>,
    pub rate_cap: RateCap,
    pub analyses: u32,
}

impl Default for VisSettings {
    fn default() -> Self {
        VisSettings {
            mode: Mode::Bars,
            column: Column::Loudness,
            source: VisSource::AfterDsp,
            bars: BANDS,
            lo_hz: LO_HZ,
            hi_hz: HI_HZ,
            floor_db: FLOOR_DB,
            top_db: TOP_DB,
            fft: DEFAULT_FFT,
            channel: Channel::All,
            tilt: 0.0,
            motion: Motion::default(),
            caps: true,
            grid: false,
            labels: true,
            hover: true,
            palette: Palette::Accent,
            spec_floor_db: -120.0,
            spec_top_db: -20.0,
            gamma: 1.2,
            px_per_s: 60,
            badge: Badge::Dr,
            target: None,
            rate_cap: RateCap::Display,
            analyses: DEFAULT_ANALYSES,
        }
    }
}

impl VisSettings {
    /// What the analysis is asked for, with `rows` spectrogram rows (0 in the bars' mode).
    pub fn config(&self, rows: usize) -> Config {
        Config {
            bars: self.bars,
            lo_hz: self.lo_hz,
            hi_hz: self.hi_hz,
            fft: self.fft,
            channel: self.channel,
            analyses: self.analyses.max(self.px_per_s.min(240)),
            rows: if self.mode == Mode::Spectrogram {
                rows
            } else {
                0
            },
            px_per_s: self.px_per_s,
        }
    }

    /// Reads `vis-<key> value` from the look's text: whether the key is one of the visualizer's
    /// (a value out of reason keeps the default, as the look's other keys do).
    pub fn read(&mut self, key: &str, value: &str) -> bool {
        let v = value.trim();
        let flag = |v: &str| match v {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        match key {
            "mode" => Mode::from_name(v).map(|m| self.mode = m),
            "column" => Column::from_name(v).map(|c| self.column = c),
            "source" => VisSource::from_name(v).map(|s| self.source = s),
            "bars" => num(v, 8usize, super::MAX_BARS).map(|n| self.bars = n),
            "hz" => pair(v, 10.0, 24_000.0)
                .filter(|&(a, b)| valid_hz_span(a, b))
                .map(|(a, b)| (self.lo_hz, self.hi_hz) = (a, b)),
            "db" => pair(v, -140.0, 0.0)
                .filter(|&(a, b)| valid_db_span(a, b))
                .map(|(a, b)| (self.floor_db, self.top_db) = (a, b)),
            "fft" => num(v, 1024usize, 32768)
                .filter(|n| n.is_power_of_two())
                .map(|n| self.fft = n),
            "channel" => Channel::from_name(v).map(|c| self.channel = c),
            "tilt" => num(v, -12.0f32, 12.0).map(|t| self.tilt = t),
            "rise" => num(v, 0.01f32, 1.0).map(|t| self.motion.rise = t),
            "fall" => num(v, 0.05f32, 20.0).map(|t| self.motion.fall = t),
            "hold" => num(v, 0.0f32, 5.0).map(|t| self.motion.hold = t),
            "cap-fall" => num(v, 0.05f32, 20.0).map(|t| self.motion.cap_fall = t),
            "caps" => flag(v).map(|f| self.caps = f),
            "grid" => flag(v).map(|f| self.grid = f),
            "labels" => flag(v).map(|f| self.labels = f),
            "hover" => flag(v).map(|f| self.hover = f),
            "palette" => Palette::from_name(v).map(|p| self.palette = p),
            "spec-db" => pair(v, -140.0, 0.0).and_then(|(a, b)| {
                let a = a.max(-127.0);
                valid_db_span(a, b).then(|| (self.spec_floor_db, self.spec_top_db) = (a, b))
            }),
            "gamma" => num(v, 0.2f32, 5.0).map(|g| self.gamma = g),
            "speed" => num(v, 5u32, 240).map(|n| self.px_per_s = n),
            "badge" => Badge::from_name(v).map(|b| self.badge = b),
            "target" => {
                if v == "none" {
                    self.target = None;
                    Some(())
                } else {
                    num(v, -40.0f32, 0.0).map(|t| self.target = Some(t))
                }
            }
            "rate" => RateCap::from_name(v).map(|r| self.rate_cap = r),
            "analyses" => num(v, 10u32, 200).map(|n| self.analyses = n),
            _ => return false,
        };
        true
    }

    /// The settings that differ from the defaults, as the look's `vis-*` pairs (the text stays
    /// short: the look's text is 4 KiB at most).
    pub fn write(&self, pairs: &mut Vec<(String, String)>) {
        let d = VisSettings::default();
        let mut put = |k: &str, v: String| pairs.push((format!("vis-{k}"), v));
        if self.mode != d.mode {
            put("mode", self.mode.name().into());
        }
        if self.column != d.column {
            put("column", self.column.name().into());
        }
        if self.source != d.source {
            put("source", self.source.name().into());
        }
        if self.bars != d.bars {
            put("bars", self.bars.to_string());
        }
        if (self.lo_hz, self.hi_hz) != (d.lo_hz, d.hi_hz) {
            put("hz", format!("{}..{}", self.lo_hz, self.hi_hz));
        }
        if (self.floor_db, self.top_db) != (d.floor_db, d.top_db) {
            put("db", format!("{}..{}", self.floor_db, self.top_db));
        }
        if self.fft != d.fft {
            put("fft", self.fft.to_string());
        }
        if self.channel != d.channel {
            put("channel", self.channel.name().into());
        }
        if self.tilt != d.tilt {
            put("tilt", self.tilt.to_string());
        }
        let (m, dm) = (self.motion, d.motion);
        if m.rise != dm.rise {
            put("rise", m.rise.to_string());
        }
        if m.fall != dm.fall {
            put("fall", m.fall.to_string());
        }
        if m.hold != dm.hold {
            put("hold", m.hold.to_string());
        }
        if m.cap_fall != dm.cap_fall {
            put("cap-fall", m.cap_fall.to_string());
        }
        for (k, v, dv) in [
            ("caps", self.caps, d.caps),
            ("grid", self.grid, d.grid),
            ("labels", self.labels, d.labels),
            ("hover", self.hover, d.hover),
        ] {
            if v != dv {
                put(k, on_off(v).into());
            }
        }
        if self.palette != d.palette {
            put("palette", self.palette.name().into());
        }
        if (self.spec_floor_db, self.spec_top_db) != (d.spec_floor_db, d.spec_top_db) {
            put(
                "spec-db",
                format!("{}..{}", self.spec_floor_db, self.spec_top_db),
            );
        }
        if self.gamma != d.gamma {
            put("gamma", self.gamma.to_string());
        }
        if self.px_per_s != d.px_per_s {
            put("speed", self.px_per_s.to_string());
        }
        if self.badge != d.badge {
            put("badge", self.badge.name().into());
        }
        if self.target != d.target {
            put(
                "target",
                self.target.map_or("none".into(), |t| t.to_string()),
            );
        }
        if self.rate_cap != d.rate_cap {
            put("rate", self.rate_cap.name().into());
        }
        if self.analyses != d.analyses {
            put("analyses", self.analyses.to_string());
        }
    }
}

/// A name for each choice of a setting, as the look's text and the menu write it.
pub trait Named: Sized + Copy + PartialEq + 'static {
    const NAMES: &'static [(Self, &'static str)];
    fn name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(v, _)| *v == self)
            .map_or("", |(_, n)| n)
    }
    fn from_name(s: &str) -> Option<Self> {
        Self::NAMES.iter().find(|(_, n)| *n == s).map(|(v, _)| *v)
    }
}

impl Named for Mode {
    const NAMES: &'static [(Mode, &'static str)] =
        &[(Mode::Bars, "bars"), (Mode::Spectrogram, "spectrogram")];
}
impl Named for Column {
    const NAMES: &'static [(Column, &'static str)] = &[
        (Column::Loudness, "loudness"),
        (Column::Peaks, "peaks"),
        (Column::None, "none"),
    ];
}
impl Named for Badge {
    const NAMES: &'static [(Badge, &'static str)] = &[(Badge::Dr, "dr"), (Badge::PsrTp, "psr")];
}
impl Named for Palette {
    const NAMES: &'static [(Palette, &'static str)] = &[
        (Palette::Accent, "accent"),
        (Palette::Spek, "spek"),
        (Palette::Fire, "fire"),
        (Palette::Ice, "ice"),
        (Palette::Mono, "mono"),
    ];
}
impl Named for RateCap {
    const NAMES: &'static [(RateCap, &'static str)] = &[
        (RateCap::Display, "display"),
        (RateCap::Half, "half"),
        (RateCap::Sixty, "60"),
    ];
}
impl Named for VisSource {
    const NAMES: &'static [(VisSource, &'static str)] = &[
        (VisSource::AfterDsp, "after-dsp"),
        (VisSource::BeforeDsp, "before-dsp"),
    ];
}

fn on_off(v: bool) -> &'static str {
    if v { "on" } else { "off" }
}

/// `a..b` as two numbers, the first under the second, each within `lo..=hi`.
fn pair(v: &str, lo: f32, hi: f32) -> Option<(f32, f32)> {
    let (a, b) = v.split_once("..")?;
    let (a, b) = (a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?);
    (a.is_finite() && b.is_finite() && lo <= a && a < b && b <= hi).then_some((a, b))
}

fn num<T: std::str::FromStr + PartialOrd>(v: &str, lo: T, hi: T) -> Option<T> {
    v.trim().parse::<T>().ok().filter(|n| *n >= lo && *n <= hi)
}

#[cfg(test)]
mod tests;
