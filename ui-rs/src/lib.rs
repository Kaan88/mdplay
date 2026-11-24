//! mdplay's UI as a staticlib for the foo_ui_mdplay component. The C++ shim owns the foobar2000
//! SDK; this crate owns the window and everything drawn in it. See docs/PHASE1.md.
//!
//! The exported `mdp_ui_*` functions are the Rust half of component/src/mdplay_abi.h. None of them
//! may unwind into C++, so each runs inside `guard`.

mod ctxmenu;
mod host;
pub mod layout;
mod playlist;
mod theme;
mod ui;
mod win;

use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn guard<R: Default>(what: &str, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        host::log(&format!("mdplay: panic in {what}"));
        R::default()
    })
}

pub type HookProc = unsafe extern "system" fn(
    hwnd: *mut c_void,
    msg: u32,
    wp: usize,
    lp: isize,
    ret: *mut isize,
) -> i32;

#[unsafe(no_mangle)]
pub extern "C" fn mdp_ui_init(hook: Option<HookProc>, _flags: u32) -> *mut c_void {
    guard("init", || win::create(hook) as *mut c_void)
}

#[unsafe(no_mangle)]
pub extern "C" fn mdp_ui_shutdown() {
    guard("shutdown", win::destroy)
}

#[unsafe(no_mangle)]
pub extern "C" fn mdp_ui_activate() {
    guard("activate", win::activate)
}

#[unsafe(no_mangle)]
pub extern "C" fn mdp_ui_hide() {
    guard("hide", win::hide)
}

#[unsafe(no_mangle)]
pub extern "C" fn mdp_ui_is_visible() -> i32 {
    guard("is_visible", || i32::from(win::is_visible()))
}

/// # Safety
/// `text` is NULL or a NUL-terminated string valid for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_ui_override_status(text: *const c_char) {
    let t = if text.is_null() {
        None
    } else {
        Some(
            unsafe { CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned(),
        )
    };
    guard("override_status", || win::set_status_override(t))
}

#[unsafe(no_mangle)]
pub extern "C" fn mdp_ui_show_now_playing() {
    // No tray popup in Phase 1.
}

#[unsafe(no_mangle)]
pub extern "C" fn mdp_ui_event(kind: i32, value: f64) {
    guard("event", || win::event(kind, value))
}
