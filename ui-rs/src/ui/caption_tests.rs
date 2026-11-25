//! Tests of the title bar mdplay draws (L6): where it is and what it holds, what Windows is told
//! each point of it is, and what its buttons do.

use super::*;
use crate::host::fake;

/// A stopped 1100x700 app with foobar2000's six main menus and the look's title bar (mdplay's
/// own unless `look` says otherwise), painted once.
fn cap_app(look: impl FnOnce(&mut crate::look::Look)) -> App {
    fake::reset();
    fake::fake_main_menus();
    let mut a = App::new(1.0, 1100, 700);
    look(&mut a.look);
    a.apply_look();
    a.pending.clear();
    a.mouse_move(0, 600, false);
    a.paint();
    a
}

fn px(a: &App, x: f32, y: f32) -> Rgb {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

fn actions(a: &mut App) -> Vec<String> {
    std::mem::take(&mut a.pending)
        .iter()
        .map(|x| format!("{x:?}"))
        .collect()
}

fn click(a: &mut App, r: Rect) {
    let (x, y) = (r.cx() as i32, r.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
}

#[test]
fn the_look_draws_the_title_bar_by_default_and_everything_moves_down_under_it() {
    let a = cap_app(|_| {});
    assert_eq!(a.skin.titlebar, TitleBar::Custom, "the owner's choice");
    let l = a.geom();
    assert_eq!(l.caption, Rect::new(0.0, 0.0, 1100.0, CAPTION_H));
    assert_eq!(l.tool.y, CAPTION_H);
    let w = cap_app(|l| l.titlebar = TitleBar::Windows);
    let plain = w.geom();
    assert_eq!(plain.caption.h, 0.0, "Windows' own takes no room");
    assert_eq!(l.main.y, plain.main.y + CAPTION_H);
    assert_eq!(l.buttons[0].y, plain.buttons[0].y + CAPTION_H);
    assert_eq!(w.cap_buttons(), [Rect::default(); 3]);
}

#[test]
fn the_buttons_are_46_px_at_the_right_and_the_mark_and_title_are_drawn() {
    let mut a = cap_app(|_| {});
    let b = a.cap_buttons();
    assert_eq!(
        b[2],
        Rect::new(1100.0 - 46.0, 0.0, 46.0, CAPTION_H),
        "close"
    );
    assert_eq!(b[1].right(), b[2].x);
    assert_eq!(b[0].right(), b[1].x);
    let pal = a.skin.pal;
    // The mark: the accent, its corners rounded.
    assert_eq!(px(&a, 20.0, 10.0), pal.accent);
    assert_ne!(px(&a, 12.0, 8.0), pal.accent, "a rounded corner");
    // The bars' tone everywhere else in the row, with no line under it.
    assert_eq!(px(&a, 300.0, 4.0), pal.bar);
    assert_eq!(px(&a, 300.0, CAPTION_H - 0.5), pal.bar);
    // The title, muted, centred between the mark and the buttons.
    let named: Vec<usize> = (40..b[0].x as usize)
        .filter(|x| (4..28).any(|y| px(&a, *x as f32, y as f32) != pal.bar))
        .collect();
    assert!(!named.is_empty(), "stopped, the plain name is drawn");
    let mid = (named[0] + named[named.len() - 1]) as f32 / 2.0;
    let centre = (caption::TITLES_X + 12.0 + b[0].x - 12.0) / 2.0;
    assert!((mid - centre).abs() < 4.0, "{mid} against {centre}");
    fake::play(10.0, 200.0, false);
    a.refresh();
    a.paint();
    let ink: Vec<usize> = (0..b[0].x as usize)
        .filter(|x| px(&a, *x as f32 + 0.5, 15.0) != pal.bar && *x > 40)
        .collect();
    assert!(!ink.is_empty(), "the playing title is drawn");
    let mid = (ink[0] + ink[ink.len() - 1]) as f32 / 2.0;
    let centre = (caption::TITLES_X + 12.0 + b[0].x - 12.0) / 2.0;
    assert!((mid - centre).abs() < 4.0, "{mid} against {centre}");
    // The glyphs in the text's colour.
    assert!((b[2].x as usize..b[2].right() as usize).any(|x| px(&a, x as f32, 16.0) == pal.text));
}

#[test]
fn windows_is_told_the_row_is_its_caption_except_the_buttons_and_titles() {
    let a = cap_app(|_| {});
    let b = a.cap_buttons();
    assert_eq!(a.nc_hit(400, 16), NcHit::Caption);
    assert_eq!(a.nc_hit(2, 2), NcHit::Caption, "the mark too");
    assert_eq!(a.nc_hit(b[1].cx() as i32, 16), NcHit::MaxButton);
    assert_eq!(
        a.nc_hit(b[0].cx() as i32, 16),
        NcHit::Client,
        "minimize is mdplay's"
    );
    assert_eq!(
        a.nc_hit(b[2].cx() as i32, 16),
        NcHit::Client,
        "close is mdplay's"
    );
    assert_eq!(
        a.nc_hit(400, CAPTION_H as i32),
        NcHit::Client,
        "the toolbar"
    );
    assert_eq!(a.nc_hit(400, 600), NcHit::Client);
    // At 150% the same places in device pixels.
    fake::reset();
    let mut s = App::new(1.5, 1650, 1050);
    s.apply_look();
    let b = s.cap_buttons();
    assert_eq!(s.nc_hit((b[1].cx() * 1.5) as i32, 24), NcHit::MaxButton);
    assert_eq!(s.nc_hit(600, 40), NcHit::Caption);
    assert_eq!(s.nc_hit(600, 50), NcHit::Client, "under 32 logical px");
    // Under Windows' own title bar nothing here is a caption.
    let w = cap_app(|l| l.titlebar = TitleBar::Windows);
    assert_eq!(w.nc_hit(400, 16), NcHit::Client);
}

#[test]
fn a_popup_over_the_row_is_the_popups_not_the_captions() {
    // The playlist's menu, long enough to reach the top of the window.
    let mut a = cap_app(|_| {});
    fake::fake_menu_long(40);
    let r = a.playlist_rect().expect("a playlist");
    let (x, y) = ((r.x + 40.0) as i32, (r.y + 40.0) as i32);
    a.right_down(x, y);
    a.right_up(x, y, false);
    a.apply_actions();
    a.paint();
    let menu = a
        .ctx
        .as_ref()
        .expect("the playlist menu")
        .menu(0)
        .expect("a level")
        .rect();
    assert!(menu.y < CAPTION_H, "it reaches into the row: {menu:?}");
    let (mx, my) = (menu.cx() as i32, (menu.y + 2.0).max(1.0) as i32);
    assert_eq!(a.nc_hit(mx, my), NcHit::Client, "the menu's");
    assert_eq!(
        a.nc_hit(menu.right() as i32 + 20, 16),
        NcHit::Caption,
        "beside it"
    );
}

#[test]
fn a_title_in_the_row_is_mdplays() {
    let a = cap_app(|l| l.menubar = MenuBar::Row);
    let file = a.title_rects()[0];
    assert_eq!(a.nc_hit(file.cx() as i32, 16), NcHit::Client);
    assert_eq!(a.nc_hit(700, 16), NcHit::Caption, "the rest of the row");
}

#[test]
fn with_the_bar_on_its_own_row_the_titles_are_in_the_title_bar() {
    let a = cap_app(|l| l.menubar = MenuBar::Row);
    let t = a.title_rects();
    assert_eq!(t.len(), 6);
    assert_eq!(t[0].x, caption::TITLES_X);
    assert_eq!((t[0].y, t[0].h), (0.0, CAPTION_H));
    // No row of its own: the toolbar is right under the title bar.
    assert_eq!(a.geom().tool.y, CAPTION_H);
    // The title then centres in what the titles leave.
    assert!(a.nc_hit(t[5].right() as i32 + 4, 16) == NcHit::Caption);
}

#[test]
fn a_hidden_bar_shown_by_alt_has_its_row_under_the_title_bar() {
    let mut a = cap_app(|l| l.menubar = MenuBar::Hidden);
    assert!(a.title_rects().is_empty());
    assert!(a.alt_tap());
    a.paint();
    let t = a.title_rects();
    assert_eq!(t[0].y, CAPTION_H, "under the title bar");
    assert_eq!(a.geom().tool.y, CAPTION_H + menubar::ROW_H);
    // A click on that row keeps it; one below hides it.
    assert!(a.on_bar_row(CAPTION_H + 4.0));
    assert!(!a.on_bar_row(4.0), "the title bar is not the bar's row");
}

#[test]
fn the_caption_buttons_ask_windows_to_minimize_maximize_and_close() {
    let mut a = cap_app(|_| {});
    let b = a.cap_buttons();
    for (r, want) in b
        .iter()
        .zip(["Window(Min)", "Window(Max)", "Window(Close)"])
    {
        click(&mut a, *r);
        assert_eq!(actions(&mut a), vec![want.to_string()]);
    }
    // A press that leaves the button before its release does nothing, as any button.
    let (x, y) = (b[2].cx() as i32, b[2].cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(400, 300, true);
    a.mouse_up(400, 300);
    assert!(actions(&mut a).is_empty());
}

#[test]
fn a_caption_button_lights_under_the_pointer_and_close_turns_red() {
    let mut a = cap_app(|_| {});
    let b = a.cap_buttons();
    let corner = |r: Rect| (r.x + 3.0, r.y + 3.0);
    let (x, y) = corner(b[0]);
    a.mouse_move(b[0].cx() as i32, b[0].cy() as i32, false);
    a.paint();
    assert_eq!(px(&a, x, y), a.skin.cap_hover);
    assert_ne!(a.skin.cap_hover, a.skin.pal.bar);
    a.mouse_move(b[2].cx() as i32, b[2].cy() as i32, false);
    a.paint();
    let (x, y) = corner(b[2]);
    assert_eq!(px(&a, x, y), [0xc4, 0x2b, 0x1c]);
    // Its glyph white on the red.
    assert!(
        (b[2].x as usize..b[2].right() as usize)
            .any(|gx| px(&a, gx as f32, b[2].cy().floor()) == [255, 255, 255]),
        "a white glyph"
    );
    assert_eq!(
        px(&a, corner(b[0]).0, corner(b[0]).1),
        a.skin.pal.bar,
        "the last one went"
    );
    a.mouse_leave();
    a.paint();
    assert_eq!(px(&a, x, y), a.skin.pal.bar);
}

#[test]
fn maximized_the_button_shows_restore() {
    let mut a = cap_app(|_| {});
    let max = a.cap_buttons()[1];
    let ink = |a: &App| {
        let mut v = Vec::new();
        for y in max.y as usize..max.bottom() as usize {
            for x in max.x as usize..max.right() as usize {
                v.push(px(a, x as f32, y as f32));
            }
        }
        v
    };
    let restored = ink(&a);
    a.set_maximized(true);
    assert!(a.dirty);
    a.paint();
    assert_ne!(ink(&a), restored, "the restore glyph");
    a.set_maximized(false);
    a.paint();
    assert_eq!(ink(&a), restored);
}

#[test]
fn a_new_title_repaints_the_title_bar_that_shows_it() {
    let mut a = cap_app(|_| {});
    a.dirty = false;
    fake::play(10.0, 200.0, false);
    a.refresh();
    assert!(a.dirty);
}

#[test]
fn changing_hands_tells_windows_and_moves_the_panes() {
    let mut a = cap_app(|_| {});
    let main = a.main_rect();
    a.look.titlebar = TitleBar::Windows;
    a.apply_look();
    assert!(actions(&mut a).contains(&"Frame(false)".to_string()));
    assert_eq!(a.main_rect().y, main.y - CAPTION_H);
    a.look.titlebar = TitleBar::Custom;
    a.apply_look();
    assert!(actions(&mut a).contains(&"Frame(true)".to_string()));
    assert_eq!(a.main_rect(), main);
    // The same look again asks nothing.
    a.apply_look();
    assert!(!actions(&mut a).iter().any(|x| x.starts_with("Frame")));
}

#[test]
fn a_popup_reaching_the_row_from_layout_editing_or_the_look_dialog_is_not_the_caption() {
    // The layout menu, opened near the foot of a short window, rises into the row.
    let mut e = cap_app(|_| {});
    e.resize(1100, 260, 1.0);
    e.enter_edit();
    e.paint();
    let r = e.playlist_rect().expect("a playlist");
    let (x, y) = (r.cx() as i32, r.bottom() as i32 - 4);
    e.mouse_move(x, y, false);
    e.right_down(x, y);
    e.right_up(x, y, false);
    e.paint();
    let m = e
        .edit_menu
        .as_ref()
        .and_then(|(c, _)| c.menu(0).map(|m| m.rect()))
        .expect("the layout menu");
    assert!(m.y < CAPTION_H, "it reaches into the row: {m:?}");
    assert_eq!(e.nc_hit(m.cx() as i32, (m.y + 2.0) as i32), NcHit::Client);
    assert_eq!(e.nc_hit(200, 16), NcHit::Caption, "beside it");
    // The Look dialog is modal and dims the whole window: nothing is the caption while it is up,
    // the maximize button included.
    let mut a = cap_app(|_| {});
    let max = a.cap_buttons()[1];
    a.open_look();
    a.paint();
    assert_eq!(a.nc_hit(400, 16), NcHit::Client);
    assert_eq!(a.nc_hit(max.cx() as i32, 16), NcHit::Client);
}

#[test]
fn in_layout_editing_mode_the_caption_buttons_still_work() {
    let mut a = cap_app(|_| {});
    a.enter_edit();
    a.paint();
    a.pending.clear();
    let min = a.cap_buttons()[0];
    click(&mut a, min);
    assert_eq!(actions(&mut a), vec!["Window(Min)".to_string()]);
    assert!(a.editing, "and the mode stays");
}

#[test]
fn a_long_title_is_cut_before_the_buttons_and_after_the_titles() {
    let mut a = cap_app(|l| l.menubar = MenuBar::Row);
    a.resize(660, 400, 1.0);
    a.title = "A very long title ".repeat(20);
    a.dirty = true;
    a.paint();
    let pal = a.skin.pal;
    let b = a.cap_buttons();
    let end = a.title_rects().last().expect("titles").right();
    let ink = |x0: f32, x1: f32| {
        (x0 as usize..x1 as usize).any(|x| (4..28).any(|y| px(&a, x as f32, y as f32) != pal.bar))
    };
    assert!(ink(end + 12.0, b[0].x - 12.0), "the title is drawn");
    assert!(
        !ink(b[0].x - 11.0, b[0].x),
        "nothing in the room before the buttons"
    );
    assert!(!ink(end + 1.0, end + 11.0), "nor after the titles");
}
