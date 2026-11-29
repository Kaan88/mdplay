//! Tests of the playlist menu's tree and cascade: no window, no foobar2000, a `Painter` over a
//! `Bitmap` for the placement.

use super::*;
use crate::ui::Mods;
use mdshared_text::Bitmap;
use mdshared_ui::gfx::Gfx;
use mdshared_ui::menu::access_key_of;

fn area() -> Rect {
    Rect::new(0.0, 0.0, 800.0, 600.0)
}

fn cmd(depth: usize, id: u32, label: &str) -> CtxRow {
    CtxRow {
        kind: CtxKind::Command(id),
        depth,
        enabled: true,
        checked: false,
        radio: false,
        label: label.to_string(),
    }
}

fn popup(depth: usize, label: &str) -> CtxRow {
    CtxRow {
        kind: CtxKind::Popup,
        depth,
        enabled: true,
        checked: false,
        radio: false,
        label: label.to_string(),
    }
}

fn sep(depth: usize) -> CtxRow {
    CtxRow {
        kind: CtxKind::Separator,
        depth,
        enabled: true,
        checked: false,
        radio: false,
        label: String::new(),
    }
}

/// The cascade for `rows`, placed in `area` as a painting would.
fn laid(rows: &[CtxRow], x: f32, y: f32, keyboard: bool) -> Cascade {
    let mut c = Cascade::new(tree(rows).expect("a tree"), x, y, keyboard).expect("a menu");
    lay(&mut c, area());
    c
}

fn lay(c: &mut Cascade, a: Rect) {
    let mut bmp = Bitmap::new(800, 600);
    let mut gfx = Gfx::new();
    let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
    c.layout(&mut p, a);
}

/// The row centre of level `k`, in logical px.
fn row_xy(c: &Cascade, k: usize, row: usize) -> (f32, f32) {
    let r = c.menu(k).expect("the level").row_rect(row);
    (r.cx(), r.cy())
}

/// A cascade whose top level has `Sort` (a popup with two commands) and three commands.
fn sample() -> Cascade {
    laid(
        &[
            cmd(0, 0, "Play"),
            cmd(0, 1, "Remove"),
            popup(0, "Sort"),
            cmd(1, 2, "Sort by artist"),
            cmd(1, 3, "Sort by album"),
            cmd(0, 4, "Properties"),
        ],
        100.0,
        60.0,
        false,
    )
}

#[test]
fn rows_become_a_tree_of_commands_popups_and_separators() {
    let rows = [
        cmd(0, 0, "Play"),
        popup(0, "Sort"),
        cmd(1, 3, "Sort by artist"),
        cmd(1, 4, "Sort by album"),
        sep(0),
        cmd(0, 1, "Remove"),
    ];
    let root = tree(&rows).expect("a menu");
    assert_eq!(root.nodes.len(), 3);
    assert_eq!(root.nodes[0].kind, Entry::Command(0));
    assert_eq!(root.nodes[0].label, "Play");
    assert_eq!(root.nodes[1].label, "Sort");
    match &root.nodes[1].kind {
        Entry::Sub(sub) => {
            assert_eq!(sub.nodes.len(), 2, "the children sit under the popup");
            assert_eq!(sub.nodes[0].kind, Entry::Command(3));
            assert_eq!(sub.nodes[1].kind, Entry::Command(4));
        }
        Entry::Command(_) => panic!("Sort is a popup"),
    }
    // The rule folded into the item after it, not into a node of its own.
    assert_eq!(root.nodes[2].kind, Entry::Command(1));
    assert!(root.nodes[2].sep_before);
}

#[test]
fn a_malformed_row_list_is_refused() {
    // The first row is not the top level.
    assert!(tree(&[cmd(1, 0, "x")]).is_none());
    // A jump of two depths.
    assert!(tree(&[popup(0, "a"), cmd(2, 0, "x")]).is_none());
    // Children under a command.
    assert!(tree(&[popup(0, "a"), cmd(1, 0, "b"), cmd(2, 1, "c")]).is_none());
    // Children under a separator.
    assert!(tree(&[cmd(0, 0, "a"), sep(0), cmd(1, 1, "b")]).is_none());
    // A depth at the cap.
    assert!(tree(&[cmd(CTX_DEPTH_MAX, 0, "x")]).is_none());
    // A command under a command two levels down, an unknown shape: refused, never a panic.
    assert!(tree(&[popup(0, "a"), popup(1, "b"), cmd(3, 0, "c")]).is_none());
}

#[test]
fn separators_fold_into_the_next_item_and_edge_ones_are_dropped() {
    // First in its level: dropped.
    let root = tree(&[sep(0), cmd(0, 0, "a")]).expect("a menu");
    assert_eq!(root.nodes.len(), 1);
    assert!(!root.nodes[0].sep_before);
    // Two in a row: one rule.
    let root = tree(&[cmd(0, 0, "a"), sep(0), sep(0), cmd(0, 1, "b")]).expect("a menu");
    assert_eq!(root.nodes.len(), 2);
    assert!(root.nodes[1].sep_before);
    // Last in its level: dropped.
    let root = tree(&[cmd(0, 0, "a"), sep(0)]).expect("a menu");
    assert_eq!(root.nodes.len(), 1);
    // Each level folds its own rules, and a rule after a popup's children belongs to the parent.
    let root = tree(&[
        popup(0, "p"),
        sep(1),
        cmd(1, 0, "c"),
        sep(0),
        cmd(0, 1, "d"),
    ])
    .expect("a menu");
    match &root.nodes[0].kind {
        Entry::Sub(sub) => {
            assert_eq!(sub.nodes.len(), 1);
            assert!(
                !sub.nodes[0].sep_before,
                "a rule first in the submenu is dropped"
            );
        }
        Entry::Command(_) => panic!("p is a popup"),
    }
    assert!(root.nodes[1].sep_before, "the parent's rule folds into d");
}

#[test]
fn an_empty_popup_is_disabled() {
    let c = laid(&[popup(0, "Empty"), cmd(0, 0, "Play")], 10.0, 10.0, false);
    let menu = c.menu(0).expect("the top level");
    assert!(
        !menu.items[0].enabled,
        "a popup with no children is disabled"
    );
    assert!(menu.items[1].enabled);
}

#[test]
fn flags_make_disabled_and_checked_items() {
    let mut off = cmd(0, 0, "Off");
    off.enabled = false;
    let mut on = cmd(0, 1, "On");
    on.checked = true;
    let c = laid(&[off, on], 10.0, 10.0, false);
    let menu = c.menu(0).expect("the top level");
    assert!(!menu.items[0].enabled);
    assert!(!menu.items[0].checked);
    assert!(menu.items[1].enabled);
    assert!(menu.items[1].checked, "a checked command shows its mark");
    assert!(menu.items[1].checkable, "and the menu keeps room for it");
    assert!(
        !menu.items[0].checkable,
        "an unchecked toggle is not checkable: it shows no mark in the column the checked one keeps"
    );
}

#[test]
fn a_radio_group_with_nothing_chosen_keeps_no_mark_column() {
    // Layouts after a divider drag, or an art size not in the list: one of several, none chosen.
    // The toolkit keeps the check column for any radio row, so such a group is made of plain
    // rows and the menu reserves no column, as before D-090.
    // Labels long enough that the menu is wider than its least width, so the column shows.
    let mut rows: Vec<CtxRow> = [
        "Small, about a third of the row's height",
        "Medium, about half of the row's height",
        "Large, the whole of the row's height",
    ]
    .iter()
    .enumerate()
    .map(|(i, l)| cmd(0, i as u32, l))
    .collect();
    for r in &mut rows {
        r.radio = true;
    }
    let none = laid(&rows, 10.0, 10.0, false);
    let menu = none.menu(0).expect("the top level");
    assert!(
        (0..3).all(|i| !menu.is_radio(i) && !menu.items[i].checkable),
        "no row reserves the mark column"
    );
    let narrow = menu.rect().w;
    rows[1].checked = true;
    let one = laid(&rows, 10.0, 10.0, false);
    let menu = one.menu(0).expect("the top level");
    assert!(
        (0..3).all(|i| menu.is_radio(i)),
        "the chosen group is radio"
    );
    assert!(menu.items[1].checked && !menu.items[0].checked);
    assert!(
        menu.rect().w > narrow,
        "the column is kept once one is chosen"
    );
}

#[test]
fn a_rule_ends_a_radio_group() {
    // Two groups in one level: only the one with a chosen row carries the radio mark.
    let mut rows = vec![
        cmd(0, 0, "A"),
        cmd(0, 1, "B"),
        sep(0),
        cmd(0, 2, "C"),
        cmd(0, 3, "D"),
    ];
    for r in &mut rows {
        r.radio = true;
    }
    rows[4].checked = true;
    let c = laid(&rows, 10.0, 10.0, false);
    let menu = c.menu(0).expect("the top level");
    assert!(
        !menu.is_radio(0) && !menu.is_radio(1),
        "nothing chosen above the rule"
    );
    assert!(menu.is_radio(2) && menu.is_radio(3), "one chosen below it");
}

#[test]
fn a_checked_radio_item_shows_the_dot_not_the_check() {
    // foobar2000's Playback > Order: one order of several, the chosen one radio-checked (D-063).
    let mut off = cmd(0, 0, "Default");
    off.radio = true;
    let mut on = cmd(0, 1, "Shuffle (tracks)");
    on.checked = true;
    on.radio = true;
    let c = laid(&[off, on], 10.0, 10.0, false);
    let menu = c.menu(0).expect("the top level");
    // The toolkit's radio mark (D-090): a radio row, chosen, draws the dot, not the check.
    assert!(menu.is_radio(1), "the dot, not the check");
    assert!(menu.items[1].checked, "chosen");
    assert!(menu.items[1].icon.is_empty(), "no icon of mdplay's own");
    assert!(menu.is_radio(0), "an unchosen one of the group");
    assert!(!menu.items[0].checked, "shows nothing");
    assert!(menu.items[0].icon.is_empty());
}

#[test]
fn a_radio_row_keeps_its_dot_when_the_level_is_flipped_at_the_window_edge() {
    // Near the window's corner the level is made again on the pointer's other side; its rows
    // keep their kind of mark: the chosen order stays a radio dot, not a check (D-090).
    let mut rows: Vec<CtxRow> = (0..12)
        .map(|i| cmd(0, i, &format!("Command {i}")))
        .collect();
    rows[3].checked = true;
    rows[3].radio = true;
    rows[5].checked = true;
    let mut c = Cascade::new(tree(&rows).expect("a tree"), 795.0, 597.0, false).expect("a menu");
    lay(&mut c, area());
    let menu = c.menu(0).expect("the top level");
    assert!(menu.rect().right() <= 795.5, "the level was flipped");
    assert!(menu.is_radio(3) && menu.items[3].checked, "the dot");
    assert!(
        !menu.is_radio(5) && menu.items[5].checked,
        "a toggle keeps its check"
    );
    assert!((0..12).filter(|&i| i != 3).all(|i| !menu.is_radio(i)));
}

#[test]
fn a_tab_in_a_name_is_the_shortcut_hint() {
    let root = tree(&[cmd(0, 0, "Properties\tAlt+Enter"), cmd(0, 1, "Plain")]).expect("a menu");
    assert_eq!(root.nodes[0].label, "Properties");
    assert_eq!(root.nodes[0].hint, "Alt+Enter");
    assert_eq!(root.nodes[1].hint, "");
    let c = laid(
        &[cmd(0, 0, "Properties\t  Ctrl+K  "), cmd(0, 1, "Plain")],
        10.0,
        10.0,
        false,
    );
    let menu = c.menu(0).expect("the top level");
    assert_eq!(menu.items[0].hint, "Ctrl+K", "the hint is trimmed");
    assert_eq!(menu.items[1].hint, "");
}

#[test]
fn access_keys_follow_foobar2000s_rule() {
    let keys = |labels: &[&str]| {
        let v: Vec<String> = labels.iter().map(|s| s.to_string()).collect();
        auto_access(&v)
    };
    // Word initials first, then the first unused letter anywhere in the label (foobar2000's
    // own second pass).
    assert_eq!(keys(&["Play", "Stop", "Save"]), ["&Play", "&Stop", "S&ave"]);
    // Case-insensitively: `c` is taken by Copy, so copy takes `o`.
    assert_eq!(keys(&["Copy", "copy"]), ["&Copy", "c&opy"]);
    // Digits count.
    assert_eq!(keys(&["a1", "a2", "A3"]), ["&a1", "a&2", "A&3"]);
    // A label with no letter or digit gets none.
    assert_eq!(keys(&["()", "-"]), ["()", "-"]);
    // A literal `&` (escaped) is never chosen.
    assert_eq!(keys(&["Rock && Roll"]), ["&Rock && Roll"]);
    // Each level takes its own letters: the submenu may reuse the parent's.
    let root = tree(&[
        popup(0, "Sort"),
        cmd(1, 0, "Play"),
        cmd(1, 1, "Pause"),
        cmd(0, 0, "Play"),
    ])
    .expect("a menu");
    let c = Cascade::new(root, 10.0, 10.0, false).expect("a menu");
    let top = c.menu(0).expect("the top level");
    assert_eq!(top.items[0].label, "&Sort");
    assert_eq!(top.items[1].label, "&Play");
    // The submenu starts its own count, from its own items in their own order.
    let mut c = c;
    lay(&mut c, area());
    let (x, y) = row_xy(&c, 0, 0);
    c.press(x, y);
    assert_eq!(c.release(x, y), Pick::Changed);
    let sub = c.menu(1).expect("the submenu");
    assert_eq!(
        sub.items[0].label, "&Play",
        "the submenu starts its own count"
    );
    assert_eq!(sub.items[1].label, "P&ause");
}

#[test]
fn an_ampersand_in_a_name_is_drawn_as_itself() {
    let c = laid(&[cmd(0, 0, "Rock & Roll test")], 10.0, 10.0, false);
    let item = &c.menu(0).expect("the top level").items[0];
    assert_eq!(item.label, "&Rock && Roll test", "escaped, then marked");
    assert_eq!(drawn(&item.label), "Rock & Roll test");
    assert_eq!(access_key_of(&item.label), Some('R'), "no key on the &");
}

#[test]
fn resting_on_a_popup_item_opens_its_submenu_after_the_dwell() {
    let mut c = sample();
    let (x, y) = row_xy(&c, 0, 2); // Sort
    assert!(c.pointer(x, y), "the row lights up");
    assert_eq!(c.hover(), Some(2));
    assert_eq!(c.levels(), 1, "nothing opened on the move");
    assert_eq!(
        c.dwell_key(),
        Some((0, 2)),
        "the timer is armed for this row"
    );
    assert!(c.dwell_elapsed());
    assert_eq!(c.levels(), 2, "the rest opened the submenu");
    assert_eq!(c.menu(1).expect("the submenu").hover, None, "unlit");
    assert_eq!(c.dwell_key(), None);
    // The row whose submenu is open keeps no dwell while the pointer stays on it.
    c.pointer(x, y);
    assert_eq!(c.dwell_key(), None);
    assert!(!c.dwell_elapsed());
}

#[test]
fn crossing_another_row_keeps_the_open_submenu_until_the_pointer_rests() {
    let mut c = sample();
    let (x, y) = row_xy(&c, 0, 2);
    c.pointer(x, y);
    c.dwell_elapsed();
    assert_eq!(c.levels(), 2);
    // Across another row of the parent: the submenu stays, and a rest on the new row would
    // replace it.
    let (x, y) = row_xy(&c, 0, 3); // Properties, a command
    c.pointer(x, y);
    assert_eq!(c.levels(), 2, "the move alone closes nothing");
    assert_eq!(c.dwell_key(), Some((0, 3)));
    assert!(c.dwell_elapsed());
    assert_eq!(
        c.levels(),
        1,
        "a command has no submenu: the old one closed"
    );
    // And across a gap between rows: the highlight clears and nothing is pending.
    let r = c.menu(0).expect("the top level").row_rect(0);
    let gap = r.y - 1.0;
    assert!(c.pointer(r.x + 20.0, gap));
    assert_eq!(c.hover(), None);
    assert_eq!(c.dwell_key(), None);
}

#[test]
fn the_parent_item_stays_lit_while_the_pointer_is_in_the_submenu() {
    let mut c = sample();
    let (x, y) = row_xy(&c, 0, 2);
    c.pointer(x, y);
    c.dwell_elapsed();
    // A repaint places the submenu; only then are its rows where they are drawn.
    lay(&mut c, area());
    let (sx, sy) = row_xy(&c, 1, 1);
    assert!(c.pointer(sx, sy));
    assert_eq!(
        c.menu(0).expect("the top level").hover,
        Some(2),
        "still lit"
    );
    assert_eq!(c.hover(), Some(1), "the submenu's own row");
    assert_eq!(c.dwell_key(), None);
}

#[test]
fn a_click_on_a_popup_opens_it_at_once_and_on_a_command_runs_it() {
    let mut c = sample();
    let (x, y) = row_xy(&c, 0, 2);
    assert!(c.press(x, y));
    assert_eq!(
        c.release(x, y),
        Pick::Changed,
        "a popup opens on the release"
    );
    assert_eq!(c.levels(), 2);
    // A command runs; the release is the same call for the left and the right button, as a native
    // menu takes either.
    let mut c = sample();
    let (x, y) = row_xy(&c, 0, 0);
    assert!(c.press(x, y));
    assert_eq!(c.release(x, y), Pick::Run(0));
    // A release over padding runs nothing.
    let mut c = sample();
    let r = c.menu(0).expect("the top level").rect();
    assert!(c.press(r.cx(), r.y + 1.0));
    assert_eq!(c.release(r.cx(), r.y + 1.0), Pick::None);
    // And so does one outside every menu.
    assert_eq!(c.release(1.0, 599.0), Pick::None);
}

#[test]
fn a_disabled_item_is_never_lit_or_run() {
    let mut off = cmd(0, 1, "Off");
    off.enabled = false;
    let mut c = laid(&[cmd(0, 0, "On"), off], 10.0, 10.0, false);
    let (x, y) = row_xy(&c, 0, 1);
    assert!(c.press(x, y), "the press is inside the menu");
    assert_eq!(c.hover(), None, "a disabled row is not lit");
    assert_eq!(c.release(x, y), Pick::None);
    assert_eq!(c.levels(), 1);
}

#[test]
fn right_opens_left_and_escape_close_one_level_and_escape_at_the_top_closes() {
    // Right on a lit popup opens it.
    let mut c = sample();
    let (x, y) = row_xy(&c, 0, 2);
    c.pointer(x, y);
    assert_eq!(c.key(0x27, Mods::NONE), Pick::Changed);
    assert_eq!(c.levels(), 2);
    assert_eq!(c.hover(), Some(0), "the first item is lit");
    // Left closes one level, and Escape at the top closes the menu.
    assert_eq!(c.key(0x25, Mods::NONE), Pick::Changed);
    assert_eq!(c.levels(), 1);
    assert_eq!(c.key(0x1B, Mods::NONE), Pick::Close);
    // Escape one level down closes that level only.
    let (x, y) = row_xy(&c, 0, 2);
    c.pointer(x, y);
    c.key(0x27, Mods::NONE);
    assert_eq!(c.key(0x1B, Mods::NONE), Pick::Changed);
    assert_eq!(c.levels(), 1);
    // A key that is no menu key is passed on.
    assert_eq!(c.key(0x70, Mods::NONE), Pick::Pass); // F1
}

#[test]
fn up_down_home_end_skip_disabled_items() {
    let mut off = cmd(0, 0, "Off");
    off.enabled = false;
    let mut c = laid(&[off, cmd(0, 1, "One"), cmd(0, 2, "Two")], 10.0, 10.0, true);
    assert_eq!(
        c.hover(),
        Some(1),
        "the first enabled item, lit by the keyboard"
    );
    c.key(0x28, Mods::NONE); // Down
    assert_eq!(c.hover(), Some(2));
    c.key(0x28, Mods::NONE);
    assert_eq!(c.hover(), Some(1), "wraps past the disabled first row");
    c.key(0x24, Mods::NONE); // Home
    assert_eq!(c.hover(), Some(1));
    c.key(0x23, Mods::NONE); // End
    assert_eq!(c.hover(), Some(2));
    assert_eq!(
        c.key(0x0D, Mods::NONE),
        Pick::Run(2),
        "Enter runs the lit row"
    );
}

#[test]
fn an_access_key_runs_a_command_or_opens_a_popup_and_shows_the_underlines() {
    let mut c = sample();
    assert!(!c.cues(), "opened by the mouse: no underlines");
    // The letter's key-down is consumed and does nothing; the character comes as WM_CHAR.
    assert_eq!(c.key(0x50, Mods::NONE), Pick::None);
    assert!(c.cues(), "a key shows the underlines");
    assert_eq!(c.char_in('p'), Pick::Run(0), "P is Play's");
    let mut c = sample();
    assert_eq!(c.char_in('s'), Pick::Changed, "S opens Sort");
    assert_eq!(c.levels(), 2);
    assert_eq!(c.hover(), Some(0), "its first item lit");
    assert_eq!(c.char_in('b'), Pick::Run(3), "B is Sort by album's");
    assert_eq!(c.char_in('z'), Pick::None, "no item has Z");
}

#[test]
fn a_menu_opened_by_mouse_hides_the_underlines_until_a_key_is_used() {
    let rows = [cmd(0, 0, "Play"), cmd(0, 1, "Stop")];
    let pixels = |c: &mut Cascade| {
        let mut bmp = Bitmap::new(800, 600);
        let mut gfx = Gfx::new();
        let pal = crate::theme::palette();
        {
            let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
            c.draw(&mut p, &pal, area());
        }
        bmp.pixels
    };
    let mut mouse = Cascade::new(tree(&rows).expect("a tree"), 100.0, 60.0, false).expect("a menu");
    let plain = pixels(&mut mouse);
    // The same state again draws the same picture: the underlines are off, not accidental.
    let mut again = Cascade::new(tree(&rows).expect("a tree"), 100.0, 60.0, false).expect("a menu");
    assert!(!again.cues());
    assert_eq!(pixels(&mut again), plain);
    // Left at the top level changes nothing but the convention: the underlines appear.
    assert_eq!(mouse.key(0x25, Mods::NONE), Pick::None);
    assert_eq!(mouse.hover(), None, "still nothing lit");
    assert!(mouse.cues());
    assert_ne!(pixels(&mut mouse), plain, "the marks are underlined now");
    // A keyboard menu has them from the start.
    let keyboard = Cascade::new(tree(&rows).expect("a tree"), 100.0, 60.0, true).expect("a menu");
    assert!(keyboard.cues());
}

#[test]
fn the_top_level_opens_left_of_and_above_the_pointer_near_the_window_edges() {
    let rows: Vec<CtxRow> = (0..12)
        .map(|i| cmd(0, i, &format!("Command {i}")))
        .collect();
    // Low and right in the window: it hangs from the pointer's other side.
    let mut c = Cascade::new(tree(&rows).expect("a tree"), 795.0, 597.0, true).expect("a menu");
    lay(&mut c, area());
    let r = c.menu(0).expect("the top level").rect();
    assert!(r.right() <= 795.5 && r.right() > 700.0, "{r:?}");
    assert!(r.bottom() <= 597.5 && r.bottom() > 400.0, "{r:?}");
    // A keyboard menu keeps its first lit item and its access keys through the rebuild.
    assert_eq!(c.hover(), Some(0), "the flip kept the highlight");
    assert_eq!(c.char_in('c'), Pick::Run(0), "and the access keys");
    // A menu that fits keeps the pointer's own corner.
    let mut c = Cascade::new(tree(&rows).expect("a tree"), 100.0, 60.0, false).expect("a menu");
    lay(&mut c, area());
    let r = c.menu(0).expect("the top level").rect();
    assert_eq!((r.x, r.y), (100.0, 60.0));
}

#[test]
fn a_submenu_lines_up_with_its_item_and_opens_left_when_the_right_is_full() {
    // Room on the right: the first row lines up with its item.
    let mut c = sample();
    let (x, y) = row_xy(&c, 0, 2);
    c.press(x, y);
    c.release(x, y);
    lay(&mut c, area());
    let parent = c.menu(0).expect("the top level").row_rect(2);
    let sub = c.menu(1).expect("the submenu").rect();
    assert_eq!(
        c.menu(1).expect("the submenu").row_rect(0).y,
        parent.y,
        "the first row lines up with the item"
    );
    assert!(sub.x > c.menu(0).expect("the top level").rect().right() - 4.0);
    // Near the right edge the submenu opens on the parent's left instead: the parent is pushed
    // left to fit, and what is left of its right edge has no room for a menu.
    let narrow = Rect::new(0.0, 0.0, 500.0, 600.0);
    let rows = [
        cmd(0, 0, "Play"),
        cmd(0, 1, "Remove"),
        popup(0, "Sort"),
        cmd(1, 2, "Sort by artist"),
        cmd(1, 3, "Sort by album"),
        cmd(0, 4, "Properties"),
    ];
    let mut c = Cascade::new(tree(&rows).expect("a tree"), 480.0, 60.0, false).expect("a menu");
    let mut bmp = Bitmap::new(800, 600);
    let mut gfx = Gfx::new();
    let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
    c.layout(&mut p, narrow);
    let (x, y) = row_xy(&c, 0, 2);
    c.press(x, y);
    c.release(x, y);
    c.layout(&mut p, narrow);
    let top = c.menu(0).expect("the top level").rect();
    let sub = c.menu(1).expect("the submenu").rect();
    assert!(
        sub.right() < top.right(),
        "on the parent's left: {sub:?} {top:?}"
    );
    // Its right edge sits 2 px into the parent's left edge, as the right-hand side overlaps by 2.
    assert_eq!(sub.right(), top.x + 2.0);
}

#[test]
fn a_steady_repaint_does_not_move_or_rebuild_a_menu() {
    // A menu taller than the area scrolls; a repaint keeps where it was scrolled to.
    let rows: Vec<CtxRow> = (0..30)
        .map(|i| cmd(0, i, &format!("Command {i}")))
        .collect();
    let short = Rect::new(0.0, 0.0, 800.0, 200.0);
    let mut c = Cascade::new(tree(&rows).expect("a tree"), 10.0, 10.0, false).expect("a menu");
    lay(&mut c, short);
    let first = c.menu(0).expect("the top level").rect();
    assert!(c.menu(0).expect("the top level").scrolls());
    assert!(c.menu_mut(0).expect("the top level").scroll_by(64.0));
    lay(&mut c, short);
    assert_eq!(
        c.menu(0).expect("the top level").scroll(),
        64.0,
        "a repaint keeps the scroll"
    );
    assert_eq!(c.menu(0).expect("the top level").rect(), first);
    // A menu flipped above the pointer stays above when the window grows.
    let few: Vec<CtxRow> = (0..3).map(|i| cmd(0, i, &format!("Command {i}"))).collect();
    let mut c = Cascade::new(tree(&few).expect("a tree"), 10.0, 195.0, false).expect("a menu");
    lay(&mut c, short);
    let flipped = c.menu(0).expect("the top level").rect();
    assert_eq!(flipped.bottom(), 195.0, "it stands on the pointer");
    lay(&mut c, area());
    assert_eq!(
        c.menu(0).expect("the top level").rect(),
        flipped,
        "the side was decided once"
    );
}

#[test]
fn an_empty_menu_is_not_opened() {
    let root = tree(&[]).expect("an empty level");
    assert!(root.nodes.is_empty());
    assert!(Cascade::new(root, 10.0, 10.0, false).is_none());
}

#[test]
fn leaving_the_window_clears_the_lit_row_and_the_pending_dwell() {
    let mut c = sample();
    let (x, y) = row_xy(&c, 0, 2);
    c.pointer(x, y);
    c.dwell_elapsed();
    lay(&mut c, area());
    let (sx, sy) = row_xy(&c, 1, 0);
    c.pointer(sx, sy);
    assert_eq!(c.hover(), Some(0));
    assert!(c.leave());
    assert_eq!(c.hover(), None, "the deepest row is no longer lit");
    assert_eq!(c.dwell_key(), None);
    assert_eq!(
        c.menu(0).expect("the top level").hover,
        Some(2),
        "the opener stays lit"
    );
    assert_eq!(c.levels(), 2, "and the submenu stays open");
    assert!(!c.leave(), "nothing left to clear");
}

#[test]
fn an_access_key_is_matched_by_the_typed_character() {
    let mut c = laid(&[cmd(0, 0, "Ignore"), cmd(0, 1, "Save")], 10.0, 10.0, false);
    assert_eq!(c.char_in('i'), Pick::Run(0));
    // A dotless `ı` (the Turkish Q `I` key) is not the ASCII `i` the mark is on.
    let mut c = laid(&[cmd(0, 0, "Ignore"), cmd(0, 1, "Save")], 10.0, 10.0, false);
    assert_eq!(c.char_in('ı'), Pick::None);
    assert_eq!(c.char_in('İ'), Pick::None);
    assert_eq!(
        c.char_in('S'),
        Pick::Run(1),
        "the mark is ASCII; the case is free"
    );
}

#[test]
fn a_cascade_around_a_control_hangs_under_it_and_goes_above_when_there_is_no_room() {
    let rows: Vec<CtxRow> = (0..6).map(|i| cmd(0, i, "Command")).collect();
    let control = Rect::new(100.0, 20.0, 40.0, 28.0);
    let mut c = Cascade::new(tree(&rows).expect("a tree"), 0.0, 0.0, false)
        .expect("a menu")
        .around(control);
    lay(&mut c, area());
    let r = c.menu(0).expect("open").rect();
    assert_eq!((r.x, r.y), (control.x, control.bottom()), "flush under it");
    // Near the bottom, the same menu opens above its control rather than off the window.
    let low = Rect::new(100.0, 560.0, 40.0, 28.0);
    let mut c = Cascade::new(tree(&rows).expect("a tree"), 0.0, 0.0, false)
        .expect("a menu")
        .around(low);
    lay(&mut c, area());
    let r = c.menu(0).expect("open").rect();
    assert_eq!(r.bottom(), low.y, "flush above it");
    assert_eq!(r.x, low.x);
}

#[test]
fn right_opens_a_submenu_only_from_an_enabled_submenu_row() {
    let mut c = sample();
    assert!(!c.hover_opens_sub(), "nothing lit");
    let (x, y) = row_xy(&c, 0, 2);
    c.pointer(x, y);
    assert!(c.hover_opens_sub(), "Sort");
    let (x, y) = row_xy(&c, 0, 0);
    c.pointer(x, y);
    assert!(!c.hover_opens_sub(), "Play is a command");
}

#[test]
fn a_chosen_access_key_is_taken_first_and_the_others_go_round_it() {
    let keys = |labels: &[&str], fixed: &[Option<u8>]| {
        let v: Vec<String> = labels.iter().map(|s| s.to_string()).collect();
        auto_access_with(&v, fixed)
    };
    // Lock's chosen K wins over its word starts; Load before it keeps its L.
    assert_eq!(
        keys(&["Load", "Lock reordering"], &[None, Some(b'k')]),
        ["&Load", "Loc&k reordering"]
    );
    // An item before it that would have taken the key goes round it.
    assert_eq!(
        keys(&["Kick", "Keep"], &[None, Some(b'k')]),
        ["K&ick", "&Keep"]
    );
    // A key the label does not hold leaves it to the rule; with none chosen it is `auto_access`.
    assert_eq!(
        keys(&["Play", "Stop"], &[None, Some(b'z')]),
        ["&Play", "&Stop"]
    );
    assert_eq!(keys(&["Play", "Pause"], &[]), ["&Play", "P&ause"]);
}
