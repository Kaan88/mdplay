//! Tests of the tooltips (D-064) and of the toolbar menus closing on deactivation (D-062).

use super::tip::{MENU_TIP, TipKey};
use super::*;
use crate::host::fake;

/// The shared tooltip's wait, which the tests' app keeps (win.rs gives the system's).
const WAIT: u64 = mdshared_ui::anim::document::TIP_DELAY.as_millis() as u64;

fn app() -> App {
    fake::reset();
    App::new(1.0, 1100, 700)
}

fn px(a: &App, x: f32, y: f32) -> [u8; 3] {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

fn at(a: &mut App, x: f32, y: f32) {
    a.mouse_move(x as i32, y as i32, false);
}

/// The clock moves `ms` and the tooltip timer fires, as win.rs fires it at the deadline.
fn wait(a: &mut App, ms: u64) {
    a.moving.clock.advance_ms(ms);
    a.tip_due();
}

/// An app over a playlist of one track whose title is longer than its column.
fn long_cell_app() -> App {
    fake::reset();
    fake::with(|h| {
        h.pl = vec!["one".into()];
        let title = "A title much longer than the title column could ever show at this width";
        for (script, text) in crate::playlist::columns::SCRIPTS.iter().zip([
            "Artist - Album".to_string(),
            "1".to_string(),
            title.to_string(),
            "3:00".to_string(),
        ]) {
            h.pl_cols
                .entry(script.to_str().expect("ASCII").to_string())
                .or_default()
                .push(text);
        }
        h.pl_selected = vec![false];
        h.pl_focus = -1;
        h.pl_playing = -1;
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.paint();
    a
}

/// The title cell of the first row: its middle, and a point at its left end.
fn title_cell(a: &App) -> Rect {
    let r = a.playlist_rect().expect("the view");
    let spans = crate::playlist::columns::spans(&crate::playlist::columns::COLUMNS, r.x, r.w);
    let (x, w) = spans[3];
    let row = a.playlist.item_rect(r, 0).expect("the first row shows");
    Rect::new(x, row.y, w, row.h)
}

#[test]
fn a_toolbar_button_shows_its_name_after_the_wait_and_not_before() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Next as usize];
    at(&mut a, b.cx(), b.cy());
    assert!(a.tip_deadline().is_some(), "a tip waits");
    a.dirty = false;
    wait(&mut a, WAIT - 1);
    assert_eq!(a.tip_shown(), None, "not before the wait");
    assert!(!a.dirty, "and nothing is drawn for it");
    wait(&mut a, 1);
    assert_eq!(a.tip_shown(), Some("Next"));
    assert!(a.dirty, "the tip is drawn");
    assert_eq!(a.tip_deadline(), None, "a tip that shows arms nothing");
}

#[test]
fn each_icon_button_and_the_menu_button_say_what_they_are() {
    let mut a = app();
    let lay = a.geom();
    let mut seen = Vec::new();
    for item in [
        ToolItem::Stop,
        ToolItem::Play,
        ToolItem::Previous,
        ToolItem::Random,
    ] {
        let b = lay.buttons[item as usize];
        at(&mut a, 5.0, 690.0);
        at(&mut a, b.cx(), b.cy());
        wait(&mut a, WAIT);
        seen.push(a.tip_shown().map(str::to_string));
    }
    at(&mut a, 5.0, 690.0);
    at(&mut a, lay.menu.cx(), lay.menu.cy());
    wait(&mut a, WAIT);
    seen.push(a.tip_shown().map(str::to_string));
    let want = ["Stop", "Play/Pause", "Previous", "Random", MENU_TIP];
    assert_eq!(seen, want.map(|s| Some(s.to_string())));
}

#[test]
fn the_wait_starts_again_while_the_pointer_moves_on_the_button() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    wait(&mut a, WAIT - 100);
    at(&mut a, b.cx() + 2.0, b.cy());
    wait(&mut a, 150);
    assert_eq!(
        a.tip_shown(),
        None,
        "the wait counts from the pointer coming to rest"
    );
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some("Stop"));
}

#[test]
fn a_neighbour_shows_its_tip_at_once_and_leaving_the_buttons_hides_it() {
    let mut a = app();
    let lay = a.geom();
    let stop = lay.buttons[ToolItem::Stop as usize];
    let play = lay.buttons[ToolItem::Play as usize];
    at(&mut a, stop.cx(), stop.cy());
    wait(&mut a, WAIT);
    at(&mut a, play.cx(), play.cy());
    assert_eq!(a.tip_shown(), Some("Play/Pause"), "at once");
    a.dirty = false;
    at(&mut a, 5.0, 690.0);
    assert_eq!(a.tip_shown(), None);
    assert!(a.dirty, "the tip's pixels go");
    assert_eq!(a.tip_deadline(), None, "nothing waits over nothing");
}

#[test]
fn a_pointer_at_rest_over_nothing_with_a_tip_arms_no_timer() {
    let mut a = app();
    // The status bar, the seek bar's row, an empty playlist view: no tip anywhere.
    for y in [690.0, 300.0] {
        at(&mut a, 600.0, y);
        assert_eq!(a.tip_deadline(), None, "at y {y}");
    }
}

#[test]
fn a_press_hides_the_tip_and_the_pressed_button_shows_none_until_the_pointer_leaves() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    wait(&mut a, WAIT);
    assert!(a.tip_shown().is_some());
    a.mouse_down(b.cx() as i32, b.cy() as i32);
    assert_eq!(a.tip_shown(), None, "a press hides it");
    a.mouse_up(b.cx() as i32, b.cy() as i32);
    at(&mut a, b.cx() + 1.0, b.cy());
    assert_eq!(a.tip_deadline(), None, "none on the button just pressed");
    at(&mut a, 5.0, 690.0);
    at(&mut a, b.cx(), b.cy());
    assert!(a.tip_deadline().is_some(), "back again after leaving");
}

#[test]
fn a_key_the_wheel_leaving_the_window_and_deactivation_hide_the_tip() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Stop as usize];
    let show = |a: &mut App| {
        at(a, 5.0, 690.0);
        at(a, b.cx(), b.cy());
        wait(a, WAIT);
        assert!(a.tip_shown().is_some());
    };
    show(&mut a);
    a.key_down(0x41, Mods::NONE);
    assert_eq!(a.tip_shown(), None, "a key");
    show(&mut a);
    a.wheel(b.cx() as i32, b.cy() as i32, 1.0);
    assert_eq!(a.tip_shown(), None, "the wheel");
    show(&mut a);
    a.mouse_leave();
    assert_eq!(a.tip_shown(), None, "leaving");
    show(&mut a);
    a.close_popups_on_deactivate();
    assert_eq!(a.tip_shown(), None, "deactivation");
}

#[test]
fn an_open_menu_has_no_tips_under_it() {
    let mut a = app();
    let lay = a.geom();
    let (x, y) = (lay.menu.cx(), lay.menu.cy());
    a.mouse_move(x as i32, y as i32, false);
    a.mouse_down(x as i32, y as i32);
    a.mouse_up(x as i32, y as i32);
    assert!(a.menu.is_some());
    let b = lay.buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    assert_eq!(a.tip_deadline(), None);
}

#[test]
fn a_shown_tip_is_drawn_over_the_window_under_its_button() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Next as usize];
    at(&mut a, b.cx(), b.cy());
    a.paint();
    let below = (b.cx(), b.bottom() + 15.0);
    let before = px(&a, below.0, below.1);
    wait(&mut a, WAIT);
    a.paint();
    let after = px(&a, below.0, below.1);
    assert_ne!(
        before, after,
        "the bubble covers the place under the button"
    );
}

#[test]
fn a_playlist_tab_whose_name_is_cut_shows_it_whole_and_one_that_fits_has_none() {
    fake::reset();
    fake::fake_playlists(2);
    let long = "A playlist with a name far too long for its tab";
    fake::with(|h| h.pls[1].name = long.to_string());
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let strip = a.pls_strip_rect().expect("the strip");
    let short = a.playlists.tab_rect(strip, 0);
    at(&mut a, short.cx(), short.cy());
    assert_eq!(a.tip_deadline(), None, "List 0 fits");
    let cut = a.playlists.tab_rect(strip, 1);
    at(&mut a, cut.cx(), cut.cy());
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some(long));
}

#[test]
fn a_tab_stack_title_cut_by_a_narrow_stack_shows_whole() {
    let mut a = app();
    let text = "(mdplay-layout 1 (split h 0.15 100 0.85 200 \
        (tabs 0 (slot now-playing) (slot properties) (slot console)) (slot playlist)))";
    a.set_layout(Layout::parse(text).expect("a layout"));
    let solved = a.lay.solve(a.main_rect());
    let SolvedKind::Tabs { tabs, .. } = &solved.find(&[0]).expect("the stack").kind else {
        panic!("a tab stack");
    };
    let r = tabs[0];
    at(&mut a, r.cx(), r.cy());
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some("Now playing"));
    assert!(matches!(
        a.tip.shown().map(|o| &o.key),
        Some(TipKey::StackTab(p, 0)) if p == &[0]
    ));
}

#[test]
fn a_cell_its_column_cuts_shows_its_whole_text_and_one_that_fits_has_none() {
    let mut a = long_cell_app();
    let title = title_cell(&a);
    at(&mut a, title.cx(), title.cy());
    wait(&mut a, WAIT);
    assert_eq!(
        a.tip_shown(),
        Some("A title much longer than the title column could ever show at this width")
    );
    // The duration beside it fits: moving there hides the tip, and nothing waits.
    let r = a.playlist_rect().expect("the view");
    let spans = crate::playlist::columns::spans(&crate::playlist::columns::COLUMNS, r.x, r.w);
    let (dx, dw) = spans[4];
    at(&mut a, dx + dw / 2.0, title.cy());
    assert_eq!(a.tip_shown(), None);
    assert_eq!(a.tip_deadline(), None);
}

// ---- the toolbar's menus on deactivation (D-062) ----

#[test]
fn deactivation_closes_the_order_dropdown() {
    let mut a = app();
    let o = a.geom().order;
    a.mouse_move(o.cx() as i32, o.cy() as i32, false);
    a.mouse_down(o.cx() as i32, o.cy() as i32);
    a.mouse_up(o.cx() as i32, o.cy() as i32);
    assert!(a.menu.is_some(), "the dropdown opened");
    a.dirty = false;
    a.close_popups_on_deactivate();
    assert!(a.menu.is_none(), "it closed");
    assert!(a.dirty, "and its pixels go");
    assert!(a.pending.is_empty(), "nothing chosen");
}

#[test]
fn deactivation_closes_the_main_menu() {
    let mut a = app();
    let m = a.geom().menu;
    a.mouse_move(m.cx() as i32, m.cy() as i32, false);
    a.mouse_down(m.cx() as i32, m.cy() as i32);
    a.mouse_up(m.cx() as i32, m.cy() as i32);
    assert_eq!(a.menu_kind(), Some(MenuKind::Main));
    a.close_popups_on_deactivate();
    assert!(a.menu.is_none());
    assert!(!a.editing, "nothing chosen");
}

// ---- the review's fixes (D-064) ----

/// An app with the Stop button's tip showing.
fn tip_showing() -> (App, Rect) {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some("Stop"));
    (a, b)
}

#[test]
fn a_shown_tip_is_cut_out_of_the_hosted_elements_and_not_once_gone() {
    let (mut a, _) = tip_showing();
    a.paint();
    let cut = a.tip_cut().expect("the tip's place");
    assert!(
        a.popup_cuts().contains(&cut),
        "a hosted window does not cover it"
    );
    at(&mut a, 5.0, 690.0);
    a.paint();
    assert_eq!(a.tip_cut(), None);
    assert!(!a.popup_cuts().contains(&cut));
}

#[test]
fn no_spectrum_or_seek_step_paints_alone_while_a_tip_shows() {
    let (mut a, _) = tip_showing();
    a.paint();
    a.vis.pending = true;
    assert!(
        !a.vis_alone(),
        "the spectrum's pane would paint over the tip"
    );
    a.vis.pending = false;
    a.seek_pending = true;
    assert!(!a.seek_alone(), "the bar's row would paint over the tip");
    // Without the tip, the same frames are the pane's alone.
    a.tip_hide();
    a.paint();
    a.vis.pending = true;
    assert!(a.vis_alone());
    a.vis.pending = false;
    a.seek_pending = true;
    assert!(a.seek_alone());
}

#[test]
fn foobar2000_moving_or_renaming_what_a_tip_names_hides_it_and_the_time_does_not() {
    for kind in [
        host::EV_NEW_TRACK,
        host::EV_STOP,
        host::EV_PLAYLIST,
        host::EV_PLAYLISTS,
        host::EV_GROUPS,
    ] {
        let (mut a, _) = tip_showing();
        a.event(kind, 0.0);
        assert_eq!(a.tip_shown(), None, "event {kind}");
    }
    for kind in [host::EV_TIME, host::EV_ART, host::EV_SELECTION] {
        let (mut a, _) = tip_showing();
        a.event(kind, 0.0);
        assert_eq!(a.tip_shown(), Some("Stop"), "event {kind}");
    }
    let (mut a, _) = tip_showing();
    a.resize(1000, 600, 1.0);
    assert_eq!(a.tip_shown(), None, "a resize");
    let (mut a, _) = tip_showing();
    a.show_playing_row();
    assert_eq!(a.tip_shown(), None, "the view brought to the playing row");
}

#[test]
fn a_right_middle_or_double_press_hides_the_tip_and_blocks_the_button() {
    let presses: [fn(&mut App, i32, i32); 3] = [
        |a, x, y| a.right_down(x, y),
        |a, x, y| a.middle_down(x, y),
        |a, x, y| a.double_click_mods(x, y, Mods::NONE),
    ];
    for (n, press) in presses.into_iter().enumerate() {
        let (mut a, b) = tip_showing();
        press(&mut a, b.cx() as i32, b.cy() as i32);
        assert_eq!(a.tip_shown(), None, "press {n}");
        at(&mut a, b.cx() + 1.0, b.cy());
        assert_eq!(
            a.tip_deadline(),
            None,
            "press {n}: none until the pointer leaves"
        );
    }
}

#[test]
fn nothing_has_a_tip_during_a_rename_while_editing_or_with_a_button_held() {
    let b = |a: &App| a.geom().buttons[ToolItem::Stop as usize];
    // A playlist's name being edited.
    fake::reset();
    fake::fake_playlists(2);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.start_rename(1, true);
    assert!(a.rename.is_some());
    let r = b(&a);
    at(&mut a, r.cx(), r.cy());
    assert_eq!(a.tip_deadline(), None, "a rename");
    // Layout Editing Mode.
    let mut a = app();
    a.editing = true;
    let r = b(&a);
    at(&mut a, r.cx(), r.cy());
    assert_eq!(a.tip_deadline(), None, "editing");
    // A tab held and dragged over the toolbar: the left button is down.
    fake::reset();
    fake::fake_playlists(3);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let t = {
        let s = a.pls_strip_rect().expect("the strip");
        a.playlists.tab_rect(s, 1)
    };
    a.mouse_move(t.cx() as i32, t.cy() as i32, false);
    a.mouse_down(t.cx() as i32, t.cy() as i32);
    let r = b(&a);
    a.mouse_move(r.cx() as i32, r.cy() as i32, true);
    assert_eq!(a.tip_deadline(), None, "a held drag");
}

#[test]
fn the_hover_time_read_again_keeps_a_waiting_tip() {
    let mut a = app();
    let b = a.geom().buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    assert!(a.tip_deadline().is_some());
    a.set_tip_delay(100);
    assert!(a.tip_deadline().is_some(), "still waiting");
    at(&mut a, 5.0, 690.0);
    at(&mut a, b.cx(), b.cy());
    wait(&mut a, 100);
    assert_eq!(a.tip_shown(), Some("Stop"), "the new time");
}

// ---- the column header (D-058) and the status bar's segments (D-074) ----

#[test]
fn a_column_name_the_header_cuts_shows_whole_and_one_that_fits_has_none() {
    // The playlist alone in a narrow window: Artist/album at its least width is cut.
    let mut a = long_cell_app();
    a.set_layout(Layout::parse("(mdplay-layout 1 (slot playlist))").expect("a layout"));
    a.resize(300, 500, 1.0);
    a.reload_playlist();
    a.paint();
    let head = a.playlist_head_rect().expect("the column header");
    let list = a.playlist_rect().expect("the rows");
    let k = |a: &App, x: f32| a.playlist.head_column_at(list, x);
    let artist = (list.x..list.right())
        .step_by_f(1.0)
        .find(|x| k(&a, *x) == Some(1));
    let x = artist.expect("Artist/album has a place") + 2.0;
    at(&mut a, x, head.cy());
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some("Artist/album"));
    // Duration fits its 64 px.
    let dur = (list.x..list.right())
        .step_by_f(1.0)
        .find(|x| k(&a, *x) == Some(4));
    at(&mut a, dur.expect("Duration has a place") + 10.0, head.cy());
    assert_eq!(a.tip_shown(), None);
    assert_eq!(a.tip_deadline(), None);
}

/// Steps through a range of logical px.
trait StepF {
    fn step_by_f(self, by: f32) -> Box<dyn Iterator<Item = f32>>;
}

impl StepF for std::ops::Range<f32> {
    fn step_by_f(self, by: f32) -> Box<dyn Iterator<Item = f32>> {
        let (from, to) = (self.start, self.end);
        Box::new(
            (0..)
                .map(move |i| from + i as f32 * by)
                .take_while(move |x| *x < to),
        )
    }
}

#[test]
fn a_status_text_the_bar_cuts_shows_whole_and_one_that_fits_has_none() {
    fake::reset();
    let mut a = App::new(1.0, 700, 400);
    a.paint();
    let bar = a.geom().status;
    at(&mut a, bar.x + 30.0, bar.cy());
    assert_eq!(a.tip_deadline(), None, "Playback stopped. fits");
    let long = "A menu hint long enough that a 700 px window's status bar has to cut it short, \
                and then some more words after that so it is cut for certain";
    a.set_status_override(Some(long.into()));
    a.paint();
    at(&mut a, bar.x + 40.0, bar.cy());
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some(long));
}

// ---- the fade and the seek bar's time (D-130, D-131) ----

/// An app whose paints move as the look's motion says (motion stays off in the other tests).
fn moving_app(speed: mdshared_ui::appearance::Speed) -> App {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.moving.in_tests = true;
    a.look.base.motion = speed;
    a.apply_look();
    a.mouse_move(0, 600, false);
    a.paint();
    a
}

/// The pixels of `r` in a frame `w` px wide (`h` high).
fn region_of(pixels: &[u8], w: usize, h: usize, r: Rect) -> Vec<u8> {
    let (x0, y0) = (r.x.max(0.0) as usize, r.y.max(0.0) as usize);
    let x1 = (r.right() as usize).min(w);
    let y1 = (r.bottom() as usize).min(h);
    let mut v = Vec::new();
    for y in y0..y1 {
        let row = y * w * 4;
        v.extend_from_slice(&pixels[row + x0 * 4..row + x1 * 4]);
    }
    v
}

/// The pixels of `r` in the bitmap.
fn region(a: &App, r: Rect) -> Vec<u8> {
    let b = a.bitmap();
    region_of(&b.pixels, b.width as usize, b.height as usize, r)
}

/// Paints every 10 ms for `ms`.
fn frames(a: &mut App, ms: u64) {
    for _ in 0..ms / 10 {
        a.moving.clock.advance_ms(10);
        a.frame_due();
        a.paint();
    }
}

#[test]
fn a_tip_fades_in_and_out_quickly_and_no_frame_is_asked_once_it_has() {
    let mut a = moving_app(mdshared_ui::appearance::Speed::Fluent);
    let b = a.geom().buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    a.paint();
    let before = a.bitmap().pixels.clone();
    wait(&mut a, WAIT);
    assert_eq!(a.tip_shown(), Some("Stop"));
    a.paint();
    let r = a.tip_drawn.expect("the tip is on its way in");
    assert!(a.next_frame().is_some(), "a frame is asked while it fades");
    frames(&mut a, 40);
    let half = region(&a, r);
    frames(&mut a, 200);
    let full = region(&a, r);
    assert_eq!(a.next_frame(), None, "at rest nothing is asked");
    let gone = region_of(&before, 1100, 700, r);
    assert_ne!(half, full, "part way in at 40 ms");
    assert_ne!(half, gone, "and not still absent");
    // It goes as it came: still drawn as it leaves, then gone, and nothing asked after.
    at(&mut a, 5.0, 690.0);
    a.paint();
    frames(&mut a, 40);
    assert!(
        a.tip_cut().is_some(),
        "still cut out of the hosted windows as it fades"
    );
    let leaving = region(&a, r);
    assert_ne!(leaving, full);
    assert_ne!(leaving, gone);
    frames(&mut a, 200);
    assert_eq!(a.tip_drawn, None);
    assert_eq!(region(&a, r), gone, "gone, to the pixel");
    assert_eq!(a.next_frame(), None, "and the timer stops");
}

#[test]
fn with_motion_off_a_tip_comes_and_goes_in_one_paint_and_asks_no_frame() {
    let mut a = moving_app(mdshared_ui::appearance::Speed::Off);
    let b = a.geom().buttons[ToolItem::Stop as usize];
    at(&mut a, b.cx(), b.cy());
    a.paint();
    let gone = a.bitmap().pixels.clone();
    wait(&mut a, WAIT);
    a.paint();
    assert!(a.tip_drawn.is_some());
    assert_eq!(a.next_frame(), None, "no fade, no frame");
    let full = a.bitmap().pixels.clone();
    assert_ne!(full, gone);
    // The same pixels as a still test's tip (D-064's): the bubble at full presence.
    let mut still = app();
    at(&mut still, b.cx(), b.cy());
    wait(&mut still, WAIT);
    still.paint();
    assert_eq!(
        still.bitmap().pixels,
        full,
        "at rest a faded tip is the plain bubble"
    );
    at(&mut a, 5.0, 690.0);
    a.paint();
    assert_eq!(a.tip_drawn, None, "gone in one paint");
    assert_eq!(a.next_frame(), None);
}

/// A playing app, the pointer over the seek bar at `f` of its track.
fn over_seek(f: f32) -> (App, Rect) {
    fake::reset();
    fake::play(61.0, 245.0, false);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.paint();
    let track = a.geom().seek.inset(6.0);
    let x = track.x + track.w * f;
    let y = a.geom().seek.cy();
    a.dirty = false;
    at(&mut a, x, y);
    (a, track)
}

fn drawn_text(a: &App) -> Option<String> {
    a.tip_fade.alive().map(|t| t.text.clone())
}

#[test]
fn the_seek_bar_shows_the_time_under_the_pointer_at_once_and_follows_it() {
    let (mut a, track) = over_seek(0.5);
    assert!(a.dirty, "drawn at once, with no wait");
    assert_eq!(a.tip_deadline(), None, "nothing waits for it");
    a.paint();
    let want = a
        .seek_pos_at(&a.geom(), track.x + track.w * 0.5)
        .expect("a time");
    assert_eq!(drawn_text(&a), Some(fmt_time(want)));
    let first = a.tip_drawn.expect("drawn");
    let y = a.geom().seek.cy();
    assert!(first.y > y, "under the bar");
    // Along the bar: another time, the bubble moved with the pointer.
    a.dirty = false;
    at(&mut a, track.x + track.w * 0.25, y);
    assert!(a.dirty);
    a.paint();
    let want = a
        .seek_pos_at(&a.geom(), track.x + track.w * 0.25)
        .expect("a time");
    assert_eq!(drawn_text(&a), Some(fmt_time(want)));
    assert!(
        a.tip_drawn.expect("drawn").x < first.x,
        "it follows the pointer"
    );
    // Off the bar it goes.
    at(&mut a, 5.0, 690.0);
    a.paint();
    assert_eq!(a.tip_drawn, None);
}

#[test]
fn the_seek_time_follows_a_drag_and_shows_where_it_will_seek() {
    let (mut a, track) = over_seek(0.5);
    let y = a.geom().seek.cy();
    a.mouse_down((track.x + track.w * 0.5) as i32, y as i32);
    a.mouse_move((track.x + track.w * 0.8) as i32, y as i32, true);
    a.paint();
    let to = a.seek_drag.expect("a drag");
    assert_eq!(drawn_text(&a), Some(fmt_time(to)));
    // Dragged past the end, the bubble stays on the track and says the end.
    a.mouse_move((track.right() + 300.0) as i32, y as i32, true);
    a.paint();
    assert_eq!(drawn_text(&a), Some(fmt_time(a.seek_drag.expect("held"))));
    let r = a.tip_drawn.expect("drawn");
    assert!(r.x < track.right(), "held over the track");
    // The window told the pointer left while the drag holds (a posted leave, a capture lost
    // late): the bubble stays over the drag's time, not at the track's start.
    a.mouse_move((track.x + track.w * 0.6) as i32, y as i32, true);
    a.paint();
    let held = a.tip_drawn.expect("drawn");
    a.mouse_leave();
    a.paint();
    assert_eq!(drawn_text(&a), Some(fmt_time(a.seek_drag.expect("held"))));
    assert_eq!(a.tip_drawn, Some(held), "where the thumb is");
}

#[test]
fn a_stopped_or_unseekable_track_has_no_seek_time() {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.paint();
    let s = a.geom().seek;
    at(&mut a, s.cx(), s.cy());
    a.paint();
    assert_eq!(a.tip_drawn, None, "stopped");
    // A stream: playing, no length.
    fake::play(10.0, 0.0, false);
    a.refresh();
    at(&mut a, s.cx() + 3.0, s.cy());
    a.paint();
    assert_eq!(a.tip_drawn, None, "no length");
}

#[test]
fn while_the_seek_time_shows_no_seek_step_paints_alone() {
    let (mut a, _) = over_seek(0.5);
    a.paint();
    assert!(a.tip_drawn.is_some());
    a.seek_pending = true;
    a.dirty = false;
    assert!(!a.seek_alone(), "the bubble would be drawn over");
}

// ---- the review's fixes (D-133) ----

#[test]
fn a_stopped_or_unseekable_track_has_no_seek_time_to_show() {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    assert!(!a.seek_tip_on(), "stopped");
    // A stream: playing and seekable, with no length.
    fake::play(10.0, 0.0, false);
    a.refresh();
    assert!(a.st.play.playing && a.st.play.seekable);
    assert!(!a.seek_tip_on(), "no length");
    // Not seekable, with a length.
    fake::play(10.0, 180.0, false);
    fake::with(|h| h.state &= !4);
    a.refresh();
    assert!(a.st.play.playing && !a.st.play.seekable);
    assert!(!a.seek_tip_on(), "not seekable");
    fake::play(10.0, 180.0, false);
    a.refresh();
    assert!(a.seek_tip_on());
}

/// `over_seek` painted with the time showing.
fn seek_time_showing() -> App {
    let (mut a, _) = over_seek(0.5);
    a.paint();
    assert!(drawn_text(&a).is_some(), "the seek time shows");
    a
}

/// Something that hides a tip, named.
type Hider = (&'static str, fn(&mut App));

#[test]
fn what_hides_a_tip_hides_the_seek_time_until_the_pointer_moves_on_the_bar() {
    let hiders: [Hider; 5] = [
        ("a key", |a| {
            a.key_down(0x41, Mods::NONE);
        }),
        ("the wheel", |a| {
            let s = a.geom().seek;
            a.wheel(s.cx() as i32, s.cy() as i32, 1.0);
        }),
        ("a resize", |a| a.resize(1100, 700, 1.0)),
        ("a new track", |a| a.event(host::EV_NEW_TRACK, 0.0)),
        ("deactivation", |a| a.close_popups_on_deactivate()),
    ];
    for (what, hide) in hiders {
        let mut a = seek_time_showing();
        let (x, y) = a.last_pointer;
        a.dirty = false;
        hide(&mut a);
        assert!(a.dirty, "{what}: a paint to take it away");
        a.paint();
        assert_eq!(drawn_text(&a), None, "{what}");
        a.paint();
        assert_eq!(drawn_text(&a), None, "{what}: and it stays away");
        // The pointer moves on the bar: it is back.
        at(&mut a, x + 4.0, y);
        assert!(a.dirty, "{what}");
        a.paint();
        assert!(drawn_text(&a).is_some(), "{what}: back on a move");
    }
}

#[test]
fn a_seek_drag_lost_takes_its_time_away_until_the_pointer_moves() {
    let (mut a, track) = over_seek(0.5);
    let y = a.geom().seek.cy();
    a.mouse_down((track.x + track.w * 0.5) as i32, y as i32);
    a.mouse_move((track.x + track.w * 0.7) as i32, y as i32, true);
    a.paint();
    assert!(drawn_text(&a).is_some(), "the drag's time");
    // The capture is lost (Alt+Tab, another window took the mouse).
    a.cancel_drag();
    a.paint();
    assert_eq!(a.seek_drag, None);
    assert_eq!(
        drawn_text(&a),
        None,
        "not the hover time where the drag was"
    );
    a.mouse_move((track.x + track.w * 0.7) as i32 + 3, y as i32, false);
    a.paint();
    assert!(drawn_text(&a).is_some(), "back on the next move");
}

#[test]
fn a_seek_drag_whose_release_was_missed_shows_the_hover_time_from_the_next_move() {
    let (mut a, track) = over_seek(0.5);
    let y = a.geom().seek.cy();
    a.mouse_down((track.x + track.w * 0.5) as i32, y as i32);
    a.mouse_move((track.x + track.w * 0.7) as i32, y as i32, true);
    a.paint();
    // A move with the button up: the drag is cancelled by that move, quiet until the next.
    a.mouse_move((track.x + track.w * 0.6) as i32, y as i32, false);
    a.paint();
    assert_eq!(a.seek_drag, None);
    assert_eq!(drawn_text(&a), None);
    a.mouse_move((track.x + track.w * 0.6) as i32 + 2, y as i32, false);
    a.paint();
    assert!(drawn_text(&a).is_some());
}

#[test]
fn a_seek_time_fading_out_goes_at_once_under_a_popup_or_the_look_dialog() {
    for look in [false, true] {
        let mut a = moving_app(mdshared_ui::appearance::Speed::Fluent);
        fake::play(61.0, 245.0, false);
        a.refresh();
        a.paint();
        let s = a.geom().seek;
        at(&mut a, s.cx(), s.cy());
        a.paint();
        frames(&mut a, 200);
        assert!(drawn_text(&a).is_some(), "shown, at rest");
        if look {
            a.open_look();
        } else {
            let l = a.geom();
            a.mouse_down(l.menu.cx() as i32, l.menu.cy() as i32);
            a.mouse_up(l.menu.cx() as i32, l.menu.cy() as i32);
            assert!(a.menu.is_some(), "the ☰ menu");
        }
        a.paint();
        assert_eq!(a.tip_drawn, None, "look {look}: not drawn over the popup");
        assert_eq!(a.tip_fade.alive(), None, "look {look}: nor left to fade");
        assert_eq!(a.tip_cut(), None);
    }
}

#[test]
fn with_a_popup_open_the_pointer_on_the_bar_shows_no_seek_time() {
    let mut a = seek_time_showing();
    a.open_look();
    a.paint();
    // The pointer still on the bar under the dialog.
    a.hover = Hit::Seek;
    a.seek_tip_quiet = false;
    assert_eq!(a.tip_want(&a.geom()), None);
}

#[test]
fn in_layout_editing_mode_the_bar_shows_no_seek_time_and_a_move_there_paints_nothing() {
    let mut a = seek_time_showing();
    a.enter_edit();
    a.paint();
    assert_eq!(drawn_text(&a), None);
    let (x, y) = a.last_pointer;
    at(&mut a, x + 3.0, y);
    a.paint();
    at(&mut a, x + 6.0, y);
    a.paint();
    a.dirty = false;
    at(&mut a, x + 9.0, y);
    assert!(!a.dirty, "nothing to draw there");
    a.paint();
    assert_eq!(drawn_text(&a), None);
}

#[test]
fn a_move_along_the_bar_paints_only_when_the_time_or_its_place_changes() {
    let mut a = seek_time_showing();
    let (x, y) = a.last_pointer;
    // Up and down on the same column: the same time in the same place.
    a.dirty = false;
    at(&mut a, x, y + 1.0);
    assert!(!a.dirty, "the same bubble");
    at(&mut a, x + 5.0, y);
    assert!(a.dirty, "it moves");
}

#[test]
fn a_volume_drag_across_the_seek_bar_shows_no_seek_time() {
    let (mut a, track) = over_seek(0.5);
    let v = a.geom().volume;
    a.mouse_down(v.cx() as i32, v.cy() as i32);
    assert!(a.vol_drag);
    let y = a.geom().seek.cy();
    a.mouse_move((track.x + track.w * 0.5) as i32, y as i32, true);
    a.paint();
    assert_eq!(drawn_text(&a), None);
    // Even were the bar under the pointer the hover.
    a.hover = Hit::Seek;
    assert_eq!(a.tip_want(&a.geom()), None);
}
