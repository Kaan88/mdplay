//! The Win32 window, on foobar2000's main thread. foobar2000 owns the message loop, so there is no
//! winit here: a plain window class and window procedure, painted by blitting mdshared's software
//! `Bitmap` with SetDIBitsToDevice (the whole frame is composed off-screen first, so no flicker).

use crate::host;
use crate::menubar::{AltKeys, SysChar};
use crate::theme::TitleBar;
use crate::ui::{Action, App, Cursor, MIN_H, MIN_W, NcHit, wants_tick};
use mdshared_ui::chrome::WinButton;
use mdshared_ui::gfx::Rgb;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, POINTL, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Ole::{
    CF_HDROP, OleInitialize, OleUninitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::HDROP;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{GUID, HRESULT};

use crate::HookProc;

mod drag_out;
mod notify_icon;
mod thumb_buttons;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_CHAR: u32 = 0x0102;
const WM_SYSCHAR: u32 = 0x0106;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_NCMOUSELEAVE: u32 = 0x02A2;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 200;
/// The submenu-hover timer: one shot, armed only while the pointer rests on a row (D-020).
const DWELL_ID: usize = 2;
/// The shortest submenu wait a timer is armed for: `SetTimer`'s own least (a look's 0 ms opens
/// the submenu in this time, which the eye takes for at once).
const MENU_DELAY_MIN: u32 = 10;
/// The next frame of something moving (L4): one shot, armed by a paint for the time the animator
/// asks, and not armed at all while nothing moves (D-011).
const ANIM_ID: usize = 3;
/// A tooltip's wait (D-064): one shot, armed only while a tip waits to show; nothing runs while
/// one shows or none waits.
const TIP_ID: usize = 4;
/// One shot for a held scrollbar track. An idle scrollbar or a thumb drag needs no timer.
const SCROLLBAR_ID: usize = 5;
/// A frame from the frame clock (D-043): posted by its thread, one at a time.
const WM_FRAME: u32 = WM_APP + 0x31;
/// A file drag's point over the window (D-051): `wParam` and `lParam` are client px.
const WM_DROP_OVER: u32 = WM_APP + 0x32;
/// The file drag left the window or was cancelled (D-051).
const WM_DROP_LEAVE: u32 = WM_APP + 0x33;
/// Files were dropped at the point in `wParam`/`lParam`; their names wait in `PENDING_DROP`.
const WM_DROP_FILES: u32 = WM_APP + 0x34;
const WM_HOST_INITIALIZED: u32 = WM_APP + 0x35;
/// What OLE is told a file drag may do here, and what it is told when it may do nothing.
const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_NONE: u32 = 0;
const S_OK: HRESULT = 0;
const E_FAIL: HRESULT = 0x8000_4005u32 as i32;
const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
const E_POINTER: HRESULT = 0x8000_4003u32 as i32;
const E_INVALIDARG: HRESULT = 0x8007_0057u32 as i32;
/// `IUnknown`'s and `IDropTarget`'s identifiers, which windows-sys does not name.
const IID_IUNKNOWN: GUID = GUID {
    data1: 0,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};
const IID_IDROPTARGET: GUID = GUID {
    data1: 0x122,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};
/// A frame due within this long (a 60 Hz period and a half) is paced by the frame clock; a later
/// one by a one-shot timer, as the clock would only wake to wait: a long track's bar, a step every
/// 50 ms or more, wakes for its steps alone. The timer's 15.6 ms tick is half a pixel's slip.
const CLOCK_WITHIN: std::time::Duration = std::time::Duration::from_millis(25);
/// `MK_SHIFT` in a message's `wParam`.
const MK_SHIFT_BIT: usize = 0x0004;
/// `MK_CONTROL` in a message's `wParam`.
const MK_CONTROL_BIT: usize = 0x0008;

/// Every timer id this window may ever start. A test asserts no other appears (D-011: nothing
/// polls; there is exactly one shot for the submenu hover).
#[cfg_attr(not(test), allow(dead_code))]
const TIMER_IDS: [usize; 5] = [TIMER_ID, DWELL_ID, ANIM_ID, TIP_ID, SCROLLBAR_ID];

/// `SetTimer`, and in tests a note of which ids were used, so a timer added elsewhere fails the
/// watchdog in the tests below.
fn set_timer(hwnd: HWND, id: usize, ms: u32) -> bool {
    #[cfg(test)]
    TIMERS_SEEN.with(|t| {
        let mut t = t.borrow_mut();
        if !t.contains(&id) {
            t.push(id);
        }
    });
    #[cfg(test)]
    if hwnd.is_null() {
        if TEST_TIMER_FAIL.get() {
            return false;
        }
        TEST_WINDOW_TIMERS.with(|timers| {
            let mut timers = timers.borrow_mut();
            if !timers.contains(&id) {
                timers.push(id);
            }
        });
        return true;
    }
    unsafe { SetTimer(hwnd, id, ms, None) != 0 }
}

#[cfg(test)]
thread_local! {
    static TIMERS_SEEN: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    // A null HWND in the tests represents the app's window. A timer remains
    // registered here until the same call that kills it in Win32 reaches the shim.
    static TEST_WINDOW_TIMERS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static TEST_TIMER_FAIL: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShutdownState {
    Live,
    Pending,
    Running,
    Done,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    // With timing enabled, keep the entry instant until a nonempty client paint has blitted.
    static STARTUP: Cell<Option<Instant>> = const { Cell::new(None) };
    static HOSTED_READY: Cell<bool> = const { Cell::new(false) };
    static SHUTDOWN: Cell<ShutdownState> = const { Cell::new(ShutdownState::Live) };
    static HOOK: Cell<Option<HookProc>> = const { Cell::new(None) };
    static HWND_MAIN: Cell<isize> = const { Cell::new(0) };
    /// What minimize and close do and when the icon shows (D-110), as the look last said: read
    /// by `WM_CLOSE` and `SC_MINIMIZE` even while the app is borrowed (D-114).
    static WINDOW_LOOK: Cell<(crate::tray::WindowClose, crate::tray::TrayShow)> =
        const { Cell::new((crate::tray::WindowClose::Exits, crate::tray::TrayShow::WhenHidden)) };
    /// Explorer's `TaskbarCreated` broadcast, registered at `create` (D-114).
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    /// Test mode only: a posted click is between its down and up. SetCapture makes Windows send a
    /// button-less WM_MOUSEMOVE from the real cursor position; while this is set such moves count
    /// as 'button held', as they would for a person holding the button.
    static TEST_DOWN: Cell<bool> = const { Cell::new(false) };
    static X_BUTTONS_TAKEN: Cell<usize> = const { Cell::new(0) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    /// Whether the seekbar timer is running (see `sync_timer`).
    static TIMER_ON: Cell<bool> = const { Cell::new(false) };
    static PENDING_STATUS: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
    /// A request to show what plays that arrived while the app was borrowed (D-050): applied by
    /// `sync_window` on the next turn, so foobar2000 asking from inside mdplay's own handler is
    /// not lost.
    static PENDING_SHOW_NOW: Cell<bool> = const { Cell::new(false) };
    /// foobar2000 events that arrived while the app was borrowed, one bit per kind (`latch`);
    /// `sync_window` delivers them on the next turn, so a lost EV_GROUPS cannot leave the view
    /// without its headers until some later change.
    static PENDING_EVENTS: Cell<LatchBits> = const { Cell::new(0) };
    /// Windows geometry and settings broadcasts received while the app is borrowed.
    static PENDING_WINDOW: Cell<WindowChanges> = const { Cell::new(WindowChanges::EMPTY) };
    static LAST_TITLE: RefCell<String> = const { RefCell::new(String::new()) };
    /// The cursor last put on the window, so a mouse move only calls SetCursor when it changed.
    static LAST_CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
    /// A paint came while the app was borrowed (a hosted element's code pumping inside a host
    /// call): asked for again once it is free, by `sync_window`.
    static PAINT_MISSED: Cell<bool> = const { Cell::new(false) };
    /// A paint was asked for by marking the pixel `ASK` since the last one (D-263).
    static ASKED: Cell<bool> = const { Cell::new(false) };
    /// The last key pressed and not swallowed, which decides whether `WM_CONTEXTMENU` came from
    /// the Menu key with Shift (the full menu) or from Shift+F10 (the reduced one).
    static LAST_KEY: Cell<u32> = const { Cell::new(0) };
    /// A key whose press closed a popup: its auto-repeat is swallowed so it does not then act on
    /// the list the popup was over.
    static SWALLOW: Cell<Option<u32>> = const { Cell::new(None) };
    /// The Alt key as the menu bar reads it: a tap, a taken chord, a release to eat.
    static ALT: Cell<AltKeys> = Cell::new(AltKeys::default());
    /// The level and row the dwell timer is running for (see `sync_dwell`).
    static DWELL_ARMED: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    /// When the tooltip timer is armed for (see `sync_tip`).
    static TIP_ARMED: Cell<Option<Instant>> = const { Cell::new(None) };
    static SCROLLBAR_ARMED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// A lost press delivered while the host has the app borrowed.
    static CAPTURE_LOST: Cell<bool> = const { Cell::new(false) };
    static DROP_LEFT: Cell<bool> = const { Cell::new(false) };
    static SCROLLBAR_CANCEL_PENDING: Cell<bool> = const { Cell::new(false) };
    /// mdplay draws the title bar (L6): the caption is taken out of the frame and hit-tested
    /// here. Read before the window exists, so its first frame is already the right one.
    static CUSTOM_FRAME: Cell<bool> = const { Cell::new(false) };
    /// The frame clock (D-043), made with the window and stopped before it goes.
    static CLOCK: RefCell<Option<crate::frameclock::FrameClock>> = const { RefCell::new(None) };
    /// A `WM_NCMOUSELEAVE` is asked for: the pointer is over the title bar's non-client parts.
    static NC_TRACKING: Cell<bool> = const { Cell::new(false) };
    /// The frosted areas' pixels as they go to the window (L7): kept between frames while the
    /// backdrop shows, so a paint allocates nothing; emptied when it stops.
    static KEYED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    /// A focus change the app has not heard yet: the window was activated before the app
    /// existed, or while it was borrowed. `sync_window` gives it over.
    static FOCUS: Cell<Option<bool>> = const { Cell::new(None) };
    /// The hosted element's window that had the keyboard when the window was deactivated, given
    /// it back on activation as a dialog does (D-057); 0 for none.
    static CHILD_FOCUS: Cell<KeptFocus> = const { Cell::new(KeptFocus(0)) };
    /// The last key down was used, by mdplay or by foobar2000's shortcuts: the character it
    /// types is not a letter of type-to-find.
    static KEY_TAKEN: Cell<bool> = const { Cell::new(false) };
    /// Whether mdplay initialized OLE itself, so only then is it uninitialized: foobar2000's own
    /// call answers S_FALSE and its count is not ours to undo (D-051).
    static OLE_OWNED: Cell<bool> = const { Cell::new(false) };
    /// The names of a drop, read by the drop target and taken by `WM_DROP_FILES` (D-051).
    static PENDING_DROP: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// What `WM_NCHITTEST` answers while mdplay draws the title bar: Windows' own answer for the
/// frame it still has (the sides and the foot), the top edge's resize band of a restored window,
/// then what the app says the point is.
fn custom_hit(default: u32, top: Option<u32>, app: NcHit) -> u32 {
    if default != HTCLIENT {
        return default;
    }
    if let Some(t) = top {
        return t;
    }
    match app {
        NcHit::Client => HTCLIENT,
        NcHit::Caption => HTCAPTION,
        NcHit::MaxButton => HTMAXBUTTON,
    }
}

/// The top edge a restored window is resized by, `band` device pixels deep inside the client
/// area (the caption is no longer the frame's), its ends the corners; none while maximized.
fn top_edge(x: i32, y: i32, w: i32, band: i32, maximized: bool) -> Option<u32> {
    if maximized || y < 0 || y >= band {
        return None;
    }
    Some(if x < band {
        HTTOPLEFT
    } else if x >= w - band {
        HTTOPRIGHT
    } else {
        HTTOP
    })
}

/// The depth of the frame Windows resizes by at this window's DPI.
fn frame_band(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

/// Tells Windows the frame changed (the title bar changed hands): `WM_NCCALCSIZE` runs again.
fn frame_changed(hwnd: HWND) {
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// The client area's top after Windows computed the frame (`computed`) of a window whose top was
/// `top`: the caption leaves the frame, so the client starts where the window does; maximized,
/// Windows has put the window's top `band` above the monitor, and the client starts that far in.
fn client_top(top: i32, maximized: bool, band: i32) -> i32 {
    if maximized { top + band } else { top }
}

/// A maximized client area that fills its monitor hides an auto-hide taskbar for good (Windows
/// takes the window for a full-screen one): a 2 px strip is left on each edge such a taskbar is
/// on (`edges`: left, top, right, bottom), as Windows Terminal does.
fn autohide_inset(mut r: RECT, edges: [bool; 4]) -> RECT {
    const STRIP: i32 = 2;
    if edges[0] {
        r.left += STRIP;
    }
    if edges[1] {
        r.top += STRIP;
    }
    if edges[2] {
        r.right -= STRIP;
    }
    if edges[3] {
        r.bottom -= STRIP;
    }
    r
}

/// The names of a `WM_DROPFILES` or of an OLE drop's `CF_HDROP`: a name that is not valid UTF-16
/// is left out rather than mangled into another path.
///
/// # Safety
/// `hdrop` is the message's or the medium's own handle, not yet released.
unsafe fn drop_names(hdrop: HDROP) -> Vec<String> {
    use windows_sys::Win32::UI::Shell::DragQueryFileW;
    let mut paths = Vec::new();
    unsafe {
        let n = DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0);
        for i in 0..n {
            let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0);
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; len as usize + 1];
            let got = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1) as usize;
            if let Ok(s) = String::from_utf16(&buf[..got.min(len as usize)]) {
                paths.push(s);
            }
        }
    }
    paths
}

/// The files and folders of a `WM_DROPFILES` and the client point they were dropped at.
///
/// # Safety
/// `hdrop` is the message's own handle, not yet passed to `DragFinish`.
unsafe fn read_drop(hdrop: HDROP) -> (Vec<String>, i32, i32) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Shell::DragQueryPoint;
    let mut pt = POINT { x: 0, y: 0 };
    let paths = unsafe {
        let paths = drop_names(hdrop);
        DragQueryPoint(hdrop, &mut pt);
        paths
    };
    (paths, pt.x, pt.y)
}

// ---- the file drag's drop target (D-051) ----

/// What a drop needs of an `IDataObject`'s table: its first six entries, in `IUnknown`'s and
/// `IDataObject`'s order. The entries not called are read as addresses alone.
#[repr(C)]
struct DataObjectVtbl {
    query_interface: usize,
    add_ref: usize,
    release: usize,
    get_data: unsafe extern "system" fn(*mut c_void, *const FORMATETC, *mut STGMEDIUM) -> HRESULT,
    get_data_here: usize,
    query_get_data: unsafe extern "system" fn(*mut c_void, *const FORMATETC) -> HRESULT,
}

/// The `CF_HDROP` format a file drag carries, as a data object is asked for it.
fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT,
        lindex: -1,
        tymed: TYMED_HGLOBAL as u32,
    }
}

/// Whether a drag's data object carries files.
///
/// # Safety
/// `data` is OLE's own `IDataObject` pointer for the calls that pass one.
unsafe fn has_files(data: *mut c_void) -> bool {
    if data.is_null() {
        return false;
    }
    let fmt = hdrop_format();
    let vtbl = unsafe { &*(*(data as *mut *const DataObjectVtbl)) };
    unsafe { (vtbl.query_get_data)(data, &fmt) == S_OK }
}

/// The names a drag's data object carries, read as `WM_DROPFILES`'s are; the medium is released
/// before this returns, so the handle it gave is gone with it.
///
/// # Safety
/// `data` is OLE's own `IDataObject` pointer for the calls that pass one.
unsafe fn data_names(data: *mut c_void) -> Vec<String> {
    if data.is_null() {
        return Vec::new();
    }
    let fmt = hdrop_format();
    let mut med: STGMEDIUM = unsafe { std::mem::zeroed() };
    let vtbl = unsafe { &*(*(data as *mut *const DataObjectVtbl)) };
    if unsafe { (vtbl.get_data)(data, &fmt, &mut med) } != S_OK {
        return Vec::new();
    }
    // A medium that is not a shared handle is no file list: it is given back unanswered, and
    // `u` is never read for it.
    if med.tymed != TYMED_HGLOBAL as u32 {
        unsafe { ReleaseStgMedium(&mut med) };
        return Vec::new();
    }
    let names = unsafe { drop_names(med.u.hGlobal as HDROP) };
    unsafe { ReleaseStgMedium(&mut med) };
    names
}

/// The point of an OLE drag, which is in screen pixels, in the window's own.
fn drag_client_point(hwnd: HWND, pt: POINTL) -> (i32, i32) {
    if hwnd.is_null() {
        return (pt.x, pt.y);
    }
    let mut p = windows_sys::Win32::Foundation::POINT { x: pt.x, y: pt.y };
    // SAFETY: a window of this thread and a point of this stack.
    unsafe { ScreenToClient(hwnd, &mut p) };
    (p.x, p.y)
}

#[cfg(test)]
thread_local! {
    /// The messages a target with no window sent, as (message, wParam, lParam): the tests make no
    /// window, so this is how they see what OLE would have carried to one.
    static SENT: RefCell<Vec<(u32, isize, isize)>> = const { RefCell::new(Vec::new()) };
}

/// Sends the window a message about a file drag. A target with no window (the tests') tells no
/// window, and notes what it would have said.
fn send_drag_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) {
    if hwnd.is_null() {
        #[cfg(test)]
        SENT.with(|s| s.borrow_mut().push((msg, wp as isize, lp)));
        return;
    }
    // SAFETY: a window of this thread; the handler reads the two numbers.
    unsafe { SendMessageW(hwnd, msg, wp, lp) };
}

/// Where a file drag is, in client px, sent to the window so the app (not this) decides. With no
/// window (the tests') the point goes as OLE gave it, there being none to convert it for.
fn send_drag_point(hwnd: HWND, msg: u32, pt: POINTL) {
    if hwnd.is_null() {
        send_drag_message(hwnd, msg, pt.x as isize as WPARAM, pt.y as isize as LPARAM);
        return;
    }
    let (x, y) = drag_client_point(hwnd, pt);
    send_drag_message(hwnd, msg, x as isize as WPARAM, y as isize as LPARAM);
}

/// What a drag over the window may do: Copy only when it carries files, its source offers a copy
/// (`*pdwEffect` says what the source allows) and the app would take the drop. Everything else,
/// including the Look dialog, the palette and Layout Editing Mode, which refuse a drop, is None.
fn drop_effect(files: bool, allowed: u32, blocked: bool) -> u32 {
    if files && allowed & DROPEFFECT_COPY != 0 && !blocked {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT_NONE
    }
}

/// Whether the app would refuse a drop now; with no app there is nothing to drop into.
fn drag_blocked() -> bool {
    // mdplay's own rows on their way out are never dropped back on it as files (D-200).
    drag_out::running() || with_app(|a| a.files_blocked()).unwrap_or(true)
}

/// OLE's drop target for mdplay's window (D-051): the only thing Windows tells a drag over the
/// window before it is dropped. It decides nothing: each call becomes a message to the window, on
/// this thread, so the app's own code (`files_drag_over`, `files_drag_leave`, `files_dropped`)
/// answers with the same insertion point the drop uses. The target remembers which data route
/// (native playlist items or filesystem paths) the source offered at entry.
#[repr(C)]
struct DropTarget {
    vtbl: *const DropTargetVtbl,
    refs: std::sync::atomic::AtomicU32,
    files: std::sync::atomic::AtomicBool,
    native: std::sync::atomic::AtomicBool,
    hwnd: HWND,
}

#[cfg(test)]
thread_local! {
    /// The drop targets made and freed in this thread, as (made, freed): the tests make no window,
    /// so this is how they see the last `Release` free the object.
    static TARGETS: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

#[cfg(test)]
impl Drop for DropTarget {
    fn drop(&mut self) {
        TARGETS.with(|t| {
            let (made, freed) = t.get();
            t.set((made, freed + 1));
        });
    }
}

#[repr(C)]
struct DropTargetVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    drag_enter:
        unsafe extern "system" fn(*mut c_void, *mut c_void, u32, POINTL, *mut u32) -> HRESULT,
    drag_over: unsafe extern "system" fn(*mut c_void, u32, POINTL, *mut u32) -> HRESULT,
    drag_leave: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    drop: unsafe extern "system" fn(*mut c_void, *mut c_void, u32, POINTL, *mut u32) -> HRESULT,
}

/// Runs one of OLE's calls so that no panic reaches ole32 (D-007): a call that would unwind
/// fails instead.
fn guarded<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    let result = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => {
            host::log("mdplay: panic in OLE drag and drop");
            fallback
        }
    };
    finish_deferred_shutdown();
    result
}

/// Whether two identifiers are the same one; `GUID` has none of its own here.
fn same_guid(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe extern "system" fn dt_query_interface(
    me: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    guarded(E_FAIL, || unsafe {
        if out.is_null() {
            return E_POINTER;
        }
        *out = std::ptr::null_mut();
        if iid.is_null() {
            return E_INVALIDARG;
        }
        let id = *iid;
        if same_guid(&id, &IID_IUNKNOWN) || same_guid(&id, &IID_IDROPTARGET) {
            *out = me;
            dt_add_ref(me);
            S_OK
        } else {
            E_NOINTERFACE
        }
    })
}

unsafe extern "system" fn dt_add_ref(me: *mut c_void) -> u32 {
    guarded(1, || unsafe {
        let t = &*(me as *const DropTarget);
        t.refs.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
    })
}

unsafe extern "system" fn dt_release(me: *mut c_void) -> u32 {
    guarded(0, || unsafe {
        let t = &*(me as *const DropTarget);
        let left = t
            .refs
            .fetch_sub(1, std::sync::atomic::Ordering::AcqRel)
            .saturating_sub(1);
        if left == 0 {
            drop(Box::from_raw(me as *mut DropTarget));
        }
        left
    })
}

unsafe extern "system" fn dt_drag_enter(
    me: *mut c_void,
    data: *mut c_void,
    _keys: u32,
    pt: POINTL,
    effect: *mut u32,
) -> HRESULT {
    guarded(E_FAIL, || unsafe {
        let t = &*(me as *const DropTarget);
        let blocked = drag_blocked();
        let native = !blocked && host::pl_drop_native_probe(data);
        let files = !native && has_files(data);
        t.files.store(files, std::sync::atomic::Ordering::Relaxed);
        t.native.store(native, std::sync::atomic::Ordering::Relaxed);
        let allowed = if effect.is_null() {
            DROPEFFECT_NONE
        } else {
            *effect
        };
        let out = drop_effect(files || native, allowed, blocked);
        if !effect.is_null() {
            *effect = out;
        }
        if out != DROPEFFECT_NONE {
            send_drag_point(t.hwnd, WM_DROP_OVER, pt);
        } else {
            // A refusal takes back the marker an earlier moment of the drag showed (the source
            // stopped offering a copy, or the app moved to a state that takes no drop).
            send_drag_message(t.hwnd, WM_DROP_LEAVE, 0, 0);
        }
        S_OK
    })
}

unsafe extern "system" fn dt_drag_over(
    me: *mut c_void,
    _keys: u32,
    pt: POINTL,
    effect: *mut u32,
) -> HRESULT {
    guarded(E_FAIL, || unsafe {
        let t = &*(me as *const DropTarget);
        let files = t.files.load(std::sync::atomic::Ordering::Relaxed);
        let native = t.native.load(std::sync::atomic::Ordering::Relaxed);
        let allowed = if effect.is_null() {
            DROPEFFECT_NONE
        } else {
            *effect
        };
        let out = drop_effect(files || native, allowed, drag_blocked());
        if !effect.is_null() {
            *effect = out;
        }
        if out != DROPEFFECT_NONE {
            send_drag_point(t.hwnd, WM_DROP_OVER, pt);
        } else {
            // As at Enter: a refusal leaves no marker behind.
            send_drag_message(t.hwnd, WM_DROP_LEAVE, 0, 0);
        }
        S_OK
    })
}

unsafe extern "system" fn dt_drag_leave(me: *mut c_void) -> HRESULT {
    guarded(E_FAIL, || unsafe {
        let t = &*(me as *const DropTarget);
        t.files.store(false, std::sync::atomic::Ordering::Relaxed);
        t.native.store(false, std::sync::atomic::Ordering::Relaxed);
        send_drag_message(t.hwnd, WM_DROP_LEAVE, 0, 0);
        S_OK
    })
}

unsafe extern "system" fn dt_drop(
    me: *mut c_void,
    data: *mut c_void,
    _keys: u32,
    pt: POINTL,
    effect: *mut u32,
) -> HRESULT {
    guarded(E_FAIL, || unsafe {
        let t = &*(me as *const DropTarget);
        let files = t.files.swap(false, std::sync::atomic::Ordering::Relaxed);
        let native = t.native.swap(false, std::sync::atomic::Ordering::Relaxed);
        let allowed = if effect.is_null() {
            DROPEFFECT_NONE
        } else {
            *effect
        };
        let out = drop_effect(files || native, allowed, drag_blocked());
        if !effect.is_null() {
            *effect = out;
        }
        if out == DROPEFFECT_NONE {
            DROP_LEFT.set(true);
            // Nothing to add: the marker a drag over the window still shows goes, and the data
            // object is not asked for names it would not be given.
            send_drag_message(t.hwnd, WM_DROP_LEAVE, 0, 0);
            return S_OK;
        }
        if native {
            let (x, y) = drag_client_point(t.hwnd, pt);
            let to = with_app(|a| a.native_drop_at(x, y)).unwrap_or_else(|| {
                DROP_LEFT.set(true);
                None
            });
            let added = to.is_some_and(|to| host::pl_drop_native(data, to));
            if !effect.is_null() && !added {
                *effect = DROPEFFECT_NONE;
            }
            sync_window();
            return S_OK;
        }
        let names = data_names(data);
        if names.is_empty() {
            // Nothing was read (the medium was not a file list, or `GetData` failed): the drop
            // adds nothing, and OLE is told so, whatever Enter and Over promised.
            if !effect.is_null() {
                *effect = DROPEFFECT_NONE;
            }
            send_drag_message(t.hwnd, WM_DROP_LEAVE, 0, 0);
            return S_OK;
        }
        PENDING_DROP.with(|p| *p.borrow_mut() = Some(names));
        send_drag_point(t.hwnd, WM_DROP_FILES, pt);
        S_OK
    })
}

static DROP_TARGET_VTBL: DropTargetVtbl = DropTargetVtbl {
    query_interface: dt_query_interface,
    add_ref: dt_add_ref,
    release: dt_release,
    drag_enter: dt_drag_enter,
    drag_over: dt_drag_over,
    drag_leave: dt_drag_leave,
    drop: dt_drop,
};

/// Whether an `OleInitialize` answer raised this thread's OLE count: S_OK and S_FALSE both did
/// (S_FALSE means it was already initialized here, by foobar2000 or by an earlier mdplay window),
/// and each call that raised it must be balanced by one `OleUninitialize`. Only a failure
/// (`RPC_E_CHANGED_MODE`, say) raised nothing.
fn ole_counted(hr: HRESULT) -> bool {
    hr >= 0
}

/// Initializes OLE for the window, remembering that the count it raised is mdplay's to undo.
/// `init` is `OleInitialize` (a fake in the tests, which must not touch the real OLE state).
fn ole_begin(init: impl FnOnce() -> HRESULT) -> Result<(), HRESULT> {
    let hr = init();
    if ole_counted(hr) {
        OLE_OWNED.set(true);
        Ok(())
    } else {
        host::log(&format!(
            "mdplay: OLE not initialized on this thread (0x{hr:08x}): no marker while files are dragged"
        ));
        Err(hr)
    }
}

/// Hands `target` to OLE for `hwnd`. On success OLE holds a reference of its own and the one made
/// here is given back, so `RevokeDragDrop`'s release is the one that frees the object; on failure
/// the object is freed here. `register` is `RegisterDragDrop` (a fake in the tests, which need no
/// window). Returns whether the window is a drop target now.
fn offer_target(
    register: impl FnOnce(HWND, *mut c_void) -> HRESULT,
    hwnd: HWND,
    target: *mut c_void,
) -> Result<(), HRESULT> {
    let hr = register(hwnd, target);
    if hr < 0 {
        host::log(&format!(
            "mdplay: no file drag target (RegisterDragDrop 0x{hr:08x})"
        ));
        // SAFETY: made here, and OLE did not keep it.
        unsafe { drop(Box::from_raw(target as *mut DropTarget)) };
        return Err(hr);
    }
    // SAFETY: the object is alive, held by OLE from here on.
    unsafe { dt_release(target) };
    Ok(())
}

/// Makes the window OLE's drop target, so a file drag is seen while it is over the window and not
/// only when it is dropped (D-051). Best effort: OLE may not be initializable on this thread, and
/// then a drag shows no marker while `WM_DROPFILES` still adds what is dropped.
fn register_drop_target(hwnd: HWND) -> Result<(), (&'static str, HRESULT)> {
    // SAFETY: OLE's own count for this thread, undone by `destroy`.
    ole_begin(|| unsafe { OleInitialize(std::ptr::null()) }).map_err(|hr| ("OleInitialize", hr))?;
    let target = Box::new(DropTarget {
        vtbl: &DROP_TARGET_VTBL,
        refs: std::sync::atomic::AtomicU32::new(1),
        files: std::sync::atomic::AtomicBool::new(false),
        native: std::sync::atomic::AtomicBool::new(false),
        hwnd,
    });
    let p = Box::into_raw(target) as *mut c_void;
    // SAFETY: a window of this thread; OLE keeps a reference until `RevokeDragDrop`.
    offer_target(|h, t| unsafe { RegisterDragDrop(h, t) }, hwnd, p)
        .map_err(|hr| ("RegisterDragDrop", hr))
}

/// The edges of `hwnd`'s monitor that have an auto-hide taskbar: left, top, right, bottom.
fn autohide_edges(hwnd: HWND) -> [bool; 4] {
    use windows_sys::Win32::UI::Shell::{
        ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, ABM_GETSTATE, ABS_AUTOHIDE,
        APPBARDATA, SHAppBarMessage,
    };
    unsafe {
        let mut d: APPBARDATA = std::mem::zeroed();
        d.cbSize = size_of::<APPBARDATA>() as u32;
        if SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 & ABS_AUTOHIDE == 0 {
            return [false; 4];
        }
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return [false; 4];
        }
        [ABE_LEFT, ABE_TOP, ABE_RIGHT, ABE_BOTTOM].map(|edge| {
            let mut d: APPBARDATA = std::mem::zeroed();
            d.cbSize = size_of::<APPBARDATA>() as u32;
            d.uEdge = edge;
            d.rc = mi.rcMonitor;
            SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut d) != 0
        })
    }
}

/// What a `WM_NCMOUSEMOVE` of hit code `code` is to the app while it draws the title bar: over
/// the caption or the maximize button the pointer is still on mdplay's row, so the app hears the
/// move (the button under it lights); over anything else (the resize band, the frame) the hover
/// goes out, as when the pointer leaves.
fn nc_move_feeds(code: u32) -> bool {
    code == HTCAPTION || code == HTMAXBUTTON
}

/// What a leave (`WM_MOUSELEAVE` or `WM_NCMOUSELEAVE`) really is. Windows sends the client's leave
/// as the pointer moves onto the caption or the maximize button, which are non-client now, and the
/// non-client one as it moves back down: the pointer is still over mdplay's window, and the app
/// is told where (`true`) rather than that it left. `over` says the pointer is over this window,
/// `code` is what that point is (`WM_NCHITTEST`).
fn leave_stays(over: bool, code: u32) -> bool {
    over && (code == HTCLIENT || nc_move_feeds(code))
}

/// The hit only for this HWND, not a child or another window covering it.
fn pointer_hit(hwnd: HWND) -> Option<(POINT, u32)> {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        if hwnd.is_null() || GetCursorPos(&mut pt) == 0 || WindowFromPoint(pt) != hwnd {
            return None;
        }
        let lp = ((pt.y as u16 as u32) << 16 | pt.x as u16 as u32) as i32 as isize;
        Some((pt, SendMessageW(hwnd, WM_NCHITTEST, 0, lp) as u32))
    }
}

/// After a leave: the pointer still over the window's client or title row is a move there (see
/// `leave_stays`), anything else the pointer leaving.
fn after_leave(hwnd: HWND) {
    if !offscreen()
        && let Some((mut pt, code)) = pointer_hit(hwnd)
        && leave_stays(CUSTOM_FRAME.get(), code)
    {
        unsafe { ScreenToClient(hwnd, &mut pt) };
        with_app(|a| a.mouse_move(pt.x, pt.y, false));
    } else {
        with_app(|a| a.mouse_leave());
    }
}

/// The system command a caption button asks for, as Windows' own buttons do (so foobar2000's hook
/// and anything watching `WM_SYSCOMMAND` sees it): maximize is restore while maximized.
fn button_command(b: WinButton, maximized: bool) -> u32 {
    match b {
        WinButton::Min => SC_MINIMIZE,
        WinButton::Max if maximized => SC_RESTORE,
        WinButton::Max => SC_MAXIMIZE,
        WinButton::Close => SC_CLOSE,
    }
}

/// The smallest window for a client area of `min` (device px, from `AdjustWindowRectEx` with the
/// system caption in `framed`): with the title bar drawn by mdplay the client starts at the
/// window's top, so the caption and the top frame are not added.
fn min_track(framed: RECT, custom: bool) -> (i32, i32) {
    let w = framed.right - framed.left;
    if custom {
        (w, framed.bottom)
    } else {
        (w, framed.bottom - framed.top)
    }
}

/// Whether a `WM_CONTEXTMENU` at a client point is the system menu's: the title bar mdplay draws,
/// except over its buttons and titles (`nc` is `nc_hit` there).
fn system_menu_at(nc: Option<NcHit>) -> bool {
    nc.is_some_and(|h| h != NcHit::Client)
}

/// A non-client message's screen point, in client pixels.
fn client_point(hwnd: HWND, lp: LPARAM) -> (i32, i32) {
    let mut pt = windows_sys::Win32::Foundation::POINT {
        x: lo_i16(lp),
        y: hi_i16(lp),
    };
    unsafe { ScreenToClient(hwnd, &mut pt) };
    (pt.x, pt.y)
}

/// Runs `f` on the Alt state and keeps what it changed.
fn alt<R>(f: impl FnOnce(&mut AltKeys) -> R) -> R {
    let mut k = ALT.get();
    let r = f(&mut k);
    ALT.set(k);
    r
}

/// Test mode (MDPLAY_TEST_OFFSCREEN=1): the window is created far off-screen, shown without
/// activation, never takes the foreground and neither reads nor writes the saved placement, so
/// automated runs cannot disturb the person using the machine.
fn offscreen() -> bool {
    #[cfg(test)]
    if crate::test_clipboard::real_windows_enabled() {
        return true;
    }
    static OFFSCREEN: OnceLock<bool> = OnceLock::new();
    cached_offscreen(&OFFSCREEN, || {
        std::env::var_os("MDPLAY_TEST_OFFSCREEN").is_some_and(|v| v != "0" && !v.is_empty())
    })
}

fn cached_offscreen(cache: &OnceLock<bool>, read: impl FnOnce() -> bool) -> bool {
    *cache.get_or_init(read)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn colorref(c: [u8; 3]) -> u32 {
    c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16
}

/// Runs `f` on the app unless it is already borrowed (a re-entrant call from the host).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| {
        a.try_borrow_mut().ok().and_then(|mut g| {
            g.as_mut().map(|app| {
                if CAPTURE_LOST.replace(false) {
                    app.cancel_drag();
                }
                if DROP_LEFT.replace(false) {
                    app.files_drag_leave();
                }
                if SCROLLBAR_CANCEL_PENDING.replace(false) {
                    app.cancel_scrollbar();
                }
                f(app)
            })
        })
    })
}

/// Puts `c` on the window now and remembers it.
fn set_cursor(c: Cursor) {
    let id = match c {
        Cursor::Text => IDC_IBEAM,
        Cursor::Arrow => IDC_ARROW,
        Cursor::SizeWe => IDC_SIZEWE,
        Cursor::SizeNs => IDC_SIZENS,
    };
    LAST_CURSOR.set(c);
    unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), id)) };
}

/// The modifiers held at a mouse message, from its `wParam` (`MK_SHIFT`/`MK_CONTROL`; a mouse
/// message carries no Alt, so it is never set).
fn mouse_mods(wp: WPARAM) -> crate::ui::Mods {
    crate::ui::Mods {
        shift: wp & MK_SHIFT_BIT != 0,
        ctrl: wp & MK_CONTROL_BIT != 0,
        alt: false,
    }
}

/// Keeps the cursor in step with the app. `WM_SETCURSOR` arrives before the `WM_MOUSEMOVE` that
/// changes a hover, so the move that changes it sets the cursor too instead of showing the
/// previous one until the next message. A key can change it even with the pointer elsewhere.
fn sync_cursor(hwnd: HWND) {
    if offscreen() {
        return;
    }
    if let Some(wanted) = with_app(|a| a.cursor())
        && let Some(c) = cursor_change(LAST_CURSOR.get(), wanted, || {
            pointer_hit(hwnd).map(|(_, code)| code)
        })
    {
        set_cursor(c);
    }
}

fn cursor_change(
    current: Cursor,
    wanted: Cursor,
    hit: impl FnOnce() -> Option<u32>,
) -> Option<Cursor> {
    (current != wanted && hit() == Some(HTCLIENT)).then_some(wanted)
}

/// The host's modal file chooser runs without a borrow of the app.
fn look_file(save: bool) {
    let hwnd = HWND_MAIN.get() as HWND;
    if !hwnd.is_null() && unsafe { GetCapture() } == hwnd {
        unsafe { ReleaseCapture() };
    }
    let folder = with_app(|a| a.look_presets_folder()).flatten();
    if save
        && folder
            .as_ref()
            .is_some_and(|folder| std::fs::create_dir_all(folder).is_err())
    {
        with_app(|a| a.preset_error("Could not create the presets folder".into()));
        return;
    }
    let initial = folder.as_deref().filter(|folder| folder.is_dir());
    let Some(path) = host::look_file_dialog(save, initial) else {
        return;
    };
    let path = std::path::Path::new(&path);
    with_app(|a| {
        if a.look_dialog_open() && a.look_presets_folder() == folder {
            if save {
                a.save_look_path(path);
            } else {
                a.open_look_path(path);
            }
        }
    });
}

fn open_look_presets_folder() {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let Some(folder) = with_app(|a| a.look_presets_folder())
        .flatten()
        .filter(|p| p.is_dir())
    else {
        host::log("Save a preset to create the presets folder.");
        return;
    };
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the path is NUL terminated and kept alive during the call.
    let result = unsafe {
        ShellExecuteW(
            HWND_MAIN.get() as HWND,
            std::ptr::null(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        host::log("Could not open the presets folder.");
    }
}

/// A layout file imported or exported (D-070): Windows' common item dialog is modal and runs a
/// message loop, so it is shown with no borrow of the app and with the mouse released. What fails
/// is said in Layout Editing Mode's banner; the layout is left as it was.
fn layout_file(save: bool) {
    let hwnd = HWND_MAIN.get() as HWND;
    if !hwnd.is_null() && unsafe { GetCapture() } == hwnd {
        unsafe { ReleaseCapture() };
    }
    let path = match host::layout_file_dialog(save) {
        Ok(Some(path)) => path,
        Ok(None) => return,
        Err(()) => {
            with_app(|a| a.layout_dialog_failed(save));
            return;
        }
    };
    let path = std::path::PathBuf::from(path);
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if save {
        // The window went while the dialog was up: nothing is written over the file.
        let Some(text) = with_app(|a| a.export_layout_text()) else {
            return;
        };
        let note = match std::fs::write(&path, text) {
            Ok(()) => format!("The layout was exported to {file}."),
            Err(_) => format!("The layout could not be written to {file}: nothing was saved."),
        };
        with_app(|a| a.note(&note));
    } else {
        match crate::layout::read_file(&path) {
            Some(text) => {
                with_app(|a| a.import_layout(&text));
            }
            None => {
                with_app(|a| a.layout_file_unreadable(&file));
            }
        }
    }
    with_app(|a| a.dirty = true);
}

/// Runs the host calls the UI queued, outside any borrow of the app, then refreshes.
fn run_actions() {
    loop {
        let actions = with_app(|a| std::mem::take(&mut a.pending)).unwrap_or_default();
        if actions.is_empty() {
            break;
        }
        for act in actions {
            match act {
                Action::Pb(c) => host::pb_command(c),
                Action::Seek(t) => host::pb_seek(t),
                Action::Volume(v) => host::volume_set(v),
                Action::Order(i) => host::order_set(i),
                Action::Cmd(c) => host::cmd(c),
                Action::PlSelect(i) => host::pl_select(i),
                Action::PlRange(f, n, i) => host::pl_select_range(f, n, i),
                Action::PlPlay(i) => host::pl_play(i),
                Action::PlCtxSelect(f, n) => host::pl_context_select(f, n),
                Action::PlMove(to) => {
                    host::pl_move_selection(to);
                }
                Action::PlAdd(paths, to) => {
                    host::pl_add_paths(&paths, to);
                }
                Action::PlSelectMod(..)
                | Action::PlRemove(_)
                | Action::PlCopy(_)
                | Action::PlPaste
                | Action::PlUndo(_) => {
                    // The host call runs with the app unborrowed: its events come from inside it.
                    if let Some((kind, answer)) = crate::ui::run_edit(&act) {
                        with_app(|a| a.edit_done(kind, answer));
                    }
                }
                Action::TrackCommand(row, cmd) => {
                    if host::track_command(row, cmd) {
                        with_app(|a| {
                            a.event(
                                if cmd < 6 {
                                    host::EV_PLAYLIST
                                } else {
                                    host::EV_TRACK_INFO
                                },
                                host::EV_PLAYLIST_INFO,
                            )
                        });
                    }
                }
                Action::Article(url) => {
                    if crate::network::allowed(&url, &["wikipedia.org"]) {
                        let path: Vec<_> = url.encode_utf16().chain([0]).collect();
                        unsafe {
                            windows_sys::Win32::UI::Shell::ShellExecuteW(
                                HWND_MAIN.get() as HWND,
                                std::ptr::null(),
                                path.as_ptr(),
                                std::ptr::null(),
                                std::ptr::null(),
                                SW_SHOWNORMAL,
                            );
                        }
                    }
                }
                Action::PlFieldCommit(value) => {
                    let answer = host::pl_field_commit(&value);
                    with_app(|a| a.tag_write_done(answer));
                }
                Action::PlSort(col, desc) => {
                    // The order is `run_sort`'s, the one the tests run too (D-058).
                    let script = with_app(|a| a.sort_script(col)).flatten();
                    let answer = crate::ui::run_sort(
                        script.as_deref(),
                        desc,
                        deliver_latched,
                        host::pl_sort,
                    );
                    with_app(|a| a.sort_done(col, desc, answer));
                }
                Action::PlsActivate(i) => host::pls_activate(i),
                Action::PlsCreate(at) => {
                    host::pls_create(at);
                }
                Action::PlsRename(i, name) => {
                    host::pls_rename(i, &name);
                }
                Action::PlsRemove(i) => {
                    host::pls_remove(i);
                }
                Action::PlsMove(from, to) => {
                    host::pls_move(from, to);
                }
                Action::PlsSend(i) => {
                    host::pls_send(i);
                }
                Action::PlsMenu(ask) => {
                    // As CtxOpen: latched events first, then the build, with the app unborrowed
                    // (the contents menu runs other components' code, D-080). Nothing is built
                    // for a playlist foobar2000 no longer has at that index.
                    deliver_latched();
                    if let Some(data) = host::pls_menu_read_for(ask.named()) {
                        let generation = data.contents.as_ref().map_or(0, |c| c.0);
                        if !with_app(|a| a.show_pls_menu(&ask, data)).unwrap_or(false)
                            && generation != 0
                        {
                            host::ctx_close(generation);
                        }
                    }
                }
                // foobar2000's dialogs and a lock's own interface: modal, so mdplay lets go of the
                // mouse first, as before any third-party command.
                Action::PlsSave(_)
                | Action::PlsSaveAll
                | Action::PlsLoad
                | Action::PlsLockShow(_) => {
                    let hwnd = HWND_MAIN.get() as HWND;
                    if !hwnd.is_null() && unsafe { GetCapture() } == hwnd {
                        unsafe { ReleaseCapture() };
                    }
                    match act {
                        Action::PlsSave(i) => {
                            host::pls_save(i);
                        }
                        Action::PlsSaveAll => {
                            host::pls_save_all();
                        }
                        Action::PlsLoad => {
                            host::pls_load();
                        }
                        Action::PlsLockShow(i) => {
                            host::pls_lock_show(i);
                        }
                        _ => {}
                    }
                }
                Action::PlsRestore(id) => {
                    host::pls_restore(id);
                }
                Action::PlsRecycledClear => host::pls_recycled_clear(),
                Action::ShowNowPlaying => {
                    // A drag, a rename or Layout Editing Mode holds the view: no playlist is
                    // switched under the user's hands and nothing is shown (D-050).
                    if with_app(|a| a.view_held()).unwrap_or(false) {
                        continue;
                    }
                    // The playlist that plays becomes the active one (D-050), its events are
                    // delivered, and then its playing row is brought into view.
                    let (_, active, playing) = host::pls_read();
                    if let Some(p) = playing
                        && active != Some(p)
                    {
                        host::pls_activate(p);
                        deliver_latched();
                        with_app(|a| a.refresh());
                    }
                    with_app(|a| a.show_playing_row());
                }
                Action::CtxOpen {
                    x,
                    y,
                    full,
                    keyboard,
                } => {
                    // A selection change latched while the app was borrowed is delivered first:
                    // sync_window would otherwise deliver it after the menu opened and close it.
                    deliver_latched();
                    if let Some((generation, rows)) = host::ctx_build(full)
                        // Read with the app free: the clipboard can pump sent messages, which
                        // reach the window procedure (D-087).
                        && let can_paste = host::pl_can_paste()
                        && !with_app(|a| {
                            a.show_context_menu(
                                generation,
                                crate::ui::with_own_rows(rows, can_paste),
                                x,
                                y,
                                keyboard,
                            )
                        })
                        .unwrap_or(false)
                    {
                        host::ctx_close(generation);
                    }
                }
                Action::CtxRun { generation, id } => {
                    // No third-party code runs while mdplay holds the mouse.
                    let hwnd = HWND_MAIN.get() as HWND;
                    if !hwnd.is_null() && unsafe { GetCapture() } == hwnd {
                        unsafe { ReleaseCapture() };
                    }
                    host::ctx_run(generation, id);
                }
                Action::CtxClose(generation) => host::ctx_close(generation),
                // A second request while one is open would release its menus for nothing.
                Action::PaletteOpen if !with_app(|a| a.palette_open()).unwrap_or(true) => {
                    deliver_latched();
                    // The reduced menus, as foobar2000 shows them without Shift: the key that
                    // opens the palette holds Shift, which must not ask for the full ones.
                    if let Some((generation, rows)) = host::mm_build_all(false)
                        && !with_app(|a| a.show_palette(generation, rows)).unwrap_or(false)
                    {
                        host::ctx_close(generation);
                    }
                }
                Action::PaletteOpen => {}
                Action::BarOpen { menu, keyboard } => {
                    // As for the playlist's menu: a latched event is delivered before it opens.
                    deliver_latched();
                    // Shift held as it opens asks for the full menu, as foobar2000's own does.
                    let full = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                    let shown = host::mm_build(menu, full).is_some_and(|(generation, rows)| {
                        let shown = with_app(|a| a.show_bar_menu(menu, generation, rows, keyboard))
                            .unwrap_or(false);
                        if !shown {
                            host::ctx_close(generation);
                        }
                        shown
                    });
                    if !shown {
                        with_app(|a| a.bar_open_failed(menu, keyboard));
                    }
                }
                Action::Caption { dark, bar, text } => {
                    let hwnd = HWND_MAIN.get() as HWND;
                    if !hwnd.is_null() {
                        set_caption(hwnd, dark, bar, text);
                    }
                }
                Action::Window(b) => {
                    let hwnd = HWND_MAIN.get() as HWND;
                    if !hwnd.is_null() {
                        unsafe {
                            let cmd = button_command(b, IsZoomed(hwnd) != 0);
                            PostMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0);
                        }
                    }
                }
                Action::LookFile(save) => look_file(save),
                Action::LookPresetsFolder => open_look_presets_folder(),
                Action::LayoutFile(save) => layout_file(save),
                Action::ArtView(v) => {
                    // foobar2000's viewer window opens: mdplay lets go of the mouse first (D-120).
                    let hwnd = HWND_MAIN.get() as HWND;
                    if !hwnd.is_null() && unsafe { GetCapture() } == hwnd {
                        unsafe { ReleaseCapture() };
                    }
                    v.open();
                }
                Action::Frame(on) => {
                    CUSTOM_FRAME.set(on);
                    let hwnd = HWND_MAIN.get() as HWND;
                    if !hwnd.is_null() {
                        frame_changed(hwnd);
                    }
                }
            }
        }
        with_app(|a| a.refresh());
    }
    sync_window();
}

/// Runs the timer only while it has something to move: a track playing, not paused, in a window
/// that is visible and not minimized (`wants_tick`). Stopped, paused or minimized, nothing wakes
/// the process; foobar2000's callbacks bring every other change. Starting it re-reads the state,
/// which went stale while the timer was off.
fn sync_timer() {
    let hwnd = HWND_MAIN.get();
    if hwnd == 0 {
        return;
    }
    let Some(play) = with_app(|a| a.play_state()) else {
        return;
    };
    let want = wants_tick(play, is_visible());
    if want == TIMER_ON.get() {
        return;
    }
    TIMER_ON.set(want);
    if want {
        set_timer(hwnd as HWND, TIMER_ID, TIMER_MS);
        with_app(|a| a.refresh());
    } else {
        unsafe { KillTimer(hwnd as HWND, TIMER_ID) };
    }
}

/// The event kinds that are latched, in the order they are delivered: the playlist first, since
/// it re-reads everything the others do.
/// The latch's bits, one per entry of `LATCHED`, in `PENDING_EVENTS`.
type LatchBits = u16;
const _: () = assert!(LATCHED.len() <= LatchBits::BITS as usize);

const LATCHED: [(i32, f64); 13] = [
    (host::EV_PLAYLIST, 0.0),
    (host::EV_PLAYLIST, host::EV_PLAYLIST_INFO),
    (host::EV_GROUPS, 0.0),
    (host::EV_SELECTION, 0.0),
    // Keep both callbacks if they arrived: the selection change can end a drag, then the focus
    // change has the final say on the anchor, regardless of the order they were latched in.
    (host::EV_SELECTION, host::EV_SELECTION_FOCUS),
    (host::EV_ART, 0.0),
    (host::EV_ART, host::EV_ART_RETRYABLE),
    // The playlists are read again only after their event (D-037).
    (host::EV_PLAYLISTS, 0.0),
    (host::EV_STATUS_TOTAL, 0.0),
    (host::EV_STATUS_FLAGS, 0.0),
    (host::EV_READY, 0.0),
    (host::EV_LYRICS, 0.0),
    // The queue's marks are read again only after its event (D-085).
    (host::EV_QUEUE, 0.0),
];

/// Remembers an event the app could not take now. Metadata and focus each have their own slot.
/// Kinds outside `LATCHED` only ask for a re-read, which the next refresh does anyway.
fn latch(kind: i32, value: f64) {
    let value = match kind {
        host::EV_PLAYLIST if value == host::EV_PLAYLIST_INFO => value,
        host::EV_SELECTION if value == host::EV_SELECTION_FOCUS => value,
        host::EV_ART if value == host::EV_ART_RETRYABLE => value,
        _ => 0.0,
    };
    if let Some(k) = LATCHED.iter().position(|l| *l == (kind, value)) {
        PENDING_EVENTS.set(PENDING_EVENTS.get() | 1 << k);
    }
}

/// The latched events, each once, in `LATCHED` order; the latch is empty afterwards.
fn take_latched() -> Vec<(i32, f64)> {
    let bits = PENDING_EVENTS.replace(0);
    let mut playlist_delivered = false;
    LATCHED
        .iter()
        .enumerate()
        .filter_map(|(k, &event)| {
            if bits & 1 << k == 0 || (event.0 == host::EV_PLAYLIST && playlist_delivered) {
                return None;
            }
            // The structural playlist event comes first and subsumes metadata.
            playlist_delivered |= event.0 == host::EV_PLAYLIST;
            Some(event)
        })
        .collect()
}

/// Who took a key that no popup of mdplay's used.
#[derive(Debug, PartialEq, Eq)]
enum Passed {
    /// A dialog holds the keyboard (the Look dialog, the command palette): what it passed on is
    /// the system's (Alt+F4, F10), never foobar2000's shortcuts, which wait until it closes.
    System,
    /// One of foobar2000's keyboard shortcuts.
    Shortcut,
    /// mdplay's own, a key foobar2000's shortcuts left alone (Ctrl+Shift+P, D-038): its actions
    /// are queued.
    Own,
    /// Nobody.
    Nobody,
}

/// Where a key no popup used goes, in order: nowhere while a dialog holds the keyboard, then
/// foobar2000's shortcuts, then mdplay's own.
fn pass_key(dialog: bool, vk: u32, mods: crate::ui::Mods) -> Passed {
    if dialog {
        return Passed::System;
    }
    if host::key(vk) {
        return Passed::Shortcut;
    }
    if with_app(|a| a.key_unclaimed(vk, mods)).unwrap_or(false) {
        // Held, its repeats would reach what it opened (and Ctrl+Shift+P closes the palette).
        // Only then: a held Delete or Ctrl+Z repeats as Default UI's list does (D-085).
        if with_app(opened_a_popup).unwrap_or(false) {
            SWALLOW.set(Some(vk));
        }
        return Passed::Own;
    }
    Passed::Nobody
}

/// Whether a key of mdplay's own opened something its repeats would reach: the palette, asked for
/// or open, or another popup.
fn opened_a_popup(a: &mut App) -> bool {
    a.palette_open() || a.popup_open() || a.pending.iter().any(|x| matches!(x, Action::PaletteOpen))
}

/// Delivers the events that arrived while the app was borrowed; still borrowed (or no app),
/// they stay latched for the next turn.
fn deliver_latched() {
    deliver_latched_with(App::event);
}

fn deliver_latched_with(mut dispatch: impl FnMut(&mut App, i32, f64)) {
    let events = take_latched();
    if !events.is_empty()
        && with_app(|a| {
            for &(kind, value) in &events {
                dispatch(a, kind, value);
            }
        })
        .is_none()
    {
        for (kind, value) in events {
            latch(kind, value);
        }
    }
}

/// The submenu wait the dwell timer is armed for: the look's delay, never under `SetTimer`'s
/// least; the look's default when the app could not be asked (a handler already has it).
fn dwell_ms(look: Option<u32>) -> u32 {
    look.unwrap_or(crate::look::DEFAULT_SUBMENU_DELAY)
        .max(MENU_DELAY_MIN)
}

/// How long until a frame due at `at`, as a timer's milliseconds: at least 1 (a frame already
/// late comes at once), and at most a second (a far deadline is asked again by the frame).
fn frame_delay(now: Instant, at: Instant) -> u32 {
    at.saturating_duration_since(now).as_millis().clamp(1, 1000) as u32
}

/// Where the next frame comes from: the frame clock for one due soon, a one-shot timer for a
/// later one, nothing when nothing moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FrameSource {
    Clock,
    Timer(u32),
    Nothing,
}

fn frame_source(now: Instant, next: Option<Instant>) -> FrameSource {
    match next {
        Some(at) if at.saturating_duration_since(now) <= CLOCK_WITHIN => FrameSource::Clock,
        Some(at) => FrameSource::Timer(frame_delay(now, at)),
        None => FrameSource::Nothing,
    }
}

/// The frame asked for, when it is still to come at `now`: a frame that came and changed nothing
/// does not ask again for one already past, which would wake the clock for nothing until the next
/// paint (D-011).
fn still_to_come(now: Instant, next: Option<Instant>) -> Option<Instant> {
    next.filter(|at| *at > now)
}

/// After a frame: a paint on its way asks for the next frame. A frame that painted nothing (the
/// spectrum read the same silence) waits for the next frame the app now asks for, by the clock or
/// a timer; one already past is not waited for again. A window that does not show (minimized,
/// hidden) asks for none, as it is not painted. With the app busy the window is painted once it
/// is free, which asks again.
fn after_frame(hwnd: HWND) {
    if unsafe { GetUpdateRect(hwnd, std::ptr::null_mut(), 0) } == 0 {
        let Some(next) = with_app(|a| a.next_frame()) else {
            PAINT_MISSED.set(true);
            return;
        };
        sync_frame(hwnd, frame_wanted(is_visible(), Instant::now(), next));
    }
}

/// The frame a frame that painted nothing waits for: the next still to come, while the window
/// shows.
fn frame_wanted(shows: bool, now: Instant, next: Option<Instant>) -> Option<Instant> {
    still_to_come(now, next).filter(|_| shows)
}

/// The frame clock's next frame, or none.
fn clock_due(at: Option<Instant>) {
    CLOCK.with(|c| {
        if let Some(c) = c.borrow().as_ref() {
            c.set_due(at);
        }
    });
}

fn clock_works() -> bool {
    CLOCK.with(|c| c.borrow().as_ref().is_some_and(|c| c.works()))
}

/// Arms the frame clock or timer for the next frame, or stops both when nothing moves. Called
/// after each paint, so a window that is not painted (hidden, minimized) asks for no frames.
fn sync_frame(hwnd: HWND, next: Option<Instant>) {
    let now = Instant::now();
    let source = match frame_source(now, next) {
        // No clock thread: the timer, at its 15.6 ms tick, rather than no frame.
        FrameSource::Clock if !clock_works() => {
            FrameSource::Timer(next.map_or(1, |at| frame_delay(now, at)))
        }
        s => s,
    };
    clock_due(next.filter(|_| source == FrameSource::Clock));
    match source {
        FrameSource::Timer(ms) => {
            set_timer(hwnd, ANIM_ID, ms);
        }
        FrameSource::Clock | FrameSource::Nothing => unsafe {
            KillTimer(hwnd, ANIM_ID);
        },
    }
}

/// DWM's composition rate and its last vertical blank as an `Instant` with the period (D-148);
/// None where DWM cannot say (Wine).
fn dwm_timing() -> Option<(f64, Option<(Instant, Duration)>)> {
    use windows_sys::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
    use windows_sys::Win32::System::Performance::{
        QueryPerformanceCounter, QueryPerformanceFrequency,
    };
    let mut info: DWM_TIMING_INFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<DWM_TIMING_INFO>() as u32;
    if unsafe { DwmGetCompositionTimingInfo(std::ptr::null_mut(), &mut info) } < 0 {
        return None;
    }
    let r = info.rateRefresh;
    if r.uiDenominator == 0 {
        return None;
    }
    let hz = f64::from(r.uiNumerator) / f64::from(r.uiDenominator);
    let (mut now, mut freq) = (0i64, 0i64);
    let now_i = Instant::now();
    let ok = unsafe {
        QueryPerformanceCounter(&mut now) != 0 && QueryPerformanceFrequency(&mut freq) != 0
    };
    let grid = (ok && freq > 0 && info.qpcRefreshPeriod > 0 && info.qpcVBlank > 0).then(|| {
        let ago = (now - info.qpcVBlank as i64).max(0) as f64 / freq as f64;
        let period = info.qpcRefreshPeriod as f64 / freq as f64;
        let at = now_i
            .checked_sub(Duration::from_secs_f64(ago))
            .unwrap_or(now_i);
        (at, Duration::from_secs_f64(period))
    });
    Some((hz, grid))
}

/// The refresh rate of the monitor the window is on, from its display mode (whole Hz); None
/// where it cannot be read.
fn monitor_hz(mon: HMONITOR) -> (Option<f64>, bool) {
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsExW, GetMonitorInfoW, MONITORINFO,
        MONITORINFOEXW,
    };
    unsafe {
        if mon.is_null() {
            return (None, false);
        }
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(mon, (&mut mi as *mut MONITORINFOEXW).cast::<MONITORINFO>()) == 0 {
            return (None, false);
        }
        let primary = mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
        let mut dm: DEVMODEW = std::mem::zeroed();
        dm.dmSize = size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsExW(mi.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm, 0) == 0 {
            return (None, primary);
        }
        let hz = dm.dmDisplayFrequency;
        // 0 and 1 mean the hardware's default: not a rate.
        ((hz > 1).then_some(f64::from(hz)), primary)
    }
}

/// The monitor mode supplies the frequency. DWM supplies the primary monitor's timing
/// when the rates agree. Other displays can have a different blank phase even at the same Hz.
fn frame_timing(
    monitor: Option<f64>,
    primary: bool,
    dwm: Option<(f64, Option<(Instant, Duration)>)>,
) -> (Option<f64>, Option<(Instant, Duration)>) {
    if !primary {
        return (monitor, None);
    }
    match (monitor, dwm) {
        (Some(m), Some((d, grid))) if (m - d).abs() < 1.5 => (Some(d), grid),
        (Some(m), _) => (Some(m), None),
        (None, Some((d, grid))) => (Some(d), grid),
        (None, None) => (None, None),
    }
}

/// The frame clock and the animator take the rate of the monitor the window is on (at least 60
/// a second), the visualizer its blanks.
fn sync_period(hwnd: HWND) {
    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let (monitor, primary) = monitor_hz(mon);
    let running = with_app(|a| a.vis_clock_running()).unwrap_or(false);
    let dwm = if primary && running {
        dwm_timing()
    } else {
        None
    };
    let (hz, grid) = frame_timing(monitor, primary, dwm);
    FRAME_MONITOR.set(mon);
    let period = crate::frameclock::period(hz);
    CLOCK.with(|c| {
        if let Some(c) = c.borrow().as_ref() {
            c.set_period(period);
        }
    });
    with_app(|a| {
        a.set_frame_period(period);
        a.set_vis_grid(grid);
    });
    GRID_AT.set(running.then(Instant::now));
}

thread_local! {
    /// When the blanks were last read: they are read again every few seconds while frames run,
    /// as DWM's and the clock's periods drift apart.
    static FRAME_MONITOR: Cell<HMONITOR> = const { Cell::new(std::ptr::null_mut()) };
    static GRID_AT: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Reads the blanks again when they were read more than 5 s ago.
fn refresh_grid(hwnd: HWND) {
    if grid_due(
        GRID_AT.get(),
        with_app(|a| a.vis_clock_running()).unwrap_or(false),
        Instant::now(),
    ) {
        sync_period(hwnd);
    }
}

fn grid_due(last: Option<Instant>, running: bool, now: Instant) -> bool {
    running && last.is_none_or(|t| now.saturating_duration_since(t) > Duration::from_secs(5))
}

/// Starts the frame clock for a window: its frames are `WM_FRAME` posted to it.
fn start_clock(hwnd: HWND) {
    let target = hwnd as isize;
    let post = Box::new(move || unsafe { PostMessageW(target as HWND, WM_FRAME, 0, 0) != 0 });
    let clock = crate::frameclock::FrameClock::new(crate::frameclock::period(None), post);
    CLOCK.with(|c| *c.borrow_mut() = Some(clock));
    sync_period(hwnd);
}

/// The frame clock goes with the window: its thread is stopped and waited for.
fn stop_clock() {
    let clock = CLOCK.with(|c| c.borrow_mut().take());
    drop(clock);
}

/// Keeps the submenu-hover timer in step with the app: armed for a row the pointer rests on, and
/// killed when that row is no longer the one. `SetTimer` with the same id restarts it, so a new row
/// always gets the full delay.
fn sync_dwell() {
    let hwnd = HWND_MAIN.get();
    if hwnd == 0 {
        return;
    }
    let want = with_app(|a| a.dwell_key()).flatten();
    match dwell_change(DWELL_ARMED.get(), want) {
        DwellOp::Keep => {}
        DwellOp::Arm => {
            DWELL_ARMED.set(want);
            // The look's submenu delay (L4, D-024: 200 ms), not Windows' own 400.
            set_timer(
                hwnd as HWND,
                DWELL_ID,
                dwell_ms(with_app(|a| a.submenu_delay_ms())),
            );
        }
        DwellOp::Kill => {
            DWELL_ARMED.set(None);
            unsafe { KillTimer(hwnd as HWND, DWELL_ID) };
        }
    }
}

/// Applies the app's title and repaints when it changed.
fn sync_window() {
    let hwnd = HWND_MAIN.get();
    deliver_window_changes(hwnd as HWND);
    if hwnd == 0 {
        return;
    }
    deliver_latched();
    // A request to show what plays that arrived while the app was borrowed is applied now; the
    // action it queues runs just below, in this same turn (D-050).
    apply_show_now();
    // Something queued outside any handler (a latched event, a resize, a mouse leave) may need the
    // host now, and a close must not wait for the next input message: no queued action waits
    // (D-020). `run_actions` ends here again, and finds nothing pending.
    if with_app(|a| a.release_menu_dialog(is_visible()) || !a.pending.is_empty()).unwrap_or(false) {
        run_actions();
        return;
    }
    sync_timer();
    // A status override that arrived while the app was borrowed is applied now.
    if let Some(p) = PENDING_STATUS.with(|p| p.borrow_mut().take())
        && with_app(|a| a.set_status_override(p.clone())).is_none()
    {
        PENDING_STATUS.with(|q| *q.borrow_mut() = Some(p));
    }
    // The backdrop behind the bars follows the look and the focus (L7): one comparison while
    // it is Off.
    deliver_focus();
    // Activation (used by frost) is not keyboard focus: a hosted child can own the latter.
    if let Some(disarm) = with_app(|a| {
        let keyboard = a.text_fields_open()
            && !offscreen()
            && is_visible()
            && unsafe { GetFocus() == hwnd as HWND };
        a.set_caret_window(keyboard).then(|| a.next_frame())
    })
    .flatten()
    {
        sync_frame(hwnd as HWND, disarm.filter(|_| is_visible()));
    }
    with_app(|a| a.sync_frost(&mut mdshared_ui::frost::WindowSystem(Some(hwnd))));
    // The notification area icon up or down, its tooltip and menu as they now are (D-110).
    if let Some(look) = with_app(|a| a.window_look()) {
        WINDOW_LOOK.set(look);
    }
    notify_icon::sync(hwnd as HWND);
    thumb_buttons::sync(hwnd as HWND);
    // A host call above may have pumped another Windows change while the app was borrowed.
    deliver_window_changes(hwnd as HWND);
    // Borrowed (re-entrant call): leave the title and repaint to the next sync.
    let Some((wants, title)) = with_app(|a| (a.wants_paint(), a.title.clone())) else {
        return;
    };
    if PAINT_MISSED.take() {
        unsafe { InvalidateRect(hwnd as HWND, std::ptr::null(), 0) };
    }
    let changed = LAST_TITLE.with(|t| {
        let mut t = t.borrow_mut();
        if *t != title {
            *t = title.clone();
            true
        } else {
            false
        }
    });
    if changed {
        let w = wide(&title);
        unsafe { SetWindowTextW(hwnd as HWND, w.as_ptr()) };
    }
    if wants {
        // What the frame changed is known once it is drawn (D-263): one pixel asks for the paint.
        // RDW_INTERNALPAINT, which marks none, brought no WM_PAINT in foobar2000.
        ASKED.set(true);
        unsafe { InvalidateRect(hwnd as HWND, &ASK, 0) };
    }
    sync_dwell();
    sync_tip();
    sync_scrollbar(hwnd as HWND);
}

/// The system's hover time (the Mouse control panel's, `SPI_GETMOUSEHOVERTIME`), which a
/// tooltip waits before it shows; Windows' default, 400 ms, where it cannot be read.
fn hover_ms() -> u32 {
    let mut ms: u32 = 0;
    // SAFETY: the parameter is a UINT the call writes.
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETMOUSEHOVERTIME, 0, (&mut ms as *mut u32).cast(), 0) };
    if ok != 0 && ms > 0 { ms } else { 400 }
}

/// Milliseconds until a one-shot deadline, at least 1.
fn deadline_ms(now: Instant, at: Instant) -> u32 {
    at.saturating_duration_since(now)
        .as_millis()
        .clamp(1, u32::MAX as u128) as u32
}

/// Keeps the tooltip timer in step with the app (D-064): armed for the time a tip waits to show,
/// moved when the wait starts again (the pointer moved on its control), killed when nothing
/// waits. A tip that shows, and a pointer at rest over nothing with a tip, arm nothing.
fn sync_tip() {
    let hwnd = HWND_MAIN.get();
    if hwnd == 0 {
        return;
    }
    let Some(want) = with_app(|a| a.tip_deadline()) else {
        return;
    };
    sync_deadline(hwnd as HWND, TIP_ID, &TIP_ARMED, want);
}

fn kill_deadline_timer(hwnd: HWND, id: usize) {
    #[cfg(test)]
    use test_kill_timer as KillTimer;
    unsafe { KillTimer(hwnd, id) };
}

#[cfg(test)]
unsafe fn test_kill_timer(hwnd: HWND, id: usize) -> i32 {
    if hwnd.is_null() {
        return TEST_WINDOW_TIMERS.with(|timers| {
            let mut timers = timers.borrow_mut();
            let existed = timers.contains(&id);
            timers.retain(|&timer| timer != id);
            i32::from(existed)
        });
    }
    unsafe { KillTimer(hwnd, id) }
}

fn sync_deadline(
    hwnd: HWND,
    id: usize,
    armed: &'static std::thread::LocalKey<Cell<Option<Instant>>>,
    want: Option<Instant>,
) {
    match deadline_change(armed.get(), want) {
        DeadlineOp::Keep => {}
        DeadlineOp::Arm(at) => {
            if set_timer(hwnd, id, deadline_ms(Instant::now(), at)) {
                armed.set(Some(at));
            } else {
                armed.set(None);
                kill_deadline_timer(hwnd, id);
            }
        }
        DeadlineOp::Kill => {
            armed.set(None);
            kill_deadline_timer(hwnd, id);
        }
    }
}

fn sync_scrollbar(hwnd: HWND) {
    let Some(want) = with_app(|a| a.scrollbar_deadline()) else {
        return;
    };
    sync_deadline(hwnd, SCROLLBAR_ID, &SCROLLBAR_ARMED, want);
}

fn scrollbar_elapsed(hwnd: HWND, now: Instant) {
    if SCROLLBAR_ARMED.get().is_some() && with_app(|a| a.scrollbar_tick(now)).is_some() {
        SCROLLBAR_ARMED.set(None);
        kill_deadline_timer(hwnd, SCROLLBAR_ID);
        sync_window();
    }
}

/// What a one-shot deadline timer needs: nothing when it is armed for the time wanted (or none is armed
/// and none wanted), armed (again: `SetTimer` with the same id restarts it) for a new time, killed
/// when nothing waits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DeadlineOp {
    Keep,
    Arm(Instant),
    Kill,
}

fn deadline_change(armed: Option<Instant>, want: Option<Instant>) -> DeadlineOp {
    match (armed, want) {
        (a, w) if a == w => DeadlineOp::Keep,
        (_, Some(at)) => DeadlineOp::Arm(at),
        (Some(_), None) => DeadlineOp::Kill,
        (None, None) => DeadlineOp::Keep,
    }
}

/// A typed character: a popup's, the menu bar's or the Look dialog's first; when nothing took
/// it and its key was nobody's (`KEY_TAKEN`), type-to-find's. True when it was used.
fn typed(ch: char) -> bool {
    with_app(|a| a.char_in(ch)).unwrap_or(false)
        || (!KEY_TAKEN.get() && with_app(|a| a.find_char(ch)).unwrap_or(false))
}

/// Hands a focus change waiting in `FOCUS` to the app; kept for the next sync while the app is
/// borrowed (a re-entrant call) or not made yet.
fn deliver_focus() {
    if let Some(on) = FOCUS.get()
        && with_app(|a| a.focus_changed(on)).is_some()
    {
        FOCUS.set(None);
    }
}

fn scale_of(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    (if dpi == 0 { 96 } else { dpi }) as f32 / 96.0
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut r) };
    (
        (r.right - r.left).max(1) as u32,
        (r.bottom - r.top).max(1) as u32,
    )
}

#[derive(Clone, Copy, PartialEq)]
struct WindowChanges {
    extent: Option<(u32, u32, f32)>,
    dpi: Option<f32>,
    maximized: Option<bool>,
    settings: bool,
    colorization: Option<Rgb>,
}

impl WindowChanges {
    const EMPTY: Self = Self {
        extent: None,
        dpi: None,
        maximized: None,
        settings: false,
        colorization: None,
    };
}

fn latch_window_change(change: impl FnOnce(&mut WindowChanges)) {
    let mut pending = PENDING_WINDOW.get();
    change(&mut pending);
    PENDING_WINDOW.set(pending);
}

fn deliver_window_changes(hwnd: HWND) {
    while PENDING_WINDOW.get() != WindowChanges::EMPTY {
        // Take the update only after acquiring the app. Calls below can pump newer messages.
        if with_app(|a| {
            let pending = PENDING_WINDOW.replace(WindowChanges::EMPTY);
            if let Some(maximized) = pending.maximized {
                a.set_maximized(maximized);
            }
            if pending.extent.is_some() || pending.dpi.is_some() {
                let (w, h, scale) = pending.extent.unwrap_or_else(|| {
                    let (w, h) = client_size(hwnd);
                    (w, h, scale_of(hwnd))
                });
                a.resize(w, h, pending.dpi.unwrap_or(scale));
            }
            if let Some(color) = pending.colorization {
                a.colorization_changed(color);
            } else if pending.settings {
                a.system_changed();
            }
            if pending.settings {
                a.read_reduced_motion();
                a.read_caret_period();
                a.set_tip_delay(hover_ms());
            }
        })
        .is_none()
        {
            break;
        }
    }
}

fn install_startup_app(build: impl FnOnce() -> App) {
    // App::new gets the client size and DPI directly. The maximize state comes
    // from the WM_SIZE that Win32 can send before the app exists.
    latch_window_change(|p| {
        p.extent = None;
        p.dpi = None;
    });
    APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let mut app = build();
        latch_window_change(|p| {
            if let Some(maximized) = p.maximized.take() {
                app.set_maximized(maximized);
            }
        });
        *slot = Some(app);
    });
}

pub fn create(hook: Option<HookProc>) -> isize {
    if SHUTDOWN.get() == ShutdownState::Running {
        return 0;
    }
    SHUTDOWN.set(ShutdownState::Live);
    let entered = Instant::now();
    STARTUP.set(host::timing_on().then_some(entered));
    // The first text's font lookup on a worker, done by the first paint (D-046); `destroy`
    // joins it.
    crate::warm::start();
    HOOK.set(hook);
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("mdplay_main_window");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let sys_dpi = GetDpiForSystem().max(96) as f32 / 96.0;
        let title = wide("mdplay");
        // Who draws the title bar is known before the first WM_NCCALCSIZE (L6).
        let look = crate::look::Look::load();
        CUSTOM_FRAME.set(look.titlebar == TitleBar::Custom);
        thumb_buttons::register();
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            if offscreen() { -32000 } else { CW_USEDEFAULT },
            if offscreen() { -32000 } else { CW_USEDEFAULT },
            (1100.0 * sys_dpi) as i32,
            (700.0 * sys_dpi) as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        // The host hook can shut down before CreateWindowExW returns a handle to us.
        if SHUTDOWN.get() == ShutdownState::Done {
            if !hwnd.is_null() {
                DestroyWindow(hwnd);
            }
            PENDING_WINDOW.set(WindowChanges::EMPTY);
            return 0;
        }
        if hwnd.is_null() {
            host::log("mdplay: CreateWindowExW failed");
            return 0;
        }
        HWND_MAIN.set(hwnd as isize);

        // The title bar in the saved look's colours before the window shows (D-024).
        let (dark, bar, text) = look.caption();
        set_caption(hwnd, dark, bar, text);
        if CUSTOM_FRAME.get() {
            frame_changed(hwnd);
        }

        if offscreen() {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        } else {
            restore_placement(hwnd);
        }

        if HWND_MAIN.get() == 0 {
            return 0;
        }
        let (w, h) = client_size(hwnd);
        let window_shown = Instant::now();
        let gfx = mdshared_ui::gfx::Gfx::new();
        let gfx_ready = Instant::now();
        install_startup_app(|| {
            host::watch_playlists();
            App::with_window(scale_of(hwnd), w, h, look, gfx)
        });
        if SHUTDOWN.get() == ShutdownState::Pending {
            return 0;
        }
        let state_loaded = Instant::now();
        // Tooltips wait the system's hover time (D-064).
        with_app(|a| a.set_tip_delay(hover_ms()));
        // Showing it activated it before the app existed: that WM_ACTIVATE found no app. The
        // foreground window, not the thread's active one: behind a foreground lock Windows draws
        // the window inactive, and so must the backdrop.
        FOCUS.set(Some(GetForegroundWindow() == hwnd));
        start_clock(hwnd);
        let clock_started = Instant::now();
        sync_window();
        if host::timing_on() {
            let ms = |a: Instant, b: Instant| b.duration_since(a).as_secs_f64() * 1000.0;
            host::timing(&format!(
                "mdplay: startup phases (ms) window {:.2}, app {:.2}, clock {:.2}, sync {:.2}, gfx {:.2} (inside app)",
                ms(entered, window_shown),
                ms(window_shown, state_loaded),
                ms(state_loaded, clock_started),
                ms(clock_started, Instant::now()),
                ms(window_shown, gfx_ready),
            ));
        }
        // The notification area icon, when the look wants one at start, is made after `init`
        // returns (D-110).
        PostMessageW(hwnd, notify_icon::WM_TRAY, notify_icon::READY, 0);
        // Explorer starting again is heard here, so the icon is made anew (D-114); allowed
        // through the message filter, so an elevated foobar2000 hears it from Explorer too.
        let taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        TASKBAR_CREATED.set(taskbar);
        if taskbar != 0 {
            ChangeWindowMessageFilterEx(hwnd, taskbar, MSGFLT_ALLOW, std::ptr::null_mut());
        }
        if SHUTDOWN.get() == ShutdownState::Pending {
            0
        } else {
            HWND_MAIN.get()
        }
    }
}

/// Called once with the hosted elements' parent installed. Service the pending first paint
/// through the normal window procedure, before yielding to the host's remaining startup work.
pub fn ready() -> bool {
    let hwnd = HWND_MAIN.get() as HWND;
    if hwnd.is_null() {
        return false;
    }
    present_then_register(
        is_visible(),
        || unsafe {
            UpdateWindow(hwnd);
        },
        || {
            if HWND_MAIN.get() == hwnd as isize && SHUTDOWN.get() == ShutdownState::Live {
                setup_drops(hwnd, host::timing_on(), register_drop_target);
            }
        },
    );
    HWND_MAIN.get() == hwnd as isize && SHUTDOWN.get() == ShutdownState::Live
}

fn setup_drops(
    hwnd: HWND,
    timed: bool,
    register: impl FnOnce(HWND) -> Result<(), (&'static str, HRESULT)>,
) {
    let from = timed.then(Instant::now);
    unsafe { windows_sys::Win32::UI::Shell::DragAcceptFiles(hwnd, 1) };
    let result = register(hwnd);
    if let Some(from) = from {
        let outcome = match result {
            Ok(()) => "registered".to_owned(),
            Err((api, hr)) => format!("failed {api} 0x{hr:08x}"),
        };
        host::timing(&format!(
            "mdplay: startup drop {:.2} ms {outcome}",
            from.elapsed().as_secs_f64() * 1000.0
        ));
    }
}

fn present_then_register(visible: bool, present: impl FnOnce(), register: impl FnOnce()) {
    if visible {
        present();
    }
    register();
}

// A hosted element can ask foobar2000 for its main window during instantiate().
// Post from initquit::on_init, after user_interface::init returned the HWND.
pub fn host_initialized() {
    if SHUTDOWN.get() != ShutdownState::Live {
        return;
    }
    let hwnd = HWND_MAIN.get() as HWND;
    if hwnd.is_null() {
        HOSTED_READY.set(true);
    } else if unsafe { PostMessageW(hwnd, WM_HOST_INITIALIZED, 0, 0) } == 0 {
        HOSTED_READY.set(true);
        request_hosted_paint(hwnd);
    }
}

// Invalidation queues the work without borrowing App or entering an element's code.
// The ordinary paint path already retains a missed paint across a nested message pump.
fn request_hosted_paint(hwnd: HWND) {
    #[cfg(test)]
    if hwnd == HWND_MESSAGE {
        HOSTED_PAINT_REQUESTED.set(true);
        return;
    }
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
}

#[cfg(test)]
thread_local! {
    static HOSTED_PAINT_REQUESTED: Cell<bool> = const { Cell::new(false) };
}

/// The title bar tinted to the toolbar, dark or light (Windows 11 honours the caption colours;
/// older Windows and Wine ignore them).
fn set_caption(hwnd: HWND, dark: bool, bar: Rgb, text: Rgb) {
    let mode: u32 = dark.into();
    let cap = colorref(bar);
    let txt = colorref(text);
    // SAFETY: a window of this thread and 4-byte values that outlive the calls.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&mode as *const u32).cast::<c_void>(),
            4,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            (&cap as *const u32).cast::<c_void>(),
            4,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR as u32,
            (&txt as *const u32).cast::<c_void>(),
            4,
        );
    }
}

pub fn destroy() {
    STARTUP.set(None);
    if matches!(SHUTDOWN.get(), ShutdownState::Running | ShutdownState::Done) {
        return;
    }
    let Some(mut app) = APP.with(|slot| slot.try_borrow_mut().ok().map(|mut app| app.take()))
    else {
        SHUTDOWN.set(ShutdownState::Pending);
        return;
    };
    HOSTED_READY.set(false);
    SHUTDOWN.set(ShutdownState::Running);
    struct ResetShutdown;
    impl Drop for ResetShutdown {
        fn drop(&mut self) {
            if SHUTDOWN.get() == ShutdownState::Running {
                SHUTDOWN.set(ShutdownState::Live);
            }
        }
    }
    let _reset = ResetShutdown;

    // The font warm-up has long ended (it takes about 25 ms); waited for, so no thread of
    // mdplay's outlives the window.
    let _ = crate::warm::join();
    // The art jobs and their results belong to the window: they go before it does (D-021).
    if let Some(app) = app.as_mut() {
        app.tag_cancel();
        app.art_cancel();
    }
    host::art_cancel_all();
    // The hosted elements save their settings and go before the window that holds them.
    if let Some(app) = app.as_mut() {
        app.dui_destroy_all();
    }
    host::dui_destroy_all();
    let hwnd = HWND_MAIN.get();
    if hwnd != 0 {
        unsafe {
            if !offscreen() {
                save_placement(hwnd as HWND);
            }
            KillTimer(hwnd as HWND, TIMER_ID);
            KillTimer(hwnd as HWND, DWELL_ID);
            KillTimer(hwnd as HWND, TIP_ID);
            TIMER_ON.set(false);
            DWELL_ARMED.set(None);
            TIP_ARMED.set(None);
            stop_clock();
            thumb_buttons::shutdown();
            // The file drag's target goes, and the OLE count mdplay raised with it (D-051):
            // one `OleUninitialize` for the one `OleInitialize` that answered S_OK or S_FALSE.
            RevokeDragDrop(hwnd as HWND);
            if OLE_OWNED.take() {
                OleUninitialize();
            }
            // The notification area icon goes with the window (D-110).
            notify_icon::shutdown();
            HWND_MAIN.set(0);
            DestroyWindow(hwnd as HWND);
        }
    }
    drop(app);
    PENDING_WINDOW.set(WindowChanges::EMPTY);
    HOOK.set(None);
    host::shutdown();
    SHUTDOWN.set(ShutdownState::Done);
}

// Entry points retry after their work unwinds and any app borrow has been released.
pub(crate) fn finish_deferred_shutdown() {
    if SHUTDOWN.get() == ShutdownState::Pending && std::panic::catch_unwind(destroy).is_err() {
        host::log("mdplay: panic in deferred shutdown");
    }
}

pub fn activate() {
    let hwnd = HWND_MAIN.get() as HWND;
    if hwnd.is_null() {
        return;
    }
    use crate::tray::ActivateStep;
    // Hidden to the notification area: shown again from there (D-110).
    let step = crate::tray::activate_step(
        notify_icon::is_hidden(),
        offscreen(),
        unsafe { IsIconic(hwnd) } != 0,
        unsafe { IsWindowVisible(hwnd) } != 0,
    );
    unsafe {
        match step {
            ActivateStep::FromIcon => notify_icon::restore(hwnd),
            ActivateStep::Nothing => {}
            ActivateStep::Restore => {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
            ActivateStep::Show => {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
            ActivateStep::Front => {
                SetForegroundWindow(hwnd);
            }
        }
    }
}

/// What `WM_CLOSE` does, from the look as last read: never from the app, which a re-entrant
/// close finds borrowed (D-114).
fn close_route() -> crate::tray::CloseRoute {
    crate::tray::close_route(WINDOW_LOOK.get().0)
}

/// Whether the minimize button hides the window to the icon, read as `close_route` is.
fn minimize_hides() -> bool {
    WINDOW_LOOK.get().0.minimize_hides()
}

/// foobar2000's `hide`: the window hides to the notification area (D-110, replacing D-066's
/// minimize), or minimizes when the shell takes no icon.
pub fn hide() {
    let hwnd = HWND_MAIN.get() as HWND;
    if !hwnd.is_null() {
        notify_icon::hide_to_tray(hwnd);
    }
}

pub fn is_visible() -> bool {
    let hwnd = HWND_MAIN.get() as HWND;
    !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

/// foobar2000 asked for what plays to be shown (D-050): the playlist it plays from becomes the
/// active one and its playing row comes into view. Latched, so a request that arrives while the
/// app is borrowed is kept for the next sync; it queues an action, so the host calls it makes run
/// with the app unborrowed.
pub fn show_now_playing() {
    PENDING_SHOW_NOW.set(true);
    sync_window();
}

/// Applies a latched request to show what plays, if the app is free: the action it queues runs with
/// the app unborrowed, as every other one does. False when the app is borrowed and the request stays
/// latched for the next turn (D-050).
fn apply_show_now() -> bool {
    if !PENDING_SHOW_NOW.take() {
        return true;
    }
    if with_app(|a| a.show_now_playing()).is_none() {
        PENDING_SHOW_NOW.set(true);
        return false;
    }
    true
}

pub fn set_status_override(text: Option<String>) {
    PENDING_STATUS.with(|p| *p.borrow_mut() = Some(text));
    sync_window();
}

pub fn event(kind: i32, value: f64) {
    // The shim resolves the original playlist even when another playlist is active. Deliver
    // cancellation before any App borrow, including a re-entrant callback during a paint.
    if kind == host::EV_DRAG_ORIGIN {
        drag_out::cancel();
        return;
    }
    // Every event means "re-read the state"; the app diffs it and repaints if needed. A playlist
    // content change is the one that also throws away the formatted rows; the value tells an
    // item-info change from a structural one, which decides whether the menu stays open (D-020).
    let hidden = !is_visible();
    if with_app(|a| {
        a.set_window_hidden(hidden);
        a.event(kind, value)
    })
    .is_none()
    {
        latch(kind, value);
    }
    sync_window();
}

// ---- placement (a cfg_string in foobar2000's configuration) ----

/// Offset between workspace coordinates (what WINDOWPLACEMENT uses) and screen coordinates on
/// `mon`: the work area's origin relative to the monitor's.
unsafe fn work_info(mon: HMONITOR) -> Option<MONITORINFO> {
    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    (unsafe { GetMonitorInfoW(mon, &mut mi) } != 0).then_some(mi)
}

/// Saves "left,top,right,bottom,maximized" with the rectangle in SCREEN coordinates.
unsafe fn save_placement(hwnd: HWND) {
    if offscreen() {
        return;
    }
    let mut wp: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
    wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    if unsafe { GetWindowPlacement(hwnd, &mut wp) } == 0 {
        return;
    }
    let mut r = wp.rcNormalPosition;
    if let Some(mi) = unsafe { work_info(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)) } {
        let (dx, dy) = (
            mi.rcWork.left - mi.rcMonitor.left,
            mi.rcWork.top - mi.rcMonitor.top,
        );
        r = RECT {
            left: r.left + dx,
            top: r.top + dy,
            right: r.right + dx,
            bottom: r.bottom + dy,
        };
    }
    // A window minimized from the maximized state restores to maximized.
    let max = wp.showCmd == SW_SHOWMAXIMIZED as u32
        || (wp.showCmd == SW_SHOWMINIMIZED as u32 && wp.flags & WPF_RESTORETOMAXIMIZED != 0);
    host::cfg_set(&format!(
        "{},{},{},{},{}",
        r.left,
        r.top,
        r.right,
        r.bottom,
        u8::from(max)
    ));
}

unsafe fn restore_placement(hwnd: HWND) {
    let s = host::cfg_get();
    let v: Vec<i32> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    let mut show = SW_SHOWNORMAL;
    if let [l, t, r, b, max] = v[..] {
        let mut rect = RECT {
            left: l,
            top: t,
            right: r,
            bottom: b,
        };
        if r - l >= 200 && b - t >= 150 {
            // The nearest monitor to the saved rectangle; shift/shrink it into that monitor's work
            // area so the caption is reachable even if the monitor layout changed.
            let mon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
            if let Some(mi) = unsafe { work_info(mon) } {
                let work = mi.rcWork;
                let (w, h) = (
                    (r - l).min(work.right - work.left),
                    (b - t).min(work.bottom - work.top),
                );
                let x = l.clamp(work.left, (work.right - w).max(work.left));
                let y = t.clamp(work.top, (work.bottom - h).max(work.top));
                // Back to workspace coordinates for SetWindowPlacement.
                let (dx, dy) = (work.left - mi.rcMonitor.left, work.top - mi.rcMonitor.top);
                rect = RECT {
                    left: x - dx,
                    top: y - dy,
                    right: x - dx + w,
                    bottom: y - dy + h,
                };
                let mut wp: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
                wp.length = size_of::<WINDOWPLACEMENT>() as u32;
                wp.showCmd = SW_HIDE as u32;
                wp.rcNormalPosition = rect;
                unsafe { SetWindowPlacement(hwnd, &wp) };
                if max != 0 {
                    show = SW_SHOWMAXIMIZED;
                }
            }
        }
    }
    unsafe { ShowWindow(hwnd, show) };
}

// ---- window procedure ----

fn lo_i16(v: isize) -> i32 {
    (v & 0xffff) as i16 as i32
}
fn hi_i16(v: isize) -> i32 {
    ((v >> 16) & 0xffff) as i16 as i32
}

/// Where a `WM_CONTEXTMENU` goes (D-020): the keyboard's menu when `lp` says there is no point,
/// the point's menu when the point is in the client area, and `DefWindowProc` otherwise, so the
/// title bar keeps its system menu and another window's request is not ours to answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CtxRoute {
    Key,
    At,
    Default,
}

/// Whether a `WM_SETCURSOR` is mdplay's to answer: the pointer over its own client area. A hosted
/// element's window passes the message up first (`wp` is that window, D-039); answering it would
/// put mdplay's cursor over the element's edit boxes and links.
fn cursor_is_ours(wp: usize, lp: isize, hwnd: usize) -> bool {
    wp == hwnd && (lp as usize & 0xffff) as u32 == HTCLIENT
}

/// Windows also sends Shift+F10 as a system key, even without Alt. In a text field that
/// chord belongs to the edit menu, but a genuinely held Alt remains a system chord.
fn message_key_mods(msg: u32, vk: u32, mut mods: crate::ui::Mods) -> crate::ui::Mods {
    mods.alt = mods.alt
        || (msg == WM_SYSKEYDOWN
            && !(vk == u32::from(VK_F10)
                && mods.shift
                && with_app(|a| a.text_fields_open()).unwrap_or(false)));
    mods
}

/// Whether a press on mdplay's own client area must take the keyboard back: after a press in a
/// hosted element (D-039) the focus stays in its window (`inside`: one of mdplay's children), and
/// the window being active already, nothing else moves it. No focus at all is left alone: a press
/// on an inactive window is activated by Windows, and an off-screen test window must not be.
fn focus_wanted(focus: usize, hwnd: usize, inside: bool) -> bool {
    focus != 0 && focus != hwnd && inside
}

/// The keyboard back to mdplay's window when a hosted element has it.
fn take_focus(hwnd: HWND) {
    unsafe {
        let f = GetFocus();
        if focus_wanted(
            f as usize,
            hwnd as usize,
            !f.is_null() && IsChild(hwnd, f) != 0,
        ) {
            SetFocus(hwnd);
        }
    }
}

/// The window kept as the one to give the keyboard back to on activation: a hosted element's
/// (one of mdplay's children) that had it as the window was deactivated (D-057). `WM_ACTIVATE`
/// and `WM_SIZE` only feed it what Windows says and do what it answers.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct KeptFocus(usize);

/// What the kept window is checked against when it would get the keyboard back.
trait FocusEnv {
    /// Still a shown, enabled window of a hosted element (the shim's `mdp_host_dui_owns`).
    fn owned(&self, wnd: usize) -> bool;
    /// The screen point lies on that window.
    fn over(&self, wnd: usize, point: (i32, i32)) -> bool;
}

impl KeptFocus {
    /// The window is deactivated with `focus` having the keyboard: kept when it is one of
    /// mdplay's children and not mdplay's own window; otherwise nothing is kept.
    fn deactivated(&mut self, focus: usize, hwnd: usize, inside: bool) {
        self.0 = if focus != 0 && focus != hwnd && inside {
            focus
        } else {
            0
        };
    }

    /// The window is activated: the window to give the keyboard to instead of `DefWindowProc`
    /// giving it to mdplay's. Activated minimized, the kept one waits for the restore
    /// (`restored`). By a click (`click` the point), only when the click is on the kept window:
    /// a click elsewhere is mdplay's or another element's. It must still be a hosted element's.
    fn activated(
        &mut self,
        minimized: bool,
        click: Option<(i32, i32)>,
        env: &dyn FocusEnv,
    ) -> Option<usize> {
        if self.0 == 0 || minimized {
            return None;
        }
        let kept = std::mem::take(&mut self.0);
        if click.is_some_and(|p| !env.over(kept, p)) {
            return None;
        }
        env.owned(kept).then_some(kept)
    }

    /// The window is shown again from minimized (`WM_SIZE`): as an activation, if it is active.
    fn restored(&mut self, active: bool, env: &dyn FocusEnv) -> Option<usize> {
        if !active {
            return None;
        }
        self.activated(false, None, env)
    }
}

/// The real checks: the shim's list of hosted windows, visibility, and the window's rectangle.
struct WinFocusEnv;

impl FocusEnv for WinFocusEnv {
    fn owned(&self, wnd: usize) -> bool {
        let shown = unsafe { IsWindowVisible(wnd as HWND) != 0 };
        shown && crate::host::dui_owns(wnd)
    }
    fn over(&self, wnd: usize, point: (i32, i32)) -> bool {
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetWindowRect(wnd as HWND, &mut r) } == 0 {
            return false;
        }
        point.0 >= r.left && point.0 < r.right && point.1 >= r.top && point.1 < r.bottom
    }
}

/// Where a `WM_CONTEXTMENU` goes that is this window's, and the point in **client** pixels when it
/// came with one: the message carries screen pixels, so `client_origin` — the client area's
/// top-left in screen coordinates — is subtracted. A point on the caption or the frame is not the
/// client's, and `lp` -1 is the keyboard's request, which has no point.
fn context_point(
    lp: isize,
    client_origin: (i32, i32),
    client_size: (i32, i32),
) -> (CtxRoute, Option<(i32, i32)>) {
    if lp as i32 == -1 {
        return (CtxRoute::Key, None);
    }
    let x = lo_i16(lp) - client_origin.0;
    let y = hi_i16(lp) - client_origin.1;
    let inside = x >= 0 && y >= 0 && x < client_size.0 && y < client_size.1;
    if inside {
        (CtxRoute::At, Some((x, y)))
    } else {
        (CtxRoute::Default, None)
    }
}

/// Shift with the Menu key asks for the full menu; Shift+F10's Shift is part of the chord, and the
/// bare Menu key nothing is held with, so both ask for the reduced one.
fn keyboard_full(last_vk: u32, shift: bool) -> bool {
    last_vk == VK_APPS as u32 && shift
}

/// Whether a key press is the auto-repeat of one whose press closed a popup: running it again
/// would act on the list underneath.
fn swallow_repeat(swallow: Option<u32>, vk: u32, repeat: bool) -> bool {
    swallow == Some(vk) && repeat
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DwellOp {
    Keep,
    Arm,
    Kill,
}

fn dwell_change(armed: Option<(usize, usize)>, want: Option<(usize, usize)>) -> DwellOp {
    if armed == want {
        DwellOp::Keep
    } else if want.is_some() {
        DwellOp::Arm
    } else {
        DwellOp::Kill
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if drag_out::intercept(hwnd, msg, wp) {
        return 0;
    }
    // foobar2000 gets every message first (global shortcuts, taskbar buttons, session end...).
    if let Some(hook) = HOOK.get() {
        let mut ret: isize = 0;
        if unsafe { hook(hwnd, msg, wp, lp, &mut ret) } != 0 {
            return ret;
        }
    }
    let result = match catch_wndproc(hwnd, msg, wp, lp) {
        Some(r) => r,
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    };
    finish_deferred_shutdown();
    result
}

fn catch_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(hwnd, msg, wp, lp)))
        .unwrap_or_else(|_| {
            host::log("mdplay: panic in window procedure");
            None
        })
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_ERASEBKGND => Some(1),
        // The title bar mdplay draws (L6): the caption leaves the frame, whose sides and foot
        // stay Windows' (its resize borders, its shadow); a maximized window keeps its top inside
        // the monitor, as Windows' own frame would.
        WM_NCCALCSIZE if wp != 0 && CUSTOM_FRAME.get() => unsafe {
            // Raw reads and writes: DefWindowProc writes through the same pointer.
            let params = lp as *mut NCCALCSIZE_PARAMS;
            let top = (*params).rgrc[0].top;
            DefWindowProcW(hwnd, msg, wp, lp);
            let zoomed = IsZoomed(hwnd) != 0;
            let mut r = (*params).rgrc[0];
            r.top = client_top(top, zoomed, frame_band(hwnd));
            if zoomed {
                r = autohide_inset(r, autohide_edges(hwnd));
            }
            (*params).rgrc[0] = r;
            Some(0)
        },
        WM_NCHITTEST if CUSTOM_FRAME.get() => {
            let default = unsafe { DefWindowProcW(hwnd, msg, wp, lp) } as u32;
            if default != HTCLIENT {
                return Some(default as LRESULT);
            }
            let (x, y) = client_point(hwnd, lp);
            let (w, _) = client_size(hwnd);
            let zoomed = unsafe { IsZoomed(hwnd) } != 0;
            let top = top_edge(x, y, w as i32, frame_band(hwnd), zoomed);
            let app = with_app(|a| a.nc_hit(x, y)).unwrap_or(NcHit::Client);
            Some(custom_hit(default, top, app) as LRESULT)
        }
        // The pointer over the title bar's caption or its maximize button, which Windows now
        // reports as non-client: the app still lights the button under it. Windows' own handling
        // runs too: it is what Windows watches to open the snap layouts over the button.
        WM_NCMOUSEMOVE if CUSTOM_FRAME.get() => {
            if !nc_move_feeds(wp as u32) {
                with_app(|a| a.mouse_leave());
                sync_window();
                return None;
            }
            if !NC_TRACKING.get() {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe { TrackMouseEvent(&mut t) };
                NC_TRACKING.set(true);
            }
            let (x, y) = client_point(hwnd, lp);
            with_app(|a| a.mouse_move(x, y, false));
            sync_window();
            None
        }
        WM_NCMOUSELEAVE => {
            NC_TRACKING.set(false);
            after_leave(hwnd);
            sync_window();
            None
        }
        // A press on the maximize button is mdplay's button's, not Windows' (which would
        // maximize as well): the capture brings its release as a client message.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if CUSTOM_FRAME.get() && wp as u32 == HTMAXBUTTON => {
            alt(AltKeys::other_input);
            TEST_DOWN.set(offscreen());
            unsafe { SetCapture(hwnd) };
            let (x, y) = client_point(hwnd, lp);
            with_app(|a| a.mouse_down(x, y));
            run_actions();
            Some(0)
        }
        WM_NCLBUTTONUP if CUSTOM_FRAME.get() && wp as u32 == HTMAXBUTTON => {
            TEST_DOWN.set(false);
            let (x, y) = client_point(hwnd, lp);
            with_app(|a| a.mouse_up(x, y));
            unsafe { ReleaseCapture() };
            run_actions();
            Some(0)
        }
        WM_PAINT => {
            deliver_window_changes(hwnd);
            unsafe {
                let paint_start = STARTUP.get().map(|_| Instant::now());
                // Drawn before BeginPaint, so that what the frame changed joins what Windows
                // uncovered (D-263). BeginPaint can send messages: the app is not borrowed then.
                let changed = with_app(|app| {
                    app.paint_if_needed();
                    app.changed_px()
                });
                let drawn = paint_start.map(|_| Instant::now());
                let mut marked: RECT = std::mem::zeroed();
                GetUpdateRect(hwnd, &mut marked, 0);
                let exposed = uncovered(ASKED.take(), &marked);
                for [x, y, w, h] in changed.iter().flatten().copied() {
                    let r = RECT {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + h,
                    };
                    InvalidateRect(hwnd, &r, 0);
                }
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                let painted = APP.with(|a| {
                    if let Some(changed) = &changed
                        && let Ok(mut g) = a.try_borrow_mut()
                        && let Some(app) = g.as_mut()
                    {
                        // The frosted areas are left out of the opaque blit and sent once, keyed:
                        // sent twice, a frame DWM composed between the two showed them opaque, a
                        // flicker on every hover the pointer changed.
                        let cuts = app.frosted().map(|_| {
                            let (w, h) = (app.bitmap().width, app.bitmap().height);
                            frost_cuts(w, h, &app.frost_sends())
                        });
                        let r = ps.rcPaint;
                        let paint = [r.left, r.top, r.right, r.bottom];
                        for part in paint_parts(exposed, changed, paint) {
                            blit(hdc, app.bitmap(), cuts.as_deref().unwrap_or(&[]), part);
                            blit_frosted(hdc, app, part);
                        }
                        if r.right > r.left && r.bottom > r.top && !hdc.is_null()
                            && let (Some(start), Some(draw)) = (paint_start, drawn)
                            && let Some(entry) = STARTUP.take()
                        {
                            let end = Instant::now();
                            let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1000.0;
                            host::timing(&format!(
                                "mdplay: first frame (ms) to_paint {:.2}, draw {:.2}, present {:.2}, full {:.2}",
                                ms(entry, start), ms(start, draw), ms(draw, end), ms(entry, end)
                            ));
                        }
                        sync_frame(hwnd, app.next_frame().filter(|_| is_visible()));
                        true
                    } else {
                        false
                    }
                });
                EndPaint(hwnd, &ps);
                // A paint pumped while the app is busy (a hosted element's code running inside
                // `dui_sync`, a host call) is asked for again once it is free, not left stale; not
                // at once, which a nested message loop would spin on.
                if !painted {
                    PAINT_MISSED.set(true);
                }
            }
            // The hosted elements follow the frame just drawn (D-039), after the paint. The app is
            // borrowed meanwhile: a message an element sends to this window from inside a call is
            // passed over as any re-entrant one is, and its activation is posted, not sent.
            if HOSTED_READY.get() && SHUTDOWN.get() == ShutdownState::Live {
                with_app(|a| a.dui_sync());
            }
            sync_window();
            Some(0)
        }
        WM_HOST_INITIALIZED if SHUTDOWN.get() == ShutdownState::Live => {
            HOSTED_READY.set(true);
            deliver_window_changes(hwnd);
            if with_app(|app| {
                if SHUTDOWN.get() == ShutdownState::Live && is_visible() {
                    app.dui_sync();
                }
            })
            .is_none()
            {
                request_hosted_paint(hwnd);
            }
            sync_window();
            Some(0)
        }
        // A press in a hosted element's window: mdplay's popups close as for a press outside them.
        WM_PARENTNOTIFY
            if matches!(
                (wp & 0xFFFF) as u32,
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
            ) =>
        {
            with_app(|a| a.child_pressed());
            sync_window();
            None
        }
        WM_SIZE => {
            if wp as u32 != SIZE_MINIMIZED {
                let (w, h) = client_size(hwnd);
                let s = scale_of(hwnd);
                latch_window_change(|p| {
                    p.extent = Some((w, h, s));
                    p.maximized = Some(wp as u32 == SIZE_MAXIMIZED);
                });
            }
            if wp as u32 == SIZE_MINIMIZED {
                with_app(|a| a.cancel_scrollbar());
                // Still the pane's: only its reader closes, the audio queued stays (D-261).
                host::vis_close();
                with_app(|a| a.vis_clear_fallback_note());
                sync_frame(hwnd, None);
                // Minimized by Win+M or Win+Down, which send no SC_MINIMIZE: hidden to the icon
                // after the minimize is done, when minimize hides (D-114).
                if minimize_hides() {
                    unsafe { PostMessageW(hwnd, notify_icon::WM_TRAY, notify_icon::MINIMIZED, 0) };
                }
            }
            // Minimized or restored: the timer follows (sync_timer).
            sync_window();
            // Shown again after an activation that came while minimized: the hosted element that
            // had the keyboard gets it back now (D-057).
            if wp as u32 != SIZE_MINIMIZED {
                let mut kept = CHILD_FOCUS.get();
                let active = unsafe { GetActiveWindow() } == hwnd;
                let back = kept.restored(active, &WinFocusEnv);
                CHILD_FOCUS.set(kept);
                if let Some(w) = back {
                    unsafe { SetFocus(w as HWND) };
                }
            }
            Some(0)
        }
        WM_DPICHANGED => {
            latch_window_change(|p| {
                p.dpi = Some(((wp & 0xffff) as f32).max(96.0) / 96.0);
                // SetWindowPos may send a synchronous WM_SIZE with the new client size.
                p.extent = None;
            });
            unsafe {
                let r = &*(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            thumb_buttons::restyle(hwnd);
            sync_window();
            Some(0)
        }
        // The desktop's colours may have changed: the accent is read again (D-025). Windows
        // handles the message as well.
        WM_SETTINGCHANGE => {
            latch_window_change(|p| p.settings = true);
            thumb_buttons::restyle(hwnd);
            sync_window();
            None
        }
        // A contrast theme's colours are in place now, after its WM_SETTINGCHANGE (D-264).
        WM_SYSCOLORCHANGE => {
            thumb_buttons::restyle(hwnd);
            sync_window();
            None
        }
        WM_DWMCOLORIZATIONCOLORCHANGED => {
            let color = [(wp >> 16) as u8, (wp >> 8) as u8, wp as u8];
            latch_window_change(|p| p.colorization = Some(color));
            sync_window();
            None
        }
        WM_GETMINMAXINFO => {
            unsafe {
                let s = scale_of(hwnd);
                let mut r = RECT {
                    left: 0,
                    top: 0,
                    right: (MIN_W * s) as i32,
                    bottom: (MIN_H * s) as i32,
                };
                let dpi = GetDpiForWindow(hwnd).max(96);
                AdjustWindowRectExForDpi(
                    &mut r,
                    GetWindowLongW(hwnd, GWL_STYLE) as u32,
                    0,
                    GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
                    dpi,
                );
                let mm = &mut *(lp as *mut MINMAXINFO);
                (mm.ptMinTrackSize.x, mm.ptMinTrackSize.y) = min_track(r, CUSTOM_FRAME.get());
            }
            Some(0)
        }
        WM_TIMER if wp == TIMER_ID => {
            with_app(|a| a.tick());
            sync_window();
            Some(0)
        }
        // A frame from the clock (D-043), one shot like the timer's: the paint it brings, or
        // `after_frame`, asks for the next. One that came before its frame was due (the frame was
        // moved later) asks again for that frame.
        WM_FRAME => {
            CLOCK.with(|c| {
                if let Some(c) = c.borrow().as_ref() {
                    c.taken();
                }
            });
            refresh_grid(hwnd);
            let now = Instant::now();
            let half = CLOCK.with(|c| c.borrow().as_ref().map(|c| c.period() / 2));
            let Some(next) = with_app(|a| a.next_frame()) else {
                // The app is busy (a hosted element's code pumping inside a call): the frame
                // is not dropped; the window is painted once it is free, which asks again.
                PAINT_MISSED.set(true);
                return Some(0);
            };
            if !is_visible() || next.is_none() {
                sync_frame(hwnd, None);
            } else if next.is_some_and(|at| at <= now + half.unwrap_or_default()) {
                with_app(|a| a.frame_due());
                sync_window();
                after_frame(hwnd);
            } else {
                sync_frame(hwnd, next);
            }
            Some(0)
        }
        WM_MOVE => {
            let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            if FRAME_MONITOR.get() != mon {
                sync_period(hwnd);
                sync_frame(
                    hwnd,
                    with_app(|a| a.next_frame())
                        .flatten()
                        .filter(|_| is_visible()),
                );
            }
            None
        }
        WM_DISPLAYCHANGE => {
            sync_period(hwnd);
            None
        }
        // Something is moving: its next frame (one shot; the paint arms the next, if any).
        WM_TIMER if wp == ANIM_ID => {
            unsafe { KillTimer(hwnd, ANIM_ID) };
            if is_visible() {
                with_app(|a| a.frame_due());
                sync_window();
                after_frame(hwnd);
            }
            Some(0)
        }
        // A tooltip's wait ended (one shot): it shows, or, when the pointer moved on the same
        // control since, `sync_tip` arms the rest of the wait.
        WM_TIMER if wp == TIP_ID => {
            unsafe { KillTimer(hwnd, TIP_ID) };
            TIP_ARMED.set(None);
            with_app(|a| a.tip_due());
            sync_window();
            Some(0)
        }
        WM_TIMER if wp == SCROLLBAR_ID => {
            scrollbar_elapsed(hwnd, Instant::now());
            Some(0)
        }
        // The pointer rested on a row long enough: its submenu opens (one shot, nothing repeats).
        WM_TIMER if wp == DWELL_ID => {
            unsafe { KillTimer(hwnd, DWELL_ID) };
            DWELL_ARMED.set(None);
            with_app(|a| a.dwell_elapsed());
            sync_window();
            Some(0)
        }
        WM_SETCURSOR => {
            // Only the client area: the caption and frame keep Windows' own cursors. Windows
            // resets the cursor with every WM_SETCURSOR, so this always sets it, not only on a
            // change.
            if cursor_is_ours(wp, lp, hwnd as usize) {
                let cursor = with_app(|a| a.cursor()).unwrap_or(Cursor::Arrow);
                set_cursor(cursor);
                return Some(1);
            }
            None
        }
        WM_MOUSEMOVE => {
            if !TRACKING.get() {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe { TrackMouseEvent(&mut t) };
                TRACKING.set(true);
            }
            with_app(|a| {
                a.mouse_move_mods(
                    lo_i16(lp),
                    hi_i16(lp),
                    wp & 1 != 0 || TEST_DOWN.get(),
                    mouse_mods(wp),
                )
            });
            run_actions();
            // A row drag off mdplay's own surface goes on out of the window as OLE's (D-200).
            if wp & 1 != 0 {
                drag_out::after_move(hwnd, lo_i16(lp), hi_i16(lp), wp & MK_SHIFT_BIT != 0);
            }
            sync_cursor(hwnd);
            Some(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.set(false);
            after_leave(hwnd);
            sync_cursor(hwnd);
            sync_window();
            Some(0)
        }
        WM_LBUTTONDOWN => {
            take_focus(hwnd);
            alt(AltKeys::other_input);
            TEST_DOWN.set(offscreen());
            unsafe { SetCapture(hwnd) };
            with_app(|a| a.mouse_down_mods(lo_i16(lp), hi_i16(lp), mouse_mods(wp)));
            run_actions();
            Some(0)
        }
        WM_LBUTTONDBLCLK => {
            // The second press of a double click: it selects like any click and then plays the row.
            TEST_DOWN.set(offscreen());
            unsafe { SetCapture(hwnd) };
            with_app(|a| a.double_click_mods(lo_i16(lp), hi_i16(lp), mouse_mods(wp)));
            run_actions();
            Some(0)
        }
        WM_LBUTTONUP => {
            // Release the capture only AFTER mouse_up: ReleaseCapture sends WM_CAPTURECHANGED
            // synchronously, which cancels the press that mouse_up is about to complete. The
            // actions then run with no capture held, so a menu command that opens a modal dialog
            // or a modeless window gets its own mouse input (D-020).
            TEST_DOWN.set(false);
            with_app(|a| a.mouse_up(lo_i16(lp), hi_i16(lp)));
            unsafe { ReleaseCapture() };
            run_actions();
            sync_cursor(hwnd);
            Some(0)
        }
        // A right press: the selection it makes, and the release asks for the menu. No capture: a
        // native menu takes none either.
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
            take_focus(hwnd);
            alt(AltKeys::other_input);
            with_app(|a| a.right_down(lo_i16(lp), hi_i16(lp)));
            run_actions();
            sync_cursor(hwnd);
            Some(0)
        }
        // The middle button removes the playlist it clicks (D-037). No capture: it acts on its
        // release only over the playlist it was pressed on.
        WM_MBUTTONDOWN => {
            take_focus(hwnd);
            alt(AltKeys::other_input);
            with_app(|a| a.middle_down(lo_i16(lp), hi_i16(lp)));
            run_actions();
            sync_cursor(hwnd);
            Some(0)
        }
        WM_MBUTTONUP => {
            with_app(|a| a.middle_up(lo_i16(lp), hi_i16(lp)));
            run_actions();
            Some(0)
        }
        WM_XBUTTONDOWN | WM_XBUTTONDBLCLK => {
            alt(AltKeys::other_input);
            let button = (wp >> 16) & 3;
            let taken = with_app(|a| a.other_button_down(lo_i16(lp), hi_i16(lp))).unwrap_or(false);
            X_BUTTONS_TAKEN.set((X_BUTTONS_TAKEN.get() & !button) | if taken { button } else { 0 });
            if taken {
                run_actions();
                sync_cursor(hwnd);
            }
            taken.then_some(1)
        }
        WM_XBUTTONUP => {
            // Prevent DefWindowProc from turning a consumed press into WM_APPCOMMAND.
            let button = (wp >> 16) & 3;
            let taken = X_BUTTONS_TAKEN.get();
            X_BUTTONS_TAKEN.set(taken & !button);
            (taken & button != 0).then_some(1)
        }
        WM_RBUTTONUP => {
            let shift = wp & MK_SHIFT_BIT != 0;
            with_app(|a| a.right_up(lo_i16(lp), hi_i16(lp), shift));
            run_actions();
            // So DefWindowProc makes no WM_CONTEXTMENU of it: the menu was already asked for.
            Some(0)
        }
        WM_CONTEXTMENU => {
            // Another window's request is not ours to answer.
            if wp != hwnd as usize {
                return None;
            }
            // The client area's corner on screen, so the message's screen point can be read as the
            // client pixel the menu is drawn at.
            let mut origin = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            unsafe { ClientToScreen(hwnd, &mut origin) };
            let (w, h) = client_size(hwnd);
            let (route, point) = context_point(lp, (origin.x, origin.y), (w as i32, h as i32));
            let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
            match (route, point) {
                (CtxRoute::Key, _) => {
                    let full = keyboard_full(LAST_KEY.get(), shift);
                    with_app(|a| a.context_key(full));
                    run_actions();
                    Some(0)
                }
                // The title bar mdplay draws: its caption's menu is the system menu.
                (CtxRoute::At, Some((x, y))) if system_menu_at(with_app(|a| a.nc_hit(x, y))) => {
                    None
                }
                (CtxRoute::At, Some((x, y))) => {
                    with_app(|a| a.context_at(x, y, shift));
                    run_actions();
                    Some(0)
                }
                // The caption's and the frame's: DefWindowProc's system menu.
                _ => None,
            }
        }
        // The typed character, as the layout produced it (a Turkish Q layout's `i` key types `i`
        // and is not VK_I), which is what an access key is matched against.
        WM_CHAR if wp == usize::from(b' ') && SWALLOW.get() == Some(u32::from(VK_SPACE)) => {
            // Space chose a menu item or a confirmation button. TranslateMessage must not
            // also type it into the field that just regained the keyboard.
            Some(0)
        }
        WM_CHAR => {
            let consumed = char::from_u32(wp as u32).is_some_and(typed);
            if consumed {
                run_actions();
                Some(0)
            } else {
                None
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let vk = wp as u32;
            // TranslateMessage posts Space's WM_CHAR; a key-up already in the queue can come
            // first. Keep the guard for Space until the next fresh key-down.
            if vk != u32::from(VK_SPACE) && SWALLOW.get() == Some(vk) {
                SWALLOW.set(None);
            }
            // The release of a system key mdplay or foobar2000 consumed (F10 above all, whose
            // release DefWindowProc would turn into the system menu's invisible mode).
            if alt(|k| k.up_eaten(vk)) {
                return Some(0);
            }
            // Alt let go with nothing between: the menu bar's, and not DefWindowProc's system menu
            // mode, when the bar took it.
            let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
            if alt(|k| k.up_is_tap(vk, ctrl)) && with_app(|a| a.alt_tap()).unwrap_or(false) {
                run_actions();
                sync_window();
                return Some(0);
            }
            None
        }
        // Alt with a character: a menu bar title's letter opens its menu, unless the chord's key
        // was already taken. Anything else (Alt+Space included) is DefWindowProc's.
        WM_SYSCHAR => {
            // foobar2000's shortcut took the chord: consumed, or DefWindowProc beeps for it.
            if alt(AltKeys::sys_char) == SysChar::Swallow {
                return Some(0);
            }
            let consumed = char::from_u32(wp as u32)
                .map(|ch| with_app(|a| a.alt_char(ch)).unwrap_or(false))
                .unwrap_or(false);
            if consumed {
                run_actions();
                Some(0)
            } else {
                None
            }
        }
        WM_KILLFOCUS => {
            if let Some((disarm, dirty)) = with_app(|a| {
                a.cancel_scrollbar();
                a.text_focus_lost();
                (a.set_caret_window(false).then(|| a.next_frame()), a.dirty)
            }) {
                if let Some(next) = disarm {
                    sync_frame(hwnd, next.filter(|_| is_visible()));
                }
                if dirty {
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
            } else {
                SCROLLBAR_CANCEL_PENDING.set(true);
            }
            sync_scrollbar(hwnd);
            None
        }
        WM_SHOWWINDOW if wp == 0 => {
            host::vis_prepare(None);
            host::vis_close();
            with_app(|a| {
                a.cancel_scrollbar();
                a.vis_clear_fallback_note();
                a.set_caret_window(false);
            });
            sync_frame(hwnd, None);
            sync_scrollbar(hwnd);
            if with_app(|a| a.release_menu_dialog(false)).unwrap_or(false) {
                run_actions();
            }
            None
        }
        WM_SETFOCUS | WM_SHOWWINDOW => {
            sync_window();
            None
        }
        // A popup closes when the window stops being the place the pointer acts on, and the frame
        // taking the press does the same; the default handling still runs.
        WM_ACTIVATE => {
            // Heard by the app at the sync below (or the next one, if it is borrowed now).
            let active = (wp as u32 & 0xffff) != WA_INACTIVE;
            FOCUS.set(Some(active));
            if !active {
                // The hosted element typing in it keeps the keyboard across Alt+Tab (D-057).
                let f = unsafe { GetFocus() };
                let mut kept = CHILD_FOCUS.get();
                kept.deactivated(
                    f as usize,
                    hwnd as usize,
                    !f.is_null() && unsafe { IsChild(hwnd, f) } != 0,
                );
                CHILD_FOCUS.set(kept);
                alt(AltKeys::other_input);
                with_app(|a| a.close_popups_on_deactivate());
                run_actions();
            }
            sync_window();
            if active {
                // A click's activation is sent while Windows is still taking the click from the
                // queue, so `GetMessagePos` can hold the message before it, not the click: the pointer
                // as it is now is where the click is (read, never moved).
                let click = ((wp as u32 & 0xffff) == WA_CLICKACTIVE).then(|| {
                    let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
                    unsafe { GetCursorPos(&mut p) };
                    (p.x, p.y)
                });
                let mut kept = CHILD_FOCUS.get();
                let back = kept.activated((wp >> 16) & 0xffff != 0, click, &WinFocusEnv);
                CHILD_FOCUS.set(kept);
                if let Some(w) = back {
                    unsafe { SetFocus(w as HWND) };
                    // DefWindowProc would give the keyboard to this window instead.
                    return Some(0);
                }
            }
            None
        }
        WM_CANCELMODE | WM_ENTERSIZEMOVE | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
            with_app(|a| a.close_popups_on_deactivate());
            run_actions();
            None
        }
        // Files and folders dropped from Explorer: foobar2000 adds them where they fell (D-036).
        // The handle is released before anything runs, so an add's own dialogs find it gone.
        WM_DROPFILES => {
            let hdrop = wp as windows_sys::Win32::UI::Shell::HDROP;
            // SAFETY: the message's handle, released just after.
            let (paths, x, y) = unsafe { read_drop(hdrop) };
            unsafe { windows_sys::Win32::UI::Shell::DragFinish(hdrop) };
            if with_app(|a| a.files_dropped(paths, x, y)).is_none() {
                DROP_LEFT.set(true);
            }
            run_actions();
            sync_window();
            Some(0)
        }
        // A file drag over the window (D-051): the marker where the drop would insert, the same
        // one a row drag shows, and the same answer the drop uses.
        WM_DROP_OVER => {
            let (x, y) = (wp as isize as i32, lp as i32);
            with_app(|a| a.files_drag_over(x, y));
            sync_window();
            Some(0)
        }
        // The drag left, or its source cancelled it (Escape is the source's): the marker goes.
        WM_DROP_LEAVE => {
            if with_app(|a| a.files_drag_leave()).is_none() {
                DROP_LEFT.set(true);
            }
            sync_window();
            Some(0)
        }
        // A file drag's drop: the target read its names just before this message.
        WM_DROP_FILES => {
            let (x, y) = (wp as isize as i32, lp as i32);
            let paths = PENDING_DROP
                .with(|p| p.borrow_mut().take())
                .unwrap_or_default();
            if with_app(|a| a.files_dropped(paths, x, y)).is_none() {
                DROP_LEFT.set(true);
            }
            run_actions();
            sync_window();
            Some(0)
        }
        WM_CAPTURECHANGED => {
            // Capture went to another window (Alt+Tab, a dialog): the drag cannot continue. A
            // drag out's own loop takes it too, and that ends nothing (D-200).
            if lp != hwnd as isize && !drag_out::running() {
                TEST_DOWN.set(false);
                if with_app(|a| a.cancel_drag()).is_none() {
                    CAPTURE_LOST.set(true);
                }
                sync_cursor(hwnd);
                sync_window();
            }
            None
        }
        WM_NCDESTROY => {
            thumb_buttons::shutdown();
            CAPTURE_LOST.set(false);
            DROP_LEFT.set(false);
            SCROLLBAR_CANCEL_PENDING.set(false);
            unsafe {
                KillTimer(hwnd, TIMER_ID);
                KillTimer(hwnd, DWELL_ID);
                KillTimer(hwnd, TIP_ID);
            }
            kill_deadline_timer(hwnd, SCROLLBAR_ID);
            stop_clock();
            TIMER_ON.set(false);
            DWELL_ARMED.set(None);
            TIP_ARMED.set(None);
            SCROLLBAR_ARMED.set(None);
            HWND_MAIN.set(0);
            None
        }
        WM_MOUSEWHEEL => {
            alt(AltKeys::other_input);
            // Wheel coordinates are in screen space.
            let mut pt = windows_sys::Win32::Foundation::POINT {
                x: lo_i16(lp),
                y: hi_i16(lp),
            };
            unsafe { ScreenToClient(hwnd, &mut pt) };
            let delta = hi_i16(wp as isize) as f32 / 120.0;
            with_app(|a| a.wheel(pt.x, pt.y, delta));
            run_actions();
            Some(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wp as u32;
            // A key held down has its high bit set. WM_SYSKEYDOWN is Alt (or F10) by definition.
            let repeat = (lp as usize) & (1 << 30) != 0;
            // Taken until shown otherwise: only a key nobody used clears it, at the end.
            KEY_TAKEN.set(true);
            // The key that closed a popup does not auto-repeat into the list underneath it.
            if swallow_repeat(SWALLOW.get(), vk, repeat) {
                return Some(0);
            }
            SWALLOW.set(None);
            LAST_KEY.set(vk);
            let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k as i32) } < 0;
            // Alt alone so far, or another key with it (which makes its release no tap); Ctrl
            // with it is AltGr or a Ctrl+Alt chord, never a tap.
            alt(|k| k.down(vk, repeat, held(VK_CONTROL)));
            let mods = message_key_mods(
                msg,
                vk,
                crate::ui::Mods {
                    shift: held(VK_SHIFT),
                    ctrl: held(VK_CONTROL),
                    alt: held(VK_MENU),
                },
            );
            let open = with_app(|a| a.popup_open()).unwrap_or(false);
            let depth = with_app(|a| a.text_popup_depth()).unwrap_or(0);
            // The Look dialog and the command palette hold the keyboard: none of their keys is
            // one of foobar2000's shortcuts.
            let dialog = with_app(|a| a.modal_form_open() || a.palette_open()).unwrap_or(false);
            let consumed = with_app(|a| a.key_down(vk, mods)).unwrap_or(false);
            if (open && !with_app(|a| a.popup_open()).unwrap_or(true))
                || (depth > 0 && with_app(|a| a.text_popup_depth()).is_some_and(|now| now < depth))
            {
                SWALLOW.set(Some(vk));
            }
            if msg == WM_SYSKEYDOWN && consumed {
                alt(|k| k.sys_down_taken(vk, true, false));
            }
            if consumed {
                run_actions();
                sync_cursor(hwnd);
                return Some(0);
            }
            sync_window(); // the popup may just have been closed by a key we pass through
            match pass_key(dialog, vk, mods) {
                Passed::System => None,
                Passed::Shortcut => {
                    if msg == WM_SYSKEYDOWN {
                        alt(|k| k.sys_down_taken(vk, false, true));
                    }
                    Some(0)
                }
                Passed::Own => {
                    run_actions();
                    Some(0)
                }
                Passed::Nobody => {
                    KEY_TAKEN.set(false);
                    None
                }
            }
        }
        notify_icon::WM_TRAY => {
            notify_icon::message(hwnd, wp);
            Some(0)
        }
        // Minimize hides to the notification area when the look says so (D-110).
        WM_SYSCOMMAND if (wp & 0xFFF0) as u32 == SC_MINIMIZE && minimize_hides() => {
            notify_icon::hide_to_tray(hwnd);
            Some(0)
        }
        WM_CLOSE => {
            // Close hides to the notification area when the look says so (D-110); otherwise
            // closing the main window quits foobar2000, and the core then calls shutdown().
            match close_route() {
                crate::tray::CloseRoute::Hide => notify_icon::hide_to_tray(hwnd),
                crate::tray::CloseRoute::Exit => host::cmd(host::CMD_EXIT),
            }
            Some(0)
        }
        // The buttons under the taskbar's preview (D-264).
        WM_COMMAND
            if ((wp >> 16) & 0xFFFF) as u32 == windows_sys::Win32::UI::Shell::THBN_CLICKED =>
        {
            thumb_buttons::clicked((wp & 0xFFFF) as u32).then_some(0)
        }
        thumb_buttons::WM_THUMBS => {
            thumb_buttons::run(hwnd);
            Some(0)
        }
        m if thumb_buttons::is_created(m) => {
            thumb_buttons::created(hwnd);
            Some(0)
        }
        // Explorer started again: the icon is made anew (D-114).
        m if m != 0 && m == TASKBAR_CREATED.get() => {
            notify_icon::taskbar_created(hwnd);
            Some(0)
        }
        WM_EXITSIZEMOVE => {
            unsafe { save_placement(hwnd) };
            // Moved to another monitor, perhaps: its rate (D-148).
            sync_period(hwnd);
            None
        }
        _ => None,
    }
}

/// The part of a frosted area (x0, y0, x1, y1) inside the paint's update rectangle `paint`
/// (left, top, right, bottom): only that is keyed and sent, so a frame of the spectrum's pane alone
/// does not key the whole chrome (D-040). None when they do not meet.
fn area_in_paint(
    area: (usize, usize, usize, usize),
    paint: [i32; 4],
) -> Option<(usize, usize, usize, usize)> {
    let p = paint.map(|v| v.max(0) as usize);
    let a = (
        area.0.max(p[0]),
        area.1.max(p[1]),
        area.2.min(p[2]),
        area.3.min(p[3]),
    );
    (a.0 < a.2 && a.1 < a.3).then_some(a)
}

/// Where the keyed areas go on the window, as `keyed_area` clamps them (x, y, w, h, device px):
/// what the opaque blit leaves out.
fn frost_cuts(width: u32, height: u32, areas: &[(usize, usize, usize, usize)]) -> Vec<[i32; 4]> {
    areas
        .iter()
        .filter_map(|a| {
            let (x1, y1) = (a.2.min(width as usize), a.3.min(height as usize));
            (a.0 < x1 && a.1 < y1)
                .then(|| [a.0 as i32, a.1 as i32, (x1 - a.0) as i32, (y1 - a.1) as i32])
        })
        .collect()
}

/// The pixels of `area` (device px, clamped to the frame) as they go to the window: copied out of
/// the frame into `buf` and keyed out by `key` (given the pixels and the clamped area); the frame
/// is left as drawn. Returns where they go and their size, None for an area with nothing in it.
fn keyed_area(
    bmp: &mdshared_text::Bitmap,
    area: (usize, usize, usize, usize),
    key: impl FnOnce(&mut [u32], (usize, usize, usize, usize)),
    buf: &mut Vec<u32>,
) -> Option<(usize, usize, usize, usize)> {
    let stride = bmp.width as usize;
    let (x0, y0) = (area.0, area.1);
    let (x1, y1) = (area.2.min(stride), area.3.min(bmp.height as usize));
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    buf.clear();
    for y in y0..y1 {
        let row = &bmp.pixels[(y * stride + x0) * 4..(y * stride + x1) * 4];
        buf.extend(
            row.as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c)),
        );
    }
    key(buf, (x0, y0, x1, y1));
    Some((x0, y0, w, h))
}

/// The frosted areas of the frame just blitted, sent again with the flat colour of the chrome
/// taken out (shared `frost::key_out`), so the backdrop behind the window shows through them. The
/// bitmap itself is left as it was drawn. Nothing is done while the chrome is not frosted.
unsafe fn blit_frosted(hdc: HDC, app: &App, paint: [i32; 4]) {
    if app.frosted().is_none() {
        KEYED.with(|k| {
            let mut k = k.borrow_mut();
            if k.capacity() > 0 {
                *k = Vec::new();
            }
        });
        return;
    };
    let bmp = app.bitmap();
    // Each area once, each pixel keyed with its layer's key: the bars, the panes, the playlist
    // (with Cards the cards lie in the bars' area and are keyed inside it, `App::key_sent`).
    KEYED.with(|k| {
        let mut buf = k.borrow_mut();
        for area in app
            .frost_sends()
            .into_iter()
            .filter_map(|a| area_in_paint(a, paint))
        {
            let key = |b: &mut [u32], a| app.key_sent(a, b);
            let Some((x0, y0, w, h)) = keyed_area(bmp, area, key, &mut buf) else {
                continue;
            };
            let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w as i32;
            bi.bmiHeader.biHeight = -(h as i32);
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            unsafe {
                SetDIBitsToDevice(
                    hdc,
                    x0 as i32,
                    y0 as i32,
                    w as u32,
                    h as u32,
                    0,
                    0,
                    0,
                    h as u32,
                    buf.as_ptr().cast(),
                    &bi,
                    DIB_RGB_COLORS,
                );
            }
        }
    });
}

/// The pixel `sync_window` marks to ask for a paint.
const ASK: RECT = RECT {
    left: 0,
    top: 0,
    right: 1,
    bottom: 1,
};

/// Whether something of the window `marked` for this paint was uncovered by Windows, and is not
/// only the pixel the paint was `asked` for with (D-263).
fn uncovered(asked: bool, marked: &RECT) -> bool {
    let r = |r: &RECT| [r.left, r.top, r.right, r.bottom];
    marked.left < marked.right && marked.top < marked.bottom && !(asked && r(marked) == r(&ASK))
}

/// The parts (left, top, right, bottom) a paint sends: what the frame changed (x, y, w, h), each
/// on its own, or all of the update rectangle `paint` when Windows uncovered something too (D-263).
fn paint_parts(exposed: bool, changed: &[[i32; 4]], paint: [i32; 4]) -> Vec<[i32; 4]> {
    if paint[0] >= paint[2] || paint[1] >= paint[3] {
        return Vec::new();
    }
    let parts: Vec<_> = changed
        .iter()
        .map(|[x, y, w, h]| [*x, *y, x + w, y + h])
        .collect();
    // Uncovered between the two looks at it: outside what the frame changed.
    let within = |i: usize, low: bool| {
        let edge = parts.iter().map(|p| p[i]);
        if low {
            edge.min().is_some_and(|v| v <= paint[i])
        } else {
            edge.max().is_some_and(|v| v >= paint[i])
        }
    };
    if exposed || !(within(0, true) && within(1, true) && within(2, false) && within(3, false)) {
        return vec![paint];
    }
    parts
}

/// The rows of the frame a paint covers (`paint`: left, top, right, bottom): the first and how
/// many, clamped to the frame. A step of the seek bar or the spectrum sends its band alone, not
/// the whole frame clipped (D-043).
fn paint_rows(height: u32, paint: [i32; 4]) -> (u32, u32) {
    let h = height.min(i32::MAX as u32) as i32;
    let top = paint[1].clamp(0, h) as u32;
    let bottom = paint[3].clamp(0, h) as u32;
    (top, bottom.saturating_sub(top))
}

/// The frame to the window within `paint`, but for `cuts` (x, y, w, h), which `blit_frosted`
/// sends keyed.
unsafe fn blit(hdc: HDC, bmp: &mdshared_text::Bitmap, cuts: &[[i32; 4]], paint: [i32; 4]) {
    let (top, rows) = paint_rows(bmp.height, paint);
    // Its columns, the same way.
    let (left, cols) = paint_rows(bmp.width, [paint[1], paint[0], paint[3], paint[2]]);
    if rows == 0 || cols == 0 {
        return;
    }
    let saved = if cuts.is_empty() {
        0
    } else {
        let saved = unsafe { SaveDC(hdc) };
        for c in cuts {
            unsafe { ExcludeClipRect(hdc, c[0], c[1], c[0] + c[2], c[1] + c[3]) };
        }
        saved
    };
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = bmp.width as i32;
    // Top-down, and starting at the paint's first row: those rows alone are converted and sent.
    bi.bmiHeader.biHeight = -(rows as i32);
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let start = top as usize * bmp.width as usize * 4;
    let len = rows as usize * bmp.width as usize * 4;
    let Some(from) = bmp.pixels.get(start..start + len) else {
        return;
    };
    unsafe {
        SetDIBitsToDevice(
            hdc,
            left as i32,
            top as i32,
            cols,
            rows,
            left as i32,
            0,
            0,
            rows,
            from.as_ptr().cast(),
            &bi,
            DIB_RGB_COLORS,
        );
        if saved != 0 {
            RestoreDC(hdc, saved);
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn startup_presents_before_registering_drops_and_hidden_windows_still_register() {
        for visible in [true, false] {
            let events = RefCell::new(Vec::new());
            present_then_register(
                visible,
                || events.borrow_mut().push("paint"),
                || events.borrow_mut().push("register"),
            );
            events.borrow_mut().push("returned");
            let expected: &[&str] = if visible {
                &["paint", "register", "returned"]
            } else {
                &["register", "returned"]
            };
            assert_eq!(&*events.borrow(), expected);
        }
    }

    // HWND_MESSAGE is a pseudo-handle, never a desktop window. Only the native
    // invalidation is recorded. Dispatch, the gate, App and its fake host are real.
    fn hosted_fixture() {
        host::fake::reset();
        let guid = "5b652d25-ce44-4737-99bb-a3cf2aeb35cc";
        host::fake::with(|h| {
            h.dui
                .push((guid.into(), "Console".into(), "Utility".into()));
            h.layout = format!("(mdplay-layout 1 (slot dui.{guid}))");
        });
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 320, 200)));
        HOSTED_READY.set(false);
        HOSTED_PAINT_REQUESTED.set(false);
    }

    fn hosted_count() -> usize {
        host::fake::with(|h| h.dui_live.len())
    }

    fn dispatch_requested_paint() {
        assert!(HOSTED_PAINT_REQUESTED.take(), "a paint was requested");
        handle(HWND_MESSAGE, WM_PAINT, 0, 0);
    }

    #[test]
    fn startup_paint_waits_then_creates_the_hosted_child() {
        hosted_fixture();
        handle(HWND_MESSAGE, WM_PAINT, 0, 0);
        assert_eq!(
            hosted_count(),
            0,
            "early paint must leave the child uncreated"
        );
        handle(HWND_MESSAGE, WM_HOST_INITIALIZED, 0, 0);
        // The window was hidden at readiness. Showing it dispatches an ordinary paint.
        handle(HWND_MESSAGE, WM_PAINT, 0, 0);
        assert_eq!(
            hosted_count(),
            1,
            "the posted readiness opens the paint gate"
        );
    }

    #[test]
    fn startup_readiness_while_borrowed_requests_a_later_paint() {
        hosted_fixture();
        APP.with(|app| {
            let _held = app.borrow_mut();
            handle(HWND_MESSAGE, WM_HOST_INITIALIZED, 0, 0);
        });
        dispatch_requested_paint();
        assert_eq!(hosted_count(), 1);
    }

    #[test]
    fn shutdown_in_first_paint_cancels_ready_before_drop_registration() {
        unsafe extern "system" fn stop_on_paint(
            _: HWND,
            msg: u32,
            _: WPARAM,
            _: LPARAM,
            result: *mut LRESULT,
        ) -> i32 {
            if msg == WM_PAINT {
                HOOK.set(None);
                crate::mdp_ui_shutdown();
                unsafe { *result = 0 };
                return 1;
            }
            0
        }

        host::fake::reset();
        crate::test_clipboard::with_real_windows(|| {
            let hwnd = crate::mdp_ui_init(None, 0);
            assert!(!hwnd.is_null());
            HOOK.set(Some(stop_on_paint));
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            let ready = crate::mdp_ui_ready();
            let survived = unsafe { IsWindow(hwnd) } != 0;
            if survived {
                crate::mdp_ui_shutdown();
            }
            assert!(!survived);
            assert_eq!(ready, 0, "the shim must not return a destroyed window");
            assert!(!OLE_OWNED.get(), "drop setup ran after shutdown");
        });
    }

    #[test]
    fn hosted_fallback_after_dpi_change_creates_with_current_theme() {
        hosted_fixture();
        host::fake::with(|h| h.calls.clear());
        let bounds = RECT {
            left: 0,
            top: 0,
            right: 320,
            bottom: 200,
        };
        APP.with(|slot| {
            let _held = slot.borrow_mut();
            handle(
                HWND_MESSAGE,
                WM_DPICHANGED,
                144,
                (&bounds as *const RECT) as LPARAM,
            );
            handle(HWND_MESSAGE, WM_HOST_INITIALIZED, 0, 0);
        });
        assert_eq!(hosted_count(), 0);
        dispatch_requested_paint();
        host::fake::with(|h| {
            let theme = h
                .calls
                .iter()
                .position(|c| c.starts_with("dui_theme ") && c.ends_with(" 20 18"))
                .unwrap();
            let child = h
                .calls
                .iter()
                .position(|c| c.starts_with("dui_create "))
                .unwrap();
            assert!(theme < child, "{:?}", h.calls);
        });
        assert_eq!(hosted_count(), 1);
    }

    #[test]
    fn startup_refused_post_wakes_hosted_paint() {
        hosted_fixture();
        // A pseudo-handle cannot receive a posted message. Exercise the real Win32 refusal.
        HWND_MAIN.set(HWND_MESSAGE as isize);
        host_initialized();
        HWND_MAIN.set(0);
        dispatch_requested_paint();
        assert_eq!(hosted_count(), 1);
    }

    #[test]
    fn startup_drop_trace_reports_the_actual_api_result() {
        for (result, expected) in [
            (Ok(()), "registered"),
            (
                Err(("OleInitialize", 0x80010106u32 as i32)),
                "failed OleInitialize 0x80010106",
            ),
            (
                Err(("RegisterDragDrop", E_FAIL)),
                "failed RegisterDragDrop 0x80004005",
            ),
        ] {
            host::fake::reset();
            setup_drops(HWND_MESSAGE, true, |_| result);
            host::fake::with(|h| {
                assert_eq!(h.calls.len(), 1);
                let trace = h.calls[0].strip_prefix("mdplay: startup drop ").unwrap();
                let (ms, outcome) = trace.split_once(" ms ").unwrap();
                assert!(ms.parse::<f64>().unwrap() >= 0.0);
                assert_eq!(outcome, expected);
            });
        }
    }

    #[test]
    fn close_and_minimize_follow_the_look_while_the_app_cannot_be_read() {
        use crate::tray::{CloseRoute, TrayShow, WindowClose};
        // No app to read, as when the close comes re-entrantly with the app borrowed: "Close
        // hides" still hides, never exits foobar2000 (D-114).
        assert!(with_app(|_| ()).is_none());
        WINDOW_LOOK.set((WindowClose::CloseHides, TrayShow::WhenHidden));
        assert_eq!(close_route(), CloseRoute::Hide);
        assert!(!minimize_hides());
        WINDOW_LOOK.set((WindowClose::MinimizeHides, TrayShow::Always));
        assert_eq!(close_route(), CloseRoute::Exit);
        assert!(minimize_hides());
        WINDOW_LOOK.set((WindowClose::Exits, TrayShow::WhenHidden));
        assert_eq!(close_route(), CloseRoute::Exit);
        assert!(!minimize_hides());
    }
    use super::*;

    /// The modifiers of a mouse message come from its wParam: MK_SHIFT and MK_CONTROL, never Alt.
    #[test]
    fn mouse_mods_reads_shift_and_ctrl_from_wparam() {
        let m = mouse_mods(0x4);
        assert!(m.shift && !m.ctrl && !m.alt);
        let m = mouse_mods(0x8);
        assert!(!m.shift && m.ctrl && !m.alt);
        let m = mouse_mods(0x1 | 0x2);
        assert!(!m.shift && !m.ctrl && !m.alt);
        let m = mouse_mods(0x4 | 0x8 | 0x1);
        assert!(m.shift && m.ctrl && !m.alt);
    }

    #[test]
    fn an_event_the_app_could_not_take_is_delivered_on_the_next_turn() {
        take_latched();
        latch(host::EV_GROUPS, 0.0);
        latch(host::EV_PLAYLIST, 0.0);
        latch(host::EV_GROUPS, 0.0);
        // Not a latched kind: a re-read the next refresh does anyway.
        latch(5, 0.0);
        assert_eq!(
            take_latched(),
            [(host::EV_PLAYLIST, 0.0), (host::EV_GROUPS, 0.0)]
        );
        assert!(take_latched().is_empty(), "delivered once");
        latch(host::EV_SELECTION, 0.0);
        assert_eq!(take_latched(), [(host::EV_SELECTION, 0.0)]);
        // The playlists are read again only after their own event (D-037): it is kept too.
        latch(host::EV_PLAYLISTS, 0.0);
        assert_eq!(take_latched(), [(host::EV_PLAYLISTS, 0.0)]);
    }

    #[test]
    fn a_hosted_elements_cursor_is_its_own_and_a_press_on_mdplay_takes_the_keys_back() {
        let me = 0x1000;
        let child = 0x2000;
        assert!(cursor_is_ours(me, HTCLIENT as isize, me));
        assert!(
            !cursor_is_ours(child, HTCLIENT as isize, me),
            "over a hosted element"
        );
        assert!(
            !cursor_is_ours(me, HTCAPTION as isize, me),
            "the caption keeps Windows' own"
        );
        // The hit code is the low word; the high word is the mouse message.
        assert!(cursor_is_ours(
            me,
            (WM_MOUSEMOVE as isize) << 16 | HTCLIENT as isize,
            me
        ));
        assert!(focus_wanted(child, me, true), "the element has the keys");
        assert!(
            !focus_wanted(me, me, false),
            "already mdplay's: no WM_SETFOCUS churn"
        );
        assert!(
            !focus_wanted(0, me, false),
            "inactive or off-screen: not taken"
        );
        assert!(
            !focus_wanted(0x3000, me, false),
            "another window's focus is not ours"
        );
    }

    #[test]
    fn a_hosted_element_with_the_keyboard_gets_it_back_when_the_window_is_activated_again() {
        /// Hosted windows that are still there, and the rectangle of each (screen px).
        struct Env(Vec<(usize, (i32, i32, i32, i32))>);
        impl FocusEnv for Env {
            fn owned(&self, wnd: usize) -> bool {
                self.0.iter().any(|(w, _)| *w == wnd)
            }
            fn over(&self, wnd: usize, p: (i32, i32)) -> bool {
                self.0.iter().any(|(w, (x0, y0, x1, y1))| {
                    *w == wnd && p.0 >= *x0 && p.0 < *x1 && p.1 >= *y0 && p.1 < *y1
                })
            }
        }
        let me = 0x1000usize;
        let child = 0x2000usize;
        let env = Env(vec![(child, (100, 100, 300, 300))]);
        let gone = Env(Vec::new());
        let deactivated = |focus: usize, inside: bool| {
            let mut k = KeptFocus::default();
            k.deactivated(focus, me, inside);
            k
        };

        // Deactivated while the element's search box had the keys, activated again: it gets them.
        let mut k = deactivated(child, true);
        assert_eq!(k.activated(false, None, &env), Some(child));
        assert_eq!(k, KeptFocus(0), "given back once");
        // mdplay's own window, no focus, or a window that is not mdplay's: nothing kept, so
        // DefWindowProc gives the keyboard to mdplay as before.
        for (f, inside) in [(me, false), (0, false), (0x3000, false)] {
            assert_eq!(deactivated(f, inside).activated(false, None, &env), None);
        }
        // Its slot removed or its tab put behind meanwhile (not a shown, enabled hosted window).
        assert_eq!(deactivated(child, true).activated(false, None, &gone), None);

        // Activated minimized: kept, and given back when the window is shown again while active.
        let mut k = deactivated(child, true);
        assert_eq!(k.activated(true, None, &env), None);
        assert_eq!(k, KeptFocus(child));
        assert_eq!(k.restored(false, &env), None, "restored but not active");
        assert_eq!(k.restored(true, &env), Some(child));
        assert_eq!(
            k.restored(true, &env),
            None,
            "an ordinary resize later: nothing"
        );

        // Activated by a click: only a click on the element itself gives it back; a click on
        // mdplay's own panes leaves the keyboard to mdplay.
        assert_eq!(
            deactivated(child, true).activated(false, Some((150, 150)), &env),
            Some(child)
        );
        let mut k = deactivated(child, true);
        assert_eq!(k.activated(false, Some((50, 50)), &env), None);
        assert_eq!(
            k,
            KeptFocus(0),
            "the click decided: nothing left to give back"
        );
    }

    #[test]
    fn cursor_sync_only_applies_changes_over_our_client_hit() {
        let change = |hit| cursor_change(Cursor::Text, Cursor::Arrow, || hit);
        assert_eq!(change(Some(HTCLIENT)), Some(Cursor::Arrow));
        assert_eq!(change(Some(HTCAPTION)), None);
        assert_eq!(change(Some(HTMAXBUTTON)), None);
        assert_eq!(change(None), None, "a child or another window");
        assert_eq!(
            cursor_change(Cursor::Arrow, Cursor::Arrow, || panic!("no hit needed")),
            None
        );
    }

    #[test]
    fn the_offscreen_setting_is_read_once_even_when_disabled() {
        for enabled in [false, true] {
            let cache = OnceLock::new();
            assert_eq!(cached_offscreen(&cache, || enabled), enabled);
            assert_eq!(cached_offscreen(&cache, || !enabled), enabled);
        }
    }

    #[test]
    fn the_palette_edit_menu_accepts_system_shift_f10_and_the_apps_key() {
        use crate::ui::Mods;
        let f10 = u32::from(VK_F10);
        let shift = Mods {
            shift: true,
            ..Mods::NONE
        };
        APP.with(|a| *a.borrow_mut() = None);
        assert!(message_key_mods(WM_SYSKEYDOWN, f10, shift).alt);
        install_app();
        crate::host::fake::fake_main_menus();
        assert_eq!(
            with_app(|a| {
                assert!(a.key_unclaimed(
                    0x50,
                    Mods {
                        ctrl: true,
                        ..shift
                    }
                ));
                a.apply_actions();
                a.paint();
                a.palette_open()
            }),
            Some(true)
        );
        let held_alt = Mods { alt: true, ..shift };
        assert!(message_key_mods(WM_SYSKEYDOWN, f10, held_alt).alt);
        for (msg, vk, held) in [
            (WM_SYSKEYDOWN, f10, shift),
            (WM_KEYDOWN, u32::from(VK_APPS), Mods::NONE),
        ] {
            crate::test_clipboard::clear();
            let probes = crate::test_clipboard::probes();
            let mods = message_key_mods(msg, vk, held);
            with_app(|a| {
                assert!(a.key_down(vk, mods), "{msg:#x}/{vk:#x} was not consumed");
                assert_eq!(
                    crate::test_clipboard::probes(),
                    probes + 1,
                    "{msg:#x}/{vk:#x} did not open the edit menu"
                );
                assert!(a.key_down(u32::from(VK_ESCAPE), Mods::NONE));
                assert!(a.palette_open(), "Escape closed only the edit menu");
            })
            .unwrap();
        }
        APP.with(|a| *a.borrow_mut() = None);
    }

    #[test]
    fn a_show_now_playing_asked_for_while_the_app_is_borrowed_is_kept_then_applied() {
        // foobar2000 can ask from inside one of mdplay's own handlers, where the app is borrowed:
        // the request is latched, survives a turn that could not apply it, and is applied on the
        // next turn once the app is free (D-050).
        install_app();
        crate::host::fake::reset();
        crate::host::fake::fake_playlists(2);
        crate::host::fake::with(|h| {
            h.pl = (0..200).map(|i| format!("Item {i}")).collect();
            h.pl_selected = vec![false; 200];
            h.pl_focus = -1;
            h.pls_active = 0;
            h.pls_playing = 1;
            h.pl_playing = 120;
        });
        let kept = with_app(|a| {
            a.refresh();
            // Borrowed here: a direct call would be dropped, the latch keeps it.
            show_now_playing();
            PENDING_SHOW_NOW.get()
        });
        assert_eq!(kept, Some(true), "the request is kept while borrowed");
        // A turn that finds the app borrowed applies nothing and keeps the latch: it must survive
        // until the app is free, not be dropped on the first attempt.
        let still = with_app(|_a| apply_show_now());
        assert_eq!(still, Some(false), "not applied while borrowed");
        assert!(PENDING_SHOW_NOW.get(), "and kept for the next turn");
        // Free now: the latch is applied, and the action it queued is waiting to run.
        assert!(apply_show_now(), "applied once the app is free");
        assert!(!PENDING_SHOW_NOW.get(), "the latch is empty again");
        let queued = with_app(|a| {
            a.pending
                .iter()
                .any(|x| matches!(x, Action::ShowNowPlaying))
        });
        assert_eq!(queued, Some(true), "show now playing is queued");
        run_actions();
        // The action made the playing playlist active: the request reached the app and the host.
        let calls = crate::host::fake::with(|h| h.calls.clone());
        assert!(calls.contains(&"pls_activate 1".to_string()), "{calls:?}");
    }

    #[test]
    fn only_the_frosted_part_inside_the_update_rectangle_is_keyed_and_sent() {
        let bars = (0, 0, 1100, 100);
        // A frame of a pane below the bars: nothing of them.
        assert_eq!(area_in_paint(bars, [275, 530, 1100, 674]), None);
        // A pane reaching into them: that part.
        assert_eq!(
            area_in_paint(bars, [200, 80, 400, 300]),
            Some((200, 80, 400, 100))
        );
        // The whole window: all of it; an empty or negative rectangle: nothing past its edges.
        assert_eq!(area_in_paint(bars, [0, 0, 1100, 700]), Some(bars));
        assert_eq!(area_in_paint(bars, [-5, -5, 0, 0]), None);
    }

    #[test]
    fn the_opaque_blit_leaves_out_exactly_what_is_sent_keyed() {
        let mut bmp = mdshared_text::Bitmap::new(100, 60);
        bmp.pixels.fill(0x40);
        let key = mdshared_ui::frost::Key::new([20, 20, 20], 0);
        let areas = [
            (0, 0, 100, 20),   // the bars
            (10, 50, 140, 90), // reaching past the frame: clamped
            (30, 70, 40, 80),  // below it: nothing
            (5, 5, 5, 9),      // empty
        ];
        let cuts = frost_cuts(100, 60, &areas);
        let mut buf = Vec::new();
        let keyed: Vec<[i32; 4]> = areas
            .iter()
            .filter_map(|a| keyed_area(&bmp, *a, one(&key), &mut buf))
            .map(|(x, y, w, h)| [x as i32, y as i32, w as i32, h as i32])
            .collect();
        assert_eq!(cuts, keyed);
        assert_eq!(cuts, [[0, 0, 100, 20], [10, 50, 90, 10]]);
    }

    #[test]
    fn the_dwell_timer_arms_rearms_and_kills() {
        assert_eq!(dwell_change(None, None), DwellOp::Keep);
        assert_eq!(dwell_change(Some((0, 2)), Some((0, 2))), DwellOp::Keep);
        assert_eq!(dwell_change(None, Some((0, 2))), DwellOp::Arm);
        assert_eq!(dwell_change(Some((0, 2)), Some((0, 3))), DwellOp::Arm);
        assert_eq!(dwell_change(Some((1, 0)), Some((0, 3))), DwellOp::Arm);
        assert_eq!(dwell_change(Some((0, 2)), None), DwellOp::Kill);
        assert_eq!(dwell_change(None, None), DwellOp::Keep);
    }

    /// A `WM_CONTEXTMENU` `lParam` for a point, as Windows packs it.
    fn point_param(x: i32, y: i32) -> isize {
        (x as isize & 0xffff) | ((y as isize & 0xffff) << 16)
    }

    #[test]
    fn a_context_point_is_read_in_client_pixels_not_the_screen_ones_it_arrives_in() {
        // The client area starts at (100, 50) on screen and is 800 x 600. A press 50 px in and
        // 30 px down is (150, 80) in the message; the menu must be drawn at (50, 30), and passing
        // the screen point through would put it 100 px right and 50 px low of the pointer.
        let (origin, size) = ((100, 50), (800, 600));
        assert_eq!(
            context_point(point_param(150, 80), origin, size),
            (CtxRoute::At, Some((50, 30)))
        );
        // The client's own corner is (0, 0), not (100, 50).
        assert_eq!(
            context_point(point_param(100, 50), origin, size),
            (CtxRoute::At, Some((0, 0)))
        );
        // The keyboard's request has no point at all.
        assert_eq!(context_point(-1, origin, size), (CtxRoute::Key, None));
        // On the caption (above the client), left of it, and past its right or bottom edge: the
        // frame's, so DefWindowProc's system menu.
        for (sx, sy) in [(150, 20), (99, 80), (1200, 80), (150, 700)] {
            assert_eq!(
                context_point(point_param(sx, sy), origin, size),
                (CtxRoute::Default, None),
                "screen ({sx}, {sy})"
            );
        }
        // A window at the screen's origin reads the same points unchanged.
        assert_eq!(
            context_point(point_param(150, 80), (0, 0), size),
            (CtxRoute::At, Some((150, 80)))
        );
    }

    #[test]
    fn the_title_bar_answers_windows_hit_test_with_the_frame_first() {
        // Windows' own answer for its frame wins: the sides, the foot, their corners.
        assert_eq!(custom_hit(HTLEFT, None, NcHit::Caption), HTLEFT);
        assert_eq!(
            custom_hit(HTBOTTOMRIGHT, Some(HTTOP), NcHit::Client),
            HTBOTTOMRIGHT
        );
        // Then the top edge of a restored window.
        assert_eq!(custom_hit(HTCLIENT, Some(HTTOP), NcHit::MaxButton), HTTOP);
        // Then what the app says.
        assert_eq!(custom_hit(HTCLIENT, None, NcHit::Caption), HTCAPTION);
        assert_eq!(custom_hit(HTCLIENT, None, NcHit::MaxButton), HTMAXBUTTON);
        assert_eq!(custom_hit(HTCLIENT, None, NcHit::Client), HTCLIENT);
    }

    #[test]
    fn a_frosted_area_goes_out_keyed_and_the_frame_stays_as_drawn() {
        use mdshared_ui::frost::{Key, MARK};
        let key = Key::new([0x1b, 0x1b, 0x1b], 150);
        let mut bmp = mdshared_text::Bitmap::new(4, 3);
        for (i, px) in bmp.pixels.chunks_mut(4).enumerate() {
            px.copy_from_slice(&[0x1b, 0x1b, 0x1b, if i < 4 { MARK } else { 255 }]);
        }
        let drawn = bmp.pixels.clone();
        let mut buf = Vec::new();
        // The top row is marked: the key colour goes out as the key's emptiest pixel.
        let at = keyed_area(&bmp, (0, 0, 9, 2), one(&key), &mut buf);
        assert_eq!(at, Some((0, 0, 4, 2)), "clamped to the frame");
        assert_eq!(buf.len(), 8);
        assert_eq!(buf[0], key.apply(0x001b_1b1b));
        assert!(buf[0] >> 24 < 255, "the backdrop shows through");
        // The second row is not marked: as drawn.
        assert_eq!(buf[4], 0xff1b_1b1b);
        assert_eq!(bmp.pixels, drawn, "the frame is not changed");
        assert_eq!(keyed_area(&bmp, (2, 5, 4, 9), one(&key), &mut buf), None);
    }

    #[test]
    fn the_client_starts_at_the_windows_top_and_maximized_a_frame_lower() {
        assert_eq!(
            client_top(100, false, 8),
            100,
            "the caption is the client's"
        );
        assert_eq!(client_top(-8, true, 8), 0, "on the monitor's top edge");
    }

    #[test]
    fn a_maximized_window_leaves_a_strip_for_an_auto_hide_taskbar() {
        let r = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let same = autohide_inset(r, [false; 4]);
        assert_eq!(
            (same.left, same.top, same.right, same.bottom),
            (0, 0, 1920, 1080)
        );
        let b = autohide_inset(r, [false, false, false, true]);
        assert_eq!((b.left, b.top, b.right, b.bottom), (0, 0, 1920, 1078));
        let all = autohide_inset(r, [true; 4]);
        assert_eq!(
            (all.left, all.top, all.right, all.bottom),
            (2, 2, 1918, 1078)
        );
    }

    #[test]
    fn a_non_client_move_lights_the_row_only_over_its_caption_and_maximize() {
        assert!(nc_move_feeds(HTCAPTION));
        assert!(nc_move_feeds(HTMAXBUTTON));
        // The resize band over the buttons' top and the frame put the hover out.
        assert!(!nc_move_feeds(HTTOP));
        assert!(!nc_move_feeds(HTTOPRIGHT));
        assert!(!nc_move_feeds(HTLEFT));
    }

    #[test]
    fn a_leave_while_the_pointer_is_still_on_the_window_is_a_move() {
        // From close onto maximize Windows sends the client's leave; from maximize down, the
        // non-client one: the pointer is on mdplay all along.
        assert!(leave_stays(true, HTMAXBUTTON));
        assert!(leave_stays(true, HTCAPTION));
        assert!(leave_stays(true, HTCLIENT));
        assert!(!leave_stays(true, HTTOP), "onto the frame");
        assert!(!leave_stays(false, HTCLIENT), "another window");
    }

    #[test]
    fn the_caption_buttons_send_windows_system_commands() {
        assert_eq!(button_command(WinButton::Min, false), SC_MINIMIZE);
        assert_eq!(button_command(WinButton::Max, false), SC_MAXIMIZE);
        assert_eq!(button_command(WinButton::Max, true), SC_RESTORE);
        assert_eq!(button_command(WinButton::Close, true), SC_CLOSE);
    }

    #[test]
    fn the_smallest_window_under_mdplays_title_bar_has_no_caption_above_its_client() {
        // AdjustWindowRectEx's answer for a 660x260 client with a 31 px caption and 8 px frames.
        let framed = RECT {
            left: -8,
            top: -39,
            right: 668,
            bottom: 268,
        };
        assert_eq!(min_track(framed, false), (676, 307));
        assert_eq!(min_track(framed, true), (676, 268));
    }

    #[test]
    fn a_right_click_on_the_title_bar_is_the_system_menus() {
        assert!(system_menu_at(Some(NcHit::Caption)));
        assert!(system_menu_at(Some(NcHit::MaxButton)));
        assert!(
            !system_menu_at(Some(NcHit::Client)),
            "a title, a button, a pane"
        );
        assert!(!system_menu_at(None), "the app busy");
    }

    #[test]
    fn a_restored_windows_top_edge_resizes_and_a_maximized_ones_does_not() {
        let (w, band) = (1100, 8);
        assert_eq!(top_edge(500, 0, w, band, false), Some(HTTOP));
        assert_eq!(top_edge(500, 7, w, band, false), Some(HTTOP));
        assert_eq!(top_edge(500, 8, w, band, false), None, "below the band");
        assert_eq!(top_edge(3, 2, w, band, false), Some(HTTOPLEFT));
        assert_eq!(top_edge(w - 3, 2, w, band, false), Some(HTTOPRIGHT));
        assert_eq!(top_edge(500, 0, w, band, true), None, "maximized");
        assert_eq!(top_edge(500, -1, w, band, false), None);
    }

    #[test]
    fn only_shift_with_the_menu_key_asks_for_the_full_menu() {
        assert!(keyboard_full(VK_APPS as u32, true));
        assert!(!keyboard_full(VK_APPS as u32, false), "the bare Menu key");
        assert!(
            !keyboard_full(VK_F10 as u32, true),
            "Shift+F10's Shift is the chord's"
        );
        assert!(!keyboard_full(0x70, true), "some other key");
    }

    #[test]
    fn only_the_timers_the_window_needs_are_ever_started() {
        // TIMER_IDS is the whole list: the seekbar's, the submenu hover's, the next frame of
        // something moving, a tooltip's wait and a held track. Reading it here keeps the constant honest
        // if one is added, and every start goes through `set_timer`.
        assert_eq!(
            TIMER_IDS,
            [TIMER_ID, DWELL_ID, ANIM_ID, TIP_ID, SCROLLBAR_ID]
        );
        let mut ids = TIMER_IDS.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), TIMER_IDS.len(), "one id for each timer");
        // `SetTimer` may only be reached through the counting shim: exactly one call in the file,
        // the shim's own.
        let needle = ["Set", "Timer("].concat();
        let calls = include_str!("win.rs").matches(&needle).count();
        assert_eq!(calls, 1, "a timer started outside the shim");
        assert_eq!(
            TIMERS_SEEN.with(|t| t.borrow().len()),
            0,
            "nothing armed yet"
        );
    }

    #[test]
    fn the_submenu_wait_is_the_looks_with_a_floor_and_its_default_when_the_app_is_busy() {
        assert_eq!(dwell_ms(Some(350)), 350);
        assert_eq!(dwell_ms(Some(0)), MENU_DELAY_MIN);
        assert_eq!(dwell_ms(None), 200);
    }

    #[test]
    fn a_frame_is_asked_for_when_it_is_due_never_sooner_than_a_millisecond_nor_later_than_a_second()
    {
        let now = Instant::now();
        assert_eq!(
            frame_delay(now, now + std::time::Duration::from_millis(16)),
            16
        );
        assert_eq!(frame_delay(now, now), 1, "due now");
        assert_eq!(
            frame_delay(now + std::time::Duration::from_millis(5), now),
            1,
            "late"
        );
        assert_eq!(
            frame_delay(now, now + std::time::Duration::from_secs(60)),
            1000
        );
    }

    #[test]
    fn a_frame_that_changed_nothing_waits_for_the_next_still_to_come_and_not_one_past() {
        let now = Instant::now();
        let ms = std::time::Duration::from_millis;
        assert_eq!(still_to_come(now, Some(now + ms(4))), Some(now + ms(4)));
        assert_eq!(still_to_come(now, Some(now)), None);
        assert_eq!(still_to_come(now + ms(1), Some(now)), None);
        assert_eq!(still_to_come(now, None), None);
        assert_eq!(
            frame_source(now, still_to_come(now, Some(now + ms(40)))),
            FrameSource::Timer(40)
        );
        assert_eq!(
            frame_wanted(true, now, Some(now + ms(4))),
            Some(now + ms(4))
        );
        assert_eq!(
            frame_wanted(false, now, Some(now + ms(4))),
            None,
            "minimized or hidden: no frames, as no paints"
        );
    }

    #[test]
    fn the_pixel_a_paint_is_asked_for_with_is_not_taken_for_an_uncovered_window() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        assert!(!uncovered(true, &ASK), "asked for, nothing uncovered");
        assert!(uncovered(false, &ASK), "uncovered, not asked for");
        assert!(uncovered(true, &rect(0, 0, 300, 200)), "both");
        assert!(!uncovered(true, &rect(0, 0, 0, 0)), "nothing marked");
    }

    #[test]
    fn a_paint_sends_what_changed_and_all_of_what_windows_uncovered() {
        let changed = [[0, 0, 128, 32], [900, 600, 100, 64]];
        let hull = [0, 0, 1000, 664];
        let each = vec![[0, 0, 128, 32], [900, 600, 1000, 664]];
        assert_eq!(paint_parts(false, &changed, hull), each, "each on its own");
        assert_eq!(
            paint_parts(false, &changed, [0, 0, 900, 664]),
            each,
            "an element's window over a part of it"
        );
        assert_eq!(paint_parts(true, &changed, hull), [hull], "uncovered too");
        assert_eq!(
            paint_parts(false, &changed, [0, 0, 1100, 664]),
            [[0, 0, 1100, 664]],
            "uncovered since it was asked"
        );
        assert_eq!(paint_parts(false, &[], hull), [hull], "nothing drawn");
        assert!(paint_parts(false, &[], [0; 4]).is_empty(), "nothing at all");
    }

    #[test]
    fn a_paint_sends_its_own_rows_of_the_frame_and_none_outside_it() {
        assert_eq!(
            paint_rows(600, [0, 0, 800, 600]),
            (0, 600),
            "the whole window"
        );
        assert_eq!(
            paint_rows(600, [40, 500, 700, 518]),
            (500, 18),
            "the seek band"
        );
        assert_eq!(
            paint_rows(600, [0, -10, 800, 700]),
            (0, 600),
            "clamped to the frame"
        );
        assert_eq!(
            paint_rows(600, [0, 650, 800, 700]),
            (600, 0),
            "below it: nothing"
        );
        assert_eq!(
            paint_rows(600, [0, 300, 800, 200]),
            (300, 0),
            "an empty paint"
        );
    }

    #[test]
    fn a_frame_due_soon_comes_from_the_clock_a_later_one_from_a_timer_and_none_from_nothing() {
        let now = Instant::now();
        let ms = std::time::Duration::from_millis;
        assert_eq!(frame_source(now, Some(now)), FrameSource::Clock);
        assert_eq!(frame_source(now, Some(now + ms(16))), FrameSource::Clock);
        assert_eq!(frame_source(now, Some(now + ms(25))), FrameSource::Clock);
        assert_eq!(
            frame_source(now, Some(now + ms(26))),
            FrameSource::Timer(26),
            "the clock does not wake twice to wait for one frame"
        );
        assert_eq!(
            frame_source(now, Some(now + ms(267))),
            FrameSource::Timer(267),
            "a long track's next half pixel"
        );
        assert_eq!(frame_source(now, None), FrameSource::Nothing);
    }

    #[test]
    fn a_key_held_after_it_closed_a_menu_does_not_repeat_into_the_list() {
        // The press that closed a popup, held down: its repeats are swallowed.
        assert!(swallow_repeat(Some(0x0D), 0x0D, true));
        // The press itself is not a repeat.
        assert!(!swallow_repeat(Some(0x0D), 0x0D, false));
        assert!(!swallow_repeat(Some(0x0D), 0x1B, true), "another key");
        assert!(!swallow_repeat(None, 0x0D, true), "nothing to swallow");
    }

    #[test]
    fn space_that_closed_a_text_popup_does_not_also_type_into_the_field() {
        let null = std::ptr::null_mut();
        let space = usize::from(b' ');
        SWALLOW.set(Some(u32::from(VK_SPACE)));
        assert_eq!(handle(null, WM_CHAR, space, 0), Some(0));
        handle(null, WM_KEYUP, VK_SPACE.into(), 0);
        assert_eq!(
            handle(null, WM_CHAR, space, 0),
            Some(0),
            "the translated Space can arrive after key-up"
        );
        handle(null, WM_KEYDOWN, VK_SPACE.into(), 0);
        assert_eq!(
            handle(null, WM_CHAR, space, 0),
            None,
            "a fresh press must not keep swallowing Space"
        );
        SWALLOW.set(None);
    }

    /// An app over the fake host with a grouped playlist, installed where `with_app` finds it.
    /// Keys a copied area with one key, as the bars alone are.
    fn one(
        key: &mdshared_ui::frost::Key,
    ) -> impl FnOnce(&mut [u32], (usize, usize, usize, usize)) + '_ {
        move |b, a| {
            let w = a.2 - a.0;
            mdshared_ui::frost::key_out(key, b, w, (0, 0, w, a.3 - a.1));
        }
    }

    thread_local! {
        /// What the fake's clipboard read saw of the app: free (true) or borrowed (false).
        static CLIP_READ_FREE: Cell<Option<bool>> = const { Cell::new(None) };
    }

    fn note_clip_read() {
        CLIP_READ_FREE.set(Some(APP.with(|a| a.try_borrow_mut().is_ok())));
    }

    #[test]
    fn the_clipboard_is_read_for_the_menu_with_the_app_free() {
        take_latched();
        install_app();
        crate::host::fake::fake_menu();
        crate::host::fake::with(|h| {
            h.clip = vec!["X".into()];
            h.on_can_paste = Some(note_clip_read);
        });
        CLIP_READ_FREE.set(None);
        with_app(|a| {
            a.pending.push(Action::CtxOpen {
                x: 40.0,
                y: 40.0,
                full: false,
                keyboard: false,
            })
        });
        run_actions();
        assert_eq!(CLIP_READ_FREE.get(), Some(true), "read outside with_app");
        assert!(with_app(|a| a.popup_open()).unwrap_or(false));
        APP.with(|a| *a.borrow_mut() = None);
    }

    #[test]
    fn every_latched_kind_is_kept_and_delivered_once() {
        take_latched();
        // Each alone comes back alone: a bit past the latch's width would wrap onto another's.
        for &(kind, value) in LATCHED.iter() {
            latch(kind, value);
            assert_eq!(take_latched(), [(kind, value)], "its own bit");
        }
        for &(kind, value) in LATCHED.iter() {
            latch(kind, value);
        }
        let expected: Vec<_> = LATCHED
            .into_iter()
            .filter(|&event| event != (host::EV_PLAYLIST, host::EV_PLAYLIST_INFO))
            .collect();
        assert_eq!(
            take_latched(),
            expected,
            "each kind once, with structural changes first"
        );
        assert!(take_latched().is_empty());
    }

    #[test]
    fn a_held_editing_key_repeats_and_the_palettes_key_does_not() {
        install_app();
        with_app(|a| {
            a.mouse_down(500, 200);
            a.mouse_up(500, 200);
        });
        run_actions();
        SWALLOW.set(None);
        assert_eq!(pass_key(false, 0x2E, crate::ui::Mods::NONE), Passed::Own);
        assert_eq!(SWALLOW.get(), None, "Delete's repeats remove again");
        with_app(|a| a.pending.clear());
        crate::host::fake::fake_main_menus();
        assert_eq!(pass_key(false, 0x50, CTRL_SHIFT), Passed::Own);
        assert_eq!(
            SWALLOW.get(),
            Some(0x50),
            "the palette's opener is held off"
        );
        SWALLOW.set(None);
        APP.with(|a| *a.borrow_mut() = None);
    }

    fn check_preferences_dispatch(finished: bool) {
        let mut app = App::test_preferences_selected();
        if finished {
            app.test_settle_menu();
        } else {
            app.paint();
        }
        APP.with(|slot| *slot.borrow_mut() = Some(app));
        HWND_MAIN.set(HWND_MESSAGE as isize);
        let calls =
            || host::fake::with(|h| h.calls.iter().filter(|c| c.as_str() == "cmd 0").count());
        assert_eq!(calls(), 0);
        for _ in 0..2 {
            if finished {
                sync_window();
            } else {
                handle(HWND_MESSAGE, WM_SHOWWINDOW, 0, 0);
            }
            assert_eq!(calls(), 1);
        }
        HWND_MAIN.set(0);
        APP.with(|slot| *slot.borrow_mut() = None);
    }

    #[test]
    fn window_sync_dispatches_preferences_after_the_last_menu_paint() {
        check_preferences_dispatch(true);
    }

    #[test]
    fn hiding_the_window_dispatches_preferences_during_menu_dismissal() {
        check_preferences_dispatch(false);
    }

    fn install_app() {
        crate::host::fake::reset();
        crate::host::fake::with(|h| {
            h.pl = (0..30).map(|i| format!("Item {i}")).collect();
            h.pl_selected = vec![false; 30];
            h.pl_keys = Some((0..30).map(|i| format!("Album {}", i / 10)).collect());
        });
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        crate::host::fake::with(|h| h.calls.clear());
    }

    #[test]
    fn dwm_colorization_publishes_the_system_accent_before_paint() {
        install_app();
        let hwnd = std::ptr::null_mut();
        let calls = || {
            host::fake::with(|h| std::mem::take(&mut h.calls))
                .into_iter()
                .filter(|call| call.starts_with("dui_theme "))
                .collect::<Vec<_>>()
        };
        with_app(|a| assert!(a.open_look_file("mdplay-look 1\nscheme dark\naccent theme\n")));
        calls();
        handle(hwnd, WM_DWMCOLORIZATIONCOLORCHANGED, 0xff445566, 0);
        assert!(calls().is_empty(), "a theme accent ignores the desktop");
        with_app(|a| assert!(a.open_look_file("mdplay-look 1\nscheme dark\naccent system\n")));
        let before = calls();
        handle(hwnd, WM_DWMCOLORIZATIONCOLORCHANGED, 0xffeeddcc, 0);
        let after = calls();
        assert_eq!(after.len(), 1);
        assert_ne!(before, after);
    }

    #[test]
    fn window_messages_survive_a_busy_app_and_apply_before_paint() {
        install_app();
        let hwnd = std::ptr::null_mut();
        with_app(|a| assert!(a.open_look_file("mdplay-look 1\nscheme dark\naccent system\n")));
        handle(hwnd, WM_DWMCOLORIZATIONCOLORCHANGED, 0xffeeddcc, 0);
        host::fake::with(|h| h.calls.clear());
        let bounds = RECT {
            left: 0,
            top: 0,
            right: 1100,
            bottom: 700,
        };
        let rect = (&bounds as *const RECT) as LPARAM;
        APP.with(|a| {
            let _busy = a.borrow_mut();
            handle(hwnd, WM_DPICHANGED, 144, rect);
            handle(hwnd, WM_SIZE, SIZE_MAXIMIZED as WPARAM, 0);
            handle(hwnd, WM_SETTINGCHANGE, 0, 0);
            let pending = PENDING_WINDOW.get();
            assert_eq!(pending.dpi, Some(1.5));
            assert_eq!(pending.extent, Some((1, 1, 1.0)));
            assert_eq!(pending.maximized, Some(true));
            assert!(pending.settings);
        });
        assert!(host::fake::with(|h| h.calls.is_empty()));
        sync_window();
        assert!(PENDING_WINDOW.get() == WindowChanges::EMPTY);
        assert_eq!(
            with_app(|a| (a.bitmap().width, a.bitmap().height)),
            Some((1, 1))
        );
        let theme_calls = || {
            host::fake::with(|h| std::mem::take(&mut h.calls))
                .into_iter()
                .filter(|call| call.starts_with("dui_theme "))
                .collect::<Vec<_>>()
        };
        let changes = theme_calls();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert!(
            changes.iter().all(|call| call.ends_with(" 20 18")),
            "{changes:?}"
        );

        APP.with(|a| {
            let _busy = a.borrow_mut();
            handle(hwnd, WM_DWMCOLORIZATIONCOLORCHANGED, 0xff445566, 0);
            handle(hwnd, WM_DWMCOLORIZATIONCOLORCHANGED, 0xfffedcba, 0);
            assert_eq!(PENDING_WINDOW.get().colorization, Some([0xfe, 0xdc, 0xba]));
        });
        assert!(theme_calls().is_empty());
        sync_window();
        assert_eq!(theme_calls().len(), 1);
        assert!(PENDING_WINDOW.get() == WindowChanges::EMPTY);
    }

    #[test]
    fn completed_shutdown_ignores_another_request() {
        install_app();
        crate::mdp_ui_shutdown();
        assert!(APP.with(|a| a.borrow().is_none()));
        let host_shutdowns =
            || host::fake::with(|h| h.calls.iter().filter(|c| *c == "shutdown").count());
        assert_eq!(host_shutdowns(), 1);

        crate::mdp_ui_shutdown();
        assert_eq!(host_shutdowns(), 1, "the shim shuts down once per init");
    }

    #[test]
    fn shutdown_from_the_creation_hook_discards_the_window_before_installing_the_app() {
        thread_local! {
            static CREATED: Cell<(HWND, bool)> = const { Cell::new((std::ptr::null_mut(), false)) };
        }
        unsafe extern "system" fn stop_at_create(
            hwnd: HWND,
            msg: u32,
            _wp: WPARAM,
            _lp: LPARAM,
            _result: *mut LRESULT,
        ) -> i32 {
            if msg == WM_CREATE {
                CREATED.set((hwnd, unsafe { IsWindow(hwnd) } != 0));
                crate::mdp_ui_shutdown();
            }
            0
        }

        host::fake::reset();
        crate::test_clipboard::with_real_windows(|| {
            for expected_shutdowns in 1..=2 {
                CREATED.set((std::ptr::null_mut(), false));
                let returned = crate::mdp_ui_init(Some(stop_at_create), 0);
                let (created, was_live) = CREATED.get();
                let window_survived = unsafe { IsWindow(created) } != 0;
                let main = HWND_MAIN.get();
                let app_installed = APP.with(|a| a.borrow().is_some());
                let (shutdowns, sent_theme) = host::fake::with(|h| {
                    (
                        h.calls.iter().filter(|c| *c == "shutdown").count(),
                        h.calls.iter().any(|c| c.starts_with("dui_theme ")),
                    )
                });
                if window_survived {
                    // Clean up even when this test finds the regression.
                    SHUTDOWN.set(ShutdownState::Live);
                    crate::mdp_ui_shutdown();
                    if unsafe { IsWindow(created) } != 0 {
                        unsafe { DestroyWindow(created) };
                    }
                }

                assert!(
                    was_live,
                    "init {expected_shutdowns} must enter the hook with a live HWND"
                );
                assert!(!window_survived, "the creation hook leaked a live HWND");
                assert!(returned.is_null(), "init must report cancellation");
                assert_eq!(main, 0);
                assert!(!app_installed);
                assert!(!sent_theme, "startup never constructs the app");
                assert_eq!(shutdowns, expected_shutdowns, "each init resets shutdown");
            }
        });
    }

    fn test_message_window() -> HWND {
        unsafe {
            CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                64,
                64,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        }
    }

    #[test]
    fn shutdown_from_a_dpi_theme_callback_tears_down_the_app_and_window() {
        install_app();
        let hwnd = test_message_window();
        assert!(!hwnd.is_null());
        HWND_MAIN.set(hwnd as isize);
        host::fake::with(|h| {
            h.on_dui_theme = Some(|| {
                assert!(APP.with(|a| a.try_borrow_mut().is_err()));
                crate::mdp_ui_shutdown();
                assert_ne!(HWND_MAIN.get(), 0, "teardown waits for the borrow");
            });
        });
        let bounds = RECT {
            left: 0,
            top: 0,
            right: 96,
            bottom: 96,
        };
        unsafe { wndproc(hwnd, WM_DPICHANGED, 144, (&bounds as *const RECT) as LPARAM) };

        assert!(APP.with(|a| a.borrow().is_none()));
        assert_eq!(HWND_MAIN.get(), 0);
        assert_eq!(unsafe { IsWindow(hwnd) }, 0);
        host::fake::with(|h| {
            assert!(h.on_dui_theme.is_none());
            assert!(!h.calls.iter().any(|c| c.starts_with("log mdplay: panic")));
            assert_eq!(h.calls.iter().filter(|c| *c == "shutdown").count(), 1);
            assert!(h.calls.iter().any(|c| c == "dui_destroy_all"));
        });
    }

    #[test]
    fn playlist_events_during_the_first_snapshot_survive_installation() {
        host::fake::reset();
        install_startup_app(|| {
            event(host::EV_PLAYLIST, 0.);
            let app = App::new(1., 1100, 700);
            event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
            app
        });
        let mut delivered = Vec::new();
        deliver_latched_with(|_, k, v| delivered.push((k, v)));
        assert_eq!(delivered, [(host::EV_PLAYLIST, 0.)]);
    }

    #[test]
    fn a_maximized_restart_has_the_restore_caption_on_its_first_frame() {
        host::fake::reset();
        assert!(APP.with(|a| a.borrow().is_none()));
        handle(std::ptr::null_mut(), WM_SIZE, SIZE_MAXIMIZED as WPARAM, 0);
        assert_eq!(PENDING_WINDOW.get().maximized, Some(true));

        install_startup_app(|| App::new(1.5, 1100, 700));
        assert_eq!(with_app(|a| a.caption_is_maximized()), Some(true));
        assert_eq!(
            with_app(|a| (a.bitmap().width, a.bitmap().height)),
            Some((1100, 700))
        );
        assert!(PENDING_WINDOW.get() == WindowChanges::EMPTY);
    }

    #[test]
    fn a_frame_that_comes_while_the_app_is_borrowed_is_painted_once_it_is_free() {
        install_app();
        for during in ["WM_FRAME", "after_frame"] {
            PAINT_MISSED.set(false);
            APP.with(|a| {
                let _held = a.borrow_mut();
                if during == "WM_FRAME" {
                    assert_eq!(handle(std::ptr::null_mut(), WM_FRAME, 0, 0), Some(0));
                } else {
                    after_frame(std::ptr::null_mut());
                }
            });
            assert!(PAINT_MISSED.get(), "{during}: kept for the next sync");
        }
        PAINT_MISSED.set(false);
    }

    #[test]
    fn a_scrollbar_timer_only_exists_during_track_repeat() {
        install_app();
        crate::host::fake::with(|h| h.pl.resize(500, "Track".into()));
        with_app(|a| a.refresh());
        let hwnd = std::ptr::null_mut();
        let (x, top, bottom) = with_app(|a| {
            let r = a.playlist_rect().unwrap();
            (
                (r.right() - 4.0) as i32,
                (r.y + 6.0) as i32,
                (r.bottom() - 6.0) as i32,
            )
        })
        .unwrap();
        let press = |y| {
            with_app(|a| a.mouse_down(x, y));
            sync_scrollbar(hwnd);
        };

        let native_armed =
            || TEST_WINDOW_TIMERS.with(|timers| timers.borrow().contains(&SCROLLBAR_ID));
        sync_scrollbar(hwnd);
        assert_eq!(SCROLLBAR_ARMED.get(), None);
        assert!(!native_armed());
        press(top);
        assert_eq!(SCROLLBAR_ARMED.get(), None, "thumb waits for moves");
        assert!(!native_armed());
        with_app(|a| a.mouse_up(x, top));

        press(bottom);
        let due = SCROLLBAR_ARMED.get().expect("held track arms timer");
        assert!(native_armed());
        assert_eq!(with_app(|a| a.scrollbar_deadline()), Some(Some(due)));
        // An early or stale timer message must not page before the due time.
        let scroll = with_app(|a| a.playlist_scroll_for_test());
        scrollbar_elapsed(hwnd, due - Duration::from_millis(1));
        assert!(
            !native_armed(),
            "the fired timer is removed before rearming"
        );
        assert_eq!(with_app(|a| a.playlist_scroll_for_test()), scroll);

        sync_scrollbar(hwnd);
        assert_eq!(SCROLLBAR_ARMED.get(), Some(due));
        scrollbar_elapsed(hwnd, due);
        let paged = with_app(|a| a.playlist_scroll_for_test());
        assert!(paged > scroll);
        sync_scrollbar(hwnd);
        assert_eq!(SCROLLBAR_ARMED.get(), Some(due + Duration::from_millis(50)));
        assert!(native_armed());

        handle(hwnd, WM_CAPTURECHANGED, 0, 1);
        sync_scrollbar(hwnd);
        assert_eq!(SCROLLBAR_ARMED.get(), None);
        assert_eq!(with_app(|a| a.scrollbar_deadline()), Some(None));
        assert!(!native_armed(), "capture loss kills the window's timer");
        handle(hwnd, WM_TIMER, SCROLLBAR_ID, 0);
        assert_eq!(with_app(|a| a.playlist_scroll_for_test()), paged);

        for cancel in [
            WM_LBUTTONUP,
            WM_MOUSEWHEEL,
            WM_KEYDOWN,
            WM_APP,
            WM_NCDESTROY,
        ] {
            press(bottom);
            assert!(native_armed());
            match cancel {
                WM_LBUTTONUP => {
                    with_app(|a| a.mouse_up(x, bottom));
                }
                WM_MOUSEWHEEL => {
                    with_app(|a| a.wheel(x, bottom, 1.0));
                }
                WM_KEYDOWN => {
                    with_app(|a| a.key_down(VK_HOME as u32, crate::ui::Mods::NONE));
                }
                WM_APP => {
                    with_app(|a| a.event(host::EV_PLAYLIST, 0.0));
                }
                _ => {
                    handle(hwnd, WM_NCDESTROY, 0, 0);
                }
            }
            if cancel != WM_NCDESTROY {
                sync_scrollbar(hwnd);
            }
            assert!(
                !native_armed(),
                "cancelling through message {cancel:#x} kills the timer"
            );
        }
    }

    #[test]
    fn scrollbar_press_lost_during_reentrant_host_call_is_cancelled() {
        for message in [WM_KILLFOCUS, WM_CAPTURECHANGED] {
            install_app();
            crate::host::fake::with(|h| h.pl.resize(500, "Track".into()));
            with_app(|a| a.refresh());
            let hwnd = std::ptr::null_mut();
            let (x, y) = with_app(|a| {
                let r = a.playlist_rect().unwrap();
                ((r.right() - 4.0) as i32, (r.bottom() - 6.0) as i32)
            })
            .unwrap();
            with_app(|a| a.mouse_down(x, y));
            assert!(with_app(|a| a.scrollbar_deadline()).unwrap().is_some());
            APP.with(|a| {
                let _held = a.borrow_mut();
                handle(hwnd, message, 0, 1);
            });
            assert_eq!(
                with_app(|a| a.scrollbar_deadline()),
                Some(None),
                "message {message}"
            );
        }
    }

    #[test]
    fn failed_scrollbar_timer_is_not_recorded_as_armed() {
        let hwnd = std::ptr::null_mut();
        let due = Instant::now() + Duration::from_millis(200);
        SCROLLBAR_ARMED.set(None);
        TEST_TIMER_FAIL.set(true);
        sync_deadline(hwnd, SCROLLBAR_ID, &SCROLLBAR_ARMED, Some(due));
        TEST_TIMER_FAIL.set(false);
        assert_eq!(SCROLLBAR_ARMED.get(), None);
        sync_deadline(hwnd, SCROLLBAR_ID, &SCROLLBAR_ARMED, Some(due));
        assert_eq!(SCROLLBAR_ARMED.get(), Some(due));
        TEST_TIMER_FAIL.set(true);
        sync_deadline(
            hwnd,
            SCROLLBAR_ID,
            &SCROLLBAR_ARMED,
            Some(due + Duration::from_millis(50)),
        );
        TEST_TIMER_FAIL.set(false);
        assert_eq!(SCROLLBAR_ARMED.get(), None);
        assert!(!TEST_WINDOW_TIMERS.with(|timers| timers.borrow().contains(&SCROLLBAR_ID)));
        sync_deadline(hwnd, SCROLLBAR_ID, &SCROLLBAR_ARMED, None);
    }

    #[test]
    fn a_focus_change_reaches_the_app_and_waits_while_it_is_borrowed() {
        install_app();
        FOCUS.set(Some(true));
        // A re-entrant sync, the app borrowed: the change is kept.
        APP.with(|a| {
            let _held = a.borrow_mut();
            deliver_focus();
        });
        assert_eq!(FOCUS.get(), Some(true), "kept for the next sync");
        assert_eq!(with_app(|a| a.focused()), Some(false));
        deliver_focus();
        assert_eq!(with_app(|a| a.focused()), Some(true), "delivered");
        assert_eq!(FOCUS.get(), None, "once");
        // Lost again, as a WM_ACTIVATE with WA_INACTIVE sets it.
        FOCUS.set(Some(false));
        deliver_focus();
        assert_eq!(with_app(|a| a.focused()), Some(false));
    }

    /// A `WM_DROPFILES` handle as Explorer makes one: a `DROPFILES` header, then the names, each
    /// NUL-terminated, then one more NUL; the drop point in client coordinates.
    fn drop_handle(names: &[Vec<u16>], x: i32, y: i32) -> windows_sys::Win32::UI::Shell::HDROP {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::System::Memory::{GMEM_FIXED, GlobalAlloc};
        use windows_sys::Win32::UI::Shell::DROPFILES;
        let head = size_of::<DROPFILES>();
        let mut text: Vec<u16> = Vec::new();
        for n in names {
            text.extend_from_slice(n);
            text.push(0);
        }
        text.push(0);
        let bytes = head + text.len() * 2;
        unsafe {
            let h = GlobalAlloc(GMEM_FIXED, bytes);
            assert!(!h.is_null());
            let d = h as *mut DROPFILES;
            d.write(DROPFILES {
                pFiles: head as u32,
                pt: POINT { x, y },
                fNC: 0,
                fWide: 1,
            });
            std::ptr::copy_nonoverlapping(
                text.as_ptr(),
                (h as *mut u8).add(head) as *mut u16,
                text.len(),
            );
            h as windows_sys::Win32::UI::Shell::HDROP
        }
    }

    #[test]
    fn dropped_files_are_read_and_added_where_they_fell() {
        crate::host::fake::reset();
        crate::host::fake::with(|h| {
            h.pl = (0..10).map(|i| format!("Item {i}")).collect();
            h.pl_selected = vec![false; 10];
        });
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        with_app(|a| a.refresh());
        let r = with_app(|a| a.playlist_rect())
            .flatten()
            .expect("a playlist");
        let utf16 = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        // A Turkish name, a folder, and a name that is not UTF-16 (a lone surrogate): left out.
        let names = vec![
            utf16("C:\\Müzik\\Şarkı.flac"),
            utf16("D:\\Albums"),
            vec![0x0041, 0xD800, 0x0042],
        ];
        // In the lower half of the third row: after item 2.
        let (x, y) = (
            (r.x + 40.0) as i32,
            (r.y + 2.0 * playlist_row() + 15.0) as i32,
        );
        let h = drop_handle(&names, x, y);
        assert_eq!(
            handle(std::ptr::null_mut(), WM_DROPFILES, h as WPARAM, 0),
            Some(0)
        );
        let calls = crate::host::fake::with(|h| h.calls.clone());
        assert!(
            calls.contains(&"pl_add 2 3: C:\\Müzik\\Şarkı.flac|D:\\Albums".to_string()),
            "{calls:?}"
        );
        assert_eq!(
            crate::host::fake::with(|h| h.pl[3..5].to_vec()),
            ["Şarkı.flac", "Albums"]
        );
        // Off the playlist (on the toolbar): at the end.
        let h = drop_handle(&[utf16("E:\\x.mp3")], 5, 5);
        handle(std::ptr::null_mut(), WM_DROPFILES, h as WPARAM, 0);
        assert_eq!(
            crate::host::fake::with(|h| h.pl.last().cloned()),
            Some("x.mp3".into())
        );
        assert_eq!(crate::host::fake::with(|h| h.pl.len()), 13);
    }

    #[test]
    fn a_file_drag_over_the_rows_sets_the_marker_the_drop_uses_and_leaves_it_clean() {
        crate::host::fake::reset();
        crate::host::fake::with(|h| {
            h.pl = (0..10).map(|i| format!("Item {i}")).collect();
            h.pl_selected = vec![false; 10];
        });
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        with_app(|a| a.refresh());
        let r = with_app(|a| a.playlist_rect())
            .flatten()
            .expect("a playlist");
        // The lower half of the third row: after item 2.
        let (x, y) = (
            (r.x + 40.0) as i32,
            (r.y + 2.0 * playlist_row() + 15.0) as i32,
        );
        assert_eq!(
            handle(std::ptr::null_mut(), WM_DROP_OVER, x as WPARAM, y as LPARAM),
            Some(0)
        );
        let shown = with_app(|a| a.insert_marker()).flatten().expect("a marker");
        assert_eq!(shown, crate::playlist::Insert { to: 3, line: 3 });
        // The drop takes the marker away and adds where the marker showed it would.
        PENDING_DROP.with(|p| *p.borrow_mut() = Some(vec!["C:\\f.flac".into()]));
        assert_eq!(
            handle(
                std::ptr::null_mut(),
                WM_DROP_FILES,
                x as WPARAM,
                y as LPARAM
            ),
            Some(0)
        );
        assert_eq!(with_app(|a| a.insert_marker()).flatten(), None);
        let calls = crate::host::fake::with(|h| h.calls.clone());
        assert!(
            calls.contains(&format!("pl_add 1 {}: C:\\f.flac", shown.to)),
            "{calls:?}"
        );
        // A drag that leaves the window without dropping takes the marker with it.
        handle(std::ptr::null_mut(), WM_DROP_OVER, x as WPARAM, y as LPARAM);
        assert!(with_app(|a| a.insert_marker()).flatten().is_some());
        assert_eq!(handle(std::ptr::null_mut(), WM_DROP_LEAVE, 0, 0), Some(0));
        assert_eq!(with_app(|a| a.insert_marker()).flatten(), None);
        handle(std::ptr::null_mut(), WM_DROP_OVER, x as WPARAM, y as LPARAM);
        assert!(with_app(|a| a.insert_marker()).flatten().is_some());
        with_app(|_| {
            handle(std::ptr::null_mut(), WM_DROP_LEAVE, 0, 0);
        });
        assert_eq!(with_app(|a| a.insert_marker()).flatten(), None);
    }

    // ---- the drop target itself, with no window and a fake data object ----

    /// A fake `IDataObject` offering `CF_HDROP` when `files`; `GetData` hands over a medium of
    /// `tymed`, a shared handle of the names when that is a `CF_HDROP`'s own kind.
    #[repr(C)]
    struct FakeData {
        vtbl: *const DataObjectVtbl,
        files: bool,
        tymed: u32,
        names: Vec<Vec<u16>>,
        /// The handle this object handed over, kept so a test frees one nothing released.
        handed: Cell<*mut c_void>,
    }

    unsafe extern "system" fn fake_get_data(
        me: *mut c_void,
        fmt: *const FORMATETC,
        out: *mut STGMEDIUM,
    ) -> HRESULT {
        unsafe {
            let d = &*(me as *const FakeData);
            if fmt.is_null() || out.is_null() || d.names.is_empty() || (*fmt).cfFormat != CF_HDROP {
                return E_FAIL;
            }
            out.write(std::mem::zeroed());
            (*out).tymed = d.tymed;
            if !d.names.is_empty() {
                let h = drop_handle(&d.names, 0, 0);
                d.handed.set(h);
                (*out).u.hGlobal = h;
            }
            S_OK
        }
    }

    unsafe extern "system" fn fake_query_get_data(
        me: *mut c_void,
        fmt: *const FORMATETC,
    ) -> HRESULT {
        unsafe {
            let d = &*(me as *const FakeData);
            if d.files && !fmt.is_null() && (*fmt).cfFormat == CF_HDROP {
                S_OK
            } else {
                E_FAIL
            }
        }
    }

    static FAKE_DATA_VTBL: DataObjectVtbl = DataObjectVtbl {
        query_interface: 0,
        add_ref: 0,
        release: 0,
        get_data: fake_get_data,
        get_data_here: 0,
        query_get_data: fake_query_get_data,
    };

    /// A data object of `files` names, their medium of `tymed`.
    fn data(files: bool, tymed: u32) -> FakeData {
        FakeData {
            vtbl: &FAKE_DATA_VTBL,
            files,
            tymed,
            names: if files {
                vec![vec![b'C' as u16, b':' as u16, b'\\' as u16, b'f' as u16]]
            } else {
                Vec::new()
            },
            handed: Cell::new(std::ptr::null_mut()),
        }
    }

    /// A drop target with no window, as `register_drop_target` makes one, counted as made.
    fn target() -> *mut c_void {
        TARGETS.with(|t| {
            let (made, freed) = t.get();
            t.set((made + 1, freed));
        });
        let target = Box::new(DropTarget {
            vtbl: &DROP_TARGET_VTBL,
            refs: std::sync::atomic::AtomicU32::new(1),
            files: std::sync::atomic::AtomicBool::new(false),
            native: std::sync::atomic::AtomicBool::new(false),
            hwnd: std::ptr::null_mut(),
        });
        Box::into_raw(target) as *mut c_void
    }

    /// How many targets this thread's `Drop` has freed so far: a test compares it before and
    /// after what it does, never against an absolute count (another test's thread has its own).
    fn freed() -> usize {
        TARGETS.with(|t| t.get().1)
    }

    /// The messages a windowless target sent since the last call, as their ids.
    fn sent() -> Vec<u32> {
        SENT.with(|s| s.borrow_mut().drain(..).map(|(m, _, _)| m).collect())
    }

    fn pt() -> POINTL {
        POINTL { x: 0, y: 0 }
    }

    /// `DragEnter`, with the effect the source allows going in and the answer coming out.
    fn enters(t: *mut c_void, d: &mut FakeData, allowed: u32) -> u32 {
        let mut effect = allowed;
        let hr = unsafe {
            (DROP_TARGET_VTBL.drag_enter)(
                t,
                d as *mut FakeData as *mut c_void,
                1,
                pt(),
                &mut effect,
            )
        };
        assert_eq!(hr, S_OK);
        effect
    }

    /// `DragOver`, as [`enters`] is.
    fn overs(t: *mut c_void, allowed: u32) -> u32 {
        let mut effect = allowed;
        let hr = unsafe { (DROP_TARGET_VTBL.drag_over)(t, 1, pt(), &mut effect) };
        assert_eq!(hr, S_OK);
        effect
    }

    /// `Drop`, as [`enters`] is.
    fn drops(t: *mut c_void, d: &mut FakeData, allowed: u32) -> u32 {
        let mut effect = allowed;
        let hr = unsafe {
            (DROP_TARGET_VTBL.drop)(t, d as *mut FakeData as *mut c_void, 1, pt(), &mut effect)
        };
        assert_eq!(hr, S_OK);
        effect
    }

    #[test]
    fn native_playlist_drop_copies_without_file_paths_and_refuses_a_locked_playlist() {
        use crate::host::fake;

        fake::reset();
        fake::with(|h| h.native_drop = true);
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        let t = target();
        let mut d = data(false, TYMED_HGLOBAL as u32);
        assert_eq!(enters(t, &mut d, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(overs(t, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(drops(t, &mut d, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert!(fake::with(|h| h
            .calls
            .iter()
            .any(|c| c == "pl_drop_native -1")));

        fake::with(|h| h.pl_locked = true);
        assert_eq!(enters(t, &mut d, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(drops(t, &mut d, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert!(d.handed.get().is_null(), "the shell data route was unused");
        assert_eq!(unsafe { dt_release(t) }, 0);
        APP.with(|a| *a.borrow_mut() = None);
    }

    #[test]
    fn the_drop_target_answers_query_interface_and_refuses_what_it_cannot() {
        let before = freed();
        let t = target();
        let mut out = std::ptr::null_mut();
        // SAFETY: a target made above and identifiers that outlive the calls.
        unsafe {
            assert_eq!(
                (DROP_TARGET_VTBL.query_interface)(t, std::ptr::null(), &mut out),
                E_INVALIDARG,
                "no identifier at all"
            );
            assert!(out.is_null());
            assert_eq!(
                (DROP_TARGET_VTBL.query_interface)(t, &IID_IUNKNOWN, std::ptr::null_mut()),
                E_POINTER,
                "nowhere to put the answer"
            );
            assert_eq!(
                (DROP_TARGET_VTBL.query_interface)(t, &IID_IUNKNOWN, &mut out),
                S_OK
            );
            assert_eq!(out, t);
            assert_eq!(
                (DROP_TARGET_VTBL.query_interface)(t, &IID_IDROPTARGET, &mut out),
                S_OK
            );
            assert_eq!(out, t);
            let other = GUID {
                data1: 0x4242,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            };
            out = t;
            assert_eq!(
                (DROP_TARGET_VTBL.query_interface)(t, &other, &mut out),
                E_NOINTERFACE
            );
            assert!(out.is_null(), "a refused identifier leaves nothing behind");
        }
        // The two asks that answered took a reference each; all three go, the last freeing it.
        assert_eq!(unsafe { (DROP_TARGET_VTBL.release)(t) }, 2);
        assert_eq!(unsafe { (DROP_TARGET_VTBL.release)(t) }, 1);
        assert_eq!(freed() - before, 0, "still held");
        assert_eq!(unsafe { (DROP_TARGET_VTBL.release)(t) }, 0);
        assert_eq!(freed() - before, 1, "the last release frees it");
    }

    #[test]
    fn the_drop_targets_reference_count_frees_it_at_zero() {
        let before = freed();
        let t = target();
        assert_eq!(unsafe { (DROP_TARGET_VTBL.add_ref)(t) }, 2);
        assert_eq!(unsafe { (DROP_TARGET_VTBL.release)(t) }, 1);
        assert_eq!(freed() - before, 0);
        assert_eq!(unsafe { (DROP_TARGET_VTBL.release)(t) }, 0);
        assert_eq!(freed() - before, 1);
    }

    #[test]
    fn a_drag_is_a_copy_only_when_it_carries_files_the_source_allows_and_the_app_takes() {
        crate::host::fake::reset();
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        PENDING_DROP.with(|p| *p.borrow_mut() = None);
        let t = target();
        let mut files = data(true, TYMED_HGLOBAL as u32);
        let mut none = data(false, TYMED_HGLOBAL as u32);
        // Files the source lets us copy, and an app that takes them: Copy at every step.
        assert_eq!(enters(t, &mut files, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(overs(t, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(drops(t, &mut files, DROPEFFECT_COPY), DROPEFFECT_COPY);
        PENDING_DROP.with(|p| *p.borrow_mut() = None);
        // A drag with no files on offer: nothing.
        assert_eq!(enters(t, &mut none, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert_eq!(overs(t, DROPEFFECT_COPY), DROPEFFECT_NONE);
        // A source that does not offer a copy (a move only, say): nothing, at every step.
        assert_eq!(enters(t, &mut files, 0), DROPEFFECT_NONE);
        assert_eq!(overs(t, 0), DROPEFFECT_NONE);
        assert_eq!(drops(t, &mut files, 0), DROPEFFECT_NONE);
        // Layout Editing Mode edits the panes, not the playlist, and a drop there adds nothing.
        with_app(|a| a.enter_edit());
        assert_eq!(enters(t, &mut files, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert_eq!(overs(t, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert_eq!(drops(t, &mut files, DROPEFFECT_COPY), DROPEFFECT_NONE);
        APP.with(|a| *a.borrow_mut() = None);
        // No app at all: nothing to drop into.
        assert_eq!(enters(t, &mut files, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert_eq!(overs(t, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert_eq!(drops(t, &mut files, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert!(PENDING_DROP.with(|p| p.borrow_mut().is_none()));
        unsafe { (DROP_TARGET_VTBL.release)(t) };
    }

    #[test]
    fn a_medium_that_is_not_a_shared_handle_carries_no_names() {
        crate::host::fake::reset();
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        PENDING_DROP.with(|p| *p.borrow_mut() = None);
        let t = target();
        // The source says it has files but hands over a medium of another kind: the effect is
        // Copy as before, and nothing is read out of the handle it did not give.
        let mut odd = data(true, 0);
        assert_eq!(enters(t, &mut odd, DROPEFFECT_COPY), DROPEFFECT_COPY);
        // The drop reads nothing, so it says it did nothing, whatever the drag promised.
        assert_eq!(drops(t, &mut odd, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert!(PENDING_DROP.with(|p| p.borrow_mut().is_none()));
        unsafe { (DROP_TARGET_VTBL.release)(t) };
        // Nothing released the handle the medium was not a shared one for: the test does, so it
        // leaks nothing.
        let h = odd.handed.get();
        assert!(!h.is_null(), "the medium did carry a handle");
        unsafe { windows_sys::Win32::Foundation::GlobalFree(h) };
    }

    #[test]
    fn a_drag_that_is_refused_leaves_no_marker_behind() {
        crate::host::fake::reset();
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        PENDING_DROP.with(|p| *p.borrow_mut() = None);
        sent();
        let t = target();
        let mut files = data(true, TYMED_HGLOBAL as u32);
        // A drag the app takes: each move asks for the marker, and nothing takes it away.
        assert_eq!(enters(t, &mut files, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(overs(t, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(sent(), [WM_DROP_OVER, WM_DROP_OVER]);
        // The app moves on to Layout Editing Mode, which takes no drop: the next move refuses and
        // takes back the marker the drag had shown.
        with_app(|a| a.enter_edit());
        assert_eq!(overs(t, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert_eq!(sent(), [WM_DROP_LEAVE], "the refusal takes the marker away");
        // A drag with no files is refused at Enter, and leaves no marker either.
        let mut none = data(false, TYMED_HGLOBAL as u32);
        assert_eq!(enters(t, &mut none, DROPEFFECT_COPY), DROPEFFECT_NONE);
        assert_eq!(sent(), [WM_DROP_LEAVE]);
        unsafe { (DROP_TARGET_VTBL.release)(t) };
    }

    #[test]
    fn registering_gives_back_the_reference_it_made() {
        let before = freed();
        // What `RegisterDragDrop` does: OLE takes a reference of its own and the call succeeds.
        let t = target();
        let register = |_hwnd, p: *mut c_void| {
            unsafe { (DROP_TARGET_VTBL.add_ref)(p) };
            S_OK
        };
        assert_eq!(offer_target(register, std::ptr::null_mut(), t), Ok(()));
        // Only OLE's reference is left: ours went, so one release here is not the last.
        assert_eq!(
            unsafe { (DROP_TARGET_VTBL.add_ref)(t) },
            2,
            "our reference went"
        );
        assert_eq!(unsafe { (DROP_TARGET_VTBL.release)(t) }, 1);
        assert_eq!(freed() - before, 0);
        // `RevokeDragDrop`'s release is the last, and it frees.
        assert_eq!(unsafe { (DROP_TARGET_VTBL.release)(t) }, 0);
        assert_eq!(freed() - before, 1);
        // A registration OLE refuses frees the object here.
        let t = target();
        assert_eq!(
            offer_target(|_hwnd, _p| E_FAIL, std::ptr::null_mut(), t),
            Err(E_FAIL)
        );
        assert_eq!(freed() - before, 2);
    }

    #[test]
    fn an_ole_initialization_that_answers_s_false_is_mdplays_to_undo_too() {
        OLE_OWNED.set(false);
        assert_eq!(ole_begin(|| S_OK), Ok(()));
        assert!(OLE_OWNED.get(), "S_OK raised the count");
        OLE_OWNED.set(false);
        // S_FALSE means it was already initialized on this thread, by foobar2000: the call still
        // raised the count, so this thread owes it one `OleUninitialize`.
        assert_eq!(ole_begin(|| 1), Ok(()));
        assert!(OLE_OWNED.get(), "S_FALSE is a call of ours to balance");
        OLE_OWNED.set(false);
        // RPC_E_CHANGED_MODE: a failure, which raised nothing.
        let changed_mode = 0x8001_0106u32 as i32;
        assert_eq!(ole_begin(|| changed_mode), Err(changed_mode));
        assert!(!OLE_OWNED.get(), "a failure raised nothing");
    }

    fn playlist_row() -> f32 {
        crate::playlist::ROW_H
    }

    #[test]
    fn both_side_buttons_are_consumed_by_the_custom_scripts_edit_menu() {
        use crate::playlist::view::Grouping;
        use crate::ui::Mods;
        let hwnd = std::ptr::null_mut();
        APP.with_borrow_mut(|app| *app = Some(App::new(1.0, 1100, 700)));
        for button in [1, 2] {
            with_app(|a| {
                a.set_grouping(Grouping::Custom);
                a.context_key(false);
                assert!(a.modal_form_open());
            });
            // Escape closes the form in one press only if the edit menu has already closed.
            assert_eq!(handle(hwnd, WM_XBUTTONDOWN, button << 16, 0), Some(1));
            assert_eq!(handle(hwnd, WM_XBUTTONUP, button << 16, 0), Some(1));
            assert_eq!(with_app(|a| a.key_down(0x1b, Mods::NONE)), Some(true));
            assert_eq!(with_app(|a| a.modal_form_open()), Some(false));
        }
        assert_eq!(handle(hwnd, WM_XBUTTONDOWN, 1 << 16, 0), None);
        assert_eq!(handle(hwnd, WM_XBUTTONUP, 1 << 16, 0), None);
        APP.with_borrow_mut(|app| *app = None);
    }

    #[test]
    fn a_character_whose_key_was_taken_is_not_a_letter_of_type_to_find() {
        // Whoever runs the tests may be holding Ctrl: this thread sees no key held.
        // SAFETY: the buffer is the 256 bytes the call reads.
        unsafe { SetKeyboardState([0u8; 256].as_ptr()) };
        // A flat playlist, so the first row is item 0 and not a group's header.
        crate::host::fake::reset();
        crate::host::fake::with(|h| {
            h.pl = (0..30).map(|i| format!("Item {i}")).collect();
            h.pl_selected = vec![false; 30];
        });
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        with_app(|a| a.refresh());
        let r = with_app(|a| a.playlist_rect())
            .flatten()
            .expect("a playlist");
        let (x, y) = ((r.x + 40.0) as i32, (r.y + 10.0) as i32);
        with_app(|a| {
            a.mouse_move(x, y, false);
            a.mouse_down(x, y);
            a.mouse_up(x, y);
            a.apply_actions();
        });
        // foobar2000's focus, once the queued selection ran.
        let focus = || crate::host::fake::with(|h| h.pl_focus);
        assert_eq!(focus(), 0);
        // The key and its character as the window procedure gets them.
        let press = |vk: u32, ch: char| {
            let null = std::ptr::null_mut();
            handle(null, WM_KEYDOWN, vk as WPARAM, 0);
            handle(null, WM_CHAR, ch as WPARAM, 0)
        };
        // I bound to a foobar2000 shortcut: the shortcut runs, and its character is not searched.
        crate::host::fake::with(|h| h.handled_keys = vec![0x49]);
        assert_eq!(press(0x49, 'i'), None);
        assert_eq!(focus(), 0);
        // A key nobody used: "Item 1" is the next item that starts with i.
        crate::host::fake::with(|h| h.handled_keys.clear());
        assert_eq!(press(0x49, 'i'), Some(0));
        assert_eq!(focus(), 1);
        // A key mdplay used (Down moves the focus): a character after it is not searched either.
        handle(std::ptr::null_mut(), WM_KEYDOWN, 0x28, 0);
        assert_eq!(focus(), 2);
        assert_eq!(
            handle(std::ptr::null_mut(), WM_CHAR, 'i' as WPARAM, 0),
            None
        );
        assert_eq!(focus(), 2);
    }

    fn key_calls() -> Vec<String> {
        crate::host::fake::with(|h| {
            h.calls
                .iter()
                .filter(|c| c.starts_with("key "))
                .cloned()
                .collect()
        })
    }

    const CTRL_SHIFT: crate::ui::Mods = crate::ui::Mods {
        shift: true,
        ctrl: true,
        alt: false,
    };

    #[test]
    fn ctrl_tab_is_foobar2000s_first_and_switches_playlists_only_when_left_alone() {
        crate::host::fake::reset();
        crate::host::fake::fake_playlists(3);
        APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
        with_app(|a| a.refresh());
        let ctrl = crate::ui::Mods {
            shift: false,
            ctrl: true,
            alt: false,
        };
        let switched = || {
            with_app(|a| {
                a.pending
                    .iter()
                    .any(|x| matches!(x, Action::PlsActivate(_)))
            })
            .unwrap_or(false)
        };
        // Bound in foobar2000's shortcuts: theirs, and no switch (D-065).
        crate::host::fake::with(|h| h.handled_keys = vec![0x09]);
        assert_eq!(pass_key(false, 0x09, ctrl), Passed::Shortcut);
        assert!(!switched());
        // Left alone: the next playlist.
        crate::host::fake::with(|h| h.handled_keys.clear());
        assert_eq!(pass_key(false, 0x09, ctrl), Passed::Own);
        assert!(switched());
        SWALLOW.set(None);
        with_app(|a| a.pending.clear());
    }

    #[test]
    fn the_tip_timer_is_armed_for_a_wait_moved_with_it_and_killed_when_none_waits() {
        let now = Instant::now();
        let later = now + std::time::Duration::from_millis(400);
        assert_eq!(
            deadline_change(None, None),
            DeadlineOp::Keep,
            "nothing waits: no timer"
        );
        assert_eq!(
            deadline_change(None, Some(now)),
            DeadlineOp::Arm(now),
            "a tip starts to wait"
        );
        assert_eq!(
            deadline_change(Some(now), Some(now)),
            DeadlineOp::Keep,
            "the same wait"
        );
        assert_eq!(
            deadline_change(Some(now), Some(later)),
            DeadlineOp::Arm(later),
            "the wait moved"
        );
        assert_eq!(
            deadline_change(Some(later), None),
            DeadlineOp::Kill,
            "shown, or gone"
        );
    }

    #[test]
    fn a_tooltip_waits_at_least_a_millisecond_and_the_time_left() {
        let now = Instant::now();
        assert_eq!(
            deadline_ms(now, now + std::time::Duration::from_millis(400)),
            400
        );
        assert_eq!(deadline_ms(now, now), 1, "already due: at once");
        assert_eq!(
            deadline_ms(now + std::time::Duration::from_millis(5), now),
            1,
            "late: at once"
        );
    }

    #[test]
    fn ctrl_shift_p_is_foobar2000s_first_and_opens_the_palette_only_when_left_alone() {
        install_app();
        crate::host::fake::fake_main_menus();
        // Bound in foobar2000's shortcuts: theirs, and no palette.
        crate::host::fake::with(|h| h.handled_keys = vec![0x50]);
        assert_eq!(pass_key(false, 0x50, CTRL_SHIFT), Passed::Shortcut);
        assert_eq!(key_calls(), ["key 0x50"]);
        assert!(
            !with_app(|a| a.pending.iter().any(|x| matches!(x, Action::PaletteOpen)))
                .unwrap_or(true)
        );
        // Left alone: mdplay's, and the palette is asked for.
        crate::host::fake::with(|h| h.handled_keys.clear());
        assert_eq!(pass_key(false, 0x50, CTRL_SHIFT), Passed::Own);
        assert!(
            with_app(|a| a.pending.iter().any(|x| matches!(x, Action::PaletteOpen)))
                .unwrap_or(false)
        );
        // Held down, its repeats do not close what it opened.
        run_actions();
        assert!(with_app(|a| a.palette_open()).unwrap_or(false));
        // Ctrl and Shift held, in this thread's own key state only (what GetKeyState reads):
        // no input is made and nothing outside the test sees it.
        let mut keys = [0u8; 256];
        let mut held = keys;
        held[VK_CONTROL as usize] = 0x80;
        held[VK_SHIFT as usize] = 0x80;
        // SAFETY: both buffers are the 256 bytes the calls take.
        unsafe {
            GetKeyboardState(keys.as_mut_ptr());
            SetKeyboardState(held.as_ptr());
        }
        let repeat: LPARAM = 1 << 30;
        let r = handle(std::ptr::null_mut(), WM_KEYDOWN, 0x50, repeat);
        // SAFETY: as above.
        unsafe { SetKeyboardState(keys.as_ptr()) };
        assert_eq!(r, Some(0));
        assert!(
            with_app(|a| a.palette_open()).unwrap_or(false),
            "still open"
        );
        SWALLOW.set(None);
        with_app(|a| a.close_popups_on_deactivate());
        run_actions();
        // Another key left alone is nobody's; under a dialog no key reaches foobar2000.
        with_app(|a| a.pending.clear());
        assert_eq!(pass_key(false, 0x51, CTRL_SHIFT), Passed::Nobody);
        crate::host::fake::with(|h| h.calls.clear());
        assert_eq!(pass_key(true, 0x50, CTRL_SHIFT), Passed::System);
        assert!(key_calls().is_empty());
    }

    #[test]
    fn while_the_palette_is_open_an_alt_chord_runs_no_shortcut_of_foobar2000s() {
        install_app();
        crate::host::fake::fake_main_menus();
        crate::host::fake::with(|h| h.handled_keys = vec![0x53]);
        assert!(with_app(|a| a.key_unclaimed(0x50, CTRL_SHIFT)).unwrap_or(false));
        run_actions();
        assert!(with_app(|a| a.palette_open()).unwrap_or(false));
        crate::host::fake::with(|h| h.calls.clear());
        // Alt+S as the window procedure gets it: the alt state is the message's own.
        let null = std::ptr::null_mut();
        assert_eq!(handle(null, WM_SYSKEYDOWN, 0x53, 0), None);
        assert!(key_calls().is_empty(), "{:?}", key_calls());
        assert!(with_app(|a| a.palette_open()).unwrap_or(false));
        handle(null, WM_SYSKEYUP, 0x53, 0);
        // A second request while it is open builds nothing: its menus stay the open palette's.
        crate::host::fake::with(|h| h.calls.clear());
        with_app(|a| a.pending.push(Action::PaletteOpen));
        run_actions();
        assert!(
            crate::host::fake::with(|h| !h.calls.iter().any(|c| c.starts_with("mm_build_all"))),
            "no second build"
        );
        with_app(|a| a.close_popups_on_deactivate());
        run_actions();
    }

    fn groups_asked() -> usize {
        crate::host::fake::with(|h| {
            h.calls
                .iter()
                .filter(|c| c.starts_with("pl_groups"))
                .count()
        })
    }

    fn ctx_closes() -> Vec<String> {
        crate::host::fake::with(|h| {
            h.calls
                .iter()
                .filter(|c| c.starts_with("ctx_close"))
                .cloned()
                .collect()
        })
    }

    /// Opens the playlist menu on the installed app, as `run_actions`' CtxOpen arm does.
    fn open_menu(a: &mut App) {
        crate::host::fake::fake_menu();
        let (generation, rows) = host::ctx_build(false).expect("a menu");
        assert!(a.show_context_menu(generation, rows, 40.0, 40.0, false));
        assert!(a.popup_open(), "the menu is open");
    }

    #[test]
    fn an_event_the_borrowed_app_missed_is_latched_and_delivered_once_it_is_free() {
        take_latched();
        install_app();
        // The app is borrowed (a re-entrant call from the host): the event is latched, not lost.
        APP.with(|a| {
            let _held = a.borrow_mut();
            event(host::EV_GROUPS, 0.0);
        });
        assert_eq!(groups_asked(), 0, "nothing reached the app");
        // Still borrowed on the next turn: delivery fails and the kind stays latched.
        APP.with(|a| {
            let _held = a.borrow_mut();
            deliver_latched();
        });
        assert_eq!(groups_asked(), 0);
        // Free: delivered, once.
        deliver_latched();
        assert!(groups_asked() > 0, "the latched EV_GROUPS was delivered");
        assert!(take_latched().is_empty(), "and the latch is empty");
        APP.with(|a| *a.borrow_mut() = None);
    }

    #[test]
    fn deferred_playlist_metadata_preserves_repeat_and_structural_changes_cancel_it() {
        use crate::host::EV_PLAYLIST_INFO;

        for (values, want) in [
            (&[EV_PLAYLIST_INFO, EV_PLAYLIST_INFO][..], EV_PLAYLIST_INFO),
            (&[EV_PLAYLIST_INFO, 0.0], 0.0),
            (&[0.0, EV_PLAYLIST_INFO], 0.0),
        ] {
            take_latched();
            install_app();
            crate::host::fake::with(|h| h.pl.resize(500, "Track".into()));
            let deadline = with_app(|a| {
                a.refresh();
                let r = a.playlist_rect().unwrap();
                a.mouse_down((r.right() - 4.0) as i32, (r.bottom() - 6.0) as i32);
                a.scrollbar_deadline().expect("track repeat is armed")
            })
            .unwrap();

            APP.with(|slot| {
                let _held = slot.borrow_mut();
                for &value in values {
                    event(host::EV_PLAYLIST, value);
                }
                deliver_latched(); // Still borrowed: retain the same classification.
            });

            let mut delivered = Vec::new();
            deliver_latched_with(|a, kind, value| {
                delivered.push((kind, value));
                a.event(kind, value);
            });
            assert_eq!(delivered, [(host::EV_PLAYLIST, want)]);
            let before = with_app(|a| a.playlist_scroll_for_test()).unwrap();
            if want == EV_PLAYLIST_INFO {
                assert_eq!(with_app(|a| a.scrollbar_deadline()), Some(Some(deadline)));
                with_app(|a| a.scrollbar_tick(deadline));
                assert!(with_app(|a| a.playlist_scroll_for_test()).unwrap() > before);
            } else {
                assert_eq!(with_app(|a| a.scrollbar_deadline()), Some(None));
                with_app(|a| a.scrollbar_tick(deadline));
                assert_eq!(with_app(|a| a.playlist_scroll_for_test()), Some(before));
            }
            assert!(take_latched().is_empty());
        }
    }

    #[test]
    fn a_latched_external_focus_restarts_shift_at_the_new_item() {
        use crate::host::fake;
        use crate::ui::Mods;

        for callbacks in [
            &[host::EV_SELECTION_FOCUS][..],
            &[0.0, host::EV_SELECTION_FOCUS],
            &[host::EV_SELECTION_FOCUS, 0.0],
        ] {
            take_latched();
            install_app();
            let shift = Mods {
                shift: true,
                ..Mods::NONE
            };
            let down = VK_DOWN as u32;
            with_app(|a| {
                let r = a.playlist_rect().expect("the playlist");
                let x = (r.x + 40.0) as i32;
                // The album header is row zero, so item 2 is row three.
                let y = (r.y + 3.5 * crate::playlist::ROW_H) as i32;
                a.mouse_down_mods(x, y, Mods::NONE);
                a.mouse_up(x, y);
                a.apply_actions();
                for _ in 0..3 {
                    assert!(a.key_down(down, shift));
                    a.apply_actions();
                }
            });
            let selected = || {
                fake::with(|h| {
                    h.pl_selected
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &s)| s.then_some(i))
                        .collect::<Vec<_>>()
                })
            };
            assert_eq!(selected(), [2, 3, 4, 5]);
            assert_eq!(fake::with(|h| h.pl_focus), 5);
            APP.with(|a| {
                let _held = a.borrow_mut();
                fake::with(|h| h.pl_focus = 10);
                for &value in callbacks {
                    event(host::EV_SELECTION, value);
                }
                deliver_latched(); // Still borrowed: the focus value must survive relatching.
            });
            let mut replayed = Vec::new();
            deliver_latched_with(|a, kind, value| {
                replayed.push((kind, value));
                a.event(kind, value);
            });
            let expected = if callbacks.len() == 1 {
                &[(host::EV_SELECTION, host::EV_SELECTION_FOCUS)][..]
            } else {
                &[
                    (host::EV_SELECTION, 0.0),
                    (host::EV_SELECTION, host::EV_SELECTION_FOCUS),
                ]
            };
            assert_eq!(replayed, expected, "replayed callbacks: {callbacks:?}");
            assert!(take_latched().is_empty());
            assert_eq!(selected(), [2, 3, 4, 5], "only the host focus moved");
            with_app(|a| {
                assert!(a.key_down(down, shift));
                a.apply_actions();
            });
            assert_eq!(selected(), [10, 11], "callbacks: {callbacks:?}");
            assert_eq!(fake::with(|h| h.pl_focus), 11);
            APP.with(|a| *a.borrow_mut() = None);
        }
    }

    #[test]
    fn an_event_outside_any_handler_releases_the_menu_at_once() {
        take_latched();
        install_app();
        let mut a = APP.with(|a| a.borrow_mut().take()).expect("the app");
        open_menu(&mut a);
        APP.with(|s| *s.borrow_mut() = Some(a));
        assert!(
            with_app(|a| a.popup_open()).unwrap_or(false),
            "the menu is open before the event"
        );
        with_app(|a| a.event(host::EV_SELECTION, 0.0));
        assert_eq!(
            with_app(|a| format!("{:?}", a.pending)),
            Some("[CtxClose(1)]".to_string()),
            "the app queued the close"
        );
        assert!(
            !with_app(|a| a.popup_open()).unwrap_or(true),
            "and closed it"
        );
        run_actions();
        assert_eq!(
            ctx_closes().len(),
            1,
            "the menu was released: {:?}",
            crate::host::fake::with(|h| h.calls.clone())
        );

        // The same for a latched playlist change, delivered by sync_window.
        let mut a = APP.with(|a| a.borrow_mut().take()).expect("the app");
        open_menu(&mut a);
        APP.with(|s| *s.borrow_mut() = Some(a));
        APP.with(|a| {
            let _held = a.borrow_mut();
            event(host::EV_PLAYLIST, 0.0);
        });
        assert_eq!(ctx_closes().len(), 1, "still latched, nothing ran yet");
        // With no window there is no sync_window to do both in one turn; it delivers and then
        // drains, which is what these two calls are (checked on the testbed with a real window).
        deliver_latched();
        run_actions();
        assert_eq!(ctx_closes().len(), 2, "the latched change released it too");
        assert!(!with_app(|a| a.popup_open()).unwrap_or(true));
        APP.with(|a| *a.borrow_mut() = None);
    }

    #[test]
    fn a_selection_event_latched_before_the_build_does_not_close_the_new_menu() {
        take_latched();
        install_app();
        crate::host::fake::fake_menu();
        // A selection change arrives while the app is borrowed, before the menu is built: latched.
        APP.with(|a| {
            let _held = a.borrow_mut();
            event(host::EV_SELECTION, 0.0);
        });
        // The release asks for the menu: the latched event is delivered first, and the build then
        // runs with no menu to close.
        with_app(|a| {
            a.pending.push(Action::CtxOpen {
                x: 40.0,
                y: 40.0,
                full: false,
                keyboard: false,
            })
        });
        run_actions();
        assert!(
            with_app(|a| a.popup_open()).unwrap_or(false),
            "the menu is open"
        );
        assert!(
            ctx_closes().is_empty(),
            "nothing closed it: {:?}",
            ctx_closes()
        );
        assert!(take_latched().is_empty(), "the latched event was delivered");
        APP.with(|a| *a.borrow_mut() = None);
    }
}

#[cfg(test)]
mod visualizer_monitor_tests {
    use super::*;

    #[test]
    fn blank_phase_is_first_read_when_visualizer_frames_run() {
        let now = Instant::now();
        assert!(!grid_due(None, false, now));
        assert!(grid_due(None, true, now));
        assert!(!grid_due(Some(now), true, now));
        assert!(grid_due(Some(now), true, now + Duration::from_secs(6)));
    }

    #[test]
    fn equal_refresh_rates_do_not_share_the_primarys_blank_phase() {
        let grid = Some((Instant::now(), Duration::from_micros(6945)));
        let primary = Some((143.98, grid));
        assert_eq!(
            frame_timing(Some(144.0), true, primary),
            (Some(143.98), grid)
        );
        assert_eq!(
            frame_timing(Some(144.0), false, primary),
            (Some(144.0), None)
        );
        assert_eq!(frame_timing(Some(60.0), false, primary), (Some(60.0), None));
    }
}
