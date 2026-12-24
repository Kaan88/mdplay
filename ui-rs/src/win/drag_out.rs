//! Rows dragged out of mdplay (D-200): a row drag (D-036) whose pointer leaves mdplay's own surface
//! goes on as OLE's `DoDragDrop`, with foobar2000's own data object of the selection (the shim's,
//! as the clipboard's copy), so Explorer, other programs and other windows take it as they take
//! one from Default UI's list. Inside the window the drag stays mdplay's captured one, with its
//! marker, edge scrolling, reorder and copy onto tabs: when the pointer comes back over mdplay's
//! own surface the drop source cancels OLE's drag, and the window takes the drag back (or, if the
//! button came up there, drops it there), as libPPUI's list source does with its own window.
//!
//! `DoDragDrop` is modal but pumps this thread's messages while it runs: foobar2000's posted
//! callbacks, mdplay's timers, frames and paints go on. The source is a hand-written COM object, as
//! the drop target in `win.rs` is (no new dependency), and each of its calls runs under
//! `catch_unwind` (D-007).

use super::{
    E_FAIL, E_INVALIDARG, E_NOINTERFACE, E_POINTER, IID_IUNKNOWN, NC_TRACKING, S_OK, TEST_DOWN,
    TRACKING, WM_MOUSELEAVE, WM_NCMOUSELEAVE, guarded, offscreen, run_actions, same_guid,
    sync_window, with_app,
};
use crate::host::{self, Edited};
use crate::ui::DragOutEnd;
use std::cell::Cell;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, POINT, RECT,
};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows_sys::Win32::System::Ole::{DoDragDrop, OleInitialize, OleUninitialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, GetSystemMetrics, IsWindow, SM_SWAPBUTTON, WM_CANCELMODE,
    WM_CLOSE, WM_CONTEXTMENU, WM_KEYDOWN, WM_KEYFIRST, WM_KEYLAST, WM_MOUSEFIRST, WM_MOUSELAST,
    WM_NCDESTROY, WM_NCMOUSEMOVE, WM_NCXBUTTONDBLCLK, WindowFromPoint,
};
use windows_sys::core::{GUID, HRESULT};

const DROPEFFECT_NONE: u32 = 0;
const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_MOVE: u32 = 2;
const DROPEFFECT_SCROLL: u32 = 0x8000_0000;
/// `MK_LBUTTON` and `MK_RBUTTON` in OLE's key state.
const MK_LBUTTON: u32 = 1;
const MK_RBUTTON: u32 = 2;
const MK_SHIFT: u32 = 4;

/// `IDropSource`'s identifier, which windows-sys does not name.
const IID_IDROPSOURCE: GUID = GUID {
    data1: 0x121,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};

thread_local! {
    /// A drag out is running (inside `DoDragDrop`): the capture OLE takes ends no drag, and the
    /// window's own drop target refuses the drag (its files are mdplay's own rows).
    static OUT: Cell<Option<HWND>> = const { Cell::new(None) };
    static CANCEL: Cell<bool> = const { Cell::new(false) };
    static CLOSE: Cell<Close> = const { Cell::new(Close::None) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Close {
    None,
    Pending,
    Destroyed,
}

/// Whether a drag out is running now.
pub(super) fn running() -> bool {
    OUT.get().is_some()
}

pub(super) fn cancel() {
    if running() {
        CANCEL.set(true);
    }
}

/// Messages dispatched to the source window by the modal loop cannot start another press or
/// invoke a shortcut. Paints and host events can still be dispatched while no App is borrowed.
pub(super) fn intercept(hwnd: HWND, msg: u32, wp: usize) -> bool {
    if OUT.get() != Some(hwnd) {
        return false;
    }
    if (msg == WM_KEYDOWN && wp == usize::from(VK_ESCAPE))
        || matches!(msg, WM_CANCELMODE | WM_CLOSE | WM_NCDESTROY)
    {
        CANCEL.set(true);
    }
    match msg {
        WM_CLOSE => {
            if CLOSE.get() != Close::Destroyed {
                CLOSE.set(Close::Pending);
            }
            return true;
        }
        WM_NCDESTROY => CLOSE.set(Close::Destroyed),
        WM_MOUSELEAVE => TRACKING.set(false),
        WM_NCMOUSELEAVE => NC_TRACKING.set(false),
        _ => {}
    }
    matches!(
        msg,
        WM_KEYFIRST..=WM_KEYLAST
            | WM_MOUSEFIRST..=WM_MOUSELAST
            | WM_NCMOUSEMOVE..=WM_NCXBUTTONDBLCLK
            | WM_MOUSELEAVE
            | WM_NCMOUSELEAVE
            | WM_CONTEXTMENU
    )
}

struct Modal(HWND);

impl Modal {
    fn enter(hwnd: HWND) -> Self {
        CANCEL.set(false);
        CLOSE.set(Close::None);
        OUT.set(Some(hwnd));
        Self(hwnd)
    }
}

impl Drop for Modal {
    fn drop(&mut self) {
        OUT.set(None);
        CANCEL.set(false);
        // The OLE call and the payload (including unwinding cleanup) have both finished. Post
        // rather than dispatch so the current mouse message can finish before exit or hide.
        if CLOSE.replace(Close::None) == Close::Pending {
            post_close(self.0);
        }
    }
}

#[cfg(not(test))]
fn post_close(hwnd: HWND) {
    if unsafe { IsWindow(hwnd) } != 0 {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd, WM_CLOSE, 0, 0) };
    }
}

#[cfg(test)]
fn post_close(hwnd: HWND) {
    tests::post_close(hwnd);
}

/// Keep the apartment alive through release of the drag objects even if window destruction
/// has already released the registration's own reference.
struct OleApartment(bool);

impl Drop for OleApartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { OleUninitialize() };
        }
    }
}

/// What the drop source answers one turn of OLE's loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The drag goes on.
    Go,
    /// Drop on the target under the pointer.
    Drop,
    /// End OLE's drag; with how it ended when it came back to mdplay's window.
    Cancel(Option<DragOutEnd>),
}

/// One turn of OLE's loop: Escape or the right button cancel; the pointer back over mdplay's own
/// surface (`over`, a client point) hands the drag back to the window, held or released there; a
/// release elsewhere asks OLE to drop, so the target at release decides the final effect.
fn step(escape: bool, keys: u32, over: Option<(i32, i32)>) -> Step {
    if escape || keys & MK_RBUTTON != 0 {
        return Step::Cancel(None);
    }
    let released = keys & MK_LBUTTON == 0;
    if let Some((x, y)) = over {
        return Step::Cancel(Some(DragOutEnd::Back { x, y, released }));
    }
    if released { Step::Drop } else { Step::Go }
}

/// How the drag ended, from `DoDragDrop`'s answer, the effect its target gave and what the source
/// saw come back. Only a successful drop with a single offered effect is accepted.
fn finish(hr: HRESULT, effect: u32, offered: u32, back: Option<DragOutEnd>) -> DragOutEnd {
    let effect = effect & !DROPEFFECT_SCROLL;
    match hr {
        DRAGDROP_S_DROP
            if matches!(effect, DROPEFFECT_MOVE | DROPEFFECT_COPY) && offered & effect != 0 =>
        {
            DragOutEnd::Dropped {
                moved: effect == DROPEFFECT_MOVE,
            }
        }
        DRAGDROP_S_CANCEL => back.unwrap_or(DragOutEnd::Cancelled),
        _ if hr < 0 => DragOutEnd::Failed,
        _ => DragOutEnd::Cancelled,
    }
}

/// The drop source: where the window is and how the drag came back, if it did.
#[repr(C)]
struct DropSource {
    vtbl: *const DropSourceVtbl,
    refs: Cell<u32>,
    hwnd: HWND,
    back: Cell<Option<DragOutEnd>>,
    shift_move: bool,
    shift_release: Cell<bool>,
    released: Cell<bool>,
    /// The client point of the pointer when it is over mdplay's own surface (`over_own`, a fake in
    /// the tests).
    over: fn(HWND) -> Option<(i32, i32)>,
}

#[repr(C)]
struct DropSourceVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    query_continue_drag: unsafe extern "system" fn(*mut c_void, i32, u32) -> HRESULT,
    give_feedback: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
}

#[cfg(test)]
thread_local! {
    /// The drop sources made and freed in this thread, as (made, freed).
    static SOURCES: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

#[cfg(test)]
impl Drop for DropSource {
    fn drop(&mut self) {
        SOURCES.with(|t| {
            let (made, freed) = t.get();
            t.set((made, freed + 1));
        });
    }
}

unsafe extern "system" fn ds_query_interface(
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
        if same_guid(&id, &IID_IUNKNOWN) || same_guid(&id, &IID_IDROPSOURCE) {
            *out = me;
            ds_add_ref(me);
            S_OK
        } else {
            E_NOINTERFACE
        }
    })
}

unsafe extern "system" fn ds_add_ref(me: *mut c_void) -> u32 {
    guarded(1, || unsafe {
        let s = &*(me as *const DropSource);
        s.refs.set(s.refs.get() + 1);
        s.refs.get()
    })
}

unsafe extern "system" fn ds_release(me: *mut c_void) -> u32 {
    guarded(0, || unsafe {
        let s = &*(me as *const DropSource);
        let left = s.refs.get().saturating_sub(1);
        s.refs.set(left);
        if left == 0 {
            drop(Box::from_raw(me as *mut DropSource));
        }
        left
    })
}

unsafe extern "system" fn ds_query_continue_drag(
    me: *mut c_void,
    escape: i32,
    keys: u32,
) -> HRESULT {
    guarded(DRAGDROP_S_CANCEL, || unsafe {
        let s = &*(me as *const DropSource);
        // If the platform call panics, cancel without handing back or dropping anything.
        s.back.set(None);
        s.shift_release.set(false);
        s.released.set(false);
        // OLE's allowed effects cannot be narrowed once the loop starts. Releasing Shift
        // cancels a Move-capable drag before a target can choose Move without that modifier.
        let shift_lost = s.shift_move && keys & MK_SHIFT == 0;
        if escape != 0 || keys & MK_RBUTTON != 0 || shift_lost {
            cancel();
        }
        let cancel = escape != 0 || shift_lost || CANCEL.get();
        let over = if cancel { None } else { (s.over)(s.hwnd) };
        match step(cancel, keys, over) {
            Step::Go => S_OK,
            Step::Drop => {
                s.released.set(true);
                s.shift_release.set(s.shift_move && keys & MK_SHIFT != 0);
                if s.shift_release.get() {
                    host::pl_drag_released();
                }
                DRAGDROP_S_DROP
            }
            Step::Cancel(back) => {
                s.back.set(back);
                DRAGDROP_S_CANCEL
            }
        }
    })
}

unsafe extern "system" fn ds_give_feedback(_: *mut c_void, _: u32) -> HRESULT {
    guarded(DRAGDROP_S_USEDEFAULTCURSORS, || {
        DRAGDROP_S_USEDEFAULTCURSORS
    })
}

static DROP_SOURCE_VTBL: DropSourceVtbl = DropSourceVtbl {
    query_interface: ds_query_interface,
    add_ref: ds_add_ref,
    release: ds_release,
    query_continue_drag: ds_query_continue_drag,
    give_feedback: ds_give_feedback,
};

fn new_source(hwnd: HWND, over: fn(HWND) -> Option<(i32, i32)>, shift_move: bool) -> *mut c_void {
    #[cfg(test)]
    SOURCES.with(|t| {
        let (made, freed) = t.get();
        t.set((made + 1, freed));
    });
    Box::into_raw(Box::new(DropSource {
        vtbl: &DROP_SOURCE_VTBL,
        refs: Cell::new(1),
        hwnd,
        back: Cell::new(None),
        shift_move,
        shift_release: Cell::new(false),
        released: Cell::new(false),
        over,
    })) as *mut c_void
}

struct Source(*mut c_void);

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: this owns the initial reference from new_source.
        unsafe { ds_release(self.0) };
    }
}

/// The client point of a screen point when it is over mdplay's own surface: its client area, not
/// a hosted element's window inside it (a drop there is that element's), not another window.
fn own_point(hwnd: HWND, mut pt: POINT) -> Option<(i32, i32)> {
    if hwnd.is_null() || unsafe { WindowFromPoint(pt) } != hwnd {
        return None;
    }
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { ScreenToClient(hwnd, &mut pt) == 0 || GetClientRect(hwnd, &mut rc) == 0 } {
        return None;
    }
    (pt.x >= rc.left && pt.x < rc.right && pt.y >= rc.top && pt.y < rc.bottom)
        .then_some((pt.x, pt.y))
}

/// Where the cursor is, when it is over mdplay's own surface.
fn over_own(hwnd: HWND) -> Option<(i32, i32)> {
    let mut pt = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } == 0 {
        return None;
    }
    own_point(hwnd, pt)
}

/// Whether a client point of the window is over mdplay's own surface.
fn client_is_own(hwnd: HWND, x: i32, y: i32) -> bool {
    let mut pt = POINT { x, y };
    (unsafe { ClientToScreen(hwnd, &mut pt) != 0 }) && own_point(hwnd, pt).is_some()
}

/// Runs one drag out: the shim's data object, OLE's drag (`ole`: `DoDragDrop`, a fake in the
/// tests), then the shim told how it ended, which removes the items after a move. Returns how it
/// ended and, after a move, the removal's answer. The app is not borrowed through any of it.
fn drive(
    hwnd: HWND,
    shift: bool,
    over: fn(HWND) -> Option<(i32, i32)>,
    ole: impl FnOnce(*mut c_void, *mut c_void, u32) -> (HRESULT, u32),
) -> (DragOutEnd, Option<Edited>) {
    let Some(session) = with_app(|a| a.take_payload())
        .flatten()
        .or_else(host::DragPayload::begin)
    else {
        return (DragOutEnd::Failed, None);
    };
    let obj = session.object();
    let effects = session.effects;
    let effects = if shift {
        effects
    } else {
        effects & !DROPEFFECT_MOVE
    };
    let src = Source(new_source(hwnd, over, effects & DROPEFFECT_MOVE != 0));
    let (hr, effect) = ole(obj, src.0, effects);
    // SAFETY: src still owns its initial reference. Once QueryContinueDrag
    // voted to drop, an accepted effect cannot be undone by a late Escape.
    let source = unsafe { &*(src.0 as *const DropSource) };
    let end = if CANCEL.get() && !(source.released.get() && hr == DRAGDROP_S_DROP) {
        DragOutEnd::Cancelled
    } else {
        let allowed = if source.shift_release.get() {
            effects
        } else {
            effects & !DROPEFFECT_MOVE
        };
        finish(hr, effect, allowed, source.back.get())
    };
    if matches!(end, DragOutEnd::Failed) {
        host::log(&format!(
            "mdplay: rows could not be dragged out (0x{hr:08x})"
        ));
    }
    let moved = matches!(end, DragOutEnd::Dropped { moved: true });
    if matches!(
        end,
        DragOutEnd::Back {
            released: false,
            ..
        }
    ) {
        with_app(|a| a.keep_payload(session));
        return (end, None);
    }
    let answer = session.finish(moved);
    (end, moved.then_some(answer))
}

/// After a move with the left button held: a row drag whose pointer (`x`, `y`, client px) is off
/// mdplay's own surface goes on out of the window as OLE's, and how it ends is given back to the
/// app. Nothing while the window is off-screen for the tests (a posted move must never start a
/// real drag, which would read the real mouse), nor while one runs already.
pub(super) fn after_move(hwnd: HWND, x: i32, y: i32, shift: bool) {
    if offscreen() || running() || !with_app(|a| a.row_dragging()).unwrap_or(false) {
        return;
    }
    let mut apartment = OleApartment(false);
    after_move_with(
        hwnd,
        client_is_own(hwnd, x, y),
        shift,
        over_own,
        |obj, src, effects| {
            let init = unsafe { OleInitialize(std::ptr::null()) };
            if init < 0 {
                return (init, DROPEFFECT_NONE);
            }
            apartment.0 = true;
            let mut effect = DROPEFFECT_NONE;
            // SAFETY: the shim's object and our source, both alive for the call.
            let hr = unsafe { DoDragDrop(obj, src, effects, &mut effect) };
            (hr, effect)
        },
    );
}

fn after_move_with(
    hwnd: HWND,
    own: bool,
    shift: bool,
    over: fn(HWND) -> Option<(i32, i32)>,
    ole: impl FnOnce(*mut c_void, *mut c_void, u32) -> (HRESULT, u32),
) {
    if running() || own {
        return;
    }
    if !with_app(|a| a.row_drag_leaving()).unwrap_or(false) {
        return;
    }
    let (mut end, answer) = guarded((DragOutEnd::Failed, None), || {
        let _modal = Modal::enter(hwnd);
        TEST_DOWN.set(false);
        release_mouse(hwnd);
        // The marker and a lit tab go before OLE's loop starts.
        sync_window();
        if CANCEL.get() || !with_app(|a| a.row_drag_out()).unwrap_or(false) {
            return (DragOutEnd::Cancelled, None);
        }
        drive(hwnd, shift, over, ole)
    });
    if matches!(
        end,
        DragOutEnd::Back {
            released: false,
            ..
        }
    ) {
        let resumable = with_app(|a| a.row_drag_out()).unwrap_or(false);
        if !resumable || !recapture(hwnd) {
            end = DragOutEnd::Cancelled;
        }
    }
    if !matches!(
        end,
        DragOutEnd::Back {
            released: false,
            ..
        }
    ) {
        release_mouse(hwnd);
    }
    with_app(|a| {
        a.row_drag_out_end(end);
        if let Some(r) = answer {
            a.row_drag_moved_out(r);
        }
    });
    run_actions();
    sync_window();
}

fn release_mouse(hwnd: HWND) {
    if !hwnd.is_null() && unsafe { GetCapture() } == hwnd {
        unsafe { ReleaseCapture() };
    }
}

fn recapture(hwnd: HWND) -> bool {
    #[cfg(test)]
    if hwnd.is_null() {
        return tests::recapture();
    }
    if unsafe { IsWindow(hwnd) } == 0 {
        return false;
    }
    // OLE's last key state can be stale by the time its loop returns. Check the physical button
    // corresponding to WM_LBUTTON on either side of requesting capture.
    let button = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    };
    restore_capture(
        || (unsafe { GetAsyncKeyState(i32::from(button)) }) < 0,
        || unsafe {
            SetCapture(hwnd);
            GetCapture() == hwnd
        },
    )
}

fn restore_capture(held: impl Fn() -> bool, capture: impl FnOnce() -> bool) -> bool {
    held() && capture() && held()
}

#[cfg(test)]
#[path = "drag_out_tests.rs"]
mod tests;
