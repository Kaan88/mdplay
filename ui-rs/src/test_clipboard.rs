//! The pinned toolkit has no public clipboard injection point. In the Windows unit-test
//! executable only, resolve its IAT symbols to a thread-local fixture instead of user32.
//! The default is empty, so even existing tests cannot inspect the desktop clipboard.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};
use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HINSTANCE, HWND};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::WindowsAndMessaging::{HMENU, HWND_MESSAGE};
use windows_sys::core::PCWSTR;

const UNICODE: u32 = 13;

struct Text(HANDLE);

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: this is the movable memory the toolkit transferred to SetClipboardData.
        unsafe { GlobalFree(self.0) };
    }
}

thread_local! {
    static PROBES: Cell<usize> = const { Cell::new(0) };
    static TEXT: RefCell<Option<Text>> = const { RefCell::new(None) };
    static REAL_WINDOWS: Cell<Option<WindowImports>> = const { Cell::new(None) };
}

pub fn probes() -> usize {
    PROBES.get()
}

pub fn clear() {
    TEXT.with_borrow_mut(|text| *text = None);
}

unsafe extern "system" fn format_available(format: u32) -> i32 {
    PROBES.set(PROBES.get() + 1);
    i32::from(format == UNICODE && TEXT.with_borrow(Option::is_some))
}

unsafe extern "system" fn open(_: HWND) -> i32 {
    1
}

unsafe extern "system" fn close() -> i32 {
    1
}

unsafe extern "system" fn empty() -> i32 {
    clear();
    1
}

unsafe extern "system" fn get(format: u32) -> HANDLE {
    if format != UNICODE {
        return null_mut();
    }
    TEXT.with_borrow(|text| text.as_ref().map_or(null_mut(), |text| text.0))
}

unsafe extern "system" fn set(format: u32, h: HANDLE) -> HANDLE {
    if format != UNICODE || h.is_null() {
        return null_mut();
    }
    TEXT.with_borrow_mut(|text| *text = Some(Text(h)));
    h
}

// The toolkit uses a message-only clipboard owner on the first Copy or Cut. A sentinel is
// enough for the fixture; creating a real window (even a hidden one) is not necessary.
type CreateWindow = unsafe extern "system" fn(
    u32,
    PCWSTR,
    PCWSTR,
    u32,
    i32,
    i32,
    i32,
    i32,
    HWND,
    HMENU,
    HINSTANCE,
    *const c_void,
) -> HWND;
type DestroyWindow = unsafe extern "system" fn(HWND) -> i32;

#[derive(Clone, Copy)]
struct WindowImports {
    create: CreateWindow,
    destroy: DestroyWindow,
}

pub fn real_windows_enabled() -> bool {
    REAL_WINDOWS.get().is_some()
}

/// Bypass the window stubs on this thread without exposing the desktop clipboard.
pub fn with_real_windows<R>(run: impl FnOnce() -> R) -> R {
    struct Restore(Option<WindowImports>);
    impl Drop for Restore {
        fn drop(&mut self) {
            REAL_WINDOWS.set(self.0);
        }
    }

    let name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    // Resolve the exports directly so calls do not go back through the test IAT.
    // SAFETY: user32 is already loaded by the test's Win32 imports, and its two exports
    // have the signatures above.
    let imports = unsafe {
        let user32 = GetModuleHandleW(name.as_ptr());
        assert!(!user32.is_null());
        let get = |name: &std::ffi::CStr| {
            GetProcAddress(user32, name.as_ptr().cast()).expect("user32 window export")
        };
        WindowImports {
            create: std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateWindow>(get(
                c"CreateWindowExW",
            )),
            destroy: std::mem::transmute::<unsafe extern "system" fn() -> isize, DestroyWindow>(
                get(c"DestroyWindow"),
            ),
        }
    };
    let _restore = Restore(REAL_WINDOWS.replace(Some(imports)));
    run()
}

unsafe extern "system" fn create_window(
    ex_style: u32,
    class: PCWSTR,
    title: PCWSTR,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: HWND,
    menu: HMENU,
    instance: HINSTANCE,
    param: *const c_void,
) -> HWND {
    if let Some(window) = REAL_WINDOWS.get() {
        return unsafe {
            (window.create)(
                ex_style, class, title, style, x, y, width, height, parent, menu, instance, param,
            )
        };
    }
    if parent == HWND_MESSAGE {
        NonNull::dangling().as_ptr()
    } else {
        null_mut()
    }
}

unsafe extern "system" fn destroy_window(hwnd: HWND) -> i32 {
    REAL_WINDOWS
        .get()
        .map_or(1, |window| unsafe { (window.destroy)(hwnd) })
}

macro_rules! fake_import {
    ($name:ident, $symbol:literal, $ty:ty, $function:ident) => {
        #[used]
        #[unsafe(export_name = $symbol)]
        static $name: $ty = $function;
    };
}

fake_import!(
    FORMAT_AVAILABLE,
    "__imp_IsClipboardFormatAvailable",
    unsafe extern "system" fn(u32) -> i32,
    format_available
);
fake_import!(
    OPEN,
    "__imp_OpenClipboard",
    unsafe extern "system" fn(HWND) -> i32,
    open
);
fake_import!(
    CLOSE,
    "__imp_CloseClipboard",
    unsafe extern "system" fn() -> i32,
    close
);
fake_import!(
    EMPTY,
    "__imp_EmptyClipboard",
    unsafe extern "system" fn() -> i32,
    empty
);
fake_import!(
    GET,
    "__imp_GetClipboardData",
    unsafe extern "system" fn(u32) -> HANDLE,
    get
);
fake_import!(
    SET,
    "__imp_SetClipboardData",
    unsafe extern "system" fn(u32, HANDLE) -> HANDLE,
    set
);
fake_import!(CREATE, "__imp_CreateWindowExW", CreateWindow, create_window);
fake_import!(
    DESTROY,
    "__imp_DestroyWindow",
    DestroyWindow,
    destroy_window
);
