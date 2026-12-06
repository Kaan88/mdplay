//! Tests of the playlists' tab strip and the playlist manager in the window (D-037).

use super::*;
use crate::host::fake;
use crate::layout::TAB_H;
use crate::playlist::ROW_H;

/// An app over `n` playlists (the first active) and an active playlist of ten items.
fn tabs_app(n: usize) -> App {
    fake::reset();
    fake::fake_main_menus();
    fake::fake_playlists(n);
    fake::with(|h| {
        h.pl = (0..10).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 10];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a
}

/// The same with the playlist manager in the layout, left of the playlist.
fn manager_app(n: usize) -> App {
    let mut a = tabs_app(n);
    let text = "(mdplay-layout 1 (split h 0.3 100 0.7 200 (slot playlists) (slot playlist)))";
    let tree = Layout::parse(text).expect("a layout");
    a.set_layout(tree);
    a.refresh();
    a
}

fn strip(a: &App) -> Rect {
    a.pls_strip_rect().expect("the strip shows")
}

fn list(a: &App) -> Rect {
    a.pls_list_rect().expect("the manager is in the layout")
}

/// The middle of tab `i`, in client pixels at scale 1.
fn tab(a: &App, i: usize) -> (i32, i32) {
    let r = a.playlists.tab_rect(strip(a), i);
    (r.cx() as i32, r.cy() as i32)
}

/// The middle of the manager's row `i`.
fn row(a: &App, i: usize) -> (i32, i32) {
    let r = a.playlists.row_rect(list(a), i);
    (r.cx() as i32, r.cy() as i32)
}

fn queued(a: &App) -> Vec<String> {
    a.pending.iter().map(|x| format!("{x:?}")).collect()
}

/// Runs what is queued, then the event foobar2000 sends for a change to the playlists.
fn run(a: &mut App) {
    a.apply_actions();
    a.event(host::EV_PLAYLISTS, 0.0);
}

fn names() -> Vec<String> {
    fake::with(|h| h.pls.iter().map(|p| p.name.clone()).collect())
}

fn click(a: &mut App, (x, y): (i32, i32)) {
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
}

fn double(a: &mut App, (x, y): (i32, i32)) {
    click(a, (x, y));
    a.double_click(x, y);
    a.mouse_up(x, y);
}

/// A right click, and the host's part of the menu it asks for (D-080).
fn right(a: &mut App, (x, y): (i32, i32)) {
    a.right_down(x, y);
    a.right_up(x, y, false);
    a.apply_actions();
}

/// Presses at `from`, moves past the threshold and to `to`, and lets go there.
fn drag(a: &mut App, from: (i32, i32), to: (i32, i32)) {
    a.mouse_move(from.0, from.1, false);
    a.mouse_down(from.0, from.1);
    a.mouse_move(from.0 + 6, from.1, true);
    a.mouse_move(to.0, to.1, true);
    a.mouse_up(to.0, to.1);
}

fn type_text(a: &mut App, s: &str) {
    for ch in s.chars() {
        a.char_in(ch);
    }
}

// ---- the strip ----

#[test]
fn the_strip_shows_over_the_rows_with_two_playlists_or_more() {
    let head = crate::playlist::HEAD_H;
    let a = tabs_app(1);
    assert_eq!(a.pls_strip_rect(), None);
    let e = a.playlist_element_rect().expect("a playlist");
    // The column header and the rows take it all (D-058).
    assert_eq!(a.playlist_head_rect().map(|h| h.y), Some(e.y));
    assert_eq!(
        a.playlist_rect(),
        Some(Rect::new(e.x, e.y + head, e.w, e.h - head)),
        "the rows take the rest"
    );
    let a = tabs_app(2);
    let e = a.playlist_element_rect().expect("a playlist");
    let s = strip(&a);
    let r = a.playlist_rect().expect("rows");
    assert_eq!((s.y, s.h), (e.y, TAB_H));
    assert_eq!(a.playlist_head_rect().map(|h| h.y), Some(e.y + TAB_H));
    assert_eq!((r.y, r.h), (e.y + TAB_H + head, e.h - TAB_H - head));
}

#[test]
fn a_second_playlist_brings_the_strip_and_the_rows_move_under_it() {
    let mut a = tabs_app(1);
    let r0 = a.playlist_rect().expect("rows");
    assert!(host::pls_create(usize::MAX).is_some());
    a.event(host::EV_PLAYLISTS, 0.0);
    let r = a.playlist_rect().expect("rows");
    assert_eq!(r.y, r0.y + TAB_H);
    // The rows were read for the new rect: a press on the first row's new place selects it.
    let x = (r.x + 60.0) as i32;
    let y = (r.y + ROW_H * 0.5) as i32;
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert_eq!(queued(&a).first().map(String::as_str), Some("PlSelect(0)"));
    // And the column header's old place, at the element's top, is the strip's now (D-058).
    let top = a.playlist_element_rect().expect("a playlist").y;
    assert!(a.pls_hit(r.x + 60.0, top + 4.0).is_some());
}

#[test]
fn a_press_on_a_tab_makes_its_playlist_active_and_one_on_the_active_tab_asks_nothing() {
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 2);
        click(&mut a, p0);
    }
    assert_eq!(queued(&a), ["PlsActivate(2)"]);
    run(&mut a);
    assert_eq!(a.playlists.active(), Some(2));
    {
        let p0 = tab(&a, 2);
        click(&mut a, p0);
    }
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
    // A press on the strip takes the keyboard from the rows.
    assert!(!a.playlist_keys);
}

#[test]
fn a_double_click_on_a_tab_edits_its_name_and_enter_keeps_it() {
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    let r = a.rename.as_ref().expect("a name being edited");
    assert_eq!((r.index, r.strip), (1, true));
    assert_eq!(r.field.text(), "List 1");
    assert!(
        r.field.has_selection(),
        "all of it selected, so typing replaces it"
    );
    a.pending.clear();
    type_text(&mut a, "Mix");
    assert!(a.key_down(0x0D, Mods::NONE));
    assert!(a.rename.is_none());
    assert_eq!(queued(&a), [r#"PlsRename(1, "Mix")"#]);
    run(&mut a);
    assert_eq!(names(), ["List 0", "Mix", "List 2"]);
}

#[test]
fn escape_an_empty_name_or_the_same_name_renames_nothing() {
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    a.pending.clear();
    type_text(&mut a, "Gone");
    assert!(a.key_down(0x1B, Mods::NONE));
    assert!(a.rename.is_none() && a.pending.is_empty());
    // Emptied, then Enter.
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    a.pending.clear();
    a.key_down(0x08, Mods::NONE);
    a.key_down(0x0D, Mods::NONE);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
    // Left as it was (spaces around it do not count).
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    a.pending.clear();
    a.key_down(0x24, Mods::NONE);
    type_text(&mut a, " ");
    a.key_down(0x0D, Mods::NONE);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
}

#[test]
fn a_press_elsewhere_keeps_the_name_typed_and_the_press_goes_on() {
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    a.pending.clear();
    type_text(&mut a, "Kept");
    // A press on another tab: the name is kept and that tab is made active.
    {
        let p0 = tab(&a, 2);
        click(&mut a, p0);
    }
    assert!(a.rename.is_none());
    assert_eq!(queued(&a), [r#"PlsRename(1, "Kept")"#, "PlsActivate(2)"]);
    // The window losing the keyboard keeps it too.
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 0);
        double(&mut a, p0);
    }
    a.pending.clear();
    type_text(&mut a, "Away");
    a.close_popups_on_deactivate();
    assert_eq!(queued(&a), [r#"PlsRename(0, "Away")"#]);
}

#[test]
fn a_press_in_the_field_moves_its_caret_and_stays_an_edit() {
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    a.paint();
    let at = text_area(&a);
    a.pending.clear();
    // The field's left end: the caret goes before the first letter, the selection goes.
    let (x, y) = ((at.x + 1.0) as i32, at.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    let r = a.rename.as_ref().expect("still editing");
    assert!(!r.field.has_selection());
    assert_eq!(r.field.caret(), (0, 0));
    assert!(a.pending.is_empty(), "nothing activated under it");
    // A double click in it (its first press, then Windows' double-click message at the same
    // place) selects the word under it rather than starting over.
    let (x, y) = ((at.x + 8.0) as i32, at.cy() as i32);
    step(&mut a, 1000);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.double_click(x, y);
    assert!(a.rename.as_ref().expect("editing").field.has_selection());
}

/// Starts renaming tab 1 by a double click and paints, so the field has been laid out; the
/// clock then moves on, so the next press starts a run of clicks of its own.
fn renaming() -> App {
    let mut a = tabs_app(3);
    let p0 = tab(&a, 1);
    double(&mut a, p0);
    a.paint();
    a.pending.clear();
    step(&mut a, 1000);
    a
}

fn field(a: &App) -> &TextField {
    &a.rename.as_ref().expect("editing").field
}

#[test]
fn a_drag_in_the_name_selects_and_a_lost_press_lets_it_go() {
    let mut a = renaming();
    let at = text_area(&a);
    let (l, r, y) = (
        (at.x + 1.0) as i32,
        (at.right() - 1.0) as i32,
        at.cy() as i32,
    );
    a.mouse_down(l, y);
    assert!(!field(&a).has_selection(), "the press placed the caret");
    a.mouse_move(r, y, true);
    assert!(field(&a).has_selection(), "the drag selected the name");
    // The button-up was missed: the move back comes without it, and the drag is over.
    a.mouse_move(l, y, false);
    assert!(
        field(&a).has_selection(),
        "the selection the drag made stays"
    );
    assert!(
        a.rename.is_some() && a.pending.is_empty(),
        "{:?}",
        queued(&a)
    );
}

#[test]
fn a_triple_click_selects_the_whole_name_and_a_press_in_the_padding_keeps_the_edit() {
    let mut a = renaming();
    let at = text_area(&a);
    let frame = a
        .rename
        .as_ref()
        .expect("editing")
        .area
        .expect("drawn")
        .frame();
    let y = at.cy() as i32;
    // Between the box's edge and its text: the caret goes to the nearer end, the edit goes on.
    let pad = ((frame.x + at.x) / 2.0) as i32;
    assert!((pad as f32) < at.x && (pad as f32) > frame.x);
    a.mouse_down(pad, y);
    a.mouse_up(pad, y);
    assert!(a.rename.is_some(), "a press in the box is the field's");
    assert_eq!(field(&a).caret(), (0, 0));
    assert!(!field(&a).has_selection());
    step(&mut a, 1000);
    let x = (at.x + 8.0) as i32;
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.cancel_drag();
    a.mouse_move(x, y, false);
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.cancel_drag();
    a.mouse_move(x, y, false);
    assert_eq!(field(&a).selected_text(), "List");
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.cancel_drag();
    type_text(&mut a, "x");
    assert_eq!(
        field(&a).text(),
        "x",
        "the third click selected all of \"List 1\""
    );
}

#[test]
fn a_right_press_in_the_name_places_a_lone_caret_and_opens_only_its_edit_menu() {
    let mut a = renaming();
    let at = text_area(&a);
    let (l, r, y) = (
        (at.x + 1.0) as i32,
        (at.right() - 1.0) as i32,
        at.cy() as i32,
    );
    a.mouse_down(r, y);
    a.mouse_up(r, y);
    a.right_down(l, y);
    assert_eq!(field(&a).caret(), (0, 0), "the caret went to the press");
    // No drag began: a move with a button down selects nothing.
    a.mouse_move(r, y, true);
    assert!(!field(&a).has_selection(), "a right press is no drag");
    a.right_up(l, y, false);
    assert!(
        a.rename.is_some() && a.rename_menu_open(),
        "the field menu, still editing"
    );
    a.key_down(0x1B, Mods::NONE);
    assert!(a.rename.is_some() && !a.rename_menu_open());
    // A left click just before does not make the right press its double click.
    step(&mut a, 1000);
    let x = (at.x + 8.0) as i32;
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.right_down(x, y);
    a.right_up(x, y, false);
    assert!(!field(&a).has_selection(), "no word selected");
}

#[test]
fn the_rename_menu_preserves_selection_and_takes_keys_and_clicks_before_the_field() {
    let mut a = renaming();
    let at = text_area(&a);
    let (x, y) = (at.cx() as i32, at.cy() as i32);
    a.right_down(x, y);
    assert!(field(&a).has_selection());
    a.char_in('x');
    assert_eq!(field(&a).text(), "List 1", "menu takes typed text");
    a.mouse_down(4, 4);
    a.mouse_up(4, 4);
    assert!(
        a.rename.is_some() && !a.rename_menu_open(),
        "outside only dismisses"
    );
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert!(!field(&a).has_selection());
    assert!(a.key_down(
        0x79,
        Mods {
            shift: true,
            ..Mods::NONE
        }
    ));
    assert!(a.rename_menu_open(), "Shift+F10 opens the edit menu");
    a.key_down(0x23, Mods::NONE); // End highlights Select all.
    a.key_down(0x0D, Mods::NONE);
    assert!(
        field(&a).has_selection(),
        "Enter runs Select all, not rename commit"
    );
    assert!(!a.rename_menu_open());
    a.key_down(0x5D, Mods::NONE);
    assert!(a.rename_menu_open(), "the Menu key also opens it");
    a.close_popups_on_deactivate();
    assert!(a.rename.is_none());
}

#[test]
fn the_rename_field_uses_an_ibeam_but_its_menu_does_not() {
    let mut a = renaming();
    let at = text_area(&a);
    let (x, y) = (at.cx() as i32, at.cy() as i32);
    a.mouse_move(x, y, false);
    assert_eq!(a.cursor(), Cursor::Text);
    a.mouse_move(10, 10, false);
    assert_eq!(a.cursor(), Cursor::Arrow);
    a.mouse_move(x, y, false);
    a.right_down(x, y);
    assert_eq!(a.cursor(), Cursor::Arrow);
}

#[test]
fn the_rename_menu_copies_cuts_and_pastes_without_committing() {
    use mdshared_ui::platform::clipboard_text;
    crate::test_clipboard::clear();
    let mut a = renaming();
    let at = text_area(&a);
    let (x, y) = (at.cx() as i32, at.cy() as i32);
    a.right_down(x, y);
    a.key_down(0x24, Mods::NONE); // Home: Cut
    a.key_down(0x28, Mods::NONE); // Down: Copy
    a.key_down(0x0D, Mods::NONE);
    assert_eq!(clipboard_text().as_deref(), Some("List 1"));
    assert_eq!(field(&a).text(), "List 1", "Copy keeps the text");
    a.right_down(x, y);
    a.key_down(0x24, Mods::NONE);
    a.key_down(0x0D, Mods::NONE);
    assert!(field(&a).is_empty(), "Cut removes the selected name");
    a.right_down(x, y);
    a.key_down(0x24, Mods::NONE); // Only Paste is enabled
    a.key_down(0x0D, Mods::NONE);
    assert_eq!(field(&a).text(), "List 1");
    assert!(!a.rename_menu_open());
    crate::test_clipboard::clear();
}

#[test]
fn a_caret_in_the_rename_blinks_only_during_an_unselected_visible_edit() {
    let mut a = renaming();
    a.caret_period_for_test(Some(std::time::Duration::from_millis(500)));
    a.paint();
    assert_eq!(a.caret_next(), None, "a selection has no caret");
    a.key_down(0x27, Mods::NONE);
    a.paint();
    assert!(a.caret_next().is_some());
    let on = a.bitmap().pixels.clone();
    a.moving.clock.advance_ms(500);
    a.frame_due();
    assert!(a.dirty);
    a.paint();
    assert_ne!(a.bitmap().pixels, on, "the rename draws the off phase");
    a.key_down(0x1B, Mods::NONE);
    assert_eq!(a.next_frame(), None, "closing the field stops its deadline");
}

#[test]
fn a_drag_held_past_the_names_end_scrolls_it_on_frames_and_nothing_waits_at_rest() {
    let mut a = renaming();
    type_text(&mut a, &"a long playlist name ".repeat(4));
    a.paint();
    assert_eq!(a.next_frame(), None, "an edit at rest asks for no frame");
    let at = text_area(&a);
    let y = at.cy() as i32;
    // The caret is at the end and the text scrolled to show it; a press held out past the
    // field's left end scrolls it back, a step per frame.
    a.mouse_down((at.x + 4.0) as i32, y);
    a.mouse_move((at.x - 60.0) as i32, y, true);
    a.paint();
    let due = a.next_frame().expect("a frame for the next step");
    assert_eq!(Some(due), a.rename_next());
    a.moving.clock.advance_ms(200);
    a.frame_due();
    assert!(a.dirty, "the step scrolled the name");
    a.mouse_up((at.x - 60.0) as i32, y);
    a.paint();
    assert_eq!(a.next_frame(), None, "let go, nothing waits");
}

/// The rename field's text area as last drawn.
fn text_area(a: &App) -> Rect {
    a.rename
        .as_ref()
        .expect("editing")
        .area
        .expect("drawn")
        .text()
        .area
}

/// Moves the app's clock on by `ms`, so the next press is no click of the run before it.
fn step(a: &mut App, ms: u64) {
    a.moving.clock.advance_ms(ms);
}

#[test]
fn while_a_name_is_edited_the_keys_are_the_fields() {
    let mut a = tabs_app(3);
    a.playlist_keys = true;
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    a.pending.clear();
    let focus = a.playlist.focus();
    // Down and Page Down move no row; a foobar2000 shortcut does not run.
    assert!(a.key_down(0x28, Mods::NONE));
    assert!(a.key_down(0x22, Mods::NONE));
    assert_eq!(a.playlist.focus(), focus);
    assert!(a.pending.is_empty());
    // A letter goes into the field, not to type-to-find.
    assert!(a.char_in('z'));
    assert_eq!(a.rename.as_ref().expect("editing").field.text(), "z");
    // The menu key opens nothing.
    a.context_key(false);
    assert!(a.pending.is_empty() && !a.popup_open());
}

#[test]
fn a_locked_playlist_is_not_renamed() {
    let mut a = tabs_app(3);
    fake::with(|h| h.pls[1].locks = host::PLS_NO_RENAME);
    a.event(host::EV_PLAYLISTS, 0.0);
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    assert!(a.rename.is_none());
}

#[test]
fn a_double_click_on_the_empty_strip_makes_a_new_playlist_at_the_end() {
    let mut a = tabs_app(2);
    let s = strip(&a);
    let at = ((s.right() - 20.0) as i32, s.cy() as i32);
    double(&mut a, at);
    assert_eq!(queued(&a), [format!("PlsCreate({})", usize::MAX)]);
    run(&mut a);
    assert_eq!(names(), ["List 0", "List 1", "New Playlist"]);
    assert_eq!(a.playlists.active(), Some(2), "and it is active");
}

#[test]
fn the_middle_button_removes_the_playlist_it_clicks() {
    let mut a = tabs_app(3);
    let (x, y) = tab(&a, 1);
    a.middle_down(x, y);
    a.middle_up(x, y);
    assert_eq!(queued(&a), ["PlsRemove(1)"]);
    run(&mut a);
    assert_eq!(names(), ["List 0", "List 2"]);
    // Pressed on one and let go over another: nothing.
    let (x2, y2) = tab(&a, 1);
    a.middle_down(x, y);
    a.middle_up(x2 + 200, y2);
    a.middle_down(tab(&a, 0).0, y);
    a.middle_up(x2, y2);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
}

#[test]
fn a_tab_dragged_along_the_strip_moves_its_playlist_there() {
    let mut a = tabs_app(4);
    let s = strip(&a);
    let after_2 = (
        (a.playlists.tab_rect(s, 2).right() - 10.0) as i32,
        s.cy() as i32,
    );
    {
        let p0 = tab(&a, 0);
        drag(&mut a, p0, after_2);
    }
    assert_eq!(queued(&a), ["PlsMove(0, 3)"]);
    run(&mut a);
    assert_eq!(names(), ["List 1", "List 2", "List 0", "List 3"]);
    assert_eq!(
        a.playlists.active(),
        Some(2),
        "the active one moved with it"
    );
}

#[test]
fn a_tab_drag_uses_the_button_up_point_even_without_a_final_move() {
    let mut a = tabs_app(4);
    let start = tab(&a, 0);
    let strip = strip(&a);
    let after_last = (a.playlists.tab_rect(strip, 3).right() - 4.0) as i32;
    a.mouse_down(start.0, start.1);
    a.mouse_move(after_last, start.1, true);
    assert!(a.pls_view().gap.is_some());
    a.mouse_up(after_last, strip.bottom() as i32 + 20);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));

    let after_second = (a.playlists.tab_rect(strip, 1).right() - 4.0) as i32;
    a.mouse_down(start.0, start.1);
    a.mouse_move(after_last, start.1, true);
    a.mouse_up(after_second, start.1);
    assert_eq!(queued(&a), ["PlsMove(0, 2)"]);
}

#[test]
fn locking_reordering_during_a_drag_refuses_its_drop() {
    let mut a = tabs_app(4);
    let (x, y) = tab(&a, 0);
    let strip = strip(&a);
    let end = (a.playlists.tab_rect(strip, 3).right() - 4.0) as i32;
    a.mouse_down(x, y);
    a.mouse_move(end, y, true);
    assert!(a.pls_view().gap.is_some());
    a.view.reorder_locked = true;
    a.mouse_up(end, y);
    assert!(a.pls_view().gap.is_none());
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
}

#[test]
fn a_tab_let_go_off_the_strip_or_at_its_own_place_moves_nothing_and_escape_drops_it() {
    let mut a = tabs_app(4);
    // Tab 1 active first, so the presses below ask for nothing of their own.
    fake::with(|h| h.pls_active = 1);
    a.event(host::EV_PLAYLISTS, 0.0);
    let s = strip(&a);
    let (x, _) = tab(&a, 3);
    {
        let p0 = tab(&a, 1);
        drag(&mut a, p0, (x, (s.bottom() + 60.0) as i32));
    }
    assert!(a.pending.is_empty(), "off the strip: {:?}", queued(&a));
    {
        let p0 = tab(&a, 1);
        let p1 = tab(&a, 1);
        drag(&mut a, p0, (p1.0 + 20, s.cy() as i32));
    }
    assert!(a.pending.is_empty(), "its own place: {:?}", queued(&a));
    // Escape while it moves: no line, no move; the keyboard was the drag's.
    let (fx, fy) = tab(&a, 1);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(tab(&a, 3).0, fy, true);
    assert!(a.pls_view().gap.is_some(), "a line where it would go");
    assert!(a.key_down(0x1B, Mods::NONE));
    assert!(a.pls_view().gap.is_none());
    a.mouse_up(tab(&a, 3).0, fy);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
}

#[test]
fn the_tabs_menu_makes_renames_and_removes_playlists() {
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 1);
        right(&mut a, p0);
    }
    assert!(a.popup_open());
    a.apply_actions();
    // The shim is asked for this playlist's contents menu (D-080) and for no track menu: the
    // rows above it are mdplay's own.
    let shim: Vec<String> = fake::with(|h| {
        h.calls
            .iter()
            .filter(|c| c.starts_with("ctx") || c.starts_with("pls_ctx"))
            .cloned()
            .collect()
    });
    assert_eq!(shim, ["pls_ctx_build 1 0"]);
    // Default UI's tab menu, in its order, each with the access key it has there (D-080).
    assert_eq!(
        top_labels(&a),
        [
            "&Rename playlist",
            "Remove &playlist",
            "&Add new playlist",
            "&Move left",
            "M&ove right",
            "&Save all playlists...",
            "Sa&ve playlist...",
            "&Load playlist...",
            "Loc&k reordering"
        ]
    );
    // New: after the playlist it was opened on.
    a.choose_context(1);
    assert_eq!(queued(&a), ["PlsCreate(2)"]);
    run(&mut a);
    assert_eq!(names(), ["List 0", "List 1", "New Playlist", "List 2"]);
    // Rename: the edit starts in its tab.
    {
        let p0 = tab(&a, 3);
        right(&mut a, p0);
    }
    a.choose_context(2);
    assert_eq!(
        a.rename.as_ref().map(|r| (r.index, r.strip)),
        Some((3, true))
    );
    a.rename_cancel();
    // Remove.
    {
        let p0 = tab(&a, 3);
        right(&mut a, p0);
    }
    a.choose_context(3);
    assert_eq!(queued(&a), ["PlsRemove(3)"]);
    // Closed without a choice: nothing is asked of the shim either.
    a.pending.clear();
    {
        let p0 = tab(&a, 0);
        right(&mut a, p0);
    }
    a.close_context();
    assert!(a.pending.is_empty() && !a.popup_open());
}

#[test]
fn the_menu_on_the_empty_strip_or_a_locked_playlist_offers_only_what_can_be_done() {
    let mut a = tabs_app(2);
    fake::with(|h| h.pls[0].locks = host::PLS_NO_RENAME | host::PLS_NO_REMOVE);
    a.event(host::EV_PLAYLISTS, 0.0);
    let enabled = |a: &App| -> Vec<bool> {
        a.ctx
            .as_ref()
            .map(|c| {
                c.menu(0)
                    .expect("a level")
                    .items
                    .iter()
                    .map(|i| i.enabled)
                    .collect()
            })
            .unwrap_or_default()
    };
    {
        let p0 = tab(&a, 0);
        right(&mut a, p0);
    }
    // Rename, Remove, Add new; Move left (the first), Move right; Save all, Save, Load; Lock
    // reordering (D-080).
    assert_eq!(
        enabled(&a),
        [false, false, true, false, true, true, true, true, true]
    );
    a.close_context();
    // The empty part: nothing names a playlist, so only what needs none (Default UI's).
    let s = strip(&a);
    right(&mut a, ((s.right() - 20.0) as i32, s.cy() as i32));
    assert_eq!(
        top_labels(&a),
        [
            "&Add new playlist",
            "&Save all playlists...",
            "&Load playlist...",
            "Loc&k reordering"
        ]
    );
    assert_eq!(enabled(&a), [true, true, true, true]);
    // New from the empty strip goes at the end.
    a.choose_context(1);
    assert_eq!(queued(&a), [format!("PlsCreate({})", usize::MAX)]);
}

#[test]
fn an_edit_of_the_playlists_elsewhere_closes_their_menu_and_ends_a_rename() {
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 2);
        right(&mut a, p0);
    }
    assert!(a.popup_open());
    // Another component removes playlist 0: index 2 is no longer the one the menu was for.
    fake::with(|h| {
        h.pls.remove(0);
        h.pls_active = 0;
    });
    a.event(host::EV_PLAYLISTS, 0.0);
    assert!(!a.popup_open());
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    assert!(a.rename.is_some());
    // Items added to a playlist change no name: the edit goes on.
    fake::with(|h| h.pls[0].items += 5);
    a.event(host::EV_PLAYLISTS, 0.0);
    assert!(a.rename.is_some());
    fake::with(|h| h.pls[0].name = "Renamed".into());
    a.event(host::EV_PLAYLISTS, 0.0);
    assert!(a.rename.is_none());
}

#[test]
fn the_wheel_scrolls_a_strip_too_narrow_for_its_tabs_and_the_active_tab_is_brought_in() {
    let mut a = tabs_app(30);
    let s = strip(&a);
    let x0 = a.playlists.tab_rect(s, 0).x;
    a.wheel(s.cx() as i32, s.cy() as i32, -2.0);
    assert!(a.playlists.tab_rect(s, 0).x < x0, "scrolled on");
    a.wheel(s.cx() as i32, s.cy() as i32, 50.0);
    assert_eq!(a.playlists.tab_rect(s, 0).x, x0, "and back");
    // The last playlist made active elsewhere: its tab is scrolled into the strip.
    fake::with(|h| h.pls_active = 29);
    a.event(host::EV_PLAYLISTS, 0.0);
    let last = a.playlists.tab_rect(s, 29);
    assert!(
        last.x >= s.x && last.right() <= s.right() + 0.01,
        "{last:?} in {s:?}"
    );
}

#[test]
fn rows_dragged_onto_another_tab_are_copied_to_its_playlist() {
    let mut a = tabs_app(3);
    let r = a.playlist_rect().expect("rows");
    let from = ((r.x + 60.0) as i32, (r.y + ROW_H * 2.5) as i32);
    {
        let p0 = tab(&a, 2);
        drag(&mut a, from, p0);
    }
    assert_eq!(queued(&a), ["PlSelect(2)", "PlsSend(2)"]);
    run(&mut a);
    assert_eq!(fake::with(|h| h.pls[2].items), 31);
    // The active playlist's own tab is no target: nothing moves.
    a.pending.clear();
    {
        let p0 = tab(&a, 0);
        drag(&mut a, from, p0);
    }
    assert!(
        !queued(&a)
            .iter()
            .any(|q| q.starts_with("PlsSend") || q.starts_with("PlMove")),
        "{:?}",
        queued(&a)
    );
}

#[test]
fn a_row_drag_over_a_tab_lights_it_and_drops_the_rows_marker() {
    let mut a = tabs_app(3);
    let r = a.playlist_rect().expect("rows");
    let (fx, fy) = ((r.x + 60.0) as i32, (r.y + ROW_H * 2.5) as i32);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(fx, fy + 30, true);
    assert!(a.playlist.insert().is_some());
    let (tx, ty) = tab(&a, 1);
    a.mouse_move(tx, ty, true);
    assert_eq!(a.pls_view().drop, Some(1));
    assert_eq!(a.playlist.insert(), None, "no line in the rows");
    // A playlist locked against adds is no target.
    fake::with(|h| h.pls[2].locks = host::PLS_NO_ADD);
    a.event(host::EV_PLAYLISTS, 0.0);
    let (tx, ty) = tab(&a, 2);
    a.mouse_move(tx, ty, true);
    assert_eq!(a.pls_view().drop, None);
    // Escape forgets the target.
    a.mouse_move(tab(&a, 1).0, ty, true);
    a.key_down(0x1B, Mods::NONE);
    assert_eq!(a.pls_view().drop, None);
}

#[test]
fn layout_editing_ends_a_rename_and_a_moving_tab() {
    let mut a = tabs_app(3);
    {
        let p0 = tab(&a, 1);
        double(&mut a, p0);
    }
    a.enter_edit();
    assert!(a.rename.is_none());
    a.leave_edit();
    let (fx, fy) = tab(&a, 0);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(fx + 200, fy, true);
    assert!(a.pls_dragging());
    a.enter_edit();
    assert!(!a.pls_dragging());
    // While editing, the strip is not hovered.
    a.mouse_move(fx, fy, false);
    assert_eq!(a.pls_view().hover, None);
}

#[test]
fn a_lost_capture_drops_a_moving_tab() {
    let mut a = tabs_app(3);
    let (fx, fy) = tab(&a, 0);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(fx + 300, fy, true);
    a.cancel_drag();
    a.mouse_up(fx + 300, fy);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
}

// ---- the manager ----

#[test]
fn the_manager_lists_the_playlists_and_a_press_makes_one_active() {
    let mut a = manager_app(4);
    assert_eq!(
        a.pls_hit(row(&a, 3).0 as f32, row(&a, 3).1 as f32),
        Some(pltabs::PlsHit::Row(3))
    );
    {
        let p0 = row(&a, 3);
        click(&mut a, p0);
    }
    assert_eq!(queued(&a), ["PlsActivate(3)"]);
    run(&mut a);
    // A double click renames in the row.
    {
        let p0 = row(&a, 2);
        double(&mut a, p0);
    }
    assert_eq!(
        a.rename.as_ref().map(|r| (r.index, r.strip)),
        Some((2, false))
    );
    a.rename_cancel();
    // Below the rows: a new playlist.
    let v = list(&a);
    a.pending.clear();
    double(&mut a, ((v.x + 30.0) as i32, (v.bottom() - 10.0) as i32));
    assert_eq!(queued(&a), [format!("PlsCreate({})", usize::MAX)]);
}

#[test]
fn a_row_of_the_manager_dragged_moves_its_playlist() {
    let mut a = manager_app(4);
    let v = list(&a);
    let to = (row(&a, 0).0, (v.y + ROW_H * 3.7) as i32);
    {
        let p0 = row(&a, 0);
        drag(&mut a, p0, to);
    }
    assert_eq!(queued(&a), ["PlsMove(0, 4)"]);
    run(&mut a);
    assert_eq!(names(), ["List 1", "List 2", "List 3", "List 0"]);
}

#[test]
fn rows_dragged_onto_a_manager_row_are_copied_there() {
    let mut a = manager_app(3);
    let r = a.playlist_rect().expect("rows");
    let from = ((r.x + 60.0) as i32, (r.y + ROW_H * 2.5) as i32);
    {
        let p0 = row(&a, 1);
        drag(&mut a, from, p0);
    }
    assert_eq!(queued(&a), ["PlSelect(2)", "PlsSend(1)"]);
}

#[test]
fn the_wheel_scrolls_the_manager() {
    let mut a = tabs_app(80);
    let text = "(mdplay-layout 1 (split h 0.3 100 0.7 200 (slot playlists) (slot playlist)))";
    a.set_layout(Layout::parse(text).expect("a layout"));
    a.refresh();
    let v = list(&a);
    let y0 = a.playlists.row_rect(v, 0).y;
    a.wheel(v.cx() as i32, v.cy() as i32, -1.0);
    assert!(a.playlists.row_rect(v, 0).y < y0);
}

#[test]
fn the_manager_needs_the_strip_not() {
    // With the manager in the layout and one playlist, there is still no strip over the rows.
    let a = manager_app(1);
    assert_eq!(a.pls_strip_rect(), None);
    assert!(a.pls_list_rect().is_some());
}

#[test]
fn the_playlists_event_is_one_the_window_latches() {
    // A latched event is delivered with value 0; the playlists are read again for it.
    let mut a = tabs_app(2);
    fake::with(|h| h.pls[1].name = "Later".into());
    a.event(host::EV_PLAYLISTS, 0.0);
    assert_eq!(a.playlists.get(1).map(|p| p.name.as_str()), Some("Later"));
    // A track starting reads them too (the playing mark).
    fake::with(|h| h.pls_playing = 1);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.playlists.playing(), Some(1));
    fake::with(|h| h.pls_playing = -1);
    a.event(host::EV_STOP, 0.0);
    assert_eq!(a.playlists.playing(), None);
}

#[test]
fn alt_keeps_a_name_being_edited() {
    let mut a = tabs_app(3);
    let p = tab(&a, 1);
    double(&mut a, p);
    a.pending.clear();
    type_text(&mut a, "Alt");
    a.alt_tap();
    assert!(a.rename.is_none());
    assert_eq!(queued(&a), [r#"PlsRename(1, "Alt")"#]);
}

#[test]
fn a_moving_tab_holds_the_keyboard_and_the_right_button() {
    let mut a = tabs_app(3);
    let (fx, fy) = tab(&a, 0);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(fx + 200, fy, true);
    assert!(a.pls_dragging());
    assert!(a.char_in('i'), "no letter reaches type-to-find");
    assert!(a.alt_tap(), "no menu bar");
    assert!(a.key_down(0x28, Mods::NONE));
    a.right_down(fx, fy);
    a.right_up(fx, fy, false);
    assert!(!a.popup_open(), "no menu while it moves");
    assert!(a.pls_dragging(), "still moving");
}

#[test]
fn a_double_click_inside_the_tabs_menu_is_the_menus() {
    let mut a = tabs_app(3);
    let (x, y) = tab(&a, 0);
    right(&mut a, (x, y));
    a.paint();
    let s = strip(&a);
    // A point of the menu's first row that is over the strip too.
    let first = cascade_row(&a);
    let (px, py) = ((first.x + 10.0) as i32, (s.bottom() - 2.0) as i32);
    assert!(first.contains(px as f32, py as f32), "{first:?}");
    assert!(a.pls_hit(px as f32, py as f32).is_some());
    a.double_click(px, py);
    assert!(a.rename.is_none(), "nothing renamed under the menu");
    assert!(
        !queued(&a).iter().any(|q| q.starts_with("PlsCreate")),
        "{:?}",
        queued(&a)
    );
}

/// The open menu's top level, as it reads.
fn top_labels(a: &App) -> Vec<String> {
    a.ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .map(|m| m.items.iter().map(|i| i.label.clone()).collect())
        .unwrap_or_default()
}

/// The open menu's first row.
fn cascade_row(a: &App) -> Rect {
    a.ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("a menu")
        .row_rect(0)
}

#[test]
fn the_wheel_over_the_strip_scrolls_no_rows() {
    let mut a = tabs_app(3);
    fake::with(|h| {
        h.pl = (0..200).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 200];
    });
    a.event(host::EV_PLAYLIST, 0.0);
    let s = strip(&a);
    let before = a.playlist.scroll();
    a.wheel(s.cx() as i32, s.cy() as i32, -3.0);
    assert_eq!(a.playlist.scroll(), before);
}

#[test]
fn the_tabs_menu_stays_through_a_selection_change_and_gives_way_to_the_playlists_menu() {
    let mut a = tabs_app(3);
    let p = tab(&a, 1);
    right(&mut a, p);
    assert!(a.popup_open());
    // The rows' selection changing says nothing about the playlists.
    a.event(host::EV_SELECTION, 0.0);
    assert!(a.popup_open());
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(a.popup_open());
    // Two menus opened one after another are two menus, each with its entrance.
    let first = a.menu_key();
    a.close_context();
    right(&mut a, p);
    assert_ne!(a.menu_key(), first);
    // The playlist's own menu put in its place runs as the playlist's.
    fake::fake_menu();
    let (generation, rows) = host::ctx_build(false).expect("a menu");
    assert!(a.show_context_menu(generation, rows, 400.0, 300.0, false));
    assert!(a.pls_menu.is_none());
    a.choose_context(1);
    assert!(
        queued(&a).iter().any(|q| q.starts_with("CtxRun")),
        "{:?}",
        queued(&a)
    );
}

#[test]
fn a_tab_is_not_lit_under_the_pointer_while_the_layout_is_edited() {
    let mut a = tabs_app(3);
    a.enter_edit();
    let (x, y) = tab(&a, 1);
    a.mouse_move(x, y, false);
    assert_eq!(a.pls_hover, None);
    a.leave_edit();
    a.paint();
    let (x, y) = tab(&a, 1);
    a.mouse_move(x + 1, y, false);
    assert_eq!(a.pls_hover, Some(PlsHit::Tab(1)));
}

#[test]
fn an_alt_chord_or_f10_keeps_the_name_and_then_does_what_it_does_anywhere() {
    let alt = Mods {
        alt: true,
        ..Mods::NONE
    };
    // An Alt chord: the name typed is kept, and the key is left to foobar2000's shortcuts and
    // the system (the key down returns false), and its character opens no menu over a field.
    let mut a = tabs_app(3);
    let p = tab(&a, 1);
    double(&mut a, p);
    a.pending.clear();
    type_text(&mut a, "Tab");
    assert!(!a.key_down(0x46, alt));
    assert!(a.rename.is_none());
    assert_eq!(queued(&a), [r#"PlsRename(1, "Tab")"#]);
    // The chord's character after it: the menu bar has the keys, no field holds them.
    a.pending.clear();
    let p = tab(&a, 2);
    double(&mut a, p);
    a.pending.clear();
    a.alt_char('f');
    assert!(
        a.rename.is_none(),
        "the menu bar's character ended the edit"
    );
    // F10: the name is kept and the menu bar opens, as anywhere.
    a.close_context();
    a.close_menu();
    let p = tab(&a, 0);
    double(&mut a, p);
    a.pending.clear();
    type_text(&mut a, "Ten");
    assert!(a.key_down(0x79, Mods::NONE), "the menu bar took F10");
    assert!(a.rename.is_none());
    assert_eq!(
        queued(&a),
        [
            r#"PlsRename(0, "Ten")"#,
            "BarOpen { menu: 0, keyboard: true }"
        ]
    );
}

#[test]
fn the_tabs_menu_and_the_middle_click_survive_a_jitter_between_press_and_release() {
    let mut a = tabs_app(3);
    let (x, y) = tab(&a, 1);
    a.right_down(x, y);
    a.mouse_move(x + 1, y, false);
    a.right_up(x + 1, y, false);
    a.apply_actions();
    assert!(a.popup_open(), "the menu opened");
    a.close_context();
    a.pending.clear();
    a.middle_down(x, y);
    a.mouse_move(x + 1, y, false);
    a.middle_up(x + 1, y);
    assert_eq!(queued(&a), ["PlsRemove(1)"]);
}

#[test]
fn a_right_release_outside_the_window_leaves_no_press_behind() {
    let mut a = tabs_app(3);
    let (x, y) = tab(&a, 1);
    a.right_down(x, y);
    a.mouse_leave();
    assert!(a.pls_right.is_none());
    a.middle_down(x, y);
    a.mouse_leave();
    assert!(a.pls_middle.is_none());
    // A stale press is replaced by the next right press, wherever it is.
    a.pls_right = Some(PlsHit::Tab(1));
    let r = a.playlist_rect().expect("rows");
    a.right_down(r.cx() as i32, r.cy() as i32);
    assert!(a.pls_right.is_none());
}

#[test]
fn an_edit_of_the_list_forgets_a_held_right_or_middle_press() {
    let mut a = tabs_app(3);
    let (x, y) = tab(&a, 2);
    a.middle_down(x, y);
    a.right_down(x, y);
    assert!(a.pls_middle.is_some() && a.pls_right.is_some());
    fake::with(|h| {
        h.pls.remove(0);
    });
    a.event(host::EV_PLAYLISTS, 0.0);
    assert!(a.pls_middle.is_none() && a.pls_right.is_none());
}

#[test]
fn the_middle_button_removes_nothing_while_a_tab_moves() {
    let mut a = tabs_app(3);
    let (fx, fy) = tab(&a, 0);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(fx + 200, fy, true);
    assert!(a.pls_dragging());
    let (x, y) = tab(&a, 2);
    a.middle_down(x, y);
    a.middle_up(x, y);
    assert!(!queued(&a).iter().any(|q| q.starts_with("PlsRemove")));
}

#[test]
fn a_cut_tab_renamed_comes_into_the_strip_and_the_wheel_keeps_the_name() {
    let mut a = tabs_app(30);
    let s = strip(&a);
    // Scrolled so the first tab is cut by the left edge.
    a.playlists.scroll_strip(s, 20.0);
    assert!(a.playlists.tab_rect(s, 0).x < s.x);
    a.start_rename(0, true);
    assert!(a.playlists.tab_rect(s, 0).x >= s.x - 0.01, "revealed");
    let (at, within) = a.rename_rect().expect("a field");
    assert!(at.x >= within.x - 0.01 && at.right() <= within.right() + 0.01);
    type_text(&mut a, "Wheel");
    a.pending.clear();
    a.wheel(s.cx() as i32, s.cy() as i32, -1.0);
    assert!(a.rename.is_none());
    assert_eq!(queued(&a), [r#"PlsRename(0, "Wheel")"#]);
}

#[test]
fn rows_aimed_at_a_tab_do_not_scroll_the_view() {
    let mut a = tabs_app(3);
    fake::with(|h| {
        h.pl = (0..200).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 200];
    });
    a.event(host::EV_PLAYLIST, 0.0);
    a.paint();
    let r = a.playlist_rect().expect("rows");
    // Scrolled down, so the rows' top edge has somewhere to scroll to.
    a.wheel(r.cx() as i32, r.cy() as i32, -10.0);
    a.paint();
    assert!(a.playlist.scroll() > 0.0);
    let first = (0..200)
        .find(|&i| a.playlist.item_rect(r, i).is_some_and(|t| t.y > r.y + 40.0))
        .expect("an item on screen");
    let from = a.playlist.item_rect(r, first).expect("on screen");
    let (x, y) = ((from.x + 300.0) as i32, from.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x, y + 10, true);
    let (tx, ty) = tab(&a, 1);
    a.mouse_move(tx, ty, true);
    assert_eq!(a.pls_view().drop, Some(1));
    assert!(
        a.row_drag.as_ref().is_some_and(|d| d.stepped.is_none()),
        "no edge steps over a tab"
    );
}

#[test]
fn the_strip_going_on_its_own_event_reads_the_rows_it_uncovers() {
    let mut a = tabs_app(2);
    fake::with(|h| {
        h.pl = (0..200).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![true; 200];
    });
    a.event(host::EV_PLAYLIST, 0.0);
    a.paint();
    // The second playlist removed from foobar2000: only the playlists' event comes.
    fake::with(|h| {
        h.pls.truncate(1);
    });
    a.event(host::EV_PLAYLISTS, 0.0);
    assert!(!a.playlists.strip_shown());
    let r = a.playlist_rect().expect("rows");
    // A flat list: a row per item, the first at the top.
    assert_eq!(a.playlist.item_rect(r, 0).map(|t| t.y), Some(r.y));
    let (first, n) = crate::playlist::visible_rows(r, a.playlist.scroll());
    let shown: Vec<usize> = (first..first + n).collect();
    // Every row the view now has room for, under its column header (D-058).
    assert!(
        shown.len() as f32 >= (r.h / ROW_H).floor() && shown.len() >= 17,
        "{shown:?}"
    );
    for i in shown {
        assert!(a.playlist.is_selected(i), "item {i} was read");
    }
}

fn px(a: &App, x: f32, y: f32) -> [u8; 3] {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

#[test]
fn a_name_edited_on_a_tab_cut_by_the_strip_is_not_drawn_past_it() {
    let mut a = tabs_app(30);
    let s = strip(&a);
    // Scrolled so the second tab hangs past the strip's left edge.
    a.playlists.scroll_strip(s, 100.0);
    a.paint();
    let (x, y) = (s.x - 4.0, s.cy());
    let before = px(&a, x, y);
    a.start_rename(1, true);
    // Revealed by the start; scrolled back so the tab straddles the edge.
    a.playlists.scroll_strip(s, 50.0);
    let t = a.playlists.tab_rect(s, 1);
    assert!(
        t.x + 3.0 < x && t.right() > s.x + 10.0,
        "the field straddles the edge: {t:?}"
    );
    a.paint();
    assert_eq!(px(&a, x, y), before);
    // And a press there is not the field's: it keeps the name and goes on.
    a.pending.clear();
    type_text(&mut a, "Cut");
    a.mouse_down(x as i32, y as i32);
    assert!(a.rename.is_none());
}

#[test]
fn another_playlist_made_active_elsewhere_keeps_a_name_being_edited() {
    let mut a = tabs_app(3);
    let p = tab(&a, 1);
    double(&mut a, p);
    a.pending.clear();
    type_text(&mut a, "Kept");
    fake::with(|h| h.pls_active = 2);
    a.event(host::EV_PLAYLISTS, 0.0);
    assert!(a.rename.is_none());
    assert_eq!(queued(&a), [r#"PlsRename(1, "Kept")"#]);
}

#[test]
fn losing_the_focus_forgets_a_held_right_or_middle_press() {
    let mut a = tabs_app(3);
    let (x, y) = tab(&a, 1);
    a.right_down(x, y);
    a.middle_down(x, y);
    a.close_popups_on_deactivate();
    assert!(a.pls_right.is_none() && a.pls_middle.is_none());
}

#[test]
fn a_strip_that_comes_under_a_row_drag_is_aimed_at_where_the_pointer_is() {
    let mut a = tabs_app(1);
    fake::with(|h| {
        h.pl = (0..50).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 50];
    });
    a.event(host::EV_PLAYLIST, 0.0);
    a.paint();
    let r = a.playlist_rect().expect("rows");
    let from = a.playlist.item_rect(r, 5).expect("on screen");
    let (x, y) = ((from.x + 300.0) as i32, from.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x, y + 10, true);
    // To where the second tab will be: the element's top, over the column header (D-058), a
    // tab and a half in.
    let top = a.playlist_element_rect().expect("a playlist").y;
    let (tx, ty) = ((r.x + playlists::TAB_W * 1.5) as i32, (top + 6.0) as i32);
    a.mouse_move(tx, ty, true);
    assert!(a.row_dragging());
    // A second playlist made elsewhere: the strip comes under the pointer.
    assert!(host::pls_create(usize::MAX).is_some());
    fake::with(|h| h.pls_active = 0);
    a.event(host::EV_PLAYLISTS, 0.0);
    assert!(a.playlists.strip_shown());
    assert_eq!(a.pls_hit(tx as f32, ty as f32), Some(PlsHit::Tab(1)));
    assert_eq!(
        a.pls_view().drop,
        Some(1),
        "the tab under the pointer is lit"
    );
}

// ---- the strip over one playlist (D-132) ----

fn single_menu_checked(a: &App) -> Option<bool> {
    a.build_edit_menu(playlist::ELEMENT)
        .nodes
        .iter()
        .find(
            |n| matches!(n.kind, crate::ctxmenu::Entry::Command(id) if id == edit::CMD_SINGLE_TAB),
        )
        .map(|n| n.checked)
}

#[test]
fn the_layout_menu_shows_the_strip_over_one_playlist_saves_it_and_hides_it_again() {
    let mut a = tabs_app(1);
    a.paint();
    assert_eq!(
        a.pls_strip_rect(),
        None,
        "hidden over one playlist, as before"
    );
    assert_eq!(
        single_menu_checked(&a),
        Some(true),
        "the playlist pane's menu has it, on"
    );
    let rows = a.playlist_rect().expect("the rows");
    a.edit_command(playlist::ELEMENT, edit::CMD_SINGLE_TAB);
    let s = a
        .pls_strip_rect()
        .expect("the strip shows over the one playlist");
    assert!(
        a.playlist_rect().expect("the rows").y >= s.bottom(),
        "the rows move under it"
    );
    assert!(a.playlist_rect().expect("the rows").y > rows.y);
    assert_eq!(single_menu_checked(&a), Some(false));
    let saved = fake::with(|h| h.view.clone());
    assert!(
        !crate::playlist::view::View::parse(&saved).hide_single_tab,
        "{saved}"
    );
    // A new start reads it.
    let b = App::new(1.0, 1100, 700);
    assert!(!b.playlists.hides_single());
    a.edit_command(playlist::ELEMENT, edit::CMD_SINGLE_TAB);
    assert_eq!(a.pls_strip_rect(), None);
    assert_eq!(a.playlist_rect(), Some(rows));
}

#[test]
fn only_the_playlist_pane_offers_the_single_tab_choice() {
    let a = tabs_app(1);
    let menu = a.build_edit_menu(super::panes::ART_ELEMENT);
    assert!(!menu.nodes.iter().any(
        |n| matches!(n.kind, crate::ctxmenu::Entry::Command(id) if id == edit::CMD_SINGLE_TAB)
    ));
}

#[test]
fn rename_undo_and_redo_keep_the_initial_name_out_of_history() {
    let mut a = tabs_app(3);
    a.start_rename(1, true);
    assert!(!a.rename.as_ref().unwrap().field.can_undo());
    a.char_in('X');
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    a.key_down(0x5A, ctrl);
    assert_eq!(a.rename.as_ref().unwrap().field.text(), "List 1");
    assert!(!a.rename.as_ref().unwrap().field.can_undo());
    a.key_down(0x59, ctrl);
    assert_eq!(a.rename.as_ref().unwrap().field.text(), "X");
}

#[test]
fn undo_to_host_name_with_whitespace_does_not_queue_a_rename() {
    let mut a = tabs_app(3);
    fake::with(|h| h.pls[1].name = " List 1 ".into());
    a.event(host::EV_PLAYLISTS, 0.0);
    a.start_rename(1, true);
    a.char_in('X');
    a.key_down(
        0x5A,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    assert_eq!(a.rename.as_ref().unwrap().field.text(), " List 1 ");
    a.rename_commit();
    assert!(
        a.pending.is_empty(),
        "unchanged host name must not be trimmed"
    );
}
