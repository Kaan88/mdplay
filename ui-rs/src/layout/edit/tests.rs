use super::*;
use crate::layout::{Dir, Layout, Node, Split, Tabs};

fn lay(body: &str) -> Layout {
    Layout::parse(&format!("(mdplay-layout 1 {body})")).expect("test layout parses")
}

fn ids(l: &Layout) -> Vec<String> {
    l.elements()
}

fn def() -> Layout {
    Layout::default_layout()
}

fn root_split(l: &Layout) -> &Split {
    match l.root() {
        Node::Split(s) => s,
        other => panic!("root is not a split: {other:?}"),
    }
}

fn child_split(s: &Split, i: usize) -> &Split {
    match &s.children[i] {
        Node::Split(s) => s,
        other => panic!("child {i} is not a split: {other:?}"),
    }
}

fn child_tabs(s: &Split, i: usize) -> &Tabs {
    match &s.children[i] {
        Node::Tabs(t) => t,
        other => panic!("child {i} is not tabs: {other:?}"),
    }
}

fn near(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() < 1e-5, "{a:?} vs {b:?}");
    }
}

/// The tree-wide rules every successful edit keeps.
fn check(l: &Layout) {
    let text = l.to_text();
    assert_eq!(
        Layout::parse(&text).as_ref(),
        Some(l),
        "round trip:\n{text}"
    );
    let all = ids(l);
    let mut sorted = all.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), all.len(), "an element twice: {all:?}");
    fn walk(n: &Node, parent: Option<Dir>) {
        match n {
            Node::Slot(_) => {}
            Node::Tabs(t) => {
                assert!(t.children.len() >= 2, "stack of {}", t.children.len());
                assert!(t.active < t.children.len(), "active out of range");
            }
            Node::Split(s) => {
                assert!(s.children.len() >= 2, "split of {}", s.children.len());
                assert_eq!(s.sizes.len(), s.children.len());
                assert_eq!(s.mins.len(), s.children.len());
                assert_ne!(parent, Some(s.dir), "split directly in a split of its dir");
                s.children.iter().for_each(|c| walk(c, Some(s.dir)));
            }
        }
    }
    walk(l.root(), None);
}

// ---- queries ----

#[test]
fn default_layout_elements_and_free() {
    let l = def();
    assert_eq!(
        ids(&l),
        [
            "album-art",
            "playlist",
            "now-playing",
            "spectrum",
            "console"
        ]
    );
    // The empty element is always free: there may be any number (D-104).
    assert_eq!(
        l.free_elements(),
        ["properties", "playlists", "lyrics", "listenbrainz", "empty"]
    );
    assert!(l.contains("console"));
    assert!(!l.contains("properties"));
}

// ---- replace ----

#[test]
fn replace_in_plain_slot_keeps_sizes() {
    let mut l = def();
    assert!(l.replace("album-art", "properties"));
    assert_eq!(ids(&l)[0], "properties");
    let s = root_split(&l);
    near(&s.sizes, &[0.25, 0.75]);
    near(&s.mins, &[150.0, 240.0]);
    assert!(l.free_elements().contains(&"album-art"));
    check(&l);
}

#[test]
fn replace_in_stack_keeps_active() {
    let mut l = def();
    assert!(l.set_active(&[1, 1], 2));
    assert!(l.replace("spectrum", "properties"));
    let t = child_tabs(child_split(root_split(&l), 1), 1);
    assert_eq!(t.active, 2);
    assert_eq!(t.children[1].element().unwrap_or(""), "properties");
    check(&l);
}

#[test]
fn replace_refused_for_used_absent_and_invalid() {
    for (old, new) in [
        ("album-art", "playlist"),
        ("album-art", "album-art"),
        ("properties", "console"),
        ("nope", "x"),
        ("album-art", "bad id"),
        ("album-art", ""),
        ("album-art", "a(b"),
    ] {
        let mut l = def();
        assert!(!l.replace(old, new), "{old} -> {new}");
        assert_eq!(l, def());
    }
}

// ---- insert ----

#[test]
fn insert_on_each_side_of_a_root_slot() {
    for (side, dir, first) in [
        (Side::Left, Dir::H, "n"),
        (Side::Right, Dir::H, "a"),
        (Side::Top, Dir::V, "n"),
        (Side::Bottom, Dir::V, "a"),
    ] {
        let mut l = lay("(slot a)");
        assert!(l.insert("a", "n", Place::Side(side)));
        let s = root_split(&l);
        assert_eq!(s.dir, dir, "{side:?}");
        assert_eq!(ids(&l)[0], first, "{side:?}");
        near(&s.sizes, &[0.5, 0.5]);
        near(&s.mins, &[NEW_MIN, NEW_MIN]);
        check(&l);
    }
}

#[test]
fn insert_in_a_split_of_the_same_dir_halves_the_target() {
    let mut l = def();
    assert!(l.insert("album-art", "properties", Place::Side(Side::Right)));
    let s = root_split(&l);
    near(&s.sizes, &[0.125, 0.125, 0.75]);
    near(&s.mins, &[150.0, NEW_MIN, 240.0]);
    assert_eq!(ids(&l)[..2], ["album-art", "properties"]);
    check(&l);

    let mut l = def();
    assert!(l.insert("album-art", "properties", Place::Side(Side::Left)));
    let s = root_split(&l);
    near(&s.sizes, &[0.125, 0.125, 0.75]);
    near(&s.mins, &[NEW_MIN, 150.0, 240.0]);
    assert_eq!(ids(&l)[..2], ["properties", "album-art"]);
    check(&l);

    // The vertical split holds the playlist: Above and Below are its dir.
    let mut l = def();
    assert!(l.insert("playlist", "properties", Place::Side(Side::Top)));
    let inner = child_split(root_split(&l), 1);
    near(&inner.sizes, &[0.35, 0.35, 0.3]);
    near(&inner.mins, &[NEW_MIN, 200.0, 100.0]);
    check(&l);
}

#[test]
fn insert_in_a_split_of_the_other_dir_wraps_the_target() {
    for (side, first) in [(Side::Top, "properties"), (Side::Bottom, "album-art")] {
        let mut l = def();
        assert!(l.insert("album-art", "properties", Place::Side(side)));
        let s = root_split(&l);
        // The wrapper takes the slot's place and its fraction and min in the parent.
        near(&s.sizes, &[0.25, 0.75]);
        near(&s.mins, &[150.0, 240.0]);
        let w = child_split(s, 0);
        assert_eq!(w.dir, Dir::V);
        near(&w.sizes, &[0.5, 0.5]);
        near(&w.mins, &[NEW_MIN, NEW_MIN]);
        assert_eq!(ids(&l)[0], first);
        check(&l);
    }
    let mut l = def();
    assert!(l.insert("playlist", "properties", Place::Side(Side::Right)));
    let w = child_split(child_split(root_split(&l), 1), 0);
    assert_eq!(w.dir, Dir::H);
    assert_eq!(ids(&l)[1..3], ["playlist", "properties"]);
    check(&l);
}

#[test]
fn insert_beside_a_slot_in_a_stack_takes_the_whole_stack() {
    // Same dir as the parent: the stack stays one child and the new slot goes after it.
    let mut l = def();
    assert!(l.insert("spectrum", "properties", Place::Side(Side::Bottom)));
    let inner = child_split(root_split(&l), 1);
    assert_eq!(inner.children.len(), 3);
    assert_eq!(child_tabs(inner, 1).children.len(), 3);
    near(&inner.sizes, &[0.7, 0.15, 0.15]);
    check(&l);

    // The other dir: the stack is wrapped, whole.
    let mut l = def();
    assert!(l.insert("console", "properties", Place::Side(Side::Left)));
    let w = child_split(child_split(root_split(&l), 1), 1);
    assert_eq!(w.dir, Dir::H);
    assert_eq!(child_tabs(w, 1).children.len(), 3);
    check(&l);
}

#[test]
fn insert_as_tab_on_a_slot_and_on_a_stack() {
    let mut l = def();
    assert!(l.insert("playlist", "properties", Place::Tab));
    let t = child_tabs(child_split(root_split(&l), 1), 0);
    assert_eq!(t.active, 1);
    assert_eq!(t.children[0].element().unwrap_or(""), "playlist");
    assert_eq!(t.children[1].element().unwrap_or(""), "properties");
    check(&l);

    let mut l = def();
    assert!(l.insert("spectrum", "properties", Place::Tab));
    let t = child_tabs(child_split(root_split(&l), 1), 1);
    assert_eq!(t.children.len(), 4);
    assert_eq!(t.active, 3);
    assert_eq!(t.children[3].element().unwrap_or(""), "properties");
    check(&l);
}

#[test]
fn insert_refused_for_used_invalid_or_absent() {
    for (target, element, place) in [
        ("album-art", "playlist", Place::Tab),
        ("album-art", "album-art", Place::Side(Side::Left)),
        ("album-art", "bad id", Place::Tab),
        ("album-art", "", Place::Side(Side::Left)),
        ("nope", "properties", Place::Side(Side::Left)),
        ("nope", "properties", Place::Tab),
    ] {
        let mut l = def();
        assert!(!l.insert(target, element, place), "{target} {element}");
        assert_eq!(l, def());
    }
}

// ---- remove ----

#[test]
fn remove_from_a_split_of_three_does_not_rescale() {
    let mut l = lay("(split h 0.2 10 0.3 20 0.5 30 (slot a) (slot b) (slot c))");
    assert!(l.remove("b"));
    let s = root_split(&l);
    near(&s.sizes, &[0.2, 0.5]);
    near(&s.mins, &[10.0, 30.0]);
    assert_eq!(ids(&l), ["a", "c"]);
    check(&l);
}

#[test]
fn remove_from_a_split_of_two_collapses_into_the_other_child() {
    let mut l = def();
    assert!(l.remove("album-art"));
    // The vertical split is the root now.
    let s = root_split(&l);
    assert_eq!(s.dir, Dir::V);
    near(&s.sizes, &[0.7, 0.3]);
    check(&l);

    let mut l = def();
    assert!(l.remove("playlist"));
    let s = root_split(&l);
    assert_eq!(s.dir, Dir::H);
    near(&s.sizes, &[0.25, 0.75]);
    near(&s.mins, &[150.0, 240.0]);
    assert_eq!(child_tabs(s, 1).children.len(), 3);
    check(&l);
}

#[test]
fn remove_from_a_stack_moves_active_with_its_slot() {
    let cases = [
        // (active before, removed, active after)
        (2, "spectrum", 1),
        (1, "spectrum", 0),
        (1, "now-playing", 0),
        (0, "now-playing", 0),
        (0, "console", 0),
        (1, "console", 1),
        (2, "console", 1),
    ];
    for (active, gone, after) in cases {
        let mut l = def();
        l.set_active(&[1, 1], active);
        assert!(l.remove(gone));
        let t = child_tabs(child_split(root_split(&l), 1), 1);
        assert_eq!(t.children.len(), 2);
        assert_eq!(t.active, after, "active {active}, removed {gone}");
        if ["now-playing", "spectrum", "console"][active] != gone {
            // Another slot went: the one showing is still showing.
            assert_eq!(
                t.children[t.active].element().unwrap_or(""),
                ["now-playing", "spectrum", "console"][active]
            );
        }
        check(&l);
    }
    // Active stays on the same slot when another is removed.
    let mut l = def();
    l.set_active(&[1, 1], 2);
    assert!(l.remove("now-playing"));
    let t = child_tabs(child_split(root_split(&l), 1), 1);
    assert_eq!(t.children[t.active].element().unwrap_or(""), "console");
}

#[test]
fn remove_from_a_stack_of_two_collapses_to_a_slot() {
    let mut l = lay("(split h 0.5 10 0.5 20 (slot a) (tabs 1 (slot b) (slot c)))");
    assert!(l.remove("b"));
    let s = root_split(&l);
    assert!(matches!(&s.children[1], Node::Slot(x) if x.element == "c"));
    near(&s.sizes, &[0.5, 0.5]);
    near(&s.mins, &[10.0, 20.0]);
    check(&l);
}

#[test]
fn remove_refused_for_the_last_and_for_an_absent_element() {
    let mut l = lay("(slot a)");
    assert!(!l.remove("a"));
    assert_eq!(l, lay("(slot a)"));
    let mut l = def();
    assert!(!l.remove("properties"));
    assert_eq!(l, def());
    let mut l = lay("(tabs 0 (slot a) (slot b))");
    assert!(l.remove("a"));
    assert_eq!(l, lay("(slot b)"));
    assert!(!l.remove("b"));
}

#[test]
fn remove_merges_a_collapsed_split_into_a_parent_of_its_dir() {
    // h [a, v [h [b, c], d]]: removing d leaves the inner h alone in the v, which is then the
    // outer h's child: merged, its fractions sharing the 0.6 the v had.
    let mut l = lay("(split h 0.4 10 0.6 30 (slot a) \
         (split v 0.5 40 0.5 50 \
           (split h 0.25 11 0.75 12 (slot b) (slot c)) (slot d)))");
    assert!(l.remove("d"));
    let s = root_split(&l);
    assert_eq!(s.children.len(), 3);
    near(&s.sizes, &[0.4, 0.15, 0.45]);
    near(&s.mins, &[10.0, 11.0, 12.0]);
    assert_eq!(ids(&l), ["a", "b", "c"]);
    check(&l);
}

// ---- move ----

#[test]
fn move_onto_each_side_of_a_target() {
    for (side, dir, album_first) in [
        (Side::Left, Dir::H, true),
        (Side::Right, Dir::H, false),
        (Side::Top, Dir::V, true),
        (Side::Bottom, Dir::V, false),
    ] {
        let mut l = def();
        assert!(l.move_element("album-art", "playlist", Place::Side(side)));
        check(&l);
        let root = root_split(&l);
        if dir == Dir::H {
            // The playlist's column is the root now: a wrapper beside the playlist.
            assert_eq!(root.dir, Dir::V);
            assert_eq!(child_split(root, 0).dir, Dir::H, "{side:?}");
        } else {
            // Same dir as the root: beside the playlist in it.
            assert_eq!(root.dir, Dir::V);
            assert_eq!(root.children.len(), 3, "{side:?}");
        }
        let first = if album_first { "album-art" } else { "playlist" };
        assert_eq!(ids(&l)[0], first, "{side:?}");
        assert_eq!(l.elements().len(), 5);
    }
}

#[test]
fn move_as_a_tab() {
    let mut l = def();
    assert!(l.move_element("album-art", "playlist", Place::Tab));
    let t = child_tabs(root_split(&l), 0);
    assert_eq!(t.children.len(), 2);
    assert_eq!(t.active, 1);
    assert_eq!(t.children[1].element().unwrap_or(""), "album-art");
    check(&l);
}

#[test]
fn move_out_of_a_stack_beside_the_same_stack() {
    let mut l = def();
    assert!(l.move_element("console", "spectrum", Place::Side(Side::Right)));
    let w = child_split(child_split(root_split(&l), 1), 1);
    assert_eq!(w.dir, Dir::H);
    let t = child_tabs(w, 0);
    assert_eq!(t.children.len(), 2);
    assert!(matches!(&w.children[1], Node::Slot(s) if s.element == "console"));
    check(&l);
}

#[test]
fn move_refused_for_self_absent_and_no_ops() {
    for (e, t, p) in [
        ("album-art", "album-art", Place::Side(Side::Left)),
        ("album-art", "nope", Place::Tab),
        ("nope", "album-art", Place::Tab),
        ("properties", "album-art", Place::Tab),
        // Into the stack it is already in.
        ("console", "spectrum", Place::Tab),
        ("spectrum", "console", Place::Tab),
    ] {
        let mut l = def();
        assert!(!l.move_element(e, t, p), "{e} {t}");
        assert_eq!(l, def());
    }
}

#[test]
fn move_that_would_change_nothing_is_refused() {
    // Two panes in a horizontal split with the sizes an edit gives new panes: taking `a` out and
    // putting it Left of `b` rebuilds the very same tree.
    let mut l = lay("(split h 0.5 100 0.5 100 (slot a) (slot b))");
    let before = l.clone();
    assert!(!l.move_element("a", "b", Place::Side(Side::Left)));
    assert_eq!(l, before);
}

#[test]
fn move_as_a_tab_onto_a_different_stack() {
    let mut l = def();
    assert!(l.move_element("album-art", "spectrum", Place::Tab));
    // The root split collapsed to the vertical one; the stack grew and shows the newcomer.
    let t = child_tabs(root_split(&l), 1);
    assert_eq!(t.children.len(), 4);
    assert_eq!(t.active, 3);
    assert_eq!(t.children[3].element().unwrap_or(""), "album-art");
    assert!(!ids(&l).is_empty());
    check(&l);

    // Out of one stack into another.
    let mut l =
        lay("(split h 0.5 0 0.5 0 (tabs 0 (slot a) (slot b) (slot c)) (tabs 1 (slot d) (slot e)))");
    assert!(l.move_element("b", "d", Place::Tab));
    let s = root_split(&l);
    assert_eq!(child_tabs(s, 0).children.len(), 2);
    let t = child_tabs(s, 1);
    assert_eq!(t.children.len(), 3);
    assert_eq!(t.children[2].element().unwrap_or(""), "b");
    assert_eq!(t.active, 2);
    check(&l);
}

#[test]
fn remove_resets_fractions_that_would_sum_to_zero() {
    let mut l = lay("(split h 0 0 0 0 1 0 (slot a) (slot b) (slot c))");
    assert!(l.remove("c"));
    near(&root_split(&l).sizes, &[1.0, 1.0]);
    check(&l);
}

#[test]
fn remove_from_a_one_slot_stack_drops_it_from_its_split() {
    let mut l = lay("(split h 0.5 0 0.5 0 (slot a) (tabs 0 (slot b)))");
    assert!(l.remove("b"));
    assert_eq!(l, lay("(slot a)"));
    check(&l);
}

#[test]
fn remove_from_a_one_child_split_drops_it_from_its_parent() {
    let mut l = lay("(split v 0.5 0 0.5 0 (slot a) (split h 1 0 (slot b)))");
    assert!(l.remove("b"));
    assert_eq!(l, lay("(slot a)"));
    check(&l);
}

#[test]
fn move_out_of_a_one_slot_stack_or_one_child_split_works() {
    let mut l = lay("(split h 0.5 0 0.5 0 (slot a) (tabs 0 (slot b)))");
    assert!(l.move_element("b", "a", Place::Side(Side::Top)));
    assert_eq!(ids(&l), ["b", "a"]);
    check(&l);
    let mut l = lay("(split v 0.5 0 0.5 0 (slot a) (split h 1 0 (slot b)))");
    assert!(l.move_element("b", "a", Place::Tab));
    assert_eq!(ids(&l), ["a", "b"]);
    check(&l);
}

#[test]
fn insert_into_a_one_child_split_leaves_a_normal_tree() {
    let mut l = lay("(split h 1 0 (slot a))");
    assert!(l.insert("a", "b", Place::Side(Side::Top)));
    assert_eq!(root_split(&l).dir, Dir::V);
    assert_eq!(ids(&l), ["b", "a"]);
    check(&l);
}

#[test]
fn insert_works_on_the_normalised_tree_not_the_raw_one() {
    // The inner split has one child and vanishes: `a` sits directly in the vertical split, so a
    // Right insert wraps it (new mins) instead of halving inside the vanishing split.
    let mut l = lay("(split v 0.5 0 0.5 0 (slot x) (split h 1 0 (slot a)))");
    assert!(l.insert("a", "n", Place::Side(Side::Right)));
    let w = child_split(root_split(&l), 1);
    assert_eq!(w.dir, Dir::H);
    near(&w.sizes, &[0.5, 0.5]);
    near(&w.mins, &[NEW_MIN, NEW_MIN]);
    assert_eq!(ids(&l), ["x", "a", "n"]);
    check(&l);
}

#[test]
fn remove_works_on_the_normalised_tree_not_the_raw_one() {
    // The inner h merges into the outer h (sharing its 0.5): removing `a` leaves b with 0.25.
    let mut l = lay("(split h 0.5 0 0.5 0 (slot x) (split h 0.5 0 0.5 0 (slot a) (slot b)))");
    assert!(l.remove("a"));
    near(&root_split(&l).sizes, &[0.5, 0.25]);
    assert_eq!(ids(&l), ["x", "b"]);
    check(&l);
}

#[test]
fn replace_normalises_a_tree_that_was_not() {
    let mut l = lay("(split h 1 0 (tabs 0 (slot a)))");
    assert!(l.replace("a", "b"));
    assert_eq!(l, lay("(slot b)"));
    check(&l);
}

// ---- a long sequence ----

#[derive(Clone, Copy, Debug)]
enum Op {
    Replace,
    Insert,
    Remove,
    Move,
}

#[test]
fn a_long_deterministic_sequence_keeps_every_rule() {
    let pool = [
        "playlist",
        "album-art",
        "now-playing",
        "spectrum",
        "console",
        "properties",
        "x1",
        "x2",
        "x3",
        "x4",
    ];
    let places = [
        Place::Side(Side::Left),
        Place::Side(Side::Right),
        Place::Side(Side::Top),
        Place::Side(Side::Bottom),
        Place::Tab,
    ];
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move |n: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % n
    };
    // The default layout, then trees the parser accepts that are not in normal form.
    let starts = [
        def(),
        lay("(split h 1 0 (slot playlist))"),
        lay("(split h 0.5 0 0.5 0 (slot album-art) (tabs 0 (slot console)))"),
        lay("(split v 0.5 0 0.5 0 (slot x1) (split h 1 0 (slot x2)))"),
        lay(
            "(split h 0.3 10 0.7 20 (split h 0.5 5 0.5 6 (slot playlist) (slot x3)) (tabs 0 (slot console) (slot properties)))",
        ),
    ];
    let mut done = [0usize; 4];
    for (start, mut l) in starts.into_iter().enumerate() {
        for step in 0..60 {
            let op = [
                Op::Replace,
                Op::Insert,
                Op::Remove,
                Op::Move,
                Op::Insert,
                Op::Move,
            ][next(6)];
            let a = pool[next(pool.len())];
            let b = pool[next(pool.len())];
            let p = places[next(places.len())];
            let before = l.clone();
            let ok = match op {
                Op::Replace => l.replace(a, b),
                Op::Insert => l.insert(a, b, p),
                Op::Remove => l.remove(a),
                Op::Move => l.move_element(a, b, p),
            };
            if ok {
                done[op as usize] += 1;
                assert_ne!(l, before, "step {step} {op:?} said it changed the tree");
            } else {
                assert_eq!(
                    l, before,
                    "step {step} {op:?} {a} {b}: a refusal changed the tree"
                );
            }
            if ok {
                check(&l);
            }
        }
        assert!(!l.elements().is_empty(), "start {start} emptied the tree");
    }
    assert!(
        done.iter().all(|&n| n >= 4),
        "the sequence should exercise every op: {done:?}"
    );
}

// ---- limits ----

#[test]
fn an_edit_past_the_depth_limit_is_refused() {
    // Alternate Right and Below of the newest element: each step is one level deeper.
    let mut l = lay("(slot e0)");
    let mut n = 0;
    loop {
        let side = if n % 2 == 0 {
            Side::Right
        } else {
            Side::Bottom
        };
        let before = l.clone();
        if !l.insert(&format!("e{n}"), &format!("e{}", n + 1), Place::Side(side)) {
            assert_eq!(l, before);
            break;
        }
        check(&l);
        n += 1;
        assert!(n < 100, "the depth limit never stopped the nesting");
    }
    // The root is depth 1, so the 24th level holds e23: a tab stack there would put slots at 25.
    assert_eq!(n, 23);
    let before = l.clone();
    assert!(!l.insert("e23", "late", Place::Tab));
    assert_eq!(l, before);
}

#[test]
fn an_edit_past_the_node_limit_is_refused() {
    // One horizontal split of 255 slots is 256 nodes; one more is refused.
    let mut l = lay("(slot e0)");
    for n in 0..254 {
        assert!(l.insert(
            &format!("e{n}"),
            &format!("e{}", n + 1),
            Place::Side(Side::Right)
        ));
    }
    assert_eq!(l.elements().len(), 255);
    let before = l.clone();
    assert!(!l.insert("e254", "one-too-many", Place::Side(Side::Right)));
    assert_eq!(l, before);
    assert!(!l.insert("e0", "one-too-many", Place::Tab));
    assert_eq!(l, before);
    check(&before);
}

#[test]
fn listenbrainz_is_optional_and_single_instance() {
    let mut layout = def();
    assert!(!layout.contains("listenbrainz"));
    assert!(layout.free_elements().contains(&"listenbrainz"));
    assert!(layout.replace("album-art", "listenbrainz"));
    assert!(!layout.free_elements().contains(&"listenbrainz"));
    assert!(!layout.replace("playlist", "listenbrainz"));
    check(&layout);
}
