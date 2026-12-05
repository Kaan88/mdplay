//! mdplay's UI as a staticlib for the foo_ui_mdplay component. The C++ shim owns the foobar2000
//! SDK; this crate owns the window and everything drawn in it. See docs/PHASE1.md.
//!
//! The exported `mdp_ui_*` functions are the Rust half of component/src/mdplay_abi.h. None of them
//! may unwind into C++, so each runs inside `guard`.

mod art;
mod ctxmenu;
mod frameclock;
mod host;
mod hostbutton;
pub mod layout;
mod look;
mod menubar;
mod playlist;
mod playlists;
mod spectrum;
#[cfg(test)]
mod test_clipboard;
mod theme;
mod tray;
mod ui;
mod vispro;
mod warm;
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
    guard("show_now_playing", win::show_now_playing)
}

#[unsafe(no_mangle)]
pub extern "C" fn mdp_ui_event(kind: i32, value: f64) {
    guard("event", || win::event(kind, value))
}

/// # Safety
/// `bytes` is `len` readable bytes (or NULL with `len` 0), `out` `cap` writable bytes, and `w` and
/// `h` each one writable `int32_t`; all are valid for the call. Called on the shim's art worker,
/// not on the main thread: nothing here touches the host, the window or a static.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_ui_art_decode(
    bytes: *const u8,
    len: usize,
    size: i32,
    out: *mut u8,
    cap: usize,
    w: *mut i32,
    h: *mut i32,
) -> i32 {
    guard("art_decode", || {
        if bytes.is_null() || out.is_null() || w.is_null() || h.is_null() || len == 0 {
            return 0;
        }
        let Ok(size) = u32::try_from(size) else {
            return 0;
        };
        // SAFETY: the caller passes `len` readable bytes and `cap` writable ones.
        let src = unsafe { std::slice::from_raw_parts(bytes, len) };
        let Some((rgba, dw, dh)) = art::decode(src, size) else {
            return 0;
        };
        if rgba.len() > cap {
            return 0;
        }
        // SAFETY: `cap` writable bytes, and the result is no longer than that.
        unsafe {
            std::ptr::copy_nonoverlapping(rgba.as_ptr(), out, rgba.len());
            w.write(dw as i32);
            h.write(dh as i32);
        }
        1
    })
}

#[cfg(test)]
mod art_decode_tests {
    //! The export the shim's art worker calls (D-021 §2). It is called off the main thread, so it
    //! must be pure: a bad buffer or a bad size is answered with 0 and nothing is written.

    use super::*;

    /// A call with a buffer of `cap` bytes that starts filled with a marker, and what came back.
    fn call(bytes: &[u8], size: i32, cap: usize) -> (i32, Vec<u8>, i32, i32) {
        let mut out = vec![0xAAu8; cap];
        let (mut w, mut h) = (-7i32, -7i32);
        let r = unsafe {
            mdp_ui_art_decode(
                bytes.as_ptr(),
                bytes.len(),
                size,
                out.as_mut_ptr(),
                cap,
                &mut w,
                &mut h,
            )
        };
        (r, out, w, h)
    }

    #[test]
    fn a_thumbnail_is_written_for_a_real_picture() {
        let (r, out, w, h) = call(crate::art::fixtures::RGB, 88, 88 * 88 * 4);
        assert_eq!(r, 1);
        assert_eq!((w, h), (88, 88));
        // JPEG is lossy: the red quadrant comes back within a step of the colour it was drawn in.
        assert!(
            out[0] > 200 && out[1] < 90 && out[2] < 90 && out[3] == 255,
            "the red corner: {:?}",
            &out[0..4]
        );
    }

    #[test]
    fn a_cap_too_small_or_a_bad_size_is_refused_and_writes_nothing() {
        // One byte short of what an 88 x 88 thumbnail needs.
        let (r, out, w, h) = call(crate::art::fixtures::RGB, 88, 88 * 88 * 4 - 1);
        assert_eq!(r, 0, "the shim asked for a buffer it cannot fill");
        assert!(out.iter().all(|b| *b == 0xAA), "nothing was written");
        assert_eq!((w, h), (-7, -7), "and no size either");
        // A size the shim never sends.
        for size in [0, -1, 513] {
            let (r, out, _, _) = call(crate::art::fixtures::RGB, size, 512 * 512 * 4);
            assert_eq!(r, 0, "size {size} is refused");
            assert!(out.iter().all(|b| *b == 0xAA));
        }
        // Bytes that are no picture, and an empty buffer.
        let (r, out, _, _) = call(&[0u8; 32], 88, 88 * 88 * 4);
        assert_eq!(r, 0);
        assert!(out.iter().all(|b| *b == 0xAA));
        let (r, _, _, _) = call(&[], 88, 88 * 88 * 4);
        assert_eq!(r, 0);
        // Null pointers are answered without touching anything.
        let (mut w, mut h) = (0i32, 0i32);
        let mut out = [0u8; 16];
        let r = unsafe {
            mdp_ui_art_decode(
                crate::art::fixtures::RGB.as_ptr(),
                100,
                88,
                out.as_mut_ptr(),
                16,
                &mut w,
                &mut h,
            )
        };
        assert_eq!(r, 0);
        let r = unsafe {
            mdp_ui_art_decode(
                std::ptr::null(),
                0,
                88,
                out.as_mut_ptr(),
                16,
                &mut w,
                &mut h,
            )
        };
        assert_eq!(r, 0);
    }
}

/// Paints a hosted element's push button as mdplay's (D-160): `w` by `h` pixels, BGRA top row
/// first, in `out` (at least `w * h * 4` bytes, holding what is behind the button), `label`
/// (UTF-16, `len` units) in `state` (`MDP_BTN_*` bits). 1 painted, 0 not (the shim lets Windows
/// draw it).
///
/// # Safety
/// `out` is NULL or valid for `cap` bytes; `label` is NULL or valid for `len` UTF-16 units.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mdp_ui_skin_button(
    out: *mut u8,
    cap: usize,
    w: i32,
    h: i32,
    label: *const u16,
    len: i32,
    state: u32,
) -> i32 {
    if out.is_null() || cap == 0 {
        return 0;
    }
    // SAFETY: the caller's contract above.
    let out = unsafe { std::slice::from_raw_parts_mut(out, cap) };
    let text = if label.is_null() || len <= 0 {
        String::new()
    } else {
        // SAFETY: the caller's contract above.
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(label, len as usize) })
    };
    guard("skin_button", || {
        i32::from(hostbutton::paint(out, w, h, &text, state))
    })
}
