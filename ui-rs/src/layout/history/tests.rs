use super::*;

fn s(x: &str) -> String {
    x.to_string()
}

#[test]
fn undo_and_redo_walk_in_order() {
    let mut h = History::new();
    h.record(s("a"));
    h.record(s("b"));
    assert!(h.can_undo() && !h.can_redo());
    assert_eq!(h.undo(s("c")), Some(s("b")));
    assert_eq!(h.undo(s("b")), Some(s("a")));
    assert!(!h.can_undo() && h.can_redo());
    assert_eq!(h.redo(s("a")), Some(s("b")));
    assert_eq!(h.redo(s("b")), Some(s("c")));
    assert_eq!(h.redo(s("c")), None);
    assert!(h.can_undo());
}

#[test]
fn record_clears_redo() {
    let mut h = History::new();
    h.record(s("a"));
    h.undo(s("b"));
    assert!(h.can_redo());
    h.record(s("x"));
    assert!(!h.can_redo());
    assert_eq!(h.redo(s("y")), None);
}

#[test]
fn undo_and_redo_on_empty_are_none_and_push_nothing() {
    let mut h = History::new();
    assert_eq!(h.undo(s("a")), None);
    assert!(!h.can_redo());
    assert_eq!(h.redo(s("a")), None);
    assert!(!h.can_undo());
}

#[test]
fn clear_empties_both_sides() {
    let mut h = History::new();
    h.record(s("a"));
    h.undo(s("b"));
    h.record(s("c"));
    h.undo(s("d"));
    h.clear();
    assert!(!h.can_undo() && !h.can_redo());
}

#[test]
fn depth_cap_drops_the_oldest() {
    let mut h = History::new();
    for i in 0..DEPTH + 5 {
        h.record(i.to_string());
    }
    let mut got = Vec::new();
    while let Some(x) = h.undo(s("-")) {
        got.push(x);
    }
    assert_eq!(got.len(), DEPTH);
    assert_eq!(got[0], (DEPTH + 4).to_string());
    assert_eq!(got[DEPTH - 1], "5");
}

#[test]
fn depth_cap_holds_on_the_redo_side() {
    // Fill redo to the cap directly, then push one more through undo: the oldest goes.
    let mut h = History::new();
    h.redo = (0..DEPTH).map(|i| i.to_string()).collect();
    h.undo = vec![s("u")];
    h.undo(s("new"));
    assert_eq!(h.redo.len(), DEPTH);
    assert_eq!(h.redo[0], "1");
    assert_eq!(h.redo[DEPTH - 1], "new");
}

#[test]
fn byte_cap_drops_the_oldest() {
    let mut h = History::new();
    let third = "x".repeat(MAX_BYTES / 3 + 1);
    h.record(format!("1{third}"));
    h.record(format!("2{third}"));
    h.record(format!("3{third}"));
    h.record(format!("4{third}"));
    assert_eq!(h.undo.len(), 2);
    assert!(h.undo[0].starts_with('3') && h.undo[1].starts_with('4'));
}

#[test]
fn byte_cap_keeps_one_oversized_newest() {
    let mut h = History::new();
    h.record(s("small"));
    let big = "y".repeat(MAX_BYTES + 10);
    h.record(big.clone());
    assert_eq!(h.undo.len(), 1);
    assert_eq!(h.undo(s("c")), Some(big));
    assert!(!h.can_undo());
}

#[test]
fn byte_cap_applies_to_the_redo_side() {
    let mut h = History::new();
    h.record(s("a"));
    h.record(s("b"));
    let big = "z".repeat(MAX_BYTES + 1);
    h.undo(big);
    h.undo(s("small"));
    assert_eq!(h.redo.len(), 1);
    assert_eq!(h.redo[0], "small");
}

#[test]
fn byte_cap_applies_to_the_undo_side_after_redo() {
    let mut h = History::new();
    h.undo = vec!["b".repeat(MAX_BYTES + 1)];
    h.redo = vec![s("r")];
    let big2 = "c".repeat(MAX_BYTES + 1);
    assert_eq!(h.redo(big2.clone()), Some(s("r")));
    assert_eq!(h.undo, vec![big2]);
}

#[test]
fn a_side_of_exactly_max_bytes_is_kept_whole() {
    let mut h = History::new();
    h.record("a".repeat(MAX_BYTES / 2));
    h.record("b".repeat(MAX_BYTES / 2));
    assert_eq!(h.undo.iter().map(String::len).sum::<usize>(), MAX_BYTES);
    assert_eq!(h.undo.len(), 2);
}
