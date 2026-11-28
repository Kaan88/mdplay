//! Tests of the tab strips by keyboard (D-065).

use super::tabkeys::FocusId;
use super::*;
use crate::host::fake;

const VK_TAB: u32 = 0x09;
const VK_ESCAPE: u32 = 0x1B;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;

const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
};
const CTRL_SHIFT: Mods = Mods {
    shift: true,
    ctrl: true,
    alt: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    ctrl: false,
    alt: false,
};

/// An app over `n` playlists (the first active), ten items in it, the default layout (a tab
/// stack of three under the view).
fn tabs_app(n: usize) -> App {
    fake::reset();
    fake::fake_playlists(n);
    fake::with(|h| {
        h.pl = (0..10).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 10];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.paint();
    a
}

fn queued(a: &mut App) -> Vec<String> {
    std::mem::take(&mut a.pending)
        .iter()
        .map(|x| format!("{x:?}"))
        .collect()
}

/// The default layout's tab stack: its active tab.
fn stack_active(a: &App) -> usize {
    let solved = a.lay.solve(a.main_rect());
    match &solved.find(&[1, 1]).expect("the stack").kind {
        SolvedKind::Tabs { active, .. } => *active,
        _ => panic!("a tab stack"),
    }
}

#[test]
fn ctrl_tab_switches_to_the_next_playlist_and_ctrl_shift_tab_back_round_the_ends() {
    let mut a = tabs_app(3);
    assert!(a.key_unclaimed(VK_TAB, CTRL));
    assert_eq!(queued(&mut a), ["PlsActivate(1)"]);
    assert!(a.key_unclaimed(VK_TAB, CTRL_SHIFT));
    assert_eq!(
        queued(&mut a),
        ["PlsActivate(2)"],
        "before the first: the last"
    );
    assert_eq!(a.focused_for_test(), None, "Ctrl+Tab moves no focus");
    assert_eq!(a.focus_ring_rect(), None, "and shows no ring");
}

#[test]
fn ctrl_tab_with_one_playlist_and_no_strip_is_left_to_windows() {
    let mut a = tabs_app(1);
    assert!(!a.key_unclaimed(VK_TAB, CTRL));
    assert!(a.pending.is_empty());
}

#[test]
fn tab_moves_the_keyboard_from_the_view_to_the_strip_then_the_stack_and_round() {
    let mut a = tabs_app(3);
    assert!(a.key_unclaimed(VK_TAB, Mods::NONE));
    assert_eq!(a.focused_for_test(), Some(FocusId::Playlists));
    assert!(a.focus_ring_rect().is_some(), "the ring shows after a key");
    assert!(a.key_unclaimed(VK_TAB, Mods::NONE));
    assert_eq!(a.focused_for_test(), Some(FocusId::Stack(0)));
    assert!(a.key_unclaimed(VK_TAB, Mods::NONE));
    assert_eq!(
        a.focused_for_test(),
        Some(FocusId::List),
        "round to the view"
    );
    assert_eq!(a.focus_ring_rect(), None, "the view has no tab ring");
    assert!(a.key_unclaimed(VK_TAB, SHIFT));
    assert_eq!(
        a.focused_for_test(),
        Some(FocusId::Stack(0)),
        "Shift+Tab goes back"
    );
}

#[test]
fn on_the_playlists_strip_the_arrows_switch_playlists_and_escape_gives_the_keyboard_back() {
    let mut a = tabs_app(3);
    a.key_unclaimed(VK_TAB, Mods::NONE);
    assert!(a.key_down(VK_RIGHT, Mods::NONE));
    assert_eq!(queued(&mut a), ["PlsActivate(1)"]);
    assert!(a.key_down(VK_LEFT, Mods::NONE));
    assert_eq!(
        queued(&mut a),
        ["PlsActivate(2)"],
        "Left from the first: the last"
    );
    assert!(a.key_down(VK_HOME, Mods::NONE));
    assert!(
        queued(&mut a).is_empty(),
        "Home on the first changes nothing"
    );
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert_eq!(a.focused_for_test(), Some(FocusId::List));
    assert_eq!(a.focus_ring_rect(), None);
}

#[test]
fn on_a_stack_the_arrows_switch_its_tabs_and_ctrl_tab_does_too() {
    let mut a = tabs_app(3);
    a.key_unclaimed(VK_TAB, Mods::NONE);
    a.key_unclaimed(VK_TAB, Mods::NONE);
    assert_eq!(a.focused_for_test(), Some(FocusId::Stack(0)));
    assert_eq!(stack_active(&a), 0);
    assert!(a.key_down(VK_RIGHT, Mods::NONE));
    assert_eq!(stack_active(&a), 1, "Spectrum");
    assert!(a.key_unclaimed(VK_TAB, CTRL));
    assert_eq!(stack_active(&a), 2, "Ctrl+Tab on the stack: its next tab");
    assert!(queued(&mut a).is_empty(), "the playlists are left alone");
    assert!(a.key_down(VK_RIGHT, Mods::NONE));
    assert_eq!(stack_active(&a), 0, "round");
}

#[test]
fn another_key_on_a_strip_goes_to_the_view_with_the_keyboard() {
    let mut a = tabs_app(3);
    a.key_unclaimed(VK_TAB, Mods::NONE);
    a.key_down(VK_DOWN, Mods::NONE);
    assert_eq!(a.focused_for_test(), Some(FocusId::List));
    let q = queued(&mut a);
    assert!(
        q.iter().any(|q| q.starts_with("PlSelect")),
        "Down moved the list: {q:?}"
    );
}

#[test]
fn a_press_puts_the_keyboard_back_on_the_view_and_hides_the_ring() {
    let mut a = tabs_app(3);
    a.key_unclaimed(VK_TAB, Mods::NONE);
    assert!(a.focus_ring_rect().is_some());
    a.dirty = false;
    a.mouse_down(600, 690);
    a.mouse_up(600, 690);
    assert_eq!(a.focused_for_test(), Some(FocusId::List));
    assert_eq!(a.focus_ring_rect(), None);
    assert!(a.dirty, "the ring's pixels go");
}

#[test]
fn the_ring_is_drawn_on_the_active_tab_after_a_key_only() {
    let mut a = tabs_app(3);
    let ring = {
        a.key_unclaimed(VK_TAB, Mods::NONE);
        a.focus_ring_rect().expect("the ring")
    };
    let b = a.bitmap();
    let px = |b: &mdshared_text::Bitmap, x: f32, y: f32| {
        let i = (y as usize * b.width as usize + x as usize) * 4;
        [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
    };
    // The ring's line runs 2 px outside its box: its left edge, half way down.
    let (x, y) = (ring.x - 2.0, ring.cy());
    let before = px(b, x, y);
    a.paint();
    let after = px(a.bitmap(), x, y);
    assert_ne!(before, after, "the ring is drawn");
    assert_eq!(after, a.skin.pal.accent, "in the accent");
}

#[test]
fn tab_does_nothing_while_editing_the_layout_or_with_a_menu_open() {
    let mut a = tabs_app(3);
    a.editing = true;
    assert!(!a.key_unclaimed(VK_TAB, Mods::NONE));
    a.editing = false;
    let m = a.geom().menu;
    a.mouse_move(m.cx() as i32, m.cy() as i32, false);
    a.mouse_down(m.cx() as i32, m.cy() as i32);
    a.mouse_up(m.cx() as i32, m.cy() as i32);
    assert!(a.menu.is_some());
    assert!(!a.key_unclaimed(VK_TAB, CTRL));
}
