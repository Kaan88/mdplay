//! mdplay's colours and shapes at paint time (D-024). The constants are the dark scheme with its
//! own accent, the look mdplay was drawn in before the look became a setting; [`Skin`] is what
//! every paint reads, built from the saved look by [`crate::look`].

use mdshared_ui::appearance::Speed;
use mdshared_ui::gfx::{Rgb, mix, rgb};
use mdshared_ui::menu;
use mdshared_ui::theme::{DARK, LIGHT, Palette};

/// The toolkit's scale is process-wide. Borrow it only during painting and restore it
/// on exit, including if a draw unwinds. In tests the toolkit is still a release dependency,
/// so parallel painters must share its scale.
pub(crate) struct ShadowScale {
    previous: f32,
    #[cfg(test)]
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl ShadowScale {
    pub(crate) fn borrow() -> Self {
        #[cfg(test)]
        let lock = {
            static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
            LOCK.lock().unwrap_or_else(|e| e.into_inner())
        };
        Self {
            previous: mdshared_ui::gfx::shadow_scale(),
            #[cfg(test)]
            _lock: lock,
        }
    }

    pub(crate) fn set(&self, scale: f32) {
        mdshared_ui::gfx::set_shadow_scale(scale);
    }
}

impl Drop for ShadowScale {
    fn drop(&mut self) {
        self.set(self.previous);
    }
}

pub const BG: Rgb = rgb(0x141414);
pub const BAR: Rgb = rgb(0x1b1b1b);
pub const TEXT: Rgb = rgb(0xd8d8d8);
pub const MUTED: Rgb = rgb(0x8c8c8c);
pub const ACCENT: Rgb = rgb(0x4fa3a5);
pub const LINE: Rgb = rgb(0x2a2a2a);
pub const HOVER: Rgb = rgb(0x2a2a2a);
pub const PRESS: Rgb = rgb(0x363636);
/// The row of the item that is playing.
pub const PLAYING: Rgb = rgb(0x1d2b2c);

pub fn palette() -> Palette {
    Palette {
        dark: true,
        page: BG,
        title: BAR,
        bar: BAR,
        pane: BAR,
        text: TEXT,
        muted: MUTED,
        faint: rgb(0x666666),
        hover: HOVER,
        press: PRESS,
        on: rgb(0x23393a),
        line: LINE,
        accent: ACCENT,
        on_accent: rgb(0x08181a),
        field: rgb(0x101010),
        popup: rgb(0x202020),
        popup_line: rgb(0x3a3a3a),
        selection: ACCENT,
        ..DARK
    }
}

/// The light schemes' own accent: the dark one's teal, darkened to read on a light page.
pub const ACCENT_LIGHT: Rgb = rgb(0x2a7c7e);

/// A light scheme from its few own colours (the prototype's tokens, D-024); the rest as the
/// toolkit's light palette.
#[allow(clippy::too_many_arguments)]
const fn light_scheme(
    page: u32,
    bar: u32,
    text: u32,
    muted: u32,
    faint: u32,
    line: u32,
    hover: u32,
    press: u32,
    field: u32,
    popup: u32,
    popup_line: u32,
    on: u32,
) -> Palette {
    Palette {
        dark: false,
        page: rgb(page),
        title: rgb(bar),
        bar: rgb(bar),
        pane: rgb(bar),
        text: rgb(text),
        muted: rgb(muted),
        faint: rgb(faint),
        hover: rgb(hover),
        press: rgb(press),
        on: rgb(on),
        line: rgb(line),
        accent: ACCENT_LIGHT,
        on_accent: rgb(0xffffff),
        field: rgb(field),
        popup: rgb(popup),
        popup_line: rgb(popup_line),
        selection: ACCENT_LIGHT,
        ..LIGHT
    }
}

/// White pages, grey bars.
pub const LIGHT_PALETTE: Palette = light_scheme(
    0xffffff, 0xf3f3f3, 0x1b1b1b, 0x5f5f5f, 0xa0a0a0, 0xe3e3e3, 0xe7e7e7, 0xdddddd, 0xffffff,
    0xfbfbfb, 0xdedede, 0xd3e0e0,
);
/// Paper and sand.
pub const WARM_PALETTE: Palette = light_scheme(
    0xfbf8f3, 0xf1ebe2, 0x2a241f, 0x6f6459, 0xaca193, 0xe5ddd0, 0xe6dfd6, 0xdfd7cd, 0xfffdf9,
    0xfdfbf7, 0xe0d6c7, 0xd3dcd5,
);
/// Snow and slate.
pub const COOL_PALETTE: Palette = light_scheme(
    0xf9fbfd, 0xeef2f7, 0x17202b, 0x5a6573, 0x9aa5b2, 0xdce3eb, 0xe2e7ed, 0xd8dee5, 0xffffff,
    0xfbfcfe, 0xd8e0e9, 0xd1e2e6,
);

/// The playing row's tint for an accent on a page: the accent at 14% over the page. The dark
/// scheme with its own accent keeps its own [`PLAYING`].
pub fn playing_tint(page: Rgb, accent: Rgb) -> Rgb {
    if page == BG && accent == ACCENT {
        PLAYING
    } else {
        mix(page, accent, 0.14)
    }
}

/// How the playing row is marked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rows {
    /// A tint across the row's columns.
    Tint,
    /// The tint and an accent bar at the row's left end.
    Bar,
    /// The tint, and the playing and selected rows drawn as rounded boxes.
    Rounded,
}

/// The playlist's scrollbar at rest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scrollbars {
    /// A thin thumb that grows while it is dragged.
    Thin,
    /// The track and the wide thumb always.
    Full,
}

/// How far the backdrop reaches (L7, D-034): the prototype's `data-reach`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    /// The bars only.
    Bars,
    /// The bars and the album art pane (the owner's choice).
    Side,
    /// The whole window: the bars and the art pane as `Side`, and the other panes too, letting
    /// through less (`Skin::pane_frost`).
    Window,
}

/// Who draws the window's title bar (L6, D-033).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TitleBar {
    /// Windows' own caption, tinted to the toolbar through DWM (mdplay's first).
    Windows,
    /// mdplay's own row: the app's mark, the title and the caption buttons, with Windows' snap
    /// layouts on the maximize button (the owner's choice, D-024).
    Custom,
}

/// Where foobar2000's main menu bar is (L2, D-028).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuBar {
    /// Out of sight until Alt shows it on its own row (the owner's choice, D-024).
    Hidden,
    /// On its own row above the toolbar.
    Row,
    /// At the toolbar's start, a rule between it and the buttons.
    Toolbar,
}

/// An item the toolbar can hold (D-045). The six buttons keep their places in `Lay::buttons`
/// (Stop 0 to Random 5); the toolbar's list says where each goes and whether it is there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolItem {
    Stop,
    Play,
    Pause,
    Previous,
    Next,
    Random,
    Order,
    Volume,
}

impl ToolItem {
    pub const ALL: [ToolItem; 8] = [
        ToolItem::Stop,
        ToolItem::Play,
        ToolItem::Pause,
        ToolItem::Previous,
        ToolItem::Next,
        ToolItem::Random,
        ToolItem::Order,
        ToolItem::Volume,
    ];

    /// Its name in the look's text.
    pub fn name(self) -> &'static str {
        match self {
            ToolItem::Stop => "stop",
            ToolItem::Play => "play",
            ToolItem::Pause => "pause",
            ToolItem::Previous => "previous",
            ToolItem::Next => "next",
            ToolItem::Random => "random",
            ToolItem::Order => "order",
            ToolItem::Volume => "volume",
        }
    }

    /// Its place in `Lay::buttons`, for a button.
    pub fn button(self) -> Option<usize> {
        (self as usize <= ToolItem::Random as usize).then_some(self as usize)
    }

    /// What its menu calls it; Play is Play/Pause beside no Pause.
    pub fn label(self, toggle: bool) -> &'static str {
        match self {
            ToolItem::Stop => "Stop",
            ToolItem::Play if toggle => "Play/Pause",
            ToolItem::Play => "Play",
            ToolItem::Pause => "Pause",
            ToolItem::Previous => "Previous",
            ToolItem::Next => "Next",
            ToolItem::Random => "Random",
            ToolItem::Order => "Playback order",
            ToolItem::Volume => "Volume",
        }
    }
}

/// The toolbar's items in order, each at most once (D-045). A fixed array, so `Tools` stays `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ToolList {
    items: [ToolItem; 8],
    len: u8,
}

impl ToolList {
    /// mdplay's toolbar: every item, in `ToolItem::ALL`'s order.
    pub const DEFAULT: ToolList = ToolList {
        items: ToolItem::ALL,
        len: 8,
    };

    /// The items given, in order, a repeated one kept at its first place.
    pub fn new(items: impl IntoIterator<Item = ToolItem>) -> ToolList {
        let mut out = ToolList {
            items: ToolItem::ALL,
            len: 0,
        };
        for t in items {
            if !out.contains(t) && (out.len as usize) < out.items.len() {
                out.items[out.len as usize] = t;
                out.len += 1;
            }
        }
        out
    }

    pub fn as_slice(&self) -> &[ToolItem] {
        &self.items[..self.len as usize]
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn contains(&self, t: ToolItem) -> bool {
        self.as_slice().contains(&t)
    }

    pub fn position(&self, t: ToolItem) -> Option<usize> {
        self.as_slice().iter().position(|a| *a == t)
    }

    /// The list as units: each item with the `hidden` items right after it (Pause after Play
    /// beside one Play/Pause), which go wherever it goes. A hidden item first is a unit alone.
    fn units(&self, hidden: Option<ToolItem>) -> Vec<Vec<ToolItem>> {
        let mut out: Vec<Vec<ToolItem>> = Vec::new();
        for &a in self.as_slice() {
            match out.last_mut() {
                Some(u) if Some(a) == hidden => u.push(a),
                _ => out.push(vec![a]),
            }
        }
        out
    }

    /// The unit `t` heads, if it heads one.
    fn unit_of(units: &[Vec<ToolItem>], t: ToolItem) -> Option<usize> {
        units.iter().position(|u| u.first() == Some(&t))
    }

    /// `t` and the hidden items it carries taken out (a hidden item alone, just itself).
    pub fn remove(&mut self, t: ToolItem, hidden: Option<ToolItem>) {
        let mut u = self.units(hidden);
        match Self::unit_of(&u, t) {
            Some(k) => {
                u.remove(k);
                *self = ToolList::new(u.into_iter().flatten());
            }
            None => *self = ToolList::new(self.as_slice().iter().copied().filter(|a| *a != t)),
        }
    }

    /// `new` in the place of `old` and the hidden items it carries; nothing when `old` heads no
    /// unit or `new` is already held.
    pub fn replace(&mut self, old: ToolItem, new: ToolItem, hidden: Option<ToolItem>) {
        if self.contains(new) {
            return;
        }
        let mut u = self.units(hidden);
        if let Some(k) = Self::unit_of(&u, old) {
            u[k] = vec![new];
            *self = ToolList::new(u.into_iter().flatten());
        }
    }

    /// `new` after `at` and the hidden items it carries, or at the end when `at` is none or heads
    /// no unit; nothing when held already.
    pub fn insert_after(&mut self, at: Option<ToolItem>, new: ToolItem, hidden: Option<ToolItem>) {
        if self.contains(new) {
            return;
        }
        let mut u = self.units(hidden);
        let k = at
            .and_then(|a| Self::unit_of(&u, a))
            .map_or(u.len(), |k| k + 1);
        u.insert(k, vec![new]);
        *self = ToolList::new(u.into_iter().flatten());
    }

    /// The list without `hidden` (Pause beside one Play/Pause, which has no place on the toolbar
    /// but stays in the list, after Play, for when Play and Pause are apart again).
    pub fn visible(&self, hidden: Option<ToolItem>) -> ToolList {
        ToolList::new(
            self.as_slice()
                .iter()
                .copied()
                .filter(|a| Some(*a) != hidden),
        )
    }

    /// `t`, with the hidden items it carries, one place left (`by` -1) or right (1) among what
    /// shows: it changes places with its visible neighbour and the hidden items that one carries.
    /// Nothing at an end, or when `t` is hidden.
    pub fn shift(&mut self, t: ToolItem, by: isize, hidden: Option<ToolItem>) {
        let mut u = self.units(hidden);
        // Only a hidden item first heads a unit that does not show, and it stays first.
        let shown: Vec<usize> = (0..u.len())
            .filter(|&k| u[k].first().is_some_and(|a| Some(*a) != hidden))
            .collect();
        let Some(i) = shown.iter().position(|&k| u[k].first() == Some(&t)) else {
            return;
        };
        let Some(&j) = i.checked_add_signed(by).and_then(|j| shown.get(j)) else {
            return;
        };
        u.swap(shown[i], j);
        *self = ToolList::new(u.into_iter().flatten());
    }
}

/// The transport's Play and Pause (L3, D-029).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transport {
    /// Play and Pause, two buttons (mdplay's first toolbar).
    Separate,
    /// One button that plays or pauses, showing what a press does (the owner's choice, D-024).
    Toggle,
}

/// Where the seek bar is (L3, D-029).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SeekBar {
    /// On its own row under the toolbar.
    Row,
    /// In the toolbar, between the transport and the order field.
    Toolbar,
    /// On its own row, after a strip with the playing track's cover, title and artist.
    NowPlaying,
}

/// How a menu hanging from its control comes in (L4, the prototype's "Menus enter").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entrance {
    /// From its top edge down, as if unfolding from the control (the owner's choice).
    Unfold,
    /// Faded in, 6 px down into place.
    Drop,
}

/// How the bars stand off the panes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    /// Flat tones only, a hairline between bar and pane.
    Tones,
    /// The tones and one smooth shadow each bar casts onto the panes beside it.
    TonesShadows,
    /// Each pane a card on the bars' tone: rounded, a hairline border and a small shadow, 6 px
    /// apart and from the window's sides and foot (L5, the prototype's `data-depth="cards"`).
    Cards,
}

/// The room between two panes, and around them, with Cards; the other depths' dividers are
/// `layout::SPLIT_W`, a hairline.
pub const CARD_GAP: f32 = 6.0;

impl Depth {
    /// The width of a divider between two panes at this depth.
    pub fn split_gap(self) -> f32 {
        match self {
            Depth::Cards => CARD_GAP,
            Depth::Tones | Depth::TonesShadows => crate::layout::SPLIT_W,
        }
    }
}

/// Everything a paint reads about the look: the palette (scheme and accent applied) and the
/// shapes. Copied into each paint, so a look changed mid-frame cannot tear one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Skin {
    pub pal: Palette,
    /// The playing row's fill: the scheme's own with its own accent, else derived from the accent.
    pub playing: Rgb,
    /// Corners of buttons, fields and hover fills, in logical px.
    pub radius: f32,
    /// Shadow strength: 1.0 is the menu's own shadow, 0 none.
    pub shadow: f32,
    pub rows: Rows,
    pub scroll: Scrollbars,
    pub depth: Depth,
    /// Whether a menu opened from a control is joined to it.
    pub joined: bool,
    /// Every menu's corners, shadow and rows.
    pub menu: menu::Look,
    /// The group covers as the look draws them: corners of `radius` (at most 6) and a soft
    /// shadow below at `shadow`. Off in the classic skin, whose covers are square and flat.
    pub soft_covers: bool,
    /// The palette menus are drawn with: the page's, with the scheme's menu highlight as its
    /// `hover` (the prototype's `--mhover` over the popup). The page's own in the classic skin.
    pub menu_pal: Palette,
    /// The order field's outline, and its bottom edge (a shade towards the text on a light
    /// page, the prototype's `--fieldline`). The classic skin's are `pal.line`.
    pub field_line: Rgb,
    pub field_foot: Rgb,
    /// The order field's fill (D-045).
    pub field_fill: Rgb,
    /// The toolbar's items, in order (D-045).
    pub toolbar: ToolList,
    /// Rows as the prototype draws them: the selection at 30%, the focus frame at 55% and only
    /// on rows that are not selected, the playing row's title semibold and its number in the
    /// accent, numbers and durations muted, no playing triangle; and the order field's outline
    /// unchanged while its menu is open. Off in the classic skin.
    pub prototype: bool,
    /// Where the main menu bar is.
    pub menubar: MenuBar,
    /// One Play/Pause or two buttons.
    pub transport: Transport,
    /// Where the seek bar is.
    pub seek: SeekBar,
    /// How fast things move (L4): Off, or the Fluent timings scaled.
    pub motion: Speed,
    /// How a menu hanging from its control comes in.
    pub entrance: Entrance,
    /// How long the pointer rests on a row before its submenu opens, in milliseconds.
    pub submenu_delay_ms: u32,
    /// Who draws the title bar (L6).
    pub titlebar: TitleBar,
    /// A caption button's hover fill: the prototype's `--caphover` over the bars.
    pub cap_hover: Rgb,
    /// What shows behind the bars (L7).
    pub backdrop: mdshared_app::backdrop::Backdrop,
    /// How far it reaches.
    pub reach: Reach,
    /// With the whole window: how much of the bars' backdrop the panes let through, in percent.
    pub pane_frost: u8,
    /// With the whole window: how much the playlist's pane lets through, in percent.
    pub playlist_frost: u8,
}

impl Skin {
    /// The look before D-024: dark, teal, 6 px corners, flat, menus apart.
    pub fn classic() -> Skin {
        Skin {
            pal: palette(),
            playing: PLAYING,
            radius: 6.0,
            shadow: 1.0,
            rows: Rows::Tint,
            scroll: Scrollbars::Thin,
            depth: Depth::Tones,
            joined: false,
            menu: menu::Look::ROUNDED,
            soft_covers: false,
            menu_pal: palette(),
            field_line: palette().line,
            field_foot: palette().line,
            field_fill: palette().field,
            toolbar: ToolList::DEFAULT,
            prototype: false,
            menubar: MenuBar::Hidden,
            transport: Transport::Separate,
            seek: SeekBar::Row,
            motion: Speed::Off,
            entrance: Entrance::Drop,
            submenu_delay_ms: 400,
            titlebar: TitleBar::Windows,
            cap_hover: mix(palette().bar, [255, 255, 255], 0.08),
            backdrop: mdshared_app::backdrop::Backdrop::Off,
            reach: Reach::Side,
            pane_frost: crate::look::DEFAULT_PANE_FROST,
            playlist_frost: crate::look::DEFAULT_PANE_FROST,
        }
    }
}
