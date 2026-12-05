//! The command palette's tests (D-038).

use super::*;
use crate::host::fake;

fn app() -> App {
    fake::reset();
    fake::fake_main_menus();
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.paint();
    a
}

fn queued(a: &App) -> Vec<String> {
    a.pending.iter().map(|x| format!("{x:?}")).collect()
}

fn run(a: &mut App) {
    a.apply_actions();
}

const CTRL_SHIFT: Mods = Mods {
    shift: true,
    ctrl: true,
    alt: false,
};

/// Opened by its key, as win.rs does when foobar2000's shortcuts left it alone.
fn opened() -> App {
    let mut a = app();
    assert!(a.key_unclaimed(0x50, CTRL_SHIFT));
    run(&mut a);
    assert!(a.palette_open());
    a.paint();
    a
}

/// Opened over a playlist of 40 rows, so a click that reached the playlist would select or play.
fn opened_over_rows() -> App {
    let mut a = app();
    fake::with(|h| {
        h.pl = (0..40).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 40];
    });
    a.event(host::EV_PLAYLIST, 0.0);
    a.paint();
    assert!(a.key_unclaimed(0x50, CTRL_SHIFT));
    run(&mut a);
    assert!(a.palette_open());
    a.paint();
    a
}

#[test]
fn a_keyboard_opened_palette_releases_the_scrollbar_hover() {
    let mut a = app();
    fake::with(|h| h.pl.resize(500, "Track".into()));
    a.event(host::EV_PLAYLIST, 0.0);
    let r = a.playlist_rect().unwrap();
    let (x, y) = ((r.right() - 4.0) as i32, (r.y + 6.0) as i32);
    a.mouse_move(x, y, false);
    assert!(a.playlist.scrollbar_hovered());
    assert!(a.key_unclaimed(0x50, CTRL_SHIFT));
    run(&mut a);
    assert!(a.palette_open());
    assert!(a.key_down(0x1b, Mods::NONE));
    assert!(!a.palette_open());
    assert!(
        !a.playlist.scrollbar_hovered(),
        "no pointer move since the palette took over"
    );
    a.mouse_move(x, y, false);
    assert!(
        a.playlist.scrollbar_hovered(),
        "the next move can hover again"
    );
}

fn labels(a: &App) -> Vec<String> {
    let p = &a.palette.as_ref().expect("open").palette;
    p.listed_ids()
        .into_iter()
        .filter_map(|id| p.label_of(id).map(String::from))
        .collect()
}

fn type_text(a: &mut App, s: &str) {
    for ch in s.chars() {
        assert!(a.char_in(ch));
    }
}

#[test]
fn a_command_is_named_by_its_menus_with_its_shortcut_and_separators_are_left_out() {
    let row = |kind, depth, enabled, label: &str| CtxRow {
        kind,
        depth,
        enabled,
        checked: false,
        radio: false,
        label: label.into(),
    };
    let rows = vec![
        row(CtxKind::Popup, 0, true, "File"),
        row(CtxKind::Command(0), 1, true, "Open...\tCtrl+O"),
        row(CtxKind::Separator, 1, true, ""),
        row(CtxKind::Popup, 1, true, "Recent"),
        row(CtxKind::Command(1), 2, false, "Morning.flac"),
        row(CtxKind::Command(2), 1, true, "Exit"),
        row(CtxKind::Popup, 0, true, "Edit"),
        row(CtxKind::Command(3), 1, true, "  Undo \t Ctrl+Z "),
        row(CtxKind::Command(4), 1, true, "\tCtrl+Q"),
    ];
    let e = entries(&rows);
    let got: Vec<(u32, &str, &str, bool)> = e
        .iter()
        .map(|e| (e.id, e.label.as_str(), e.hint.as_str(), e.enabled))
        .collect();
    assert_eq!(
        got,
        [
            (0, "File › Open...", "Ctrl+O", true),
            (1, "File › Recent › Morning.flac", "", false),
            (2, "File › Exit", "", true),
            (3, "Edit › Undo", "Ctrl+Z", true),
        ]
    );
}

#[test]
fn ctrl_shift_p_unclaimed_opens_every_main_menu_command() {
    let a = opened();
    let l = labels(&a);
    assert!(l.contains(&"File › Open...".to_string()), "{l:?}");
    assert!(l.contains(&"File › Recent › Evening songs.flac".to_string()));
    assert!(l.contains(&"Help › About".to_string()));
    assert_eq!(l.len(), 17, "every command of the six menus: {l:?}");
    assert!(
        fake::with(|h| h.calls.iter().any(|c| c == "mm_build_all 0")),
        "the reduced menus"
    );
}

#[test]
fn another_key_or_ctrl_p_alone_opens_nothing() {
    let mut a = app();
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    assert!(!a.key_unclaimed(0x50, ctrl));
    assert!(!a.key_unclaimed(0x51, CTRL_SHIFT));
    let all = Mods {
        alt: true,
        ..CTRL_SHIFT
    };
    assert!(!a.key_unclaimed(0x50, all));
    assert!(a.pending.is_empty());
}

#[test]
fn the_main_menus_item_opens_it() {
    let mut a = app();
    a.choose(Choice::Palette);
    run(&mut a);
    assert!(a.palette_open());
}

#[test]
fn typing_narrows_the_list_and_enter_runs_the_command_under_its_generation() {
    let mut a = opened();
    let generation = a.palette.as_ref().expect("open").generation;
    type_text(&mut a, "evening");
    assert_eq!(labels(&a), ["File › Recent › Evening songs.flac"]);
    a.pending.clear();
    assert!(a.key_down(0x0D, Mods::NONE));
    assert!(!a.palette_open());
    assert_eq!(
        queued(&a),
        [format!("CtxRun {{ generation: {generation}, id: 5 }}")]
    );
}

#[test]
fn escape_closes_it_and_releases_the_menus() {
    let mut a = opened();
    let generation = a.palette.as_ref().expect("open").generation;
    a.pending.clear();
    assert!(a.key_down(0x1B, Mods::NONE));
    assert!(!a.palette_open());
    assert_eq!(queued(&a), [format!("CtxClose({generation})")]);
}

#[test]
fn the_key_that_opened_it_closes_it() {
    let mut a = opened();
    assert!(a.key_down(0x50, CTRL_SHIFT));
    assert!(!a.palette_open());
}

#[test]
fn while_it_is_open_no_key_reaches_the_playlist_or_the_menu_bar() {
    let mut a = opened();
    a.pending.clear();
    // Down moves its selection, not the playlist's focus; a letter is the query's.
    assert!(a.key_down(0x28, Mods::NONE));
    assert!(a.char_in('q'));
    assert!(a.palette_open());
    assert!(
        !a.alt_tap(),
        "Alt is left to the system, as in the Look dialog"
    );
    assert!(!a.alt_char('f'));
    assert!(a.palette_open() && a.bar_menu.is_none());
    // Alt+F4 is the system's.
    let alt = Mods {
        alt: true,
        ..Mods::NONE
    };
    assert!(!a.key_down(0x73, alt));
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
}

#[test]
fn a_press_outside_its_card_closes_it_and_does_nothing_else() {
    let mut a = opened();
    a.pending.clear();
    let r = a.playlist_rect().expect("rows");
    // A point of the playlist the card leaves uncovered: its right edge, low down.
    let (x, y) = (r.right() - 4.0, r.bottom() - 4.0);
    assert!(!a.palette_covers(x, y));
    a.mouse_down(x as i32, y as i32);
    a.mouse_up(x as i32, y as i32);
    assert!(!a.palette_open());
    assert!(
        queued(&a).iter().all(|q| q.starts_with("CtxClose")),
        "{:?}",
        queued(&a)
    );
    // A right press outside closes it too, and opens no menu.
    let mut a = opened();
    a.right_down(x as i32, y as i32);
    a.right_up(x as i32, y as i32, false);
    assert!(!a.palette_open() && !a.popup_open());
}

#[test]
fn a_click_on_a_row_runs_it() {
    let mut a = opened();
    type_text(&mut a, "about");
    a.paint();
    let row = a.palette.as_ref().expect("open").palette.row_rect(0);
    a.pending.clear();
    let (x, y) = (row.cx() as i32, row.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert!(!a.palette_open());
    assert!(
        queued(&a).iter().any(|q| q.ends_with("id: 16 }")),
        "{:?}",
        queued(&a)
    );
}

#[test]
fn losing_the_focus_closes_it() {
    let mut a = opened();
    a.close_popups_on_deactivate();
    assert!(!a.palette_open());
}

#[test]
fn it_does_not_open_while_the_layout_is_edited() {
    let mut a = app();
    a.enter_edit();
    a.pending.clear();
    a.choose(Choice::Palette);
    assert!(!a.pending.iter().any(|x| matches!(x, Action::PaletteOpen)));
}

#[test]
fn it_does_not_open_over_the_look_dialog_and_keeps_a_name_being_edited() {
    let mut a = app();
    a.open_look();
    a.pending.clear();
    a.open_palette();
    assert!(a.pending.is_empty(), "not over the Look dialog");
    let mut a = app();
    fake::fake_playlists(3);
    a.event(host::EV_PLAYLISTS, 0.0);
    a.paint();
    a.start_rename(1, true);
    for ch in "Kept".chars() {
        a.char_in(ch);
    }
    a.pending.clear();
    a.open_palette();
    assert!(a.rename.is_none());
    assert_eq!(
        queued(&a),
        [r#"PlsRename(1, "Kept")"#.to_string(), "PaletteOpen".into()]
    );
}

#[test]
fn a_menu_with_no_command_shows_no_palette() {
    let mut a = app();
    assert!(!a.show_palette(9, Vec::new()));
    assert!(!a.palette_open());
}

#[test]
fn the_wheel_scrolls_its_list_not_the_playlist() {
    let mut a = app();
    fake::with(|h| {
        h.pl = (0..200).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 200];
    });
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(a.key_unclaimed(0x50, CTRL_SHIFT));
    run(&mut a);
    a.paint();
    let before = a.playlist.scroll();
    let r = a.playlist_rect().expect("rows");
    a.wheel(r.cx() as i32, r.cy() as i32, -3.0);
    assert_eq!(a.playlist.scroll(), before);
    assert!(a.palette_open());
}

#[test]
fn over_an_open_menu_the_key_closes_it_and_opens_the_palette() {
    let mut a = app();
    // The ☰ menu, opened by a click on its button.
    let m = a.geom().menu;
    let (x, y) = (m.cx() as i32, m.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert_eq!(a.menu_kind(), Some(MenuKind::Main));
    a.pending.clear();
    // As win.rs has it: the popup first (it closes on a key it has no use for), then the rest.
    assert!(!a.key_down(0x50, CTRL_SHIFT));
    assert!(a.menu.is_none());
    assert!(a.key_unclaimed(0x50, CTRL_SHIFT));
    run(&mut a);
    assert!(a.palette_open());
}

#[test]
fn the_menu_key_opens_no_playlist_menu_over_it() {
    let mut a = app();
    fake::with(|h| {
        h.pl = (0..5).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 5];
        h.pl_focus = 0;
    });
    a.event(host::EV_PLAYLIST, 0.0);
    a.playlist_keys = true;
    a.paint();
    assert!(a.key_unclaimed(0x50, CTRL_SHIFT));
    run(&mut a);
    assert!(a.palette_open());
    a.pending.clear();
    a.context_key(false);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
    // Closed, the same key opens the playlist's menu.
    a.key_down(0x1B, Mods::NONE);
    a.pending.clear();
    a.context_key(false);
    assert!(
        a.pending
            .iter()
            .any(|x| matches!(x, Action::CtxOpen { .. })),
        "{:?}",
        queued(&a)
    );
}

#[test]
fn the_pointer_over_a_row_selects_it() {
    let mut a = opened();
    let row = a.palette.as_ref().expect("open").palette.row_rect(2);
    a.mouse_move(row.cx() as i32, row.cy() as i32, false);
    let p = &a.palette.as_ref().expect("open").palette;
    assert_eq!(p.selected_index(), Some(2));
}

#[test]
fn a_right_release_while_it_is_open_opens_no_menu() {
    let mut a = app();
    fake::fake_playlists(3);
    a.event(host::EV_PLAYLISTS, 0.0);
    a.paint();
    let s = a.pls_strip_rect().expect("the strip shows");
    let t = a.playlists.tab_rect(s, 1);
    let (x, y) = (t.cx() as i32, t.cy() as i32);
    // The right button pressed on a tab, the palette opened by its key before the release.
    a.right_down(x, y);
    assert!(a.key_unclaimed(0x50, CTRL_SHIFT));
    run(&mut a);
    assert!(a.palette_open());
    a.pending.clear();
    a.right_up(x, y, false);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
    assert!(a.palette_open() && a.pls_menu.is_none());
}

#[test]
fn an_alt_chord_it_has_no_name_for_is_left_to_the_system() {
    let mut a = opened();
    let alt = Mods {
        alt: true,
        ..Mods::NONE
    };
    // VK_OEM_1, a key the palette has no name for.
    assert!(!a.key_down(0xBA, alt));
    assert!(a.key_down(0xBA, Mods::NONE), "without Alt it is held");
    assert!(a.palette_open());
}

#[test]
fn a_double_click_on_a_row_runs_the_command_once_and_nothing_under_it() {
    let mut a = opened_over_rows();
    type_text(&mut a, "about");
    a.paint();
    let row = a.palette.as_ref().expect("open").palette.row_rect(0);
    let (x, y) = (row.cx() as i32, row.cy() as i32);
    let r = a.playlist_rect().expect("rows");
    assert!(
        a.playlist.row_at(r, x as f32, y as f32).is_some(),
        "a row under it"
    );
    a.pending.clear();
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    // The second press of the double click comes as WM_LBUTTONDBLCLK, then its release.
    a.double_click(x, y);
    a.mouse_up(x, y);
    assert_eq!(queued(&a), ["CtxRun { generation: 1, id: 16 }".to_string()]);
}

#[test]
fn a_double_click_outside_its_card_only_closes_it() {
    let mut a = opened_over_rows();
    type_text(&mut a, "about");
    a.paint();
    let r = a.playlist_rect().expect("rows");
    // A row of the playlist below the short card.
    let (x, y) = ((r.right() - 20.0) as i32, (r.bottom() - 30.0) as i32);
    assert!(!a.palette_covers(x as f32, y as f32));
    assert!(
        a.playlist.row_at(r, x as f32, y as f32).is_some(),
        "a row there"
    );
    a.pending.clear();
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.double_click(x, y);
    a.mouse_up(x, y);
    assert!(!a.palette_open());
    assert!(
        queued(&a).iter().all(|q| q.starts_with("CtxClose")),
        "{:?}",
        queued(&a)
    );
    // The next press is the window's again.
    a.mouse_down(x, y);
    assert!(!a.closing_click);
}

#[test]
fn a_checked_command_shows_its_check_and_an_unnamed_menu_is_no_step() {
    let row = |kind, depth, checked, label: &str| CtxRow {
        kind,
        depth,
        enabled: true,
        checked,
        radio: false,
        label: label.into(),
    };
    let rows = vec![
        row(CtxKind::Popup, 0, false, "View"),
        row(CtxKind::Command(0), 1, true, "Always on top"),
        row(CtxKind::Command(1), 1, true, "Status bar\tCtrl+B"),
        row(CtxKind::Popup, 1, false, ""),
        row(CtxKind::Command(2), 2, false, "Inside"),
    ];
    let got: Vec<(String, String)> = entries(&rows)
        .into_iter()
        .map(|e| (e.label, e.hint))
        .collect();
    assert_eq!(
        got,
        [
            ("View › Always on top".to_string(), CHECK.to_string()),
            ("View › Status bar".to_string(), format!("{CHECK}  Ctrl+B")),
            ("View › Inside".to_string(), String::new()),
        ]
    );
}

#[test]
fn files_dropped_while_it_is_open_are_not_added() {
    let mut a = opened();
    a.pending.clear();
    let r = a.playlist_rect().expect("rows");
    let (x, y) = ((r.right() - 4.0) as i32, (r.bottom() - 4.0) as i32);
    assert!(!a.files_dropped(vec!["C:/x.flac".into()], x, y));
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
}

#[test]
fn a_middle_press_outside_its_card_closes_it_and_inside_does_nothing() {
    let mut a = opened();
    let row = a.palette.as_ref().expect("open").palette.row_rect(0);
    a.middle_down(row.cx() as i32, row.cy() as i32);
    assert!(a.palette_open());
    let r = a.playlist_rect().expect("rows");
    a.middle_down((r.right() - 4.0) as i32, (r.bottom() - 4.0) as i32);
    assert!(!a.palette_open());
    assert!(a.pls_middle.is_none());
}

#[test]
fn a_right_press_from_before_it_opened_is_forgotten_by_the_one_that_closes_it() {
    let mut a = app();
    fake::fake_playlists(3);
    a.event(host::EV_PLAYLISTS, 0.0);
    a.paint();
    let s = a.pls_strip_rect().expect("the strip shows");
    let t = a.playlists.tab_rect(s, 1);
    let (tx, ty) = (t.cx() as i32, t.cy() as i32);
    a.right_down(tx, ty);
    assert!(a.key_unclaimed(0x50, CTRL_SHIFT));
    run(&mut a);
    a.right_up(tx, ty, false);
    // A right press outside the card closes it; its release on the same tab opens nothing.
    let r = a.playlist_rect().expect("rows");
    a.right_down((r.right() - 4.0) as i32, (r.bottom() - 4.0) as i32);
    assert!(!a.palette_open());
    a.pending.clear();
    a.right_up(tx, ty, false);
    assert!(!a.popup_open() && a.pls_menu.is_none(), "{:?}", queued(&a));
}

#[test]
fn a_second_request_while_it_is_open_builds_nothing() {
    let mut a = opened();
    let generation = a.palette.as_ref().expect("open").generation;
    fake::with(|h| h.calls.clear());
    a.pending.push(Action::PaletteOpen);
    run(&mut a);
    assert!(fake::with(|h| h.calls.is_empty()), "no build, no close");
    assert_eq!(a.palette.as_ref().expect("open").generation, generation);
}

// ---- the query box on the shared pointer route ----

/// The query box as last laid out: its left and right ends inside the frame, and its middle
/// line, in client pixels at scale 1.
fn query_box(a: &App) -> (i32, i32, i32) {
    let f = a.palette.as_ref().expect("open").palette.field_rect();
    ((f.x + 2.0) as i32, (f.right() - 2.0) as i32, f.cy() as i32)
}

fn query(a: &App) -> String {
    a.palette
        .as_ref()
        .expect("open")
        .palette
        .query()
        .to_string()
}

fn edit_menu_open(a: &App) -> bool {
    a.palette.as_ref().expect("open").palette.edit_menu_open()
}

#[test]
fn a_triple_click_in_the_query_box_selects_all_of_it() {
    let mut a = opened();
    type_text(&mut a, "play next");
    a.paint();
    let (_, right, y) = query_box(&a);
    let x = right - 20;
    // Windows' order: down, up, the double-click message, up, the third down, up.
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    type_text(&mut a, "x");
    assert_eq!(query(&a), "x", "the third click selected the whole query");
    assert!(a.palette_open());
}

#[test]
fn a_press_held_in_the_query_box_is_let_go_when_the_press_is_lost() {
    let mut a = opened();
    type_text(&mut a, "abcdef");
    a.paint();
    let (left, right, y) = query_box(&a);
    // A press in the box's padding goes to the start of the text; the drag selects to the end.
    a.mouse_down(left, y);
    a.mouse_move(right, y, true);
    // The button-up was missed: the next move comes without it. The drag ends where it was, so
    // the move back to the start does not take the selection with it.
    a.mouse_move(left, y, false);
    type_text(&mut a, "x");
    assert_eq!(query(&a), "x", "the selection the drag made was kept");
}

#[test]
fn the_query_uses_an_ibeam_only_over_the_box_and_while_dragging() {
    let mut a = opened();
    let field = a.palette.as_ref().unwrap().palette.field_rect();
    let (x, y) = (field.cx() as i32, field.cy() as i32);
    a.mouse_move(x, y, false);
    assert_eq!(a.cursor(), Cursor::Text);
    a.mouse_move(4, 4, false);
    assert_eq!(a.cursor(), Cursor::Arrow);
    a.mouse_down(x, y);
    a.mouse_move(4, 4, true);
    assert_eq!(a.cursor(), Cursor::Text);
    a.mouse_up(4, 4);
    assert_eq!(a.cursor(), Cursor::Arrow);
}

#[test]
fn a_lost_capture_lets_go_of_the_palettes_scrollbar_thumb() {
    for lose in [App::cancel_drag, App::text_focus_lost] {
        let mut a = app();
        let rows = (0..150)
            .map(|id| CtxRow {
                kind: CtxKind::Command(id),
                depth: 0,
                checked: false,
                radio: false,
                enabled: true,
                label: format!("Command {id}"),
            })
            .collect();
        assert!(a.show_palette(1, rows));
        a.paint();
        let list = a.palette.as_ref().unwrap().palette.list_rect();
        let (x, y) = ((list.right() - 6.0) as i32, (list.y + 6.0) as i32);
        a.mouse_down(x, y);
        a.mouse_move(x, y + 60, true);
        let held = a.palette.as_ref().unwrap().palette.scroll();
        assert!(held > 0.0, "the thumb is held: the list scrolled");
        lose(&mut a);
        // Say the button is still down so this move can't mask a missed cancellation.
        a.mouse_move(x, y + 200, true);
        a.mouse_move(x, y + 220, false);
        assert_eq!(a.palette.as_ref().unwrap().palette.scroll(), held);
        assert!(a.pending.is_empty(), "no command was chosen");
    }
}

#[test]
fn the_query_caret_blinks_at_the_configured_rate_and_typing_restarts_it() {
    use mdshared_ui::anim::Clock;
    use std::time::Duration;
    let mut a = opened();
    let half = Duration::from_millis(530);
    a.caret_period_for_test(Some(half));
    a.paint();
    let on = a.bitmap().pixels.clone();
    assert_eq!(a.next_frame(), Some(a.moving.clock.now() + half));
    a.moving.clock.advance_ms(300);
    a.frame_due();
    assert!(!a.dirty, "no frames between blink edges");
    a.moving.clock.advance_ms(230);
    a.frame_due();
    assert!(a.dirty);
    a.paint();
    assert_ne!(a.bitmap().pixels, on, "the query draws the off phase");
    a.char_in('p');
    a.paint();
    assert_eq!(a.caret_next(), Some(a.moving.clock.now() + half));
    let typed = a.bitmap().pixels.clone();
    a.caret_period_for_test(None);
    a.paint();
    assert_eq!(a.bitmap().pixels, typed, "typing turned the caret on");
    assert_eq!(a.next_frame(), None, "the system can disable blinking");
    a.caret_period_for_test(Some(half));
    a.paint();
    assert!(a.caret_next().is_some());
    a.key_down(0x1B, Mods::NONE);
    assert_eq!(a.next_frame(), None);
}

#[test]
fn the_query_edit_menu_uses_a_fixed_clipboard_fixture() {
    use mdshared_ui::platform::set_clipboard_text;
    let mut a = opened();
    let (_, right, y) = query_box(&a);
    crate::test_clipboard::clear();
    let probes = crate::test_clipboard::probes();
    a.right_down(right - 20, y);
    assert_eq!(crate::test_clipboard::probes(), probes + 1);
    a.key_down(0x24, Mods::NONE); // No enabled row when query and clipboard are empty.
    a.key_down(0x0D, Mods::NONE);
    assert!(edit_menu_open(&a));
    assert!(set_clipboard_text("play"));
    a.right_down(right - 20, y);
    a.key_down(0x24, Mods::NONE); // Paste is now the only enabled row.
    a.key_down(0x0D, Mods::NONE);
    assert_eq!(query(&a), "play");
    assert!(!edit_menu_open(&a));
    crate::test_clipboard::clear();
}

#[test]
fn a_right_press_on_the_query_box_opens_its_edit_menu_and_escape_closes_only_the_menu() {
    let mut a = opened();
    type_text(&mut a, "play");
    a.paint();
    let (_, right, y) = query_box(&a);
    let x = right - 20;
    a.right_down(x, y);
    a.right_up(x, y, false);
    assert!(
        edit_menu_open(&a),
        "the box's Cut, Copy, Paste and Select all"
    );
    a.paint();
    // A move over it with no button held leaves it open.
    a.mouse_move(x + 6, y + 6, false);
    assert!(edit_menu_open(&a), "a plain move keeps the menu");
    // Escape is the menu's: the palette stays, with its query.
    assert!(a.key_down(0x1B, Mods::NONE));
    assert!(!edit_menu_open(&a), "Escape closed the menu");
    assert!(a.palette_open(), "and not the palette");
    assert_eq!(query(&a), "play");
    // A middle press on the card closes it too, and nothing else.
    a.right_down(x, y);
    a.right_up(x, y, false);
    assert!(edit_menu_open(&a));
    a.middle_down(x, y);
    assert!(
        !edit_menu_open(&a),
        "a press of another button closed the menu"
    );
    assert!(a.palette_open());
    // A right press elsewhere on the card opens no menu.
    let row = a.palette.as_ref().expect("open").palette.row_rect(0);
    a.right_down(row.cx() as i32, row.cy() as i32);
    assert!(!edit_menu_open(&a) && a.palette_open());
}

#[test]
fn a_drag_held_past_the_query_boxs_end_asks_for_frames_only_while_held() {
    let mut a = opened();
    type_text(&mut a, &"a long command name ".repeat(6));
    a.paint();
    assert_eq!(
        a.next_frame(),
        None,
        "an open palette at rest asks for no frame"
    );
    let (left, _, y) = query_box(&a);
    // The caret is at the end, the text scrolled to show it; a press near the box's left end
    // held out past it scrolls the text back, a step per frame.
    a.mouse_down(left + 20, y);
    a.mouse_move(left - 60, y, true);
    a.paint();
    let due = a.next_frame().expect("a frame for the next step");
    assert_eq!(Some(due), a.palette_next());
    a.moving.clock.advance_ms(200);
    a.frame_due();
    assert!(a.dirty, "the step scrolled the text");
    a.mouse_up(left - 60, y);
    a.paint();
    assert_eq!(a.next_frame(), None, "let go, nothing waits");
}
