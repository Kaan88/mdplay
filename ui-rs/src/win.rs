//! The Win32 window, on foobar2000's main thread. foobar2000 owns the message loop, so there is no
//! winit here: a plain window class and window procedure, painted by blitting mdshared's software
//! `Bitmap` with SetDIBitsToDevice (the whole frame is composed off-screen first, so no flicker).

use crate::host;
use crate::theme;
use crate::ui::{Action, App, Cursor, MIN_H, MIN_W, wants_tick};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::HookProc;

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 200;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static HOOK: Cell<Option<HookProc>> = const { Cell::new(None) };
    static HWND_MAIN: Cell<isize> = const { Cell::new(0) };
    /// Test mode only: a posted click is between its down and up. SetCapture makes Windows send a
    /// button-less WM_MOUSEMOVE from the real cursor position; while this is set such moves count
    /// as 'button held', as they would for a person holding the button.
    static TEST_DOWN: Cell<bool> = const { Cell::new(false) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    /// Whether the seekbar timer is running (see `sync_timer`).
    static TIMER_ON: Cell<bool> = const { Cell::new(false) };
    static PENDING_STATUS: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
    /// foobar2000 events that arrived while the app was borrowed, one bit per kind (`latch`);
    /// `sync_window` delivers them on the next turn, so a lost EV_GROUPS cannot leave the view
    /// without its headers until some later change.
    static PENDING_EVENTS: Cell<u8> = const { Cell::new(0) };
    static LAST_TITLE: RefCell<String> = const { RefCell::new(String::new()) };
    /// The cursor last put on the window, so a mouse move only calls SetCursor when it changed.
    static LAST_CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
}

/// Test mode (MDPLAY_TEST_OFFSCREEN=1): the window is created far off-screen, shown without
/// activation, never takes the foreground and neither reads nor writes the saved placement, so
/// automated runs cannot disturb the person using the machine.
fn offscreen() -> bool {
    std::env::var_os("MDPLAY_TEST_OFFSCREEN").is_some_and(|v| v != "0" && !v.is_empty())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn colorref(c: [u8; 3]) -> u32 {
    c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16
}

/// Runs `f` on the app unless it is already borrowed (a re-entrant call from the host).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// Puts `c` on the window now and remembers it.
fn set_cursor(c: Cursor) {
    let id = match c {
        Cursor::Arrow => IDC_ARROW,
        Cursor::SizeWe => IDC_SIZEWE,
        Cursor::SizeNs => IDC_SIZENS,
    };
    LAST_CURSOR.set(c);
    unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), id)) };
}

/// Keeps the cursor in step with the app. `WM_SETCURSOR` arrives before the `WM_MOUSEMOVE` that
/// changes a hover, so the move that changes it sets the cursor too instead of showing the
/// previous one until the next message.
fn sync_cursor() {
    if let Some(c) = with_app(|a| a.cursor())
        && LAST_CURSOR.get() != c
    {
        set_cursor(c);
    }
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
                Action::PlPlay(i) => host::pl_play(i),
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
        unsafe { SetTimer(hwnd as HWND, TIMER_ID, TIMER_MS, None) };
        with_app(|a| a.refresh());
    } else {
        unsafe { KillTimer(hwnd as HWND, TIMER_ID) };
    }
}

/// The event kinds that are latched, in the order they are delivered: the playlist first, since
/// it re-reads everything the others do.
const LATCHED: [i32; 3] = [host::EV_PLAYLIST, host::EV_GROUPS, host::EV_SELECTION];

/// Remembers an event the app could not take now. Kinds outside `LATCHED` are dropped: every
/// other event only asks for a re-read, which the next refresh does anyway.
fn latch(kind: i32) {
    if let Some(k) = LATCHED.iter().position(|l| *l == kind) {
        PENDING_EVENTS.set(PENDING_EVENTS.get() | 1 << k);
    }
}

/// The latched kinds, each once, in `LATCHED` order; the latch is empty afterwards.
fn take_latched() -> Vec<i32> {
    let bits = PENDING_EVENTS.replace(0);
    LATCHED
        .iter()
        .enumerate()
        .filter(|(k, _)| bits & 1 << k != 0)
        .map(|(_, kind)| *kind)
        .collect()
}

/// Delivers the events that arrived while the app was borrowed; still borrowed (or no app),
/// they stay latched for the next turn.
fn deliver_latched() {
    let kinds = take_latched();
    if !kinds.is_empty()
        && with_app(|a| {
            for k in &kinds {
                a.event(*k);
            }
        })
        .is_none()
    {
        kinds.iter().for_each(|k| latch(*k));
    }
}

/// Applies the app's title and repaints when it changed.
fn sync_window() {
    let hwnd = HWND_MAIN.get();
    if hwnd == 0 {
        return;
    }
    deliver_latched();
    sync_timer();
    // A status override that arrived while the app was borrowed is applied now.
    if let Some(p) = PENDING_STATUS.with(|p| p.borrow_mut().take())
        && with_app(|a| a.set_status_override(p.clone())).is_none()
    {
        PENDING_STATUS.with(|q| *q.borrow_mut() = Some(p));
    }
    // Borrowed (re-entrant call): leave the title and repaint to the next sync.
    let Some((dirty, title)) = with_app(|a| (a.dirty, a.title.clone())) else {
        return;
    };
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
    if dirty {
        unsafe { InvalidateRect(hwnd as HWND, std::ptr::null(), 0) };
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

pub fn create(hook: Option<HookProc>) -> isize {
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
        if hwnd.is_null() {
            host::log("mdplay: CreateWindowExW failed");
            return 0;
        }
        HWND_MAIN.set(hwnd as isize);

        // Dark title bar, tinted to the toolbar (Windows 11 honours the caption colour).
        let one: u32 = 1;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&one as *const u32).cast::<c_void>(),
            4,
        );
        let cap = colorref(theme::BAR);
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            (&cap as *const u32).cast::<c_void>(),
            4,
        );
        let txt = colorref(theme::TEXT);
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR as u32,
            (&txt as *const u32).cast::<c_void>(),
            4,
        );

        if offscreen() {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        } else {
            restore_placement(hwnd);
        }

        let (w, h) = client_size(hwnd);
        APP.with(|a| *a.borrow_mut() = Some(App::new(scale_of(hwnd), w, h)));
        sync_window();
        hwnd as isize
    }
}

pub fn destroy() {
    let hwnd = HWND_MAIN.get();
    if hwnd != 0 {
        unsafe {
            if !offscreen() {
                save_placement(hwnd as HWND);
            }
            KillTimer(hwnd as HWND, TIMER_ID);
            TIMER_ON.set(false);
            HWND_MAIN.set(0);
            DestroyWindow(hwnd as HWND);
        }
    }
    APP.with(|a| *a.borrow_mut() = None);
    HOOK.set(None);
}

pub fn activate() {
    let hwnd = HWND_MAIN.get() as HWND;
    if hwnd.is_null() {
        return;
    }
    if offscreen() {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else if IsWindowVisible(hwnd) == 0 {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
    }
}

pub fn hide() {
    let hwnd = HWND_MAIN.get() as HWND;
    if !hwnd.is_null() {
        unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
    }
}

pub fn is_visible() -> bool {
    let hwnd = HWND_MAIN.get() as HWND;
    !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

pub fn set_status_override(text: Option<String>) {
    PENDING_STATUS.with(|p| *p.borrow_mut() = Some(text));
    sync_window();
}

pub fn event(kind: i32, _value: f64) {
    // Every event means "re-read the state"; the app diffs it and repaints if needed. A playlist
    // content change is the one that also throws away the formatted rows.
    if with_app(|a| a.event(kind)).is_none() {
        latch(kind);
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

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // foobar2000 gets every message first (global shortcuts, taskbar buttons, session end...).
    if let Some(hook) = HOOK.get() {
        let mut ret: isize = 0;
        if unsafe { hook(hwnd, msg, wp, lp, &mut ret) } != 0 {
            return ret;
        }
    }
    match catch_wndproc(hwnd, msg, wp, lp) {
        Some(r) => r,
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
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
        WM_PAINT => {
            unsafe {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                APP.with(|a| {
                    if let Ok(mut g) = a.try_borrow_mut()
                        && let Some(app) = g.as_mut()
                    {
                        app.paint();
                        blit(hdc, app.bitmap());
                    }
                });
                EndPaint(hwnd, &ps);
            }
            Some(0)
        }
        WM_SIZE => {
            if wp as u32 != SIZE_MINIMIZED {
                let (w, h) = client_size(hwnd);
                let s = scale_of(hwnd);
                with_app(|a| a.resize(w, h, s));
            }
            // Minimized or restored: the timer follows (sync_timer).
            sync_window();
            Some(0)
        }
        WM_DPICHANGED => {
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
            let (w, h) = client_size(hwnd);
            let s = ((wp & 0xffff) as f32).max(96.0) / 96.0;
            with_app(|a| a.resize(w, h, s));
            sync_window();
            Some(0)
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
                mm.ptMinTrackSize.x = r.right - r.left;
                mm.ptMinTrackSize.y = r.bottom - r.top;
            }
            Some(0)
        }
        WM_TIMER if wp == TIMER_ID => {
            with_app(|a| a.refresh());
            sync_window();
            Some(0)
        }
        WM_SETCURSOR => {
            // Only the client area: the caption and frame keep Windows' own cursors. Windows
            // resets the cursor with every WM_SETCURSOR, so this always sets it, not only on a
            // change.
            if (lp as usize & 0xffff) as u32 == HTCLIENT {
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
            with_app(|a| a.mouse_move(lo_i16(lp), hi_i16(lp), wp & 1 != 0 || TEST_DOWN.get()));
            run_actions();
            sync_cursor();
            Some(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.set(false);
            with_app(|a| a.mouse_leave());
            sync_cursor();
            sync_window();
            Some(0)
        }
        WM_LBUTTONDOWN => {
            TEST_DOWN.set(offscreen());
            unsafe { SetCapture(hwnd) };
            with_app(|a| a.mouse_down(lo_i16(lp), hi_i16(lp)));
            run_actions();
            Some(0)
        }
        WM_LBUTTONDBLCLK => {
            // The second press of a double click: it selects like any click and then plays the row.
            TEST_DOWN.set(offscreen());
            unsafe { SetCapture(hwnd) };
            with_app(|a| a.double_click(lo_i16(lp), hi_i16(lp)));
            run_actions();
            Some(0)
        }
        WM_LBUTTONUP => {
            // Release the capture only AFTER mouse_up: ReleaseCapture sends WM_CAPTURECHANGED
            // synchronously, which cancels the press that mouse_up is about to complete.
            TEST_DOWN.set(false);
            with_app(|a| a.mouse_up(lo_i16(lp), hi_i16(lp)));
            run_actions();
            unsafe { ReleaseCapture() };
            sync_cursor();
            Some(0)
        }
        WM_CAPTURECHANGED => {
            // Capture went to another window (Alt+Tab, a dialog): the drag cannot continue.
            if lp != hwnd as isize {
                TEST_DOWN.set(false);
                with_app(|a| a.cancel_drag());
                sync_cursor();
                sync_window();
            }
            None
        }
        WM_NCDESTROY => {
            unsafe { KillTimer(hwnd, TIMER_ID) };
            TIMER_ON.set(false);
            HWND_MAIN.set(0);
            None
        }
        WM_MOUSEWHEEL => {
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
            let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k as i32) } < 0;
            let mods = crate::ui::Mods {
                shift: held(VK_SHIFT),
                ctrl: held(VK_CONTROL),
                alt: msg == WM_SYSKEYDOWN || held(VK_MENU),
            };
            let consumed = with_app(|a| a.key_down(vk, mods)).unwrap_or(false);
            if consumed {
                run_actions();
                return Some(0);
            }
            sync_window(); // the popup may just have been closed by a key we pass through
            if host::key(vk) {
                return Some(0);
            }
            None
        }
        WM_CLOSE => {
            // Closing the main window quits foobar2000; the core then calls shutdown().
            host::cmd(host::CMD_EXIT);
            Some(0)
        }
        WM_EXITSIZEMOVE => {
            unsafe { save_placement(hwnd) };
            None
        }
        _ => None,
    }
}

unsafe fn blit(hdc: HDC, bmp: &mdshared_text::Bitmap) {
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = bmp.width as i32;
    bi.bmiHeader.biHeight = -(bmp.height as i32); // top-down
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    unsafe {
        SetDIBitsToDevice(
            hdc,
            0,
            0,
            bmp.width,
            bmp.height,
            0,
            0,
            0,
            bmp.height,
            bmp.pixels.as_ptr().cast(),
            &bi,
            DIB_RGB_COLORS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_the_app_could_not_take_is_delivered_on_the_next_turn() {
        take_latched();
        latch(host::EV_GROUPS);
        latch(host::EV_PLAYLIST);
        latch(host::EV_GROUPS);
        // Not a latched kind: a re-read the next refresh does anyway.
        latch(5);
        assert_eq!(take_latched(), [host::EV_PLAYLIST, host::EV_GROUPS]);
        assert!(take_latched().is_empty(), "delivered once");
        latch(host::EV_SELECTION);
        assert_eq!(take_latched(), [host::EV_SELECTION]);
    }

    /// An app over the fake host with a grouped playlist, installed where `with_app` finds it.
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

    fn groups_asked() -> usize {
        crate::host::fake::with(|h| {
            h.calls
                .iter()
                .filter(|c| c.starts_with("pl_groups"))
                .count()
        })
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
}
