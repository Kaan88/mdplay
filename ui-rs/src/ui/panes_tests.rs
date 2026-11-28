//! The Album art and Now playing panes (D-066), the cover re-read (D-067) and small covers
//! scaled up (D-068), over the fake host.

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
    assert_eq!(track_calls().len(), n + 1, "Repeat (track): asked again");
}

#[test]
fn the_window_activated_again_reads_every_cover_on_screen_again() {
    let mut a = playing(Some(fixtures::RGB));
    a.set_focused(true);
    let n = track_calls().len();
    a.focus_changed(false);
    assert_eq!(track_calls().len(), n, "losing the keyboard reads nothing");
    a.focus_changed(true);
    assert_eq!(track_calls().len(), n + 1);
    a.focus_changed(true);
    assert_eq!(track_calls().len(), n + 1, "only a change of focus counts");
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
