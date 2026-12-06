//! The Album art and Now playing panes (D-076), the cover re-read (D-077) and small covers
//! scaled up (D-078), over the fake host.

use super::*;
use crate::art::fixtures;
use crate::host::fake;

/// A playing track whose cover is `art` (None: no cover), with the default layout.
fn playing(art: Option<&[u8]>) -> App {
    fake::reset();
    fake::play(30.0, 200.0, false);
    fake::with(|h| {
        h.np_art = art.map(|b| b.to_vec());
        h.np_texts.insert(KEY_SCRIPT.into(), "C:\\a.flac|0".into());
        h.np_texts.insert(
            NOW_SCRIPT.into(),
            "A title\tAn artist\tAn album  ·  2020".into(),
        );
        h.np_texts
            .insert(LIVE_SCRIPT.into(), "FLAC  ·  900 kbps\t0:30 / 3:20".into());
        h.np_texts
            .insert(CAPTION_SCRIPT.into(), "An album\tAlbum artist".into());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.event(host::EV_ART, 0.0);
    a
}

fn pixel(a: &App, x: f32, y: f32) -> [u8; 3] {
    let b = a.bitmap();
    let (x, y) = ((x * a.scale) as usize, (y * a.scale) as usize);
    let o = (y * b.width as usize + x) * 4;
    [b.pixels[o + 2], b.pixels[o + 1], b.pixels[o]]
}

fn track_calls() -> Vec<(i32, i32, i32)> {
    fake::with(|h| h.track_art_calls.clone())
}

fn formats_of(script: &str) -> usize {
    fake::with(|h| h.formats.iter().filter(|s| *s == script).count())
}

#[test]
fn the_abi_names_the_two_tracks_as_the_header_does() {
    let h: String = include_str!("../../../component/src/mdplay_abi.h")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(h.contains(&format!("MDP_ART_PLAYING={},", ArtTrack::Playing as i32)));
    assert!(h.contains(&format!("MDP_ART_FOCUS={}", ArtTrack::Focus as i32)));
    assert!(h.contains("int32_tmdp_host_art_request_track(int32_twhich,int32_tsize);"));
}

#[test]
fn the_default_layout_draws_both_panes_not_their_names() {
    let mut a = playing(Some(fixtures::RGB));
    a.paint();
    let art = a.pane_rect(ART_ELEMENT).expect("the art pane shows");
    let (sq, cap) = art_square(art);
    assert!(sq.w > 100.0 && cap.is_some(), "{sq:?}");
    // The cover's middle is the picture, not the pane's tone.
    let ground = pixel(&a, art.x + 4.0, sq.cy());
    assert_ne!(pixel(&a, sq.cx(), sq.cy()), ground);
    assert!(matches!(a.panes.playing.shown(), Shown::Art(_)));
    // The Now playing pane read its lines and its cover.
    assert_eq!(a.panes.now[0], "A title");
    assert_eq!(a.panes.now[1], "An artist");
    assert_eq!(a.panes.now[3], "FLAC  ·  900 kbps");
    assert_eq!(a.panes.now[4], "0:30 / 3:20");
    assert_eq!(a.panes.caption, ("An album".into(), "Album artist".into()));
    let now = a
        .pane_rect(NOW_ELEMENT)
        .expect("the now playing tab is active");
    let c = now_cover(now).expect("room for the cover");
    assert_ne!(
        pixel(&a, c.cx(), c.cy()),
        pixel(&a, now.right() - 4.0, c.cy())
    );
}

#[test]
fn failing_covers_stay_quiet_on_playback_ticks_until_the_view_changes() {
    fake::reset();
    fake::play(2.0, 120.0, false);
    fake::with(|h| {
        h.pl = vec!["track".into(); 60];
        h.pl_keys = Some(vec!["Album".into(); 60]);
        h.pl_selected = vec![false; 60];
        h.np_texts
            .insert(KEY_SCRIPT.into(), "Album\tfile://x".into());
        h.art_fail = true;
    });
    let mut a = App::new(1.0, 1100, 700);
    let requests = || fake::with(|h| (h.art_calls.len(), h.track_art_calls.len()));
    a.event(host::EV_ART, host::EV_ART_RETRYABLE);
    let initial = requests();
    assert!(initial.0 > 0 && initial.1 >= 2, "{initial:?}");
    for _ in 0..20 {
        a.tick();
        a.event(host::EV_ART, host::EV_ART_RETRYABLE);
    }
    assert_eq!(requests(), initial);
    a.resize(1200, 750, 1.0);
    let retried = requests();
    assert!(retried.0 > initial.0 && retried.1 > initial.1);
    a.event(host::EV_ART, host::EV_ART_RETRYABLE);
    let rect = a.playlist_rect().unwrap();
    assert!(a.playlist.scroll_by(2, rect));
    a.reload_playlist();
    let scrolled = requests();
    assert!(scrolled.0 > retried.0 && scrolled.1 > retried.1);
    a.event(host::EV_ART, host::EV_ART_RETRYABLE);
    a.focus_changed(false);
    a.focus_changed(true);
    let focused = requests();
    assert!(focused.0 > scrolled.0 && focused.1 > scrolled.1);
    for event in [host::EV_NEW_TRACK, host::EV_PLAYLIST] {
        a.event(host::EV_ART, host::EV_ART_RETRYABLE);
        let before = requests();
        a.event(event, 0.0);
        let after = requests();
        assert!(after.0 > before.0 && after.1 > before.1, "event {event}");
    }
}

#[test]
fn a_playing_stream_without_art_draws_the_placeholder_in_both_panes() {
    let mut a = playing(None);
    fake::with(|h| {
        h.np_texts.insert(
            KEY_SCRIPT.into(),
            "Radio\thttps://radio.invalid/live".into(),
        )
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    a.event(host::EV_ART, 0.0);
    a.paint();
    assert_eq!(a.panes.playing.shown(), Shown::NoArt);
    assert_eq!(a.panes.now_art.shown(), Shown::NoArt);
    for sq in [
        art_square(a.pane_rect(ART_ELEMENT).unwrap()).0,
        now_cover(a.pane_rect(NOW_ELEMENT).unwrap()).unwrap(),
    ] {
        assert_eq!(pixel(&a, sq.x + 8.0, sq.y + 8.0), a.skin.pal.field);
        assert!(
            (0..sq.h as i32).any(|dy| pixel(&a, sq.cx(), sq.y + dy as f32) == a.skin.pal.faint)
        );
    }
}

#[test]
fn a_track_with_no_cover_draws_a_plain_field_and_nothing_playing_a_note() {
    let mut a = playing(None);
    assert_eq!(a.panes.playing.shown(), Shown::NoArt);
    a.paint();
    let art = a.pane_rect(ART_ELEMENT).expect("the art pane");
    let (sq, _) = art_square(art);
    assert_eq!(pixel(&a, sq.x + 20.0, sq.y + 20.0), a.skin.pal.field);
    // Stopped, nothing focused: no subject, the Now playing lines gone.
    fake::with(|h| h.state = 0);
    a.event(host::EV_STOP, 0.0);
    assert_eq!(a.panes.subject, None);
    assert_eq!(a.panes.now, <[String; 5]>::default());
    assert!(a.panes.art_shown().is_none());
}

#[test]
fn stopped_the_art_pane_shows_the_focused_track_and_follows_the_selection_when_asked() {
    fake::reset();
    fake::with(|h| {
        h.pl = vec!["one".into(), "two".into()];
        h.pl_selected = vec![false, true];
        h.pl_focus = 1;
        h.art.insert(1, fixtures::GREY.to_vec());
    });
    let mut a = App::new(1.0, 1100, 700);
    assert_eq!(a.panes.subject, Some(ArtTrack::Focus));
    assert!(
        track_calls().iter().any(|c| c.0 == 1),
        "{:?}",
        track_calls()
    );
    a.event(host::EV_ART, 0.0);
    assert!(matches!(a.panes.focus.shown(), Shown::Art(_)));
    // Playing: the playing track, unless the look says the selection.
    fake::play(1.0, 100.0, false);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.panes.subject, Some(ArtTrack::Playing));
    a.pane_command(CMD_FOLLOW_SELECTION);
    assert_eq!(a.look.art_follows, ArtFollows::Selection);
    assert_eq!(a.panes.subject, Some(ArtTrack::Focus));
    assert!(fake::with(|h| h.look.contains("art-pane selection")));
}

#[test]
fn the_time_event_reads_the_moving_lines_only_while_the_pane_shows_and_a_track_plays() {
    let mut a = playing(Some(fixtures::RGB));
    let before = formats_of(LIVE_SCRIPT);
    let track = formats_of(NOW_SCRIPT);
    a.event(host::EV_TIME, 31.0);
    assert_eq!(formats_of(LIVE_SCRIPT), before + 1, "shown and playing");
    assert_eq!(
        formats_of(NOW_SCRIPT),
        track,
        "the track's own lines are not read"
    );
    // Another tab in front: the pane is hidden and nothing is read for it.
    let stack = a.lay.stack_of(NOW_ELEMENT).expect("in a stack").0;
    assert!(a.lay.set_active(&stack, 1));
    let before = formats_of(LIVE_SCRIPT);
    a.event(host::EV_TIME, 32.0);
    assert_eq!(formats_of(LIVE_SCRIPT), before, "hidden");
    // Stopped: the stop reads nothing for a hidden pane either.
    fake::with(|h| h.state = 0);
    a.event(host::EV_STOP, 0.0);
    assert_eq!(formats_of(LIVE_SCRIPT), before);
}

#[test]
fn a_hidden_now_playing_pane_reads_its_text_when_its_tab_comes_to_the_front() {
    let mut a = playing(None);
    let stack = a.lay.stack_of(NOW_ELEMENT).expect("in a stack").0;
    a.lay.set_active(&stack, 1);
    fake::with(|h| {
        h.np_texts
            .insert(NOW_SCRIPT.into(), "Next\tSomeone\t".into());
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.panes.now[0], "A title", "not read while hidden");
    let hit = TabHit {
        path: stack,
        index: 0,
    };
    a.activate_tab(&hit);
    assert_eq!(a.panes.now[0], "Next");
}

#[test]
fn a_new_track_reads_its_cover_again_even_from_the_same_file() {
    let mut a = playing(Some(fixtures::RGB));
    let n = track_calls().len();
    a.refresh();
    assert_eq!(track_calls().len(), n, "a plain refresh asks nothing");
    a.event(host::EV_NEW_TRACK, 0.0);
    // The Album art pane's cover and the Now playing pane's own small one.
    assert_eq!(track_calls().len(), n + 2, "Repeat (track): asked again");
}

#[test]
fn the_window_activated_again_after_a_while_reads_every_cover_on_screen_again() {
    use std::time::{Duration, Instant};
    let mut a = playing(Some(fixtures::RGB));
    let t0 = Instant::now();
    // The window's first report is its creation, not an activation.
    let n = track_calls().len();
    a.focus_changed_at(true, t0);
    assert_eq!(track_calls().len(), n, "the first report reads nothing");
    a.focus_changed_at(false, t0);
    assert_eq!(track_calls().len(), n, "losing the keyboard reads nothing");
    // An Alt+Tab there and back.
    a.focus_changed_at(true, t0 + Duration::from_secs(1));
    assert_eq!(track_calls().len(), n, "a short trip away reads nothing");
    a.focus_changed_at(false, t0 + Duration::from_secs(2));
    a.focus_changed_at(true, t0 + Duration::from_secs(2) + AWAY_REREAD);
    assert_eq!(track_calls().len(), n + 2, "both panes' covers read again");
    a.focus_changed_at(true, t0 + Duration::from_secs(60));
    assert_eq!(track_calls().len(), n + 2, "only a change of focus counts");
}

#[test]
fn a_bigger_pane_asks_a_bigger_cover_in_steps() {
    let mut a = playing(Some(fixtures::RGB));
    let first = track_calls().last().expect("asked").1;
    assert_eq!(first as u32 % SIZE_STEP, 0);
    let n = track_calls().len();
    a.resize(1102, 700, 1.0);
    assert_eq!(track_calls().len(), n, "no step crossed: nothing asked");
    a.resize(2200, 1400, 1.0);
    let big = track_calls().last().expect("asked").1;
    assert!(big > first, "{big} > {first}");
    assert_eq!(ask_size(10_000.0, 1.0), host::ART_SIZE_MAX);
}

#[test]
fn the_cover_accent_comes_from_the_playing_track_without_an_art_column() {
    // A flat playlist (no groups): the column has no cover to give.
    let a = playing(Some(fixtures::RGB));
    assert!(a.look.uses_cover());
    assert!(a.playlist.playing_cover().is_none());
    assert!(a.cover.is_some(), "the accent read the pane's cover");
}

#[test]
fn the_art_column_is_hidden_and_sized_from_the_layout_menu_and_saved() {
    let mut a = playing(None);
    let level = a.build_edit_menu(crate::playlist::ELEMENT);
    assert!(level.nodes.iter().any(|n| n.label == "Album art column"));
    assert!(
        a.build_edit_menu(ART_ELEMENT)
            .nodes
            .iter()
            .any(|n| n.label == "Album art shows")
    );
    a.edit_command(crate::playlist::ELEMENT, CMD_COLUMN_OFF);
    assert_eq!(a.playlist.art_side(), 0.0);
    assert!(fake::with(|h| h.look.contains("art-column off")));
    a.edit_command(crate::playlist::ELEMENT, CMD_COLUMN_SIZE + 2);
    assert_eq!(a.playlist.art_side(), 128.0);
    assert!(fake::with(|h| h.look.contains("art-column 128")));
}

#[test]
fn a_right_click_on_the_art_pane_opens_its_menu_and_a_choice_is_kept() {
    let mut a = playing(None);
    let r = a.pane_rect(ART_ELEMENT).expect("the art pane");
    let (x, y) = (r.cx() as i32, r.cy() as i32);
    a.right_down(x, y);
    a.right_up(x, y, false);
    assert!(a.ctx.is_some() && a.pane_menu);
    a.choose_context(CMD_FOLLOW_SELECTION);
    assert!(!a.pane_menu && a.ctx.is_none());
    assert_eq!(a.look.art_follows, ArtFollows::Selection);
}

#[test]
fn the_look_reads_and_writes_the_column_and_the_panes_track() {
    use crate::look::Look;
    let l = Look::default();
    assert_eq!((l.art_column, l.art_follows), (88, ArtFollows::Playing));
    let text = l.to_text();
    assert!(text.contains("art-column 88") && text.contains("art-pane playing"));
    let l = Look::parse(&text.replace("art-column 88", "art-column off"));
    assert_eq!(l.art_column, 0);
    let l = Look::parse(
        &text
            .replace("art-column 88", "art-column 120")
            .replace("art-pane playing", "art-pane selection"),
    );
    assert_eq!((l.art_column, l.art_follows), (120, ArtFollows::Selection));
    // Out of reason: the default.
    for bad in ["art-column 9", "art-column 900", "art-column big"] {
        let l = Look::parse(&text.replace("art-column 88", bad));
        assert_eq!(l.art_column, 88, "{bad}");
    }
    let l = Look::parse(&text.replace("art-pane playing", "art-pane both"));
    assert_eq!(l.art_follows, ArtFollows::Playing);
}

#[test]
fn an_answer_for_a_track_no_longer_shown_is_dropped() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| {
        h.np_art = Some(fixtures::RGB.to_vec());
        h.art_pending = true;
    });
    let mut t = TrackArt::default();
    t.set_key(Some("a".into()));
    assert!(t.ask(ArtTrack::Playing, 128));
    assert!(!t.ask(ArtTrack::Playing, 128), "one on its way already");
    assert!(!t.take(), "still running");
    t.set_key(Some("b".into()));
    fake::with(|h| h.art_pending = false);
    assert!(!t.take(), "a's answer is not b's");
    assert_eq!(t.shown(), Shown::Waiting);
    assert_eq!(t.pending_len(), 0);
    assert_eq!(t.key(), Some("b"));
}

#[test]
fn contain_scales_a_small_picture_up_and_a_large_one_down() {
    assert_eq!(crate::art::contain(40, 40, 88.0), (88.0, 88.0));
    assert_eq!(crate::art::contain(40, 20, 88.0), (88.0, 44.0));
    assert_eq!(crate::art::contain(500, 1000, 88.0), (44.0, 88.0));
    assert_eq!(crate::art::contain(0, 10, 88.0), (0.0, 0.0));
}

#[test]
fn the_column_cache_asks_again_for_what_it_held_after_a_re_read() {
    use crate::art::{Art, ArtCache};
    let mut c = ArtCache::default();
    let art = Art {
        rgba: vec![0; 16],
        w: 2,
        h: 2,
        size: 2,
    };
    c.install("a".into(), art.clone());
    c.install_missing("b".into(), 2);
    assert!(!c.wants("a", 2) && !c.wants("b", 2));
    c.mark_stale();
    assert!(c.wants("a", 2) && c.wants("b", 2));
    assert!(c.get("a").is_some(), "drawn as it is meanwhile");
    c.asked(7, "a".into(), 2);
    assert!(!c.wants("a", 2), "on its way");
    c.install("a".into(), art);
    assert!(!c.wants("a", 2));
    // A cover gone on disk: its bytes go back with it.
    c.mark_stale();
    c.install_missing("a".into(), 2);
    assert!(c.missing("a"));
    assert_eq!(c.held_bytes(), 0);
}

#[test]
fn a_cover_smaller_than_the_column_fills_its_square() {
    use crate::playlist::{ART_PAD, ART_SIZE, ROW_H};
    fake::reset();
    fake::with(|h| {
        h.pl = vec!["one".into(), "two".into(), "three".into()];
        h.pl_selected = vec![false; 3];
        h.pl_keys = Some(vec!["Album".into(); 3]);
        // 40 x 40: under the column's 88 px.
        h.art.insert(0, fixtures::GREY.to_vec());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.event(host::EV_ART, 0.0);
    a.paint();
    let r = a.playlist_rect().expect("the playlist");
    let top = r.y + ROW_H + ART_PAD;
    // Just inside the square's corner, and just under the square (the album's pad rows).
    let corner = pixel(&a, r.x + ART_PAD + 4.0, top + 4.0);
    let below = pixel(&a, r.x + ART_PAD + 4.0, top + ART_SIZE + 4.0);
    assert_ne!(corner, below, "the picture reaches the square's corner");
}

// ---- the review's fixes (D-079) ----

/// A layout with the Album art pane as a tab behind the playlist, Now playing not in it.
fn art_in_a_tab(a: &mut App) -> Vec<usize> {
    let lay = Layout::parse("(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art)))")
        .expect("a valid layout");
    a.set_layout(lay);
    a.lay.stack_of(ART_ELEMENT).expect("in a stack").0
}

#[test]
fn the_art_pane_coming_back_into_view_reads_its_track_again() {
    let mut a = playing(Some(fixtures::RGB));
    let stack = art_in_a_tab(&mut a);
    // A new track while the pane is hidden: nothing of it is read.
    fake::with(|h| {
        h.np_texts
            .insert(CAPTION_SCRIPT.into(), "Next album	Someone".into())
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.panes.caption.0, "An album", "not read while hidden");
    a.activate_tab(&TabHit {
        path: stack,
        index: 1,
    });
    assert_eq!(
        a.panes.subject,
        Some(ArtTrack::Playing),
        "read when it shows"
    );
    assert_eq!(a.panes.caption.0, "Next album");
    assert!(a.panes.playing.pending_len() > 0 || a.panes.playing.has_pixels());
}

#[test]
fn an_unknown_reread_of_a_held_cover_can_be_asked_again() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| h.np_art = Some(fixtures::RGB.to_vec()));
    let mut t = TrackArt::default();
    t.set_key(Some("album".into()));
    assert!(t.ask(ArtTrack::Playing, 64));
    assert!(t.take());
    t.reread();
    assert!(t.ask(ArtTrack::Playing, 64));
    fake::with(|h| h.art_drop = true);
    assert!(!t.take());
    fake::with(|h| h.art_drop = false);
    assert!(t.ask(ArtTrack::Playing, 64));
}

#[test]
fn a_late_reread_cannot_overwrite_a_newer_answer() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    let mut t = TrackArt::default();
    t.set_key(Some("album".into()));
    t.reread();
    fake::with(|h| h.art_pending = true);
    assert!(t.ask(ArtTrack::Playing, 64));
    fake::with(|h| h.np_art = Some(fixtures::RGB.to_vec()));
    assert!(t.ask(ArtTrack::Playing, 256));
    let newer = t.pending.last().unwrap().id;
    fake::with(|h| h.track_pending.retain(|id| *id != newer));
    assert!(t.take());
    fake::with(|h| h.art_pending = false);
    assert!(!t.take());
    assert_eq!(t.held_size(), 256);
}

#[test]
fn a_smaller_answer_that_comes_last_does_not_replace_a_larger_cover() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| h.np_art = Some(fixtures::RGB.to_vec()));
    let mut t = TrackArt::default();
    t.keep_pixels(true);
    t.set_key(Some("album\ta".into()));
    // A small job asked first and a large one after; the worker answers the newest first.
    let small = host::art_request_track(ArtTrack::Playing, 64).expect("a job");
    assert!(t.ask(ArtTrack::Playing, 256));
    assert!(t.take());
    assert_eq!(t.held_size(), 256);
    t.pending.push(Job::front(small, "album\ta", 64, false));
    assert!(!t.take(), "the older, smaller answer is dropped");
    assert_eq!(t.held_size(), 256);
    assert!(matches!(t.shown(), Shown::Art(h) if h.w == 256));
}

#[test]
fn no_pane_showing_keeps_no_pixels_only_the_accent() {
    let mut a = playing(Some(fixtures::RGB));
    assert!(a.panes.playing.has_pixels() && a.panes.now_art.has_pixels());
    // Neither pane in the layout: the pixels go, the accent stays.
    a.set_layout(Layout::parse("(mdplay-layout 1 (slot playlist))").expect("a layout"));
    assert!(!a.panes.playing.has_pixels() && !a.panes.now_art.has_pixels());
    assert!(a.panes.accent().is_some(), "the accent is kept");
    // The Now playing pane's own cover is its size, not the art pane's.
    let a = playing(Some(fixtures::RGB));
    let now = a
        .pane_rect(NOW_ELEMENT)
        .and_then(now_cover)
        .expect("a cover");
    assert_eq!(a.panes.now_art.held_size(), ask_size(now.w, 1.0));
}

#[test]
fn the_accent_alone_asks_a_small_cover_and_keeps_no_pixels() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| {
        h.np_art = Some(fixtures::RGB.to_vec());
        h.layout = "(mdplay-layout 1 (slot playlist))".into();
    });
    let mut a = App::new(1.0, 1100, 700);
    assert!(
        track_calls().iter().any(|c| c.1 == ACCENT_SIZE as i32),
        "{:?}",
        track_calls()
    );
    a.event(host::EV_ART, 0.0);
    assert!(a.cover.is_some(), "the accent was read");
    assert!(!a.panes.playing.has_pixels());
}

#[test]
fn the_accent_comes_from_the_track_with_a_grouped_view_and_the_column_hidden() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| {
        h.pl = vec!["one".into(), "two".into()];
        h.pl_selected = vec![false; 2];
        h.pl_keys = Some(vec!["Album".into(); 2]);
        h.pl_playing = 0;
        h.art.insert(0, fixtures::RGB.to_vec());
        h.layout = "(mdplay-layout 1 (slot playlist))".into();
        let mut l = crate::look::Look::default();
        l.art_column = 0;
        h.look = l.to_text();
    });
    let mut a = App::new(1.0, 1100, 700);
    a.event(host::EV_ART, 0.0);
    assert!(a.playlist.playing_cover().is_none(), "no column");
    assert!(
        a.cover.as_ref().is_some_and(|(_, c)| c.is_some()),
        "{:?}",
        a.cover
    );
}

#[test]
fn no_accent_job_while_the_columns_own_cover_is_on_its_way() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| {
        h.pl = vec!["one".into(), "two".into()];
        h.pl_selected = vec![false; 2];
        h.pl_keys = Some(vec!["Album".into(); 2]);
        h.pl_playing = 0;
        h.art.insert(0, fixtures::RGB.to_vec());
        h.art_pending = true;
        h.layout = "(mdplay-layout 1 (slot playlist))".into();
    });
    let _a = App::new(1.0, 1100, 700);
    assert!(!fake::with(|h| h.art_calls.is_empty()), "the column asked");
    assert!(track_calls().is_empty(), "{:?}", track_calls());
}

#[test]
fn activation_reads_the_columns_covers_again_and_the_same_pixels_change_nothing() {
    use std::time::{Duration, Instant};
    fake::reset();
    fake::with(|h| {
        h.pl = vec!["one".into(), "two".into(), "three".into()];
        h.pl_selected = vec![false; 3];
        h.pl_keys = Some(vec!["Album".into(); 3]);
        h.art.insert(0, fixtures::RGB.to_vec());
    });
    let mut a = App::new(1.0, 1100, 700);
    a.event(host::EV_ART, 0.0);
    let t0 = Instant::now();
    a.focus_changed_at(true, t0);
    a.focus_changed_at(false, t0);
    let n = fake::with(|h| h.art_calls.len());
    a.focus_changed_at(true, t0 + AWAY_REREAD + Duration::from_secs(1));
    assert_eq!(
        fake::with(|h| h.art_calls.len()),
        n + 1,
        "the column's cover"
    );
    // Its answer is the same picture: nothing to repaint for it.
    assert!(
        !a.playlist.art_finished(a.playlist_rect()),
        "nothing new installed"
    );
}

#[test]
fn a_reread_while_the_tracks_job_is_on_its_way_asks_nothing_more() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| {
        h.np_art = Some(fixtures::RGB.to_vec());
        h.art_pending = true;
    });
    let mut t = TrackArt::default();
    t.set_key(Some("album\ta".into()));
    assert!(t.ask(ArtTrack::Playing, 128));
    t.reread();
    assert!(
        !t.ask(ArtTrack::Playing, 128),
        "the job on its way is the fresh answer"
    );
    // Its answer comes: no second job for the re-read after it.
    fake::with(|h| h.art_pending = false);
    assert!(t.take());
    assert!(
        !t.ask(ArtTrack::Playing, 128),
        "the re-read was that answer"
    );
}

#[test]
fn the_time_event_reads_nothing_while_the_window_is_minimized() {
    let mut a = playing(Some(fixtures::RGB));
    a.paint();
    let before = formats_of(LIVE_SCRIPT);
    a.set_window_hidden(true);
    a.dirty = false;
    a.panes_time();
    assert_eq!(formats_of(LIVE_SCRIPT), before);
    assert!(!a.dirty);
    // Shown again: the next time event reads the lines.
    a.set_window_hidden(false);
    a.panes_time();
    assert_eq!(formats_of(LIVE_SCRIPT), before + 1);
}

#[test]
fn another_albums_cover_is_not_kept_while_the_next_is_on_its_way() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| h.np_art = Some(fixtures::RGB.to_vec()));
    let mut t = TrackArt::default();
    t.keep_pixels(true);
    t.set_key(Some("one\ta".into()));
    t.ask(ArtTrack::Playing, 128);
    t.take();
    fake::with(|h| h.art_pending = true);
    // The same album: the cover stays while the next track's comes.
    t.set_key(Some("one\tb".into()));
    t.ask(ArtTrack::Playing, 128);
    assert!(matches!(t.shown(), Shown::Art(_)));
    // Another album: nothing until its own answer.
    t.set_key(Some("two\tc".into()));
    t.ask(ArtTrack::Playing, 128);
    assert_eq!(t.shown(), Shown::Waiting);
}

#[test]
fn the_panes_accent_is_keyed_by_its_album() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| h.np_art = Some(fixtures::RGB.to_vec()));
    let mut t = TrackArt::default();
    t.set_key(Some("one\ta".into()));
    t.ask(ArtTrack::Playing, 64);
    t.take();
    assert_eq!(t.accent().expect("answered").0, "one");
    t.set_key(Some("one\tb".into()));
    t.ask(ArtTrack::Playing, 64);
    t.take();
    assert_eq!(
        t.accent().expect("answered").0,
        "one",
        "the same album's key"
    );
}

#[test]
fn the_column_cache_holds_what_a_large_column_shows() {
    use crate::art::{Art, ArtCache};
    let mut c = ArtCache::default();
    let side = 512usize;
    c.set_budget(8 * side * side * 4);
    for k in 0..8 {
        let art = Art {
            rgba: vec![0; side * side * 4],
            w: side as u32,
            h: side as u32,
            size: side as u32,
        };
        c.install(format!("a{k}"), art);
    }
    assert!(
        (0..8).all(|k| c.get(&format!("a{k}")).is_some()),
        "none evicted"
    );
    // The playlist sizes it to the column: 256 px at 200% is 512 px thumbnails.
    fake::reset();
    fake::with(|h| {
        h.pl = (0..40).map(|i| format!("{i}")).collect();
        h.pl_selected = vec![false; 40];
        h.pl_keys = Some((0..40).map(|i| format!("Album {}", i / 4)).collect());
    });
    let mut a = App::new(2.0, 2200, 1400);
    a.look.art_column = 256;
    a.apply_art_column();
    a.reload_playlist();
    assert!(
        a.playlist.art_budget() >= 4 * 512 * 512 * 4,
        "{}",
        a.playlist.art_budget()
    );
}

#[test]
fn a_reread_that_finds_the_same_picture_changes_nothing() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| h.np_art = Some(fixtures::RGB.to_vec()));
    let mut t = TrackArt::default();
    t.keep_pixels(true);
    t.set_key(Some("album\ta".into()));
    t.ask(ArtTrack::Playing, 128);
    assert!(t.take());
    t.reread();
    assert!(t.ask(ArtTrack::Playing, 128), "asked again");
    assert!(!t.take(), "the same pixels: no repaint");
}

#[test]
fn an_answer_no_pane_wants_keeps_only_its_accent() {
    fake::reset();
    fake::play(1.0, 100.0, false);
    fake::with(|h| h.np_art = Some(fixtures::RGB.to_vec()));
    let mut t = TrackArt::default();
    t.keep_pixels(false);
    t.set_key(Some("album\ta".into()));
    t.ask(ArtTrack::Playing, 64);
    assert!(t.take());
    assert!(!t.has_pixels(), "no pixels made for nobody");
    assert!(t.accent().is_some_and(|(_, c)| c.is_some()));
}

#[test]
fn a_pane_hidden_from_the_panes_menu_reads_its_track_when_shown_again() {
    let mut a = playing(Some(fixtures::RGB));
    let mut hidden = a.lay.clone();
    assert!(hidden.set_hidden(ART_ELEMENT, true));
    a.set_layout(hidden);
    assert!(a.pane_rect(ART_ELEMENT).is_none());
    fake::with(|h| {
        h.np_texts
            .insert(CAPTION_SCRIPT.into(), "Next album\tSomeone".into())
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.panes.caption.0, "An album", "not read while hidden");
    let mut shown = a.lay.clone();
    assert!(shown.set_hidden(ART_ELEMENT, false));
    a.set_layout(shown);
    assert_eq!(a.panes.caption.0, "Next album");
}

#[test]
fn the_panes_one_of_several_choices_carry_the_radio_dot() {
    let a = playing(None);
    let nodes = a.pane_menu_nodes(ART_ELEMENT);
    let crate::ctxmenu::Entry::Sub(level) = &nodes[0].kind else {
        panic!("a submenu");
    };
    assert!(level.nodes.iter().all(|n| n.radio));
    assert!(level.nodes[0].checked && !level.nodes[1].checked);
}
