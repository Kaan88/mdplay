//! Tests of the window's title and the notification area icon's tooltip from the look (D-111,
//! D-113), and of a look file leaving the window's choices alone (D-110).

use super::*;
use crate::host::fake;
use crate::look::{ID_TITLE_FORMAT, ID_TRAY_FORMAT, ID_TRAY_ICON, ID_WINDOW_CLOSE};
use crate::tray::{TrayShow, WindowClose};
use mdshared_ui::settings::{Outcome, Value};

fn playing_with_look(look: &str) -> App {
    fake::reset();
    fake::play(5.0, 100.0, false);
    fake::with(|h| {
        h.look = look.into();
        h.np_texts
            .insert("%title% (own)".into(), "Song (own)".into());
        h.np_texts.insert("%artist% only".into(), "Artist".into());
    });
    App::new(1.0, 1100, 700)
}

#[test]
fn the_title_is_the_looks_script_while_playing_and_mdplay_when_stopped() {
    let mut a = playing_with_look("mdplay-look 1\ntitle-format %title% (own)\n");
    assert_eq!(a.title, "Song (own)");
    // The tooltip follows the title while it has no script of its own.
    assert_eq!(a.tray_tip, "Song (own)");
    fake::with(|h| h.state = 0);
    a.refresh();
    assert_eq!(a.title, "mdplay");
    assert_eq!(a.tray_tip, "mdplay");
}

#[test]
fn an_empty_title_script_keeps_mdplays_own_title() {
    let a = playing_with_look("");
    assert_eq!(a.title, "Artist - Song [mdplay]");
    assert_eq!(a.tray_tip, "Artist - Song [mdplay]");
}

#[test]
fn the_tooltip_has_a_script_of_its_own() {
    let a = playing_with_look("mdplay-look 1\ntray-format %artist% only\n");
    assert_eq!(a.title, "Artist - Song [mdplay]");
    assert_eq!(a.tray_tip, "Artist");
}

#[test]
fn a_tick_reads_no_title() {
    let mut a = playing_with_look("mdplay-look 1\ntitle-format %title% (own)\n");
    fake::with(|h| {
        h.formats.clear();
        h.own_formats.clear();
    });
    a.tick();
    let (asked, own) = fake::with(|h| (h.formats.clone(), h.own_formats.clone()));
    assert!(
        !asked
            .iter()
            .any(|s| s == "%title% (own)" || s == TITLE_SCRIPT),
        "{asked:?}"
    );
    assert!(own.is_empty(), "{own:?}");
    a.refresh();
    assert!(fake::with(|h| h
        .own_formats
        .iter()
        .any(|(_, s)| s == "%title% (own)")));
}

#[test]
fn the_title_and_tooltip_scripts_have_slots_of_their_own_not_the_columns_cache() {
    // Each draft typed in the Look dialog is formatted: through the shared cache it could push a
    // column's script out (D-111, D-113).
    let mut a = playing_with_look("");
    a.open_look();
    fake::with(|h| {
        h.formats.clear();
        h.own_formats.clear();
    });
    for draft in ["%title% (own)", "%artist% only"] {
        a.look_outcome(Outcome::Changed {
            id: ID_TITLE_FORMAT,
            value: Value::Text(draft.into()),
        });
        a.look_outcome(Outcome::Changed {
            id: ID_TRAY_FORMAT,
            value: Value::Text(draft.into()),
        });
    }
    let (shared, own) = fake::with(|h| (h.formats.clone(), h.own_formats.clone()));
    assert!(
        !shared
            .iter()
            .any(|s| s == "%title% (own)" || s == "%artist% only"),
        "{shared:?}"
    );
    for draft in ["%title% (own)", "%artist% only"] {
        assert!(own.contains(&(0, draft.to_string())), "{own:?}");
        assert!(own.contains(&(1, draft.to_string())), "{own:?}");
    }
}

#[test]
fn a_changed_title_script_shows_at_once_and_is_saved() {
    let mut a = playing_with_look("");
    a.open_look();
    a.look_outcome(Outcome::Changed {
        id: ID_TITLE_FORMAT,
        value: Value::Text("%title% (own)".into()),
    });
    assert_eq!(a.title, "Song (own)");
    assert!(fake::with(|h| h
        .look
        .contains("title-format %25title%25 (own)")));
    a.look_outcome(Outcome::Changed {
        id: ID_TRAY_FORMAT,
        value: Value::Text("%artist% only".into()),
    });
    assert_eq!(a.tray_tip, "Artist");
    a.look_outcome(Outcome::Changed {
        id: ID_WINDOW_CLOSE,
        value: Value::Choice(2),
    });
    a.look_outcome(Outcome::Changed {
        id: ID_TRAY_ICON,
        value: Value::Choice(1),
    });
    assert_eq!(a.window_look(), (WindowClose::CloseHides, TrayShow::Always));
}

#[test]
fn a_look_file_leaves_how_the_window_closes_and_its_title_alone() {
    let mut a = playing_with_look(
        "mdplay-look 1\nwindow-close minimize-hides\ntray-icon always\ntitle-format %title% (own)\n",
    );
    assert!(a.open_look_file("mdplay-look 1\nscheme light\nwindow-close close-hides\n"));
    assert_eq!(
        a.window_look(),
        (WindowClose::MinimizeHides, TrayShow::Always)
    );
    assert_eq!(a.look.window.title_script(), "%title% (own)");
    assert_eq!(a.title, "Song (own)");
}
