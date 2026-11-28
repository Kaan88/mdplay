use super::*;
use crate::host::{PB_NEXT, PB_PAUSE, PB_PLAY, PB_PREV, PB_STOP, PlayState};

const STOPPED: PlayState = PlayState {
    playing: false,
    paused: false,
    seekable: false,
};
const PLAYING: PlayState = PlayState {
    playing: true,
    paused: false,
    seekable: true,
};
const PAUSED: PlayState = PlayState {
    playing: true,
    paused: true,
    seekable: true,
};

#[test]
fn the_icon_is_up_always_or_while_the_window_is_hidden() {
    assert!(!icon_wanted(TrayShow::WhenHidden, false));
    assert!(icon_wanted(TrayShow::WhenHidden, true));
    assert!(icon_wanted(TrayShow::Always, false));
    assert!(icon_wanted(TrayShow::Always, true));
}

#[test]
fn minimize_and_close_hide_only_in_their_own_choice() {
    assert!(!WindowClose::Exits.minimize_hides());
    assert!(!WindowClose::Exits.close_hides());
    assert!(WindowClose::MinimizeHides.minimize_hides());
    assert!(!WindowClose::MinimizeHides.close_hides());
    assert!(!WindowClose::CloseHides.minimize_hides());
    assert!(WindowClose::CloseHides.close_hides());
}

#[test]
fn the_choices_read_back_what_they_write_and_nothing_else() {
    for c in WindowClose::ALL {
        assert_eq!(WindowClose::parse(c.name()), Some(c));
        assert_eq!(WindowClose::ALL[c.index()], c);
    }
    for t in TrayShow::ALL {
        assert_eq!(TrayShow::parse(t.name()), Some(t));
        assert_eq!(TrayShow::ALL[t.index()], t);
    }
    assert_eq!(WindowClose::parse("close"), None);
    assert_eq!(TrayShow::parse(""), None);
    assert_eq!(WindowClose::default(), WindowClose::Exits);
    assert_eq!(TrayShow::default(), TrayShow::WhenHidden);
}

#[test]
fn a_click_hides_a_window_in_sight_and_brings_back_any_other() {
    assert_eq!(click(true), TrayAction::Hide);
    assert_eq!(click(false), TrayAction::Restore);
}

#[test]
fn a_middle_click_pauses_while_playing_and_plays_otherwise() {
    assert_eq!(middle_click(PLAYING), TrayAction::Playback(PB_PAUSE));
    assert_eq!(middle_click(PAUSED), TrayAction::Playback(PB_PLAY));
    assert_eq!(middle_click(STOPPED), TrayAction::Playback(PB_PLAY));
}

#[test]
fn the_menu_names_play_or_pause_for_what_it_does_and_stop_only_while_playing() {
    let labels = |m: &[Item<u32>]| m.iter().map(|i| i.label.clone()).collect::<Vec<_>>();
    let m = menu(STOPPED, true);
    assert_eq!(
        labels(&m),
        ["&Play", "&Stop", "P&revious", "&Next", "&Hide", "E&xit"]
    );
    assert!(!m[1].enabled);
    // Restore and Exit stand apart from the playback commands.
    assert!(m[4].separator_before && m[5].separator_before);
    let m = menu(PLAYING, false);
    assert_eq!(m[0].label, "&Pause");
    assert!(m[1].enabled);
    assert_eq!(m[4].label, "&Restore");
    assert_eq!(menu(PAUSED, true)[0].label, "&Play");
}

#[test]
fn each_item_of_the_menu_does_what_it_says() {
    assert_eq!(
        chosen(MENU_PLAY_PAUSE, PLAYING, true),
        Some(TrayAction::Playback(PB_PAUSE))
    );
    assert_eq!(
        chosen(MENU_PLAY_PAUSE, STOPPED, true),
        Some(TrayAction::Playback(PB_PLAY))
    );
    assert_eq!(
        chosen(MENU_STOP, PLAYING, true),
        Some(TrayAction::Playback(PB_STOP))
    );
    assert_eq!(
        chosen(MENU_PREV, PLAYING, true),
        Some(TrayAction::Playback(PB_PREV))
    );
    assert_eq!(
        chosen(MENU_NEXT, PLAYING, true),
        Some(TrayAction::Playback(PB_NEXT))
    );
    assert_eq!(chosen(MENU_SHOW, STOPPED, true), Some(TrayAction::Hide));
    assert_eq!(chosen(MENU_SHOW, STOPPED, false), Some(TrayAction::Restore));
    assert_eq!(chosen(MENU_EXIT, STOPPED, true), Some(TrayAction::Exit));
    assert_eq!(chosen(0, STOPPED, true), None);
    assert_eq!(chosen(99, STOPPED, true), None);
    // Every item the menu offers is one `chosen` knows.
    for item in menu(PLAYING, true) {
        assert!(chosen(item.id, PLAYING, true).is_some(), "{}", item.label);
    }
}

#[test]
fn the_tooltip_is_its_own_scripts_text_or_the_window_title() {
    assert_eq!(tooltip(Some("Song".into()), "A - Song [mdplay]"), "Song");
    assert_eq!(tooltip(None, "A - Song [mdplay]"), "A - Song [mdplay]");
    assert_eq!(tooltip(Some("  ".into()), "mdplay"), "mdplay");
}

#[test]
fn mdplays_own_icon_is_an_accent_disc_clear_at_its_corners() {
    let icon = fallback_icon(16).expect("an icon");
    assert_eq!((icon.width, icon.height), (16, 16));
    let [r, g, b] = crate::theme::ACCENT;
    assert_eq!(icon.pixel(8, 8), Some([r, g, b, 255]));
    assert_eq!(icon.pixel(0, 0).map(|p| p[3]), Some(0));
    assert_eq!(icon.pixel(15, 15).map(|p| p[3]), Some(0));
}
