//! The notification area icon's window side (D-110 to D-112): the toolkit's `tray` (its own hidden
//! window and thread, `Shell_NotifyIconW`, put back when Explorer restarts) made while the icon is
//! wanted and dropped when it is not, the window hidden to it and shown again, and what the icon's
//! clicks and menu ask, done on foobar2000's main thread. Nothing runs at rest: the icon's thread
//! waits in its message loop, and the tooltip and menu are set only when they change, which is
//! only after an event.

use super::{HWND_MAIN, is_visible, offscreen, sync_frame, sync_window, with_app};
use crate::host;
use crate::tray::{self, TrayAction};
use mdshared_ui::tray::{Event, Identity, Tray};
use std::cell::{Cell, RefCell};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, IsIconic, IsWindowVisible, PostMessageW, SM_CXSMICON, SW_HIDE, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, SetForegroundWindow, ShowWindow, WM_APP,
};

/// The icon's thread has events waiting (`wParam` 0), or the window is up and the icon may be
/// made (`wParam` 1: posted once by `init`, so a first icon costs nothing inside it).
pub(super) const WM_TRAY: u32 = WM_APP + 0x40;

/// What the icon was last given, so it is told only of a change.
#[derive(PartialEq)]
struct Given {
    tip: String,
    menu: (bool, bool, bool),
}

thread_local! {
    static ICON: RefCell<Option<Tray>> = const { RefCell::new(None) };
    static GIVEN: RefCell<Option<Given>> = const { RefCell::new(None) };
    /// The window is hidden to the icon (by mdplay; Windows may hide it otherwise too).
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
    /// `init` has returned: an icon may be made.
    static READY: Cell<bool> = const { Cell::new(false) };
}

/// Whether the icon is up now (for the testbed's check through the shell, and tests).
pub(super) fn icon_up() -> bool {
    ICON.with(|i| i.borrow().is_some())
}

fn hidden(hwnd: HWND) -> bool {
    HIDDEN.get() && unsafe { IsWindowVisible(hwnd) } == 0
}

/// Makes the icon. False when the shell refused it (no taskbar, Explorer not running).
fn make(hwnd: HWND) -> bool {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 256) as u32;
    let Some(image) = host::main_icon(size).or_else(|| tray::fallback_icon(size)) else {
        return false;
    };
    let target = hwnd as isize;
    let wake = move || unsafe {
        // From the icon's thread: the main thread takes the events in its own turn.
        PostMessageW(target as HWND, WM_TRAY, 0, 0);
    };
    match Tray::new(
        &Identity {
            name: "mdplay",
            id: "mdplay",
        },
        &image,
        wake,
    ) {
        Ok(t) => {
            ICON.with(|i| *i.borrow_mut() = Some(t));
            GIVEN.with(|g| *g.borrow_mut() = None);
            true
        }
        Err(e) => {
            host::log(&format!("mdplay: no notification area icon: {e}"));
            false
        }
    }
}

/// Puts the icon up or takes it down as the look and the window want it, and gives it a changed
/// tooltip or menu. Called from every `sync_window`: a comparison when nothing changed.
pub(super) fn sync(hwnd: HWND) {
    if !READY.get() {
        return;
    }
    let Some((show, tip_same, play)) = with_app(|a| {
        let (_, show) = a.window_look();
        let same = GIVEN.with(|g| g.borrow().as_ref().is_some_and(|g| g.tip == a.tray_tip));
        (show, same, a.play_state())
    }) else {
        return;
    };
    let want = tray::icon_wanted(show, hidden(hwnd));
    let up = icon_up();
    if want && !up {
        if !make(hwnd) {
            return;
        }
    } else if !want && up {
        // Dropping it takes the icon away and ends its thread.
        ICON.with(|i| i.borrow_mut().take());
        GIVEN.with(|g| *g.borrow_mut() = None);
        return;
    } else if !want {
        return;
    }
    let menu = (play.playing, play.paused, is_visible());
    let menu_same = GIVEN.with(|g| g.borrow().as_ref().is_some_and(|g| g.menu == menu));
    if tip_same && menu_same {
        return;
    }
    let Some(tip) = with_app(|a| a.tray_tip.clone()) else {
        return;
    };
    ICON.with(|i| {
        if let Some(t) = i.borrow_mut().as_mut() {
            if !tip_same {
                _ = t.set_tooltip(&tip);
            }
            if !menu_same {
                _ = t.set_menu(&tray::menu(play, menu.2));
            }
        }
    });
    GIVEN.with(|g| *g.borrow_mut() = Some(Given { tip, menu }));
}

/// The window hidden to the icon (D-110): the icon first, so a window is never hidden with
/// nothing to bring it back from; when the shell refuses one, minimized instead.
pub(super) fn hide_to_tray(hwnd: HWND) {
    READY.set(true);
    if !icon_up() && !make(hwnd) {
        unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
        return;
    }
    HIDDEN.set(true);
    unsafe { ShowWindow(hwnd, SW_HIDE) };
    // As a minimize: no frames, no seek bar tick (sync_timer reads the window hidden).
    sync_frame(hwnd, None);
    sync_window();
}

/// Whether the window is hidden to the icon now.
pub(super) fn is_hidden() -> bool {
    let hwnd = HWND_MAIN.get() as HWND;
    !hwnd.is_null() && hidden(hwnd)
}

/// The window shown again from the icon or minimized, and brought forward (off screen in a test,
/// shown without being activated and never brought forward).
pub(super) fn restore(hwnd: HWND) {
    HIDDEN.set(false);
    unsafe {
        if offscreen() {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        } else {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            SetForegroundWindow(hwnd);
        }
    }
    sync_window();
}

/// `WM_TRAY`: the icon may be made now (after `init`), or what the person did with it is done.
pub(super) fn message(hwnd: HWND, ready: bool) {
    if ready {
        READY.set(true);
        sync(hwnd);
        return;
    }
    let events = ICON.with(|i| i.borrow().as_ref().map(Tray::events).unwrap_or_default());
    for e in events {
        let play = host::pb_state();
        let shown = is_visible();
        let action = match e {
            Event::Clicked => Some(tray::click(shown)),
            Event::MiddleClicked => Some(tray::middle_click(play)),
            Event::Chosen(id) => tray::chosen(id, play, shown),
        };
        match action {
            Some(TrayAction::Restore) => restore(hwnd),
            Some(TrayAction::Hide) => hide_to_tray(hwnd),
            Some(TrayAction::Playback(cmd)) => host::pb_command(cmd),
            Some(TrayAction::Exit) => host::cmd(host::CMD_EXIT),
            None => {}
        }
    }
    sync_window();
}

/// The window goes: the icon with it.
pub(super) fn shutdown() {
    ICON.with(|i| i.borrow_mut().take());
    GIVEN.with(|g| *g.borrow_mut() = None);
    HIDDEN.set(false);
    READY.set(false);
}
