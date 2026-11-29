//! Tests of the layout tree, its solver and its text format. No window and no painter: the tree
//! is pure (D-014).

use super::*;

const EPS: f32 = 0.01;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < EPS
}

fn layout(text: &str) -> Layout {
    Layout::parse(text).unwrap_or_else(|| panic!("{text} must parse"))
}

fn solved(text: &str, w: f32, h: f32) -> Solved {
    layout(text).solve(Rect::new(0.0, 0.0, w, h))
}

/// Two slots side by side.
const H: &str = "(mdplay-layout 1 (split h 0.25 0 0.75 0 (slot a) (slot b)))";
/// Two slots stacked.
const V: &str = "(mdplay-layout 1 (split v 0.25 0 0.75 0 (slot a) (slot b)))";

// ---- the model and its solver ----

#[test]
fn a_split_gives_each_child_its_fraction_and_a_divider_between_them() {
    let s = solved(H, 1001.0, 600.0);
    let SolvedKind::Split {
        dir,
        splitters,
        children,
    } = &s.kind
    else {
        panic!("a split");
    };
    assert_eq!(*dir, Dir::H);
    assert_eq!(children.len(), 2);
    assert_eq!(splitters.len(), 1);
    assert!(near(children[0].rect.w, 250.0), "{}", children[0].rect.w);
    assert!(near(children[1].rect.w, 750.0), "{}", children[1].rect.w);
    assert_eq!(children[0].rect.x, 0.0);
    assert!(near(children[1].rect.x, 251.0));
    assert!(near(splitters[0].x, 250.0) && near(splitters[0].w, SPLIT_W));
    assert!(near(children[1].rect.right(), 1001.0));
}

#[test]
fn a_vertical_split_stacks_its_children_instead() {
    let s = solved(V, 700.0, 601.0);
    let SolvedKind::Split {
        dir,
        splitters,
        children,
    } = &s.kind
    else {
        panic!("a split");
    };
    assert_eq!(*dir, Dir::V);
    assert!(near(children[0].rect.h, 150.0));
    assert!(near(children[1].rect.h, 450.0));
    assert_eq!(children[0].rect.x, 0.0);
    assert!(near(splitters[0].y, 150.0));
    assert!(near(children[1].rect.bottom(), 601.0));
}

#[test]
fn no_child_goes_below_its_minimum() {
    // The fractions ask for 90/10, the minimums for 300/200: the second child gets its 200.
    let s = solved(
        "(mdplay-layout 1 (split h 0.9 300 0.1 200 (slot a) (slot b)))",
        1000.0,
        400.0,
    );
    let SolvedKind::Split { children, .. } = &s.kind else {
        panic!("a split");
    };
    assert!(near(children[0].rect.w, 799.0), "{}", children[0].rect.w);
    assert!(near(children[1].rect.w, 200.0), "{}", children[1].rect.w);
}

#[test]
fn minimums_that_do_not_fit_shrink_together_and_still_fill_the_area() {
    // 600 + 600 minimums in a 99 px area: half each, in proportion.
    let s = solved(
        "(mdplay-layout 1 (split h 0.5 600 0.5 600 (slot a) (slot b)))",
        100.0,
        50.0,
    );
    let SolvedKind::Split { children, .. } = &s.kind else {
        panic!("a split");
    };
    assert!(near(children[0].rect.w, 49.5));
    assert!(near(children[1].rect.w, 49.5));
    assert!(near(children[1].rect.right(), 100.0));
}

#[test]
fn fractions_are_normalised_so_a_hand_edited_tree_still_fills_the_area() {
    let s = solved(
        "(mdplay-layout 1 (split h 2 0 6 0 (slot a) (slot b)))",
        801.0,
        100.0,
    );
    let SolvedKind::Split { children, .. } = &s.kind else {
        panic!("a split");
    };
    assert!(near(children[0].rect.w, 200.0));
    assert!(near(children[1].rect.w, 600.0));
}

#[test]
fn children_fill_the_area_exactly_with_no_overlap_and_a_divider_in_each_gap() {
    let l = Layout::default_layout();
    for (w, h) in [(660.0, 260.0), (1100.0, 700.0), (2560.0, 1440.0)] {
        let s = l.solve(Rect::new(0.0, 0.0, w, h));
        check_fill(&s, Rect::new(0.0, 0.0, w, h));
    }
}

fn check_fill(s: &Solved, area: Rect) {
    assert_eq!(s.rect, area);
    if let SolvedKind::Split {
        dir,
        splitters,
        children,
    } = &s.kind
    {
        assert_eq!(splitters.len(), children.len().saturating_sub(1));
        let mut at = dir.start(area);
        for (i, c) in children.iter().enumerate() {
            assert!(
                near(dir.start(c.rect), at),
                "child {i} at {}",
                dir.start(c.rect)
            );
            at += dir.len(c.rect);
            if i + 1 < children.len() {
                assert!(near(dir.start(splitters[i]), at));
                assert!(near(dir.len(splitters[i]), SPLIT_W));
                at += SPLIT_W;
            }
        }
        assert!(
            near(at, dir.start(area) + dir.len(area)),
            "the area is filled"
        );
        for c in children {
            check_fill(c, c.rect);
        }
    }
    if let SolvedKind::Tabs {
        strip,
        tabs,
        content,
        active,
        ..
    } = &s.kind
    {
        assert!(strip.y >= area.y);
        assert!(strip.bottom() <= area.bottom());
        assert_eq!(content.y, strip.bottom());
        assert!(near(content.bottom(), area.bottom()));
        assert!(near(strip.w, area.w) && near(content.w, area.w));
        assert!(!tabs.is_empty());
        assert!(*active < tabs.len());
        for (i, t) in tabs.iter().enumerate() {
            assert!(near(t.x, area.x + i as f32 * t.w));
            assert!(t.h <= strip.h + EPS);
        }
    }
}

#[test]
fn a_tab_stack_draws_a_strip_over_its_content_and_keeps_the_active_index() {
    let s = solved(
        "(mdplay-layout 1 (tabs 1 (slot a) (slot b) (slot c)))",
        300.0,
        200.0,
    );
    let SolvedKind::Tabs {
        strip,
        tabs,
        content,
        active,
        ..
    } = &s.kind
    else {
        panic!("a tab stack");
    };
    assert_eq!(*active, 1);
    assert_eq!(tabs.len(), 3);
    assert!(near(strip.h, TAB_H));
    assert!(near(strip.w, 300.0));
    assert!(near(content.h, 200.0 - TAB_H));
    assert!(tabs.windows(2).all(|w| near(w[1].x, w[0].right())));
}

#[test]
fn an_active_index_outside_the_stack_is_kept_inside_when_solved() {
    // A hand-built tree, not one the parser would accept.
    let l = Layout::new(Node::Tabs(Tabs::of(
        vec![Slot::new("a"), Slot::new("b")],
        9,
    )));
    let s = l.solve(Rect::new(0.0, 0.0, 100.0, 100.0));
    assert!(matches!(s.kind, SolvedKind::Tabs { active: 1, .. }));
}

/// A tab stack filling 300x200, with the first tab showing.
const TABS: &str = "(mdplay-layout 1 (tabs 0 (slot a) (slot b) (slot c)))";

#[test]
fn a_tab_is_hit_in_its_own_rect_and_the_strip_below_is_no_tab() {
    let s = solved(TABS, 300.0, 200.0);
    let SolvedKind::Tabs { tabs, content, .. } = &s.kind else {
        panic!("a tab stack");
    };
    assert_eq!(
        s.tab_at(tabs[0].cx(), tabs[0].cy()),
        Some(TabHit {
            path: vec![],
            index: 0
        })
    );
    assert_eq!(
        s.tab_at(tabs[2].right() - 1.0, tabs[2].cy())
            .map(|h| h.index),
        Some(2)
    );
    assert_eq!(
        s.tab_at(tabs[2].right(), tabs[2].cy()),
        None,
        "the strip ends with its last tab"
    );
    assert_eq!(
        s.tab_at(content.cx(), content.cy()),
        None,
        "the content below the strip is no tab"
    );
}

#[test]
fn a_tab_inside_a_split_is_found_by_its_path() {
    let s = solved(
        "(mdplay-layout 1 (split v 0.3 0 0.7 0 (slot a) (tabs 1 (slot b) (slot c))))",
        400.0,
        300.0,
    );
    let Some(Solved { kind, .. }) = s.find(&[1]) else {
        panic!("the second child");
    };
    let SolvedKind::Tabs { tabs, .. } = kind else {
        panic!("a tab stack");
    };
    let hit = s.tab_at(tabs[1].cx(), tabs[1].cy()).expect("a tab");
    assert_eq!(hit.path, vec![1]);
    assert_eq!(hit.index, 1);
}

#[test]
fn set_active_switches_the_shown_slot_and_refuses_a_missing_or_same_one() {
    let mut l = layout(TABS);
    assert!(l.set_active(&[], 2), "another tab can be chosen");
    assert!(matches!(l.root(), Node::Tabs(t) if t.active == 2));
    assert!(!l.set_active(&[], 2), "the tab already shows");
    assert!(!l.set_active(&[], 5), "no such tab");
    assert!(!l.set_active(&[3], 0), "no node there");
    assert!(matches!(l.root(), Node::Tabs(t) if t.active == 2));
}

#[test]
fn the_chosen_tab_survives_the_text_format() {
    let mut l = layout(TABS);
    assert!(l.set_active(&[], 2));
    let text = l.to_text();
    assert!(text.contains("(tabs 2"), "{text}");
    assert_eq!(Layout::parse(&text), Some(l));
}

#[test]
fn an_empty_area_solves_to_zero_sized_children_instead_of_panicking() {
    for (w, h) in [(0.0, 0.0), (1.0, 1.0), (-20.0, -20.0)] {
        let s = Layout::default_layout().solve(Rect::new(0.0, 0.0, w, h));
        assert!(s.rect.w.is_finite() && s.rect.h.is_finite());
        assert!(
            s.rect.w >= 0.0 && s.rect.h >= 0.0,
            "a negative area is clamped"
        );
        check_sane(&s);
        // No room along the split axis: both columns have no width, the divider is the hairline
        // and the second column starts after it; the height is still the area's.
        let SolvedKind::Split {
            children,
            splitters,
            ..
        } = &s.kind
        else {
            panic!("a split");
        };
        assert_eq!(children[0].rect.w, 0.0);
        assert_eq!(children[1].rect.w, 0.0);
        assert_eq!(splitters[0].w, SPLIT_W);
        assert_eq!(children[1].rect.x, SPLIT_W);
        assert_eq!(children[0].rect.h, s.rect.h);
        assert_eq!(children[1].rect.h, s.rect.h);
    }
}

/// Every rect of a solve exists, has no negative or non-finite size, and sits at a finite origin.
fn check_sane(s: &Solved) {
    let ok = |r: Rect| {
        r.x.is_finite()
            && r.y.is_finite()
            && r.w.is_finite()
            && r.h.is_finite()
            && r.w >= 0.0
            && r.h >= 0.0
    };
    assert!(ok(s.rect), "{:?}", s.rect);
    match &s.kind {
        SolvedKind::Slot => {}
        SolvedKind::Tabs {
            strip,
            tabs,
            content,
            ..
        } => {
            assert!(ok(*strip) && ok(*content));
            for t in tabs {
                assert!(ok(*t));
            }
        }
        SolvedKind::Split {
            splitters,
            children,
            ..
        } => {
            for r in splitters {
                assert!(ok(*r));
            }
            for c in children {
                check_sane(c);
            }
        }
    }
}

// ---- dividers ----

#[test]
fn a_divider_is_grabbed_with_a_band_around_it_and_elsewhere_is_nothing() {
    let s = solved(H, 1000.0, 400.0);
    let sp = s.splitter_at(250.0, 200.0).expect("the divider");
    assert_eq!(sp.path, Vec::<usize>::new());
    assert_eq!(sp.index, 0);
    assert_eq!(sp.dir, Dir::H);
    // A little either side of it still counts.
    assert!(s.splitter_at(250.0 - GRAB + 0.5, 200.0).is_some());
    assert!(s.splitter_at(250.0 + GRAB - 0.5, 200.0).is_some());
    assert!(s.splitter_at(250.0 - GRAB - 1.0, 200.0).is_none());
    assert!(s.splitter_at(250.0 + GRAB + 1.0, 200.0).is_none());
    assert!(s.splitter_at(600.0, 200.0).is_none());
}

#[test]
fn dividers_inside_a_nested_split_are_found_by_their_path() {
    let s = solved(
        "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot a) (split v 0.5 0 0.5 0 (slot b) (slot c))))",
        1000.0,
        600.0,
    );
    let outer = s.splitter_at(499.5, 300.0).expect("the outer divider");
    assert_eq!(outer.path, Vec::<usize>::new());
    let inner = s.splitter_at(750.0, 299.5).expect("the inner divider");
    assert_eq!(inner.path, vec![1]);
    assert_eq!(inner.dir, Dir::V);
    // The inner divider is only in the right column.
    assert!(s.splitter_at(250.0, 299.5).is_none());
    assert_eq!(s.splitter(&[1], 0), Some(inner.rect));
    assert_eq!(s.splitter(&[0], 0), None);
}

#[test]
fn dragging_a_boundary_moves_it_and_stops_at_both_minimums() {
    let mut l = layout("(mdplay-layout 1 (split h 0.5 150 0.5 200 (slot a) (slot b)))");
    let Some(split) = l.split_mut(&[]) else {
        panic!("the root split");
    };
    // 1000 px for both children; the boundary starts at 500.
    assert!(split.set_boundary(0, 700.0, 1000.0));
    assert!(near(split.sizes[0], 0.7));
    assert!(near(split.sizes[1], 0.3));
    // Past the right minimum: it stops at 800.
    assert!(split.set_boundary(0, 5000.0, 1000.0));
    assert!(near(split.sizes[0], 0.8));
    // Past the left minimum: it stops at 150.
    assert!(split.set_boundary(0, -5000.0, 1000.0));
    assert!(near(split.sizes[0], 0.15));
    // Already there: nothing moved, so nothing must ask for a repaint.
    assert!(!split.set_boundary(0, -5000.0, 1000.0));
}

#[test]
fn a_boundary_of_a_nested_split_can_be_moved_through_its_path() {
    let mut l = Layout::default_layout();
    let Some(split) = l.split_mut(&[1]) else {
        panic!("the right column's split");
    };
    assert_eq!(split.dir, Dir::V);
    assert!(split.set_boundary(0, 300.0, 500.0));
    assert!(l.split_mut(&[0]).is_none());
    assert!(l.split_mut(&[9]).is_none());
}

#[test]
fn set_boundary_refuses_a_tree_its_fractions_do_not_describe() {
    let mut l = Layout::new(Node::Split(Split {
        dir: Dir::H,
        sizes: vec![1.0],
        mins: vec![0.0],
        children: vec![Node::Slot(Slot::new("a")), Node::Slot(Slot::new("b"))],
    }));
    let s = l.split_mut(&[]).expect("the split");
    assert!(!s.set_boundary(0, 10.0, 100.0));
    assert!(!s.set_boundary(9, 10.0, 100.0));
    assert!(!s.set_boundary(0, f32::NAN, 100.0));
    assert!(!s.set_boundary(0, 10.0, 0.0));
}

// ---- the text format ----

#[test]
fn the_default_layout_round_trips_through_the_text_format() {
    let d = Layout::default_layout();
    let text = d.to_text();
    assert!(text.starts_with("(mdplay-layout 1"), "{text}");
    assert_eq!(Layout::parse(&text), Some(d.clone()));
    assert_eq!(Layout::parse_or_default(&text), d);
}

#[test]
fn the_text_format_names_every_node_and_keeps_the_tab_titles() {
    let l = layout(
        "(mdplay-layout 1
          (split h 0.3 10 0.7 20
            (slot album-art)
            (tabs 2 (slot playlist) (slot now-playing) (slot console))))",
    );
    let text = l.to_text();
    for want in [
        "(split h 0.3 10 0.7 20",
        "(slot album-art)",
        "(tabs 2",
        "(slot playlist)",
        "(slot console)",
    ] {
        assert!(text.contains(want), "{want} missing from\n{text}");
    }
    assert_eq!(Layout::parse(&text), Some(l));
}

#[test]
fn a_dragged_fraction_survives_the_round_trip() {
    let mut l = Layout::default_layout();
    l.split_mut(&[]).unwrap().set_boundary(0, 337.0, 1099.0);
    let once = l.to_text();
    let twice = Layout::parse(&once).expect("parsed").to_text();
    assert_eq!(once, twice, "the format is stable");
    let solved = Layout::parse(&once)
        .unwrap()
        .solve(Rect::new(0.0, 0.0, 1100.0, 700.0));
    let SolvedKind::Split { children, .. } = &solved.kind else {
        panic!("a split");
    };
    assert!(near(children[0].rect.w, 337.0), "{}", children[0].rect.w);
}

#[test]
fn a_boundary_dragged_to_either_end_still_saves_a_loadable_layout() {
    // Three children with zero minimums: the px -> fraction round trip once left the
    // neighbour at -1.19e-7, which `parse` refuses, so the next start lost the layout.
    let text = "(mdplay-layout 1 (split h 0.3681184 0 0.85262215 0 0.1267768 0 \
                (slot a) (slot b) (slot c)))";
    for index in 0..2 {
        for size in [5000.0, -5000.0] {
            let mut l = layout(text);
            l.split_mut(&[]).unwrap().set_boundary(index, size, 2793.0);
            let split = l.split_mut(&[]).unwrap();
            assert!(
                split.sizes.iter().all(|&s| s >= 0.0),
                "index {index}, size {size}: {:?}",
                split.sizes
            );
            let saved = l.to_text();
            assert!(Layout::parse(&saved).is_some(), "refused: {saved}");
        }
    }
}

#[test]
fn an_element_named_twice_is_refused() {
    // There is one of each element. A tree that names `playlist` twice would draw two views over
    // one set of rows, each finding the other's rect, so the text is refused like any other bad
    // one and the shipped tree stands.
    let twice = "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot playlist) (slot playlist)))";
    assert!(Layout::parse(twice).is_none());
    assert_eq!(Layout::parse_or_default(twice), Layout::default_layout());
    // Twice inside one tab stack, and once in a stack and once beside it: the same refusal.
    let same_stack = "(mdplay-layout 1 (tabs 0 (slot console) (slot console)))";
    assert!(Layout::parse(same_stack).is_none());
    let nested = "(mdplay-layout 1 (split v 0.5 0 0.5 0 (tabs 0 (slot console)) (slot console)))";
    assert!(Layout::parse(nested).is_none());
    // Different ids are fine, and the shipped tree still reads back.
    let both = "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot playlist) (slot console)))";
    assert!(Layout::parse(both).is_some());
    assert_eq!(
        Layout::parse(&Layout::default_layout().to_text()),
        Some(Layout::default_layout())
    );
}

#[test]
fn parse_refuses_malformed_input_without_panicking() {
    let bad = [
        "",
        "   \n\t ",
        "hello",
        "(",
        "()",
        "(mdplay-layout",
        "(mdplay-layout 1",
        "(mdplay-layout 1)",
        "(mdplay-layout 2 (slot a))",
        "(mdplay-layout one (slot a))",
        "(mdplay-layout 1 (slot))",
        "(mdplay-layout 1 (slot a b))",
        "(mdplay-layout 1 (slot a",
        "(mdplay-layout 1 (slot a)) (slot b)",
        "(mdplay-layout 1 (slot a)) extra",
        "(mdplay-layout 1 (wat a))",
        "(mdplay-layout 1 (slot a b))",
        "(mdplay-layout 1 (slot with space))",
        "(mdplay-layout 1 (slot a/b))",
        "(mdplay-layout 1 (slot ))",
        "(mdplay-layout 1 (tabs 0))",
        "(mdplay-layout 1 (tabs 2 (slot a) (slot b)))",
        "(mdplay-layout 1 (tabs -1 (slot a)))",
        "(mdplay-layout 1 (tabs 0 (split h 1 0 1 0 (slot a) (slot b))))",
        "(mdplay-layout 1 (split h (slot a) (slot b)))",
        "(mdplay-layout 1 (split h 0.5 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h 0.5 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot a)))",
        "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot a) (slot b) (slot c)))",
        "(mdplay-layout 1 (split h 0.5 0 0.5 0))",
        "(mdplay-layout 1 (split x 0.5 0 0.5 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h 0 0 0 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h -1 0 2 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h NaN 0 0.5 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h inf 0 0.5 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h 0.5 -3 0.5 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h 1e39 0 0.5 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h 3e38 0 3e38 0 (slot a) (slot b)))",
        "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot a) (slot b))",
        "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot a) (slot b))))",
    ];
    for text in bad {
        assert!(Layout::parse(text).is_none(), "{text:?} must be refused");
        assert_eq!(
            Layout::parse_or_default(text),
            Layout::default_layout(),
            "{text:?} must fall back to the default layout"
        );
    }
}

#[test]
fn a_deep_or_large_tree_is_refused_rather_than_recursed_into() {
    let mut deep = String::new();
    for _ in 0..200 {
        deep.push_str("(split h 10 0 10 0 ");
    }
    deep.push_str("(slot a)");
    deep.push_str(&"(slot b)".repeat(199));
    for _ in 0..200 {
        deep.push(')');
    }
    let text = format!("(mdplay-layout 1 {deep})");
    assert!(Layout::parse(&text).is_none());
    assert_eq!(Layout::parse_or_default(&text), Layout::default_layout());
}

/// `levels` splits nested in each other's last child: 2*levels+1 nodes in the tree. Every slot has
/// its own id, since a tree naming one element twice is refused.
fn chain(levels: usize) -> String {
    let mut s = String::new();
    for i in 0..levels {
        s.push_str(&format!("(split h 1 0 1 0 (slot a{i}) "));
    }
    s.push_str("(slot b)");
    for _ in 0..levels {
        s.push(')');
    }
    format!("(mdplay-layout 1 {s})")
}

#[test]
fn a_tree_deeper_than_the_limit_is_refused_even_though_it_has_few_nodes() {
    // 23 levels put the deepest node exactly at MAX_DEPTH and need 47 nodes; one more level is
    // over the depth limit while still far from MAX_NODES, so only depth can refuse it.
    assert!(Layout::parse(&chain(23)).is_some());
    assert!(Layout::parse(&chain(24)).is_none());
    assert_eq!(
        Layout::parse_or_default(&chain(24)),
        Layout::default_layout()
    );
}

#[test]
fn a_shallow_tree_with_too_many_nodes_is_refused() {
    let tabs = |n: usize| {
        let mut s = String::from("(mdplay-layout 1 (tabs 0");
        for i in 0..n {
            s.push_str(&format!(" (slot t{i})"));
        }
        s.push_str("))");
        s
    };
    // MAX_NODES counts the tab stack: 255 slots (256 nodes) fit, 256 slots do not. The depth is
    // two either way, so only the node limit can refuse the larger one.
    assert!(Layout::parse(&tabs(255)).is_some());
    assert!(Layout::parse(&tabs(256)).is_none());
    assert_eq!(
        Layout::parse_or_default(&tabs(256)),
        Layout::default_layout()
    );
}

#[test]
fn an_overlong_input_is_refused_before_it_is_tokenized() {
    let text = format!("(mdplay-layout 1 (slot {}))", "a".repeat(MAX_TEXT));
    assert!(Layout::parse(&text).is_none());
}

#[test]
fn an_unknown_element_id_is_kept_and_drawn_by_its_own_name() {
    let l = layout("(mdplay-layout 1 (slot my-element))");
    let Node::Slot(s) = l.root() else {
        panic!("a slot");
    };
    assert_eq!(s.element, "my-element");
    assert_eq!(s.title(), "my-element");
    assert_eq!(Slot::new("album-art").title(), "Album art");
    assert_eq!(Slot::new("now-playing").title(), "Now playing");
}

#[test]
fn the_default_layout_is_a_split_of_album_art_and_a_playlist_under_a_tab_stack() {
    let l = Layout::default_layout();
    let Node::Split(s) = l.root() else {
        panic!("a split");
    };
    assert_eq!(s.dir, Dir::H);
    assert_eq!(s.children.len(), 2);
    assert!(matches!(&s.children[0], Node::Slot(x) if x.element == "album-art"));
    let Node::Split(right) = &s.children[1] else {
        panic!("the right column is a split");
    };
    assert_eq!(right.dir, Dir::V);
    assert!(matches!(&right.children[0], Node::Slot(x) if x.element == "playlist"));
    let Node::Tabs(t) = &right.children[1] else {
        panic!("a tab stack");
    };
    assert_eq!(t.active, 0);
    let titles: Vec<&str> = t
        .children
        .iter()
        .map(|c| c.as_slot().expect("a slot").title())
        .collect();
    assert_eq!(titles, ["Now playing", "Spectrum", "Console"]);
}

// ---- an element finds its own area ----

#[test]
fn an_element_rect_is_where_the_solver_put_its_slot() {
    let l = layout(H);
    let area = Rect::new(10.0, 20.0, 1001.0, 600.0);
    let a = l.element_rect(area, "a").expect("slot a");
    let b = l.element_rect(area, "b").expect("slot b");
    assert_eq!(a, Rect::new(10.0, 20.0, 250.0, 600.0));
    assert_eq!(b.x, a.right() + SPLIT_W);
    assert!((b.right() - area.right()).abs() < EPS);
    assert_eq!(l.element_rect(area, "album-art"), None, "not in this tree");
}

#[test]
fn an_element_in_a_tab_stack_is_its_content_area_and_only_when_active() {
    let text = "(mdplay-layout 1 (tabs 1 (slot playlist) (slot album-art)))";
    let l = layout(text);
    let area = Rect::new(0.0, 0.0, 400.0, 300.0);
    let r = l.element_rect(area, "album-art").expect("the active tab");
    assert_eq!(r.y, TAB_H);
    assert!((r.bottom() - area.bottom()).abs() < EPS);
    assert_eq!(
        l.element_rect(area, "playlist"),
        None,
        "a tab that is not showing is not drawn, so it has no area"
    );
}

#[test]
fn the_default_layout_gives_the_playlist_the_area_the_tree_solved_for_it() {
    let l = Layout::default_layout();
    let area = Rect::new(0.0, 76.0, 1100.0, 598.0);
    let r = l.element_rect(area, "playlist").expect("the playlist");
    let s = l.solve(area);
    let right = s.find(&[1]).expect("the right column");
    let SolvedKind::Split { children, .. } = &right.kind else {
        panic!("a split");
    };
    assert_eq!(r, children[0].rect, "the playlist is the top of the stack");
    assert!(r.y == area.y && r.w > 0.0 && r.h > 0.0);
    assert_eq!(
        l.element_rect(area, "album-art"),
        Some(s.find(&[0]).unwrap().rect)
    );
}

#[test]
fn a_wider_gap_parts_the_children_by_it_and_still_fills_the_area() {
    let mut l = layout(H);
    l.set_gap(6.0);
    let s = l.solve(Rect::new(0.0, 0.0, 1006.0, 600.0));
    let SolvedKind::Split {
        splitters,
        children,
        ..
    } = &s.kind
    else {
        panic!("a split");
    };
    assert!(near(children[0].rect.w, 250.0), "{}", children[0].rect.w);
    assert!(near(splitters[0].x, 250.0) && near(splitters[0].w, 6.0));
    assert!(near(children[1].rect.x, 256.0));
    assert!(near(children[1].rect.right(), 1006.0));
    // Not part of the saved text, and kept to a sane width.
    assert_eq!(l.to_text(), layout(H).to_text());
    for bad in [f32::NAN, f32::INFINITY, -4.0, 0.0] {
        l.set_gap(bad);
        assert_eq!(l.gap(), SPLIT_W, "{bad}");
    }
}
