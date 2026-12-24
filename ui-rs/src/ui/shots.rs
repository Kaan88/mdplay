//! The shot runner: renders the interface's states to PNG with no window and no foobar2000 (over
//! the fake host). `tests/shots.ps1` runs it with `MDPLAY_SHOTS_DIR` set; without it the test still
//! renders every state and checks the frames, and writes nothing. The names in `NAMES` are the
//! list `tests/shots.ps1` checks for: a new visible state goes into both.

use super::*;
use crate::host::fake;
use crate::layout::{Layout, Splitter};
use crate::theme::{MenuBar, SeekBar, Transport};
use std::time::Instant;

/// Every shot, in the order they are rendered.
const NAMES: [&str; 431] = [
    "lyrics-synced",
    "lyrics-synced-light-150",
    "lyrics-plain",
    "lyrics-plain-light-150",
    "lyrics-none",
    "lyrics-none-light-150",
    "lyrics-searching",
    "lyrics-searching-light-150",
    "lyrics-menu",
    "lyrics-versions",
    "lyrics-look",
    "artwork-bright",
    "artwork-bright-light-150",
    "artwork-dim",
    "artwork-dim-light-150",
    "artwork-missing",
    "artwork-missing-light-150",
    "artwork-hover",
    "artwork-hover-light-150",
    "artwork-menu",
    "artwork-menu-light-150",
    "artwork-replace",
    "artwork-replace-light-150",
    "artwork-switches",
    "artwork-switches-light-150",
    "artwork-back-menu",
    "artwork-back-menu-light-150",
    "stopped",
    "playing",
    "seek-drag",
    "volume-drag",
    "paused",
    "order-open",
    "menu-open",
    "status-override",
    "status-playlist",
    "status-selection",
    "status-pending",
    "status-indicators",
    "status-custom",
    "status-hidden",
    "look-status-settings",
    "status-playlist-light",
    "status-selection-light",
    "status-pending-light",
    "status-indicators-light",
    "status-custom-light",
    "status-hidden-light",
    "look-status-settings-light",
    "narrow",
    "scale-150",
    "long-title-hour",
    "layout-default",
    "layout-splitter-hover",
    "layout-splitter-hover-h",
    "layout-splitter-drag",
    "layout-tabs",
    "layout-tab-hover",
    "layout-tab-click",
    "playlist-empty",
    "playlist-many",
    "playlist-scrollbar-drag",
    "playlist-scrollbar-hover",
    "playlist-scrollbar-track-repeat",
    "playlist-scrollbar-hover-after-append",
    "playlist-selection",
    "playlist-tab",
    "playlist-columns",
    "playlist-grouped",
    "playlist-grouped-scrolled",
    "playlist-grouped-narrow",
    "playlist-grouped-150",
    "playlist-page-down",
    "playlist-now-playing",
    "playlist-shift-range",
    "playlist-ctrl-toggle",
    "playlist-header-album",
    "playlist-queue",
    "playlist-menu-paste",
    "playlist-remove-locked",
    "playlist-head-light",
    "playlist-head-150",
    "playlist-column-width-guide",
    "playlist-column-order-guide",
    "playlist-columns-arranged",
    "playlist-tag-selected",
    "playlist-tag-menu",
    "playlist-tag-mixed",
    "playlist-tag-clear",
    "playlist-tag-unwritable",
    "playlist-tag-needs-properties",
    "playlist-tag-open-light-150",
    "playlist-tag-mixed-light-150",
    "playlist-tag-clear-light-150",
    "playlist-tag-unwritable-light-150",
    "playlist-tag-batch-500",
    "playlist-view-limit",
    "playlist-sorted-asc",
    "playlist-sorted-desc",
    "playlist-sort-locked",
    "playlist-head-menu",
    "playlist-group-none",
    "playlist-group-album",
    "playlist-group-artist",
    "playlist-group-directory",
    "playlist-group-date",
    "grouping-artist-album",
    "grouping-artist-collapsed",
    "grouping-album-disc",
    "grouping-disc-collapsed",
    "grouping-custom-headers",
    "grouping-custom-editor",
    "grouping-custom-edit-menu",
    "grouping-custom-script-too-long",
    "grouping-keyboard-collapsed-stop",
    "grouping-hidden-selection",
    "playlist-streams",
    "playlist-streams-mixed",
    "playlist-art",
    "playlist-art-scrolled",
    "playlist-art-pending",
    "playlist-art-150",
    "playlist-menu",
    "playlist-menu-remove-danger",
    "playlist-menu-submenu",
    "playlist-menu-keyboard",
    "playlist-menu-edge",
    "playlist-menu-full",
    "playlist-menu-150",
    "playlist-find",
    "playlist-drag",
    "playlist-drag-out",
    "playlist-drop-marker",
    "playlist-drop-marker-end",
    "playlist-drop-marker-empty",
    "playlist-drop-marker-150",
    "playlist-drop-marker-light",
    "playlist-tabs",
    "playlist-tabs-rename",
    "playlist-tabs-rename-undo",
    "playlist-tabs-rename-edit-menu",
    "playlist-tabs-menu",
    "playlist-tabs-menu-contents",
    "playlist-tabs-menu-restore",
    "playlist-tabs-locked",
    "playlist-tabs-menu-locked",
    "playlist-tabs-move",
    "playlist-tabs-drop",
    "playlist-tabs-many",
    "playlist-tabs-cards",
    "playlist-tabs-cards-light",
    "playlist-tabs-cards-150",
    "playlist-tabs-cards-150-light",
    "playlists-manager",
    "playlists-manager-move",
    "playlists-manager-menu",
    "layout-edit",
    "layout-edit-menu",
    "layout-edit-menu-group",
    "layout-edit-drag",
    "layout-edit-confirm",
    "layout-edit-150",
    "layout-edit-light",
    "layout-edit-150-light",
    "layout-edit-chip-hover",
    "layout-edit-chip-entry",
    "layout-edit-strip",
    "layout-edit-strip-end",
    "layouts-menu",
    "layouts-name",
    "layouts-name-undo",
    "layouts-name-taken",
    "layouts-name-menu",
    "layouts-delete",
    "layouts-import-refused",
    "panes-menu",
    "pane-hidden",
    "pane-hidden-tab",
    "look-light",
    "look-warm",
    "look-cool",
    "look-accent-custom",
    "look-rows-tint",
    "look-rows-rounded",
    "look-scroll-full",
    "look-menus-apart",
    "look-order-light",
    "look-dialog",
    "look-drag",
    "look-dialog-150",
    "look-dialog-light",
    "look-dialog-150-max",
    "look-dialog-file",
    "look-dialog-undo",
    "look-dialog-preset-modified",
    "look-dialog-preset-error",
    "look-dialog-preset-limit",
    "look-dialog-window",
    "look-page-bars",
    "look-page-playlist",
    "look-page-visualizer",
    "look-page-advanced",
    "look-dialog-window-glass-off",
    "look-dialog-window-whole-glass",
    "look-dialog-narrow",
    "look-colour",
    "look-colour-preview",
    "look-picker-edit-menu",
    "look-picker-edit-menu-no-shadow",
    "look-colour-light",
    "look-colour-150",
    "look-colour-not-a-colour",
    "look-row-edit-menu",
    "look-colour-outside-saved",
    "look-colour-outside-saved-light",
    "look-colour-keys",
    "look-file-opened",
    "menu-open-150-max",
    "menubar-alt",
    "menubar-row",
    "menubar-open",
    "menubar-keyboard",
    "menubar-toolbar",
    "menubar-light",
    "menubar-150",
    "tools-separate",
    "tools-seek-toolbar",
    "tools-np",
    "tools-np-150",
    "tools-narrow",
    "motion-unfold",
    "motion-drop",
    "motion-closing",
    "backdrop-soft-drop",
    "backdrop-soft-closing",
    "motion-submenu",
    "motion-tab",
    "motion-bar-unfold",
    "motion-toggle",
    "depth-cards",
    "depth-cards-light",
    "depth-cards-150",
    "layout-edit-cards",
    "layout-edit-drag-cards",
    "caption-hover-max",
    "caption-hover-close",
    "caption-maximized",
    "caption-titles",
    "caption-windows",
    "caption-150",
    "backdrop-acrylic",
    "backdrop-mica",
    "backdrop-light",
    "backdrop-cards",
    "backdrop-menu",
    "backdrop-bars",
    "backdrop-cards-bars",
    "backdrop-cards-side-art-tabs",
    "backdrop-cards-edit-banner",
    "backdrop-card-corner-light",
    "backdrop-card-corner-dark-150",
    "backdrop-card-corner-light-150",
    "backdrop-150",
    "backdrop-window",
    "backdrop-window-light",
    "backdrop-window-cards",
    "backdrop-window-100",
    "backdrop-window-playlist",
    "backdrop-window-playlist-cards",
    "backdrop-window-150",
    "backdrop-window-menu",
    "palette",
    "palette-query",
    "palette-query-caret-off",
    "palette-edit-menu",
    "palette-light",
    "palette-150",
    "dui-panel-dark",
    "dui-panel-light",
    "dui-panel-cards-150",
    "dui-panel-style-off",
    "backdrop-window-hosted",
    "backdrop-window-hosted-grouping",
    "backdrop-window-hosted-glass",
    "backdrop-window-hosted-glass-light-150",
    "hosted-menu-shadow",
    "hosted-menu-shadow-dark-150",
    "dui-editing",
    "dui-missing",
    "dui-edit-menu",
    "dui-backdrop-menu",
    "tab-sub-layout",
    "tab-sub-layout-edit",
    "tab-rename",
    "tab-rename-undo",
    "tab-split-menu",
    "dui-instances-edit",
    "spectrum",
    "spectrum-light",
    "spectrum-cards",
    "spectrum-150",
    "spectrum-still",
    "spectrum-peaks",
    "spectrum-partial",
    "spectrum-psr-grid",
    "spectrum-note",
    "spectrum-tap-fallback",
    "spectrum-tap-late",
    "spectrogram",
    "spectrogram-spek",
    "spectrogram-fire",
    "spectrogram-ice",
    "spectrogram-mono",
    "spectrogram-light",
    "spectrogram-150",
    "spectrum-menu",
    "spectrum-hover",
    "spectrogram-hover",
    "spectrogram-newest-hover-128dpi",
    "visualizer-range-fields",
    "look-hosted-and-visualizer",
    "look-hosted-and-visualizer-150",
    "visualizer-range-error",
    "visualizer-range-clamped",
    "visualizer-range-pending-clamp",
    "visualizer-range-too-narrow",
    "spectrum-custom-range",
    "spectrum-above-nyquist",
    "spectrum-dense-bars",
    "spectrum-last-dense-bar",
    "spectrum-dense-hover",
    "toolbar-menu",
    "toolbar-menu-empty",
    "toolbar-menu-default",
    "toolbar-custom",
    "toolbar-empty",
    "backdrop-order-light",
    "panes-playing",
    "panes-playing-light",
    "panes-playing-150",
    "panes-wide-cover",
    "panes-no-cover",
    "panes-no-cover-light",
    "panes-stopped-focus",
    "panes-stopped-empty",
    "panes-stopped-empty-light",
    "panes-art-menu",
    "panes-back-cover",
    "panes-art-menu-back",
    "panes-column-menu",
    "playlist-art-hidden",
    "playlist-art-large",
    "menubar-radio",
    "menubar-radio-none",
    "tip-button",
    "tip-button-no-shadow",
    "tip-tab",
    "tip-stack-tab",
    "tip-cell",
    "focus-ring-playlists",
    "focus-ring-stack",
    "tip-head",
    "tip-status",
    "seek-tip",
    "playlist-single-tab",
    "listening-off",
    "listening-off-light-150",
    "listening-missing-user",
    "listening-missing-user-light-150",
    "listening-unknown",
    "listening-unknown-light-150",
    "listening-offline",
    "listening-offline-light-150",
    "listening-empty",
    "listening-empty-light-150",
    "listening-loading",
    "listening-loading-light-150",
    "listening-recent",
    "listening-recent-light-150",
    "listening-artists",
    "listening-artists-light-150",
    "listening-albums",
    "listening-albums-light-150",
    "listening-tracks",
    "listening-tracks-light-150",
    "listening-stopped",
    "listening-stopped-light-150",
    "listening-playing",
    "listening-playing-light-150",
    "listening-biography",
    "listening-biography-light-150",
    "listening-unlove",
    "listening-unlove-light-150",
    "listening-no-link",
    "listening-no-link-light-150",
    "listening-unavailable",
    "listening-unavailable-light-150",
    "listening-missing-artist",
    "listening-missing-artist-light-150",
    "listening-switches",
    "listening-switches-light-150",
    "listening-ratings",
    "listening-ratings-light-150",
    "listening-columns",
    "listening-columns-light-150",
    "listening-format",
    "listening-format-light-150",
    "listening-bad-title",
    "listening-bad-title-light-150",
    "listening-bad-display",
    "listening-bad-display-light-150",
    "listening-bad-sort",
    "listening-bad-sort-light-150",
    "listening-bad-width",
    "listening-bad-width-light-150",
    "listening-too-many",
    "listening-too-many-light-150",
    "listening-all-hidden",
    "listening-all-hidden-light-150",
    "listening-column-limit",
    "listening-column-limit-light-150",
    "listening-storage-limit",
    "listening-storage-limit-light-150",
    "listening-close-draft",
    "listening-close-draft-light-150",
    "listening-rejected",
    "listening-rejected-light-150",
    "listening-local",
    "listening-local-light-150",
    "listening-love-off",
    "listening-love-off-light-150",
];

/// Ctrl+Shift, the palette's key's modifiers.
fn ctrl_shift() -> Mods {
    Mods {
        shift: true,
        ctrl: true,
        alt: false,
    }
}

const ORDERS: [&str; 7] = [
    "Default",
    "Repeat (playlist)",
    "Repeat (track)",
    "Random",
    "Shuffle (tracks)",
    "Shuffle (albums)",
    "Shuffle (folders)",
];

fn host(playing: Option<(f64, f64, bool)>) {
    fake::reset();
    fake::with(|h| {
        h.orders = ORDERS.iter().map(|s| s.to_string()).collect();
        h.volume = -18.0;
    });
    if let Some((pos, len, paused)) = playing {
        fake::play(pos, len, paused);
        let t = |s: f64| fmt_time(s);
        fake::with(|h| {
            h.status_text = format!(
                "FLAC | 900 kbps | 44100 Hz | stereo | {} / {}",
                t(pos),
                t(len)
            )
        });
    }
}

/// A second of stereo audio at 48 kHz shaped like a track: pink noise falling off toward the top,
/// a bass line and a few tones over it, the left a little louder; `gain` scales it. Fed to the
/// visualizer as the fake's audio (D-144).
fn track_pcm(gain: f32) -> fake::FakeVis {
    use crate::vispro::signal;
    let rate = 48_000;
    let mut s = signal::pink(rate, 1.0, 2, 0.5 * gain as f64, 21);
    for (hz, db) in [
        (55.0, -14.0),
        (110.0, -18.0),
        (440.0, -24.0),
        (1760.0, -30.0),
        (5200.0, -38.0),
    ] {
        let t = signal::sine(rate, 1.0, hz, db + 20.0 * (gain as f64).log10(), 2);
        for (a, b) in s.iter_mut().zip(t) {
            *a += b;
        }
    }
    for f in s.as_chunks_mut::<2>().0 {
        f[1] *= 0.88;
    }
    fake::FakeVis::of(s, rate, 2)
}

/// Four seconds at 48 kHz of a log sweep from 100 Hz to 10 kHz at -18 dBFS over the track at a
/// third of its level: a line rising straight on the spectrogram's log scale, over the track's
/// lines and noise.
fn sweep_pcm() -> fake::FakeVis {
    let rate = 48_000;
    let mut v = track_pcm(0.3);
    let n = rate as usize * 4;
    let (f0, f1) = (100.0_f64, 10_000.0_f64);
    let k = (f1 / f0).ln() / 4.0;
    let a = 10f64.powf(-18.0 / 20.0);
    let len = v.samples.len() / 2;
    let mut s = Vec::with_capacity(n * 2);
    for j in 0..n {
        let t = j as f64 / rate as f64;
        let phase = 2.0 * std::f64::consts::PI * f0 * ((k * t).exp() - 1.0) / k;
        let x = (a * phase.sin()) as f32;
        let at = (j % len) * 2;
        s.push(v.samples[at] + x);
        s.push(v.samples[at + 1] + x);
    }
    v.samples = s;
    v
}

fn new_app(w: u32, h: u32, scale: f32) -> App {
    App::new(scale, w, h)
}

/// The column scripts' texts for one track, as foobar2000 would format them.
fn put_cells(h: &mut fake::Host, cells: [String; 4]) {
    for (script, text) in crate::playlist::columns::SCRIPTS.iter().zip(cells) {
        h.pl_cols
            .entry(script.to_str().expect("ASCII").to_string())
            .or_default()
            .push(text);
    }
}

/// A duration that looks like one, from a track's number.
fn length(i: usize) -> String {
    let s = 150 + (i * 37) % 210;
    format!("{}:{:02}", s / 60, s % 60)
}

/// An active playlist of `n` tracks in their columns, flat (no groups), with what is selected,
/// focused and playing.
fn active_playlist(n: usize, selected: &[usize], focus: i32, playing: i32) {
    fake::with(|h| {
        h.pl = (1..=n)
            .map(|i| format!("{i:>3}. Artist {} - Track title {}", i % 9 + 1, i))
            .collect();
        h.pl_cols.clear();
        for i in 1..=n {
            let guest = if i % 7 == 0 { " // Guest Singer" } else { "" };
            put_cells(
                h,
                [
                    format!("Artist {} - Album {}", i % 9 + 1, i / 12 + 1),
                    format!("1.{:02}", (i - 1) % 12 + 1),
                    format!("Track title {i}{guest}"),
                    length(i),
                ],
            );
        }
        h.pl_selected = vec![false; n];
        for i in selected {
            h.pl_selected[*i] = true;
        }
        h.pl_focus = focus;
        h.pl_playing = playing;
    });
}

/// Six albums of ten tracks, grouped by album: one has no date, one track has a guest artist and
/// one album's name is long enough to be elided in a narrow window.
fn grouped_playlist(selected: &[usize], focus: i32, playing: i32) {
    const ALBUMS: [(&str, &str, &str); 6] = [
        ("Nadia Reid", "2017", "Preservation"),
        ("Low", "2018", "Double Negative"),
        ("Grouper", "", "Ruins"),
        (
            "Bill Callahan",
            "2013",
            "Dream River (the long name of a deluxe edition, remastered)",
        ),
        ("Julia Holter", "2015", "Have You in My Wilderness"),
        ("Sufjan Stevens", "2005", "Illinois"),
    ];
    fake::with(|h| {
        h.pl.clear();
        h.pl_cols.clear();
        let mut keys = Vec::new();
        for (a, (artist, date, album)) in ALBUMS.iter().enumerate() {
            let key = if date.is_empty() {
                format!("{artist} - {album}")
            } else {
                format!("{artist} - [{date}] {album}")
            };
            for t in 1..=10 {
                let i = a * 10 + t;
                let guest = if i == 14 { " // Sharon Van Etten" } else { "" };
                h.pl.push(format!("{artist} - Song {t}"));
                keys.push(key.clone());
                put_cells(
                    h,
                    [
                        format!("{artist} - {album}"),
                        format!("{t}"),
                        format!("Song number {t} of {album}{guest}"),
                        length(i),
                    ],
                );
            }
        }
        let n = h.pl.len();
        h.pl_keys = Some(keys);
        // The other grouping presets' keys, as foobar2000 would format them (D-058): Grouper's
        // album has no date, so by date it is a blank group with no header.
        let preset = |g: crate::playlist::view::Grouping| {
            g.script()
                .expect("a grouping")
                .to_str()
                .expect("ASCII")
                .to_string()
        };
        use crate::playlist::view::Grouping as G;
        for (g, f) in [
            (G::Album, 0usize),
            (G::Artist, 1),
            (G::Directory, 2),
            (G::Date, 3),
        ] {
            let keys = ALBUMS
                .iter()
                .flat_map(|(artist, date, album)| {
                    let k = match f {
                        0 => album.to_string(),
                        1 => artist.to_string(),
                        2 => format!("D:\\Music\\{artist}\\{album}"),
                        _ => date.to_string(),
                    };
                    std::iter::repeat_n(k, 10)
                })
                .collect();
            h.pl_group_keys.insert(preset(g), keys);
        }
        h.pl_selected = vec![false; n];
        for i in selected {
            h.pl_selected[*i] = true;
        }
        h.pl_focus = focus;
        h.pl_playing = playing;
    });
}

/// A radio playlist of made-up internet streams (D-058): no tags, so every column but the title
/// formats empty (the track number too, with no `?`), and every group key is empty. `album`
/// puts a tagged album of four tracks before them.
fn stream_playlist(album: bool, playing: i32) {
    const STREAMS: [&str; 8] = [
        "Example Radio One Web",
        "Made-up Jazz Lounge HD",
        "Test Stream Classics",
        "Sample FM Eighties",
        "Placeholder Ambient 24/7",
        "Demo Talk Radio",
        "Fixture Beats Live",
        "Generated Folk Hour",
    ];
    fake::with(|h| {
        h.pl.clear();
        h.pl_cols.clear();
        let mut keys = Vec::new();
        if album {
            for t in 1..=4 {
                h.pl.push(format!("Nadia Reid - Song {t}"));
                keys.push("Nadia Reid - [2017] Preservation".to_string());
                put_cells(
                    h,
                    [
                        "Nadia Reid - Preservation".into(),
                        format!("{t}"),
                        format!("Song number {t} of Preservation"),
                        length(t),
                    ],
                );
            }
        }
        for s in STREAMS {
            h.pl.push(s.to_string());
            keys.push(String::new());
            put_cells(h, [String::new(), String::new(), s.into(), String::new()]);
        }
        let n = h.pl.len();
        h.pl_keys = Some(keys);
        h.pl_selected = vec![false; n];
        h.pl_focus = -1;
        h.pl_playing = playing;
    });
}

/// The column header's rectangle for column `k` of the app's playlist (D-058).
fn head_cell(a: &App, k: usize) -> Rect {
    let head = a.playlist_head_rect().expect("the column header shows");
    let list = a.playlist_rect().expect("a playlist");
    let x = (head.x..head.right())
        .step_by_f32()
        .find(|x| a.playlist.head_column_at(list, *x) == Some(k))
        .expect("the column has a header");
    let end = (x..head.right())
        .step_by_f32()
        .find(|x| a.playlist.head_column_at(list, *x) != Some(k))
        .unwrap_or(head.right());
    Rect::new(x, head.y, end - x, head.h)
}

/// Whole logical pixels from a range's start up to its end, for scanning a row of the header.
trait StepF32 {
    fn step_by_f32(self) -> std::vec::IntoIter<f32>;
}

impl StepF32 for std::ops::Range<f32> {
    fn step_by_f32(self) -> std::vec::IntoIter<f32> {
        let mut v = Vec::new();
        let mut x = self.start;
        while x < self.end {
            v.push(x);
            x += 1.0;
        }
        v.into_iter()
    }
}

/// A grouped playlist whose albums carry covers (D-021): one full album, two short ones that are
/// padded (one and three tracks), one with no art at all, one with a wide cover to letterbox and
/// one with a transparent PNG. `selected`, `focus` and `playing` index items as `grouped_playlist`
/// does.
fn art_playlist(selected: &[usize], focus: i32, playing: i32) {
    use crate::art::fixtures;
    // (artist, album, tracks, cover): None is an album with no art.
    const ALBUMS: [(&str, &str, usize, Option<&[u8]>); 6] = [
        ("Nadia Reid", "Preservation", 10, Some(fixtures::RGB)),
        ("Low", "Double Negative", 1, Some(fixtures::WIDE)),
        ("Grouper", "Ruins", 3, Some(fixtures::GREY)),
        ("Bill Callahan", "Dream River", 10, None),
        (
            "Julia Holter",
            "Have You in My Wilderness",
            8,
            Some(fixtures::ALPHA),
        ),
        ("Sufjan Stevens", "Illinois", 4, Some(fixtures::RGB)),
    ];
    fake::with(|h| {
        h.pl.clear();
        h.pl_cols.clear();
        h.art.clear();
        h.art_calls.clear();
        h.art_pending = false;
        h.art_drop = false;
        let mut keys = Vec::new();
        for (artist, album, tracks, cover) in ALBUMS {
            let key = format!("{artist} - {album}");
            let first = h.pl.len();
            if let Some(bytes) = cover {
                h.art.insert(first, bytes.to_vec());
            }
            for t in 1..=tracks {
                h.pl.push(format!("{artist} - Song {t}"));
                keys.push(key.clone());
                put_cells(
                    h,
                    [
                        format!("{artist} - {album}"),
                        format!("{t}"),
                        format!("Song number {t} of {album}"),
                        length(t),
                    ],
                );
            }
        }
        let n = h.pl.len();
        h.pl_keys = Some(keys);
        h.pl_selected = vec![false; n];
        for i in selected {
            h.pl_selected[*i] = true;
        }
        h.pl_focus = focus;
        h.pl_playing = playing;
    });
}

/// Changes the app's look as the dialog would, and applies it.
/// A window system that always shows the backdrop, for the backdrop's shots.
struct Shows;

impl mdshared_ui::frost::System for Shows {
    fn available(&mut self) -> bool {
        true
    }
    fn set(&mut self, _: mdshared_app::backdrop::Backdrop) -> bool {
        true
    }
}

fn set_look(a: &mut App, f: impl FnOnce(&mut crate::look::Look)) {
    f(&mut a.look);
    a.apply_look();
    a.pending.clear();
}

/// Opens the Look dialog's Custom accent picker as a click on its swatch does, and picks a
/// colour in its saturation and brightness square (D-048).
fn open_accent_picker(a: &mut App) {
    if !matches!(
        a.look.base.accent,
        mdshared_ui::appearance::AccentFrom::Custom(_)
    ) {
        a.look_outcome(mdshared_ui::settings::Outcome::Changed {
            id: crate::look::ID_ACCENT,
            value: mdshared_ui::settings::Value::Choice(3),
        });
    }
    // The rows are laid out by a paint: before it every control's rectangle is empty.
    a.paint();
    let i = a
        .look_form
        .as_ref()
        .expect("the Look dialog is open")
        .rows()
        .iter()
        .position(|r| r.id() == Some(crate::look::ID_CUSTOM))
        .expect("the Custom accent row");
    let sw = a.look_form.as_ref().expect("open").swatch_rect(i);
    click_at(a, sw.cx(), sw.cy());
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        Some(crate::look::ID_CUSTOM),
        "the picker opened"
    );
    let square = a
        .look_form
        .as_ref()
        .expect("open")
        .picker_layout()
        .expect("a picker")
        .square;
    click_at(a, square.x + square.w * 0.72, square.y + square.h * 0.62);
}

/// The Custom accent row's index in the open dialog.
fn custom_accent_row(a: &App) -> usize {
    a.look_form
        .as_ref()
        .expect("the Look dialog is open")
        .rows()
        .iter()
        .position(|r| r.id() == Some(crate::look::ID_CUSTOM))
        .expect("the Custom accent row")
}

/// A click in the Custom accent row's text field, which focuses the row (the field starts after
/// its 28 px swatch and the 6 px gap).
fn click_custom_field(a: &mut App) {
    let c = a
        .look_form
        .as_ref()
        .expect("the Look dialog is open")
        .control_rect(custom_accent_row(a));
    click_at(a, c.x + 46.0, c.cy());
}

/// Selects the Custom accent row's text and types `text` over it, as the user would.
fn type_custom_accent(a: &mut App, text: &str) {
    assert!(
        a.look_form
            .as_mut()
            .expect("the Look dialog is open")
            .focus_row(crate::look::ID_CUSTOM),
        "the row took the focus"
    );
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    assert!(a.key_down(0x41, ctrl), "the dialog had the key");
    for ch in text.chars() {
        a.char_in(ch);
    }
}

/// The first divider of the app's layout, for the hover and drag states.
fn first_splitter(a: &App) -> Splitter {
    let area = a.geom().main;
    a.lay
        .solve(area)
        .splitters()
        .into_iter()
        .next()
        .expect("the default layout has a divider")
}

fn click_at(a: &mut App, x: f32, y: f32) {
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    a.mouse_up(px, py);
}

/// foobar2000's playlists for the tab shots (D-037): `names` with item counts, `active` the one
/// shown, `playing` the one playback takes items from.
fn playlists(names: &[&str], active: i32, playing: i32) {
    fake::with(|h| {
        h.pls = names
            .iter()
            .enumerate()
            .map(|(i, n)| host::PlaylistInfo {
                name: n.to_string(),
                items: 12 + 37 * i,
                locks: 0,
            })
            .collect();
        h.pls_active = active;
        h.pls_playing = playing;
    });
}

const PLAYLISTS: [&str; 5] = [
    "Albums",
    "Library Viewer Selection",
    "Late night",
    "Radio",
    "New Playlist",
];

/// Playlist `i`'s contents menu as foobar2000 builds it for the tabs (D-080): the core's rows and
/// a component's in Utilities.
fn pls_contents(i: usize) {
    use crate::host::{CTX_COMMAND as C, CTX_POPUP as P, CTX_SEPARATOR as S};
    fake::with(|h| {
        h.pls_ctx.insert(
            i,
            vec![
                (C, 0, 0, 1, "Add to playback queue".into()),
                (C, 0, 0, 2, "Play".into()),
                (C, 0, 0, 3, "Open containing folder".into()),
                (P, 0, 0, -1, "Utilities".into()),
                (C, 1, 0, 4, "Save as playlist...".into()),
                (C, 1, 0, 5, "Detach from Spotify".into()),
                (P, 0, 0, -1, "ReplayGain".into()),
                (C, 1, 0, 6, "Scan per-file track gain".into()),
                (S, 0, 0, -1, String::new()),
                (C, 0, 0, 7, "Properties".into()),
            ],
        );
    });
}

/// The layout with the playlist manager where the album art is (D-037).
const MANAGER_LAYOUT: &str = "(mdplay-layout 1 (split h 0.25 150 0.75 240 (slot playlists) \
    (split v 0.7 200 0.3 100 (slot playlist) \
    (tabs 0 (slot now-playing) (slot spectrum) (slot console)))))";

/// The tabs of the whole-area tab stack a shot installed.
fn tab_rects(a: &App) -> Vec<Rect> {
    let area = a.geom().main;
    let solved = a.lay.solve(area);
    let SolvedKind::Tabs { tabs, .. } = &solved.kind else {
        panic!("the shot's layout is one tab stack");
    };
    tabs.clone()
}

fn hover_at(a: &mut App, x: f32, y: f32) {
    a.mouse_move((x * a.scale) as i32, (y * a.scale) as i32, false);
}

/// A right press and release at a logical point, then the host actions run as win.rs runs them.
fn right_click_at(a: &mut App, x: f32, y: f32, shift: bool) {
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.right_down(px, py);
    a.right_up(px, py, shift);
    a.apply_actions();
}

/// A left click at a logical point, then the host actions.
fn click_actions(a: &mut App, x: f32, y: f32) {
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    a.mouse_up(px, py);
    a.apply_actions();
}

/// Moves the motion clock on by `ms` in 10 ms frames, painting each, as the frame timer would.
fn frames_for(a: &mut App, ms: u64) {
    let mut left = ms;
    while left > 0 {
        let d = left.min(10);
        a.moving.clock.advance_ms(d);
        a.paint();
        left -= d;
    }
}

/// The rows mdplay puts above foobar2000's in the playlist's menu (D-085): a row of the fixture's
/// is found below them.
const OWN: usize = super::pledit::OWN_ROWS;

/// The menu that is open, for the shots that reach into its rows.
fn cascade(a: &App) -> &crate::ctxmenu::Cascade {
    a.ctx.as_ref().expect("a playlist menu is open")
}

/// Opens the playlist's menu at item `item`'s row, as a right click in the playlist does, and
/// paints once so its levels are placed and their rows known.
fn open_menu_at(a: &mut App, item: usize) {
    let r = a.playlist_rect().expect("the layout has a playlist");
    let row = a
        .playlist
        .item_rect(r, item)
        .unwrap_or_else(|| panic!("item {item} has no row in {r:?}"));
    right_click_at(a, row.cx(), row.cy(), false);
    assert!(a.ctx.is_some(), "the menu opened");
    a.paint();
}

/// The same, pressed near the left edge of the view: three cascaded levels then fit in the window
/// without one covering another.
fn open_menu_left(a: &mut App, item: usize) {
    let r = a.playlist_rect().expect("the layout has a playlist");
    let row = a
        .playlist
        .item_rect(r, item)
        .unwrap_or_else(|| panic!("item {item} has no row in {r:?}"));
    right_click_at(a, r.x + 90.0, row.cy(), false);
    assert!(a.ctx.is_some(), "the menu opened");
    a.paint();
}

/// The radio dot, the tooltips and the keyboard's ring (D-063 to D-065), rendered through `shot`.
fn menu_and_tip_shots(shot: &mut dyn FnMut(&'static str, &mut App)) {
    let bar_host = || {
        host(Some((61.0, 245.0, false)));
        art_playlist(&[11, 12], 12, 1);
        fake::fake_main_menus();
    };
    let bar_app = |place: MenuBar, w: u32, h: u32, scale: f32| {
        let mut a = new_app(w, h, scale);
        a.reload_playlist();
        set_look(&mut a, |l| l.menubar = place);
        a.paint();
        a
    };
    let title_at = |a: &App, i: usize| a.title_rects()[i];

    // foobar2000's Playback menu with its Order submenu open (D-063): Stop after current checked
    // (a toggle: the check), the orders radio items (one of several: the dot), Shuffle chosen.
    // Then the same with no order chosen: a radio group with nothing chosen keeps no mark column
    // (D-090), as Layouts after a divider drag.
    for (chosen, name) in [(true, "menubar-radio"), (false, "menubar-radio-none")] {
        bar_host();
        fake::with(|h| {
            use crate::host::{CTX_CHECKED as C, CTX_COMMAND, CTX_POPUP, CTX_RADIO as R};
            h.mm_menus[3] = vec![
                (CTX_COMMAND, 0, 0, 0, "Play".into()),
                (CTX_COMMAND, 0, 0, 1, "Stop".into()),
                (CTX_COMMAND, 0, C, 2, "Stop after current".into()),
                (CTX_POPUP, 0, 0, -1, "Order".into()),
                (CTX_COMMAND, 1, R, 3, "Default".into()),
                (CTX_COMMAND, 1, R, 4, "Repeat (playlist)".into()),
                (
                    CTX_COMMAND,
                    1,
                    if chosen { R | C } else { R },
                    5,
                    "Shuffle (tracks)".into(),
                ),
                (CTX_COMMAND, 1, R, 6, "Random".into()),
            ];
        });
        let mut a = bar_app(MenuBar::Row, 1100, 700, 1.0);
        let r = title_at(&a, 3);
        click_at(&mut a, r.cx(), r.cy());
        a.apply_actions();
        a.paint();
        let row = cascade(&a).menu(0).expect("Playback").row_rect(3);
        a.mouse_move(row.cx() as i32, row.cy() as i32, false);
        a.dwell_elapsed();
        a.paint();
        assert_eq!(cascade(&a).levels(), 2, "Order opened");
        shot(name, &mut a);
    }

    // Tooltips (D-064), each after the pointer rested the wait on what has one.
    let rest = |a: &mut App, x: f32, y: f32| {
        hover_at(a, x, y);
        a.moving
            .clock
            .advance_ms(mdshared_ui::anim::document::TIP_DELAY.as_millis() as u64);
        a.tip_due();
        assert!(a.tip.shown().is_some(), "a tip shows at {x}, {y}");
        a.paint();
    };
    // The Next button's name under it.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.paint();
    let b = a.geom().buttons[crate::theme::ToolItem::Next as usize];
    rest(&mut a, b.cx(), b.cy());
    shot("tip-button", &mut a);
    check_shadow_sample(&mut a, "tooltip", &[(128, 108)]);
    check_toolkit_shadows(&mut a, "tip-button-no-shadow", shot);
    // A playlist's name its tab cuts off, whole under the tab.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    playlists(
        &[
            "Albums",
            "Everything added in the last month, by date",
            "Radio",
        ],
        0,
        2,
    );
    let mut a = new_app(1100, 700, 1.0);
    a.paint();
    let t = {
        let s = a.pls_strip_rect().expect("the strip shows");
        a.playlists.tab_rect(s, 1)
    };
    rest(&mut a, t.cx(), t.cy());
    shot("tip-tab", &mut a);
    // A tab stack too narrow for its titles: Now playing whole under its tab.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(
        Layout::parse(
            "(mdplay-layout 1 (split h 0.15 100 0.85 200              (tabs 0 (slot now-playing) (slot properties) (slot console)) (slot playlist)))",
        )
        .expect("a layout"),
    );
    a.paint();
    let t = {
        let solved = a.lay.solve(a.main_rect());
        match &solved.find(&[0]).expect("the stack").kind {
            crate::layout::SolvedKind::Tabs { tabs, .. } => tabs[0],
            _ => panic!("a tab stack"),
        }
    };
    rest(&mut a, t.cx(), t.cy());
    shot("tip-stack-tab", &mut a);
    // A title its column cuts off in a narrow window, whole under its cell.
    host(Some((61.0, 245.0, false)));
    fake::with(|h| {
        h.pl = vec!["one".into(), "two".into()];
        h.pl_cols.clear();
        put_cells(
            h,
            [
                "Artist - Album".into(),
                "1".into(),
                "A title far longer than this column can show // Guest Singer".into(),
                "3:00".into(),
            ],
        );
        put_cells(
            h,
            [
                "Artist - Album".into(),
                "2".into(),
                "Short".into(),
                "4:10".into(),
            ],
        );
        h.pl_selected = vec![false; 2];
        h.pl_focus = -1;
        h.pl_playing = -1;
    });
    let mut a = new_app(700, 500, 1.0);
    a.reload_playlist();
    a.paint();
    let cell = {
        let r = a.playlist_rect().expect("the view");
        let row = a.playlist.item_rect(r, 0).expect("the first row");
        let spans = crate::playlist::columns::spans(&crate::playlist::columns::COLUMNS, r.x, r.w);
        Rect::new(spans[3].0, row.y, spans[3].1, row.h)
    };
    rest(&mut a, cell.cx(), cell.cy());
    shot("tip-cell", &mut a);

    // The keyboard on the playlists' strip after Tab (D-065): the ring on the active tab.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    playlists(&PLAYLISTS, 1, 2);
    let mut a = new_app(1100, 700, 1.0);
    a.paint();
    assert!(a.key_unclaimed(0x09, Mods::NONE));
    a.paint();
    shot("focus-ring-playlists", &mut a);
    // Tab again and Right: the stack under the view, its second tab chosen and ringed.
    assert!(a.key_unclaimed(0x09, Mods::NONE));
    assert!(a.key_down(0x27, Mods::NONE));
    a.paint();
    shot("focus-ring-stack", &mut a);

    // A column name the header cuts (D-058), whole under it: the playlist alone, 300 px wide.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let mut a = new_app(300, 500, 1.0);
    a.set_layout(Layout::parse("(mdplay-layout 1 (slot playlist))").expect("a layout"));
    a.reload_playlist();
    a.paint();
    let (head, list) = (
        a.playlist_head_rect().expect("the header"),
        a.playlist_rect().expect("the rows"),
    );
    let x = (0..300)
        .map(|x| x as f32)
        .find(|x| a.playlist.head_column_at(list, *x) == Some(1))
        .expect("Artist/album")
        + 2.0;
    let rest = |a: &mut App, x: f32, y: f32| {
        hover_at(a, x, y);
        a.moving
            .clock
            .advance_ms(mdshared_ui::anim::document::TIP_DELAY.as_millis() as u64);
        a.tip_due();
        assert!(a.tip.shown().is_some(), "a tip shows at {x}, {y}");
        a.paint();
    };
    rest(&mut a, x, head.cy());
    shot("tip-head", &mut a);
    // The playing track's line cut short by the playlist's total on the right, whole above the
    // status bar (no room below it).
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    fake::with(|h| {
        h.status_text = concat!(
            "FLAC | 900 kbps | 44100 Hz | 1:01 / 4:05 | ",
            "Nadia Reid - Preservation - Song 3"
        )
        .into();
        // The playlist's total, the right side that cuts the track's line short.
        h.status_lengths = Some(vec![245.0; 14]);
    });
    let mut a = new_app(500, 400, 1.0);
    a.reload_playlist();
    a.refresh();
    a.read_status_summary();
    a.paint();
    let bar = a.geom().status;
    rest(&mut a, bar.x + 60.0, bar.cy());
    shot("tip-status", &mut a);
    // The seek bar's time under the pointer (D-131): over the bar at a third of the track, at
    // once, under the bar and following the pointer.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.paint();
    let seek = a.geom().seek;
    let track = seek.inset(6.0);
    hover_at(&mut a, track.x + track.w / 3.0, seek.cy());
    assert!(a.tip_fade_shows(), "the seek time shows");
    shot("seek-tip", &mut a);
    // The tab strip over one playlist, with the layout menu's option off (D-132).
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    playlists(&["Albums"], 0, 0);
    let mut a = new_app(1100, 700, 1.0);
    a.paint();
    assert_eq!(a.pls_strip_rect(), None, "hidden by default, as before");
    a.edit_command(crate::playlist::ELEMENT, super::edit::CMD_SINGLE_TAB);
    assert!(
        a.pls_strip_rect().is_some(),
        "the strip over the one playlist"
    );
    shot("playlist-single-tab", &mut a);
}

/// Sample the shadow just outside this overlay. Leave mdplay's other paint strengths
/// alone so the reference pixels differ only by the toolkit overlay shadows.
fn check_shadow_sample(a: &mut App, overlay: &str, points: &[(usize, usize)]) {
    let samples = |a: &App| -> Vec<[u8; 3]> {
        points
            .iter()
            .map(|&(x, y)| {
                let index = (y * a.bmp.width as usize + x) * 4;
                a.bmp.pixels[index..index + 3].try_into().unwrap()
            })
            .collect()
    };
    let actual = samples(a);
    let applied = a.toolkit_shadow;

    a.toolkit_shadow = 0.0;
    render(a);
    let background = samples(a);
    a.toolkit_shadow = 1.0;
    render(a);
    let full = samples(a);
    a.toolkit_shadow = applied;
    render(a);
    let (i, _) = background
        .iter()
        .zip(&full)
        .enumerate()
        .max_by_key(|(_, (bg, fg))| {
            (0..3)
                .map(|c| i16::from(bg[c]) - i16::from(fg[c]))
                .max()
                .unwrap()
        })
        .unwrap();
    let (actual, background, full) = (actual[i], background[i], full[i]);

    // Calculate the expected darkening from the reference pixels, without asking a
    // painter to render at an expected scale of 60%.
    assert!(
        (0..3).any(|c| i16::from(background[c]) - i16::from(full[c]) >= 8),
        "{overlay}: the sample must contain a visible shadow"
    );
    for c in 0..3 {
        let full_darkening = f32::from(background[c]) - f32::from(full[c]);
        let actual_darkening = f32::from(background[c]) - f32::from(actual[c]);
        assert!(
            (actual_darkening - 0.6 * full_darkening).abs() <= 1.0,
            "{overlay}: one 60% multiplication in channel {c}, got {actual_darkening} from {full_darkening}"
        );
    }
}

fn shadow_points(card: Rect) -> [(usize, usize); 4] {
    [
        (card.cx() as usize, (card.y - 2.0) as usize),
        (card.cx() as usize, (card.bottom() + 2.0) as usize),
        ((card.x - 2.0) as usize, card.cy() as usize),
        ((card.right() + 2.0) as usize, card.cy() as usize),
    ]
}

/// Compare the actual Look row against the toolkit's zero and original scale. Force
/// the reference scale independently of the path that applies a Look change.
fn check_toolkit_shadows(
    a: &mut App,
    zero_shot: &'static str,
    shot: &mut dyn FnMut(&'static str, &mut App),
) {
    let change = |a: &mut App, number| {
        let id = crate::look::ID_SHADOW;
        let value = mdshared_ui::settings::Value::Number(number);
        if let Some(form) = &mut a.look_form {
            form.set_value(id, value.clone());
        }
        a.look_outcome(mdshared_ui::settings::Outcome::Changed { id, value });
        render(a);
    };

    change(a, 100);
    let full = a.bmp.pixels.clone();
    a.toolkit_shadow = 1.0;
    render(a);
    assert!(
        a.bmp.pixels == full,
        "{zero_shot}: 100% matches the original shadow"
    );

    change(a, 0);
    let zero = a.bmp.pixels.clone();
    a.toolkit_shadow = 0.0;
    render(a);
    assert!(a.bmp.pixels == zero, "{zero_shot}: 0% hides the shadow");
    assert!(zero != full, "{zero_shot}: the fixture shows a shadow");
    shot(zero_shot, a);
}

/// Paints a state and returns the time of a second, warm paint in milliseconds (the first one
/// loads the fonts).
fn render(a: &mut App) -> f64 {
    let shadow = crate::theme::ShadowScale::borrow();
    a.paint_with_shadows(&shadow);
    a.dirty = true;
    let t = Instant::now();
    a.paint_with_shadows(&shadow);
    t.elapsed().as_secs_f64() * 1000.0
}

#[test]
fn shots_measure_grouped_100k_playlist() {
    use crate::playlist::{rows::Row, view::Grouping};
    const COUNT: usize = 100_000;
    host(None);
    let spec = Grouping::ArtistThenAlbum.spec().unwrap();
    fake::with(|h| {
        h.pl = vec!["Track title".into(); COUNT];
        h.pl_selected = vec![false; COUNT];
        h.pl_group_keys.insert(
            spec.key.to_str().unwrap().into(),
            (0..COUNT)
                .map(|i| format!("Artist {}", i / 10_000))
                .collect(),
        );
        h.pl_group_keys.insert(
            spec.sub.as_ref().unwrap().0.to_str().unwrap().into(),
            (0..COUNT).map(|i| format!("Album {i}")).collect(),
        );
    });
    for scale in [1.0, 1.5] {
        let mut a = new_app((1100.0 * scale) as u32, (700.0 * scale) as u32, scale);
        a.set_grouping(Grouping::ArtistThenAlbum);
        for name in ["expanded", "folded"] {
            if name == "folded" {
                assert!(a.playlist.toggle_header(Row::Header(0)));
                a.reload_playlist();
            }
            let mut samples: Vec<_> = (0..20).map(|_| render(&mut a)).collect();
            samples.sort_by(f64::total_cmp);
            println!(
                "100k nested groups {name} {scale:.1}x: warm paint median {:.2} ms, max {:.2} ms ({} frames)",
                samples[samples.len() / 2],
                samples[samples.len() - 1],
                samples.len(),
            );
        }
    }
}

#[test]
fn clipping_the_picker_shadow_matches_an_unclipped_form() {
    host(None);
    let mut a = new_app(1650, 1050, 1.5);
    a.choose(Choice::Look);
    open_accent_picker(&mut a);
    let mut form = a.look_form.take().unwrap();
    let shadow = crate::theme::ShadowScale::borrow();
    for (w, h, dpi) in [(1650, 1050, 1.5), (801, 551, 1.25), (1100, 700, 1.0)] {
        let window = Rect::new(0.0, 0.0, w as f32 / dpi, h as f32 / dpi);
        for _ in 0..2 {
            let mut actual = Bitmap::new(w, h);
            actual.clear([59, 86, 143]);
            let mut expected = actual.clone();
            shadow.set(0.6);
            lookform::paint_form(
                &mut form,
                &mut Painter::new(&mut actual, &mut a.gfx, dpi),
                &a.skin.pal,
                window,
                true,
                &shadow,
                0.6,
            );
            assert_eq!(mdshared_ui::gfx::shadow_scale(), 0.6);
            form.draw(
                &mut Painter::new(&mut expected, &mut a.gfx, dpi),
                &a.skin.pal,
                window,
                true,
            );
            assert!(actual.pixels == expected.pixels, "form at {w}×{h}, {dpi}");
        }
    }
}

#[test]
fn clipping_the_edit_menu_backdrop_matches_the_whole_form() {
    for (w, h, dpi, nested) in [(1650, 1050, 1.5, false), (801, 551, 1.25, true)] {
        host(None);
        let mut a = new_app(w, h, dpi);
        a.choose(Choice::Look);
        if nested {
            open_accent_picker(&mut a);
        }
        let style = a.scaled_form_style();
        let mut form = a.look_form.take().unwrap();
        let window = Rect::new(0.0, 0.0, w as f32 / dpi, h as f32 / dpi);
        let mut actual = Bitmap::new(w, h);
        actual.clear([59, 86, 143]);
        let mut expected = actual.clone();
        let pal = &a.skin.pal;
        let shadow = theme::ShadowScale::borrow();
        shadow.set(0.6);
        lookform::paint_form_behind_menu(
            &mut form,
            &mut Painter::new(&mut actual, &mut a.gfx, dpi),
            pal,
            window,
            true,
            style,
            (&shadow, 0.6),
        );
        form.draw(
            &mut Painter::new(&mut expected, &mut a.gfx, dpi),
            pal,
            window,
            true,
        );
        assert!(actual.pixels == expected.pixels, "form at {w}×{h}, {dpi}");
    }
}

fn open_timed_look_edit_menu(a: &mut App) {
    set_look(a, |l| {
        l.base.accent = mdshared_ui::appearance::AccentFrom::Custom(l.custom)
    });
    a.choose(Choice::Look);
    a.paint();
    let r = a
        .look_form
        .as_ref()
        .unwrap()
        .control_rect(custom_accent_row(a));
    right_click_at(a, r.right() - 20.0, r.cy(), false);
    assert!(a.look_text_menu.is_some());
}

fn open_timed_palette(a: &mut App) {
    assert!(a.key_unclaimed(0x50, ctrl_shift()));
    a.apply_actions();
    assert!(a.palette_open());
}

fn check_popup_covered_shadow(open: fn(&mut App)) {
    host(None);
    fake::fake_main_menus();
    let mut a = new_app(1650, 1050, 1.5);
    open(&mut a);
    for (scale, expected) in [(0.0, false), (0.6, true), (1.0, false)] {
        a.toolkit_shadow = scale;
        a.dirty = true;
        let before = popup_shadow::covered_shadow_strips();
        a.paint();
        assert_eq!(
            popup_shadow::covered_shadow_strips() > before,
            expected,
            "covered shadow strips at scale {scale}"
        );
    }
}

#[test]
fn palette_paint_uses_covered_shadow() {
    check_popup_covered_shadow(open_timed_palette);
}

#[test]
fn look_edit_menu_paint_uses_covered_shadow() {
    check_popup_covered_shadow(open_timed_look_edit_menu);
}

#[test]
fn overlay_timing_selector_rejects_a_typo() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "ui::shots::overlay_paint_timings", "--nocapture"])
        .env("MDPLAY_OVERLAY_TIMINGS", "edit_menu")
        .output()
        .unwrap();
    assert!(!output.status.success(), "an unknown selector passed");
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("unknown MDPLAY_OVERLAY_TIMINGS selector"),
        "{error}"
    );
    assert!(
        error.contains("1 (all), picker, tooltip, edit-menu, palette"),
        "{error}"
    );
}

/// Use an optimized build and an idle machine for this optional, off-screen benchmark.
#[test]
fn overlay_paint_timings() {
    let Some(selection) = std::env::var_os("MDPLAY_OVERLAY_TIMINGS") else {
        return;
    };
    let selection = selection.to_string_lossy();
    let overlays = ["picker", "tooltip", "edit-menu", "palette"];
    assert!(
        selection == "1" || overlays.contains(&selection.as_ref()),
        "unknown MDPLAY_OVERLAY_TIMINGS selector {selection:?}. Valid selectors are 1 (all), {}",
        overlays.join(", ")
    );

    let mut measured_frames = 0;
    let mut over_budget = Vec::new();
    for (w, h, dpi) in [(1100, 700, 1.0), (1650, 1050, 1.5)] {
        for overlay in overlays {
            if selection != "1" && selection != overlay {
                continue;
            }
            host(Some((61.0, 245.0, false)));
            grouped_playlist(&[14, 15, 16], 15, 12);
            fake::fake_main_menus();
            let mut a = new_app(w, h, dpi);
            set_look(&mut a, |l| {
                l.base.accent = mdshared_ui::appearance::AccentFrom::Custom(l.custom);
            });
            match overlay {
                "picker" => {
                    a.choose(Choice::Look);
                    open_accent_picker(&mut a);
                }
                "tooltip" => {
                    a.paint();
                    let b = a.geom().buttons[crate::theme::ToolItem::Next as usize];
                    hover_at(&mut a, b.cx(), b.cy());
                    a.moving
                        .clock
                        .advance_ms(mdshared_ui::anim::document::TIP_DELAY.as_millis() as u64);
                    a.tip_due();
                    assert!(a.tip.shown().is_some());
                }
                "edit-menu" => open_timed_look_edit_menu(&mut a),
                "palette" => open_timed_palette(&mut a),
                _ => unreachable!(),
            }

            // Isolate the toolkit multiplier while leaving the rest of Look at its default.
            // The reverted case also restores the Look card's explicit style from main.
            let strengths: &[(&str, f32)] = if overlay == "picker" {
                &[("0.0", 0.0), ("0.6", 0.6), ("1.0", 1.0), ("reverted", 1.0)]
            } else {
                &[("0.6", 0.6)]
            };
            for &(label, strength) in strengths {
                a.toolkit_shadow = strength;
                if label == "reverted" {
                    a.look_form.as_mut().unwrap().set_style(a.look.form_style());
                }
                // The toolkit scale is process-wide. Acquire the test-only lock before
                // warmup so waiting for another test's painter is outside the measurement.
                let shadow = theme::ShadowScale::borrow();
                for _ in 0..5 {
                    a.dirty = true;
                    a.paint_with_shadows(&shadow);
                }
                let mut frames = [0.0; 121];
                for ms in &mut frames {
                    a.dirty = true;
                    let start = Instant::now();
                    a.paint_with_shadows(&shadow);
                    *ms = start.elapsed().as_secs_f64() * 1000.0;
                    measured_frames += 1;
                }
                frames.sort_by(f64::total_cmp);
                let [median, p95, max] = [frames[60], frames[114], frames[120]];
                if dpi == 1.5 && strength == 0.6 {
                    let (sample, ms) = match overlay {
                        "picker" => ("median", median),
                        "edit-menu" | "palette" => ("p95", p95),
                        _ => ("", 0.0),
                    };
                    if ms >= 8.0 {
                        over_budget.push(format!("{overlay} {sample} {ms:.2} ms"));
                    }
                }
                println!(
                    "overlay {overlay} {dpi:.1}x {label}: median {:.2} ms, p95 {:.2} ms, max {:.2} ms",
                    median, p95, max,
                );
            }
        }
    }
    assert!(
        measured_frames > 0,
        "MDPLAY_OVERLAY_TIMINGS={selection:?} measured zero frames. Valid selectors are 1 (all), {}",
        overlays.join(", ")
    );
    assert!(
        over_budget.is_empty(),
        "150% default Shadows exceeded the 8 ms paint budget: {}",
        over_budget.join(", ")
    );
}

#[test]
fn the_shots_render_and_each_state_looks_different() {
    // One long function of a couple of hundred states, each its own `App` on the stack: it runs on
    // a thread with room for them, rather than the test harness's 2 MiB default (the fake host
    // and the clock are per thread, so nothing is shared with the harness's thread).
    std::thread::Builder::new()
        .name("shots".into())
        .stack_size(64 << 20)
        .spawn(render_every_shot)
        .expect("a thread for the shots")
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e));
}

fn render_every_shot() {
    let out = std::env::var_os("MDPLAY_SHOTS_DIR").map(std::path::PathBuf::from);
    let mut frames: Vec<(&str, Vec<u8>, f64)> = Vec::new();
    let mut shot = |name: &'static str, a: &mut App| {
        let ms = render(a);
        // The backdrop's shots: the frosted chrome laid over a made-up backdrop, as the
        // compositor would show it (the frame itself is drawn as for the window).
        if name.starts_with("backdrop-") && a.frosted().is_some() {
            frost::preview(a);
        }
        // A menu over a hosted element: a made-up element, cut and shaded as its window is.
        if name.starts_with("hosted-menu-") {
            shade::preview(a);
        }
        if let Some(dir) = &out {
            a.bitmap()
                .write_png(&dir.join(format!("{name}.png")))
                .expect("write the PNG");
        }
        frames.push((name, a.bitmap().pixels.clone(), ms));
    };

    let verse = "A map of midnight in the rain\nOne hinge singing in the wind\nWe count the rooftops turning blue\nThe paper harbour folds in two\n\nI keep a lantern by the stairs\nAnd watch the sky unspool a thousand different shades of amber over sleeping rails and the rooftops beyond the harbour wall\nA silver thread across the square\n\nAnother wave of window light\nSmall clocks stir in painted towers\nTurn the key and let the morning in\nThe warm brass hums beneath my hand\nAnd every shadow finds a door\n\nThe empty platform fills with air\nA last grey ribbon on the hill\nWe mark the distance with a bell\nAnd leave the paper boats to sail";
    for (i, name) in NAMES[..10].iter().enumerate() {
        let light = i % 2 == 1;
        let scale = if light { 1.5 } else { 1. };
        host(Some((25., 128., false)));
        let text = match i {
            2 | 3 => verse.into(),
            4..=7 => String::new(),
            _ => verse
                .lines()
                .enumerate()
                .map(|(i, s)| format!("[{:02}:{:02}]{s}\n", i * 5 / 60, i * 5 % 60))
                .collect::<String>(),
        };
        fake::with(|h| {
            if matches!(i, 0 | 3 | 5 | 6 | 8) {
                h.np_art = Some(crate::art::fixtures::RGB.to_vec())
            }
            h.title_text.clear();
            h.np_texts.insert(
                panes::NOW_SCRIPT.into(),
                "Rooftop Atlas\tSignal Paper\tNorth  ·  2026".into(),
            );
            h.np_texts
                .insert(panes::CAPTION_SCRIPT.into(), "North\tSignal Paper".into());
            h.np_texts.insert(
                panes::LIVE_SCRIPT.into(),
                "FLAC  ·  stereo\t0:25 / 2:08".into(),
            );
            h.profile_path = std::env::temp_dir()
                .join("mdplay-shots-invented")
                .to_string_lossy()
                .into_owned();
            h.np_texts
                .insert(panes::KEY_SCRIPT.into(), "harbour".into());
            h.np_texts
                .insert("[$meta(artist)]".into(), "Signal Paper".into());
            h.np_texts
                .insert("[$meta(title)]".into(), "Rooftop Atlas".into());
            h.np_texts.insert("[$meta(SYNCED LYRICS)]".into(), text);
        });
        let mut a = new_app((1100. * scale) as u32, (700. * scale) as u32, scale);
        let mut tree = a.lay.clone();
        assert!(tree.replace("playlist", "lyrics"));
        a.set_layout(tree);
        if light {
            set_look(&mut a, |l| {
                l.base.scheme = mdshared_ui::appearance::Scheme::Light
            })
        }
        a.event(host::EV_READY, 0.);
        a.event(host::EV_ART, 0.);
        if !matches!(i, 6 | 7) {
            a.event(host::EV_LYRICS, 0.)
        }
        a.paint();
        frames_for(&mut a, 350);
        if i >= 8 {
            if i == 9 {
                a.panes.lyrics.sample_choices()
            }
            let r = a.pane_rect("lyrics").unwrap();
            a.open_lyrics_menu(r.x + 30., r.y + 20.);
            frames_for(&mut a, 350);
        }
        shot(name, &mut a);
    }

    host(None);
    let mut settings = new_app(1100, 700, 1.);
    settings.open_look();
    settings.paint();
    settings.select_look_page(5);
    settings.paint();
    assert!(
        settings
            .look_form
            .as_mut()
            .unwrap()
            .focus_row(crate::look::ID_LRCLIB)
    );
    shot("lyrics-look", &mut settings);

    // A generated paper landscape, also used for the exclusive Save question.
    let dir = std::env::temp_dir().join(format!("mdplay-shot-cover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let track = dir.join("harbour.flac");
    std::fs::write(&track, []).unwrap();
    std::fs::write(dir.join("cover.png"), []).unwrap();
    for (i, name) in NAMES[11..27].iter().enumerate() {
        let scale = if i % 2 == 1 { 1.5 } else { 1. };
        let state = i / 2;
        host(Some((25., 128., false)));
        fake::with(|h| {
            h.title_text.clear();
            h.playing_path = track.to_string_lossy().into_owned();
            h.np_art = Some(crate::artwork::landscape(512));
            h.np_art_kinds
                .insert(1, crate::art::fixtures::WIDE.to_vec());
            h.np_texts
                .insert(panes::KEY_SCRIPT.into(), "Harbour".into());
            h.np_texts.insert(
                panes::NOW_SCRIPT.into(),
                "Rooftop Atlas\tSignal Paper\tNorth".into(),
            );
            if state != 2 {
                let lines = verse
                    .lines()
                    .enumerate()
                    .map(|(j, s)| format!("[00:{:02}]{s}\n", j * 3))
                    .collect();
                h.np_texts.insert("[$meta(SYNCED LYRICS)]".into(), lines);
            }
        });
        let mut a = new_app((1100. * scale) as u32, (760. * scale) as u32, scale);
        set_look(&mut a, |l| {
            l.show_lyrics = matches!(state, 1 | 2 | 4);
            if scale > 1. {
                l.base.scheme = mdshared_ui::appearance::Scheme::Light
            }
        });
        let mut tree = a.lay.clone();
        assert!(tree.replace("playlist", "lyrics"));
        a.set_layout(tree);
        a.event(host::EV_READY, 0.);
        a.event(host::EV_LYRICS, 0.);
        a.paint();
        let r = a.pane_rect("lyrics").unwrap();
        match state {
            3 => hover_at(&mut a, r.right() - 46., r.bottom() - 18.),
            4 | 5 | 7 => {
                if state == 7 {
                    a.gallery_command(super::gallery::NEXT);
                    frames_for(&mut a, 350);
                }
                a.open_lyrics_menu(r.x + 22., r.y + 16.);
                a.paint();
                frames_for(&mut a, 350);
                if state == 5 {
                    let menu = cascade(&a).menu(0).unwrap();
                    let row = menu.row_rect(
                        menu.items
                            .iter()
                            .position(|item| item.label.replace('&', "") == "Save to album folder")
                            .unwrap(),
                    );
                    click_actions(&mut a, row.cx(), row.cy());
                    a.paint();
                    assert_eq!(cascade(&a).levels(), 2);
                }
            }
            6 => {
                a.open_look();
                a.paint();
                a.select_look_page(5);
                a.paint();
                assert!(
                    a.look_form
                        .as_mut()
                        .unwrap()
                        .focus_row(crate::look::ID_AUDIO_DB)
                );
            }
            _ => {}
        }
        frames_for(&mut a, 350);
        shot(name, &mut a);
    }
    std::fs::remove_dir_all(dir).unwrap();

    // Stopped.
    host(None);
    let mut a = new_app(1100, 700, 1.0);
    shot("stopped", &mut a);

    // Playing, a minute into a four-minute track.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    shot("playing", &mut a);
    let lay = a.geom();

    // A seek in progress, held at three quarters.
    let track = lay.seek.inset(6.0);
    let (px, py) = ((track.x + track.w * 0.75) as i32, lay.seek.cy() as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    shot("seek-drag", &mut a);
    a.cancel_drag();

    // Volume being dragged to about -40 dB.
    let track = lay.volume.inset(8.0);
    let (px, py) = ((track.x + track.w * 0.4) as i32, lay.volume.cy() as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    shot("volume-drag", &mut a);
    a.cancel_drag();

    // Paused.
    host(Some((61.0, 245.0, true)));
    let mut a = new_app(1100, 700, 1.0);
    hover_at(&mut a, lay.buttons[1].cx(), lay.buttons[1].cy());
    shot("paused", &mut a);

    // The playback order dropdown open, a row highlighted.
    host(Some((61.0, 245.0, false)));
    fake::with(|h| h.order = 3);
    let mut a = new_app(1100, 700, 1.0);
    click_at(&mut a, lay.order.cx(), lay.order.cy());
    a.paint();
    a.key_down(0x28, Mods::NONE);
    a.key_down(0x28, Mods::NONE);
    shot("order-open", &mut a);

    // The main menu (≡) open.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    click_at(&mut a, lay.menu.cx(), lay.menu.cy());
    a.paint();
    a.key_down(0x28, Mods::NONE);
    shot("menu-open", &mut a);

    // foobar2000's menu hint in the status bar.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    a.set_status_override(Some("Open the Preferences dialog".into()));
    shot("status-override", &mut a);

    // Status: fallback to the whole playlist, a multiple selection, a pending large summary,
    // marks without the order field, a custom script alone, a hidden bar and the Look controls.
    for (scheme, names) in [
        (
            mdshared_ui::appearance::Scheme::Dark,
            [
                "status-playlist",
                "status-selection",
                "status-pending",
                "status-indicators",
                "status-custom",
                "status-hidden",
                "look-status-settings",
            ],
        ),
        (
            mdshared_ui::appearance::Scheme::Light,
            [
                "status-playlist-light",
                "status-selection-light",
                "status-pending-light",
                "status-indicators-light",
                "status-custom-light",
                "status-hidden-light",
                "look-status-settings-light",
            ],
        ),
    ] {
        use crate::{
            look::*,
            theme::{ToolItem, ToolList},
        };
        use mdshared_ui::settings::Value;
        host(Some((61.0, 245.0, false)));
        active_playlist(4, &[0], 0, 0);
        fake::with(|h| h.status_lengths = Some(vec![180.0, 185.0, 396.0, 39.0]));
        let mut a = new_app(1100, 700, 1.0);
        set_look(&mut a, |l| l.base.scheme = scheme);
        shot(names[0], &mut a);
        fake::with(|h| h.pl_selected = vec![true, true, true, false]);
        a.event(host::EV_SELECTION, 0.0);
        shot(names[1], &mut a);
        fake::with(|h| h.status_pending = true);
        a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
        shot(names[2], &mut a);
        fake::with(|h| {
            h.status_pending = false;
            h.status_flags = 3;
            h.order = 2;
        });
        set_look(&mut a, |l| {
            l.toolbar = ToolList::new(
                ToolItem::ALL
                    .into_iter()
                    .filter(|&item| item != ToolItem::Order),
            );
        });
        a.event(host::EV_STATUS_FLAGS, 0.0);
        a.event(host::EV_STATUS_TOTAL, 0.0);
        a.refresh();
        shot(names[3], &mut a);
        let script = "%artist% — %title%";
        fake::with(|h| {
            h.status_formats
                .insert(script.into(), Some("Artist — Song".into()))
        });
        for (id, value) in [
            (ID_STATUS_FORMAT, Value::Text(script.into())),
            (ID_STATUS_SUMMARY, Value::Bool(false)),
            (ID_STATUS_MARKS, Value::Bool(false)),
        ] {
            a.look.set(id, &value);
        }
        a.status_settings_changed();
        shot(names[4], &mut a);
        a.look.set(ID_STATUS_TRACK, &Value::Bool(false));
        a.status_settings_changed();
        shot(names[5], &mut a);
        a.open_look();
        a.paint();
        a.select_look_page(5);
        assert!(a.look_form.as_mut().unwrap().focus_row(ID_STATUS_FORMAT));
        shot(names[6], &mut a);
    }

    // The narrowest window.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(MIN_W as u32, MIN_H as u32, 1.0);
    shot("narrow", &mut a);

    // 150% scale: the same layout in 1.5x the pixels.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1650, 1050, 1.5);
    shot("scale-150", &mut a);

    // A track over an hour (hours in the time) and a very long status line.
    host(Some((3725.0, 7384.0, false)));
    fake::with(|h| {
        h.status_text = "FLAC | 1411 kbps | 96000 Hz | 5.1 surround | 1:02:05 / 2:03:04 | ReplayGain track -7.2 dB | a very long extra field that does not fit in the window at all | and another one after it, to be cut off at the right edge".into();
    });
    let mut a = new_app(1100, 700, 1.0);
    shot("long-title-hour", &mut a);

    // The layout as it ships, in a window with room to see all of it.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1400, 900, 1.0);
    shot("layout-default", &mut a);

    // The vertical divider between the album art and the playlist, hovered.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    let sp = first_splitter(&a);
    hover_at(&mut a, sp.rect.cx(), sp.rect.cy());
    shot("layout-splitter-hover", &mut a);

    // The horizontal divider in the right column (between the playlist and the tab stack),
    // hovered: its band runs across, not down.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    let sp = a
        .lay
        .solve(a.geom().main)
        .splitters()
        .into_iter()
        .find(|s| s.dir == crate::layout::Dir::V)
        .expect("the default layout has a horizontal divider");
    hover_at(&mut a, sp.rect.cx(), sp.rect.cy());
    shot("layout-splitter-hover-h", &mut a);

    // The same divider dragged 140 px to the right: the columns resize, minima kept.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    let sp = first_splitter(&a);
    let (x, y) = (sp.rect.cx(), sp.rect.cy());
    a.mouse_down(x as i32, y as i32);
    a.mouse_move((x + 140.0) as i32, y as i32, true);
    shot("layout-splitter-drag", &mut a);
    a.mouse_up((x + 140.0) as i32, y as i32);

    // A layout that is one tab stack, with its second tab showing.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (tabs 1 (slot playlist) (slot album-art) (slot console)))")
            .expect("the format"),
    );
    shot("layout-tabs", &mut a);

    // The same stack with the pointer over a tab that is not showing.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art) (slot console)))")
            .expect("the format"),
    );
    let tabs = tab_rects(&a);
    hover_at(&mut a, tabs[1].cx(), tabs[1].cy());
    shot("layout-tab-hover", &mut a);

    // A tab clicked: the third one now shows, its content replaced.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art) (slot console)))")
            .expect("the format"),
    );
    let tabs = tab_rects(&a);
    click_at(&mut a, tabs[2].cx(), tabs[2].cy());
    shot("layout-tab-click", &mut a);

    // The playlist element in its own tab stack, empty: the strip above the empty message.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(
        Layout::parse(
            "(mdplay-layout 1 (split h 0.25 150 0.75 240 (slot album-art) (tabs 0 (slot playlist) (slot console))))",
        )
        .expect("the format"),
    );
    shot("playlist-empty", &mut a);

    // Five hundred rows, scrolled down to the middle: the scrollbar and the rows that came in.
    host(Some((61.0, 245.0, false)));
    active_playlist(500, &[], -1, 260);
    let mut a = new_app(1100, 700, 1.0);
    let main = a.geom().main;
    let (px, py) = (main.cx() as i32, (main.y + 40.0) as i32);
    a.wheel(px, py, -60.0);
    shot("playlist-many", &mut a);

    // The same rows with the scrollbar thumb held mid-drag: the thumb is drawn pressed.
    host(Some((61.0, 245.0, false)));
    active_playlist(500, &[], -1, 260);
    let mut a = new_app(1100, 700, 1.0);
    let r = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    let (bx, by) = ((r.right() - 4.0) as i32, (r.y + 5.0) as i32);
    a.mouse_move(bx, by, false);
    a.mouse_down(bx, by);
    a.mouse_move(bx, (r.y + r.h * 0.5) as i32, true);
    assert!(a.playlist.is_dragging(), "the thumb is held");
    shot("playlist-scrollbar-drag", &mut a);
    a.mouse_up(bx, (r.y + r.h * 0.5) as i32);

    // Idle hover widens the thumb. On the track, a held press pages down twice
    // before this frame. The pointer stays below the thumb on the track.
    host(None);
    active_playlist(100_000, &[], -1, -1);
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("playlist visible");
    let x = (r.right() - 4.0) as i32;
    let y = (r.y + 6.0) as i32;
    a.mouse_move(x, y, false);
    assert!(a.scrollbar_deadline().is_none());
    shot("playlist-scrollbar-hover", &mut a);
    let track_y = (r.bottom() - 6.0) as i32;
    a.mouse_down(x, track_y);
    a.scrollbar_tick(a.scrollbar_deadline().expect("track press armed"));
    assert_eq!(a.playlist.scroll(), f64::from(r.h) * 2.0);
    shot("playlist-scrollbar-track-repeat", &mut a);
    a.mouse_up(x, track_y);

    // Keep the dimensions and row fixture fixed while timing paging and thumb drags.
    // Each frame is timed after the input has loaded the visible rows.
    for scale in [1.0, 1.5] {
        let mut a = new_app((1100.0 * scale) as u32, (700.0 * scale) as u32, scale);
        let r = a.playlist_rect().expect("playlist visible");
        let x = ((r.right() - 4.0) * scale) as i32;
        let top = ((r.y + 6.0) * scale) as i32;
        let bottom = ((r.bottom() - 6.0) * scale) as i32;
        let samples = |times: &mut Vec<f64>, kind| {
            times.sort_by(f64::total_cmp);
            println!(
                "100k scrollbar {kind} {scale:.1}x: warm paint median {:.2} ms, max {:.2} ms ({} frames)",
                times[times.len() / 2],
                times[times.len() - 1],
                times.len()
            );
        };
        a.mouse_down(x, bottom);
        let mut paging = (0..20)
            .map(|_| {
                a.scrollbar_tick(a.scrollbar_deadline().expect("track repeats"));
                render(&mut a)
            })
            .collect();
        samples(&mut paging, "paging");
        a.mouse_up(x, bottom);
        a.wheel(x - 20, top, 100_000.0);
        a.mouse_down(x, top);
        assert!(a.playlist.is_dragging());
        let mut drag = (1..=20)
            .map(|step| {
                a.mouse_move(x, top + (bottom - top) * step / 20, true);
                render(&mut a)
            })
            .collect();
        samples(&mut drag, "dragging");
        a.mouse_up(x, bottom);
    }

    // Appending a track keeps the thumb wide under a pointer that has not moved.
    host(None);
    active_playlist(40, &[2], 2, -1);
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("playlist visible");
    a.mouse_move((r.right() - 4.0) as i32, (r.y + 6.0) as i32, false);
    active_playlist(41, &[2], 2, -1);
    a.event(crate::host::EV_PLAYLIST, 0.0);
    assert!(
        a.playlist.scrollbar_hovered(),
        "the pointer stayed over the updated bar"
    );
    shot("playlist-scrollbar-hover-after-append", &mut a);

    // A selection of three rows, one of them the focus, and the playing mark on another.
    host(Some((61.0, 245.0, false)));
    active_playlist(14, &[2, 3, 4], 3, 1);
    let mut a = new_app(1100, 700, 1.0);
    shot("playlist-selection", &mut a);

    // A tab stack that holds the playlist, the playlist's tab newly chosen: its rows are drawn at
    // once, with no event in between (the tab press reads them).
    host(Some((61.0, 245.0, false)));
    active_playlist(40, &[3], 3, 1);
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (tabs 0 (slot album-art) (slot playlist) (slot console)))")
            .expect("the format"),
    );
    let tabs = tab_rects(&a);
    click_at(&mut a, tabs[1].cx(), tabs[1].cy());
    shot("playlist-tab", &mut a);

    // Forty tracks in their five columns, flat: right-aligned numbers and durations, the playing
    // mark on row 1, the selection and focus on row 3.
    host(Some((61.0, 245.0, false)));
    active_playlist(40, &[3], 3, 1);
    let mut a = new_app(1100, 700, 1.0);
    shot("playlist-columns", &mut a);

    // Six albums, each under its header: an album with no date, a track with a guest, the
    // playing mark on item 12, items 14 to 16 selected and the focus on 15.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    assert_eq!(a.playlist.rows(), 66, "six headers");
    shot("playlist-grouped", &mut a);

    // The same scrolled 13.5 rows: a header mid-view and the top row cut in half.
    let r = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    assert!(a.playlist.scroll_by(13.5, r));
    a.reload_playlist();
    shot("playlist-grouped-scrolled", &mut a);

    // A narrow window whose playlist is a narrow column (the default layout gives it about 500
    // px at this size, where every column still fits): the flexible columns at their minimum,
    // cells and headers elided, the title cut at the edge and the duration gone past it.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(660, 420, 1.0);
    a.set_layout(
        Layout::parse(
            "(mdplay-layout 1 (split h 0.7 150 0.3 120 (slot album-art) (slot playlist)))",
        )
        .expect("the format"),
    );
    let r = a.playlist_rect().expect("the layout has a playlist");
    assert!(r.w < 24.0 + 60.0 + 64.0 + 2.0 * crate::playlist::columns::FLEX_MIN + 16.0);
    shot("playlist-grouped-narrow", &mut a);

    // The grouped view at 150%.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1650, 1050, 1.5);
    shot("playlist-grouped-150", &mut a);

    // A page key in the grouped view (D-050): a click takes the keys on item 0, PageDown moves a
    // page of rows — the headers in between take rows too — and the view scrolls with the focus,
    // so the row it lands on keeps the place on screen item 0 had.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[], -1, 12);
    let mut a = new_app(1100, 700, 1.0);
    let r = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    click_at(&mut a, r.x + 40.0, r.y + 1.5 * crate::playlist::ROW_H);
    a.apply_actions();
    assert_eq!(a.playlist.focus(), Some(0));
    assert!(a.key_down(0x22, crate::ui::Mods::NONE)); // PageDown
    a.apply_actions();
    assert!(a.playlist.focus().is_some_and(|f| f > 0));
    shot("playlist-page-down", &mut a);

    // Showing the playing row (D-050): item 40 plays below the view, so `show_now_playing` brings
    // its row to the middle of the view, its album's header above it.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[], -1, 40);
    let mut a = new_app(1100, 700, 1.0);
    assert_eq!(a.playlist.scroll(), 0.0);
    a.show_now_playing();
    a.apply_actions();
    shot("playlist-now-playing", &mut a);

    // A Shift range (D-052): a click anchors on item 0, and Shift+PageDown moves the focus a page of
    // rows down — the headers on the way taking rows, D-050 — and selects from the anchor to it.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[], -1, 12);
    let mut a = new_app(1100, 700, 1.0);
    let r = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    click_at(&mut a, r.x + 40.0, r.y + 1.5 * crate::playlist::ROW_H);
    a.apply_actions();
    assert_eq!(a.playlist.focus(), Some(0));
    assert!(a.key_down(
        0x22,
        crate::ui::Mods {
            shift: true,
            ctrl: false,
            alt: false
        }
    ));
    a.apply_actions();
    let end = a.playlist.focus().expect("the focus moved with the range");
    assert!(end > 12, "the range crossed an album header: {end}");
    // Scrolled back to the top so the shot shows the whole range and the header it crosses (the
    // keys left the view a page down, as the page keys do, D-050); the selection is untouched.
    assert!(a.playlist.scroll_by(-1000.0, r));
    a.reload_playlist();
    shot("playlist-shift-range", &mut a);

    // Ctrl+click (D-085): item 1 clicked, then items 4 and 13 toggled on with Ctrl, so three rows
    // apart are selected, the focus frame on the last one toggled.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[], -1, 12);
    let mut a = new_app(1100, 700, 1.0);
    let r = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    let ctrl = crate::ui::Mods {
        shift: false,
        ctrl: true,
        alt: false,
    };
    for (item, mods) in [(1, Mods::NONE), (4, ctrl), (13, ctrl)] {
        let row = a.playlist.item_rect(r, item).expect("the row");
        let (px, py) = (row.x as i32 + 40, row.cy() as i32);
        a.mouse_move(px, py, false);
        a.mouse_down_mods(px, py, mods);
        a.mouse_up(px, py);
        a.apply_actions();
    }
    assert_eq!(a.playlist.focus(), Some(13));
    assert!(a.playlist.is_selected(1) && a.playlist.is_selected(4) && a.playlist.is_selected(13));
    shot("playlist-ctrl-toggle", &mut a);

    // A press on an album's header (D-085): Low's album, the second, selected whole, its first
    // item focused.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[], -1, 12);
    let mut a = new_app(1100, 700, 1.0);
    let r = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    let header = (0..40)
        .map(|k| r.y + (k as f32 + 0.5) * crate::playlist::ROW_H)
        .find(|&y| {
            a.playlist.row_kind_at(r, r.x + 40.0, y) == Some(crate::playlist::rows::Row::Header(1))
        })
        .expect("Low's header is on screen");
    click_actions(&mut a, r.x + 40.0, header);
    assert_eq!(a.playlist.focus(), Some(10));
    shot("playlist-header-album", &mut a);

    // The playback queue's marks (D-085): items 3, 5 and 14 queued (shown 1, 2 and 3), 5 queued a
    // second time (it keeps its first place), and the playing item 12 queued too, where the
    // playing mark wins.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[], 5, 12);
    fake::with(|h| h.queue = vec![(3, 0), (5, 1), (14, 2), (5, 3), (12, 4)]);
    let mut a = new_app(1100, 700, 1.0);
    a.event(host::EV_QUEUE, 0.0);
    assert_eq!(a.playlist.queue_place(5), Some(1));
    shot("playlist-queue", &mut a);

    // The playlist's menu with items on the clipboard (D-085): Default UI's own rows on top,
    // Paste among them.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    fake::fake_menu();
    fake::with(|h| h.clip = vec!["Copied".into()]);
    let mut a = new_app(1100, 700, 1.0);
    open_menu_at(&mut a, 12);
    let paste = cascade(&a).menu(0).expect("the top level").row_rect(OWN);
    hover_at(&mut a, paste.cx(), paste.cy());
    shot("playlist-menu-paste", &mut a);

    // Delete on a locked playlist (D-085): nothing removed, the status bar says why.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14], 14, 12);
    fake::with(|h| h.pl_locked = true);
    let mut a = new_app(1100, 700, 1.0);
    a.playlist_keys = true;
    assert!(a.key_unclaimed(0x2E, Mods::NONE));
    a.apply_actions();
    assert_eq!(a.status_text(), super::pledit::REMOVE_LOCKED);
    shot("playlist-remove-locked", &mut a);

    // The column header (D-058) on the light scheme: each column's name over its cells, the
    // numbers' names right-aligned as the numbers are, the cover column's header blank.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    assert!(a.playlist_head_rect().is_some());
    shot("playlist-head-light", &mut a);

    // And at 150%, sorted by Track no descending: the arrow at its column's right end.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1650, 1050, 1.5);
    a.playlist.set_sorted(Some((2, true)));
    shot("playlist-head-150", &mut a);

    let t = head_cell(&a, 2);
    let (edge, y) = ((t.right() * a.scale) as i32, (t.cy() * a.scale) as i32);
    a.mouse_down(edge, y);
    a.mouse_move(edge + 66, y, true);
    assert!(a.head_drag_marker().is_some());
    shot("playlist-column-width-guide", &mut a);
    a.mouse_up(edge + 66, y);
    let title = head_cell(&a, 3);
    let artist = head_cell(&a, 1);
    let dest = ((artist.cx() - 12.0) * a.scale) as i32;
    a.mouse_down((title.cx() * a.scale) as i32, y);
    a.mouse_move(dest, y, true);
    assert!(a.head_drag_marker().is_some());
    shot("playlist-column-order-guide", &mut a);
    a.mouse_up(dest, y);
    assert_eq!(a.playlist.columns()[1].id, "title");
    shot("playlist-columns-arranged", &mut a);

    host(None);
    active_playlist(40, &[3], 3, -1);
    fake::with(|h| {
        h.fields.insert(
            "title".into(),
            (1..=40).map(|i| format!("Track title {i}")).collect(),
        );
    });
    let mut a = new_app(1100, 700, 1.0);
    a.playlist_keys = true;
    assert!(a.key_down(0x71, Mods::NONE));
    shot("playlist-tag-selected", &mut a);
    let field = a.tag_area().unwrap().frame();
    right_click_at(&mut a, field.cx(), field.cy(), false);
    assert!(a.tag_menu_open());
    shot("playlist-tag-menu", &mut a);
    a.key_down(0x1b, Mods::NONE);
    fake::with(|h| h.pl_selected[4] = true);
    a.event(crate::host::EV_SELECTION, 0.0);
    assert!(a.key_down(0x71, Mods::NONE));
    shot("playlist-tag-mixed", &mut a);
    assert!(a.key_down(0x2e, Mods::NONE));
    shot("playlist-tag-clear", &mut a);
    a.key_down(0x1b, Mods::NONE);
    fake::with(|h| h.fields_stream.push(4));
    assert!(a.key_down(0x71, Mods::NONE));
    assert_eq!(a.status_text(), tag_edit::UNWRITABLE);
    shot("playlist-tag-unwritable", &mut a);
    fake::with(|h| {
        h.fields_stream.clear();
        h.field_needs_properties = true;
    });
    assert!(a.key_down(0x71, Mods::NONE));
    assert_eq!(a.status_text(), tag_edit::NEEDS_PROPERTIES);
    shot("playlist-tag-needs-properties", &mut a);

    host(None);
    active_playlist(40, &[7], 7, -1);
    fake::with(|h| {
        h.fields.insert(
            "title".into(),
            (1..=40).map(|i| format!("Track title {i}")).collect(),
        );
    });
    let mut a = new_app(1650, 1050, 1.5);
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    a.playlist_keys = true;
    assert!(a.key_down(0x71, Mods::NONE));
    assert!(a.tag_area().is_some());
    shot("playlist-tag-open-light-150", &mut a);
    a.key_down(0x1b, Mods::NONE);
    fake::with(|h| h.pl_selected[8] = true);
    a.event(crate::host::EV_SELECTION, 0.0);
    assert!(a.key_down(0x71, Mods::NONE));
    assert!(a.tag_area().is_some());
    shot("playlist-tag-mixed-light-150", &mut a);
    assert!(a.key_down(0x2e, Mods::NONE));
    shot("playlist-tag-clear-light-150", &mut a);
    a.key_down(0x1b, Mods::NONE);
    fake::with(|h| h.fields_stream.push(8));
    assert!(a.key_down(0x71, Mods::NONE));
    assert!(a.tag_area().is_none());
    assert_eq!(a.status_text(), tag_edit::UNWRITABLE);
    shot("playlist-tag-unwritable-light-150", &mut a);

    host(None);
    active_playlist(500, &[], 7, -1);
    fake::with(|h| {
        h.pl_selected.fill(true);
        h.fields.insert(
            "tracknumber".into(),
            (1..=500).map(|i| i.to_string()).collect(),
        );
    });
    let mut a = new_app(1100, 700, 1.0);
    a.tag_column = Some("track".into());
    a.playlist_keys = true;
    assert!(a.key_down(0x71, Mods::NONE));
    assert!(a.tag_area().is_some());
    shot("playlist-tag-batch-500", &mut a);
    a.tag_cancel();
    host(None);
    fake::with(|h| h.view = "x".repeat(crate::playlist::view::MAX_TEXT + 1));
    let mut limit = new_app(1100, 700, 1.);
    limit.save_view();
    shot("playlist-view-limit", &mut limit);
    fake::with(|h| h.view.clear());

    // A click on Title / track artist sorts the playlist by it (D-058): foobar2000's order,
    // ascending, the arrow up on that column, its name in the text colour.
    host(Some((61.0, 245.0, false)));
    active_playlist(40, &[3], 3, 1);
    let mut a = new_app(1100, 700, 1.0);
    let t = head_cell(&a, 3);
    click_actions(&mut a, t.cx(), t.cy());
    assert_eq!(a.playlist.sorted(), Some((3, false)));
    shot("playlist-sorted-asc", &mut a);
    // A second click on it: descending, the arrow down.
    click_actions(&mut a, t.cx(), t.cy());
    assert_eq!(a.playlist.sorted(), Some((3, true)));
    shot("playlist-sorted-desc", &mut a);

    // A locked playlist refuses the sort: no arrow, and the status bar says why.
    host(Some((61.0, 245.0, false)));
    active_playlist(40, &[3], 3, 1);
    fake::with(|h| h.pl_sort_answer = Some(-1));
    let mut a = new_app(1100, 700, 1.0);
    let t = head_cell(&a, 3);
    click_actions(&mut a, t.cx(), t.cy());
    assert_eq!(a.playlist.sorted(), None);
    assert_eq!(a.status_text(), plhead::LOCKED_NOTE);
    shot("playlist-sort-locked", &mut a);

    // The header's right-click menu on Artist/album, its Group by open: the presets, Artist /
    // album checked.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    let t = head_cell(&a, 1);
    right_click_at(&mut a, t.cx(), t.cy(), false);
    a.paint();
    let group = cascade(&a).menu(0).expect("the top level").row_rect(2);
    click_actions(&mut a, group.cx(), group.cy());
    a.paint();
    assert_eq!(cascade(&a).levels(), 2, "Group by opened");
    let album = cascade(&a).menu(1).expect("Group by").row_rect(2);
    hover_at(&mut a, album.cx(), album.cy());
    shot("playlist-head-menu", &mut a);

    // Each grouping preset over the six albums (D-058); Artist / album is `playlist-grouped`.
    use crate::playlist::view::Grouping;
    for (g, name) in [
        (Grouping::None, "playlist-group-none"),
        (Grouping::Album, "playlist-group-album"),
        (Grouping::Artist, "playlist-group-artist"),
        (Grouping::Directory, "playlist-group-directory"),
        (Grouping::Date, "playlist-group-date"),
    ] {
        host(Some((61.0, 245.0, false)));
        grouped_playlist(&[14, 15, 16], 15, 12);
        let mut a = new_app(1100, 700, 1.0);
        a.set_grouping(g);
        assert_eq!(a.playlist.grouping(), g);
        shot(name, &mut a);
    }

    use crate::playlist::{rows::Row as PlaylistRow, view::Custom};
    host(None);
    active_playlist(20, &[], -1, -1);
    let artist = Grouping::ArtistThenAlbum.spec().unwrap();
    let disc = Grouping::AlbumDisc.spec().unwrap();
    let custom = Custom {
        key: artist.key.to_str().unwrap().to_owned(),
        head: "'Artist: '%album artist%".into(),
        sub_key: artist.sub.as_ref().unwrap().0.to_str().unwrap().to_owned(),
        sub_head: "'Release: '%album%".into(),
    };
    fake::with(|h| {
        let labels = |f: fn(usize) -> String| (0..20).map(f).collect::<Vec<_>>();
        for (script, values) in [
            (
                artist.key.to_str().unwrap(),
                labels(|i| if i < 12 { "Nadia Reid" } else { "Low" }.into()),
            ),
            (
                custom.sub_key.as_str(),
                labels(|i| {
                    [
                        "Preservation",
                        "Out of My Province",
                        "Double Negative",
                        "Hey What",
                    ][i / 6]
                        .into()
                }),
            ),
            (
                disc.key.to_str().unwrap(),
                labels(|i| {
                    if i < 12 {
                        "Nadia Reid - Preservation"
                    } else {
                        "Low - Double Negative"
                    }
                    .into()
                }),
            ),
            (
                disc.sub.as_ref().unwrap().0.to_str().unwrap(),
                labels(|i| {
                    if (6..12).contains(&i) {
                        "Disc 2"
                    } else {
                        "Disc 1"
                    }
                    .into()
                }),
            ),
            (
                custom.head.as_str(),
                labels(|i| {
                    if i < 12 {
                        "Artist: Nadia Reid"
                    } else {
                        "Artist: Low"
                    }
                    .into()
                }),
            ),
            (
                custom.sub_head.as_str(),
                labels(|i| {
                    format!(
                        "Release: {}",
                        [
                            "Preservation",
                            "Out of My Province",
                            "Double Negative",
                            "Hey What"
                        ][i / 6]
                    )
                }),
            ),
        ] {
            h.pl_group_keys.insert(script.to_owned(), values);
        }
    });
    let mut a = new_app(1100, 700, 1.0);
    a.set_grouping(Grouping::ArtistThenAlbum);
    shot("grouping-artist-album", &mut a);
    let r = a.playlist_rect().unwrap();
    click_at(&mut a, r.x + 10.0, r.y + 10.0);
    assert_eq!(
        a.playlist.header_at(r, r.x + 40.0, r.y + 10.0),
        Some((0, 12))
    );
    assert!(a.playlist.item_rect(r, 1).is_none());
    shot("grouping-artist-collapsed", &mut a);
    a.set_grouping(Grouping::AlbumDisc);
    shot("grouping-album-disc", &mut a);
    assert!(a.playlist.toggle_header(PlaylistRow::Sub(0)));
    a.reload_playlist();
    shot("grouping-disc-collapsed", &mut a);
    a.view.custom = custom;
    a.view.set_grouping(Grouping::Custom);
    a.apply_grouping();
    shot("grouping-custom-headers", &mut a);
    a.set_grouping(Grouping::Custom);
    shot("grouping-custom-editor", &mut a);
    assert!(a.look_keyboard_menu());
    shot("grouping-custom-edit-menu", &mut a);
    a.key_down(0x1b, Mods::NONE);
    a.key_down(
        0x41,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    for _ in 0..=crate::playlist::view::SCRIPT_MAX / 2 {
        a.char_in('é');
    }
    a.key_down(0x0d, Mods::NONE);
    assert!(a.modal_form_open());
    shot("grouping-custom-script-too-long", &mut a);

    host(None);
    grouped_playlist(&[], 1, -1);
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().unwrap();
    click_at(&mut a, r.x + 10.0, r.y + 10.0);
    assert!(a.key_down(0x24, Mods::NONE));
    a.apply_actions();
    // The fake host updates selection without sending foobar2000's callback.
    a.event(host::EV_SELECTION, 0.0);
    assert_eq!(a.playlist.focus(), Some(0));
    assert!(a.playlist.item_rect(r, 0).is_none());
    shot("grouping-keyboard-collapsed-stop", &mut a);
    fake::with(|h| {
        h.pl_selected.fill(false);
        h.pl_selected[3] = true;
        h.pl_focus = 10;
    });
    a.event(host::EV_SELECTION, 0.0);
    shot("grouping-hidden-selection", &mut a);

    // A radio playlist of streams (D-058): no header band over them, no `?` in the track column,
    // and no cover column, since no group has a header.
    host(Some((61.0, 245.0, false)));
    stream_playlist(false, 2);
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("a playlist");
    assert_eq!(
        a.playlist.row_kind_at(r, r.x + 40.0, r.y + 2.0),
        Some(crate::playlist::rows::Row::Item(0))
    );
    shot("playlist-streams", &mut a);
    // An album before the streams: its header and cover column, the streams after it headerless.
    host(Some((61.0, 245.0, false)));
    stream_playlist(true, 6);
    let mut a = new_app(1100, 700, 1.0);
    shot("playlist-streams-mixed", &mut a);

    // The covers (D-021): a full album, a one-track one and a three-track one padded, an album with
    // no art (a blank column), a wide cover letterboxed in its square, a transparent PNG, a playing
    // row and a selection. The second load installs what the first asked for.
    host(Some((61.0, 245.0, false)));
    art_playlist(&[11, 12], 12, 1);
    let mut a = new_app(1100, 700, 1.0);
    assert!(!fake::with(|h| h.art_calls.is_empty()), "the load asked");
    shot("playlist-art", &mut a);
    // The first album's cover is in the pixels: the red quadrant of its picture, beside its first
    // track row (row 1), in the framebuffer's BGRA order.
    {
        let r = a
            .playlist_rect()
            .expect("the default layout has a playlist");
        let bmp = a.bitmap();
        let (x, y) = (
            r.x + crate::playlist::ART_PAD + 14.0,
            r.y + crate::playlist::ROW_H + crate::playlist::ART_PAD + 14.0,
        );
        let o = (y as usize * bmp.width as usize + x as usize) * 4;
        assert!(
            bmp.pixels[o + 2] > 150 && bmp.pixels[o + 1] < 120,
            "the cover is drawn: {:?}",
            &bmp.pixels[o..o + 4]
        );
    }

    // Scrolled 3.5 rows: the first album's header is gone above the top and its cover, which starts
    // a row below the header, is cut by the list's top edge while its tracks show.
    let r = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    assert!(a.playlist.scroll_by(3.5, r));
    a.reload_playlist();
    shot("playlist-art-scrolled", &mut a);

    // The same view with every job still running: no covers at all, no placeholder either.
    host(Some((61.0, 245.0, false)));
    art_playlist(&[11, 12], 12, 1);
    fake::with(|h| h.art_pending = true);
    let mut a = new_app(1100, 700, 1.0);
    shot("playlist-art-pending", &mut a);

    // And at 150%, where the covers are asked for at 132 device px.
    host(Some((61.0, 245.0, false)));
    art_playlist(&[11, 12], 12, 1);
    let mut a = new_app(1650, 1050, 1.5);
    a.reload_playlist();
    shot("playlist-art-150", &mut a);

    // The playlist's own menu, as a right click opens it: the row selected under it, the pointer
    // resting on Sort (lit, no submenu yet), the check mark, the disabled row, the two rules, the
    // shortcut hint and the arrows. Opened by the mouse, so no underlines.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    fake::fake_menu();
    let mut a = new_app(1100, 700, 1.0);
    open_menu_at(&mut a, 12);
    let sort = cascade(&a)
        .menu(0)
        .expect("the top level")
        .row_rect(OWN + 3);
    hover_at(&mut a, sort.cx(), sort.cy());
    shot("playlist-menu", &mut a);
    let remove = cascade(&a).menu(0).unwrap().row_rect(1);
    hover_at(&mut a, remove.cx(), remove.cy());
    frames_for(&mut a, 300);
    shot("playlist-menu-remove-danger", &mut a);

    // Utilities open beside its row and its own ReplayGain open beside that: both parents lit, and
    // a row lit in the deepest menu.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    fake::fake_menu();
    let mut a = new_app(1100, 700, 1.0);
    open_menu_left(&mut a, 12);
    // The tree folds the two rules away, so the fixture's row 4 is Utilities (under mdplay's own
    // rows), and its own row 0 is ReplayGain.
    let utilities = cascade(&a)
        .menu(0)
        .expect("the top level")
        .row_rect(OWN + 4);
    click_actions(&mut a, utilities.cx(), utilities.cy());
    a.paint();
    assert_eq!(cascade(&a).levels(), 2, "Utilities opened");
    let gain = cascade(&a).menu(1).expect("Utilities").row_rect(0);
    click_actions(&mut a, gain.cx(), gain.cy());
    a.paint();
    assert_eq!(cascade(&a).levels(), 3, "ReplayGain opened");
    let deep = cascade(&a).menu(2).expect("ReplayGain").row_rect(1);
    hover_at(&mut a, deep.cx(), deep.cy());
    shot("playlist-menu-submenu", &mut a);

    // Opened by the Menu key at the focused row: the first item lit and the access-key underlines
    // showing, which a mouse-opened menu hides.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    fake::fake_menu();
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("the layout has a playlist");
    let row = a.playlist.item_rect(r, 12).expect("the focused row");
    click_actions(&mut a, row.cx(), row.cy());
    a.context_key(false);
    a.apply_actions();
    assert!(a.ctx.is_some(), "the keyboard's menu opened");
    shot("playlist-menu-keyboard", &mut a);

    // Opened near the bottom-right corner: the menu hangs to the left of and above the pointer,
    // and the submenu of Sort opens on the parent's left.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    fake::fake_menu();
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("the layout has a playlist");
    right_click_at(&mut a, r.right() - 24.0, r.bottom() - 6.0, false);
    a.paint();
    let top = cascade(&a).menu(0).expect("the top level").rect();
    assert!(
        top.bottom() <= r.bottom() - 5.0,
        "it stands above the pointer"
    );
    let sort = cascade(&a)
        .menu(0)
        .expect("the top level")
        .row_rect(OWN + 3);
    click_actions(&mut a, sort.cx(), sort.cy());
    a.paint();
    let sub = cascade(&a).menu(1).expect("Sort").rect();
    assert!(sub.right() < top.right(), "the submenu opened on its left");
    let first = cascade(&a).menu(1).expect("Sort").row_rect(0);
    assert_eq!(
        first.y,
        cascade(&a)
            .menu(0)
            .expect("the top level")
            .row_rect(OWN + 3)
            .y,
        "its first row lines up with Sort"
    );
    hover_at(&mut a, first.cx(), first.cy());
    shot("playlist-menu-edge", &mut a);

    // The full (Shift) menu, longer than the reduced one, in a small window: it scrolls.
    host(Some((61.0, 245.0, false)));
    active_playlist(40, &[3], 3, 1);
    fake::fake_menu_long(40);
    let mut a = new_app(660, 360, 1.0);
    let r = a.playlist_rect().expect("the layout has a playlist");
    let row = a.playlist.item_rect(r, 3).expect("the row");
    right_click_at(&mut a, row.cx(), row.cy(), true);
    a.paint();
    assert!(cascade(&a).menu(0).expect("the top level").scrolls());
    shot("playlist-menu-full", &mut a);

    // The same menu at 150%, opened with client pixels: a point that was not divided by the scale
    // would put it in the wrong place.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    fake::fake_menu();
    let mut a = new_app(1650, 1050, 1.5);
    open_menu_at(&mut a, 12);
    let sort = cascade(&a)
        .menu(0)
        .expect("the top level")
        .row_rect(OWN + 3);
    hover_at(&mut a, sort.cx(), sort.cy());
    shot("playlist-menu-150", &mut a);

    // Type-to-find (D-035): "jul" typed into the six albums, the focus on item 0 before. Julia
    // Holter's first track, off screen until then, is focused, selected and scrolled into view.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[0], 0, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.playlist_keys = true;
    for c in "jul".chars() {
        a.moving.clock.advance_ms(120);
        assert!(a.find_char(c));
        a.apply_actions();
    }
    assert_eq!(a.playlist.focus(), Some(40));
    shot("playlist-find", &mut a);

    // A drag in the playlist (D-036): the two selected tracks of Low's album taken by the second
    // and held in the lower half of Nadia Reid's sixth track; the marker shows they would land
    // after it.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("a playlist");
    // Item 13, the first of the two: the column header (D-058) leaves item 14 under the edge.
    let from = a.playlist.item_rect(r, 13).expect("item 13 on screen");
    let to = a.playlist.item_rect(r, 5).expect("item 5 on screen");
    let (x, y) = (from.x + 300.0, from.cy());
    a.mouse_move(x as i32, y as i32, false);
    a.mouse_down(x as i32, y as i32);
    a.mouse_move(x as i32, (y - 10.0) as i32, true);
    a.mouse_move(x as i32, (to.y + 16.0) as i32, true);
    assert!(a.pending.is_empty(), "the selection is the drag's");
    assert_eq!(a.playlist.insert().map(|i| i.to), Some(6));
    shot("playlist-drag", &mut a);
    assert!(a.row_drag_leaving());
    assert_eq!(a.insert_marker(), None);
    shot("playlist-drag-out", &mut a);

    // Files dragged from Explorer over the rows (D-051): the same marker a row drag shows, where
    // the drop would insert them. Here over the upper half of Nadia Reid's second track, so above
    // it, and the drop would put them before it.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 2).expect("item 2 on screen");
    let (x, y) = (row.x + 300.0, row.y + 5.0);
    assert!(a.files_drag_over(x as i32, y as i32));
    assert_eq!(a.insert_marker().map(|i| i.to), Some(2));
    shot("playlist-drop-marker", &mut a);

    // Below the last row of a flat list: the drop adds at the end, so the marker sits under the
    // last row.
    host(Some((61.0, 245.0, false)));
    active_playlist(10, &[3], 3, 1);
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("a playlist");
    let below = (r.x + 300.0, r.y + 12.0 * crate::playlist::ROW_H);
    assert!(a.files_drag_over(below.0 as i32, below.1 as i32));
    assert_eq!(a.insert_marker().map(|i| i.to), Some(10));
    shot("playlist-drop-marker-end", &mut a);

    // An empty playlist: the marker on its first row, where the first file would go.
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("a playlist");
    assert!(a.files_drag_over((r.x + 300.0) as i32, (r.y + 40.0) as i32));
    assert!(a.insert_marker().is_some());
    shot("playlist-drop-marker-empty", &mut a);

    // The same at 150%: the marker is drawn in logical px, so it sits on the row edge the drop
    // would use there too.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let mut a = new_app(1650, 1050, 1.5);
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 2).expect("item 2 on screen");
    let (x, y) = ((row.x + 300.0) * a.scale, (row.y + 5.0) * a.scale);
    assert!(a.files_drag_over(x as i32, y as i32));
    assert_eq!(a.insert_marker().map(|i| i.to), Some(2));
    shot("playlist-drop-marker-150", &mut a);

    // And in the light look: the accent line on a light page.
    host(Some((61.0, 245.0, false)));
    active_playlist(10, &[3], 3, 1);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    a.paint();
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 4).expect("item 4 on screen");
    let (x, y) = (row.x + 300.0, row.y + 5.0);
    assert!(a.files_drag_over(x as i32, y as i32));
    assert_eq!(a.insert_marker().map(|i| i.to), Some(4));
    shot("playlist-drop-marker-light", &mut a);

    // The playlists' tab strip over the view (D-037): five playlists, Albums shown, Late night
    // playing (its triangle), the pointer resting on the second tab (its shade).
    let tabs_app = |active: i32| {
        host(Some((61.0, 245.0, false)));
        grouped_playlist(&[13, 14], 14, 12);
        playlists(&PLAYLISTS, active, 2);
        let mut a = new_app(1100, 700, 1.0);
        a.paint();
        a
    };
    let tab_of = |a: &App, i: usize| {
        let s = a.pls_strip_rect().expect("the strip shows");
        a.playlists.tab_rect(s, i)
    };
    let mut a = tabs_app(0);
    let t = tab_of(&a, 1);
    hover_at(&mut a, t.cx(), t.cy());
    frames_for(&mut a, 300);
    shot("playlist-tabs", &mut a);

    // A double click on the second tab: its name in a field, "Late" typed over it.
    let mut a = tabs_app(0);
    let t = tab_of(&a, 1);
    let (x, y) = (t.cx() as i32, t.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.double_click(x, y);
    a.mouse_up(x, y);
    for ch in "Late".chars() {
        a.char_in(ch);
    }
    a.pending.clear();
    assert!(a.rename.is_some());
    shot("playlist-tabs-rename", &mut a);
    a.key_down(
        0x5A,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    shot("playlist-tabs-rename-undo", &mut a);
    a.key_down(
        0x59,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    a.caret_period_for_test(None);
    a.key_down(
        0x41,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    let (field, _) = a.rename_rect().expect("the rename field");
    right_click_at(&mut a, field.cx(), field.cy(), false);
    assert!(a.rename_menu_open());
    shot("playlist-tabs-rename-edit-menu", &mut a);

    // The tabs' menu, from a right click on the third tab: Default UI's rows in its order, and
    // last the playlist's contents menu foobar2000 builds (D-080).
    let mut a = tabs_app(0);
    pls_contents(2);
    let t = tab_of(&a, 2);
    right_click_at(&mut a, t.cx(), t.cy(), false);
    assert!(a.popup_open());
    a.paint();
    shot("playlist-tabs-menu", &mut a);

    // Its contents open, and Utilities in it: a component's row (foo_librespot's Detach from
    // Spotify) lit among the core's.
    let rows = cascade(&a).menu(0).expect("the top level").items.len();
    let contents = cascade(&a)
        .menu(0)
        .expect("the top level")
        .row_rect(rows - 1);
    click_actions(&mut a, contents.cx(), contents.cy());
    a.paint();
    assert_eq!(cascade(&a).levels(), 2, "the contents opened");
    let utilities = cascade(&a).menu(1).expect("the contents").row_rect(3);
    click_actions(&mut a, utilities.cx(), utilities.cy());
    a.paint();
    assert_eq!(cascade(&a).levels(), 3, "Utilities opened");
    let detach = cascade(&a).menu(2).expect("Utilities").row_rect(1);
    hover_at(&mut a, detach.cx(), detach.cy());
    shot("playlist-tabs-menu-contents", &mut a);

    // Two removed playlists under Restore, with Clear history; Lock reordering on, its check.
    let mut a = tabs_app(0);
    fake::with(|h| {
        h.pls_recycled = ["Old mix", "Road trip"]
            .iter()
            .enumerate()
            .map(|(k, n)| {
                (
                    k as u32 + 1,
                    host::PlaylistInfo {
                        name: n.to_string(),
                        items: 20,
                        locks: 0,
                    },
                )
            })
            .collect();
    });
    a.view.reorder_locked = true;
    a.refresh();
    a.paint();
    let t = tab_of(&a, 1);
    right_click_at(&mut a, t.cx(), t.cy(), false);
    a.paint();
    let level = cascade(&a).menu(0).expect("the top level");
    let restore = level
        .items
        .iter()
        .position(|i| i.label == "R&estore")
        .unwrap_or_else(|| {
            panic!(
                "{:?}",
                level.items.iter().map(|i| &i.label).collect::<Vec<_>>()
            )
        });
    let r = level.row_rect(restore);
    click_actions(&mut a, r.cx(), r.cy());
    a.paint();
    assert_eq!(cascade(&a).levels(), 2, "Restore opened");
    let first = cascade(&a).menu(1).expect("Restore").row_rect(0);
    hover_at(&mut a, first.cx(), first.cy());
    shot("playlist-tabs-menu-restore", &mut a);

    // Radio locked by a component (Synced with Spotify): the padlock at its tab's end.
    let lock_radio = || {
        fake::with(|h| {
            h.pls[3].locks = host::PLS_LOCKED | host::PLS_NO_ADD | host::PLS_NO_RENAME;
            h.pls_lock_names.insert(3, "Synced with Spotify".into());
        });
    };
    let mut a = tabs_app(0);
    lock_radio();
    a.event(host::EV_PLAYLISTS, 0.0);
    a.paint();
    shot("playlist-tabs-locked", &mut a);

    // Its menu: Rename greyed by the lock, and the lock's own row, checked.
    pls_contents(3);
    let t = tab_of(&a, 3);
    right_click_at(&mut a, t.cx(), t.cy(), false);
    a.paint();
    shot("playlist-tabs-menu-locked", &mut a);

    // The first tab taken along the strip: the accent line where it would go, before Radio.
    let mut a = tabs_app(0);
    let (f, to) = (tab_of(&a, 0), tab_of(&a, 3));
    a.mouse_move(f.cx() as i32, f.cy() as i32, false);
    a.mouse_down(f.cx() as i32, f.cy() as i32);
    a.mouse_move(f.cx() as i32 + 8, f.cy() as i32, true);
    a.mouse_move((to.x + 20.0) as i32, to.cy() as i32, true);
    assert_eq!(a.pls_view().gap, Some((true, 3)));
    shot("playlist-tabs-move", &mut a);

    // Two selected tracks dragged from the view onto Radio's tab: it is lit, the rows show no
    // line.
    let mut a = tabs_app(0);
    let r = a.playlist_rect().expect("a playlist");
    // Two rows down, so the column header (D-058) and the strip leave item 13 whole on screen.
    a.playlist.scroll_by(2.0, r);
    a.reload_playlist();
    let from = a.playlist.item_rect(r, 13).expect("item 13 on screen");
    let t = tab_of(&a, 3);
    let (x, y) = (from.x + 300.0, from.cy());
    a.mouse_move(x as i32, y as i32, false);
    a.mouse_down(x as i32, y as i32);
    a.mouse_move(x as i32, (y - 10.0) as i32, true);
    a.mouse_move(t.cx() as i32, t.cy() as i32, true);
    assert_eq!(a.pls_view().drop, Some(3));
    shot("playlist-tabs-drop", &mut a);

    // Thirty playlists in a strip with room for ten: the fifteenth shown, scrolled into view.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let many: Vec<String> = (1..=30).map(|i| format!("Mix {i:02}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    playlists(&many, 14, 2);
    let mut a = new_app(1100, 700, 1.0);
    a.paint();
    let s = a.pls_strip_rect().expect("the strip shows");
    assert!(a.playlists.tab_rect(s, 0).x < s.x, "scrolled");
    shot("playlist-tabs-many", &mut a);

    // The strip with the Cards depth, on the card's page.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    playlists(&PLAYLISTS, 1, 2);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| l.depth = Depth::Cards);
    a.refresh();
    a.paint();
    shot("playlist-tabs-cards", &mut a);
    for (name, scale, scheme) in [
        ("playlist-tabs-cards-light", 1.0, Scheme::Light),
        ("playlist-tabs-cards-150", 1.5, Scheme::Dark),
        ("playlist-tabs-cards-150-light", 1.5, Scheme::Light),
    ] {
        host(Some((61.0, 245.0, false)));
        grouped_playlist(&[13, 14], 14, 12);
        playlists(&PLAYLISTS, 1, 2);
        let mut a = new_app((1100.0 * scale) as u32, (700.0 * scale) as u32, scale);
        set_look(&mut a, |l| {
            l.depth = Depth::Cards;
            l.base.scheme = scheme;
        });
        a.refresh();
        shot(name, &mut a);
    }

    // The playlist manager in the album art's place: a row per playlist with its count, Library
    // Viewer Selection active, Late night playing, the pointer on Radio.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    playlists(&PLAYLISTS, 1, 2);
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(Layout::parse(MANAGER_LAYOUT).expect("the format"));
    a.refresh();
    a.paint();
    let v = a.pls_list_rect().expect("the manager");
    let row = a.playlists.row_rect(v, 3);
    hover_at(&mut a, row.cx(), row.cy());
    frames_for(&mut a, 300);
    shot("playlists-manager", &mut a);

    // Albums taken down the manager: the line where it would go, under Radio.
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(Layout::parse(MANAGER_LAYOUT).expect("the format"));
    a.refresh();
    a.paint();
    let v = a.pls_list_rect().expect("the manager");
    let (f, to) = (a.playlists.row_rect(v, 0), a.playlists.row_rect(v, 3));
    a.mouse_move(f.cx() as i32, f.cy() as i32, false);
    a.mouse_down(f.cx() as i32, f.cy() as i32);
    a.mouse_move(f.cx() as i32, f.cy() as i32 + 8, true);
    a.mouse_move(to.cx() as i32, (to.y + 16.0) as i32, true);
    assert_eq!(a.pls_view().gap, Some((false, 4)));
    a.pending.clear();
    shot("playlists-manager-move", &mut a);

    // The manager's menu on New Playlist, Radio's row locked (its padlock before the count):
    // Default UI's manager rows, Lock reordering and the playlist's Contents (D-080).
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    playlists(&PLAYLISTS, 1, 2);
    fake::with(|h| h.pls[3].locks = host::PLS_LOCKED | host::PLS_NO_ADD);
    pls_contents(4);
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(Layout::parse(MANAGER_LAYOUT).expect("the format"));
    a.refresh();
    a.paint();
    let v = a.pls_list_rect().expect("the manager");
    let row = a.playlists.row_rect(v, 4);
    right_click_at(&mut a, row.cx(), row.cy(), false);
    a.paint();
    shot("playlists-manager-menu", &mut a);

    // Layout Editing Mode: the default layout with the banner, a frame round every pane, a name
    // chip on each plain slot and the stack's own tabs.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    shot("layout-edit", &mut a);

    // The layout menu on the playlist, "Split right" open beside its row: Properties is the one
    // element not in the tree.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    let r = a.playlist_rect().expect("the layout has a playlist");
    right_click_at(&mut a, r.x + 140.0, r.y + 90.0, false);
    a.paint();
    let split = a.edit_cascade().menu(0).expect("the top level").row_rect(2);
    click_actions(&mut a, split.cx(), split.cy());
    a.paint();
    assert_eq!(a.edit_cascade().levels(), 2, "Split right opened");
    let props = a.edit_cascade().menu(1).expect("Split right").row_rect(0);
    hover_at(&mut a, props.cx(), props.cy());
    shot("layout-edit-menu", &mut a);

    // The layout menu on the playlist with its Group by open (D-058): the same presets as the
    // header's menu, Artist / album checked.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    let r = a.playlist_rect().expect("the layout has a playlist");
    right_click_at(&mut a, r.x + 140.0, r.y + 90.0, false);
    a.paint();
    let group = a.edit_cascade().menu(0).expect("the top level").row_rect(9);
    click_actions(&mut a, group.cx(), group.cy());
    a.paint();
    assert_eq!(a.edit_cascade().levels(), 2, "Group by opened");
    let date = a.edit_cascade().menu(1).expect("Group by").row_rect(5);
    hover_at(&mut a, date.cx(), date.cy());
    shot("layout-edit-menu-group", &mut a);

    // "Album art" held by its chip over the right half of the tab stack: the preview shows where
    // it would land.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    let area = a.main_rect();
    let (chip, _) = a
        .edit_handles()
        .into_iter()
        .find(|(h, _)| h.element == "album-art")
        .expect("a chip for the album art");
    let chip = chip.rect;
    let stack = a.lay.solve(area).find(&[1, 1]).expect("the tab stack").rect;
    let (px, py) = (chip.cx() as i32, chip.cy() as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    a.mouse_move(px + 12, py + 12, true);
    a.mouse_move((stack.right() - 20.0) as i32, stack.cy() as i32, true);
    let target = a
        .edit_drag
        .as_ref()
        .and_then(|d| d.target.clone())
        .expect("a drop target");
    assert_eq!(target.target, "now-playing");
    assert_eq!(
        target.place,
        crate::layout::edit::Place::Side(crate::layout::edit::Side::Right)
    );
    shot("layout-edit-drag", &mut a);
    a.cancel_drag();

    // The reset's confirmation in the banner.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    a.confirm_reset = true;
    shot("layout-edit-confirm", &mut a);

    // The mode at 150%.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1650, 1050, 1.5);
    a.enter_edit();
    shot("layout-edit-150", &mut a);

    // Light, at 100% and 150%: even without tabs the first album header starts below the chip.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.base.scheme = mdshared_ui::appearance::Scheme::Light
    });
    a.enter_edit();
    shot("layout-edit-light", &mut a);
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1650, 1050, 1.5);
    set_look(&mut a, |l| {
        l.base.scheme = mdshared_ui::appearance::Scheme::Light
    });
    a.enter_edit();
    shot("layout-edit-150-light", &mut a);

    // The pointer over the Playlist's chip: its fill is tinted, the others are at rest.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    let (chip, _) = a
        .edit_handles()
        .into_iter()
        .find(|(h, _)| h.element == "playlist")
        .expect("a chip for the playlist");
    let chip = chip.rect;
    a.mouse_move(chip.cx() as i32, chip.cy() as i32, false);
    shot("layout-edit-chip-hover", &mut a);

    // The pointer resting on the album art pane's chip before the mode is entered: that chip is
    // lit as the mode comes, with no move.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    let (chip, _) = a
        .edit_handles()
        .into_iter()
        .find(|(h, _)| h.element == "album-art")
        .expect("a chip for the album art");
    let chip = chip.rect;
    a.leave_edit();
    a.mouse_move(chip.cx() as i32, chip.cy() as i32, false);
    a.enter_edit();
    shot("layout-edit-chip-entry", &mut a);

    // Thirty playlists, the second active: the solid Playlist chip has its own space at the
    // start of the strip, and even narrow tabs start beside it with no partial tab underneath.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    let many: Vec<String> = (1..=30).map(|i| format!("Mix {i:02}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    playlists(&many, 1, 0);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    shot("layout-edit-strip", &mut a);

    // The same thirty with the second to last active and in sight: entering the mode narrows
    // the strip, and the active tab is scrolled back into it whole.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[13, 14], 14, 12);
    playlists(&many, 28, 0);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    shot("layout-edit-strip-end", &mut a);

    // Saved layouts (D-070): the banner's Layouts menu with two saved, the second the layout
    // shown (checked), the pointer on Save as....
    let saved = |a: &mut App| {
        let wide = Layout::parse(
            "(mdplay-layout 1 (split h 0.2 150 0.8 240 (slot album-art) (slot playlist)))",
        )
        .expect("the format");
        a.lays.presets.save("Wide playlist", &wide).expect("room");
        let shown = a.lay.clone();
        a.lays.presets.save("Everything", &shown).expect("room");
    };
    let layouts_button = |a: &App| {
        a.banner_buttons()
            .into_iter()
            .find(|(b, ..)| *b == BannerBtn::Layouts)
            .map(|(_, r, ..)| r)
            .expect("the Layouts button")
    };
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.enter_edit();
    saved(&mut a);
    a.paint();
    let b = layouts_button(&a);
    click_actions(&mut a, b.cx(), b.cy());
    a.paint();
    let row = a.edit_cascade().menu(0).expect("the menu").row_rect(2);
    hover_at(&mut a, row.cx(), row.cy());
    shot("layouts-menu", &mut a);

    // Save as...: the name asked for in the banner, the one to start from selected.
    a.edit_command("", super::layouts::CMD_SAVE_AS);
    a.close_edit_menu();
    a.paint();
    shot("layouts-name", &mut a);
    a.char_in('X');
    a.key_down(0x24, Mods::NONE);
    a.char_in('Y');
    a.key_down(
        0x5A,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    shot("layouts-name-undo", &mut a);

    // A rename to a name another has: refused in the banner, the field kept.
    a.layouts_cancel();
    a.edit_command("", super::edit::element_cmd(super::layouts::KIND_RENAME, 1));
    a.paint();
    a.key_down(
        0x41,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    for ch in "Wide playlist".chars() {
        a.char_in(ch);
    }
    a.key_down(0x0D, Mods::NONE);
    assert!(a.lays.ask.is_some(), "refused, still asking");
    shot("layouts-name-taken", &mut a);

    // The name field's edit menu (D-056's wiring): a right press on the field, a lone caret, so
    // only Paste (the test clipboard is empty: greyed) and Select all could act; Select all lit.
    let f = a.name_field_rect().expect("the field");
    a.right_down(f.cx() as i32, f.cy() as i32);
    a.right_up(f.cx() as i32, f.cy() as i32, false);
    assert!(a.name_menu_open(), "the field's edit menu");
    a.key_down(0x28, Mods::NONE);
    a.key_down(0x28, Mods::NONE);
    shot("layouts-name-menu", &mut a);
    a.key_down(0x1B, Mods::NONE);

    // A delete asked first.
    a.layouts_cancel();
    a.edit_command("", super::edit::element_cmd(super::layouts::KIND_DELETE, 0));
    shot("layouts-delete", &mut a);

    // A file that is not a layout, refused plainly.
    a.layouts_cancel();
    assert!(!a.import_layout(
        "scheme light
"
    ));
    shot("layouts-import-refused", &mut a);

    // The main menu's Panes (D-071, D-072), the album art hidden: unchecked, the rest checked.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    let mut l = a.lay.clone();
    assert!(l.set_hidden("album-art", true));
    a.set_layout(l);
    a.paint();
    a.open_panes_menu();
    a.paint();
    let row = a.edit_cascade().menu(0).expect("the menu").row_rect(0);
    hover_at(&mut a, row.cx(), row.cy());
    shot("panes-menu", &mut a);

    // The same layout with the menu closed: the playlist and the stack take the art's width.
    a.close_edit_menu();
    hover_at(&mut a, 600.0, 400.0);
    shot("pane-hidden", &mut a);

    // The stack's Spectrum hidden: Now playing and Console are its two tabs.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    let mut l = a.lay.clone();
    assert!(l.set_hidden("spectrum", true));
    a.set_layout(l);
    shot("pane-hidden-tab", &mut a);

    // The look (D-024, D-025). The covers' playlist, its first album playing, in each light scheme:
    // the accent is the playing cover's, made readable on the page.
    use crate::theme::{Depth, Rows, Scrollbars};
    use mdshared_ui::appearance::{AccentFrom, Scheme};
    for (name, scheme) in [
        ("look-light", Scheme::Light),
        ("look-warm", Scheme::Warm),
        ("look-cool", Scheme::Cool),
    ] {
        host(Some((61.0, 245.0, false)));
        art_playlist(&[11, 12], 12, 1);
        let mut a = new_app(1100, 700, 1.0);
        a.reload_playlist();
        set_look(&mut a, |l| l.base.scheme = scheme);
        shot(name, &mut a);
    }

    // A custom accent on the dark scheme.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.base.accent = AccentFrom::Custom([0xc8, 0x5a, 0x9a])
    });
    shot("look-accent-custom", &mut a);

    // The look before D-024: the playing row a tint alone, flat tones, no cast shadows.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.rows = Rows::Tint;
        l.depth = Depth::Tones;
    });
    shot("look-rows-tint", &mut a);

    // Rounded rows: the playing row, the selection and the focus frame as rounded boxes.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| l.rows = Rows::Rounded);
    shot("look-rows-rounded", &mut a);

    // Full scrollbars: the track and the wide thumb at rest.
    host(Some((61.0, 245.0, false)));
    active_playlist(500, &[], -1, 260);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| l.scroll = Scrollbars::Full);
    shot("look-scroll-full", &mut a);

    // Menus apart from their control, 4 px below it, as before D-024.
    host(Some((61.0, 245.0, false)));
    fake::with(|h| h.order = 3);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| l.base.joined = false);
    click_at(&mut a, lay.order.cx(), lay.order.cy());
    a.paint();
    let m = a.menu.as_ref().expect("the order menu opened").rect();
    assert!(!menu::joins(lay.order, m), "4 px below its field");
    shot("look-menus-apart", &mut a);

    // The order menu joined to its field on the light scheme.
    host(Some((61.0, 245.0, false)));
    fake::with(|h| h.order = 3);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    click_at(&mut a, lay.order.cx(), lay.order.cy());
    a.paint();
    let m = a.menu.as_ref().expect("the order menu opened").rect();
    assert!(menu::joins(lay.order, m), "flush under its field");
    shot("look-order-light", &mut a);

    // The Look dialog over the window.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.choose(Choice::Look);
    assert!(a.modal_form_open());
    shot("look-dialog", &mut a);

    // The dialog's Corners value after a two-step drag to the right: it reads 8, and the card's
    // corners have followed it. (A shot shows no cursor.)
    let (vx, vy) = {
        let f = a.look_form.as_ref().expect("open");
        let i = f
            .rows()
            .iter()
            .position(|r| r.id() == Some(crate::look::ID_RADIUS))
            .expect("the Corners row");
        let v = f.stepper_parts(i).1;
        (v.cx(), v.cy())
    };
    a.mouse_down_mods(vx as i32, vy as i32, Mods::NONE);
    a.mouse_move_mods(vx as i32 + 8, vy as i32, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 8.0, "dragged two steps");
    shot("look-drag", &mut a);

    // And at 150%, the frame-time case of the dialog.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1650, 1050, 1.5);
    a.choose(Choice::Look);
    shot("look-dialog-150", &mut a);

    // On the light scheme: its shadow under half as dark, its chosen segments white pills.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    a.choose(Choice::Look);
    assert!(a.modal_form_open());
    shot("look-dialog-light", &mut a);

    // The frame-time worst case of the soft shadows: at 150%, the largest corners and the
    // strongest shadows the dialog allows, the dialog over the window and the menu open.
    let max = |l: &mut crate::look::Look| {
        l.base.radius = 10.0;
        l.base.shadow = 1.0;
    };
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1650, 1050, 1.5);
    set_look(&mut a, max);
    a.choose(Choice::Look);
    assert!(a.modal_form_open());
    shot("look-dialog-150-max", &mut a);

    // Preset files in a fake profile, listed by name and read only when chosen.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let profile = std::env::temp_dir().join(format!("mdplay-look-shots-{}", std::process::id()));
    let folder = profile.join("mdplay").join("looks");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("Evening.mdlook"),
        "mdplay-look 1\nscheme warm\n",
    )
    .unwrap();
    std::fs::write(folder.join("Paper.mdlook"), "mdplay-look 1\nscheme light\n").unwrap();
    std::fs::write(folder.join("Broken.mdlook"), "not a look").unwrap();
    fake::with(|h| h.profile_path = profile.to_string_lossy().into_owned());
    let mut a = new_app(1100, 700, 1.0);
    a.choose(Choice::Look);
    a.paint();
    use mdshared_ui::settings::Slot;
    let f = a.look_form.as_ref().unwrap();
    let i = f
        .rows()
        .iter()
        .position(|r| r.id() == Some(crate::look::ID_PRESET))
        .unwrap();
    let dropdown = f.slot_rect(i, Slot::More);
    click_at(&mut a, dropdown.cx(), dropdown.cy());
    shot("look-dialog-file", &mut a);
    a.key_down(0x0D, Mods::NONE);
    assert_eq!(a.look.preset.name, "Default");
    shot("look-dialog-undo", &mut a);
    let form = a.look_form.as_ref().unwrap();
    let corners = form
        .rows()
        .iter()
        .position(|row| row.id() == Some(crate::look::ID_RADIUS))
        .unwrap();
    let plus = form.stepper_parts(corners).2;
    click_at(&mut a, plus.cx(), plus.cy());
    assert_eq!(a.look.preset_label(true), "Default (modified)");
    shot("look-dialog-preset-modified", &mut a);
    a.open_look_path(&folder.join("Broken.mdlook"));
    shot("look-dialog-preset-error", &mut a);
    a.preset_error("The preset exceeds the 16 KiB file limit.".into());
    shot("look-dialog-preset-limit", &mut a);
    std::fs::remove_dir_all(profile).unwrap();

    // Each left-hand category has its own page with the same footer.
    for (page, name) in [
        (1, "look-dialog-window"),
        (2, "look-page-bars"),
        (3, "look-page-playlist"),
        (4, "look-page-visualizer"),
        (5, "look-page-advanced"),
    ] {
        host(Some((61.0, 245.0, false)));
        grouped_playlist(&[14, 15, 16], 15, 12);
        let mut a = new_app(1100, 700, 1.0);
        a.choose(Choice::Look);
        a.paint();
        let tab = a.look_form.as_ref().unwrap().category_rect(page);
        click_at(&mut a, tab.cx(), tab.cy());
        shot(name, &mut a);
    }

    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.backdrop = mdshared_app::backdrop::Backdrop::Off
    });
    a.choose(Choice::Look);
    a.select_look_page(1);
    shot("look-dialog-window-glass-off", &mut a);

    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |look| look.reach = theme::Reach::Window);
    a.choose(Choice::Look);
    a.select_look_page(1);
    shot("look-dialog-window-whole-glass", &mut a);

    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(650, 700, 1.0);
    a.choose(Choice::Look);
    shot("look-dialog-narrow", &mut a);
    assert!(!a.look_form.as_ref().unwrap().has_nav());

    // The custom accent's confirming picker, showing the old colour and the draft.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.base.accent = AccentFrom::Custom(l.custom);
    });
    a.choose(Choice::Look);
    open_accent_picker(&mut a);
    shot("look-colour", &mut a);
    let picker = a.look_form.as_ref().unwrap().picker_rect();
    check_shadow_sample(&mut a, "colour picker", &shadow_points(picker));
    let picker = a
        .look_form
        .as_ref()
        .unwrap()
        .picker_confirmation_layout()
        .unwrap();
    click_at(&mut a, picker.picker.square.cx(), picker.picker.square.cy());
    shot("look-colour-preview", &mut a);
    a.caret_period_for_test(None);
    click_at(&mut a, picker.picker.hex.cx(), picker.picker.hex.cy());
    a.key_down(
        0x41,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    right_click_at(
        &mut a,
        picker.picker.hex.cx(),
        picker.picker.hex.cy(),
        false,
    );
    assert!(a.look_text_menu.is_some());
    shot("look-picker-edit-menu", &mut a);
    check_toolkit_shadows(&mut a, "look-picker-edit-menu-no-shadow", &mut shot);

    // The same on the light scheme.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.base.scheme = Scheme::Light;
        l.base.accent = AccentFrom::Custom(l.custom);
    });
    a.choose(Choice::Look);
    open_accent_picker(&mut a);
    shot("look-colour-light", &mut a);

    // And at 150%, where the picker's square is drawn at one and a half times the pixels.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1650, 1050, 1.5);
    set_look(&mut a, |l| {
        l.base.accent = AccentFrom::Custom(l.custom);
    });
    a.choose(Choice::Look);
    open_accent_picker(&mut a);
    shot("look-colour-150", &mut a);

    // The row's text typed to "#12", which is not a colour: its swatch shows the slash and no
    // picker is open.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.base.accent = AccentFrom::Custom(l.custom);
    });
    a.choose(Choice::Look);
    a.paint();
    type_custom_accent(&mut a, "#12");
    assert_eq!(
        a.look_form
            .as_ref()
            .expect("open")
            .colour(crate::look::ID_CUSTOM),
        None,
        "the text is not a colour"
    );
    shot("look-colour-not-a-colour", &mut a);
    a.caret_period_for_test(None);
    type_custom_accent(&mut a, "#4fa3a5");
    a.key_down(
        0x41,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    let c = a
        .look_form
        .as_ref()
        .unwrap()
        .control_rect(custom_accent_row(&a));
    right_click_at(&mut a, c.right() - 20.0, c.cy(), false);
    assert!(a.look_text_menu.is_some());
    shot("look-row-edit-menu", &mut a);
    let menu = a.look_text_menu.as_ref().unwrap().menu(0).unwrap().rect();
    check_shadow_sample(&mut a, "field edit menu", &shadow_points(menu));

    // A picker changed from incomplete text saves its draft on an outside press (D-075).
    for (scheme, name) in [
        (Scheme::Dark, "look-colour-outside-saved"),
        (Scheme::Light, "look-colour-outside-saved-light"),
    ] {
        host(Some((61.0, 245.0, false)));
        grouped_playlist(&[14, 15, 16], 15, 12);
        let mut a = new_app(1100, 700, 1.0);
        set_look(&mut a, |l| {
            l.base.scheme = scheme;
            l.base.accent = AccentFrom::Custom(l.custom);
        });
        let original = a.look.custom;
        a.choose(Choice::Look);
        a.paint();
        type_custom_accent(&mut a, "#12");
        assert!(a.key_down(0x73, Mods::NONE));
        let picker = a
            .look_form
            .as_ref()
            .unwrap()
            .picker_confirmation_layout()
            .unwrap();
        click_at(&mut a, picker.picker.square.cx(), picker.picker.square.cy());
        click_at(&mut a, 4.0, 4.0);
        assert!(!a.look_colour_open());
        assert_ne!(a.look.custom, original);
        shot(name, &mut a);
    }

    // The picker opened from the keyboard, F4 on the focused row, and Tab twice reaching its hex
    // field, where the ring is drawn.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.base.accent = AccentFrom::Custom(l.custom);
    });
    a.choose(Choice::Look);
    a.paint();
    click_custom_field(&mut a);
    assert!(a.key_down(0x73, Mods::NONE), "the dialog had the key");
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        Some(crate::look::ID_CUSTOM),
        "F4 opened the picker"
    );
    a.key_down(0x09, Mods::NONE);
    a.key_down(0x09, Mods::NONE);
    shot("look-colour-keys", &mut a);

    // A look file opened: a light scheme in Solarized's colours, over a playing grouped list.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    let file = [
        "mdplay-look 1",
        "scheme light",
        "accent #268bd2",
        "custom #268bd2",
        "colour.page #fdf6e3",
        "colour.pane #f5efdc",
        "colour.bar #eee8d5",
        "colour.title #eee8d5",
        "colour.text #586e75",
        "colour.muted #839496",
        "colour.line #e4ddc8",
        "colour.hover #e8e1cc",
    ];
    assert!(a.open_look_file(&(file.join("\n") + "\n")));
    assert_eq!(a.look.colours.len(), 8, "every colour of the file was read");
    assert_eq!(a.skin.pal.page, [0xfd, 0xf6, 0xe3]);
    a.pending.clear();
    shot("look-file-opened", &mut a);
    host(Some((61.0, 245.0, false)));
    let mut a = new_app(1650, 1050, 1.5);
    set_look(&mut a, max);
    click_at(&mut a, lay.menu.cx(), lay.menu.cy());
    a.paint();
    assert!(a.menu.is_some(), "the menu opened");
    shot("menu-open-150-max", &mut a);

    // The main menu bar (L2): foobar2000's six menus over a playing grouped list.
    let bar_host = || {
        host(Some((61.0, 245.0, false)));
        art_playlist(&[11, 12], 12, 1);
        fake::fake_main_menus();
    };
    let bar_app = |place: MenuBar, w: u32, h: u32, scale: f32| {
        let mut a = new_app(w, h, scale);
        a.reload_playlist();
        set_look(&mut a, |l| l.menubar = place);
        a.paint();
        a
    };
    let title_at = |a: &App, i: usize| a.title_rects()[i];

    // Hidden, as the owner has it: Alt shows the row with File lit and the access keys.
    bar_host();
    let mut a = bar_app(MenuBar::Hidden, 1100, 700, 1.0);
    assert!(a.alt_tap());
    shot("menubar-alt", &mut a);

    // On its own row, the pointer over View.
    bar_host();
    let mut a = bar_app(MenuBar::Row, 1100, 700, 1.0);
    let r = title_at(&a, 2);
    a.mouse_move(r.cx() as i32, r.cy() as i32, false);
    shot("menubar-row", &mut a);

    // File opened by a click, joined to its title, the pointer on Add files...
    bar_host();
    let mut a = bar_app(MenuBar::Row, 1100, 700, 1.0);
    let r = title_at(&a, 0);
    click_at(&mut a, r.cx(), r.cy());
    a.apply_actions();
    a.paint();
    let row = cascade(&a).menu(0).expect("File").row_rect(2);
    a.mouse_move(row.cx() as i32, row.cy() as i32, false);
    assert_eq!(a.bar_menu, Some(0), "File opened");
    shot("menubar-open", &mut a);

    // Hidden, F10 then Right: Edit by the keyboard, its first enabled command lit, underlines on.
    bar_host();
    let mut a = bar_app(MenuBar::Hidden, 1100, 700, 1.0);
    assert!(a.key_down(0x79, Mods::NONE));
    a.apply_actions();
    a.paint();
    assert!(a.key_down(0x27, Mods::NONE));
    a.apply_actions();
    assert_eq!(a.bar_menu, Some(1), "Edit opened");
    shot("menubar-keyboard", &mut a);

    // In the toolbar, Playback open.
    bar_host();
    let mut a = bar_app(MenuBar::Toolbar, 1100, 700, 1.0);
    let r = title_at(&a, 3);
    click_at(&mut a, r.cx(), r.cy());
    a.apply_actions();
    assert_eq!(a.bar_menu, Some(3), "Playback opened");
    shot("menubar-toolbar", &mut a);

    // Light, on its own row, View open with its checked item.
    bar_host();
    let mut a = bar_app(MenuBar::Row, 1100, 700, 1.0);
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    let r = title_at(&a, 2);
    click_at(&mut a, r.cx(), r.cy());
    a.apply_actions();
    assert_eq!(a.bar_menu, Some(2), "View opened");
    shot("menubar-light", &mut a);

    // At 150%, File open with its Recent submenu.
    bar_host();
    let mut a = bar_app(MenuBar::Row, 1650, 1050, 1.5);
    let r = title_at(&a, 0);
    click_at(&mut a, r.cx(), r.cy());
    a.apply_actions();
    a.paint();
    let row = cascade(&a).menu(0).expect("File").row_rect(4);
    let (px, py) = ((row.cx() * a.scale) as i32, (row.cy() * a.scale) as i32);
    a.mouse_move(px, py, false);
    a.dwell_elapsed();
    a.paint();
    assert_eq!(cascade(&a).levels(), 2, "Recent opened");
    shot("menubar-150", &mut a);

    // The toolbar's choices (L3): playing the first album's second track, the look's default
    // being one Play/Pause (which shows Pause while playing) and the seek bar on its own row.
    let tools_app = |transport: Transport, seek: SeekBar, w: u32, h: u32, scale: f32| {
        host(Some((61.0, 245.0, false)));
        art_playlist(&[11, 12], 12, 1);
        fake::with(|h| h.title_text = "Song number 2 of Preservation\tNadia Reid".into());
        let mut a = new_app(w, h, scale);
        a.reload_playlist();
        set_look(&mut a, |l| {
            l.transport = transport;
            l.seek = seek;
        });
        a.refresh();
        a.paint();
        a
    };

    // Play and Pause apart: Play lit while playing, as mdplay's first toolbar.
    let mut a = tools_app(Transport::Separate, SeekBar::Row, 1100, 700, 1.0);
    shot("tools-separate", &mut a);

    // The seek bar in the toolbar, no row of its own; the pointer on it.
    let mut a = tools_app(Transport::Toggle, SeekBar::Toolbar, 1100, 700, 1.0);
    let seek = a.geom().seek;
    a.mouse_move(seek.cx() as i32, seek.cy() as i32, false);
    shot("tools-seek-toolbar", &mut a);

    // Its own row after the now-playing strip: cover, title and artist.
    let mut a = tools_app(Transport::Toggle, SeekBar::NowPlaying, 1100, 700, 1.0);
    assert!(a.geom().np.w > 0.0);
    shot("tools-np", &mut a);
    let mut a = tools_app(Transport::Toggle, SeekBar::NowPlaying, 1650, 1050, 1.5);
    shot("tools-np-150", &mut a);

    // The smallest window with the menu bar and the seek bar both in the toolbar: what does not
    // fit (here the volume's text, the volume, the order field and the times) is left out rather
    // than drawn under the menu button, the seek bar alone kept.
    let mut a = tools_app(Transport::Toggle, SeekBar::Toolbar, MIN_W as u32, 700, 1.0);
    fake::fake_main_menus();
    a.bar = Bar::new(&host::mm_titles());
    set_look(&mut a, |l| l.menubar = MenuBar::Toolbar);
    a.paint();
    assert_eq!(a.geom().volume_text.w, 0.0);
    shot("tools-narrow", &mut a);

    // Motion (L4): states caught part way, 60 ms into a 167 ms motion (the runner otherwise draws
    // every value at its target). The order menu unfolding from under its field.
    let moving = |look: &dyn Fn(&mut crate::look::Look)| {
        host(Some((61.0, 245.0, false)));
        let mut a = new_app(1100, 700, 1.0);
        a.moving.in_tests = true;
        set_look(&mut a, look);
        hover_at(&mut a, 0.0, 600.0);
        a.paint();
        a
    };
    let open_order = |a: &mut App| {
        let r = a.geom().order;
        click_at(a, r.cx(), r.cy());
        hover_at(a, 0.0, 600.0);
        a.paint();
    };
    let mut a = moving(&|_| {});
    open_order(&mut a);
    frames_for(&mut a, 60);
    shot("motion-unfold", &mut a);
    // The other way in: fading in, dropping 6 px into place.
    let mut a = moving(&|l| l.entrance = crate::theme::Entrance::Drop);
    open_order(&mut a);
    frames_for(&mut a, 60);
    shot("motion-drop", &mut a);
    // A closed menu's last pixels fading out where it was.
    let mut a = moving(&|_| {});
    open_order(&mut a);
    frames_for(&mut a, 400);
    a.key_down(0x1B, Mods::NONE);
    hover_at(&mut a, 0.0, 601.0);
    a.paint();
    frames_for(&mut a, 130);
    shot("motion-closing", &mut a);
    // The owner's Soft drop and dismissal over acrylic, at half opacity in each direction.
    for (name, opening) in [
        ("backdrop-soft-drop", true),
        ("backdrop-soft-closing", false),
    ] {
        let mut a = moving(&|l| {
            l.base.motion = mdshared_ui::appearance::Speed::Soft;
            l.depth = Depth::Cards;
            l.entrance = crate::theme::Entrance::Drop;
            l.pane_frost = 35;
        });
        a.set_focused(true);
        a.sync_frost(&mut Shows);
        open_order(&mut a);
        if opening {
            frames_for(&mut a, 125);
        } else {
            frames_for(&mut a, 300);
            a.key_down(0x1b, Mods::NONE);
            a.paint();
            frames_for(&mut a, 75);
        }
        shot(name, &mut a);
    }
    // A submenu sliding in from beside its row, the playlist's menu open at rest.
    let mut a = moving(&|_| {});
    grouped_playlist(&[14, 15, 16], 15, 12);
    fake::fake_menu();
    a.reload_playlist();
    open_menu_at(&mut a, 12);
    frames_for(&mut a, 400);
    let row = cascade(&a)
        .menu(0)
        .expect("the top level")
        .row_rect(OWN + 3);
    hover_at(&mut a, row.cx(), row.cy());
    a.dwell_elapsed();
    a.paint();
    assert_eq!(cascade(&a).levels(), 2, "the submenu opened");
    frames_for(&mut a, 60);
    shot("motion-submenu", &mut a);
    // A tab chosen: its page and underline on their way from the first tab, its pane rising in.
    let mut a = moving(&|_| {});
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art) (slot console)))")
            .expect("the format"),
    );
    a.paint();
    let tabs = tab_rects(&a);
    click_at(&mut a, tabs[2].cx(), tabs[2].cy());
    hover_at(&mut a, 0.0, 600.0);
    a.paint();
    frames_for(&mut a, 60);
    shot("motion-tab", &mut a);
    // A main menu unfolding joined under its title, the menu bar on its own row.
    let mut a = moving(&|l| l.menubar = MenuBar::Row);
    fake::fake_main_menus();
    a.bar = Bar::new(&host::mm_titles());
    a.paint();
    let t = a.title_rects()[1];
    click_actions(&mut a, t.cx(), t.cy());
    hover_at(&mut a, t.cx(), t.cy());
    a.paint();
    assert!(a.ctx.is_some(), "the menu opened");
    frames_for(&mut a, 60);
    shot("motion-bar-unfold", &mut a);
    // Play/Pause as playback pauses: Pause's two bars giving way to Play's triangle.
    let mut a = moving(&|_| {});
    host(Some((61.0, 245.0, true)));
    a.refresh();
    a.paint();
    frames_for(&mut a, 60);
    shot("motion-toggle", &mut a);

    // The Cards depth (L5): each pane a rounded, bordered card on the bars' tone, 6 px apart and
    // from the window's sides and foot; playing, with covers.
    let cards = |scheme: Scheme, w: u32, h: u32, scale: f32| {
        host(Some((61.0, 245.0, false)));
        art_playlist(&[11, 12], 12, 1);
        let mut a = new_app(w, h, scale);
        a.reload_playlist();
        set_look(&mut a, |l| {
            l.depth = Depth::Cards;
            l.base.scheme = scheme;
        });
        a.refresh();
        a.paint();
        a
    };
    let mut a = cards(Scheme::Dark, 1100, 700, 1.0);
    shot("depth-cards", &mut a);
    let mut a = cards(Scheme::Light, 1100, 700, 1.0);
    shot("depth-cards-light", &mut a);
    let mut a = cards(Scheme::Dark, 1650, 1050, 1.5);
    shot("depth-cards-150", &mut a);
    // Layout Editing Mode over cards: the frames follow the cards' corners.
    let mut a = cards(Scheme::Dark, 1100, 700, 1.0);
    a.enter_edit();
    a.paint();
    shot("layout-edit-cards", &mut a);
    // A chip held over a card's right half: the preview takes the card's corners.
    let mut a = cards(Scheme::Dark, 1100, 700, 1.0);
    a.enter_edit();
    let area = a.main_rect();
    let (chip, _) = a
        .edit_handles()
        .into_iter()
        .find(|(h, _)| h.element == "album-art")
        .expect("a chip for the album art");
    let chip = chip.rect;
    let stack = a.lay.solve(area).find(&[1, 1]).expect("the tab stack").rect;
    let (px, py) = (chip.cx() as i32, chip.cy() as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    a.mouse_move(px + 12, py + 12, true);
    a.mouse_move((stack.right() - 20.0) as i32, stack.cy() as i32, true);
    assert!(a.edit_drag.as_ref().is_some_and(|d| d.target.is_some()));
    shot("layout-edit-drag-cards", &mut a);
    a.cancel_drag();

    // The title bar mdplay draws (L6). Playing, so the title shows; the pointer on maximize, then
    // on close; maximized (Restore); the menu bar's titles in it; Windows' own (no row); 150%
    // (Light is `look-light`).
    let title_bar = |w: u32, h: u32, scale: f32, look: &dyn Fn(&mut crate::look::Look)| {
        host(Some((61.0, 245.0, false)));
        fake::fake_main_menus();
        art_playlist(&[11, 12], 12, 1);
        let mut a = new_app(w, h, scale);
        a.reload_playlist();
        set_look(&mut a, look);
        a.refresh();
        a.paint();
        a
    };
    let mut a = title_bar(1100, 700, 1.0, &|_| {});
    let b = a.cap_buttons();
    hover_at(&mut a, b[1].cx(), b[1].cy());
    shot("caption-hover-max", &mut a);
    hover_at(&mut a, b[2].cx(), b[2].cy());
    shot("caption-hover-close", &mut a);
    let mut a = title_bar(1100, 700, 1.0, &|_| {});
    a.set_maximized(true);
    shot("caption-maximized", &mut a);
    let mut a = title_bar(1100, 700, 1.0, &|l| l.menubar = MenuBar::Row);
    a.measure_bar();
    a.paint();
    shot("caption-titles", &mut a);
    let mut a = title_bar(1100, 700, 1.0, &|l| {
        l.titlebar = crate::theme::TitleBar::Windows;
    });
    shot("caption-windows", &mut a);
    let mut a = title_bar(1650, 1050, 1.5, &|_| {});
    let b = a.cap_buttons();
    hover_at(&mut a, b[2].cx(), b[2].cy());
    shot("caption-150", &mut a);

    // The backdrop behind the bars (L7), over a made-up backdrop: Acrylic (the owner's), Mica,
    // Light, the Cards depth with Mica (its gaps show it too), and a menu over the frosted bars.
    let backdrop = |look: &dyn Fn(&mut crate::look::Look)| {
        let mut a = title_bar(1100, 700, 1.0, look);
        a.set_focused(true);
        a.sync_frost(&mut Shows);
        a.paint();
        assert!(a.frosted().is_some(), "frosted");
        a
    };
    let mut a = backdrop(&|_| {});
    // Not a shot: what the window adds to a frosted frame, its areas keyed out (win.rs copies
    // them out of the frame and keys them as it blits).
    {
        let (key, areas) = a.frosted().map(|(k, r)| (*k, r.to_vec())).expect("frosted");
        let w = a.bitmap().width as usize;
        let mut px: Vec<u32> = a
            .bitmap()
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let t = Instant::now();
        for r in &areas {
            mdshared_ui::frost::key_out(&key, &mut px, w, *r);
        }
        println!(
            "backdrop key out: {:.2} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    shot("backdrop-acrylic", &mut a);
    let mut a = backdrop(&|l| l.backdrop = mdshared_app::backdrop::Backdrop::Mica);
    shot("backdrop-mica", &mut a);
    let mut a = backdrop(&|l| l.base.scheme = mdshared_ui::appearance::Scheme::Light);
    shot("backdrop-light", &mut a);
    let mut a = backdrop(&|l| {
        l.backdrop = mdshared_app::backdrop::Backdrop::Mica;
        l.depth = crate::theme::Depth::Cards;
    });
    shot("backdrop-cards", &mut a);
    let mut a = backdrop(&|_| {});
    let order = a.geom().order;
    click_at(&mut a, order.cx(), order.cy());
    a.paint();
    shot("backdrop-menu", &mut a);
    let mut a = backdrop(&|l| l.reach = crate::theme::Reach::Bars);
    shot("backdrop-bars", &mut a);
    let mut a = backdrop(&|l| {
        l.reach = crate::theme::Reach::Bars;
        l.depth = crate::theme::Depth::Cards;
    });
    shot("backdrop-cards-bars", &mut a);
    let mut a = backdrop(&|l| {
        l.reach = crate::theme::Reach::Side;
        l.depth = Depth::Cards;
        l.base.scheme = Scheme::Light;
    });
    a.set_layout(Layout::parse("(mdplay-layout 1 (split h 0.3 0 0.7 0 (tabs 0 (slot album-art) (slot console)) (slot playlist)))").unwrap());
    a.refresh();
    shot("backdrop-cards-side-art-tabs", &mut a);
    let mut a = backdrop(&|l| {
        l.reach = crate::theme::Reach::Bars;
        l.depth = Depth::Cards;
    });
    a.enter_edit();
    a.paint();
    shot("backdrop-cards-edit-banner", &mut a);
    for (name, scale, scheme) in [
        ("backdrop-card-corner-light", 1.0, Scheme::Light),
        ("backdrop-card-corner-dark-150", 1.5, Scheme::Dark),
        ("backdrop-card-corner-light-150", 1.5, Scheme::Light),
    ] {
        let mut a = title_bar(
            (1100.0 * scale) as u32,
            (700.0 * scale) as u32,
            scale,
            &|l| {
                l.depth = Depth::Cards;
                l.reach = crate::theme::Reach::Bars;
                l.base.scheme = scheme;
            },
        );
        a.set_focused(true);
        a.sync_frost(&mut Shows);
        shot(name, &mut a);
    }
    let mut a = title_bar(1650, 1050, 1.5, &|_| {});
    a.set_focused(true);
    a.sync_frost(&mut Shows);
    a.paint();
    shot("backdrop-150", &mut a);
    // The whole window frosted, the panes letting through less: dark, light, Cards, and the
    // panes letting through as much as the bars.
    let whole = |l: &mut crate::look::Look| l.reach = crate::theme::Reach::Window;
    let mut a = backdrop(&whole);
    shot("backdrop-window", &mut a);
    let mut a = backdrop(&|l| {
        whole(l);
        l.base.scheme = mdshared_ui::appearance::Scheme::Light;
    });
    shot("backdrop-window-light", &mut a);
    let mut a = backdrop(&|l| {
        whole(l);
        l.depth = crate::theme::Depth::Cards;
    });
    shot("backdrop-window-cards", &mut a);
    let mut a = backdrop(&|l| {
        whole(l);
        l.pane_frost = 100;
    });
    shot("backdrop-window-100", &mut a);
    // The playlist tinted solid while the other panes let the backdrop through; and with Cards.
    let mut a = backdrop(&|l| {
        whole(l);
        l.playlist_frost = 0;
    });
    shot("backdrop-window-playlist", &mut a);
    let mut a = backdrop(&|l| {
        whole(l);
        l.depth = crate::theme::Depth::Cards;
        l.playlist_frost = 10;
    });
    shot("backdrop-window-playlist-cards", &mut a);
    // At 150% with Cards; and the playlist's menu open over the frosted panes, opaque.
    let mut a = title_bar(1650, 1050, 1.5, &|l| {
        whole(l);
        l.depth = crate::theme::Depth::Cards;
    });
    a.set_focused(true);
    a.sync_frost(&mut Shows);
    a.paint();
    shot("backdrop-window-150", &mut a);
    let mut a = backdrop(&whole);
    fake::fake_menu();
    open_menu_at(&mut a, 3);
    shot("backdrop-window-menu", &mut a);

    // The command palette (D-038) over a playing playlist: every main menu command by its path,
    // the first selected; the list narrowed by "play"; Light.
    let palette = |look: &dyn Fn(&mut crate::look::Look)| {
        let mut a = title_bar(1100, 700, 1.0, look);
        assert!(a.key_unclaimed(0x50, ctrl_shift()));
        a.apply_actions();
        assert!(a.palette_open());
        a.paint();
        a
    };
    let mut a = palette(&|_| {});
    shot("palette", &mut a);
    check_shadow_sample(&mut a, "command palette", &[(872, 408)]);
    for ch in "play".chars() {
        a.char_in(ch);
    }
    a.paint();
    shot("palette-query", &mut a);
    a.caret_period_for_test(Some(std::time::Duration::from_millis(500)));
    a.paint();
    a.moving.clock.advance_ms(500);
    a.frame_due();
    shot("palette-query-caret-off", &mut a);
    a.caret_period_for_test(None);
    // The query box's edit menu, opened by a right press on "play": Cut, Copy, Paste and Select
    // all, drawn by the shared palette over its card. The test executable's fixed empty
    // clipboard makes Paste disabled, independently of the desktop.
    let f = a.palette.as_ref().expect("open").palette.field_rect();
    let (x, y) = ((f.x + f.w * 0.3) as i32, f.cy() as i32);
    crate::test_clipboard::clear();
    let probes = crate::test_clipboard::probes();
    a.right_down(x, y);
    assert_eq!(crate::test_clipboard::probes(), probes + 1);
    a.right_up(x, y, false);
    assert!(a.palette.as_ref().expect("open").palette.edit_menu_open());
    a.paint();
    shot("palette-edit-menu", &mut a);
    let mut a = palette(&|l| l.base.scheme = mdshared_ui::appearance::Scheme::Light);
    shot("palette-light", &mut a);
    let mut a = title_bar(1650, 1050, 1.5, &|_| {});
    assert!(a.key_unclaimed(0x50, ctrl_shift()));
    a.apply_actions();
    a.paint();
    shot("palette-150", &mut a);

    // foobar2000's own elements in the layout (D-039): the shots have no real element, so what
    // they show is mdplay's side. Layout Editing Mode with a Peak meter where the album art was
    // and the Console as the stack's tab: the elements hidden, their panes name them.
    const PEAK: &str = "0f1a7b3d-4c25-4e6b-9a8f-2d7c6e5b4a39";
    const SPECTRUM: &str = "d947777c-94c7-409a-b02c-9b0eb9e374fa";
    const CONSOLE: &str = "5b652d25-ce44-4737-99bb-a3ab2c0506ff";
    let offer = || {
        fake::with(|h| {
            h.dui = vec![
                (
                    PEAK.into(),
                    "Peak meter".into(),
                    "Playback visualisation".into(),
                ),
                (
                    SPECTRUM.into(),
                    "Spectrum".into(),
                    "Playback visualisation".into(),
                ),
                (CONSOLE.into(), "Console".into(), "Utility".into()),
            ]
        })
    };
    let hosted = |missing: bool| {
        let mut l = Layout::default_layout();
        let left = if missing {
            "dui.00000000-0000-0000-0000-000000000001".to_string()
        } else {
            dui::slot_id(PEAK)
        };
        let tab = dui::slot_id(if missing { SPECTRUM } else { CONSOLE });
        assert!(l.replace("album-art", &left) && l.replace("console", &tab));
        assert!(l.set_active(&[1, 1], 2));
        l
    };
    // The fake shim leaves the child rectangles empty, so these show mdplay's backing surface
    // and edges under a side pane and under the selected tab.
    for (name, scheme, depth, enabled, scale) in [
        ("dui-panel-dark", Scheme::Dark, Depth::Tones, true, 1.0),
        ("dui-panel-light", Scheme::Light, Depth::Tones, true, 1.0),
        (
            "dui-panel-cards-150",
            Scheme::Light,
            Depth::Cards,
            true,
            1.5,
        ),
        (
            "dui-panel-style-off",
            Scheme::Light,
            Depth::Tones,
            false,
            1.0,
        ),
    ] {
        host(None);
        grouped_playlist(&[14, 15, 16], 15, 12);
        offer();
        let mut a = new_app((1100.0 * scale) as u32, (700.0 * scale) as u32, scale);
        set_look(&mut a, |l| {
            l.base.scheme = scheme;
            l.depth = depth;
            l.backdrop = mdshared_app::backdrop::Backdrop::Off;
            l.hosted_panel_style = enabled;
        });
        a.set_layout(hosted(false));
        a.dui_sync();
        shot(name, &mut a);
    }
    host(None);
    grouped_playlist(&[14, 15, 16], 15, 12);
    offer();
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.base.scheme = Scheme::Light;
        l.depth = Depth::Cards;
        l.backdrop = mdshared_app::backdrop::Backdrop::Mica;
        l.reach = Reach::Window;
    });
    a.set_layout(hosted(false));
    a.set_focused(true);
    a.sync_frost(&mut Shows);
    a.dui_sync();
    shot("backdrop-window-hosted", &mut a);
    a.set_grouping(crate::playlist::view::Grouping::Custom);
    assert!(a.group_form.is_some());
    a.dui_sync();
    shot("backdrop-window-hosted-grouping", &mut a);

    // The waveform minibar over the playlist (its background; the shots have no element) with the
    // whole window frosted: as see-through as the pane it is in (D-265). The element under the
    // playlist has its backdrop turned off.
    for (name, scheme, scale) in [
        ("backdrop-window-hosted-glass", Scheme::Dark, 1.0),
        ("backdrop-window-hosted-glass-light-150", Scheme::Light, 1.5),
    ] {
        const MINIBAR: &str = "22163e17-cef9-40fb-a546-149473f649d0";
        host(None);
        grouped_playlist(&[14, 15, 16], 15, 12);
        offer();
        fake::with(|h| {
            h.dui.push((
                MINIBAR.into(),
                "Waveform minibar (mod)".into(),
                "Playback Information".into(),
            ))
        });
        let mut a = new_app((1100.0 * scale) as u32, (700.0 * scale) as u32, scale);
        set_look(&mut a, |l| {
            l.base.scheme = scheme;
            l.backdrop = mdshared_app::backdrop::Backdrop::Mica;
            l.reach = Reach::Window;
        });
        let text = format!(
            "(mdplay-layout 2 (backdrop dui.{SPECTRUM} off) \
             (split v 0.2 60 0.5 200 0.3 100 (slot dui.{MINIBAR}) \
             (slot playlist) (slot dui.{SPECTRUM})))"
        );
        a.set_layout(Layout::parse(&text).expect("the layout reads"));
        a.set_focused(true);
        a.sync_frost(&mut Shows);
        a.paint();
        a.dui_sync();
        shot(name, &mut a);
    }

    // The playback order's menu over a hosted element: its shadow lies on the element's own
    // picture, up to the card's edge (D-267).
    for (name, scheme, scale) in [
        ("hosted-menu-shadow", Scheme::Light, 1.0),
        ("hosted-menu-shadow-dark-150", Scheme::Dark, 1.5),
    ] {
        host(None);
        grouped_playlist(&[14, 15, 16], 15, 12);
        offer();
        fake::with(|h| h.dui_shade_works = true);
        let mut a = new_app((1100.0 * scale) as u32, (700.0 * scale) as u32, scale);
        set_look(&mut a, |l| l.base.scheme = scheme);
        let text = format!(
            "(mdplay-layout 1 (split v 0.6 300 0.4 200 (slot dui.{CONSOLE}) (slot playlist)))"
        );
        a.set_layout(Layout::parse(&text).expect("the layout reads"));
        a.paint();
        a.dui_sync();
        let order = a.geom().order;
        click_at(&mut a, order.cx(), order.cy());
        a.paint();
        a.dui_sync();
        shot(name, &mut a);
    }

    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    offer();
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(hosted(false));
    a.paint();
    a.dui_sync();
    a.enter_edit();
    a.dui_sync();
    shot("dui-editing", &mut a);

    // One that foobar2000 no longer has and one whose own code failed: each pane says so.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    offer();
    fake::with(|h| h.dui_fails.push(SPECTRUM.into()));
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(hosted(true));
    a.paint();
    a.dui_sync();
    shot("dui-missing", &mut a);

    // The layout menu's Replace with: mdplay's own free elements (the empty one always, D-104),
    // then foobar2000's by group, the Playback visualisation group open (the Peak meter in use is
    // offered again, as another instance, D-101).
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    offer();
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(hosted(false));
    a.enter_edit();
    let r = a.playlist_rect().expect("the layout has a playlist");
    right_click_at(&mut a, r.x + 140.0, r.y + 90.0, false);
    a.paint();
    let replace = a.edit_cascade().menu(0).expect("the top level").row_rect(0);
    click_actions(&mut a, replace.cx(), replace.cy());
    a.paint();
    let menu = a.edit_cascade().menu(1).expect("Replace with");
    let group = menu.row_rect(
        menu.items
            .iter()
            .position(|item| item.label.replace('&', "") == "Playback visualisation")
            .expect("Playback visualisation"),
    );
    click_actions(&mut a, group.cx(), group.cy());
    a.paint();
    assert_eq!(a.edit_cascade().levels(), 3, "the group opened");
    let spectrum = a.edit_cascade().menu(2).expect("the group").row_rect(1);
    hover_at(&mut a, spectrum.cx(), spectrum.cy());
    shot("dui-edit-menu", &mut a);

    // The layout menu of a hosted element's pane, "Show backdrop" chosen, with the whole window
    // frosted (D-268).
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    offer();
    let mut a = new_app(1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.backdrop = mdshared_app::backdrop::Backdrop::Mica;
        l.reach = Reach::Window;
    });
    let text =
        format!("(mdplay-layout 1 (split v 0.6 300 0.4 200 (slot dui.{CONSOLE}) (slot playlist)))");
    a.set_layout(Layout::parse(&text).expect("the layout reads"));
    a.set_focused(true);
    a.sync_frost(&mut Shows);
    a.enter_edit();
    a.paint();
    let main = a.main_rect();
    let slot = format!("dui.{CONSOLE}");
    let r = a.lay.element_rect(main, &slot).expect("the console's pane");
    right_click_at(&mut a, r.x + 140.0, r.y + 60.0, false);
    a.paint();
    assert_eq!(a.edit_cascade().levels(), 1, "the layout menu opened");
    shot("dui-backdrop-menu", &mut a);

    // A tab holding a sub-layout (D-100), tabs with the owner's names (D-103) and an empty pane
    // (D-104): the right-hand stack's first tab, "Track", is Now playing over Album art; its
    // second, "Meters", the spectrum; an empty pane under the playlist.
    let gaps = Layout::parse(
        "(mdplay-layout 3
          (split h 0.7 240 0.3 150
            (split v 0.8 200 0.2 60 (slot playlist) (slot empty))
            (tabs 0
              (tab \"Track\" (split v 0.5 100 0.5 100 (slot now-playing) (slot album-art)))
              (tab \"Meters\" (slot spectrum))
              (slot console))))",
    )
    .expect("the format");
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(gaps.clone());
    shot("tab-sub-layout", &mut a);
    // In Layout Editing Mode: the sub-layout's panes have their chips; the tab holding them has
    // none (it is chosen, not dragged).
    a.enter_edit();
    shot("tab-sub-layout-edit", &mut a);
    // The banner asks for the "Meters" tab's name.
    a.edit_command("spectrum", super::edit::CMD_RENAME_TAB);
    a.paint();
    shot("tab-rename", &mut a);
    a.char_in('X');
    a.key_down(0x24, Mods::NONE);
    a.char_in('Y');
    a.key_down(
        0x5A,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    shot("tab-rename-undo", &mut a);
    // The layout menu on a tab that is one pane: Split inside the tab, its sides open.
    a.layouts_cancel();
    a.set_layout(gaps);
    let (path, i) = a.lay.stack_of("console").expect("a tab");
    assert!(a.lay.set_active(&path, i));
    a.paint();
    let r = a.lay.element_rect(a.main_rect(), "console").expect("shown");
    right_click_at(&mut a, r.x + 120.0, r.y + 120.0, false);
    a.paint();
    let labels: Vec<String> = a
        .edit_cascade()
        .menu(0)
        .expect("the top level")
        .items
        .iter()
        .map(|i| i.label.clone())
        .collect();
    let row = labels
        .iter()
        .position(|l| l.replace('&', "") == "Split inside the tab")
        .expect("the row");
    let split = a
        .edit_cascade()
        .menu(0)
        .expect("the top level")
        .row_rect(row);
    click_actions(&mut a, split.cx(), split.cy());
    a.paint();
    let right = a.edit_cascade().menu(1).expect("the sides").row_rect(1);
    hover_at(&mut a, right.cx(), right.cy());
    a.paint();
    shot("tab-split-menu", &mut a);

    // Two instances of foobar2000's Console side by side in one tab (D-101), in the mode: their
    // chips say which is which.
    host(Some((61.0, 245.0, false)));
    grouped_playlist(&[14, 15, 16], 15, 12);
    offer();
    let two = Layout::parse(&format!(
        "(mdplay-layout 3
          (split h 0.6 240 0.4 200
            (slot playlist)
            (tabs 0
              (tab \"Consoles\" (split h 0.5 100 0.5 100 (slot {c}) (slot {c}.2)))
              (slot spectrum))))",
        c = dui::slot_id(CONSOLE)
    ))
    .expect("the format");
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(two);
    a.paint();
    a.dui_sync();
    a.enter_edit();
    a.dui_sync();
    shot("dui-instances-edit", &mut a);

    // mdplay's own visualizer (D-040, D-141), its tab the one showing: a track heard for 8 s (the
    // loudness column's figures), then louder a moment ago, so the caps hold above the bars and
    // the meters' above theirs; Light, Cards, at 150%; and at rest (stopped), the caps on the
    // floor and no figures.
    let spectrum = |look: &dyn Fn(&mut crate::look::Look),
                    vis: &dyn Fn(&mut crate::spectrum::settings::VisSettings),
                    feed: &dyn Fn(&mut App),
                    w: u32,
                    h: u32,
                    scale: f32,
                    play: bool| {
        host(play.then_some((61.0, 245.0, false)));
        grouped_playlist(&[14, 15, 16], 15, 12);
        let mut a = new_app(w, h, scale);
        set_look(&mut a, look);
        vis(&mut a.look.vis);
        a.apply_vis_look();
        let mut l = Layout::default_layout();
        let (path, i) = l
            .stack_of(crate::spectrum::ELEMENT)
            .expect("a Spectrum tab");
        assert!(l.set_active(&path, i));
        a.set_layout(l);
        a.refresh();
        a.paint();
        if play {
            feed(&mut a);
        }
        for (frames, gain) in [(8, 1.0), (5, 0.35)] {
            fake::with(|h| h.vis = Some(track_pcm(gain)));
            for _ in 0..frames {
                a.moving.clock.advance_ms(crate::spectrum::FRAME_MS);
                a.frame_due();
                a.paint();
            }
        }
        a
    };
    // 8 s of the track, half a second a read.
    let heard = |a: &mut App| {
        fake::with(|h| {
            let mut v = track_pcm(0.7);
            v.per_read = 24_000;
            h.vis = Some(v);
        });
        for _ in 0..16 {
            a.moving.clock.advance_ms(crate::spectrum::FRAME_MS);
            a.frame_due();
        }
        a.paint();
    };
    let none = |_: &mut crate::spectrum::settings::VisSettings| {};
    let mut a = spectrum(&|_| {}, &none, &heard, 1100, 700, 1.0, true);
    shot("spectrum", &mut a);
    let mut a = spectrum(
        &|l| l.base.scheme = Scheme::Light,
        &none,
        &heard,
        1100,
        700,
        1.0,
        true,
    );
    shot("spectrum-light", &mut a);
    let mut a = spectrum(
        &|l| l.depth = Depth::Cards,
        &none,
        &heard,
        1100,
        700,
        1.0,
        true,
    );
    shot("spectrum-cards", &mut a);
    let mut a = spectrum(&|_| {}, &none, &heard, 1650, 1050, 1.5, true);
    shot("spectrum-150", &mut a);
    let mut a = spectrum(&|_| {}, &none, &heard, 1100, 700, 1.0, false);
    shot("spectrum-still", &mut a);
    // D-040's peak meters in the column instead (a setting).
    use crate::spectrum::settings::{Badge, Column, Mode, Palette};
    let mut a = spectrum(
        &|_| {},
        &|s| s.column = Column::Peaks,
        &heard,
        1100,
        700,
        1.0,
        true,
    );
    shot("spectrum-peaks", &mut a);
    // A seek in the middle: the track's figures are partial, muted with a tilde (D-143).
    let seek = |a: &mut App| {
        heard(a);
        fake::with(|h| h.vis.as_mut().unwrap().epoch = 2);
        for _ in 0..16 {
            a.moving.clock.advance_ms(crate::spectrum::FRAME_MS);
            a.frame_due();
        }
        a.paint();
    };
    let mut a = spectrum(&|_| {}, &none, &seek, 1100, 700, 1.0, true);
    shot("spectrum-partial", &mut a);
    // The badge as PSR and true peak, with a target line at -14 LUFS; and the grid with 80 bars.
    let mut a = spectrum(
        &|_| {},
        &|s| {
            s.badge = Badge::PsrTp;
            s.target = Some(-14.0);
            s.grid = true;
            s.bars = 80;
        },
        &heard,
        1100,
        700,
        1.0,
        true,
    );
    shot("spectrum-psr-grid", &mut a);
    // Before DSP asked for, no tap in the chain: it reads after DSP and says so (D-141).
    let mut a = spectrum(
        &|_| {},
        &|s| s.source = crate::host::VisSource::BeforeDsp,
        &heard,
        1100,
        700,
        1.0,
        true,
    );
    shot("spectrum-note", &mut a);
    fake::with(|h| h.vis.as_mut().expect("the spectrum fixture").tap_first = true);
    a.moving.clock.advance_ms(crate::spectrum::FRAME_MS);
    a.frame_due();
    a.moving.clock.advance_ms(450);
    a.frame_due();
    shot("spectrum-tap-fallback", &mut a);
    fake::with(|h| {
        let stream = h.vis.as_mut().expect("the spectrum fixture");
        stream.tap_first = false;
        stream.tap_late = true;
    });
    a.moving.clock.advance_ms(crate::spectrum::FRAME_MS);
    a.frame_due();
    shot("spectrum-tap-late", &mut a);
    // The spectrogram (D-146): 12 s of a sweep over the track, filling the plot, in each palette;
    // Light; at 150%.
    let swept = |a: &mut App| {
        fake::with(|h| {
            let mut v = sweep_pcm();
            v.per_read = 12_000;
            h.vis = Some(v);
        });
        for _ in 0..48 {
            a.moving.clock.advance_ms(crate::spectrum::FRAME_MS);
            a.frame_due();
        }
        a.paint();
    };
    for (name, p) in [
        ("spectrogram", Palette::Accent),
        ("spectrogram-spek", Palette::Spek),
        ("spectrogram-fire", Palette::Fire),
        ("spectrogram-ice", Palette::Ice),
        ("spectrogram-mono", Palette::Mono),
    ] {
        let mut a = spectrum(
            &|_| {},
            &|s| {
                s.mode = Mode::Spectrogram;
                s.palette = p;
            },
            &swept,
            1100,
            700,
            1.0,
            true,
        );
        shot(name, &mut a);
    }
    let spec = |s: &mut crate::spectrum::settings::VisSettings| s.mode = Mode::Spectrogram;
    let mut a = spectrum(
        &|l| l.base.scheme = Scheme::Light,
        &spec,
        &swept,
        1100,
        700,
        1.0,
        true,
    );
    shot("spectrogram-light", &mut a);
    let mut a = spectrum(&|_| {}, &spec, &swept, 1650, 1050, 1.5, true);
    shot("spectrogram-150", &mut a);
    // The pane's own menu (D-147), by a right click on the bars; the hover readout over the bars
    // and over the spectrogram.
    let mut a = spectrum(&|_| {}, &none, &heard, 1100, 700, 1.0, true);
    let r = a.vis_rect().expect("shown");
    a.right_down((r.x + 120.0) as i32, (r.y + 40.0) as i32);
    a.right_up((r.x + 120.0) as i32, (r.y + 40.0) as i32, false);
    shot("spectrum-menu", &mut a);
    let mut a = spectrum(&|_| {}, &none, &heard, 1100, 700, 1.0, true);
    let r = a.vis_rect().expect("shown");
    hover_at(&mut a, r.x + 300.0, r.y + 70.0);
    shot("spectrum-hover", &mut a);
    let mut a = spectrum(&|_| {}, &spec, &swept, 1100, 700, 1.0, true);
    let r = a.vis_rect().expect("shown");
    hover_at(&mut a, r.x + 420.0, r.y + 60.0);
    shot("spectrogram-hover", &mut a);
    // A single newest column at 128 DPI must still have a hover readout.
    let scale = 128.0 / 96.0;
    let mut a = spectrum(&|_| {}, &spec, &swept, 1467, 933, scale, true);
    let (rows, cols) = a.vis.picture.size();
    assert!(rows > 0 && cols > 0);
    a.vis.picture.resize(0, 0);
    a.vis.picture.resize(rows, cols);
    let column = vec![crate::vispro::engine::db_byte(-24.0); rows];
    a.vis.picture.add(&column, rows, &a.vis.settings, &a.skin);
    let pane = a.vis_rect().unwrap();
    let plot = crate::spectrum::view::geom(pane, a.vis.levels.count, a.vis.settings.column)
        .unwrap()
        .plot;
    a.vis.hover = Some((((plot.right() * scale).round() - 1.0) / scale, plot.cy()));
    a.dirty = true;
    shot("spectrogram-newest-hover-128dpi", &mut a);

    let mut a = spectrum(&|_| {}, &none, &heard, 1100, 700, 1.0, true);
    a.open_look();
    a.select_look_page(4);
    a.paint();
    assert!(
        a.look_form
            .as_mut()
            .unwrap()
            .focus_row(crate::look::ID_VIS_SPEC_CEILING)
    );
    shot("visualizer-range-fields", &mut a);
    a.select_look_page(5);
    assert!(
        a.look_form
            .as_mut()
            .unwrap()
            .focus_row(crate::look::ID_HOSTED_PANEL_STYLE)
    );
    shot("look-hosted-and-visualizer", &mut a);
    let mut combined = spectrum(&|_| {}, &none, &heard, 1650, 1050, 1.5, true);
    combined.open_look();
    combined.select_look_page(5);
    combined.paint();
    assert!(
        combined
            .look_form
            .as_mut()
            .unwrap()
            .focus_row(crate::look::ID_HOSTED_PANEL_STYLE)
    );
    shot("look-hosted-and-visualizer-150", &mut combined);
    let show_ranges = |a: &mut App| {
        a.dirty = true;
        a.paint();
        let form = a.look_form.as_ref().unwrap();
        let body = form.body_rect();
        for id in [crate::look::ID_VIS_LOW, crate::look::ID_VIS_SPEC_CEILING] {
            let index = form
                .rows()
                .iter()
                .position(|row| row.id() == Some(id))
                .unwrap();
            let row = form.rect_of_row(index);
            assert!(
                row.h > 0.0 && row.y >= body.y && row.bottom() <= body.bottom(),
                "row {id} must be fully visible"
            );
        }
    };
    a.select_look_page(4);
    a.paint();
    a.look_form
        .as_mut()
        .unwrap()
        .focus_row(crate::look::ID_VIS_LOW);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    a.key_down(0x41, ctrl);
    for ch in "18000".chars() {
        a.char_in(ch);
    }
    show_ranges(&mut a);
    shot("visualizer-range-error", &mut a);
    a.look_form
        .as_mut()
        .unwrap()
        .focus_row(crate::look::ID_VIS_LOW);
    a.key_down(0x41, ctrl);
    for ch in "-25".chars() {
        a.char_in(ch);
    }
    show_ranges(&mut a);
    shot("visualizer-range-clamped", &mut a);
    a.look_form
        .as_mut()
        .unwrap()
        .focus_row(crate::look::ID_VIS_HIGH);
    a.key_down(0x41, ctrl);
    a.key_down(0x08, Mods::NONE);
    show_ranges(&mut a);
    shot("visualizer-range-pending-clamp", &mut a);
    for (id, value) in [
        (crate::look::ID_VIS_LOW, "1000"),
        (crate::look::ID_VIS_HIGH, "1001"),
    ] {
        a.look_form.as_mut().unwrap().focus_row(id);
        a.key_down(0x41, ctrl);
        for ch in value.chars() {
            a.char_in(ch);
        }
    }
    show_ranges(&mut a);
    shot("visualizer-range-too-narrow", &mut a);
    let mut a = spectrum(
        &|_| {},
        &|s| {
            s.lo_hz = 50.0;
            s.hi_hz = 12_000.0;
            s.floor_db = -90.0;
            s.top_db = -6.0;
        },
        &heard,
        1100,
        700,
        1.0,
        true,
    );
    shot("spectrum-custom-range", &mut a);
    let mut a = spectrum(
        &|_| {},
        &|s| {
            s.lo_hz = 23_000.0;
            s.hi_hz = 24_000.0;
        },
        &heard,
        1100,
        700,
        1.0,
        true,
    );
    fake::with(|h| {
        h.vis = Some(fake::FakeVis::of(
            crate::vispro::signal::sine(44_100, 1.0, 1000.0, -20.0, 2),
            44_100,
            2,
        ))
    });
    for _ in 0..4 {
        a.moving.clock.advance_ms(crate::spectrum::FRAME_MS);
        a.frame_due();
    }
    shot("spectrum-above-nyquist", &mut a);
    let mut a = spectrum(&|_| {}, &|s| s.bars = 256, &heard, 680, 700, 1.0, true);
    shot("spectrum-dense-bars", &mut a);
    host(None);
    let mut a = new_app(1100, 700, 1.0);
    a.set_layout(
        Layout::parse(
            "(mdplay-layout 1 (split h 0.09 96 0.91 100 (slot spectrum) (slot playlist)))",
        )
        .unwrap(),
    );
    a.look.vis.bars = 256;
    a.look.vis.column = Column::None;
    a.look.vis.caps = false;
    a.look.vis.labels = false;
    a.apply_vis_look();
    a.vis.levels.bars[255] = 0.8;
    shot("spectrum-last-dense-bar", &mut a);
    a.set_layout(
        Layout::parse(
            "(mdplay-layout 1 (split h 0.22 200 0.78 100 (slot spectrum) (slot playlist)))",
        )
        .unwrap(),
    );
    a.vis.levels.bars[255] = 0.8;
    a.vis.out.bands = vec![crate::vispro::bands::SILENT_DB; 256];
    a.vis.out.bands[255] = -24.0;
    a.vis.out.layout = vec![(1000.0, 1100.0); 256];
    let pane = a.vis_rect().unwrap();
    let geom = crate::spectrum::view::geom(pane, 256, Column::None).unwrap();
    let hover = (
        ((geom.plot.right() * a.scale).round() - 1.0) / a.scale,
        geom.plot.cy(),
    );
    let scene = crate::spectrum::view::Scene {
        levels: &a.vis.levels,
        out: &a.vis.out,
        readout: &a.vis.readout,
        settings: &a.vis.settings,
        spectrogram: None,
        note: None,
        hover: Some(hover),
    };
    let text = crate::spectrum::view::hover_text(&geom, &scene, hover.0, hover.1, a.scale);
    assert!(text.as_deref().is_some_and(|t| t.contains("-24.0 dBFS")));
    a.vis.hover = Some(hover);
    shot("spectrum-dense-hover", &mut a);

    // The toolbar's own menu (D-045): a right click on Play, of a toolbar without Previous and
    // Random, its "Replace with" open on them; a right click on its empty part (Add, Reset).
    use crate::theme::{ToolItem as T, ToolList};
    let mut a = tools_app(Transport::Separate, SeekBar::Row, 1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.toolbar = ToolList::new([T::Stop, T::Play, T::Pause, T::Next, T::Order, T::Volume])
    });
    a.paint();
    let play = a.geom().buttons[1];
    right_click_at(&mut a, play.cx(), play.cy(), false);
    a.paint();
    let row = cascade(&a).menu(0).expect("the toolbar's menu").row_rect(0);
    hover_at(&mut a, row.cx(), row.cy());
    a.dwell_elapsed();
    a.paint();
    assert_eq!(cascade(&a).levels(), 2, "Replace with opened");
    shot("toolbar-menu", &mut a);
    let mut a = tools_app(Transport::Separate, SeekBar::Row, 1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.toolbar = ToolList::new([T::Stop, T::Play, T::Order])
    });
    a.paint();
    let x = a.geom().order.right() + 120.0;
    let y = a.geom().tool.cy();
    right_click_at(&mut a, x, y, false);
    a.paint();
    assert!(a.ctx.is_some(), "the toolbar's menu on its empty part");
    shot("toolbar-menu-empty", &mut a);
    // The default toolbar beside one Play/Pause, its menu on Play/Pause: named for both, nothing
    // to replace it with or add (every item shows), nothing to reset.
    let mut a = tools_app(Transport::Toggle, SeekBar::Row, 1100, 700, 1.0);
    let play = a.geom().buttons[1];
    right_click_at(&mut a, play.cx(), play.cy(), false);
    a.paint();
    let row = cascade(&a).menu(0).expect("the toolbar's menu").row_rect(1);
    hover_at(&mut a, row.cx(), row.cy());
    a.paint();
    shot("toolbar-menu-default", &mut a);

    // A toolbar of the owner's own order, in Light with the seek bar in it: Previous,
    // Play/Pause and Next, the seek block after them, then the order field and the volume.
    let mut a = tools_app(Transport::Toggle, SeekBar::Toolbar, 1100, 700, 1.0);
    set_look(&mut a, |l| {
        l.base.scheme = Scheme::Light;
        l.toolbar = ToolList::new([T::Previous, T::Play, T::Next, T::Order, T::Volume]);
    });
    a.paint();
    shot("toolbar-custom", &mut a);
    // Every item removed: ≡ alone, the toolbar's empty part the whole row.
    let mut a = tools_app(Transport::Toggle, SeekBar::Row, 1100, 700, 1.0);
    set_look(&mut a, |l| l.toolbar = ToolList::new([]));
    a.paint();
    shot("toolbar-empty", &mut a);

    // The order menu open on Light under the backdrop through the whole window (D-045), joined to
    // its field (drawn pressed while open; at rest it is in `backdrop-light` and
    // `backdrop-window-light`, drawn from the bar and page).
    let mut a = backdrop(&|l| {
        l.base.scheme = Scheme::Light;
        l.reach = crate::theme::Reach::Window;
    });
    let order = a.geom().order;
    click_at(&mut a, order.cx(), order.cy());
    a.sync_frost(&mut Shows);
    a.paint();
    assert!(a.menu.is_some(), "the order menu opened");
    shot("backdrop-order-light", &mut a);

    // The Album art and Now playing panes (D-076), in a window with room for both: the playing
    // track's cover and caption at the left, its lines and cover in the Now playing tab.
    let panes_app = |w: u32, h: u32, scale: f32, art: Option<&[u8]>| {
        host(Some((61.0, 245.0, false)));
        art_playlist(&[], -1, 1);
        fake::with(|h| {
            h.np_art = art.map(|b| b.to_vec());
            h.np_texts.insert(
                super::panes::NOW_SCRIPT.into(),
                "Song number 2 of Preservation\tNadia Reid\tPreservation  ·  2017  ·  Folk".into(),
            );
            h.np_texts.insert(
                super::panes::LIVE_SCRIPT.into(),
                "FLAC  ·  912 kbps  ·  44100 Hz  ·  stereo\t1:01 / 4:05  ·  Track 2 of 10".into(),
            );
            h.np_texts.insert(
                super::panes::CAPTION_SCRIPT.into(),
                "Preservation\tNadia Reid".into(),
            );
            h.np_texts.insert(
                super::panes::KEY_SCRIPT.into(),
                "C:\\music\\02.flac|0".into(),
            );
        });
        let mut a = new_app(w, h, scale);
        a.event(host::EV_ART, 0.0);
        a
    };
    let mut a = panes_app(1400, 900, 1.0, Some(crate::art::fixtures::RGB));
    assert!(matches!(
        a.panes.playing.shown(),
        super::panes::Shown::Art(_)
    ));
    shot("panes-playing", &mut a);
    let mut a = panes_app(1400, 900, 1.0, Some(crate::art::fixtures::RGB));
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    shot("panes-playing-light", &mut a);
    let mut a = panes_app(2100, 1350, 1.5, Some(crate::art::fixtures::RGB));
    shot("panes-playing-150", &mut a);
    // A wide cover, letterboxed in both squares.
    let mut a = panes_app(1400, 900, 1.0, Some(crate::art::fixtures::WIDE));
    shot("panes-wide-cover", &mut a);
    // A track with no cover: plain squares with a note.
    let mut a = panes_app(1400, 900, 1.0, None);
    assert_eq!(a.panes.playing.shown(), super::panes::Shown::NoArt);
    shot("panes-no-cover", &mut a);
    let mut a = panes_app(1400, 900, 1.0, None);
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    shot("panes-no-cover-light", &mut a);
    // Stopped with the third album's first track focused: the art pane shows it; Now playing a note.
    host(None);
    art_playlist(&[11], 11, -1);
    let mut a = new_app(1400, 900, 1.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(a.panes.subject, Some(crate::host::ArtTrack::Focus));
    shot("panes-stopped-focus", &mut a);
    // Stopped, nothing focused, an empty playlist: both notes.
    host(None);
    let mut a = new_app(1400, 900, 1.0);
    assert_eq!(a.panes.subject, None);
    shot("panes-stopped-empty", &mut a);
    let mut a = new_app(1400, 900, 1.0);
    set_look(&mut a, |l| l.base.scheme = Scheme::Light);
    shot("panes-stopped-empty-light", &mut a);
    // The Album art pane's own menu.
    let mut a = panes_app(1400, 900, 1.0, Some(crate::art::fixtures::RGB));
    let r = a
        .pane_rect(super::panes::ART_ELEMENT)
        .expect("the art pane");
    right_click_at(&mut a, r.cx(), r.cy(), false);
    assert!(a.pane_menu);
    shot("panes-art-menu", &mut a);
    // The back cover shown, chosen from that menu (D-120), and the menu with it chosen.
    let mut a = panes_app(1400, 900, 1.0, Some(crate::art::fixtures::RGB));
    fake::with(|h| {
        h.np_art_kinds.insert(
            crate::host::ArtKind::Back as i32,
            crate::art::fixtures::GREY.to_vec(),
        )
    });
    a.pane_command(super::panes::CMD_KIND + crate::host::ArtKind::Back as u32);
    a.event(host::EV_ART, 0.0);
    assert!(matches!(
        a.panes.playing.shown(),
        super::panes::Shown::Art(h) if h.kind == crate::host::ArtKind::Back
    ));
    shot("panes-back-cover", &mut a);
    let r = a
        .pane_rect(super::panes::ART_ELEMENT)
        .expect("the art pane");
    right_click_at(&mut a, r.cx(), r.cy(), false);
    assert!(a.pane_menu);
    shot("panes-art-menu-back", &mut a);
    // The layout menu on the playlist's pane, its Album art column submenu open.
    let mut a = panes_app(1400, 900, 1.0, Some(crate::art::fixtures::RGB));
    a.enter_edit();
    let pl = a.playlist_rect().expect("the playlist");
    a.right_down((pl.cx() * a.scale) as i32, (pl.cy() * a.scale) as i32);
    a.right_up(
        (pl.cx() * a.scale) as i32,
        (pl.cy() * a.scale) as i32,
        false,
    );
    a.paint();
    assert!(a.edit_menu.is_some(), "the layout menu opened");
    let row = {
        let (menu, _) = a.edit_menu.as_ref().expect("the layout menu");
        let level = menu.menu(0).expect("its top level");
        let i = a
            .build_edit_menu(crate::playlist::ELEMENT)
            .nodes
            .iter()
            .position(|n| n.label == "Album art column")
            .expect("the column's row");
        level.row_rect(i)
    };
    a.mouse_move(
        (row.cx() * a.scale) as i32,
        (row.cy() * a.scale) as i32,
        false,
    );
    a.mouse_down((row.cx() * a.scale) as i32, (row.cy() * a.scale) as i32);
    a.mouse_up((row.cx() * a.scale) as i32, (row.cy() * a.scale) as i32);
    a.paint();
    shot("panes-column-menu", &mut a);
    // The art column hidden, and Large (D-076); its small covers scaled up (D-078).
    let mut a = panes_app(1400, 900, 1.0, Some(crate::art::fixtures::RGB));
    a.pane_command(super::panes::CMD_COLUMN_OFF);
    a.reload_playlist();
    assert_eq!(a.playlist.art_side(), 0.0);
    shot("playlist-art-hidden", &mut a);
    let mut a = panes_app(1400, 900, 1.0, Some(crate::art::fixtures::RGB));
    a.pane_command(super::panes::CMD_COLUMN_SIZE + 2);
    a.event(host::EV_ART, 0.0);
    a.reload_playlist();
    a.event(host::EV_ART, 0.0);
    assert_eq!(a.playlist.art_side(), 128.0);
    shot("playlist-art-large", &mut a);
    // The menus', tips' and focus ring's states (D-063 to D-065), in a function of their own: the
    // runner's frame is large enough already.
    menu_and_tip_shots(&mut shot);
    listening_shots(&mut shot);

    // The names above and the list tests/shots.ps1 checks agree.
    let names: Vec<&str> = frames.iter().map(|f| f.0).collect();
    assert_eq!(names, NAMES);
    // Every state is its own picture: no two shots of the same size are the same.
    for (i, f) in frames.iter().enumerate() {
        for g in &frames[i + 1..] {
            if f.1.len() == g.1.len() {
                assert!(f.1 != g.1, "{} and {} are the same picture", f.0, g.0);
            }
        }
    }
    for (name, _, ms) in &frames {
        println!("shot {name}: warm paint {ms:.2} ms");
        assert!(*ms < 100.0, "{name} took {ms} ms to paint");
    }
    // Not a shot: one menu level of 500 rows, which is the frame-time case the budget watches.
    // `place_in` measures every label of every open level on each paint, so a long level is what
    // could break it. A hover change and a repaint, timed as the shots are.
    host(Some((61.0, 245.0, false)));
    active_playlist(40, &[3], 3, 1);
    fake::fake_menu_long(500);
    let mut a = new_app(1100, 700, 1.0);
    let r = a.playlist_rect().expect("the layout has a playlist");
    let row = a.playlist.item_rect(r, 3).expect("the row");
    right_click_at(&mut a, row.cx(), row.cy(), false);
    a.paint();
    assert!(cascade(&a).menu(0).expect("the top level").scrolls());
    let target = cascade(&a).menu(0).expect("the top level").row_rect(40);
    {
        let (px, py) = (
            (target.cx() * a.scale) as i32,
            (target.cy() * a.scale) as i32,
        );
        a.mouse_move(px, py, false);
    }
    a.dirty = true;
    let t = Instant::now();
    a.paint();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("menu level of 500 rows: warm paint {ms:.2} ms");
    assert!(ms < 8.0, "a 500-row menu took {ms} ms to paint");
    // The launch path reads the saved tree and parses it once (D-015): what a parse of the shipped
    // tree costs, printed so the budget in docs/STATE.md can cite a figure. Not an assertion.
    let text = Layout::default_layout().to_text();
    let t = Instant::now();
    let mut parsed = 0;
    for _ in 0..100 {
        parsed += usize::from(Layout::parse(&text).is_some());
    }
    println!(
        "layout parse: {:.2} us per tree ({parsed} of 100 of a {} byte tree)",
        t.elapsed().as_secs_f64() * 1e4,
        text.len()
    );
}

/// Measures the full software frame requested by opening Look and by moving to Advanced.
/// The pre-page comparison reveals the Advanced control in the previous scrolling form.
#[test]
fn shots_measure_look_open_and_navigation() {
    for (width, height, scale) in [(1100, 700, 1.0), (1650, 1050, 1.5)] {
        host(Some((61.0, 245.0, false)));
        grouped_playlist(&[14, 15, 16], 15, 12);
        let mut a = new_app(width, height, scale);
        a.caret_period_for_test(None);
        let mut open = Vec::new();
        let mut navigate = Vec::new();
        for pass in 0..23 {
            let start = Instant::now();
            a.open_look();
            a.paint();
            if pass >= 3 {
                open.push(start.elapsed().as_secs_f64() * 1000.0);
            }

            let start = Instant::now();
            let tab = a.look_form.as_ref().unwrap().category_rect(5);
            click_at(&mut a, tab.cx(), tab.cy());
            a.paint();
            if pass >= 3 {
                navigate.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            a.look_outcome(mdshared_ui::settings::Outcome::Closed);
            a.paint();
        }
        open.sort_by(f64::total_cmp);
        navigate.sort_by(f64::total_cmp);
        println!(
            "Look {scale:.1}x: open {:.2} ms median, {:.2} ms max; navigate {:.2} ms median, {:.2} ms max (20 frames)",
            (open[9] + open[10]) / 2.0,
            open[19],
            (navigate[9] + navigate[10]) / 2.0,
            navigate[19]
        );
    }
}

fn listening_shots(shot: &mut dyn FnMut(&'static str, &mut App)) {
    use crate::listening::{EMPTY, OFFLINE, Page, UNKNOWN};
    for (i, name) in NAMES[365..].iter().enumerate() {
        let light = i % 2 == 1;
        let scale = if light { 1.5 } else { 1. };
        let k = i / 2;
        host((k != 10).then_some((25., 128., false)));
        active_playlist(12, &[3], 3, 1);
        let mut a = new_app((1100. * scale) as u32, (700. * scale) as u32, scale);
        if light {
            set_look(&mut a, |l| {
                l.base.scheme = mdshared_ui::appearance::Scheme::Light
            });
        }
        match k {
            17 => {
                set_look(&mut a, |l| {
                    l.listenbrainz = true;
                    l.biography = true;
                    l.listen_user = "invented-listener".into();
                });
                a.open_look();
                a.paint();
                a.select_look_page(5);
                a.paint();
                assert!(a.look_form.as_mut().unwrap().focus_row(crate::look::ID_BIO));
            }
            18 => {
                fake::with(|h| {
                    h.extensions = 1;
                    h.pl_cols.insert(
                        "[%rating%]".into(),
                        (0..12).map(|i| (i % 6).to_string()).collect(),
                    );
                });
                a.columns.get_mut("rating").unwrap().shown = true;
                a.playlist.set_columns(a.columns.shown());
                a.reload_playlist();
            }
            19..=28 => a.column_fixture(k - 19),
            29 => {
                a.column_fixture(1);
                a.column_outcome(mdshared_ui::settings::Outcome::Closed);
            }
            _ => {
                let mut tree = a.lay.clone();
                assert!(tree.replace("playlist", "listenbrainz"));
                a.set_layout(tree);
                let state = &mut a.panes.listening;
                state.playing = k >= 10;
                state.page = match k {
                    0 => Page::note("ListenBrainz is off · Enable in Look > Advanced"),
                    1 => Page::note("Enter a user name in Look > Advanced"),
                    2 => Page::note(UNKNOWN),
                    3 => Page::note(OFFLINE),
                    4 => Page::note(EMPTY),
                    5 => Page::note("Loading…"),
                    6..=9 => {
                        state.category = k - 6;
                        state.period = k - 6;
                        Page {
                            title: "invented-listener   ·   128 listens".into(),
                            rows: [
                                "Signal Paper  ·  North",
                                "28   Signal Paper",
                                "11   Signal Paper  ·  A folded map",
                                "6   Signal Paper  ·  North",
                            ][k - 6]
                                .lines()
                                .map(String::from)
                                .collect(),
                            ..Page::default()
                        }
                    }
                    10 => Page::note("Nothing playing"),
                    16 => Page::note("No playing artist"),
                    32 => {
                        state.love = Some(false);
                        Page {
                            title: "Signal Paper".into(),
                            rows: vec!["North".into(), "A folded map".into()],
                            note: super::listening::LOVE_OFF.into(),
                            ..Page::default()
                        }
                    }
                    30 | 31 => Page {
                        title: "Signal Paper".into(),
                        rows: vec!["North".into(), "A folded map".into()],
                        note: if k == 30 {
                            crate::listening::DENIED.into()
                        } else {
                            String::new()
                        },
                        ..Page::default()
                    },
                    _ => {
                        state.love = (k != 11).then_some(k == 13);
                        let mut page = Page {
                            title: "Signal Paper".into(),
                            rows: [
                                "North",
                                "A folded map",
                                "Top tracks",
                                "North   ·   128 listens",
                                "West   ·   98 listens",
                                "Top albums",
                                "A folded map   ·   300 listens",
                            ]
                            .map(String::from)
                            .into(),
                            ..Page::default()
                        };
                        match k {
                            12 | 13 => {
                                page.link =
                                    Some("https://en.wikipedia.org/wiki/Signal_Paper".into());
                                page.bio="Signal Paper is an invented trio. Their first album, A folded map, was recorded in a disused observatory. Each track takes its name from a point on the compass.".into();
                            }
                            14 => page.bio = "No linked biography".into(),
                            15 => page.bio = "Biography unavailable".into(),
                            _ => {}
                        }
                        page
                    }
                };
            }
        }
        frames_for(&mut a, 350);
        shot(name, &mut a);
    }
}
