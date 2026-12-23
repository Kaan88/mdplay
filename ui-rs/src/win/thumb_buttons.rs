//! Previous, Play or Pause, and Next under the taskbar's preview of the window (D-264):
//! [`crate::thumbbar`] given the notification area menu's own commands and mdplay's transport
//! glyphs.
//!
//! Nothing happens before Explorer says it made the window's button (`TaskbarButtonCreated`), and
//! after that only when the play state or the pictures' ink or size change. The shell's calls let
//! messages sent to this thread in while they wait, so they are made from a posted message
//! ([`WM_THUMBS`]) with nothing borrowed, one at a time.

use super::{sync_window, wide, with_app};
use crate::host::{self, PlayState};
use crate::thumbbar::{Button, ThumbBar};
use crate::tray::{self, TrayAction};
use mdshared_text::image::Image;
use mdshared_ui::gfx::{Gfx, Painter, Rgb};
use std::cell::{Cell, RefCell};
use std::io;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOWTEXT, GetSysColor};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    PostMessageW, RegisterWindowMessageW, SM_CXSMICON, WM_APP,
};

#[cfg(not(test))]
use crate::thumbbar::TaskbarList as Shell;
#[cfg(test)]
use fake::Shell;

/// Posted to the window when the buttons are to be added or changed.
pub(super) const WM_THUMBS: u32 = WM_APP + 0x41;

/// The buttons, left to right, by the ids the notification area icon's menu has.
const IDS: [u32; 3] = [tray::MENU_PREV, tray::MENU_PLAY_PAUSE, tray::MENU_NEXT];

/// The pictures, by their numbers in `transport_icon`.
const GLYPHS: [usize; 4] = [3, 1, 2, 4];
const PREV: usize = 0;
const PLAY: usize = 1;
const PAUSE: usize = 2;
const NEXT: usize = 3;

const ON_DARK: Rgb = [255, 255, 255];
const ON_LIGHT: Rgb = [26, 26, 26];

/// How the pictures are drawn: their side in pixels and their colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Style {
    px: u32,
    ink: Rgb,
}

/// What the buttons show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Want {
    pausing: bool,
    style: Style,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// No taskbar button, or a shell that takes no buttons: nothing until Explorer makes one.
    Off,
    /// A taskbar button was made and has no buttons yet.
    Add,
    /// It has them.
    Shown,
}

thread_local! {
    static CREATED: Cell<u32> = const { Cell::new(0) };
    static PHASE: Cell<Phase> = const { Cell::new(Phase::Off) };
    static STYLE: Cell<Option<Style>> = const { Cell::new(None) };
    /// What the shell was last asked to show.
    static ASKED: Cell<Option<Want>> = const { Cell::new(None) };
    static POSTED: Cell<bool> = const { Cell::new(false) };
    /// A call to the shell is on the stack, which has the bar.
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    static BAR: RefCell<Option<ThumbBar<Shell>>> = const { RefCell::new(None) };
}

/// Registers Explorer's message, before the window that hears it is made.
pub(super) fn register() {
    CREATED.set(unsafe { RegisterWindowMessageW(wide("TaskbarButtonCreated").as_ptr()) });
}

/// Whether `msg` says Explorer made the window's taskbar button.
pub(super) fn is_created(msg: u32) -> bool {
    msg != 0 && msg == CREATED.get()
}

/// Explorer made the window's button: at the first show, when a hidden window is shown again, or
/// after it restarted.
pub(super) fn created(hwnd: HWND) {
    PHASE.set(Phase::Add);
    STYLE.set(Some(read_style(hwnd)));
    post(hwnd);
}

/// The desktop's settings or the window's DPI changed; `sync_window`, which follows, sees it.
pub(super) fn restyle(hwnd: HWND) {
    if PHASE.get() != Phase::Off {
        STYLE.set(Some(read_style(hwnd)));
    }
}

/// Asks for the buttons to be added or changed when they are not as the player is. Called from
/// every `sync_window`: a comparison when nothing changed.
pub(super) fn sync(hwnd: HWND) {
    if RUNNING.get() {
        return;
    }
    if match PHASE.get() {
        Phase::Off => false,
        Phase::Add => true,
        Phase::Shown => want().is_some_and(|w| ASKED.get() != Some(w)),
    } {
        post(hwnd);
    }
}

fn post(hwnd: HWND) {
    // The tests have no window to post to and run the message themselves.
    if !POSTED.get() {
        POSTED.set(cfg!(test) || unsafe { PostMessageW(hwnd, WM_THUMBS, 0, 0) } != 0);
    }
}

/// None while the app is borrowed or not made yet; a later `sync_window` asks again.
fn want() -> Option<Want> {
    let play = with_app(|a| a.play_state())?;
    Some(Want {
        pausing: pausing(play),
        style: STYLE.get()?,
    })
}

/// Whether the middle button pauses, as the notification area icon's menu decides it.
fn pausing(play: PlayState) -> bool {
    tray::chosen(tray::MENU_PLAY_PAUSE, play, true) == Some(TrayAction::Playback(host::PB_PAUSE))
}

fn buttons(pausing: bool) -> Vec<Button> {
    let middle = if pausing {
        (PAUSE, "Pause")
    } else {
        (PLAY, "Play")
    };
    IDS.into_iter()
        .zip([(PREV, "Previous"), middle, (NEXT, "Next")])
        .map(|(id, (icon, tip))| Button {
            id: id as u16,
            icon,
            tip: tip.into(),
        })
        .collect()
}

/// `WM_THUMBS`: the shell is given the buttons as they should be now.
pub(super) fn run(hwnd: HWND) {
    POSTED.set(false);
    // The call on the stack looks again when it ends.
    if RUNNING.get() {
        return;
    }
    let phase = PHASE.get();
    let Some(want) = want() else { return };
    if phase == Phase::Off || (phase == Phase::Shown && ASKED.get() == Some(want)) {
        return;
    }
    // Set before the call: a message taken inside it may end the bar or ask for a new one.
    PHASE.set(Phase::Shown);
    let was = ASKED.replace(Some(want));
    let old = BAR.with(|b| b.borrow_mut().take());
    let bar = {
        let _running = Running::start();
        match (phase, old) {
            (Phase::Shown, Some(mut bar)) => {
                // Refused changes are not repeated: the next change asks again.
                _ = change(&mut bar, hwnd, was, want);
                Some(bar)
            }
            // After Explorer restarted the old bar speaks to a taskbar that is gone.
            (_, old) => {
                drop(old);
                add(hwnd, want).ok()
            }
        }
    };
    match (PHASE.get(), bar) {
        // The window went during the call: the bar goes here.
        (Phase::Off, _) => {}
        (Phase::Shown, None) => PHASE.set(Phase::Off),
        (_, bar) => BAR.with(|b| *b.borrow_mut() = bar),
    }
    sync(hwnd);
}

fn add(hwnd: HWND, want: Want) -> io::Result<ThumbBar<Shell>> {
    let mut bar = ThumbBar::new(Shell::new()?);
    bar.set_icons(&pictures(want.style)?)?;
    bar.add(hwnd, &buttons(want.pausing))?;
    Ok(bar)
}

fn change(
    bar: &mut ThumbBar<Shell>,
    hwnd: HWND,
    was: Option<Want>,
    want: Want,
) -> io::Result<bool> {
    if was.map(|w| w.style) != Some(want.style) {
        bar.set_icons(&pictures(want.style)?)?;
    }
    bar.update(hwnd, &buttons(want.pausing))
}

/// Held while the shell is called, and let go if that unwinds.
struct Running;

impl Running {
    fn start() -> Running {
        RUNNING.set(true);
        Running
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.set(false);
    }
}

/// A click on button `id`: what the notification area icon's menu does for the same id. False for
/// an id that is no button's.
pub(super) fn clicked(id: u32) -> bool {
    if !IDS.contains(&id) {
        return false;
    }
    if let Some(TrayAction::Playback(cmd)) = tray::chosen(id, host::pb_state(), true) {
        host::pb_command(cmd);
    }
    sync_window();
    true
}

/// The window goes: the pictures and the shell's object with it. A call on the stack drops its
/// own when it returns.
pub(super) fn shutdown() {
    PHASE.set(Phase::Off);
    STYLE.set(None);
    ASKED.set(None);
    POSTED.set(false);
    drop(BAR.with(|b| b.borrow_mut().take()));
}

fn read_style(hwnd: HWND) -> Style {
    let px = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd).max(96)) };
    let ink = if mdshared_ui::platform::system_high_contrast() {
        let c = unsafe { GetSysColor(COLOR_WINDOWTEXT) };
        [c as u8, (c >> 8) as u8, (c >> 16) as u8]
    } else if taskbar_is_light() {
        ON_LIGHT
    } else {
        ON_DARK
    };
    Style {
        px: px.clamp(16, 256) as u32,
        ink,
    }
}

/// The colour mode of the taskbar and its previews, which is not the applications'. Dark where
/// the value is missing, as Windows 10 was before it had one.
fn taskbar_is_light() -> bool {
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = wide("SystemUsesLightTheme");
    let (mut light, mut size) = (0u32, 4u32);
    // SAFETY: NUL-terminated names, and four bytes for the DWORD asked for.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut light as *mut u32).cast(),
            &mut size,
        )
    };
    rc == 0 && light != 0
}

/// The toolbar's glyphs in one colour on nothing, in [`GLYPHS`]' order.
fn pictures(style: Style) -> io::Result<Vec<Image>> {
    let mut gfx = Gfx::new();
    let Style { px, ink } = style;
    GLYPHS
        .iter()
        .map(|&glyph| {
            // White on black: a pixel's level is how much of it the glyph covers.
            let mut bmp = mdshared_text::Bitmap::new(px, px);
            bmp.clear([0, 0, 0]);
            crate::ui::transport_icon(
                &mut Painter::new(&mut bmp, &mut gfx, px as f32 / 16.0),
                glyph,
                8.0,
                8.0,
                [255, 255, 255],
            );
            let rgba = bmp
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [ink[0], ink[1], ink[2], p[0]])
                .collect();
            Image::new(px, px, rgba).ok_or(io::Error::from(io::ErrorKind::InvalidData))
        })
        .collect()
}

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;
