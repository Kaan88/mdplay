//! Tests of the playlist view's geometry, virtualisation, selection and drawing. They run over
//! the fake host (`host::fake`): no foobar2000, no window, and only the library calls the view
//! actually makes are visible as `calls`.

use super::*;
use crate::host::fake;
use mdshared_text::Bitmap;
use mdshared_ui::gfx::{Gfx, Painter};

const W: f32 = 400.0;
const H: f32 = 400.0;

fn rect() -> Rect {
    Rect::new(0.0, 0.0, W, H)
}

/// A playlist of `n` items titled "Item 1".."Item n", nothing selected or playing.
fn items(n: usize) {
    let titles: Vec<String> = (1..=n).map(|i| format!("Item {i}")).collect();
    fake::with(|h| {
        h.pl = titles;
        h.pl_selected = vec![false; n];
        h.pl_focus = -1;
        h.pl_playing = -1;
        h.calls.clear();
    });
}

/// The rows whose titles the host was asked for since the last `items`, in the order asked.
fn formatted() -> Vec<usize> {
    let calls = fake::with(|h| h.calls.clone());
    calls
        .iter()
        .filter_map(|c| c.strip_prefix("pl_format "))
        .filter_map(|c| c.rsplit(' ').next()?.parse().ok())
        .collect()
}

/// The windows the host was asked to read selection for, as (first, count).
fn selection_reads() -> Vec<(usize, usize)> {
    let calls = fake::with(|h| h.calls.clone());
    calls
        .iter()
        .filter_map(|c| c.strip_prefix("pl_sel "))
        .filter_map(|c| {
            let mut p = c.split(' ');
            Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
        })
        .collect()
}

fn paint(pl: &Playlist, w: u32, h: u32) -> Vec<u8> {
    let mut bmp = Bitmap::new(w, h);
    let mut gfx = Gfx::new();
    {
        let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
        pl.paint(
            &mut p,
            Rect::new(0.0, 0.0, w as f32, h as f32),
            &crate::theme::palette(),
        );
    }
    bmp.pixels.clone()
}

// ---- geometry ----

#[test]
fn visible_rows_covers_the_rows_a_view_shows() {
    // A 400 px view of 22 px rows: 19 rows, the last one partly.
    assert_eq!(visible_rows(rect(), 0.0), (0, 19));
    assert_eq!(visible_rows(rect(), 22.0), (1, 19));
    assert_eq!(visible_rows(rect(), 11.0), (0, 19));
    // Exactly one row high.
    assert_eq!(visible_rows(Rect::new(0.0, 0.0, 100.0, ROW_H), 0.0), (0, 1));
    // Nothing visible.
    assert_eq!(visible_rows(Rect::new(0.0, 0.0, 100.0, 0.0), 0.0), (0, 0));
    assert_eq!(visible_rows(Rect::new(0.0, 0.0, 100.0, -5.0), 0.0), (0, 0));
    // A wild scroll is not trusted.
    assert_eq!(visible_rows(rect(), f32::NAN).0, 0);
    assert_eq!(visible_rows(rect(), -100.0).0, 0);
}

#[test]
fn row_at_maps_the_pointer_through_the_scroll_and_stops_at_the_playlist() {
    items(100);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(pl.row_at(rect(), 10.0, 0.0), Some(0));
    assert_eq!(pl.row_at(rect(), 10.0, ROW_H - 0.5), Some(0));
    assert_eq!(pl.row_at(rect(), 10.0, ROW_H), Some(1));
    assert_eq!(pl.row_at(rect(), 10.0, 5.0 * ROW_H + 3.0), Some(5));
    assert_eq!(pl.row_at(rect(), W + 1.0, 0.0), None, "outside the view");
    assert_eq!(pl.row_at(rect(), 10.0, -1.0), None, "above it");
    assert_eq!(pl.row_at(rect(), 10.0, H), None, "below it");
    // Scrolled by one row: the same point is the row after.
    pl.scroll_by(1.0, rect());
    assert_eq!(pl.row_at(rect(), 10.0, 0.0), Some(1));
}

#[test]
fn row_at_has_nothing_past_the_last_item() {
    items(2);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(pl.row_at(rect(), 10.0, ROW_H * 1.5), Some(1));
    assert_eq!(pl.row_at(rect(), 10.0, ROW_H * 2.5), None);
}

#[test]
fn scrolling_stops_at_both_ends_and_reports_whether_it_moved() {
    items(100);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert!(pl.scroll_by(3.0, rect()));
    assert_eq!(pl.scroll(), 3.0 * ROW_H);
    assert!(pl.scroll_by(-100.0, rect()));
    assert_eq!(pl.scroll(), 0.0);
    assert!(!pl.scroll_by(-1.0, rect()), "at the top, nothing to paint");
    let top = max_scroll(100, rect());
    assert!(pl.scroll_by(10_000.0, rect()));
    assert_eq!(pl.scroll(), top);
    assert!(!pl.scroll_by(1.0, rect()), "at the end, nothing to paint");
}

#[test]
fn a_playlist_shorter_than_the_view_never_scrolls() {
    items(3);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(max_scroll(3, rect()), 0.0);
    assert!(!pl.scroll_by(5.0, rect()));
    assert_eq!(pl.scroll(), 0.0);
}

#[test]
fn a_page_is_the_rows_one_view_holds() {
    assert_eq!(page(rect()), 18);
    assert_eq!(page(Rect::new(0.0, 0.0, 100.0, 1.0)), 1);
    assert_eq!(page(Rect::new(0.0, 0.0, 100.0, 0.0)), 1);
}

// ---- virtualised rows ----

#[test]
fn only_the_rows_on_screen_are_asked_for() {
    items(10_000);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let asked = formatted();
    assert_eq!(asked.len(), 19, "one window of rows: {asked:?}");
    assert_eq!(asked, (0..19).collect::<Vec<_>>());
    assert_eq!(pl.count(), 10_000);
    assert_eq!(pl.title(0), "Item 1");
    assert_eq!(pl.title(18), "Item 19");
}

#[test]
fn loading_the_same_view_again_asks_for_no_title() {
    items(10_000);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    fake::with(|h| h.calls.clear());
    assert!(!pl.load(Some(rect())), "nothing drawn changed");
    assert!(formatted().is_empty(), "the titles are kept");
}

#[test]
fn scrolling_asks_for_the_rows_that_came_into_view() {
    items(10_000);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    fake::with(|h| h.calls.clear());
    pl.scroll_by(5_000.0, rect());
    pl.load(Some(rect()));
    let asked = formatted();
    assert!(!asked.is_empty());
    assert!(
        asked.iter().all(|i| *i >= 5_000 && *i < 5_020),
        "only the new window: {asked:?}"
    );
    assert_eq!(pl.title(5_000), "Item 5001");
}

#[test]
fn a_long_scroll_past_the_cache_limit_leaves_the_visible_rows_formatted() {
    // The titles kept are bounded, but the rows on screen are the ones that must never be blank:
    // trimming the cache after formatting them threw the whole window away, and every row drew
    // empty text from then on.
    items(5_000);
    let mut pl = Playlist::default();
    for page in 0..20 {
        pl.load(Some(rect()));
        let (first, shown) = visible_rows(rect(), pl.scroll());
        for i in first..first + shown {
            assert!(
                !pl.title(i).is_empty(),
                "row {i} had no title on page {page} at scroll {}",
                pl.scroll()
            );
        }
        pl.scroll_by(15.0, rect());
    }
    assert!(
        pl.scroll() > MAX_TEXT as f32 * ROW_H,
        "the scroll went past the cache limit: {}",
        pl.scroll()
    );
}

#[test]
fn a_failed_selection_read_is_not_an_empty_playlist() {
    // The shim answers -1 when the SDK call throws. Read as a count, that would turn a playlist
    // of five items into an empty one; the count from `pl_count` stands and only the flags go.
    items(5);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(pl.count(), 5);
    fake::with(|h| h.pl_sel_fails = true);
    assert!(!pl.load(Some(rect())));
    assert_eq!(pl.count(), 5, "the failed read kept the playlist");
    assert_eq!(pl.title(0), "Item 1");
    assert!(
        !pl.is_selected(0),
        "with no flags, nothing is drawn selected"
    );
    // The read working again brings the selection back.
    fake::with(|h| {
        h.pl_sel_fails = false;
        h.pl_selected[2] = true;
    });
    assert!(
        pl.load(Some(rect())),
        "the flags came back, so a pixel changes"
    );
    assert_eq!(pl.count(), 5);
    assert!(pl.is_selected(2), "the recovered read is drawn");
    assert!(!pl.is_selected(1));
}

#[test]
fn a_playlist_change_drops_the_titles_and_a_selection_change_keeps_them() {
    items(5);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    fake::with(|h| h.calls.clear());
    // A selection event: re-read, no formatting.
    pl.load(Some(rect()));
    assert!(formatted().is_empty());
    // The items changed: the titles are gone and the visible rows are asked for again.
    fake::with(|h| {
        h.pl[0] = "Edited".into();
        h.calls.clear();
    });
    pl.invalidate();
    pl.load(Some(rect()));
    assert_eq!(formatted(), (0..5).collect::<Vec<_>>());
    assert_eq!(pl.title(0), "Edited");
}

#[test]
fn the_selection_is_read_for_the_window_on_screen_and_kept_for_it() {
    items(1_000);
    fake::with(|h| {
        h.pl_selected[2] = true;
        h.pl_selected[900] = true;
        h.calls.clear();
    });
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(selection_reads(), vec![(0, 19)], "one read of one window");
    assert!(pl.is_selected(2));
    assert!(!pl.is_selected(3));
    assert!(
        !pl.is_selected(900),
        "a row off screen is not read, so it is not drawn selected"
    );
    // Scrolled there, it is.
    pl.scroll_by(900.0, rect());
    pl.load(Some(rect()));
    assert!(pl.is_selected(900));
    assert!(!pl.is_selected(2));
}

#[test]
fn a_click_marks_the_row_at_once_and_the_host_confirms_it() {
    items(20);
    fake::with(|h| {
        h.pl_selected[4] = true;
        h.pl_focus = 4;
    });
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert!(pl.is_selected(4));
    pl.mark_selected(7);
    assert!(pl.is_selected(7), "the click shows before the round trip");
    assert!(!pl.is_selected(4), "one selection at a time");
    assert_eq!(pl.focus(), Some(7));
    // The host has done as asked.
    unsafe { fake::mdp_host_pl_select(7) };
    pl.load(Some(rect()));
    assert_eq!(pl.focus(), Some(7));
    assert!(pl.is_selected(7));
    assert!(!pl.is_selected(4));
}

#[test]
fn the_focus_marks_the_row_as_focused_only_inside_the_playlist() {
    items(10);
    fake::with(|h| {
        h.pl_focus = 3;
        h.pl_playing = 8;
    });
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(pl.focus(), Some(3));
    assert_eq!(pl.playing(), Some(8));
    // A focus or playing item outside the playlist is none.
    fake::with(|h| {
        h.pl_focus = 99;
        h.pl_playing = -1;
    });
    pl.load(Some(rect()));
    assert_eq!(pl.focus(), None);
    assert_eq!(pl.playing(), None);
}

#[test]
fn a_shorter_playlist_pulls_the_view_back_inside_it() {
    items(1_000);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    pl.scroll_by(900.0, rect());
    let bottom = pl.scroll();
    assert!(bottom > 0.0);
    items(5);
    assert!(pl.load(Some(rect())), "the view moved");
    assert_eq!(pl.scroll(), 0.0);
    assert_eq!(pl.count(), 5);
}

#[test]
fn the_view_outside_the_layout_reads_what_it_needs_and_formats_nothing() {
    items(100);
    fake::with(|h| {
        h.pl_focus = 1;
        h.pl_playing = 2;
    });
    let mut pl = Playlist::default();
    assert!(pl.load(None));
    assert_eq!(pl.count(), 100);
    assert_eq!(pl.focus(), Some(1));
    assert_eq!(pl.playing(), Some(2));
    assert!(formatted().is_empty(), "no rows are on screen to format");
    assert!(pl.title(0).is_empty());
}

// ---- the scrollbar ----

#[test]
fn the_scrollbar_takes_a_press_only_when_the_playlist_is_longer_than_the_view() {
    items(10);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // Few rows: the right-hand band is an ordinary row, so the press is a row click.
    assert_eq!(pl.press(rect(), W - 4.0, 5.0), Some(0));
    assert!(!pl.is_dragging());

    items(10_000);
    pl.load(Some(rect()));
    assert_eq!(pl.press(rect(), W - 4.0, 5.0), None);
    assert!(pl.is_dragging(), "the bar is grabbed, not a row");
    assert!(pl.end_drag());
    assert!(!pl.end_drag(), "a drag ends once");
}

#[test]
fn dragging_the_scrollbar_moves_the_rows_and_stops_at_both_ends() {
    items(10_000);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let (track, thumb) = pl.bar(rect()).expect("a long playlist has a bar");
    // Grab the thumb and pull it to the bottom of the track.
    pl.press(rect(), W - 4.0, thumb.y + thumb.h / 2.0);
    assert!(pl.drag_to(rect(), track.bottom()));
    assert_eq!(pl.scroll(), max_scroll(10_000, rect()));
    assert!(pl.drag_to(rect(), track.y));
    assert_eq!(pl.scroll(), 0.0);
    assert!(pl.end_drag());
    assert!(!pl.drag_to(rect(), track.y), "no drag, no movement");
}

#[test]
fn a_press_in_the_track_below_the_thumb_jumps_towards_it() {
    items(10_000);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let (track, _thumb) = pl.bar(rect()).expect("a long playlist has a bar");
    pl.press(rect(), W - 4.0, track.bottom());
    assert!(pl.scroll() > 0.0);
    assert!(pl.is_dragging());
}

// ---- drawing ----

#[test]
fn an_empty_playlist_says_so_and_paints_nothing_else() {
    fake::reset();
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(pl.count(), 0);
    assert!(formatted().is_empty());
    let px = paint(&pl, W as u32, H as u32);
    let first = px[0..4].to_vec();
    assert!(
        px.chunks(4).any(|c| c != first),
        "the empty view draws its line"
    );
}

#[test]
fn rows_and_marks_are_drawn_apart_from_one_another() {
    items(30);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let plain = paint(&pl, W as u32, H as u32);

    fake::with(|h| h.pl_playing = 2);
    pl.load(Some(rect()));
    let playing = paint(&pl, W as u32, H as u32);
    assert!(plain != playing, "the playing row is marked");

    fake::with(|h| {
        h.pl_playing = -1;
        h.pl_focus = 3;
        h.pl_selected[3] = true;
    });
    pl.load(Some(rect()));
    let focused = paint(&pl, W as u32, H as u32);
    assert!(plain != focused, "the focused, selected row is marked");
    assert!(playing != focused);
}

#[test]
fn a_partly_scrolled_row_is_still_drawn() {
    items(30);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    pl.scroll_by(0.5, rect());
    let px = paint(&pl, W as u32, H as u32);
    // Row 0's title reaches the top half-row, which row 1's glyphs never do: if the half-hidden
    // row were skipped, that strip would be plain background. The scrollbar column is left out.
    let bg = &px[0..4];
    let strip = (ROW_H / 2.0) as usize;
    let drawn = (0..strip).any(|y| {
        (0..W as usize - 20).any(|x| {
            let i = (y * W as usize + x) * 4;
            &px[i..i + 4] != bg
        })
    });
    assert!(drawn, "the half-scrolled first row was drawn");
    // The top half row is index 0, still painted from its own y above the view.
    assert_eq!(pl.row_at(rect(), 5.0, 0.0), Some(0));
}

#[test]
fn a_view_with_no_area_draws_nothing_and_does_not_panic() {
    items(5);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    pl.paint(
        &mut Painter::new(&mut Bitmap::new(4, 4), &mut Gfx::new(), 1.0),
        Rect::new(0.0, 0.0, 0.0, 0.0),
        &crate::theme::palette(),
    );
}
