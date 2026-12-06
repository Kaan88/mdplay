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

/// The rows whose cells the host was asked for since the last `items`, in the order asked.
fn formatted() -> Vec<usize> {
    let calls = fake::with(|h| h.calls.clone());
    calls
        .iter()
        .filter_map(|c| c.strip_prefix("pl_row "))
        .filter_map(|c| c.split(' ').next()?.parse().ok())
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
            &crate::theme::Skin::classic(),
        );
    }
    bmp.pixels.clone()
}

/// Every art request made since the last clear, as (item, size).
fn art_calls() -> Vec<(i32, i32)> {
    fake::with(|h| h.art_calls.iter().map(|(i, s, _)| (*i, *s)).collect())
}

/// Gives items `0..n` the 300 x 300 colour cover, one album each, and clears the call log.
fn covers(n: usize) {
    fake::with(|h| {
        h.art.clear();
        for i in 0..n.min(h.pl.len()) {
            h.art.insert(i, crate::art::fixtures::RGB.to_vec());
        }
        h.art_calls.clear();
    });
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
    assert_eq!(pl.scroll(), f64::from(3.0 * ROW_H));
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
        pl.scroll() > MAX_TEXT as f64 * f64::from(ROW_H),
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
    let now = Instant::now();
    assert!(!pl.scrollbar_press(rect(), W - 4.0, 5.0, now).over);
    assert_eq!(pl.row_at(rect(), W - 4.0, 5.0), Some(0));
    assert!(!pl.is_dragging());

    items(10_000);
    pl.load(Some(rect()));
    assert!(pl.scrollbar_press(rect(), W - 4.0, 5.0, now).over);
    assert!(pl.is_dragging(), "the bar is grabbed, not a row");
    assert!(pl.scrollbar_release(Some(rect()), W - 4.0, 5.0));
    assert!(
        !pl.scrollbar_release(Some(rect()), W - 4.0, 5.0),
        "a drag ends once"
    );
}

#[test]
fn dragging_the_scrollbar_moves_the_rows_and_stops_at_both_ends() {
    items(10_000);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let (track, thumb) = pl.bar(rect()).expect("a long playlist has a bar");
    // Grab the thumb and pull it to the bottom of the track.
    let x = track.cx();
    let y = thumb.cy();
    assert!(pl.scrollbar_press(rect(), x, y, Instant::now()).over);
    assert_eq!(pl.scrollbar_deadline(), None, "the thumb needs no timer");
    assert!(!pl.scrollbar_move(Some(rect()), x, y).scrolled);
    assert!(pl.scrollbar_move(Some(rect()), x, track.bottom()).scrolled);
    assert_eq!(pl.scroll(), max_scroll(10_000, rect()));
    assert!(pl.scrollbar_move(Some(rect()), x, track.y).scrolled);
    assert_eq!(pl.scroll(), 0.0);
    assert!(pl.scrollbar_release(Some(rect()), x, track.y));
    assert!(
        !pl.scrollbar_move(Some(rect()), x, track.y).scrolled,
        "no drag, no movement"
    );
}

#[test]
fn the_track_pages_in_both_directions_and_stops_when_the_thumb_reaches_the_pointer() {
    use std::time::Duration;

    items(100_000);
    let r = rect();
    let view = f64::from(r.h);
    let mut pl = Playlist::default();
    pl.load(Some(r));
    let (track, thumb) = pl.bar(r).expect("a long playlist has a bar");
    let (x, y) = (track.cx(), track.bottom() - 1.0);
    let start = Instant::now();
    let first = start + Duration::from_millis(200);
    let second = first + Duration::from_millis(50);

    assert!(pl.scrollbar_press(r, x, y, start).scrolled);
    assert_eq!(pl.scroll(), view);
    assert!(pl.scrollbar_held() && !pl.is_dragging());
    assert_eq!(pl.scrollbar_deadline(), Some(first));
    assert!(!pl.scrollbar_tick(Some(r), first - Duration::from_millis(1)));
    assert!(pl.scrollbar_tick(Some(r), first));
    assert_eq!(pl.scroll(), 2.0 * view);
    assert_eq!(pl.scrollbar_deadline(), Some(second));

    assert!(pl.scrollbar_move(Some(r), x, thumb.cy()).over);
    assert!(!pl.scrollbar_tick(Some(r), second));
    assert_eq!(pl.scrollbar_deadline(), None);
    assert!(pl.scrollbar_release(Some(r), x, thumb.cy()));

    assert!(pl.scrollbar_press(r, x, y, second).scrolled);
    pl.scrollbar_release(Some(r), x, y);
    assert!(pl.scrollbar_press(r, x, track.y, second).scrolled);
    assert_eq!(pl.scroll(), 2.0 * view);
    assert!(pl.scrollbar_cancel());
    assert_eq!(pl.scrollbar_deadline(), None);
    assert!(!pl.scrollbar_tick(Some(r), second + Duration::from_secs(1)));
}

#[test]
fn a_count_change_while_the_playlist_is_hidden_discards_the_old_thumb_grab() {
    items(10_000);
    let r = rect();
    let mut pl = Playlist::default();
    pl.load(Some(r));
    let (_, thumb) = pl.bar(r).unwrap();
    assert!(
        pl.scrollbar_press(r, thumb.cx(), thumb.cy(), Instant::now())
            .over
    );
    assert!(pl.is_dragging());
    items(0);
    pl.load(None);
    assert!(
        !pl.scrollbar_held(),
        "the clear ends the grab even before a row map is built"
    );
    items(10_000);
    pl.load(Some(r));
    assert!(!pl.scrollbar_move(Some(r), thumb.cx(), r.bottom()).scrolled);
    assert_eq!(pl.scroll(), 0.0);
}

#[test]
fn regrouping_that_changes_the_row_count_cancels_the_track_before_it_can_repeat() {
    items(500);
    let r = rect();
    let mut pl = Playlist::default();
    pl.load(Some(r));
    let (track, _) = pl.bar(r).unwrap();
    assert!(
        pl.scrollbar_press(r, track.cx(), track.bottom() - 1.0, Instant::now())
            .over
    );
    let deadline = pl.scrollbar_deadline().unwrap();
    let rows = pl.rows();
    group_keys(10);
    pl.groups_changed();
    pl.load(Some(r));
    assert_ne!(pl.rows(), rows, "the same items gained group rows");
    assert!(pl.scrollbar_deadline().is_none());
    assert!(!pl.scrollbar_tick(Some(r), deadline));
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
        &crate::theme::Skin::classic(),
    );
}

// ---- columns (D-017) ----

use columns::{Align, COLUMNS, FLEX_MIN, PAD, SCRIPTS};
use rows::{Row, RowMap};

#[test]
fn columns_share_the_width_fixed_first_then_flex_by_weight() {
    let s = columns::spans(&COLUMNS, 0.0, 800.0);
    assert_eq!(s.len(), 5);
    for w in s.windows(2) {
        assert!((w[0].0 + w[0].1 - w[1].0).abs() < 1e-3, "contiguous: {s:?}");
    }
    assert_eq!(s[0], (0.0, 24.0), "Playing");
    // Wide enough for their names in the column header (D-058).
    assert_eq!(s[2].1, 60.0, "Track no");
    assert_eq!(s[4].1, 64.0, "Duration");
    let rest = 800.0 - 24.0 - 60.0 - 64.0;
    assert!((s[1].1 - rest / 2.4).abs() < 1e-3, "{s:?}");
    assert!((s[3].1 - rest * 1.4 / 2.4).abs() < 1e-3, "{s:?}");
    let total: f32 = s.iter().map(|x| x.1).sum();
    assert!((total - 800.0).abs() < 1e-3);
    assert!((s[4].0 + s[4].1 - 800.0).abs() < 1e-3);
    // SCRIPTS is what COLUMNS holds, in order, and the names are Default UI's.
    let texts: Vec<&std::ffi::CStr> = COLUMNS
        .iter()
        .filter_map(|c| match c.cell {
            columns::Cell::Text(t) => Some(t),
            columns::Cell::Playing => None,
        })
        .collect();
    assert_eq!(texts, SCRIPTS);
    let names: Vec<&str> = COLUMNS.iter().map(|c| c.name).collect();
    assert_eq!(
        names,
        [
            "Playing",
            "Artist/album",
            "Track no",
            "Title / track artist",
            "Duration"
        ]
    );
}

#[test]
fn columns_that_do_not_fit_keep_their_minimum_and_are_cut_at_the_edge() {
    let s = columns::spans(&COLUMNS, 10.0, 150.0);
    assert_eq!(s[0], (10.0, 24.0));
    assert_eq!(s[1], (34.0, FLEX_MIN), "flex kept at its minimum");
    assert_eq!(s[2], (82.0, 60.0));
    assert_eq!(s[3], (142.0, 18.0), "cut at the edge");
    assert_eq!(s[4], (160.0, 0.0), "wholly past the edge");
    for (x, w) in &s {
        assert!(*w >= 0.0 && x + w <= 160.0 + 1e-3, "{s:?}");
    }
    // Nothing at all, or nonsense: still no negative width.
    for w in [0.0, -50.0, f32::NAN] {
        for (x, sw) in columns::spans(&COLUMNS, 10.0, w) {
            assert!(sw >= 0.0 && x <= 10.0 + 1e-3, "{w}: {x} {sw}");
        }
    }
}

#[test]
fn right_aligned_text_ends_at_the_padding_and_too_wide_text_starts_left() {
    // Fitting: right-aligned ends PAD from the span's right edge, drawn whole.
    let (x, max) = columns::text_x(Align::Right, 100.0, 44.0, 20.0);
    assert_eq!(x, 100.0 + 44.0 - PAD - 20.0);
    assert!(max.is_infinite());
    // Left-aligned starts PAD in, elided to the span less both pads.
    assert_eq!(
        columns::text_x(Align::Left, 100.0, 44.0, 20.0),
        (100.0 + PAD, 44.0 - 2.0 * PAD)
    );
    // Too wide for its span: laid out from the left edge, never left of the span.
    let (x, max) = columns::text_x(Align::Right, 100.0, 44.0, 80.0);
    assert_eq!((x, max), (100.0 + PAD, 44.0 - 2.0 * PAD));
    // A span narrower than its padding gets no room at all, never a negative one.
    assert_eq!(columns::text_x(Align::Left, 0.0, 4.0, 10.0).1, 0.0);
}

#[test]
fn cells_split_on_nul_and_a_malformed_reply_is_no_row() {
    use crate::host::split_cells;
    assert_eq!(
        split_cells(b"a\0b\0", 4, 2),
        Some(vec!["a".into(), "b".into()])
    );
    assert_eq!(
        split_cells(b"\0\0", 2, 2),
        Some(vec![String::new(), String::new()])
    );
    // The reply is `n` bytes; what lies after it in the buffer is not read.
    assert_eq!(
        split_cells(b"a\0b\0junk", 4, 2),
        Some(vec!["a".into(), "b".into()])
    );
    assert_eq!(split_cells(b"a\0b", 3, 2), None, "no final NUL");
    assert_eq!(split_cells(b"a\0b\0", 4, 3), None, "too few pieces");
    assert_eq!(split_cells(b"a\0b\0", 4, 1), None, "too many pieces");
    assert_eq!(split_cells(b"a\0b\0", 9, 2), None, "n past the buffer");
    assert_eq!(split_cells(b"a\0b\0", -1, 2), None);
    assert_eq!(split_cells(b"a\0b\0", i32::MIN, 2), None);
    assert_eq!(split_cells(b"", 0, 0), None);
    assert_eq!(split_cells(b"\0", 1, 0), None);
    assert_eq!(split_cells(b"\0", 1, 5), None);
}

#[test]
fn one_host_call_formats_a_row_with_every_text_column() {
    items(10);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let rows = calls_of("pl_row ");
    let want: Vec<String> = (0..10).map(|i| format!("pl_row {i} 4")).collect();
    assert_eq!(rows, want, "one call per row, the four text columns");
    assert!(!rows.iter().any(|c| c.ends_with(" 5")));
}

// ---- the row map (D-018) ----

#[test]
fn the_row_map_puts_a_header_above_each_group() {
    let m = RowMap::grouped(10, vec![0, 3, 7], 0).expect("a valid map");
    assert_eq!(m.rows(), 13);
    assert_eq!(m.row(0), Some(Row::Header(0)));
    assert_eq!(m.row(1), Some(Row::Item(0)));
    assert_eq!(m.row(4), Some(Row::Header(1)));
    assert_eq!(m.row(5), Some(Row::Item(3)));
    assert_eq!(m.row(8), Some(Row::Item(6)));
    assert_eq!(m.row(9), Some(Row::Header(2)));
    assert_eq!(m.row(12), Some(Row::Item(9)));
    assert_eq!(m.row(13), None);
    for i in 0..10 {
        assert_eq!(m.row(m.row_of(i)), Some(Row::Item(i)), "item {i}");
    }
    assert!(m.is_start(3) && !m.is_start(4));
    assert_eq!(m.group_start(2), Some(7));
    assert_eq!(m.group_start(3), None);
    // Flat: row r is item r.
    let f = RowMap::flat(4);
    assert_eq!(f.rows(), 4);
    assert_eq!(f.row(3), Some(Row::Item(3)));
    assert_eq!(f.row(4), None);
    assert_eq!(f.row_of(2), 2);
}

/// Groups of `size` items over the fake's current playlist.
fn group_keys(size: usize) {
    fake::with(|h| {
        h.pl_keys = Some(
            (0..h.pl.len())
                .map(|i| format!("Album {}", i / size))
                .collect(),
        );
    });
}

/// The host calls made since they were last cleared that start with `prefix`.
fn calls_of(prefix: &str) -> Vec<String> {
    fake::with(|h| h.calls.clone())
        .into_iter()
        .filter(|c| c.starts_with(prefix))
        .collect()
}

#[test]
fn a_group_map_that_is_not_valid_is_drawn_flat() {
    assert!(RowMap::grouped(0, vec![], 0).is_some());
    assert!(RowMap::grouped(0, vec![0], 0).is_none());
    let bad: [&[i32]; 7] = [
        &[1, 3],
        &[0, 5, 3],
        &[0, 3, 3],
        &[0, 10],
        &[0, -1],
        &[-5],
        &[],
    ];
    for raw in bad {
        items(10);
        fake::with(|h| h.pl_groups_raw = Some(raw.to_vec()));
        let mut pl = Playlist::default();
        pl.load(Some(rect()));
        assert_eq!(pl.rows(), 10, "{raw:?}");
        for r in 0..10 {
            assert_eq!(pl.map().row(r), Some(Row::Item(r)), "{raw:?}");
        }
        assert!(calls_of("pl_gtext").is_empty(), "no header for {raw:?}");
        paint(&pl, W as u32, H as u32);
    }
}

#[test]
fn a_grouped_view_formats_only_the_items_and_headers_on_screen() {
    items(10_000);
    group_keys(10);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // 19 rows: a header, ten items, a header, seven items.
    assert_eq!(formatted(), (0..17).collect::<Vec<_>>());
    assert_eq!(calls_of("pl_gtext"), ["pl_gtext 0", "pl_gtext 10"]);
    assert_eq!(calls_of("pl_groups"), ["pl_groups 0", "pl_groups 1000"]);
    assert_eq!(pl.rows(), 11_000);
    assert_eq!(pl.head(10), "Album 1");
    fake::with(|h| h.calls.clear());
    pl.load(Some(rect()));
    for _ in 0..20 {
        pl.scroll_by(7.0, rect());
        pl.load(Some(rect()));
    }
    assert!(
        calls_of("pl_groups").is_empty(),
        "the map is read once per change, not per load"
    );
    // Every header asked for while scrolling was one that came on screen: at most one or two per
    // seven-row step, and the window's own are the last asked.
    let (first, shown) = pl.window(rect());
    let (_, groups) = pl.contents(first, shown);
    let last: Vec<String> = groups
        .into_iter()
        .filter_map(|row| match row {
            Row::Header(g) => Some(format!("pl_gtext {}", g * 10)),
            _ => None,
        })
        .collect();
    let asked = calls_of("pl_gtext");
    assert!(asked.len() <= 20 * 2, "{asked:?}");
    assert!(asked.ends_with(&last), "{asked:?} ends with {last:?}");
}

#[test]
fn a_playlist_change_regroups_and_a_selection_change_does_not() {
    items(50);
    group_keys(5);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    fake::with(|h| h.calls.clear());
    pl.load(Some(rect()));
    assert!(calls_of("pl_groups").is_empty(), "a selection change");
    pl.invalidate();
    pl.load(Some(rect()));
    assert_eq!(calls_of("pl_groups"), ["pl_groups 0", "pl_groups 10"]);
}

#[test]
fn pending_groups_draw_flat_and_ask_nothing_until_the_event() {
    items(30);
    group_keys(10);
    fake::with(|h| h.pl_groups_pending = true);
    let mut pl = Playlist::default();
    for _ in 0..3 {
        pl.load(Some(rect()));
        assert_eq!(pl.rows(), 30, "flat while pending");
    }
    assert_eq!(calls_of("pl_groups"), ["pl_groups 0"], "asked once");
    fake::with(|h| h.pl_groups_pending = false);
    pl.groups_changed();
    assert!(pl.load(Some(rect())), "the headers came");
    assert_eq!(pl.rows(), 33);
    assert_eq!(pl.map().row(0), Some(Row::Header(0)));
}

#[test]
fn pending_groups_hide_the_old_headers_even_when_the_count_is_unchanged() {
    items(30);
    group_keys(10);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(pl.rows(), 33);
    pl.invalidate();
    fake::with(|h| {
        h.pl_groups_pending = true;
        h.calls.clear();
    });
    pl.load(Some(rect()));
    assert_eq!(pl.rows(), 30, "the old header ranges are unavailable");
    assert_eq!(pl.map().row(0), Some(Row::Item(0)));
    assert!(calls_of("pl_gtext").is_empty());
}

#[test]
fn row_at_is_no_item_on_a_header_or_a_pad_and_items_shift_by_the_rows_above() {
    items(6);
    fake::with(|h| h.pl_keys = Some(["a", "a", "a", "b", "b", "b"].map(String::from).to_vec()));
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let at = |row: f32| pl.row_at(rect(), 10.0, (row + 0.5) * ROW_H);
    // Each three-track album is padded to ART_ROWS rows under its header (D-021): a header, three
    // items and two pad rows, twice.
    assert_eq!(at(0.0), None, "the first header");
    assert_eq!(at(1.0), Some(0));
    assert_eq!(at(3.0), Some(2));
    assert_eq!(at(4.0), None, "a pad row is no item");
    assert_eq!(at(5.0), None, "the last pad row");
    assert_eq!(at(6.0), None, "the second header");
    assert_eq!(at(7.0), Some(3));
    assert_eq!(at(9.0), Some(5));
    assert_eq!(at(10.0), None, "its pads");
    assert_eq!(at(12.0), None, "past the end");
    assert_eq!(
        pl.row_kind_at(rect(), 10.0, 6.5 * ROW_H),
        Some(Row::Header(1))
    );
    assert_eq!(pl.row_kind_at(rect(), 10.0, 4.5 * ROW_H), Some(Row::Pad(0)));
}

#[test]
fn the_scroll_limit_counts_the_header_rows_and_the_pads() {
    items(20);
    group_keys(4);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // Five albums of four tracks: a header, four items and one pad row each (D-021).
    assert_eq!(pl.rows(), 30);
    pl.scroll_by(1_000.0, rect());
    assert_eq!(pl.scroll(), 260.0, "30 rows of 22 px in 400 px");
    // Without covers the pads go and the limit is the pre-2c one.
    let mut flat = Playlist::default();
    fake::with(|h| h.pl_keys = None);
    flat.load(Some(rect()));
    assert_eq!(flat.rows(), 20);
}

#[test]
fn revealing_an_album_s_first_item_shows_its_header() {
    items(100);
    group_keys(10);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    pl.scroll_by(1_000.0, rect());
    fake::with(|h| h.pl_focus = 50);
    pl.load(Some(rect()));
    assert!(pl.reveal(rect()));
    let r = pl.map().row_of(50);
    assert_eq!(
        pl.scroll(),
        (r - 1) as f64 * f64::from(ROW_H),
        "the header above is shown"
    );
    // A focus in the middle of an album shows its own row only.
    pl.scroll_by(1_000.0, rect());
    fake::with(|h| h.pl_focus = 55);
    pl.load(Some(rect()));
    pl.reveal(rect());
    assert_eq!(pl.scroll(), pl.map().row_of(55) as f64 * f64::from(ROW_H));
    // A view one row high cannot show both: the item row wins.
    let one = Rect::new(0.0, 0.0, W, ROW_H);
    pl.scroll_by(10_000.0, one);
    fake::with(|h| h.pl_focus = 50);
    pl.load(Some(one));
    pl.reveal(one);
    assert_eq!(
        pl.scroll(),
        r as f64 * f64::from(ROW_H),
        "the item row is in view"
    );
    assert_eq!(pl.row_at(one, 10.0, 1.0), Some(50));
}

#[test]
fn the_view_keeps_its_top_item_when_the_groups_arrive() {
    items(1_000);
    group_keys(10);
    fake::with(|h| h.pl_groups_pending = true);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // Item 505, in the middle of an album: it stays the top row exactly. (An album's first item
    // gets its header above it: `the_first_header_shows_when_the_groups_arrive_under_the_view`.)
    pl.scroll_by(505.0, rect());
    pl.load(Some(rect()));
    assert_eq!(pl.row_at(rect(), 10.0, 1.0), Some(505));
    fake::with(|h| h.pl_groups_pending = false);
    pl.groups_changed();
    pl.load(Some(rect()));
    assert_eq!(pl.rows(), 1_100);
    assert_eq!(
        pl.row_at(rect(), 10.0, 1.0),
        Some(505),
        "the top row is still item 505"
    );
    // A removal leaving fewer items than the anchor: no panic, the scroll is clamped.
    items(100);
    group_keys(10);
    pl.invalidate();
    pl.load(Some(rect()));
    assert_eq!(pl.rows(), 110);
    assert_eq!(pl.scroll(), max_scroll(110, rect()));
}

#[test]
fn selection_is_read_for_the_items_on_screen_not_the_rows() {
    items(10_000);
    group_keys(10);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // 19 rows on screen, two of them headers.
    assert_eq!(selection_reads(), vec![(0, 17)]);
    fake::with(|h| h.calls.clear());
    pl.scroll_by(12.0, rect());
    pl.load(Some(rect()));
    // Row 12 is item 10 (the header of album 1 is row 11); rows 12..31 hold album 1's ten
    // items, album 2's header, and eight of album 2's items.
    assert_eq!(selection_reads(), vec![(10, 18)]);
}

#[test]
fn a_header_row_is_drawn_unlike_an_item_and_never_selected() {
    items(30);
    fake::with(|h| h.pl_selected[0] = true);
    let mut flat = Playlist::default();
    flat.load(Some(rect()));
    let fpx = paint(&flat, W as u32, H as u32);
    group_keys(10);
    let mut grouped = Playlist::default();
    grouped.load(Some(rect()));
    assert!(grouped.is_selected(0));
    let gpx = paint(&grouped, W as u32, H as u32);
    let at = |px: &[u8], x: usize, y: usize| px[(y * W as usize + x) * 4..][..4].to_vec();
    let band = |px: &[u8]| px[..(ROW_H as usize) * W as usize * 4].to_vec();
    assert!(
        band(&fpx) != band(&gpx),
        "the header band is drawn unlike item 0"
    );
    // Background: a pixel inside the first text column of an unselected item row (item 5, row 6).
    // The art column is left of every column, so the marks are read right of it (D-021).
    let sx = ART_COL as usize + 20;
    let bg = at(&gpx, sx, (6.5 * ROW_H) as usize);
    assert_eq!(at(&gpx, sx, 3), bg, "the header carries no selection tint");
    assert!(
        at(&gpx, sx, (1.5 * ROW_H) as usize) != bg,
        "the selected item below it does"
    );
    assert!(at(&fpx, 1, 3) != bg, "flat, row 0 is the selected item");
    // The header's text is drawn: the band is not plain background.
    let text = (0..ROW_H as usize).any(|y| (0..200).any(|x| at(&gpx, x, y) != bg));
    assert!(text, "the header text is drawn");
}

#[test]
fn a_map_built_for_another_count_is_not_used_and_the_next_load_regroups() {
    items(30);
    group_keys(10);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(pl.rows(), 33);
    items(20);
    group_keys(10);
    pl.load(None);
    assert_eq!(pl.rows(), 20, "the map for 30 is not used");
    for r in 0..20 {
        assert_eq!(pl.map().row(r), Some(Row::Item(r)));
    }
    assert_eq!(pl.map().row(20), None, "no header beyond");
    paint(&pl, W as u32, H as u32);
    assert!(calls_of("pl_groups").is_empty(), "hidden: nothing read");
    pl.load(Some(rect()));
    assert_eq!(calls_of("pl_groups"), ["pl_groups 0", "pl_groups 2"]);
    assert_eq!(pl.rows(), 22);
}

#[test]
fn a_cell_cut_by_the_fake_host_is_cut_on_a_character() {
    items(1);
    let long = "é".repeat(1_000);
    fake::with(|h| {
        h.pl_cols.insert(
            SCRIPTS[0].to_str().expect("ASCII").to_string(),
            vec![long.clone()],
        );
    });
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let c = pl.cell(0, 0);
    assert_eq!(c.len(), 1_022, "1023 bytes cut back to a whole character");
    assert!(!c.contains('\u{FFFD}'));
    assert_eq!(pl.cell(0, 1), "Item 1", "the next cell is whole");
}

#[test]
fn abi_constants_match_the_header() {
    let h: String = include_str!("../../../component/src/mdplay_abi.h")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    for want in [
        format!("MDP_EV_PLAYLIST={},", host::EV_PLAYLIST),
        format!("MDP_EV_SELECTION={},", host::EV_SELECTION),
        format!("#defineMDP_EV_SELECTION_FOCUS{}", host::EV_SELECTION_FOCUS),
        format!("MDP_EV_GROUPS={},", host::EV_GROUPS),
        format!("MDP_EV_DRAG_ORIGIN={},", host::EV_DRAG_ORIGIN),
        format!("#defineMDP_ROW_SCRIPTS_MAX{}", host::ROW_SCRIPTS_MAX),
        format!("#defineMDP_CELL_MAX{}", host::CELL_MAX),
        // The playlist menu's limits, kinds, flags and views (D-020).
        format!("#defineMDP_CTX_ROWS_MAX{}", host::CTX_ROWS_MAX),
        format!("#defineMDP_CTX_DEPTH_MAX{}", host::CTX_DEPTH_MAX),
        format!("#defineMDP_CTX_LABEL_MAX{}", host::CTX_LABEL_MAX),
        format!("MDP_CTX_COMMAND={},", host::CTX_COMMAND),
        format!("MDP_CTX_POPUP={},", host::CTX_POPUP),
        format!("MDP_CTX_SEPARATOR={}", host::CTX_SEPARATOR),
        format!("MDP_CTX_CHECKED={},", host::CTX_CHECKED),
        format!("MDP_CTX_DISABLED={},", host::CTX_DISABLED),
        format!("MDP_CTX_RADIO={}", host::CTX_RADIO),
        format!("MDP_CTX_REDUCED={},", host::CTX_REDUCED),
        format!("MDP_CTX_FULL={}", host::CTX_FULL),
        // The album art's limits and its event (D-021).
        format!("MDP_EV_ART={},", host::EV_ART),
        format!("#defineMDP_ART_SIZE_MAX{}", host::ART_SIZE_MAX),
        // The byte limit's own expression is what the header spells: 16 MiB, compared as text.
        "#defineMDP_ART_BYTES_MAX(16u<<20)".to_string(),
        format!("#defineMDP_ART_QUEUE_MAX{}", host::ART_QUEUE_MAX),
        // The playlists' event and lock bits (D-037).
        format!("MDP_EV_PLAYLISTS={},", host::EV_PLAYLISTS),
        format!("MDP_EV_NEW_TRACK={},", host::EV_NEW_TRACK),
        format!("MDP_EV_STOP={},", host::EV_STOP),
        format!("MDP_PLS_NO_RENAME={},", host::PLS_NO_RENAME),
        format!("MDP_PLS_NO_REMOVE={},", host::PLS_NO_REMOVE),
        format!("MDP_PLS_NO_ADD={},", host::PLS_NO_ADD),
        // The hosted elements' event and limits (D-039).
        format!("MDP_EV_DUI_ACTIVATE={},", host::EV_DUI_ACTIVATE),
        // A track's own info changing, which is no new track (D-050).
        format!("MDP_EV_TRACK_INFO={},", host::EV_TRACK_INFO),
        format!("#defineMDP_DUI_MAX{}", host::DUI_MAX),
        format!("#defineMDP_DUI_NAME_MAX{}", host::DUI_NAME_MAX),
        // The playlist event's value 1 is the info-only change the menu stays open for.
        "value:0theitemsthemselveschanged".to_string(),
        "1onlytheirinfochanged".to_string(),
    ] {
        assert!(h.contains(&want), "mdplay_abi.h has no {want}");
    }
    // The two limits the header spells as expressions, as numbers.
    assert_eq!(host::ART_BYTES_MAX, 16 << 20, "MDP_ART_BYTES_MAX");
    assert_eq!(host::ART_QUEUE_MAX, 16, "MDP_ART_QUEUE_MAX");
}

#[test]
fn the_first_header_shows_when_the_groups_arrive_under_the_view() {
    // The worker path: the view drew flat at the top (no map yet), then the groups arrive. The
    // album of the top item starts there, so its header is the top row, not hidden above it.
    items(1_000);
    group_keys(10);
    fake::with(|h| h.pl_groups_pending = true);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(pl.scroll(), 0.0);
    fake::with(|h| h.pl_groups_pending = false);
    pl.groups_changed();
    pl.load(Some(rect()));
    assert_eq!(pl.scroll(), 0.0, "the view stays at the very top");
    assert_eq!(pl.row_kind_at(rect(), 10.0, 1.0), Some(Row::Header(0)));
    assert_eq!(pl.row_at(rect(), 10.0, ROW_H + 1.0), Some(0));
    // The same for an album's first item further down: its header, then the item.
    let mut pl = Playlist::default();
    fake::with(|h| h.pl_groups_pending = true);
    pl.load(Some(rect()));
    pl.scroll_by(500.0, rect());
    pl.load(Some(rect()));
    assert_eq!(pl.row_at(rect(), 10.0, 1.0), Some(500));
    fake::with(|h| h.pl_groups_pending = false);
    pl.groups_changed();
    pl.load(Some(rect()));
    assert_eq!(pl.row_kind_at(rect(), 10.0, 1.0), Some(Row::Header(50)));
    assert_eq!(pl.row_at(rect(), 10.0, ROW_H + 1.0), Some(500));
}

// ---- the album art column (D-021) ----

#[test]
fn pads_follow_a_short_album_and_not_a_long_one() {
    // Two albums: three tracks (padded to ART_ROWS) and ten (longer than the column).
    let m = RowMap::grouped(13, vec![0, 3], ART_ROWS).expect("a valid map");
    assert_eq!(m.group_rows(0), 0..(1 + ART_ROWS));
    assert_eq!(m.group_rows(1), (1 + ART_ROWS)..(1 + ART_ROWS + 11));
    assert_eq!(m.rows(), 2 + ART_ROWS + 10);
    assert_eq!(m.group_len(0), 1 + ART_ROWS);
    assert_eq!(m.group_len(1), 11);
    // The three tracks, then pads, then the next header.
    assert_eq!(m.row(0), Some(Row::Header(0)));
    assert_eq!(m.row(1), Some(Row::Item(0)));
    assert_eq!(m.row(3), Some(Row::Item(2)));
    for r in 4..(1 + ART_ROWS) {
        assert_eq!(m.row(r), Some(Row::Pad(0)), "row {r} is a pad");
    }
    assert_eq!(m.row(1 + ART_ROWS), Some(Row::Header(1)));
    // min_rows 0 is the pre-2c map exactly: no pads at all.
    let old = RowMap::grouped(13, vec![0, 3], 0).expect("a valid map");
    assert_eq!(old.rows(), 15);
    assert_eq!(old.group_rows(0), 0..4);
    assert_eq!(old.row(4), Some(Row::Header(1)));
    assert_eq!(old.row_of(5), 7, "one header above item 5");
}

#[test]
fn row_of_and_group_of_row_cross_the_pads() {
    let m = RowMap::grouped(4, vec![0, 2], ART_ROWS).expect("a valid map");
    // Group 0: header, 2 items, 3 pads. Group 1 starts at row 1 + ART_ROWS.
    for item in 0..4 {
        let r = m.row_of(item);
        assert_eq!(m.row(r), Some(Row::Item(item)), "round trip for {item}");
    }
    assert_eq!(m.group_of_row(0), Some(0));
    assert_eq!(m.group_of_row(ART_ROWS), Some(0), "its last pad row");
    assert_eq!(m.group_of_row(ART_ROWS + 1), Some(1), "the next header");
    assert_eq!(m.group_of_row(m.rows()), None);
    assert_eq!(m.group_rows(9), 0..0, "no such group");
    // A flat map has no groups, so no pads and no art column.
    let flat = RowMap::flat(9);
    assert!(!flat.has_groups());
    assert_eq!(flat.group_of_row(3), None);
    assert_eq!(flat.row_of(3), 3);
    assert_eq!(flat.row(3), Some(Row::Item(3)));
}

#[test]
fn a_press_on_a_pad_row_selects_nothing() {
    items(4);
    fake::with(|h| h.pl_keys = Some(vec!["a".into(), "a".into(), "b".into(), "b".into()]));
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // Group 0 is rows 0..(1 + ART_ROWS): its pads are rows 3..6.
    let pad_y = (3.5) * ROW_H;
    assert_eq!(pl.row_kind_at(rect(), 10.0, pad_y), Some(Row::Pad(0)));
    assert_eq!(pl.row_at(rect(), 10.0, pad_y), None);
    assert_eq!(pl.row_at(rect(), 10.0, pad_y), None);
    // A track row still answers its item.
    assert_eq!(pl.row_at(rect(), 10.0, 1.5 * ROW_H), Some(0));
}

#[test]
fn the_art_column_exists_only_in_a_grouped_view() {
    items(30);
    let mut flat = Playlist::default();
    flat.load(Some(rect()));
    group_keys(10);
    let mut grouped = Playlist::default();
    grouped.load(Some(rect()));
    let bg = [20u8, 20u8, 20u8, 255];
    let px = |p: &[u8], x: usize, y: usize| p[(y * W as usize + x) * 4..][..4].to_vec();
    // A row's text starts at the left edge when flat...
    // Both are read on item rows (row 1 is the first track of album 0; a header's own text always
    // starts at the left edge, by design).
    let rows = (1.0 * ROW_H) as usize + 1..(2.0 * ROW_H) as usize;
    let fpx = paint(&flat, W as u32, H as u32);
    let text_in_art_column = rows
        .clone()
        .any(|y| (0..ART_COL as usize).any(|x| px(&fpx, x, y) != bg));
    assert!(text_in_art_column, "flat: the text starts at the left edge");
    // ...and right of the art column when grouped, where the column stays background.
    let gpx = paint(&grouped, W as u32, H as u32);
    let clean = rows
        .clone()
        .all(|y| (0..ART_COL as usize).all(|x| px(&gpx, x, y) == bg));
    assert!(clean, "grouped: the art column is left of every column");
    // The five columns did move: something is drawn right of the column on the same row.
    let moved = rows
        .clone()
        .any(|y| (ART_COL as usize..W as usize).any(|x| px(&gpx, x, y) != bg));
    assert!(moved);
}

#[test]
fn a_cover_is_drawn_in_the_art_column_below_its_header() {
    items(3);
    group_keys(3);
    covers(1);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // The job is answered at once by the fake: the next load installs it.
    assert!(pl.load(Some(rect())), "the installed cover is a change");
    let gpx = paint(&pl, W as u32, H as u32);
    let px = |x: usize, y: usize| gpx[(y * W as usize + x) * 4..][..4].to_vec();
    // Inside the square beside the first track row (row 1), in the cover's own top-left quadrant.
    let (cx, cy) = (
        ART_PAD as usize + 20,
        (1.0 * ROW_H) as usize + ART_PAD as usize + 20,
    );
    let c = px(cx, cy);
    // The framebuffer is BGRA: a red pixel is high in channel 2 and low in channel 1.
    assert!(c[2] > 150 && c[1] < 120, "the red quadrant is here: {c:?}");
    // The header row above holds no cover pixel.
    assert_ne!(px(cx, 11), c);
    // Below the square the column is background again: no frame, no placeholder (D-021 §4.3).
    assert_eq!(
        px(cx, 125),
        [20, 20, 20, 255],
        "past the cover the column is empty"
    );
}

#[test]
fn art_is_requested_only_for_albums_on_screen_and_at_most_eight_a_load() {
    items(60);
    group_keys(1); // sixty albums of one track each
    fake::with(|h| {
        h.art_pending = true; // nothing finishes: every ask stays pending
        h.art_calls.clear();
    });
    let mut pl = Playlist::default();
    // A tall view holds well over eight albums of six rows each.
    let tall = Rect::new(0.0, 0.0, W, 40.0 * ROW_H * 6.0);
    pl.load(Some(tall));
    let first = art_calls();
    assert_eq!(first.len(), REQUESTS_PER_LOAD, "eight a load, no more");
    assert!(
        first.iter().all(|(item, _)| *item < 40),
        "only the albums the view shows: {first:?}"
    );
    assert!(first.iter().all(|(_, size)| *size == ART_SIZE as i32));
    // The next load asks for the albums after those, not again for the pending ones.
    pl.load(Some(tall));
    let all = art_calls();
    assert!(all.len() > first.len());
    let repeat = all[first.len()..]
        .iter()
        .filter(|c| first.contains(c))
        .count();
    assert_eq!(repeat, 0, "a pending album is not asked for twice");
    // A view with no groups asks for nothing.
    fake::with(|h| {
        h.pl_keys = None;
        h.art_calls.clear();
    });
    pl.load(Some(rect()));
    assert!(art_calls().is_empty());
}

#[test]
fn an_album_without_art_is_asked_for_once_and_then_forgotten() {
    items(3);
    group_keys(3);
    fake::with(|h| {
        h.art.clear(); // no picture for anyone
        h.art_calls.clear();
    });
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(art_calls().len(), 1, "one album, one request");
    pl.load(Some(rect())); // installs the "no art" answer
    pl.load(Some(rect()));
    pl.load(Some(rect()));
    assert_eq!(
        art_calls().len(),
        1,
        "known to have none: never asked again"
    );
}

#[test]
fn a_scale_change_asks_for_the_new_size() {
    items(3);
    group_keys(3);
    covers(1);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(art_calls()[0].1, ART_SIZE as i32);
    pl.set_scale(1.5);
    pl.load(Some(rect()));
    assert_eq!(
        art_calls().last().map(|c| c.1),
        Some((ART_SIZE * 1.5) as i32),
        "150%: the cover is asked for at 132 px"
    );
}

#[test]
fn a_cover_scrolled_above_the_list_is_cut_at_the_list_top() {
    // The list is not at the top of the bitmap, so a cover that spills upwards would land on
    // paint that is not the list's: nothing may be drawn there (D-021 §4.3).
    items(6);
    group_keys(3);
    covers(2);
    let mut pl = Playlist::default();
    let list = Rect::new(0.0, 100.0, W, 300.0);
    pl.load(Some(list));
    assert!(pl.load(Some(list)), "covers installed");
    // Scroll so album 1's header is above the list's top and its first track row is one pixel
    // inside it: the cover's square starts above the list.
    let m = pl.map().clone();
    let r = m.group_rows(1).start as f32 * ROW_H;
    pl.scroll_by((r) / ROW_H, list);
    pl.scroll_by(1.0, list);
    pl.load(Some(list));
    let mut bmp = Bitmap::new(W as u32, (H + 200.0) as u32);
    let mut gfx = Gfx::new();
    {
        let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
        pl.paint(&mut p, list, &crate::theme::Skin::classic());
    }
    // Above the list: untouched pixels (the bitmap starts zeroed).
    for y in 0..100 {
        for x in 0..W as usize {
            let o = (y * W as usize + x) * 4;
            assert_eq!(
                &bmp.pixels[o..o + 4],
                &[0, 0, 0, 0],
                "nothing is drawn above the list (row {y}, col {x})"
            );
        }
    }
    // And inside the list, the cover's column does hold cover pixels: it is cut, not hidden.
    let cover_px = (0..60).any(|y| {
        (0..ART_COL as usize).any(|x| {
            let o = ((100 + y) * W as usize + x) * 4;
            bmp.pixels[o + 2] > 150 && bmp.pixels[o + 1] < 120
        })
    });
    assert!(cover_px, "the visible part of the cover is drawn");
}

#[test]
fn a_view_too_narrow_for_both_drops_the_art_column_and_asks_for_nothing() {
    // The art column never takes room the five columns need: a narrow view keeps them and shows
    // no covers (D-021 §4.3).
    items(4);
    group_keys(4);
    covers(1);
    let mut pl = Playlist::default();
    let narrow = Rect::new(0.0, 0.0, ART_COL + columns_min() - 1.0, 300.0);
    pl.load(Some(narrow));
    pl.load(Some(narrow));
    assert!(
        art_calls().is_empty(),
        "no cover is asked for a column that is not drawn"
    );
    // And no pad rows either: they exist for the covers alone.
    assert_eq!(pl.rows(), 4 + 1, "four items and one header, no pads");
    let bg = [20u8, 20u8, 20u8, 255];
    let px = paint(&pl, narrow.w as u32, 300);
    let at = |x: usize, y: usize| px[(y * narrow.w as usize + x) * 4..][..4].to_vec();
    let rows = (1.0 * ROW_H) as usize + 1..(2.0 * ROW_H) as usize;
    assert!(
        rows.clone()
            .any(|y| (24..ART_COL as usize).any(|x| at(x, y) != bg)),
        "the title column starts where the art column would have been"
    );
    // A view with room for both draws the column and asks.
    let mut wide = Playlist::default();
    wide.load(Some(rect()));
    assert_eq!(art_calls().len(), 1);
}

// ---- the look's row and scrollbar styles (D-024) ----

fn paint_skin(pl: &Playlist, skin: &crate::theme::Skin) -> Vec<u8> {
    let _shadow = crate::theme::ShadowScale::borrow();
    let mut bmp = Bitmap::new(W as u32, H as u32);
    let mut gfx = Gfx::new();
    {
        let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
        pl.paint(&mut p, rect(), skin);
    }
    bmp.pixels.clone()
}

/// The colour at a pixel of a frame (stored BGRA).
fn rgb_at(px: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = (y * W as usize + x) * 4;
    [px[i + 2], px[i + 1], px[i]]
}

/// Five items, the third playing, loaded in the flat view (no art column, no scrollbar).
fn playing_third() -> Playlist {
    items(5);
    fake::with(|h| h.pl_playing = 2);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    pl
}

#[test]
fn the_bar_style_marks_the_playing_row_at_its_left_end_only() {
    use crate::theme::{Rows, Skin};
    let pl = playing_third();
    let mut skin = Skin::classic();
    let (y, other) = ((2.5 * ROW_H) as usize, (0.5 * ROW_H) as usize);
    let tint = paint_skin(&pl, &skin);
    assert_eq!(rgb_at(&tint, 1, y), skin.playing);
    skin.rows = Rows::Bar;
    let bar = paint_skin(&pl, &skin);
    assert_eq!(rgb_at(&bar, 1, y), skin.pal.accent, "the bar");
    assert_eq!(rgb_at(&bar, 6, y), skin.playing, "the tint beside it");
    assert_eq!(rgb_at(&bar, 1, other), rgb_at(&tint, 1, other));
}

#[test]
fn rounded_rows_draw_the_playing_row_as_a_box_inside_the_columns() {
    use crate::theme::{Rows, Skin};
    let pl = playing_third();
    let mut skin = Skin::classic();
    skin.rows = Rows::Rounded;
    let px = paint_skin(&pl, &skin);
    let y = (2.5 * ROW_H) as usize;
    assert_eq!(rgb_at(&px, 0, y), skin.pal.page, "its left end is clear");
    assert_eq!(
        rgb_at(&px, W as usize - 2, y),
        skin.pal.page,
        "and its right"
    );
    // Inside the box, left of the playing mark and the text.
    assert_eq!(rgb_at(&px, 4, y), skin.playing);
    // The corner is cut: the box's top-left pixel is not the full fill.
    let top = (2.0 * ROW_H) as usize + 1;
    assert_ne!(rgb_at(&px, 2, top), skin.playing);
}

#[test]
fn full_scrollbars_show_the_track_at_rest_and_thin_ones_do_not() {
    use crate::theme::{Scrollbars, Skin};
    items(500);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let mut skin = Skin::classic();
    // Beside the thin thumb, inside the wide one's track, below the thumb.
    let (x, y) = (W as usize - 9, H as usize - 10);
    let thin = paint_skin(&pl, &skin);
    assert_eq!(rgb_at(&thin, x, y), skin.pal.page);
    skin.scroll = Scrollbars::Full;
    let full = paint_skin(&pl, &skin);
    assert_ne!(rgb_at(&full, x, y), skin.pal.page);
}

/// The view painted over a zeroed `w` x `h` bitmap in `skin`, at 100%, as RGB rows.
fn paint_in(pl: &Playlist, list: Rect, w: u32, h: u32, skin: &crate::theme::Skin) -> Bitmap {
    let _shadow = crate::theme::ShadowScale::borrow();
    let mut bmp = Bitmap::new(w, h);
    let mut gfx = Gfx::new();
    {
        let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
        pl.paint(&mut p, list, skin);
    }
    bmp
}

fn bmp_rgb(b: &Bitmap, x: usize, y: usize) -> [u8; 3] {
    let o = (y * b.width as usize + x) * 4;
    [b.pixels[o + 2], b.pixels[o + 1], b.pixels[o]]
}

/// The classic skin with soft covers, `shadow` strong, on `pal`.
fn soft_skin(pal: Palette, shadow: f32) -> crate::theme::Skin {
    let mut s = crate::theme::Skin::classic();
    s.pal = pal;
    s.soft_covers = true;
    s.radius = 6.0;
    s.shadow = shadow;
    s
}

#[test]
fn a_soft_cover_has_round_corners_and_casts_a_shadow_below_it() {
    items(3);
    group_keys(3);
    covers(1);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert!(pl.load(Some(rect())), "the cover is installed");
    let classic = crate::theme::Skin::classic();
    let soft = soft_skin(classic.pal, 1.0);
    let flat = paint_in(&pl, rect(), W as u32, H as u32, &classic);
    let round = paint_in(&pl, rect(), W as u32, H as u32, &soft);
    let page = classic.pal.page;
    // The square: beside the first track row, 88 px from (6, 28).
    let (x0, y0) = (ART_PAD as usize, (ROW_H + ART_PAD) as usize);
    let (x1, y1) = (x0 + ART_SIZE as usize, y0 + ART_SIZE as usize);
    // Its corner pixel is the cover's when square, and page (under a shadow) when round.
    let red = |c: [u8; 3]| c[0] > 150 && c[1] < 120;
    assert!(red(bmp_rgb(&flat, x0, y0)), "{:?}", bmp_rgb(&flat, x0, y0));
    let corner = bmp_rgb(&round, x0, y0);
    assert!(
        corner[0] <= page[0] + 8,
        "outside the round corner: {corner:?}"
    );
    // Inside, away from the corners, the picture is the same.
    for (x, y) in [(x0 + 20, y0 + 20), (x0 + 44, y0 + 44), (x1 - 20, y1 - 20)] {
        assert_eq!(bmp_rgb(&round, x, y), bmp_rgb(&flat, x, y), "({x}, {y})");
    }
    // Below the square the page is darkened, most at the foot, fading away; the square flat
    // cover leaves it as it is.
    let cx = (x0 + x1) / 2;
    let at = |b: &Bitmap, d: usize| bmp_rgb(b, cx, y1 + d)[1];
    assert_eq!(at(&flat, 2), page[1]);
    assert!(at(&round, 1) < page[1], "{}", at(&round, 1));
    assert!(at(&round, 1) <= at(&round, 6) && at(&round, 6) <= at(&round, 14));
    assert_eq!(at(&round, 15), page[1], "past its reach");
}

#[test]
fn a_soft_covers_shadow_stays_in_the_art_column_and_its_albums_rows() {
    // Two albums in a list that does not start at the top of the bitmap: the shadow may not
    // reach the header rows, the tracks' columns or anything outside the list.
    items(12);
    group_keys(6);
    covers(12);
    let list = Rect::new(0.0, 100.0, W, 300.0);
    let mut pl = Playlist::default();
    pl.load(Some(list));
    assert!(pl.load(Some(list)), "covers installed");
    // Scrolled so the first album's cover is cut at the list's top.
    pl.scroll_by(2.0, list);
    pl.load(Some(list));
    let classic = crate::theme::Skin::classic();
    let flat = paint_in(&pl, list, W as u32, (H + 200.0) as u32, &classic);
    let round = paint_in(
        &pl,
        list,
        W as u32,
        (H + 200.0) as u32,
        &soft_skin(classic.pal, 1.0),
    );
    let m = pl.map().clone();
    let headers: Vec<usize> = (0..m.rows())
        .filter(|&r| matches!(m.row(r), Some(rows::Row::Header(_))))
        .collect();
    assert!(headers.len() >= 2, "{headers:?}");
    let mut differs = false;
    for y in 0..(H + 200.0) as usize {
        let in_list = (100..400).contains(&y);
        let row = ((y as f64 - f64::from(list.y) + pl.scroll) / f64::from(ROW_H)).floor();
        let on_header = in_list && row >= 0.0 && headers.contains(&(row as usize));
        for x in 0..W as usize {
            let (a, b) = (bmp_rgb(&flat, x, y), bmp_rgb(&round, x, y));
            if !in_list || on_header || x >= ART_COL as usize {
                assert_eq!(a, b, "({x}, {y}) in list {in_list} header {on_header}");
            } else if a != b {
                differs = true;
            }
        }
    }
    assert!(differs, "the covers are drawn soft");
}

#[test]
fn a_soft_covers_shadow_is_lighter_on_a_light_page() {
    items(3);
    group_keys(3);
    covers(1);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    pl.load(Some(rect()));
    let foot = |pal: Palette| {
        let b = paint_in(&pl, rect(), W as u32, H as u32, &soft_skin(pal, 1.0));
        let y = (ROW_H + ART_PAD + ART_SIZE) as usize + 1;
        let v = bmp_rgb(&b, ART_COL as usize / 2, y)[1] as f32;
        1.0 - v / pal.page[1] as f32
    };
    let dark = foot(crate::theme::palette());
    let light = foot(crate::theme::LIGHT_PALETTE);
    assert!(dark > 0.15, "{dark}");
    assert!(
        light > 0.3 * dark && light < 0.6 * dark,
        "{light} light, {dark} dark"
    );
}

/// The look's skin (the prototype's rows), dark and teal.
fn proto_skin() -> crate::theme::Skin {
    let s = crate::look::Look::default().skin(None, None);
    assert!(s.prototype);
    s
}

/// Five items with distinct cells (no artist, number "7", title "Morning songs", length "3:00"), the
/// third playing, the first selected and the fourth focused (not selected), flat.
fn styled_five() -> Playlist {
    items(5);
    fake::with(|h| {
        let n = 5;
        for (script, text) in SCRIPTS.iter().zip(["", "7", "Morning songs", "3:00"]) {
            h.pl_cols.insert(
                script.to_str().unwrap().to_string(),
                vec![text.to_string(); n],
            );
        }
        h.pl_playing = 2;
        h.pl_selected[0] = true;
        h.pl_focus = 3;
    });
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    pl
}

/// The span of text column `n` (0 artist/album, 1 number, 2 title, 3 duration) in the flat view.
fn text_span(n: usize) -> (usize, usize) {
    let spans = columns::spans(&COLUMNS, rect().x, rect().w);
    let texts: Vec<(f32, f32)> = COLUMNS
        .iter()
        .zip(&spans)
        .filter(|(c, _)| matches!(c.cell, columns::Cell::Text(_)))
        .map(|(_, s)| *s)
        .collect();
    let (x, w) = texts[n];
    (x as usize, (x + w) as usize)
}

/// Pixels of row `row` within `span` whose colour is near `c` (each channel within 24).
fn near(px: &[u8], row: usize, span: (usize, usize), c: [u8; 3]) -> usize {
    let (y0, y1) = (
        (row as f32 * ROW_H) as usize,
        ((row + 1) as f32 * ROW_H) as usize,
    );
    let mut n = 0;
    for y in y0..y1 {
        for x in span.0..span.1 {
            let p = rgb_at(px, x, y);
            if (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 24) {
                n += 1;
            }
        }
    }
    n
}

/// The rightmost column of row `row` within `span` that is at least half covered by text drawn
/// in `fg`: each pixel's share of the way from the row's own ground (its colour at x = 8, in the
/// empty playing column) to `fg`, so rows of different colours compare.
fn ink_end(px: &[u8], row: usize, span: (usize, usize), fg: [u8; 3]) -> usize {
    let (y0, y1) = (
        (row as f32 * ROW_H) as usize,
        ((row + 1) as f32 * ROW_H) as usize,
    );
    let ground = rgb_at(px, 8, (y0 + y1) / 2);
    let full: i32 = (0..3)
        .map(|i| (fg[i] as i32 - ground[i] as i32).abs())
        .sum();
    assert!(full > 30, "text and ground differ");
    (span.0..span.1)
        .filter(|&x| {
            (y0 + 2..y1 - 2).any(|y| {
                let p = rgb_at(px, x, y);
                let d: i32 = (0..3).map(|i| (p[i] as i32 - ground[i] as i32).abs()).sum();
                2 * d >= full
            })
        })
        .max()
        .expect("ink in the span")
}

#[test]
fn the_prototypes_rows_select_at_30_percent_and_draw_no_playing_triangle() {
    let pl = styled_five();
    let skin = proto_skin();
    let px = paint_skin(&pl, &skin);
    let sel = rgb_at(&px, 4, (0.5 * ROW_H) as usize);
    let want = mdshared_ui::gfx::mix(skin.pal.page, skin.pal.accent, 0.30);
    assert!(
        (0..3).all(|i| (sel[i] as i32 - want[i] as i32).abs() <= 1),
        "{sel:?} {want:?}"
    );
    // The playing column holds the tint only: no triangle.
    let y = (2.5 * ROW_H) as usize;
    for x in 4..22 {
        assert_eq!(rgb_at(&px, x, y), skin.playing, "at {x}");
    }
    // The classic skin keeps its 16% and its triangle.
    let classic = crate::theme::Skin::classic();
    let old = paint_skin(&pl, &classic);
    let want = mdshared_ui::gfx::mix(classic.pal.page, classic.pal.accent, 0.16);
    let got = rgb_at(&old, 4, (0.5 * ROW_H) as usize);
    assert!((0..3).all(|i| (got[i] as i32 - want[i] as i32).abs() <= 1));
    assert!((4..22).any(|x| rgb_at(&old, x, y) != classic.playing));
}

#[test]
fn the_prototypes_playing_row_has_its_number_and_title_in_the_accent_the_title_semibold() {
    let pl = styled_five();
    let skin = proto_skin();
    let px = paint_skin(&pl, &skin);
    let (number, title, length) = (text_span(1), text_span(2), text_span(3));
    // Row 2 plays, row 4 does not; both say "7", "Morning songs" and "3:00".
    assert!(
        near(&px, 2, number, skin.pal.accent) > 3,
        "the number in the accent"
    );
    assert!(
        near(&px, 2, title, skin.pal.accent) > 3,
        "the title in the accent"
    );
    // Text is smoothed with coloured fringes, so a stray pixel may come near any colour: the
    // playing row has many times the accent of one that does not play.
    let (on, off) = (
        near(&px, 2, title, skin.pal.accent),
        near(&px, 4, title, skin.pal.accent),
    );
    assert!(on > 8 * off.max(1), "not when it does not play: {on} {off}");
    // Numbers and lengths are muted elsewhere, the title in the text colour.
    assert!(near(&px, 4, number, skin.pal.muted) > 3);
    assert!(near(&px, 4, length, skin.pal.muted) > 3);
    assert_eq!(near(&px, 4, length, skin.pal.text), 0);
    assert!(near(&px, 4, title, skin.pal.text) > 3);
    // Semibold: the same word, left-aligned in the same column, ends further right.
    let (bold, regular) = (
        ink_end(&px, 2, title, skin.pal.accent),
        ink_end(&px, 4, title, skin.pal.text),
    );
    assert!(bold > regular, "{bold} {regular}");
}

#[test]
fn the_prototypes_focus_frame_is_softer_and_left_off_a_selected_row() {
    let skin = proto_skin();
    let pl = styled_five();
    let px = paint_skin(&pl, &skin);
    // Row 3 is focused, not selected: its top hairline at 55% over the page.
    let y = (3.0 * ROW_H) as usize + 1;
    let want = mdshared_ui::gfx::mix(skin.pal.page, skin.pal.accent, 0.55);
    let got = rgb_at(&px, 40, y);
    assert!(
        (0..3).all(|i| (got[i] as i32 - want[i] as i32).abs() <= 1),
        "{got:?} {want:?}"
    );
    // Focus moved onto the selected row 0: no frame there, only the selection.
    fake::with(|h| h.pl_focus = 0);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let px = paint_skin(&pl, &skin);
    let fill = rgb_at(&px, 40, (0.5 * ROW_H) as usize);
    assert_eq!(rgb_at(&px, 40, 1), fill, "no frame on a selected row");
}

// ---- pages of rows, and the playing row (D-050) ----

#[test]
fn a_page_lands_on_an_item_stepping_over_headers_and_pads() {
    // Albums of four items in a view with covers: a header, four items and a pad row each, so
    // rows 0..6, 6..12, 12..18 and 18..24 hold items 0..4, 4..8, 8..12 and 12..16.
    let map = RowMap::grouped(16, vec![0, 4, 8, 12], ART_ROWS).expect("the groups");
    assert_eq!(map.rows(), 24);
    assert_eq!(map.row(5), Some(Row::Pad(0)));
    assert_eq!(map.row(6), Some(Row::Header(1)));
    // A pad row looks down to the next album's first item and up to its own album's last one.
    assert_eq!(map.nearest_item(5, true), Some(4));
    assert_eq!(map.nearest_item(5, false), Some(3));
    // A header does the same: down to its own album, up to the one before.
    assert_eq!(map.nearest_item(6, true), Some(4));
    assert_eq!(map.nearest_item(6, false), Some(3));
    // The last pad row has nothing after it: the last item.
    assert_eq!(map.nearest_item(23, true), Some(15));
    assert_eq!(map.nearest_item(23, false), Some(15));
    // An item row is itself, whichever way the search looks.
    assert_eq!(map.nearest_item(7, true), Some(4));
    assert_eq!(map.nearest_item(7, false), Some(4));
    assert_eq!(map.nearest_item(9, true), Some(6));
    // Past the end there is nothing.
    assert_eq!(map.nearest_item(24, true), None);
    // A flat map: row r is item r, the last row included.
    let flat = RowMap::flat(4);
    assert_eq!(flat.page_item(0, 3, true), Some(3));
    assert_eq!(flat.page_item(3, 3, false), Some(0));
    assert_eq!(flat.page_item(4, 1, true), None, "no such item");
    // Nothing to land on: an empty map.
    assert_eq!(RowMap::flat(0).nearest_item(0, true), None);
}

#[test]
fn a_page_is_a_page_of_rows_not_of_items() {
    // Albums of ten in a view with covers: a header and ten items each, eleven rows a group.
    items(30);
    group_keys(10);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert_eq!(
        pl.rows(),
        33,
        "three headers, no pads (ten rows fill ART_ROWS)"
    );
    // Item 3 is row 4. Six rows down is row 10, an item of the same album: item 9.
    assert_eq!(pl.page_item(3, 6, true), Some(9));
    // Ten rows down is row 14: album 1's third item (its header is row 11), item 12.
    assert_eq!(pl.page_item(3, 10, true), Some(12), "row 14");
    // One row down from item 9 (row 10) is album 1's header (row 11): the item under it.
    assert_eq!(pl.page_item(9, 1, true), Some(10));
    // And one row up from item 10 (row 12) is that header again: the album's last item instead.
    assert_eq!(pl.page_item(10, 1, false), Some(9));
    // A page from the first item stops at the first item, and one from the last at the last.
    assert_eq!(pl.page_item(0, 40, false), Some(0));
    assert_eq!(pl.page_item(29, 40, true), Some(29));
    // A page longer than the rows there are lands on the last item, whatever its album's pads.
    assert_eq!(pl.page_item(0, 1_000, true), Some(29));
}

#[test]
fn a_new_track_s_row_follows_only_when_the_one_before_was_on_screen() {
    // A hundred items, the view forty rows tall: items 0 to 18 are whole on screen.
    items(100);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // Nothing was playing: no row of one was on screen, and nothing follows.
    assert!(!pl.was_playing_visible(rect()));
    assert!(!pl.reveal_playing(rect()));
    fake::with(|h| h.pl_playing = 3);
    pl.load(Some(rect()));
    assert!(!pl.was_playing_visible(rect()), "nothing played before it");
    // Item 3 played and its row is on screen; a new track at item 60 is not: the view follows it,
    // the least that brings the row whole.
    fake::with(|h| h.pl_playing = 60);
    pl.load(Some(rect()));
    assert!(pl.was_playing_visible(rect()), "3 was on screen");
    assert!(pl.reveal_playing(rect()));
    assert_eq!(
        pl.scroll(),
        f64::from(61.0 * ROW_H - rect().h),
        "the least scroll that brings it in"
    );
    assert!(pl.item_rect(rect(), 60).is_some(), "the row plays in view");
    // The user scrolls back to the top: item 60 is off screen when the next track starts, so the
    // row that played is one nobody was watching — the caller leaves the view alone then.
    pl.scroll_by(-1_000.0, rect());
    fake::with(|h| h.pl_playing = 61);
    pl.load(Some(rect()));
    assert!(!pl.was_playing_visible(rect()), "60 is off screen now");
    // A new track whose row is already whole asks for no scroll at all.
    fake::with(|h| h.pl_playing = 2);
    pl.load(Some(rect()));
    assert!(
        !pl.was_playing_visible(rect()),
        "61's row was not on screen either"
    );
    pl.reveal_playing(rect());
    assert_eq!(pl.scroll(), 0.0, "a row on screen keeps the view");
    // A stop between the two tracks does not lose the row that was playing: A, stop, B still
    // answers for A's row, which is the one the user was watching.
    let mut stop = Playlist::default();
    fake::with(|h| h.pl_playing = 3);
    stop.load(Some(rect()));
    assert!(!stop.was_playing_visible(rect()), "nothing played before 3");
    fake::with(|h| h.pl_playing = -1);
    stop.load(Some(rect()));
    assert!(stop.was_playing_visible(rect()), "a stop keeps 3's row");
    fake::with(|h| h.pl_playing = 60);
    stop.load(Some(rect()));
    assert!(
        stop.was_playing_visible(rect()),
        "and B tests it, not the stop"
    );
    assert!(stop.reveal_playing(rect()), "so B follows it");
}

#[test]
fn showing_the_playing_row_centres_it_only_when_it_was_off_screen() {
    items(100);
    let mut pl = Playlist::default();
    fake::with(|h| h.pl_playing = 2);
    pl.load(Some(rect()));
    assert!(!pl.show_playing(rect()), "a row on screen keeps the view");
    assert_eq!(pl.scroll(), 0.0);
    // Off the bottom: the row lands in the middle of the view, not at its edge.
    fake::with(|h| h.pl_playing = 40);
    pl.load(Some(rect()));
    assert!(pl.show_playing(rect()));
    assert_eq!(
        pl.scroll(),
        f64::from(40.0 * ROW_H - (rect().h - ROW_H) / 2.0),
        "centred"
    );
    assert!(pl.item_rect(rect(), 40).is_some());
    // Above the view: centred again.
    fake::with(|h| h.pl_playing = 1);
    pl.load(Some(rect()));
    assert!(pl.show_playing(rect()));
    assert_eq!(pl.scroll(), 0.0, "the first rows cannot be centred");
    // The rows the scroll brought in are read, so they are never drawn blank.
    let (first, shown) = visible_rows(rect(), pl.scroll());
    for row in first..first + shown {
        assert!(!pl.title(row).is_empty(), "row {row} is blank");
    }
}

// ---- blank groups, the grouping and the column header (D-058) ----

#[test]
fn a_blank_group_has_no_header_and_no_pads() {
    // Two streams, an album of two, then one untagged file: only the album has a header.
    let m = RowMap::with_blanks(5, vec![0, 2, 4], &[true, false, true], 3).expect("a valid map");
    assert_eq!(
        m.rows(),
        2 + 1 + 3 + 1,
        "streams, header and a padded album, the file"
    );
    assert_eq!(m.row(0), Some(Row::Item(0)));
    assert_eq!(m.row(1), Some(Row::Item(1)));
    assert_eq!(m.row(2), Some(Row::Header(1)));
    assert_eq!(m.row(3), Some(Row::Item(2)));
    assert_eq!(m.row(4), Some(Row::Item(3)));
    assert_eq!(m.row(5), Some(Row::Pad(1)));
    assert_eq!(m.row(6), Some(Row::Item(4)));
    assert_eq!(m.row(7), None);
    for i in 0..5 {
        assert_eq!(m.row(m.row_of(i)), Some(Row::Item(i)), "item {i}");
    }
    assert!(!m.is_start(0) && m.is_start(2) && !m.is_start(4));
    assert!(!m.is_headed(0) && m.is_headed(1) && !m.is_headed(2) && !m.is_headed(3));
    assert!(m.has_groups());
    // A missing flag is no blank; an extra one is ignored.
    assert_eq!(
        RowMap::with_blanks(5, vec![0, 2], &[false], 0),
        RowMap::grouped(5, vec![0, 2], 0)
    );
    assert_eq!(
        RowMap::with_blanks(5, vec![0, 2], &[false, false, true], 0),
        RowMap::grouped(5, vec![0, 2], 0)
    );
}

#[test]
fn a_playlist_of_blank_groups_is_the_flat_view() {
    let m = RowMap::with_blanks(8, vec![0], &[true], 5).expect("a valid map");
    assert_eq!(m, RowMap::flat(8));
    assert!(!m.has_groups(), "no cover column either");
}

#[test]
fn streams_load_with_no_header_band_and_ask_no_header_text() {
    items(6);
    fake::with(|h| {
        h.pl_keys = Some(
            ["", "", "Album", "Album", "", ""]
                .map(String::from)
                .to_vec(),
        )
    });
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    // Wide enough for covers: the album alone gets a header and pads to the cover's height.
    assert_eq!(
        pl.rows(),
        2 + 1 + ART_ROWS + 2,
        "one header, for the album alone"
    );
    assert_eq!(
        pl.row_kind_at(rect(), 10.0, 1.0),
        Some(Row::Item(0)),
        "the first row is the first stream, not an empty header"
    );
    assert_eq!(
        calls_of("pl_gtext"),
        ["pl_gtext 2"],
        "the album's text alone"
    );
}

#[test]
fn no_grouping_asks_for_no_groups_and_draws_flat() {
    items(6);
    group_keys(3);
    let mut pl = Playlist::default();
    assert!(pl.set_grouping(view::Grouping::None));
    assert!(!pl.set_grouping(view::Grouping::None), "no change");
    pl.load(Some(rect()));
    assert!(calls_of("pl_groups").is_empty());
    assert!(calls_of("pl_gtext").is_empty());
    assert_eq!(pl.rows(), 6);
}

#[test]
fn a_new_grouping_asks_for_its_own_key_and_drops_the_old_headers() {
    items(6);
    group_keys(3);
    let album = view::Grouping::Album.script().expect("a key");
    fake::with(|h| {
        h.pl_group_keys.insert(
            album.to_str().expect("ASCII").to_string(),
            ["A", "A", "A", "A", "B", "B"].map(String::from).to_vec(),
        )
    });
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let first = fake::with(|h| h.pl_group_script.clone());
    assert_eq!(
        first,
        view::Grouping::ArtistAlbum
            .script()
            .expect("a key")
            .to_str()
            .expect("ASCII")
    );
    assert_eq!(pl.head(3), "Album 1");
    assert!(pl.set_grouping(view::Grouping::Album));
    assert_eq!(pl.head(3), "", "the old header text is gone");
    pl.load(Some(rect()));
    assert_eq!(
        fake::with(|h| h.pl_group_script.clone()),
        album.to_str().expect("ASCII")
    );
    assert_eq!(pl.rows(), 2 * (1 + ART_ROWS), "two groups by album, padded");
    assert_eq!(
        pl.row_kind_at(rect(), 10.0, (1 + ART_ROWS) as f32 * ROW_H + 1.0),
        Some(Row::Header(1))
    );
}

#[test]
fn every_grouping_but_none_has_a_key_and_no_part_formats_a_question_mark() {
    // Every preset's key, and the subgroup's where it has two levels (D-190). `Custom` has no
    // script of its own: its scripts are the owner's (D-191).
    let mut scripts = Vec::new();
    for g in view::Grouping::ALL {
        let Some(s) = g.script() else {
            assert!(
                matches!(g, view::Grouping::None | view::Grouping::Custom),
                "{g:?}"
            );
            assert!(g.sub_script().is_none(), "{g:?}");
            continue;
        };
        scripts.push((g, s));
        scripts.extend(g.sub_script().map(|s| (g, s)));
    }
    assert!(
        scripts.len() > view::Grouping::ALL.len() - 2,
        "two presets have a second level"
    );
    for (g, s) in scripts {
        let s = s.to_str().expect("ASCII");
        // foobar2000 reads `//` as the start of a comment: a `file://` or `://` in a script cut it
        // off and every key formatted empty (seen in the testbed, D-059).
        assert!(!unquoted(s).contains("//"), "{g:?}: {s}");
        // Every field sits in brackets or under an $if: nothing bare to answer `?` when missing.
        let mut depth = 0i32;
        let mut cond = 0i32;
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'[' => depth += 1,
                b']' => depth -= 1,
                b'$' if s[i..].starts_with("$if(") => cond += 1,
                b'%' => {
                    let end = s[i + 1..].find('%').expect("a closed field") + i + 1;
                    assert!(depth > 0 || cond > 0, "{g:?}: a bare field in {s}");
                    i = end;
                }
                _ => {}
            }
            i += 1;
        }
    }
}

#[test]
fn the_track_number_column_shows_nothing_without_a_track_number() {
    assert_eq!(SCRIPTS[1], columns::TRACK);
    let t = columns::TRACK.to_str().expect("ASCII");
    assert!(t.starts_with("$if(%tracknumber%,"), "{t}");
    // Every column but the playing mark sorts, and by a script of its own.
    for c in COLUMNS {
        assert_eq!(
            c.sort.is_some(),
            matches!(c.cell, columns::Cell::Text(_)),
            "{}",
            c.name
        );
    }
}

#[test]
fn the_view_text_keeps_the_grouping_and_what_it_does_not_know() {
    use view::{Grouping, View};
    let mut v = View::default();
    assert_eq!(
        v.grouping,
        Grouping::ArtistAlbum,
        "today's grouping is the default"
    );
    for g in Grouping::ALL {
        v.grouping = g;
        assert_eq!(View::parse(&v.to_text()).grouping, g);
    }
    let v = View::parse("mdplay-view 1\ngroup album\ncolumns 3 1 2\n");
    assert_eq!(v.grouping, Grouping::Album);
    assert!(v.to_text().contains("columns 3 1 2"), "{}", v.to_text());
    // Anything it cannot read is the default.
    for bad in [
        "",
        "mdplay-view 1\ngroup sideways\n",
        "mdplay-look 1\ngroup album\n",
        "garbage",
    ] {
        assert_eq!(View::parse(bad).grouping, Grouping::ArtistAlbum, "{bad:?}");
    }
    let long = format!("mdplay-view 1\ngroup album\n{}", "x".repeat(view::MAX_TEXT));
    assert_eq!(View::parse(&long).grouping, Grouping::ArtistAlbum);
}

#[test]
fn the_column_header_takes_the_top_when_there_is_room_and_its_columns_sit_over_the_cells() {
    let (head, rows) = split_head(Rect::new(10.0, 20.0, 400.0, 300.0));
    assert_eq!(head, Some(Rect::new(10.0, 20.0, 400.0, HEAD_H)));
    assert_eq!(rows, Rect::new(10.0, 20.0 + HEAD_H, 400.0, 300.0 - HEAD_H));
    // Too short for a header and a row: all rows.
    let short = Rect::new(0.0, 0.0, 400.0, HEAD_H + ROW_H - 1.0);
    assert_eq!(split_head(short), (None, short));
    items(3);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let spans = columns::spans(&COLUMNS, rect().x, rect().w);
    for (k, &(sx, sw)) in spans.iter().enumerate() {
        assert_eq!(pl.head_column_at(rect(), sx + sw / 2.0), Some(k));
    }
    assert_eq!(pl.head_column_at(rect(), rect().right() + 1.0), None);
}

#[test]
fn the_sorted_column_draws_its_arrow_and_only_while_it_is_sorted() {
    items(3);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    let draw = |pl: &Playlist| {
        let mut bmp = Bitmap::new(W as u32, HEAD_H as u32 + 30);
        let mut gfx = Gfx::new();
        {
            let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
            let head = Rect::new(0.0, 0.0, W, HEAD_H);
            let list = Rect::new(0.0, HEAD_H, W, 30.0);
            pl.paint_head(&mut p, head, list, &crate::theme::Skin::classic(), None);
        }
        bmp.pixels
    };
    let plain = draw(&pl);
    assert!(pl.set_sorted(Some((4, false))));
    let up = draw(&pl);
    assert!(pl.set_sorted(Some((4, true))));
    let down = draw(&pl);
    assert!(plain != up && up != down && plain != down);
    assert!(pl.set_sorted(None));
    assert_eq!(draw(&pl), plain);
}

/// `s` with its quoted parts ('...') taken out: what foobar2000 reads as script, not text.
fn unquoted(s: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    for c in s.chars() {
        if c == '\'' {
            quoted = !quoted;
        } else if !quoted {
            out.push(c);
        }
    }
    out
}

#[test]
fn no_column_script_holds_an_unquoted_comment_mark() {
    // foobar2000 starts a comment at `//` (D-059); a literal `//`, as Default UI's own Title / track
    // artist column has it, is quoted: `'//'`.
    let mut scripts: Vec<&std::ffi::CStr> = SCRIPTS.to_vec();
    scripts.extend(COLUMNS.iter().filter_map(|c| c.sort));
    scripts.extend(COLUMNS.iter().filter_map(|c| match c.cell {
        columns::Cell::Text(t) => Some(t),
        columns::Cell::Playing => None,
    }));
    scripts.extend(FIND_SCRIPTS);
    for s in scripts {
        let s = s.to_str().expect("ASCII");
        assert!(!unquoted(s).contains("//"), "{s}");
    }
    assert_eq!(unquoted("a'//'b"), "ab");
}

#[test]
fn a_changed_grouping_still_building_draws_flat_not_the_old_headers() {
    items(6);
    group_keys(3);
    let mut pl = Playlist::default();
    pl.load(Some(rect()));
    assert!(pl.rows() > 6, "grouped by the default");
    // The new key's groups are being built on the worker.
    fake::with(|h| h.pl_groups_pending = true);
    assert!(pl.set_grouping(view::Grouping::Album));
    pl.load(Some(rect()));
    assert_eq!(pl.rows(), 6, "flat until they arrive");
    assert!(pl.groups_pending());
    // An info-only change can change the runs even when the grouping script stays the same.
    fake::with(|h| h.pl_groups_pending = false);
    pl.groups_changed();
    pl.load(Some(rect()));
    assert!(pl.rows() > 6, "the new groups");
    fake::with(|h| h.pl_groups_pending = true);
    pl.invalidate();
    pl.load(Some(rect()));
    assert_eq!(pl.rows(), 6, "the metadata rebuild also shows flat tracks");
    assert!(pl.groups_pending());
    fake::with(|h| h.pl_groups_pending = false);
    pl.groups_changed();
    pl.load(Some(rect()));
    assert!(pl.rows() > 6, "the rebuilt headers are back");
}

#[test]
fn lock_reordering_is_kept_in_the_view_text_only_when_on() {
    let v = view::View::parse("");
    assert!(!v.reorder_locked);
    let plain = v.to_text();
    assert!(!plain.contains("playlists-order"), "{plain}");
    let mut on = v.clone();
    on.reorder_locked = true;
    let text = on.to_text();
    let back = view::View::parse(&text);
    assert!(back.reorder_locked);
    assert_eq!(back.to_text(), text);
    // Off again: the text is as it was before, byte for byte.
    let mut off = back.clone();
    off.reorder_locked = false;
    assert_eq!(off.to_text(), plain);
}

#[test]
fn the_single_tab_choice_is_saved_only_when_it_is_not_the_default_and_read_back() {
    use view::View;
    let mut v = View::default();
    assert!(
        v.hide_single_tab,
        "D-037's strip, hidden over one playlist, is the default"
    );
    assert!(!v.to_text().contains("single-tab"), "{}", v.to_text());
    v.hide_single_tab = false;
    assert!(v.to_text().contains("single-tab show"), "{}", v.to_text());
    assert!(!View::parse(&v.to_text()).hide_single_tab);
    for other in ["hide", "sideways", ""] {
        let t = format!("mdplay-view 1\ngroup album\nsingle-tab {other}\n");
        assert!(View::parse(&t).hide_single_tab, "{other:?}");
    }
}

#[test]
fn an_unknown_single_tab_value_is_kept_as_it_came_until_the_choice_is_made_here() {
    use view::View;
    let t = "mdplay-view 1\ngroup album\nsingle-tab sideways\n";
    let mut v = View::parse(t);
    assert!(v.hide_single_tab, "read as the default meanwhile");
    assert!(
        v.to_text().contains("single-tab sideways"),
        "written back as it came: {}",
        v.to_text()
    );
    // Chosen here: the choice replaces it.
    v.set_hide_single_tab(false);
    assert!(v.to_text().contains("single-tab show"), "{}", v.to_text());
    v.set_hide_single_tab(true);
    assert!(!v.to_text().contains("single-tab"), "{}", v.to_text());
}
