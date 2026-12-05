//! Tests of editing the playlist (D-085). Every key goes the way win.rs sends it: `key_down`
//! first, then, when it was not used, foobar2000's shortcuts (`handled_keys` in the fake) and
//! `key_unclaimed`. The clipboard is the fake host's (`clip`): nothing here reaches the system's.

use super::*;
use crate::host::fake;

const VK_DOWN: u32 = 0x28;
const VK_ESCAPE: u32 = 0x1B;
const VK_DELETE: u32 = 0x2E;

const NONE: Mods = Mods::NONE;
const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    ctrl: false,
    alt: false,
};
const CTRL_SHIFT: Mods = Mods {
    shift: true,
    ctrl: true,
    alt: false,
};

/// An app over a flat playlist of `n` items, nothing selected, nothing focused.
fn flat_app(n: usize) -> App {
    fake::reset();
    fake::with(|h| {
        h.pl = (0..n).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; n];
        h.pl_focus = -1;
        h.pl_playing = -1;
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.paint();
    a
}

/// An app over `albums` albums of `size` items each, grouped.
fn album_app(size: usize, albums: usize) -> App {
    let mut a = flat_app(size * albums);
    fake::with(|h| {
        h.pl_keys = Some(
            (0..size * albums)
                .map(|i| format!("Album {}", i / size))
                .collect(),
        )
    });
    a.event(host::EV_PLAYLIST, 0.0);
    a.paint();
    a
}

/// A key as win.rs delivers it: `key_down`, then foobar2000's shortcuts, then `key_unclaimed`.
fn key(a: &mut App, vk: u32, mods: Mods) -> bool {
    a.key_down(vk, mods) || host::key(vk) || a.key_unclaimed(vk, mods)
}

fn queued(a: &mut App) -> Vec<String> {
    std::mem::take(&mut a.pending)
        .iter()
        .map(|x| format!("{x:?}"))
        .collect()
}

/// What is queued, then run against the fake host.
fn run(a: &mut App) -> Vec<String> {
    let q = a.pending.iter().map(|x| format!("{x:?}")).collect();
    a.apply_actions();
    q
}

/// The middle of row `row` of the view, in pixels as a posted message carries them.
fn row_point(a: &App, row: usize) -> (i32, i32) {
    let r = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    (
        (r.x + 40.0) as i32,
        (r.y + (row as f32 + 0.5) * playlist::ROW_H) as i32,
    )
}

fn press(a: &mut App, row: usize, mods: Mods) {
    let (x, y) = row_point(a, row);
    a.mouse_move(x, y, false);
    a.mouse_down_mods(x, y, mods);
    a.mouse_up(x, y);
}

fn selected() -> Vec<usize> {
    fake::with(|h| {
        h.pl_selected
            .iter()
            .enumerate()
            .filter(|(_, s)| **s)
            .map(|(i, _)| i)
            .collect()
    })
}

fn items() -> Vec<String> {
    fake::with(|h| h.pl.clone())
}

fn calls_of(prefix: &str) -> Vec<String> {
    fake::with(|h| h.calls.clone())
        .into_iter()
        .filter(|c| c.starts_with(prefix))
        .collect()
}

// ---- Delete, Ctrl+A, undo ----

#[test]
fn delete_removes_the_selection_through_foobar2000_once_the_list_has_the_keys() {
    let mut a = flat_app(10);
    // The list keys are not the playlist's until it is pressed: Delete goes nowhere.
    assert!(!key(&mut a, VK_DELETE, NONE));
    press(&mut a, 2, NONE);
    run(&mut a);
    press(&mut a, 4, SHIFT);
    run(&mut a);
    assert_eq!(selected(), [2, 3, 4]);
    assert!(key(&mut a, VK_DELETE, NONE));
    assert_eq!(run(&mut a), ["PlRemove(false)"]);
    assert_eq!(items().len(), 7);
    assert_eq!(items()[2], "Item 5", "items 2 to 4 went");
    assert_eq!(a.playlist.count(), 7, "the view read the change");
    // With a modifier it is no edit of mdplay's.
    assert!(!key(&mut a, VK_DELETE, SHIFT));
    assert!(!key(&mut a, VK_DELETE, CTRL));
}

#[test]
fn a_shortcut_foobar2000_has_for_a_key_wins_over_the_list_editing() {
    let mut a = flat_app(10);
    press(&mut a, 2, NONE);
    run(&mut a);
    fake::with(|h| h.handled_keys = vec![VK_DELETE, 0x43]);
    assert!(key(&mut a, VK_DELETE, NONE));
    assert!(key(&mut a, 0x43, CTRL));
    assert!(a.pending.is_empty(), "foobar2000's shortcuts ran instead");
    assert_eq!(items().len(), 10);
}

#[test]
fn a_locked_playlist_refuses_a_removal_plainly_until_the_next_press() {
    let mut a = flat_app(10);
    press(&mut a, 2, NONE);
    run(&mut a);
    fake::with(|h| h.pl_locked = true);
    assert!(key(&mut a, VK_DELETE, NONE));
    run(&mut a);
    assert_eq!(items().len(), 10, "nothing removed");
    assert_eq!(a.status_text(), REMOVE_LOCKED);
    press(&mut a, 3, NONE);
    assert_ne!(a.status_text(), REMOVE_LOCKED, "a press takes it away");
    run(&mut a);
    // A cut is a removal: refused the same, and nothing copied.
    assert!(key(&mut a, 0x58, CTRL));
    run(&mut a);
    assert_eq!(a.status_text(), REMOVE_LOCKED);
    assert!(fake::with(|h| h.clip.is_empty()));
    // A paste into it: its own note.
    fake::with(|h| h.clip = vec!["Other".into()]);
    assert!(key(&mut a, 0x56, CTRL));
    run(&mut a);
    assert_eq!(a.status_text(), ADD_LOCKED);
    assert_eq!(items().len(), 10);
}

#[test]
fn ctrl_a_selects_everything_and_leaves_the_focus() {
    let mut a = flat_app(10);
    press(&mut a, 3, NONE);
    run(&mut a);
    assert!(key(&mut a, 0x41, CTRL));
    assert!(a.playlist.is_selected(9), "drawn at once");
    assert_eq!(run(&mut a), ["PlSelectMod(0, 10, Add, None)"]);
    assert_eq!(selected(), (0..10).collect::<Vec<_>>());
    assert_eq!(fake::with(|h| h.pl_focus), 3);
}

#[test]
fn ctrl_z_and_ctrl_y_are_foobar2000s_undo_and_redo() {
    let mut a = flat_app(5);
    press(&mut a, 0, NONE);
    run(&mut a);
    assert!(key(&mut a, 0x5A, CTRL));
    assert!(key(&mut a, 0x59, CTRL));
    assert_eq!(run(&mut a), ["PlUndo(false)", "PlUndo(true)"]);
    assert_eq!(calls_of("pl_undo"), ["pl_undo 0", "pl_undo 1"]);
}

#[test]
fn the_editing_keys_wait_while_a_popup_is_open() {
    let mut a = flat_app(10);
    press(&mut a, 2, NONE);
    run(&mut a);
    fake::fake_menu();
    let (x, y) = row_point(&a, 2);
    a.right_down(x, y);
    a.right_up(x, y, false);
    run(&mut a);
    assert!(a.ctx.is_some());
    // The menu takes Delete (and closes); the playlist keeps its items.
    key(&mut a, VK_DELETE, NONE);
    assert!(
        a.pending.iter().all(|x| !matches!(x, Action::PlRemove(_))),
        "{:?}",
        a.pending
    );
    run(&mut a);
    assert_eq!(items().len(), 10);
}

#[test]
fn a_held_row_drag_keeps_the_keyboard_from_the_edits() {
    // A drag owns the keyboard: Delete does nothing to the items under it (D-036). `key_down`
    // already takes it during a drag; the edit's own check is asked directly too, so it holds
    // should a key ever reach `key_unclaimed` then.
    let mut a = flat_app(10);
    press(&mut a, 2, NONE);
    run(&mut a);
    let (x, y) = row_point(&a, 2);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x, y + 30, true);
    assert!(a.row_dragging());
    assert!(key(&mut a, VK_DELETE, NONE));
    assert!(!a.key_unclaimed(VK_DELETE, NONE), "the edit itself refuses");
    assert!(!a.key_unclaimed(0x58, CTRL));
    assert!(
        a.pending
            .iter()
            .all(|x| !matches!(x, Action::PlRemove(_) | Action::PlCopy(_)))
    );
    assert!(key(&mut a, VK_ESCAPE, NONE));
    a.mouse_up(x, y + 30);
    run(&mut a);
    assert_eq!(items().len(), 10);
}

// ---- Ctrl and Shift with the mouse ----

#[test]
fn ctrl_click_toggles_one_row_and_moves_the_focus_and_the_anchor() {
    let mut a = flat_app(10);
    press(&mut a, 2, NONE);
    run(&mut a);
    press(&mut a, 5, CTRL);
    assert!(
        a.playlist.is_selected(2) && a.playlist.is_selected(5),
        "drawn at once, 2 kept"
    );
    assert_eq!(a.playlist.focus(), Some(5));
    assert_eq!(run(&mut a), ["PlSelectMod(5, 1, Toggle, Some(5))"]);
    assert_eq!(selected(), [2, 5]);
    // Again on it: off, the rest kept.
    press(&mut a, 5, CTRL);
    assert!(!a.playlist.is_selected(5) && a.playlist.is_selected(2));
    run(&mut a);
    assert_eq!(selected(), [2]);
    // The anchor moved to 5: Shift extends from there.
    press(&mut a, 7, SHIFT);
    run(&mut a);
    assert_eq!(selected(), [5, 6, 7]);
    // No drag starts from a Ctrl press.
    assert!(!a.row_dragging());
}

#[test]
fn ctrl_shift_click_adds_the_range_from_the_anchor() {
    let mut a = flat_app(12);
    press(&mut a, 1, NONE);
    run(&mut a);
    press(&mut a, 8, CTRL);
    run(&mut a);
    assert_eq!(selected(), [1, 8]);
    press(&mut a, 10, CTRL_SHIFT);
    assert!(a.playlist.is_selected(1), "the rest kept, drawn at once");
    assert_eq!(run(&mut a), ["PlSelectMod(8, 3, Add, Some(10))"]);
    assert_eq!(selected(), [1, 8, 9, 10]);
    // The anchor stays at 8.
    press(&mut a, 6, CTRL_SHIFT);
    assert_eq!(run(&mut a), ["PlSelectMod(6, 3, Add, Some(6))"]);
    assert_eq!(selected(), [1, 6, 7, 8, 9, 10]);
}

// ---- album headers ----

/// The view row of group `g`'s header.
fn header_row(a: &App, g: usize) -> usize {
    let r = a.playlist_rect().expect("a playlist");
    (0..60)
        .find(|&row| {
            a.playlist
                .row_kind_at(r, r.x + 40.0, r.y + (row as f32 + 0.5) * playlist::ROW_H)
                == Some(playlist::rows::Row::Header(g))
        })
        .expect("a header row")
}

#[test]
fn a_header_press_selects_its_album_shift_adds_it_and_ctrl_toggles_it() {
    let mut a = album_app(4, 3);
    let (h0, h2) = (header_row(&a, 0), header_row(&a, 2));
    press(&mut a, h0, NONE);
    assert_eq!(run(&mut a), ["PlSelectMod(0, 4, Replace, Some(0))"]);
    assert_eq!(selected(), [0, 1, 2, 3]);
    press(&mut a, h2, SHIFT);
    assert_eq!(run(&mut a), ["PlSelectMod(8, 4, Add, Some(8))"]);
    assert_eq!(selected(), [0, 1, 2, 3, 8, 9, 10, 11]);
    press(&mut a, h0, CTRL);
    assert_eq!(run(&mut a), ["PlSelectMod(0, 4, Toggle, Some(0))"]);
    assert_eq!(selected(), [8, 9, 10, 11]);
    // A double click plays the album's first item; with Shift it only selects (D-052).
    let (x, y) = row_point(&a, h2);
    a.double_click_mods(x, y, SHIFT);
    assert!(queued(&mut a).iter().all(|q| !q.starts_with("PlPlay")));
    a.double_click(x, y);
    assert_eq!(queued(&mut a).last().map(String::as_str), Some("PlPlay(8)"));
}

// ---- the clipboard ----

#[test]
fn copy_and_paste_go_through_foobar2000s_clipboard_after_the_focus() {
    let mut a = flat_app(6);
    press(&mut a, 1, NONE);
    run(&mut a);
    press(&mut a, 2, SHIFT);
    run(&mut a);
    assert!(key(&mut a, 0x43, CTRL));
    assert_eq!(run(&mut a), ["PlCopy(false)"]);
    assert_eq!(fake::with(|h| h.clip.clone()), ["Item 1", "Item 2"]);
    assert_eq!(items().len(), 6, "a copy removes nothing");
    press(&mut a, 4, NONE);
    run(&mut a);
    assert!(key(&mut a, 0x56, CTRL));
    assert_eq!(run(&mut a), ["PlPaste"]);
    assert_eq!(
        items(),
        [
            "Item 0", "Item 1", "Item 2", "Item 3", "Item 4", "Item 1", "Item 2", "Item 5"
        ],
        "after the focused item 4"
    );
    assert_eq!(selected(), [5, 6], "the pasted items selected");
    assert_eq!(a.playlist.count(), 8, "the view read them");
}

#[test]
fn cut_copies_then_removes_in_one_call() {
    let mut a = flat_app(5);
    press(&mut a, 0, NONE);
    run(&mut a);
    assert!(key(&mut a, 0x58, CTRL));
    assert_eq!(run(&mut a), ["PlCopy(true)"]);
    assert_eq!(fake::with(|h| h.clip.clone()), ["Item 0"]);
    assert_eq!(items(), ["Item 1", "Item 2", "Item 3", "Item 4"]);
    assert_eq!(calls_of("pl_copy"), ["pl_copy 1"]);
}

/// The labels of the top level `with_own_rows` makes over a one-row menu of foobar2000's.
fn own_labels(can_paste: bool) -> Vec<String> {
    let rows = with_own_rows(
        vec![host::CtxRow {
            kind: host::CtxKind::Command(0),
            depth: 0,
            enabled: true,
            checked: false,
            radio: false,
            label: "Properties\tAlt+Enter".into(),
        }],
        can_paste,
    );
    let root = crate::ctxmenu::tree(&rows).expect("a menu");
    root.nodes
        .iter()
        .map(|n| {
            let rule = if n.sep_before { "-- " } else { "" };
            format!("{rule}{} {}", n.label, n.hint)
        })
        .collect()
}

#[test]
fn the_playlist_menu_starts_with_default_uis_own_rows() {
    assert_eq!(
        own_labels(false),
        [
            "Play ",
            "-- Remove ",
            "Crop ",
            "-- Cut Ctrl+X",
            "Copy Ctrl+C",
            "-- Properties Alt+Enter"
        ]
    );
    assert_eq!(own_labels(true)[5], "Paste Ctrl+V");
    assert!(
        with_own_rows(vec![], false).is_empty(),
        "no menu of foobar2000's and nothing to paste: none of mdplay's"
    );
}

#[test]
fn a_command_of_mdplays_own_rows_lets_go_of_foobar2000s_menu_and_runs_the_edit() {
    let mut a = flat_app(10);
    fake::fake_menu();
    let (x, y) = row_point(&a, 3);
    a.right_down(x, y);
    a.right_up(x, y, false);
    run(&mut a);
    a.paint();
    let generation = a.ctx_gen;
    // Row 3 is Cut.
    let row = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("top")
        .row_rect(3);
    a.mouse_move(row.cx() as i32, row.cy() as i32, false);
    a.mouse_down(row.cx() as i32, row.cy() as i32);
    a.mouse_up(row.cx() as i32, row.cy() as i32);
    assert!(a.ctx.is_none());
    assert_eq!(
        queued(&mut a),
        [
            format!("CtxClose({generation})"),
            "PlCopy(true)".to_string()
        ]
    );
    // Each own command's edit.
    let acts: Vec<String> = with_own_rows(fake_rows(), true)
        .iter()
        .filter_map(|r| match r.kind {
            host::CtxKind::Command(id) => a.own_command(id).map(|x| format!("{x:?}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        acts,
        [
            "PlPlay(3)",
            "PlRemove(false)",
            "PlRemove(true)",
            "PlCopy(true)",
            "PlCopy(false)",
            "PlPaste"
        ]
    );
    assert!(a.own_command(0).is_none(), "foobar2000's ids are its own");
}

fn fake_rows() -> Vec<host::CtxRow> {
    vec![host::CtxRow {
        kind: host::CtxKind::Command(7),
        depth: 0,
        enabled: true,
        checked: false,
        radio: false,
        label: "Properties".into(),
    }]
}

// ---- the queue's marks ----

#[test]
fn queue_marks_are_read_on_the_queues_event_and_a_change_of_the_items_only() {
    let mut a = flat_app(10);
    fake::with(|h| h.calls.clear());
    a.refresh();
    a.paint();
    press(&mut a, 1, NONE);
    run(&mut a);
    a.key_down(VK_DOWN, NONE);
    run(&mut a);
    a.event(host::EV_SELECTION, 0.0);
    a.paint();
    assert!(calls_of("pl_queue").is_empty(), "nothing polls the queue");
    fake::with(|h| h.queue = vec![(6, 0), (2, 1), (6, 2)]);
    a.event(host::EV_QUEUE, 0.0);
    assert_eq!(a.playlist.queue_place(6), Some(0), "its first place");
    assert_eq!(a.playlist.queue_place(2), Some(1));
    assert_eq!(a.playlist.queue_place(3), None);
    assert!(a.dirty, "a mark changed: a paint is asked for");
    // A change of the items reads them again (their indexes moved); an info change does not.
    fake::with(|h| {
        h.calls.clear();
        h.queue = vec![(1, 0)];
    });
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    assert!(calls_of("pl_queue").is_empty());
    a.event(host::EV_PLAYLIST, 0.0);
    assert_eq!(a.playlist.queue_place(1), Some(0));
    assert_eq!(a.playlist.queue_place(6), None);
}

/// The pixels of the Playing column's span on item `item`'s row, as painted.
fn playing_cell(a: &App, item: usize) -> Vec<u8> {
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, item).expect("the row on screen");
    let b = a.bitmap();
    let mut out = Vec::new();
    for y in row.y as usize + 2..row.bottom() as usize - 2 {
        for x in row.x as usize..row.x as usize + 30 {
            let i = (y * b.width as usize + x) * 4;
            out.extend_from_slice(&b.pixels[i..i + 3]);
        }
    }
    out
}

#[test]
fn a_queued_row_shows_its_place_and_an_unqueued_one_nothing() {
    let mut a = flat_app(10);
    a.paint();
    let before = (playing_cell(&a, 3), playing_cell(&a, 4));
    fake::with(|h| h.queue = vec![(3, 0)]);
    a.event(host::EV_QUEUE, 0.0);
    a.paint();
    assert_ne!(playing_cell(&a, 3), before.0, "item 3 carries its mark");
    assert_eq!(playing_cell(&a, 4), before.1, "item 4 none");
    // Off the queue again: the mark goes.
    fake::with(|h| h.queue.clear());
    a.event(host::EV_QUEUE, 0.0);
    a.paint();
    assert_eq!(playing_cell(&a, 3), before.0);
}

// ---- after the review ----

#[test]
fn a_tab_strip_with_the_keyboard_keeps_the_edits_off_the_playlist() {
    fake::reset();
    fake::fake_playlists(2);
    fake::with(|h| {
        h.pl = (0..10).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 10];
        h.pl_focus = -1;
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.paint();
    press(&mut a, 2, NONE);
    run(&mut a);
    // Tab moves the keyboard to a strip.
    assert!(key(&mut a, 0x09, NONE));
    assert!(
        a.focused_for_test()
            .is_some_and(|f| f != super::tabkeys::FocusId::List),
        "{:?}",
        a.focused_for_test()
    );
    // A chord leaves the keyboard on the strip (D-065): none of them edits the playlist.
    fake::with(|h| h.clip = vec!["X".into()]);
    for vk in [0x58, 0x43, 0x56, 0x41, 0x5A, 0x59] {
        assert!(!key(&mut a, vk, CTRL), "{vk:#x}");
    }
    assert!(a.pending.is_empty(), "{:?}", a.pending);
    assert!(
        a.focused_for_test()
            .is_some_and(|f| f != super::tabkeys::FocusId::List)
    );
    run(&mut a);
    assert_eq!(items().len(), 10);
    assert_eq!(fake::with(|h| h.clip.clone()), ["X"]);
    // A bare Delete gives the keyboard back to the view and goes on to it, as every other plain
    // key does there (D-065): it removes.
    assert!(key(&mut a, VK_DELETE, NONE));
    run(&mut a);
    assert_eq!(items().len(), 9);
}

#[test]
fn an_empty_playlists_menu_offers_paste_when_the_clipboard_has_items() {
    assert!(with_own_rows(vec![], false).is_empty(), "nothing to offer");
    let rows = with_own_rows(vec![], true);
    let root = crate::ctxmenu::tree(&rows).expect("a menu");
    assert_eq!(root.nodes.len(), 1);
    assert_eq!(
        (root.nodes[0].label.as_str(), root.nodes[0].hint.as_str()),
        ("Paste", "Ctrl+V")
    );
    // Through the app: a right click on an empty playlist opens it, and Paste pastes.
    let mut a = flat_app(0);
    fake::with(|h| h.clip = vec!["X".into()]);
    let r = a.playlist_rect().expect("a playlist");
    let (x, y) = ((r.x + 60.0) as i32, (r.y + 60.0) as i32);
    a.right_down(x, y);
    a.right_up(x, y, false);
    run(&mut a);
    a.paint();
    let row = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("the menu")
        .row_rect(0);
    a.mouse_move(row.cx() as i32, row.cy() as i32, false);
    a.mouse_down(row.cx() as i32, row.cy() as i32);
    a.mouse_up(row.cx() as i32, row.cy() as i32);
    assert!(queued(&mut a).contains(&"PlPaste".to_string()));
}

#[test]
fn a_ctrl_press_on_a_header_whose_album_is_partly_unread_draws_nothing_before_the_answer() {
    // Album 0 runs off the bottom of the view; its last item, off screen, is selected.
    let mut a = album_app(40, 2);
    fake::with(|h| h.pl_selected[35] = true);
    a.event(host::EV_SELECTION, 0.0);
    a.paint();
    let h0 = header_row(&a, 0);
    press(&mut a, h0, CTRL);
    assert!(
        !a.playlist.is_selected(0),
        "not drawn selected: the toggle will clear the album"
    );
    assert_eq!(run(&mut a), ["PlSelectMod(0, 40, Toggle, Some(0))"]);
    assert!(selected().is_empty(), "foobar2000 cleared it");
    assert!(!a.playlist.is_selected(0));
    // An album wholly on screen is still drawn at once.
    let mut a = album_app(4, 3);
    let h1 = header_row(&a, 1);
    press(&mut a, h1, CTRL);
    assert!(a.playlist.is_selected(4), "drawn at once");
}

#[test]
fn queue_marks_are_read_when_the_app_is_made() {
    fake::reset();
    fake::with(|h| {
        h.pl = (0..10).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 10];
        h.queue = vec![(4, 0)];
    });
    let a = App::new(1.0, 1100, 700);
    assert_eq!(a.playlist.queue_place(4), Some(0));
}

#[test]
fn an_error_inside_foobar2000_is_said_as_one_not_as_a_lock() {
    let mut a = flat_app(3);
    a.edit_done(EditKind::Remove, host::Edited::Failed);
    assert_eq!(a.status_text(), EDIT_FAILED);
    a.edit_done(EditKind::Paste, host::Edited::Failed);
    assert_eq!(a.status_text(), EDIT_FAILED);
    a.edit_done(EditKind::Remove, host::Edited::Done);
    assert_ne!(a.status_text(), EDIT_FAILED);
}

#[test]
fn only_our_remove_is_danger_even_after_menu_placement() {
    let mut a = flat_app(5);
    let rows = with_own_rows(
        vec![host::CtxRow {
            kind: host::CtxKind::Command(7),
            depth: 0,
            enabled: true,
            checked: false,
            radio: false,
            label: "Remove".into(),
        }],
        false,
    );
    assert!(a.show_context_menu(1, rows, 1090.0, 690.0, false));
    a.paint();
    let menu = a.ctx.as_ref().unwrap().menu(0).unwrap();
    assert_eq!(
        (0..menu.items.len())
            .filter(|&i| menu.is_danger(i))
            .collect::<Vec<_>>(),
        vec![1]
    );
}
