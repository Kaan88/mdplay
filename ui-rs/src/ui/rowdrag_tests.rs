//! Tests of dragging in the playlist view (D-036).

use super::*;
use crate::host::fake;
use crate::playlist::rows::Row;
use crate::playlist::{Insert, ROW_H};

/// An app over a flat playlist of `n` items, "Item 0" up, nothing selected.
fn drag_app(n: usize) -> App {
    fake::reset();
    fake::with(|h| {
        h.pl = (0..n).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; n];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a
}

fn rect(a: &App) -> Rect {
    a.playlist_rect().expect("a playlist")
}

/// A point on view row `r` (from the top of the view), `frac` of the way down it.
fn at_row(a: &App, r: usize, frac: f32) -> (i32, i32) {
    let v = rect(a);
    (
        (v.x + 60.0) as i32,
        (v.y + (r as f32 + frac) * ROW_H) as i32,
    )
}

fn queued(a: &App) -> Vec<String> {
    a.pending.iter().map(|x| format!("{x:?}")).collect()
}

/// The fake playlist's titles, in order.
fn titles() -> Vec<String> {
    fake::with(|h| h.pl.clone())
}

fn selected() -> Vec<usize> {
    fake::with(|h| {
        h.pl_selected
            .iter()
            .enumerate()
            .filter(|(_, s)| **s)
            .map(|(i, _)| i)
            .collect()
    })
}

/// Runs what is queued, then the playlist event foobar2000 sends for it.
fn run(a: &mut App) {
    a.apply_actions();
    a.event(host::EV_PLAYLIST, 0.0);
}

/// Presses at `from`, moves to `to` in two steps, and lets go there.
fn drag(a: &mut App, from: (i32, i32), to: (i32, i32)) {
    a.mouse_move(from.0, from.1, false);
    a.mouse_down(from.0, from.1);
    a.mouse_move(from.0, from.1 + 6, true);
    a.mouse_move(to.0, to.1, true);
    a.mouse_up(to.0, to.1);
}

fn px(a: &App, x: f32, y: f32) -> Rgb {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

#[test]
fn a_row_dragged_down_lands_after_the_row_it_is_dropped_in_the_lower_half_of() {
    let mut a = drag_app(10);
    let (f, t) = (at_row(&a, 1, 0.5), at_row(&a, 4, 0.75));
    drag(&mut a, f, t);
    assert_eq!(queued(&a), ["PlSelect(1)", "PlMove(5)"]);
    run(&mut a);
    assert_eq!(
        titles()[..6],
        ["Item 0", "Item 2", "Item 3", "Item 4", "Item 1", "Item 5"]
    );
    // The selection and the focus went with the item.
    assert_eq!(selected(), [4]);
    assert_eq!(a.playlist.focus(), Some(4));
}

#[test]
fn a_row_dragged_up_lands_before_the_row_it_is_dropped_in_the_upper_half_of() {
    let mut a = drag_app(10);
    let (f, t) = (at_row(&a, 6, 0.5), at_row(&a, 2, 0.25));
    drag(&mut a, f, t);
    assert_eq!(queued(&a), ["PlSelect(6)", "PlMove(2)"]);
    run(&mut a);
    assert_eq!(titles()[..4], ["Item 0", "Item 1", "Item 6", "Item 2"]);
}

#[test]
fn a_drop_below_the_last_row_goes_to_the_end() {
    let mut a = drag_app(5);
    let v = rect(&a);
    let below = ((v.x + 60.0) as i32, (v.bottom() - 30.0) as i32);
    let (f, t) = (at_row(&a, 0, 0.5), below);
    drag(&mut a, f, t);
    assert_eq!(queued(&a), ["PlSelect(0)", "PlMove(5)"]);
    run(&mut a);
    assert_eq!(titles(), ["Item 1", "Item 2", "Item 3", "Item 4", "Item 0"]);
}

#[test]
fn a_press_that_moves_less_than_the_threshold_is_a_click() {
    let mut a = drag_app(10);
    let (x, y) = at_row(&a, 3, 0.5);
    let step = rowdrag::START as i32 - 1;
    a.mouse_down(x, y);
    a.mouse_move(x + step, y + step, true);
    assert_eq!(a.playlist.insert(), None);
    a.mouse_up(x + step, y + step);
    assert_eq!(queued(&a), ["PlSelect(3)"]);
    // At the threshold it is a drag.
    let mut a = drag_app(10);
    a.mouse_down(x, y);
    a.mouse_move(x, y + rowdrag::START as i32, true);
    assert!(a.row_dragging());
}

#[test]
fn a_drag_shows_a_marker_on_the_row_edge_it_would_land_at_and_the_release_takes_it_away() {
    let mut a = drag_app(10);
    let (x, y) = at_row(&a, 1, 0.5);
    a.mouse_down(x, y);
    let (tx, ty) = at_row(&a, 4, 0.75);
    a.mouse_move(tx, ty, true);
    assert_eq!(a.playlist.insert(), Some(Insert { to: 5, line: 5 }));
    a.paint();
    // The marker: the accent across the columns, on the edge between rows 4 and 5.
    let v = rect(&a);
    let edge = v.y + 5.0 * ROW_H;
    assert_eq!(px(&a, v.x + 200.0, edge - 0.5), a.skin.pal.accent);
    assert_eq!(px(&a, v.x + 200.0, edge + 0.5), a.skin.pal.accent);
    assert_ne!(px(&a, v.x + 200.0, edge + 3.0), a.skin.pal.accent);
    // It ends with the selection band: tinted rows reach the view's edge, rounded rows' box
    // ends 4 px inside it.
    assert_eq!(px(&a, v.right() - 4.5, edge - 0.5), a.skin.pal.accent);
    a.skin.rows = theme::Rows::Rounded;
    a.paint();
    assert_ne!(px(&a, v.right() - 4.5, edge - 0.5), a.skin.pal.accent);
    assert_eq!(px(&a, v.right() - 8.5, edge - 0.5), a.skin.pal.accent);
    // Moving on moves it.
    let (tx, ty) = at_row(&a, 7, 0.25);
    a.mouse_move(tx, ty, true);
    assert_eq!(a.playlist.insert(), Some(Insert { to: 7, line: 7 }));
    a.mouse_up(tx, ty);
    assert_eq!(a.playlist.insert(), None);
    a.paint();
    assert_ne!(
        px(&a, v.x + 200.0, v.y + 7.0 * ROW_H - 0.5),
        a.skin.pal.accent
    );
}

#[test]
fn dragging_a_selected_item_moves_the_whole_selection_in_its_order() {
    let mut a = drag_app(10);
    fake::with(|h| {
        for i in [2, 3, 6] {
            h.pl_selected[i] = true;
        }
    });
    a.event(host::EV_SELECTION, 0.0);
    let (f, t) = (at_row(&a, 3, 0.5), at_row(&a, 0, 0.25));
    drag(&mut a, f, t);
    // No click's selection on the press: the drag takes the three.
    assert_eq!(queued(&a), ["PlMove(0)"]);
    run(&mut a);
    assert_eq!(
        titles()[..5],
        ["Item 2", "Item 3", "Item 6", "Item 0", "Item 1"]
    );
    assert_eq!(selected(), [0, 1, 2]);
}

#[test]
fn a_click_on_an_item_already_selected_selects_it_alone_on_the_release() {
    let mut a = drag_app(10);
    fake::with(|h| {
        h.pl_selected[2] = true;
        h.pl_selected[3] = true;
    });
    a.event(host::EV_SELECTION, 0.0);
    let (x, y) = at_row(&a, 3, 0.5);
    a.mouse_down(x, y);
    assert!(queued(&a).is_empty(), "the press waits");
    a.mouse_up(x, y);
    assert_eq!(queued(&a), ["PlSelect(3)"]);
    a.apply_actions();
    assert_eq!(selected(), [3]);
}

#[test]
fn escape_drops_a_drag_where_it_started() {
    let mut a = drag_app(10);
    let (x, y) = at_row(&a, 1, 0.5);
    a.mouse_down(x, y);
    let (tx, ty) = at_row(&a, 5, 0.5);
    a.mouse_move(tx, ty, true);
    assert!(a.key_down(0x1B, Mods::default()));
    assert_eq!(a.playlist.insert(), None);
    assert!(!a.row_dragging());
    a.mouse_up(tx, ty);
    assert_eq!(queued(&a), ["PlSelect(1)"]);
    // Without a drag, Escape is not taken here.
    assert!(!a.key_down(0x1B, Mods::default()));
}

#[test]
fn a_lost_capture_cancels_a_drag() {
    let mut a = drag_app(10);
    let (x, y) = at_row(&a, 1, 0.5);
    a.mouse_down(x, y);
    let (tx, ty) = at_row(&a, 5, 0.5);
    a.mouse_move(tx, ty, true);
    a.cancel_drag();
    assert_eq!(a.playlist.insert(), None);
    a.mouse_up(tx, ty);
    assert_eq!(queued(&a), ["PlSelect(1)"]);
}

#[test]
fn a_drag_held_at_an_edge_scrolls_on_frames_and_stops_away_from_it() {
    let mut a = drag_app(200);
    let v = rect(&a);
    let (x, y) = at_row(&a, 2, 0.5);
    a.mouse_down(x, y);
    // At the top with nothing above: no scrolling, no frame.
    a.mouse_move(x, (v.y + 2.0) as i32, true);
    assert!(a.row_dragging());
    assert_eq!(a.row_drag_next(), None);
    // In the bottom band: a frame is asked for, and each one scrolls by the time it took.
    a.mouse_move(x, (v.bottom() - 4.0) as i32, true);
    let unscrolled = a.playlist.insert().expect("a marker").to;
    let first = a.row_drag_next().expect("a frame at the edge");
    a.paint();
    assert_eq!(a.next_frame(), Some(first), "the paint arms it");
    assert_eq!(a.playlist.scroll(), 0.0);
    a.moving.clock.advance_ms(100);
    a.frame_due();
    let s1 = a.playlist.scroll();
    assert!(s1 > 0.0, "scrolled down");
    a.moving.clock.advance_ms(100);
    a.frame_due();
    assert!(a.playlist.scroll() > s1);
    // The marker follows the rows under the pointer.
    let ins = a.playlist.insert().expect("a marker");
    assert!(ins.to > unscrolled, "{ins:?}");
    assert_eq!(
        Some(ins),
        a.playlist.insert_at(v, (v.bottom() - 4.0).floor())
    );
    // Further past the edge is faster.
    let before = a.playlist.scroll();
    a.moving.clock.advance_ms(50);
    a.frame_due();
    let slow = a.playlist.scroll() - before;
    a.mouse_move(x, (v.bottom() + 60.0) as i32, true);
    let before = a.playlist.scroll();
    a.moving.clock.advance_ms(50);
    a.frame_due();
    assert!(a.playlist.scroll() - before > slow * 2.0);
    // Back in the middle: nothing more is asked for.
    a.mouse_move(x, (v.y + v.h / 2.0) as i32, true);
    assert_eq!(a.row_drag_next(), None);
    let held = a.playlist.scroll();
    a.moving.clock.advance_ms(100);
    a.frame_due();
    assert_eq!(a.playlist.scroll(), held);
    a.paint();
    assert_eq!(a.next_frame(), None, "no frame at rest");
    // The drop lands where the marker shows, in the scrolled list.
    let ins = a.playlist.insert().expect("a marker");
    a.mouse_up(x, (v.y + v.h / 2.0) as i32);
    assert_eq!(
        queued(&a).last().cloned(),
        Some(format!("PlMove({})", ins.to))
    );
}

#[test]
fn the_drop_point_in_an_album_view_follows_headers_and_blank_rows() {
    fake::reset();
    let n = 6;
    fake::with(|h| {
        h.pl = (0..n).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; n];
        h.pl_keys = Some((0..n).map(|i| format!("Album {}", i / 2)).collect());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let v = rect(&a);
    let mut seen = [false; 3];
    for r in 0..40 {
        let y = v.y + (r as f32 + 0.25) * ROW_H;
        let kind = a.playlist.row_kind_at(v, v.x + 60.0, y);
        let ins = a.playlist.insert_at(v, y).expect("a drop point");
        match kind {
            Some(Row::Header(g)) => {
                seen[0] = true;
                assert_eq!(ins, Insert { to: g * 2, line: r }, "header {g}");
            }
            Some(Row::Sub(_)) => panic!("the album fixture has only top-level headers"),
            Some(Row::Item(i)) => {
                assert_eq!(ins, Insert { to: i, line: r });
                let low = a.playlist.insert_at(v, y + 0.5 * ROW_H).unwrap();
                assert_eq!(
                    low,
                    Insert {
                        to: i + 1,
                        line: r + 1
                    }
                );
            }
            Some(Row::Pad(g)) => {
                seen[1] = true;
                // After the album's last item, the marker right below that item.
                let last = g * 2 + 1;
                let last_row = (0..r)
                    .rev()
                    .find(|&k| {
                        a.playlist
                            .row_kind_at(v, v.x + 60.0, v.y + (k as f32 + 0.5) * ROW_H)
                            == Some(Row::Item(last))
                    })
                    .expect("the album's last row");
                assert_eq!(
                    ins,
                    Insert {
                        to: last + 1,
                        line: last_row + 1
                    },
                    "pad {g}"
                );
            }
            None => {
                seen[2] = true;
                assert_eq!(ins.to, n);
                break;
            }
        }
    }
    assert_eq!(
        seen,
        [true, true, true],
        "headers, blank rows and the end were all tried"
    );
}

#[test]
fn the_drop_point_holds_inside_the_view_and_an_empty_playlist_takes_it_at_its_start() {
    let a = drag_app(10);
    let v = rect(&a);
    assert_eq!(
        a.playlist.insert_at(v, v.y - 50.0),
        Some(Insert { to: 0, line: 0 })
    );
    assert_eq!(a.playlist.insert_at(v, f32::NAN), None);
    let a = drag_app(0);
    let v = rect(&a);
    assert_eq!(
        a.playlist.insert_at(v, v.y + 100.0),
        Some(Insert { to: 0, line: 0 })
    );
}

#[test]
fn files_dropped_on_the_playlist_go_where_they_fell_and_elsewhere_at_the_end() {
    let mut a = drag_app(10);
    let (x, y) = at_row(&a, 2, 0.25);
    assert!(a.files_dropped(vec!["C:\\a.flac".into()], x, y));
    assert_eq!(queued(&a), [r#"PlAdd(["C:\\a.flac"], 2)"#]);
    a.pending.clear();
    assert!(a.files_dropped(vec!["C:\\b.flac".into()], 5, 5));
    // Off the playlist: the end, whatever count the view last read (the shim clamps).
    assert_eq!(
        queued(&a),
        [format!(r#"PlAdd(["C:\\b.flac"], {})"#, usize::MAX)]
    );
    a.pending.clear();
    assert!(!a.files_dropped(Vec::new(), x, y));
    assert!(a.pending.is_empty());
    // Not while the layout is being edited, nor through the Look dialog.
    a.enter_edit();
    assert!(!a.files_dropped(vec!["C:\\c.flac".into()], x, y));
    a.leave_edit();
    a.open_look();
    assert!(!a.files_dropped(vec!["C:\\c.flac".into()], x, y));
    a.pending.clear();
    // An empty playlist takes them at its start.
    let mut a = drag_app(0);
    assert!(a.files_dropped(vec!["D:\\Albums".into()], x, y));
    assert_eq!(queued(&a), [r#"PlAdd(["D:\\Albums"], 0)"#]);
    a.apply_actions();
    assert_eq!(titles(), ["Albums"]);
    assert_eq!(selected(), [0]);
}

#[test]
fn files_dragged_over_the_rows_show_the_marker_where_they_would_land() {
    let mut a = drag_app(10);
    // The upper half of the fourth row: before item 3, the marker on that row's top edge.
    let (x, y) = at_row(&a, 3, 0.25);
    assert!(a.files_drag_over(x, y));
    assert_eq!(a.playlist.insert(), Some(Insert { to: 3, line: 3 }));
    // The lower half of it: after item 3, on the next row's edge.
    let (x, y) = at_row(&a, 3, 0.75);
    assert!(a.files_drag_over(x, y));
    assert_eq!(a.playlist.insert(), Some(Insert { to: 4, line: 4 }));
    // A move that keeps the same edge changes nothing and asks for no repaint.
    a.dirty = false;
    assert!(a.files_drag_over(x, y + 1));
    assert!(!a.dirty);
    // Off the view: no marker, and a drop there adds at the end (D-036's rule kept).
    assert!(!a.files_drag_over(5, 5));
    assert_eq!(a.playlist.insert(), None);
    assert!(a.dirty);
}

#[test]
fn regrouping_updates_an_external_drop_marker_under_a_stationary_pointer() {
    let mut a = drag_app(10);
    fake::with(|h| h.pl_keys = Some(vec!["Album".into(); 10]));
    a.event(host::EV_PLAYLIST, 0.0);
    let (x, y) = at_row(&a, 0, 0.75);
    assert!(a.files_drag_over(x, y));
    assert_eq!(a.insert_marker(), Some(Insert { to: 0, line: 0 }));

    fake::with(|h| h.pl_groups_pending = true);
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    assert_eq!(a.insert_marker(), Some(Insert { to: 1, line: 1 }));
    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    let marker = a.insert_marker().unwrap();
    assert_eq!(marker, Insert { to: 0, line: 0 });
    assert_eq!(a.native_drop_at(x, y), Some(marker.to));
    a.event(host::EV_GROUPS, 0.0);
    assert!(a.insert_marker().is_none());
}

#[test]
fn files_dragged_over_a_header_land_before_its_album_and_below_the_rows_at_the_end() {
    fake::reset();
    let n = 6;
    fake::with(|h| {
        h.pl = (0..n).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; n];
        h.pl_keys = Some((0..n).map(|i| format!("Album {}", i / 2)).collect());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let v = rect(&a);
    // The second album's header, wherever the rows put it (a short album is padded below).
    let header = (0..40)
        .find(|&r| {
            a.playlist
                .row_kind_at(v, v.x + 60.0, v.y + (r as f32 + 0.25) * ROW_H)
                == Some(Row::Header(1))
        })
        .expect("the second album's header");
    let y = v.y + (header as f32 + 0.25) * ROW_H;
    assert!(a.files_drag_over((v.x + 60.0) as i32, y as i32));
    // Before the album's first item, the marker on the header's own top edge.
    assert_eq!(
        a.playlist.insert(),
        Some(Insert {
            to: 2,
            line: header
        })
    );
    // Below the last row in a flat playlist: the end, its marker under the last row.
    let mut a = drag_app(6);
    let v = rect(&a);
    assert!(a.files_drag_over((v.x + 60.0) as i32, (v.bottom() - 10.0) as i32));
    assert_eq!(a.playlist.insert(), Some(Insert { to: 6, line: 6 }));
}

#[test]
fn files_dragged_over_an_empty_playlist_show_the_marker_at_its_top() {
    let mut a = drag_app(0);
    let v = rect(&a);
    assert!(a.files_drag_over((v.x + 60.0) as i32, (v.y + 20.0) as i32));
    assert_eq!(a.playlist.insert(), Some(Insert { to: 0, line: 0 }));
    // Drawn, not only remembered: the accent line on the empty view's first row.
    a.paint();
    assert!(a.skin.pal.accent[1] > 120 && a.skin.pal.page[1] < 40);
    assert!(
        px(&a, v.x + 300.0, v.y + 1.5)[1] > 100,
        "the marker at the top"
    );
}

#[test]
fn the_marker_goes_when_files_leave_or_are_dropped() {
    let mut a = drag_app(10);
    let (x, y) = at_row(&a, 4, 0.75);
    assert!(a.files_drag_over(x, y));
    // A leave takes it away, and a second leave changes nothing, so it asks for no repaint.
    a.files_drag_leave();
    assert_eq!(a.playlist.insert(), None);
    a.dirty = false;
    a.files_drag_leave();
    assert!(!a.dirty);
    // A lost capture is a cancel: the marker goes with it.
    assert!(a.files_drag_over(x, y));
    a.cancel_drag();
    assert_eq!(a.playlist.insert(), None);
    // A drop takes it away too.
    assert!(a.files_drag_over(x, y));
    assert!(a.files_dropped(vec!["C:\\a.flac".into()], x, y));
    assert_eq!(a.playlist.insert(), None);
    // Entering Layout Editing Mode takes the marker a drag had shown.
    assert!(a.files_drag_over(x, y));
    assert!(a.playlist.insert().is_some(), "a marker to lose");
    a.enter_edit();
    assert_eq!(a.playlist.insert(), None, "the mode drops the marker");
    // And the mode refuses the drop, showing no marker for it.
    a.pending.clear();
    assert!(!a.files_drag_over(x, y));
    assert_eq!(a.playlist.insert(), None);
    assert!(!a.files_dropped(vec!["C:\\b.flac".into()], x, y));
    assert!(a.pending.is_empty());
}

#[test]
fn a_files_drop_lands_where_its_marker_showed() {
    let mut a = drag_app(10);
    let v = rect(&a);
    let points = [
        at_row(&a, 0, 0.25),                               // the first row's upper half
        at_row(&a, 3, 0.75),                               // a row's lower half
        at_row(&a, 9, 0.25),                               // the last row
        ((v.x + 60.0) as i32, (v.bottom() - 10.0) as i32), // below the rows: the end
    ];
    for (x, y) in points {
        assert!(a.files_drag_over(x, y), "a marker at {x},{y}");
        let shown = a.playlist.insert().expect("a marker");
        a.pending.clear();
        assert!(a.files_dropped(vec!["C:\\a.flac".into()], x, y));
        assert_eq!(
            queued(&a),
            [format!(r#"PlAdd(["C:\\a.flac"], {})"#, shown.to)],
            "the drop at {x},{y} goes where the marker showed"
        );
    }
    // An empty playlist: both take 0.
    let mut a = drag_app(0);
    let v = rect(&a);
    assert!(a.files_drag_over((v.x + 60.0) as i32, (v.y + 40.0) as i32));
    assert_eq!(a.playlist.insert(), Some(Insert { to: 0, line: 0 }));
    a.pending.clear();
    assert!(a.files_dropped(
        vec!["C:\\a.flac".into()],
        (v.x + 60.0) as i32,
        (v.y + 40.0) as i32
    ));
    assert_eq!(queued(&a), [r#"PlAdd(["C:\\a.flac"], 0)"#]);
}

#[test]
fn the_host_move_leaves_the_order_alone_for_a_drop_beside_the_selection() {
    let mut a = drag_app(6);
    // Item 2 dropped in its own lower half or the next one's upper half: nothing changes.
    let (f, t) = (at_row(&a, 2, 0.5), at_row(&a, 3, 0.25));
    drag(&mut a, f, t);
    assert_eq!(queued(&a), ["PlSelect(2)", "PlMove(3)"]);
    run(&mut a);
    assert_eq!(
        titles(),
        (0..6).map(|i| format!("Item {i}")).collect::<Vec<_>>()
    );
    assert!(!host::pl_move_selection(3));
    assert!(host::pl_move_selection(0));
    assert!(!host::pl_move_selection(7), "past the end");
}

/// Presses on view row `r` and moves past the threshold to `(x, y)`, the button held.
fn start_drag(a: &mut App, r: usize, x: i32, y: i32) {
    let (fx, fy) = at_row(a, r, 0.5);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(fx, fy + 6, true);
    a.mouse_move(x, y, true);
    assert!(a.row_dragging());
}

#[test]
fn entering_the_edge_band_asks_for_a_paint_even_when_the_marker_stays() {
    let mut a = drag_app(200);
    let v = rect(&a);
    let band = v.bottom() - crate::playlist::EDGE;
    let (x, _) = at_row(&a, 2, 0.5);
    // Just above the band and just inside it: the same marker (both below the same row's middle).
    let (above, inside) = (band.floor() as i32 - 1, band.ceil() as i32 + 1);
    assert_eq!(
        a.playlist.insert_at(v, above as f32),
        a.playlist.insert_at(v, inside as f32),
        "the two points share a marker"
    );
    start_drag(&mut a, 2, x, above);
    a.paint();
    assert_eq!(a.next_frame(), None);
    assert!(!a.dirty);
    a.mouse_move(x, inside, true);
    assert!(a.dirty, "the paint that arms the frame timer is asked for");
    a.paint();
    assert!(a.next_frame().is_some());
}

#[test]
fn the_wheel_during_a_drag_moves_the_marker_to_where_the_release_drops() {
    let mut a = drag_app(200);
    let (x, y) = at_row(&a, 8, 0.25);
    start_drag(&mut a, 2, x, y);
    let before = a.playlist.insert().expect("a marker");
    assert_eq!(before.to, 8);
    a.wheel(x, y, -1.0);
    let v = rect(&a);
    let now = a.playlist.insert().expect("a marker");
    assert_ne!(now, before, "the rows under the pointer changed");
    assert_eq!(Some(now), a.playlist.insert_at(v, y as f32));
    a.mouse_up(x, y);
    assert_eq!(
        queued(&a).last().cloned(),
        Some(format!("PlMove({})", now.to))
    );
}

#[test]
fn a_playlist_or_selection_change_under_a_drag_ends_it() {
    let mut a = drag_app(10);
    let (x, y) = at_row(&a, 7, 0.25);
    start_drag(&mut a, 2, x, y);
    a.apply_actions();
    // An add from Explorer finishes mid-drag: it selects the new item.
    assert!(host::pl_add_paths(&["C:\\new.flac".into()], 0));
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(!a.row_dragging());
    assert_eq!(a.playlist.insert(), None);
    a.mouse_up(x, y);
    assert!(!queued(&a).iter().any(|q| q.starts_with("PlMove")));
    // A selection change alone ends it too.
    let mut a = drag_app(10);
    start_drag(&mut a, 2, x, y);
    a.event(host::EV_SELECTION, 0.0);
    assert!(!a.row_dragging());
    // An item's tags changing does not.
    let mut a = drag_app(10);
    start_drag(&mut a, 2, x, y);
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    assert!(a.row_dragging());
    // Nor the focus alone moving (the cursor following playback).
    a.event(host::EV_SELECTION, host::EV_SELECTION_FOCUS);
    assert!(a.row_dragging());
}

#[test]
fn a_drag_holds_the_keyboard() {
    fake::reset();
    fake::fake_main_menus();
    fake::with(|h| {
        h.pl = (0..10).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 10];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let (x, y) = at_row(&a, 6, 0.5);
    start_drag(&mut a, 2, x, y);
    a.apply_actions();
    let focus = a.playlist.focus();
    // Down, Page Down, F10, Apps: taken and nothing done.
    for vk in [0x28, 0x22, 0x79, 0x5D] {
        assert!(a.key_down(vk, Mods::default()), "{vk:#x}");
    }
    a.context_key(false);
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
    assert_eq!(a.playlist.focus(), focus);
    assert!(!a.find_char('i'));
    assert!(a.alt_tap());
    assert_eq!(a.bar.focus, None, "Alt leaves the keyboard with the drag");
    assert!(a.alt_char('f'));
    // With the bar's titles holding the keyboard (Alt was tapped before the press), a title's
    // letter opens nothing either.
    a.bar.focus = Some(0);
    assert!(a.char_in('f'));
    a.apply_actions();
    assert!(!a.popup_open());
    a.bar.focus = None;
    assert!(a.pending.is_empty() && !a.popup_open());
    assert!(a.row_dragging(), "still dragging");
    // Layout Editing Mode ends it.
    a.enter_edit();
    assert!(!a.row_dragging());
    assert_eq!(a.playlist.insert(), None);
}

#[test]
fn a_release_off_the_view_drops_nothing_and_only_the_band_over_its_columns_scrolls() {
    let mut a = drag_app(200);
    let v = rect(&a);
    let (x, y) = at_row(&a, 6, 0.5);
    let off = (v.x - 20.0) as i32;
    let near_bottom = (v.bottom() - 4.0) as i32;
    start_drag(&mut a, 2, x, y);
    // Left of the view (over another pane), even at the bottom edge's height: no marker, no
    // steps, and a release there moves nothing.
    a.mouse_move(off, near_bottom, true);
    assert_eq!(a.playlist.insert(), None);
    assert_eq!(a.row_drag_next(), None, "no edge steps off the columns");
    a.mouse_up(off, near_bottom);
    assert_eq!(queued(&a), ["PlSelect(2)"]);
    // Below the view over its columns (the pane under it): it scrolls, with no marker, and a
    // release there moves nothing either.
    let mut a = drag_app(200);
    start_drag(&mut a, 2, x, y);
    let under = (v.bottom() + 60.0) as i32;
    a.mouse_move(x, under, true);
    assert_eq!(a.playlist.insert(), None);
    assert!(
        a.row_drag_next().is_some(),
        "the band past the edge scrolls"
    );
    a.mouse_up(x, under);
    assert_eq!(queued(&a), ["PlSelect(2)"]);
    // Below the window: no marker, no steps.
    let mut a = drag_app(200);
    start_drag(&mut a, 2, x, y);
    a.mouse_move(x, 705, true);
    assert_eq!(a.playlist.insert(), None);
    assert_eq!(a.row_drag_next(), None, "no edge steps off the window");
    a.mouse_up(x, 705);
    assert_eq!(queued(&a), ["PlSelect(2)"]);
    // Back over it: the marker returns.
    let mut a = drag_app(200);
    start_drag(&mut a, 2, off, y);
    a.mouse_move(x, y, true);
    assert_eq!(a.playlist.insert().map(|i| i.to), Some(7));
}

#[test]
fn an_end_the_view_cannot_move_past_asks_for_no_steps() {
    let mut a = drag_app(200);
    let v = rect(&a);
    let (x, _) = at_row(&a, 2, 0.5);
    start_drag(&mut a, 2, x, (v.bottom() - 4.0) as i32);
    // Scrolled to a hair (under `scroll_by`'s 0.01 px) above the end: nothing is left to scroll.
    let end = playlist::max_scroll(a.playlist.rows(), v);
    a.playlist.scroll_by((end - 0.005) / f64::from(ROW_H), v);
    assert!(a.playlist.scroll() < end && end - a.playlist.scroll() < 0.01);
    a.mouse_move(x, (v.bottom() - 3.0) as i32, true);
    assert_eq!(a.row_drag_next(), None);
    // A hair below the top, at the top edge: the same.
    a.playlist.scroll_by(-1000.0, v);
    assert!(a.playlist.scroll_by(0.02 / ROW_H, v));
    assert!(a.playlist.scroll_by(-0.015 / ROW_H, v));
    assert!(a.playlist.scroll() > 0.0 && a.playlist.scroll() < 0.01);
    a.mouse_move(x, (v.y + 3.0) as i32, true);
    assert_eq!(a.row_drag_next(), None);
}

#[test]
fn a_drag_whose_view_went_away_asks_for_no_more_frames() {
    let mut a = drag_app(200);
    let v = rect(&a);
    let (x, _) = at_row(&a, 2, 0.5);
    start_drag(&mut a, 2, x, (v.bottom() - 4.0) as i32);
    assert!(a.row_drag_next().is_some());
    // The layout no longer shows the playlist (a menu's command changed it, no move since).
    a.lay = Layout::parse("(mdplay-layout 1 (slot album-art))").expect("a layout");
    assert!(a.playlist_rect().is_none());
    a.moving.clock.advance_ms(100);
    a.frame_due();
    assert_eq!(a.row_drag_next(), None);
}

#[test]
fn a_menu_over_a_drag_held_at_an_edge_stops_the_steps() {
    fake::reset();
    fake::fake_main_menus();
    fake::with(|h| {
        h.pl = (0..200).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 200];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let v = rect(&a);
    let (x, _) = at_row(&a, 2, 0.5);
    start_drag(&mut a, 2, x, (v.bottom() - 4.0) as i32);
    assert!(a.row_drag_next().is_some());
    // A menu opened by no key (the keyboard is the drag's): the bar's, as a test can.
    assert!(a.f10());
    a.apply_actions();
    assert!(a.popup_open());
    let held = a.playlist.scroll();
    a.moving.clock.advance_ms(100);
    a.frame_due();
    assert_eq!(a.playlist.scroll(), held, "nothing scrolls behind the menu");
    assert_eq!(a.row_drag_next(), None, "and no frame is asked for");
}

#[test]
fn a_late_frame_scrolls_as_far_as_one_on_time() {
    let mut a = drag_app(400);
    let v = rect(&a);
    let (x, _) = at_row(&a, 2, 0.5);
    start_drag(&mut a, 2, x, (v.bottom() - 4.0) as i32);
    a.moving.clock.advance_ms(100);
    a.frame_due();
    let s0 = a.playlist.scroll();
    a.moving.clock.advance_ms(100);
    a.frame_due();
    let on_time = a.playlist.scroll() - s0;
    let s1 = a.playlist.scroll();
    a.moving.clock.advance_ms(3000);
    a.frame_due();
    let late = a.playlist.scroll() - s1;
    assert!(on_time > 0.0);
    assert!((late - on_time).abs() < 0.5, "{late} vs {on_time}");
}

#[test]
fn the_marker_stays_right_of_the_covers_and_inside_the_view() {
    fake::reset();
    let n = 6;
    fake::with(|h| {
        h.pl = (0..n).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; n];
        h.pl_keys = Some((0..n).map(|i| format!("Album {}", i / 3)).collect());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let v = rect(&a);
    // On the first album's header: the marker on the view's top edge, held inside it.
    let (x, y) = ((v.x + 300.0) as i32, (v.y + 6.0) as i32);
    start_drag(&mut a, 2, x, y);
    assert_eq!(a.playlist.insert(), Some(Insert { to: 0, line: 0 }));
    a.paint();
    // The bars' shadow darkens the panes' top few pixels a little: the accent's green, not its
    // exact colour, tells the marker from the page there.
    assert!(a.skin.pal.accent[1] > 120 && a.skin.pal.page[1] < 40);
    let lit = |c: Rgb| c[1] > 100;
    assert!(
        lit(px(&a, v.x + 300.0, v.y + 1.5)),
        "drawn whole at the top"
    );
    // The cover column stays clear of it.
    assert!(!lit(px(&a, v.x + 10.0, v.y + 1.5)));
    assert!(!lit(px(
        &a,
        v.x + crate::playlist::ART_COL - 1.0,
        v.y + 1.5
    )));
}

// ---- rows dragged out of the window (D-200) ----

/// A drag of item 2 started (past the start distance), not yet out.
fn started(a: &mut App) {
    let f = at_row(a, 2, 0.5);
    a.mouse_move(f.0, f.1, false);
    a.mouse_down(f.0, f.1);
    a.mouse_move(f.0, f.1 + 30, true);
    assert!(a.row_dragging());
}

#[test]
fn a_moving_drag_leaving_the_window_goes_out_without_its_marker_or_edge_steps() {
    let mut a = drag_app(40);
    // A press that is no drag yet never goes out.
    let f = at_row(&a, 2, 0.5);
    a.mouse_move(f.0, f.1, false);
    a.mouse_down(f.0, f.1);
    assert!(!a.row_drag_leaving());
    a.mouse_up(f.0, f.1);
    // Held at the view's bottom edge: a marker and edge steps, both gone once out.
    started(&mut a);
    let v = rect(&a);
    a.mouse_move(f.0, (v.bottom() - 2.0) as i32, true);
    assert!(a.insert_marker().is_some());
    assert!(a.row_drag_next().is_some());
    assert!(a.row_drag_leaving());
    assert!(a.row_drag_out());
    assert_eq!(a.insert_marker(), None);
    assert_eq!(a.row_drag_next(), None);
    // Once out, not again; moves and frames put back nothing until OLE's drag ends.
    assert!(!a.row_drag_leaving());
    a.mouse_move(f.0, f.1, true);
    a.row_drag_frame();
    assert_eq!(a.insert_marker(), None);
    // A release seen meanwhile drops nothing.
    a.mouse_up(f.0, f.1);
    assert_eq!(queued(&a), ["PlSelect(2)"]);
}

#[test]
fn a_drag_does_not_go_out_while_the_layout_is_edited() {
    let mut a = drag_app(10);
    started(&mut a);
    a.editing = true;
    assert!(!a.row_drag_leaving());
    a.editing = false;
    assert!(a.row_drag_leaving());
}

#[test]
fn a_drag_back_and_let_go_on_another_tab_copies_the_rows_there() {
    fake::reset();
    fake::fake_playlists(3);
    fake::with(|h| {
        h.pl = (0..10).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 10];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    started(&mut a);
    assert!(a.row_drag_leaving());
    let s = a.pls_strip_rect().expect("a strip");
    let t = a.playlists.tab_rect(s, 2);
    a.row_drag_out_end(DragOutEnd::Back {
        x: t.cx() as i32,
        y: t.cy() as i32,
        released: true,
    });
    assert!(!a.row_dragging());
    assert_eq!(queued(&a), ["PlSelect(2)", "PlsSend(2)"]);
}

#[test]
fn an_external_drop_cancellation_or_failure_ends_the_row_press() {
    for end in [
        DragOutEnd::Dropped { moved: true },
        DragOutEnd::Dropped { moved: false },
        DragOutEnd::Cancelled,
        DragOutEnd::Failed,
    ] {
        let mut a = drag_app(10);
        started(&mut a);
        assert!(a.row_drag_leaving());
        a.row_drag_out_end(end);
        assert!(a.row_drag.is_none(), "{end:?}");
        assert_eq!(a.pressed, Hit::None, "{end:?}");
        assert_eq!(queued(&a), ["PlSelect(2)"], "{end:?}");
    }
}

#[test]
fn a_move_out_the_playlist_refused_is_said_in_the_status_bar() {
    let mut a = drag_app(10);
    a.row_drag_moved_out(host::Edited::Locked);
    assert_eq!(a.status_text(), pledit::REMOVE_LOCKED);
    a.row_drag_moved_out(host::Edited::Done);
    assert_ne!(a.status_text(), pledit::REMOVE_LOCKED);
}

#[test]
fn explorer_can_drop_after_the_last_collapsed_group() {
    let mut a = drag_app(8);
    fake::with(|h| h.pl_keys = Some((0..8).map(|i| format!("Album {}", i / 4)).collect()));
    a.event(host::EV_PLAYLIST, 0.0);
    let r = rect(&a);
    let last = (0..a.playlist.rows())
        .find(|&row| {
            let (x, y) = at_row(&a, row, 0.5);
            a.playlist.row_kind_at(r, x as f32, y as f32) == Some(Row::Header(1))
        })
        .expect("the last album header");
    let (_, y) = at_row(&a, last, 0.5);
    let x = (r.x + 10.0) as i32;
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert_eq!(a.playlist.rows(), last + 1);

    for (fraction, to, line) in [(0.25, 4, last), (0.75, 8, last + 1)] {
        let (x, y) = at_row(&a, last, fraction);
        assert!(a.files_drag_over(x, y));
        assert_eq!(a.insert_marker(), Some(Insert { to, line }));
        assert_eq!(a.native_drop_at(x, y), Some(to));
        assert!(a.insert_marker().is_none());
        assert!(a.files_dropped(vec![r"C:\end.flac".into()], x, y));
        assert_eq!(queued(&a), [format!(r#"PlAdd(["C:\\end.flac"], {to})"#)]);
        a.pending.clear();
    }
}

#[test]
fn custom_grouping_blocks_explorer_drops_and_their_markers() {
    let mut a = drag_app(10);
    let r = rect(&a);
    let (x, y) = (r.cx() as i32, (r.y + 135.0) as i32);
    a.set_grouping(crate::playlist::view::Grouping::Custom);
    assert!(!a.files_drag_over(x, y));
    assert_eq!(a.native_drop_at(x, y), None);
    assert!(a.insert_marker().is_none());
    assert!(!a.files_dropped(vec![r"C:\example.flac".into()], x, y));
    assert!(a.pending.is_empty());
    assert!(a.key_down(0x1b, Mods::NONE));
    assert!(a.files_drag_over(x, y));
}
