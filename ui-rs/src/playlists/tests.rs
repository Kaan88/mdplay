//! The playlists model's tests (D-037).

use super::*;
use crate::host::fake;

fn read(n: usize) -> Playlists {
    fake::reset();
    fake::fake_playlists(n);
    let mut p = Playlists::new();
    p.load();
    p
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn a_read_takes_the_list_the_active_and_the_playing_playlist_and_only_when_stale() {
    let mut p = read(3);
    fake::with(|h| h.pls_playing = 2);
    assert_eq!(p.count(), 3);
    assert_eq!(p.get(1).map(|i| i.name.as_str()), Some("List 1"));
    assert_eq!(p.get(1).map(|i| i.items), Some(20));
    assert_eq!(p.active(), Some(0));
    assert_eq!(p.playing(), None, "read before the track started");
    assert!(!p.load(), "not stale: nothing is read");
    p.invalidate();
    assert!(p.load());
    assert_eq!(p.playing(), Some(2));
    p.invalidate();
    assert!(!p.load(), "read again, nothing changed");
    // An index the shim answers out of range is no playlist.
    fake::with(|h| h.pls_active = 7);
    p.invalidate();
    p.load();
    assert_eq!(p.active(), None);
}

#[test]
fn the_active_playlist_moving_asks_once_to_be_shown() {
    let mut p = read(3);
    assert!(p.take_reveal(), "the first read found one");
    assert!(!p.take_reveal(), "once");
    fake::with(|h| h.pls[1].items = 99);
    p.invalidate();
    p.load();
    assert!(!p.take_reveal(), "a count changing is not a move");
    fake::with(|h| h.pls_active = 2);
    p.invalidate();
    p.load();
    assert!(p.take_reveal());
}

#[test]
fn the_strip_shows_with_two_playlists_or_more() {
    assert!(!read(0).strip_shown());
    assert!(!read(1).strip_shown());
    assert!(read(2).strip_shown());
}

#[test]
fn tabs_share_the_strip_evenly_between_their_least_and_most_width() {
    let strip = Rect::new(100.0, 50.0, 600.0, 26.0);
    let p = read(3);
    assert!(near(p.tab_w(strip), TAB_W), "room to spare: the most");
    let p = read(5);
    assert!(near(p.tab_w(strip), 120.0), "an even share");
    let p = read(20);
    assert!(
        near(p.tab_w(strip), TAB_MIN),
        "too many: the least, and the strip scrolls"
    );
    let r = p.tab_rect(strip, 2);
    assert!(near(r.x, 100.0 + 2.0 * TAB_MIN) && near(r.y, 50.0) && near(r.h, 26.0));
    assert_eq!(p.tab_rects(strip).len(), 20);
}

#[test]
fn a_point_finds_its_tab_and_none_past_the_last_or_off_the_strip() {
    let strip = Rect::new(0.0, 0.0, 600.0, 26.0);
    let p = read(3);
    assert_eq!(p.tab_at(strip, 10.0, 10.0), Some(0));
    assert_eq!(p.tab_at(strip, TAB_W + 1.0, 10.0), Some(1));
    assert_eq!(
        p.tab_at(strip, 3.0 * TAB_W + 5.0, 10.0),
        None,
        "right of the last"
    );
    assert_eq!(p.tab_at(strip, 10.0, 30.0), None, "below the strip");
}

#[test]
fn a_dragged_tab_goes_before_the_tab_whose_middle_is_right_of_it() {
    let strip = Rect::new(0.0, 0.0, 600.0, 26.0);
    let p = read(3);
    assert_eq!(p.tab_gap_at(strip, 10.0), 0);
    assert_eq!(p.tab_gap_at(strip, TAB_W * 0.5 + 1.0), 1);
    assert_eq!(p.tab_gap_at(strip, TAB_W * 2.4), 2);
    assert_eq!(
        p.tab_gap_at(strip, TAB_W * 2.6),
        3,
        "past the last middle: the end"
    );
    assert_eq!(p.tab_gap_at(strip, 5000.0), 3, "held to the strip");
    assert!(near(p.tab_gap_x(strip, 2), 2.0 * TAB_W));
}

#[test]
fn the_strip_scrolls_within_its_tabs_and_to_a_tab_out_of_sight() {
    let strip = Rect::new(0.0, 0.0, 500.0, 26.0);
    let mut p = read(10);
    // Ten tabs of 72 px in 500: 220 px to scroll.
    assert!(!p.scroll_strip(strip, -10.0), "at the start already");
    assert!(p.scroll_strip(strip, 1000.0));
    assert!(near(p.tab_rect(strip, 0).x, -220.0));
    assert!(!p.scroll_strip(strip, 10.0), "at the end already");
    assert!(p.reveal_tab(strip, 0));
    assert!(near(p.tab_rect(strip, 0).x, 0.0));
    assert!(p.reveal_tab(strip, 9));
    assert!(near(p.tab_rect(strip, 9).right(), 500.0));
    assert!(!p.reveal_tab(strip, 9), "whole already");
    assert!(!p.reveal_tab(strip, 10), "no such tab");
}

#[test]
fn the_manager_lists_one_row_per_playlist_and_scrolls_within_them() {
    let view = Rect::new(10.0, 100.0, 200.0, 5.0 * ROW_H);
    let mut p = read(8);
    assert_eq!(p.row_at(view, 20.0, 100.0 + ROW_H * 2.5), Some(2));
    assert_eq!(p.row_at(view, 5.0, 101.0), None, "left of it");
    assert_eq!(
        read(2).row_at(view, 20.0, 100.0 + ROW_H * 2.5),
        None,
        "below the rows"
    );
    assert_eq!(p.row_gap_at(view, 100.0 + ROW_H * 1.4), 1);
    assert_eq!(p.row_gap_at(view, 100.0 + ROW_H * 1.6), 2);
    assert_eq!(
        p.row_gap_at(view, 1000.0),
        5,
        "held to the view: the row there"
    );
    assert!(near(p.row_gap_y(view, 3), 100.0 + 3.0 * ROW_H));
    assert!(p.scroll_list(view, 1000.0));
    assert!(
        near(p.row_rect(view, 0).y, 100.0 - 3.0 * ROW_H),
        "eight rows in five"
    );
    assert!(p.reveal_row(view, 0));
    assert!(near(p.row_rect(view, 0).y, 100.0));
    assert!(p.reveal_row(view, 7));
    assert!(near(p.row_rect(view, 7).bottom(), view.bottom()));
}

#[test]
fn a_gap_line_is_held_to_its_view_even_one_too_small_to_hold_it() {
    assert!(near(held(50.0, 10.0, 40.0), 40.0));
    assert!(near(held(5.0, 10.0, 40.0), 10.0));
    // A view under two pixels: the low end, no panic.
    assert!(near(held(5.0, 11.0, 10.0), 11.0));
}

#[test]
fn a_move_to_its_own_place_is_none() {
    assert_eq!(move_to(1, 1, 3), None);
    assert_eq!(
        move_to(1, 2, 3),
        None,
        "the gap after it is its own place too"
    );
    assert_eq!(move_to(1, 0, 3), Some(0));
    assert_eq!(move_to(1, 3, 3), Some(3));
    assert_eq!(move_to(3, 0, 3), None, "no such playlist");
    assert_eq!(move_to(0, 4, 3), None, "no such gap");
}

#[test]
fn locks_and_the_only_playlist_say_what_can_be_done() {
    fake::reset();
    fake::fake_playlists(2);
    fake::with(|h| {
        h.pls[0].locks = host::PLS_NO_RENAME;
        h.pls[1].locks = host::PLS_NO_REMOVE;
    });
    let mut p = Playlists::new();
    p.load();
    assert!(!p.can_rename(0) && p.can_remove(0));
    assert!(p.can_rename(1) && !p.can_remove(1));
    assert!(!p.can_rename(5) && !p.can_remove(5));
    let one = read(1);
    assert!(!one.can_remove(0), "the only playlist stays");
    assert!(one.can_rename(0));
}

#[test]
fn with_the_option_off_the_strip_shows_over_one_playlist_but_not_none() {
    let mut p = read(1);
    p.set_hide_single(false);
    assert!(p.strip_shown());
    let mut p = read(0);
    p.set_hide_single(false);
    assert!(!p.strip_shown());
    let mut p = read(2);
    p.set_hide_single(false);
    assert!(p.strip_shown());
}
