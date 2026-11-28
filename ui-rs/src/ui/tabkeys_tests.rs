//! Tests of the tab strips by keyboard (D-065). Every key goes the way win.rs sends it:
//! `key_down` first, then, when it was not used, foobar2000's shortcuts (none bound in the fake
//! host) and `key_unclaimed`.

use super::tabkeys::FocusId;
use super::*;
use crate::host::fake;

const VK_TAB: u32 = 0x09;
const VK_ESCAPE: u32 = 0x1B;
const VK_END: u32 = 0x23;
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
const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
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

/// A key as win.rs delivers it: `key_down`, then `key_unclaimed` when nothing used it (no
/// foobar2000 shortcut is bound here). True when mdplay used it.
fn key(a: &mut App, vk: u32, mods: Mods) -> bool {
    a.key_down(vk, mods) || a.key_unclaimed(vk, mods)
}

fn queued(a: &mut App) -> Vec<String> {
    std::mem::take(&mut a.pending)
        .iter()
        .map(|x| format!("{x:?}"))
        .collect()
}

/// What is queued, then run as foobar2000 would run it, with its event.
fn run(a: &mut App) -> Vec<String> {
    let q = a.pending.iter().map(|x| format!("{x:?}")).collect();
    a.apply_actions();
    a.event(host::EV_PLAYLISTS, 0.0);
    q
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
    assert!(key(&mut a, VK_TAB, CTRL));
    assert_eq!(queued(&mut a), ["PlsActivate(1)"]);
    assert!(key(&mut a, VK_TAB, CTRL_SHIFT));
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
    assert!(!key(&mut a, VK_TAB, CTRL));
    assert!(a.pending.is_empty());
}

#[test]
fn tab_moves_the_keyboard_from_the_view_to_the_strip_then_the_stack_and_round() {
    let mut a = tabs_app(3);
    assert!(key(&mut a, VK_TAB, Mods::NONE));
    assert_eq!(a.focused_for_test(), Some(FocusId::Playlists));
    assert!(a.focus_ring_rect().is_some(), "the ring shows after a key");
    assert!(key(&mut a, VK_TAB, Mods::NONE));
    assert_eq!(
        a.focused_for_test(),
        Some(FocusId::Stack(0)),
        "on from the strip"
    );
    assert!(key(&mut a, VK_TAB, SHIFT));
    assert_eq!(
        a.focused_for_test(),
        Some(FocusId::Playlists),
        "Shift+Tab goes back"
    );
    assert!(key(&mut a, VK_TAB, Mods::NONE));
    assert!(key(&mut a, VK_TAB, Mods::NONE));
    assert_eq!(
        a.focused_for_test(),
        Some(FocusId::List),
        "round to the view"
    );
    assert_eq!(a.focus_ring_rect(), None, "the view has no tab ring");
    assert!(key(&mut a, VK_TAB, SHIFT));
    assert_eq!(
        a.focused_for_test(),
        Some(FocusId::Stack(0)),
        "back round from the view"
    );
}

#[test]
fn on_the_playlists_strip_the_arrows_switch_playlists_stopping_at_the_ends() {
    let mut a = tabs_app(3);
    key(&mut a, VK_TAB, Mods::NONE);
    assert!(key(&mut a, VK_RIGHT, Mods::NONE));
    assert_eq!(run(&mut a), ["PlsActivate(1)"]);
    assert!(key(&mut a, VK_END, Mods::NONE));
    assert_eq!(run(&mut a), ["PlsActivate(2)"]);
    assert!(key(&mut a, VK_RIGHT, Mods::NONE));
    assert!(
        queued(&mut a).is_empty(),
        "Right on the last: nothing, as a Windows tab strip"
    );
    assert!(key(&mut a, VK_HOME, Mods::NONE));
    assert_eq!(run(&mut a), ["PlsActivate(0)"]);
    assert!(key(&mut a, VK_LEFT, Mods::NONE));
    assert!(queued(&mut a).is_empty(), "Left on the first: nothing");
    assert_eq!(a.focused_for_test(), Some(FocusId::Playlists));
    assert!(key(&mut a, VK_ESCAPE, Mods::NONE));
    assert_eq!(a.focused_for_test(), Some(FocusId::List));
    assert_eq!(a.focus_ring_rect(), None);
}

#[test]
fn on_a_stack_the_arrows_switch_its_tabs_and_ctrl_tab_goes_round_them() {
    let mut a = tabs_app(3);
    key(&mut a, VK_TAB, Mods::NONE);
    key(&mut a, VK_TAB, Mods::NONE);
    assert_eq!(a.focused_for_test(), Some(FocusId::Stack(0)));
    assert_eq!(stack_active(&a), 0);
    assert!(key(&mut a, VK_RIGHT, Mods::NONE));
    assert_eq!(stack_active(&a), 1, "Spectrum");
    assert!(key(&mut a, VK_TAB, CTRL));
    assert_eq!(stack_active(&a), 2, "Ctrl+Tab on the stack: its next tab");
    assert!(queued(&mut a).is_empty(), "the playlists are left alone");
    assert!(key(&mut a, VK_TAB, CTRL));
    assert_eq!(stack_active(&a), 0, "Ctrl+Tab goes round");
    assert!(key(&mut a, VK_TAB, CTRL_SHIFT));
    assert_eq!(stack_active(&a), 2, "and back round");
    assert_eq!(
        a.focused_for_test(),
        Some(FocusId::Stack(0)),
        "the keyboard stays"
    );
}

#[test]
fn a_chord_on_a_strip_is_foobar2000s_and_leaves_the_keyboard_there() {
    let mut a = tabs_app(3);
    key(&mut a, VK_TAB, Mods::NONE);
    for mods in [CTRL, ALT, CTRL_SHIFT] {
        assert!(!a.key_down(VK_RIGHT, mods), "{mods:?}+Right goes on");
        assert!(queued(&mut a).is_empty(), "{mods:?}+Right switches nothing");
        assert_eq!(a.focused_for_test(), Some(FocusId::Playlists));
    }
    assert!(!a.key_down(0x11, Mods::NONE), "Ctrl alone");
    assert_eq!(a.focused_for_test(), Some(FocusId::Playlists));
}

#[test]
fn another_key_on_a_strip_goes_to_the_view_with_the_keyboard() {
    let mut a = tabs_app(3);
    key(&mut a, VK_TAB, Mods::NONE);
    key(&mut a, VK_DOWN, Mods::NONE);
    assert_eq!(a.focused_for_test(), Some(FocusId::List));
    let q = queued(&mut a);
    assert!(
        q.iter().any(|q| q.starts_with("PlSelect")),
        "Down moved the list: {q:?}"
    );
    // Shift with an arrow is the list's range key, not the strip's.
    key(&mut a, VK_TAB, Mods::NONE);
    key(&mut a, VK_RIGHT, SHIFT);
    assert_eq!(a.focused_for_test(), Some(FocusId::List));
    assert!(!queued(&mut a).iter().any(|q| q.starts_with("PlsActivate")));
}

#[test]
fn a_left_right_middle_or_double_press_puts_the_keyboard_back_on_the_view() {
    let presses: [fn(&mut App); 4] = [
        |a| {
            a.mouse_down(600, 690);
            a.mouse_up(600, 690);
        },
        |a| {
            a.right_down(600, 690);
            a.right_up(600, 690, false);
        },
        |a| {
            a.middle_down(600, 690);
            a.middle_up(600, 690);
        },
        |a| {
            a.double_click_mods(600, 690, Mods::NONE);
            a.mouse_up(600, 690);
        },
    ];
    for (n, press) in presses.into_iter().enumerate() {
        let mut a = tabs_app(3);
        key(&mut a, VK_TAB, Mods::NONE);
        assert!(a.focus_ring_rect().is_some());
        a.dirty = false;
        press(&mut a);
        assert_eq!(a.focused_for_test(), Some(FocusId::List), "press {n}");
        assert_eq!(a.focus_ring_rect(), None, "press {n}");
        assert!(a.dirty, "press {n}: the ring's pixels go");
    }
}

#[test]
fn a_press_in_a_hosted_element_hides_the_ring() {
    let mut a = tabs_app(3);
    key(&mut a, VK_TAB, Mods::NONE);
    assert!(a.focus_ring_rect().is_some());
    a.child_pressed();
    assert_eq!(a.focus_ring_rect(), None);
    assert_eq!(a.focused_for_test(), Some(FocusId::List));
}

#[test]
fn the_ring_is_drawn_on_the_active_tab_after_a_key_only() {
    let mut a = tabs_app(3);
    let ring = {
        key(&mut a, VK_TAB, Mods::NONE);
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
fn tab_does_nothing_while_editing_the_layout() {
    let mut a = tabs_app(3);
    a.editing = true;
    key(&mut a, VK_TAB, Mods::NONE);
    key(&mut a, VK_TAB, CTRL);
    assert_eq!(a.focused_for_test(), None);
    assert!(queued(&mut a).is_empty());
}

#[test]
fn tab_or_ctrl_tab_with_a_menu_open_only_closes_the_menu() {
    for mods in [Mods::NONE, CTRL] {
        let mut a = tabs_app(3);
        let m = a.geom().menu;
        a.mouse_move(m.cx() as i32, m.cy() as i32, false);
        a.mouse_down(m.cx() as i32, m.cy() as i32);
        a.mouse_up(m.cx() as i32, m.cy() as i32);
        assert!(a.menu.is_some());
        key(&mut a, VK_TAB, mods);
        assert!(a.menu.is_none(), "{mods:?}: the menu closed");
        assert!(queued(&mut a).is_empty(), "{mods:?}: no playlist switched");
        assert_ne!(
            a.focused_for_test(),
            Some(FocusId::Playlists),
            "{mods:?}: no focus moved"
        );
        // The next Tab is a Tab again.
        assert!(key(&mut a, VK_TAB, mods));
    }
}

#[test]
fn ctrl_tab_with_the_playlists_menu_open_only_closes_it() {
    let mut a = tabs_app(3);
    let (x, y) = {
        let s = a.pls_strip_rect().expect("the strip");
        let r = a.playlists.tab_rect(s, 1);
        (r.cx() as i32, r.cy() as i32)
    };
    a.right_down(x, y);
    a.right_up(x, y, false);
    a.apply_actions();
    assert!(a.ctx.is_some(), "the playlists' menu opened");
    key(&mut a, VK_TAB, CTRL);
    assert!(a.ctx.is_none());
    assert!(!queued(&mut a).iter().any(|q| q.starts_with("PlsActivate")));
}
