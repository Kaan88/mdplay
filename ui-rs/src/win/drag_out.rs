//! Rows dragged out of mdplay (D-180): a row drag (D-036) whose pointer leaves mdplay's own surface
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
    E_FAIL, E_INVALIDARG, E_NOINTERFACE, E_POINTER, IID_IUNKNOWN, S_OK, guarded, offscreen,
    run_actions, same_guid, sync_cursor, sync_window, with_app,
};
use crate::host::{self, Edited};
use crate::ui::DragOutEnd;
use std::cell::Cell;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, POINT, RECT,
};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetCapture, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos, WindowFromPoint};
use windows_sys::core::{GUID, HRESULT};

const DROPEFFECT_NONE: u32 = 0;
const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_MOVE: u32 = 2;
/// `MK_LBUTTON` and `MK_RBUTTON` in OLE's key state.
const MK_LBUTTON: u32 = 1;
const MK_RBUTTON: u32 = 2;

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
    static OUT: Cell<bool> = const { Cell::new(false) };
}

/// Whether a drag out is running now.
pub(super) fn running() -> bool {
    OUT.get()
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
/// release elsewhere drops, unless the target under it takes nothing (libPPUI's rule).
fn step(escape: bool, keys: u32, over: Option<(i32, i32)>, effect: u32) -> Step {
    if escape || keys & MK_RBUTTON != 0 {
        return Step::Cancel(None);
    }
    let released = keys & MK_LBUTTON == 0;
    if let Some((x, y)) = over {
        return Step::Cancel(Some(DragOutEnd::Back { x, y, released }));
    }
    match (released, effect) {
        (false, _) => Step::Go,
        (true, DROPEFFECT_NONE) => Step::Cancel(None),
        (true, _) => Step::Drop,
    }
}

/// How the drag ended, from `DoDragDrop`'s answer, the effect its target gave and what the source
/// saw come back. A move is a move only alone: anything else is taken as a copy, which removes
/// nothing.
fn finish(hr: HRESULT, effect: u32, back: Option<DragOutEnd>) -> DragOutEnd {
    if let Some(b) = back {
        return b;
    }
    match hr {
        DRAGDROP_S_DROP => DragOutEnd::Dropped {
            moved: effect & DROPEFFECT_MOVE != 0 && effect & DROPEFFECT_COPY == 0,
        },
        DRAGDROP_S_CANCEL => DragOutEnd::Cancelled,
        _ if hr < 0 => DragOutEnd::Failed,
        _ => DragOutEnd::Cancelled,
    }
}

/// The drop source: where the window is, the last effect the target under the pointer gave, and
/// how the drag came back, if it did.
#[repr(C)]
struct DropSource {
    vtbl: *const DropSourceVtbl,
    refs: Cell<u32>,
    hwnd: HWND,
    effect: Cell<u32>,
    back: Cell<Option<DragOutEnd>>,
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

unsafe extern "system" fn ds_query_continue_drag(me: *mut c_void, escape: i32, keys: u32) -> HRESULT {
    guarded(DRAGDROP_S_CANCEL, || unsafe {
        let s = &*(me as *const DropSource);
        match step(escape != 0, keys, (s.over)(s.hwnd), s.effect.get()) {
            Step::Go => S_OK,
            Step::Drop => DRAGDROP_S_DROP,
            Step::Cancel(back) => {
                s.back.set(back);
                DRAGDROP_S_CANCEL
            }
        }
    })
}

unsafe extern "system" fn ds_give_feedback(me: *mut c_void, effect: u32) -> HRESULT {
    guarded(DRAGDROP_S_USEDEFAULTCURSORS, || unsafe {
        let s = &*(me as *const DropSource);
        s.effect.set(effect);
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

fn new_source(hwnd: HWND, over: fn(HWND) -> Option<(i32, i32)>) -> *mut c_void {
    #[cfg(test)]
    SOURCES.with(|t| {
        let (made, freed) = t.get();
        t.set((made + 1, freed));
    });
    Box::into_raw(Box::new(DropSource {
        vtbl: &DROP_SOURCE_VTBL,
        refs: Cell::new(1),
        hwnd,
        effect: Cell::new(DROPEFFECT_NONE),
        back: Cell::new(None),
        over,
    })) as *mut c_void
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
    unsafe {
        ScreenToClient(hwnd, &mut pt);
        GetClientRect(hwnd, &mut rc);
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
    unsafe { ClientToScreen(hwnd, &mut pt) };
    own_point(hwnd, pt).is_some()
}

/// Runs one drag out: the shim's data object, OLE's drag (`ole`: `DoDragDrop`, a fake in the
/// tests), then the shim told how it ended, which removes the items after a move. Returns how it
/// ended and, after a move, the removal's answer. The app is not borrowed through any of it.
fn drive(
    hwnd: HWND,
    over: fn(HWND) -> Option<(i32, i32)>,
    ole: impl FnOnce(*mut c_void, *mut c_void, u32) -> (HRESULT, u32),
) -> (DragOutEnd, Option<Edited>) {
    let Some((obj, effects)) = host::pl_drag_begin() else {
        host::pl_drag_done(false);
        return (DragOutEnd::Failed, None);
    };
    let src = new_source(hwnd, over);
    OUT.set(true);
    let (hr, effect) = ole(obj, src, effects);
    OUT.set(false);
    // SAFETY: the reference made by `new_source` is still held.
    let back = unsafe { (*(src as *const DropSource)).back.get() };
    unsafe { ds_release(src) };
    let end = finish(hr, effect & effects, back);
    if matches!(end, DragOutEnd::Failed) {
        host::log(&format!("mdplay: rows could not be dragged out (0x{hr:08x})"));
    }
    let moved = matches!(end, DragOutEnd::Dropped { moved: true });
    let answer = host::pl_drag_done(moved);
    (end, moved.then_some(answer))
}

/// After a move with the left button held: a row drag whose pointer (`x`, `y`, client px) is off
/// mdplay's own surface goes on out of the window as OLE's, and how it ends is given back to the
/// app. Nothing while the window is off-screen for the tests (a posted move must never start a
/// real drag, which would read the real mouse), nor while one runs already.
pub(super) fn after_move(hwnd: HWND, x: i32, y: i32) {
    if offscreen() {
        return;
    }
    after_move_with(hwnd, client_is_own(hwnd, x, y), over_own, |obj, src, effects| {
        let mut effect = DROPEFFECT_NONE;
        // SAFETY: the shim's object and our source, both alive for the call.
        let hr = unsafe { windows_sys::Win32::System::Ole::DoDragDrop(obj, src, effects, &mut effect) };
        (hr, effect)
    });
}

fn after_move_with(
    hwnd: HWND,
    own: bool,
    over: fn(HWND) -> Option<(i32, i32)>,
    ole: impl FnOnce(*mut c_void, *mut c_void, u32) -> (HRESULT, u32),
) {
    if running() || own {
        return;
    }
    if !with_app(|a| a.row_drag_leaving()).unwrap_or(false) {
        return;
    }
    // The marker and a lit tab go before OLE's loop starts.
    sync_window();
    let (end, answer) = drive(hwnd, over, ole);
    let held = match end {
        // Back with the button held: the captured drag goes on (OLE let go of the capture).
        DragOutEnd::Back { released, .. } => !released,
        // No OLE drag: the window's own goes on while the button is down.
        DragOutEnd::Failed => (unsafe { GetKeyState(i32::from(VK_LBUTTON)) }) < 0,
        _ => false,
    };
    if held && !hwnd.is_null() {
        unsafe { SetCapture(hwnd) };
    }
    with_app(|a| {
        a.row_drag_out_end(end);
        if let Some(r) = answer {
            a.row_drag_moved_out(r);
        }
    });
    run_actions();
    sync_cursor(hwnd);
    sync_window();
}

#[cfg(test)]
#[path = "drag_out_tests.rs"]
mod tests;
