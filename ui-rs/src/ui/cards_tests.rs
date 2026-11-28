//! Tests of the Cards depth (L5): the panes set in from the window's sides and foot and apart from
//! each other, each a rounded card with a hairline border on the bars' tone.

use super::*;
use crate::host::fake;

fn app_at(depth: Depth) -> App {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.look.depth = depth;
    a.apply_look();
    a.mouse_move(0, 0, false);
    a.paint();
    a
}

fn px(a: &App, x: f32, y: f32) -> Rgb {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

fn panes(a: &App) -> (Rect, Rect, Rect, Rect) {
    let s = a.lay.solve(a.main_rect());
    let SolvedKind::Split {
        splitters,
        children,
        ..
    } = &s.kind
    else {
        panic!("the default layout is a split");
    };
    let SolvedKind::Split {
        children: right, ..
    } = &children[1].kind
    else {
        panic!("its right side is a split");
    };
    (children[0].rect, splitters[0], right[0].rect, right[1].rect)
}

#[test]
fn cards_set_the_panes_in_from_the_sides_and_foot_and_apart() {
    let mut a = app_at(Depth::Cards);
    let m = a.geom().main;
    assert_eq!(
        a.main_rect(),
        Rect::new(m.x + 6.0, m.y, m.w - 12.0, m.h - 6.0)
    );
    let (art, gap, _, _) = panes(&a);
    assert_eq!(gap.w, 6.0);
    assert_eq!(gap.x, art.right());
    // A tree read or edited later keeps the room.
    a.set_layout(Layout::default_layout());
    assert_eq!(a.lay.gap(), 6.0);
    // And another depth takes it away.
    a.look.depth = Depth::Tones;
    a.apply_look();
    assert_eq!(a.main_rect(), a.geom().main);
    assert_eq!(a.lay.gap(), crate::layout::SPLIT_W);
}

#[test]
fn a_card_is_rounded_and_bordered_on_the_bars_tone_with_no_hairlines_between() {
    let a = app_at(Depth::Cards);
    let pal = a.skin.pal;
    let (art, gap, list, _) = panes(&a);
    let m = a.geom().main;
    assert_eq!(px(&a, m.x + 2.0, m.cy()), pal.bar, "the window's side");
    assert_eq!(px(&a, art.x, art.y), pal.bar, "a corner, rounded off");
    assert_eq!(px(&a, art.cx(), art.y), pal.line, "the border");
    assert_eq!(px(&a, art.x, art.cy()), pal.line, "the border");
    assert_ne!(px(&a, gap.cx(), gap.cy()), pal.line, "no divider line");
    assert_eq!(
        px(&a, list.cx(), list.y + 60.0),
        pal.page,
        "the pane's own page"
    );
    assert_eq!(
        px(&a, art.cx(), art.y + 20.0),
        pal.page,
        "a placeholder's too"
    );
    let status = a.geom().status;
    assert_ne!(
        px(&a, status.cx(), status.y),
        pal.line,
        "no hairline over the status bar"
    );
    // The other depths keep their lines.
    let t = app_at(Depth::Tones);
    let (_, gap, _, _) = panes(&t);
    assert_eq!(px(&t, gap.cx(), gap.cy()), pal.line);
    assert_eq!(px(&t, status.cx(), status.y), pal.line);
}

#[test]
fn with_cards_a_tab_strip_is_its_cards_page() {
    let a = app_at(Depth::Cards);
    let (_, _, _, tabs) = panes(&a);
    let y = tabs.y + 8.0;
    assert_eq!(px(&a, tabs.right() - 20.0, y), a.skin.pal.page);
    let t = app_at(Depth::Tones);
    let (_, _, _, tabs) = panes(&t);
    assert_eq!(px(&t, tabs.right() - 20.0, tabs.y + 8.0), t.skin.pal.bar);
}

#[test]
fn a_divider_between_cards_is_dragged_by_the_pointer() {
    let mut a = app_at(Depth::Cards);
    let (art, gap, _, _) = panes(&a);
    a.mouse_down(gap.cx() as i32, gap.cy() as i32);
    assert!(a.split_drag.is_some());
    a.mouse_move((gap.cx() + 100.0) as i32, gap.cy() as i32, true);
    a.mouse_up((gap.cx() + 100.0) as i32, gap.cy() as i32);
    let (after, gap2, _, _) = panes(&a);
    assert!(
        (after.w - art.w - 100.0).abs() < 1.0,
        "{} -> {}",
        art.w,
        after.w
    );
    assert_eq!(gap2.w, 6.0);
}

fn dark(c: Rgb) -> u32 {
    c.iter().map(|&v| u32::from(v)).sum()
}

#[test]
fn a_look_saved_with_cards_starts_with_the_room_between_panes() {
    fake::reset();
    let mut look = crate::look::Look::default();
    look.depth = Depth::Cards;
    fake::with(|h| h.look = look.to_text());
    let a = App::new(1.0, 1100, 700);
    assert_eq!(a.skin.depth, Depth::Cards);
    assert_eq!(a.lay.gap(), 6.0);
}

#[test]
fn esc_during_a_divider_drag_while_editing_keeps_the_room_between_cards() {
    let mut a = app_at(Depth::Cards);
    a.enter_edit();
    a.paint();
    let (_, gap, _, _) = panes(&a);
    let (x, y) = (gap.cx() as i32, gap.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x + 60, y, true);
    assert!(a.split_drag.is_some(), "a divider drag");
    assert!(a.key_down(0x1B, Mods::default()));
    assert!(a.split_drag.is_none());
    assert_eq!(a.lay.gap(), 6.0);
    let (_, back, _, _) = panes(&a);
    assert_eq!(back, gap, "put back as it was");
}

#[test]
fn with_cards_no_hairline_ends_the_bars() {
    let a = app_at(Depth::Cards);
    let y = a.geom().main.y - 1.0;
    assert_eq!(px(&a, 3.0, y), a.skin.pal.bar);
    let t = app_at(Depth::Tones);
    assert_eq!(px(&t, 3.0, y), t.skin.pal.line, "flat tones keep it");
}

#[test]
fn a_card_casts_a_shadow_that_follows_its_rounded_corners() {
    let mut a = app_at(Depth::Cards);
    a.look.base.scheme = mdshared_ui::appearance::Scheme::Light;
    a.apply_look();
    a.paint();
    let bar = a.skin.pal.bar;
    let (art, _, _, _) = panes(&a);
    let below = px(&a, art.cx(), art.bottom() + 1.0);
    assert!(dark(below) < dark(bar), "under the card: {below:?}");
    // The wedge outside a bottom corner's arc is shaded too, as `box-shadow` follows the radius.
    let wedge = px(&a, art.x + 1.0, art.bottom() - 1.0);
    assert!(dark(wedge) < dark(bar), "the corner: {wedge:?}");
}

#[test]
fn choosing_cards_reads_the_playlist_rows_again() {
    let mut a = app_at(Depth::Tones);
    fake::with(|h| {
        h.pl = (1..=200).map(|i| format!("{i}. Track")).collect();
        h.pl_selected = vec![false; 200];
        h.pl_focus = -1;
        h.pl_playing = -1;
    });
    a.refresh();
    fake::with(|h| h.calls.clear());
    a.look.depth = Depth::Cards;
    a.apply_look();
    let calls = fake::with(|h| h.calls.clone());
    assert!(
        calls.iter().any(|c| c.starts_with("pl_sel")),
        "the rows of the smaller view: {calls:?}"
    );
}

#[test]
fn a_pane_rising_into_its_card_stays_inside_it() {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.moving.in_tests = true;
    a.look.depth = Depth::Cards;
    a.apply_look();
    a.mouse_move(0, 600, false);
    a.paint();
    let (_, _, _, stack) = panes(&a);
    let s = a.lay.solve(a.main_rect());
    let SolvedKind::Split { children, .. } = &s.kind else {
        panic!("the default layout is a split");
    };
    let SolvedKind::Split {
        children: right, ..
    } = &children[1].kind
    else {
        panic!("its right side is a split");
    };
    let SolvedKind::Tabs { tabs, .. } = &right[1].kind else {
        panic!("a tab stack at its foot");
    };
    let other = tabs[1];
    // The gap under the card, where a pane 4 px below its place would show.
    let at = |a: &App| [1.0, 3.0].map(|d| px(a, stack.cx(), stack.bottom() + d));
    let before = at(&a);
    let (x, y) = (other.cx() as i32, other.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.mouse_move(0, 600, false);
    // Every frame of the rise, while it is seen and still below its place.
    for ms in (10..=60).step_by(10) {
        a.moving.clock.advance_ms(10);
        a.paint();
        assert!(
            a.moving
                .anim
                .get::<f32>(("pane-in", &vec![1usize, 1], 1usize))
                .is_some_and(|k| k < 1.0),
            "the pane is rising at {ms} ms"
        );
        assert_eq!(at(&a), before, "nothing drawn in the gap at {ms} ms");
    }
}

#[test]
fn layout_editing_frames_follow_a_cards_corners() {
    let mut a = app_at(Depth::Cards);
    a.enter_edit();
    a.paint();
    let (art, _, _, _) = panes(&a);
    let accent = a.skin.pal.accent;
    assert_ne!(
        px(&a, art.x + 1.0, art.y + 1.0),
        accent,
        "the corner is round"
    );
    assert_eq!(px(&a, art.cx(), art.y + 1.0), accent, "the frame's edge");
    let mut t = app_at(Depth::Tones);
    t.enter_edit();
    t.paint();
    let (art, _, _, _) = panes(&t);
    assert_eq!(px(&t, art.x + 1.0, art.y + 1.0), accent, "square elsewhere");
}

#[test]
fn a_dividers_highlight_has_round_ends() {
    let mut a = app_at(Depth::Cards);
    let (_, gap, _, _) = panes(&a);
    a.mouse_move(gap.cx() as i32, gap.cy() as i32, false);
    a.paint();
    let hl = divider_highlight(Dir::H, gap);
    let accent = a.skin.pal.accent;
    assert_eq!(px(&a, hl.cx(), hl.cy()), accent, "lit");
    assert_ne!(px(&a, hl.x, hl.y), accent, "a round end");
}

#[test]
fn a_drop_preview_over_a_card_takes_its_corners() {
    let mut a = app_at(Depth::Cards);
    a.enter_edit();
    a.paint();
    let area = a.main_rect();
    let (chip, _) = a
        .edit_handles()
        .into_iter()
        .find(|(h, _)| h.element == "album-art")
        .expect("a chip");
    let chip = chip.rect;
    let stack = a.lay.solve(area).find(&[1, 1]).expect("the tab stack").rect;
    let (x, y) = (chip.cx() as i32, chip.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x + 12, y + 12, true);
    a.mouse_move((stack.right() - 20.0) as i32, stack.cy() as i32, true);
    a.paint();
    assert!(a.edit_drag.as_ref().is_some_and(|d| d.target.is_some()));
    let accent = a.skin.pal.accent;
    assert_eq!(
        px(&a, stack.right() - 1.0, stack.bottom() - 1.0),
        a.skin.pal.bar,
        "the card's corner stays round"
    );
    assert_eq!(px(&a, stack.right() - 1.0, stack.cy()), accent, "the edge");
}

#[test]
fn with_cards_a_rising_pane_fades_in_over_its_cards_page() {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.moving.in_tests = true;
    a.look.depth = Depth::Cards;
    a.apply_look();
    a.mouse_move(0, 600, false);
    a.paint();
    let (_, _, _, stack) = panes(&a);
    let s = a.lay.solve(a.main_rect());
    let SolvedKind::Split { children, .. } = &s.kind else {
        panic!("a split");
    };
    let SolvedKind::Split {
        children: right, ..
    } = &children[1].kind
    else {
        panic!("a split");
    };
    let SolvedKind::Tabs { tabs, content, .. } = &right[1].kind else {
        panic!("a tab stack");
    };
    let (other, content) = (tabs[1], *content);
    let (x, y) = (other.cx() as i32, other.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.mouse_move(0, 600, false);
    a.moving.clock.advance_ms(10);
    a.paint();
    // Barely in yet: what shows is the page under it, not the bars' tone.
    let at = px(&a, content.x + 30.0, content.y + 30.0);
    assert!(stack.h > 0.0);
    assert_eq!(at, a.skin.pal.page, "{at:?}");
}
