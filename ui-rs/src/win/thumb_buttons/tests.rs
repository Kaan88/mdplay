use super::fake::{DURING, ICONS, NO_TASKBAR, REFUSE, SHELLS, take};
use super::*;
use crate::host::fake as shim;
use crate::win::{APP, App, HWND_MAIN, handle};
use windows_sys::Win32::UI::Shell::THBN_CLICKED;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_MESSAGE, WM_COMMAND, WM_DPICHANGED, WM_NCDESTROY, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE,
};

const STOPPED: i32 = 0;
const PLAYING: i32 = 1 | 4;
const PAUSED: i32 = 1 | 2 | 4;

const ADD_PLAY: &str = "add 3:Previous@16 1:Play@16 4:Next@16";
const ADD_PAUSE: &str = "add 3:Previous@16 1:Pause@16 4:Next@16";
const TO_PLAY: &str = "update 3:Previous@16 1:Play@16 4:Next@16";
const TO_PAUSE: &str = "update 3:Previous@16 1:Pause@16 4:Next@16";

/// A window with the app in it and no taskbar button yet.
fn window(state: i32) {
    shutdown();
    fake::reset();
    shim::reset();
    shim::with(|h| h.state = state);
    APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 320, 200)));
    HWND_MAIN.set(HWND_MESSAGE as isize);
    register();
}

fn close() {
    shutdown();
    HWND_MAIN.set(0);
    APP.with(|a| *a.borrow_mut() = None);
}

/// Runs the messages posted for the buttons, and says how many there were.
fn pump() -> usize {
    let mut n = 0;
    while POSTED.get() {
        n += 1;
        assert!(n < 10, "the buttons ask for themselves without end");
        assert_eq!(handle(HWND_MESSAGE, WM_THUMBS, 0, 0), Some(0));
    }
    n
}

fn explorer_makes_the_button() {
    assert_eq!(handle(HWND_MESSAGE, CREATED.get(), 0, 0), Some(0));
}

fn player(state: i32) {
    shim::with(|h| h.state = state);
    crate::mdp_ui_event(host::EV_NEW_TRACK, 0.0);
}

fn click(id: u32) -> Option<isize> {
    handle(
        HWND_MESSAGE,
        WM_COMMAND,
        ((THBN_CLICKED << 16) | id) as usize,
        0,
    )
}

#[test]
fn the_middle_button_is_what_a_press_does() {
    let play = |playing, paused| PlayState {
        playing,
        paused,
        seekable: false,
    };
    for (state, icon, tip) in [
        (play(false, false), PLAY, "Play"),
        (play(true, false), PAUSE, "Pause"),
        (play(true, true), PLAY, "Play"),
    ] {
        let b = buttons(pausing(state));
        let got: Vec<_> = b.iter().map(|b| (b.icon, b.tip.as_str())).collect();
        assert_eq!(got, [(PREV, "Previous"), (icon, tip), (NEXT, "Next")]);
    }
}

#[test]
fn the_buttons_wait_for_explorer_to_make_the_taskbar_button() {
    window(STOPPED);
    player(PLAYING);
    handle(HWND_MESSAGE, WM_SETTINGCHANGE, 0, 0);
    assert_eq!(pump(), 0);
    assert_eq!(STYLE.get(), None, "nothing is read before there is a use");
    explorer_makes_the_button();
    assert!(take().is_empty(), "the shell is not called from inside it");
    pump();
    assert_eq!(take(), [ADD_PAUSE, TO_PAUSE]);
    close();
}

#[test]
fn the_shell_is_asked_only_when_the_play_state_changes() {
    window(STOPPED);
    explorer_makes_the_button();
    pump();
    assert_eq!(take(), [ADD_PLAY, TO_PLAY]);
    player(PLAYING);
    assert_eq!(pump(), 1);
    assert_eq!(take(), [TO_PAUSE]);
    for _ in 0..3 {
        player(PLAYING);
        crate::mdp_ui_event(host::EV_TIME, 1.0);
        handle(HWND_MESSAGE, WM_SETTINGCHANGE, 0, 0);
    }
    assert_eq!(pump(), 0, "nothing changed, so nothing is even posted");
    player(PAUSED);
    pump();
    // Stopped shows what paused does.
    player(STOPPED);
    assert_eq!(pump(), 0);
    assert_eq!(take(), [TO_PLAY]);
    close();
}

#[test]
fn a_new_colour_or_size_redraws_the_pictures() {
    window(STOPPED);
    explorer_makes_the_button();
    pump();
    take();
    let was = STYLE.get().unwrap();
    STYLE.set(Some(Style { px: 24, ..was }));
    sync_window();
    pump();
    assert_eq!(take(), ["update 3:Previous@24 1:Play@24 4:Next@24"]);
    STYLE.set(Some(Style {
        px: 24,
        ink: [1, 2, 3],
    }));
    sync_window();
    pump();
    assert_eq!(take().len(), 1);
    assert_eq!(ICONS.get(), 4, "the old pictures are freed");
    close();
}

#[test]
fn the_style_is_read_again_when_windows_says_colours_or_dpi_changed() {
    window(STOPPED);
    explorer_makes_the_button();
    pump();
    let read = STYLE.get();
    let bounds = windows_sys::Win32::Foundation::RECT::default();
    let rect = (&bounds as *const windows_sys::Win32::Foundation::RECT) as isize;
    for (msg, wp, lp) in [
        (WM_SETTINGCHANGE, 0, 0),
        (WM_SYSCOLORCHANGE, 0, 0),
        (WM_DPICHANGED, 96, rect),
    ] {
        STYLE.set(None);
        handle(HWND_MESSAGE, msg, wp, lp);
        assert_eq!(STYLE.get(), read, "message {msg:#x}");
    }
    close();
}

#[test]
fn a_click_sends_the_icon_menus_command() {
    window(PLAYING);
    let sent = |id| {
        shim::with(|h| h.calls.clear());
        let answer = click(id);
        let pb = shim::with(|h| {
            let pb = h.calls.iter().filter(|c| c.starts_with("pb "));
            pb.cloned().collect::<Vec<_>>()
        });
        (answer, pb)
    };
    let pb = |cmd: i32| (Some(0), vec![format!("pb {cmd}")]);
    assert_eq!(sent(tray::MENU_PREV), pb(host::PB_PREV));
    assert_eq!(sent(tray::MENU_NEXT), pb(host::PB_NEXT));
    assert_eq!(sent(tray::MENU_PLAY_PAUSE), pb(host::PB_PAUSE));
    // The state is read at the click, not from what the button last showed.
    shim::with(|h| h.state = PAUSED);
    assert_eq!(sent(tray::MENU_PLAY_PAUSE), pb(host::PB_PLAY));
    close();
}

#[test]
fn no_other_command_is_taken_for_a_button() {
    window(PLAYING);
    shim::with(|h| h.calls.clear());
    for id in [tray::MENU_STOP, tray::MENU_SHOW, tray::MENU_EXIT, 0, 667] {
        assert_eq!(click(id), None);
    }
    // A menu's or a control's own command with a button's id.
    assert_eq!(
        handle(HWND_MESSAGE, WM_COMMAND, tray::MENU_NEXT as usize, 0),
        None
    );
    shim::with(|h| {
        let done = |c: &String| c.starts_with("pb ") || c.starts_with("cmd ");
        assert!(!h.calls.iter().any(done), "{:?}", h.calls);
    });
    close();
}

#[test]
fn a_new_taskbar_button_gets_the_buttons_as_they_are_now() {
    window(STOPPED);
    explorer_makes_the_button();
    pump();
    player(PLAYING);
    pump();
    take();
    // Explorer restarted, or the window came back from the notification area.
    explorer_makes_the_button();
    pump();
    assert_eq!(take(), [ADD_PAUSE, TO_PAUSE]);
    assert_eq!((SHELLS.get(), ICONS.get()), (1, 4), "the old ones are gone");
    close();
}

#[test]
fn a_missing_taskbar_is_left_alone_until_a_button_is_made() {
    window(STOPPED);
    NO_TASKBAR.set(true);
    explorer_makes_the_button();
    pump();
    assert_eq!(take(), ["none"]);
    player(PLAYING);
    assert_eq!(pump(), 0);
    // A shell that has the object and no buttons (Wine) refuses both ways.
    NO_TASKBAR.set(false);
    REFUSE.set(true);
    explorer_makes_the_button();
    pump();
    assert_eq!(take(), [ADD_PAUSE, TO_PAUSE]);
    player(PAUSED);
    assert_eq!(pump(), 0);
    assert_eq!((SHELLS.get(), ICONS.get()), (0, 0));
    REFUSE.set(false);
    explorer_makes_the_button();
    pump();
    assert_eq!(take(), [ADD_PLAY, TO_PLAY]);
    close();
}

#[test]
fn a_change_during_a_call_is_given_after_it() {
    window(STOPPED);
    explorer_makes_the_button();
    DURING.set(Some(|| player(PLAYING)));
    pump();
    assert_eq!(take(), [ADD_PLAY, TO_PLAY, TO_PAUSE]);
    // The taskbar button made again meanwhile is added to, not taken for the old one.
    DURING.set(Some(explorer_makes_the_button));
    player(PAUSED);
    pump();
    assert_eq!(take(), [TO_PLAY, ADD_PLAY, TO_PLAY]);
    assert_eq!((SHELLS.get(), ICONS.get()), (1, 4));
    close();
}

#[test]
fn a_call_never_starts_inside_another() {
    window(STOPPED);
    explorer_makes_the_button();
    // The posted message is taken while the shell's call waits.
    DURING.set(Some(|| {
        player(PLAYING);
        handle(HWND_MESSAGE, WM_THUMBS, 0, 0);
    }));
    pump();
    assert_eq!(take(), [ADD_PLAY, TO_PLAY, TO_PAUSE]);
    assert_eq!((SHELLS.get(), ICONS.get()), (1, 4));
    close();
}

#[test]
fn everything_is_freed_once_when_the_window_goes() {
    let gone = || {
        assert_eq!((SHELLS.get(), ICONS.get()), (0, 0));
        player(PLAYING);
        assert_eq!(pump(), 0);
    };
    window(STOPPED);
    explorer_makes_the_button();
    pump();
    assert_eq!((SHELLS.get(), ICONS.get()), (1, 4));
    handle(HWND_MESSAGE, WM_NCDESTROY, 0, 0);
    gone();
    shutdown();

    // The window goes during a call: the call's own bar goes as it returns.
    window(STOPPED);
    explorer_makes_the_button();
    DURING.set(Some(shutdown));
    pump();
    assert_eq!(take().len(), 2);
    gone();
    close();
}

#[test]
fn the_component_shutting_down_frees_the_buttons() {
    window(STOPPED);
    explorer_makes_the_button();
    pump();
    crate::mdp_ui_shutdown();
    assert_eq!((SHELLS.get(), ICONS.get()), (0, 0));
    close();
}

/// `tests/shots.ps1` writes the sheet: the four pictures on a dark and a light taskbar, at the
/// small icon's size for 100%, 125%, 150% and 200%, with each enlarged beside them.
#[test]
fn shots_taskbar_buttons() {
    const SIDES: [u32; 4] = [16, 20, 24, 32];
    const ZOOM: u32 = 5;
    const CELL: u32 = 32 * ZOOM + 8;
    let (half, h) = (4 * 40 + 4 * CELL, SIDES.len() as u32 * CELL);
    let w = half * 2;
    let mut sheet = vec![0u8; (w * h * 4) as usize];
    for (side, (ground, ink)) in [([32, 32, 32], ON_DARK), ([238, 238, 238], ON_LIGHT)]
        .into_iter()
        .enumerate()
    {
        let left = side as u32 * half;
        for y in 0..h {
            for x in left..left + half {
                let at = ((y * w + x) * 4) as usize;
                sheet[at..at + 4].copy_from_slice(&[ground[0], ground[1], ground[2], 255]);
            }
        }
        for (row, px) in SIDES.into_iter().enumerate() {
            let images = pictures(Style { px, ink }).unwrap();
            assert_eq!(images.len(), GLYPHS.len());
            for (i, image) in images.iter().enumerate() {
                let i = i as u32;
                let alpha = |x, y| image.pixel(x, y).unwrap()[3];
                let edge = (0..px).any(|k| {
                    [alpha(k, 0), alpha(k, px - 1), alpha(0, k), alpha(px - 1, k)] != [0; 4]
                });
                assert!(!edge, "picture {i} at {px} px is cut by its edge");
                let solid = image.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] == 255);
                assert!(solid.count() as u32 > px * px / 8, "picture {i} at {px} px");
                let top = row as u32 * CELL + 4;
                for (x0, zoom) in [(left + i * 40 + 4, 1), (left + 160 + i * CELL + 4, ZOOM)] {
                    for y in 0..px * zoom {
                        for x in 0..px * zoom {
                            let p = image.pixel(x / zoom, y / zoom).unwrap();
                            let at = (((top + y) * w + x0 + x) * 4) as usize;
                            for c in 0..3 {
                                let (g, a) = (u32::from(sheet[at + c]), u32::from(p[3]));
                                let mixed = (u32::from(p[c]) * a + g * (255 - a)) / 255;
                                sheet[at + c] = mixed as u8;
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(dir) = std::env::var_os("MDPLAY_SHOTS_DIR") {
        let sheet = Image::new(w, h, sheet).unwrap();
        let file = std::path::Path::new(&dir).join("taskbar-buttons.png");
        std::fs::write(file, mdshared_text::image::encode_png(&sheet)).unwrap();
    }
}
