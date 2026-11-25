//! Tests of the menu bar's titles: their access keys, the room they take and where they sit.

use super::*;
use mdshared_text::Bitmap;
use mdshared_ui::gfx::Gfx;

const SIX: [&str; 6] = ["File", "Edit", "View", "Playback", "Library", "Help"];

fn bar(names: &[&str]) -> Bar {
    let mut bmp = Bitmap::new(8, 8);
    let mut gfx = Gfx::new();
    let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
    let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    let mut bar = Bar::new(&names);
    bar.measure(&mut p);
    bar
}

#[test]
fn the_titles_take_foobar2000s_own_access_keys_in_either_case() {
    let b = bar(&SIX);
    for (i, ch) in ['f', 'e', 'v', 'p', 'l', 'h'].into_iter().enumerate() {
        assert_eq!(b.access(ch), Some(i), "{ch}");
        assert_eq!(
            b.access(ch.to_ascii_uppercase()),
            Some(i),
            "{ch} upper case"
        );
    }
    assert_eq!(b.access('x'), None);
    assert_eq!(b.access(' '), None, "Alt+Space stays the system menu's");
    // Two titles with one first letter: the second takes its next free one, as foobar2000 does.
    let b = bar(&["Play", "Pause"]);
    assert_eq!(b.access('p'), Some(0));
    assert_eq!(b.access('a'), Some(1));
}

#[test]
fn an_ampersand_in_a_name_is_shown_and_never_an_access_mark() {
    let b = bar(&["Tools & more"]);
    assert_eq!(b.title(0).as_deref(), Some("Tools & more"));
    assert_eq!(b.access('t'), Some(0));
    assert_eq!(b.access('&'), None);
}

#[test]
fn hidden_the_bar_takes_room_only_while_shown_or_while_a_menu_of_it_is_open() {
    let mut b = bar(&SIX);
    assert_eq!(b.space(MenuBar::Hidden, false), Space::NONE);
    assert!(b.rects(MenuBar::Hidden, false, 0.0, 46.0).is_empty());
    assert_eq!(b.space(MenuBar::Hidden, true).row, ROW_H);
    b.shown = true;
    assert_eq!(b.space(MenuBar::Hidden, false).row, ROW_H);
    assert_eq!(b.rects(MenuBar::Hidden, false, 0.0, 46.0).len(), 6);
}

#[test]
fn on_its_row_the_titles_sit_side_by_side_from_the_inset() {
    let b = bar(&SIX);
    assert_eq!(
        b.space(MenuBar::Row, false),
        Space {
            row: ROW_H,
            inline: 0.0
        }
    );
    let r = b.rects(MenuBar::Row, false, ROW_H, 46.0);
    assert_eq!(r.len(), 6);
    assert_eq!((r[0].x, r[0].y, r[0].h), (ROW_INSET, 0.0, ROW_H));
    for w in r.windows(2) {
        assert_eq!(w[1].x, w[0].right(), "side by side");
        assert!(w[0].w > 2.0 * PAD, "text and its padding");
    }
    assert_eq!(b.rule(MenuBar::Row, ROW_H, 46.0), None);
    assert_eq!(title_at(&r, r[3].cx(), r[3].cy()), Some(3));
    assert_eq!(title_at(&r, r[5].right() + 5.0, 10.0), None);
}

#[test]
fn in_the_toolbar_the_titles_come_first_then_the_rule_and_the_room_they_take() {
    let b = bar(&SIX);
    let s = b.space(MenuBar::Toolbar, false);
    assert_eq!(s.row, 0.0, "no row of its own");
    let r = b.rects(MenuBar::Toolbar, false, 0.0, 46.0);
    assert_eq!((r[0].x, r[0].y, r[0].h), (TOOL_LEFT, 6.0, TOOL_TITLE_H));
    let rule = b.rule(MenuBar::Toolbar, 0.0, 46.0).expect("a rule");
    assert_eq!(rule.x, r[5].right() + TOOL_GAP + SEP_BEFORE);
    assert_eq!((rule.y, rule.h), (13.0, SEP_H));
    // What follows starts after the rule's own room.
    assert_eq!(TOOL_LEFT + s.inline, rule.right() + SEP_AFTER);
}

#[test]
fn a_bar_with_no_titles_takes_nothing_anywhere() {
    let b = bar(&[]);
    for place in [MenuBar::Hidden, MenuBar::Row, MenuBar::Toolbar] {
        assert_eq!(b.space(place, true), Space::NONE);
        assert!(b.rects(place, true, 0.0, 46.0).is_empty());
        assert_eq!(b.rule(place, 0.0, 46.0), None);
    }
    assert_eq!(b.access('f'), None);
}

const ALT: u32 = 0x12;
const F10: u32 = 0x79;
const KEY_A: u32 = 0x41;
const KEY_F: u32 = 0x46;

#[test]
fn alt_pressed_and_let_go_alone_is_a_tap_and_held_with_auto_repeat_still_is() {
    let mut k = AltKeys::default();
    k.down(ALT, false, false);
    k.down(ALT, true, false);
    assert!(k.up_is_tap(ALT, false));
    assert!(!k.up_is_tap(ALT, false), "once");
}

#[test]
fn alt_with_another_key_a_press_or_ctrl_is_no_tap() {
    let mut k = AltKeys::default();
    k.down(ALT, false, false);
    k.down(KEY_F, false, false);
    assert!(!k.up_is_tap(ALT, false), "Alt+F");
    k.down(ALT, false, false);
    k.other_input();
    assert!(
        !k.up_is_tap(ALT, false),
        "a click or the wheel, or Alt+Tab's deactivation"
    );
    // AltGr is Ctrl and right Alt: a Turkish Q layout types with it.
    k.down(ALT, false, true);
    assert!(!k.up_is_tap(ALT, false), "AltGr");
    k.down(ALT, false, false);
    assert!(!k.up_is_tap(ALT, true), "Ctrl held at the release");
}

#[test]
fn a_chord_foobar2000_took_swallows_its_character_and_one_mdplay_used_does_not() {
    let mut k = AltKeys::default();
    k.down(ALT, false, false);
    k.down(KEY_A, false, false);
    k.sys_down_taken(KEY_A, false, true);
    assert_eq!(
        k.sys_char(),
        SysChar::Swallow,
        "Alt+A, Always on Top: no beep"
    );
    assert!(k.up_eaten(KEY_A));
    // After an Alt tap the keyboard is on the titles and mdplay takes Alt+F's press; its
    // character still opens File.
    k.down(KEY_F, false, false);
    k.sys_down_taken(KEY_F, true, false);
    assert_eq!(k.sys_char(), SysChar::Title);
    // A chord nobody took: the character is the titles', then DefWindowProc's.
    k.down(KEY_A, false, false);
    assert_eq!(k.sys_char(), SysChar::Title);
}

#[test]
fn alts_own_press_consumed_by_an_open_menu_still_taps_on_release() {
    let mut k = AltKeys::default();
    k.down(ALT, false, false);
    k.sys_down_taken(ALT, true, false);
    assert!(!k.up_eaten(ALT), "Alt's release is never eaten");
    assert!(
        k.up_is_tap(ALT, false),
        "it closes the menu or leaves the titles"
    );
}

#[test]
fn the_release_of_an_f10_mdplay_took_is_eaten_once() {
    let mut k = AltKeys::default();
    k.down(F10, false, false);
    k.sys_down_taken(F10, true, false);
    assert!(k.up_eaten(F10), "not DefWindowProc's menu mode");
    assert!(!k.up_eaten(F10));
    k.down(F10, false, false);
    assert!(!k.up_eaten(F10), "an F10 nobody took is the system's");
}
