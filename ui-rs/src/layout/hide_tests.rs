//! Hidden panes and locked dividers in the tree and its text (D-070 to D-072).

use super::*;

fn layout(text: &str) -> Layout {
    Layout::parse(text).unwrap_or_else(|| panic!("{text} must parse"))
}

const AREA: Rect = Rect::new(0.0, 0.0, 1000.0, 600.0);

/// a | b | c side by side.
const THREE: &str = "(mdplay-layout 1 (split h 0.2 0 0.3 0 0.5 0 (slot a) (slot b) (slot c)))";

#[test]
fn a_tree_without_options_is_written_as_version_1_byte_for_byte() {
    let d = Layout::default_layout();
    assert!(
        d.to_text().starts_with("(mdplay-layout 1\n"),
        "{}",
        d.to_text()
    );
    let mut l = d.clone();
    assert!(l.set_hidden("console", true));
    assert!(l.set_hidden("console", false));
    assert_eq!(
        l.to_text(),
        d.to_text(),
        "shown again: the same text as before"
    );
}

#[test]
fn hidden_panes_and_the_lock_are_written_as_version_2_and_read_back() {
    let mut l = Layout::default_layout();
    assert!(l.set_hidden("album-art", true));
    assert!(l.set_hidden("spectrum", true));
    assert!(l.set_locked(true));
    let text = l.to_text();
    assert!(
        text.starts_with("(mdplay-layout 2\n  (locked)\n  (hidden album-art spectrum)\n"),
        "{text}"
    );
    let back = layout(&text);
    assert_eq!(back, l);
    assert!(back.locked());
    assert_eq!(back.hidden(), ["album-art", "spectrum"]);
    assert_eq!(back.to_text(), text);
}

#[test]
fn version_2_refuses_what_it_does_not_write() {
    let bad = [
        // No option: a version 2 text always carries one.
        "(mdplay-layout 2 (slot a))",
        "(mdplay-layout 2 (hidden) (split h 1 0 1 0 (slot a) (slot b)))",
        "(mdplay-layout 2 (hidden c) (split h 1 0 1 0 (slot a) (slot b)))",
        "(mdplay-layout 2 (hidden a a) (split h 1 0 1 0 (slot a) (slot b)))",
        "(mdplay-layout 2 (hidden a/b) (split h 1 0 1 0 (slot a) (slot b)))",
        "(mdplay-layout 2 (hidden (a)) (split h 1 0 1 0 (slot a) (slot b)))",
        "(mdplay-layout 2 (hidden a) (hidden b) (split h 1 0 1 0 (slot a) (slot b)))",
        "(mdplay-layout 2 (locked) (locked) (slot a))",
        "(mdplay-layout 2 (locked yes) (slot a))",
        "(mdplay-layout 2 (locked",
        "(mdplay-layout 2 (locked))",
        "(mdplay-layout 2 (locked) (slot a) (locked))",
        // The options belong to version 2 only.
        "(mdplay-layout 1 (locked) (slot a))",
        "(mdplay-layout 1 (hidden a) (split h 1 0 1 0 (slot a) (slot b)))",
        // Version 3 exists now (D-100); a version past it is refused.
        "(mdplay-layout 4 (locked) (slot a))",
    ];
    for text in bad {
        assert!(Layout::parse(text).is_none(), "{text:?} must be refused");
    }
    assert!(layout("(mdplay-layout 2 (locked) (slot a))").locked());
}

#[test]
fn a_hidden_slot_gives_its_share_to_the_others_and_has_no_rect_or_divider() {
    let mut l = layout(THREE);
    assert!(l.set_hidden("b", true));
    assert_eq!(l.element_rect(AREA, "b"), None);
    let a = l.element_rect(AREA, "a").expect("a");
    let c = l.element_rect(AREA, "c").expect("c");
    // 0.2 and 0.5 of the 999 px left by one divider.
    assert!((a.w - 999.0 * 0.2 / 0.7).abs() < 0.5, "{a:?}");
    assert!((c.w - 999.0 * 0.5 / 0.7).abs() < 0.5, "{c:?}");
    assert_eq!(l.solve(AREA).splitters().len(), 1);
    assert_eq!(l.shown_elements(), ["a", "c"]);
    assert_eq!(l.full(), layout(THREE).full(), "the tree is kept");
}

#[test]
fn the_last_shown_pane_cannot_be_hidden_and_an_unknown_one_changes_nothing() {
    let mut l = layout("(mdplay-layout 1 (split h 1 0 1 0 (slot a) (slot b)))");
    assert!(l.set_hidden("a", true));
    assert!(!l.set_hidden("b", true), "something is always drawn");
    assert!(!l.set_hidden("a", true), "already hidden");
    assert!(!l.set_hidden("zz", true), "not in the tree");
    assert!(!l.set_hidden("zz", false));
    assert_eq!(l.hidden(), ["a"]);
}

#[test]
fn a_stack_shows_its_other_tabs_and_the_first_when_the_active_one_is_hidden() {
    let mut l = layout(
        "(mdplay-layout 1 (split v 0.5 0 0.5 0 (slot p) (tabs 1 (slot x) (slot y) (slot z))))",
    );
    assert!(l.set_hidden("y", true));
    let s = l.solve(AREA);
    let SolvedKind::Tabs { tabs, active, .. } = &s.find(&[1]).expect("the stack").kind else {
        panic!("a stack");
    };
    assert_eq!(tabs.len(), 2, "x and z");
    assert_eq!(*active, 0, "the active one was hidden: the first shown");
    assert!(l.element_rect(AREA, "x").is_some());
    // Choosing z (drawn second) makes the whole tree's third tab active.
    assert!(l.set_active_shown(&[1], 1));
    let Node::Split(sp) = l.full() else { panic!() };
    let Node::Tabs(t) = &sp.children[1] else {
        panic!()
    };
    assert_eq!(t.active, 2);
    assert!(l.element_rect(AREA, "z").is_some());
    assert!(!l.set_active_shown(&[1], 1), "it already shows");
    assert!(!l.set_active_shown(&[1], 2), "no third drawn tab");
    // The stack goes whole when every tab is hidden.
    assert!(l.set_hidden("x", true));
    assert!(l.set_hidden("z", true));
    assert_eq!(l.shown_elements(), ["p"]);
}

#[test]
fn a_divider_dragged_beside_a_hidden_pane_moves_its_two_neighbours_only() {
    let mut l = layout(THREE);
    assert!(l.set_hidden("b", true));
    let before = l.element_rect(AREA, "a").expect("a").w;
    // The drawn split's only divider, after its first drawn child: a to 300 px.
    assert!(l.set_boundary_shown(&[], 0, 300.0, 999.0));
    let a = l.element_rect(AREA, "a").expect("a");
    assert!((a.w - 300.0).abs() < 0.5, "{before} -> {a:?}");
    let Node::Split(sp) = l.full() else { panic!() };
    assert!(
        (sp.sizes[1] - 0.3).abs() < 1e-6,
        "the hidden one's own fraction is kept"
    );
    assert!((sp.sizes[0] + sp.sizes[2] - 0.7).abs() < 1e-5);
    assert!(
        !l.set_boundary_shown(&[], 1, 10.0, 999.0),
        "no second drawn divider"
    );
    // Shown again, b has its 0.3 back.
    assert!(l.set_hidden("b", false));
    let b = l.element_rect(AREA, "b").expect("b").w;
    assert!((b - 998.0 * 0.3).abs() < 0.5, "{b}");
}

#[test]
fn a_path_through_a_split_with_a_hidden_child_maps_onto_the_whole_tree() {
    // h [a, v [b, c, d]]: hide a, then drag the divider between b and c through the drawn path.
    let mut l = layout(
        "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot a) \
         (split v 1 0 1 0 1 0 (slot b) (slot c) (slot d))))",
    );
    assert!(l.set_hidden("a", true));
    assert!(l.set_hidden("c", true));
    // Drawn: h [v [b, d]]; the divider is at drawn path [0], index 0.
    let sp = l.solve(AREA).splitters();
    assert_eq!(sp.len(), 1);
    assert_eq!(sp[0].path, [0]);
    assert!(l.set_boundary_shown(&[0], 0, 150.0, 599.0));
    let b = l.element_rect(AREA, "b").expect("b");
    assert!((b.h - 150.0).abs() < 0.5, "{b:?}");
}

#[test]
fn an_edit_keeps_the_lock_and_the_hidden_panes_it_still_holds() {
    let mut l = Layout::default_layout();
    assert!(l.set_locked(true));
    assert!(l.set_hidden("console", true));
    assert!(l.set_hidden("album-art", true));
    assert!(l.remove("album-art"));
    assert!(l.locked());
    assert_eq!(
        l.hidden(),
        ["console"],
        "the removed one is no longer hidden"
    );
    assert!(l.insert("playlist", "properties", edit::Place::Tab));
    assert_eq!(l.hidden(), ["console"]);
    assert!(Layout::parse(&l.to_text()).is_some_and(|b| b == l));
}

#[test]
fn an_edit_that_leaves_only_hidden_panes_shows_them_all() {
    let mut l = layout("(mdplay-layout 1 (split h 1 0 1 0 (slot a) (slot b)))");
    assert!(l.set_hidden("a", true));
    assert!(l.remove("b"));
    assert!(l.hidden().is_empty());
    assert_eq!(l.shown_elements(), ["a"]);
}

#[test]
fn choosing_the_drawn_tab_that_stands_for_a_hidden_active_one_changes_nothing() {
    // Active y is hidden: x is drawn active. Choosing x is no change, and nothing is written.
    let mut l = layout("(mdplay-layout 1 (tabs 1 (slot x) (slot y) (slot z)))");
    assert!(l.set_hidden("y", true));
    let before = l.to_text();
    assert!(!l.set_active_shown(&[], 0));
    assert_eq!(l.to_text(), before);
    assert!(l.set_active_shown(&[], 1), "z is a change");
}

/// The longest text the limits allow: 22 splits nested in each other's first child, each with a
/// slot beside it, and the deepest split full of slots, every id 64 characters, every number
/// written long; everything but one slot hidden, and locked.
#[test]
fn the_largest_tree_hidden_and_locked_still_fits_the_text_limit() {
    let id = |i: usize| format!("{i:0>64}");
    let num = "1.0000001e-30 3.4028233e37";
    let mut s = String::new();
    let mut n = 0;
    for _ in 0..22 {
        s.push_str(&format!("(split h {num} {num} "));
    }
    // 22 splits, their 22 slots and the deepest split: the rest of the nodes are its slots, at
    // depth 24.
    let deep = MAX_NODES - 22 * 2 - 1;
    s.push_str("(split v");
    for _ in 0..deep {
        s.push(' ');
        s.push_str(num);
    }
    for _ in 0..deep {
        s.push_str(&format!(" (slot {})", id(n)));
        n += 1;
    }
    s.push(')');
    for _ in 0..22 {
        s.push_str(&format!(" (slot {}))", id(n)));
        n += 1;
    }
    let mut l = Layout::parse(&format!("(mdplay-layout 1 {s})")).expect("within the limits");
    let all = l.elements();
    assert!(l.set_locked(true));
    for e in &all[1..] {
        assert!(l.set_hidden(e, true), "{e}");
    }
    let text = l.to_text();
    assert!(text.len() <= MAX_TEXT, "{} bytes", text.len());
    assert_eq!(Layout::parse(&text), Some(l));
}

#[test]
fn an_option_this_version_does_not_know_is_passed_over_not_refused() {
    // A newer build's options, before and after one this version knows, nested forms included.
    let text = "(mdplay-layout 2 (order-locked) (locked) (future-x 1 (a b) c) \
        (split h 1 0 1 0 (slot a) (slot b)))";
    let l = layout(text);
    assert!(l.locked());
    assert_eq!(l.shown_elements(), ["a", "b"]);
    // Not written back: the text is this version's own.
    assert!(
        l.to_text().starts_with("(mdplay-layout 2\n  (locked)\n"),
        "{}",
        l.to_text()
    );
    // An unknown option alone is still an option: version 2's one-option rule holds.
    let only = layout("(mdplay-layout 2 (order-locked) (slot a))");
    assert!(!only.locked());
    assert!(only.to_text().starts_with("(mdplay-layout 1\n"));
    // Still refused: a malformed one, a name that is no id, a known option twice, and an
    // unknown form that never ends.
    for bad in [
        "(mdplay-layout 2 (order-locked (slot a))",
        "(mdplay-layout 2 (a/b) (slot a))",
        "(mdplay-layout 2 (()) (slot a))",
        "(mdplay-layout 2 (locked) (locked) (slot a))",
        "(mdplay-layout 2 (x (((((((((((((((((((((((((((((y)))))))))))))))))))))))))))))) (slot a))",
    ] {
        assert!(Layout::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn a_chosen_backdrop_is_written_read_back_and_goes_with_its_pane() {
    let mut l = layout(THREE);
    assert_eq!(l.backdrop_of("a"), None);
    assert!(!l.set_backdrop("a", None), "nothing to change");
    assert!(!l.set_backdrop("zz", Some(true)), "not in the tree");
    assert!(l.set_backdrop("a", Some(true)));
    assert!(!l.set_backdrop("a", Some(true)));
    assert!(l.set_backdrop("b", Some(false)));
    let text = l.to_text();
    assert!(
        text.starts_with("(mdplay-layout 2\n  (backdrop a on b off)\n"),
        "{text}"
    );
    let mut back = layout(&text);
    assert_eq!(back, l);
    assert_eq!(back.to_text(), text);
    // An edit of the tree keeps the choices of the panes it still holds.
    assert!(back.replace("a", "d"));
    assert_eq!(back.backdrop_of("a"), None);
    assert_eq!(back.backdrop_of("b"), Some(false));
    // The default again: the text as before there was a choice.
    assert!(l.set_backdrop("a", None));
    assert!(l.set_backdrop("b", None));
    assert_eq!(l.to_text(), layout(THREE).to_text());
}

#[test]
fn a_backdrop_option_that_is_never_written_is_refused() {
    for option in [
        "(backdrop)",
        "(backdrop a)",
        "(backdrop a yes)",
        "(backdrop a on a off)",
        "(backdrop c on)",
        "(backdrop a on) (backdrop b on)",
        "(backdrop (a on))",
    ] {
        let text = format!("(mdplay-layout 2 {option} (split h 1 0 1 0 (slot a) (slot b)))");
        assert!(Layout::parse(&text).is_none(), "{text} must be refused");
    }
}

#[test]
fn the_same_backdrop_choices_are_the_same_text_whichever_came_first() {
    let mut l = layout(THREE);
    assert!(l.set_backdrop("a", Some(true)));
    assert!(l.set_backdrop("c", Some(true)));
    let saved = l.to_text();
    assert!(l.set_backdrop("a", None));
    assert!(l.set_backdrop("a", Some(true)));
    assert_eq!(l.to_text(), saved);
    let other = saved.replace("a on c on", "c on a on");
    assert_ne!(other, saved);
    assert_eq!(layout(&other), l, "read in any order");
}
