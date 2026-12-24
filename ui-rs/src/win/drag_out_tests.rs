//! Tests of rows dragged out of mdplay (D-200): the drop source's answers, how a drag ends, and
//! the window's drive of one through a fake `DoDragDrop` (no window, no real drag).

use super::super::{
    APP, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, drag_blocked, handle, wndproc,
};
use super::*;
use crate::host::fake;
use crate::playlist::ROW_H;
use crate::ui::App;
use windows_sys::Win32::Foundation::LPARAM;

const NONE_POINT: fn(HWND) -> Option<(i32, i32)> = |_| None;

fn simulate_drag(
    hwnd: HWND,
    own: bool,
    over: fn(HWND) -> Option<(i32, i32)>,
    ole: impl FnOnce(*mut c_void, *mut c_void, u32) -> (HRESULT, u32),
) {
    after_move_with(hwnd, own, false, over, ole);
}

thread_local! {
    /// Where the fake pointer is over mdplay's own surface, for `over_fake`.
    static OVER: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static POSTED_CLOSE: Cell<usize> = const { Cell::new(0) };
    static RECAPTURES: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn recapture() -> bool {
    RECAPTURES.set(RECAPTURES.get() + 1);
    true
}

pub(super) fn post_close(_: HWND) {
    assert!(!running());
    assert!(fake::with(|h| h.dragged.is_none()));
    assert!(calls().iter().any(|c| c == "pl_drag_done 0"));
    POSTED_CLOSE.set(POSTED_CLOSE.get() + 1);
}

fn over_fake(_: HWND) -> Option<(i32, i32)> {
    OVER.get()
}

/// An app over a flat playlist of ten items, with items 1 and 2 selected and dragged past the
/// start distance (not yet out).
fn dragging() {
    fake::reset();
    fake::with(|h| {
        h.pl = (0..10).map(|i| format!("Item {i}")).collect();
        h.pl_selected = (0..10).map(|i| i == 1 || i == 2).collect();
    });
    APP.with(|a| *a.borrow_mut() = Some(App::new(1.0, 1100, 700)));
    OVER.set(None);
    with_app(|a| {
        a.refresh();
        let r = a.playlist_rect().expect("a playlist");
        // A press on item 2, already selected: the drag takes the whole selection.
        let (x, y) = ((r.x + 60.0) as i32, (r.y + 2.5 * ROW_H) as i32);
        a.mouse_move(x, y, false);
        a.mouse_down(x, y);
        a.mouse_move(x, y + 8, true);
        assert!(a.row_dragging());
    })
    .expect("an app");
}

fn calls() -> Vec<String> {
    fake::with(|h| h.calls.clone())
}

fn titles() -> Vec<String> {
    fake::with(|h| h.pl.clone())
}

fn teardown() {
    APP.with(|a| *a.borrow_mut() = None);
}

#[test]
fn close_is_swallowed_then_posted_once_after_the_drag_objects_are_freed() {
    dragging();
    let hwnd = std::ptr::null_mut();
    let freed = SOURCES.get().1;
    let mut completed = false;
    simulate_drag(hwnd, false, NONE_POINT, |_, src, _| {
        assert!(intercept(hwnd, WM_CLOSE, 0));
        assert!(intercept(hwnd, WM_CLOSE, 0));
        assert_eq!(POSTED_CLOSE.get(), 0);
        assert_eq!(ask(src, false, MK_LBUTTON), DRAGDROP_S_CANCEL);
        completed = true;
        (DRAGDROP_S_CANCEL, DROPEFFECT_NONE)
    });
    assert_eq!(POSTED_CLOSE.get(), 1);
    assert!(completed);
    assert_eq!(SOURCES.get().1, freed + 1);
    assert!(!intercept(hwnd, WM_CLOSE, 0));
    teardown();
}

#[test]
fn cancelmode_cancels_ole_and_passes_through_without_posting_a_close() {
    dragging();
    let hwnd = std::ptr::null_mut();
    let mut completed = false;
    simulate_drag(hwnd, false, NONE_POINT, |_, src, _| {
        assert!(!intercept(hwnd, WM_CANCELMODE, 0));
        assert_eq!(ask(src, false, MK_LBUTTON), DRAGDROP_S_CANCEL);
        completed = true;
        (DRAGDROP_S_CANCEL, DROPEFFECT_NONE)
    });
    assert!(completed);
    assert_eq!(POSTED_CLOSE.get(), 0);
    teardown();
}

#[test]
fn ncdestroy_cancels_and_passes_through_and_discards_a_pending_close() {
    let hwnd = std::ptr::null_mut();
    for close_first in [false, true] {
        dragging();
        let mut completed = false;
        simulate_drag(hwnd, false, NONE_POINT, |_, src, _| {
            if close_first {
                assert!(intercept(hwnd, WM_CLOSE, 0));
            }
            assert!(!intercept(hwnd, WM_NCDESTROY, 0));
            assert_eq!(ask(src, false, MK_LBUTTON), DRAGDROP_S_CANCEL);
            teardown();
            completed = true;
            (DRAGDROP_S_CANCEL, DROPEFFECT_NONE)
        });
        assert!(!running());
        assert!(completed);
        assert!(fake::with(|h| h.dragged.is_none()));
        assert_eq!(POSTED_CLOSE.get(), 0);
    }
}

/// Asks the source, through its own table, what it answers one turn of OLE's loop.
fn ask(src: *mut c_void, escape: bool, keys: u32) -> HRESULT {
    unsafe {
        let s = &*(src as *const DropSource);
        ((*s.vtbl).query_continue_drag)(src, i32::from(escape), keys)
    }
}

fn feedback(src: *mut c_void, effect: u32) {
    unsafe {
        let s = &*(src as *const DropSource);
        ((*s.vtbl).give_feedback)(src, effect);
    }
}

#[test]
fn the_source_drops_on_a_release_cancels_on_escape_and_hands_back_over_its_own_window() {
    assert_eq!(step(false, MK_LBUTTON, None), Step::Go);
    assert_eq!(step(false, 0, None), Step::Drop);
    assert_eq!(step(true, MK_LBUTTON, None), Step::Cancel(None));
    assert_eq!(
        step(false, MK_LBUTTON | MK_RBUTTON, Some((5, 6))),
        Step::Cancel(None)
    );
    // Over mdplay's own surface: back to the window, held or let go there.
    assert_eq!(
        step(false, MK_LBUTTON, Some((5, 6))),
        Step::Cancel(Some(DragOutEnd::Back {
            x: 5,
            y: 6,
            released: false
        }))
    );
    assert_eq!(
        step(false, 0, Some((5, 6))),
        Step::Cancel(Some(DragOutEnd::Back {
            x: 5,
            y: 6,
            released: true
        }))
    );
}

#[test]
fn a_drag_out_is_a_move_only_when_its_target_moved_alone() {
    let moved = |m| DragOutEnd::Dropped { moved: m };
    let offered = DROPEFFECT_COPY | DROPEFFECT_MOVE;
    assert_eq!(
        finish(DRAGDROP_S_DROP, DROPEFFECT_MOVE, offered, None),
        moved(true)
    );
    assert_eq!(
        finish(
            DRAGDROP_S_DROP,
            DROPEFFECT_MOVE | DROPEFFECT_SCROLL,
            offered,
            None
        ),
        moved(true)
    );
    assert_eq!(
        finish(DRAGDROP_S_DROP, DROPEFFECT_COPY, offered, None),
        moved(false)
    );
    for invalid in [
        DROPEFFECT_NONE,
        DROPEFFECT_COPY | DROPEFFECT_MOVE,
        DROPEFFECT_MOVE | 4,
    ] {
        assert_eq!(
            finish(DRAGDROP_S_DROP, invalid, offered, None),
            DragOutEnd::Cancelled
        );
    }
    assert_eq!(
        finish(DRAGDROP_S_CANCEL, DROPEFFECT_MOVE, offered, None),
        DragOutEnd::Cancelled
    );
    let back = DragOutEnd::Back {
        x: 1,
        y: 2,
        released: true,
    };
    assert_eq!(
        finish(DRAGDROP_S_CANCEL, DROPEFFECT_NONE, offered, Some(back)),
        back
    );
    assert_eq!(
        finish(E_FAIL, DROPEFFECT_MOVE, offered, Some(back)),
        DragOutEnd::Failed
    );
}

#[test]
fn the_source_answers_ole_through_its_table_and_is_freed_once() {
    let before = SOURCES.get();
    let src = new_source(std::ptr::null_mut(), over_fake, false);
    OVER.set(None);
    let mut out = std::ptr::null_mut();
    unsafe {
        let s = &*(src as *const DropSource);
        assert_eq!(
            ((*s.vtbl).query_interface)(src, &IID_IDROPSOURCE, &mut out),
            S_OK
        );
        assert_eq!(out, src);
        assert_eq!(
            ((*s.vtbl).query_interface)(src, &IID_IUNKNOWN, &mut out),
            S_OK
        );
        let other = GUID {
            data1: 0x122,
            data2: 0,
            data3: 0,
            data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
        };
        assert_eq!(
            ((*s.vtbl).query_interface)(src, &other, &mut out),
            E_NOINTERFACE
        );
        assert!(out.is_null());
    }
    // OLE chooses the effect at release, regardless of the previous feedback.
    assert_eq!(ask(src, false, MK_LBUTTON), S_OK);
    feedback(src, DROPEFFECT_COPY);
    assert_eq!(ask(src, false, 0), DRAGDROP_S_DROP);
    feedback(src, DROPEFFECT_NONE);
    assert_eq!(ask(src, false, 0), DRAGDROP_S_DROP);
    // Back over the window: cancelled, and the point kept for the window.
    OVER.set(Some((30, 40)));
    assert_eq!(ask(src, false, MK_LBUTTON), DRAGDROP_S_CANCEL);
    let back = unsafe { (*(src as *const DropSource)).back.get() };
    assert_eq!(
        back,
        Some(DragOutEnd::Back {
            x: 30,
            y: 40,
            released: false
        })
    );
    OVER.set(None);
    // Two references from the queries and the first: freed at the last release only.
    unsafe {
        assert_eq!(ds_release(src), 2);
        assert_eq!(ds_release(src), 1);
        assert_eq!(SOURCES.get().1, before.1);
        assert_eq!(ds_release(src), 0);
    }
    assert_eq!(SOURCES.get(), (before.0 + 1, before.1 + 1));
}

#[test]
fn a_drag_off_the_window_runs_oles_drag_with_foobars_object_and_a_copy_removes_nothing() {
    dragging();
    let mut ran = false;
    simulate_drag(
        std::ptr::null_mut(),
        false,
        NONE_POINT,
        |obj, src, effects| {
            ran = true;
            assert!(!obj.is_null() && !src.is_null());
            // An ordinary drag offers Copy. The shim carries the selection.
            assert_eq!(effects, DROPEFFECT_COPY);
            assert_eq!(
                fake::with(|h| h.dragged.clone()),
                Some(vec![(1, "Item 1".to_string()), (2, "Item 2".to_string())])
            );
            // While it runs: the marker is gone, OLE's capture ends nothing, and mdplay's own drop
            // target takes nothing (its rows are no files to add).
            assert!(with_app(|a| a.row_drag_out()).unwrap());
            assert_eq!(with_app(|a| a.insert_marker()).flatten(), None);
            assert!(drag_blocked());
            handle(std::ptr::null_mut(), WM_CAPTURECHANGED, 0, 1 as LPARAM);
            assert!(with_app(|a| a.row_drag_out()).unwrap());
            (DRAGDROP_S_DROP, DROPEFFECT_COPY)
        },
    );
    assert!(ran);
    assert!(!running() && !drag_blocked());
    // Dropped as a copy: the drag is over, nothing removed, the shim told.
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    assert!(
        calls().contains(&"pl_drag_done 0".to_string()),
        "{:?}",
        calls()
    );
    assert_eq!(titles().len(), 10);
    // The next move (with the button up after the drop) starts nothing.
    simulate_drag(std::ptr::null_mut(), false, NONE_POINT, |_, _, _| {
        panic!("no drag to take out")
    });
    teardown();
}

#[test]
fn a_target_that_moved_the_rows_takes_them_out_of_the_playlist() {
    dragging();
    let mut offered = DROPEFFECT_NONE;
    let mut release = S_OK;
    after_move_with(
        std::ptr::null_mut(),
        false,
        true,
        NONE_POINT,
        |_, src, effects| {
            offered = effects;
            release = ask(src, false, MK_SHIFT);
            (DRAGDROP_S_DROP, DROPEFFECT_MOVE)
        },
    );
    assert_eq!(offered, DROPEFFECT_COPY | DROPEFFECT_MOVE);
    assert_eq!(release, DRAGDROP_S_DROP);
    assert!(
        calls().contains(&"pl_drag_done 1".to_string()),
        "{:?}",
        calls()
    );
    assert!(!titles().contains(&"Item 1".to_string()));
    assert!(!titles().contains(&"Item 2".to_string()));
    assert_eq!(titles().len(), 8);
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    teardown();
}

#[test]
fn a_move_removes_the_captured_rows_and_keeps_a_new_selection() {
    dragging();
    assert!(host::pl_drag_begin().is_some());
    fake::with(|h| {
        h.pl_selected.fill(false);
        h.pl_selected[4] = true;
    });
    assert_eq!(host::pl_drag_done(true), Edited::Done);
    assert_eq!(
        titles(),
        [
            "Item 0", "Item 3", "Item 4", "Item 5", "Item 6", "Item 7", "Item 8", "Item 9"
        ]
    );
    assert!(fake::with(|h| h.pl_selected[2]));
    teardown();
}

#[test]
fn a_structural_origin_event_latches_cancellation_even_while_the_app_is_borrowed() {
    dragging();
    let mut continuation = S_OK;
    simulate_drag(std::ptr::null_mut(), false, NONE_POINT, |_, src, _| {
        with_app(|_| super::super::event(host::EV_DRAG_ORIGIN, 0.0));
        continuation = ask(src, false, MK_LBUTTON);
        super::super::event(host::EV_PLAYLIST, 0.0);
        (continuation, DROPEFFECT_NONE)
    });
    assert_eq!(continuation, DRAGDROP_S_CANCEL);
    assert!(calls().iter().any(|c| c == "pl_drag_done 0"));
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    teardown();
}

#[test]
fn a_selection_change_deactivation_and_switching_the_visible_playlist_keep_the_ole_payload() {
    dragging();
    let hwnd = std::ptr::null_mut();
    let mut continuations = Vec::new();
    let mut carried = None;
    simulate_drag(hwnd, false, NONE_POINT, |_, src, _| {
        fake::with(|h| {
            h.pl_selected.fill(false);
            h.pl_selected[4] = true;
        });
        super::super::event(host::EV_SELECTION, 0.0);
        continuations.push(ask(src, false, MK_LBUTTON));
        handle(hwnd, super::super::WM_ACTIVATE, 0, 0);
        continuations.push(ask(src, false, MK_LBUTTON));
        super::super::event(host::EV_PLAYLIST, 0.0);
        continuations.push(ask(src, false, MK_LBUTTON));
        carried = fake::with(|h| h.dragged.clone());
        (DRAGDROP_S_DROP, DROPEFFECT_COPY)
    });
    assert_eq!(continuations, [S_OK; 3]);
    assert_eq!(
        carried,
        Some(vec![(1, "Item 1".into()), (2, "Item 2".into())])
    );
    assert_eq!(titles().len(), 10);
    assert!(calls().iter().any(|c| c == "pl_drag_done 0"));
    teardown();
}

#[test]
fn a_move_the_playlist_now_refuses_leaves_the_rows() {
    dragging();
    after_move_with(
        std::ptr::null_mut(),
        false,
        true,
        NONE_POINT,
        |_, src, _| {
            // Locked against removals while the drag was out.
            fake::with(|h| h.pl_locked = true);
            assert_eq!(ask(src, false, MK_SHIFT), DRAGDROP_S_DROP);
            (DRAGDROP_S_DROP, DROPEFFECT_MOVE)
        },
    );
    assert_eq!(titles().len(), 10);
    assert!(
        calls().contains(&"pl_drag_done 1".to_string()),
        "{:?}",
        calls()
    );
    teardown();
}

#[test]
fn a_move_is_not_taken_when_only_a_copy_was_offered() {
    dragging();
    fake::with(|h| h.drag_effects = DROPEFFECT_COPY);
    after_move_with(
        std::ptr::null_mut(),
        false,
        true,
        NONE_POINT,
        |_, _, effects| {
            assert_eq!(effects, DROPEFFECT_COPY);
            (DRAGDROP_S_DROP, DROPEFFECT_MOVE)
        },
    );
    assert!(
        calls().contains(&"pl_drag_done 0".to_string()),
        "{:?}",
        calls()
    );
    assert_eq!(titles().len(), 10);
    teardown();
}

#[test]
fn escape_ends_the_drag_and_moves_nothing() {
    dragging();
    simulate_drag(std::ptr::null_mut(), false, NONE_POINT, |_, _, _| {
        (DRAGDROP_S_CANCEL, DROPEFFECT_NONE)
    });
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    assert!(calls().contains(&"pl_drag_done 0".to_string()));
    with_app(|a| a.apply_actions());
    assert!(
        !calls().iter().any(|c| c.starts_with("pl_move")),
        "{:?}",
        calls()
    );
    teardown();
}

#[test]
fn escape_during_an_accepted_drop_cannot_undo_the_move() {
    dragging();
    let hwnd = std::ptr::null_mut();
    let mut release = S_OK;
    after_move_with(hwnd, false, true, NONE_POINT, |_, src, _| {
        release = ask(src, false, MK_SHIFT);
        // The release already authorized a move when a re-entrant Escape arrived.
        unsafe { wndproc(hwnd, WM_KEYDOWN, usize::from(VK_ESCAPE), 0) };
        (DRAGDROP_S_DROP, DROPEFFECT_MOVE)
    });
    assert_eq!(release, DRAGDROP_S_DROP);
    assert!(calls().iter().any(|c| c == "pl_drag_done 1"));
    assert_eq!(
        titles(),
        [
            "Item 0", "Item 3", "Item 4", "Item 5", "Item 6", "Item 7", "Item 8", "Item 9"
        ]
    );
    teardown();
}

#[test]
fn ole_escape_callback_latches_cancellation() {
    dragging();
    let mut observed = false;
    simulate_drag(std::ptr::null_mut(), false, NONE_POINT, |_, src, _| {
        let answer = ask(src, true, MK_LBUTTON);
        observed = answer == DRAGDROP_S_CANCEL && CANCEL.get();
        (DRAGDROP_S_CANCEL, DROPEFFECT_NONE)
    });
    assert!(observed);
    teardown();
}

#[test]
fn an_ordinary_drag_offers_only_copy_even_if_a_target_claims_move() {
    dragging();
    let mut offered = DROPEFFECT_NONE;
    simulate_drag(
        std::ptr::null_mut(),
        false,
        NONE_POINT,
        |_, src, effects| {
            offered = effects;
            // Shift after handoff cannot change the effects offered to OLE.
            ask(src, false, MK_SHIFT);
            (DRAGDROP_S_DROP, DROPEFFECT_MOVE)
        },
    );
    assert_eq!(offered, DROPEFFECT_COPY);
    assert_eq!(titles().len(), 10);
    teardown();
}

#[test]
fn a_shift_drag_cancels_when_shift_is_released_and_refuses_move_without_a_release_vote() {
    for release_shift in [false, true] {
        dragging();
        let mut reply = S_OK;
        after_move_with(
            std::ptr::null_mut(),
            false,
            true,
            NONE_POINT,
            |_, src, _| {
                if release_shift {
                    reply = ask(src, false, MK_LBUTTON);
                }
                (DRAGDROP_S_DROP, DROPEFFECT_MOVE)
            },
        );
        if release_shift {
            assert_eq!(reply, DRAGDROP_S_CANCEL);
        }
        assert_eq!(titles().len(), 10);
        assert!(calls().iter().any(|c| c == "pl_drag_done 0"));
        teardown();
    }
}

#[test]
fn a_drag_back_over_the_window_goes_on_there_and_a_release_there_moves_the_rows() {
    dragging();
    let (x, y) = with_app(|a| {
        let r = a.playlist_rect().expect("a playlist");
        // The lower half of item 6.
        ((r.x + 60.0) as i32, (r.y + 6.75 * ROW_H) as i32)
    })
    .unwrap();
    // Back with the button held: the window's drag again, its marker where the pointer is.
    simulate_drag(std::ptr::null_mut(), false, over_fake, |_, src, _| {
        OVER.set(Some((x, y)));
        (ask(src, false, MK_LBUTTON), DROPEFFECT_NONE)
    });
    assert!(with_app(|a| a.row_dragging() && !a.row_drag_out()).unwrap());
    assert_eq!(
        with_app(|a| a.insert_marker()).flatten().map(|i| i.to),
        Some(7)
    );
    // Out again, and let go over the window: dropped there, as a move within the playlist.
    simulate_drag(std::ptr::null_mut(), false, over_fake, |_, src, _| {
        OVER.set(Some((x, y)));
        (ask(src, false, 0), DROPEFFECT_NONE)
    });
    OVER.set(None);
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    assert!(calls().contains(&"pl_move 7".to_string()), "{:?}", calls());
    assert_eq!(&titles()[5..7], ["Item 1", "Item 2"]);
    assert_eq!(calls().iter().filter(|s| *s == "pl_drag_begin").count(), 1);
    assert_eq!(calls().iter().filter(|s| *s == "pl_drag_done 0").count(), 1);
    teardown();
}

#[test]
fn the_pointer_still_over_the_window_keeps_the_drag_inside_and_failure_clears_it() {
    dragging();
    // Over mdplay's own surface: no OLE drag.
    simulate_drag(std::ptr::null_mut(), true, NONE_POINT, |_, _, _| {
        panic!("not out yet")
    });
    assert!(with_app(|a| a.row_dragging() && !a.row_drag_out()).unwrap());
    // Even a stray MOVE effect and a release over a valid row cannot commit a failed drag.
    simulate_drag(std::ptr::null_mut(), false, NONE_POINT, |_, _, _| {
        (E_FAIL, DROPEFFECT_MOVE)
    });
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    assert!(calls().contains(&"pl_drag_done 0".to_string()));
    with_app(|a| {
        let r = a.playlist_rect().unwrap();
        a.mouse_up((r.x + 65.0) as i32, (r.y + 6.75 * ROW_H) as i32);
    });
    run_actions();
    assert!(!calls().iter().any(|c| c.starts_with("pl_move")));
    assert_eq!(titles().len(), 10);
    simulate_drag(std::ptr::null_mut(), false, NONE_POINT, |_, _, _| {
        panic!("tried once only")
    });
    teardown();
}

#[test]
fn a_panic_in_the_modal_driver_frees_the_objects_and_clears_the_press() {
    dragging();
    let (made, freed) = SOURCES.get();
    simulate_drag(std::ptr::null_mut(), false, NONE_POINT, |_, _, _| {
        assert!(running());
        panic!("failure while OLE pumps messages");
    });
    assert_eq!(SOURCES.get(), (made + 1, freed + 1));
    assert!(!running());
    assert!(fake::with(|h| h.dragged.is_none()));
    assert_eq!(calls().iter().filter(|c| *c == "pl_drag_done 0").count(), 1);
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    assert_eq!(titles().len(), 10);
    teardown();
}

#[test]
fn a_source_callback_panic_cancels_without_reusing_a_handback() {
    let src = Source(new_source(
        std::ptr::null_mut(),
        |_| panic!("pointer lookup"),
        false,
    ));
    // SAFETY: src still owns its initial reference.
    let s = unsafe { &*(src.0 as *const DropSource) };
    s.back.set(Some(DragOutEnd::Back {
        x: 1,
        y: 2,
        released: true,
    }));
    assert_eq!(ask(src.0, false, 0), DRAGDROP_S_CANCEL);
    assert_eq!(s.back.get(), None);
}

#[test]
fn modal_messages_cannot_start_another_press_and_escape_reaches_the_source() {
    dragging();
    let hwnd = std::ptr::null_mut();
    simulate_drag(hwnd, false, NONE_POINT, |_, src, _| {
        unsafe {
            // Send the window-procedure inputs without a real window or input APIs.
            assert_eq!(wndproc(hwnd, WM_LBUTTONDOWN, 1, 0), 0);
            assert_eq!(wndproc(hwnd, WM_LBUTTONUP, 0, 0), 0);
            TRACKING.set(true);
            assert_eq!(wndproc(hwnd, WM_MOUSELEAVE, 0, 0), 0);
            assert!(!TRACKING.get());
            assert!(with_app(|a| a.row_drag_out()).unwrap());
            assert_eq!(wndproc(hwnd, WM_KEYDOWN, usize::from(VK_ESCAPE), 0), 0);
        }
        assert_eq!(ask(src, false, MK_LBUTTON), DRAGDROP_S_CANCEL);
        (DRAGDROP_S_CANCEL, DROPEFFECT_MOVE)
    });
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    assert!(!running());
    assert_eq!(titles().len(), 10);
    teardown();
}

#[test]
fn a_press_that_has_not_become_a_drag_never_goes_out() {
    dragging();
    with_app(|a| a.cancel_drag());
    simulate_drag(std::ptr::null_mut(), false, NONE_POINT, |_, _, _| {
        panic!("no drag")
    });
    teardown();
}

#[test]
fn a_handback_cannot_restore_capture_after_the_button_comes_up() {
    assert!(!restore_capture(|| false, || panic!("the button is up")));
    let still_held = Cell::new(true);
    assert!(!restore_capture(
        || still_held.get(),
        || {
            still_held.set(false);
            true
        },
    ));
    assert!(restore_capture(|| true, || true));
    assert!(!restore_capture(|| true, || false));
}

#[test]
fn a_held_handback_cannot_recapture_after_the_app_drag_ended() {
    dragging();
    let mut reply = S_OK;
    simulate_drag(std::ptr::null_mut(), false, over_fake, |_, src, _| {
        with_app(|a| a.cancel_drag());
        OVER.set(Some((20, 80)));
        reply = ask(src, false, MK_LBUTTON);
        (reply, DROPEFFECT_NONE)
    });
    assert_eq!(reply, DRAGDROP_S_CANCEL);
    assert_eq!(RECAPTURES.get(), 0);
    assert!(!with_app(|a| a.row_dragging()).unwrap());
    teardown();
}

#[test]
fn capture_loss_inside_a_host_call_ends_a_row_drag() {
    dragging();
    with_app(|_| {
        handle(std::ptr::null_mut(), WM_CAPTURECHANGED, 0, 1);
    });
    assert_eq!(with_app(|a| a.row_dragging()), Some(false));
    teardown();
}

#[test]
fn close_inside_drop_preserves_an_accepted_copy() {
    dragging();
    let hwnd = std::ptr::null_mut();
    let _modal = Modal::enter(hwnd);
    let (end, answer) = drive(hwnd, false, NONE_POINT, |_, src, _| {
        assert_eq!(ask(src, false, 0), DRAGDROP_S_DROP);
        assert!(intercept(hwnd, WM_CLOSE, 0));
        (DRAGDROP_S_DROP, DROPEFFECT_COPY)
    });
    assert_eq!(end, DragOutEnd::Dropped { moved: false });
    assert!(answer.is_none());
    assert_eq!(titles().len(), 10);
    drop(_modal);
    assert_eq!(POSTED_CLOSE.get(), 1);
    teardown();
}
