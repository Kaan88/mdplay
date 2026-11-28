//! Tests of the tooltips (D-064) and of the toolbar menus closing on deactivation (D-062).

use super::tip::{MENU_TIP, TipKey};
use super::*;
use crate::host::fake;

/// The shared tooltip's wait, which the tests' app keeps (win.rs gives the system's).
const WAIT: u64 = mdshared_ui::anim::document::TIP_DELAY.as_millis() as u64;

fn app() -> App {
    fake::reset();
    App::new(1.0, 1100, 700)
}

fn px(a: &App, x: f32, y: f32) -> [u8; 3] {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

fn at(a: &mut App, x: f32, y: f32) {
    a.mouse_move(x as i32, y as i32, false);
}

/// The clock moves `ms` and the tooltip timer fires, as win.rs fires it at the deadline.
fn wait(a: &mut App, ms: u64) {
    a.moving.clock.advance_ms(ms);
    a.tip_due();
}

/// An app over a playlist of one track whose title is longer than its column.
fn long_cell_app() -> App {
    fake::reset();
    fake::with(|h| {
        h.pl = vec!["one".into()];
        let title = "A title much longer than the title column could ever show at this width";
        for (script, text) in crate::playlist::columns::SCRIPTS.iter().zip([
            "Artist - Album".to_string(),
            "1".to_string(),
            title.to_string(),
            "3:00".to_string(),
        ]) {
            h.pl_cols
                .entry(script.to_str().expect("ASCII").to_string())
                .or_default()
                .push(text);
        }
        h.pl_selected = vec![false];
        h.pl_focus = -1;
        h.pl_playing = -1;
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.paint();
    a
}

/// The title cell of the first row: its middle, and a point at its left end.
fn title_cell(a: &App) -> Rect {
    let r = a.playlist_rect().expect("the view");
    let spans = crate::playlist::columns::spans(&crate::playlist::columns::COLUMNS, r.x, r.w);
    let (x, w) = spans[3];
    let row = a.playlist.item_rect(r, 0).expect("the first row shows");
    Rect::new(x, row.y, w, row.h)
}

#[test]
fn a_toolbar_button_shows_its_name_after_the_wait_and_not_before() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Next as usize];
    at(&mut a, b.cx(), b.cy());
    assert!(a.tip_deadline().is_some(), "a tip waits");
    a.dirty = false;
    wait(&mut a, WAIT - 1);
    assert_eq!(a.tip_shown(), None, "not before the wait");
    assert!(!a.dirty, "and nothing is drawn for it");
    wait(&mut a, 1);
    assert_eq!(a.tip_shown(), Some("Next"));
    assert!(a.dirty, "the tip is drawn");
    assert_eq!(a.tip_deadline(), None, "a tip that shows arms nothing");
}

#[test]
fn each_icon_button_and_the_menu_button_say_what_they_are() {
    let mut a = app();
    let lay = a.geom();
    let mut seen = Vec::new();
    for item in [
        ToolItem::Stop,
        ToolItem::Play,
        ToolItem::Previous,
        ToolItem::Random,
    ] {
        let b = lay.buttons[item as usize];
        at(&mut a, 5.0, 690.0);
        at(&mut a, b.cx(), b.cy());
        wait(&mut a, WAIT);
        seen.push(a.tip_shown().map(str::to_string));
    }
    at(&mut a, 5.0, 690.0);
    at(&mut a, lay.menu.cx(), lay.menu.cy());
    wait(&mut a, WAIT);
    seen.push(a.tip_shown().map(str::to_string));
    let want = ["Stop", "Play/Pause", "Previous", "Random", MENU_TIP];
    assert_eq!(seen, want.map(|s| Some(s.to_string())));
}

#[test]
fn the_wait_starts_again_while_the_pointer_moves_on_the_button() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    wait(&mut a, WAIT - 100);
    at(&mut a, b.cx() + 2.0, b.cy());
    wait(&mut a, 150);
    assert_eq!(
        a.tip_shown(),
        None,
        "the wait counts from the pointer coming to rest"
    );
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some("Stop"));
}

#[test]
fn a_neighbour_shows_its_tip_at_once_and_leaving_the_buttons_hides_it() {
    let mut a = app();
    let lay = a.geom();
    let stop = lay.buttons[ToolItem::Stop as usize];
    let play = lay.buttons[ToolItem::Play as usize];
    at(&mut a, stop.cx(), stop.cy());
    wait(&mut a, WAIT);
    at(&mut a, play.cx(), play.cy());
    assert_eq!(a.tip_shown(), Some("Play/Pause"), "at once");
    a.dirty = false;
    at(&mut a, 5.0, 690.0);
    assert_eq!(a.tip_shown(), None);
    assert!(a.dirty, "the tip's pixels go");
    assert_eq!(a.tip_deadline(), None, "nothing waits over nothing");
}

#[test]
fn a_pointer_at_rest_over_nothing_with_a_tip_arms_no_timer() {
    let mut a = app();
    // The status bar, the seek bar's row, an empty playlist view: no tip anywhere.
    for y in [690.0, 300.0] {
        at(&mut a, 600.0, y);
        assert_eq!(a.tip_deadline(), None, "at y {y}");
    }
}

#[test]
fn a_press_hides_the_tip_and_the_pressed_button_shows_none_until_the_pointer_leaves() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    wait(&mut a, WAIT);
    assert!(a.tip_shown().is_some());
    a.mouse_down(b.cx() as i32, b.cy() as i32);
    assert_eq!(a.tip_shown(), None, "a press hides it");
    a.mouse_up(b.cx() as i32, b.cy() as i32);
    at(&mut a, b.cx() + 1.0, b.cy());
    assert_eq!(a.tip_deadline(), None, "none on the button just pressed");
    at(&mut a, 5.0, 690.0);
    at(&mut a, b.cx(), b.cy());
    assert!(a.tip_deadline().is_some(), "back again after leaving");
}

#[test]
fn a_key_the_wheel_leaving_the_window_and_deactivation_hide_the_tip() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Stop as usize];
    let show = |a: &mut App| {
        at(a, 5.0, 690.0);
        at(a, b.cx(), b.cy());
        wait(a, WAIT);
        assert!(a.tip_shown().is_some());
    };
    show(&mut a);
    a.key_down(0x41, Mods::NONE);
    assert_eq!(a.tip_shown(), None, "a key");
    show(&mut a);
    a.wheel(b.cx() as i32, b.cy() as i32, 1.0);
    assert_eq!(a.tip_shown(), None, "the wheel");
    show(&mut a);
    a.mouse_leave();
    assert_eq!(a.tip_shown(), None, "leaving");
    show(&mut a);
    a.close_popups_on_deactivate();
    assert_eq!(a.tip_shown(), None, "deactivation");
}

#[test]
fn an_open_menu_has_no_tips_under_it() {
    let mut a = app();
    let lay = a.geom();
    let (x, y) = (lay.menu.cx(), lay.menu.cy());
    a.mouse_move(x as i32, y as i32, false);
    a.mouse_down(x as i32, y as i32);
    a.mouse_up(x as i32, y as i32);
    assert!(a.menu.is_some());
    let b = lay.buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    assert_eq!(a.tip_deadline(), None);
}

#[test]
fn a_shown_tip_is_drawn_over_the_window_under_its_button() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Next as usize];
    at(&mut a, b.cx(), b.cy());
    a.paint();
    let below = (b.cx(), b.bottom() + 15.0);
    let before = px(&a, below.0, below.1);
    wait(&mut a, WAIT);
    a.paint();
    let after = px(&a, below.0, below.1);
    assert_ne!(
        before, after,
        "the bubble covers the place under the button"
    );
}

#[test]
fn a_playlist_tab_whose_name_is_cut_shows_it_whole_and_one_that_fits_has_none() {
    fake::reset();
    fake::fake_playlists(2);
    let long = "A playlist with a name far too long for its tab";
    fake::with(|h| h.pls[1].name = long.to_string());
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let strip = a.pls_strip_rect().expect("the strip");
    let short = a.playlists.tab_rect(strip, 0);
    at(&mut a, short.cx(), short.cy());
    assert_eq!(a.tip_deadline(), None, "List 0 fits");
    let cut = a.playlists.tab_rect(strip, 1);
    at(&mut a, cut.cx(), cut.cy());
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some(long));
}

#[test]
fn a_tab_stack_title_cut_by_a_narrow_stack_shows_whole() {
    let mut a = app();
    let text = "(mdplay-layout 1 (split h 0.15 100 0.85 200 \
        (tabs 0 (slot now-playing) (slot properties) (slot console)) (slot playlist)))";
    a.set_layout(Layout::parse(text).expect("a layout"));
    let solved = a.lay.solve(a.main_rect());
    let SolvedKind::Tabs { tabs, .. } = &solved.find(&[0]).expect("the stack").kind else {
        panic!("a tab stack");
    };
    let r = tabs[0];
    at(&mut a, r.cx(), r.cy());
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some("Now playing"));
    assert!(matches!(
        a.tip.shown().map(|o| &o.key),
        Some(TipKey::StackTab(p, 0)) if p == &[0]
    ));
}

#[test]
fn a_cell_its_column_cuts_shows_its_whole_text_and_one_that_fits_has_none() {
    let mut a = long_cell_app();
    let title = title_cell(&a);
    at(&mut a, title.cx(), title.cy());
    wait(&mut a, WAIT);
    assert_eq!(
        a.tip_shown(),
        Some("A title much longer than the title column could ever show at this width")
    );
    // The duration beside it fits: moving there hides the tip, and nothing waits.
    let r = a.playlist_rect().expect("the view");
    let spans = crate::playlist::columns::spans(&crate::playlist::columns::COLUMNS, r.x, r.w);
    let (dx, dw) = spans[4];
    at(&mut a, dx + dw / 2.0, title.cy());
    assert_eq!(a.tip_shown(), None);
    assert_eq!(a.tip_deadline(), None);
}

// ---- the toolbar's menus on deactivation (D-062) ----

#[test]
fn deactivation_closes_the_order_dropdown() {
    let mut a = app();
    let o = a.geom().order;
    a.mouse_move(o.cx() as i32, o.cy() as i32, false);
    a.mouse_down(o.cx() as i32, o.cy() as i32);
    a.mouse_up(o.cx() as i32, o.cy() as i32);
    assert!(a.menu.is_some(), "the dropdown opened");
    a.dirty = false;
    a.close_popups_on_deactivate();
    assert!(a.menu.is_none(), "it closed");
    assert!(a.dirty, "and its pixels go");
    assert!(a.pending.is_empty(), "nothing chosen");
}

#[test]
fn deactivation_closes_the_main_menu() {
    let mut a = app();
    let m = a.geom().menu;
    a.mouse_move(m.cx() as i32, m.cy() as i32, false);
    a.mouse_down(m.cx() as i32, m.cy() as i32);
    a.mouse_up(m.cx() as i32, m.cy() as i32);
    assert_eq!(a.menu_kind(), Some(MenuKind::Main));
    a.close_popups_on_deactivate();
    assert!(a.menu.is_none());
    assert!(!a.editing, "nothing chosen");
}
