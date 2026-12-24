//! Tests of the column header in the window (D-058): sorting by a click, the arrow, a locked
//! playlist, the header's menu and the grouping chosen from it and from the layout menu.

use super::*;
use crate::host::fake;
use crate::playlist::columns::COLUMNS;
use crate::playlist::view::Grouping;

/// A 1100x700 app over a flat playlist of `n` items whose titles sort in the reverse order of
/// the items ("Title 9" first ... "Title 0" last with ten).
fn titled_app(n: usize) -> App {
    fake::reset();
    fake::with(|h| {
        h.pl = (0..n).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; n];
        let title = COLUMNS[3].sort.expect("sorts").to_str().expect("ASCII");
        h.pl_cols.insert(
            title.to_string(),
            (0..n).map(|i| format!("Title {}", n - 1 - i)).collect(),
        );
    });
    App::new(1.0, 1100, 700)
}

/// The middle of column `k`'s header.
fn head_point(a: &App, k: usize) -> (f32, f32) {
    let head = a.playlist_head_rect().expect("the header shows");
    let list = a.playlist_rect().expect("rows");
    let mut x = head.x;
    while a.playlist.head_column_at(list, x) != Some(k) {
        x += 1.0;
        assert!(x < head.right(), "column {k} has a header");
    }
    let start = x;
    while a.playlist.head_column_at(list, x) == Some(k) {
        x += 1.0;
    }
    ((start + x) / 2.0, head.cy())
}

fn click(a: &mut App, (x, y): (f32, f32)) {
    a.mouse_move(x as i32, y as i32, false);
    a.mouse_down(x as i32, y as i32);
    a.mouse_up(x as i32, y as i32);
}

fn queued(a: &App) -> Vec<String> {
    a.pending.iter().map(|x| format!("{x:?}")).collect()
}

#[test]
fn losing_keyboard_focus_cancels_a_column_reorder() {
    let mut a = titled_app(10);
    let (x, y) = head_point(&a, 3);
    let (target, _) = head_point(&a, 1);
    let (x, y, target) = (x as i32, y as i32, target as i32 - 8);
    a.mouse_down(x, y);
    a.mouse_move(target, y, true);
    assert!(a.head_drag_marker().is_some());
    a.text_focus_lost();
    assert!(a.head_drag_marker().is_none());
    a.mouse_up(target, y);
    assert!(fake::with(|h| h.columns.is_empty()));
    assert!(queued(&a).is_empty());
}

#[test]
fn resizing_the_window_cancels_a_held_column_divider() {
    let mut a = titled_app(10);
    let (x, w) = a.playlist.spans(a.playlist_rect().unwrap())[2];
    let y = a.playlist_head_rect().unwrap().cy() as i32;
    let edge = (x + w) as i32;
    a.mouse_down(edge, y);
    a.mouse_move(edge + 32, y, true);
    assert!(a.head_drag_marker().is_some());
    a.resize(1100, 690, 1.0);
    assert!(a.head_drag_marker().is_none());
    a.mouse_up(edge + 32, y);
    assert!(fake::with(|h| h.columns.is_empty()));
    assert!(queued(&a).is_empty());
}

#[test]
fn dragging_a_divider_saves_its_width_on_release_and_reloads_it() {
    let mut a = titled_app(10);
    let list = a.playlist_rect().unwrap();
    let (left, width) = a.playlist.spans(list)[2];
    let edge = (left + width) as i32;
    let y = a.playlist_head_rect().unwrap().cy() as i32;
    a.mouse_move(edge, y, false);
    assert_eq!(a.cursor(), Cursor::SizeWe);
    a.mouse_down(edge, y);
    a.mouse_move(edge + 37, y, true);
    assert!(fake::with(|h| h.columns.is_empty()));
    assert_eq!(a.head_drag_marker(), Some(left + width + 37.0));
    a.mouse_up(edge + 37, y);
    assert!(queued(&a).is_empty(), "divider release must never sort");
    assert_eq!(a.playlist.spans(list)[2].1, width + 37.0);
    let reopened = App::new(1.0, 1100, 700);
    assert_eq!(reopened.playlist.spans(list)[2].1, width + 37.0);
}

#[test]
fn moving_a_title_saves_the_order_and_the_sort_arrow_follows_its_id() {
    let mut a = titled_app(10);
    a.playlist.set_sorted(Some((3, false)));
    let (x, y) = head_point(&a, 3);
    let (target, _) = head_point(&a, 1);
    a.mouse_down(x as i32, y as i32);
    a.mouse_move(target as i32 - 2, y as i32, true);
    assert!(a.head_drag_marker().is_some());
    assert!(fake::with(|h| h.columns.is_empty()));
    a.mouse_up(target as i32 - 2, y as i32);
    let ids = ["playing", "title", "artist-album", "track", "duration"];
    assert_eq!(
        a.playlist
            .columns()
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ids
    );
    assert_eq!(a.playlist.sorted(), Some((1, false)));
    assert!(queued(&a).is_empty());
    let mut reopened = App::new(1.0, 1100, 700);
    assert_eq!(
        reopened
            .playlist
            .columns()
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ids
    );
    let title = head_point(&reopened, 1);
    click(&mut reopened, title);
    reopened.apply_actions();
    assert_eq!(fake::with(|h| h.pl[0].clone()), "Item 9");
}

#[test]
fn escaping_a_resize_and_losing_a_reorder_press_leave_the_columns_alone() {
    let mut a = titled_app(10);
    let list = a.playlist_rect().unwrap();
    let spans = a.playlist.spans(list);
    let edge = (spans[2].0 + spans[2].1) as i32;
    let y = a.playlist_head_rect().unwrap().cy() as i32;
    a.mouse_down(edge, y);
    a.mouse_move(edge + 40, y, true);
    assert!(a.key_down(0x1b, Mods::NONE));
    a.mouse_up(edge + 40, y);
    assert!(a.head_drag_marker().is_none());
    assert_eq!(a.playlist.spans(list), spans);
    let (x, _) = head_point(&a, 3);
    a.mouse_down(x as i32, y);
    let dest = spans[1].0 as i32 + 10;
    a.mouse_move(dest, y, true);
    a.cancel_drag();
    a.mouse_up(dest, y);
    assert!(a.head_drag_marker().is_none());
    assert_eq!(a.playlist.columns()[3].id, "title");
    assert!(fake::with(|h| h.columns.is_empty()));
    assert!(queued(&a).is_empty());
}

#[test]
fn a_reorder_released_off_the_header_never_saves_or_sorts() {
    let mut a = titled_app(10);
    let (x, y) = head_point(&a, 3);
    let (target, _) = head_point(&a, 1);
    a.mouse_down(x as i32, y as i32);
    a.mouse_move(target as i32 - 2, y as i32, true);
    assert!(a.head_drag_marker().is_some());
    a.mouse_up(target as i32, y as i32 + 40);
    assert!(fake::with(|h| h.columns.is_empty()));
    assert!(queued(&a).is_empty());
}

#[test]
fn a_click_on_a_header_sorts_by_its_column_and_a_second_click_descending() {
    let mut a = titled_app(10);
    let t = head_point(&a, 3);
    click(&mut a, t);
    assert_eq!(queued(&a), ["PlSort(3, false)"], "ascending first");
    a.apply_actions();
    assert_eq!(a.playlist.sorted(), Some((3, false)));
    assert_eq!(
        fake::with(|h| h.pl.first().cloned()),
        Some("Item 9".into()),
        "foobar2000's order: Title 0 first"
    );
    click(&mut a, t);
    assert_eq!(queued(&a), ["PlSort(3, true)"], "then descending");
    a.apply_actions();
    assert_eq!(a.playlist.sorted(), Some((3, true)));
    assert_eq!(fake::with(|h| h.pl.first().cloned()), Some("Item 0".into()));
    // A third click goes back to ascending.
    click(&mut a, t);
    assert_eq!(queued(&a), ["PlSort(3, false)"]);
    // The sort is foobar2000's own call, with the column's sort script.
    a.apply_actions();
    let sorts: Vec<String> = fake::with(|h| h.calls.clone())
        .into_iter()
        .filter(|c| c.starts_with("pl_sort "))
        .collect();
    assert_eq!(sorts.len(), 3);
    assert!(
        sorts[1].ends_with(" 1") && sorts[2].ends_with(" 0"),
        "{sorts:?}"
    );
}

#[test]
fn a_header_press_selects_no_row_and_one_released_elsewhere_sorts_nothing() {
    let mut a = titled_app(10);
    let (x, y) = head_point(&a, 3);
    let (x2, _) = head_point(&a, 1);
    a.mouse_down(x as i32, y as i32);
    assert!(a.pending.is_empty(), "no row is pressed");
    a.mouse_up(x2 as i32, y as i32);
    assert!(a.pending.is_empty(), "released on another column");
    // The playing mark's column does not sort.
    let p = head_point(&a, 0);
    click(&mut a, p);
    assert!(a.pending.is_empty());
}

#[test]
fn the_arrow_stays_through_the_sorts_own_event_and_goes_with_the_next_change() {
    let mut a = titled_app(10);
    let t = head_point(&a, 3);
    click(&mut a, t);
    a.apply_actions();
    assert_eq!(a.playlist.sorted(), Some((3, false)));
    // A tag write moves no item: the arrow stays.
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    assert_eq!(a.playlist.sorted(), Some((3, false)));
    // Items added, removed, moved, another playlist: it goes.
    a.dirty = false;
    a.event(host::EV_PLAYLIST, 0.0);
    assert_eq!(a.playlist.sorted(), None);
    assert!(a.dirty);
}

#[test]
fn a_locked_playlist_is_not_sorted_and_the_status_bar_says_so_until_the_next_press() {
    let mut a = titled_app(10);
    // The status bar's own segments (D-074): the playlist's totals on the right.
    fake::with(|h| h.status_lengths = Some(vec![60.0; 10]));
    a.event(host::EV_PLAYLIST, 0.0);
    let before = (a.status_text().to_string(), a.status_right(true));
    assert!(!before.1.is_empty(), "segments shown");
    fake::with(|h| h.pl_sort_answer = Some(-1));
    let t = head_point(&a, 3);
    click(&mut a, t);
    a.apply_actions();
    assert_eq!(a.playlist.sorted(), None, "no arrow");
    assert_eq!(fake::with(|h| h.pl.first().cloned()), Some("Item 0".into()));
    // The note takes the whole bar: the segments step aside while it shows.
    assert_eq!(a.status_text(), plhead::LOCKED_NOTE);
    assert_eq!(a.status_right(true), "");
    // The next press anywhere takes the note away, and the segments come back.
    let r = a.playlist_rect().expect("rows");
    a.mouse_down(r.cx() as i32, r.cy() as i32);
    a.mouse_up(r.cx() as i32, r.cy() as i32);
    a.pending.clear();
    assert_eq!((a.status_text().to_string(), a.status_right(true)), before);
    // Nothing to sort and a failure leave no note and no arrow.
    for code in [0, -2] {
        fake::with(|h| h.pl_sort_answer = Some(code));
        click(&mut a, t);
        a.apply_actions();
        assert_eq!(a.playlist.sorted(), None);
        assert_eq!((a.status_text().to_string(), a.status_right(true)), before);
    }
}

#[test]
fn the_headers_menu_sorts_either_way_and_chooses_the_grouping_which_is_saved() {
    let mut a = titled_app(10);
    let (x, y) = head_point(&a, 4);
    a.right_down(x as i32, y as i32);
    a.right_up(x as i32, y as i32, false);
    assert!(
        a.pending.is_empty(),
        "the header's own menu, not foobar2000's"
    );
    assert_eq!(a.head_menu, Some(Some(4)));
    assert_eq!(a.menu_key(), Some(MenuKey::Head(a.head_menu_gen)));
    a.choose_context(2);
    assert_eq!(queued(&a), ["PlSort(4, true)"]);
    a.pending.clear();
    assert!(a.ctx.is_none() && a.head_menu.is_none());
    // Group by, Album.
    a.right_down(x as i32, y as i32);
    a.right_up(x as i32, y as i32, false);
    let k = Grouping::ALL
        .iter()
        .position(|g| *g == Grouping::Album)
        .expect("a preset") as u32;
    a.choose_context(plhead::CMD_GROUP + k);
    assert_eq!(a.playlist.grouping(), Grouping::Album);
    let saved = fake::with(|h| h.view.clone());
    assert_eq!(
        crate::playlist::view::View::parse(&saved).grouping,
        Grouping::Album
    );
    assert_eq!(
        fake::with(|h| h.pl_group_script.clone()),
        Grouping::Album
            .script()
            .expect("a key")
            .to_str()
            .expect("ASCII"),
        "the rows were grouped by the new key at once"
    );
}

#[test]
fn the_headers_menu_names_its_column_and_checks_the_grouping_in_use() {
    let mut a = titled_app(10);
    let (x, y) = head_point(&a, 1);
    a.right_down(x as i32, y as i32);
    a.right_up(x as i32, y as i32, false);
    assert_eq!(a.head_menu, Some(Some(1)));
    let level = a.head_menu_level(Some(1));
    let labels: Vec<&str> = level.nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Sort by Artist/album",
            "Sort by Artist/album, descending",
            "Group by",
            "Edit columns…"
        ]
    );
    let crate::ctxmenu::Entry::Sub(group) = &level.nodes[2].kind else {
        panic!("a submenu");
    };
    let checked: Vec<&str> = group
        .nodes
        .iter()
        .filter(|n| n.checked)
        .map(|n| n.label.as_str())
        .collect();
    assert_eq!(checked, ["Artist / album"]);
    // A selection change leaves the header's menu open: it acts on no selection.
    a.event(host::EV_SELECTION, 0.0);
    assert!(a.head_menu.is_some());
}

#[test]
fn the_layout_menu_chooses_the_playlists_grouping_and_records_no_layout_step() {
    let mut a = titled_app(10);
    a.enter_edit();
    let k = Grouping::ALL
        .iter()
        .position(|g| *g == Grouping::None)
        .expect("a preset") as u32;
    a.edit_command(playlist::ELEMENT, edit::CMD_GROUP + k);
    assert_eq!(a.playlist.grouping(), Grouping::None);
    assert!(!a.history.can_undo(), "the grouping is not the layout's");
    let other = a.build_edit_menu("album-art");
    assert!(!other.nodes.iter().any(|n| n.label == "Group by"));
}

#[test]
fn the_grouping_chosen_comes_back_after_a_restart_and_the_first_load_uses_it() {
    fake::reset();
    let mut v = crate::playlist::view::View::default();
    v.grouping = Grouping::Date;
    let text = v.to_text();
    fake::with(|h| {
        h.view = text;
        h.pl = (0..5).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 5];
        h.pl_keys = Some(vec!["k".into(); 5]);
    });
    let a = App::new(1.0, 1100, 700);
    assert_eq!(a.playlist.grouping(), Grouping::Date);
    let asked = fake::with(|h| h.calls.clone())
        .into_iter()
        .filter(|c| c.starts_with("pl_groups"))
        .count();
    assert!(asked > 0);
    assert_eq!(
        fake::with(|h| h.pl_group_script.clone()),
        Grouping::Date
            .script()
            .expect("a key")
            .to_str()
            .expect("ASCII"),
        "never the default's key first"
    );
}

#[test]
fn a_lost_capture_lets_go_of_a_header_press() {
    let mut a = titled_app(10);
    let (x, y) = head_point(&a, 3);
    a.mouse_down(x as i32, y as i32);
    assert_eq!(a.head_press, Some(3));
    a.cancel_drag();
    assert_eq!(a.head_press, None);
    a.mouse_up(x as i32, y as i32);
    assert!(a.pending.is_empty(), "the release after it sorts nothing");
}

#[test]
fn a_sort_delivers_what_was_latched_before_it_and_what_came_inside_it_before_the_answer() {
    let log = std::cell::RefCell::new(Vec::new());
    let answer = plhead::run_sort(
        COLUMNS[3].sort,
        true,
        || log.borrow_mut().push("deliver".to_string()),
        |s, d| {
            log.borrow_mut()
                .push(format!("sort {} {d}", s.to_str().expect("ASCII")));
            host::Sorted::Done
        },
    );
    assert_eq!(answer, host::Sorted::Done);
    let title = COLUMNS[3].sort.expect("sorts").to_str().expect("ASCII");
    assert_eq!(
        log.into_inner(),
        [
            "deliver".to_string(),
            format!("sort {title} true"),
            "deliver".to_string()
        ]
    );
    // A column with no sort script asks foobar2000 nothing.
    let asked = std::cell::Cell::new(false);
    let answer = plhead::run_sort(
        COLUMNS[0].sort,
        false,
        || {},
        |_, _| {
            asked.set(true);
            host::Sorted::Done
        },
    );
    assert_eq!(answer, host::Sorted::Failed);
    assert!(!asked.get());
}

#[test]
fn the_sorts_own_event_latched_inside_it_does_not_take_the_arrow_away() {
    // As win.rs runs it: the reorder's event comes inside the sort and is held (latched) until
    // `run_sort` delivers it; `sort_done` sets the arrow after; whatever is held is delivered
    // again on the next turn, which must find nothing of the sort's left to deliver.
    let mut a = titled_app(10);
    let held = std::cell::Cell::new(false);
    let answer = plhead::run_sort(
        a.sort_script(3).as_deref(),
        false,
        || {
            if held.take() {
                a.event(host::EV_PLAYLIST, 0.0);
            }
        },
        |s, d| {
            let r = host::pl_sort(s, d);
            held.set(true);
            r
        },
    );
    a.sort_done(3, false, answer);
    if held.take() {
        a.event(host::EV_PLAYLIST, 0.0);
    }
    assert_eq!(a.playlist.sorted(), Some((3, false)));
}

#[test]
fn a_stored_view_text_longer_than_the_limit_is_not_read_cut() {
    // A valid start, then more than the limit: read cut at the limit it would parse as Album.
    let long = format!(
        "mdplay-view 1\ngroup album\nnote {}\n",
        "x".repeat(crate::playlist::view::MAX_TEXT)
    );
    fake::reset();
    fake::with(|h| h.view = long);
    let a = App::new(1.0, 1100, 700);
    assert_eq!(
        a.playlist.grouping(),
        Grouping::ArtistAlbum,
        "refused whole"
    );
}

#[test]
fn an_unknown_grouping_is_written_back_until_one_is_chosen_here() {
    fake::reset();
    fake::with(|h| h.view = "mdplay-view 1\ngroup by-mood\n".into());
    let mut a = App::new(1.0, 1100, 700);
    assert_eq!(a.playlist.grouping(), Grouping::ArtistAlbum);
    assert!(
        a.view.to_text().contains("group by-mood"),
        "{}",
        a.view.to_text()
    );
    a.set_grouping(Grouping::Album);
    let saved = fake::with(|h| h.view.clone());
    assert!(
        saved.contains("group album") && !saved.contains("by-mood"),
        "{saved}"
    );
}

#[test]
fn rating_clicks_target_only_the_row_and_keep_the_selection() {
    let mut a = titled_app(6);
    fake::with(|h| {
        h.extensions = 1;
        h.pl_selected[3] = true;
        h.pl_cols.insert("[%rating%]".into(), vec!["3".into(); 6]);
        h.calls.clear();
    });
    a.columns.get_mut("rating").unwrap().shown = true;
    a.playlist.set_columns(a.columns.shown());
    a.reload_playlist();
    let list = a.playlist_rect().unwrap();
    let (sx, sw) = a.playlist.spans(list)[5];
    let y = a.playlist.item_rect(list, 1).unwrap().cy();
    assert_eq!(
        fake::with(|h| h
            .calls
            .iter()
            .filter(|s| s.as_str() == "pl_row 1 5")
            .count()),
        1
    );
    for i in 1..=5 {
        let x = sx + (i as f32 - 0.5) * sw / 5.;
        click(&mut a, (x, y));
        a.double_click(x as i32, y as i32);
        a.apply_actions();
        assert!(fake::with(|h| h.calls.contains(&format!(
            "track command 1 {}",
            if i == 3 { 0 } else { i }
        ))));
    }
    a.mouse_down((sx + 1.) as i32, y as i32);
    a.cancel_drag();
    a.mouse_up((sx + 1.) as i32, y as i32);
    a.apply_actions();
    fake::with(|h| {
        assert_eq!(
            h.calls
                .iter()
                .filter(|s| s.starts_with("track command"))
                .count(),
            5
        );
        assert!(h.pl_selected[3] && !h.pl_selected[1]);
        assert!(!h.calls.iter().any(|s| s.starts_with("pl_play ")));
        h.extensions = 0;
    });
    assert!(!host::track_command(1, 3));
}
