//! The Album art pane's kinds of picture and foobar2000's own viewer (D-120), over the fake host.

use super::*;
use crate::art::fixtures;
use crate::host::fake;

/// A playing track whose front cover is `front` and whose other pictures are `others`, with the
/// default layout, its covers in.
fn playing_with(front: Option<&[u8]>, others: &[(ArtKind, &[u8])]) -> App {
    fake::reset();
    fake::play(30.0, 200.0, false);
    fake::with(|h| {
        h.np_art = front.map(|b| b.to_vec());
        for (k, b) in others {
            h.np_art_kinds.insert(*k as i32, b.to_vec());
        }
        h.np_texts
            .insert(KEY_SCRIPT.into(), "An album\tC:\\a.flac|0".into());
        h.np_texts
            .insert(CAPTION_SCRIPT.into(), "An album\tAlbum artist".into());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.event(host::EV_ART, 0.0);
    a
}

/// The middle of the Album art pane, as a posted message carries it.
fn art_point(a: &App) -> (i32, i32) {
    let r = a.pane_rect(ART_ELEMENT).expect("the art pane shows");
    (r.cx() as i32, r.cy() as i32)
}

/// The kind of the picture the Album art pane draws now, once it is in.
fn shown_kind(a: &App) -> Option<ArtKind> {
    match a.panes.playing.shown() {
        Shown::Art(h) => Some(h.kind),
        _ => None,
    }
}

fn calls() -> Vec<String> {
    fake::with(|h| h.calls.clone())
}

#[test]
fn the_abi_names_the_kinds_and_the_viewer_as_the_header_does() {
    let h: String = include_str!("../../../component/src/mdplay_abi.h")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    for k in ArtKind::ALL {
        let name = format!("{k:?}").to_uppercase();
        assert!(
            h.contains(&format!("MDP_ART_{name}={}", k as i32)),
            "MDP_ART_{name}"
        );
    }
    assert!(h.contains(&format!("#defineMDP_ART_KINDS{}", ArtKind::ALL.len())));
    for f in [
        "int32_tmdp_host_art_request_track_kind(int32_twhich,int32_tsize,int32_tkind,int32_tstep);",
        "int32_tmdp_host_art_take_kind(int32_tid,uint8_t*rgba,int32_tcap,int32_t*w,int32_t*h,int32_t*kind);",
        "int32_tmdp_host_art_view_track(int32_twhich,int32_tkind);",
        "int32_tmdp_host_art_view_item(int32_titem,int32_tkind);",
    ] {
        assert!(h.contains(f), "{f}");
    }
}

#[test]
fn the_kinds_wrap_both_ways() {
    assert_eq!(ArtKind::Front.offset(1), ArtKind::Back);
    assert_eq!(ArtKind::Artist.offset(1), ArtKind::Front);
    assert_eq!(ArtKind::Front.offset(-1), ArtKind::Artist);
    assert_eq!(ArtKind::from_i32(2), Some(ArtKind::Disc));
    assert_eq!(ArtKind::from_i32(4), None);
    assert_eq!(ArtKind::from_i32(-1), None);
}

#[test]
fn a_click_on_the_art_pane_shows_its_next_picture_and_keeps_the_choice() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    assert_eq!(shown_kind(&a), Some(ArtKind::Front));
    let (x, y) = art_point(&a);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    // A cycle from the back cover on, forwards.
    let asked = fake::with(|h| h.kind_art_calls.clone());
    assert!(
        asked.iter().any(|c| (c.0, c.2, c.3) == (0, 1, 1)),
        "{asked:?}"
    );
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
    assert_eq!(a.look.art_kind, ArtKind::Back);
    assert!(fake::with(|h| h.look.contains("art-kind back")), "saved");
    // Again: disc and artist are missing, so the cycle comes round to the front.
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Front));
    assert_eq!(a.look.art_kind, ArtKind::Front);
    assert!(
        !fake::with(|h| h.look.contains("art-kind")),
        "the front is not written"
    );
}

#[test]
fn a_track_with_one_picture_stays_on_it_when_clicked() {
    let mut a = playing_with(Some(fixtures::RGB), &[]);
    let (x, y) = art_point(&a);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.dirty = false;
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Front));
    assert_eq!(a.look.art_kind, ArtKind::Front);
}

#[test]
fn the_wheel_cycles_both_ways_and_skips_a_missing_kind() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Disc, fixtures::GREY)]);
    let (x, y) = art_point(&a);
    // Down: forwards, the back cover missing, so the disc.
    a.wheel(x, y, -1.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Disc));
    // Up: backwards, the back missing, the front.
    a.wheel(x, y, 1.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Front));
    // Up again from the front wraps: artist missing, the disc.
    a.wheel(x, y, 1.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Disc));
    // The wheel over the pane does not scroll the playlist.
    assert_eq!(a.playlist.scroll(), 0.0);
}

#[test]
fn a_kind_the_next_track_lacks_shows_its_front_and_the_choice_stays() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    a.pane_command(CMD_KIND + ArtKind::Back as u32);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
    // The next track has a front cover only.
    fake::with(|h| {
        h.np_art_kinds.clear();
        h.np_texts
            .insert(KEY_SCRIPT.into(), "Another album\tC:\\b.flac|0".into());
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Front), "the front stands in");
    assert_eq!(a.look.art_kind, ArtKind::Back, "the choice stays");
    // Asked as the back cover, then the front.
    let last = fake::with(|h| *h.kind_art_calls.last().expect("asked"));
    assert_eq!((last.2, last.3), (ArtKind::Back as i32, 0));
    // Nothing more is asked while that answer stands.
    let n = fake::with(|h| h.kind_art_calls.len());
    a.refresh();
    assert_eq!(fake::with(|h| h.kind_art_calls.len()), n);
}

#[test]
fn the_pane_menu_offers_the_kinds_and_a_choice_is_saved() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Disc, fixtures::GREY)]);
    let (x, y) = art_point(&a);
    a.right_down(x, y);
    a.right_up(x, y, false);
    assert!(a.ctx.is_some() && a.pane_menu);
    let menu = a.ctx.as_ref().expect("the menu").menu(0).expect("a level");
    let labels: Vec<String> = menu
        .items
        .iter()
        .take(4)
        .map(|i| crate::ctxmenu::drawn(&i.label))
        .collect();
    assert_eq!(labels, ["Front cover", "Back cover", "Disc", "Artist"]);
    assert!(
        menu.is_radio(0) && menu.items[0].checked && !menu.items[2].checked,
        "the front has the radio dot"
    );
    a.choose_context(CMD_KIND + ArtKind::Disc as u32);
    assert_eq!(a.look.art_kind, ArtKind::Disc);
    assert!(fake::with(|h| h.look.contains("art-kind disc")));
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Disc));
}

#[test]
fn a_double_click_takes_its_first_click_back_and_opens_the_viewer_on_what_was_shown() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    let (x, y) = art_point(&a);
    // The first press cycles, and its answer is in before the second press.
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.apply_actions();
    assert!(
        calls().contains(&"art_view_track 0 0".to_string()),
        "the viewer, on the front cover: {:?}",
        calls()
    );
    assert_eq!(a.look.art_kind, ArtKind::Front, "the cycle taken back");
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Front));
}

#[test]
fn a_double_click_whose_cycle_has_not_answered_drops_that_answer() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    let (x, y) = art_point(&a);
    fake::with(|h| h.art_pending = true);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.apply_actions();
    assert!(calls().contains(&"art_view_track 0 0".to_string()));
    fake::with(|h| h.art_pending = false);
    a.event(host::EV_ART, 0.0);
    assert_eq!(
        shown_kind(&a),
        Some(ArtKind::Front),
        "the late back cover is dropped"
    );
    assert_eq!(a.look.art_kind, ArtKind::Front);
}

#[test]
fn the_back_cover_gives_no_accent_the_front_does() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    assert!(a.panes.playing.accent().is_some());
    a.pane_command(CMD_KIND + ArtKind::Back as u32);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
    assert!(
        a.panes.playing.accent().is_none(),
        "a back cover gives none"
    );
    // The Now playing pane's front cover still gives it.
    assert!(a.pane_accent().is_some());
}

#[test]
fn the_accent_asks_a_small_front_when_the_art_pane_shows_another_kind_alone() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (split h 0.7 0 0.3 0 (slot playlist) (slot album-art)))")
            .expect("a layout"),
    );
    a.pane_command(CMD_KIND + ArtKind::Back as u32);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
    // Another album plays: its accent cannot come from the back cover the pane shows.
    fake::with(|h| {
        h.track_art_calls.clear();
        h.np_texts
            .insert(KEY_SCRIPT.into(), "Another album\tC:\\b.flac|0".into());
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
    let small = fake::with(|h| {
        h.track_art_calls
            .iter()
            .any(|c| c.0 == 0 && c.1 == ACCENT_SIZE as i32)
    });
    assert!(small, "a 64 px front cover for the accent");
    a.event(host::EV_ART, 0.0);
    assert!(a.pane_accent().is_some_and(|(_, c)| c.is_some()));
    assert!(!a.panes.now_art.has_pixels(), "its pixels not kept");
}

#[test]
fn a_double_click_on_a_cover_in_the_playlist_opens_the_viewer_and_plays_nothing() {
    fake::reset();
    fake::with(|h| {
        h.pl = (1..=6)
            .map(|i| format!("{i}. Artist - Track {i}"))
            .collect();
        h.pl_selected = vec![false; 6];
        h.pl_focus = 0;
        h.pl_playing = -1;
        h.pl_keys = Some((0..6).map(|i| format!("Album {}", i / 3)).collect());
        h.art.insert(0, fixtures::RGB.to_vec());
        h.art.insert(3, fixtures::GREY.to_vec());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.event(host::EV_ART, 0.0);
    let r = a.playlist_rect().expect("a playlist");
    // The second album's cover: beside its first track row, in the art column.
    let side = a.playlist.art_side();
    let (mut hit, mut miss) = (None, None);
    let mut y = r.y;
    while y < r.bottom() {
        let x = r.x + 4.0 + side / 2.0;
        if a.playlist.cover_at(r, x, y) == Some(3) && hit.is_none() {
            hit = Some((x, y));
        }
        if a.playlist.cover_at(r, x, y).is_none()
            && a.playlist.row_at(r, r.right() - 40.0, y).is_some()
            && miss.is_none()
        {
            miss = Some((r.right() - 40.0, y));
        }
        y += 2.0;
    }
    let (x, y) = hit.expect("the second album's cover is on screen");
    assert_eq!(
        a.playlist.cover_at(r, r.right() - 40.0, y),
        None,
        "not the columns"
    );
    a.double_click(x as i32, y as i32);
    a.mouse_up(x as i32, y as i32);
    a.apply_actions();
    let c = calls();
    assert!(c.contains(&"art_view_item 3 0".to_string()), "{c:?}");
    assert!(!c.iter().any(|s| s.starts_with("pl_play")), "{c:?}");
    // On a row's text it still plays the row.
    let (x, y) = miss.expect("a row");
    a.double_click(x as i32, y as i32);
    a.mouse_up(x as i32, y as i32);
    a.apply_actions();
    assert!(calls().iter().any(|s| s.starts_with("pl_play")));
}

#[test]
fn the_look_reads_and_writes_the_kind() {
    use crate::look::Look;
    let l = Look::default();
    assert_eq!(l.art_kind, ArtKind::Front);
    assert!(!l.to_text().contains("art-kind"));
    let mut l = Look::default();
    l.art_kind = ArtKind::Artist;
    let text = l.to_text();
    assert!(text.contains("art-kind artist"));
    assert_eq!(Look::parse(&text).art_kind, ArtKind::Artist);
    assert_eq!(Look::parse("art-kind spine").art_kind, ArtKind::Front);
}

#[test]
fn an_answer_for_a_kind_chosen_away_from_is_dropped() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    fake::with(|h| h.art_pending = true);
    a.pane_command(CMD_KIND + ArtKind::Back as u32);
    // Back to the front before the back cover's answer comes: the front is held already.
    a.pane_command(CMD_KIND + ArtKind::Front as u32);
    fake::with(|h| h.art_pending = false);
    a.event(host::EV_ART, 0.0);
    assert_eq!(
        shown_kind(&a),
        Some(ArtKind::Front),
        "the late back cover is dropped"
    );
}

#[test]
fn a_double_click_taken_by_the_look_dialog_leaves_the_next_click_on_the_pane_cycling() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    let (x, y) = art_point(&a);
    // A double click that a dialog in front takes, before it reaches the pane.
    a.open_look();
    assert!(a.look_form.is_some());
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.look_form = None;
    // A single click on the pane still cycles.
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
}

#[test]
fn a_kind_chosen_from_the_menu_is_not_overridden_by_a_cycle_on_its_way() {
    let mut a = playing_with(
        Some(fixtures::RGB),
        &[
            (ArtKind::Back, fixtures::GREY),
            (ArtKind::Disc, fixtures::GREY),
        ],
    );
    let (x, y) = art_point(&a);
    fake::with(|h| h.art_pending = true);
    // A click cycles towards the back cover; before it answers, the menu chooses the disc.
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.pane_command(CMD_KIND + ArtKind::Disc as u32);
    fake::with(|h| h.art_pending = false);
    a.event(host::EV_ART, 0.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(a.look.art_kind, ArtKind::Disc, "the menu's choice stays");
    assert!(
        fake::with(|h| h.look.contains("art-kind disc")),
        "and is saved"
    );
    assert_eq!(shown_kind(&a), Some(ArtKind::Disc));
}

#[test]
fn a_touchpad_swipe_of_small_turns_cycles_once_per_notch() {
    let mut a = playing_with(
        Some(fixtures::RGB),
        &[
            (ArtKind::Back, fixtures::GREY),
            (ArtKind::Disc, fixtures::GREY),
        ],
    );
    let (x, y) = art_point(&a);
    let cycles = || fake::with(|h| h.kind_art_calls.iter().filter(|c| c.3 != 0).count());
    // Twelve turns of 10 units (a precision touchpad): one notch, one cycle.
    for _ in 0..11 {
        a.wheel(x, y, -10.0 / 120.0);
        a.event(host::EV_ART, 0.0);
    }
    assert_eq!(cycles(), 0, "less than a notch");
    a.wheel(x, y, -10.0 / 120.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(cycles(), 1);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
    // A turn the other way starts again: half a notch back does nothing.
    a.wheel(x, y, -60.0 / 120.0);
    a.wheel(x, y, 60.0 / 120.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(cycles(), 1);
    // A mouse's whole notch still cycles at once.
    a.wheel(x, y, -1.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(cycles(), 2);
    assert_eq!(shown_kind(&a), Some(ArtKind::Disc));
}

#[test]
fn an_art_error_waits_for_an_independent_load_before_retrying() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    let (x, y) = art_point(&a);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    let attempts = || fake::with(|h| h.kind_art_calls.len());
    let before = attempts();
    fake::with(|h| h.art_drop = true);
    a.event(host::EV_ART, host::EV_ART_RETRYABLE);
    assert_eq!(
        attempts(),
        before,
        "a failed cover must not drive its own load"
    );
    fake::with(|h| h.art_drop = false);
    a.refresh();
    assert!(attempts() > before);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back));
}

#[test]
fn a_cycle_the_shim_lost_is_asked_again() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    let (x, y) = art_point(&a);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    // The shim lost the job (its queue was full): the take answers unknown.
    fake::with(|h| h.art_drop = true);
    a.event(host::EV_ART, 0.0);
    fake::with(|h| h.art_drop = false);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Back), "the cycle asked again");
    assert_eq!(a.look.art_kind, ArtKind::Back);
}

#[test]
fn a_second_click_while_a_cycle_answers_no_art_is_sent_when_it_does() {
    // A track with no picture at all: each cycle answers "no art".
    let mut a = playing_with(None, &[]);
    let (x, y) = art_point(&a);
    let cycles = || fake::with(|h| h.kind_art_calls.iter().filter(|c| c.3 != 0).count());
    fake::with(|h| h.art_pending = true);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert_eq!(cycles(), 1, "the second waits for the first");
    fake::with(|h| h.art_pending = false);
    a.event(host::EV_ART, 0.0);
    assert_eq!(cycles(), 2, "sent once the first answered");
}

#[test]
fn the_viewer_opens_on_the_front_a_track_shows_for_a_kind_it_lacks() {
    let mut a = playing_with(Some(fixtures::RGB), &[]);
    a.pane_command(CMD_KIND + ArtKind::Back as u32);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Front), "the front stands in");
    let (x, y) = art_point(&a);
    // Long after any click: the double click's second press alone reaches the pane.
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.apply_actions();
    let c = calls();
    assert!(c.contains(&"art_view_track 0 0".to_string()), "{c:?}");
    // Not yet in (another track's picture held): the front too, not the kind chosen.
    fake::with(|h| {
        h.calls.clear();
        h.art_pending = true;
        h.np_texts
            .insert(KEY_SCRIPT.into(), "Another album\tC:\\b.flac|0".into());
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    a.refresh();
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.apply_actions();
    let c = calls();
    assert!(c.contains(&"art_view_track 0 0".to_string()), "{c:?}");
}

#[test]
fn a_front_shown_for_a_missing_kind_asks_no_second_front_for_the_accent() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (split h 0.7 0 0.3 0 (slot playlist) (slot album-art)))")
            .expect("a layout"),
    );
    a.pane_command(CMD_KIND + ArtKind::Back as u32);
    a.event(host::EV_ART, 0.0);
    // The next track has a front cover only: the pane shows it, and it gives the accent.
    fake::with(|h| {
        h.np_art_kinds.clear();
        h.track_art_calls.clear();
        h.np_texts
            .insert(KEY_SCRIPT.into(), "Another album\tC:\\b.flac|0".into());
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    a.event(host::EV_ART, 0.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(shown_kind(&a), Some(ArtKind::Front));
    let small = fake::with(|h| {
        h.track_art_calls
            .iter()
            .any(|c| c.0 == 0 && c.1 == ACCENT_SIZE as i32)
    });
    assert!(!small, "no 64 px front beside the front shown");
    assert!(a.pane_accent().is_some_and(|(_, c)| c.is_some()));
}

#[test]
fn a_pane_click_long_ago_is_not_taken_back_by_a_later_double_click() {
    let mut a = playing_with(Some(fixtures::RGB), &[(ArtKind::Back, fixtures::GREY)]);
    let (x, y) = art_point(&a);
    // A click on the pane cycles to the back cover; then a click elsewhere.
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.event(host::EV_ART, 0.0);
    assert_eq!(a.look.art_kind, ArtKind::Back);
    let r = a.playlist_rect().expect("a playlist");
    let (ox, oy) = (r.x as i32 + 20, r.y as i32 + 20);
    a.mouse_down(ox, oy);
    a.mouse_up(ox, oy);
    // A later double click's second press on the pane (its first press went elsewhere, or
    // was taken): it does not take the old click's cycle back.
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.apply_actions();
    assert_eq!(a.look.art_kind, ArtKind::Back, "the old click stands");
    assert!(
        calls().contains(&"art_view_track 0 1".to_string()),
        "{:?}",
        calls()
    );
}

#[test]
fn a_double_click_on_album_art_beside_a_disc_header_opens_the_viewer() {
    use crate::playlist::{rows::Row, view::Grouping};
    fake::reset();
    fake::with(|h| {
        h.pl = ["First", "Second", "Third"].map(str::to_owned).to_vec();
        h.pl_selected = vec![false; 3];
        h.pl_keys = Some(vec!["Album".into(); 3]);
        h.pl_group_keys.insert(
            Grouping::AlbumDisc
                .sub_script()
                .unwrap()
                .to_str()
                .unwrap()
                .into(),
            ["1", "2", "2"].map(str::to_owned).to_vec(),
        );
        h.art.insert(0, fixtures::RGB.to_vec());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.set_grouping(Grouping::AlbumDisc);
    a.event(host::EV_ART, 0.0);
    let r = a.playlist_rect().unwrap();
    let x = (r.x + 4.0 + a.playlist.art_side() / 2.0) as i32;
    let y = (r.y.ceil() as i32..r.bottom() as i32)
        .find(|&y| {
            a.playlist.row_kind_at(r, x as f32, y as f32) == Some(Row::Sub(1))
                && a.playlist.cover_at(r, x as f32, y as f32) == Some(0)
        })
        .expect("the album art overlaps the second disc header");
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.apply_actions();
    let c = calls();
    assert!(c.contains(&"art_view_item 0 0".to_string()), "{c:?}");
    assert!(
        !c.iter()
            .any(|s| s.starts_with("pl_play") || s.starts_with("pl_select")),
        "{c:?}"
    );
    let x = r.right() as i32 - 80;
    a.double_click(x, y);
    a.mouse_up(x, y);
    a.apply_actions();
    assert!(calls().contains(&"pl_play 1".to_string()));
}
