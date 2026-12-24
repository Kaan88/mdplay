//! The visualizer's own menu and hover readout (D-147). A right click on the pane opens its
//! settings as a cascade of the window's menus (as the Album art pane's, D-076); each choice
//! changes the look's `vis-*` keys, is saved and applied at once. A pointer over the pane shows
//! what is under it: the frequency, its note and the level there.

use super::*;
use crate::ctxmenu::{Entry, Level, Node as MenuNode};
use crate::host::VisSource;
use crate::spectrum::settings::{Badge, Column, Mode, Named, Palette, RateCap, VisSettings};
use crate::vispro::engine::Channel;

/// The menu's command ids: `BASE + group * 32 + index`.
pub const BASE: u32 = 0x5600;
const GROUP: u32 = 32;

/// The groups of choices, in the menu's order, each with its label and its choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    View,
    Column,
    Source,
    Bars,
    Hz,
    Db,
    Channel,
    Fft,
    Tilt,
    Motion,
    Badge,
    Target,
    Palette,
    Speed,
    Rate,
    Flags,
}

const GROUPS: [Group; 16] = [
    Group::View,
    Group::Column,
    Group::Source,
    Group::Bars,
    Group::Hz,
    Group::Db,
    Group::Channel,
    Group::Fft,
    Group::Tilt,
    Group::Motion,
    Group::Badge,
    Group::Target,
    Group::Palette,
    Group::Speed,
    Group::Rate,
    Group::Flags,
];

const BAR_COUNTS: [usize; 5] = [32, 48, 64, 80, 120];
const RANGES_HZ: [(f32, f32, &str); 3] = [
    (30.0, 16_000.0, "30 Hz to 16 kHz"),
    (20.0, 20_000.0, "20 Hz to 20 kHz"),
    (50.0, 12_000.0, "50 Hz to 12 kHz"),
];
const RANGES_DB: [(f32, f32, &str); 3] = [
    (-72.0, -12.0, "-72 to -12 dBFS"),
    (-90.0, -6.0, "-90 to -6 dBFS"),
    (-60.0, -18.0, "-60 to -18 dBFS"),
];
const FFTS: [(usize, &str); 3] = [
    (4096, "4096 points (faster)"),
    (8192, "8192 points"),
    (16384, "16384 points (finer bass)"),
];
const TILTS: [(f32, &str); 3] = [
    (0.0, "None (pink noise is flat)"),
    (3.0, "+3 dB an octave"),
    (4.5, "+4.5 dB an octave"),
];
/// Rise (a share a 60th), fall (heights a second): D-040's, quicker, smoother.
const MOTIONS: [(f32, f32, &str); 3] = [
    (0.6, 1.6, "As the prototype"),
    (0.85, 3.0, "Quick"),
    (0.3, 0.9, "Smooth"),
];
const TARGETS: [(Option<f32>, &str); 4] = [
    (None, "None"),
    (Some(-14.0), "-14 LUFS"),
    (Some(-16.0), "-16 LUFS"),
    (Some(-23.0), "-23 LUFS (EBU R 128)"),
];
const SPEEDS: [u32; 3] = [30, 60, 120];
const FLAGS: [&str; 4] = ["Caps", "Grid", "Frequencies", "Hover readout"];

pub(super) fn cmd(label: &str, checked: bool, id: u32, radio: bool) -> MenuNode {
    MenuNode {
        label: label.to_string(),
        hint: String::new(),
        enabled: true,
        checked,
        radio,
        danger: false,

        sep_before: false,
        access: None,
        kind: Entry::Command(id),
    }
}

pub(super) fn sub(label: &str, nodes: Vec<MenuNode>, sep: bool) -> MenuNode {
    MenuNode {
        label: label.to_string(),
        hint: String::new(),
        enabled: true,
        checked: false,
        radio: false,
        danger: false,

        sep_before: sep,
        access: None,
        kind: Entry::Sub(Level { nodes }),
    }
}

fn id(g: Group, i: usize) -> u32 {
    let k = GROUPS.iter().position(|x| *x == g).unwrap_or(0) as u32;
    BASE + k * GROUP + i as u32
}

/// The menu's levels for settings `s`.
pub fn nodes(s: &VisSettings) -> Vec<MenuNode> {
    let radio = |g: Group, items: Vec<(String, bool)>| -> Vec<MenuNode> {
        items
            .into_iter()
            .enumerate()
            .map(|(i, (l, on))| cmd(&l, on, id(g, i), true))
            .collect()
    };
    let named = |labels: &[&str], on: usize| -> Vec<(String, bool)> {
        labels
            .iter()
            .enumerate()
            .map(|(i, l)| (l.to_string(), i == on))
            .collect()
    };
    let pos = |n: usize| n;
    let view = radio(
        Group::View,
        named(
            &["Bars", "Spectrogram"],
            pos((s.mode == Mode::Spectrogram) as usize),
        ),
    );
    let col_on = Column::NAMES
        .iter()
        .position(|(c, _)| *c == s.column)
        .unwrap_or(0);
    let column = radio(
        Group::Column,
        named(&["Loudness", "Peak meters", "None"], col_on),
    );
    let source = radio(
        Group::Source,
        named(
            &[
                "After DSP",
                "Before DSP (mdplay tap first in the DSP chain)",
            ],
            (s.source == VisSource::BeforeDsp) as usize,
        ),
    );
    let bars = radio(
        Group::Bars,
        BAR_COUNTS
            .iter()
            .map(|n| (n.to_string(), *n == s.bars))
            .collect(),
    );
    let hz = radio(
        Group::Hz,
        RANGES_HZ
            .iter()
            .map(|(a, b, l)| (l.to_string(), (*a, *b) == (s.lo_hz, s.hi_hz)))
            .collect(),
    );
    let db = radio(
        Group::Db,
        RANGES_DB
            .iter()
            .map(|(a, b, l)| (l.to_string(), (*a, *b) == (s.floor_db, s.top_db)))
            .collect(),
    );
    let ch_on = Channel::ALL
        .iter()
        .position(|c| *c == s.channel)
        .unwrap_or(0);
    let channel = radio(
        Group::Channel,
        named(
            &["Stereo", "Left", "Right", "Mid (L+R)", "Side (L-R)"],
            ch_on,
        ),
    );
    let fft = radio(
        Group::Fft,
        FFTS.iter()
            .map(|(n, l)| (l.to_string(), *n == s.fft))
            .collect(),
    );
    let tilt = radio(
        Group::Tilt,
        TILTS
            .iter()
            .map(|(t, l)| (l.to_string(), *t == s.tilt))
            .collect(),
    );
    let motion = radio(
        Group::Motion,
        MOTIONS
            .iter()
            .map(|(r, f, l)| (l.to_string(), (*r, *f) == (s.motion.rise, s.motion.fall)))
            .collect(),
    );
    let badge = radio(
        Group::Badge,
        named(
            &["DR", "PSR and true peak"],
            (s.badge == Badge::PsrTp) as usize,
        ),
    );
    let target = radio(
        Group::Target,
        TARGETS
            .iter()
            .map(|(t, l)| (l.to_string(), *t == s.target))
            .collect(),
    );
    let pal_on = Palette::NAMES
        .iter()
        .position(|(p, _)| *p == s.palette)
        .unwrap_or(0);
    let palette = radio(
        Group::Palette,
        named(&["Accent", "Spek", "Fire", "Ice", "Mono"], pal_on),
    );
    let speed = radio(
        Group::Speed,
        SPEEDS
            .iter()
            .map(|n| (format!("{n} px a second"), *n == s.px_per_s))
            .collect(),
    );
    let rate_on = RateCap::NAMES
        .iter()
        .position(|(r, _)| *r == s.rate_cap)
        .unwrap_or(0);
    let rate = radio(
        Group::Rate,
        named(
            &["The display's", "Half the display's", "60 a second"],
            rate_on,
        ),
    );
    let flags_on = [s.caps, s.grid, s.labels, s.hover];
    let mut flags: Vec<MenuNode> = FLAGS
        .iter()
        .zip(flags_on)
        .enumerate()
        .map(|(i, (l, on))| cmd(l, on, id(Group::Flags, i), false))
        .collect();
    if let Some(first) = flags.first_mut() {
        first.sep_before = true;
    }
    let mut loud = badge;
    let mut t = target;
    if let Some(first) = t.first_mut() {
        first.sep_before = true;
    }
    loud.extend(t);
    let mut spec = palette;
    let mut sp = speed;
    if let Some(first) = sp.first_mut() {
        first.sep_before = true;
    }
    spec.extend(sp);
    let mut out = vec![
        sub("View", view, false),
        sub("Column", column, false),
        sub("Read", source, false),
        sub("Bars", bars, true),
        sub("Frequencies", hz, false),
        sub("Level range", db, false),
        sub("Channels", channel, false),
        sub("Resolution", fft, false),
        sub("Tilt", tilt, false),
        sub("Motion", motion, false),
        sub("Loudness", loud, true),
        sub("Spectrogram", spec, false),
        sub("Frame rate", rate, false),
    ];
    out.extend(flags);
    out
}

/// The settings after choosing `cmd` in the menu over `s`; None for an id that is not the menu's.
pub fn choose(s: &VisSettings, cmd: u32) -> Option<VisSettings> {
    let k = cmd.checked_sub(BASE)?;
    let g = *GROUPS.get((k / GROUP) as usize)?;
    let i = (k % GROUP) as usize;
    let mut n = s.clone();
    match g {
        Group::View => n.mode = *[Mode::Bars, Mode::Spectrogram].get(i)?,
        Group::Column => n.column = Column::NAMES.get(i)?.0,
        Group::Source => n.source = *[VisSource::AfterDsp, VisSource::BeforeDsp].get(i)?,
        Group::Bars => n.bars = *BAR_COUNTS.get(i)?,
        Group::Hz => (n.lo_hz, n.hi_hz, _) = *RANGES_HZ.get(i)?,
        Group::Db => (n.floor_db, n.top_db, _) = *RANGES_DB.get(i)?,
        Group::Channel => n.channel = *Channel::ALL.get(i)?,
        Group::Fft => n.fft = FFTS.get(i)?.0,
        Group::Tilt => n.tilt = TILTS.get(i)?.0,
        Group::Motion => (n.motion.rise, n.motion.fall, _) = *MOTIONS.get(i)?,
        Group::Badge => n.badge = *[Badge::Dr, Badge::PsrTp].get(i)?,
        Group::Target => n.target = TARGETS.get(i)?.0,
        Group::Palette => n.palette = Palette::NAMES.get(i)?.0,
        Group::Speed => n.px_per_s = *SPEEDS.get(i)?,
        Group::Rate => n.rate_cap = RateCap::NAMES.get(i)?.0,
        Group::Flags => match i {
            0 => n.caps = !n.caps,
            1 => n.grid = !n.grid,
            2 => n.labels = !n.labels,
            3 => n.hover = !n.hover,
            _ => return None,
        },
    }
    Some(n)
}

/// The note nearest `hz` (A4 at 440 Hz) and how far off it is, in cents.
pub fn note(hz: f32) -> Option<(String, i32)> {
    if !(hz.is_finite() && hz > 8.0) {
        return None;
    }
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let m = 69.0 + 12.0 * (hz / 440.0).log2();
    let n = m.round();
    let cents = ((m - n) * 100.0).round() as i32;
    let n = n as i32;
    Some((
        format!(
            "{}{}",
            NAMES[n.rem_euclid(12) as usize],
            n.div_euclid(12) - 1
        ),
        cents,
    ))
}

/// A frequency as the readout writes it.
pub fn hz_text(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

impl App {
    /// A right press on the visualizer's pane (not on its tab): its menu waits for the release.
    pub(super) fn vis_right_down(&mut self, x: f32, y: f32) -> bool {
        let on = self.vis_rect().is_some_and(|r| r.contains(x, y)) && self.tab_at(x, y).is_none();
        self.vis.right = on;
        on
    }

    /// The right release: the pane's menu, if it is still over the pane.
    pub(super) fn vis_right_up(&mut self, x: f32, y: f32) -> bool {
        if !std::mem::take(&mut self.vis.right) {
            return false;
        }
        if self.vis_rect().is_some_and(|r| r.contains(x, y)) {
            self.open_vis_menu(x, y);
        }
        true
    }

    fn open_vis_menu(&mut self, x: f32, y: f32) {
        let nodes = nodes(&self.vis.settings);
        let Some(cascade) = crate::ctxmenu::Cascade::new(Level { nodes }, x, y, false)
            .map(|c| c.with_look(self.skin.menu))
        else {
            return;
        };
        self.menu = None;
        self.bar_menu = None;
        self.pls_menu = None;
        self.tool_menu = None;
        self.head_menu = None;
        self.ctx = Some(cascade);
        self.pane_menu_gen = self.pane_menu_gen.wrapping_add(1);
        // The panes' menus run through one path (`pane_command`).
        self.pane_menu = true;
        self.vis.hover = None;
        self.dirty = true;
    }

    /// A choice of the visualizer's menu: the look's keys change, are saved and applied.
    pub(super) fn vis_command(&mut self, cmd: u32) {
        let Some(next) = choose(&self.look.vis, cmd) else {
            return;
        };
        if next == self.look.vis {
            return;
        }
        self.look.vis = next;
        self.save_look_edit();
        self.apply_vis_look();
    }

    /// The pointer moved: the readout follows it over the pane, and goes when it leaves.
    pub(super) fn vis_hover(&mut self, x: f32, y: f32, left_down: bool) {
        let over = !left_down
            && !self.popup_open()
            && !self.editing
            && self.vis.settings.hover
            && self.vis_rect().is_some_and(|r| r.contains(x, y));
        let next = over.then_some((x, y));
        if next != self.vis.hover {
            let shown = next.is_some() || self.vis.hover.is_some();
            self.vis.hover = next;
            if shown {
                self.dirty = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_zero_tilt_is_labelled_flat_for_pink_noise() {
        for (index, (tilt, label)) in TILTS.iter().enumerate() {
            let settings = choose(&VisSettings::default(), id(Group::Tilt, index)).unwrap();
            assert_eq!(settings.tilt, *tilt);
            assert_eq!(label.contains("pink"), settings.tilt == 0.0);
        }
    }
}
