//! Tests of the two levels of groups (D-190) and the owner's own grouping scripts (D-191): the
//! row map of groups and subgroups, the cover unit and its pads, the view's saved text, and the
//! playlist over the fake host asking, formatting and keying its covers by the right scripts.

use super::rows::{RUN_BLANK, RUN_SUB_BLANK, RUN_SUB_ONLY, Row, RowMap, Shape};
use super::view::{self, Custom, Grouping, View};
use super::*;
use crate::host::fake;

const TWO: Shape = Shape {
    two: true,
    art_sub: false,
    lone_hidden: false,
};
const TWO_ART_SUB: Shape = Shape {
    two: true,
    art_sub: true,
    lone_hidden: false,
};
const DISCS: Shape = Shape {
    two: true,
    art_sub: false,
    lone_hidden: true,
};

fn rect() -> Rect {
    Rect::new(0.0, 0.0, 400.0, 400.0)
}

fn rows_of(map: &RowMap) -> Vec<Row> {
    (0..map.rows()).filter_map(|r| map.row(r)).collect()
}

#[test]
fn two_levels_put_a_subgroup_header_under_the_group_header() {
    // An artist with two albums (items 0-1, 2), then another artist with one album (3-4).
    let map = RowMap::leveled(5, vec![0, 2, 3], &[0, RUN_SUB_ONLY, 0], TWO, 0).expect("a map");
    assert_eq!(
        rows_of(&map),
        [
            Row::Header(0),
            Row::Sub(0),
            Row::Item(0),
            Row::Item(1),
            Row::Sub(1),
            Row::Item(2),
            Row::Header(2),
            Row::Sub(2),
            Row::Item(3),
            Row::Item(4),
        ]
    );
    assert_eq!(map.rows(), 10);
    for (item, row) in [(0, 2), (1, 3), (2, 5), (3, 8), (4, 9)] {
        assert_eq!(map.row_of(item), row, "item {item}");
        assert_eq!(map.row(row), Some(Row::Item(item)));
    }
    // Both headers are right above a group's first item, one above a later subgroup's.
    assert_eq!(map.heads_above(0), 2);
    assert_eq!(map.heads_above(2), 1);
    assert_eq!(map.heads_above(1), 0);
    assert!(map.is_header(0) && map.is_header(1) && map.is_header(4) && !map.is_header(2));
    // A group's header stands for the whole group, a subgroup's for the subgroup.
    assert_eq!(map.header_items(Row::Header(0)), Some((0, 3)));
    assert_eq!(map.header_items(Row::Sub(0)), Some((0, 2)));
    assert_eq!(map.header_items(Row::Sub(1)), Some((2, 1)));
    assert_eq!(map.header_items(Row::Header(2)), Some((3, 2)));
    assert_eq!(map.header_items(Row::Item(0)), None);
    // The keys step over both header rows.
    assert_eq!(map.nearest_item(0, true), Some(0));
    assert_eq!(map.nearest_item(7, false), Some(2));
    assert_eq!(map.page_item(1, 2, true), Some(2));
}

#[test]
fn an_empty_key_of_either_level_has_no_header_of_that_level() {
    // Streams (both empty), an artist's loose tracks (no album), then an album of theirs.
    let flags = [
        RUN_BLANK | RUN_SUB_BLANK,
        RUN_SUB_BLANK,
        RUN_SUB_ONLY,
        RUN_BLANK,
    ];
    let map = RowMap::leveled(8, vec![0, 2, 4, 6], &flags, TWO, 0).expect("a map");
    assert_eq!(
        rows_of(&map),
        [
            Row::Item(0),
            Row::Item(1),
            Row::Header(1),
            Row::Item(2),
            Row::Item(3),
            Row::Sub(2),
            Row::Item(4),
            Row::Item(5),
            Row::Sub(3),
            Row::Item(6),
            Row::Item(7),
        ]
    );
    // Nothing of either level anywhere is the flat list, with no cover column.
    let flat = RowMap::leveled(4, vec![0, 2], &[RUN_BLANK | RUN_SUB_BLANK; 2], TWO, 5);
    assert_eq!(flat, Some(RowMap::flat(4)));
    assert!(!flat.expect("a map").has_groups());
}

#[test]
fn one_level_reads_only_the_blank_bit() {
    // The bits a subgroup script would set mean nothing without one: every run is a group.
    let flags = [0, RUN_SUB_ONLY, RUN_BLANK | RUN_SUB_ONLY, RUN_SUB_BLANK];
    let one = RowMap::leveled(8, vec![0, 2, 4, 6], &flags, Shape::default(), 3).expect("a map");
    let old = RowMap::with_blanks(8, vec![0, 2, 4, 6], &[false, false, true, false], 3);
    assert_eq!(Some(one), old);
}

#[test]
fn a_group_with_one_subgroup_shows_no_subgroup_header_when_asked() {
    // An album on one disc, then one on two.
    let starts = vec![0, 3, 5];
    let flags = [0, 0, RUN_SUB_ONLY];
    let map = RowMap::leveled(7, starts.clone(), &flags, DISCS, 0).expect("a map");
    assert_eq!(
        rows_of(&map),
        [
            Row::Header(0),
            Row::Item(0),
            Row::Item(1),
            Row::Item(2),
            Row::Header(1),
            Row::Sub(1),
            Row::Item(3),
            Row::Item(4),
            Row::Sub(2),
            Row::Item(5),
            Row::Item(6),
        ]
    );
    assert!(!map.has_sub(0) && map.has_sub(1) && map.has_sub(2));
    // Without the rule the lone disc has its header too.
    let all = RowMap::leveled(7, starts, &flags, TWO, 0).expect("a map");
    assert_eq!(all.row(1), Some(Row::Sub(0)));
    assert_eq!(all.rows(), map.rows() + 1);
}

#[test]
fn the_cover_follows_the_group_and_its_pads_come_after_its_last_subgroup() {
    // An album of two discs of one track each, then an album of six tracks; covers need 5 rows.
    let map = RowMap::leveled(8, vec![0, 1, 2], &[0, RUN_SUB_ONLY, 0], DISCS, 5).expect("a map");
    assert_eq!(
        rows_of(&map),
        [
            Row::Header(0),
            Row::Sub(0),
            Row::Item(0),
            Row::Sub(1),
            Row::Item(1),
            // Two headers and two tracks under the album's header: one pad makes five.
            Row::Pad(1),
            Row::Header(2),
            Row::Item(2),
            Row::Item(3),
            Row::Item(4),
            Row::Item(5),
            Row::Item(6),
            Row::Item(7),
        ]
    );
    // One cover for the album, beside its discs' headers and tracks, under its own header.
    assert_eq!(map.unit_of(0), 0);
    assert_eq!(map.unit_of(1), 0);
    assert_eq!(map.unit_of(2), 2);
    assert_eq!(map.unit_end(0), 2);
    assert_eq!(map.cover_start(0), Some(0));
    assert_eq!(map.cover_start(1), None, "a disc has no cover of its own");
    assert_eq!(map.cover_rows(0), 1..6);
    assert_eq!(map.cover_rows(2), 7..13);
    assert!(map.sub_beside_cover());
}

#[test]
fn the_cover_follows_the_subgroup_when_the_subgroup_is_the_album() {
    // An artist with an album of one track and one of two, then an artist with loose tracks.
    let flags = [0, RUN_SUB_ONLY, RUN_SUB_BLANK];
    let map = RowMap::leveled(5, vec![0, 1, 3], &flags, TWO_ART_SUB, 3).expect("a map");
    assert_eq!(
        rows_of(&map),
        [
            Row::Header(0),
            Row::Sub(0),
            Row::Item(0),
            Row::Pad(0),
            Row::Pad(0),
            Row::Sub(1),
            Row::Item(1),
            Row::Item(2),
            Row::Pad(1),
            // No album: a header for the artist, no cover and so no pads.
            Row::Header(2),
            Row::Item(3),
            Row::Item(4),
        ]
    );
    assert_eq!(map.unit_of(1), 1, "each album is its own cover unit");
    assert_eq!(
        map.cover_rows(0),
        2..5,
        "under the album's header, not the artist's"
    );
    assert_eq!(map.cover_rows(1), 6..9);
    assert_eq!(map.cover_start(2), None);
    assert!(!map.sub_beside_cover());
}

#[test]
fn the_presets_of_two_levels_ask_with_both_scripts() {
    let spec = Grouping::ArtistThenAlbum.spec().expect("a spec");
    let ask = spec.ask.to_str().expect("UTF-8");
    let (top, sub) = ask.split_once(view::GROUP_SEP).expect("two scripts");
    assert_eq!(top, "[%album artist%]");
    assert_eq!(
        sub,
        Grouping::ArtistThenAlbum
            .sub_script()
            .unwrap()
            .to_str()
            .unwrap()
    );
    assert!(spec.shape.two && spec.shape.art_sub && !spec.shape.lone_hidden);
    assert!(spec.cover_keyed(), "an album's name alone is no cover key");

    let spec = Grouping::AlbumDisc.spec().expect("a spec");
    assert_eq!(spec.key.as_c_str(), Grouping::ArtistAlbum.script().unwrap());
    assert!(spec.shape.two && !spec.shape.art_sub && spec.shape.lone_hidden);
    assert!(
        !spec.cover_keyed(),
        "the album's header text is its key, as before"
    );

    // One level is as it was: the key alone, no separator.
    let spec = Grouping::Album.spec().expect("a spec");
    assert_eq!(spec.ask.as_c_str(), Grouping::Album.script().unwrap());
    assert_eq!(spec.shape, Shape::default());
    assert!(spec.sub.is_none() && !spec.cover_keyed());
    assert!(Grouping::None.spec().is_none() && Grouping::Custom.spec().is_none());
}

#[test]
fn the_view_text_keeps_the_custom_scripts_and_reads_an_old_text_as_before() {
    // A view that never had a custom script writes what it wrote before.
    assert_eq!(
        View::default().to_text(),
        "mdplay-view 1\ngroup artist-album\n"
    );
    let old = View::parse("mdplay-view 1\ngroup date\n");
    assert_eq!(old.grouping, Grouping::Date);
    assert_eq!(old.custom, Custom::default());

    let mut v = View::default();
    v.set_grouping(Grouping::Custom);
    assert!(v.custom.set(0, "%genre%"));
    assert!(v.custom.set(1, "Genre: %genre% (100% yours)"));
    assert!(v.custom.set(2, "[%album%]"));
    assert!(!v.custom.set(2, "  [%album%] "), "the same once cleaned");
    assert!(!v.custom.set(9, "x"), "no such script");
    let text = v.to_text();
    let back = View::parse(&text);
    assert_eq!(back, v, "{text}");
    assert_eq!(back.grouping, Grouping::Custom);
    assert_eq!(back.custom.head, "Genre: %genre% (100% yours)");
    // The scripts stay while a preset is in use.
    let mut v = back;
    v.set_grouping(Grouping::Album);
    assert_eq!(View::parse(&v.to_text()).custom.key, "%genre%");
    // Four scripts of the longest size, all `%`, still fit the text that is read back.
    let mut v = View::default();
    for k in 0..4 {
        assert!(v.custom.set(k, &"%".repeat(view::SCRIPT_MAX)));
    }
    assert_eq!(v.custom.key.len(), view::SCRIPT_MAX);
    let text = v.to_text();
    assert!(text.len() <= view::MAX_TEXT, "{}", text.len());
    assert_eq!(View::parse(&text).custom, v.custom);
}

#[test]
fn a_script_is_cleaned_and_an_oversized_edit_is_rejected_whole() {
    assert_eq!(view::clean_script(" a\nb\u{1f}c\t "), "abc");
    let exact = "é".repeat(view::SCRIPT_MAX / 2);
    let mut custom = Custom::default();
    assert!(custom.set(0, &exact));
    assert!(!custom.set(0, &format!("a{exact}")));
    assert_eq!(custom.key, exact);
}

#[test]
fn the_custom_scripts_make_a_spec_and_the_cover_follows_the_level_that_names_the_album() {
    let mut c = Custom::default();
    assert!(c.spec().is_none(), "no key, no groups");
    c.set(0, "%genre%");
    let spec = c.spec().expect("a spec");
    assert_eq!(spec.ask.to_str(), Ok("%genre%"));
    assert_eq!(spec.head, spec.key, "an empty header script shows the key");
    assert_eq!(spec.shape, Shape::default());
    assert!(!spec.cover_keyed());
    // A header of its own: the cover is kept by the key, not by what the header shows.
    c.set(1, "Genre");
    let spec = c.spec().expect("a spec");
    assert_eq!(spec.head.to_str(), Ok("Genre"));
    assert!(spec.cover_keyed());
    // A subgroup that names the album takes the cover.
    c.set(2, "[%ALBUM%]");
    let spec = c.spec().expect("a spec");
    assert_eq!(spec.ask.to_str(), Ok("%genre%\u{1f}[%ALBUM%]"));
    assert!(spec.shape.two && spec.shape.art_sub);
    let (key, head) = spec.sub.as_ref().expect("a subgroup");
    assert_eq!(key, head);
    // Unless the group names it already: then the subgroup is a part of the album.
    c.set(0, "%album artist% - %album%");
    c.set(2, "%album% disc %discnumber%");
    c.set(3, "Disc %discnumber%");
    let spec = c.spec().expect("a spec");
    assert!(spec.shape.two && !spec.shape.art_sub && !spec.shape.lone_hidden);
    assert_eq!(
        spec.sub.as_ref().unwrap().1.to_str(),
        Ok("Disc %discnumber%")
    );
}

#[test]
fn custom_starts_from_the_grouping_in_use_until_the_owner_has_typed_one() {
    let mut v = View::default();
    v.set_grouping(Grouping::AlbumDisc);
    let seed = v.custom_seed();
    assert_eq!(
        seed.key,
        Grouping::ArtistAlbum.script().unwrap().to_str().unwrap()
    );
    assert_eq!(
        seed.sub_key,
        Grouping::AlbumDisc.sub_script().unwrap().to_str().unwrap()
    );
    assert!(seed.head.is_empty() && seed.sub_head.is_empty());
    v.custom.set(0, "%genre%");
    assert_eq!(v.custom_seed(), v.custom, "what was typed is kept");
}

// ---- the playlist over the fake host ----

/// Two artists: Ann with "Hits" (2 tracks) and "Live" (1), Bob with "Hits" (2). Keys for the
/// artist-then-album preset's two scripts.
fn two_artists() {
    let spec = Grouping::ArtistThenAlbum.spec().expect("a spec");
    let n = 5;
    fake::with(|h| {
        h.pl = (1..=n).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; n];
        h.pl_focus = -1;
        h.pl_playing = -1;
        h.pl_keys = None;
        h.pl_group_keys.insert(
            spec.key.to_str().unwrap().to_string(),
            ["Ann", "Ann", "Ann", "Bob", "Bob"]
                .map(String::from)
                .to_vec(),
        );
        h.pl_group_keys.insert(
            spec.sub.as_ref().unwrap().0.to_str().unwrap().to_string(),
            ["Hits", "Hits", "Live", "Hits", "Hits"]
                .map(String::from)
                .to_vec(),
        );
        h.calls.clear();
    });
}

fn kinds(pl: &Playlist, n: usize) -> Vec<Row> {
    (0..n)
        .filter_map(|r| pl.row_kind_at(rect(), 150.0, r as f32 * ROW_H + 1.0))
        .collect()
}

#[test]
fn artist_then_album_asks_both_scripts_and_draws_both_headers() {
    two_artists();
    let mut pl = Playlist::default();
    pl.set_art_side(0.0);
    assert!(pl.set_grouping(Grouping::ArtistThenAlbum));
    pl.load(Some(rect()));
    let spec = Grouping::ArtistThenAlbum.spec().expect("a spec");
    assert_eq!(
        fake::with(|h| h.pl_group_script.clone()),
        spec.ask.to_str().unwrap(),
        "one ask, both scripts"
    );
    assert_eq!(
        kinds(&pl, 11),
        [
            Row::Header(0),
            Row::Sub(0),
            Row::Item(0),
            Row::Item(1),
            Row::Sub(1),
            Row::Item(2),
            Row::Header(2),
            Row::Sub(2),
            Row::Item(3),
            Row::Item(4),
        ]
    );
    assert_eq!((pl.head(0), pl.head(3)), ("Ann", "Bob"));
    assert_eq!(
        (pl.sub_head(0), pl.sub_head(2), pl.sub_head(3)),
        ("Hits", "Live", "Hits")
    );
    // A press on the artist's header means every track of the artist, on an album's its album.
    assert_eq!(pl.header_at(rect(), 150.0, 1.0), Some((0, 3)));
    assert_eq!(pl.header_at(rect(), 150.0, ROW_H + 1.0), Some((0, 2)));
    assert_eq!(pl.header_at(rect(), 150.0, 4.0 * ROW_H + 1.0), Some((2, 1)));
    assert_eq!(pl.header_at(rect(), 150.0, 2.0 * ROW_H + 1.0), None);
    assert_eq!(
        pl.row_at(rect(), 150.0, ROW_H + 1.0),
        None,
        "a subheader is no item"
    );
    // A drop on a subgroup's header lands before its first item.
    assert_eq!(
        pl.insert_at(rect(), 4.0 * ROW_H + 1.0),
        Some(Insert { to: 2, line: 4 })
    );
}

#[test]
fn the_same_album_name_under_two_artists_is_two_covers() {
    two_artists();
    let mut pl = Playlist::default();
    assert!(pl.set_grouping(Grouping::ArtistThenAlbum));
    pl.load(Some(Rect::new(0.0, 0.0, 900.0, 600.0)));
    // A cover is asked per album, each under a key of the artist and the album together.
    let asked: Vec<i32> = fake::with(|h| h.art_calls.iter().map(|(i, _, _)| *i).collect());
    assert_eq!(asked, [0, 2, 3], "Ann's Hits, Ann's Live, Bob's Hits");
    let a = pl.cover_key(0).to_string();
    let b = pl.cover_key(3).to_string();
    assert_eq!(a, "Ann\u{1f}Hits");
    assert_eq!(b, "Bob\u{1f}Hits");
    assert_eq!(pl.cover_key(2), "Ann\u{1f}Live");
    // Each album is padded to its cover under its own header.
    let rows = pl.rows();
    assert_eq!(rows, 2 + 3 * (1 + ART_ROWS));
}

#[test]
fn a_disc_header_shows_only_inside_an_album_of_several_discs() {
    let spec = Grouping::AlbumDisc.spec().expect("a spec");
    fake::with(|h| {
        h.pl = (1..=6).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 6];
        h.pl_focus = -1;
        h.pl_playing = -1;
        h.pl_keys = None;
        h.pl_group_keys.insert(
            spec.key.to_str().unwrap().to_string(),
            ["One", "One", "Two", "Two", "Two", "Two"]
                .map(String::from)
                .to_vec(),
        );
        h.pl_group_keys.insert(
            spec.sub.as_ref().unwrap().0.to_str().unwrap().to_string(),
            ["Disc 1", "Disc 1", "Disc 1", "Disc 1", "Disc 2", "Disc 2"]
                .map(String::from)
                .to_vec(),
        );
        h.calls.clear();
    });
    let mut pl = Playlist::default();
    pl.set_art_side(0.0);
    assert!(pl.set_grouping(Grouping::AlbumDisc));
    pl.load(Some(rect()));
    assert_eq!(
        kinds(&pl, 12),
        [
            Row::Header(0),
            Row::Item(0),
            Row::Item(1),
            Row::Header(1),
            Row::Sub(1),
            Row::Item(2),
            Row::Item(3),
            Row::Sub(2),
            Row::Item(4),
            Row::Item(5),
        ]
    );
    assert_eq!((pl.sub_head(2), pl.sub_head(4)), ("Disc 1", "Disc 2"));
    assert_eq!(
        pl.sub_head(0),
        "",
        "the one-disc album's disc is not even formatted"
    );
    // The focus on a disc's first track brings its header in with it; on an album's, both.
    let small = Rect::new(0.0, 0.0, 400.0, 3.0 * ROW_H);
    pl.load(Some(small));
    pl.scroll_by(7.0, small);
    assert_eq!(pl.scroll(), 7.0 * f64::from(ROW_H));
    fake::with(|h| h.pl_focus = 2);
    pl.load(Some(small));
    pl.reveal(small);
    assert_eq!(
        pl.scroll(),
        3.0 * f64::from(ROW_H),
        "the album's and the disc's header above item 2"
    );
}

#[test]
fn a_header_script_of_the_owners_shows_in_the_header_and_the_cover_keeps_the_key() {
    fake::with(|h| {
        h.pl = (1..=4).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 4];
        h.pl_focus = -1;
        h.pl_playing = -1;
        h.pl_keys = None;
        h.pl_group_keys.insert(
            "%genre%".into(),
            ["Folk", "Folk", "Jazz", "Jazz"].map(String::from).to_vec(),
        );
        h.pl_group_keys.insert(
            "Genre".into(),
            ["Genre", "Genre", "Genre", "Genre"]
                .map(String::from)
                .to_vec(),
        );
        h.calls.clear();
    });
    let mut c = Custom::default();
    c.set(0, "%genre%");
    c.set(1, "Genre");
    let mut pl = Playlist::default();
    assert!(pl.set_group_spec(Grouping::Custom, c.spec()));
    assert!(!pl.set_group_spec(Grouping::Custom, c.spec()), "no change");
    pl.load(Some(Rect::new(0.0, 0.0, 900.0, 600.0)));
    assert_eq!(fake::with(|h| h.pl_group_script.clone()), "%genre%");
    assert_eq!(
        (pl.head(0), pl.head(2)),
        ("Genre", "Genre"),
        "what the owner asked to see"
    );
    assert_eq!(
        (pl.cover_key(0), pl.cover_key(2)),
        ("Folk", "Jazz"),
        "two covers, not one"
    );
    // Another script: the old headers are gone and the groups are asked for by it.
    c.set(0, "%date%");
    assert!(pl.set_group_spec(Grouping::Custom, c.spec()));
    assert_eq!(pl.head(0), "");
    assert_eq!(pl.cover_key(0), "");
    // Custom with no key is the flat list, and asks nothing.
    fake::with(|h| h.calls.clear());
    assert!(pl.set_group_spec(Grouping::Custom, Custom::default().spec()));
    pl.load(Some(rect()));
    assert_eq!(pl.rows(), 4);
    assert!(!fake::with(|h| h
        .calls
        .iter()
        .any(|c| c.starts_with("pl_groups"))));
}

#[test]
fn folding_an_artist_keeps_its_albums_own_folds_when_reopened() {
    two_artists();
    let mut pl = Playlist::default();
    pl.set_art_side(0.0);
    pl.set_grouping(Grouping::ArtistThenAlbum);
    pl.load(Some(rect()));
    assert!(pl.toggle_header(Row::Sub(0)));
    assert!(pl.toggle_header(Row::Header(0)));
    assert_eq!(
        kinds(&pl, 5),
        [
            Row::Header(0),
            Row::Header(2),
            Row::Sub(2),
            Row::Item(3),
            Row::Item(4)
        ]
    );
    assert_eq!(pl.header_range(Row::Header(0)), Some((0, 3)));
    assert!(pl.item_rect(rect(), 1).is_none());
    assert!(pl.toggle_header(Row::Header(0)));
    assert_eq!(
        kinds(&pl, 4),
        [Row::Header(0), Row::Sub(0), Row::Sub(1), Row::Item(2)]
    );
    assert!(pl.toggle_header(Row::Sub(0)));
    assert_eq!(
        kinds(&pl, 4),
        [Row::Header(0), Row::Sub(0), Row::Item(0), Row::Item(1)]
    );
}

#[test]
fn folding_skips_the_hidden_items_between_visible_selection_ranges() {
    const TOTAL: usize = 100_000;
    fake::with(|h| {
        h.pl = vec![String::from("Song"); TOTAL];
        h.pl_selected = vec![false; TOTAL];
        h.pl_selected[TOTAL - 1] = true;
        h.pl_focus = -1;
        h.pl_playing = -1;
        h.pl_keys = Some(
            (0..TOTAL)
                .map(|i| match i {
                    0 => "First".to_owned(),
                    i if i == TOTAL - 1 => "Last".to_owned(),
                    _ => "Folded".to_owned(),
                })
                .collect(),
        );
        h.calls.clear();
    });
    let mut pl = Playlist::default();
    pl.set_art_side(0.0);
    let r = Rect::new(0.0, 0.0, 500.0, 5.0 * ROW_H);
    pl.load(Some(r));
    assert!(pl.toggle_header(Row::Header(1)));
    pl.text.clear();
    fake::with(|h| h.calls.clear());
    pl.load(Some(r));
    assert_eq!(pl.rows(), 5);
    assert_eq!(pl.text.len(), 2);
    assert!(pl.is_selected(TOTAL - 1));
    assert_eq!(pl.known_any_selected(1, TOTAL - 2), None);
    assert_eq!(pl.page_item(0, 1, true), Some(1));
    assert_eq!(pl.page_item(1, 1, true), Some(TOTAL - 1));
    let calls = fake::with(|h| h.calls.clone());
    assert!(!calls.iter().any(|c| c.starts_with("pl_groups")));
    let mut bmp = mdshared_text::Bitmap::new(500, 110);
    let mut gfx = mdshared_ui::gfx::Gfx::new();
    pl.paint(
        &mut Painter::new(&mut bmp, &mut gfx, 1.0),
        r,
        &crate::look::Look::default().skin(None, None),
    );
    assert_eq!(
        fake::with(|h| h.calls.clone()),
        calls,
        "paint only reads cached text"
    );
}

#[test]
fn a_focus_reveal_leaves_folds_closed_and_show_now_playing_opens_both_ancestors() {
    two_artists();
    let mut pl = Playlist::default();
    pl.set_art_side(0.0);
    pl.set_grouping(Grouping::ArtistThenAlbum);
    pl.load(Some(rect()));
    assert!(pl.toggle_header(Row::Sub(0)));
    assert!(pl.toggle_header(Row::Header(0)));
    assert!(!pl.fold_focused(rect(), false));
    pl.mark_selected(1);
    pl.reveal(rect());
    assert!(pl.item_rect(rect(), 1).is_none());
    fake::with(|h| h.pl_playing = 1);
    pl.load(Some(rect()));
    assert!(pl.show_playing(rect()));
    assert!(pl.item_rect(rect(), 1).is_some());
}

#[test]
fn folds_survive_geometry_and_label_changes_and_clear_on_item_changes() {
    two_artists();
    let mut v = View::default();
    v.set_grouping(Grouping::ArtistThenAlbum);
    v.custom = v.custom_seed();
    v.set_grouping(Grouping::Custom);
    let mut pl = Playlist::default();
    pl.set_group_spec(v.grouping, v.spec());
    pl.load(Some(rect()));
    assert!(pl.toggle_header(Row::Header(0)));
    pl.set_art_side(0.0);
    pl.load(Some(rect()));
    assert!(pl.map.collapsed(Row::Header(0)));
    v.custom.set(1, "Label");
    assert!(pl.set_group_spec(v.grouping, v.spec()));
    fake::with(|h| h.calls.clear());
    pl.load(Some(rect()));
    assert!(pl.map.collapsed(Row::Header(0)));
    assert!(!fake::with(|h| h
        .calls
        .iter()
        .any(|c| c.starts_with("pl_groups"))));
    pl.discard_group_map();
    pl.invalidate();
    pl.load(Some(rect()));
    assert!(!pl.map.collapsed(Row::Header(0)));
}
