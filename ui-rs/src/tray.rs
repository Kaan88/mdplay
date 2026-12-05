//! The notification area icon (D-110 to D-113): when it shows, what minimize and close do, what a
//! click and the icon's menu do, and what its tooltip says. Pure: `win.rs` puts the icon up
//! through the toolkit's `tray` and does what these answer.
//!
//! The choices are Default UI's (Preferences > Display > Default User Interface: "Window minimize
//! and close", "System tray icon"), which keeps them to itself; the SDK has no way to read them,
//! so mdplay keeps its own in the look (D-110).

use crate::host::PlayState;
use mdshared_ui::menu::Item;

/// What the window's minimize and close buttons do: Default UI's three choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WindowClose {
    /// Minimize minimizes, close exits foobar2000.
    #[default]
    Exits,
    /// Minimize hides the window to the notification area; close exits.
    MinimizeHides,
    /// Close hides the window to the notification area; minimize minimizes.
    CloseHides,
}

impl WindowClose {
    pub const ALL: [WindowClose; 3] = [
        WindowClose::Exits,
        WindowClose::MinimizeHides,
        WindowClose::CloseHides,
    ];
    pub const LABELS: [&'static str; 3] = ["Close exits", "Minimize hides", "Close hides"];

    pub fn name(self) -> &'static str {
        match self {
            WindowClose::Exits => "exits",
            WindowClose::MinimizeHides => "minimize-hides",
            WindowClose::CloseHides => "close-hides",
        }
    }

    pub fn parse(s: &str) -> Option<WindowClose> {
        WindowClose::ALL.into_iter().find(|c| c.name() == s)
    }

    pub fn index(self) -> usize {
        WindowClose::ALL
            .iter()
            .position(|c| *c == self)
            .unwrap_or(0)
    }

    /// Whether the minimize button hides the window to the notification area.
    pub fn minimize_hides(self) -> bool {
        self == WindowClose::MinimizeHides
    }

    /// Whether the close button hides the window instead of exiting foobar2000.
    pub fn close_hides(self) -> bool {
        self == WindowClose::CloseHides
    }
}

/// When the icon is in the notification area: Default UI's two choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TrayShow {
    /// Only while the window is hidden to it.
    #[default]
    WhenHidden,
    /// All the time.
    Always,
}

impl TrayShow {
    pub const ALL: [TrayShow; 2] = [TrayShow::WhenHidden, TrayShow::Always];
    pub const LABELS: [&'static str; 2] = ["While hidden", "Always"];

    pub fn name(self) -> &'static str {
        match self {
            TrayShow::WhenHidden => "hidden",
            TrayShow::Always => "always",
        }
    }

    pub fn parse(s: &str) -> Option<TrayShow> {
        TrayShow::ALL.into_iter().find(|t| t.name() == s)
    }

    pub fn index(self) -> usize {
        TrayShow::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// Whether the icon should be up: always, or while the window is hidden to it. A window hidden
/// with no icon could not be brought back.
pub fn icon_wanted(show: TrayShow, hidden: bool) -> bool {
    show == TrayShow::Always || hidden
}

/// The toolkit's reported icon state, or the state of mdplay's pending creation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconStatus {
    Missing,
    Making,
    Shown,
    Lost,
}

impl IconStatus {
    pub fn reported(shown: Option<bool>, making: bool) -> Self {
        match shown {
            Some(true) => Self::Shown,
            Some(false) => Self::Lost,
            None if making => Self::Making,
            None => Self::Missing,
        }
    }

    /// An existing tray handles Explorer's broadcast itself. A pending attempt may have
    /// missed it, so give that attempt one immediate retry if it fails.
    pub fn on_restart(self) -> RestartAction {
        match self {
            Self::Missing => RestartAction::RetryNow,
            Self::Making => RestartAction::RetryOnFailure,
            Self::Shown | Self::Lost => RestartAction::Toolkit,
        }
    }
}

/// How mdplay responds to `TaskbarCreated` for the current icon status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartAction {
    RetryNow,
    RetryOnFailure,
    Toolkit,
}

/// What the window does about the icon now, from what the look wants and how the icon stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconStep {
    /// Nothing to do (or an icon is being made and its answer is awaited).
    Nothing,
    /// Make the icon (off the main thread: the shell can hang).
    Make,
    /// Take the icon away.
    Drop,
    /// The toolkit reported that Explorer could not put the icon back.
    DropLost,
    /// The icon is up and wanted: give it a changed tooltip or menu.
    Give,
    /// The window is hidden with no icon and none can be made now: show the window again, so it
    /// is never left where nothing can bring it back.
    Restore,
}

/// Decide what to do after reading the tray's status, including on a toolkit wake.
pub fn icon_step(show: TrayShow, hidden: bool, status: IconStatus, may_try: bool) -> IconStep {
    match (icon_wanted(show, hidden), status) {
        (_, IconStatus::Lost) => IconStep::DropLost,
        (true, IconStatus::Shown) => IconStep::Give,
        (false, IconStatus::Shown) => IconStep::Drop,
        (true, IconStatus::Missing) if may_try => IconStep::Make,
        (true, IconStatus::Missing) if hidden => IconStep::Restore,
        _ => IconStep::Nothing,
    }
}

/// How long a refused icon is not asked for again, unless Explorer starts (`TaskbarCreated`).
pub const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// Whether the shell may be asked for the icon at `now`, after a refusal at `refused`.
pub fn may_try(refused: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    refused.is_none_or(|t| now.saturating_duration_since(t) >= RETRY_AFTER)
}

/// How the window hides to the icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidePlan {
    /// The icon is up: hide.
    Hide,
    /// Make the icon (or let the one being made finish), wait for it a moment, then plan again.
    MakeAndWait,
    /// No icon and none may be asked for now: minimize instead (D-110).
    Minimize,
}

/// [`HidePlan`] for the icon `up`, one `making`, and whether the shell `may_try`.
pub fn hide_plan(up: bool, making: bool, may_try: bool) -> HidePlan {
    if up {
        HidePlan::Hide
    } else if making || may_try {
        HidePlan::MakeAndWait
    } else {
        HidePlan::Minimize
    }
}

/// Whether a window minimized some other way than its button (Win+M, Win+Down, a taskbar
/// click) hides to the icon: when minimize hides, and the icon is up or can be asked for now.
/// Never while an icon is still being made (it was waited for already) nor after a refusal, so
/// the minimize that stands in for hiding is not hidden again.
pub fn minimized_hides(close: WindowClose, plan: HidePlan, making: bool) -> bool {
    close.minimize_hides()
        && match plan {
            HidePlan::Hide => true,
            HidePlan::MakeAndWait => !making,
            HidePlan::Minimize => false,
        }
}

/// What the window's close (`WM_CLOSE`) does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseRoute {
    /// Hide the window to the icon.
    Hide,
    /// Exit foobar2000.
    Exit,
}

pub fn close_route(close: WindowClose) -> CloseRoute {
    if close.close_hides() {
        CloseRoute::Hide
    } else {
        CloseRoute::Exit
    }
}

/// What foobar2000's `activate` (the program started again, a shortcut) does to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivateStep {
    /// Hidden to the icon: shown again from there.
    FromIcon,
    /// Off screen in a test: nothing.
    Nothing,
    /// Minimized: restored and brought forward.
    Restore,
    /// Hidden some other way: shown and brought forward.
    Show,
    /// In sight: brought forward.
    Front,
}

pub fn activate_step(
    hidden_to_icon: bool,
    offscreen: bool,
    iconic: bool,
    visible: bool,
) -> ActivateStep {
    if hidden_to_icon {
        ActivateStep::FromIcon
    } else if offscreen {
        ActivateStep::Nothing
    } else if iconic {
        ActivateStep::Restore
    } else if !visible {
        ActivateStep::Show
    } else {
        ActivateStep::Front
    }
}

/// A double click on the icon comes as two clicks: the second, within the system's double click
/// time of the one acted on, is the same click and does nothing (it would hide the window the
/// first had just shown).
#[derive(Clone, Copy, Debug, Default)]
pub struct ClickGate {
    last: Option<std::time::Instant>,
}

impl ClickGate {
    /// Whether a click at `now` acts, `within` being the double click time.
    pub fn pass(&mut self, now: std::time::Instant, within: std::time::Duration) -> bool {
        if self
            .last
            .is_some_and(|t| now.saturating_duration_since(t) < within)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

/// What the person asked of the icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    /// Show the window again (from hidden or minimized) and bring it forward.
    Restore,
    /// Hide the window to the notification area.
    Hide,
    /// One of foobar2000's playback commands (`host::PB_*`).
    Playback(i32),
    /// Exit foobar2000.
    Exit,
}

/// A click on the icon: a window in sight hides, any other (hidden or minimized) comes back.
pub fn click(shown: bool) -> TrayAction {
    if shown {
        TrayAction::Hide
    } else {
        TrayAction::Restore
    }
}

/// Play or pause, as the one button does: pause while playing, play otherwise.
fn play_or_pause(play: PlayState) -> i32 {
    if play.playing && !play.paused {
        crate::host::PB_PAUSE
    } else {
        crate::host::PB_PLAY
    }
}

/// A middle click on the icon: play or pause.
pub fn middle_click(play: PlayState) -> TrayAction {
    TrayAction::Playback(play_or_pause(play))
}

pub const MENU_PLAY_PAUSE: u32 = 1;
pub const MENU_STOP: u32 = 2;
pub const MENU_PREV: u32 = 3;
pub const MENU_NEXT: u32 = 4;
pub const MENU_SHOW: u32 = 5;
pub const MENU_EXIT: u32 = 6;

/// The icon's menu (the system's own, D-112): foobar2000's playback commands, then the window's
/// Restore or Hide, then Exit. Play and Pause are one item, named for what it does now.
pub fn menu(play: PlayState, shown: bool) -> Vec<Item<u32>> {
    let pausing = play.playing && !play.paused;
    vec![
        Item::new(MENU_PLAY_PAUSE, if pausing { "&Pause" } else { "&Play" }),
        Item::new(MENU_STOP, "&Stop").enabled(play.playing),
        Item::new(MENU_PREV, "P&revious"),
        Item::new(MENU_NEXT, "&Next"),
        Item::new(MENU_SHOW, if shown { "&Hide" } else { "&Restore" }).sep(),
        Item::new(MENU_EXIT, "E&xit").sep(),
    ]
}

/// What a chosen item of [`menu`] does, read with the state at the time it is chosen.
pub fn chosen(id: u32, play: PlayState, shown: bool) -> Option<TrayAction> {
    use crate::host::{PB_NEXT, PB_PREV, PB_STOP};
    Some(match id {
        MENU_PLAY_PAUSE => TrayAction::Playback(play_or_pause(play)),
        MENU_STOP => TrayAction::Playback(PB_STOP),
        MENU_PREV => TrayAction::Playback(PB_PREV),
        MENU_NEXT => TrayAction::Playback(PB_NEXT),
        MENU_SHOW => click(shown),
        MENU_EXIT => TrayAction::Exit,
        _ => return None,
    })
}

/// The icon's tooltip: its own script's text while a track plays, else the window's title (and
/// that while nothing plays, "mdplay"). An empty script is the window title's.
pub fn tooltip(own: Option<String>, title: &str) -> String {
    match own {
        Some(t) if !t.trim().is_empty() => t,
        _ => title.to_string(),
    }
}

/// mdplay's own icon, for a foobar2000 that gives none: a disc of the theme's accent, its edge
/// smoothed, on nothing.
pub fn fallback_icon(size: u32) -> Option<mdshared_text::image::Image> {
    let size = size.clamp(1, 256);
    let [r, g, b] = crate::theme::ACCENT;
    let c = size as f32 / 2.0;
    let radius = c - 0.5;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let cover = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[r, g, b, (cover * 255.0).round() as u8]);
        }
    }
    mdshared_text::image::Image::new(size, size, rgba)
}

#[cfg(test)]
mod tests;
