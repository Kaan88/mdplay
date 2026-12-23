//! Tests of motion (L4, D-031): what moves, for how long, that it ends where the still frame is,
//! and that nothing asks for a frame at rest. Each test moves the frames' clock by hand.

use super::*;
use crate::host::fake;
use crate::theme::Entrance;
use mdshared_ui::appearance::Speed;

/// A 1100x700 app over the fake host whose paints move as the look says, or stand still.
fn app_with(moving: bool, look: impl FnOnce(&mut crate::look::Look)) -> App {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.moving.in_tests = moving;
    look(&mut a.look);
    a.apply_look();
    a.mouse_move(0, 600, false);
    a.paint();
    a
}

fn moving_app() -> App {
    app_with(true, |_| {})
}

/// `ms` of frames, 10 ms apart (the animator moves at most 50 ms in one frame).
fn step(a: &mut App, ms: u64) {
    let mut left = ms;
    loop {
        let d = left.min(10);
        a.moving.clock.advance_ms(d);
        a.paint();
        left -= d;
        if left == 0 {
            break;
        }
    }
}

/// Nothing moves but the playing seek bar's own steps (D-043): the animator is at rest, and the
/// next frame is the bar's or none.
fn only_seek_steps(a: &App) -> bool {
    !a.moving.anim_busy && (a.next_frame().is_none() || a.next_frame() == a.seek_due)
}

/// Frames every 16 ms until nothing moves but the playing bar's own steps, at most two seconds of
/// them.
fn settle(a: &mut App) {
    for _ in 0..125 {
        if only_seek_steps(a) {
            return;
        }
        step(a, 16);
    }
    panic!("still moving after two seconds");
}

fn px(a: &App, x: f32, y: f32) -> Rgb {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

fn same_frame(a: &App, b: &App) -> bool {
    a.bitmap().pixels == b.bitmap().pixels
}

fn click(a: &mut App, r: Rect) {
    let (x, y) = (r.cx() as i32, r.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
}

/// Opens the order menu and paints its first frame; its rectangle, placed by that paint.
fn open_order(a: &mut App) -> Rect {
    let order = a.geom().order;
    click(a, order);
    a.mouse_move(0, 600, false);
    a.paint();
    a.menu.as_ref().expect("the order menu").rect()
}

#[test]
fn at_rest_nothing_asks_for_a_frame() {
    let mut a = moving_app();
    assert_eq!(a.next_frame(), None, "the first frame");
    a.paint();
    assert_eq!(a.next_frame(), None, "and a repaint");
    // A hover asks for frames while its shade fades in, and none once it is there.
    let b = a.geom().buttons[0];
    a.mouse_move(b.cx() as i32, b.cy() as i32, false);
    a.paint();
    assert!(a.next_frame().is_some());
    settle(&mut a);
    assert_eq!(a.next_frame(), None);
}

#[test]
fn a_menu_hanging_from_its_control_unfolds_from_its_top_edge() {
    let mut still = app_with(false, |_| {});
    open_order(&mut still);
    let mut a = moving_app();
    let r = open_order(&mut a);
    let page_low = px(&a, r.cx(), r.bottom() - 4.0);
    // The first frame draws none of it; the next ones open it from the top down.
    assert_ne!(
        px(&still, r.x + 30.0, r.y + 20.0),
        px(&a, r.x + 30.0, r.y + 20.0)
    );
    step(&mut a, 40);
    let top = px(&a, r.x + 30.0, r.y + 6.0);
    assert_ne!(
        top,
        px(&moving_app(), r.x + 30.0, r.y + 6.0),
        "its top is out"
    );
    assert_eq!(
        px(&a, r.cx(), r.bottom() - 4.0),
        page_low,
        "its foot is not yet"
    );
    assert!(a.next_frame().is_some());
    settle(&mut a);
    a.mouse_move(0, 600, false);
    a.paint();
    still.mouse_move(0, 600, false);
    still.paint();
    assert!(same_frame(&a, &still), "it ends as the still frame");
    assert_eq!(a.next_frame(), None);
}

#[test]
fn fade_and_drop_is_another_way_in_and_ends_the_same() {
    let mut unfold = moving_app();
    let mut drop = app_with(true, |l| l.entrance = Entrance::Drop);
    let r = open_order(&mut unfold);
    open_order(&mut drop);
    for a in [&mut unfold, &mut drop] {
        step(a, 60);
    }
    // Half way a dropping menu is there all down its height, faint; an unfolding one is not.
    let foot = |a: &App| px(a, r.cx(), r.bottom() - 4.0);
    assert_ne!(foot(&unfold), foot(&drop));
    settle(&mut unfold);
    settle(&mut drop);
    assert!(same_frame(&unfold, &drop));
}

#[test]
fn a_closed_menu_fades_out_where_it_was() {
    let mut a = moving_app();
    let r = open_order(&mut a);
    settle(&mut a);
    let open = px(&a, r.x + 30.0, r.y + 40.0);
    let closed = moving_app();
    let gone = px(&closed, r.x + 30.0, r.y + 40.0);
    assert_ne!(open, gone);
    a.key_down(0x1B, Mods::default());
    assert!(a.menu.is_none(), "Escape closed it");
    // The pointer left the field while the menu had it: off the field now.
    a.mouse_move(0, 601, false);
    a.paint();
    assert_eq!(px(&a, r.x + 30.0, r.y + 40.0), open, "still all there");
    step(&mut a, 90);
    let half = px(&a, r.x + 30.0, r.y + 40.0);
    assert!(half != open && half != gone, "fading: {half:?}");
    settle(&mut a);
    assert!(same_frame(&a, &closed), "and gone");
    assert!(a.moving.ghost.is_none(), "its pixels let go");
    assert_eq!(a.next_frame(), None);
}

#[test]
fn speed_off_moves_nothing() {
    let mut still = app_with(false, |_| {});
    let mut a = app_with(true, |l| l.base.motion = Speed::Off);
    open_order(&mut still);
    open_order(&mut a);
    assert!(same_frame(&a, &still), "open at once");
    assert_eq!(a.next_frame(), None);
}

#[test]
fn the_speed_scales_every_motion() {
    let menu_done = |speed: Speed, ms: u64| {
        let mut a = app_with(true, |l| l.base.motion = speed);
        open_order(&mut a);
        step(&mut a, ms);
        step(&mut a, 0);
        a.next_frame().is_none()
    };
    // Fluent's 167 ms is 110 at Snappy and 250 at Soft (the hover fades end sooner).
    assert!(menu_done(Speed::Snappy, 120));
    assert!(!menu_done(Speed::Fluent, 120));
    assert!(menu_done(Speed::Fluent, 180));
    assert!(!menu_done(Speed::Soft, 200));
    assert!(menu_done(Speed::Soft, 260));
}

#[test]
fn a_buttons_hover_shade_fades_in_over_83_ms() {
    let mut a = moving_app();
    let b = a.geom().buttons[0];
    let corner = |a: &App| px(a, b.x + 3.0, b.y + 3.0);
    let rest = corner(&a);
    a.mouse_move(b.cx() as i32, b.cy() as i32, false);
    a.paint();
    assert_eq!(corner(&a), rest, "the frame the pointer arrives");
    step(&mut a, 40);
    let half = corner(&a);
    step(&mut a, 60);
    let full = corner(&a);
    assert!(half != rest && half != full, "{rest:?} {half:?} {full:?}");
    assert_eq!(full, mix(a.skin.pal.bar, a.skin.pal.hover, 1.0));
    assert_eq!(a.next_frame(), None);
}

#[test]
fn moving_from_one_main_menu_to_the_next_is_instant() {
    fake::reset();
    fake::fake_main_menus();
    let mut a = App::new(1.0, 1100, 700);
    a.moving.in_tests = true;
    a.look.menubar = crate::theme::MenuBar::Row;
    a.apply_look();
    a.paint();
    let titles = a.title_rects();
    click(&mut a, titles[0]);
    a.apply_actions();
    a.paint();
    settle(&mut a);
    let m0 = a.ctx.as_ref().and_then(|c| c.menu(0)).map(|m| m.rect());
    // The pointer onto the next title: its menu is there in the frame it opens.
    a.mouse_move(titles[1].cx() as i32, titles[1].cy() as i32, false);
    a.apply_actions();
    assert_eq!(a.bar_menu, Some(1));
    a.paint();
    let m1 = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("menu 1")
        .rect();
    assert_ne!(Some(m1), m0);
    let inside = px(&a, m1.x + 30.0, m1.bottom() - 10.0);
    settle(&mut a);
    assert_eq!(px(&a, m1.x + 30.0, m1.bottom() - 10.0), inside);
}

#[test]
fn a_submenu_slides_in_from_beside_its_row() {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.moving.in_tests = true;
    a.apply_motion();
    fake::with(|h| {
        h.pl = (1..=50)
            .map(|i| format!("{i}. Artist - Track {i}"))
            .collect();
        h.pl_selected = vec![false; 50];
    });
    fake::fake_menu();
    a.refresh();
    let r = a.playlist_rect().expect("a playlist");
    let (x, y) = ((r.x + 40.0) as i32, (r.y + 3.5 * playlist::ROW_H) as i32);
    a.right_down(x, y);
    a.right_up(x, y, false);
    a.apply_actions();
    a.paint();
    settle(&mut a);
    let row = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("top")
        .row_rect(super::pledit::OWN_ROWS + 3);
    a.mouse_move(row.cx() as i32, row.cy() as i32, false);
    a.dwell_elapsed();
    a.paint();
    let sub = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(1))
        .expect("the submenu")
        .rect();
    let at = |a: &App| px(a, sub.x + 20.0, sub.cy());
    let first = at(&a);
    step(&mut a, 60);
    let mid = at(&a);
    settle(&mut a);
    let end = at(&a);
    assert!(first != end && mid != end, "{first:?} {mid:?} {end:?}");
}

#[test]
fn a_new_tabs_underline_slides_to_it_and_its_pane_rises_into_place() {
    let tabs = "(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art) (slot console)))";
    let mut a = moving_app();
    a.set_layout(Layout::parse(tabs).expect("the format"));
    a.paint();
    settle(&mut a);
    let SolvedKind::Tabs { tabs, content, .. } = a.lay.solve(a.main_rect()).kind else {
        panic!("a tab stack");
    };
    click(&mut a, tabs[2]);
    a.mouse_move(0, 600, false);
    a.paint();
    let under = |a: &App, r: Rect| px(a, r.cx(), r.bottom() - 2.0) == a.skin.pal.accent;
    assert!(under(&a, tabs[0]), "the frame of the click: where it was");
    step(&mut a, 30);
    let ind = |a: &App| {
        a.moving
            .anim
            .get::<f32>(("tab-on", &Vec::<usize>::new()))
            .and_then(|f| tab_between(&tabs, f))
            .expect("the underline")
    };
    let mid = ind(&a);
    assert!(
        mid.x > tabs[0].x && mid.x < tabs[2].x,
        "on its way: {mid:?}"
    );
    assert!(!under(&a, tabs[0]) || !under(&a, tabs[2]));
    // The pane being shown is still faint and below its place.
    assert!(
        a.moving
            .anim
            .get::<f32>(("pane-in", &Vec::<usize>::new(), 2usize))
            .is_some_and(|k| k < 1.0)
    );
    settle(&mut a);
    assert!(under(&a, tabs[2]) && !under(&a, tabs[0]));
    assert_eq!(ind(&a), tabs[2]);
    assert!(content.h > 0.0);
}

#[test]
fn a_press_on_the_seek_bar_glides_there_and_a_drag_follows_the_pointer() {
    let mut a = moving_app();
    fake::play(10.0, 200.0, false);
    a.refresh();
    a.paint();
    let s = a.geom().seek;
    a.mouse_move((s.x + s.w * 0.8) as i32, s.cy() as i32, false);
    a.mouse_down((s.x + s.w * 0.8) as i32, s.cy() as i32);
    a.paint();
    assert!(a.next_frame().is_some(), "gliding");
    step(&mut a, 80);
    let half = a.moving.anim.get::<f32>("seek").expect("the seek bar");
    assert!(half > 0.1 && half < 0.75, "{half}");
    // A drag moves the bar directly.
    a.mouse_move((s.x + s.w * 0.3) as i32, s.cy() as i32, true);
    a.paint();
    let now = a.moving.anim.get::<f32>("seek").expect("the seek bar");
    assert!((now - 0.3).abs() < 0.05, "{now}");
}

#[test]
fn the_submenu_delay_is_the_looks() {
    let a = moving_app();
    assert_eq!(a.submenu_delay_ms(), 200, "the owner's");
    let a = app_with(true, |l| l.base.submenu_delay_ms = 0);
    assert_eq!(a.submenu_delay_ms(), 0);
}

#[test]
fn a_clicked_seek_glides_once_and_playback_then_moves_it_by_its_own_steps_alone() {
    let mut a = moving_app();
    fake::play(10.0, 200.0, false);
    a.refresh();
    a.paint();
    let s = a.geom().seek;
    click(&mut a, Rect::new(s.x + s.w * 0.8, s.y, 1.0, s.h));
    a.mouse_move(0, 600, false);
    a.paint();
    assert!(a.next_frame().is_some(), "gliding to the click");
    settle(&mut a);
    // The track plays on: no glide after a tick, only the bar's own steps (D-043).
    for pos in [60.0, 60.2, 60.4] {
        fake::play(pos, 200.0, false);
        a.tick();
        a.paint();
        assert!(!a.moving.anim_busy, "at {pos}");
        assert!(a.seek_due.is_some(), "at {pos}");
        assert!(only_seek_steps(&a), "at {pos}");
    }
}

#[test]
fn a_wheel_notch_glides_the_volume_and_a_change_from_elsewhere_does_not() {
    let mut a = moving_app();
    let v = a.geom().volume;
    a.wheel(v.cx() as i32, v.cy() as i32, -3.0);
    a.paint();
    assert!(a.next_frame().is_some(), "gliding");
    settle(&mut a);
    a.st.volume = -30.0;
    a.dirty = true;
    a.paint();
    assert_eq!(a.next_frame(), None, "moved directly");
}

#[test]
fn a_tab_underline_moves_with_its_strip_when_the_window_is_resized() {
    for tree in [
        "(mdplay-layout 1 (split h 0.5 150 0.5 150 (slot playlist) (tabs 1 (slot album-art) (slot console))))",
        // A strip narrower than its tabs' full width: they narrow with it.
        "(mdplay-layout 1 (split h 0.85 150 0.15 100 (slot playlist) (tabs 1 (slot album-art) (slot console))))",
    ] {
        underline_follows_a_resize(tree);
    }
}

fn underline_follows_a_resize(tree: &str) {
    let mut a = moving_app();
    a.set_layout(Layout::parse(tree).expect("the format"));
    a.paint();
    settle(&mut a);
    a.resize(900, 700, 1.0);
    a.paint();
    assert_eq!(a.next_frame(), None, "nothing catches up");
    let solved = a.lay.solve(a.main_rect());
    let SolvedKind::Split { children, .. } = &solved.kind else {
        panic!("a split");
    };
    let tabs = children
        .iter()
        .find_map(|c| match &c.kind {
            SolvedKind::Tabs { tabs, .. } => Some(tabs.clone()),
            _ => None,
        })
        .expect("the tab stack");
    let r = tabs[1];
    assert_eq!(
        px(&a, r.cx(), r.bottom() - 2.0),
        a.skin.pal.accent,
        "the underline under its tab"
    );
}

#[test]
fn a_menu_opened_again_while_the_last_fades_is_not_drawn_under_it() {
    let mut fresh = moving_app();
    let r = open_order(&mut fresh);
    step(&mut fresh, 20);
    let mut a = moving_app();
    open_order(&mut a);
    settle(&mut a);
    a.key_down(0x1B, Mods::NONE);
    a.mouse_move(0, 601, false);
    a.paint();
    step(&mut a, 10);
    assert!(a.moving.ghost.is_some(), "fading");
    open_order(&mut a);
    assert!(a.moving.ghost.is_none(), "the new menu takes its place");
    step(&mut a, 20);
    for y in [r.y + 40.0, r.bottom() - 4.0] {
        assert_eq!(px(&a, r.cx(), y), px(&fresh, r.cx(), y), "at {y}");
    }
}

#[test]
fn a_resize_with_a_menu_open_does_not_make_it_enter_again() {
    let mut a = moving_app();
    open_order(&mut a);
    settle(&mut a);
    a.resize(1100, 700, 1.0);
    a.paint();
    assert_eq!(a.next_frame(), None);
}

/// The playlist's menu opened at its fourth row, its first frame painted; its top level.
fn open_playlist_menu(a: &mut App) -> Rect {
    fake::with(|h| {
        h.pl = (1..=50)
            .map(|i| format!("{i}. Artist - Track {i}"))
            .collect();
        h.pl_selected = vec![false; 50];
    });
    fake::fake_menu();
    a.refresh();
    let r = a.playlist_rect().expect("a playlist");
    let (x, y) = ((r.x + 40.0) as i32, (r.y + 3.5 * playlist::ROW_H) as i32);
    a.right_down(x, y);
    a.right_up(x, y, false);
    a.apply_actions();
    a.paint();
    a.ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("the menu")
        .rect()
}

#[test]
fn the_playlist_menu_opened_at_the_pointer_drops_even_when_menus_unfold() {
    let mut a = moving_app();
    assert_eq!(a.look.entrance, Entrance::Unfold);
    let top = open_playlist_menu(&mut a);
    step(&mut a, 60);
    let foot = px(&a, top.cx(), top.bottom() - 4.0);
    settle(&mut a);
    a.key_down(0x1B, Mods::NONE);
    a.paint();
    settle(&mut a);
    assert!(a.ctx.is_none());
    assert_ne!(
        foot,
        px(&a, top.cx(), top.bottom() - 4.0),
        "all of it is there, faint"
    );
}

#[test]
fn a_cascade_closing_at_once_fades_only_its_top_level() {
    let mut a = moving_app();
    open_playlist_menu(&mut a);
    settle(&mut a);
    let row = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("top")
        .row_rect(super::pledit::OWN_ROWS + 3);
    a.mouse_move(row.cx() as i32, row.cy() as i32, false);
    a.dwell_elapsed();
    a.paint();
    settle(&mut a);
    let sub = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(1))
        .expect("the submenu")
        .rect();
    let inside = px(&a, sub.x + 8.0, sub.cy());
    // A press in the status bar closes the whole cascade.
    let y = (a.h - 5.0) as i32;
    a.mouse_down(5, y);
    a.mouse_up(5, y);
    assert!(a.ctx.is_none());
    a.paint();
    step(&mut a, 10);
    assert_ne!(
        px(&a, sub.x + 8.0, sub.cy()),
        inside,
        "the submenu went at once"
    );
}

#[test]
fn a_cascade_over_a_part_painted_alone_still_fades_whole() {
    let mut a = moving_app();
    open_playlist_menu(&mut a);
    settle(&mut a);
    let row = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("top")
        .row_rect(super::pledit::OWN_ROWS + 3);
    a.mouse_move(row.cx() as i32, row.cy() as i32, false);
    a.dwell_elapsed();
    a.paint();
    settle(&mut a);
    let top = a.moving.top_only.clone().expect("a submenu is open");
    // A frame of the bars alone, as while a button of theirs fades.
    a.moving.anim_busy = true;
    a.moving.parts = super::motion::BARS;
    a.moving.step = true;
    let bars = a.step_area().expect("the bars");
    assert!(bars.bottom() < a.moving.drawn.expect("the menu").1.bottom());
    a.paint_if_needed();
    assert!(a.moving.top_only.as_ref() == Some(&top), "the whole of it");
}

#[test]
fn windows_asking_for_less_motion_stops_it_at_any_speed() {
    let mut still = app_with(false, |_| {});
    let mut a = app_with(true, |l| l.base.motion = Speed::Soft);
    a.moving.anim.set_system_reduced(true);
    open_order(&mut still);
    open_order(&mut a);
    assert!(same_frame(&a, &still), "open at once");
    assert_eq!(a.next_frame(), None);
}

#[test]
fn a_seek_glide_lasts_its_own_time_even_while_playback_moves_on_at_soft() {
    let mut a = app_with(true, |l| l.base.motion = Speed::Soft);
    fake::play(10.0, 200.0, false);
    a.refresh();
    a.paint();
    let s = a.geom().seek;
    click(&mut a, Rect::new(s.x + s.w * 0.8, s.y, 1.0, s.h));
    a.mouse_move(0, 600, false);
    a.paint();
    // Ticks every 200 ms from the click on, each a new target before Soft's 250 ms glide is done.
    let mut pos = 160.0;
    for _ in 0..5 {
        step(&mut a, 200);
        pos += 0.2;
        fake::play(pos, 200.0, false);
        a.tick();
        a.paint();
    }
    assert!(!a.moving.anim_busy, "the glide ended");
    assert!(only_seek_steps(&a), "the glide ended");
}

impl App {
    pub(crate) fn test_preferences_selected() -> Self {
        let mut a = moving_app();
        let lay = a.geom();
        a.open_main_menu(&lay);
        a.paint();
        settle(&mut a);
        a.close_menu();
        a.choose(Choice::Preferences);
        a
    }

    pub(crate) fn test_settle_menu(&mut self) {
        self.paint();
        settle(self);
    }
}

#[test]
fn native_preferences_runs_once_after_the_menu_leaves_or_is_hidden() {
    for visible in [true, false] {
        let mut a = App::test_preferences_selected();
        let queued = |a: &App| {
            a.pending
                .iter()
                .filter(|act| matches!(act, Action::Cmd(host::CMD_PREFERENCES)))
                .count()
        };
        assert_eq!(queued(&a), 0);
        assert!(!a.release_menu_dialog(true));
        a.paint();
        if visible {
            assert!(!a.release_menu_dialog(true));
            settle(&mut a);
        }
        assert!(a.release_menu_dialog(visible));
        assert!(!a.release_menu_dialog(visible));
        assert_eq!(queued(&a), 1);
    }
}

#[test]
fn soft_menu_opacity_moves_evenly_and_dismissal_is_brief() {
    check_menu_progress(Speed::Soft, true);
}

#[test]
fn fluent_and_snappy_keep_mains_decelerating_open_and_accelerating_close() {
    for speed in [Speed::Fluent, Speed::Snappy] {
        check_menu_progress(speed, false);
    }
}

fn check_menu_progress(speed: Speed, linear: bool) {
    use mdshared_ui::anim::{Easing, Motion, fluent};
    use std::time::Duration;
    let mut a = app_with(true, |l| {
        l.entrance = Entrance::Drop;
        l.base.motion = speed;
    });
    open_order(&mut a);
    for (name, duration, opening) in [
        ("menu-in", Duration::from_millis(167), true),
        (
            "menu-out",
            Duration::from_millis(if linear { 100 } else { 167 }),
            false,
        ),
    ] {
        let curve = match (linear, opening) {
            (true, _) => Easing::Linear,
            (false, true) => fluent::DECELERATE,
            (false, false) => fluent::ACCELERATE,
        };
        let configured = if opening {
            a.motions().menu_enter
        } else {
            a.motions().exit
        };
        assert_eq!(configured, Motion::tween(speed.scale(duration), curve));
        if !opening {
            a.close_menu();
            a.paint();
        }
        let quarter = speed.scale(duration) / 4;
        for frame in 1..=4 {
            a.moving.clock.advance(quarter / 2);
            a.paint();
            a.moving.clock.advance(quarter - quarter / 2);
            a.paint();
            let t = a.moving.anim.get::<f32>((name, a.moving.menu_gen)).unwrap();
            let progress = curve.at(frame as f32 / 4.0);
            let expected = if opening { progress } else { 1.0 - progress };
            assert!(
                (t - expected).abs() < 0.002,
                "{speed:?} {name} {t} vs {expected}"
            );
        }
        settle(&mut a);
    }
}
