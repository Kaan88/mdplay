//! mdplay's mockup: the real UI code in a window of its own, with no foobar2000.
//!
//! mdplay's own modules are compiled here from `../ui-rs/src` unchanged (the inline module below
//! points at that folder, and the `use` lines put them at the crate root, where their `crate::`
//! paths expect them). Two files are forks, kept beside this one: `ui.rs` (where the new shared
//! pieces are wired into the toolbar, the seekbar row and the element slots) and `win.rs` (the
//! window, run by a message loop of its own, with a timer for animation deadlines). `shim.rs`
//! answers the C ABI the component's C++ shim would.
//!
//! Nothing in here is part of `foo_ui_mdplay.dll`: this crate is its own workspace.

#![allow(dead_code)]
#![windows_subsystem = "windows"]

#[path = "../../ui-rs/src"]
mod real {
    pub mod art;
    pub mod host;
    pub mod layout;
    pub mod look;
    pub mod playlist;
    pub mod theme;
    pub mod tray;
    pub mod vispro;
    /// MOCKUP: the real `spectrum.rs` draws the visualizer through `ui::vismenu`, which the
    /// mockup's forked `ui.rs` does not have; the look needs only the visualizer's settings
    /// (`vis-*` keys, D-147), compiled here unchanged, with the few constants and the motion they
    /// take from `spectrum.rs` mirrored (the same values as there).
    pub mod spectrum {
        pub mod settings;
        pub const BANDS: usize = 48;
        pub const MAX_BARS: usize = 256;
        pub const LO_HZ: f32 = 30.0;
        pub const HI_HZ: f32 = 16_000.0;
        pub const FLOOR_DB: f32 = -72.0;
        pub const TOP_DB: f32 = -12.0;
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Motion {
            pub rise: f32,
            pub fall: f32,
            pub hold: f32,
            pub cap_fall: f32,
        }
        impl Default for Motion {
            fn default() -> Self {
                Motion {
                    rise: 0.6,
                    fall: 1.6,
                    hold: 0.5,
                    cap_fall: 0.7,
                }
            }
        }
    }
}
use real::{art, host, layout, look, playlist, spectrum, theme, tray, vispro};

mod covers;
mod ctxmenu;
mod data;
mod extras;
mod sections_list;
mod shim;
mod signal;
mod style;
mod ui;
mod win;

use std::ffi::c_void;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, PostQuitMessage, TranslateMessage,
};

/// The type lib.rs gives foobar2000's message hook; win.rs takes one (the mockup passes none).
pub type HookProc = unsafe extern "system" fn(
    hwnd: *mut c_void,
    msg: u32,
    wp: usize,
    lp: isize,
    ret: *mut isize,
) -> i32;

/// Ends the message loop (File > Exit, the menu's Exit, closing the window).
pub fn quit() {
    unsafe { PostQuitMessage(0) };
}

fn main() {
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    style::init_from_env();
    shim::install();
    if win::create(None) == 0 {
        return;
    }
    win::activate();
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    win::destroy();
}
