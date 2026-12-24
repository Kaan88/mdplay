//! The look as saved (D-024): the toolkit's `Appearance` (scheme, accent, corners, shadows, menu
//! rows, joined menus, motion, submenu delay) and mdplay's own choices (playlist rows, scrollbars,
//! depth), as one text in foobar2000's configuration, and the Look dialog that changes it.
//!
//! Pure apart from [`Look::load`]: the text is parsed with no path that can panic, and anything
//! it does not know is kept and written back, so a newer mdplay's choices survive an older one.

use crate::host;
use crate::theme::{
    self, Depth, Entrance, MenuBar, Reach, Rows, Scrollbars, SeekBar, Skin, TitleBar, Transport,
};
use crate::tray::{TrayShow, WindowClose};
use mdshared_app::backdrop::Backdrop;
use mdshared_ui::appearance::{self, AccentFrom, Appearance, Scheme, Speed};
use mdshared_ui::gfx::{Rgb, mix};
use mdshared_ui::settings::{Form, Row, RowControls, Style, Value};
use mdshared_ui::textfield::EditLabels;
use mdshared_ui::theme::Palette;

/// A portable look file may contain up to 16 KiB.
pub const MAX_TEXT: usize = 16 * 1024;
/// Stored settings also keep the preset reference, which can include a long Windows path.
pub const MAX_STORED_TEXT: usize = 64 * 1024;
pub(crate) mod presets;
const NAME: &str = "mdplay-look";
const VERSION: u32 = 1;
pub const DEFAULT_STATUS_SCRIPT: &str =
    "%codec% | %bitrate% kbps | %samplerate% Hz | %channels% | %playback_time%[ / %length%]";
pub const STATUS_TRACK: u8 = 1;
pub const STATUS_SUMMARY: u8 = 2;
pub const STATUS_MARKS: u8 = 4;
const STATUS_ALL: u8 = STATUS_TRACK | STATUS_SUMMARY | STATUS_MARKS;
const STATUS_SCRIPT_MAX: usize = 512;
const EXTRA_BYTES: usize = 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct StatusLook {
    shown: u8,
    script: String,
}

impl Default for StatusLook {
    fn default() -> Self {
        Self {
            shown: STATUS_ALL,
            script: DEFAULT_STATUS_SCRIPT.into(),
        }
    }
}

impl StatusLook {
    pub fn script(&self) -> &str {
        &self.script
    }

    pub fn shows(&self, segment: u8) -> bool {
        self.shown & segment != 0
    }

    fn show(&mut self, segment: u8, on: bool) {
        if on {
            self.shown |= segment;
        } else {
            self.shown &= !segment;
        }
    }

    fn set_script(&mut self, value: &str) {
        // '%' becomes "%25": up to three bytes per input byte. Reserve at most 1536
        // escaped bytes for this single-line script and budget extra keys after escaping too.
        let value = cut(
            value.split(['\r', '\n']).next().unwrap_or_default().trim(),
            STATUS_SCRIPT_MAX,
        );
        self.script = if value.is_empty() || value.contains('\0') {
            DEFAULT_STATUS_SCRIPT.into()
        } else {
            value.into()
        };
    }
}
/// The window's own choices (D-110, D-113): what minimize and close do, when the notification area
/// icon shows, and the scripts of the title and the icon's tooltip. Kept in the look because the
/// Look dialog edits them. A preset changes only the behaviour keys its file names.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WindowLook {
    pub close: WindowClose,
    pub tray: TrayShow,
    /// The window title's script while a track plays; empty: mdplay's own
    /// (`[%artist% - ]%title% [mdplay]`).
    title: String,
    /// The icon's tooltip's script while a track plays; empty: the window title.
    tray_tip: String,
}

impl WindowLook {
    pub fn title_script(&self) -> &str {
        &self.title
    }

    pub fn tray_script(&self) -> &str {
        &self.tray_tip
    }

    fn set_title(&mut self, value: &str) {
        self.title = script_line(value);
    }

    fn set_tray(&mut self, value: &str) {
        self.tray_tip = script_line(value);
    }
}

/// A one-line script as the Window section keeps it: its first line, trimmed, cut to
/// [`STATUS_SCRIPT_MAX`] bytes; empty (the default) for a text with a NUL.
fn script_line(value: &str) -> String {
    let value = cut(
        value.split(['\r', '\n']).next().unwrap_or_default().trim(),
        STATUS_SCRIPT_MAX,
    );
    if value.contains('\0') {
        String::new()
    } else {
        value.into()
    }
}

/// What the empty Window title format stands for (`ui::TITLE_SCRIPT` and its suffix).
const TITLE_PLACEHOLDER: &str = "[%artist% - ]%title% [mdplay]";
/// The room a menu separator takes: the prototype's 1 px line with 5 px either side.
pub const MENU_SEPARATOR: f32 = 11.0;
/// The size of a menu label: the prototype's 13 px, as the rows and the order field have it.
pub const MENU_TEXT: f32 = 13.0;
/// How much of the classic backdrop the Look dialog keeps: a light dim, so the window it
/// changes stays in view behind it.
pub const DIALOG_BACKDROP: f32 = 0.35;

/// The menus' palette: the page's, with the prototype's menu highlight (`--mhover`, a veil of
/// the scheme's ink over the popup) as its hover.
pub fn menu_palette(scheme: Scheme, pal: &Palette) -> Palette {
    let (ink, alpha): (Rgb, f32) = match scheme {
        Scheme::Dark => ([255, 255, 255], 0.10),
        Scheme::Light => ([0, 0, 0], 0.065),
        Scheme::Warm => ([60, 40, 20], 0.08),
        Scheme::Cool => ([20, 40, 70], 0.075),
    };
    Palette {
        hover: mix(pal.popup, ink, alpha),
        ..*pal
    }
}

/// A caption button's hover fill in `scheme` over the bars' tone: the prototype's `--caphover`.
pub fn cap_hover(scheme: Scheme, bar: Rgb) -> Rgb {
    let (ink, alpha): (Rgb, f32) = match scheme {
        Scheme::Dark => ([255, 255, 255], 0.08),
        Scheme::Light => ([0, 0, 0], 0.06),
        Scheme::Warm => ([60, 40, 20], 0.07),
        Scheme::Cool => ([20, 40, 70], 0.07),
    };
    mix(bar, ink, alpha)
}

/// The toolbar's items as the look's text writes them: their names, or `none`.
fn toolbar_text(list: &theme::ToolList) -> String {
    if list.is_empty() {
        return "none".into();
    }
    let names: Vec<&str> = list.as_slice().iter().map(|t| t.name()).collect();
    names.join(" ")
}

/// The toolbar's items from the look's text: names it does not know are passed over, `none` is
/// an empty toolbar, and a value naming nothing it knows keeps the default.
fn parse_toolbar(value: &str) -> theme::ToolList {
    if value.trim() == "none" {
        return theme::ToolList::new([]);
    }
    let items: Vec<theme::ToolItem> = value
        .split_whitespace()
        .filter_map(|n| theme::ToolItem::ALL.iter().copied().find(|t| t.name() == n))
        .collect();
    if items.is_empty() {
        theme::ToolList::DEFAULT
    } else {
        theme::ToolList::new(items)
    }
}

/// The order field's fill: halfway from the bar it stands on to the page (D-045), so it sits in
/// every theme and look file and frosts with the bars; a look file's `colour.field` is used as set.
pub fn field_fill(p: &Palette) -> Rgb {
    mix(p.bar, p.page, 0.5)
}

/// The order field's outline: the bar a sixth of the way to the text (D-045).
pub fn field_line(p: &Palette) -> Rgb {
    mix(p.bar, p.text, 0.16)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub base: Appearance,
    pub rows: Rows,
    pub scroll: Scrollbars,
    pub depth: Depth,
    /// Where the main menu bar is (L2).
    pub menubar: MenuBar,
    /// One Play/Pause or two buttons, and where the seek bar is (L3).
    pub transport: Transport,
    pub seek: SeekBar,
    /// How a menu hanging from its control comes in (L4); the speed and the submenu delay are
    /// the shared appearance's.
    pub entrance: Entrance,
    /// Who draws the title bar (L6).
    pub titlebar: TitleBar,
    /// What shows behind the bars, and how far (L7).
    pub backdrop: Backdrop,
    pub reach: Reach,
    /// With the whole window frosted: how much of the bars' backdrop the panes let through (%).
    pub pane_frost: u8,
    /// With the whole window frosted: how much the playlist's pane lets through (%), apart from
    /// the other panes; 0 is the page colour, solid.
    pub playlist_frost: u8,
    /// The toolbar's items, in order (D-045).
    pub toolbar: theme::ToolList,
    /// The playlist's cover column's square, logical px; 0 hides it (D-076).
    pub art_column: u16,
    /// Which track the Album art pane shows (D-076).
    pub art_follows: ArtFollows,
    /// Which of the track's pictures the Album art pane shows (D-120): the front unless chosen
    /// from its menu or cycled to by a click or the wheel. A track without that kind shows its
    /// front cover; the choice stays.
    pub art_kind: host::ArtKind,
    pub status: StatusLook,
    /// Whether the surface around a hosted Default UI element matches the background it is
    /// offered through the SDK (D-210).
    pub hosted_panel_style: bool,
    pub lrclib: bool,
    pub listenbrainz: bool,
    pub listen_user: String,
    pub biography: bool,
    pub artwork: [bool; 3],
    pub show_lyrics: bool,
    /// What minimize and close do, the icon, the title's script (D-110, D-113).
    pub window: WindowLook,
    /// The colour the Custom accent uses, kept while another accent is chosen.
    pub custom: Rgb,
    /// Colours a look file sets over the scheme's (`colour.page #202020`), in [`COLOURS`]'
    /// order, one at most for each; none from the Look dialog, which drops them all when the
    /// scheme changes (D-042).
    pub colours: Vec<(&'static str, Rgb)>,
    /// Keys this version does not know, written back as they came.
    /// The visualizer's settings (D-147), `vis-*` keys.
    pub vis: crate::spectrum::settings::VisSettings,
    pub(crate) preset: presets::Reference,
    extra: Vec<(String, String)>,
}

impl Default for Look {
    /// The owner's choice (D-024).
    fn default() -> Look {
        let mut base = Appearance::DEFAULT;
        base.scheme = Scheme::Dark;
        base.accent = AccentFrom::Cover;
        base.radius = 6.0;
        base.shadow = 0.6;
        base.menu_row = 26.0;
        base.joined = true;
        base.motion = Speed::Fluent;
        base.submenu_delay_ms = DEFAULT_SUBMENU_DELAY;
        Look {
            base,
            rows: Rows::Bar,
            scroll: Scrollbars::Thin,
            depth: Depth::TonesShadows,
            menubar: MenuBar::Hidden,
            transport: Transport::Toggle,
            seek: SeekBar::Row,
            entrance: Entrance::Unfold,
            titlebar: TitleBar::Custom,
            backdrop: Backdrop::Acrylic,
            reach: Reach::Side,
            pane_frost: DEFAULT_PANE_FROST,
            playlist_frost: DEFAULT_PANE_FROST,
            toolbar: theme::ToolList::DEFAULT,
            art_column: ART_COLUMN_DEFAULT,
            art_follows: ArtFollows::Playing,
            art_kind: host::ArtKind::Front,
            status: StatusLook::default(),
            hosted_panel_style: true,
            lrclib: false,
            listenbrainz: false,
            listen_user: String::new(),
            biography: false,
            artwork: [false; 3],
            show_lyrics: true,
            window: WindowLook::default(),
            custom: theme::ACCENT,
            colours: Vec::new(),
            vis: Default::default(),
            preset: presets::Reference::default(),
            extra: Vec::new(),
        }
    }
}

/// The palette mdplay draws a scheme in: its own dark, and the prototype's three light ones.
pub fn scheme_palette(s: Scheme) -> Palette {
    match s {
        Scheme::Dark => theme::palette(),
        Scheme::Light => theme::LIGHT_PALETTE,
        Scheme::Warm => theme::WARM_PALETTE,
        Scheme::Cool => theme::COOL_PALETTE,
    }
}

impl Look {
    /// The look foobar2000 has stored, or the default.
    pub fn load() -> Look {
        Look::parse(&host::look_get())
    }

    /// The look a text describes: the default for an empty, foreign or broken text, and for each
    /// key that is missing or whose value is out of reason.
    pub fn parse(text: &str) -> Look {
        let mut look = Self::default().read_text(&tidy(cut(text, MAX_STORED_TEXT)));
        look.upgrade_preset_signature();
        look
    }

    fn read_text(mut self, text: &str) -> Look {
        // Any version is read: the keys say what they are, and a later version's own are kept.
        if let Some((_version, pairs)) = appearance::parse(text, NAME) {
            // Others' keys are kept as far as 1 KiB after escaping.
            let mut kept = 0;
            for (k, v) in self.base.read_all(pairs) {
                if !self.read_own(&k, &v) {
                    let size = k.len() + mdshared_app::settings::escape(&v).len() + 2;
                    if kept + size <= EXTRA_BYTES {
                        kept += size;
                        self.extra.push((k, v));
                    }
                }
            }
        }
        self.base = self.base.sane();
        self
    }

    pub fn to_text(&self) -> String {
        self.write_text(false)
    }

    pub(crate) fn preset_text(&self) -> String {
        self.write_text(true)
    }

    fn write_text(&self, file: bool) -> String {
        let mut pairs = self.look_pairs(Some(file));
        if !file {
            self.preset.write(&mut pairs);
        }
        pairs.extend(self.extra.iter().cloned());
        appearance::to_text(NAME, VERSION, &pairs)
    }

    fn look_pairs(&self, behaviour: Option<bool>) -> Vec<(String, String)> {
        let mut pairs = self.base.write();
        pairs.push(("rows".into(), rows_name(self.rows).into()));
        pairs.push(("scrollbars".into(), scroll_name(self.scroll).into()));
        pairs.push(("depth".into(), depth_name(self.depth).into()));
        pairs.push(("menubar".into(), menubar_name(self.menubar).into()));
        pairs.push(("transport".into(), transport_name(self.transport).into()));
        pairs.push(("seek".into(), seek_name(self.seek).into()));
        pairs.push(("entrance".into(), entrance_name(self.entrance).into()));
        pairs.push(("titlebar".into(), titlebar_name(self.titlebar).into()));
        pairs.push(("backdrop".into(), self.backdrop.key().into()));
        pairs.push(("reach".into(), reach_name(self.reach).into()));
        pairs.push(("pane-frost".into(), self.pane_frost.to_string()));
        pairs.push(("playlist-frost".into(), self.playlist_frost.to_string()));
        pairs.push(("toolbar".into(), toolbar_text(&self.toolbar)));
        pairs.push(("art-column".into(), art_column_text(self.art_column)));
        pairs.push(("art-pane".into(), self.art_follows.name().into()));
        // Written only when it is not the front, so a look saved before D-120 reads the same.
        if self.art_kind != host::ArtKind::Front {
            pairs.push(("art-kind".into(), self.art_kind.name().into()));
        }
        if self.status.shown != STATUS_ALL {
            pairs.push(("status-segments".into(), self.status.shown.to_string()));
        }
        if let Some(file) = behaviour {
            self.write_behaviour(&mut pairs, file);
        }
        pairs.push(("custom".into(), hex(self.custom)));
        for (name, c) in &self.colours {
            pairs.push((format!("{COLOUR_KEY}{name}"), hex(*c)));
        }
        self.vis.write(&mut pairs);
        pairs
    }

    fn write_behaviour(&self, pairs: &mut Vec<(String, String)>, file: bool) {
        if file || self.status.script != DEFAULT_STATUS_SCRIPT {
            pairs.push(("status-format".into(), self.status.script.clone()));
        }
        // A preset must never opt another profile in.
        if !file {
            if self.listenbrainz {
                pairs.push(("listenbrainz".into(), "on".into()));
            }
            if self.biography {
                pairs.push(("biography".into(), "on".into()));
            }
            if !self.listen_user.is_empty() {
                pairs.push(("listen-user".into(), self.listen_user.clone()));
            }
            for (key, on) in ART_KEYS.iter().zip(self.artwork) {
                if on {
                    pairs.push(((*key).into(), "on".into()))
                }
            }
            if !self.show_lyrics {
                pairs.push(("show-lyrics".into(), "off".into()))
            }
        }
        if !file && self.lrclib {
            pairs.push(("lrclib".into(), "on".into()));
        }
        // Keep the WIP's key so a saved opt-out still applies.
        if file || !self.hosted_panel_style {
            pairs.push((
                "hosted-controls".into(),
                if self.hosted_panel_style { "on" } else { "off" }.into(),
            ));
        }
        if file || self.window.close != WindowClose::default() {
            pairs.push(("window-close".into(), self.window.close.name().into()));
        }
        if file || self.window.tray != TrayShow::default() {
            pairs.push(("tray-icon".into(), self.window.tray.name().into()));
        }
        if file || !self.window.title.is_empty() {
            pairs.push(("title-format".into(), self.window.title.clone()));
        }
        if file || !self.window.tray_tip.is_empty() {
            pairs.push(("tray-format".into(), self.window.tray_tip.clone()));
        }
    }

    fn read_own(&mut self, key: &str, value: &str) -> bool {
        if self.preset.read(key, value) {
            return true;
        }
        let value = value.trim();
        match key {
            "rows" => match ROWS.iter().find(|r| rows_name(**r) == value) {
                Some(r) => self.rows = *r,
                None => return true,
            },
            "scrollbars" => match SCROLLS.iter().find(|r| scroll_name(**r) == value) {
                Some(r) => self.scroll = *r,
                None => return true,
            },
            "depth" => match DEPTHS.iter().find(|r| depth_name(**r) == value) {
                Some(r) => self.depth = *r,
                None => return true,
            },
            "menubar" => match MENUBARS.iter().find(|r| menubar_name(**r) == value) {
                Some(r) => self.menubar = *r,
                None => return true,
            },
            "transport" => match TRANSPORTS.iter().find(|t| transport_name(**t) == value) {
                Some(t) => self.transport = *t,
                None => return true,
            },
            "seek" => match SEEKS.iter().find(|s| seek_name(**s) == value) {
                Some(s) => self.seek = *s,
                None => return true,
            },
            "entrance" => match ENTRANCES.iter().find(|e| entrance_name(**e) == value) {
                Some(e) => self.entrance = *e,
                None => return true,
            },
            "titlebar" => match TITLEBARS.iter().find(|t| titlebar_name(**t) == value) {
                Some(t) => self.titlebar = *t,
                None => return true,
            },
            "backdrop" => match Backdrop::parse(value) {
                Some(b) => self.backdrop = b,
                None => return true,
            },
            "reach" => match REACHES.iter().find(|r| reach_name(**r) == value) {
                Some(r) => self.reach = *r,
                None => return true,
            },
            "pane-frost" => match value.parse::<u8>() {
                Ok(n) => self.pane_frost = n.min(100),
                Err(_) => return true,
            },
            "toolbar" => self.toolbar = parse_toolbar(value),
            "art-column" => match parse_art_column(value) {
                Some(n) => self.art_column = n,
                None => return true,
            },
            "art-pane" => match [ArtFollows::Playing, ArtFollows::Selection]
                .into_iter()
                .find(|f| f.name() == value)
            {
                Some(f) => self.art_follows = f,
                None => return true,
            },
            "art-kind" => match host::ArtKind::ALL.into_iter().find(|k| k.name() == value) {
                Some(k) => self.art_kind = k,
                None => return true,
            },
            "status-segments" => {
                if let Ok(shown @ 0..=STATUS_ALL) = value.parse() {
                    self.status.shown = shown;
                }
            }
            "status-format" => self.status.set_script(value),
            "show-lyrics" => self.show_lyrics = value != "off",
            k if ART_KEYS.contains(&k) => {
                if let Some(i) = ART_KEYS.iter().position(|&v| v == k) {
                    self.artwork[i] = value == "on"
                }
            }
            "listenbrainz" => self.listenbrainz = value == "on",
            "biography" => self.biography = value == "on",
            "listen-user" => {
                self.listen_user = value
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(128)
                    .collect()
            }
            "lrclib" => self.lrclib = value == "on",
            "hosted-controls" => match value {
                "on" => self.hosted_panel_style = true,
                "off" => self.hosted_panel_style = false,
                _ => return true,
            },
            "window-close" => {
                if let Some(c) = WindowClose::parse(value) {
                    self.window.close = c;
                }
            }
            "tray-icon" => {
                if let Some(t) = TrayShow::parse(value) {
                    self.window.tray = t;
                }
            }
            "title-format" => self.window.set_title(value),
            "tray-format" => self.window.set_tray(value),
            "playlist-frost" => match value.parse::<u8>() {
                Ok(n) => self.playlist_frost = n.min(100),
                Err(_) => return true,
            },
            "custom" => {
                if let Some(c) = parse_hex(value) {
                    self.custom = c;
                }
            }
            _ => {
                if let Some(k) = key.strip_prefix("vis-") {
                    return self.vis.read(k, value);
                }
                let Some(name) = key.strip_prefix(COLOUR_KEY) else {
                    return false;
                };
                // A name this version does not know is kept as it came, for a later one.
                let Some(name) = COLOURS.iter().find(|n| **n == name) else {
                    return false;
                };
                if let Some(c) = parse_hex(value) {
                    self.colours.retain(|(n, _)| n != name);
                    self.colours.push((name, c));
                    self.colours
                        .sort_by_key(|(n, _)| COLOURS.iter().position(|m| m == n));
                }
            }
        }
        true
    }

    /// The look a look file holds (D-042): None when the text is not one (no `mdplay-look`
    /// header, or longer than [`MAX_TEXT`]), so a wrong file changes nothing.
    #[cfg(test)]
    pub fn from_file(text: &str) -> Option<Look> {
        Self::preset_from_text(text, &Self::default())
    }

    /// Applies the named keys over default appearance and the current behaviour settings.
    pub(crate) fn preset_from_text(text: &str, current: &Self) -> Option<Self> {
        if text.len() > MAX_TEXT || text.contains('\0') {
            return None;
        }
        let tidy = tidy(text);
        appearance::parse(&tidy, NAME)?;
        let mut look = Self::reset_for(current).read_text(&tidy);
        look.listenbrainz = current.listenbrainz;
        look.biography = current.biography;
        look.listen_user.clone_from(&current.listen_user);
        look.lrclib = current.lrclib;
        look.artwork = current.artwork;
        look.show_lyrics = current.show_lyrics;
        look.preset = presets::Reference::default();
        Some(look)
    }

    pub(crate) fn reset_for(current: &Self) -> Self {
        let mut look = Self {
            window: current.window.clone(),
            hosted_panel_style: current.hosted_panel_style,
            lrclib: current.lrclib,
            listenbrainz: current.listenbrainz,
            listen_user: current.listen_user.clone(),
            biography: current.biography,
            artwork: current.artwork,
            show_lyrics: current.show_lyrics,
            ..Self::default()
        };
        look.status.script.clone_from(&current.status.script);
        look
    }

    /// The text of a look file read from disk (D-042): None when it cannot be read or is longer
    /// than a look ([`MAX_TEXT`]), so a large file is not read whole. A byte-order mark is
    /// dropped; bytes that are not UTF-8 make no look.
    pub fn read_file(path: &std::path::Path) -> Option<String> {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(MAX_TEXT as u64 + 4)
            .read_to_end(&mut bytes)
            .ok()?;
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        if bytes.len() > MAX_TEXT {
            return None;
        }
        String::from_utf8(bytes.to_vec()).ok()
    }

    /// `base` with the look file's colours over it.
    fn coloured(&self, mut base: Palette) -> Palette {
        for (name, c) in &self.colours {
            if let Some(slot) = colour_slot(&mut base, name) {
                *slot = *c;
            }
        }
        base
    }

    /// Whether the accent follows the playing album's cover.
    pub fn uses_cover(&self) -> bool {
        self.base.accent == AccentFrom::Cover
    }

    /// The title bar's colours: dark or light, the bar and the text.
    pub fn caption(&self) -> (bool, Rgb, Rgb) {
        let p = self.coloured(scheme_palette(self.base.scheme));
        (p.dark, p.bar, p.text)
    }

    /// What a paint reads: the scheme's palette with the accent from its source (the desktop's or
    /// the cover's when there is one, else the scheme's own), and the shapes.
    pub fn skin(&self, system: Option<Rgb>, cover: Option<Rgb>) -> Skin {
        // The file's colours go under the accent, which reads the page, and over it again, as
        // the accent rewrites the selection and what is drawn on it.
        let base = self.coloured(scheme_palette(self.base.scheme));
        let pal = self.coloured(self.base.palette(&base, system, cover));
        Skin {
            pal,
            playing: theme::playing_tint(pal.page, pal.accent),
            radius: self.base.radius,
            shadow: self.base.shadow,
            rows: self.rows,
            scroll: self.scroll,
            depth: self.depth,
            joined: self.base.joined,
            menu: self.menu_look(),
            soft_covers: true,
            menu_pal: menu_palette(self.base.scheme, &pal),
            field_fill: if self.colours.iter().any(|(name, _)| *name == "field") {
                pal.field
            } else {
                field_fill(&pal)
            },
            toolbar: self.toolbar,
            field_line: field_line(&pal),
            field_foot: if pal.dark {
                field_line(&pal)
            } else {
                mix(field_line(&pal), pal.text, 0.3)
            },
            prototype: true,
            menubar: self.menubar,
            transport: self.transport,
            seek: self.seek,
            motion: self.base.motion,
            entrance: self.entrance,
            submenu_delay_ms: self.base.submenu_delay_ms,
            titlebar: self.titlebar,
            cap_hover: cap_hover(self.base.scheme, pal.bar),
            backdrop: self.backdrop,
            reach: self.reach,
            pane_frost: self.pane_frost,
            playlist_frost: self.playlist_frost,
        }
    }

    /// The menus' look: the shared appearance's, with the prototype's soft shadow (D-024) and
    /// its separators (a 1 px line with 5 px either side).
    fn menu_look(&self) -> mdshared_ui::menu::Look {
        let mut m = self.base.menu_look();
        m.soft_shadow = true;
        m.separator = MENU_SEPARATOR;
        m.text = MENU_TEXT;
        m.one_lead = true;
        m
    }

    /// How the Look dialog is drawn: the prototype's raised card (corners two px rounder than
    /// the look's, the popup's soft shadow at the look's strength), its neutral segmented
    /// choices and small-capital headings.
    pub fn form_style(&self) -> Style {
        let mut s = Style::CLASSIC;
        s.radius = self.base.radius + 2.0;
        s.soft_shadow = Some(self.base.shadow);
        s.neutral_segments = true;
        s.caps_headings = true;
        s.backdrop = DIALOG_BACKDROP;
        s
    }

    /// A change from the Look dialog; true when the look changed.
    pub fn set(&mut self, id: u32, value: &Value) -> bool {
        let old = self.clone();
        match (id, value) {
            (ID_SCHEME, Value::Choice(i)) => {
                if let Some(s) = Scheme::ALL.get(*i) {
                    // A look file's colours were made for its scheme, not for another.
                    if self.base.scheme != *s {
                        self.colours.clear();
                    }
                    self.base.scheme = *s;
                }
            }
            (ID_ACCENT, Value::Choice(i)) => {
                self.base.accent = match i {
                    0 => AccentFrom::Theme,
                    1 => AccentFrom::System,
                    2 => AccentFrom::Cover,
                    _ => AccentFrom::Custom(self.custom),
                }
            }
            (ID_CUSTOM, Value::Text(t)) => {
                if let Some(c) = parse_hex(t) {
                    self.custom = c;
                    if matches!(self.base.accent, AccentFrom::Custom(_)) {
                        self.base.accent = AccentFrom::Custom(c);
                    }
                }
            }
            (ID_RADIUS, Value::Number(n)) => self.base.radius = *n as f32,
            (ID_SHADOW, Value::Number(n)) => self.base.shadow = *n as f32 / 100.0,
            (ID_DEPTH, Value::Choice(i)) => {
                if let Some(d) = DEPTHS.get(*i) {
                    self.depth = *d;
                }
            }
            (ID_JOINED, Value::Bool(b)) => self.base.joined = *b,
            (ID_MENU_ROW, Value::Number(n)) => self.base.menu_row = *n as f32,
            (ID_ROWS, Value::Choice(i)) => {
                if let Some(r) = ROWS.get(*i) {
                    self.rows = *r;
                }
            }
            (ID_MENUBAR, Value::Choice(i)) => {
                if let Some(m) = MENUBARS.get(*i) {
                    self.menubar = *m;
                }
            }
            (ID_TRANSPORT, Value::Choice(i)) => {
                if let Some(t) = TRANSPORTS.get(*i) {
                    self.transport = *t;
                }
            }
            (ID_SEEK, Value::Choice(i)) => {
                if let Some(s) = SEEKS.get(*i) {
                    self.seek = *s;
                }
            }
            (ID_SCROLL, Value::Choice(i)) => {
                if let Some(r) = SCROLLS.get(*i) {
                    self.scroll = *r;
                }
            }
            (ID_MOTION, Value::Choice(i)) => {
                if let Some(s) = Speed::ALL.get(*i) {
                    self.base.motion = *s;
                }
            }
            (ID_ENTRANCE, Value::Choice(i)) => {
                if let Some(e) = ENTRANCES.get(*i) {
                    self.entrance = *e;
                }
            }
            (ID_TITLEBAR, Value::Choice(i)) => {
                if let Some(t) = TITLEBARS.get(*i) {
                    self.titlebar = *t;
                }
            }
            (ID_BACKDROP, Value::Choice(i)) => {
                if let Some(b) = Backdrop::ALL.get(*i) {
                    self.backdrop = *b;
                }
            }
            (ID_REACH, Value::Choice(i)) => {
                if let Some(r) = REACHES.get(*i) {
                    self.reach = *r;
                }
            }
            (ID_PANE_FROST, Value::Number(n)) => self.pane_frost = (*n).clamp(0, 100) as u8,
            (ID_PLAYLIST_FROST, Value::Number(n)) => {
                self.playlist_frost = (*n).clamp(0, 100) as u8;
            }
            (ID_SUBMENU_DELAY, Value::Number(n)) => {
                self.base.submenu_delay_ms = (*n).clamp(0, MAX_SUBMENU_DELAY as i32) as u32;
            }
            (ID_STATUS_TRACK, Value::Bool(b)) => self.status.show(STATUS_TRACK, *b),
            (ID_STATUS_SUMMARY, Value::Bool(b)) => self.status.show(STATUS_SUMMARY, *b),
            (ID_STATUS_MARKS, Value::Bool(b)) => self.status.show(STATUS_MARKS, *b),
            (ID_STATUS_FORMAT, Value::Text(t)) => self.status.set_script(t),
            (ID_DEEZER..=ID_AUDIO_DB, Value::Bool(b)) => {
                self.artwork[(id - ID_DEEZER) as usize] = *b
            }
            (ID_LISTEN, Value::Bool(b)) => self.listenbrainz = *b,
            (ID_BIO, Value::Bool(b)) => self.biography = *b,
            (ID_LISTEN_USER, Value::Text(s)) => {
                self.listen_user = s.chars().filter(|c| !c.is_control()).take(128).collect()
            }
            (ID_LRCLIB, Value::Bool(b)) => self.lrclib = *b,
            (ID_HOSTED_PANEL_STYLE, Value::Bool(b)) => self.hosted_panel_style = *b,
            (ID_WINDOW_CLOSE, Value::Choice(i)) => {
                if let Some(c) = WindowClose::ALL.get(*i) {
                    self.window.close = *c;
                }
            }
            (ID_TRAY_ICON, Value::Choice(i)) => {
                if let Some(t) = TrayShow::ALL.get(*i) {
                    self.window.tray = *t;
                }
            }
            (ID_TITLE_FORMAT, Value::Text(t)) => self.window.set_title(t),
            (ID_TRAY_FORMAT, Value::Text(t)) => self.window.set_tray(t),
            _ => return false,
        }
        self.base = self.base.sane();
        *self != old
    }
}

/// The text with each line's indent and Windows line end taken off, so a look edited by hand
/// reads as it was meant. The ends of values are left: each key trims its own, and a key this
/// version does not know is written back as it came.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let line = line.trim_start().trim_end_matches('\r');
        if let Some((key, script)) = ["status-format ", "title-format ", "tray-format "]
            .into_iter()
            .find_map(|k| line.strip_prefix(k).map(|s| (k, s)))
        {
            out.push_str(key);
            protect_status_percents(script, &mut out);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The shared parser decodes any %xx, including the first bytes of `%date%` and `%added%`.
/// Shield every percent except the three escapes its UTF-8 string writer actually emits.
fn protect_status_percents(mut script: &str, out: &mut String) {
    while let Some((plain, tail)) = script.split_once('%') {
        out.push_str(plain);
        if tail.starts_with("25") || tail.starts_with("0A") || tail.starts_with("0D") {
            out.push('%');
            out.push_str(&tail[..2]);
            script = &tail[2..];
        } else {
            out.push_str("%25");
            script = tail;
        }
    }
    out.push_str(script);
}

/// `text` cut to at most `max` bytes, at a character boundary.
fn cut(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

const ROWS: [Rows; 3] = [Rows::Tint, Rows::Bar, Rows::Rounded];
const SCROLLS: [Scrollbars; 2] = [Scrollbars::Thin, Scrollbars::Full];
const DEPTHS: [Depth; 3] = [Depth::Tones, Depth::TonesShadows, Depth::Cards];
const MENUBARS: [MenuBar; 3] = [MenuBar::Row, MenuBar::Toolbar, MenuBar::Hidden];

const TRANSPORTS: [Transport; 2] = [Transport::Separate, Transport::Toggle];
const SEEKS: [SeekBar; 3] = [SeekBar::Row, SeekBar::Toolbar, SeekBar::NowPlaying];
const ENTRANCES: [Entrance; 2] = [Entrance::Unfold, Entrance::Drop];
const TITLEBARS: [TitleBar; 2] = [TitleBar::Windows, TitleBar::Custom];
const REACHES: [Reach; 3] = [Reach::Bars, Reach::Side, Reach::Window];

fn reach_name(r: Reach) -> &'static str {
    match r {
        Reach::Bars => "chrome",
        Reach::Side => "side",
        Reach::Window => "window",
    }
}

/// How much of the bars' backdrop the panes let through with the whole window frosted.
pub const DEFAULT_PANE_FROST: u8 = 35;

/// The playlist's cover column's square, logical px (D-076): the default, and the smallest and
/// largest a look's text may set. 0 hides the column.
pub const ART_COLUMN_DEFAULT: u16 = 88;
pub const ART_COLUMN_MIN: u16 = 32;
pub const ART_COLUMN_MAX: u16 = 256;

/// Which track the Album art pane shows (D-076): the playing one, else the focused one while
/// stopped (Default UI's own default), or the focused one always.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ArtFollows {
    #[default]
    Playing,
    Selection,
}

impl ArtFollows {
    fn name(self) -> &'static str {
        match self {
            ArtFollows::Playing => "playing",
            ArtFollows::Selection => "selection",
        }
    }
}

/// The cover column as the look's text writes it: its square, or `off`.
fn art_column_text(side: u16) -> String {
    if side == 0 {
        "off".into()
    } else {
        side.to_string()
    }
}

/// The cover column from the look's text: `off`, or a square from [`ART_COLUMN_MIN`] to
/// [`ART_COLUMN_MAX`]; anything else is None, which keeps the default.
fn parse_art_column(value: &str) -> Option<u16> {
    if value == "off" {
        return Some(0);
    }
    value
        .parse::<u16>()
        .ok()
        .filter(|n| (ART_COLUMN_MIN..=ART_COLUMN_MAX).contains(n))
}

fn titlebar_name(t: TitleBar) -> &'static str {
    match t {
        TitleBar::Windows => "windows",
        TitleBar::Custom => "custom",
    }
}
/// The Look dialog's longest submenu delay, the prototype's (a saved one may be longer, up to the
/// shared appearance's own bound).
/// The prototype's submenu delay, the look's default.
pub const DEFAULT_SUBMENU_DELAY: u32 = 200;
const MAX_SUBMENU_DELAY: u32 = 600;

fn entrance_name(e: Entrance) -> &'static str {
    match e {
        Entrance::Unfold => "unfold",
        Entrance::Drop => "drop",
    }
}

fn transport_name(t: Transport) -> &'static str {
    match t {
        Transport::Separate => "separate",
        Transport::Toggle => "toggle",
    }
}

fn seek_name(s: SeekBar) -> &'static str {
    match s {
        SeekBar::Row => "row",
        SeekBar::Toolbar => "toolbar",
        SeekBar::NowPlaying => "np",
    }
}

fn menubar_name(m: MenuBar) -> &'static str {
    match m {
        MenuBar::Hidden => "hidden",
        MenuBar::Row => "row",
        MenuBar::Toolbar => "toolbar",
    }
}

fn rows_name(r: Rows) -> &'static str {
    match r {
        Rows::Tint => "tint",
        Rows::Bar => "bar",
        Rows::Rounded => "rounded",
    }
}

fn scroll_name(s: Scrollbars) -> &'static str {
    match s {
        Scrollbars::Thin => "thin",
        Scrollbars::Full => "full",
    }
}

fn depth_name(d: Depth) -> &'static str {
    match d {
        Depth::Tones => "tones",
        Depth::TonesShadows => "tones-shadows",
        Depth::Cards => "cards",
    }
}

/// `#rrggbb` (the `#` optional, either case); None for anything else.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let t = text.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if t.len() != 6 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(t, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// The keys of a look file's colours start with this; the rest is one of [`COLOURS`].
const COLOUR_KEY: &str = "colour.";

/// The palette's colours a look file may set, by the shared palette's names. The accent is not
/// one: it has its own key (`accent`, and `custom` for its colour).
pub const COLOURS: [&str; 23] = [
    "page",
    "title",
    "bar",
    "pane",
    "text",
    "muted",
    "faint",
    "hover",
    "press",
    "on",
    "line",
    "on_accent",
    "field",
    "popup",
    "popup_line",
    "folder",
    "thumb",
    "find_mark",
    "find_current",
    "selection",
    "danger",
    "warn",
    "warn_bg",
];

fn colour_slot<'a>(p: &'a mut Palette, name: &str) -> Option<&'a mut Rgb> {
    Some(match name {
        "page" => &mut p.page,
        "title" => &mut p.title,
        "bar" => &mut p.bar,
        "pane" => &mut p.pane,
        "text" => &mut p.text,
        "muted" => &mut p.muted,
        "faint" => &mut p.faint,
        "hover" => &mut p.hover,
        "press" => &mut p.press,
        "on" => &mut p.on,
        "line" => &mut p.line,
        "on_accent" => &mut p.on_accent,
        "field" => &mut p.field,
        "popup" => &mut p.popup,
        "popup_line" => &mut p.popup_line,
        "folder" => &mut p.folder,
        "thumb" => &mut p.thumb,
        "find_mark" => &mut p.find_mark,
        "find_current" => &mut p.find_current,
        "selection" => &mut p.selection,
        "danger" => &mut p.danger,
        "warn" => &mut p.warn,
        "warn_bg" => &mut p.warn_bg,
        _ => return None,
    })
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

// The Look dialog's rows. The numbers are the form's own; they are never saved.
pub(crate) const ID_SCHEME: u32 = 1;
pub(crate) const ID_ACCENT: u32 = 2;
pub(crate) const ID_CUSTOM: u32 = 3;
pub(crate) const ID_RADIUS: u32 = 4;
pub(crate) const ID_SHADOW: u32 = 5;
pub(crate) const ID_DEPTH: u32 = 6;
pub(crate) const ID_JOINED: u32 = 7;
pub(crate) const ID_MENU_ROW: u32 = 8;
pub(crate) const ID_ROWS: u32 = 9;
pub(crate) const ID_SCROLL: u32 = 10;
pub(crate) const ID_MENUBAR: u32 = 11;
pub(crate) const ID_TRANSPORT: u32 = 12;
pub(crate) const ID_SEEK: u32 = 13;
pub(crate) const ID_MOTION: u32 = 14;
pub(crate) const ID_ENTRANCE: u32 = 15;
pub(crate) const ID_SUBMENU_DELAY: u32 = 16;
pub(crate) const ID_TITLEBAR: u32 = 17;
pub(crate) const ID_BACKDROP: u32 = 18;
pub(crate) const ID_REACH: u32 = 19;
pub(crate) const ID_PRESET: u32 = 20;
pub(crate) const ID_LOOK_RESET: u32 = 21;
const ID_STATUS_HEADING: u32 = 34;
const ID_TOOLBAR_NOTE: u32 = 35;
const ID_PLAYLIST_NOTE: u32 = 36;
const ID_VIS_NOTE: u32 = 37;
pub(crate) const ID_PANE_FROST: u32 = 22;
pub(crate) const ID_PLAYLIST_FROST: u32 = 23;
pub(crate) const ID_STATUS_TRACK: u32 = 24;
pub(crate) const ID_STATUS_SUMMARY: u32 = 25;
pub(crate) const ID_STATUS_MARKS: u32 = 26;
pub(crate) const ID_STATUS_FORMAT: u32 = 27;
pub(crate) const ID_VIS_LOW: u32 = 28;
pub(crate) const ID_VIS_HIGH: u32 = 29;
pub(crate) const ID_VIS_FLOOR: u32 = 30;
pub(crate) const ID_VIS_CEILING: u32 = 31;
pub(crate) const ID_VIS_SPEC_FLOOR: u32 = 32;
pub(crate) const ID_VIS_SPEC_CEILING: u32 = 33;
const ART_KEYS: [&str; 3] = ["deezer", "musicbrainz", "theaudiodb"];
pub(crate) const ID_DEEZER: u32 = 162;
pub(crate) const ID_MUSICBRAINZ: u32 = 163;
pub(crate) const ID_LISTEN: u32 = 165;
pub(crate) const ID_LISTEN_USER: u32 = 166;
pub(crate) const ID_TOKEN: u32 = 168;
pub(crate) const ID_CLEAR_TOKEN: u32 = 169;
pub(crate) const ID_BIO: u32 = 167;
pub(crate) const ID_AUDIO_DB: u32 = 164;
pub(crate) const ID_LRCLIB: u32 = 161;
pub(crate) const ID_HOSTED_PANEL_STYLE: u32 = 160;
// The Window section's (D-110, D-113): numbered apart, so other rows added meanwhile keep theirs.
pub(crate) const ID_WINDOW_CLOSE: u32 = 110;
pub(crate) const ID_TRAY_ICON: u32 = 111;
pub(crate) const ID_TITLE_FORMAT: u32 = 112;
pub(crate) const ID_TRAY_FORMAT: u32 = 113;

/// The number rows whose value is dragged left and right (D-047): every `Row::number` the
/// dialog builds. The form opts each id in with `Form::make_draggable` after it is built.
pub(crate) const DRAGGABLE: [u32; 6] = [
    ID_RADIUS,
    ID_SHADOW,
    ID_MENU_ROW,
    ID_PANE_FROST,
    ID_PLAYLIST_FROST,
    ID_SUBMENU_DELAY,
];

/// The accent choice's index: Teal (the theme's own), System, Album art, Custom.
pub(crate) fn accent_index(a: AccentFrom) -> usize {
    match a {
        AccentFrom::Theme => 0,
        AccentFrom::System => 1,
        AccentFrom::Cover => 2,
        AccentFrom::Custom(_) => 3,
    }
}

/// The Look controls in page order. The accent colour row exists only for Custom.
pub(crate) fn form_rows(look: &Look) -> Vec<Row> {
    let b = &look.base;
    let scheme = Scheme::ALL.iter().position(|s| *s == b.scheme).unwrap_or(0);
    let mut rows = vec![
        Row::header("Theme"),
        Row::action(ID_PRESET, "Preset", ""),
        Row::choice(
            ID_SCHEME,
            "Colours",
            &["Dark", "Light", "Warm", "Cool"],
            scheme,
        ),
        Row::choice(
            ID_ACCENT,
            "Accent",
            &["Teal", "System", "Album art", "Custom"],
            accent_index(b.accent),
        )
        .help("Album art takes the playing album's colour."),
        Row::text(
            ID_CUSTOM,
            "Accent colour",
            hex(match b.accent {
                AccentFrom::Custom(colour) => colour,
                _ => look.custom,
            }),
        )
        .placeholder("#rrggbb"),
        Row::number(ID_RADIUS, "Corners", b.radius.round() as i32, 0, 10).unit("px"),
        Row::number(
            ID_SHADOW,
            "Shadows",
            (b.shadow * 100.0).round() as i32,
            0,
            100,
        )
        .step(5)
        .unit("%"),
        Row::choice(
            ID_DEPTH,
            "Panels",
            &["Flat", "Shadowed", "Cards"],
            DEPTHS.iter().position(|d| *d == look.depth).unwrap_or(0),
        ),
        Row::choice(
            ID_MOTION,
            "Animation",
            &["Off", "Snappy", "Fluent", "Soft"],
            Speed::ALL.iter().position(|s| *s == b.motion).unwrap_or(2),
        )
        .help("Fluent: 83 ms fades, 167 ms changes, 250 ms pages."),
        Row::header("Window"),
        Row::choice(
            ID_TITLEBAR,
            "Title bar",
            &["Windows", "Drawn by mdplay"],
            TITLEBARS
                .iter()
                .position(|t| *t == look.titlebar)
                .unwrap_or(1),
        ),
        Row::choice(
            ID_BACKDROP,
            "Glass",
            &Backdrop::LABELS,
            look.backdrop.index(),
        )
        .help("Windows 11 22H2 and later; elsewhere the bars stay solid."),
        Row::choice(
            ID_REACH,
            "Glass covers",
            &["Bars", "Bars and art pane", "Whole window"],
            REACHES.iter().position(|r| *r == look.reach).unwrap_or(1),
        ),
        Row::number(
            ID_PANE_FROST,
            "Panes see-through",
            i32::from(look.pane_frost.min(100)),
            0,
            100,
        )
        .step(5)
        .unit("%")
        .help("How much glass shows through the panes."),
        Row::number(
            ID_PLAYLIST_FROST,
            "Playlist see-through",
            i32::from(look.playlist_frost.min(100)),
            0,
            100,
        )
        .step(5)
        .unit("%")
        .help("At 0% the playlist is solid."),
        Row::choice(
            ID_WINDOW_CLOSE,
            "Minimize and close",
            &WindowClose::LABELS,
            look.window.close.index(),
        )
        .help("Hidden, mdplay waits in the notification area."),
        Row::choice(
            ID_TRAY_ICON,
            "Tray icon",
            &TrayShow::LABELS,
            look.window.tray.index(),
        ),
        Row::header("Bars"),
        Row::choice(
            ID_MENUBAR,
            "Menu bar",
            &["Own row", "In toolbar", "Hidden (Alt)"],
            MENUBARS
                .iter()
                .position(|m| *m == look.menubar)
                .unwrap_or(0),
        ),
        Row::choice(
            ID_SEEK,
            "Seek bar",
            &["Own row", "In toolbar", "Row + now playing"],
            SEEKS.iter().position(|s| *s == look.seek).unwrap_or(0),
        ),
        Row::choice(
            ID_TRANSPORT,
            "Play and pause",
            &["Play + Pause", "One Play/Pause"],
            TRANSPORTS
                .iter()
                .position(|t| *t == look.transport)
                .unwrap_or(0),
        ),
        Row::action(ID_STATUS_HEADING, "Status bar shows", ""),
        Row::toggle(
            ID_STATUS_TRACK,
            "Playing track",
            look.status.shows(STATUS_TRACK),
        ),
        Row::toggle(
            ID_STATUS_SUMMARY,
            "Playlist or selection",
            look.status.shows(STATUS_SUMMARY),
        ),
        Row::toggle(
            ID_STATUS_MARKS,
            "Indicators",
            look.status.shows(STATUS_MARKS),
        )
        .help("Playlist lock, Stop after current and playback order when off the toolbar."),
        Row::action(
            ID_TOOLBAR_NOTE,
            "Toolbar buttons: right-click the toolbar.",
            "",
        ),
        Row::header("Playlist"),
        Row::choice(
            ID_ROWS,
            "Playing row",
            &["Tint", "Tint and bar", "Rounded"],
            ROWS.iter().position(|r| *r == look.rows).unwrap_or(0),
        ),
        Row::choice(
            ID_SCROLL,
            "Scrollbars",
            &["Thin", "Full"],
            SCROLLS.iter().position(|s| *s == look.scroll).unwrap_or(0),
        ),
        Row::action(
            ID_PLAYLIST_NOTE,
            "Album art column and grouping: right-click the playlist.",
            "",
        ),
        Row::header("Visualizer"),
        Row::text(
            ID_VIS_LOW,
            "Lowest frequency (Hz)",
            look.vis.lo_hz.to_string(),
        ),
        Row::text(
            ID_VIS_HIGH,
            "Highest frequency (Hz)",
            look.vis.hi_hz.to_string(),
        ),
        Row::text(
            ID_VIS_FLOOR,
            "Bars quietest level (dBFS)",
            look.vis.floor_db.to_string(),
        ),
        Row::text(
            ID_VIS_CEILING,
            "Bars loudest level (dBFS)",
            look.vis.top_db.to_string(),
        ),
        Row::text(
            ID_VIS_SPEC_FLOOR,
            "Spectrogram quietest level (dBFS)",
            look.vis.spec_floor_db.to_string(),
        ),
        Row::text(
            ID_VIS_SPEC_CEILING,
            "Spectrogram loudest level (dBFS)",
            look.vis.spec_top_db.to_string(),
        ),
        Row::action(
            ID_VIS_NOTE,
            "Mode, source and colours: right-click the visualizer.",
            "",
        ),
        Row::header("Advanced"),
        Row::number(
            ID_MENU_ROW,
            "Menu row height",
            b.menu_row.round() as i32,
            24,
            34,
        )
        .unit("px"),
        Row::toggle(ID_JOINED, "Menus joined to their button", b.joined),
        Row::choice(
            ID_ENTRANCE,
            "Menus open with",
            &["Unfold", "Fade + drop"],
            ENTRANCES
                .iter()
                .position(|e| *e == look.entrance)
                .unwrap_or(0),
        ),
        Row::number(
            ID_SUBMENU_DELAY,
            "Submenu delay",
            b.submenu_delay_ms.min(MAX_SUBMENU_DELAY) as i32,
            0,
            MAX_SUBMENU_DELAY as i32,
        )
        .step(50)
        .unit("ms")
        .help("Windows uses 400 ms."),
        Row::text(
            ID_STATUS_FORMAT,
            "Status text format",
            look.status.script.clone(),
        )
        .help("foobar2000 title formatting. Clear to use the default."),
        Row::text(
            ID_TITLE_FORMAT,
            "Window title format",
            look.window.title.clone(),
        )
        .placeholder(TITLE_PLACEHOLDER)
        .help("foobar2000 title formatting. Empty: the default."),
        Row::text(
            ID_TRAY_FORMAT,
            "Tray tooltip format",
            look.window.tray_tip.clone(),
        )
        .placeholder("The window title")
        .help("Empty: the window title."),
        Row::toggle(ID_LISTEN, "ListenBrainz", look.listenbrainz)
            .help("Read public listens. Playing can use MusicBrainz for artist IDs."),
        Row::text(
            ID_LISTEN_USER,
            "ListenBrainz user name",
            look.listen_user.clone(),
        )
        .help("Profile only. No token needed."),
        Row::text(ID_TOKEN, "ListenBrainz token", "")
            .secret()
            .help("Optional for top tracks and albums in Playing. This session only."),
        Row::action(ID_CLEAR_TOKEN, "Forget token", "Clear"),
        Row::toggle(ID_BIO, "Wikipedia biographies", look.biography)
            .help("Use artist links from MusicBrainz and Wikidata in Playing."),
        Row::toggle(ID_LRCLIB, "Look up lyrics online (LRCLIB)", look.lrclib)
            .help("Send artist, title, album and duration when local lyrics are missing."),
        Row::toggle(ID_DEEZER, "Artwork from Deezer", look.artwork[0])
            .help("Send artist and album for covers and artist pictures."),
        Row::toggle(ID_MUSICBRAINZ, "Artwork from MusicBrainz", look.artwork[1])
            .help("Send artist and album for the Cover Art Archive."),
        Row::toggle(ID_AUDIO_DB, "Artwork from TheAudioDB", look.artwork[2])
            .help("Send artist and album for covers and artist pictures."),
        Row::toggle(
            ID_HOSTED_PANEL_STYLE,
            "Match hosted panels",
            look.hosted_panel_style,
        )
        .help("Use mdplay's page colour around hosted elements."),
    ];
    if !matches!(b.accent, AccentFrom::Custom(_)) {
        rows.retain(|r| r.id() != Some(ID_CUSTOM));
    }
    rows
}

pub fn form(look: &Look) -> Form {
    let mut f = Form::new("Look", form_rows(look))
        .category_pages()
        .style(look.form_style());
    f.set_edit_labels(EditLabels::ENGLISH);
    f.set_undo(true);
    for id in DRAGGABLE {
        f.make_draggable(id);
    }
    f.show_as_colour_with_confirmation(ID_CUSTOM);
    for id in [
        ID_STATUS_HEADING,
        ID_TOOLBAR_NOTE,
        ID_PLAYLIST_NOTE,
        ID_VIS_NOTE,
    ] {
        f.show_as_note(id);
    }
    update_glass_rows(&mut f, look);
    set_preset_label(&mut f, "Custom");
    f.set_footer_action(Some((ID_LOOK_RESET, "Reset to defaults".into())));
    f
}

pub(crate) fn set_preset_label(form: &mut Form, label: &str) {
    form.show_with_controls(
        ID_PRESET,
        RowControls::new()
            .dropdown_label(label)
            .more_reported()
            .button("Save as…"),
    );
}

pub(crate) fn update_glass_rows(form: &mut Form, look: &Look) {
    let off = look.backdrop == Backdrop::Off;
    form.set_disabled(ID_REACH, off.then(|| "Glass is off".to_owned()));
    for id in [ID_PANE_FROST, ID_PLAYLIST_FROST] {
        form.set_disabled(
            id,
            (off || look.reach != Reach::Window)
                .then(|| "Glass must cover the whole window.".to_owned()),
        );
    }
}

#[cfg(test)]
mod tests;
