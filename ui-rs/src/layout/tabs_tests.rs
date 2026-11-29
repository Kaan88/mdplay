//! A split inside a tab, tab names, element instances and settings (D-100 to D-104).

use super::edit::{EMPTY, Place, Side, instance_id, instance_of};
use super::*;

const AREA: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 600.0,
    h: 400.0,
};

/// A stack of two tabs, the first a named sub-layout of `a` over `b`, the second `c`.
const NESTED: &str = "(mdplay-layout 3
  (tabs 0
    (tab \"Left side\"
      (split v 0.5 0 0.5 0
        (slot a)
        (slot b)))
    (slot c))
)
";

fn layout(text: &str) -> Layout {
    Layout::parse(text).unwrap_or_else(|| panic!("{text:?} must parse"))
}

#[test]
fn a_tab_holds_a_sub_layout_and_it_reads_back_byte_for_byte() {
    let l = layout(NESTED);
    assert_eq!(l.to_text(), NESTED);
    let Node::Tabs(t) = l.root() else {
        panic!("a stack")
    };
    assert_eq!(t.children[0].name.as_deref(), Some("Left side"));
    assert!(matches!(t.children[0].node, Node::Split(_)));
    assert_eq!(t.children[1].element(), Some("c"));
    assert_eq!(t.children[0].first_element(), Some("a"));
}

#[test]
fn the_shown_tab_s_sub_layout_is_solved_with_its_own_divider() {
    let l = layout(NESTED);
    let a = l.element_rect(AREA, "a").expect("a shows");
    let b = l.element_rect(AREA, "b").expect("b shows");
    assert_eq!(a.y, TAB_H, "under the strip");
    assert!(b.y > a.bottom() - 0.01, "b is under a");
    assert_eq!(l.element_rect(AREA, "c"), None, "a tab behind");
    let s = l.solve(AREA);
    let d = s.splitters();
    assert_eq!(d.len(), 1);
    // The path goes through the stack by the active tab's index.
    assert_eq!(d[0].path, vec![0]);
    assert_eq!(s.splitter(&[0], 0), Some(d[0].rect));
    // Dragging that divider writes the split inside the tab.
    let mut l2 = l.clone();
    assert!(l2.set_boundary_shown(&[0], 0, 100.0, AREA.h - TAB_H - SPLIT_W));
    assert!((l2.element_rect(AREA, "a").unwrap().h - 100.0).abs() < 0.5);
    // A tab strip inside the sub-layout is found by its path too.
    let deep = layout(
        "(mdplay-layout 3 (tabs 0 (split h 1 0 1 0 (slot a) (tabs 1 (slot b) (slot c))) (slot d)))",
    );
    let s = deep.solve(AREA);
    let SolvedKind::Tabs { inner, .. } = &s.kind else {
        panic!("a stack")
    };
    let SolvedKind::Split { children, .. } = &inner.kind else {
        panic!("a split")
    };
    let SolvedKind::Tabs { tabs, .. } = &children[1].kind else {
        panic!("the inner stack")
    };
    let hit = s.tab_at(tabs[0].cx(), tabs[0].cy()).expect("a tab");
    assert_eq!(hit.path, vec![0, 1]);
    let mut deep2 = deep.clone();
    assert!(deep2.set_active_shown(&hit.path, 0));
    assert!(deep2.element_rect(AREA, "b").is_some());
}

#[test]
fn versions_1_and_2_refuse_what_only_version_3_says() {
    for bad in [
        "(mdplay-layout 1 (tabs 0 (split h 1 0 1 0 (slot a) (slot b)) (slot c)))",
        "(mdplay-layout 1 (tabs 0 (tab \"x\" (slot a)) (slot c)))",
        "(mdplay-layout 2 (locked) (tabs 0 (split h 1 0 1 0 (slot a) (slot b)) (slot c)))",
        "(mdplay-layout 2 (settings a 00) (slot a))",
        "(mdplay-layout 1 (settings a 00) (slot a))",
    ] {
        assert!(Layout::parse(bad).is_none(), "{bad:?} must be refused");
    }
    // Version 3 may have no option at all; version 2 still needs one.
    assert!(Layout::parse("(mdplay-layout 3 (slot a))").is_some());
    assert!(Layout::parse("(mdplay-layout 2 (slot a))").is_none());
}

#[test]
fn the_lowest_version_that_says_it_is_written() {
    let plain = layout("(mdplay-layout 3 (tabs 0 (slot a) (slot b)))");
    assert!(
        plain.to_text().starts_with("(mdplay-layout 1\n"),
        "nothing new in it"
    );
    let mut locked = plain.clone();
    assert!(locked.set_locked(true));
    assert!(locked.to_text().starts_with("(mdplay-layout 2\n"));
    let mut named = plain.clone();
    assert!(named.set_tab_name("b", Some("Bee")));
    assert!(named.to_text().starts_with("(mdplay-layout 3\n"));
    assert_eq!(Layout::parse(&named.to_text()).as_ref(), Some(&named));
    assert!(named.set_tab_name("b", None));
    assert!(
        named.to_text().starts_with("(mdplay-layout 1\n"),
        "the name gone"
    );
}

#[test]
fn a_tab_name_is_quoted_and_escaped_and_a_bad_one_refused() {
    let mut l = layout("(mdplay-layout 1 (tabs 0 (slot a) (slot b)))");
    assert!(l.set_tab_name("a", Some("  Say \"hi\" \\ (now)  ")));
    assert_eq!(l.tab_name("a"), Some("Say \"hi\" \\ (now)"), "trimmed");
    let text = l.to_text();
    assert!(text.contains(r#"(tab "Say \"hi\" \\ (now)""#), "{text}");
    assert_eq!(Layout::parse(&text).as_ref(), Some(&l));
    assert!(
        !l.set_tab_name("a", Some("Say \"hi\" \\ (now)")),
        "already so"
    );
    assert!(
        !l.set_tab_name("a", Some("tab\u{7}")),
        "a control character"
    );
    assert!(!l.set_tab_name("a", Some(&"x".repeat(MAX_TAB_NAME + 1))));
    assert!(
        l.set_tab_name("a", Some(&"é".repeat(MAX_TAB_NAME))),
        "counted in characters"
    );
    assert!(!l.set_tab_name("zzz", Some("No such")));
    assert!(!l.set_tab_name("b", None), "b has mdplay's name already");
    for bad in [
        "(mdplay-layout 3 (tabs 0 (tab \"\" (slot a)) (slot b)))",
        "(mdplay-layout 3 (tabs 0 (tab \" padded\" (slot a)) (slot b)))",
        "(mdplay-layout 3 (tabs 0 (tab \"open (slot a)) (slot b)))",
        "(mdplay-layout 3 (tabs 0 (tab name (slot a)) (slot b)))",
        "(mdplay-layout 3 (tabs 0 (tab \"x\" (slot a) (slot c)) (slot b)))",
        "(mdplay-layout 3 (tabs 0 (tab \"x\") (slot b)))",
        "(mdplay-layout 3 (slot \"a\"))",
        "(mdplay-layout 3 (split h 1 0 (tab \"x\" (slot a))))",
    ] {
        assert!(Layout::parse(bad).is_none(), "{bad:?} must be refused");
    }
}

#[test]
fn a_layout_file_carries_settings_and_the_stored_text_does_not() {
    let l = layout("(mdplay-layout 1 (split h 1 0 1 0 (slot a) (slot b)))");
    let settings = vec![
        ("a".to_string(), vec![0x00, 0xAB, 0xFF]),
        ("b".to_string(), Vec::new()),
        ("gone".to_string(), vec![1]),
        ("a".to_string(), vec![2]),
    ];
    let text = l.to_file_text(&settings);
    assert!(
        text.starts_with("(mdplay-layout 3\n  (settings a 00abff)\n  (settings b)\n"),
        "{text}"
    );
    assert!(
        !text.contains("gone"),
        "an id the tree does not hold is left out"
    );
    let (back, read) = Layout::parse_file(&text).expect("the file reads");
    assert_eq!(back, l);
    assert_eq!(
        read,
        [
            ("a".to_string(), vec![0, 0xAB, 0xFF]),
            ("b".to_string(), vec![])
        ]
    );
    assert_eq!(Layout::parse(&text).as_ref(), Some(&l), "parse drops them");
    assert_eq!(
        l.to_text(),
        l.to_file_text(&[]),
        "no settings, the stored text"
    );
    // Uppercase hex reads; too much is left out of a file.
    let up = text.replace("00abff", "00ABFF");
    assert_eq!(
        Layout::parse_file(&up).map(|(_, s)| s[0].1.clone()),
        Some(vec![0, 0xAB, 0xFF])
    );
    let big = l.to_file_text(&[("a".to_string(), vec![7; MAX_SETTING + 1])]);
    assert!(!big.contains("settings"));
    let most = l.to_file_text(&[("a".to_string(), vec![7; MAX_SETTING])]);
    assert_eq!(
        Layout::parse_file(&most).map(|(_, s)| s[0].1.len()),
        Some(MAX_SETTING)
    );
    assert!(
        most.len() > MAX_TEXT && Layout::parse(&most).is_none(),
        "a file is past MAX_TEXT"
    );
    for bad in [
        "(mdplay-layout 3 (settings a 0) (slot a))",
        "(mdplay-layout 3 (settings a zz) (slot a))",
        "(mdplay-layout 3 (settings b 00) (slot a))",
        "(mdplay-layout 3 (settings a 00) (settings a 01) (slot a))",
        "(mdplay-layout 3 (settings a/b 00) (slot a))",
        "(mdplay-layout 3 (settings a 00 01) (slot a))",
        "(mdplay-layout 3 (settings) (slot a))",
    ] {
        assert!(Layout::parse_file(bad).is_none(), "{bad:?} must be refused");
    }
    let over = format!(
        "(mdplay-layout 3 (settings a {}) (slot a))",
        "00".repeat(MAX_SETTING + 1)
    );
    assert!(
        Layout::parse_file(&over).is_none(),
        "one element's settings over the most"
    );
    assert!(Layout::parse_file(&" ".repeat(MAX_FILE + 1)).is_none());
}

#[test]
fn hiding_every_element_of_a_tab_s_sub_layout_drops_the_tab() {
    let mut l = layout(NESTED);
    assert!(l.set_hidden("a", true));
    assert!(
        l.element_rect(AREA, "b").is_some(),
        "b alone in the sub-layout"
    );
    assert!(l.set_hidden("b", true));
    let Node::Tabs(t) = l.root() else {
        panic!("a stack")
    };
    assert_eq!(t.children.len(), 1, "only c's tab is drawn");
    assert!(l.element_rect(AREA, "c").is_some());
    assert!(Layout::parse(&l.to_text()).as_ref() == Some(&l));
}

#[test]
fn a_tab_that_is_one_pane_splits_inside_and_folds_back() {
    let mut l = layout("(mdplay-layout 1 (split h 1 0 1 0 (slot x) (tabs 1 (slot a) (slot b))))");
    assert!(!l.insert_in_tab("x", "n", Side::Right), "x is in no tab");
    assert!(!l.insert_in_tab("a", "b", Side::Right), "b is in the tree");
    assert!(l.insert_in_tab("b", "n", Side::Bottom));
    assert!(l.to_text().starts_with("(mdplay-layout 3"));
    let b = l.element_rect(AREA, "b").expect("b shows");
    let n = l
        .element_rect(AREA, "n")
        .expect("n shows beside it, in the tab");
    assert!(n.y > b.y && (n.x - b.x).abs() < 0.01);
    assert_eq!(l.stack_of("b"), None, "b is no longer a whole tab");
    assert_eq!(l.tabs_holding("n"), vec![(vec![1], 1)]);
    // Its panes are edited like any other: one more beside n, inside the tab.
    assert!(l.insert("n", "m", Place::Side(Side::Right)));
    assert_eq!(l.tabs_holding("m"), vec![(vec![1], 1)]);
    // Named, then emptied back to one pane: the tab keeps its name and holds b alone again.
    assert!(l.set_tab_name("n", Some("Mine")));
    assert!(l.remove("n") && l.remove("m"));
    assert_eq!(l.stack_of("b"), Some((vec![1], 1)));
    assert_eq!(l.tab_name("b"), Some("Mine"));
    // A tab's sub-layout element moved out to the top level.
    assert!(l.insert_in_tab("b", "n", Side::Left));
    assert!(l.move_element("n", "x", Place::Side(Side::Left)));
    assert!(l.tabs_holding("n").is_empty());
    assert_eq!(l.stack_of("b"), Some((vec![2], 1)));
}

#[test]
fn instances_and_the_empty_element() {
    assert_eq!(instance_of("dui.abc.2"), ("dui.abc", 2));
    assert_eq!(instance_of("empty.17"), ("empty", 17));
    assert_eq!(instance_of("empty"), ("empty", 1));
    for one in [
        "empty.1",
        "empty.01",
        "empty.100",
        "empty.",
        "a.b",
        "dui.x.0",
    ] {
        assert_eq!(instance_of(one), (one, 1), "{one}");
    }
    assert_eq!(instance_id("empty", 1), "empty");
    assert_eq!(instance_id("empty", 3), "empty.3");
    let mut l = layout("(mdplay-layout 1 (split h 1 0 1 0 (slot playlist) (slot empty)))");
    assert_eq!(l.fresh_id(EMPTY).as_deref(), Some("empty.2"));
    assert_eq!(l.fresh_id("console").as_deref(), Some("console"));
    assert!(l.insert("playlist", "empty.2", Place::Tab));
    assert_eq!(l.fresh_id(EMPTY).as_deref(), Some("empty.3"));
    assert!(l.free_elements().contains(&EMPTY));
    assert_eq!(Slot::new("empty.2").title(), "Empty");
    assert_eq!(Slot::new("empty").title(), "Empty");
    // Old texts name hosted elements without an instance: they are instance 1, read as before.
    let old = layout("(mdplay-layout 1 (slot dui.5b652d25-ce44-4737-99bb-a3ab2c0506ff))");
    assert!(
        old.to_text()
            .contains("(slot dui.5b652d25-ce44-4737-99bb-a3ab2c0506ff)")
    );
}

#[test]
fn a_tab_holding_a_sub_layout_is_named_by_its_own_path_not_its_first_element_s() {
    let mut l = layout(
        "(mdplay-layout 3 (tabs 0 (split h 1 0 1 0 (tabs 0 (slot a) (slot b)) (tabs 0 (slot c) (slot d))) (slot e)))",
    );
    // The outer stack's first tab, as a solve of the drawn tree hits it.
    let hit = l.solve(AREA).tab_at(5.0, 5.0).expect("the outer strip");
    assert_eq!(
        hit,
        TabHit {
            path: vec![],
            index: 0
        }
    );
    let (path, i) = l.tab_full(&hit).expect("in the whole tree");
    assert!(l.set_tab_name_at(&path, i, Some("Both")));
    assert_eq!(l.tab_name_at(&[], 0), Some("Both"));
    assert_eq!(l.tab_name("a"), None, "a's own tab keeps mdplay's name");
    assert_eq!(l.tab_name_at(&[0, 0], 0), None);
    // A hidden pane is not counted in a drawn hit: the outer stack's second tab, `e`, is drawn
    // first once the whole sub-layout is hidden.
    for e in ["a", "b", "c", "d"] {
        assert!(l.set_hidden(e, true));
    }
    let hit = TabHit {
        path: vec![],
        index: 0,
    };
    assert_eq!(l.tab_full(&hit), Some((vec![], 1)));
    assert!(l.set_tab_name_at(&[], 1, Some("E")));
    assert_eq!(l.tab_name("e"), Some("E"));
    assert!(!l.set_tab_name_at(&[], 2, Some("x")), "no such tab");
    assert!(!l.set_tab_name_at(&[0], 0, Some("x")), "not a stack");
}

#[test]
fn tokenizing_stops_once_a_text_has_more_tokens_than_any_layout_may() {
    // 1 MiB of `(` would be a million tokens; it stops just past the most.
    let opens = "(".repeat(MAX_FILE);
    assert_eq!(tokenize(&opens, MAX_TOKENS), None);
    assert_eq!(tokenize(&"(".repeat(MAX_TOKENS + 1), MAX_TOKENS), None);
    assert_eq!(
        tokenize(&"(".repeat(MAX_TOKENS), MAX_TOKENS).map(|t| t.len()),
        Some(MAX_TOKENS)
    );
    assert_eq!(
        tokenize(&"a ".repeat(MAX_TOKENS + 1), MAX_TOKENS),
        None,
        "atoms too"
    );
    assert!(Layout::parse_file(&opens).is_none());
    // The largest layout the limits allow still reads: every node a slot in one split, each
    // hidden but one, each with settings.
    let n = MAX_NODES - 1;
    let ids: Vec<String> = (0..n).map(|i| format!("dui.e{i}")).collect();
    let mut text = String::from("(mdplay-layout 3\n(hidden");
    for id in &ids[1..] {
        text.push_str(&format!(" {id}"));
    }
    text.push_str(")\n");
    for id in &ids {
        text.push_str(&format!("(settings {id} 00)\n"));
    }
    text.push_str("(split h");
    for _ in &ids {
        text.push_str(" 1 0");
    }
    for id in &ids {
        text.push_str(&format!(" (slot {id})"));
    }
    text.push_str("))");
    let (l, settings) = Layout::parse_file(&text).expect("within every limit");
    assert_eq!(l.elements().len(), n);
    assert_eq!(settings.len(), n);
}
