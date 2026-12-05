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

#[test]
fn the_icon_is_made_dropped_or_given_as_the_look_and_the_window_want() {
    use IconStatus::{Making, Shown};
    use IconStep::*;
    use TrayShow::{Always, WhenHidden};
    // (show, hidden, state, may_try)
    assert_eq!(icon_step(Always, false, Shown, true), Give);
    assert_eq!(icon_step(WhenHidden, true, Shown, true), Give);
    assert_eq!(icon_step(WhenHidden, false, Shown, true), Drop);
    assert_eq!(
        icon_step(WhenHidden, false, IconStatus::Missing, true),
        Nothing
    );
    assert_eq!(icon_step(Always, false, IconStatus::Missing, true), Make);
    assert_eq!(icon_step(WhenHidden, true, IconStatus::Missing, true), Make);
    // One being made is waited for, never made twice.
    assert_eq!(icon_step(Always, false, Making, true), Nothing);
    assert_eq!(icon_step(WhenHidden, true, Making, false), Nothing);
}

#[test]
fn a_refused_icon_is_not_asked_for_again_on_every_event() {
    use std::time::{Duration, Instant};
    // Refused just now: the window in sight waits for the back-off, no thread, no window, no
    // NIM_ADD and no console line on each mouse move.
    assert_eq!(
        icon_step(TrayShow::Always, false, IconStatus::Missing, false),
        IconStep::Nothing
    );
    let refused = Instant::now();
    assert!(may_try(None, refused));
    assert!(!may_try(Some(refused), refused));
    assert!(!may_try(Some(refused), refused + Duration::from_secs(1)));
    assert!(may_try(Some(refused), refused + RETRY_AFTER));
    // A clock read before the refusal (another thread's) is not a retry either.
    assert!(!may_try(Some(refused + Duration::from_secs(1)), refused));
}

#[test]
fn a_hidden_window_whose_icon_cannot_be_made_is_shown_again() {
    // After Explorer restarted and the shell refused the icon again: the window comes back,
    // never left hidden with nothing to bring it back from.
    assert_eq!(
        icon_step(TrayShow::WhenHidden, true, IconStatus::Missing, false),
        IconStep::Restore
    );
    assert_eq!(
        icon_step(TrayShow::Always, true, IconStatus::Missing, false),
        IconStep::Restore
    );
}

#[test]
fn hiding_waits_for_an_icon_and_minimizes_when_there_is_none() {
    assert_eq!(hide_plan(true, false, false), HidePlan::Hide);
    assert_eq!(hide_plan(false, false, true), HidePlan::MakeAndWait);
    assert_eq!(hide_plan(false, true, false), HidePlan::MakeAndWait);
    // Refused within the back-off: minimized at once, no wait.
    assert_eq!(hide_plan(false, false, false), HidePlan::Minimize);
    // After the wait the icon is up or it is not.
    assert_eq!(hide_plan(true, false, false), HidePlan::Hide);
}

#[test]
fn a_window_minimized_by_the_system_hides_only_when_minimize_hides_and_an_icon_can_be_had() {
    use WindowClose::*;
    assert!(minimized_hides(MinimizeHides, HidePlan::Hide, false));
    assert!(minimized_hides(MinimizeHides, HidePlan::MakeAndWait, false));
    assert!(!minimized_hides(Exits, HidePlan::Hide, false));
    assert!(!minimized_hides(CloseHides, HidePlan::Hide, false));
    // The minimize that stood in for a refused icon stays a minimize: no loop.
    assert!(!minimized_hides(MinimizeHides, HidePlan::Minimize, false));
    assert!(!minimized_hides(MinimizeHides, HidePlan::MakeAndWait, true));
}

#[test]
fn close_hides_or_exits_as_the_look_says() {
    assert_eq!(close_route(WindowClose::CloseHides), CloseRoute::Hide);
    assert_eq!(close_route(WindowClose::Exits), CloseRoute::Exit);
    assert_eq!(close_route(WindowClose::MinimizeHides), CloseRoute::Exit);
}

#[test]
fn activating_brings_the_window_back_from_wherever_it_is() {
    use ActivateStep::*;
    // (hidden to the icon, off screen, minimized, visible)
    assert_eq!(activate_step(true, false, false, false), FromIcon);
    // Hidden to the icon wins even in a test off screen and over minimized.
    assert_eq!(activate_step(true, true, true, false), FromIcon);
    assert_eq!(activate_step(false, true, true, false), Nothing);
    assert_eq!(activate_step(false, false, true, true), Restore);
    assert_eq!(activate_step(false, false, false, false), Show);
    assert_eq!(activate_step(false, false, false, true), Front);
}

#[test]
fn a_double_click_on_the_icon_acts_once() {
    use std::time::{Duration, Instant};
    let within = Duration::from_millis(500);
    let t = Instant::now();
    let mut gate = ClickGate::default();
    assert!(gate.pass(t, within));
    // The double click's second NIN_SELECT: no Hide after the Restore.
    assert!(!gate.pass(t + Duration::from_millis(200), within));
    // A click of its own afterwards acts.
    assert!(gate.pass(t + Duration::from_millis(600), within));
    // Two in the same batch of events.
    let mut gate = ClickGate::default();
    assert!(gate.pass(t, within));
    assert!(!gate.pass(t, within));
}

#[test]
fn a_tray_wake_reports_icon_loss_even_while_the_tray_exists() {
    let status = IconStatus::reported(Some(false), false);
    assert_eq!(status, IconStatus::Lost);
    assert_eq!(
        icon_step(TrayShow::WhenHidden, true, status, true),
        IconStep::DropLost
    );
    assert_eq!(
        icon_step(TrayShow::Always, false, status, true),
        IconStep::DropLost
    );
}

#[test]
fn explorer_restart_retries_now_for_a_missing_tray_and_on_failure_for_a_pending_tray() {
    use RestartAction::{RetryNow, RetryOnFailure, Toolkit};
    assert_eq!(IconStatus::reported(None, false).on_restart(), RetryNow);
    assert_eq!(
        IconStatus::reported(None, true).on_restart(),
        RetryOnFailure
    );
    assert_eq!(
        IconStatus::reported(Some(true), false).on_restart(),
        Toolkit
    );
    assert_eq!(
        IconStatus::reported(Some(false), false).on_restart(),
        Toolkit
    );
}
