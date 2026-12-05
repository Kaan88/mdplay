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
const WM_CHAR: u32 = 0x0102;
const WM_CONTEXTMENU: u32 = 0x007B;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 200;
/// The submenu-hover timer: one shot, armed only while the pointer rests on a row (D-020).
const DWELL_ID: usize = 2;
/// MOCKUP: the frame timer, armed for the next deadline of something that moves (the spectrum
/// and meters while audio arrives and while they fall, a glide, a menu's hover delay) and killed
/// when nothing moves, so the window sleeps.
const FRAME_ID: usize = 3;
const WM_MOUSEHWHEEL: u32 = 0x020E;
/// `SPI_GETMENUSHOWDELAY`'s answer when it cannot be read, and the bounds it is kept in.
const MENU_DELAY_DEFAULT: u32 = 400;
const MENU_DELAY_MIN: u32 = 10;
const MENU_DELAY_MAX: u32 = 2000;
/// `MK_SHIFT` in a message's `wParam`.
const MK_SHIFT_BIT: usize = 0x0004;

/// Every timer id this window may ever start. A test asserts no other appears (D-011: nothing
/// polls; there is exactly one shot for the submenu hover).
#[cfg_attr(not(test), allow(dead_code))]
const TIMER_IDS: [usize; 2] = [TIMER_ID, DWELL_ID];

/// `SetTimer`, and in tests a note of which ids were used, so a timer added elsewhere fails the
/// watchdog in the tests below.
fn set_timer(hwnd: HWND, id: usize, ms: u32) {
    #[cfg(test)]
    TIMERS_SEEN.with(|t| {
        let mut t = t.borrow_mut();
        if !t.contains(&id) {
            t.push(id);
        }
    });
    unsafe { SetTimer(hwnd, id, ms, None) };
}

#[cfg(test)]
thread_local! {
    static TIMERS_SEEN: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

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
    /// MOCKUP: whether the frame timer is armed (see `sync_frame`).
    static FRAME_ON: Cell<bool> = const { Cell::new(false) };
    static PENDING_STATUS: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
    /// foobar2000 events that arrived while the app was borrowed, one bit per kind (`latch`);
    /// `sync_window` delivers them on the next turn, so a lost EV_GROUPS cannot leave the view
    /// without its headers until some later change.
    static PENDING_EVENTS: Cell<u8> = const { Cell::new(0) };
    static LAST_TITLE: RefCell<String> = const { RefCell::new(String::new()) };
    /// The cursor last put on the window, so a mouse move only calls SetCursor when it changed.
    static LAST_CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Default) };
    /// The last key pressed and not swallowed, which decides whether `WM_CONTEXTMENU` came from
    /// the Menu key with Shift (the full menu) or from Shift+F10 (the reduced one).
    static LAST_KEY: Cell<u32> = const { Cell::new(0) };
    /// A key whose press closed a popup: its auto-repeat is swallowed so it does not then act on
    /// the list the popup was over.
    static SWALLOW: Cell<Option<u32>> = const { Cell::new(None) };
    /// The level and row the dwell timer is running for (see `sync_dwell`).
    static DWELL_ARMED: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    /// `SPI_GETMENUSHOWDELAY`, read once when the window is made.
    static MENU_DELAY: Cell<u32> = const { Cell::new(MENU_DELAY_DEFAULT) };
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
        // MOCKUP: the shared cursor enum mapped to the system's cursors.
        Cursor::ResizeEw => IDC_SIZEWE,
        Cursor::ResizeNs => IDC_SIZENS,
        Cursor::ResizeNwse => IDC_SIZENWSE,
        Cursor::ResizeNesw => IDC_SIZENESW,
        Cursor::Hand => IDC_HAND,
        Cursor::Text => IDC_IBEAM,
        Cursor::Move | Cursor::Grab | Cursor::Grabbing => IDC_SIZEALL,
        Cursor::NotAllowed => IDC_NO,
        Cursor::Wait => IDC_WAIT,
        Cursor::Progress => IDC_APPSTARTING,
        Cursor::Crosshair => IDC_CROSS,
        _ => IDC_ARROW,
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
                Action::PlCtxSelect(f, n) => host::pl_context_select(f, n),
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
                        && !with_app(|a| a.show_context_menu(generation, rows, x, y, keyboard))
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
const LATCHED: [(i32, f64); 5] = [
    (host::EV_PLAYLIST, 0.0),
    (host::EV_PLAYLIST, host::EV_PLAYLIST_INFO),
    (host::EV_GROUPS, 0.0),
    (host::EV_SELECTION, 0.0),
    (host::EV_ART, 0.0),
];

/// Remembers an event the app could not take now. Kinds outside `LATCHED` are dropped: every
/// other event only asks for a re-read, which the next refresh does anyway.
fn latch(kind: i32, value: f64) {
    let value = match kind {
        host::EV_PLAYLIST if value == host::EV_PLAYLIST_INFO => value,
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

/// Delivers the events that arrived while the app was borrowed; still borrowed (or no app),
/// they stay latched for the next turn.
fn deliver_latched() {
    let events = take_latched();
    if !events.is_empty()
        && with_app(|a| {
            for &(kind, value) in &events {
                a.event(kind, value);
            }
        })
        .is_none()
    {
        for (kind, value) in events {
            latch(kind, value);
        }
    }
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
            set_timer(hwnd as HWND, DWELL_ID, MENU_DELAY.get());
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
    if hwnd == 0 {
        return;
    }
    // MOCKUP: the fake shim's callbacks (a selection, a track change, finished art), delivered as
    // the real shim's posted events would be.
    for (kind, value) in crate::shim::take_events() {
        if with_app(|a| a.event(kind, value)).is_none() {
            latch(kind, value);
        }
    }
    deliver_latched();
    // Something queued outside any handler (a latched event, a resize, a mouse leave) may need the
    // host now, and a close must not wait for the next input message: no queued action waits
    // (D-020). `run_actions` ends here again, and finds nothing pending.
    if with_app(|a| !a.pending.is_empty()).unwrap_or(false) {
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
    sync_dwell();
    sync_frame();
}

/// MOCKUP: keeps the frame timer on the app's next deadline, or off when there is none.
fn sync_frame() {
    let hwnd = HWND_MAIN.get();
    if hwnd == 0 {
        return;
    }
    let Some(want) = with_app(|a| a.next_wake()) else {
        return;
    };
    match want {
        Some(at) => {
            let ms = at
                .saturating_duration_since(std::time::Instant::now())
                .as_millis()
                .clamp(1, 1000) as u32;
            set_timer(hwnd as HWND, FRAME_ID, ms);
            FRAME_ON.set(true);
        }
        None if FRAME_ON.get() => {
            unsafe { KillTimer(hwnd as HWND, FRAME_ID) };
            FRAME_ON.set(false);
        }
        None => {}
    }
    with_app(|a| a.ex.awake = FRAME_ON.get());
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

        // How long a pointer must rest on a popup row before its submenu opens: the system's own
        // menu delay, read once (a failure keeps 400 ms).
        let mut delay: u32 = 0;
        let ok = SystemParametersInfoW(
            SPI_GETMENUSHOWDELAY,
            0,
            (&mut delay as *mut u32).cast::<c_void>(),
            0,
        );
        let delay = if ok == 0 {
            MENU_DELAY_DEFAULT
        } else {
            delay.clamp(MENU_DELAY_MIN, MENU_DELAY_MAX)
        };
        MENU_DELAY.set(delay);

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
    // The art jobs and their results belong to the window: they go before it does (D-021).
    with_app(|a| a.art_cancel());
    host::art_cancel_all();
    let hwnd = HWND_MAIN.get();
    if hwnd != 0 {
        unsafe {
            if !offscreen() {
                save_placement(hwnd as HWND);
            }
            KillTimer(hwnd as HWND, TIMER_ID);
            KillTimer(hwnd as HWND, DWELL_ID);
            KillTimer(hwnd as HWND, FRAME_ID);
            TIMER_ON.set(false);
            DWELL_ARMED.set(None);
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

pub fn event(kind: i32, value: f64) {
    // Every event means "re-read the state"; the app diffs it and repaints if needed. A playlist
    // content change is the one that also throws away the formatted rows; the value tells an
    // item-info change from a structural one, which decides whether the menu stays open (D-020).
    if with_app(|a| a.event(kind, value)).is_none() {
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
                // MOCKUP: the frame just drawn may have started or ended a motion.
                sync_frame();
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
        WM_TIMER if wp == FRAME_ID => {
            unsafe { KillTimer(hwnd, FRAME_ID) };
            FRAME_ON.set(false);
            with_app(|a| a.frame());
            sync_window();
            Some(0)
        }
        WM_MOUSEHWHEEL => {
            let mut pt = windows_sys::Win32::Foundation::POINT {
                x: lo_i16(lp),
                y: hi_i16(lp),
            };
            unsafe { ScreenToClient(hwnd, &mut pt) };
            // A tilt to the right is positive; the list takes right as "forward".
            let delta = hi_i16(wp as isize) as f32 / 120.0;
            with_app(|a| a.hwheel(pt.x, pt.y, -delta));
            run_actions();
            Some(0)
        }
        WM_TIMER if wp == TIMER_ID => {
            with_app(|a| a.refresh());
            sync_window();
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
            if (lp as usize & 0xffff) as u32 == HTCLIENT {
                let cursor = with_app(|a| a.cursor()).unwrap_or(Cursor::Default);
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
            // synchronously, which cancels the press that mouse_up is about to complete. The
            // actions then run with no capture held, so a menu command that opens a modal dialog
            // or a modeless window gets its own mouse input (D-020).
            TEST_DOWN.set(false);
            with_app(|a| a.mouse_up(lo_i16(lp), hi_i16(lp)));
            unsafe { ReleaseCapture() };
            run_actions();
            sync_cursor();
            Some(0)
        }
        // A right press: the selection it makes, and the release asks for the menu. No capture: a
        // native menu takes none either.
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
            with_app(|a| a.right_down(lo_i16(lp), hi_i16(lp)));
            run_actions();
            Some(0)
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
        WM_CHAR => {
            let consumed = char::from_u32(wp as u32)
                .map(|ch| with_app(|a| a.char_in(ch)).unwrap_or(false))
                .unwrap_or(false);
            if consumed {
                run_actions();
                Some(0)
            } else {
                None
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            if SWALLOW.get() == Some(wp as u32) {
                SWALLOW.set(None);
            }
            None
        }
        // A popup closes when the window stops being the place the pointer acts on, and the frame
        // taking the press does the same; the default handling still runs.
        WM_ACTIVATE if (wp as u32 & 0xffff) == WA_INACTIVE => {
            with_app(|a| a.close_popups_on_deactivate());
            run_actions();
            None
        }
        WM_CANCELMODE | WM_ENTERSIZEMOVE | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
            with_app(|a| a.close_popups_on_deactivate());
            run_actions();
            None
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
            unsafe {
                KillTimer(hwnd, TIMER_ID);
                KillTimer(hwnd, DWELL_ID);
                KillTimer(hwnd, FRAME_ID);
            }
            TIMER_ON.set(false);
            DWELL_ARMED.set(None);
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
            let shift = wp & MK_SHIFT_BIT != 0;
            with_app(|a| {
                a.wheel_shift = shift;
                a.wheel(pt.x, pt.y, delta)
            });
            run_actions();
            Some(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wp as u32;
            // A key held down has its high bit set. WM_SYSKEYDOWN is Alt (or F10) by definition.
            let repeat = (lp as usize) & (1 << 30) != 0;
            // The key that closed a popup does not auto-repeat into the list underneath it.
            if swallow_repeat(SWALLOW.get(), vk, repeat) {
                return Some(0);
            }
            SWALLOW.set(None);
            LAST_KEY.set(vk);
            let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k as i32) } < 0;
            let mods = crate::ui::Mods {
                shift: held(VK_SHIFT),
                ctrl: held(VK_CONTROL),
                alt: msg == WM_SYSKEYDOWN || held(VK_MENU),
            };
            let open = with_app(|a| a.popup_open()).unwrap_or(false);
            let consumed = with_app(|a| a.key_down(vk, mods)).unwrap_or(false);
            if open && !with_app(|a| a.popup_open()).unwrap_or(true) {
                SWALLOW.set(Some(vk));
            }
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

#[cfg(test)]
#[test]
fn deactivation_cancels_the_mockup_scrollbar_before_the_next_frame() {
    crate::shim::install();
    crate::shim::with(|s| s.playing = None);
    host::fake::reset();
    host::fake::with(|h| h.pl.resize(500, "Track".into()));
    APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
    with_app(|a| {
        a.refresh();
        let r = a.playlist_rect().unwrap();
        a.mouse_down((r.right() - 4.0) as i32, (r.bottom() - 6.0) as i32);
    });
    let due = with_app(|a| a.scrollbar_deadline_for_test())
        .flatten()
        .expect("track is held");
    assert_eq!(with_app(|a| a.next_wake()).flatten(), Some(due));
    handle(std::ptr::null_mut(), WM_ACTIVATE, WA_INACTIVE as usize, 0);
    assert_ne!(with_app(|a| a.next_wake()).flatten(), Some(due));
    assert_eq!(with_app(|a| a.scrollbar_deadline_for_test()), Some(None));
    APP.with(|a| *a.borrow_mut() = None);
}

#[cfg(test)]
#[test]
fn the_mockup_latch_keeps_playlist_metadata_without_a_structural_change() {
    event_while_borrowed(&[host::EV_PLAYLIST_INFO]);
    assert_eq!(
        take_latched(),
        [(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO)]
    );
    for events in [[0.0, host::EV_PLAYLIST_INFO], [host::EV_PLAYLIST_INFO, 0.0]] {
        event_while_borrowed(&events);
        assert_eq!(take_latched(), [(host::EV_PLAYLIST, 0.0)]);
    }
}

#[cfg(test)]
fn event_while_borrowed(values: &[f64]) {
    APP.with(|slot| {
        let _held = slot.borrow_mut();
        for &value in values {
            event(host::EV_PLAYLIST, value);
        }
        deliver_latched();
    });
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
