//! The new pieces from markdown-shared-rs feat/anim (e08f3dc), as mdplay would hold them: the
//! menu bar (`submenu`), the volume knob (`knob`), the chaptered seek bar (`seek`), the
//! visualisation element (`spectrum`, `meter`), the now-playing and album art elements (`cover`,
//! `waveform`), the accent taken from the cover (`tokens`), and the clock that wakes the window
//! only while something moves (`anim`). `ui.rs` (the fork) calls into this; mdplay's own code is
//! left as it is.

use crate::data::{self, Item};
use crate::shim;
use crate::signal;
use crate::theme::{ACCENT, BAR, BG, LINE, MUTED, TEXT};
use mdshared_ui::anim::Animator;
use mdshared_ui::cover::{self, CoverColors};
use mdshared_ui::gfx::{Face, Painter, Rect, Rgb, mix};
use mdshared_ui::knob::{self, Knob};
use mdshared_ui::menu::Item as MItem;
use mdshared_ui::meter::{self, LevelMeter};
use mdshared_ui::seek::{self, Chapter, SeekBar};
use mdshared_ui::slider::{self, Slider};
use mdshared_ui::spectrum::{self, Bands, Spectrum};
use mdshared_ui::submenu::{Cascade, Node, Outcome};
use mdshared_ui::theme::Palette;
use mdshared_ui::tokens;
use mdshared_ui::waveform::{self, PeakBuilder, Peaks};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The menu bar's height, above mdplay's toolbar.
pub const MENUBAR_H: f32 = 26.0;
/// How often made-up audio arrives while a track plays (foobar2000's visualisation stream is
/// asked about this often by a real element).
const FEED: Duration = Duration::from_millis(33);
/// The waveform overview's samples a second.
const WAVE_RATE: u32 = 200;

/// What a menu bar item does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Pb(i32),
    Order(i32),
    EditLayout,
    SectionsList(bool),
    CoverAccent,
    Zones,
    /// View > Style: an index into `style::ALL`.
    Style(u8),
    Depth,
    Preferences,
    Exit,
    Nothing,
}

pub const TITLES: [&str; 6] = ["File", "Edit", "View", "Playback", "Library", "Help"];

pub struct Extras {
    pub anim: Animator,
    /// When the animator last asked to be woken (from the frame it drew).
    anim_wake: Option<Instant>,
    pub knob: Knob,
    pub seek: SeekBar,
    /// The item and length the seek bar was built for.
    seek_for: Option<(Item, u32)>,
    /// The pointer's x over the seek bar, for its tooltip.
    pub seek_hover: Option<f32>,
    spectrum: Spectrum,
    meters: [LevelMeter; 2],
    last_feed: Option<Instant>,
    wave: Option<(Item, Peaks)>,
    covers: HashMap<usize, (Vec<u8>, u32, u32, Option<CoverColors>)>,
    pub sections: crate::sections_list::SectionsList,
    pub sections_mode: bool,
    pub cover_accent: bool,
    pub zones: bool,
    /// The open menu of the menu bar: which title, and the cascade.
    pub bar: Option<(usize, Cascade<Cmd>)>,
    pub bar_hover: Option<usize>,
    /// Frames painted, and whether the window's frame timer is armed (shown in the menu bar).
    pub frames: u64,
    pub awake: bool,
    /// Whether the spectrum element was drawn in the last frame: only then does arriving audio
    /// wake the window (a hidden tab costs nothing).
    viz_shown: bool,
    /// The last frames' paint time in ms (a running average), shown in the menu bar.
    pub paint_ms: f64,
}

impl Extras {
    pub fn new(volume_db: f32) -> Extras {
        // For scripted shots: MDPLAY_MOCKUP_START=sections,accent,zones starts with those on.
        let start = std::env::var("MDPLAY_MOCKUP_START").unwrap_or_default();
        let on = |w: &str| start.split(',').any(|s| s.trim() == w);
        let bands = Bands::new(48, signal::SAMPLE_RATE, signal::FFT_SIZE).range(30.0, 16000.0);
        Extras {
            anim: Animator::new(),
            anim_wake: None,
            knob: Knob::new(Slider::new(0.0, 1.0, vol_to_t(volume_db)), vol_to_t(0.0)),
            seek: SeekBar::new(0.0),
            seek_for: None,
            seek_hover: None,
            spectrum: Spectrum::new(bands).floor(-66.0),
            meters: [
                LevelMeter::new().floor(-48.0),
                LevelMeter::new().floor(-48.0),
            ],
            last_feed: None,
            wave: None,
            covers: HashMap::new(),
            sections: crate::sections_list::SectionsList::new(),
            sections_mode: on("sections"),
            cover_accent: on("accent"),
            zones: on("zones"),
            bar: None,
            bar_hover: None,
            frames: 0,
            awake: false,
            viz_shown: false,
            paint_ms: 0.0,
        }
    }

    /// The palette the new pieces draw with: mdplay's, or with the playing cover's accent made
    /// legible on mdplay's page (`tokens::accented`) when that is turned on.
    pub fn palette(&mut self, base: &Palette) -> Palette {
        if !self.cover_accent {
            return *base;
        }
        match shim::now_playing().and_then(|(it, ..)| self.cover(it.album).3) {
            Some(c) => tokens::accented(base, c.accent),
            None => *base,
        }
    }

    fn cover(&mut self, album: usize) -> &(Vec<u8>, u32, u32, Option<CoverColors>) {
        self.covers.entry(album).or_insert_with(|| {
            let (px, w, h) = shim::cover_rgba(album).unwrap_or_default();
            let colors = cover::colors(&px, w, h);
            (px, w, h, colors)
        })
    }

    /// Keeps the knob on foobar2000's volume (changed by the wheel or elsewhere) unless it is held.
    pub fn sync_volume(&mut self, db: f32) {
        if !self.knob.dragging() {
            self.knob.slider_mut().set(vol_to_t(db));
        }
    }

    /// The volume the knob says, in foobar2000's dB.
    pub fn knob_db(&self) -> f32 {
        t_to_vol(self.knob.value())
    }

    /// Keeps the seek bar on the playing track: its length, its chapters (the long mix has them)
    /// and its position.
    pub fn sync_seek(&mut self, position: f64) {
        let now = shim::now_playing().map(|(it, _, len, _)| (it, len as u32));
        if now != self.seek_for {
            self.seek_for = now;
            self.seek = match now {
                Some((it, len)) => {
                    let bar = SeekBar::new(len as f64);
                    if data::track(it).secs > 3000 {
                        bar.chapters(
                            data::MIX_CHAPTERS
                                .iter()
                                .map(|(at, t)| Chapter {
                                    at: *at,
                                    title: t.to_string(),
                                })
                                .collect(),
                        )
                    } else {
                        bar
                    }
                }
                None => SeekBar::new(0.0),
            };
        }
        if !self.seek.slider().dragging() {
            self.seek.set_position(position);
        }
    }

    /// Made-up audio arrives: the spectrum and the meters take a reading while a track plays.
    /// Paused or stopped, nothing arrives and they fall back and come to rest.
    pub fn feed(&mut self, now: Instant) {
        let Some((it, pos, _, paused)) = shim::now_playing() else {
            return;
        };
        if !self.viz_shown || paused || self.last_feed.is_some_and(|t| now < t + FEED) {
            return;
        }
        self.last_feed = Some(now);
        let seed = (it.album * 31 + it.track) as u32;
        // The made-up bins sit about 18 dB under full scale, as a real track's FFT bins do, so
        // the bars have a shape against the floor; the peaks about 3 dB under.
        // Each bar is its band's loudest bin, and the high bands hold hundreds of bins, so a
        // further tilt above 150 Hz keeps the bars sloping down as music's do.
        let hz_per_bin = signal::SAMPLE_RATE / signal::FFT_SIZE as f32;
        let bins: Vec<f32> = signal::bins(pos, seed)
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let hz = i as f32 * hz_per_bin;
                b * 0.12 * (150.0 / hz.max(150.0)).powf(0.6)
            })
            .collect();
        self.spectrum.update(now, &bins);
        let (l, r) = signal::peaks(pos, seed);
        self.meters[0].update(now, l * 0.7);
        self.meters[1].update(now, r * 0.7);
    }

    /// When the window must paint again for something that moves, or None: then it sleeps.
    pub fn next_wake(&self, now: Instant) -> Option<Instant> {
        let playing = shim::now_playing().is_some_and(|(_, _, _, paused)| !paused);
        let mut wake: Vec<Instant> = Vec::new();
        if !self.viz_shown {
            // Nothing that shows audio is on screen: the seekbar's own 200 ms timer is enough.
        } else if playing {
            wake.push(self.last_feed.map_or(now, |t| t + FEED));
        } else {
            let step = Duration::from_millis(16);
            wake.extend(self.spectrum.next_wake(now, step));
            wake.extend(self.meters.iter().filter_map(|m| m.next_wake(now, step)));
        }
        wake.extend(self.anim_wake);
        wake.extend(self.sections.next_frame());
        wake.extend(self.bar.as_ref().and_then(|(_, c)| c.deadline()));
        wake.into_iter().min()
    }

    pub fn begin_frame(&mut self, now: Instant) {
        self.frames += 1;
        self.viz_shown = false;
        self.anim.begin_frame(now);
    }

    pub fn end_frame(&mut self) {
        self.anim_wake = self.anim.end_frame();
    }

    // ---- the toolbar and the seekbar row ----

    pub fn draw_knob(&self, p: &mut Painter, pal: &Palette, r: Rect, hot: bool) {
        let look = slider::Look {
            hot,
            pressed: self.knob.dragging(),
            ..Default::default()
        };
        knob::draw_knob(p, pal, r, &self.knob, look);
    }

    pub fn draw_seek(&mut self, p: &mut Painter, pal: &Palette, r: Rect, hot: bool, on: bool) {
        let look = slider::Look {
            hot: hot && on,
            pressed: self.seek.slider().dragging(),
            disabled: !on,
            ..Default::default()
        };
        // Not `draw_animated`: its thumb glides to each new position, and playback moves the
        // position every 200 ms, so the glide would never end and the window never sleep.
        seek::draw(p, pal, r, &self.seek, look, BAR);
    }

    /// The seek bar's tooltip (time and chapter under the pointer), drawn over everything.
    pub fn draw_seek_tip(&self, p: &mut Painter, pal: &Palette, r: Rect, w: f32, h: f32) {
        if let Some(x) = self.seek_hover
            && let Some(b) = seek::hover_tip(p, r, &self.seek, x, w, h)
        {
            b.draw(p, pal);
        }
    }

    // ---- the menu bar ----

    /// Where each title of the menu bar is.
    pub fn titles(p: Option<&mut Painter>, y: f32) -> Vec<Rect> {
        // Without a painter the widths are estimated; both are close enough for hits.
        let mut x = 6.0;
        let mut out = Vec::new();
        let mut p = p;
        for t in TITLES {
            let w = match p.as_deref_mut() {
                Some(p) => p.measure(Face::Ui, 12.5, t),
                None => t.len() as f32 * 7.0,
            } + 18.0;
            out.push(Rect::new(x, y, w, MENUBAR_H));
            x += w;
        }
        out
    }

    pub fn paint_menubar(&mut self, p: &mut Painter, w: f32, idle_note: bool) {
        // The ground is the toolbar's, filled by the caller (lit from above with depth).
        let bar = Rect::new(0.0, 0.0, w, MENUBAR_H);
        let open = self.bar.as_ref().map(|(i, _)| *i);
        for (i, r) in Self::titles(None, 0.0).iter().enumerate() {
            if open == Some(i) {
                p.fill(*r, mix(BAR, TEXT, 0.12));
            } else if self.bar_hover == Some(i) {
                p.fill(*r, mix(BAR, TEXT, 0.07));
            }
            p.text_center(Face::Ui, 12.5, *r, TITLES[i], TEXT);
        }
        if idle_note {
            let note = format!(
                "mockup  ·  {} frames  ·  paint {:.2} ms  ·  {}",
                self.frames,
                self.paint_ms,
                if self.awake {
                    "frame timer on"
                } else {
                    "frame timer off"
                }
            );
            p.text_right(Face::Ui, 11.0, w - 12.0, bar.cy(), &note, MUTED);
        }
    }

    /// The open menu of the menu bar, joined to its title: the title's shadow, the cascade, then
    /// the title drawn again as the top of the menu.
    pub fn draw_bar_menu(&mut self, p: &mut Painter, pal: &Palette, area: Rect) {
        let Some((i, c)) = &mut self.bar else {
            return;
        };
        let tab = Self::titles(None, 0.0)[*i];
        crate::style::join_under(p, pal, tab);
        c.draw_animated(p, pal, area, 1.0, &mut self.anim, "menubar");
        let menu = c.menu(0).map(|m| m.rect()).unwrap_or_default();
        if crate::style::join_over(p, pal, tab, menu) {
            p.text_center(Face::Ui, 12.5, tab, TITLES[*i], TEXT);
        }
    }

    /// Opens title `i`'s menu under it.
    pub fn open_bar(&mut self, i: usize, st: &BarState) {
        let Some(r) = Self::titles(None, 0.0).get(i).copied() else {
            return;
        };
        let nodes = menus(i, st);
        let look = crate::style::menu_look();
        self.bar = Some((i, Cascade::new(nodes, r).access_keys(false).with_look(look)));
    }

    /// The pointer over the menu bar's row while a menu is open moves to the title under it.
    pub fn bar_track(&mut self, x: f32, y: f32, st: &BarState) -> bool {
        if y >= MENUBAR_H || self.bar.is_none() {
            return false;
        }
        let hit = Self::titles(None, 0.0)
            .iter()
            .position(|r| r.contains(x, y));
        match (hit, self.bar.as_ref().map(|(i, _)| *i)) {
            (Some(h), Some(open)) if h != open => {
                self.open_bar(h, st);
                true
            }
            _ => false,
        }
    }

    pub fn bar_outcome(&mut self, o: Outcome<Cmd>) -> Option<Cmd> {
        match o {
            Outcome::Chosen(c) => {
                self.bar = None;
                Some(c)
            }
            Outcome::Close | Outcome::Outside => {
                self.bar = None;
                None
            }
            _ => None,
        }
    }

    // ---- the elements ----

    /// The `album-art` slot: the playing album's cover, letterboxed on the bar colour; the music
    /// note when nothing plays.
    pub fn paint_art(&mut self, p: &mut Painter, pal: &Palette, r: Rect) {
        p.fill(r, BAR);
        let side = (r.w.min(r.h) - 24.0).max(0.0);
        let at = Rect::new(r.cx() - side / 2.0, r.y + 12.0, side, side);
        match shim::now_playing() {
            Some((it, ..)) => {
                let (px, w, h, _) = self.cover(it.album);
                let pic = (px.as_slice(), *w, *h);
                cover::draw_cover(p, pal, Some(pic), at, 4.0);
                let al = data::album(it);
                let ty = at.bottom() + 20.0;
                if ty + 30.0 < r.bottom() {
                    let tw = r.w - 24.0;
                    p.text(Face::Semibold, 13.0, r.x + 12.0, ty, al.title, TEXT, tw);
                    p.text(Face::Ui, 12.0, r.x + 12.0, ty + 18.0, al.artist, MUTED, tw);
                }
            }
            None => cover::draw_cover(p, pal, None, at, 4.0),
        }
    }

    /// The `now-playing` slot: the cover's own colours behind the track's names, and the track's
    /// waveform with the playhead (and the chapter it is in, for the long mix).
    pub fn paint_now_playing(&mut self, p: &mut Painter, pal: &Palette, r: Rect) {
        let Some((it, pos, len, paused)) = shim::now_playing() else {
            p.fill(r, BAR);
            p.text_center(Face::Ui, 13.0, r, "Nothing is playing", MUTED);
            return;
        };
        let (px, w, h, colors) = self.cover(it.album).clone();
        let c = colors.unwrap_or(CoverColors {
            background: BAR,
            text: TEXT,
            accent: ACCENT,
        });
        p.fill(r, mix(BG, c.background, 0.32));
        let pad = 14.0;
        let side = (r.h - 2.0 * pad).clamp(0.0, 150.0);
        let art = Rect::new(r.x + pad, r.y + pad, side, side);
        cover::draw_cover(p, pal, Some((&px, w, h)), art, 4.0);
        let tx = art.right() + 16.0;
        let tw = (r.right() - tx - pad).max(0.0);
        let (al, tr) = (data::album(it), data::track(it));
        let text = mix(c.text, TEXT, 0.25);
        p.text(
            Face::Semibold,
            16.0,
            tx,
            r.y + pad + 9.0,
            tr.title,
            text,
            tw,
        );
        p.text(
            Face::Ui,
            13.0,
            tx,
            r.y + pad + 30.0,
            tr.artist.unwrap_or(al.artist),
            mix(text, c.background, 0.25),
            tw,
        );
        let line = format!("{}  ·  {}  ·  {}", al.title, al.year, al.genre);
        p.text(
            Face::Ui,
            12.0,
            tx,
            r.y + pad + 48.0,
            &line,
            mix(text, c.background, 0.4),
            tw,
        );
        if let Some(ch) = self.seek.chapter_at(pos)
            && let Some(chapter) = self.seek.chapter_list().get(ch)
        {
            let t = format!("Chapter {}: {}", ch + 1, chapter.title);
            p.text(
                Face::Ui,
                12.0,
                tx,
                r.y + pad + 66.0,
                &t,
                legible_on(c.accent, r),
                tw,
            );
        }
        // The waveform along the bottom, the played part in the cover's accent.
        let wave_top = r.y + pad + 80.0;
        let wave_h = (r.bottom() - pad - wave_top).min(56.0);
        let wave_r = Rect::new(tx, r.bottom() - pad - wave_h, tw, wave_h);
        if wave_h >= 18.0 && tw > 40.0 {
            let peaks = self.wave_for(it);
            let total = peaks.samples();
            let head = ((pos / len.max(1.0)) * total as f64) as u64;
            let wpal = tokens::accented(pal, c.accent);
            waveform::draw(p, &wpal, wave_r, peaks, 0..total, Some(head));
            if paused {
                p.text_right(
                    Face::Ui,
                    11.0,
                    wave_r.right(),
                    wave_r.y - 9.0,
                    "Paused",
                    MUTED,
                );
            }
        }
    }

    fn wave_for(&mut self, it: Item) -> &Peaks {
        if self.wave.as_ref().map(|(i, _)| *i) != Some(it) {
            let samples = signal::overview(
                data::track(it).secs,
                WAVE_RATE,
                (it.album * 31 + it.track) as u32,
            );
            let mut b = PeakBuilder::new(8);
            b.push(&samples);
            self.wave = Some((it, b.finish()));
        }
        &self.wave.as_ref().expect("set above").1
    }

    /// The `spectrum` slot: 48 bars on a log axis with held peaks, a stereo peak meter at the
    /// right, and the frequencies under the bars.
    pub fn paint_spectrum(&mut self, p: &mut Painter, pal: &Palette, r: Rect, now: Instant) {
        self.viz_shown = true;
        self.feed(now);
        p.fill(r, BG);
        let pad = 12.0;
        let meter_w = 22.0;
        let bars = Rect::new(
            r.x + pad,
            r.y + pad,
            (r.w - 3.0 * pad - meter_w).max(0.0),
            (r.h - 2.0 * pad - 16.0).max(0.0),
        );
        let look = spectrum::Look {
            zones: self.zones,
            ..Default::default()
        };
        spectrum::draw(p, pal, bars, &self.spectrum, now, look);
        let hair = p.px();
        p.fill(Rect::new(bars.x, bars.bottom(), bars.w, hair), LINE);
        for hz in [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0] {
            let x = self.spectrum.bands().x_of(hz, bars);
            let label = spectrum::frequency_label(hz);
            let lw = p.measure(Face::Ui, 10.5, &label);
            p.text(
                Face::Ui,
                10.5,
                x - lw / 2.0,
                bars.bottom() + 9.0,
                &label,
                MUTED,
                lw + 2.0,
            );
        }
        let m = Rect::new(bars.right() + pad, bars.y, meter_w, bars.h);
        meter::draw_stereo(p, pal, m, &self.meters[0], &self.meters[1], now, true);
        p.text_center(
            Face::Ui,
            10.5,
            Rect::new(m.x - 4.0, m.bottom() + 1.0, m.w + 8.0, 16.0),
            "L  R",
            MUTED,
        );
    }
}

/// The cover's accent, kept readable on the panel it is written on.
fn legible_on(c: Rgb, _r: Rect) -> Rgb {
    tokens::legible(c, BG, 3.0)
}

/// What the menus show as checked or enabled.
pub struct BarState {
    pub playing: bool,
    pub paused: bool,
    pub order: i32,
    pub orders: Vec<String>,
    pub editing: bool,
    pub sections: bool,
    pub cover_accent: bool,
    pub zones: bool,
    pub style: crate::style::Style,
    pub depth: bool,
}

fn it(cmd: Cmd, label: &str) -> MItem<Cmd> {
    MItem::new(cmd, label)
}

fn leaf(i: MItem<Cmd>) -> Node<Cmd> {
    Node::new(i)
}

/// The menus foobar2000's `mainmenu_commands` would give, in its own groups, as a tree.
fn menus(title: usize, st: &BarState) -> Vec<Node<Cmd>> {
    use crate::host::{PB_NEXT, PB_PAUSE, PB_PLAY, PB_PREV, PB_RANDOM, PB_STOP};
    let off = |label: &str| leaf(it(Cmd::Nothing, label).enabled(false));
    match title {
        0 => vec![
            off("Open..."),
            off("Add files..."),
            off("Add folder..."),
            off("Add location..."),
            leaf(
                it(Cmd::Nothing, "New playlist")
                    .hint("Ctrl+N")
                    .sep()
                    .enabled(false),
            ),
            off("Load playlist..."),
            off("Save playlist..."),
            leaf(it(Cmd::Preferences, "Preferences").hint("Ctrl+P").sep()),
            leaf(it(Cmd::Exit, "Exit").sep()),
        ],
        1 => vec![
            off("Undo"),
            off("Redo"),
            leaf(it(Cmd::Nothing, "Clear").sep().enabled(false)),
            off("Select all"),
            Node::submenu(
                it(Cmd::Nothing, "Sort").sep(),
                vec![
                    off("Sort by artist"),
                    off("Sort by album"),
                    off("Sort by track number"),
                    off("Randomize"),
                ],
            ),
            off("Remove duplicates"),
            off("Search"),
        ],
        2 => vec![
            leaf(it(Cmd::EditLayout, "Edit layout").checked(st.editing)),
            Node::submenu(
                it(Cmd::Nothing, "Playlist view").sep(),
                vec![
                    leaf(
                        it(Cmd::SectionsList(false), "mdplay's rows (built)").checked(!st.sections),
                    ),
                    leaf(
                        it(
                            Cmd::SectionsList(true),
                            "Sections, columns, sideways scroll (mockup)",
                        )
                        .checked(st.sections),
                    ),
                ],
            ),
            Node::submenu(
                it(Cmd::Nothing, "Visualisations"),
                vec![leaf(
                    it(Cmd::Zones, "Spectrum in meter zones").checked(st.zones),
                )],
            ),
            leaf(it(Cmd::CoverAccent, "Accent from album art").checked(st.cover_accent)),
            Node::submenu(
                it(Cmd::Nothing, "Style (mockup)").sep(),
                crate::style::ALL
                    .iter()
                    .enumerate()
                    .map(|(k, s)| leaf(it(Cmd::Style(k as u8), s.name()).checked(*s == st.style)))
                    .collect(),
            ),
            leaf(it(Cmd::Depth, "Depth (mockup)").checked(st.depth)),
            leaf(it(Cmd::Nothing, "Console").sep().enabled(false)),
        ],
        3 => {
            let orders = st
                .orders
                .iter()
                .enumerate()
                .map(|(i, n)| leaf(it(Cmd::Order(i as i32), n).checked(i as i32 == st.order)))
                .collect();
            vec![
                leaf(it(Cmd::Pb(PB_STOP), "Stop").enabled(st.playing)),
                leaf(
                    it(
                        Cmd::Pb(PB_PAUSE),
                        if st.paused { "Resume" } else { "Pause" },
                    )
                    .enabled(st.playing),
                ),
                leaf(it(Cmd::Pb(PB_PLAY), "Play")),
                leaf(it(Cmd::Pb(PB_PREV), "Previous")),
                leaf(it(Cmd::Pb(PB_NEXT), "Next")),
                leaf(it(Cmd::Pb(PB_RANDOM), "Random")),
                Node::submenu(it(Cmd::Nothing, "Order").sep(), orders),
                leaf(it(Cmd::Nothing, "Stop after current").sep().enabled(false)),
                off("Playback follows cursor"),
                off("Cursor follows playback"),
            ]
        }
        4 => vec![
            off("Album List"),
            off("Search"),
            leaf(it(Cmd::Nothing, "Configure").sep().enabled(false)),
        ],
        _ => vec![
            off("Contents"),
            off("Components"),
            leaf(
                it(Cmd::Nothing, "About mdplay (mockup)")
                    .sep()
                    .enabled(false),
            ),
        ],
    }
}

/// mdplay's volume curve (ui.rs): a square root, so the quiet end is not crammed.
pub fn vol_to_t(db: f32) -> f32 {
    1.0 - (-db.clamp(-100.0, 0.0) / 100.0).sqrt()
}

pub fn t_to_vol(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        -100.0
    } else {
        -100.0 * (1.0 - t) * (1.0 - t)
    }
}

/// The ground under an element, for callers that need it.
pub const GROUND: Rgb = BG;
