//! Tests of type-to-find in the playlist view (D-035).

use super::*;
use crate::host::fake;

const ALBUM: &str = "[%album artist%][ - %album%]";
const TITLE: &str = "%title%[ '//' %track artist%]";
const TRACK: &str = "[%discnumber%.]%tracknumber%";

/// A playlist of `rows` items, each (artist/album, title); track numbers 1 up.
fn songs(rows: &[(&str, &str)]) {
    fake::with(|h| {
        let n = rows.len();
        h.pl = rows.iter().map(|(a, t)| format!("{a} {t}")).collect();
        h.pl_selected = vec![false; n];
        h.pl_focus = -1;
        h.pl_playing = -1;
        h.pl_cols
            .insert(ALBUM.into(), rows.iter().map(|r| r.0.into()).collect());
        h.pl_cols
            .insert(TITLE.into(), rows.iter().map(|r| r.1.into()).collect());
        h.pl_cols
            .insert(TRACK.into(), (1..=n).map(|i| i.to_string()).collect());
    });
}

/// An app over `rows`, the playlist clicked on its first row so the list keys go to it.
fn find_app(rows: &[(&str, &str)]) -> App {
    fake::reset();
    fake::fake_main_menus();
    songs(rows);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let r = a.playlist_rect().expect("a playlist");
    let (x, y) = ((r.x + 40.0) as i32, (r.y + playlist::ROW_H / 2.0) as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.apply_actions();
    assert_eq!(a.playlist.focus(), Some(0));
    a
}

/// Types `text`, a letter at a time, 100 ms apart, running what each queues.
fn type_in(a: &mut App, text: &str) -> Vec<bool> {
    text.chars()
        .map(|c| {
            a.moving.clock.advance_ms(100);
            let used = a.find_char(c);
            a.apply_actions();
            used
        })
        .collect()
}

const ROWS: [(&str, &str); 8] = [
    ("Adele - 21", "Rolling in the Deep"),
    ("Beirut - Gulag Orkestar", "Postcards from Italy"),
    ("Low - Double Negative", "Quorum"),
    ("Low - Double Negative", "Dancing and Blood"),
    ("Lorde - Melodrama", "Green Light"),
    ("  björk - Post", "Army of Me"),
    ("Björk - Homogenic", "Jóga"),
    ("Grouper - Ruins", "Labyrinth"),
];

#[test]
fn a_letter_moves_the_focus_to_the_next_item_that_starts_with_it_and_selects_it() {
    let mut a = find_app(&ROWS);
    assert_eq!(type_in(&mut a, "l"), [true]);
    assert_eq!(a.playlist.focus(), Some(2));
    assert!(a.playlist.is_selected(2) && !a.playlist.is_selected(0));
    // foobar2000 was told: one item, focused.
    assert_eq!(fake::with(|h| h.pl_focus), 2);
}

#[test]
fn more_letters_narrow_it_and_keep_the_focus_while_it_still_matches() {
    let mut a = find_app(&ROWS);
    type_in(&mut a, "lo");
    assert_eq!(a.playlist.focus(), Some(2), "Low still matches");
    type_in(&mut a, "r");
    assert_eq!(a.playlist.focus(), Some(4), "lor: Lorde");
}

#[test]
fn the_same_letter_again_steps_through_its_matches_and_round_to_the_first() {
    let mut a = find_app(&ROWS);
    let seen: Vec<_> = (0..5)
        .map(|_| {
            type_in(&mut a, "l");
            a.playlist.focus()
        })
        .collect();
    // Low, Low, Lorde, Grouper's title "Labyrinth", then round past the end to Low again.
    assert_eq!(seen, [Some(2), Some(3), Some(4), Some(7), Some(2)]);
}

#[test]
fn a_pause_of_a_second_starts_a_new_search() {
    let mut a = find_app(&ROWS);
    type_in(&mut a, "lo");
    assert_eq!(a.playlist.focus(), Some(2));
    a.moving.clock.advance_ms(1000);
    // A second exactly is still inside: "lor" goes on to Lorde (alone, "r" would be Rolling).
    assert!(a.find_char('r'));
    a.apply_actions();
    assert_eq!(a.playlist.focus(), Some(4));
    a.moving.clock.advance_ms(1001);
    // Past it: "g" alone, from the item after the focus: Grouper.
    assert!(a.find_char('g'));
    a.apply_actions();
    assert_eq!(a.playlist.focus(), Some(7));
}

#[test]
fn the_title_matches_and_case_and_leading_spaces_do_not_matter() {
    let mut a = find_app(&ROWS);
    type_in(&mut a, "QUO");
    assert_eq!(a.playlist.focus(), Some(2), "the title, any case");
    a.moving.clock.advance_ms(2000);
    type_in(&mut a, "bjö");
    assert_eq!(
        a.playlist.focus(),
        Some(5),
        "leading spaces skipped, ö in lower case"
    );
    a.moving.clock.advance_ms(2000);
    type_in(&mut a, "j");
    assert_eq!(a.playlist.focus(), Some(6), "Jóga");
}

#[test]
fn the_track_number_column_is_not_matched() {
    let mut a = find_app(&ROWS);
    // "5" is item 4's track number, and nothing's artist/album or title.
    assert_eq!(type_in(&mut a, "5"), [true]);
    assert_eq!(a.playlist.focus(), Some(0), "the focus stays");
}

#[test]
fn turkish_i_and_a_final_sigma_fold_on_both_sides() {
    let mut a = find_app(&[
        ("Adele - 21", "Hello"),
        ("Imagine Dragons - Evolve", "Believer"),
        ("İlhan Erşahin", "Istanbul"),
        ("ıssız adam", "x"),
        ("Οσμή", "Ψ"),
    ]);
    // A Turkish Q layout's Shift+i types İ: it finds Imagine Dragons, then steps as one letter.
    type_in(&mut a, "İ");
    assert_eq!(a.playlist.focus(), Some(1));
    type_in(&mut a, "İ");
    assert_eq!(a.playlist.focus(), Some(2), "İlhan");
    type_in(&mut a, "ı");
    assert_eq!(a.playlist.focus(), Some(3), "ıssız");
    a.moving.clock.advance_ms(2000);
    type_in(&mut a, "ΟΣ");
    assert_eq!(
        a.playlist.focus(),
        Some(4),
        "a capital sigma typed finds a small one"
    );
}

#[test]
fn nothing_found_keeps_the_focus_and_the_letters_are_still_the_search() {
    let mut a = find_app(&ROWS);
    assert_eq!(type_in(&mut a, "zz"), [true, true]);
    assert_eq!(a.playlist.focus(), Some(0));
    assert!(a.pending.is_empty());
}

#[test]
fn an_item_never_on_screen_is_found_and_scrolled_into_view() {
    fake::reset();
    let mut rows: Vec<(String, String)> = (0..400)
        .map(|i| (format!("Artist {i}"), format!("Song {i}")))
        .collect();
    rows[350] = ("Zola Jesus - Okovi".into(), "Exhumed".into());
    let refs: Vec<(&str, &str)> = rows.iter().map(|(a, t)| (a.as_str(), t.as_str())).collect();
    let mut a = find_app(&refs);
    assert!(a.playlist.cell(350, 0).is_empty(), "not formatted yet");
    type_in(&mut a, "zo");
    assert_eq!(a.playlist.focus(), Some(350));
    assert!(a.playlist.scroll() > 0.0, "revealed");
    a.paint();
    assert_eq!(
        a.playlist.cell(350, 0),
        "Zola Jesus - Okovi",
        "now on screen"
    );
}

#[test]
fn it_waits_until_the_playlist_has_the_keys_and_steps_aside_for_popups_and_control_keys() {
    fake::reset();
    songs(&ROWS);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    assert!(!a.find_char('l'), "nothing clicked: foobar2000's keys");
    let mut a = find_app(&ROWS);
    assert!(!a.find_char('\u{8}'), "Backspace");
    assert!(!a.find_char('\r'), "Enter");
    assert!(!a.find_char(' '), "a space starts nothing");
    a.open_look();
    assert!(!a.find_char('l'), "the Look dialog has the keyboard");
    a.look_form = None;
    a.toggle_edit();
    // Even were the keys still the playlist's.
    a.playlist_keys = true;
    assert!(!a.find_char('l'), "Layout Editing Mode");
    assert_eq!(a.playlist.focus(), Some(0));
}

#[test]
fn a_space_inside_a_search_is_a_letter() {
    let mut a = find_app(&[
        ("Adele - 21", "Hello"),
        ("Lowland", "x"),
        ("Low - Double Negative", "Quorum"),
    ]);
    assert_eq!(
        type_in(&mut a, "low "),
        [true; 4],
        "the space is the search's"
    );
    assert_eq!(a.playlist.focus(), Some(2), "\"low \" is not Lowland");
}

#[test]
fn an_empty_playlist_or_no_focus() {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.playlist_keys = true;
    assert!(!a.find_char('a'), "nothing to find in");
    // No focus yet: the search starts at the first item, which it may be.
    fake::reset();
    songs(&ROWS);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.playlist_keys = true;
    assert_eq!(a.playlist.focus(), None);
    assert_eq!(type_in(&mut a, "a"), [true]);
    assert_eq!(a.playlist.focus(), Some(0), "Adele");
}

#[test]
fn a_search_that_found_nothing_is_not_looked_for_again_until_the_pause() {
    fake::reset();
    let rows: Vec<(String, String)> = (0..400)
        .map(|i| (format!("Artist {i}"), format!("Song {i}")))
        .collect();
    let refs: Vec<(&str, &str)> = rows.iter().map(|(a, t)| (a.as_str(), t.as_str())).collect();
    let mut a = find_app(&refs);
    let rows_asked = || fake::with(|h| h.calls.iter().filter(|c| c.starts_with("pl_row")).count());
    fake::with(|h| h.calls.clear());
    type_in(&mut a, "z");
    let first = rows_asked();
    assert!(first > 300, "the whole playlist was looked through");
    // Held down, or more letters on a needle that found nothing: no item is formatted again.
    type_in(&mut a, "zzzq");
    assert_eq!(rows_asked(), first);
    // After the pause it is a new search.
    a.moving.clock.advance_ms(1500);
    type_in(&mut a, "z");
    assert!(rows_asked() > first);
}

#[test]
fn a_key_held_down_keeps_at_most_64_letters() {
    let mut a = find_app(&ROWS);
    for _ in 0..100 {
        a.moving.clock.advance_ms(30);
        a.find_char('q');
    }
    assert_eq!(a.find.query.chars().count(), 64);
}

#[test]
fn in_the_menu_bars_keyboard_mode_an_oem_letter_stays_the_bars() {
    let mut a = find_app(&ROWS);
    a.paint();
    assert!(a.alt_tap(), "the titles take the keyboard");
    assert!(a.bar.focus.is_some());
    // A Turkish Q layout's ı (VK_OEM_1) and its i (VK_OEM_7): consumed, the bar keeps the keys.
    assert!(a.key_down(0xBA, Mods::NONE));
    assert!(a.key_down(0xDE, Mods::NONE));
    assert!(a.bar.focus.is_some());
    // Its character is the bar's (no title has it), never the playlist's search.
    assert!(a.char_in('ı'));
    assert_eq!(a.playlist.focus(), Some(0));
}

#[test]
fn starts_with_compares_folded_after_leading_spaces() {
    use crate::playlist::starts_with;
    let f = |s: &str| crate::playlist::fold(s).collect::<String>();
    assert_eq!(f("İIıi"), "iiii");
    assert_eq!(f("ΟΣΟς"), "οσοσ");
    assert!(starts_with("Imagine", &f("İm")));
    // A tag with İ written decomposed (I and a combining dot above) folds to i as well.
    assert!(starts_with("I\u{307}stanbul", "is"));
    assert!(starts_with("  Björk", "bj"));
    assert!(starts_with("ÖZGÜR", "özg"));
    assert!(starts_with("abc", ""));
    assert!(!starts_with("ab", "abc"));
    assert!(!starts_with("x abc", "abc"));
}
