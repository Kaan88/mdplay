//! Tests of the name chips, tab handles and drop zones. Pure: no window, no painter.

use super::*;
use crate::layout::{Dir, Slot, Split, Tabs};

fn layout(text: &str) -> Layout {
    Layout::parse(text).unwrap_or_else(|| panic!("{text} must parse"))
}

fn area(w: f32, h: f32) -> Rect {
    Rect::new(0.0, 0.0, w, h)
}

const ONE: &str = "(mdplay-layout 1 (slot a))";
const TWO: &str = "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot a) (slot b)))";
const STACK: &str =
    "(mdplay-layout 1 (split h 0.5 0 0.5 0 (slot a) (tabs 1 (slot x) (slot y) (slot z))))";
const PAIR: &str = "(mdplay-layout 1 (tabs 0 (slot x) (slot y)))";

/// `dock_at` over a 400x200 area.
fn dock(text: &str, dragged: &str, x: f32, y: f32) -> Option<DockTarget> {
    dock_at(&layout(text), area(400.0, 200.0), dragged, x, y)
}

/// Where `a` sits in `TWO` at 400x200.
fn pane_a() -> Rect {
    layout(TWO).element_rect(area(400.0, 200.0), "a").unwrap()
}

// ---- handles ----

#[test]
fn the_default_layout_has_two_chips_and_three_tabs() {
    let tree = Layout::default_layout();
    let a = area(1100.0, 600.0);
    let hs = handles(&tree, a);
    let ids: Vec<&str> = hs.iter().map(|h| h.element.as_str()).collect();
    assert_eq!(
        ids,
        [
            "album-art",
            "playlist",
            "now-playing",
            "spectrum",
            "console"
        ]
    );
    for h in &hs[..2] {
        assert!(!h.tab, "{} is a chip", h.element);
        let r = tree.element_rect(a, &h.element).unwrap();
        let want = Rect::new(
            r.x + CHIP_INSET,
            r.y + CHIP_INSET,
            CHIP_W.min(r.w - 2.0 * CHIP_INSET),
            CHIP_H,
        );
        assert_eq!(h.rect, want, "{}", h.element);
    }
    // The active tab and both inactive ones have a handle, each the stack's own tab rect.
    let solved = tree.solve(a);
    let SolvedKind::Split { children, .. } = &solved.kind else {
        panic!()
    };
    let SolvedKind::Split { children, .. } = &children[1].kind else {
        panic!()
    };
    let SolvedKind::Tabs { tabs, .. } = &children[1].kind else {
        panic!()
    };
    assert_eq!(tabs.len(), 3);
    for (h, t) in hs[2..].iter().zip(tabs) {
        assert!(h.tab, "{} is a tab", h.element);
        assert_eq!(h.rect, *t, "{}", h.element);
    }
}

#[test]
fn a_chip_is_as_wide_as_the_slot_allows() {
    let hs = handles(&layout(ONE), area(100.0, 200.0));
    assert_eq!(hs.len(), 1);
    assert_eq!(hs[0].rect.w, 100.0 - 2.0 * CHIP_INSET);
    let hs = handles(&layout(ONE), area(400.0, 200.0));
    assert_eq!(hs[0].rect.w, CHIP_W);
}

#[test]
fn a_slot_too_small_for_a_chip_has_none() {
    let min = CHIP_H + 2.0 * CHIP_INSET;
    assert!(handles(&layout(ONE), area(min - 0.5, 200.0)).is_empty());
    assert!(handles(&layout(ONE), area(400.0, min - 0.5)).is_empty());
    assert_eq!(handles(&layout(ONE), area(min, min)).len(), 1);
}

#[test]
fn a_tab_is_clipped_to_the_strip_and_one_past_it_has_none() {
    let strip = Rect::new(0.0, 0.0, 100.0, 26.0);
    let cut = clip(Rect::new(60.0, 0.0, 120.0, 26.0), strip).unwrap();
    assert_eq!(cut, Rect::new(60.0, 0.0, 40.0, 26.0));
    assert_eq!(clip(Rect::new(100.0, 0.0, 120.0, 26.0), strip), None);
    assert_eq!(clip(Rect::new(0.0, 30.0, 120.0, 26.0), strip), None);
    // No strip left at all: no tab has a handle.
    assert!(handles(&layout(PAIR), area(300.0, 0.0)).is_empty());
    // A strip that fits its tabs hands them over whole.
    assert_eq!(handles(&layout(PAIR), area(300.0, 100.0)).len(), 2);
}

#[test]
fn handle_at_hits_inside_and_misses_at_the_far_edges() {
    let tree = layout(ONE);
    let a = area(400.0, 200.0);
    let r = handles(&tree, a)[0].rect;
    let hit = |x, y| handle_at(&tree, a, x, y);
    assert_eq!(hit(r.x, r.y).as_deref(), Some("a"));
    assert_eq!(hit(r.right() - 0.1, r.bottom() - 0.1).as_deref(), Some("a"));
    assert_eq!(hit(r.right(), r.y), None);
    assert_eq!(hit(r.x, r.bottom()), None);
    assert_eq!(hit(r.x - 0.1, r.y), None);
    assert_eq!(hit(r.x, r.y - 0.1), None);
    assert_eq!(hit(200.0, 150.0), None);
}

#[test]
fn handle_at_finds_a_tab_by_its_element() {
    let tree = layout(STACK);
    let a = area(400.0, 200.0);
    let hs = handles(&tree, a);
    let y = hs.iter().find(|h| h.element == "y").unwrap();
    assert!(y.tab);
    let found = handle_at(&tree, a, y.rect.x + 1.0, y.rect.y + 1.0);
    assert_eq!(found.as_deref(), Some("y"));
}

// ---- dock zones ----

#[test]
fn each_zone_of_a_plain_slot_has_its_place_and_preview() {
    let a = pane_a();
    let t = dock(TWO, "b", a.x + 5.0, a.cy()).unwrap();
    assert_eq!((t.target.as_str(), t.place), ("a", Place::Side(Side::Left)));
    assert_eq!(t.preview, Rect::new(a.x, a.y, a.w / 2.0, a.h));

    let t = dock(TWO, "b", a.right() - 5.0, a.cy()).unwrap();
    assert_eq!(t.place, Place::Side(Side::Right));
    assert_eq!(t.preview, Rect::new(a.x + a.w / 2.0, a.y, a.w / 2.0, a.h));

    let t = dock(TWO, "b", a.cx(), a.y + 5.0).unwrap();
    assert_eq!(t.place, Place::Side(Side::Top));
    assert_eq!(t.preview, Rect::new(a.x, a.y, a.w, a.h / 2.0));

    let t = dock(TWO, "b", a.cx(), a.bottom() - 5.0).unwrap();
    assert_eq!(t.place, Place::Side(Side::Bottom));
    assert_eq!(t.preview, Rect::new(a.x, a.y + a.h / 2.0, a.w, a.h / 2.0));

    let t = dock(TWO, "b", a.cx(), a.cy()).unwrap();
    assert_eq!(t.place, Place::Tab);
    assert_eq!(t.preview, a);
}

#[test]
fn the_inner_half_is_the_tab_zone_and_just_outside_it_is_a_side() {
    let a = pane_a();
    let (ix, iy) = (a.x + a.w * 0.25, a.y + a.h * 0.25);
    let place = |x, y| dock(TWO, "b", x, y).unwrap().place;
    assert_eq!(place(ix, iy), Place::Tab);
    assert_eq!(
        place(a.right() - a.w * 0.25 - 0.5, a.bottom() - a.h * 0.25 - 0.5),
        Place::Tab
    );
    assert_ne!(place(ix - 0.5, a.cy()), Place::Tab);
    assert_ne!(place(a.cx(), iy - 0.5), Place::Tab);
}

#[test]
fn ties_between_sides_go_left_right_top_bottom() {
    // 401x200 gives `a` exactly 200x200 at the origin, so 10/200 compares equal to 10/200.
    let tree = layout(TWO);
    let area = area(401.0, 200.0);
    let a = tree.element_rect(area, "a").unwrap();
    assert_eq!((a.x, a.y, a.w, a.h), (0.0, 0.0, 200.0, 200.0));
    let place = |x, y| dock_at(&tree, area, "b", x, y).unwrap().place;
    // Equally near two edges: the earlier of Left, Right, Top, Bottom wins.
    assert_eq!(place(10.0, 10.0), Place::Side(Side::Left));
    assert_eq!(place(190.0, 10.0), Place::Side(Side::Right));
    assert_eq!(place(10.0, 190.0), Place::Side(Side::Left));
    assert_eq!(place(190.0, 190.0), Place::Side(Side::Right));
}

#[test]
fn the_nearest_edge_is_judged_by_the_panes_own_size() {
    let a = pane_a();
    // 20% in from the left but only 10% down: the top edge is nearer, relative to its size.
    let t = dock(TWO, "b", a.x + a.w * 0.2, a.y + a.h * 0.1).unwrap();
    assert_eq!(t.place, Place::Side(Side::Top));
    let t = dock(TWO, "b", a.x + a.w * 0.1, a.y + a.h * 0.2).unwrap();
    assert_eq!(t.place, Place::Side(Side::Left));
}

#[test]
fn a_point_on_a_divider_is_no_target() {
    let tree = layout(TWO);
    let a = area(401.0, 200.0);
    let solved = tree.solve(a);
    let SolvedKind::Split { splitters, .. } = &solved.kind else {
        panic!()
    };
    let d = splitters[0];
    assert!(d.w > 0.0);
    assert_eq!(dock_at(&tree, a, "b", d.cx(), d.cy()), None);
    // Just beside it, a pane is the target.
    assert!(dock_at(&tree, a, "b", d.x - 1.0, d.cy()).is_some());
}

#[test]
fn a_point_outside_the_area_is_no_target() {
    assert_eq!(dock(TWO, "b", -1.0, 100.0), None);
    assert_eq!(dock(TWO, "b", 100.0, -1.0), None);
    assert_eq!(dock(TWO, "b", 400.0, 100.0), None);
    assert_eq!(dock(TWO, "b", 100.0, 200.0), None);
    // An offset area: the point is judged in the same coordinates.
    let tree = layout(TWO);
    let off = Rect::new(50.0, 30.0, 400.0, 200.0);
    assert_eq!(dock_at(&tree, off, "b", 10.0, 100.0), None);
    assert!(dock_at(&tree, off, "b", 100.0, 100.0).is_some());
}

#[test]
fn dropping_a_plain_slot_on_itself_is_no_target_in_any_zone() {
    let a = pane_a();
    for (x, y) in [
        (a.x + 5.0, a.cy()),
        (a.right() - 5.0, a.cy()),
        (a.cx(), a.y + 5.0),
        (a.cx(), a.bottom() - 5.0),
        (a.cx(), a.cy()),
    ] {
        assert_eq!(dock(TWO, "a", x, y), None, "{x},{y}");
    }
    assert!(dock(TWO, "b", a.cx(), a.cy()).is_some());
}

#[test]
fn a_stack_holding_the_dragged_element_takes_a_side_but_not_the_centre() {
    let tree = layout(STACK);
    let a = area(400.0, 200.0);
    let whole = tree.solve(a);
    let SolvedKind::Split { children, .. } = &whole.kind else {
        panic!()
    };
    let s = children[1].rect;
    assert_eq!(dock_at(&tree, a, "x", s.cx(), s.cy()), None);
    let t = dock_at(&tree, a, "x", s.right() - 3.0, s.cy()).unwrap();
    assert_eq!(t.place, Place::Side(Side::Right));
    assert_eq!(t.target, "y");
    // Another element's centre drop on that stack is allowed.
    let t = dock_at(&tree, a, "a", s.cx(), s.cy()).unwrap();
    assert_eq!(t.place, Place::Tab);
}

#[test]
fn a_stack_target_names_its_active_element_and_covers_the_strip() {
    let tree = layout(STACK);
    let a = area(400.0, 200.0);
    let solved = tree.solve(a);
    let SolvedKind::Split { children, .. } = &solved.kind else {
        panic!()
    };
    let whole = children[1].rect;
    // A point in the strip belongs to the stack; the zones are over the whole stack.
    let t = dock_at(&tree, a, "a", whole.cx(), whole.y + 5.0).unwrap();
    assert_eq!(t.target, "y");
    assert_eq!(t.place, Place::Side(Side::Top));
    assert_eq!(
        t.preview,
        Rect::new(whole.x, whole.y, whole.w, whole.h / 2.0)
    );
    let t = dock_at(&tree, a, "a", whole.cx(), whole.cy()).unwrap();
    assert_eq!(
        (t.target.as_str(), t.place, t.preview),
        ("y", Place::Tab, whole)
    );
}

#[test]
fn a_stack_of_fewer_than_two_slots_holding_the_dragged_element_is_no_target() {
    // Built by hand, so no parser refusal can skip the check.
    let tree = Layout::new(Node::Split(Split {
        dir: Dir::H,
        sizes: vec![0.5, 0.5],
        mins: vec![0.0, 0.0],
        children: vec![
            Node::Slot(Slot::new("a")),
            Node::Tabs(Tabs {
                children: vec![Slot::new("x")],
                active: 0,
            }),
        ],
    }));
    let a = area(400.0, 200.0);
    for (x, y) in [(399.0, 100.0), (300.0, 100.0), (300.0, 5.0)] {
        assert_eq!(dock_at(&tree, a, "x", x, y), None, "{x},{y}");
    }
    assert!(dock_at(&tree, a, "a", 300.0, 100.0).is_some());
}

#[test]
fn dragging_the_active_tab_to_a_side_of_its_own_stack_targets_another_member() {
    // `y` is the active tab of the stack x, y, z.
    let tree = layout(STACK);
    let a = area(400.0, 200.0);
    let solved = tree.solve(a);
    let SolvedKind::Split { children, .. } = &solved.kind else {
        panic!()
    };
    let s = children[1].rect;
    let t = dock_at(&tree, a, "y", s.right() - 3.0, s.cy()).unwrap();
    assert_eq!(t.place, Place::Side(Side::Right));
    assert_ne!(t.target, "y");
    assert!(["x", "z"].contains(&t.target.as_str()), "{}", t.target);
    let mut moved = tree.clone();
    assert!(moved.move_element("y", &t.target, t.place));
}

#[test]
fn an_unknown_dragged_element_is_no_target() {
    assert_eq!(dock(TWO, "nope", 100.0, 100.0), None);
}
