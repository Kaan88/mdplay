//! Unit tests of the interface's behaviour. They run over the fake host (`host::fake`), so no
//! foobar2000 and no window is involved.

use super::*;
use crate::host::fake;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;

/// A fresh app over a stopped fake host, 1100x700 at 100%.
fn app() -> App {
    fake::reset();
    App::new(1.0, 1100, 700)
}

fn playing_app(position: f64, length: f64, paused: bool) -> App {
    fake::reset();
    fake::play(position, length, paused);
    App::new(1.0, 1100, 700)
}

/// Takes the queued actions as text, like win.rs would run them.
fn actions(a: &mut App) -> Vec<String> {
    std::mem::take(&mut a.pending)
        .iter()
        .map(|x| format!("{x:?}"))
        .collect()
}

/// A click at logical coordinates, delivered in pixels as the window would.
fn click(a: &mut App, x: f32, y: f32) {
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    a.mouse_up(px, py);
}

fn center(r: Rect) -> (f32, f32) {
    (r.cx(), r.cy())
}

// ---- volume ----

#[test]
fn volume_curve_runs_from_mute_at_the_left_to_0_db_at_the_right() {
    assert_eq!(vol_to_t(-100.0), 0.0);
    assert_eq!(vol_to_t(0.0), 1.0);
    assert_eq!(t_to_vol(0.0), -100.0);
    assert_eq!(t_to_vol(1.0), 0.0);
    let mut last = -1.0;
    for db in (-100..=0).map(|d| d as f32) {
        let t = vol_to_t(db);
        assert!(t > last, "not rising at {db} dB");
        last = t;
    }
}

#[test]
fn volume_curve_round_trips_and_clamps() {
    for db in [-100.0, -80.0, -40.0, -20.0, -6.0, -0.5, 0.0] {
        assert!((t_to_vol(vol_to_t(db)) - db).abs() < 0.01, "{db}");
    }
    assert_eq!(vol_to_t(-250.0), 0.0);
    assert_eq!(vol_to_t(12.0), 1.0);
    assert_eq!(t_to_vol(-3.0), -100.0);
    assert_eq!(t_to_vol(9.0), 0.0);
}

#[test]
fn volume_text_names_mute_and_zero() {
    assert_eq!(volume_text(-100.0), "mute");
    assert_eq!(volume_text(-99.95), "mute");
    assert_eq!(volume_text(0.0), "0 dB");
    assert_eq!(volume_text(-0.01), "0 dB");
    assert_eq!(volume_text(-20.0), "-20.0 dB");
    assert_eq!(volume_text(-6.5), "-6.5 dB");
}

#[test]
fn the_wheel_moves_2_db_a_notch_inside_the_range() {
    assert_eq!(wheel_volume(-20.0, 1.0), -18.0);
    assert_eq!(wheel_volume(-20.0, -3.0), -26.0);
    assert_eq!(wheel_volume(-1.0, 5.0), 0.0);
    assert_eq!(wheel_volume(-99.0, -5.0), -100.0);
}

#[test]
fn the_wheel_over_the_volume_asks_for_a_new_volume_and_elsewhere_does_nothing() {
    let mut a = app();
    let lay = layout(a.w, a.h);
    let (x, y) = center(lay.volume);
    a.wheel(x as i32, y as i32, 1.0);
    assert_eq!(actions(&mut a), ["Volume(-18.0)"]);
    a.wheel(5, 300, 1.0); // the main area
    assert!(actions(&mut a).is_empty());
}

#[test]
fn dragging_the_volume_follows_the_pointer_and_stops_at_the_ends() {
    let mut a = app();
    let lay = layout(a.w, a.h);
    let track = lay.volume.inset(8.0);
    let y = lay.volume.cy() as i32;

    a.mouse_down(track.x as i32 + 2, y);
    assert!(a.vol_drag);
    a.mouse_move((track.x + track.w + 200.0) as i32, y, true);
    a.mouse_move((track.x - 200.0) as i32, y, true);
    let sent: Vec<f32> = a
        .pending
        .iter()
        .filter_map(|x| {
            if let Action::Volume(v) = x {
                Some(*v)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(
        sent[0] < -90.0,
        "a press at the left end is nearly mute: {sent:?}"
    );
    assert_eq!(sent[1], 0.0, "dragged past the right end: 0 dB");
    assert_eq!(sent[2], -100.0, "dragged past the left end: mute");
    a.mouse_up(0, y);
    assert!(!a.vol_drag);
}

// ---- seek ----

#[test]
fn fmt_time_reads_minutes_and_hours() {
    assert_eq!(fmt_time(0.0), "0:00");
    assert_eq!(fmt_time(59.9), "0:59");
    assert_eq!(fmt_time(60.0), "1:00");
    assert_eq!(fmt_time(3599.0), "59:59");
    assert_eq!(fmt_time(3600.0), "1:00:00");
    assert_eq!(fmt_time(3661.0), "1:01:01");
}

#[test]
fn fmt_time_reads_odd_values_as_zero() {
    assert_eq!(fmt_time(-5.0), "0:00");
    assert_eq!(fmt_time(f64::NAN), "0:00");
    assert_eq!(fmt_time(f64::INFINITY), "0:00");
    assert_eq!(fmt_time(f64::NEG_INFINITY), "0:00");
}

#[test]
fn seek_fraction_is_zero_without_a_known_length_and_clamped_with_one() {
    assert_eq!(seek_fraction(30.0, 0.0), 0.0);
    assert_eq!(seek_fraction(30.0, -1.0), 0.0);
    assert_eq!(seek_fraction(30.0, f64::NAN), 0.0);
    assert_eq!(seek_fraction(30.0, f64::INFINITY), 0.0);
    assert_eq!(seek_fraction(30.0, 60.0), 0.5);
    assert_eq!(seek_fraction(90.0, 60.0), 1.0);
    assert_eq!(seek_fraction(-4.0, 60.0), 0.0);
    assert_eq!(seek_fraction(f64::NAN, 60.0), 0.0);
}

#[test]
fn seek_target_needs_a_known_length_and_stays_inside_it() {
    assert_eq!(seek_target(0.5, 0.0), None);
    assert_eq!(seek_target(0.5, f64::NAN), None);
    assert_eq!(seek_target(0.5, f64::INFINITY), None);
    assert_eq!(seek_target(0.5, 200.0), Some(100.0));
    assert_eq!(seek_target(-1.0, 200.0), Some(0.0));
    assert_eq!(seek_target(3.0, 200.0), Some(200.0));
}

#[test]
fn a_click_on_the_seekbar_seeks_on_release_to_that_place() {
    let mut a = playing_app(10.0, 200.0, false);
    let lay = layout(a.w, a.h);
    let track = lay.seek.inset(6.0);
    let y = lay.seek.cy() as i32;
    let x = (track.x + track.w / 2.0) as i32;
    a.mouse_down(x, y);
    assert!(
        actions(&mut a).is_empty(),
        "nothing is sent while the button is down"
    );
    a.mouse_up(x, y);
    let acts = actions(&mut a);
    assert_eq!(acts.len(), 1);
    let t: f64 = acts[0]
        .trim_start_matches("Seek(")
        .trim_end_matches(')')
        .parse()
        .unwrap();
    assert!((t - 100.0).abs() < 1.0, "{t}");
}

#[test]
fn the_seekbar_does_nothing_when_stopped_unseekable_or_of_unknown_length() {
    let lay = layout(1100.0, 700.0);
    let (x, y) = center(lay.seek);
    let (x, y) = (x as i32, y as i32);

    let mut a = app(); // stopped
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert!(actions(&mut a).is_empty());

    let mut a = playing_app(10.0, 200.0, false);
    fake::with(|h| h.state = 1); // playing, not seekable
    a.refresh();
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert!(actions(&mut a).is_empty());

    for len in [0.0, f64::NAN, f64::INFINITY] {
        let mut a = playing_app(10.0, len, false);
        a.mouse_down(x, y);
        a.mouse_up(x, y);
        assert!(actions(&mut a).is_empty(), "length {len}");
    }
}

#[test]
fn a_drag_on_the_seekbar_shows_its_own_position_over_the_hosts() {
    let mut a = playing_app(10.0, 200.0, false);
    let lay = layout(a.w, a.h);
    let track = lay.seek.inset(6.0);
    let y = lay.seek.cy() as i32;
    a.mouse_down((track.x + track.w * 0.75) as i32, y);
    fake::with(|h| h.position = 11.0);
    a.refresh();
    assert!(
        (a.seek_drag.unwrap() - 150.0).abs() < 1.0,
        "the drag keeps its own position"
    );
    assert_eq!(a.st.position, 10.0, "and the host's tick does not move it");
}

#[test]
fn a_length_that_is_not_a_number_does_not_make_the_window_repaint_forever() {
    let mut a = playing_app(f64::NAN, f64::NAN, false);
    a.paint();
    a.refresh();
    assert!(!a.dirty, "unchanged state must not ask for a repaint");
    assert_eq!(a.st.length, 0.0);
    assert_eq!(a.st.position, 0.0);
}

// ---- the buttons and the playback order ----

#[test]
fn the_order_label_is_the_active_name_or_a_prompt() {
    let names = vec!["Default".to_string(), "Random".to_string()];
    assert_eq!(order_label(&names, 0), "Default");
    assert_eq!(order_label(&names, 1), "Random");
    assert_eq!(order_label(&names, 2), "Playback order");
    assert_eq!(order_label(&names, -1), "Playback order");
    assert_eq!(order_label(&[], 0), "Playback order");
}

#[test]
fn the_order_dropdown_lists_the_orders_checks_the_active_one_and_sends_the_chosen_index() {
    let mut a = app();
    fake::with(|h| h.order = 2);
    let lay = layout(a.w, a.h);
    let (x, y) = center(lay.order);
    click(&mut a, x, y);
    assert_eq!(a.menu_kind(), Some(MenuKind::Order));
    let m = a.menu.as_ref().unwrap();
    let labels: Vec<_> = m
        .items
        .iter()
        .map(|i| (i.label.as_str(), i.checked))
        .collect();
    assert_eq!(
        labels,
        [("Default", false), ("Repeat", false), ("Random", true)]
    );

    a.key_down(VK_DOWN); // first row
    a.key_down(VK_DOWN); // second row: Repeat
    assert!(a.key_down(VK_RETURN));
    assert_eq!(actions(&mut a), ["Order(1)"]);
    assert!(a.menu.is_none());
}

#[test]
fn choosing_maps_each_menu_item_to_its_action() {
    let mut a = app();
    for (c, want) in [
        (Choice::Order(0), "Order(0)"),
        (Choice::Order(7), "Order(7)"),
        (Choice::Preferences, "Cmd(0)"),
        (Choice::Exit, "Cmd(1)"),
        (Choice::SwitchDefault, "Cmd(2)"),
    ] {
        a.choose(c);
        assert_eq!(actions(&mut a), [want]);
    }
}

#[test]
fn each_transport_button_sends_its_command() {
    let mut a = app();
    let lay = layout(a.w, a.h);
    for (i, want) in ["Pb(0)", "Pb(1)", "Pb(2)", "Pb(3)", "Pb(4)", "Pb(5)"]
        .iter()
        .enumerate()
    {
        let (x, y) = center(lay.buttons[i]);
        click(&mut a, x, y);
        assert_eq!(actions(&mut a), [*want], "button {i}");
    }
}

#[test]
fn a_press_released_somewhere_else_is_not_a_click() {
    let mut a = app();
    let lay = layout(a.w, a.h);
    let (x, y) = center(lay.buttons[1]);
    a.mouse_move(x as i32, y as i32, false);
    a.mouse_down(x as i32, y as i32);
    a.mouse_move(500, 300, true);
    a.mouse_up(500, 300);
    assert!(actions(&mut a).is_empty());
}

// ---- the popup's keys ----

fn open_main_menu(a: &mut App) {
    let lay = layout(a.w, a.h);
    let (x, y) = center(lay.menu);
    click(a, x, y);
    assert_eq!(a.menu_kind(), Some(MenuKind::Main));
}

#[test]
fn with_no_popup_open_the_app_consumes_no_key() {
    let mut a = app();
    for vk in [VK_ESCAPE, VK_RETURN, VK_UP, VK_DOWN, 0x41, 0x20] {
        assert!(!a.key_down(vk), "{vk:#x}");
    }
}

#[test]
fn an_open_popup_consumes_escape_up_down_and_enter() {
    for vk in [VK_UP, VK_DOWN, VK_RETURN] {
        let mut a = app();
        open_main_menu(&mut a);
        assert!(a.key_down(vk), "{vk:#x}");
        assert!(
            a.menu.is_some(),
            "{vk:#x} must not close it with nothing chosen"
        );
    }
    let mut a = app();
    open_main_menu(&mut a);
    assert!(a.key_down(VK_ESCAPE));
    assert!(a.menu.is_none());
}

#[test]
fn enter_chooses_the_highlighted_item_and_closes_the_popup() {
    let mut a = app();
    open_main_menu(&mut a);
    a.key_down(VK_RETURN); // nothing highlighted yet: eaten, chooses nothing
    assert!(a.menu.is_some());
    assert!(actions(&mut a).is_empty());
    a.key_down(VK_DOWN); // Preferences
    a.key_down(VK_DOWN); // Switch to Default UI
    a.key_down(VK_RETURN);
    assert_eq!(actions(&mut a), ["Cmd(2)"]);
    assert!(a.menu.is_none());
}

#[test]
fn modifier_keys_alone_change_nothing_and_every_other_key_closes_the_popup_and_passes() {
    for vk in [0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5] {
        let mut a = app();
        open_main_menu(&mut a);
        assert!(a.key_down(vk), "modifier {vk:#x} is consumed");
        assert!(
            a.menu.is_some(),
            "modifier {vk:#x} must not close the popup"
        );
    }
    for vk in [
        0x73, /* F4, as in Alt+F4 */
        0x41, 0x20, 0x25, 0x27, 0x09,
    ] {
        let mut a = app();
        open_main_menu(&mut a);
        assert!(!a.key_down(vk), "{vk:#x} must pass through");
        assert!(a.menu.is_none(), "{vk:#x} closes the popup");
    }
}

#[test]
fn a_click_outside_the_popup_closes_it_without_choosing() {
    let mut a = app();
    open_main_menu(&mut a);
    a.paint();
    a.mouse_down(5, 300);
    a.mouse_up(5, 300);
    assert!(a.menu.is_none());
    assert!(actions(&mut a).is_empty());
}

// ---- cancel_drag ----

#[test]
fn cancel_drag_ends_a_volume_drag_a_seek_drag_and_a_press() {
    let mut a = app();
    a.vol_drag = true;
    a.dirty = false;
    a.cancel_drag();
    assert!(!a.vol_drag);
    assert!(a.dirty);

    let mut a = app();
    a.seek_drag = Some(12.0);
    a.cancel_drag();
    assert_eq!(a.seek_drag, None);

    let mut a = app();
    a.pressed = Hit::Button(2);
    a.cancel_drag();
    assert_eq!(a.pressed, Hit::None);
    assert!(actions(&mut a).is_empty(), "a cancelled drag sends nothing");
}

#[test]
fn cancel_drag_with_nothing_to_cancel_does_not_ask_for_a_repaint() {
    let mut a = app();
    a.paint();
    a.cancel_drag();
    assert!(!a.dirty);
}

#[test]
fn a_move_without_the_button_held_cancels_a_drag_and_with_it_continues() {
    let mut a = playing_app(10.0, 200.0, false);
    let lay = layout(a.w, a.h);
    let track = lay.seek.inset(6.0);
    let y = lay.seek.cy() as i32;
    a.mouse_down(track.x as i32 + 10, y);
    a.mouse_move(track.x as i32 + 200, y, true);
    assert!(a.seek_drag.is_some());
    a.mouse_move(track.x as i32 + 300, y, false); // the button-up was missed
    assert_eq!(a.seek_drag, None);
    a.mouse_up(track.x as i32 + 300, y);
    assert!(
        actions(&mut a).is_empty(),
        "no seek from a drag that lost the button"
    );
}

// ---- status and title ----

#[test]
fn the_status_says_playback_stopped_until_a_track_plays() {
    let a = app();
    assert_eq!(a.status_text(), STATUS_STOPPED);
    assert_eq!(a.title, "mdplay");
}

#[test]
fn the_status_shows_the_hosts_text_while_playing_and_goes_back_when_stopped() {
    let mut a = playing_app(60.0, 180.0, false);
    assert_eq!(
        a.status_text(),
        "FLAC | 900 kbps | 44100 Hz | stereo | 1:00 / 3:00"
    );
    fake::with(|h| h.state = 0);
    a.refresh();
    assert_eq!(a.status_text(), STATUS_STOPPED);
}

#[test]
fn an_override_wins_until_it_is_reverted() {
    let mut a = playing_app(60.0, 180.0, false);
    a.set_status_override(Some("Open the playlist".into()));
    assert_eq!(a.status_text(), "Open the playlist");
    a.refresh(); // an event while the override is up
    assert_eq!(a.status_text(), "Open the playlist");
    a.set_status_override(None);
    assert_eq!(
        a.status_text(),
        "FLAC | 900 kbps | 44100 Hz | stereo | 1:00 / 3:00"
    );

    let mut a = app();
    a.paint();
    a.set_status_override(Some("hint".into()));
    assert!(a.dirty);
    assert_eq!(a.status_text(), "hint");
    a.set_status_override(None);
    assert_eq!(a.status_text(), STATUS_STOPPED);
}

#[test]
fn the_title_names_the_track_while_playing_or_paused_and_not_when_stopped() {
    assert_eq!(window_title(None), "mdplay");
    assert_eq!(window_title(Some(String::new())), "mdplay");
    assert_eq!(
        window_title(Some("Artist - Song".into())),
        "Artist - Song [mdplay]"
    );

    let a = playing_app(5.0, 100.0, false);
    assert_eq!(a.title, "Artist - Song [mdplay]");
    let a = playing_app(5.0, 100.0, true);
    assert_eq!(a.title, "Artist - Song [mdplay]");
    let mut a = playing_app(5.0, 100.0, false);
    fake::with(|h| h.state = 0);
    a.refresh();
    assert_eq!(a.title, "mdplay");
}

#[test]
fn a_stopped_player_shows_zero_time_whatever_the_host_remembers() {
    let mut a = app();
    fake::with(|h| {
        h.position = 33.0;
        h.length = 90.0;
    });
    a.refresh();
    assert_eq!(a.st.position, 0.0);
    assert_eq!(a.st.length, 0.0);
}

// ---- no work at idle ----

#[test]
fn the_timer_runs_only_while_a_visible_window_plays() {
    let play = |playing, paused| PlayState {
        playing,
        paused,
        seekable: true,
    };
    assert!(wants_tick(play(true, false), true));
    assert!(!wants_tick(play(true, false), false), "minimized");
    assert!(!wants_tick(play(true, true), true), "paused");
    assert!(!wants_tick(play(false, false), true), "stopped");
    assert!(!wants_tick(play(false, true), true));
    assert!(!wants_tick(play(false, false), false));
}

#[test]
fn the_app_reports_the_play_state_the_timer_follows() {
    let mut a = app();
    assert!(!wants_tick(a.play_state(), true));
    fake::play(1.0, 100.0, false);
    a.refresh();
    assert!(wants_tick(a.play_state(), true));
    fake::play(1.0, 100.0, true);
    a.refresh();
    assert!(!wants_tick(a.play_state(), true));
    fake::with(|h| h.state = 0);
    a.refresh();
    assert!(!wants_tick(a.play_state(), true));
}

#[test]
fn re_reading_an_unchanged_state_asks_for_no_repaint() {
    let mut a = playing_app(10.0, 100.0, false);
    a.paint();
    for _ in 0..5 {
        a.refresh();
    }
    assert!(!a.dirty);
    fake::with(|h| h.position = 11.0);
    a.refresh();
    assert!(a.dirty, "a moved position does");
}

#[test]
fn a_change_made_elsewhere_shows_on_the_next_event() {
    let mut a = app();
    a.paint();
    fake::with(|h| h.order = 2);
    a.refresh();
    assert!(a.dirty);
    assert_eq!(order_label(&a.st.order_names, a.st.order_active), "Random");
    a.paint();
    fake::with(|h| h.volume = -40.0);
    a.refresh();
    assert!(a.dirty);
    assert_eq!(a.st.volume, -40.0);
}

// ---- layout ----

fn inside(r: Rect, w: f32, h: f32) -> bool {
    r.x >= 0.0 && r.y >= 0.0 && r.right() <= w + 0.01 && r.bottom() <= h + 0.01
}

fn apart(a: Rect, b: Rect) -> bool {
    a.right() <= b.x + 0.01
        || b.right() <= a.x + 0.01
        || a.bottom() <= b.y + 0.01
        || b.bottom() <= a.y + 0.01
}

#[test]
fn the_toolbar_fits_and_does_not_overlap_from_the_narrowest_window_up() {
    for (w, h) in [
        (MIN_W, MIN_H),
        (900.0, 500.0),
        (1100.0, 700.0),
        (2560.0, 1300.0),
    ] {
        let l = layout(w, h);
        let mut parts: Vec<Rect> = l.buttons.to_vec();
        parts.extend([l.order, l.volume, l.volume_text, l.menu]);
        for (i, r) in parts.iter().enumerate() {
            assert!(
                inside(*r, w, TOOL_H),
                "part {i} outside the toolbar at {w}x{h}: {r:?}"
            );
            for s in &parts[i + 1..] {
                assert!(apart(*r, *s), "{r:?} overlaps {s:?} at {w}x{h}");
            }
        }
        assert!(
            (w - l.menu.right() - 10.0).abs() < 0.01,
            "the menu button keeps its margin at {w}"
        );
    }
}

#[test]
fn the_seekbar_row_the_main_area_and_the_status_bar_stack_and_fill_the_window() {
    for (w, h) in [(MIN_W, MIN_H), (1100.0, 700.0), (1920.0, 1080.0)] {
        let l = layout(w, h);
        assert!(inside(l.seek, w, h) && inside(l.time_l, w, h) && inside(l.time_r, w, h));
        assert!(
            l.time_l.right() <= l.seek.x && l.seek.right() <= l.time_r.x,
            "times beside the bar at {w}"
        );
        assert!(l.seek.w >= 10.0);
        assert_eq!(l.seek.y, TOOL_H);
        assert_eq!(l.main.y, TOOL_H + SEEK_H);
        assert!((l.main.bottom() - l.status.y).abs() < 0.01);
        assert!((l.status.bottom() - h).abs() < 0.01);
        assert_eq!(l.status.w, w);
        assert!(l.main.h > 0.0, "a main area is left at {w}x{h}");
    }
}

#[test]
fn a_window_shorter_than_its_bars_gets_no_negative_main_area() {
    let l = layout(MIN_W, 60.0);
    assert_eq!(l.main.h, 0.0);
}

#[test]
fn at_150_percent_the_layout_is_the_same_in_logical_px() {
    fake::reset();
    let mut a = App::new(1.5, 1560, 900);
    assert_eq!((a.w, a.h), (1040.0, 600.0));
    assert_eq!((a.bitmap().width, a.bitmap().height), (1560, 900));
    let lay = layout(a.w, a.h);
    let (x, y) = center(lay.buttons[1]);
    click(&mut a, x, y);
    assert_eq!(actions(&mut a), ["Pb(1)"]);
    assert_eq!(a.hit(2.0, 2.0), Hit::None);
    a.resize(2200, 1300, 2.0);
    assert_eq!((a.w, a.h), (1100.0, 650.0));
}

#[test]
fn every_part_of_the_toolbar_is_hit_where_it_is_drawn() {
    let a = app();
    let l = layout(a.w, a.h);
    for (i, b) in l.buttons.iter().enumerate() {
        assert_eq!(a.hit(b.cx(), b.cy()), Hit::Button(i));
    }
    assert_eq!(a.hit(l.order.cx(), l.order.cy()), Hit::Order);
    assert_eq!(a.hit(l.volume.cx(), l.volume.cy()), Hit::Volume);
    assert_eq!(a.hit(l.menu.cx(), l.menu.cy()), Hit::Menu);
    assert_eq!(a.hit(l.seek.cx(), l.seek.cy()), Hit::Seek);
    assert_eq!(a.hit(l.main.cx(), l.main.cy()), Hit::None);
}

#[test]
fn a_resize_makes_the_bitmap_match_the_client_and_asks_for_a_repaint() {
    let mut a = app();
    a.paint();
    assert!(!a.dirty);
    a.resize(800, 400, 1.0);
    assert!(a.dirty);
    assert_eq!((a.bitmap().width, a.bitmap().height), (800, 400));
    a.resize(0, 0, 1.0); // a window that reports no size
    assert_eq!((a.bitmap().width, a.bitmap().height), (1, 1));
}

#[test]
fn painting_draws_every_state_without_panicking() {
    let mut a = playing_app(61.0, 245.0, false);
    a.paint();
    let lay = layout(a.w, a.h);
    click(&mut a, lay.order.cx(), lay.order.cy());
    a.paint();
    a.key_down(VK_ESCAPE);
    click(&mut a, lay.menu.cx(), lay.menu.cy());
    a.paint();
    assert!(a.bitmap().pixels.windows(2).any(|w| w[0] != w[1]));
}

// ---- the layout area between the toolbar and the status bar ----

fn main_area(a: &App) -> Rect {
    layout(a.w, a.h).main
}

fn solved_main(a: &App) -> Solved {
    a.lay.solve(main_area(a))
}

fn splitter_at(a: &App, path: &[usize], index: usize) -> Splitter {
    solved_main(a)
        .splitters()
        .into_iter()
        .find(|s| s.path == path && s.index == index)
        .unwrap_or_else(|| panic!("no splitter {path:?} [{index}]"))
}

#[test]
fn the_layout_tree_fills_the_rows_between_the_toolbar_and_the_status_bar() {
    let a = app();
    let l = layout(a.w, a.h);
    let s = solved_main(&a);
    assert_eq!(s.rect, l.main);
    let SolvedKind::Split {
        dir,
        children,
        splitters,
    } = &s.kind
    else {
        panic!("the default layout is a split");
    };
    assert_eq!(*dir, Dir::H);
    assert_eq!(children.len(), 2);
    assert_eq!(splitters.len(), 1);
    assert_eq!(l.main.y, TOOL_H + SEEK_H);
    assert!((l.main.bottom() - l.status.y).abs() < 0.01);
}

#[test]
fn hovering_a_divider_shows_the_resize_cursor_and_repaints_only_on_a_change() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    a.paint();
    a.mouse_move(sp.rect.cx() as i32, sp.rect.cy() as i32, false);
    assert_eq!(a.hover_split.as_ref().map(|s| s.index), Some(0));
    assert_eq!(a.cursor(), Cursor::SizeWe);
    assert!(a.dirty);
    a.paint();
    // Along the same divider nothing changed, so nothing is asked for (D-011).
    a.mouse_move(sp.rect.cx() as i32, (sp.rect.cy() + 50.0) as i32, false);
    assert!(!a.dirty, "the same divider is not a change");
    // Over a panel: the arrow again, and one repaint.
    a.mouse_move(600, 400, false);
    assert_eq!(a.cursor(), Cursor::Arrow);
    assert!(a.dirty);
    assert!(a.hover_split.is_none());
}

#[test]
fn the_divider_between_stacked_panes_uses_the_up_down_cursor() {
    let mut a = app();
    let sp = splitter_at(&a, &[1], 0);
    a.mouse_move(sp.rect.cx() as i32, sp.rect.cy() as i32, false);
    assert_eq!(a.cursor(), Cursor::SizeNs);
    assert_eq!(
        a.hover_split.as_ref().map(|s| (s.path.clone(), s.index)),
        Some((vec![1], 0))
    );
}

#[test]
fn dragging_a_divider_moves_it_by_the_pointer_and_sends_nothing() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    let before = solved_main(&a).find(&[0]).unwrap().rect.w;
    a.mouse_down(sp.rect.cx() as i32, sp.rect.cy() as i32);
    assert!(a.split_drag.is_some());
    assert_eq!(a.cursor(), Cursor::SizeWe);
    a.mouse_move((sp.rect.cx() + 100.0) as i32, sp.rect.cy() as i32, true);
    let after = solved_main(&a).find(&[0]).unwrap().rect.w;
    assert!((after - before - 100.0).abs() < 1.0, "{before} -> {after}");
    a.mouse_up((sp.rect.cx() + 100.0) as i32, sp.rect.cy() as i32);
    assert!(a.split_drag.is_none());
    assert!(
        actions(&mut a).is_empty(),
        "a divider tells foobar2000 nothing"
    );
}

#[test]
fn a_dragged_divider_stops_at_both_minimums_and_then_asks_for_no_repaint() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    a.mouse_down(sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_move(-1000, sp.rect.cy() as i32, true);
    let left = solved_main(&a).find(&[0]).unwrap().rect.w;
    assert!(
        (left - 150.0).abs() < 0.01,
        "the left column stops at 150: {left}"
    );
    a.paint();
    a.mouse_move(-2000, sp.rect.cy() as i32, true);
    assert!(!a.dirty, "still against the minimum: no repaint");
    a.mouse_move(5000, sp.rect.cy() as i32, true);
    let right = solved_main(&a).find(&[1]).unwrap().rect.w;
    assert!(
        (right - 240.0).abs() < 0.01,
        "the right column stops at 240: {right}"
    );
}

#[test]
fn a_press_off_the_divider_centre_moves_it_by_exactly_the_pointer_distance() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    let before = solved_main(&a).find(&[0]).unwrap().rect.w;
    // Inside the grab band but about 3 px to the right of the divider: the press alone must not
    // move it, and the drag must follow the pointer one-for-one.
    let x = sp.rect.x as i32 + 4;
    let y = sp.rect.cy() as i32;
    a.mouse_down(x, y);
    assert!(
        (solved_main(&a).find(&[0]).unwrap().rect.w - before).abs() < 0.01,
        "a press does not move the divider"
    );
    a.mouse_move(x + 100, y, true);
    let after = solved_main(&a).find(&[0]).unwrap().rect.w;
    assert!(
        (after - before - 100.0).abs() < 0.01,
        "the divider followed the pointer exactly: {before} -> {after}"
    );
}

#[test]
fn a_cancelled_divider_drag_keeps_what_it_reached_and_forgets_the_hover() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    a.mouse_down(sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_move((sp.rect.cx() + 80.0) as i32, sp.rect.cy() as i32, true);
    let w = solved_main(&a).find(&[0]).unwrap().rect.w;
    a.cancel_drag();
    assert!(a.split_drag.is_none());
    assert_eq!(solved_main(&a).find(&[0]).unwrap().rect.w, w);
    assert!(
        a.hover_split.is_none(),
        "the interrupted divider is not left hovered"
    );
    assert_eq!(a.cursor(), Cursor::Arrow);
    assert!(actions(&mut a).is_empty());
    // The next move finds the divider where it now is.
    let moved = splitter_at(&a, &[], 0);
    assert_ne!(moved.rect, sp.rect, "the drag moved it");
    a.mouse_move(moved.rect.cx() as i32, moved.rect.cy() as i32, false);
    assert_eq!(a.hover_split.as_ref().map(|s| s.index), Some(0));
}

#[test]
fn leaving_the_window_forgets_the_divider_and_its_cursor() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    a.mouse_move(sp.rect.cx() as i32, sp.rect.cy() as i32, false);
    assert!(a.hover_split.is_some());
    a.mouse_leave();
    assert!(a.hover_split.is_none());
    assert_eq!(a.cursor(), Cursor::Arrow);
}

#[test]
fn a_click_on_a_panel_is_neither_a_drag_nor_a_command() {
    let mut a = app();
    click(&mut a, 600.0, 300.0);
    assert!(a.split_drag.is_none());
    assert!(actions(&mut a).is_empty());
}

#[test]
fn a_tab_stack_can_be_the_whole_layout_area() {
    let mut a = app();
    let tree =
        Layout::parse("(mdplay-layout 1 (tabs 1 (slot playlist) (slot album-art) (slot console)))")
            .expect("the format");
    a.set_layout(tree);
    assert!(a.dirty);
    let area = main_area(&a);
    let s = solved_main(&a);
    let SolvedKind::Tabs {
        strip,
        tabs,
        content,
        active,
    } = &s.kind
    else {
        panic!("a tab stack");
    };
    assert_eq!(*active, 1);
    assert_eq!(tabs.len(), 3);
    assert_eq!(strip.y, area.y);
    assert!((content.bottom() - area.bottom()).abs() < 0.01);
    assert!(s.splitters().is_empty());
    a.paint();
    a.mouse_move(600, 400, false);
    assert!(a.hover_split.is_none(), "a tab stack has no dividers");
    assert_eq!(a.cursor(), Cursor::Arrow);
}

#[test]
fn a_new_layout_forgets_the_divider_of_the_old_one() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    a.mouse_move(sp.rect.cx() as i32, sp.rect.cy() as i32, false);
    assert!(a.hover_split.is_some());
    a.set_layout(Layout::default_layout());
    assert!(a.hover_split.is_none() && a.split_drag.is_none());
    assert_eq!(a.cursor(), Cursor::Arrow);
}

#[test]
fn the_divider_under_the_pointer_is_drawn_brighter() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    a.paint();
    let plain = a.bitmap().pixels.clone();
    a.mouse_move(sp.rect.cx() as i32, sp.rect.cy() as i32, false);
    a.paint();
    assert!(plain != a.bitmap().pixels, "the hovered divider is drawn");
}

#[test]
fn at_150_percent_a_divider_is_hit_where_it_is_drawn() {
    fake::reset();
    let mut a = App::new(1.5, 1650, 1050);
    let sp = splitter_at(&a, &[], 0);
    let (px, py) = ((sp.rect.cx() * 1.5) as i32, (sp.rect.cy() * 1.5) as i32);
    a.mouse_move(px, py, false);
    assert_eq!(a.cursor(), Cursor::SizeWe);
    assert!(a.hover_split.is_some());
}

// ---- tabs and the saved tree (D-014) ----

/// The layout tree each write to the fake host's configuration carried since the last call.
fn layout_writes() -> Vec<String> {
    let calls = fake::with(|h| std::mem::take(&mut h.calls));
    calls
        .iter()
        .filter_map(|c| c.strip_prefix("layout set ").map(str::to_string))
        .collect()
}

/// The whole layout area as one tab stack, the first tab showing.
const TABS: &str = "(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art) (slot console)))";

fn tab_app() -> App {
    let mut a = app();
    a.set_layout(Layout::parse(TABS).expect("the format"));
    a
}

/// The tab stack's drawn tabs and the one showing.
fn tabs_of(a: &App) -> (Vec<Rect>, usize) {
    let SolvedKind::Tabs { tabs, active, .. } = &solved_main(a).kind else {
        panic!("a tab stack");
    };
    (tabs.clone(), *active)
}

#[test]
fn clicking_a_tab_makes_it_the_one_showing_and_saves_the_tree_once() {
    let mut a = tab_app();
    let (tabs, active) = tabs_of(&a);
    assert_eq!(active, 0);
    a.paint();
    click(&mut a, tabs[2].cx(), tabs[2].cy());
    assert_eq!(tabs_of(&a).1, 2, "the third tab shows");
    assert!(a.dirty, "the new tab is painted");
    let w = layout_writes();
    assert_eq!(w.len(), 1, "one tab change, one write");
    assert_eq!(
        Layout::parse(&w[0]).expect("the saved text is a layout"),
        a.lay
    );
    assert!(
        actions(&mut a).is_empty(),
        "a tab click asks foobar2000 for nothing but the tree"
    );
}

#[test]
fn clicking_the_tab_that_already_shows_writes_nothing() {
    let mut a = tab_app();
    let (tabs, _) = tabs_of(&a);
    a.paint();
    click(&mut a, tabs[0].cx(), tabs[0].cy());
    assert_eq!(tabs_of(&a).1, 0);
    assert!(layout_writes().is_empty(), "nothing changed");
}

#[test]
fn hovering_a_tab_repaints_only_when_the_tab_under_the_pointer_changes() {
    let mut a = tab_app();
    let (tabs, _) = tabs_of(&a);
    a.paint();
    a.mouse_move(tabs[1].cx() as i32, tabs[1].cy() as i32, false);
    assert_eq!(a.hover_tab.as_ref().map(|t| t.index), Some(1));
    assert_eq!(a.cursor(), Cursor::Arrow, "a tab keeps the arrow");
    assert!(a.dirty);
    a.paint();
    // Along the same tab nothing changed, so nothing is asked for (D-011).
    a.mouse_move((tabs[1].right() - 2.0) as i32, tabs[1].cy() as i32, false);
    assert!(!a.dirty, "the same tab is not a change");
    // Down into the content: the hover goes and one repaint follows.
    a.mouse_move(600, 400, false);
    assert!(a.hover_tab.is_none() && a.dirty);
    assert!(layout_writes().is_empty(), "a hover saves nothing");
}

#[test]
fn a_click_on_a_panel_hovers_nothing_and_saves_nothing() {
    let mut a = tab_app();
    click(&mut a, 600.0, 400.0);
    assert!(a.hover_tab.is_none());
    assert!(layout_writes().is_empty());
}

#[test]
fn at_150_percent_a_tab_is_hit_where_it_is_drawn() {
    fake::reset();
    let mut a = App::new(1.5, 1650, 1050);
    a.set_layout(Layout::parse(TABS).expect("the format"));
    let (tabs, _) = tabs_of(&a);
    let (px, py) = ((tabs[1].cx() * 1.5) as i32, (tabs[1].cy() * 1.5) as i32);
    a.mouse_move(px, py, false);
    assert_eq!(a.hover_tab.as_ref().map(|t| t.index), Some(1));
    a.mouse_down(px, py);
    a.mouse_up(px, py);
    assert_eq!(tabs_of(&a).1, 1);
}

#[test]
fn a_divider_drag_is_saved_once_when_it_ends() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    let (x, y) = (sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_move(x + 60, y, true);
    a.mouse_move(x + 140, y, true);
    assert!(
        layout_writes().is_empty(),
        "no write while the pointer moves"
    );
    a.mouse_up(x + 140, y);
    let w = layout_writes();
    assert_eq!(w.len(), 1, "the drag ended once");
    let saved = Layout::parse(&w[0]).expect("the saved text is a layout");
    assert_eq!(saved, a.lay);
    // What was saved is what is on screen: the left column grew by the drag.
    let SolvedKind::Split { children, .. } = &solved_main(&a).kind else {
        panic!("a split");
    };
    assert!(
        (children[0].rect.w - 415.0).abs() < 2.0,
        "the dragged column: {}",
        children[0].rect.w
    );
}

#[test]
fn a_press_on_a_divider_that_moves_nowhere_saves_nothing() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    let (x, y) = (sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_move(x, y, true);
    a.mouse_up(x, y);
    assert!(layout_writes().is_empty(), "the tree did not change");
}

#[test]
fn a_cancelled_drag_saves_nothing() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    let (x, y) = (sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_move(x + 90, y, true);
    a.cancel_drag();
    assert!(layout_writes().is_empty(), "only an ended drag is saved");
}

#[test]
fn the_tree_a_drag_left_is_the_tree_the_next_start_shows() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    let (x, y) = (sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_move(x + 140, y, true);
    a.mouse_up(x + 140, y);
    let saved = layout_writes();
    assert_eq!(saved.len(), 1);
    // A restart: the same stored text, a fresh app, the same tree.
    let before = a.lay.clone();
    fake::reset();
    fake::with(|h| h.layout = saved[0].clone());
    let b = App::new(1.0, 1100, 700);
    assert_eq!(b.lay, before);
    assert_eq!(
        layout_writes(),
        Vec::<String>::new(),
        "a start writes nothing"
    );
}

#[test]
fn a_stored_layout_is_read_when_the_window_is_made() {
    fake::reset();
    let text = "(mdplay-layout 1 (split h 0.6 200 0.4 200 (slot playlist) (slot album-art)))";
    fake::with(|h| h.layout = text.into());
    let a = App::new(1.0, 1100, 700);
    assert_eq!(a.lay, Layout::parse(text).expect("the format"));
}

#[test]
fn a_stored_layout_that_cannot_be_read_falls_back_to_the_default() {
    for bad in [
        "",
        "garbage",
        "(mdplay-layout 2 (slot a))",
        "(mdplay-layout 1 (split h 0.5 0",
        "(mdplay-layout 1 (slot a b))",
    ] {
        fake::reset();
        fake::with(|h| h.layout = bad.into());
        let a = App::new(1.0, 1100, 700);
        assert_eq!(a.lay, Layout::default_layout(), "{bad:?}");
    }
}
