//! Tests of the menu bar in the window: where it goes, how the pointer and the keyboard open its
//! menus, and what a command and a click elsewhere leave. Over the fake host's six main menus.

use super::*;
use crate::host::fake;
use crate::theme::MenuBar;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_F5: u32 = 0x74;

/// A stopped app at 1100x700 with foobar2000's six main menus, the bar at `place`, painted once
/// as the window is before any input. Under Windows' title bar, where the bar's own row is its
/// own (the title bar mdplay draws holds it instead: `caption_tests`).
fn bar_app(place: MenuBar) -> App {
    fake::reset();
    fake::fake_main_menus();
    let mut a = App::new(1.0, 1100, 700);
    a.look.menubar = place;
    a.look.titlebar = crate::theme::TitleBar::Windows;
    a.apply_look();
    // The frame the window is told to take is the setup's, not the test's.
    a.pending.retain(|x| !matches!(x, Action::Frame(_)));
    a.paint();
    a
}

fn actions(a: &mut App) -> Vec<String> {
    std::mem::take(&mut a.pending)
        .iter()
        .map(|x| format!("{x:?}"))
        .collect()
}

fn calls() -> Vec<String> {
    fake::with(|h| std::mem::take(&mut h.calls))
}

fn click(a: &mut App, x: f32, y: f32) {
    a.mouse_move(x as i32, y as i32, false);
    a.mouse_down(x as i32, y as i32);
    a.mouse_up(x as i32, y as i32);
}

fn title(a: &App, i: usize) -> Rect {
    a.title_rects()[i]
}

/// Builds and shows the menu a queued `BarOpen` asks for, as win.rs would, and places it.
fn run(a: &mut App) {
    a.apply_actions();
    a.paint();
}

/// Opens title `i`'s menu with a press on it.
fn open_title(a: &mut App, i: usize) {
    let r = title(a, i);
    click(a, r.cx(), r.cy());
    run(a);
    assert_eq!(a.bar_menu, Some(i), "title {i}'s menu is open");
}

#[test]
fn starting_measures_no_title_and_the_first_paint_and_a_new_scale_do() {
    fake::reset();
    fake::fake_main_menus();
    let mut a = App::new(1.0, 1100, 700);
    a.look.menubar = MenuBar::Toolbar;
    a.apply_look();
    assert!(
        a.bar.needs_measure(),
        "ui_init loads no font for the titles"
    );
    a.paint();
    assert!(!a.bar.needs_measure(), "the first paint measures them");
    // A new scale measures them at once: the toolbar's buttons, placed after the titles, are
    // where the next paint leaves them, so a press before it lands where it is drawn.
    a.resize(1650, 1050, 1.5);
    assert!(!a.bar.needs_measure(), "a new scale measures them again");
    let before = a.geom().buttons[0];
    a.paint();
    assert_eq!(a.geom().buttons[0], before);
    assert!(before.x > 14.0 + 6.0 * 20.0, "after six measured titles");
}

#[test]
fn hidden_the_bar_takes_no_room_until_alt_and_goes_with_the_next_alt() {
    let mut a = bar_app(MenuBar::Hidden);
    assert_eq!(a.main_rect().y, TOOL_H + SEEK_H);
    assert!(a.title_rects().is_empty());
    assert!(a.alt_tap());
    assert_eq!(a.bar.focus, Some(0), "the keyboard is on File");
    assert_eq!(
        a.main_rect().y,
        menubar::ROW_H + TOOL_H + SEEK_H,
        "its row shows"
    );
    assert_eq!(a.title_rects().len(), 6);
    assert!(a.alt_tap());
    assert_eq!(a.bar.focus, None);
    assert_eq!(a.main_rect().y, TOOL_H + SEEK_H, "and goes");
}

#[test]
fn on_its_own_row_the_bar_moves_the_toolbar_and_the_panes_down() {
    let a = bar_app(MenuBar::Row);
    let lay = a.geom();
    let plain = layout(1100.0, 700.0);
    assert_eq!(lay.tool.y, menubar::ROW_H);
    assert_eq!(lay.buttons[0].y, plain.buttons[0].y + menubar::ROW_H);
    assert_eq!(lay.order.y, plain.order.y + menubar::ROW_H);
    assert_eq!(lay.seek.y, plain.seek.y + menubar::ROW_H);
    assert_eq!(a.main_rect().y, plain.main.y + menubar::ROW_H);
    assert_eq!(
        a.main_rect().bottom(),
        plain.main.bottom(),
        "the status bar stays"
    );
    assert_eq!(a.title_rects()[0].y, 0.0);
}

#[test]
fn in_the_toolbar_the_titles_come_before_the_buttons() {
    let a = bar_app(MenuBar::Toolbar);
    let lay = a.geom();
    let plain = layout(1100.0, 700.0);
    let titles = a.title_rects();
    assert_eq!(titles.len(), 6);
    let rule = a
        .bar
        .rule(MenuBar::Toolbar, lay.tool.y, lay.tool.h)
        .expect("a rule");
    assert!(titles[5].right() < rule.x && rule.right() < lay.buttons[0].x);
    assert_eq!(lay.buttons[0].y, plain.buttons[0].y, "on the toolbar's row");
    assert_eq!(a.main_rect().y, plain.main.y, "no row of its own");
    assert_eq!(lay.menu, plain.menu, "the menu button stays at the right");
}

#[test]
fn a_press_on_a_title_opens_its_menu_flush_under_it() {
    let mut a = bar_app(MenuBar::Row);
    calls();
    let r = title(&a, 1);
    a.mouse_down(r.cx() as i32, r.cy() as i32);
    assert_eq!(
        actions(&mut a),
        vec!["BarOpen { menu: 1, keyboard: false }"],
        "on the press, as a menu bar does"
    );
    a.mouse_up(r.cx() as i32, r.cy() as i32);
    open_title(&mut a, 1);
    assert!(calls().iter().any(|c| c == "mm_build 1 0"), "Edit, reduced");
    let m = a.ctx.as_ref().expect("open").menu(0).expect("level").rect();
    assert_eq!((m.x, m.y), (r.x, r.bottom()), "joined to its title");
}

#[test]
fn a_press_on_the_open_title_closes_it_and_on_another_opens_that_one() {
    let mut a = bar_app(MenuBar::Row);
    open_title(&mut a, 0);
    let generation = a.ctx_gen;
    let r = title(&a, 0);
    a.mouse_down(r.cx() as i32, r.cy() as i32);
    assert!(a.ctx.is_none() && a.bar_menu.is_none());
    assert_eq!(actions(&mut a), vec![format!("CtxClose({generation})")]);
    a.mouse_up(r.cx() as i32, r.cy() as i32);
    open_title(&mut a, 0);
    let generation = a.ctx_gen;
    let r = title(&a, 2);
    a.mouse_down(r.cx() as i32, r.cy() as i32);
    assert_eq!(
        actions(&mut a),
        vec![
            format!("CtxClose({generation})"),
            "BarOpen { menu: 2, keyboard: false }".into()
        ]
    );
}

#[test]
fn pointing_at_another_title_while_a_menu_is_open_opens_that_one() {
    let mut a = bar_app(MenuBar::Row);
    open_title(&mut a, 0);
    let generation = a.ctx_gen;
    // Along its own title nothing changes.
    let r = title(&a, 0);
    a.mouse_move(r.x as i32 + 2, r.cy() as i32, false);
    assert!(actions(&mut a).is_empty());
    let r = title(&a, 3);
    a.mouse_move(r.cx() as i32, r.cy() as i32, false);
    assert_eq!(
        actions(&mut a),
        vec![
            format!("CtxClose({generation})"),
            "BarOpen { menu: 3, keyboard: false }".into()
        ]
    );
}

#[test]
fn left_and_right_go_round_the_menus_and_right_still_opens_a_submenu() {
    let mut a = bar_app(MenuBar::Row);
    assert!(a.key_down(bar::VK_F10, Mods::NONE));
    assert_eq!(a.pending.len(), 1);
    run(&mut a);
    assert_eq!(a.bar_menu, Some(0), "F10: File");
    assert!(a.key_down(VK_LEFT, Mods::NONE));
    run(&mut a);
    assert_eq!(a.bar_menu, Some(5), "from File round to Help");
    assert!(a.key_down(VK_RIGHT, Mods::NONE));
    run(&mut a);
    assert_eq!(a.bar_menu, Some(0), "and back");
    // File: Open..., Open audio CD..., Add files..., Add folder..., Recent (a submenu).
    for _ in 0..4 {
        a.key_down(VK_DOWN, Mods::NONE);
    }
    assert!(a.key_down(VK_RIGHT, Mods::NONE));
    assert!(
        !actions(&mut a).iter().any(|x| x.starts_with("BarOpen")),
        "no other menu"
    );
    assert_eq!(a.ctx.as_ref().map(|c| c.levels()), Some(2), "Recent opened");
    // In the submenu, Left closes it rather than going to Help.
    assert!(a.key_down(VK_LEFT, Mods::NONE));
    assert!(actions(&mut a).is_empty());
    assert_eq!(a.ctx.as_ref().map(|c| c.levels()), Some(1));
}

#[test]
fn a_command_runs_and_a_bar_alt_showed_goes_with_its_menu() {
    let mut a = bar_app(MenuBar::Hidden);
    assert!(a.alt_tap());
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    run(&mut a);
    assert_eq!(a.bar_menu, Some(0));
    let generation = a.ctx_gen;
    calls();
    assert!(a.key_down(VK_RETURN, Mods::NONE), "Open... is lit");
    assert!(a.ctx.is_none() && a.bar_menu.is_none());
    assert!(!a.bar.shown);
    assert_eq!(a.main_rect().y, TOOL_H + SEEK_H, "the row went");
    a.apply_actions();
    assert!(calls().contains(&format!("ctx_run {generation} 0")));
}

#[test]
fn escape_closes_a_menu_and_a_hidden_bar_with_it() {
    let mut a = bar_app(MenuBar::Hidden);
    assert!(a.alt_char('e'));
    run(&mut a);
    assert_eq!(a.bar_menu, Some(1));
    assert_eq!(
        a.main_rect().y,
        menubar::ROW_H + TOOL_H + SEEK_H,
        "shown with its menu"
    );
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.ctx.is_none() && a.bar_menu.is_none());
    assert_eq!(a.main_rect().y, TOOL_H + SEEK_H);
}

#[test]
fn alt_with_a_titles_letter_opens_it_and_any_other_is_the_systems() {
    let mut a = bar_app(MenuBar::Hidden);
    assert!(a.alt_char('v'));
    assert_eq!(actions(&mut a), vec!["BarOpen { menu: 2, keyboard: true }"]);
    assert!(!a.alt_char('z'));
    assert!(!a.alt_char(' '), "Alt+Space: the system menu");
    assert!(actions(&mut a).is_empty());
}

#[test]
fn after_alt_the_arrows_walk_the_titles_a_letter_opens_one_and_another_key_leaves() {
    let mut a = bar_app(MenuBar::Hidden);
    a.alt_tap();
    assert!(a.key_down(VK_RIGHT, Mods::NONE));
    assert_eq!(a.bar.focus, Some(1));
    a.key_down(VK_LEFT, Mods::NONE);
    a.key_down(VK_LEFT, Mods::NONE);
    assert_eq!(a.bar.focus, Some(5), "round to Help");
    assert!(a.key_down(0x50, Mods::NONE), "P waits for its character");
    assert!(a.char_in('p'));
    assert_eq!(actions(&mut a), vec!["BarOpen { menu: 3, keyboard: true }"]);
    // Another key leaves the titles and goes on to foobar2000.
    let mut a = bar_app(MenuBar::Hidden);
    a.alt_tap();
    assert!(!a.key_down(VK_F5, Mods::NONE));
    assert_eq!((a.bar.focus, a.bar.shown), (None, false));
    // Escape leaves too, and is the bar's.
    a.alt_tap();
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert_eq!((a.bar.focus, a.bar.shown), (None, false));
}

#[test]
fn with_no_titles_alt_and_f10_stay_the_systems() {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    assert!(a.bar.is_empty());
    assert!(!a.alt_tap());
    assert!(!a.alt_char('f'));
    assert!(!a.key_down(bar::VK_F10, Mods::NONE));
    assert!(actions(&mut a).is_empty());
}

#[test]
fn the_look_dialog_keeps_alt_and_its_letters_for_windows() {
    let mut a = bar_app(MenuBar::Row);
    a.choose(Choice::Look);
    assert!(!a.alt_tap());
    assert!(!a.alt_char('f'));
    assert!(a.modal_form_open());
}

#[test]
fn a_click_elsewhere_is_read_where_it_was_made_then_hides_a_bar_alt_showed() {
    let mut a = bar_app(MenuBar::Hidden);
    a.alt_tap();
    let stop = a.geom().buttons[0];
    click(&mut a, stop.cx(), stop.cy());
    assert_eq!(
        actions(&mut a),
        vec![format!("Pb({})", host::PB_STOP)],
        "the Stop button where it was drawn"
    );
    assert_eq!((a.bar.focus, a.bar.shown), (None, false));
    assert_eq!(a.main_rect().y, TOOL_H + SEEK_H);
}

#[test]
fn a_selection_change_leaves_a_main_menu_open() {
    let mut a = bar_app(MenuBar::Row);
    open_title(&mut a, 1);
    a.event(host::EV_SELECTION, 0.0);
    a.event(host::EV_PLAYLIST, 0.0);
    assert_eq!(a.bar_menu, Some(1));
    assert!(
        a.ctx.is_some(),
        "Edit acts on whatever is selected when chosen"
    );
}

/// The pixel at logical (x, y) at 100%.
fn px(a: &App, x: f32, y: f32) -> Rgb {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

#[test]
fn a_joined_menus_title_is_drawn_as_its_tab() {
    let mut a = bar_app(MenuBar::Row);
    a.paint();
    let r = title(&a, 0);
    // Left of the text and inside the hover fill's inset: the bar, then the menu's own surface.
    let (x, y) = (r.x + 4.0, r.cy());
    assert_eq!(px(&a, x, y), a.skin.pal.bar);
    open_title(&mut a, 0);
    assert_eq!(px(&a, x, y), a.skin.menu_pal.popup);
    // Apart, the title keeps the bar's hover under it.
    let mut a = bar_app(MenuBar::Row);
    a.look.base.joined = false;
    a.apply_look();
    open_title(&mut a, 0);
    assert_ne!(px(&a, x, y), a.skin.menu_pal.popup);
    assert_eq!(px(&a, x, y), a.skin.pal.hover);
}

/// Opens a hidden bar's title `i` by Alt with its letter, as the keyboard does.
fn open_by_letter(a: &mut App, ch: char, i: usize) {
    assert!(a.alt_char(ch));
    run(a);
    assert_eq!(a.bar_menu, Some(i));
}

#[test]
fn a_right_press_outside_a_hidden_bars_menu_only_closes_it() {
    let mut a = bar_app(MenuBar::Hidden);
    fake::with(|h| {
        h.pl = (1..=40).map(|i| format!("Track {i}")).collect();
        h.pl_selected = vec![false; 40];
    });
    a.refresh();
    open_by_letter(&mut a, 'f', 0);
    calls();
    // A row well under the menu, where the rows move up by the bar's row once it goes.
    let r = a.playlist_rect().expect("a playlist");
    let (x, y) = (r.right() - 40.0, r.y + 300.0);
    a.right_down(x as i32, y as i32);
    a.right_up(x as i32, y as i32, false);
    assert!(a.ctx.is_none() && a.bar_menu.is_none(), "the menu closed");
    assert!(
        actions(&mut a).iter().all(|x| !x.starts_with("CtxOpen")),
        "no playlist menu opens under a row that moved"
    );
    assert!(
        calls().iter().all(|c| !c.starts_with("pl_context_select")),
        "and nothing was selected"
    );
}

#[test]
fn f10_closes_an_open_menu_and_from_the_titles_opens_the_first() {
    let mut a = bar_app(MenuBar::Row);
    open_title(&mut a, 2);
    assert!(a.key_down(VK_F10, Mods::NONE));
    assert!(a.ctx.is_none() && a.bar_menu.is_none(), "F10 closed View");
    assert!(
        actions(&mut a).iter().all(|x| !x.starts_with("BarOpen")),
        "and opened nothing"
    );
    // The keyboard on the titles (after Alt), on Edit: F10 opens the first menu, as with none.
    assert!(a.alt_tap());
    assert!(a.key_down(VK_RIGHT, Mods::NONE));
    assert!(a.key_down(VK_F10, Mods::NONE));
    assert_eq!(actions(&mut a), vec!["BarOpen { menu: 0, keyboard: true }"]);
}

#[test]
fn the_playlist_is_read_again_when_the_bars_row_comes_or_goes() {
    let mut a = bar_app(MenuBar::Row);
    fake::with(|h| {
        h.pl = (1..=200).map(|i| format!("Track {i}")).collect();
        h.pl_selected = vec![false; 200];
    });
    a.refresh();
    let r = a.playlist_rect().expect("a playlist");
    while a.playlist.scroll_by(50.0, r) {}
    a.refresh();
    // The row goes: the slot is 28 px taller, so the bottom is reached sooner.
    a.look.menubar = MenuBar::Hidden;
    a.apply_look();
    a.paint();
    let r = a.playlist_rect().expect("a playlist");
    assert!(
        a.playlist.scroll() <= playlist::max_scroll(a.playlist.rows(), r),
        "scrolled no further than the taller slot allows"
    );
}

#[test]
fn a_menu_that_cannot_open_leaves_the_keyboard_on_its_title() {
    let mut a = bar_app(MenuBar::Hidden);
    assert!(a.alt_tap());
    assert!(a.key_down(VK_RIGHT, Mods::NONE));
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    actions(&mut a);
    // win.rs calls this when the shim built nothing or the rows were no menu.
    a.bar_open_failed(1, true);
    assert_eq!((a.bar.focus, a.bar.shown), (Some(1), true));
    assert_eq!(a.title_rects().len(), 6, "the hidden bar still shows");
    // From a press on a title: the bar stays, the keyboard is not put on it.
    a.bar_leave();
    a.bar_open_failed(2, false);
    assert_eq!((a.bar.focus, a.bar.shown), (None, true));
}

#[test]
fn in_the_toolbar_the_first_title_starts_where_the_prototypes_does() {
    let a = bar_app(MenuBar::Toolbar);
    // The toolbar's 10 px padding and the titles' own 4 px (index.html, .tool and .titles).
    assert_eq!(title(&a, 0).x, 14.0);
}

#[test]
fn a_bar_menu_hangs_flush_under_its_title_when_menus_are_not_joined() {
    let mut a = bar_app(MenuBar::Row);
    a.look.base.joined = false;
    a.apply_look();
    a.paint();
    open_title(&mut a, 3);
    let r = title(&a, 3);
    let m = a.ctx.as_ref().expect("open").menu(0).expect("level").rect();
    assert_eq!(
        m.y,
        r.bottom(),
        "flush, as the prototype hangs every bar menu"
    );
}

#[test]
fn a_click_on_the_bars_own_row_keeps_a_bar_alt_showed() {
    let mut a = bar_app(MenuBar::Hidden);
    assert!(a.alt_tap());
    let last = title(&a, 5);
    click(&mut a, last.right() + 200.0, last.cy());
    assert!(a.bar.shown, "still in sight");
    assert_eq!(a.title_rects().len(), 6);
}

#[test]
fn custom_grouping_blocks_the_main_menu_access_key_and_alt_tap() {
    let mut a = bar_app(MenuBar::Row);
    a.set_grouping(crate::playlist::view::Grouping::Custom);
    assert!(!a.alt_char('f'));
    assert!(!a.alt_tap());
    assert!(actions(&mut a).is_empty());
    assert!(a.modal_form_open());
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.alt_char('f'));
    run(&mut a);
    assert!(a.ctx.is_some());
}
