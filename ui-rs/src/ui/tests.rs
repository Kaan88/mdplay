//! Unit tests of the interface's behaviour. They run over the fake host (`host::fake`), so no
//! foobar2000 and no window is involved.

use super::*;
use crate::host::fake;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_F4: u32 = 0x73;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_HOME: u32 = 0x24;
const VK_END: u32 = 0x23;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;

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
    let lay = a.geom();
    let (x, y) = center(lay.volume);
    a.wheel(x as i32, y as i32, 1.0);
    assert_eq!(actions(&mut a), ["Volume(-18.0)"]);
    a.wheel(5, 300, 1.0); // the main area
    assert!(actions(&mut a).is_empty());
}

#[test]
fn dragging_the_volume_follows_the_pointer_and_stops_at_the_ends() {
    let mut a = app();
    let lay = a.geom();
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
    let lay = a.geom();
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
    let lay = a.geom();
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
fn the_order_dropdown_lists_the_orders_dots_the_active_one_and_sends_the_chosen_index() {
    let mut a = app();
    fake::with(|h| h.order = 2);
    let lay = a.geom();
    let (x, y) = center(lay.order);
    click(&mut a, x, y);
    assert_eq!(a.menu_kind(), Some(MenuKind::Order));
    let m = a.menu.as_ref().unwrap();
    // One order of several: the active one has the radio dot, and no item a check (D-063): the
    // toolkit's radio mark, a radio row chosen (D-090).
    let labels: Vec<_> = m
        .items
        .iter()
        .enumerate()
        .map(|(k, i)| {
            let radio = m.is_radio(k);
            (i.label.as_str(), radio && i.checked, !radio && i.checked)
        })
        .collect();
    assert_eq!(
        labels,
        [
            ("Default", false, false),
            ("Repeat", false, false),
            ("Random", true, false)
        ]
    );

    a.key_down(VK_DOWN, Mods::NONE); // first row
    a.key_down(VK_DOWN, Mods::NONE); // second row: Repeat
    assert!(a.key_down(VK_RETURN, Mods::NONE));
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
    a.look.transport = crate::theme::Transport::Separate;
    a.apply_look();
    let lay = a.geom();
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
    let lay = a.geom();
    let (x, y) = center(lay.buttons[1]);
    a.mouse_move(x as i32, y as i32, false);
    a.mouse_down(x as i32, y as i32);
    a.mouse_move(500, 300, true);
    a.mouse_up(500, 300);
    assert!(actions(&mut a).is_empty());
}

// ---- the popup's keys ----

fn open_main_menu(a: &mut App) {
    let lay = a.geom();
    let (x, y) = center(lay.menu);
    click(a, x, y);
    assert_eq!(a.menu_kind(), Some(MenuKind::Main));
}

#[test]
fn with_no_popup_open_the_app_consumes_no_key() {
    let mut a = app();
    for vk in [VK_ESCAPE, VK_RETURN, VK_UP, VK_DOWN, 0x41, 0x20] {
        assert!(!a.key_down(vk, Mods::NONE), "{vk:#x}");
    }
}

#[test]
fn an_open_popup_consumes_escape_up_down_and_enter() {
    for vk in [VK_UP, VK_DOWN, VK_RETURN] {
        let mut a = app();
        open_main_menu(&mut a);
        assert!(a.key_down(vk, Mods::NONE), "{vk:#x}");
        assert!(
            a.menu.is_some(),
            "{vk:#x} must not close it with nothing chosen"
        );
    }
    let mut a = app();
    open_main_menu(&mut a);
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.menu.is_none());
}

#[test]
fn enter_chooses_the_highlighted_item_and_closes_the_popup() {
    let mut a = app();
    open_main_menu(&mut a);
    a.key_down(VK_RETURN, Mods::NONE); // nothing highlighted yet: eaten, chooses nothing
    assert!(a.menu.is_some());
    assert!(actions(&mut a).is_empty());
    a.key_down(VK_DOWN, Mods::NONE); // Edit layout
    a.key_down(VK_DOWN, Mods::NONE); // Look...
    a.key_down(VK_DOWN, Mods::NONE); // Preferences
    a.key_down(VK_DOWN, Mods::NONE); // Switch to Default UI
    a.key_down(VK_RETURN, Mods::NONE);
    assert_eq!(actions(&mut a), ["Cmd(2)"]);
    assert!(a.menu.is_none());
}

#[test]
fn modifier_keys_alone_change_nothing_and_every_other_key_closes_the_popup_and_passes() {
    for vk in [0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5] {
        let mut a = app();
        open_main_menu(&mut a);
        assert!(a.key_down(vk, Mods::NONE), "modifier {vk:#x} is consumed");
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
        assert!(!a.key_down(vk, Mods::NONE), "{vk:#x} must pass through");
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
    let lay = a.geom();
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
    a.set_status_override(None);
    assert!(!a.dirty, "the host reverts an absent override at startup");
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
    let lay = a.geom();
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
    let l = a.geom();
    for (i, b) in l.buttons.iter().enumerate() {
        if i == 2 {
            assert_eq!(b.w, 0.0, "one Play/Pause by default: Pause has no place");
            continue;
        }
        assert_eq!(a.hit(b.cx(), b.cy()), Hit::Button(i));
    }
    assert_eq!(a.hit(l.order.cx(), l.order.cy()), Hit::Order);
    assert_eq!(a.hit(l.volume.cx(), l.volume.cy()), Hit::Volume);
    assert_eq!(a.hit(l.menu.cx(), l.menu.cy()), Hit::Menu);
    assert_eq!(a.hit(l.seek.cx(), l.seek.cy()), Hit::Seek);
    // The layout area: the playlist is an element you can hit, a placeholder panel is not.
    let playlist = a
        .playlist_rect()
        .expect("the default layout has a playlist");
    assert_eq!(a.hit(playlist.cx(), playlist.cy()), Hit::Playlist);
    assert_eq!(a.hit(60.0, l.main.cy()), Hit::None, "the album art panel");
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
    let lay = a.geom();
    click(&mut a, lay.order.cx(), lay.order.cy());
    a.paint();
    a.key_down(VK_ESCAPE, Mods::NONE);
    click(&mut a, lay.menu.cx(), lay.menu.cy());
    a.paint();
    assert!(a.bitmap().pixels.windows(2).any(|w| w[0] != w[1]));
}

// ---- the layout area between the toolbar and the status bar ----

fn main_area(a: &App) -> Rect {
    a.main_rect()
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
    let l = a.geom();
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
    assert_eq!(l.main.y, caption::CAPTION_H + TOOL_H + SEEK_H);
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
    // The album art slot is still a placeholder panel: a click there does nothing at all.
    click(&mut a, 80.0, 300.0);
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
        ..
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

// ---- tabs and the saved tree (D-015) ----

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
fn a_cancelled_drag_saves_the_tree_it_moved_to() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    let (x, y) = (sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_move(x + 90, y, true);
    // The capture is lost (Alt+Tab, another window taking the mouse): no button-up arrives.
    a.cancel_drag();
    let saved = layout_writes();
    assert_eq!(saved.len(), 1, "the divider stayed where it was dragged");
    let before = a.lay.clone();
    fake::reset();
    fake::with(|h| h.layout = saved[0].clone());
    let b = App::new(1.0, 1100, 700);
    assert_eq!(b.lay, before);
}

#[test]
fn a_cancelled_press_that_never_moved_saves_nothing() {
    let mut a = app();
    let sp = splitter_at(&a, &[], 0);
    let (x, y) = (sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_move(x, y, true);
    a.cancel_drag();
    assert!(layout_writes().is_empty(), "the tree did not change");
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

// ---- the playlist view (D-016) ----

/// An active playlist of `n` items with nothing selected, focused or playing.
fn fake_playlist(n: usize) {
    fake::with(|h| {
        h.pl = (1..=n)
            .map(|i| format!("{i}. Artist - Track {i}"))
            .collect();
        h.pl_selected = vec![false; n];
        h.pl_focus = -1;
        h.pl_playing = -1;
    });
}

/// The playlist as `n` albums of `size` tracks, an id3-like text per row, nothing selected.
fn fake_albums(size: usize, n: usize) {
    fake_playlist(size * n);
    fake::with(|h| {
        h.pl_keys = Some(
            (0..size * n)
                .map(|i| format!("Album {}", i / size))
                .collect(),
        );
        h.pl_focus = 0;
    });
}

fn playlist_area(a: &App) -> Rect {
    a.playlist_rect()
        .expect("the default layout has a playlist")
}

/// The playlist's body: its column header (D-058) and its rows below it, the area under the tab
/// strip or the edit band.
fn playlist_body(a: &App) -> Rect {
    let rows = playlist_area(a);
    match a.playlist_head_rect() {
        Some(h) => Rect::new(rows.x, h.y, rows.w, rows.bottom() - h.y),
        None => rows,
    }
}

/// The middle of a row, in pixels as a posted message would carry it.
fn row_point(a: &App, row: usize) -> (i32, i32) {
    let r = playlist_area(a);
    (
        (r.x + 40.0) as i32,
        (r.y + (row as f32 + 0.5) * playlist::ROW_H) as i32,
    )
}

/// What the UI queued, as text, without running it.
fn queued(a: &App) -> Vec<String> {
    a.pending.iter().map(|x| format!("{x:?}")).collect()
}

/// Runs the queued actions against the fake host, as win.rs would, then re-reads. The app does the
/// running (`apply_actions`), so the tests see what the real path does.
fn apply(a: &mut App) {
    a.apply_actions();
}

#[test]
fn a_click_in_the_playlist_selects_the_row_under_the_pointer() {
    let mut a = app();
    fake_playlist(50);
    a.refresh();
    let (x, y) = row_point(&a, 3);
    click(&mut a, x as f32, y as f32);
    assert_eq!(queued(&a), ["PlSelect(3)"]);
    // It shows at once, before foobar2000 has answered.
    assert!(a.playlist.is_selected(3));
    assert_eq!(a.playlist.focus(), Some(3));
    assert!(!a.playlist.is_selected(2));
    // And foobar2000 agrees when the action has run.
    apply(&mut a);
    assert_eq!(fake::with(|h| h.pl_focus), 3);
    assert_eq!(
        fake::with(|h| h.pl_selected.iter().filter(|s| **s).count()),
        1
    );
    assert!(a.playlist.is_selected(3));
    assert!(!a.playlist.is_selected(2));
}

#[test]
fn a_double_click_plays_the_row_it_is_on() {
    let mut a = app();
    fake_playlist(50);
    a.refresh();
    let (x, y) = row_point(&a, 5);
    a.mouse_move(x, y, false);
    a.double_click(x, y);
    assert_eq!(queued(&a), ["PlSelect(5)", "PlPlay(5)"]);
    apply(&mut a);
    assert_eq!(fake::with(|h| h.pl_playing), 5);
    assert_eq!(a.playlist.playing(), Some(5));
}

#[test]
fn a_click_on_the_empty_playlist_selects_nothing() {
    let mut a = app();
    let (x, y) = row_point(&a, 2); // where a row would be
    click(&mut a, x as f32, y as f32);
    assert!(queued(&a).is_empty());
    assert_eq!(a.playlist.count(), 0);
    assert!(
        a.playlist_keys,
        "the view still takes the keys once clicked"
    );
}

#[test]
fn the_wheel_over_the_playlist_scrolls_only_there() {
    let mut a = app();
    fake_playlist(500);
    a.refresh();
    let (x, y) = row_point(&a, 4);
    let (_, shown) = playlist::visible_rows(playlist_area(&a), 0.0);
    a.wheel(x, y, -1.0);
    assert_eq!(a.playlist.scroll(), f64::from(3.0 * playlist::ROW_H));
    assert!(a.playlist_keys);
    // The rows the notch brought in were read, not drawn blank.
    let (first, now) = playlist::visible_rows(playlist_area(&a), a.playlist.scroll());
    for row in shown.max(first)..first + now {
        assert!(!a.playlist.title(row).is_empty(), "row {row} is blank");
    }
    a.wheel(x, y, 1.0);
    assert_eq!(a.playlist.scroll(), 0.0);
    a.wheel(x, y, 1.0);
    assert_eq!(a.playlist.scroll(), 0.0, "the top is the top");
    // Over the album art nothing scrolls.
    a.wheel(80, 300, -1.0);
    assert_eq!(a.playlist.scroll(), 0.0);
}

#[test]
fn the_list_keys_move_the_focus_select_and_play() {
    let mut a = app();
    fake_playlist(100);
    a.refresh();
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    assert_eq!(queued(&a), ["PlSelect(3)"]);
    assert_eq!(a.playlist.focus(), Some(3));
    apply(&mut a);

    let page = playlist::page(playlist_area(&a));
    assert!(a.key_down(VK_NEXT, Mods::NONE)); // PageDown
    assert_eq!(queued(&a), [format!("PlSelect({})", 3 + page)]);
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(3 + page));

    assert!(a.key_down(0x24, Mods::NONE)); // Home
    assert_eq!(queued(&a), ["PlSelect(0)"]);
    apply(&mut a);

    assert!(a.key_down(0x23, Mods::NONE)); // End
    assert_eq!(queued(&a), ["PlSelect(99)"]);
    apply(&mut a);

    assert!(a.key_down(VK_PRIOR, Mods::NONE)); // PageUp from the end
    assert_eq!(queued(&a), [format!("PlSelect({})", 99 - page)]);
    apply(&mut a);

    assert!(a.key_down(VK_RETURN, Mods::NONE));
    assert_eq!(queued(&a), [format!("PlPlay({})", 99 - page)]);
    apply(&mut a);
    assert_eq!(fake::with(|h| h.pl_playing), (99 - page) as i32);
}

#[test]
fn the_keys_follow_the_focus_off_screen_and_stop_at_both_ends() {
    let mut a = app();
    fake_playlist(100);
    a.refresh();
    let (x, y) = row_point(&a, 0);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert!(a.key_down(VK_UP, Mods::NONE), "consumed");
    assert!(queued(&a).is_empty(), "already the sole selection");
    assert_eq!(a.playlist.focus(), Some(0), "the first row stays focused");
    apply(&mut a);
    assert!(a.key_down(0x23, Mods::NONE)); // End
    apply(&mut a);
    assert!(
        a.playlist.scroll() > 0.0,
        "the last row was scrolled into view"
    );
    assert_eq!(a.playlist.focus(), Some(99));
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    assert!(queued(&a).is_empty(), "already the sole selection");
    assert_eq!(a.playlist.focus(), Some(99));
}

#[test]
fn the_list_keys_go_to_foobar2000_until_the_playlist_is_clicked() {
    let mut a = app();
    fake_playlist(50);
    a.refresh();
    assert!(
        !a.key_down(VK_DOWN, Mods::NONE),
        "no element has the keys yet"
    );
    let (x, y) = row_point(&a, 0);
    click(&mut a, x as f32, y as f32);
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    apply(&mut a);
    // A press on the toolbar takes the keys back.
    let lay = a.geom();
    click(&mut a, lay.buttons[0].cx(), lay.buttons[0].cy());
    apply(&mut a);
    assert!(!a.key_down(VK_DOWN, Mods::NONE));
}

#[test]
fn the_playlist_scrollbar_drags_the_rows() {
    let mut a = app();
    fake_playlist(5_000);
    a.refresh();
    let r = playlist_area(&a);
    let (x, y) = ((r.right() - 4.0) as i32, (r.y + 5.0) as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    assert!(a.playlist.is_dragging());
    assert!(
        queued(&a).is_empty(),
        "the bar is not a row: nothing selected"
    );
    a.mouse_move(x, (r.bottom() - 4.0) as i32, true);
    assert!(a.playlist.scroll() > 0.0);
    // The drag read the rows it scrolled to.
    let (first, shown) = playlist::visible_rows(r, a.playlist.scroll());
    for row in first..first + shown {
        assert!(!a.playlist.title(row).is_empty(), "row {row} is blank");
    }
    a.mouse_up(x, (r.bottom() - 4.0) as i32);
    assert!(!a.playlist.is_dragging());
}

#[test]
fn a_divider_drag_that_grows_the_playlist_reads_the_rows_it_uncovers() {
    let mut a = app();
    fake_playlist(200);
    a.refresh();
    let before = playlist_area(&a);
    let (_, shown) = playlist::visible_rows(before, 0.0);
    // A row just below the old view is selected in foobar2000.
    let below = shown;
    fake::with(|h| h.pl_selected[below] = true);
    a.refresh();
    let sp = splitter_at(&a, &[1], 0);
    assert!(
        sp.rect.cy() > before.bottom() - 1.0,
        "the divider is under the playlist"
    );
    let (x, y) = (sp.rect.cx() as i32, sp.rect.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_move(x, y + 200, true);
    let after = playlist_area(&a);
    assert!(
        after.h > before.h + 2.0 * playlist::ROW_H,
        "{} -> {}",
        before.h,
        after.h
    );
    let (first, now) = playlist::visible_rows(after, a.playlist.scroll());
    assert!(first + now > below, "the selected row came into view");
    for row in shown..first + now {
        assert!(!a.playlist.title(row).is_empty(), "row {row} is blank");
    }
    assert!(a.playlist.is_selected(below), "its selection was read too");
    a.mouse_up(x, y + 200);
}

#[test]
fn a_ctrl_or_alt_list_key_is_left_to_foobar2000() {
    // Shift is the list's own and extends the selection (D-052, `shift_down_extends_...`); Ctrl and
    // Alt stay foobar2000's shortcuts, whatever they are bound to, and so does Shift+Enter.
    let mut a = app();
    fake_playlist(50);
    a.refresh();
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    let alt = Mods {
        alt: true,
        ..Mods::NONE
    };
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    for mods in [ctrl, alt] {
        for vk in [
            VK_UP, VK_DOWN, VK_PRIOR, VK_NEXT, VK_HOME, VK_END, VK_RETURN,
        ] {
            assert!(!a.key_down(vk, mods), "{vk:#x} with {mods:?} is a shortcut");
            assert!(queued(&a).is_empty(), "{vk:#x} with {mods:?} queued");
        }
    }
    assert!(
        !a.key_down(VK_RETURN, shift),
        "Shift+Enter is no play of mdplay's"
    );
    assert!(queued(&a).is_empty());
    assert_eq!(a.playlist.focus(), Some(2), "nothing moved");
    // The bare key still belongs to the list.
    assert!(a.key_down(VK_DOWN, Mods::NONE));
}

#[test]
fn a_key_that_scrolls_back_to_unchanged_focus_reads_the_selection_there() {
    let mut a = app();
    fake_playlist(100);
    a.refresh();
    let (x, y) = row_point(&a, 0);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert!(a.playlist.is_selected(0));
    // Scroll far from the focused first row with the wheel, which reads only that window.
    a.wheel(x, y, -30.0);
    assert!(a.playlist.scroll() > f64::from(playlist::ROW_H * 5.0));
    // Up scrolls back to the sole selected and anchored row without selecting it again.
    assert!(a.key_down(VK_UP, Mods::NONE));
    assert!(queued(&a).is_empty());
    assert_eq!(a.playlist.focus(), Some(0));
    assert_eq!(a.playlist.scroll(), 0.0);
    apply(&mut a);
    assert!(
        a.playlist.is_selected(0),
        "the selection of the rows it came back to was read"
    );
}

#[test]
fn the_playing_item_and_the_selection_show_up_in_the_window() {
    let mut a = app();
    fake_playlist(50);
    a.refresh();
    a.paint();
    let plain = a.bitmap().pixels.clone();
    fake::with(|h| {
        h.pl_selected[1] = true;
        h.pl_focus = 1;
        h.pl_playing = 2;
    });
    a.refresh();
    assert!(a.playlist.is_selected(1));
    assert_eq!(a.playlist.playing(), Some(2));
    a.paint();
    assert!(
        plain != a.bitmap().pixels,
        "the marks are drawn in the layout area"
    );
}

#[test]
fn a_playlist_event_drops_the_titles_and_a_selection_event_keeps_them() {
    let mut a = app();
    fake_playlist(5);
    a.refresh();
    assert_eq!(a.playlist.title(0), "1. Artist - Track 1");
    fake::with(|h| h.pl[0] = "Edited".into());
    a.event(host::EV_SELECTION, 0.0);
    assert_eq!(
        a.playlist.title(0),
        "1. Artist - Track 1",
        "a selection change keeps the formatted rows"
    );
    a.event(host::EV_PLAYLIST, 0.0);
    assert_eq!(a.playlist.title(0), "Edited");
}

#[test]
fn the_playlist_asks_only_for_the_rows_it_shows() {
    let mut a = app();
    fake_playlist(10_000);
    fake::with(|h| h.calls.clear());
    a.refresh();
    let asked: Vec<i32> = fake::with(|h| {
        h.calls
            .iter()
            .filter_map(|c| c.strip_prefix("pl_row "))
            .filter_map(|c| c.split(' ').next()?.parse().ok())
            .collect()
    });
    let r = playlist_area(&a);
    let (_, shown) = playlist::visible_rows(r, 0.0);
    assert_eq!(asked.len(), shown, "one window: {asked:?}");
    assert!(asked.iter().all(|i| *i >= 0 && (*i as usize) < shown));
}

/// An app whose stored tree is `text`: what it draws is what the tree says, with nothing formatted
/// for a playlist that tree does not show.
fn app_with_layout(text: &str) -> App {
    fake::reset();
    fake::with(|h| h.layout = text.into());
    App::new(1.0, 1100, 700)
}

#[test]
fn a_resize_reads_the_rows_that_came_into_view() {
    let mut a = app();
    fake_playlist(500);
    a.refresh();
    let before = playlist::visible_rows(playlist_area(&a), 0.0).1;
    // A taller window shows rows that were never on screen. They are read on the resize itself,
    // so a window that is resized and then left alone has no blank rows waiting for an event.
    a.resize(1100, 700 + 6 * playlist::ROW_H as u32, 1.0);
    let (_, after) = playlist::visible_rows(playlist_area(&a), 0.0);
    assert!(after > before, "the window grew: {before} -> {after}");
    for i in before..after {
        let want = format!("{}. Artist - Track {}", i + 1, i + 1);
        assert_eq!(a.playlist.title(i), want, "row {i} was read on the resize");
    }
}

#[test]
fn a_dpi_change_reads_the_rows_that_came_into_view() {
    // The same pixels at 150% are fewer rows; back at 100% they are more than were ever read.
    fake::reset();
    fake_playlist(500);
    let mut a = App::new(1.5, 1650, 1050);
    a.refresh();
    let before = playlist::visible_rows(playlist_area(&a), 0.0).1;
    a.resize(1650, 1050, 1.0);
    let (_, after) = playlist::visible_rows(playlist_area(&a), 0.0);
    assert!(after > before, "100% shows more: {before} -> {after}");
    for i in before..after {
        assert!(
            !a.playlist.title(i).is_empty(),
            "row {i} was read after the DPI change"
        );
    }
}

#[test]
fn a_held_scrollbar_track_reads_each_page_and_stops_on_lost_press() {
    let mut a = app();
    fake_playlist(5_000);
    a.refresh();
    let r = playlist_area(&a);
    // A press low in the track below the thumb pages without dragging.
    let (x, y) = ((r.right() - 4.0) as i32, (r.bottom() - 6.0) as i32);
    a.mouse_down(x, y);
    assert_eq!(a.playlist.scroll(), f64::from(r.h));
    let top = (a.playlist.scroll() / f64::from(playlist::ROW_H)).ceil() as usize;
    assert!(
        !a.playlist.title(top).is_empty(),
        "row {top} was read on the press, not left blank"
    );
    let due = a.scrollbar_deadline().expect("held track");
    a.scrollbar_tick(due);
    assert_eq!(a.playlist.scroll(), 2.0 * f64::from(r.h));
    let row = (a.playlist.scroll() / f64::from(playlist::ROW_H)).ceil() as usize;
    assert!(!a.playlist.title(row).is_empty(), "repeat reads row {row}");
    assert!(queued(&a).is_empty(), "the press never selects a row");

    let next = a.scrollbar_deadline().expect("held track repeats");
    a.mouse_move(x, y, false);
    assert!(a.scrollbar_deadline().is_none());
    a.scrollbar_tick(next);
    a.mouse_up(x, y);
    assert_eq!(a.playlist.scroll(), 2.0 * f64::from(r.h));
    assert!(queued(&a).is_empty(), "a late release does nothing");
}

#[test]
fn playlist_updates_recheck_scrollbar_hover_without_a_pointer_move() {
    let mut a = app();
    fake_playlist(500);
    a.refresh();
    let r = playlist_area(&a);
    let (x, y) = ((r.right() - 4.0) as i32, (r.y + 6.0) as i32);
    a.mouse_move(x, y, false);
    assert!(a.playlist.scrollbar_hovered());

    a.event(host::EV_PLAYLIST, 0.0);
    assert!(
        a.playlist.scrollbar_hovered(),
        "a same-count structural event keeps valid idle hover"
    );
    fake_playlist(501);
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(
        a.playlist.scrollbar_hovered(),
        "adding a row keeps valid idle hover"
    );

    fake_playlist(1);
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(
        !a.playlist.scrollbar_hovered(),
        "a vanished bar cannot hover"
    );
    fake_playlist(500);
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(
        a.playlist.scrollbar_hovered(),
        "a returning bar sees the still pointer"
    );

    a.mouse_leave();
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(
        !a.playlist.scrollbar_hovered(),
        "the last point is gone after a leave"
    );
}

#[test]
fn changing_playlists_with_the_same_count_invalidates_a_held_track() {
    let mut a = app();
    fake_playlist(5_000);
    a.refresh();
    let r = playlist_area(&a);
    let (x, y) = ((r.right() - 4.0) as i32, (r.bottom() - 6.0) as i32);
    a.mouse_down(x, y);
    let due = a.scrollbar_deadline().expect("track is held");

    // The host's info-only event keeps the same playlist and row geometry.
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    assert_eq!(a.scrollbar_deadline(), Some(due));
    fake::with(|h| h.pl[0] = "Different playlist".into());
    a.event(host::EV_PLAYLIST, 0.0);
    let offset = a.playlist.scroll();
    assert!(!a.playlist.scrollbar_held());
    assert!(a.scrollbar_deadline().is_none());
    a.scrollbar_tick(due);
    a.mouse_up(x, y);
    assert_eq!(a.playlist.scroll(), offset);
    assert!(queued(&a).is_empty());
}

#[test]
fn wheel_and_navigation_keys_interrupt_track_repeat_until_the_next_press() {
    for wheel in [true, false] {
        let mut a = app();
        fake_playlist(5_000);
        a.refresh();
        let r = playlist_area(&a);
        let (x, y) = ((r.right() - 4.0) as i32, (r.bottom() - 6.0) as i32);
        a.mouse_down(x, y);
        let due = a.scrollbar_deadline().expect("track is held");
        if wheel {
            a.wheel(x, y, 1.0);
            assert!(a.playlist.scroll() < f64::from(r.h));
        } else {
            assert!(a.key_down(0x24, Mods::NONE)); // Home
            apply(&mut a);
            assert_eq!(a.playlist.scroll(), 0.0);
        }
        let offset = a.playlist.scroll();
        assert!(a.playlist.scrollbar_held(), "keep the press until release");
        assert!(
            a.scrollbar_deadline().is_none(),
            "explicit scrolling owns the offset"
        );
        a.mouse_move(x, y - 1, true);
        a.scrollbar_tick(due);
        assert_eq!(a.playlist.scroll(), offset);
        a.mouse_up(x, y);
        a.mouse_down(x, y);
        assert!(
            a.scrollbar_deadline().is_some(),
            "a new track press starts paging"
        );
    }
}

#[test]
fn a_double_click_on_the_scrollbar_does_not_play_a_row() {
    let mut a = app();
    fake_playlist(5_000);
    a.refresh();
    let r = playlist_area(&a);
    let (x, y) = ((r.right() - 4.0) as i32, (r.y + 30.0) as i32);
    a.mouse_move(x, y, false);
    a.double_click(x, y);
    assert!(
        queued(&a).is_empty(),
        "the scrollbar is not a row: nothing selected, nothing played"
    );
}

#[test]
fn a_layout_that_shows_the_playlist_reads_its_rows_at_once() {
    let mut a = app_with_layout("(mdplay-layout 1 (slot album-art))");
    fake_playlist(20);
    assert_eq!(a.playlist.count(), 0, "the tree shows no playlist");
    // The same tree, with the playlist showing: the rows are read here rather than waiting for
    // the next foobar2000 event, so a fresh layout has no blank panel.
    a.set_layout(Layout::parse("(mdplay-layout 1 (slot playlist))").expect("the format"));
    assert_eq!(a.playlist.count(), 20);
    assert_eq!(a.playlist.title(0), "1. Artist - Track 1");
}

#[test]
fn switching_to_the_tab_that_holds_the_playlist_reads_its_rows_at_once() {
    let mut a = app_with_layout("(mdplay-layout 1 (tabs 0 (slot album-art) (slot playlist)))");
    fake_playlist(20);
    assert_eq!(a.playlist.count(), 0, "the playlist's tab is not showing");
    let (tabs, active) = tabs_of(&a);
    assert_eq!(active, 0);
    click(&mut a, tabs[1].cx(), tabs[1].cy());
    assert_eq!(tabs_of(&a).1, 1, "the playlist's tab shows");
    assert_eq!(a.playlist.count(), 20);
    assert_eq!(
        a.playlist.title(0),
        "1. Artist - Track 1",
        "the rows are there the moment the tab shows them"
    );
}

// ---- album groups (D-018) ----

/// An active playlist of `n` items in albums of `size`, nothing selected, focused or playing.
fn grouped_playlist(n: usize, size: usize) {
    fake_playlist(n);
    fake::with(|h| h.pl_keys = Some((0..n).map(|i| format!("Album {}", i / size)).collect()));
}

fn calls_of(prefix: &str) -> Vec<String> {
    fake::with(|h| h.calls.clone())
        .into_iter()
        .filter(|c| c.starts_with(prefix))
        .collect()
}

#[test]
fn the_groups_event_regroups_and_keeps_the_formatted_cells() {
    let mut a = app();
    grouped_playlist(30, 10);
    a.refresh();
    assert_eq!(a.playlist.rows(), 33);
    fake::with(|h| h.calls.clear());
    a.event(host::EV_GROUPS, 0.0);
    assert_eq!(calls_of("pl_groups"), ["pl_groups 0", "pl_groups 3"]);
    assert!(calls_of("pl_row").is_empty(), "the cells are kept");
    assert!(calls_of("pl_gtext").is_empty(), "and the headers");
}

/// Replaced by D-085: a header's click selects its album (it selected nothing before), and the
/// view still takes the list keys from it.
#[test]
fn a_click_on_a_group_header_selects_its_album_and_takes_the_list_keys() {
    let mut a = app();
    grouped_playlist(30, 10);
    a.refresh();
    let (x, y) = row_point(&a, 0);
    click(&mut a, x as f32, y as f32);
    assert_eq!(queued(&a), ["PlSelectMod(0, 10, Replace, Some(0))"]);
    assert_eq!(
        a.playlist.focus(),
        Some(0),
        "its first item focused at once"
    );
    assert!(a.key_down(VK_DOWN, Mods::NONE), "the view has the keys");
}

/// Down from an album's last item, which is scrolled off the top, onto the next album's first
/// item, which is the top row with its header just above the view: the focus steps over the
/// header (headers are never focused), and the view moves up one row so that header shows. Without
/// the header rule in `reveal` the item is already whole on screen and nothing would scroll.
#[test]
fn down_steps_over_a_header_onto_the_next_album() {
    let mut a = app();
    grouped_playlist(50, 10);
    a.refresh();
    let r = playlist_area(&a);
    // Item 9, the last of album 0, is row 10.
    let (x, y) = row_point(&a, 10);
    click(&mut a, x as f32, y as f32);
    assert_eq!(queued(&a), ["PlSelect(9)"]);
    apply(&mut a);
    // Scroll so item 10 (row 12) is the top row: album 1's header (row 11) is just above.
    assert!(a.playlist.scroll_by(12.0, r));
    a.refresh();
    assert_eq!(a.playlist.row_at(r, r.x + 40.0, r.y + 1.0), Some(10));
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    assert_eq!(queued(&a), ["PlSelect(10)"], "the header is stepped over");
    apply(&mut a);
    assert_eq!(a.playlist.scroll(), f64::from(11.0 * playlist::ROW_H));
    assert_eq!(
        a.playlist.row_kind_at(r, r.x + 40.0, r.y + 1.0),
        Some(playlist::rows::Row::Header(1)),
        "album 1's header is the top row"
    );
    assert_eq!(
        a.playlist
            .row_at(r, r.x + 40.0, r.y + playlist::ROW_H + 1.0),
        Some(10)
    );
}

/// Replaced by D-085: a header's double click selects its album and plays its first item (it did
/// nothing before).
#[test]
fn a_double_click_on_a_header_plays_its_first_item() {
    let mut a = app();
    grouped_playlist(30, 10);
    a.refresh();
    let (x, y) = row_point(&a, 11);
    a.mouse_move(x, y, false);
    a.double_click(x, y);
    assert_eq!(
        queued(&a),
        ["PlSelectMod(10, 10, Replace, Some(10))", "PlPlay(10)"],
        "album 1 selected, its first item played"
    );
}

// ---- the playlist's right-click menu (D-020) ----

/// An app over an active playlist whose menu the fake answers with the Default UI-like fixture.
fn menu_app(n: usize) -> App {
    let mut a = app();
    fake_playlist(n);
    fake::fake_menu();
    a.refresh();
    a
}

/// A right press and release at a logical point, in pixels as a posted message carries them.
fn right_click(a: &mut App, x: f32, y: f32, shift: bool) {
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.right_down(px, py);
    a.right_up(px, py, shift);
}

/// Opens the menu at row `row` and runs the actions, as a right click does.
fn open_menu_at(a: &mut App, row: usize) {
    let (x, y) = row_point(a, row);
    right_click(a, x as f32, y as f32, false);
    apply(a);
}

/// Whether a queued action asks for a menu with these options, whatever its point.
fn asks_for_menu(a: &App, full: bool, keyboard: bool) -> bool {
    a.pending.iter().any(|act| {
        matches!(
            act,
            Action::CtxOpen {
                full: f,
                keyboard: k,
                ..
            } if *f == full && *k == keyboard
        )
    })
}

#[test]
fn a_right_press_on_an_unselected_row_selects_it_and_the_release_asks_for_the_menu() {
    let mut a = menu_app(50);
    let (x, y) = row_point(&a, 3);
    a.right_down(x, y);
    assert_eq!(queued(&a), ["PlCtxSelect(3, 1)"]);
    // The overlay shows the selection at once, before foobar2000 has answered.
    assert!(a.playlist.is_selected(3));
    assert_eq!(a.playlist.focus(), Some(3));
    assert!(!asks_for_menu(&a, false, false), "nothing asked yet");
    a.right_up(x, y, false);
    assert!(
        asks_for_menu(&a, false, false),
        "the release asks for the menu"
    );
    assert_eq!(queued(&a).len(), 2, "the selection, then the menu");
    apply(&mut a);
    // foobar2000 agrees, and the menu is open.
    assert_eq!(fake::with(|h| h.pl_focus), 3);
    assert_eq!(
        fake::with(|h| h.pl_selected.iter().filter(|s| **s).count()),
        1
    );
    assert!(a.ctx.is_some(), "the menu opened");
}

#[test]
fn a_right_press_on_a_selected_row_keeps_the_selection_and_moves_the_focus() {
    let mut a = menu_app(50);
    fake::with(|h| {
        h.pl_selected[2] = true;
        h.pl_selected[3] = true;
        h.pl_selected[4] = true;
        h.pl_focus = 2;
    });
    a.refresh();
    let (x, y) = row_point(&a, 3);
    right_click(&mut a, x as f32, y as f32, false);
    assert_eq!(queued(&a)[0], "PlCtxSelect(3, 1)");
    apply(&mut a);
    let sel = fake::with(|h| h.pl_selected.clone());
    assert!(sel[2] && sel[3] && sel[4], "the selection stayed");
    assert_eq!(sel.iter().filter(|s| **s).count(), 3);
    assert_eq!(fake::with(|h| h.pl_focus), 3, "and the focus moved");
}

#[test]
fn a_right_press_on_a_header_selects_its_album_unless_it_is_all_selected() {
    let mut a = app();
    grouped_playlist(30, 10);
    fake::fake_menu();
    a.refresh();
    // Album 1's header is row 11; its items are 10..20.
    let (x, y) = row_point(&a, 11);
    a.right_down(x, y);
    assert_eq!(queued(&a), ["PlCtxSelect(10, 10)"]);
    a.right_up(x, y, false);
    apply(&mut a);
    let sel = fake::with(|h| h.pl_selected.clone());
    assert!(sel[10..20].iter().all(|s| *s), "the album is the selection");
    assert_eq!(sel.iter().filter(|s| **s).count(), 10);
    assert_eq!(
        fake::with(|h| h.pl_focus),
        10,
        "the focus is its first item"
    );
    // The same header, with the whole album already selected: the selection stays.
    a.event(host::EV_SELECTION, 0.0);
    a.paint();
    let (x, y) = row_point(&a, 11);
    right_click(&mut a, x as f32, y as f32, false);
    apply(&mut a);
    assert_eq!(
        fake::with(|h| h.pl_selected.iter().filter(|s| **s).count()),
        10,
        "nothing else was selected"
    );
}

#[test]
fn a_right_press_below_the_rows_selects_nothing() {
    let mut a = menu_app(3);
    let r = playlist_area(&a);
    let (x, y) = ((r.x + 40.0) as i32, (r.bottom() - 4.0) as i32);
    a.right_down(x, y);
    assert_eq!(queued(&a), ["PlCtxSelect(0, 0)"]);
    a.right_up(x, y, false);
    apply(&mut a);
    assert_eq!(
        fake::with(|h| h.pl_selected.iter().filter(|s| **s).count()),
        0,
        "the selection is empty"
    );
    assert!(
        a.ctx.is_some(),
        "foobar2000's menu for an empty selection is shown"
    );
}

#[test]
fn no_menu_from_the_scrollbar_or_outside_the_playlist() {
    let mut a = menu_app(5_000);
    let r = playlist_area(&a);
    // The scrollbar.
    let (x, y) = ((r.right() - 4.0) as i32, (r.y + 5.0) as i32);
    a.right_down(x, y);
    a.right_up(x, y, false);
    assert!(queued(&a).is_empty(), "{:?}", queued(&a));
    // The status bar under the panes (the album art pane has a menu of its own, D-076).
    a.right_down(60, 690);
    a.right_up(60, 690, false);
    assert!(queued(&a).is_empty(), "{:?}", queued(&a));
    assert!(a.ctx.is_none());
}

#[test]
fn shift_at_the_release_asks_for_the_full_menu() {
    let mut a = menu_app(50);
    let (x, y) = row_point(&a, 2);
    right_click(&mut a, x as f32, y as f32, true);
    assert!(asks_for_menu(&a, true, false), "{:?}", queued(&a));
    // Shift from the release only: the press alone does not know yet.
    let mut a = menu_app(50);
    let (x, y) = row_point(&a, 2);
    a.right_down(x, y);
    assert!(!asks_for_menu(&a, true, false));
    a.right_up(x, y, true);
    assert!(asks_for_menu(&a, true, false));
}

#[test]
fn the_menu_key_opens_at_the_focused_row_after_scrolling_it_into_view() {
    let mut a = menu_app(100);
    assert!(!a.playlist_keys, "nothing holds the list keys yet");
    a.context_key(false);
    assert!(a.pending.is_empty(), "no keys, no menu");
    // Click a row, then walk far away from it with End and back to the top so it is off screen.
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    a.wheel(x, y, -30.0);
    assert!(a.playlist.scroll() > 0.0);
    a.context_key(false);
    let r = playlist_area(&a);
    let focus = a.playlist.focus().expect("a focused row");
    assert!(
        a.playlist.item_rect(r, focus).is_some(),
        "the focused row is whole in the view again"
    );
    let row = a
        .playlist
        .item_rect(r, focus)
        .expect("the row is on screen");
    match a.pending.first() {
        Some(Action::CtxOpen {
            x,
            y,
            full,
            keyboard,
        }) => {
            assert!(keyboard, "the keyboard's own menu");
            assert!(!full);
            assert_eq!(
                (*x, *y),
                (row.cx(), row.cy()),
                "at the focused row's centre"
            );
        }
        other => panic!("no menu asked for: {other:?}"),
    }
}

#[test]
fn the_menu_is_built_by_the_action_not_inside_the_app() {
    let mut a = menu_app(50);
    fake::with(|h| h.calls.clear());
    let (x, y) = row_point(&a, 3);
    right_click(&mut a, x as f32, y as f32, false);
    assert!(calls_of("ctx_build").is_empty(), "the app built nothing");
    assert!(a.ctx.is_none());
    apply(&mut a);
    assert_eq!(
        calls_of("ctx_build"),
        ["ctx_build 0"],
        "the action built it"
    );
    assert!(a.ctx.is_some());
}

#[test]
fn choosing_an_item_closes_the_menu_and_queues_only_the_run() {
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    a.paint();
    let generation = a.ctx_gen;
    // Play is the first row of the fixture.
    // Remove is the second row of the fixture, under mdplay's own rows (D-085).
    let r = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("the top level")
        .row_rect(pledit::OWN_ROWS + 1);
    a.mouse_move(r.cx() as i32, r.cy() as i32, false);
    a.mouse_down(r.cx() as i32, r.cy() as i32);
    a.mouse_up(r.cx() as i32, r.cy() as i32);
    assert!(a.ctx.is_none(), "the menu closed");
    assert_eq!(
        queued(&a),
        [format!("CtxRun {{ generation: {generation}, id: 1 }}")],
        "only the run, no close before it"
    );
    apply(&mut a);
    assert_eq!(
        calls_of("ctx_run"),
        [format!("ctx_run {generation} 1")],
        "Remove ran"
    );
}

#[test]
fn escape_and_a_press_outside_close_and_release_the_menu() {
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    a.paint();
    let generation = a.ctx_gen;
    assert!(a.key_down(VK_ESCAPE, Mods::NONE), "the menu took the key");
    assert!(a.ctx.is_none());
    assert_eq!(queued(&a), [format!("CtxClose({generation})")]);
    apply(&mut a);
    assert_eq!(calls_of("ctx_close"), [format!("ctx_close {generation}")]);
    // A press outside every level closes it and selects nothing.
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    a.paint();
    let generation = a.ctx_gen;
    let before = fake::with(|h| h.pl_selected.clone());
    a.mouse_down(5, 5);
    a.mouse_up(5, 5);
    assert!(a.ctx.is_none());
    assert_eq!(
        queued(&a),
        [format!("CtxClose({generation})")],
        "nothing else"
    );
    apply(&mut a);
    assert_eq!(
        fake::with(|h| h.pl_selected.clone()),
        before,
        "the press selected nothing"
    );
}

#[test]
fn a_playlist_or_selection_change_while_open_closes_the_menu() {
    for (kind, value) in [(host::EV_PLAYLIST, 0.0), (host::EV_SELECTION, 0.0)] {
        let mut a = menu_app(50);
        open_menu_at(&mut a, 3);
        let generation = a.ctx_gen;
        a.event(kind, value);
        assert!(a.ctx.is_none(), "event {kind} closed the menu");
        assert_eq!(queued(&a), [format!("CtxClose({generation})")]);
        apply(&mut a);
        assert_eq!(calls_of("ctx_close"), [format!("ctx_close {generation}")]);
    }
    // A playback event leaves it alone.
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    a.event(5, 0.0); // MDP_EV_TIME: a playback event
    assert!(a.ctx.is_some(), "playback goes on under the menu");
    assert_eq!(calls_of("ctx_close").len(), 0);
}

#[test]
fn an_info_only_playlist_change_leaves_the_menu_open() {
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    assert!(a.ctx.is_some());
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    assert!(a.ctx.is_some(), "a tag write does not close it");
    assert!(queued(&a).is_empty(), "nothing was released");
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(a.ctx.is_none(), "a structural change does");
}

#[test]
fn losing_activation_closes_the_menu() {
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    let generation = a.ctx_gen;
    a.close_popups_on_deactivate();
    assert!(a.ctx.is_none());
    assert_eq!(queued(&a), [format!("CtxClose({generation})")]);
}

#[test]
fn a_resize_or_a_new_scale_closes_the_menu() {
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    let generation = a.ctx_gen;
    a.resize(1100, 740, 1.0);
    assert!(a.ctx.is_none());
    assert_eq!(queued(&a), [format!("CtxClose({generation})")]);
    // A new scale too, even at the same size.
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    a.resize(1100, 700, 1.5);
    assert!(a.ctx.is_none());
}

#[test]
fn a_context_request_while_another_popup_is_open_is_ignored() {
    let mut a = menu_app(50);
    // The order dropdown open.
    let lay = a.geom();
    click(&mut a, lay.order.cx(), lay.order.cy());
    assert!(a.menu.is_some());
    a.context_key(false);
    a.context_at(300, 300, false);
    assert!(
        !asks_for_menu(&a, false, false),
        "the dropdown keeps the request out"
    );
    assert!(a.ctx.is_none());
    // A right press closes the dropdown and opens no menu of its own.
    let (x, y) = row_point(&a, 3);
    a.right_down(x, y);
    assert!(a.menu.is_none(), "the dropdown closed");
    assert!(
        queued(&a).is_empty(),
        "and nothing was selected: {:?}",
        queued(&a)
    );
    a.right_up(x, y, false);
    assert!(!asks_for_menu(&a, false, false));
}

#[test]
fn an_empty_or_failed_build_shows_nothing_and_is_released() {
    // An empty menu: nothing is kept, and the release asks the shim for generation 0, which it
    // does not know.
    let mut a = menu_app(50);
    fake::with(|h| h.ctx_rows.clear());
    open_menu_at(&mut a, 3);
    assert!(a.ctx.is_none());
    assert_eq!(calls_of("ctx_close"), ["ctx_close 0"]);
    assert_eq!(fake::with(|h| h.ctx_kept), None);
    // A build whose rows are not a menu: the kept generation is released.
    let mut a = menu_app(50);
    fake::with(|h| h.ctx_rows[1].1 = 5); // a depth jump
    open_menu_at(&mut a, 3);
    assert!(a.ctx.is_none());
    let generation = fake::with(|h| h.ctx_gen);
    assert_eq!(calls_of("ctx_close"), [format!("ctx_close {generation}")]);
    assert_eq!(
        fake::with(|h| h.ctx_kept),
        None,
        "the kept menu was released"
    );
    // A failed build keeps nothing and needs no release.
    let mut a = menu_app(50);
    fake::with(|h| h.ctx_build_fails = true);
    open_menu_at(&mut a, 3);
    assert!(a.ctx.is_none());
    assert!(calls_of("ctx_close").is_empty());
}

#[test]
fn nothing_is_pending_while_a_menu_rests_open() {
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    a.paint();
    assert!(a.pending.is_empty(), "opening left nothing for the host");
    // A rest on a popup row arms the one-shot timer and opens nothing by itself.
    let r = a
        .ctx
        .as_ref()
        .and_then(|c| c.menu(0))
        .expect("the top level")
        .row_rect(pledit::OWN_ROWS + 3);
    a.mouse_move(r.cx() as i32, r.cy() as i32, false);
    assert!(a.dwell_key().is_some());
    assert!(a.pending.is_empty(), "a rest costs the host nothing");
    a.dwell_elapsed();
    assert!(
        a.pending.is_empty(),
        "and the submenu opening costs nothing either"
    );
    assert_eq!(a.ctx.as_ref().map(|c| c.levels()), Some(2));
}

#[test]
fn a_right_press_released_outside_the_window_opens_nothing_later() {
    let mut a = menu_app(50);
    let (x, y) = row_point(&a, 3);
    a.right_down(x, y);
    a.mouse_leave();
    a.right_up(x, y, false);
    assert!(
        !asks_for_menu(&a, false, false),
        "the pointer left: no menu"
    );
    // Through a cancelled press (a lost capture).
    let mut a = menu_app(50);
    let (x, y) = row_point(&a, 3);
    a.right_down(x, y);
    a.cancel_drag();
    a.right_up(x, y, false);
    assert!(!asks_for_menu(&a, false, false));
    // And through a left press, which takes the pointer for its own.
    let mut a = menu_app(50);
    let (x, y) = row_point(&a, 3);
    a.right_down(x, y);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.right_up(x, y, false);
    assert!(!asks_for_menu(&a, false, false));
}

#[test]
fn a_run_or_close_for_an_older_menu_does_nothing() {
    let mut a = menu_app(50);
    open_menu_at(&mut a, 3);
    let first = a.ctx_gen;
    open_menu_at(&mut a, 5);
    let second = a.ctx_gen;
    assert!(first != second, "{first} and {second}");
    fake::with(|h| h.calls.clear());
    a.pending.push(Action::CtxRun {
        generation: first,
        id: 0,
    });
    a.pending.push(Action::CtxClose(first));
    apply(&mut a);
    assert_eq!(calls_of("ctx_run"), [format!("ctx_run {first} 0")]);
    assert_eq!(
        fake::with(|h| h.ctx_kept),
        Some(second),
        "the second menu is kept"
    );
    // The second menu's own close releases it.
    a.pending.push(Action::CtxClose(second));
    apply(&mut a);
    assert_eq!(fake::with(|h| h.ctx_kept), None);
}

/// The owner's rule on top of the spec: a right press elsewhere in the playlist closes the open
/// menu and opens a new one at that row, as Default UI and Explorer do.
#[test]
fn a_right_press_elsewhere_in_the_playlist_closes_the_menu_and_opens_a_new_one_there() {
    let mut a = menu_app(50);
    open_menu_at(&mut a, 1);
    assert!(a.ctx.is_some(), "the first menu is open");
    let first = a.ctx_gen;
    let (x, y) = row_point(&a, 6);
    a.right_down(x, y);
    assert!(a.ctx.is_none(), "the press closed it");
    assert_eq!(
        queued(&a),
        [
            format!("CtxClose({first})"),
            "PlCtxSelect(6, 1)".to_string()
        ],
        "released, then the new selection"
    );
    assert!(a.playlist.is_selected(6), "the row shows selected at once");
    a.right_up(x, y, false);
    assert!(
        asks_for_menu(&a, false, false),
        "the release asks for a new menu"
    );
    apply(&mut a);
    assert!(a.ctx.is_some(), "the new menu opened at the row");
    assert!(a.ctx_gen != first);
    assert_eq!(fake::with(|h| h.pl_focus), 6, "on the row that was pressed");
    assert_eq!(fake::with(|h| h.ctx_kept), Some(a.ctx_gen));
    // A right press outside the playlist only closes it: nothing is armed.
    let first = a.ctx_gen;
    a.right_down(60, 690);
    a.right_up(60, 690, false);
    assert!(a.ctx.is_none());
    assert_eq!(
        queued(&a),
        [format!("CtxClose({first})")],
        "closed, not reopened"
    );
}

// ---- album art (D-021) ----

#[test]
fn the_list_keys_step_over_the_pad_rows_of_a_short_album() {
    fake::reset();
    // Two albums of one track: each is a header, its item and its pads, so the next album's first
    // track is rows below the last one (D-021 §4.3).
    fake_albums(1, 2);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    // The keyboard is pointed at the list, as a click there leaves it.
    a.playlist_keys = true;
    assert_eq!(a.playlist.focus(), Some(0));
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    assert_eq!(
        a.playlist.focus(),
        Some(1),
        "down from an album's last track is the next album's first"
    );
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    assert_eq!(a.playlist.focus(), Some(1), "the last item stays");
    assert!(a.key_down(VK_UP, Mods::NONE));
    assert_eq!(a.playlist.focus(), Some(0));
    // The selection the keys made is the host's own: one item, the new focus, and never a pad.
    assert_eq!(actions(&mut a), ["PlSelect(1)", "PlSelect(0)"]);
}

#[test]
fn a_click_on_a_pad_row_selects_nothing() {
    fake::reset();
    fake_albums(1, 4);
    fake::with(|h| h.pl_selected[2] = true);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.refresh();
    let r = playlist_area(&a);
    // Header, item, then pads: a click in the second row below the item is on a pad.
    assert_eq!(
        a.playlist
            .row_kind_at(r, r.x + 200.0, r.y + 2.5 * playlist::ROW_H),
        Some(playlist::rows::Row::Pad(0))
    );
    // A click in the middle of that pad row: nothing is selected and nothing plays.
    click(&mut a, r.x + 200.0, r.y + 2.5 * playlist::ROW_H);
    assert_eq!(actions(&mut a), Vec::<String>::new());
    assert_eq!(a.playlist.focus(), Some(0), "the focus did not move");
    // The same click on the item row above it does select.
    click(&mut a, r.x + 200.0, r.y + 1.5 * playlist::ROW_H);
    assert_eq!(actions(&mut a), vec!["PlSelect(0)".to_string()]);
}

#[test]
fn a_right_press_on_a_pad_row_clears_the_selection_and_opens_the_menu() {
    fake::reset();
    fake_albums(1, 4);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.refresh();
    let r = playlist_area(&a);
    let (px, py) = ((r.x + 200.0) as i32, (r.y + 2.5 * playlist::ROW_H) as i32);
    a.right_down(px, py);
    assert_eq!(
        actions(&mut a),
        vec!["PlCtxSelect(0, 0)".to_string()],
        "a pad row behaves as one below the last row does"
    );
    a.right_up(px, py, false);
    let after = actions(&mut a);
    assert!(
        after.iter().any(|x| x.starts_with("CtxOpen")),
        "the menu opens there as it does below the last row: {after:?}"
    );
}

#[test]
fn an_art_event_repaints_only_when_a_visible_album_got_its_cover() {
    fake::reset();
    fake_albums(1, 3);
    fake::with(|h| {
        h.art_pending = true;
        h.art.clear();
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    assert!(!fake::with(|h| h.art_calls.is_empty()), "the load asked");
    // Still running: the event changes nothing and asks for no repaint.
    a.dirty = false;
    a.event(host::EV_ART, 0.0);
    assert!(!a.dirty, "nothing to draw while the jobs run");
    // Now a cover is ready: the event installs it and asks for the repaint.
    fake::with(|h| {
        h.art_pending = false;
        h.art.insert(0, crate::art::fixtures::RGB.to_vec());
    });
    a.dirty = false;
    a.event(host::EV_ART, 0.0);
    assert!(a.dirty, "a visible album got its cover");
    // A second event with nothing new asks for no repaint.
    a.dirty = false;
    a.event(host::EV_ART, 0.0);
    assert!(!a.dirty);
    assert_eq!(a.playlist.art_size_for_test(), 88);
}

#[test]
fn a_dpi_change_asks_for_the_covers_at_the_new_size() {
    fake::reset();
    fake_albums(2, 3);
    fake::with(|h| {
        h.art.clear();
        for i in 0..6 {
            h.art.insert(i, crate::art::fixtures::RGB.to_vec());
        }
        h.art_calls.clear();
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let first = fake::with(|h| h.art_calls.clone());
    assert!(first.iter().all(|(_, size, _)| *size == 88));
    a.resize(1650, 1050, 1.5);
    a.refresh();
    let after = fake::with(|h| h.art_calls.clone());
    assert!(
        after[first.len()..].iter().any(|(_, size, _)| *size == 132),
        "150%: the new size is asked for"
    );
}

// ---- Layout Editing Mode (D-022) ----

use crate::layout::dock;
use crate::layout::edit::{CATALOG, Place, Side};
use edit::{
    BANNER_H, CMD_CUT, CMD_DONE, CMD_PASTE_RIGHT, CMD_REMOVE, CMD_RESET, KIND_ABOVE, KIND_BELOW,
    KIND_LEFT, KIND_REPLACE, KIND_RIGHT, KIND_TAB, element_cmd,
};

const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
    alt: false,
};
const CTRL_SHIFT: Mods = Mods {
    shift: true,
    ctrl: true,
    alt: false,
};
const VK_Y: u32 = 0x59;
const VK_Z: u32 = 0x5A;

/// An app over a playlist of rows, so a pane has something under the pointer.
fn rows_app() -> App {
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    a
}

fn edit_app() -> App {
    let mut a = rows_app();
    a.enter_edit();
    a.paint();
    layout_writes(); // what the start wrote, if anything
    a
}

fn cat(id: &str) -> usize {
    CATALOG
        .iter()
        .position(|c| *c == id)
        .expect("in the catalog")
}

fn chip_of(a: &App, element: &str) -> Rect {
    let mut h = dock::handles(&a.lay, a.main_rect())
        .into_iter()
        .find(|h| h.element == element)
        .unwrap_or_else(|| panic!("no handle for {element}"));
    if !h.tab {
        thread_local! {
            static GFX: std::cell::RefCell<Gfx> = std::cell::RefCell::new(Gfx::new());
        }
        let title = dui::slot_title(&a.dui, &Slot::new(h.element.clone()));
        GFX.with_borrow_mut(|gfx| {
            let mut bm = Bitmap::new(1, 1);
            let width = edit::chip_width(&mut Painter::new(&mut bm, gfx, a.scale), &title);
            h.rect.w = h.rect.w.min(width);
        });
    }
    h.rect
}

fn move_to(a: &mut App, x: f32, y: f32, left: bool) {
    a.mouse_move((x * a.scale) as i32, (y * a.scale) as i32, left);
}

fn press_at(a: &mut App, x: f32, y: f32) {
    move_to(a, x, y, false);
    a.mouse_down((x * a.scale) as i32, (y * a.scale) as i32);
}

fn release_at(a: &mut App, x: f32, y: f32) {
    a.mouse_up((x * a.scale) as i32, (y * a.scale) as i32);
}

/// A right press and release, with no host action run (as the window would, before win.rs runs
/// what was queued).
fn edit_right_click(a: &mut App, x: f32, y: f32) {
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_move(px, py, false);
    a.right_down(px, py);
    a.right_up(px, py, false);
}

fn tab_rects_of_stack(a: &App) -> Vec<Rect> {
    match &a
        .lay
        .solve(a.main_rect())
        .find(&[1, 1])
        .expect("stack")
        .kind
    {
        SolvedKind::Tabs { tabs, .. } => tabs.clone(),
        _ => panic!("a stack"),
    }
}

/// The default layout's tab stack.
fn stack_rect(a: &App) -> Rect {
    a.lay
        .solve(a.main_rect())
        .find(&[1, 1])
        .expect("the default layout's tab stack")
        .rect
}

/// Drags `element`'s chip onto a point and releases there.
fn drag_chip_to(a: &mut App, element: &str, x: f32, y: f32) {
    let c = chip_of(a, element);
    press_at(a, c.cx(), c.cy());
    move_to(a, c.cx() + 10.0, c.cy() + 10.0, true);
    move_to(a, x, y, true);
    release_at(a, x, y);
}

fn banner_button(a: &App, kind: edit::BannerBtn) -> Rect {
    a.banner_buttons()
        .into_iter()
        .find(|(k, ..)| *k == kind)
        .expect("the banner has the button")
        .1
}

#[test]
fn the_main_menu_has_edit_layout_above_preferences_checked_while_on_and_choosing_it_toggles() {
    let mut a = app();
    open_main_menu(&mut a);
    let items = &a.menu.as_ref().expect("open").items;
    assert_eq!(items[0].id, Choice::EditLayout);
    assert_eq!(items[1].id, Choice::Look);
    assert_eq!(items[2].id, Choice::Preferences);
    assert!(!items[0].checked);
    a.key_down(VK_DOWN, Mods::NONE);
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.editing, "the item turns the mode on");
    assert!(actions(&mut a).is_empty(), "it asks nothing of foobar2000");
    open_main_menu(&mut a);
    assert!(a.menu.as_ref().expect("open").items[0].checked);
    a.key_down(VK_DOWN, Mods::NONE);
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(!a.editing, "the same item turns it off");
}

#[test]
fn entering_closes_the_playlists_menu_and_adds_no_timer_of_its_own() {
    fake::reset();
    fake::fake_menu();
    fake_playlist(30);
    let mut a = App::new(1.0, 1100, 700);
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 0).expect("a row");
    edit_right_click(&mut a, row.cx(), row.cy());
    a.apply_actions();
    assert!(a.ctx.is_some(), "foobar2000's menu is open");
    a.enter_edit();
    assert!(a.ctx.is_none(), "entering closes it");
    assert!(
        actions(&mut a).iter().any(|s| s.starts_with("CtxClose")),
        "and releases the shim's menu"
    );
    // The mode asks for no tick: only a playing track does.
    assert!(!wants_tick(a.play_state(), true));
}

#[test]
fn escape_leaves_only_when_no_menu_drag_or_confirmation_is_open() {
    let mut a = edit_app();
    let r = a.playlist_rect().expect("a playlist");
    edit_right_click(&mut a, r.cx(), r.cy());
    assert!(a.edit_menu.is_some());
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(
        a.edit_menu.is_none() && a.editing,
        "Esc closes the menu first"
    );
    a.confirm_reset = true;
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(!a.confirm_reset && a.editing, "then the confirmation");
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(!a.editing, "Esc with nothing open leaves");
    assert!(
        !a.key_down(VK_ESCAPE, Mods::NONE),
        "outside the mode it is not consumed"
    );
}

#[test]
fn done_leaves_and_the_banner_moves_the_layout_down_by_its_height() {
    let mut a = app();
    let before = a.playlist_rect().expect("a playlist");
    let main = a.main_rect();
    a.enter_edit();
    let during = a.playlist_rect().expect("a playlist");
    assert_eq!(
        during.y,
        before.y + BANNER_H + dock::CHIP_BAND,
        "the playlist's top moves below the banner and the chip"
    );
    assert_eq!(a.main_rect().y, main.y + BANNER_H);
    assert_eq!(a.main_rect().bottom(), main.bottom(), "the bottom stays");
    let done = banner_button(&a, edit::BannerBtn::Done);
    click(&mut a, done.cx(), done.cy());
    assert!(!a.editing, "Done leaves");
    assert_eq!(a.playlist_rect(), Some(before), "the layout moves back up");
}

#[test]
fn a_left_press_in_the_playlist_selects_nothing_while_editing_and_a_double_click_plays_nothing() {
    let mut a = edit_app();
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 2).expect("a row");
    click(&mut a, row.cx(), row.cy());
    assert!(actions(&mut a).is_empty(), "no PlSelect");
    let (px, py) = (row.cx() as i32, row.cy() as i32);
    a.double_click(px, py);
    a.mouse_up(px, py);
    assert!(actions(&mut a).is_empty(), "no PlPlay either");
    assert!(!a.playlist_keys);
    a.playlist_keys = true;
    assert!(
        !a.key_down(VK_DOWN, Mods::NONE),
        "the list keys are off while editing"
    );
    assert!(actions(&mut a).is_empty());
}

#[test]
fn leaving_layout_edit_restores_the_viewport_without_moving_its_scroll_anchor() {
    for tabs in [false, true] {
        fake::reset();
        fake_albums(8, 40);
        if tabs {
            fake::fake_playlists(2);
        }
        let mut a = App::new(1.0, 1100, 700);
        assert_eq!(a.pls_strip_rect().is_some(), tabs);
        let before = playlist_area(&a);
        let tree = a.lay.to_text();
        let main = a.main_rect();
        // Keep both the top row and its clipped fraction; test a grouped view.
        assert!(a.playlist.scroll_by(30.25, before));
        a.reload_playlist();
        let top = |a: &App, r: Rect| a.playlist.row_kind_at(r, r.x + 40.0, r.y + 1.0);
        let anchor = top(&a, before);
        let scroll = a.playlist.scroll();
        a.enter_edit();
        let during = playlist_area(&a);
        assert!(during.y > before.y);
        assert_eq!(a.playlist.scroll(), scroll);
        assert_eq!(top(&a, during), anchor);
        // A scroll made in the mode is kept too, rather than restoring an entry snapshot.
        assert!(a.playlist.scroll_by(7.125, during));
        a.reload_playlist();
        let scroll = a.playlist.scroll();
        let anchor = top(&a, during);
        fake::with(|h| h.calls.clear());
        a.leave_edit();
        let after = playlist_area(&a);
        assert_eq!(after, before);
        assert_eq!(a.main_rect(), main);
        assert_eq!(a.lay.to_text(), tree);
        assert_eq!(a.playlist.scroll(), scroll);
        assert_eq!(top(&a, after), anchor);
        assert!(
            fake::with(|h| h.calls.iter().any(|s| s.starts_with("pl_sel "))),
            "the restored viewport reloads the rows the larger area exposes"
        );
    }
}

#[test]
fn a_right_release_opens_the_layout_menu_and_never_foobar2000s() {
    let mut a = edit_app();
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 1).expect("a row");
    edit_right_click(&mut a, row.cx(), row.cy());
    let sent = actions(&mut a);
    assert!(
        !sent
            .iter()
            .any(|s| s.starts_with("PlCtx") || s.starts_with("CtxOpen")),
        "{sent:?}"
    );
    assert!(a.edit_menu.is_some() && a.ctx.is_none());
    assert_eq!(a.edit_menu.as_ref().map(|m| m.1.as_str()), Some("playlist"));
}

#[test]
fn outside_the_mode_a_right_press_in_the_playlist_still_asks_for_foobar2000s_menu() {
    let mut a = rows_app();
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 1).expect("a row");
    edit_right_click(&mut a, row.cx(), row.cy());
    let sent = actions(&mut a);
    assert!(
        sent.iter().any(|s| s.starts_with("PlCtxSelect")),
        "{sent:?}"
    );
    assert!(sent.iter().any(|s| s.starts_with("CtxOpen")), "{sent:?}");
    assert!(a.edit_menu.is_none());
}

#[test]
fn the_menu_names_the_tab_pressed_on_or_a_stacks_active_element() {
    let mut a = edit_app();
    let tabs = tab_rects_of_stack(&a);
    edit_right_click(&mut a, tabs[1].cx(), tabs[1].cy());
    assert_eq!(a.edit_menu.as_ref().map(|m| m.1.as_str()), Some("spectrum"));
    a.close_edit_menu();
    let s = stack_rect(&a);
    edit_right_click(&mut a, s.cx(), s.bottom() - 4.0);
    assert_eq!(
        a.edit_menu.as_ref().map(|m| m.1.as_str()),
        Some("now-playing"),
        "the active slot"
    );
}

#[test]
fn the_menu_lists_free_elements_and_disables_what_cannot_be_done() {
    let a = edit_app();
    let level = a.build_edit_menu("playlist");
    let labels: Vec<&str> = level.nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Replace with",
            "Split left",
            "Split right",
            "Split above",
            "Split below",
            "Add as tab",
            "Cut",
            "Paste",
            "Remove",
            // The playlist's own choice (D-058).
            "Group by",
            "Hide tabs with one playlist",
            "Edit columns…",
            "Album art column",
            "Undo",
            "Redo",
            "Reset to default layout...",
            "Done editing"
        ]
    );
    let node = |l: &str| level.nodes.iter().find(|n| n.label == l).expect(l);
    let free = |l: &str| match &node(l).kind {
        crate::ctxmenu::Entry::Sub(s) => {
            s.nodes.iter().map(|n| n.label.clone()).collect::<Vec<_>>()
        }
        _ => panic!("a submenu"),
    };
    assert_eq!(
        free("Split right"),
        [
            "Properties",
            "Playlists",
            "Artwork and lyrics",
            "ListenBrainz",
            "Empty"
        ]
    );
    assert!(node("Split right").enabled && node("Cut").enabled && node("Remove").enabled);
    assert!(!node("Paste").enabled, "an empty clipboard");
    assert!(
        !node("Undo").enabled && !node("Redo").enabled,
        "no history yet"
    );
    assert_eq!(node("Cut").hint, "", "no key cuts, so no hint names one");
    assert_eq!(node("Undo").hint, "Ctrl+Z");
    assert_eq!(node("Redo").hint, "Ctrl+Y");

    // Every one of mdplay's own elements in use: only the empty element is left to place
    // (D-104: there may be any number of them), so the placing items list it alone.
    let mut b = edit_app();
    let mut all = Layout::default_layout();
    assert!(all.insert("playlist", "properties", Place::Tab));
    assert!(all.insert("playlist", "playlists", Place::Tab));
    assert!(all.insert("playlist", "lyrics", Place::Tab));
    assert!(all.insert("playlist", "listenbrainz", Place::Tab));
    assert_eq!(all.free_elements(), ["empty"]);
    b.set_layout(all);
    let level = b.build_edit_menu("playlist");
    for l in [
        "Replace with",
        "Split left",
        "Split right",
        "Split above",
        "Split below",
        "Add as tab",
    ] {
        let n = level.nodes.iter().find(|n| n.label == l).expect(l);
        assert!(n.enabled, "{l} has the empty element to place");
        let crate::ctxmenu::Entry::Sub(s) = &n.kind else {
            panic!("{l} is a submenu")
        };
        let labels: Vec<&str> = s.nodes.iter().map(|n| n.label.as_str()).collect();
        assert_eq!(labels, ["Empty"], "{l}");
    }
    // A single element cannot be cut or removed.
    b.set_layout(Layout::parse("(mdplay-layout 1 (slot playlist))").expect("one slot"));
    let level = b.build_edit_menu("playlist");
    for l in ["Cut", "Remove"] {
        let n = level.nodes.iter().find(|n| n.label == l).expect(l);
        assert!(!n.enabled, "{l} would empty the layout");
    }
}

#[test]
fn each_menu_command_applies_its_edit_saves_once_and_records_history() {
    let free = cat("properties");
    let cases: Vec<(u32, Place)> = vec![
        (element_cmd(KIND_LEFT, free), Place::Side(Side::Left)),
        (element_cmd(KIND_RIGHT, free), Place::Side(Side::Right)),
        (element_cmd(KIND_ABOVE, free), Place::Side(Side::Top)),
        (element_cmd(KIND_BELOW, free), Place::Side(Side::Bottom)),
        (element_cmd(KIND_TAB, free), Place::Tab),
    ];
    for (id, place) in cases {
        let mut a = edit_app();
        let mut want = a.lay.clone();
        assert!(want.insert("playlist", "properties", place));
        a.edit_command("playlist", id);
        assert_eq!(a.lay, want, "{id:#x}");
        assert_eq!(layout_writes(), [want.to_text()], "{id:#x} saves once");
        assert!(a.history.can_undo(), "{id:#x} is recorded");
    }
    let mut a = edit_app();
    a.edit_command("album-art", element_cmd(KIND_REPLACE, free));
    assert!(a.lay.contains("properties") && !a.lay.contains("album-art"));
    assert_eq!(layout_writes().len(), 1);
    assert!(a.history.can_undo());
    let mut a = edit_app();
    a.edit_command("album-art", CMD_REMOVE);
    assert!(!a.lay.contains("album-art"));
    assert_eq!(layout_writes().len(), 1);
    assert!(a.history.can_undo());
}

#[test]
fn an_edit_that_refuses_saves_nothing_and_records_nothing() {
    let mut a = edit_app();
    // "console" is already in the tree, so putting it beside a pane is refused.
    a.edit_command("playlist", element_cmd(KIND_RIGHT, cat("console")));
    a.edit_command("nowhere", CMD_REMOVE);
    assert!(layout_writes().is_empty());
    assert!(!a.history.can_undo());
    assert_eq!(a.lay, Layout::default_layout());
}

#[test]
fn a_menu_chosen_with_the_pointer_runs_its_command_and_a_disabled_row_does_nothing() {
    let mut a = edit_app();
    let r = a.playlist_rect().expect("a playlist");
    edit_right_click(&mut a, r.cx(), r.cy());
    a.paint();
    // Undo is disabled: clicking it changes nothing and leaves the menu open.
    let undo = a.edit_cascade().menu(0).expect("top").row_rect(9);
    click(&mut a, undo.cx(), undo.cy());
    assert!(a.edit_menu.is_some(), "a disabled row does not close it");
    assert!(layout_writes().is_empty());
    // Split right opens its submenu, whose one row is Properties.
    let split = a.edit_cascade().menu(0).expect("top").row_rect(2);
    click(&mut a, split.cx(), split.cy());
    a.paint();
    assert_eq!(a.edit_cascade().levels(), 2);
    let props = a.edit_cascade().menu(1).expect("sub").row_rect(0);
    click(&mut a, props.cx(), props.cy());
    assert!(a.edit_menu.is_none(), "the choice closes the menu");
    let mut want = Layout::default_layout();
    assert!(want.insert("playlist", "properties", Place::Side(Side::Right)));
    assert_eq!(a.lay, want);
    assert_eq!(layout_writes(), [want.to_text()]);
}

#[test]
fn the_menu_answers_the_keyboard() {
    let mut a = edit_app();
    let r = a.playlist_rect().expect("a playlist");
    edit_right_click(&mut a, r.cx(), r.cy());
    assert!(a.popup_open());
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    assert!(a.edit_menu.is_some());
    // Ctrl+Z with the menu open closes it and is not left to foobar2000.
    assert!(a.key_down(VK_Z, CTRL));
    assert!(a.edit_menu.is_none());
}

#[test]
fn ctrl_z_with_the_menu_open_closes_it_and_really_undoes() {
    let mut a = edit_app();
    a.edit_command("album-art", CMD_REMOVE);
    assert!(a.history.can_undo());
    let r = a.playlist_rect().expect("a playlist");
    edit_right_click(&mut a, r.cx(), r.cy());
    assert!(a.edit_menu.is_some());
    assert!(a.key_down(VK_Z, CTRL));
    assert!(a.edit_menu.is_none());
    assert_eq!(a.lay, Layout::default_layout(), "the removal is undone");
}

/// Holds the first divider and drags it `dx` px right, the button still down.
fn hold_divider(a: &mut App, dx: f32) -> (f32, f32) {
    let sp = splitter_at(a, &[], 0);
    let (x, y) = (sp.rect.cx(), sp.rect.cy());
    press_at(a, x, y);
    move_to(a, x + dx, y, true);
    (x, y)
}

#[test]
fn escape_during_a_divider_drag_puts_the_divider_back_and_stays_in_the_mode() {
    let mut a = edit_app();
    hold_divider(&mut a, 80.0);
    assert_ne!(a.lay, Layout::default_layout());
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(
        a.editing && a.split_drag.is_none(),
        "the drag ends, the mode stays"
    );
    assert_eq!(a.lay, Layout::default_layout(), "the divider is back");
    a.mouse_up(500, 300);
    assert!(layout_writes().is_empty());
    assert!(!a.history.can_undo());
}

#[test]
fn leaving_during_a_divider_drag_records_nothing_into_the_next_session() {
    let mut a = edit_app();
    let (x, y) = hold_divider(&mut a, 80.0);
    a.leave_edit();
    assert!(a.split_drag.is_none());
    release_at(&mut a, x + 80.0, y);
    a.enter_edit();
    assert!(!a.history.can_undo(), "no step from the last session");
    assert!(layout_writes().is_empty());
}

#[test]
fn a_divider_dragged_back_to_where_it_began_records_and_saves_nothing() {
    let mut a = edit_app();
    let (x, y) = hold_divider(&mut a, 80.0);
    move_to(&mut a, x, y, true);
    release_at(&mut a, x, y);
    assert_eq!(a.lay, Layout::default_layout());
    assert!(!a.history.can_undo());
    assert!(layout_writes().is_empty());
}

#[test]
fn undo_and_redo_keys_do_nothing_while_a_divider_is_held() {
    let mut a = edit_app();
    a.edit_command("album-art", CMD_REMOVE);
    a.edit_undo();
    assert!(a.history.can_redo());
    hold_divider(&mut a, 80.0);
    let held = a.lay.clone();
    assert!(a.key_down(VK_Z, CTRL), "consumed");
    assert!(a.key_down(VK_Y, CTRL), "consumed");
    assert!(a.split_drag.is_some(), "the drag is still held");
    assert_eq!(a.lay, held);
    assert!(a.history.can_redo(), "redo still holds the undone tree");
}

#[test]
fn the_wheel_still_scrolls_the_playlist_while_editing() {
    let mut a = rows_app();
    fake_playlist(500);
    a.refresh();
    a.enter_edit();
    let r = a.playlist_rect().expect("a playlist");
    a.wheel(r.cx() as i32, r.cy() as i32, -1.0);
    assert_eq!(a.playlist.scroll(), f64::from(3.0 * playlist::ROW_H));
}

#[test]
fn losing_activation_closes_the_layout_menu_and_stays_in_the_mode() {
    let mut a = edit_app();
    let r = a.playlist_rect().expect("a playlist");
    edit_right_click(&mut a, r.cx(), r.cy());
    assert!(a.edit_menu.is_some());
    a.close_popups_on_deactivate();
    assert!(a.edit_menu.is_none());
    assert!(a.editing);
}

#[test]
fn a_resize_or_dpi_change_closes_the_layout_menu() {
    let mut a = edit_app();
    let r = a.playlist_rect().expect("a playlist");
    edit_right_click(&mut a, r.cx(), r.cy());
    assert!(a.edit_menu.is_some());
    a.resize(1650, 1050, 1.5);
    assert!(a.edit_menu.is_none());
    assert!(a.editing);
}

#[test]
fn cut_then_paste_moves_an_element_and_a_cut_that_is_not_pasted_is_gone_on_leaving() {
    let mut a = edit_app();
    a.edit_command("album-art", CMD_CUT);
    assert!(!a.lay.contains("album-art"));
    assert_eq!(a.clipboard.as_deref(), Some("album-art"));
    assert_eq!(layout_writes().len(), 1);
    let level = a.build_edit_menu("playlist");
    assert!(
        level
            .nodes
            .iter()
            .find(|n| n.label == "Paste")
            .expect("Paste")
            .enabled
    );
    a.edit_command("playlist", CMD_PASTE_RIGHT);
    let mut want = Layout::default_layout();
    assert!(want.remove("album-art"));
    assert!(want.insert("playlist", "album-art", Place::Side(Side::Right)));
    assert_eq!(a.lay, want);
    assert!(a.clipboard.is_none(), "pasted once");
    assert_eq!(layout_writes().len(), 1);

    let mut a = edit_app();
    a.edit_command("album-art", CMD_CUT);
    a.leave_edit();
    assert!(a.clipboard.is_none(), "leaving drops the cut element");
    assert!(!a.lay.contains("album-art"), "and it stays out of the tree");
}

#[test]
fn dragging_a_chip_past_the_threshold_onto_a_side_zone_moves_the_pane_and_saves_once() {
    let mut a = edit_app();
    let s = stack_rect(&a);
    let c = chip_of(&a, "album-art");
    press_at(&mut a, c.cx(), c.cy());
    // Within the threshold: not yet a drag.
    move_to(&mut a, c.cx() + 3.0, c.cy() + 3.0, true);
    assert!(!a.edit_drag.as_ref().expect("held").active);
    move_to(&mut a, s.right() - 5.0, s.cy(), true);
    let d = a.edit_drag.as_ref().expect("held");
    assert!(d.active);
    let t = d.target.as_ref().expect("a target");
    assert_eq!(
        (t.target.as_str(), t.place),
        ("now-playing", Place::Side(Side::Right))
    );
    assert_eq!(a.cursor(), Cursor::Arrow, "the cursor stays the arrow");
    a.paint();
    release_at(&mut a, s.right() - 5.0, s.cy());
    assert!(a.edit_drag.is_none());
    let mut want = Layout::default_layout();
    assert!(want.move_element("album-art", "now-playing", Place::Side(Side::Right)));
    assert_eq!(a.lay, want);
    assert_eq!(layout_writes(), [want.to_text()]);
    assert!(a.history.can_undo());
}

#[test]
fn dropping_over_nothing_or_on_its_own_pane_changes_nothing_and_saves_nothing() {
    let mut a = edit_app();
    let own = chip_of(&a, "album-art");
    drag_chip_to(&mut a, "album-art", own.x + 60.0, own.y + 100.0);
    // Over the toolbar, outside the layout area.
    drag_chip_to(&mut a, "album-art", 300.0, 20.0);
    assert_eq!(a.lay, Layout::default_layout());
    assert!(layout_writes().is_empty());
    assert!(!a.history.can_undo());
    assert!(a.edit_drag.is_none());
}

#[test]
fn a_chip_press_that_never_moves_changes_nothing() {
    let mut a = edit_app();
    let c = chip_of(&a, "playlist");
    click(&mut a, c.cx(), c.cy());
    assert_eq!(a.lay, Layout::default_layout());
    assert!(layout_writes().is_empty());
}

#[test]
fn a_press_and_release_on_a_tab_without_moving_activates_it() {
    let mut a = edit_app();
    let tabs = tab_rects_of_stack(&a);
    press_at(&mut a, tabs[2].cx(), tabs[2].cy());
    assert!(
        layout_writes().is_empty(),
        "nothing happens before the release"
    );
    release_at(&mut a, tabs[2].cx(), tabs[2].cy());
    let w = layout_writes();
    assert_eq!(w.len(), 1, "the tab is saved once");
    assert!(w[0].contains("(tabs 2"), "{}", w[0]);
}

#[test]
fn a_tab_dragged_out_moves_its_element_and_does_not_activate_the_tab() {
    let mut a = edit_app();
    let tabs = tab_rects_of_stack(&a);
    let art = a.lay.element_rect(a.main_rect(), "album-art").expect("art");
    press_at(&mut a, tabs[1].cx(), tabs[1].cy());
    move_to(&mut a, tabs[1].cx() - 40.0, tabs[1].cy() + 60.0, true);
    move_to(&mut a, art.cx(), art.cy(), true);
    release_at(&mut a, art.cx(), art.cy());
    assert_eq!(layout_writes().len(), 1, "one save for the move alone");
    assert_eq!(a.lay.elements().len(), 5, "nothing lost");
    assert!(a.lay.contains("spectrum"));
    assert_ne!(a.lay, Layout::default_layout());
}

#[test]
fn escape_during_a_drag_cancels_it_and_a_lost_capture_does_too() {
    let mut a = edit_app();
    let s = stack_rect(&a);
    let c = chip_of(&a, "album-art");
    press_at(&mut a, c.cx(), c.cy());
    move_to(&mut a, s.cx(), s.cy(), true);
    assert!(a.edit_drag.as_ref().is_some_and(|d| d.active));
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(
        a.edit_drag.is_none() && a.editing,
        "the drag ends, the mode stays"
    );
    release_at(&mut a, s.cx(), s.cy());
    assert_eq!(a.lay, Layout::default_layout());
    assert!(layout_writes().is_empty());

    press_at(&mut a, c.cx(), c.cy());
    move_to(&mut a, s.cx(), s.cy(), true);
    a.cancel_drag();
    assert!(a.edit_drag.is_none());
    release_at(&mut a, s.cx(), s.cy());
    assert_eq!(a.lay, Layout::default_layout());
    assert!(layout_writes().is_empty());
}

#[test]
fn ctrl_z_ctrl_y_and_ctrl_shift_z_undo_and_redo_and_are_consumed() {
    let mut a = edit_app();
    a.edit_command("album-art", CMD_REMOVE);
    layout_writes();
    assert!(a.key_down(VK_Z, CTRL), "Ctrl+Z is consumed");
    assert_eq!(a.lay, Layout::default_layout());
    assert_eq!(
        layout_writes(),
        [Layout::default_layout().to_text()],
        "undo saves"
    );
    assert!(a.key_down(VK_Y, CTRL), "Ctrl+Y is consumed");
    assert!(!a.lay.contains("album-art"));
    assert!(a.key_down(VK_Z, CTRL));
    assert!(a.lay.contains("album-art"));
    assert!(a.key_down(VK_Z, CTRL_SHIFT), "Ctrl+Shift+Z is consumed");
    assert!(!a.lay.contains("album-art"));
    // With nothing left to redo they are still consumed and change nothing.
    assert!(a.key_down(VK_Y, CTRL));
    assert!(!a.lay.contains("album-art"));
    // Outside the mode they are foobar2000's.
    a.leave_edit();
    assert!(!a.key_down(VK_Z, CTRL));
}

#[test]
fn the_banners_undo_and_redo_buttons_work_and_are_inert_when_they_cannot() {
    let mut a = edit_app();
    let undo = banner_button(&a, edit::BannerBtn::Undo);
    click(&mut a, undo.cx(), undo.cy());
    assert!(layout_writes().is_empty(), "nothing to undo: inert");
    a.edit_command("album-art", CMD_REMOVE);
    layout_writes();
    click(&mut a, undo.cx(), undo.cy());
    assert_eq!(a.lay, Layout::default_layout());
    let redo = banner_button(&a, edit::BannerBtn::Redo);
    click(&mut a, redo.cx(), redo.cy());
    assert!(!a.lay.contains("album-art"));
}

#[test]
fn reset_needs_the_confirmation_and_can_be_undone() {
    let mut a = edit_app();
    a.edit_command("album-art", CMD_REMOVE);
    let edited = a.lay.clone();
    layout_writes();
    let reset = banner_button(&a, edit::BannerBtn::Reset);
    click(&mut a, reset.cx(), reset.cy());
    assert!(a.confirm_reset);
    assert_eq!(a.lay, edited, "asking changes nothing");
    assert!(layout_writes().is_empty());
    // Cancel backs out.
    let cancel = banner_button(&a, edit::BannerBtn::Cancel);
    click(&mut a, cancel.cx(), cancel.cy());
    assert!(!a.confirm_reset);
    assert_eq!(a.lay, edited);
    // Confirm resets, saves and records.
    click(&mut a, reset.cx(), reset.cy());
    let yes = banner_button(&a, edit::BannerBtn::ConfirmReset);
    click(&mut a, yes.cx(), yes.cy());
    assert!(!a.confirm_reset);
    assert_eq!(a.lay, Layout::default_layout());
    assert_eq!(layout_writes(), [Layout::default_layout().to_text()]);
    assert!(a.key_down(VK_Z, CTRL));
    assert_eq!(a.lay, edited, "the reset is undoable");
    // The menu's item asks for the same confirmation.
    a.edit_command("playlist", CMD_RESET);
    assert!(a.confirm_reset);
}

#[test]
fn leaving_clears_the_history_the_clipboard_the_menu_and_the_confirmation() {
    let mut a = edit_app();
    a.edit_command("album-art", CMD_CUT);
    assert!(a.history.can_undo() && a.clipboard.is_some());
    a.confirm_reset = true;
    let r = a.playlist_rect().expect("a playlist");
    edit_right_click(&mut a, r.cx(), r.cy());
    a.edit_command("playlist", CMD_DONE);
    assert!(!a.editing);
    assert!(!a.history.can_undo() && !a.history.can_redo());
    assert!(a.clipboard.is_none() && a.edit_menu.is_none() && !a.confirm_reset);
    a.enter_edit();
    assert!(!a.history.can_undo(), "a new session starts with none");
}

#[test]
fn a_divider_drag_while_editing_is_undoable_and_saved() {
    let mut a = edit_app();
    let sp = splitter_at(&a, &[], 0);
    let (x, y) = (sp.rect.cx(), sp.rect.cy());
    press_at(&mut a, x, y);
    move_to(&mut a, x + 80.0, y, true);
    release_at(&mut a, x + 80.0, y);
    assert_eq!(layout_writes().len(), 1, "saved as it always was");
    assert!(a.history.can_undo(), "and recorded");
    assert_ne!(a.lay, Layout::default_layout());
    assert!(a.key_down(VK_Z, CTRL));
    assert_eq!(a.lay, Layout::default_layout());
}

#[test]
fn a_divider_press_that_never_moves_records_nothing() {
    let mut a = edit_app();
    let sp = splitter_at(&a, &[], 0);
    click(&mut a, sp.rect.cx(), sp.rect.cy());
    assert!(!a.history.can_undo());
    assert!(layout_writes().is_empty());
}

#[test]
fn the_toolbar_keeps_working_and_the_volume_wheel_too_while_editing() {
    let mut a = edit_app();
    let lay = a.geom();
    let (x, y) = center(lay.buttons[1]);
    click(&mut a, x, y);
    assert_eq!(actions(&mut a), ["Pb(1)"]);
    let (x, y) = center(lay.volume);
    a.wheel(x as i32, y as i32, 1.0);
    assert_eq!(actions(&mut a), ["Volume(-18.0)"]);
}

#[test]
fn the_edit_view_has_a_frame_per_pane_and_a_chip_per_plain_slot_and_none_outside_the_mode() {
    let mut a = app();
    assert!(a.edit_view().is_none());
    let mut a = edit_app();
    let v = a.edit_view().expect("editing");
    assert_eq!(v.frames.len(), 3, "album art, playlist, the stack");
    assert_eq!(v.chips.len(), 2, "the stack's tabs are its own handles");
    assert_eq!(v.chips[0].1, "Album art");
}

/// Paint just the overlay over an arbitrary backdrop, with no pane frames or banner.
fn chips_on(a: &mut App, bg: Rgb, frames: bool) -> Bitmap {
    let mut view = a.edit_view().expect("editing");
    view.banner = Rect::new(0.0, 0.0, 0.0, 0.0);
    view.buttons.clear();
    view.text = String::new();
    if !frames {
        view.frames.clear();
    }
    let mut bmp = Bitmap::new(a.bmp.width, a.bmp.height);
    let mut p = Painter::new(&mut bmp, &mut a.gfx, a.scale);
    p.fill(Rect::new(0.0, 0.0, a.w, a.h), bg);
    let round = if a.skin.depth == theme::Depth::Cards {
        card_radius(&a.skin)
    } else {
        0.0
    };
    edit::paint_edit(
        &mut p,
        &view,
        &a.skin.pal,
        round,
        a.skin.radius.min(a.skin.menu.radius),
    );
    bmp
}

fn bitmap_rgb(bmp: &Bitmap, x: usize, y: usize) -> Rgb {
    let i = (y * bmp.width as usize + x) * 4;
    [bmp.pixels[i + 2], bmp.pixels[i + 1], bmp.pixels[i]]
}

#[test]
fn edit_chips_are_opaque_on_both_page_and_bar_in_all_states() {
    use mdshared_ui::appearance::Scheme;
    for scheme in [Scheme::Dark, Scheme::Light] {
        for depth in [theme::Depth::Tones, theme::Depth::Cards] {
            let mut a = edit_app();
            a.look.base.scheme = scheme;
            a.look.depth = depth;
            a.apply_look();
            let r = chip_of(&a, "playlist");
            let pal = a.skin.pal;
            assert_ne!(pal.press, pal.page);
            assert_ne!(pal.press, pal.bar);
            for state in [
                edit::ChipState::Rest,
                edit::ChipState::Hover,
                edit::ChipState::Held,
            ] {
                if state == edit::ChipState::Hover {
                    move_to(&mut a, r.cx(), r.cy(), false);
                } else if state == edit::ChipState::Held {
                    press_at(&mut a, r.cx(), r.cy());
                }
                let page = chips_on(&mut a, pal.page, false);
                let bar = chips_on(&mut a, pal.bar, false);
                // Across the flat interior, including the grip and the name, with nothing
                // showing through. Only the antialiased rounded corners may blend.
                for y in (r.y + 4.0).ceil() as usize..(r.bottom() - 4.0).floor() as usize {
                    for x in (r.x + 4.0).ceil() as usize..(r.right() - 4.0).floor() as usize {
                        assert_eq!(bitmap_rgb(&page, x, y), bitmap_rgb(&bar, x, y), "{state:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_playlist_strip_keeps_whole_tabs_and_the_playing_marker_beside_the_chip() {
    fake::reset();
    fake::fake_playlists(30);
    fake::with(|h| {
        h.pls_active = 1;
        h.pls_playing = 0;
    });
    fake_playlist(30);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.look.base.shadow = 0.0;
    a.apply_look();
    a.enter_edit();
    a.paint();
    let chip = chip_of(&a, "playlist");
    let tabs = a.pls_strip_rect().expect("the strip shows");
    let pal = a.skin.pal;
    assert!(tabs.x >= chip.right() + 6.0 && chip.bottom() <= tabs.bottom());
    assert_eq!(frame_rgb(&a, chip.cx(), chip.bottom() - 1.0), pal.press);
    assert_eq!(frame_rgb(&a, chip.right() + 2.0, tabs.cy()), pal.bar);
    assert_eq!(frame_rgb(&a, tabs.x + 12.0, tabs.cy()), pal.accent);
    assert_eq!(
        frame_rgb(&a, a.playlists.tab_rect(tabs, 1).cx(), tabs.y + 23.0),
        pal.page
    );
}

#[test]
fn edit_chips_do_not_cover_pane_content_with_or_without_playlist_tabs() {
    use mdshared_ui::appearance::Scheme;
    for (scheme, depth) in [
        (Scheme::Dark, theme::Depth::Tones),
        (Scheme::Light, theme::Depth::Cards),
    ] {
        for tabs in [false, true] {
            fake::reset();
            fake_albums(12, 5);
            if tabs {
                fake::fake_playlists(3);
            }
            let mut a = App::new(1.0, 1100, 700);
            a.look.base.scheme = scheme;
            a.look.base.shadow = 0.0;
            a.look.depth = depth;
            a.apply_look();
            a.enter_edit();
            a.paint();
            let p = a.skin.pal;
            let band = if depth == theme::Depth::Cards {
                p.page
            } else {
                p.bar
            };
            let view = a.edit_view().unwrap();
            let rows = playlist_area(&a);
            // The column header and the rows below it (D-058): the band ends where it starts.
            let body = playlist_body(&a);
            assert_eq!(a.pls_strip_rect().is_some(), tabs);
            assert_eq!(
                a.playlist.row_kind_at(rows, rows.x + 40.0, rows.y + 2.0),
                Some(playlist::rows::Row::Header(0))
            );
            let chip = chip_of(&a, "playlist");
            assert!(chip.bottom() + 6.0 <= body.y);
            // The bottom of the band is blank across the pane: its last 5 px, or below the tabs
            // where they share its middle with the chip (D-055), which leaves 3. The album header
            // must paint visibly below it, not just be clipped out or hit-tested elsewhere.
            let blank = a
                .pls_strip_rect()
                .map_or(body.y - 5.0, |s| s.bottom().ceil());
            assert!(body.y - blank >= 3.0, "a gap under the tabs");
            for y in blank as usize..body.y as usize {
                for x in (body.x + 15.0) as usize..(body.right() - 15.0) as usize {
                    assert_eq!(bitmap_rgb(a.bitmap(), x, y), band, "band at {x},{y}");
                }
            }
            assert!(
                ((rows.y + 4.0) as usize..(rows.y + 18.0) as usize).any(|y| {
                    ((rows.x + 12.0) as usize..(rows.x + 130.0) as usize)
                        .any(|x| bitmap_rgb(a.bitmap(), x, y) != p.page)
                }),
                "the first album header is painted below the band"
            );
            for (r, title, _) in view.chips {
                assert_eq!(
                    frame_rgb(&a, r.right() + 2.0, r.bottom() + 2.0),
                    band,
                    "the {title} label has a band of its own"
                );
            }
        }
    }
}

#[test]
fn edit_chip_pixels_stay_inside_the_pane_border_even_at_fractional_dpi() {
    let mut a = edit_app();
    a.look.depth = theme::Depth::Cards;
    a.look.base.radius = 12.0;
    a.apply_look();
    a.resize(1290, 890, 1.5);
    let view = a.edit_view().expect("editing");
    let pal = a.skin.pal;
    let labels = chips_on(&mut a, pal.page, false);
    let with_frames = chips_on(&mut a, pal.page, true);
    let mut count = 0;
    for y in 0..labels.height as usize {
        for x in 0..labels.width as usize {
            let rgb = bitmap_rgb(&labels, x, y);
            if rgb != pal.page {
                count += 1;
                assert!(
                    view.frames.iter().any(|r| r
                        .inset(3.0)
                        .contains((x as f32 + 0.5) / a.scale, (y as f32 + 0.5) / a.scale)),
                    "chip pixel ({x}, {y}) outside a pane's inner edge"
                );
                // Comparing with the rounded border detects corner overlap, too.
                assert_eq!(rgb, bitmap_rgb(&with_frames, x, y));
            }
        }
    }
    assert!(count > 100, "there are actually chips painted");
}

#[test]
fn edit_chip_states_change_colour_not_geometry() {
    let mut a = edit_app();
    let r = chip_of(&a, "album-art");
    let p = a.skin.pal;
    let sample = |a: &mut App, expected| {
        let view = a.edit_view().expect("editing");
        assert_eq!(view.chips[0].0, r);
        assert_eq!(view.chips[0].2, expected);
        let bmp = chips_on(a, p.page, false);
        bitmap_rgb(&bmp, r.cx() as usize, (r.bottom() - 2.0) as usize)
    };
    assert_eq!(sample(&mut a, edit::ChipState::Rest), p.press);
    move_to(&mut a, r.cx(), r.cy(), false);
    assert_eq!(
        sample(&mut a, edit::ChipState::Hover),
        mix(p.press, p.accent, 0.18)
    );
    press_at(&mut a, r.cx(), r.cy());
    assert_eq!(sample(&mut a, edit::ChipState::Held), p.accent);
    move_to(&mut a, r.cx() + 15.0, r.cy() + 15.0, true);
    assert!(a.edit_drag.as_ref().is_some_and(|d| d.active));
    assert_eq!(sample(&mut a, edit::ChipState::Held), p.accent);
}

#[test]
fn edit_chips_fit_the_measured_name_and_only_the_visible_label_is_a_handle() {
    let mut a = edit_app();
    let pl = chip_of(&a, "playlist");
    let art = chip_of(&a, "album-art");
    assert!(pl.w < art.w && art.w < dock::CHIP_W);
    press_at(&mut a, pl.right() + 3.0, pl.cy());
    assert!(a.edit_drag.is_none(), "outside the visible label");
    press_at(&mut a, pl.right() - 3.0, pl.cy());
    assert_eq!(
        a.edit_drag.as_ref().map(|d| d.element.as_str()),
        Some("playlist")
    );
}

#[test]
fn edit_chips_have_the_same_six_dot_grip_with_a_gap_before_the_name() {
    let mut a = edit_app();
    // Whole-pixel pane origin differences make the two grip masks directly comparable.
    a.resize(1100, 700, 1.0);
    let a_chip = chip_of(&a, "album-art");
    let p_chip = chip_of(&a, "playlist");
    let pal = a.skin.pal;
    let b = chips_on(&mut a, pal.page, false);
    let sample = |r: Rect, dx: f32, dy: f32| {
        bitmap_rgb(&b, (r.x + dx).round() as usize, (r.y + dy).round() as usize)
    };
    for y in 3..17 {
        for x in 6..20 {
            assert_eq!(
                sample(a_chip, x as f32, y as f32),
                sample(p_chip, x as f32, y as f32)
            );
        }
    }
    for y in [6.0, 10.0, 14.0] {
        assert_eq!(sample(p_chip, 8.0, y), pal.muted);
        assert_eq!(sample(p_chip, 12.0, y), pal.muted);
        assert_eq!(sample(p_chip, 10.0, y), pal.press, "gap between columns");
        assert_eq!(sample(p_chip, 18.0, y), pal.press, "gap before name");
    }
}

fn full_chips(a: &App) -> Vec<String> {
    assert!(a.editing);
    dock::handles(&a.lay, a.main_rect())
        .into_iter()
        .filter(|h| !h.tab && a.edit_chip_state(&h.element) != edit::ChipState::Rest)
        .map(|h| dui::slot_title(&a.dui, &Slot::new(h.element)))
        .collect()
}

#[test]
fn every_chip_starts_faint_and_the_one_under_the_pointer_is_full() {
    let mut a = edit_app();
    assert!(full_chips(&a).is_empty());
    let r = chip_of(&a, "playlist");
    a.dirty = false;
    move_to(&mut a, r.cx(), r.cy(), false);
    assert_eq!(full_chips(&a), ["Playlist"]);
    assert!(a.dirty);
}

#[test]
fn moving_within_a_chip_or_over_pane_content_repaints_nothing() {
    let mut a = edit_app();
    let r = chip_of(&a, "playlist");
    move_to(&mut a, r.cx(), r.cy(), false);
    a.dirty = false;
    move_to(&mut a, r.cx() + 1.0, r.cy(), false);
    assert!(!a.dirty, "inside the same chip");
    // Over a pane's content, away from every chip: faint stays faint.
    let mut b = edit_app();
    let pl = b.playlist_rect().expect("a playlist");
    move_to(&mut b, pl.cx(), pl.bottom() - 20.0, false);
    b.dirty = false;
    move_to(&mut b, pl.cx() + 3.0, pl.bottom() - 20.0, false);
    assert!(!b.dirty);
    assert!(full_chips(&b).is_empty());
}

#[test]
fn moving_off_a_chip_makes_it_faint_again_with_one_repaint() {
    let mut a = edit_app();
    let r = chip_of(&a, "playlist");
    move_to(&mut a, r.cx(), r.cy(), false);
    a.dirty = false;
    let pl = a.playlist_rect().expect("a playlist");
    move_to(&mut a, pl.cx(), pl.bottom() - 20.0, false);
    assert!(a.dirty);
    assert!(full_chips(&a).is_empty());
    a.dirty = false;
    move_to(&mut a, pl.cx() + 2.0, pl.bottom() - 20.0, false);
    assert!(!a.dirty);
}

#[test]
fn the_pointer_leaving_the_window_makes_the_chip_faint() {
    let mut a = edit_app();
    let r = chip_of(&a, "playlist");
    move_to(&mut a, r.cx(), r.cy(), false);
    a.dirty = false;
    a.mouse_leave();
    assert!(a.dirty);
    assert!(full_chips(&a).is_empty());
}

#[test]
fn the_chip_held_is_full_even_when_the_pointer_has_left_it() {
    let mut a = edit_app();
    let r = chip_of(&a, "album-art");
    press_at(&mut a, r.cx(), r.cy());
    assert_eq!(full_chips(&a), ["Album art"], "pressed, before any drag");
    let pl = a.playlist_rect().expect("a playlist");
    move_to(&mut a, pl.cx(), pl.cy(), true);
    assert!(a.edit_drag.as_ref().is_some_and(|d| d.active));
    assert_eq!(full_chips(&a), ["Album art"], "dragged, pointer elsewhere");
    // Even with the hover on another chip, only the one held is full.
    a.edit_chip_hover = Some("playlist".into());
    assert_eq!(
        full_chips(&a),
        ["Album art"],
        "the hover does not count in a drag"
    );
    a.cancel_drag();
}

#[test]
fn leaving_the_mode_forgets_the_hovered_chip() {
    let mut a = edit_app();
    let r = chip_of(&a, "playlist");
    move_to(&mut a, r.cx(), r.cy(), false);
    assert!(a.edit_chip_hover.is_some());
    a.leave_edit();
    assert!(a.edit_chip_hover.is_none());
}

#[test]
fn a_chip_pressed_and_released_in_place_stays_full() {
    let mut a = edit_app();
    let r = chip_of(&a, "playlist");
    press_at(&mut a, r.cx(), r.cy());
    release_at(&mut a, r.cx(), r.cy());
    assert_eq!(full_chips(&a), ["Playlist"], "no move follows the release");
}

#[test]
fn after_a_drop_the_chip_under_the_release_point_is_full() {
    let mut a = edit_app();
    let r = chip_of(&a, "album-art");
    press_at(&mut a, r.cx(), r.cy());
    let solved = a.lay.solve(a.main_rect());
    let stack = solved.find(&[1, 1]).expect("the stack");
    let (x, y) = (stack.rect.right() - 20.0, stack.rect.cy());
    move_to(&mut a, r.cx() + 12.0, r.cy() + 12.0, true);
    move_to(&mut a, x, y, true);
    release_at(&mut a, x, y);
    let under = dock::handles(&a.lay, a.main_rect())
        .into_iter()
        .find(|h| !h.tab && h.rect.contains(x, y))
        .map(|h| Slot::new(h.element).title().to_string());
    let full = full_chips(&a);
    match under {
        Some(t) => assert_eq!(full, [t]),
        None => assert!(full.is_empty()),
    }
    // And a drop that lands exactly on a chip: release over the Playlist chip's own place.
    let mut b = edit_app();
    let art = chip_of(&b, "album-art");
    let pl = chip_of(&b, "playlist");
    press_at(&mut b, art.cx(), art.cy());
    move_to(&mut b, art.cx() + 12.0, art.cy() + 12.0, true);
    move_to(&mut b, pl.cx(), pl.cy(), true);
    release_at(&mut b, pl.cx(), pl.cy());
    let now = dock::handles(&b.lay, b.main_rect())
        .into_iter()
        .find(|h| !h.tab && h.rect.contains(pl.cx(), pl.cy()))
        .map(|h| Slot::new(h.element).title().to_string());
    assert_eq!(full_chips(&b).first().cloned(), now);
}

#[test]
fn a_volume_drag_across_a_chip_lights_no_chip() {
    let mut a = edit_app();
    let lay = a.geom();
    let (vx, vy) = center(lay.volume);
    press_at(&mut a, vx, vy);
    let r = chip_of(&a, "playlist");
    move_to(&mut a, r.cx(), r.cy(), true);
    assert!(full_chips(&a).is_empty());
    release_at(&mut a, r.cx(), r.cy());
}

// A layout change under a pointer that did not move: the chip it is over is found again (D-055).

#[test]
fn an_edit_under_a_still_pointer_finds_the_chip_now_there() {
    let mut a = edit_app();
    let old = chip_of(&a, "album-art");
    move_to(&mut a, old.cx(), old.cy(), false);
    assert_eq!(full_chips(&a), ["Album art"]);
    a.edit_command("album-art", CMD_CUT);
    let now = chip_of(&a, "playlist");
    assert!(
        now.contains(old.cx(), old.cy()),
        "the playlist took the album art's place"
    );
    assert_eq!(
        full_chips(&a),
        ["Playlist"],
        "the chip under the pointer, not the one that left"
    );
}

#[test]
fn an_undo_under_a_still_pointer_puts_the_hover_on_the_chip_it_shows() {
    let mut a = edit_app();
    let start = chip_of(&a, "playlist");
    move_to(&mut a, start.cx(), start.cy(), false);
    assert_eq!(full_chips(&a), ["Playlist"]);
    a.edit_command("album-art", CMD_CUT);
    let moved = chip_of(&a, "playlist");
    assert!(
        !moved.contains(start.cx(), start.cy()),
        "the playlist's chip moved with its pane"
    );
    move_to(&mut a, moved.cx(), moved.cy(), false);
    assert_eq!(full_chips(&a), ["Playlist"]);
    assert!(a.key_down(VK_Z, CTRL));
    assert_eq!(a.lay, Layout::default_layout());
    assert_eq!(
        full_chips(&a),
        ["Album art"],
        "the pointer is over the album art's chip again"
    );
}

#[test]
fn a_resize_under_a_still_pointer_recomputes_the_chip() {
    let mut a = edit_app();
    let chip = chip_of(&a, "playlist");
    move_to(&mut a, chip.cx(), chip.cy(), false);
    assert_eq!(full_chips(&a), ["Playlist"]);
    a.resize(560, 700, 1.0);
    assert!(
        dock::handles(&a.lay, a.main_rect())
            .iter()
            .all(|h| h.tab || !h.rect.contains(chip.cx(), chip.cy())),
        "no chip is under the pointer after the resize"
    );
    assert!(
        full_chips(&a).is_empty(),
        "the hover cleared with the panes' move"
    );
}

#[test]
fn a_dpi_change_keeps_the_pointer_at_its_device_pixel_when_it_recomputes() {
    let mut a = edit_app();
    let chip = chip_of(&a, "playlist");
    move_to(&mut a, chip.cx(), chip.cy(), false);
    assert_eq!(full_chips(&a), ["Playlist"]);
    a.resize(1650, 1050, 1.5);
    let (x, y) = (chip.cx() / 1.5, chip.cy() / 1.5);
    assert!(
        dock::handles(&a.lay, a.main_rect())
            .iter()
            .all(|h| h.tab || !h.rect.contains(x, y)),
        "at 150% the pointer is over no chip"
    );
    assert!(
        full_chips(&a).is_empty(),
        "the logical place under the pointer changed"
    );
}

#[test]
fn escaping_a_pane_drag_finds_the_chip_under_the_pointer_without_moving_again() {
    let mut a = edit_app();
    let art = chip_of(&a, "album-art");
    let pl = chip_of(&a, "playlist");
    press_at(&mut a, art.cx(), art.cy());
    move_to(&mut a, pl.cx(), pl.cy(), true);
    assert_eq!(full_chips(&a), ["Album art"]);
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.editing && a.edit_drag.is_none());
    assert_eq!(full_chips(&a), ["Playlist"]);
}

#[test]
fn capture_loss_finds_hover_after_volume_seek_scrollbar_and_pane_drags() {
    for drag in ["volume", "seek", "scrollbar", "pane"] {
        let mut a = playing_app(20.0, 120.0, false);
        fake_playlist(5_000);
        a.refresh();
        if drag == "scrollbar" {
            let r = playlist_area(&a);
            press_at(&mut a, r.right() - 4.0, r.y + 5.0);
            assert!(a.playlist.is_dragging());
        }
        a.enter_edit();
        match drag {
            "volume" => {
                let (x, y) = center(a.geom().volume);
                press_at(&mut a, x, y);
                assert!(a.vol_drag);
            }
            "seek" => {
                let (x, y) = center(a.geom().seek);
                press_at(&mut a, x, y);
                assert!(a.seek_drag.is_some());
            }
            "pane" => {
                let art = chip_of(&a, "album-art");
                press_at(&mut a, art.cx(), art.cy());
                assert!(a.edit_drag.is_some());
            }
            _ => {}
        }
        let pl = chip_of(&a, "playlist");
        move_to(&mut a, pl.cx(), pl.cy(), true);
        assert!(!full_chips(&a).contains(&"Playlist".to_string()), "{drag}");
        a.cancel_drag();
        assert!(!a.vol_drag && a.seek_drag.is_none() && !a.playlist.is_dragging());
        assert!(a.edit_drag.is_none());
        assert_eq!(full_chips(&a), ["Playlist"], "{drag}");
    }
}

#[test]
fn divider_button_up_uses_its_own_point_with_or_without_a_preceding_move() {
    for moved in [false, true] {
        let mut a = edit_app();
        let sp = splitter_at(&a, &[1], 0);
        press_at(&mut a, sp.rect.cx(), sp.rect.cy());
        assert!(a.split_drag.is_some());
        if moved {
            let art = chip_of(&a, "album-art");
            move_to(&mut a, art.cx(), art.cy() + 16.0, true);
        }
        assert_eq!(a.split_drag.as_ref().unwrap().moved, moved);
        let pl = chip_of(&a, "playlist");
        let (x, y) = (pl.cx().trunc(), pl.cy().trunc());
        release_at(&mut a, x, y);
        assert_eq!(full_chips(&a), ["Playlist"], "moved: {moved}");
        assert_eq!(a.last_pointer, (x, y));
    }
}

#[test]
fn a_volume_release_keeps_its_new_pointer_point_for_the_next_resize() {
    let mut a = edit_app();
    let (x, y) = center(a.geom().volume);
    press_at(&mut a, x, y);
    assert!(a.vol_drag);
    let art = chip_of(&a, "album-art");
    release_at(&mut a, art.cx(), art.cy());
    assert_eq!(full_chips(&a), ["Album art"]);
    a.resize(1104, 700, 1.0);
    assert_eq!(full_chips(&a), ["Album art"], "no intervening move");
}

#[test]
fn look_and_its_picker_block_hover_on_resize_and_closing_look_reconciles_it() {
    let mut a = edit_app();
    let art = chip_of(&a, "album-art");
    move_to(&mut a, art.cx(), art.cy(), false);
    assert_eq!(full_chips(&a), ["Album art"]);
    a.look.base.accent = mdshared_ui::appearance::AccentFrom::Custom(a.look.custom);
    a.open_look();
    assert!(a.edit_chip_hover.is_none(), "opening Look clears the chip");
    move_to(&mut a, art.cx(), art.cy(), false);
    a.resize(1110, 700, 1.0);
    assert!(
        a.edit_chip_hover.is_none(),
        "resize can't hit-test behind Look"
    );
    a.paint();
    open_custom_picker(&mut a);
    let pl = chip_of(&a, "playlist");
    move_to(&mut a, pl.cx(), pl.cy(), false);
    a.resize(1108, 700, 1.0);
    assert!(a.look_colour_open());
    assert!(
        a.edit_chip_hover.is_none(),
        "resize can't hit-test behind the picker"
    );
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.modal_form_open() && !a.look_colour_open());
    assert!(full_chips(&a).is_empty());
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(!a.modal_form_open());
    assert_eq!(
        full_chips(&a),
        ["Playlist"],
        "closing Look needs no mouse move"
    );
}

#[test]
fn the_palette_clears_chip_hover_on_show_and_restores_it_on_dismiss_or_choose() {
    use crate::host::{CtxKind, CtxRow};

    for key in [VK_ESCAPE, VK_RETURN] {
        let mut a = edit_app();
        let art = chip_of(&a, "album-art");
        move_to(&mut a, art.cx(), art.cy(), false);
        assert_eq!(full_chips(&a), ["Album art"]);
        // The palette is supplied by the host after an open request.
        assert!(a.show_palette(
            1,
            vec![CtxRow {
                kind: CtxKind::Command(1),
                depth: 0,
                checked: false,
                radio: false,
                enabled: true,
                label: "Command".into(),
            }]
        ));
        assert!(
            a.edit_chip_hover.is_none(),
            "showing the palette clears hover"
        );
        a.paint();
        assert!(a.key_down(key, Mods::NONE));
        assert!(!a.palette_open());
        assert_eq!(full_chips(&a), ["Album art"], "closed with {key:#x}");
    }
}

#[test]
fn entering_the_mode_lights_the_chip_under_a_still_pointer() {
    let mut a = edit_app();
    let chip = chip_of(&a, "playlist");
    a.leave_edit();
    move_to(&mut a, chip.cx(), chip.cy(), false);
    assert!(
        a.edit_chip_hover.is_none(),
        "outside the mode no chip is lit"
    );
    a.enter_edit();
    assert_eq!(full_chips(&a), ["Playlist"]);
}

#[test]
fn the_layout_menu_holds_the_hover_and_every_close_finds_it_again() {
    let mut a = edit_app();
    let art = chip_of(&a, "album-art");
    let pl = chip_of(&a, "playlist");
    move_to(&mut a, art.cx(), art.cy(), false);
    assert_eq!(full_chips(&a), ["Album art"]);
    // Opened on the lit chip: it stays lit while the menu is open.
    edit_right_click(&mut a, art.cx(), art.cy());
    assert!(a.edit_menu.is_some());
    assert_eq!(full_chips(&a), ["Album art"], "held while the menu is open");
    // The pointer goes to another chip with the menu open; Esc closes the menu and finds it.
    move_to(&mut a, pl.cx(), pl.cy(), false);
    assert_eq!(full_chips(&a), ["Album art"], "still held");
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.edit_menu.is_none() && a.editing);
    assert_eq!(full_chips(&a), ["Playlist"], "Esc");
    // Deactivation closes it the same way.
    edit_right_click(&mut a, pl.cx(), pl.cy());
    move_to(&mut a, art.cx(), art.cy(), false);
    a.close_popups_on_deactivate();
    assert!(a.edit_menu.is_none());
    assert_eq!(full_chips(&a), ["Album art"], "deactivation");
    // A command that moves no pane (Reset only asks) closes it too.
    edit_right_click(&mut a, art.cx(), art.cy());
    move_to(&mut a, pl.cx(), pl.cy(), false);
    assert!(a.key_down(VK_UP, Mods::NONE));
    assert!(a.key_down(VK_UP, Mods::NONE));
    assert!(a.key_down(VK_RETURN, Mods::NONE));
    assert!(a.edit_menu.is_none() && a.confirm_reset, "Reset... ran");
    assert_eq!(a.lay, Layout::default_layout());
    assert_eq!(full_chips(&a), ["Playlist"], "a command that moved nothing");
}

#[test]
fn entering_the_mode_or_a_resize_keeps_the_active_last_tab_whole() {
    fake::reset();
    fake::fake_playlists(30);
    fake::with(|h| h.pls_active = 29);
    fake_playlist(30);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    let whole = |a: &App| {
        let s = a.pls_strip_rect().expect("the strip shows");
        let t = a.playlists.tab_rect(s, 29);
        t.x >= s.x - 0.01 && t.right() <= s.right() + 0.01
    };
    assert!(whole(&a), "the active last tab is whole before the mode");
    a.enter_edit();
    assert!(
        whole(&a),
        "entering the mode keeps it whole beside the chip"
    );
    a.leave_edit();
    a.enter_edit();
    a.resize(1000, 700, 1.0);
    assert!(whole(&a), "a narrower window while editing keeps it whole");
}

#[test]
fn the_tabs_beside_the_chip_share_its_middle_and_end_inside_the_band() {
    fake::reset();
    fake::fake_playlists(3);
    fake_playlist(30);
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.enter_edit();
    let chip = chip_of(&a, "playlist");
    let tabs = a.pls_strip_rect().expect("the strip shows");
    assert!((tabs.cy() - chip.cy()).abs() < 0.01, "{tabs:?} {chip:?}");
    let pane = a.playlist_element_rect().expect("a playlist");
    assert!(tabs.bottom() <= pane.y + dock::CHIP_BAND);
    // The playlist's body, its column header first (D-058), starts where the band ends.
    assert_eq!(playlist_body(&a).y, pane.y + dock::CHIP_BAND);
    assert_eq!(
        playlist_area(&a).y,
        pane.y + dock::CHIP_BAND + playlist::HEAD_H
    );
}

#[test]
fn an_undo_after_the_pointer_left_lights_no_chip() {
    let mut a = edit_app();
    a.edit_command("album-art", CMD_CUT);
    let chip = chip_of(&a, "playlist");
    move_to(&mut a, chip.cx(), chip.cy(), false);
    assert_eq!(full_chips(&a), ["Playlist"]);
    a.mouse_leave();
    assert!(a.edit_chip_hover.is_none());
    assert!(a.key_down(VK_Z, CTRL));
    assert_eq!(a.lay, Layout::default_layout(), "the undo ran");
    assert!(
        full_chips(&a).is_empty(),
        "the pointer is gone, so nothing is lit"
    );
}

#[test]
fn an_undo_during_a_volume_or_seek_drag_lights_no_chip_and_the_release_finds_it() {
    for drag in ["volume", "seek"] {
        let mut a = playing_app(20.0, 120.0, false);
        fake_playlist(30);
        a.refresh();
        a.enter_edit();
        a.edit_command("album-art", CMD_CUT);
        let bar = if drag == "volume" {
            a.geom().volume
        } else {
            a.geom().seek
        };
        let (vx, vy) = center(bar);
        press_at(&mut a, vx, vy);
        assert!(a.vol_drag || a.seek_drag.is_some(), "{drag} held");
        let chip = chip_of(&a, "playlist");
        move_to(&mut a, chip.cx(), chip.cy(), true);
        assert!(
            full_chips(&a).is_empty(),
            "the {drag} drag passing over a chip lights none"
        );
        assert!(a.key_down(VK_Z, CTRL));
        assert_eq!(a.lay, Layout::default_layout(), "the undo ran");
        assert!(
            full_chips(&a).is_empty(),
            "and lights none while the {drag} drag is held"
        );
        // Windows sends no move after a release in place: the release itself finds the chip
        // under it, in the panes the undo put back.
        let chip = chip_of(&a, "playlist");
        release_at(&mut a, chip.cx(), chip.cy());
        assert!(!a.vol_drag && a.seek_drag.is_none());
        assert_eq!(full_chips(&a), ["Playlist"], "{drag}");
    }
}

#[test]
fn a_scrollbar_drag_held_into_the_mode_lights_no_chip_until_its_release() {
    // The mode entered (by its key) with the playlist's scrollbar held.
    let mut a = app();
    fake_playlist(5_000);
    a.refresh();
    // Where the album art's chip will be once the mode shows its banner.
    a.enter_edit();
    let chip = chip_of(&a, "album-art");
    a.leave_edit();
    let r = playlist_area(&a);
    let (x, y) = (r.right() - 4.0, r.y + 5.0);
    press_at(&mut a, x, y);
    assert!(a.playlist.is_dragging());
    move_to(&mut a, chip.cx(), chip.cy(), true);
    a.enter_edit();
    assert!(a.playlist.is_dragging());
    assert!(
        full_chips(&a).is_empty(),
        "entering the mode under a scrollbar drag lights no chip"
    );
    move_to(&mut a, chip.cx() + 1.0, chip.cy(), true);
    assert!(
        full_chips(&a).is_empty(),
        "nor does the drag passing over it"
    );
    release_at(&mut a, chip.cx() + 1.0, chip.cy());
    assert!(!a.playlist.is_dragging());
    assert_eq!(full_chips(&a), ["Album art"]);
}

#[test]
fn a_divider_drag_lights_no_chip_while_it_moves_and_finds_one_at_its_release_or_abort() {
    // The inner split's divider: the album art's chip keeps its place beside it.
    let mut a = edit_app();
    let sp = splitter_at(&a, &[1], 0);
    let chip = chip_of(&a, "album-art");
    press_at(&mut a, sp.rect.cx(), sp.rect.cy());
    assert!(a.split_drag.is_some());
    move_to(&mut a, chip.cx(), chip.cy(), true);
    assert!(
        full_chips(&a).is_empty(),
        "a divider drag passing over a chip lights none"
    );
    release_at(&mut a, chip.cx(), chip.cy());
    assert_eq!(
        full_chips(&a),
        ["Album art"],
        "the release finds the chip under the pointer"
    );
    // Esc puts the divider back and finds the chip under the pointer too.
    let sp = splitter_at(&a, &[1], 0);
    press_at(&mut a, sp.rect.cx(), sp.rect.cy());
    move_to(&mut a, chip.cx(), chip.cy(), true);
    assert!(full_chips(&a).is_empty());
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.split_drag.is_none() && a.editing);
    assert_eq!(full_chips(&a), ["Album art"]);
}

// ---- the look (D-024) ----

use crate::theme;

/// A fresh app over a stopped fake host that has `text` stored as its look.
fn look_app(text: &str) -> App {
    fake::reset();
    fake::with(|h| h.look = text.to_string());
    App::new(1.0, 1100, 700)
}

/// Two albums of three tracks, grouped, the first with a cover, its second track playing.
fn cover_app(look: &crate::look::Look) -> App {
    fake::reset();
    fake::play(10.0, 200.0, false);
    fake::with(|h| {
        h.look = look.to_text();
        h.art.insert(0, crate::art::fixtures::RGB.to_vec());
        let mut keys = Vec::new();
        for (album, n) in [("A - One", 3), ("B - Two", 3)] {
            for t in 1..=n {
                h.pl.push(format!("{album} {t}"));
                keys.push(album.to_string());
                for (script, text) in crate::playlist::columns::SCRIPTS.iter().zip([
                    album.to_string(),
                    t.to_string(),
                    format!("Song {t}"),
                    "3:00".to_string(),
                ]) {
                    h.pl_cols
                        .entry(script.to_str().expect("ASCII").to_string())
                        .or_default()
                        .push(text);
                }
            }
        }
        h.pl_selected = vec![false; h.pl.len()];
        h.pl_keys = Some(keys);
        h.pl_focus = -1;
        h.pl_playing = 1;
    });
    let mut a = App::new(1.0, 1100, 700);
    a.event(host::EV_ART, 0.0);
    a
}

#[test]
fn with_no_stored_look_the_owners_default_is_drawn() {
    let a = app();
    assert_eq!(a.look, crate::look::Look::default());
    assert_eq!(a.skin.pal, theme::palette());
    assert_eq!(a.skin.rows, theme::Rows::Bar);
    assert_eq!(a.skin.depth, theme::Depth::TonesShadows);
}

#[test]
fn a_stored_look_is_read_at_start() {
    let mut l = crate::look::Look::default();
    l.base.scheme = mdshared_ui::appearance::Scheme::Warm;
    l.rows = theme::Rows::Rounded;
    let a = look_app(&l.to_text());
    assert_eq!(a.skin.pal.page, theme::WARM_PALETTE.page);
    assert_eq!(a.skin.rows, theme::Rows::Rounded);
}

#[test]
fn look_in_the_menu_opens_the_dialog_and_it_takes_every_key() {
    let mut a = app();
    a.choose(Choice::Look);
    assert!(a.modal_form_open());
    let before = a.playlist.focus();
    assert!(a.key_down(VK_DOWN, Mods::NONE), "the dialog had the key");
    assert!(a.char_in('x'));
    assert!(actions(&mut a).is_empty(), "nothing reached foobar2000");
    assert_eq!(a.playlist.focus(), before);
    a.key_down(VK_ESCAPE, Mods::NONE);
    assert!(!a.modal_form_open(), "Escape closed it");
    assert!(!a.key_down(VK_DOWN, Mods::NONE), "closed, it takes no key");
}

#[test]
fn a_change_in_the_dialog_is_saved_applied_and_colours_the_title_bar() {
    use mdshared_ui::settings::{Outcome, Value};
    let mut a = app();
    a.choose(Choice::Look);
    fake::with(|h| h.calls.clear());
    a.look_outcome(Outcome::Changed {
        id: crate::look::ID_SCHEME,
        value: Value::Choice(1),
    });
    assert_eq!(a.skin.pal.page, theme::LIGHT_PALETTE.page);
    let saved = fake::with(|h| h.look.clone());
    assert_eq!(
        crate::look::Look::parse(&saved),
        a.look,
        "the text saved is the look"
    );
    let acts = actions(&mut a);
    assert!(
        acts.iter().any(|x| x.starts_with("Caption { dark: false")),
        "{acts:?}"
    );
    // The same choice again changes nothing, saves nothing and asks for nothing.
    fake::with(|h| h.calls.clear());
    a.look_outcome(Outcome::Changed {
        id: crate::look::ID_SCHEME,
        value: Value::Choice(1),
    });
    assert!(fake::with(|h| h.calls.is_empty()));
    assert!(actions(&mut a).is_empty());
}

#[test]
fn the_accent_follows_the_playing_albums_cover() {
    let a = cover_app(&crate::look::Look::default());
    assert!(a.cover.is_some(), "the playing album's cover was read");
    assert_ne!(a.skin.pal.accent, theme::ACCENT);
    // With the theme's own accent the cover changes nothing.
    let mut l = crate::look::Look::default();
    l.base.accent = mdshared_ui::appearance::AccentFrom::Theme;
    let b = cover_app(&l);
    assert_eq!(b.skin.pal.accent, theme::ACCENT);
}

#[test]
fn the_playing_albums_cover_is_asked_for_first() {
    fake::reset();
    fake::play(10.0, 200.0, false);
    fake::with(|h| {
        let mut keys = Vec::new();
        // Thirty albums of one track; the last one plays, off screen.
        for i in 0..30 {
            h.pl.push(format!("t{i}"));
            keys.push(format!("Album {i}"));
            h.art.insert(i, crate::art::fixtures::RGB.to_vec());
        }
        h.pl_selected = vec![false; 30];
        h.pl_keys = Some(keys);
        h.pl_focus = -1;
        h.pl_playing = 29;
    });
    let _a = App::new(1.0, 1100, 700);
    let calls = fake::with(|h| h.art_calls.clone());
    assert_eq!(calls.first().map(|c| c.0), Some(29), "{calls:?}");
}

/// The colour at a logical point of the last frame (stored BGRA), at 100%.
fn frame_rgb(a: &App, x: f32, y: f32) -> [u8; 3] {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

fn luma(c: [u8; 3]) -> u32 {
    c.iter().map(|v| *v as u32).sum()
}

#[test]
fn tones_and_shadows_darken_the_panes_under_the_bars_and_tones_do_not() {
    let mut a = app();
    let main = a.main_rect();
    let x = main.x + main.w * 0.7;
    a.look.depth = theme::Depth::Tones;
    a.apply_look();
    a.paint();
    let (top, below, foot) = (
        frame_rgb(&a, x, main.y + 1.0),
        frame_rgb(&a, x, main.y + 14.0),
        frame_rgb(&a, x, main.bottom() - 1.0),
    );
    a.look.depth = theme::Depth::TonesShadows;
    a.apply_look();
    a.paint();
    assert!(
        luma(frame_rgb(&a, x, main.y + 1.0)) < luma(top),
        "under the toolbar"
    );
    assert_eq!(frame_rgb(&a, x, main.y + 14.0), below, "past its reach");
    assert!(
        luma(frame_rgb(&a, x, main.bottom() - 1.0)) < luma(foot),
        "above the status bar"
    );
}

#[test]
fn a_joined_order_menu_opens_flush_and_draws_its_field_as_the_tab() {
    for joined in [true, false] {
        let mut a = app();
        a.look.base.joined = joined;
        a.apply_look();
        let lay = a.geom();
        click(&mut a, lay.order.cx(), lay.order.cy());
        a.paint();
        let m = a.menu.as_ref().expect("the order menu").rect();
        assert_eq!(menu::joins(lay.order, m), joined);
        // The seam under the field: open in the popup's colour when joined, the field's frame
        // when not.
        let seam = frame_rgb(&a, lay.order.right() - 26.0, lay.order.bottom() - 0.5);
        assert_eq!(seam == a.skin.pal.popup, joined, "{seam:?}");
    }
}

#[test]
fn a_right_click_under_the_look_dialog_selects_and_opens_nothing() {
    let mut a = menu_app(10);
    a.choose(Choice::Look);
    let r = a.playlist_rect().expect("the layout has a playlist");
    // A row beside the dialog, clear of its card.
    let row = a.playlist.item_rect(r, 2).expect("the row");
    let (px, py) = ((r.right() - 10.0) as i32, row.cy() as i32);
    a.right_down(px, py);
    a.right_up(px, py, false);
    assert!(
        actions(&mut a).is_empty(),
        "nothing selected, nothing opened"
    );
    assert!(a.ctx.is_none());
    assert!(a.modal_form_open());
}

#[test]
fn the_look_dialog_lets_the_systems_own_keys_through() {
    let mut a = app();
    a.choose(Choice::Look);
    let alt = Mods {
        alt: true,
        ..Mods::NONE
    };
    assert!(!a.key_down(0x73, alt), "Alt+F4 goes on to Windows");
    assert!(!a.key_down(0x79, Mods::NONE), "F10");
    assert!(a.key_down(0x73, Mods::NONE), "F4 alone is the dialog's");
    // Alt+Space on the focused toggle opens the system menu and changes nothing.
    let joined = a.look.base.joined;
    a.select_look_page(5);
    let f = a.look_form.as_mut().expect("open");
    assert!(f.focus_row(crate::look::ID_JOINED));
    assert!(!a.key_down(0x20, alt), "Alt+Space goes on to Windows");
    assert_eq!(a.look.base.joined, joined, "the toggle did not flip");
    // AltGr (Ctrl+Alt) types: the dialog keeps it.
    let altgr = Mods {
        alt: true,
        ctrl: true,
        ..Mods::NONE
    };
    assert!(a.key_down(0x33, altgr));
    assert!(a.modal_form_open());
}

#[test]
fn ctrl_a_in_the_custom_colour_selects_its_text_so_typing_replaces_it() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    let f = a.look_form.as_mut().expect("open");
    assert!(f.focus_row(crate::look::ID_CUSTOM));
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    assert!(a.key_down(0x41, ctrl));
    for ch in "#102030".chars() {
        a.char_in(ch);
    }
    assert_eq!(a.look.custom, [0x10, 0x20, 0x30]);
}

#[test]
fn a_new_system_accent_is_applied_when_the_look_uses_it() {
    let mut l = crate::look::Look::default();
    l.base.accent = mdshared_ui::appearance::AccentFrom::System;
    let mut a = look_app(&l.to_text());
    assert_eq!(
        a.skin.pal.accent,
        theme::ACCENT,
        "no desktop accent in the tests yet"
    );
    a.set_system_accent(Some([0x20, 0x60, 0xe0]));
    assert_ne!(a.skin.pal.accent, theme::ACCENT);
}

#[test]
fn an_album_without_a_cover_playing_next_takes_the_accent_back_to_the_themes() {
    let mut a = cover_app(&crate::look::Look::default());
    assert_ne!(a.skin.pal.accent, theme::ACCENT);
    // The second album (items 3 to 5) has no cover.
    fake::with(|h| h.pl_playing = 4);
    a.event(host::EV_ART, 0.0);
    a.event(host::EV_ART, 0.0);
    assert_eq!(a.skin.pal.accent, theme::ACCENT);
}

/// The Look dialog open in a window too short for it, so its body scrolls.
fn short_dialog() -> App {
    fake::reset();
    let mut a = App::new(1.0, 900, 320);
    a.choose(Choice::Look);
    a.paint();
    a
}

#[test]
fn the_wheel_scrolls_the_look_dialog_a_notch_at_a_time_the_right_way() {
    let mut a = short_dialog();
    let body = a.look_form.as_ref().expect("open").body_rect();
    let (px, py) = (body.cx() as i32, body.cy() as i32);
    a.wheel(px, py, -1.0);
    let down = a.look_form.as_ref().expect("open").scroll();
    assert!(down >= 16.0, "a notch down scrolls towards the end: {down}");
    a.wheel(px, py, 1.0);
    assert_eq!(a.look_form.as_ref().expect("open").scroll(), 0.0);
}

#[test]
fn a_double_click_that_closes_the_look_dialog_does_not_reach_the_row_under_it() {
    let mut a = menu_app(10);
    a.choose(Choice::Look);
    a.paint();
    let r = a.playlist_rect().expect("the layout has a playlist");
    let row = a.playlist.item_rect(r, 2).expect("the row");
    let (px, py) = ((r.right() - 10.0) as i32, row.cy() as i32);
    a.mouse_down(px, py);
    assert!(!a.modal_form_open(), "a press on the backdrop closed it");
    a.mouse_up(px, py);
    a.double_click(px, py);
    a.mouse_up(px, py);
    assert!(actions(&mut a).is_empty(), "nothing played or selected");
    // The next click is the window's again.
    a.mouse_down(px, py);
    a.mouse_up(px, py);
    assert!(!actions(&mut a).is_empty(), "a later click selects");
}

#[test]
fn a_drag_in_the_look_dialog_ends_when_its_button_up_is_lost() {
    let mut a = short_dialog();
    let body = a.look_form.as_ref().expect("open").body_rect();
    let (tx, ty) = ((body.right() - 5.0) as i32, (body.y + 6.0) as i32);
    // Held, the thumb follows the pointer.
    a.mouse_down(tx, ty);
    a.mouse_move(tx, ty + 60, true);
    let held = a.look_form.as_ref().expect("open").scroll();
    assert!(held > 0.0, "the thumb was grabbed");
    // The button-up is lost: a move with the button up drags nothing.
    a.mouse_move(tx, ty + 120, false);
    assert_eq!(a.look_form.as_ref().expect("open").scroll(), held);
}

#[test]
fn with_shadows_the_bars_end_in_their_shadow_and_with_tones_in_a_hairline() {
    let mut a = app();
    // The bars' last row, left of every control.
    let (x, y) = (3.0, a.geom().bars_end - 0.5);
    a.look.depth = theme::Depth::Tones;
    a.apply_look();
    a.paint();
    assert_eq!(frame_rgb(&a, x, y), a.skin.pal.line);
    a.look.depth = theme::Depth::TonesShadows;
    a.apply_look();
    a.paint();
    assert_eq!(frame_rgb(&a, x, y), a.skin.pal.bar);
}

#[test]
fn the_bars_keep_their_hairline_when_no_shadow_is_cast() {
    // Tones and shadows, but the shadow at 0% or panes too low for it: nothing would mark where
    // the bars end, so the hairline does.
    let mut a = app();
    let (x, y) = (3.0, a.geom().bars_end - 0.5);
    a.look.depth = theme::Depth::TonesShadows;
    a.look.base.shadow = 0.0;
    a.apply_look();
    a.paint();
    assert_eq!(frame_rgb(&a, x, y), a.skin.pal.line, "shadows at 0%");
    // Too faint to see (10%: the first row moves the page by a level): the hairline still.
    a.look.base.shadow = 0.1;
    a.apply_look();
    a.paint();
    assert_eq!(frame_rgb(&a, x, y), a.skin.pal.line, "shadows at 10%");
    // Strong enough to show (20%): the shadow, no hairline.
    a.look.base.shadow = 0.2;
    a.apply_look();
    a.paint();
    assert_ne!(frame_rgb(&a, x, y), a.skin.pal.line, "shadows at 20%");
    // A light page casts from the same setting, though its shadow is under half as dark.
    a.look.base.scheme = mdshared_ui::appearance::Scheme::Light;
    a.look.base.shadow = 0.3;
    a.apply_look();
    a.paint();
    assert!(!a.skin.pal.dark);
    assert_ne!(
        frame_rgb(&a, x, y),
        a.skin.pal.line,
        "light, shadows at 30%"
    );
    fake::reset();
    let mut low = App::new(1.0, 1100, 120 + caption::CAPTION_H as u32);
    low.look.depth = theme::Depth::TonesShadows;
    low.apply_look();
    let main = low.main_rect();
    assert!(main.h < 24.0, "panes {} high", main.h);
    low.paint();
    assert_eq!(frame_rgb(&low, x, y), low.skin.pal.line, "panes too low");
    // A strength that is not a number casts nothing either.
    a.look.base.shadow = f32::NAN;
    a.apply_look();
    a.paint();
    assert_eq!(frame_rgb(&a, x, y), a.skin.pal.line, "shadows not a number");
}

/// Where the order field's arrow has its point, from its middle: the ink of its middle two
/// columns, below the middle for an arrow that points down and above for one that points up.
/// `bg` is the field's fill, taken at the top of the arrow's square.
fn arrow_lean(a: &App) -> f32 {
    let lay = a.geom();
    let (cx, cy) = (lay.order.right() - 15.0, lay.order.cy());
    let bg = luma(frame_rgb(a, cx, cy - 7.0)) as f32;
    let (mut sum, mut weight) = (0.0, 0.0);
    for dy in -7..7 {
        for dx in -1..1 {
            let (x, y) = (cx + dx as f32, cy + dy as f32);
            let ink = (luma(frame_rgb(a, x, y)) as f32 - bg).abs();
            sum += ink * (dy as f32 + 0.5);
            weight += ink;
        }
    }
    assert!(weight > 0.0, "the arrow is drawn");
    sum / weight
}

#[test]
fn the_order_fields_arrow_points_up_while_its_menu_is_open() {
    for joined in [true, false] {
        let mut a = app();
        a.look.base.joined = joined;
        a.apply_look();
        a.paint();
        assert!(
            arrow_lean(&a) > 1.0,
            "closed, it points down: {}",
            arrow_lean(&a)
        );
        let lay = a.geom();
        click(&mut a, lay.order.cx(), lay.order.cy());
        assert!(a.menu.is_some(), "the order menu is open");
        a.paint();
        let lean = arrow_lean(&a);
        assert!(lean < -1.0, "open, it points up (joined {joined}): {lean}");
    }
}

#[test]
fn the_look_dialog_takes_new_corners_while_it_is_open() {
    use mdshared_ui::settings::{Outcome, Value};
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let card = a.look_form.as_ref().expect("the dialog").rect();
    // Two px in from the card's corner: outside its corner at 8 px (the look's 6 + 2), inside
    // it at 2 px (corners 0).
    let (x, y) = (card.x + 2.0, card.y + 2.0);
    assert_ne!(frame_rgb(&a, x, y), a.skin.pal.popup);
    a.look_outcome(Outcome::Changed {
        id: crate::look::ID_RADIUS,
        value: Value::Number(0),
    });
    assert_eq!(a.look.base.radius, 0.0);
    a.paint();
    assert_eq!(frame_rgb(&a, x, y), a.skin.pal.popup);
}

/// The middle of a Look dialog number row's value text, in logical px (the dialog laid out).
fn look_value_pos(a: &App, id: u32) -> (f32, f32) {
    let f = a.look_form.as_ref().expect("the dialog is open");
    let i = f
        .rows()
        .iter()
        .position(|r| r.id() == Some(id))
        .expect("the row");
    let v = f.stepper_parts(i).1;
    (v.cx(), v.cy())
}

/// The corners the host has saved, read back from its look text.
fn saved_radius() -> f32 {
    crate::look::Look::parse(&fake::with(|h| h.look.clone()))
        .base
        .radius
}

#[test]
fn a_number_row_drags_its_value_during_the_move_and_saves_it() {
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    let (px, py) = (x as i32, y as i32);
    assert_eq!(a.look.base.radius, 6.0, "the default corners");
    // Press the value and move right one step (4 px): the look changes before the release.
    a.mouse_down_mods(px, py, Mods::NONE);
    a.mouse_move_mods(px + 4, py, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 7.0, "changed during the move");
    assert_eq!(saved_radius(), 7.0, "and saved at once");
    // A second step, then the release keeps it (each step was already reported).
    a.mouse_move_mods(px + 8, py, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 8.0);
    a.mouse_up(px + 8, py);
    assert_eq!(a.look.base.radius, 8.0);
}

#[test]
fn shift_makes_the_drag_pace_finer() {
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    let (px, py) = (x as i32, y as i32);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    a.mouse_down_mods(px, py, shift);
    // 4 px with Shift is less than the 16 px fine step: nothing moves yet.
    a.mouse_move_mods(px + 4, py, true, shift);
    assert_eq!(a.look.base.radius, 6.0, "Shift needs 16 px a step");
    // 16 px: one step.
    a.mouse_move_mods(px + 16, py, true, shift);
    assert_eq!(a.look.base.radius, 7.0);
    a.mouse_up(px + 16, py);
}

#[test]
fn a_double_click_with_shift_starts_a_fine_drag() {
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    let (px, py) = (x as i32, y as i32);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    // A real double click: the first press and its release, then the second press.
    a.mouse_down_mods(px, py, shift);
    a.mouse_up(px, py);
    a.double_click_mods(px, py, shift);
    // The press itself is fine: 4 px is less than the 16 px fine step.
    a.mouse_move_mods(px + 4, py, true, shift);
    assert_eq!(a.look.base.radius, 6.0, "Shift needs 16 px a step");
    a.mouse_move_mods(px + 16, py, true, shift);
    assert_eq!(a.look.base.radius, 7.0);
    a.mouse_up(px + 16, py);
}

#[test]
fn the_cursor_is_sizewe_over_a_draggable_value_and_arrow_elsewhere() {
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    a.mouse_move_mods(x as i32, y as i32, false, Mods::NONE);
    assert_eq!(a.cursor(), Cursor::SizeWe, "over a draggable value");
    let card = a.look_form.as_ref().expect("open").rect();
    a.mouse_move_mods(card.x as i32 + 8, card.y as i32 + 8, false, Mods::NONE);
    assert_eq!(a.cursor(), Cursor::Arrow, "elsewhere in the dialog");
}

#[test]
fn escape_during_a_drag_puts_the_value_back() {
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    let (px, py) = (x as i32, y as i32);
    a.mouse_down_mods(px, py, Mods::NONE);
    a.mouse_move_mods(px + 8, py, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 8.0, "two steps in");
    // Escape restores the value the drag began with, and saves it.
    assert!(a.key_down(VK_ESCAPE, Mods::NONE), "the dialog had the key");
    assert_eq!(a.look.base.radius, 6.0, "back to the start");
    assert_eq!(saved_radius(), 6.0, "and saved");
}

#[test]
fn leaving_the_window_during_a_drag_keeps_the_dragged_value() {
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    let (px, py) = (x as i32, y as i32);
    a.mouse_down_mods(px, py, Mods::NONE);
    a.mouse_move_mods(px + 8, py, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 8.0, "two steps in");
    // The pointer leaves mid-drag: the value stays where the last move left it, not clamped to
    // the row's minimum by the far-off leave point.
    a.mouse_leave();
    assert_eq!(a.look.base.radius, 8.0, "the leave did not move the value");
    assert_eq!(saved_radius(), 8.0);
    a.mouse_up(px + 8, py);
    assert_eq!(a.look.base.radius, 8.0, "the release keeps it");
}

#[test]
fn a_lost_capture_during_a_drag_keeps_the_dragged_value_and_ends_it() {
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    let (px, py) = (x as i32, y as i32);
    a.mouse_down_mods(px, py, Mods::NONE);
    a.mouse_move_mods(px + 8, py, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 8.0, "two steps in");
    // The capture is lost: the drag ends where it was (the form's release does not read the
    // far-off place `look_cancel` gives it).
    a.cancel_drag();
    assert_eq!(a.look.base.radius, 8.0, "not clamped to the minimum");
    assert_eq!(saved_radius(), 8.0);
    // A further move changes nothing: the drag is over.
    a.mouse_move_mods(px + 12, py, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 8.0, "the drag is over");
}

#[test]
fn a_leave_without_a_drag_clears_the_hover_as_before() {
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    a.mouse_move_mods(x as i32, y as i32, false, Mods::NONE);
    assert_eq!(a.cursor(), Cursor::SizeWe, "over a draggable value");
    a.mouse_leave();
    assert_eq!(a.cursor(), Cursor::Arrow, "the hover went with the pointer");
}

#[test]
fn every_draggable_row_takes_a_drag_cursor_over_its_value() {
    use mdshared_ui::settings::Row;
    fake::reset();
    fake::with(|h| h.look = "mdplay-look 1\nreach window\n".into());
    let mut a = App::new(1.0, 1100, 2000);
    a.choose(Choice::Look);
    a.paint();
    for &id in &crate::look::DRAGGABLE {
        let (i, category) = {
            let f = a.look_form.as_ref().expect("the dialog is open");
            let i = f
                .rows()
                .iter()
                .position(|r| r.id() == Some(id))
                .unwrap_or_else(|| panic!("row {id} is in the dialog"));
            let heads = f.rows()[..i]
                .iter()
                .filter(|r| matches!(r, Row::Header(_)))
                .count();
            (i, heads.saturating_sub(1))
        };
        a.select_look_page(category);
        a.paint();
        let f = a.look_form.as_ref().expect("open");
        let value = f.stepper_parts(i).1;
        let (x, y) = (value.cx(), value.cy());
        assert!(
            f.body_rect().contains(x, y),
            "row {id} is on screen: {value:?}"
        );
        assert_eq!(
            f.cursor_at(x, y),
            Some(mdshared_ui::cursor::Cursor::ResizeEw),
            "row {id} takes a drag cursor over its value"
        );
    }
}

#[test]
fn at_150_percent_a_drag_steps_every_4_logical_px() {
    fake::reset();
    let mut a = App::new(1.5, 1560, 900); // 1040x600 logical px
    a.choose(Choice::Look);
    a.paint();
    assert_eq!(a.look.base.radius, 6.0, "the default corners");
    let (x, y) = look_value_pos(&a, crate::look::ID_RADIUS);
    // The value's centre in physical px, moved on to the next multiple of 3 so that the six
    // physical px below are exactly four logical px (1.5 * 4): the step's edge is not rounded.
    // From about 0.6% of start pixels, f32 truncation puts the first step at 7 physical px
    // instead of 6, which is not visible.
    let mut px = (x * 1.5).round() as i32;
    px += (3 - px.rem_euclid(3)) % 3;
    let py = (y * 1.5).round() as i32;
    {
        let f = a.look_form.as_ref().expect("open");
        let i = f
            .rows()
            .iter()
            .position(|r| r.id() == Some(crate::look::ID_RADIUS))
            .expect("the Corners row");
        let value = f.stepper_parts(i).1;
        assert!(
            value.contains(px as f32 / a.scale, py as f32 / a.scale),
            "the press is on the value: {value:?}"
        );
    }
    a.mouse_down_mods(px, py, Mods::NONE);
    // Four physical px is 2.67 logical: not a whole step.
    a.mouse_move_mods(px + 4, py, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 6.0, "2.67 logical px is no step");
    // Six physical px is four logical: one step of the row's one px.
    a.mouse_move_mods(px + 6, py, true, Mods::NONE);
    assert_eq!(a.look.base.radius, 7.0, "4 logical px is one step");
    a.mouse_up(px + 6, py);
    assert_eq!(a.look.base.radius, 7.0, "the release keeps it");
    assert_eq!(saved_radius(), 7.0, "and saved");
}

fn custom_accent_app() -> App {
    look_app("mdplay-look 1\naccent #4fa3a5\n")
}

/// The index of the Custom accent row in the open dialog.
fn custom_row(a: &App) -> usize {
    a.look_form
        .as_ref()
        .expect("the dialog is open")
        .rows()
        .iter()
        .position(|r| r.id() == Some(crate::look::ID_CUSTOM))
        .expect("the Custom accent row")
}

/// The custom accent's text box in logical px: a point just inside its text at the left, one at
/// the right, and its middle line. The text field starts after the 28 px swatch and its 6 px gap
/// (D-048), so a press at the control's left is on the swatch now.
fn custom_field_points(a: &App) -> (f32, f32, f32) {
    let f = a.look_form.as_ref().expect("the dialog is open");
    let c = f.control_rect(custom_row(a));
    (c.x + 46.0, c.right() - 12.0, c.cy())
}

/// The custom accent the host has saved, read back from its look text.
fn saved_custom() -> Rgb {
    crate::look::Look::parse(&fake::with(|h| h.look.clone())).custom
}

/// How many times the look has been written to the host, as its `calls` record it.
fn look_writes() -> usize {
    fake::with(|h| {
        h.calls
            .iter()
            .filter(|c| c.starts_with("look set "))
            .count()
    })
}

/// Opens the Custom accent's picker with a click on its swatch, and gives its saturation and
/// brightness square in logical px.
fn open_custom_picker(a: &mut App) -> Rect {
    let i = custom_row(a);
    let sw = a.look_form.as_ref().expect("open").swatch_rect(i);
    click(a, sw.cx(), sw.cy());
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        Some(crate::look::ID_CUSTOM),
        "a click on the swatch opens the picker"
    );
    a.look_form
        .as_ref()
        .expect("open")
        .picker_layout()
        .expect("a picker")
        .square
}

fn confirmation(a: &App) -> mdshared_ui::colour_picker::ConfirmationLayout {
    a.look_form
        .as_ref()
        .unwrap()
        .picker_confirmation_layout()
        .expect("Apply and Cancel")
}

fn picked_preview(a: &mut App) -> Rgb {
    a.paint();
    let swatch = confirmation(a).picker.new;
    frame_rgb(a, swatch.cx(), swatch.cy())
}

#[test]
fn reopening_after_an_outside_press_does_not_blink_in_the_picker_hex_field() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.caret_period_for_test(Some(std::time::Duration::from_millis(500)));
    a.paint();
    open_custom_picker(&mut a);
    let hex = confirmation(&a).picker.hex;
    click(&mut a, hex.cx(), hex.cy());
    a.paint();
    assert!(a.next_frame().is_some(), "the hex field really was focused");

    click(&mut a, 4.0, 4.0);
    assert!(!a.look_colour_open());
    open_custom_picker(&mut a);
    a.paint();
    assert_eq!(a.next_frame(), None, "a new picker starts on its square");
}

#[test]
fn reopening_after_an_outside_press_does_not_turn_cancel_into_apply() {
    const TAB: u32 = 0x09;
    const SPACE: u32 = 0x20;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    open_custom_picker(&mut a);
    for _ in 0..4 {
        assert!(a.key_down(TAB, Mods::NONE));
    }
    click(&mut a, 4.0, 4.0);
    assert!(!a.look_colour_open());
    assert!(a.key_down(VK_F4, Mods::NONE), "reopen by keyboard");
    assert!(a.look_colour_open());
    for _ in 0..4 {
        assert!(a.key_down(TAB, Mods::NONE));
    }
    assert!(a.key_down(SPACE, Mods::NONE));
    assert!(!a.look_colour_open(), "Space activated Cancel");
    assert_eq!(
        saved_accent(),
        mdshared_ui::appearance::AccentFrom::Custom(a.look.custom)
    );
    assert_eq!(look_writes(), 0, "Cancel must not save Custom");
}

fn open_picker_on_incomplete_hex() -> App {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (x, _, y) = custom_field_points(&a);
    click(&mut a, x + 5.0, y);
    assert!(a.key_down(
        u32::from(b'A'),
        Mods {
            ctrl: true,
            ..Mods::NONE
        }
    ));
    for ch in "#12".chars() {
        assert!(a.char_in(ch));
    }
    assert!(a.key_down(VK_F4, Mods::NONE));
    assert_eq!(picked_preview(&mut a), [128; 3], "the fallback draft");
    a
}

#[test]
fn outside_dismissal_preserves_unparsable_custom_text_when_the_fallback_is_unchanged() {
    use mdshared_ui::appearance::AccentFrom;
    use mdshared_ui::settings::Value;
    for back_to_grey in [false, true] {
        let mut a = open_picker_on_incomplete_hex();
        let before = a.look.custom;
        if back_to_grey {
            let square = confirmation(&a).picker.square;
            click(&mut a, square.cx(), square.cy());
            assert_ne!(picked_preview(&mut a), [128; 3]);
            let old = confirmation(&a).picker.old;
            click(&mut a, old.cx(), old.cy());
            assert_eq!(picked_preview(&mut a), [128; 3]);
        }
        click(&mut a, 4.0, 4.0);
        assert!(!a.look_colour_open());
        assert_eq!(a.look.custom, before);
        assert_eq!(saved_accent(), AccentFrom::Custom(before));
        assert_eq!(look_writes(), 0);
        assert_eq!(
            a.look_form.as_ref().unwrap().value(crate::look::ID_CUSTOM),
            Some(Value::Text("#12".into())),
            "the user's incomplete text is still editable"
        );

        assert!(a.key_down(VK_F4, Mods::NONE));
        assert!(a.key_down(VK_RETURN, Mods::NONE));
        assert_eq!(saved_accent(), AccentFrom::Custom([128; 3]));
        assert_eq!(look_writes(), 1, "explicit approval is still honoured");
    }
}

#[test]
fn outside_dismissal_applies_a_changed_picker_draft_even_from_unparsable_text() {
    use mdshared_ui::appearance::AccentFrom;
    for typed in [false, true] {
        let mut a = open_picker_on_incomplete_hex();
        if typed {
            let hex = confirmation(&a).picker.hex;
            click(&mut a, hex.cx(), hex.cy());
            assert!(a.key_down(
                u32::from(b'A'),
                Mods {
                    ctrl: true,
                    ..Mods::NONE
                }
            ));
            for ch in "#113355".chars() {
                assert!(a.char_in(ch));
            }
        } else {
            let square = confirmation(&a).picker.square;
            click(&mut a, square.cx(), square.cy());
        }
        let draft = picked_preview(&mut a);
        assert_ne!(draft, [128; 3]);
        assert_eq!(look_writes(), 0);
        click(&mut a, 4.0, 4.0);
        assert!(!a.look_colour_open());
        assert_eq!(a.look.custom, draft);
        assert_eq!(saved_accent(), AccentFrom::Custom(draft));
        assert_eq!(look_writes(), 1);
    }
}

#[test]
fn shift_click_in_the_custom_accent_field_extends_the_selection() {
    use mdshared_ui::settings::Value;
    const VK_DELETE: u32 = 0x2E;
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    let text = |a: &App| {
        a.look_form
            .as_ref()
            .expect("the dialog is open")
            .value(crate::look::ID_CUSTOM)
    };
    // Observed through Delete: with a selection it removes exactly what the selection covers.
    // A press at the text's start, then Shift+press at its end, selects the whole text, so
    // Delete leaves the field empty.
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (left, right, y) = custom_field_points(&a);
    let before = text(&a).expect("the custom accent's text");
    let Value::Text(full) = before else {
        panic!("a text row: {before:?}");
    };
    assert!(full.starts_with('#'), "the hex colour: {full}");
    click(&mut a, left, y);
    a.mouse_down_mods(right as i32, y as i32, shift);
    a.mouse_up(right as i32, y as i32);
    assert!(a.key_down(VK_DELETE, Mods::NONE), "the dialog had the key");
    assert_eq!(
        text(&a),
        Some(Value::Text(String::new())),
        "Shift extended the selection over the whole text"
    );

    // Without Shift the second press only moves the caret to the text's end, so Delete takes
    // nothing: the test fails if Shift is not passed into the press.
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (left, right, y) = custom_field_points(&a);
    let before = text(&a).expect("the custom accent's text");
    click(&mut a, left, y);
    a.mouse_down(right as i32, y as i32);
    a.mouse_up(right as i32, y as i32);
    assert!(a.key_down(VK_DELETE, Mods::NONE), "the dialog had the key");
    assert_eq!(
        text(&a),
        Some(before),
        "no Shift, no selection: nothing removed"
    );
}

#[test]
fn a_triple_click_in_the_custom_accent_field_selects_all_of_it() {
    use mdshared_ui::settings::Value;
    const VK_DELETE: u32 = 0x2E;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (left, _, y) = custom_field_points(&a);
    let (x, y) = ((left + 10.0) as i32, y as i32);
    // Windows' order: down, up, the double-click message, up, the third down, up. The form's
    // pointer route counts the clicks itself; the old press saw the third as a single click.
    a.mouse_down(x, y);
    a.mouse_leave(); // A leave without a position is not a far-off drag.
    release_capture(&mut a, x, y);
    a.double_click(x, y);
    release_capture(&mut a, x, y);
    a.mouse_down(x, y);
    release_capture(&mut a, x, y);
    assert!(a.key_down(VK_DELETE, Mods::NONE), "the dialog had the key");
    assert_eq!(
        a.look_form
            .as_ref()
            .expect("the dialog is open")
            .value(crate::look::ID_CUSTOM),
        Some(Value::Text(String::new())),
        "the third click selected the whole text"
    );
}

/// The Win32 release, the ensuing WM_CAPTURECHANGED, and a button-less move.
fn release_capture(a: &mut App, x: i32, y: i32) {
    a.mouse_up(x, y);
    a.cancel_drag();
    a.mouse_move(x, y, false);
}

#[test]
fn look_picker_hex_double_and_triple_click_survive_capture_release() {
    use mdshared_ui::platform::clipboard_text;
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    for (clicks, want) in [(2, "blue"), (3, "blue green")] {
        crate::test_clipboard::clear();
        let mut a = custom_accent_app();
        a.choose(Choice::Look);
        a.paint();
        open_custom_picker(&mut a);
        let layout = confirmation(&a).picker;
        let field = mdshared_ui::colour_picker::hex_field_area(&layout, a.scale)
            .text()
            .area;
        click(&mut a, field.cx(), field.cy());
        a.key_down(0x41, ctrl);
        for ch in "blue green".chars() {
            a.char_in(ch);
        }
        a.paint();
        a.moving.clock.advance_ms(2000);
        let (x, y) = ((field.x + 3.0) as i32, field.cy() as i32);
        a.mouse_down(x, y);
        release_capture(&mut a, x, y);
        a.double_click(x, y);
        release_capture(&mut a, x, y);
        if clicks == 3 {
            a.mouse_down(x, y);
            release_capture(&mut a, x, y);
        }
        assert!(a.key_down(0x43, ctrl));
        assert_eq!(clipboard_text().as_deref(), Some(want), "{clicks} clicks");
    }
    crate::test_clipboard::clear();
}

#[test]
fn a_lost_look_field_press_ends_its_drag_and_scroll() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (left, right, y) = custom_field_points(&a);
    click(&mut a, right, y);
    for ch in "0123456789".repeat(6).chars() {
        a.char_in(ch);
    }
    a.paint();
    let (px, py) = ((left + 2.0) as i32, y as i32);
    a.mouse_down(px, py);
    a.mouse_move(px - 80, py, true);
    assert!(a.look_next().is_some());
    a.cancel_drag();
    assert_eq!(a.look_next(), None);
    a.mouse_move(px - 100, py, true);
    assert_eq!(
        a.look_next(),
        None,
        "a move cannot take the cancelled press back"
    );
}

#[test]
fn a_text_drag_held_past_the_custom_accent_fields_end_scrolls_on_frames() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (left, right, y) = custom_field_points(&a);
    // A text longer than the field, typed at its end: the field scrolls to show the caret.
    click(&mut a, right, y);
    for ch in "0123456789".repeat(6).chars() {
        assert!(a.char_in(ch));
    }
    a.paint();
    assert_eq!(a.next_frame(), None, "the dialog at rest asks for no frame");
    // A press near the field's left end held out past it scrolls the text back.
    let (px, py) = ((left + 2.0) as i32, y as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    a.mouse_move_mods(px - 80, py, true, Mods::NONE);
    a.paint();
    let due = a.next_frame().expect("a frame for the next step");
    assert_eq!(Some(due), a.look_next());
    a.moving.clock.advance_ms(200);
    a.frame_due();
    assert!(a.dirty, "the step scrolled the text");
    a.mouse_up(px - 80, py);
    a.paint();
    assert_eq!(a.next_frame(), None, "let go, nothing waits");
}

/// The accent the host has saved, read back from its look text.
fn saved_accent() -> mdshared_ui::appearance::AccentFrom {
    crate::look::Look::parse(&fake::with(|h| h.look.clone()))
        .base
        .accent
}

/// The Accent row's choice in the open dialog.
fn accent_row(a: &App) -> Option<mdshared_ui::settings::Value> {
    a.look_form
        .as_ref()
        .expect("the dialog is open")
        .value(crate::look::ID_ACCENT)
}

#[test]
fn applying_a_pick_changes_the_custom_accent_on_release() {
    use mdshared_ui::appearance::AccentFrom;
    use mdshared_ui::settings::Value;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let before = a.look.base.accent;
    assert_eq!(before, AccentFrom::Custom(a.look.custom));
    let skin_before = a.skin;
    let square = open_custom_picker(&mut a);
    let (x, y) = (square.x + square.w * 0.2, square.y + square.h * 0.8);
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_down(px, py);
    a.mouse_up(px, py);
    let preview = picked_preview(&mut a);
    assert_eq!(a.look.base.accent, before);
    assert_eq!(a.skin, skin_before, "only the picker previews the draft");
    let apply = confirmation(&a).apply;
    a.mouse_down(apply.cx() as i32, apply.cy() as i32);
    assert_eq!(look_writes(), 0, "pressing Apply waits for release");
    a.mouse_up(apply.cx() as i32, apply.cy() as i32);
    let picked = a.look.custom;
    assert_eq!(picked, preview);
    assert_eq!(
        a.look.base.accent,
        AccentFrom::Custom(picked),
        "the pick is the accent"
    );
    assert_eq!(saved_accent(), AccentFrom::Custom(picked), "and saved");
    assert_ne!(a.skin, skin_before, "the window shows it");
    assert_eq!(
        accent_row(&a),
        Some(Value::Choice(3)),
        "the Accent row says Custom"
    );
    assert!(!a.look_colour_open());
    assert_eq!(look_writes(), 1, "Apply saves once");
}

#[test]
fn escape_after_a_pick_puts_the_accent_back_too() {
    use mdshared_ui::appearance::AccentFrom;
    use mdshared_ui::settings::Value;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let before = a.look.custom;
    let square = open_custom_picker(&mut a);
    let (x, y) = (square.x + square.w * 0.9, square.y + square.h * 0.1);
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_down(px, py);
    a.mouse_up(px, py);
    assert_ne!(picked_preview(&mut a), before);
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert_eq!(a.look.custom, before, "the colour back");
    assert_eq!(
        a.look.base.accent,
        AccentFrom::Custom(before),
        "and the accent it had"
    );
    assert_eq!(saved_accent(), AccentFrom::Custom(before), "saved so");
    assert_eq!(look_writes(), 0, "Escape doesn't write a look");
    assert_eq!(
        accent_row(&a),
        Some(Value::Choice(3)),
        "the Accent row stays on Custom"
    );
}

#[test]
fn a_complete_hex_updates_the_custom_accent() {
    use mdshared_ui::appearance::AccentFrom;
    const VK_BACK: u32 = 0x08;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (_, right, y) = custom_field_points(&a);
    click(&mut a, right, y);
    for _ in 0..7 {
        assert!(a.key_down(VK_BACK, Mods::NONE));
    }
    // Part of a colour changes nothing.
    for ch in "#1020".chars() {
        assert!(a.char_in(ch));
    }
    assert_eq!(
        a.look.base.accent,
        AccentFrom::Custom([0x4f, 0xa3, 0xa5]),
        "not a colour yet"
    );
    for ch in "30".chars() {
        assert!(a.char_in(ch));
    }
    assert_eq!(a.look.custom, [0x10, 0x20, 0x30]);
    assert_eq!(a.look.base.accent, AccentFrom::Custom([0x10, 0x20, 0x30]));
    assert_eq!(saved_accent(), AccentFrom::Custom([0x10, 0x20, 0x30]));
}

#[test]
fn the_custom_accent_row_is_a_colour() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let f = a.look_form.as_ref().expect("the dialog is open");
    assert_eq!(f.colour(crate::look::ID_CUSTOM), Some(a.look.custom));
    let sw = f.swatch_rect(custom_row(&a));
    assert!(sw.w > 0.0, "drawn as a colour, with a swatch: {sw:?}");
}

#[test]
fn a_pick_in_the_pickers_square_previews_and_enter_saves_it() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let before = a.look.custom;
    let square = open_custom_picker(&mut a);
    assert_eq!(a.look.custom, before, "opening the picker changes nothing");
    // The square's foot left is near black: a colour no scheme has.
    let (x, y) = (square.x + square.w * 0.04, square.y + square.h * 0.96);
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_down(px, py);
    let picked = picked_preview(&mut a);
    assert_ne!(picked, before, "the press previews the colour there");
    assert_eq!(a.look.custom, before, "the row has not changed");
    assert_eq!(saved_custom(), before, "nothing was saved yet");
    // Enter saves it and closes the picker.
    assert!(a.key_down(VK_RETURN, Mods::NONE), "the dialog had the key");
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        None,
        "Enter closed the picker"
    );
    assert_eq!(a.look.custom, picked, "and kept the colour");
    assert_eq!(saved_custom(), picked);
    assert_eq!(look_writes(), 1);
}

#[test]
fn clicking_cancel_discards_the_draft_and_keeps_the_dialog_open() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let before = a.look.custom;
    let square = open_custom_picker(&mut a);
    let (x, y) = (square.x + square.w * 0.9, square.y + square.h * 0.1);
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_down(px, py);
    a.mouse_up(px, py);
    assert_ne!(picked_preview(&mut a), before, "a pick moved the preview");
    let cancel = confirmation(&a).cancel;
    click(&mut a, cancel.cx(), cancel.cy());
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        None,
        "Cancel closed the picker"
    );
    assert_eq!(a.look.custom, before, "the colour came back");
    assert_eq!(saved_custom(), before, "the saved colour didn't change");
    assert_eq!(look_writes(), 0);
    assert!(
        a.modal_form_open(),
        "Cancel closed the picker, not the dialog"
    );
}

#[test]
fn a_press_outside_the_picker_applies_the_draft_and_is_consumed() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let square = open_custom_picker(&mut a);
    click(&mut a, square.cx(), square.cy());
    let preview = picked_preview(&mut a);
    click(&mut a, 4.0, 4.0);
    assert!(!a.look_colour_open());
    assert!(
        a.modal_form_open(),
        "the outside press must not close the form"
    );
    assert!(
        a.closing_click,
        "its release or second click must not reach the form"
    );
    assert_eq!(
        saved_accent(),
        mdshared_ui::appearance::AccentFrom::Custom(preview)
    );
    assert_eq!(look_writes(), 1);
}

#[test]
fn only_explicit_apply_saves_the_same_custom_hex() {
    use mdshared_ui::appearance::AccentFrom;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    open_custom_picker(&mut a);
    click(&mut a, 4.0, 4.0);
    assert_eq!(look_writes(), 0);
    assert_eq!(a.look.base.accent, AccentFrom::Custom(a.look.custom));
    open_custom_picker(&mut a);
    let apply = confirmation(&a).apply;
    click(&mut a, apply.cx(), apply.cy());
    assert_eq!(saved_accent(), AccentFrom::Custom(a.look.custom));
    assert_eq!(look_writes(), 1);
}

#[test]
fn space_on_apply_saves_the_same_custom_hex_and_closes_the_picker() {
    use mdshared_ui::appearance::AccentFrom;
    use mdshared_ui::colour_picker::PickerFocus;
    const VK_TAB: u32 = 0x09;
    const VK_SPACE: u32 = 0x20;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    open_custom_picker(&mut a);
    for _ in 0..3 {
        assert!(a.key_down(VK_TAB, Mods::NONE));
    }
    assert_eq!(
        a.look_form.as_ref().expect("open").picker_focus(),
        Some(PickerFocus::Apply),
        "three Tabs reach Apply"
    );
    assert_eq!(look_writes(), 0);
    assert!(a.key_down(VK_SPACE, Mods::NONE));
    assert!(!a.look_colour_open(), "Space on Apply closes the picker");
    assert_eq!(saved_accent(), AccentFrom::Custom(a.look.custom));
    assert_eq!(look_writes(), 1);
}

#[test]
fn returning_to_the_opening_colour_commits_on_enter_but_not_on_cancel() {
    use mdshared_ui::appearance::AccentFrom;
    for key in [VK_ESCAPE, VK_RETURN] {
        let mut a = custom_accent_app();
        a.choose(Choice::Look);
        a.paint();
        let before = a.look.custom;
        let square = open_custom_picker(&mut a);
        click(&mut a, square.cx(), square.cy());
        assert_ne!(picked_preview(&mut a), before);
        let old = confirmation(&a).picker.old;
        click(&mut a, old.cx(), old.cy());
        assert_eq!(
            picked_preview(&mut a),
            before,
            "the draft is back to the opening colour"
        );
        assert_eq!(look_writes(), 0);
        assert!(a.key_down(key, Mods::NONE));
        assert!(!a.look_colour_open());
        assert_eq!(a.look.custom, before);
        assert_eq!(saved_accent(), AccentFrom::Custom(before));
        assert_eq!(look_writes(), usize::from(key == VK_RETURN));
    }
}

#[test]
fn the_look_rows_edit_menu_takes_input_and_select_all_targets_the_row() {
    use mdshared_ui::settings::Value;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (x, _, y) = custom_field_points(&a);
    let (x, y) = (x as i32, y as i32);
    a.right_down(x, y);
    assert!(a.look_text_menu.is_some());
    a.char_in('x');
    a.key_down(0x1B, Mods::NONE);
    assert!(a.modal_form_open() && a.look_text_menu.is_none());
    assert!(a.key_down(0x5D, Mods::NONE));
    assert!(
        a.look_text_menu.is_some(),
        "the Menu key targets the focused row"
    );
    a.key_down(0x23, Mods::NONE);
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.look_text_menu.is_none() && !a.look_colour_open());
    a.char_in('x');
    assert_eq!(
        a.look_form.as_ref().unwrap().value(crate::look::ID_CUSTOM),
        Some(Value::Text("x".into()))
    );
}

#[test]
fn the_picker_hex_menu_targets_its_draft_not_the_row() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    open_custom_picker(&mut a);
    let hex = confirmation(&a).picker.hex;
    a.right_down(hex.cx() as i32, hex.cy() as i32);
    assert!(a.look_text_menu.is_some());
    assert_eq!(
        a.text_popup_depth(),
        2,
        "the menu is nested over the picker"
    );
    a.key_down(0x23, Mods::NONE);
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.look_text_menu.is_none() && a.look_colour_open());
    assert_eq!(
        a.text_popup_depth(),
        1,
        "closing the menu changes the repeat guard"
    );
    assert!(mdshared_ui::platform::set_clipboard_text("#102030"));
    a.right_down(hex.cx() as i32, hex.cy() as i32);
    a.key_down(0x23, Mods::NONE); // Select all
    a.key_down(0x26, Mods::NONE); // Paste
    a.key_down(VK_RETURN, Mods::NONE);
    assert_eq!(picked_preview(&mut a), [0x10, 0x20, 0x30]);
    assert_eq!(look_writes(), 0, "hex menu edits stayed in the picker");
    a.key_down(VK_RETURN, Mods::NONE);
    assert_eq!(saved_custom(), [0x10, 0x20, 0x30]);
    crate::test_clipboard::clear();
}

#[test]
fn look_uses_an_ibeam_over_the_row_and_picker_hex_but_not_the_swatch_or_square() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (x, _, y) = custom_field_points(&a);
    a.mouse_move(x as i32, y as i32, false);
    assert_eq!(a.cursor(), Cursor::Text);
    let sw = a.look_form.as_ref().unwrap().swatch_rect(custom_row(&a));
    a.mouse_move(sw.cx() as i32, sw.cy() as i32, false);
    assert_eq!(a.cursor(), Cursor::Arrow);
    let square = open_custom_picker(&mut a);
    a.mouse_move(square.cx() as i32, square.cy() as i32, false);
    assert_eq!(a.cursor(), Cursor::Arrow);
    let hex = confirmation(&a).picker.hex;
    a.mouse_move(hex.cx() as i32, hex.cy() as i32, false);
    assert_eq!(a.cursor(), Cursor::Text);
    a.right_down(hex.cx() as i32, hex.cy() as i32);
    assert_eq!(a.cursor(), Cursor::Arrow);
}

#[test]
fn look_blinks_only_for_its_focused_text_row_or_picker_hex_not_other_parts() {
    let mut a = custom_accent_app();
    a.caret_period_for_test(Some(std::time::Duration::from_millis(500)));
    a.choose(Choice::Look);
    a.paint();
    assert_eq!(a.next_frame(), None);
    let (x, _, y) = custom_field_points(&a);
    click(&mut a, x, y);
    a.paint();
    assert!(a.caret_next().is_some(), "the row blinks");
    open_custom_picker(&mut a);
    a.paint();
    assert_eq!(a.next_frame(), None, "square focus does not blink");
    a.key_down(0x09, Mods::NONE);
    a.key_down(0x09, Mods::NONE);
    a.paint();
    let on = a.bitmap().pixels.clone();
    assert!(a.caret_next().is_some(), "at hex");
    a.moving.clock.advance_ms(500);
    a.frame_due();
    a.paint();
    assert_ne!(
        a.bitmap().pixels,
        on,
        "the picker's hex paints the off phase"
    );
    a.key_down(0x09, Mods::NONE);
    a.paint();
    assert_eq!(a.next_frame(), None, "at Apply");
    a.key_down(
        0x09,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    a.paint();
    assert!(a.caret_next().is_some(), "back at hex");
    let square = confirmation(&a).picker.square;
    click(&mut a, square.x - 2.0, square.cy());
    a.paint();
    assert_eq!(
        a.next_frame(),
        None,
        "the square also takes focus in its grab margin"
    );
    let hex = confirmation(&a).picker.hex;
    click(&mut a, hex.cx(), hex.cy());
    a.paint();
    assert!(a.caret_next().is_some());
    assert!(
        a.set_caret_window(false),
        "minimize/focus loss disarms at once"
    );
    assert_eq!(a.next_frame(), None);
    a.paint();
    assert_eq!(a.next_frame(), None);
}

#[test]
fn a_pick_does_not_alter_the_current_custom_accent_until_applied() {
    use mdshared_ui::appearance::AccentFrom;
    use mdshared_ui::settings::{Outcome, Value};
    let mut a = app();
    let theme = a.look.custom;
    // The accent choice's fourth row is Custom: the look follows the custom colour from then on.
    a.look_outcome(Outcome::Changed {
        id: crate::look::ID_ACCENT,
        value: Value::Choice(3),
    });
    a.choose(Choice::Look);
    a.paint();
    assert_eq!(a.look.base.accent, AccentFrom::Custom(theme));
    let square = open_custom_picker(&mut a);
    let skin_before = a.skin;
    let (x, y) = (square.x + square.w * 0.2, square.y + square.h * 0.8);
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_down(px, py);
    let picked = picked_preview(&mut a);
    assert_ne!(picked, theme);
    assert_eq!(a.look.base.accent, AccentFrom::Custom(theme));
    assert_eq!(a.skin, skin_before);
    a.mouse_up(px, py);
    assert!(a.key_down(VK_RETURN, Mods::NONE));
    assert_eq!(a.look.base.accent, AccentFrom::Custom(picked));
    assert_ne!(a.skin, skin_before, "the window's look follows Apply");
}

#[test]
fn leaving_the_window_during_a_picker_drag_keeps_the_colour() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let square = open_custom_picker(&mut a);
    // Hold the middle of the square, then move a little: the colour follows the drag.
    let (px, py) = (
        (square.cx() * a.scale) as i32,
        (square.cy() * a.scale) as i32,
    );
    a.mouse_down(px, py);
    a.mouse_move_mods(px + 12, py, true, Mods::NONE);
    let dragged = picked_preview(&mut a);
    assert_ne!(saved_custom(), dragged, "the drag is still only a draft");
    // The pointer leaves mid-drag: the far-off leave point would clamp the square's marker to
    // its black corner; the colour must stay where the drag left it.
    a.mouse_leave();
    assert_eq!(
        picked_preview(&mut a),
        dragged,
        "the leave did not move the draft"
    );
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        Some(crate::look::ID_CUSTOM),
        "the picker is still open"
    );
    a.mouse_up(px + 12, py);
    assert_eq!(
        picked_preview(&mut a),
        dragged,
        "the release keeps the draft"
    );
    assert!(a.key_down(VK_RETURN, Mods::NONE));
    assert_eq!(saved_custom(), dragged, "Enter saves the draft");
}

#[test]
fn the_cursor_over_the_open_picker_is_the_arrow_not_a_values_resize() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let square = open_custom_picker(&mut a);
    // A point of the square that covers a draggable value: with the picker closed the form
    // answers ResizeEw there, and its card is what the pointer is on while it is open.
    assert!(a.key_down(VK_ESCAPE, Mods::NONE), "the dialog had the key");
    let mut over: Option<(f32, f32)> = None;
    for i in 0..=20 {
        for j in 0..=20 {
            let x = square.x + square.w * i as f32 / 20.0;
            let y = square.y + square.h * j as f32 / 20.0;
            if a.look_form
                .as_ref()
                .expect("open")
                .cursor_at(x, y)
                .is_some()
            {
                over = Some((x, y));
            }
        }
    }
    let (x, y) = over.expect("the picker's card covers a draggable value");
    // Opened again over that point, the card is what the pointer is on.
    let i = custom_row(&a);
    let sw = a.look_form.as_ref().expect("open").swatch_rect(i);
    click(&mut a, sw.cx(), sw.cy());
    let card = a.look_form.as_ref().expect("open").picker_rect();
    assert!(
        card.contains(x, y),
        "the card covers the value at ({x}, {y}): {card:?}"
    );
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_move(px, py, false);
    assert_eq!(a.cursor(), Cursor::Arrow, "the picker is what is under it");
    // Closed, the same point is the value's, and asks for the drag cursor.
    assert!(a.key_down(VK_ESCAPE, Mods::NONE), "the dialog had the key");
    a.mouse_move(px, py, false);
    assert_eq!(a.cursor(), Cursor::SizeWe);
}

#[test]
fn escape_from_a_picker_opened_on_text_that_is_no_colour_keeps_the_colour() {
    use mdshared_ui::settings::Value;
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let before = a.look.custom;
    // The field is typed to text that is not a colour: the look keeps its colour.
    assert!(
        a.look_form
            .as_mut()
            .expect("open")
            .focus_row(crate::look::ID_CUSTOM)
    );
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    assert!(a.key_down(0x41, ctrl), "the dialog had the key");
    for ch in "#12".chars() {
        a.char_in(ch);
    }
    assert_eq!(
        a.look_form
            .as_ref()
            .expect("open")
            .value(crate::look::ID_CUSTOM),
        Some(Value::Text("#12".into())),
        "the field holds no colour"
    );
    assert_eq!(a.look.custom, before);
    // F4 opens the picker from the keyboard; a press in the square changes only its draft.
    a.paint();
    assert!(a.key_down(VK_F4, Mods::NONE), "the dialog had the key");
    let square = a
        .look_form
        .as_ref()
        .expect("open")
        .picker_layout()
        .expect("a picker")
        .square;
    let (x, y) = (square.x + square.w * 0.06, square.y + square.h * 0.94);
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_down(px, py);
    let picked = picked_preview(&mut a);
    assert_ne!(picked, before, "the pick moved the colour");
    assert_eq!(saved_custom(), before, "no save yet");
    // Escape puts "#12" back, which is no colour to carry the old one back through: the look's
    // colour must come back too, not stay at the pick.
    assert!(a.key_down(VK_ESCAPE, Mods::NONE), "the dialog had the key");
    assert_eq!(a.look.custom, before, "the colour came back");
    assert_eq!(saved_custom(), before, "and was never changed in storage");
    assert_eq!(
        a.look_form.as_ref().unwrap().value(crate::look::ID_CUSTOM),
        Some(Value::Text("#12".into()))
    );
    assert!(a.modal_form_open());
}

#[test]
fn a_picker_closed_without_a_pick_on_text_that_is_no_colour_saves_nothing() {
    use mdshared_ui::appearance::AccentFrom;
    use mdshared_ui::settings::{Outcome, Value};
    let mut a = app();
    // The accent is Custom, so a restore would rewrite the accent as well as the colour.
    a.look_outcome(Outcome::Changed {
        id: crate::look::ID_ACCENT,
        value: Value::Choice(3),
    });
    a.choose(Choice::Look);
    a.paint();
    let before = a.look.custom;
    assert_eq!(a.look.base.accent, AccentFrom::Custom(before));
    assert!(
        a.look_form
            .as_mut()
            .expect("open")
            .focus_row(crate::look::ID_CUSTOM)
    );
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    assert!(a.key_down(0x41, ctrl), "the dialog had the key");
    for ch in "#12".chars() {
        a.char_in(ch);
    }
    // F4 opens the picker on the row and Escape closes it with nothing picked.
    assert!(a.key_down(VK_F4, Mods::NONE), "the dialog had the key");
    let writes = look_writes();
    assert!(a.key_down(VK_ESCAPE, Mods::NONE), "the dialog had the key");
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        None,
        "the picker closed"
    );
    // The text is "#12", which cannot carry the colour back, but the colour never moved: the
    // look is not saved again for nothing.
    assert_eq!(look_writes(), writes, "no look was written");
    assert_eq!(a.look.custom, before);
    assert_eq!(a.look.base.accent, AccentFrom::Custom(before));
}

#[test]
fn enter_on_the_focused_custom_accent_opens_the_picker() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (x, _, y) = custom_field_points(&a);
    click(&mut a, x, y);
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        None,
        "a click in the field only focuses the row"
    );
    assert!(a.key_down(VK_RETURN, Mods::NONE), "the dialog had the key");
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        Some(crate::look::ID_CUSTOM),
        "Enter opened the picker"
    );
    assert!(a.modal_form_open());
}

#[test]
fn a_lost_button_during_a_picker_drag_keeps_the_colour_and_ends_the_drag() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let square = open_custom_picker(&mut a);
    let (px, py) = (
        (square.cx() * a.scale) as i32,
        (square.cy() * a.scale) as i32,
    );
    a.mouse_down(px, py);
    a.mouse_move_mods(px + 12, py, true, Mods::NONE);
    let dragged = picked_preview(&mut a);
    assert_ne!(saved_custom(), dragged, "the drag is a draft");
    // The button-up was missed: the move says the button is not held, which ends the drag where
    // it was (the release it sends reads no place) and keeps the colour.
    a.mouse_move_mods(px + 24, py, false, Mods::NONE);
    assert_eq!(
        picked_preview(&mut a),
        dragged,
        "the lost button moved nothing"
    );
    // A later move that still says the button is down does not take the square again.
    a.mouse_move_mods(px + 40, py, true, Mods::NONE);
    assert_eq!(picked_preview(&mut a), dragged, "the drag is over");
    assert!(a.modal_form_open());
}

#[test]
fn f4_on_the_custom_accent_opens_the_picker() {
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    let (x, _, y) = custom_field_points(&a);
    click(&mut a, x, y);
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        None,
        "a click in the field only focuses the row"
    );
    assert!(a.key_down(VK_F4, Mods::NONE), "the dialog had the key");
    assert_eq!(
        a.look_form.as_ref().expect("open").colour_open(),
        Some(crate::look::ID_CUSTOM),
        "F4 opened the picker"
    );
}

#[test]
fn a_menus_highlight_is_the_prototypes_veil_over_the_popup() {
    let mut a = app();
    let lay = a.geom();
    click(&mut a, lay.menu.cx(), lay.menu.cy());
    a.paint();
    let row = a.menu.as_ref().expect("the main menu").row_rect(1);
    a.mouse_move(row.cx() as i32, row.cy() as i32, false);
    a.paint();
    let want = mdshared_ui::gfx::mix(a.skin.pal.popup, [255, 255, 255], 0.10);
    assert_eq!(a.skin.menu_pal.hover, want);
    assert_ne!(want, a.skin.pal.hover);
    assert_eq!(frame_rgb(&a, row.x + 6.0, row.y + 3.0), want);
    // Each scheme its own veil; the page's hover is left alone.
    for (scheme, ink, alpha) in [
        (mdshared_ui::appearance::Scheme::Light, [0, 0, 0], 0.065),
        (mdshared_ui::appearance::Scheme::Warm, [60, 40, 20], 0.08),
        (mdshared_ui::appearance::Scheme::Cool, [20, 40, 70], 0.075),
    ] {
        a.look.base.scheme = scheme;
        a.apply_look();
        let pal = a.skin.pal;
        assert_eq!(
            a.skin.menu_pal.hover,
            mdshared_ui::gfx::mix(pal.popup, ink, alpha)
        );
        assert_eq!(a.skin.menu_pal.page, pal.page);
    }
}

#[test]
fn the_order_field_keeps_its_outline_while_its_menu_is_open() {
    let mut a = app();
    a.look.base.joined = false;
    a.apply_look();
    let lay = a.geom();
    click(&mut a, lay.order.cx(), lay.order.cy());
    a.paint();
    assert!(a.menu.is_some(), "the order menu is open");
    let side = frame_rgb(&a, lay.order.x + 0.5, lay.order.cy());
    assert_eq!(side, a.skin.field_line, "{side:?}");
    assert_ne!(side, a.skin.pal.accent);
    let pal = a.skin.pal;
    assert_eq!(
        a.skin.field_line,
        mdshared_ui::gfx::mix(pal.bar, pal.text, 0.16)
    );
}

#[test]
fn a_light_order_field_has_its_outline_darker_along_its_foot() {
    let mut a = app();
    a.look.base.scheme = mdshared_ui::appearance::Scheme::Light;
    a.apply_look();
    a.paint();
    let lay = a.geom();
    let side = frame_rgb(&a, lay.order.x + 0.5, lay.order.cy());
    let foot = frame_rgb(&a, lay.order.cx(), lay.order.bottom() - 0.5);
    let line = mdshared_ui::gfx::mix(a.skin.pal.bar, a.skin.pal.text, 0.16);
    assert_eq!(side, line);
    let want = mdshared_ui::gfx::mix(line, a.skin.pal.text, 0.3);
    assert_eq!(foot, want);
    assert_ne!(foot, side);
}

#[test]
fn the_order_field_is_drawn_from_the_bar_and_page_in_every_theme_and_look_file() {
    use mdshared_ui::appearance::Scheme;
    use mdshared_ui::gfx::mix;
    let field_at = |a: &App| {
        let lay = a.geom();
        // Inside the field, clear of its text and its chevron.
        frame_rgb(a, lay.order.right() - 40.0, lay.order.y + 3.0)
    };
    for scheme in Scheme::ALL {
        let mut a = app();
        a.look.base.scheme = scheme;
        a.apply_look();
        a.paint();
        let pal = a.skin.pal;
        assert_eq!(field_at(&a), mix(pal.bar, pal.page, 0.5), "{scheme:?}");
    }
    // A look file's own bar and page: the field follows them.
    let mut a = app();
    a.look = crate::look::Look::parse(
        "mdplay-look 1
colour.bar #405060
colour.page #102030
",
    );
    a.apply_look();
    a.paint();
    assert_eq!(
        field_at(&a),
        mix([0x40, 0x50, 0x60], [0x10, 0x20, 0x30], 0.5)
    );
    // A look file that names the field's colour has it.
    let mut a = app();
    a.look = crate::look::Look::parse(
        "mdplay-look 1
colour.field #ff0000
",
    );
    a.apply_look();
    a.paint();
    assert_eq!(field_at(&a), [0xff, 0, 0]);
}

#[test]
fn under_the_backdrop_a_light_order_field_lets_it_through_as_the_bar_does() {
    use mdshared_app::backdrop::Backdrop;
    let mut a = app();
    a.look.base.scheme = mdshared_ui::appearance::Scheme::Light;
    a.look.backdrop = Backdrop::Acrylic;
    a.apply_look();
    let key =
        mdshared_ui::frost::Key::new(a.skin.pal.bar, mdshared_ui::frost::veil(Backdrop::Acrylic));
    let keyed = |c: Rgb| {
        let px = (u32::from(mdshared_ui::frost::MARK) << 24)
            | (u32::from(c[0]) << 16)
            | (u32::from(c[1]) << 8)
            | u32::from(c[2]);
        key.apply(px) >> 24
    };
    // The page-white field of before stayed solid over the glass; this one is part glass.
    assert_eq!(keyed([0xff, 0xff, 0xff]), 255);
    let fill = a.skin.field_fill;
    assert!(keyed(fill) <= 210, "{}", keyed(fill));
}

#[test]
fn the_look_dialog_dims_the_window_only_lightly() {
    let mut a = app();
    a.paint();
    let (x, y) = (4.0, a.h - 4.0);
    let before = frame_rgb(&a, x, y);
    a.choose(Choice::Look);
    a.paint();
    let after = frame_rgb(&a, x, y);
    // A third of the classic 45% on a dark page.
    let k = 0.45 * crate::look::DIALOG_BACKDROP;
    for i in 0..3 {
        let want = before[i] as f32 * (1.0 - k);
        assert!(
            (after[i] as f32 - want).abs() <= 1.5,
            "{before:?} -> {after:?}"
        );
    }
}

// ---- the look file (D-042) ----

#[test]
fn the_preset_menu_and_save_button_ask_for_a_file_and_leave_the_dialog_open() {
    use mdshared_ui::settings::Slot;
    let mut a = app();
    a.choose(Choice::Look);
    a.paint();
    let f = a.look_form.as_ref().unwrap();
    let i = f
        .rows()
        .iter()
        .position(|row| row.id() == Some(crate::look::ID_PRESET))
        .unwrap();
    let menu = f.slot_rect(i, Slot::More);
    let save = f.slot_rect(i, Slot::Button);
    assert!(menu.right() < save.x);
    click(&mut a, menu.cx(), menu.cy());
    a.paint();
    for _ in 0..5 {
        a.key_down(VK_DOWN, Mods::NONE);
    }
    a.key_down(VK_RETURN, Mods::NONE);
    assert_eq!(actions(&mut a), vec!["LookFile(false)"]);
    a.paint();
    click(&mut a, save.cx(), save.cy());
    assert_eq!(actions(&mut a), vec!["LookFile(true)"]);
    assert!(a.modal_form_open());
}

#[test]
fn a_look_file_opened_is_saved_applied_and_shown_in_the_open_dialog() {
    use mdshared_ui::settings::Value;
    let mut a = app();
    a.choose(Choice::Look);
    fake::with(|h| h.calls.clear());
    let text = "mdplay-look 1\nscheme light\ndepth cards\ncolour.page #fdf6e3\n";
    assert!(a.open_look_file(text));
    assert_eq!(a.skin.pal.page, [0xfd, 0xf6, 0xe3]);
    assert_eq!(a.skin.depth, theme::Depth::Cards);
    let saved = fake::with(|h| h.look.clone());
    assert_eq!(
        crate::look::Look::parse(&saved),
        a.look,
        "saved as foobar2000's look"
    );
    assert!(
        actions(&mut a).iter().any(|x| x.starts_with("Caption")),
        "the title bar takes the page's colours"
    );
    let light = mdshared_ui::appearance::Scheme::ALL
        .iter()
        .position(|s| *s == mdshared_ui::appearance::Scheme::Light)
        .unwrap();
    let form = a.look_form.as_ref().expect("still open");
    assert_eq!(
        form.value(crate::look::ID_SCHEME),
        Some(Value::Choice(light))
    );
    assert_eq!(
        crate::look::Look::from_file(&a.look.preset_text()).unwrap(),
        a.look,
        "a save writes the same effective values"
    );
}

#[test]
fn a_file_that_is_not_a_look_changes_nothing() {
    let mut a = app();
    let (look, skin) = (a.look.clone(), a.skin);
    fake::with(|h| h.calls.clear());
    assert!(!a.open_look_file("scheme light\n"));
    assert!(!a.open_look_file("<html>"));
    assert_eq!((a.look.clone(), a.skin), (look, skin));
    assert!(calls_of("look set").is_empty());
    assert!(actions(&mut a).is_empty());
}

#[test]
fn the_look_file_dialog_gives_the_path_or_none_when_cancelled_or_too_long() {
    fake::reset();
    assert_eq!(host::look_file_dialog(false, None), None, "cancelled");
    fake::with(|h| h.look_file = "C:/looks/warm.mdlook".into());
    assert_eq!(
        host::look_file_dialog(true, Some(std::path::Path::new("C:/looks"))).as_deref(),
        Some("C:/looks/warm.mdlook")
    );
    assert_eq!(
        calls_of("look file dialog"),
        vec!["look file dialog 0", "look file dialog 1"]
    );
    fake::with(|h| h.look_file = "x".repeat(32767 * 3 + 1));
    assert_eq!(
        host::look_file_dialog(false, None),
        None,
        "longer than a path"
    );
}

// ---- the seek bar's smooth progress (D-043) ----

/// Playing at `pos` of a 200 s track, read once.
fn running_app(pos: f64) -> App {
    let mut a = playing_app(pos, 200.0, false);
    a.refresh();
    a.paint();
    a
}

fn now_of(a: &App) -> std::time::Instant {
    mdshared_ui::anim::Clock::now(&a.moving.clock)
}

#[test]
fn between_reads_the_position_runs_on_and_stops_at_the_end_and_while_paused() {
    let mut a = running_app(10.0);
    a.moving.clock.advance_ms(150);
    assert!((a.shown_position(now_of(&a)) - 10.15).abs() < 1e-6);
    a.moving.clock.advance_ms(500_000);
    assert_eq!(a.shown_position(now_of(&a)), 200.0, "never past the end");
    fake::play(42.0, 200.0, true);
    a.tick();
    a.moving.clock.advance_ms(1000);
    assert_eq!(a.shown_position(now_of(&a)), 42.0, "paused: the read");
}

#[test]
fn a_tick_close_to_the_running_position_changes_nothing_and_a_far_one_is_taken() {
    let mut a = running_app(10.0);
    a.moving.clock.advance_ms(200);
    // foobar2000 says 10.1 where the bar runs at 10.2: kept, no paint for it.
    fake::play(10.1, 200.0, false);
    a.tick();
    assert!(!a.dirty, "no step back, no repaint");
    assert!((a.shown_position(now_of(&a)) - 10.2).abs() < 1e-6);
    // A seek elsewhere: taken at once.
    fake::play(90.0, 200.0, false);
    a.tick();
    assert!(a.dirty);
    assert_eq!(a.shown_position(now_of(&a)), 90.0);
}

#[test]
fn the_bar_asks_for_a_frame_at_its_next_half_pixel_and_none_while_paused_or_stopped() {
    let mut a = running_app(10.0);
    let now = now_of(&a);
    // 200 s over 1000 device px: 5 px a second, so half a pixel is a tenth of a second.
    let next = a.seek_next(1000.0, now).expect("playing");
    assert_eq!(next - now, std::time::Duration::from_millis(100));
    // No bar: the time's next second.
    a.moving.clock.advance_ms(250);
    let now = now_of(&a);
    let next = a.seek_next(0.0, now).expect("the time still turns");
    assert_eq!(next - now, std::time::Duration::from_millis(750));
    // A 10 s track over 1000 px would step every 5 ms: held to the display's period.
    let mut short = playing_app(1.0, 10.0, false);
    short.refresh();
    let n = now_of(&short);
    let period = std::time::Duration::from_secs_f64(1.0 / 60.0);
    let wait = short.seek_next(1000.0, n).expect("playing") - n;
    assert!(
        wait >= period - std::time::Duration::from_micros(1) && wait < period * 2,
        "{wait:?}"
    );
    short.set_frame_period(std::time::Duration::from_secs_f64(1.0 / 144.0));
    let wait = short.seek_next(1000.0, n).expect("playing") - n;
    assert!(
        wait < std::time::Duration::from_millis(8),
        "a 144 Hz display: {wait:?}"
    );
    // At the end of the track, no more frames.
    let mut end = playing_app(200.0, 200.0, false);
    end.refresh();
    assert_eq!(end.seek_next(1000.0, now_of(&end)), None, "at the end");
    end.moving.clock.advance_ms(5000);
    assert_eq!(end.seek_next(1000.0, now_of(&end)), None, "and after it");
    fake::play(10.0, 200.0, true);
    a.tick();
    assert_eq!(a.seek_next(1000.0, now_of(&a)), None, "paused");
    fake::reset();
    a.tick();
    assert_eq!(a.seek_next(1000.0, now_of(&a)), None, "stopped");
}

#[test]
fn with_no_seek_row_shown_the_bar_asks_for_no_steps() {
    fake::reset();
    fake::play(1.0, 10.0, false);
    let mut a = App::new(1.0, 200, 700);
    a.look.seek = crate::theme::SeekBar::Toolbar;
    a.apply_look();
    a.refresh();
    a.paint();
    assert!(
        a.seek_next(0.0, now_of(&a)).is_some(),
        "playing: a step when shown"
    );
    assert_eq!(a.seek_row(), None, "a toolbar too narrow for the block");
    assert_eq!(a.seek_due, None);
}

#[test]
fn with_something_open_the_steps_that_repaint_the_whole_window_come_slower() {
    // A short one steps at the display's rate alone, and 50 ms apart with something open.
    let mut s = playing_app(1.0, 10.0, false);
    s.refresh();
    s.paint();
    let n = now_of(&s);
    let alone = s.seek_schedule(n).expect("a step") - n;
    assert!(alone < std::time::Duration::from_millis(20), "{alone:?}");
    s.editing = true;
    let open = s.seek_schedule(n).expect("a step") - n;
    assert!(open >= super::seek::WHOLE_STEP, "{open:?}");
    s.editing = false;
    assert_eq!(s.seek_schedule(n).expect("a step") - n, alone);
}

#[test]
fn a_frame_repaints_the_bar_only_once_its_step_is_due() {
    let mut a = running_app(10.0);
    let due = a.seek_due.expect("a step asked for after the paint");
    assert_eq!(a.next_frame(), Some(due));
    let wait = (due - now_of(&a)).as_millis() as u64;
    a.moving.clock.advance_ms(wait / 2);
    a.frame_due();
    assert!(!a.dirty && a.seek_dirty_px().is_none(), "not yet");
    a.moving.clock.advance_ms(wait);
    a.frame_due();
    assert!(!a.dirty, "not the whole window");
    let [_, y, _, h] = a.seek_dirty_px().expect("its row alone");
    let row = a.seek_row().expect("shown");
    assert_eq!(
        (y, h),
        (
            row.y.floor() as i32,
            (row.bottom().ceil() - row.y.floor()) as i32
        )
    );
    a.paint();
    assert!(a.seek_dirty_px().is_none(), "painted");
    assert!(a.seek_due.is_some(), "and the next step asked for");
}

#[test]
fn a_frame_within_half_a_period_of_the_step_takes_it_and_an_earlier_one_does_not() {
    // The window runs a clock frame due within half a period (D-043); a frame it runs that the bar
    // passed over would change nothing, and the bar would wait for a timer.
    let mut a = running_app(10.0);
    let due = a.seek_due.expect("a step");
    let wait = (due - now_of(&a)).as_millis() as u64;
    a.moving.clock.advance_ms(wait - 10);
    a.frame_due();
    assert!(a.seek_dirty_px().is_none(), "10 ms early at 60 Hz: not yet");
    a.moving.clock.advance_ms(3);
    a.frame_due();
    assert!(a.seek_dirty_px().is_some(), "7 ms early at 60 Hz: the step");
    a.paint();
    let next = a.seek_due.expect("the next step");
    assert!(
        next - due >= std::time::Duration::from_millis(99),
        "a whole step on from the one taken early, not the same again: {:?}",
        next - due
    );
    a.moving.clock.advance_ms(17);
    a.frame_due();
    assert!(
        a.seek_dirty_px().is_none(),
        "the next frame has nothing to draw"
    );
    let due = next;
    let wait = (due - now_of(&a)).as_millis() as u64;
    a.set_frame_period(std::time::Duration::from_secs_f64(1.0 / 144.0));
    a.moving.clock.advance_ms(wait - 7);
    a.frame_due();
    assert!(
        a.seek_dirty_px().is_none(),
        "7 ms early at 144 Hz: a nearer frame comes"
    );
}

#[test]
fn a_step_of_the_bar_alone_is_the_same_picture_as_the_whole_window_painted() {
    use mdshared_ui::appearance::Scheme;
    struct Shows;
    impl mdshared_ui::frost::System for Shows {
        fn available(&mut self) -> bool {
            true
        }
        fn set(&mut self, _: mdshared_app::backdrop::Backdrop) -> bool {
            true
        }
    }
    let seeks = [
        crate::theme::SeekBar::Row,
        crate::theme::SeekBar::Toolbar,
        crate::theme::SeekBar::NowPlaying,
    ];
    for seek in seeks {
        for depth in [
            theme::Depth::Tones,
            theme::Depth::TonesShadows,
            theme::Depth::Cards,
        ] {
            for scheme in [Scheme::Dark, Scheme::Light] {
                for (scale, frosted) in [(1.0, false), (1.5, false), (1.0, true), (1.5, true)] {
                    fake::reset();
                    fake::play(10.0, 30.0, false);
                    let mut a = App::new(scale, (1100.0 * scale) as u32, (700.0 * scale) as u32);
                    a.look.depth = depth;
                    a.look.base.scheme = scheme;
                    a.look.seek = seek;
                    a.apply_look();
                    a.refresh();
                    a.paint();
                    if frosted {
                        a.set_focused(true);
                        a.sync_frost(&mut Shows);
                        a.paint();
                        assert!(a.frosted().is_some());
                    }
                    let what =
                        format!("{seek:?} {depth:?} {scheme:?} at {scale}, frosted {frosted}");
                    for i in 0..3 {
                        // The last step with the pointer on the bar: its thumb is drawn too.
                        if i == 2 {
                            a.hover = Hit::Seek;
                        }
                        let due = a.seek_due.expect("a step");
                        a.moving
                            .clock
                            .advance_ms((due - now_of(&a)).as_millis() as u64 + 1);
                        a.frame_due();
                        assert!(a.seek_dirty_px().is_some(), "{what}: a step alone");
                        a.paint();
                        let alone = a.bmp.pixels.clone();
                        a.dirty = true;
                        a.paint();
                        let differ = alone
                            .chunks(4)
                            .zip(a.bmp.pixels.chunks(4))
                            .filter(|(x, y)| x != y)
                            .count();
                        assert_eq!(differ, 0, "{what}: pixels differ");
                    }
                }
            }
        }
    }
}

#[test]
fn anything_else_changed_or_open_makes_the_bars_step_the_whole_windows() {
    type Setup = fn(&mut App);
    let cases: [(&str, Setup); 3] = [
        ("an animation", |a| a.moving.anim_busy = true),
        ("the Look dialog", |a| a.open_look()),
        ("layout editing", |a| a.enter_edit()),
    ];
    for (what, set) in cases {
        let mut a = running_app(10.0);
        let due = a.seek_due.expect("a step");
        a.moving
            .clock
            .advance_ms((due - now_of(&a)).as_millis() as u64 + 1);
        set(&mut a);
        a.dirty = false;
        a.frame_due();
        assert_eq!(a.seek_dirty_px(), None, "{what}");
        assert!(a.dirty, "{what}: the whole window is painted");
    }
}

#[test]
fn a_seek_made_by_dragging_runs_on_from_where_it_was_dropped() {
    let mut a = running_app(10.0);
    let s = a.geom().seek;
    let (px, py) = ((s.x + s.w * 0.5) as i32, s.cy() as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    a.mouse_up(px, py);
    let dropped = a.st.position;
    assert!(dropped > 50.0, "{dropped}");
    a.moving.clock.advance_ms(1000);
    assert!((a.shown_position(now_of(&a)) - (dropped + 1.0)).abs() < 1e-6);
}

// ---- a page of rows, and the playing row (D-050) ----

#[test]
fn page_keys_move_the_view_a_page_of_rows_and_land_on_an_item() {
    // Sixty tracks in six albums of ten: a header takes a row too, so rows are not items.
    let mut a = app();
    grouped_playlist(60, 10);
    a.refresh();
    let r = playlist_area(&a);
    let page = playlist::page(r);
    // Row 0 is album 0's header; row 1 is item 0.
    let (x, y) = row_point(&a, 1);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(0));
    let top = a.playlist.item_rect(r, 0).expect("item 0's row").y;
    assert!(a.key_down(VK_NEXT, Mods::NONE)); // PageDown
    let target = a.playlist.focus().expect("a focused item");
    assert!(target > 0);
    assert_eq!(queued(&a), [format!("PlSelect({target})")]);
    // A page of rows, not a page of items: the headers in between moved the rows too.
    assert_eq!(
        a.playlist.scroll(),
        page as f64 * f64::from(playlist::ROW_H),
        "the view scrolled a page of rows"
    );
    // The focused row kept its place on screen, so the list moved a page under it.
    let now = a.playlist.item_rect(r, target).expect("the new row");
    assert!(
        (now.y - top).abs() <= playlist::ROW_H,
        "{} against {top}",
        now.y
    );
    // PageUp takes it back, up a page of rows and to the same item.
    assert!(a.key_down(VK_PRIOR, Mods::NONE));
    assert_eq!(a.playlist.focus(), Some(0));
    assert_eq!(a.playlist.scroll(), 0.0);
}

#[test]
fn page_keys_stop_at_both_ends_and_an_empty_playlist_takes_none() {
    let mut a = app();
    fake_playlist(0);
    a.refresh();
    assert!(!a.key_down(VK_NEXT, Mods::NONE), "no playlist, no page");
    assert!(!a.key_down(VK_PRIOR, Mods::NONE));

    let mut a = app();
    grouped_playlist(60, 10);
    a.refresh();
    // The keys are the view's once it has been clicked, as they always are; row 1 is item 0.
    let (x, y) = row_point(&a, 1);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(0));
    // PageUp on the already selected first row moves neither the focus nor the view.
    assert!(a.key_down(VK_PRIOR, Mods::NONE));
    assert!(queued(&a).is_empty());
    assert_eq!(a.playlist.focus(), Some(0));
    assert_eq!(a.playlist.scroll(), 0.0);
    apply(&mut a);
    // End takes the view to the last item; PageDown there has nothing to move.
    assert!(a.key_down(0x23, Mods::NONE));
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(59));
    let end = a.playlist.scroll();
    assert!(end > 0.0);
    assert!(a.key_down(VK_NEXT, Mods::NONE));
    assert!(queued(&a).is_empty(), "the last item is the end");
    assert_eq!(a.playlist.focus(), Some(59));
    assert_eq!(a.playlist.scroll(), end, "the view stays at the end");
    apply(&mut a);
    // And a page back up lands on an item with its row in view.
    assert!(a.key_down(VK_PRIOR, Mods::NONE));
    let back = a.playlist.focus().expect("an item");
    assert!(back < 59);
    assert_eq!(queued(&a), [format!("PlSelect({back})")]);
    assert!(a.playlist.item_rect(playlist_area(&a), back).is_some());
}

/// A page shorter than one album still moves by its rows: a five-row view inside an album of ten.
#[test]
fn a_page_shorter_than_an_album_moves_inside_it() {
    let mut a = app();
    grouped_playlist(20, 10);
    a.refresh();
    let rows = a.playlist.page_item(0, 5, true);
    // Item 0 is in album 0 (rows 1..11): five rows down from row 1 is row 6, item 5.
    assert_eq!(rows, Some(5), "still inside the first album");
    // And five rows up from item 5 is item 0.
    assert_eq!(a.playlist.page_item(5, 5, false), Some(0));
    // The header of the second album (row 11) is stepped over, down to item 10 and up to item 9.
    assert_eq!(a.playlist.page_item(9, 2, true), Some(10));
    assert_eq!(a.playlist.page_item(10, 1, false), Some(9));
}

#[test]
fn shift_with_a_page_key_extends_the_selection() {
    // The test this replaces asserted that Shift with a page key moved nothing (the old
    // behaviour); it now extends the selection from its anchor, as Default UI's playlist does
    // (D-052). The page is a page of rows, D-050's.
    let mut a = app();
    grouped_playlist(60, 10);
    fake::with(|h| h.pl_focus = 40);
    a.refresh();
    // Scrolled to the end so a late item's own row is in view: the headers mean a row is no item
    // (D-050).
    let r = playlist_area(&a);
    assert!(a.playlist.scroll_by(1000.0, r));
    a.reload_playlist();
    let row = a
        .playlist
        .item_rect(playlist_area(&a), 50)
        .expect("item 50 has a row");
    click(&mut a, row.cx(), row.cy());
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(50));
    let shift = Mods {
        shift: true,
        ctrl: false,
        alt: false,
    };
    assert!(a.key_down(VK_PRIOR, shift), "Shift+PageUp is the list's");
    let target = a.playlist.focus().expect("the new focus");
    assert!(target < 50, "{target}");
    assert_eq!(
        queued(&a),
        [format!("PlRange({target}, {}, {target})", 50 - target + 1)],
        "the range runs up to the anchor, focused at the moved end"
    );
    apply(&mut a);
    assert_eq!(selected_items(), (target..=50).collect::<Vec<_>>());
    assert_eq!(focused(), target as i32);
}

#[test]
fn a_new_track_follows_its_row_when_the_one_before_was_on_screen() {
    let mut a = app();
    fake_playlist(200);
    fake::with(|h| h.pl_playing = 3);
    a.refresh();
    let r = playlist_area(&a);
    assert!(a.playlist.item_rect(r, 3).is_some(), "3 is on screen");
    fake::with(|h| h.pl_playing = 120);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(a.playlist.scroll() > 0.0, "the view followed it");
    assert!(
        a.playlist.item_rect(r, 120).is_some(),
        "the row that plays is whole on screen"
    );
    // The next track keeps its row at the edge of the view: one more row scrolled.
    let was = a.playlist.scroll();
    fake::with(|h| h.pl_playing = 121);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(
        a.playlist.scroll(),
        was + f64::from(playlist::ROW_H),
        "one row on"
    );
    assert!(a.playlist.item_rect(r, 121).is_some());
    // A track whose row is already whole, one row above, moves nothing at all.
    let was = a.playlist.scroll();
    fake::with(|h| h.pl_playing = 120);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.playlist.scroll(), was, "a row in view keeps the view");
}

#[test]
fn a_new_track_does_not_scroll_a_row_nobody_was_watching() {
    let mut a = app();
    fake_playlist(200);
    // Playing far below the view, and off screen: the next track leaves the view alone.
    fake::with(|h| h.pl_playing = 150);
    a.refresh();
    assert_eq!(a.playlist.scroll(), 0.0);
    fake::with(|h| h.pl_playing = 151);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(
        a.playlist.scroll(),
        0.0,
        "the row before it was not on screen"
    );
    // A switch of the active playlist is not a track change: it never scrolls.
    fake::with(|h| h.pl_playing = 5);
    a.event(host::EV_PLAYLIST, 0.0);
    assert_eq!(
        a.playlist.scroll(),
        0.0,
        "another playlist is not a new track"
    );
    // foobar2000's "cursor follows playback" asks for it anyway.
    fake::with(|h| h.cursor_follows = true);
    fake::with(|h| h.pl_playing = 160);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(a.playlist.scroll() > 0.0, "the setting was on");
    assert!(
        a.playlist.item_rect(playlist_area(&a), 160).is_some(),
        "and the row is in view"
    );
}

#[test]
fn show_now_playing_activates_the_playing_playlist_and_centres_its_row() {
    let mut a = app();
    fake_playlist(200);
    fake::fake_playlists(3);
    fake::with(|h| {
        h.pls_active = 0;
        h.pls_playing = 2;
        h.pl_playing = 120;
    });
    a.refresh();
    assert_eq!(a.playlist.scroll(), 0.0);
    a.show_now_playing();
    apply(&mut a);
    assert_eq!(
        calls_of("pls_activate"),
        ["pls_activate 2"],
        "the playlist that plays became the active one"
    );
    assert_eq!(fake::with(|h| h.pls_active), 2);
    let r = playlist_area(&a);
    let row = a.playlist.item_rect(r, 120).expect("the playing row");
    assert!(
        (row.cy() - r.cy()).abs() <= playlist::ROW_H,
        "the row is centred when it was off screen: {} in {}",
        row.cy(),
        r.cy()
    );
}

#[test]
fn show_now_playing_leaves_a_visible_row_and_an_idle_player_alone() {
    // Nothing playing: no playlist is made active and nothing scrolls.
    let mut a = app();
    fake_playlist(200);
    fake::fake_playlists(3);
    fake::with(|h| {
        h.pls_active = 0;
        h.pls_playing = -1;
        h.pl_playing = -1;
    });
    a.refresh();
    a.show_now_playing();
    apply(&mut a);
    assert!(calls_of("pls_activate").is_empty());
    assert_eq!(a.playlist.scroll(), 0.0);
    // Playing in the active playlist, its row on screen: the view stays where it is.
    fake::with(|h| {
        h.pls_active = 1;
        h.pls_playing = 1;
        h.pl_playing = 4;
    });
    a.refresh();
    a.show_now_playing();
    apply(&mut a);
    assert!(
        calls_of("pls_activate").is_empty(),
        "already the active one"
    );
    assert_eq!(a.playlist.scroll(), 0.0, "a row in view keeps the view");
    assert!(a.playlist.item_rect(playlist_area(&a), 4).is_some());
}

#[test]
fn an_info_change_of_the_playing_track_is_no_new_track() {
    let mut a = app();
    fake_playlist(200);
    fake::with(|h| {
        h.pl_playing = 3;
        // Even with the setting on, an item that did not change must not move the view.
        h.cursor_follows = true;
    });
    a.refresh();
    assert!(a.playlist.item_rect(playlist_area(&a), 3).is_some());
    // Its own new track: it is where the row would be followed from, and it is already whole in
    // view, so nothing moves.
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.playlist.scroll(), 0.0);
    // The user scrolls away from the playing row.
    let (px, py) = {
        let r = playlist_area(&a);
        ((r.x + 40.0) as i32, (r.y + 40.0) as i32)
    };
    a.wheel(px, py, -100.0);
    let away = a.playlist.scroll();
    assert!(away > 0.0);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 3).is_none(),
        "3 is off screen now"
    );
    // A tag write, the play count, a stream's title: its own event, and no new track (D-050).
    a.event(host::EV_TRACK_INFO, 0.0);
    assert_eq!(a.playlist.scroll(), away, "an info change moves nothing");
    // Repeat (track) announces the same item as a new track again: the last new track was about
    // it, so it is no new track and the view stays where the user put it.
    fake::with(|h| h.pl_focus = 3);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.playlist.scroll(), away, "the repeat of 3 moves nothing");
    // A tag write arrives as an EV_PLAYLIST with the info-only value: the item is the same, so the
    // repeat is still no new track after it (D-050).
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(
        a.playlist.scroll(),
        away,
        "an info-only playlist change keeps the item"
    );
    // A real change of the item follows, as it always does with the setting on.
    fake::with(|h| h.pl_playing = 150);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 150).is_some(),
        "the row that plays is whole in view"
    );
}

#[test]
fn a_read_that_already_saw_the_new_item_still_follows_it() {
    let mut a = app();
    fake_playlist(200);
    fake::with(|h| h.pl_playing = 3);
    a.refresh();
    assert!(a.playlist.item_rect(playlist_area(&a), 3).is_some());
    // The track changes and foobar2000's cursor-follows moves the focus to it first: that event's
    // own read has already seen item 120 when the new-track event arrives, and the view must still
    // follow it (D-050).
    fake::with(|h| {
        h.pl_playing = 120;
        h.pl_focus = 120;
    });
    a.event(host::EV_SELECTION, host::EV_SELECTION_FOCUS);
    assert_eq!(a.playlist.scroll(), 0.0, "a selection event moves no view");
    assert!(a.playlist.item_rect(playlist_area(&a), 120).is_none());
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 120).is_some(),
        "the row that plays is whole in view"
    );
}

#[test]
fn the_cursor_follows_setting_scrolls_a_row_the_user_never_saw() {
    let mut a = app();
    fake_playlist(200);
    fake::with(|h| {
        h.pl_playing = 150;
        h.cursor_follows = false;
    });
    a.refresh();
    assert!(a.playlist.item_rect(playlist_area(&a), 150).is_none());
    // Off, and the row before it was never on screen: the view stays where the user put it.
    fake::with(|h| h.pl_playing = 151);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.playlist.scroll(), 0.0, "nothing was on screen to follow");
    // On: the setting asks for it whatever the user last saw (D-050).
    fake::with(|h| {
        h.cursor_follows = true;
        h.pl_playing = 152;
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(a.playlist.scroll() > 0.0, "the setting asked for it");
    assert!(
        a.playlist.item_rect(playlist_area(&a), 152).is_some(),
        "and the row is whole in view"
    );
}

#[test]
fn a_new_track_moves_no_view_the_user_is_holding() {
    let mut a = app();
    fake_playlist(200);
    // Each case needs the row before the new one on screen, or nothing would follow at all.
    let new_track = |a: &mut App, item: i32| {
        fake::with(|h| h.pl_playing = 5);
        a.refresh();
        fake::with(|h| h.pl_playing = item);
        a.event(host::EV_NEW_TRACK, 0.0);
    };
    // A thumb held on the scrollbar (D-050).
    fake::with(|h| h.pl_playing = 3);
    a.refresh();
    let r = playlist_area(&a);
    let (bx, by) = ((r.right() - 4.0) as i32, (r.y + 5.0) as i32);
    a.mouse_move(bx, by, false);
    a.mouse_down(bx, by);
    assert!(a.playlist.is_dragging());
    new_track(&mut a, 120);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 120).is_none(),
        "the thumb was held"
    );
    a.mouse_up(bx, by);
    // A row dragged.
    let (x, y) = row_point(&a, 2);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x + 40, y + 40, true);
    assert!(a.row_dragging(), "the row is held");
    new_track(&mut a, 120);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 120).is_none(),
        "the row was held"
    );
    a.mouse_up(x + 40, y + 40);
    assert!(!a.row_dragging());
    // A name being typed.
    fake::fake_playlists(2);
    a.event(host::EV_PLAYLISTS, 0.0);
    a.start_rename(0, true);
    assert!(a.rename.is_some(), "a tab's name is being edited");
    new_track(&mut a, 120);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 120).is_none(),
        "a name was being typed"
    );
    a.rename_cancel();
    // Layout Editing Mode.
    a.enter_edit();
    assert!(a.editing);
    new_track(&mut a, 120);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 120).is_none(),
        "the layout was being edited"
    );
    // Free of all four, the next new track is followed: the hold was what stopped the others.
    a.toggle_edit();
    assert!(!a.editing);
    new_track(&mut a, 140);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 140).is_some(),
        "with nothing held the view follows"
    );
}

#[test]
fn a_playing_row_asked_for_while_the_groups_build_is_shown_when_they_land() {
    let mut a = app();
    fake_albums(10, 20);
    fake::with(|h| {
        h.pl_groups_pending = true;
        h.pl_playing = 150;
    });
    a.refresh();
    assert!(a.playlist.groups_pending(), "the build is still running");
    a.show_now_playing();
    apply(&mut a);
    assert!(a.playlist.groups_pending(), "and it still is");
    assert!(a.playlist.scroll() > 0.0, "the flat row was centred");
    // The build lands: the request is answered again on the map that stays (D-050).
    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    assert!(!a.playlist.groups_pending());
    let r = playlist_area(&a);
    let row = a
        .playlist
        .item_rect(r, 150)
        .expect("the playing row is whole in view once the groups arrived");
    assert!(
        (row.cy() - r.cy()).abs() <= 1.0,
        "centred on the rows that stay, not on the flat ones: {} in {}",
        row.cy(),
        r.cy()
    );
    // Asked for again while a build runs, then the user scrolls to the top: the groups landing put
    // nothing back, because the user's own scroll cancelled the request.
    fake::with(|h| {
        h.pl_groups_pending = true;
        h.pl_playing = 60;
    });
    a.event(host::EV_PLAYLIST, 0.0);
    a.show_now_playing();
    apply(&mut a);
    assert!(a.playlist.groups_pending(), "a second build is running");
    let r = playlist_area(&a);
    let (px, py) = ((r.x + 40.0) as i32, (r.y + 40.0) as i32);
    a.wheel(px, py, 100.0);
    assert_eq!(a.playlist.scroll(), 0.0, "the user went to the top");
    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 60).is_none(),
        "the user's view stands"
    );
    // A press on a row drops a pending request: the user has taken hold of the view.
    fake::with(|h| {
        h.pl_groups_pending = true;
        h.pl_playing = 100;
    });
    a.event(host::EV_PLAYLIST, 0.0);
    a.show_now_playing();
    apply(&mut a);
    assert!(
        a.show_playing_pending,
        "a third request is waiting for the groups"
    );
    let (x, y) = row_point(&a, 2);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    assert!(!a.show_playing_pending, "a press on a row drops it");
    a.mouse_up(x, y);
    // Asked for again under a row drag: a request while the user holds the view moves nothing and
    // is dropped at once, not answered under the user's hands (D-050).
    a.show_now_playing();
    apply(&mut a);
    assert!(a.show_playing_pending, "waiting on the second build");
    let (x, y) = row_point(&a, 2);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x + 40, y + 40, true);
    assert!(a.row_dragging());
    let held = a.playlist.scroll();
    a.show_now_playing();
    apply(&mut a);
    assert!(!a.show_playing_pending, "dropped at once under the drag");
    assert_eq!(a.playlist.scroll(), held, "and the view did not move");
    // The groups landing afterwards answer nothing either: the request is gone.
    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    assert!(!a.show_playing_pending);
    a.mouse_up(x + 40, y + 40);
}

#[test]
fn a_different_track_on_the_old_index_is_followed_after_a_removal() {
    let mut a = app();
    fake_playlist(200);
    fake::with(|h| {
        h.pl_playing = 3;
        h.cursor_follows = true;
    });
    a.refresh();
    a.event(host::EV_NEW_TRACK, 0.0);
    // The user scrolls away, then an item above the playing row is removed and playback moves on:
    // the next track lands on the very index that played last, and it is another track (D-050).
    let (px, py) = {
        let r = playlist_area(&a);
        ((r.x + 40.0) as i32, (r.y + 40.0) as i32)
    };
    a.wheel(px, py, -100.0);
    fake::with(|h| {
        h.pl.remove(0);
        h.pl_selected.pop();
        h.pl_playing = 3;
    });
    a.event(host::EV_PLAYLIST, 0.0);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 3).is_none(),
        "the index is off screen"
    );
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 3).is_some(),
        "a different track on the old index is followed"
    );
}

#[test]
fn stop_then_play_of_the_same_item_is_followed_again() {
    let mut a = app();
    fake_playlist(200);
    fake::with(|h| {
        h.pl_playing = 3;
        h.cursor_follows = true;
    });
    a.refresh();
    a.event(host::EV_NEW_TRACK, 0.0);
    let (px, py) = {
        let r = playlist_area(&a);
        ((r.x + 40.0) as i32, (r.y + 40.0) as i32)
    };
    a.wheel(px, py, -100.0);
    // Stopped, then the same item played again: a new start, not the same track announced twice,
    // so it is followed (D-050).
    fake::with(|h| h.pl_playing = -1);
    a.event(host::EV_STOP, 0.0);
    fake::with(|h| h.pl_playing = 3);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 3).is_some(),
        "played again, followed again"
    );
}

#[test]
fn show_now_playing_switches_no_playlist_while_the_view_is_held() {
    let mut a = app();
    fake_playlist(200);
    fake::fake_playlists(3);
    a.event(host::EV_PLAYLISTS, 0.0);
    fake::with(|h| {
        h.pls_active = 0;
        h.pls_playing = 2;
        h.pl_playing = 120;
    });
    a.refresh();
    assert_eq!(a.playlist.scroll(), 0.0);
    // A row is held: the request is dropped before any playlist is switched (D-050).
    let (x, y) = row_point(&a, 2);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x + 40, y + 40, true);
    assert!(a.row_dragging());
    a.show_now_playing();
    apply(&mut a);
    assert!(
        calls_of("pls_activate").is_empty(),
        "no playlist was switched"
    );
    assert_eq!(fake::with(|h| h.pls_active), 0, "still the one it was");
    assert_eq!(a.playlist.scroll(), 0.0, "and nothing moved");
    // Released, the same request switches it and shows the row, as it should.
    a.mouse_up(x + 40, y + 40);
    a.show_now_playing();
    apply(&mut a);
    assert_eq!(calls_of("pls_activate"), ["pls_activate 2"]);
    assert!(a.playlist.item_rect(playlist_area(&a), 120).is_some());
}

#[test]
fn files_dragged_over_the_rows_hold_the_view_as_a_row_drag_does() {
    // A file drag's marker would move under the pointer with the scroll, and a show-now-playing
    // would answer under it, so the view is held while files hover the rows (D-050, D-051).
    let mut a = app();
    fake_playlist(200);
    fake::with(|h| {
        h.pl_playing = 3;
        h.cursor_follows = true;
    });
    a.refresh();
    a.event(host::EV_NEW_TRACK, 0.0);
    let (px, py) = {
        let r = playlist_area(&a);
        ((r.x + 40.0) as i32, (r.y + 40.0) as i32)
    };
    a.wheel(px, py, -100.0);
    let away = a.playlist.scroll();
    assert!(a.files_drag_over(px, py + 200), "the files would land here");
    assert!(a.view_held());
    fake::with(|h| h.pl_playing = 150);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert_eq!(a.playlist.scroll(), away, "the marker stays where it is");
    a.show_now_playing();
    apply(&mut a);
    assert_eq!(a.playlist.scroll(), away, "and nothing is shown under it");
    // The drag leaves: the next track is followed again.
    a.files_drag_leave();
    assert!(!a.view_held());
    fake::with(|h| h.pl_playing = 160);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(
        a.playlist.item_rect(playlist_area(&a), 160).is_some(),
        "followed once the drag is gone"
    );
}

/// The items the fake host has selected, in order.
fn selected_items() -> Vec<usize> {
    fake::with(|h| {
        h.pl_selected
            .iter()
            .enumerate()
            .filter(|(_, s)| **s)
            .map(|(i, _)| i)
            .collect()
    })
}

/// The fake host's focus.
fn focused() -> i32 {
    fake::with(|h| h.pl_focus)
}

#[test]
fn shift_down_extends_the_selection_from_its_anchor() {
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(selected_items(), [2], "the click anchors on item 2");
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    for n in 1..=3 {
        assert!(a.key_down(VK_DOWN, shift));
        apply(&mut a);
        assert_eq!(
            selected_items(),
            (2..=2 + n).collect::<Vec<_>>(),
            "down {n}"
        );
        assert_eq!(focused(), 2 + n as i32, "the focus moved");
    }
    // One call for the whole range, with the anchor's end first and the focus at the moved end.
    assert_eq!(
        calls_of("pl_select_range"),
        [
            "pl_select_range 2 2 3",
            "pl_select_range 2 3 4",
            "pl_select_range 2 4 5"
        ]
    );
    // Shift+Up shrinks it back towards the anchor, one item a press.
    for n in 1..=2 {
        assert!(a.key_down(VK_UP, shift));
        apply(&mut a);
        assert_eq!(selected_items(), (2..=5 - n).collect::<Vec<_>>(), "up {n}");
        assert_eq!(focused(), 5 - n as i32);
    }
    // Back at the anchor's own item, the range is that one item.
    assert!(a.key_down(VK_UP, shift));
    apply(&mut a);
    assert_eq!(selected_items(), [2]);
    assert_eq!(focused(), 2);
    // One more carries the focus past the anchor and the range grows the other way: the anchor
    // stays where it is, as Default UI's list does.
    assert!(a.key_down(VK_UP, shift));
    apply(&mut a);
    assert_eq!(selected_items(), [1, 2]);
    assert_eq!(focused(), 1);
}

#[test]
fn shift_page_down_takes_the_range_across_album_headers() {
    let mut a = app();
    grouped_playlist(60, 10);
    a.refresh();
    assert!(
        a.playlist.rows() > a.playlist.count(),
        "the album headers are in the row map"
    );
    let (x, y) = row_point(&a, 1);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(0));
    let page = playlist::page(playlist_area(&a));
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_NEXT, shift)); // Shift+PageDown
    let target = a.playlist.focus().expect("the new focus");
    assert_eq!(
        Some(target),
        a.playlist.page_item(0, page, true),
        "the focus moves a page of rows, headers counted (D-050)"
    );
    apply(&mut a);
    assert_eq!(selected_items(), (0..=target).collect::<Vec<_>>());
    assert_eq!(focused(), target as i32);
    assert!(target > 5, "the range crossed an album header: {target}");
}

#[test]
fn shift_home_and_end_take_the_range_to_the_ends() {
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 5);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(5), "a flat view's row is its item");
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_END, shift));
    apply(&mut a);
    assert_eq!(selected_items(), (5..=29).collect::<Vec<_>>());
    assert_eq!(focused(), 29);
    assert!(a.key_down(VK_HOME, shift));
    apply(&mut a);
    assert_eq!(selected_items(), (0..=5).collect::<Vec<_>>());
    assert_eq!(focused(), 0);
}

#[test]
fn a_bare_key_after_a_shift_range_collapses_it_and_moves_the_anchor() {
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    for _ in 0..3 {
        a.key_down(VK_DOWN, shift);
    }
    apply(&mut a);
    assert_eq!(selected_items(), [2, 3, 4, 5]);
    // A bare key selects its one item and becomes the anchor.
    assert!(a.key_down(VK_DOWN, Mods::NONE));
    apply(&mut a);
    assert_eq!(selected_items(), [6]);
    assert_eq!(focused(), 6);
    // Shift now extends from item 6, not from 2.
    assert!(a.key_down(VK_DOWN, shift));
    apply(&mut a);
    assert_eq!(selected_items(), [6, 7]);
    assert_eq!(focused(), 7);
}

#[test]
fn shift_click_then_shift_down_extend_from_the_same_anchor() {
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 4);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    // A Shift click on item 8 selects the range between and focuses what was clicked.
    let (sx, sy) = row_point(&a, 8);
    a.mouse_move(sx, sy, false);
    a.mouse_down_mods(
        sx,
        sy,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    a.mouse_up(sx, sy);
    apply(&mut a);
    assert_eq!(selected_items(), (4..=8).collect::<Vec<_>>());
    assert_eq!(focused(), 8);
    // And Shift+Down goes on from the same anchor, not from the click's own item.
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_DOWN, shift));
    apply(&mut a);
    assert_eq!(selected_items(), (4..=9).collect::<Vec<_>>());
    assert_eq!(focused(), 9);
}

#[test]
fn a_shift_double_click_keeps_the_range_and_does_not_play() {
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 4);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);

    let (x, y) = row_point(&a, 8);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    a.mouse_down_mods(x, y, shift);
    release_capture(&mut a, x, y);
    apply(&mut a);
    assert_eq!(selected_items(), (4..=8).collect::<Vec<_>>());
    a.double_click_mods(x, y, shift);
    release_capture(&mut a, x, y);
    assert_eq!(queued(&a), ["PlRange(4, 5, 8)"]);
    apply(&mut a);
    assert_eq!(selected_items(), (4..=8).collect::<Vec<_>>());
    assert_eq!(focused(), 8);
}

/// A Shift click at logical coordinates, delivered in pixels as the window would.
fn shift_click(a: &mut App, x: f32, y: f32) {
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.mouse_move(px, py, false);
    a.mouse_down_mods(
        px,
        py,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    a.mouse_up(px, py);
}

#[test]
fn a_shift_range_keeps_the_anchor_after_a_playlist_change() {
    // The anchor is dropped by a structural change, so the first Shift key after it takes the
    // focus as its anchor — and that one must be kept, or every further key extends from the focus
    // and the range slides along two items at a time (D-052).
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 10);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(10));
    a.event(host::EV_PLAYLIST, 0.0);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_DOWN, shift));
    apply(&mut a);
    assert_eq!(
        selected_items(),
        [10, 11],
        "the first key starts at the focus"
    );
    assert!(a.key_down(VK_DOWN, shift));
    apply(&mut a);
    assert_eq!(
        selected_items(),
        [10, 11, 12],
        "the second goes on from there"
    );
    assert_eq!(focused(), 12);
    assert_eq!(
        calls_of("pl_select_range"),
        ["pl_select_range 10 2 11", "pl_select_range 10 3 12"]
    );
}

#[test]
fn repeated_end_does_not_reselect_the_only_selected_row() {
    let mut a = app();
    fake_playlist(100);
    a.refresh();
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert!(a.key_down(VK_END, Mods::NONE));
    apply(&mut a);
    assert_eq!(selected_items(), [99]);
    assert!(a.key_down(VK_END, Mods::NONE));
    assert!(queued(&a).is_empty(), "an unchanged End queues nothing");

    fake::with(|h| h.pl_selected[2] = true);
    a.event(host::EV_SELECTION, 0.0);
    assert!(a.key_down(VK_END, Mods::NONE));
    assert_eq!(
        queued(&a),
        ["PlSelect(99)"],
        "an off-screen row is selected"
    );
}

#[test]
fn bare_navigation_at_either_end_collapses_the_range_and_reanchors() {
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    for (extend, bare, edge, inward, expected) in [
        (VK_END, VK_END, 29, VK_UP, [28, 29]),
        (VK_END, VK_DOWN, 29, VK_UP, [28, 29]),
        (VK_END, VK_NEXT, 29, VK_UP, [28, 29]),
        (VK_HOME, VK_HOME, 0, VK_DOWN, [0, 1]),
        (VK_HOME, VK_UP, 0, VK_DOWN, [0, 1]),
        (VK_HOME, VK_PRIOR, 0, VK_DOWN, [0, 1]),
    ] {
        let mut a = app();
        fake_playlist(30);
        a.refresh();
        let (x, y) = row_point(&a, 2);
        click(&mut a, x as f32, y as f32);
        apply(&mut a);
        assert!(a.key_down(extend, shift));
        apply(&mut a);
        assert_eq!(focused(), edge);
        assert!(selected_items().len() > 1);

        assert!(a.key_down(bare, Mods::NONE));
        apply(&mut a);
        assert_eq!(selected_items(), [edge as usize], "bare key {bare:#x}");
        assert_eq!(focused(), edge);

        assert!(a.key_down(inward, shift));
        apply(&mut a);
        assert_eq!(selected_items(), expected, "after bare key {bare:#x}");
    }
}

#[test]
fn a_shift_click_keeps_the_anchor_after_a_playlist_change() {
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 4);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    a.event(host::EV_PLAYLIST, 0.0);
    let (x, y) = row_point(&a, 8);
    shift_click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(selected_items(), (4..=8).collect::<Vec<_>>());
    let (x, y) = row_point(&a, 10);
    shift_click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(
        selected_items(),
        (4..=10).collect::<Vec<_>>(),
        "the second Shift click extends from the same anchor"
    );
    assert_eq!(focused(), 10);
}

#[test]
fn a_shift_click_drops_a_playing_row_asked_for() {
    // A Shift click is a press like any other: the user has taken hold of the view, so a playing
    // row asked for while the groups were building is not shown when they land (D-050, D-052).
    let mut a = app();
    fake_albums(10, 20);
    fake::with(|h| {
        h.pl_groups_pending = true;
        h.pl_playing = 150;
    });
    a.refresh();
    a.show_now_playing();
    apply(&mut a);
    assert!(a.show_playing_pending, "waiting on the groups");
    let (x, y) = row_point(&a, 2);
    shift_click(&mut a, x as f32, y as f32);
    assert!(!a.show_playing_pending, "a Shift click drops the request");
    // The groups landing answer nothing: the playing row is not centred (the view may move for the
    // focus the rows are re-read around, as any group change does, so it is the centring that says
    // the request was answered, not the scroll).
    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    let r = playlist_area(&a);
    let centred = a
        .playlist
        .item_rect(r, 150)
        .is_some_and(|row| (row.cy() - r.cy()).abs() <= 1.0);
    assert!(!centred, "the playing row was never centred");
}

#[test]
fn a_focus_moved_by_foobar2000_drops_the_anchor() {
    // foobar2000 put the focus somewhere mdplay did not ask (its cursor-follows, a shortcut): Shift
    // starts from that item, as Default UI's playlist does, not from the one clicked before.
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(2));
    fake::with(|h| {
        h.pl_selected.iter_mut().for_each(|s| *s = false);
        h.pl_selected[10] = true;
        h.pl_focus = 10;
    });
    // foobar2000 tells a focus it moved with its focus callback, as it tells mdplay's own.
    a.event(host::EV_SELECTION, host::EV_SELECTION_FOCUS);
    assert_eq!(a.playlist.focus(), Some(10));
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_DOWN, shift));
    assert_eq!(
        queued(&a),
        ["PlRange(10, 2, 11)"],
        "the range starts at foobar2000's focus, not at item 2"
    );
    apply(&mut a);
    assert_eq!(selected_items(), [10, 11]);
}

#[test]
fn an_ev_selection_that_answers_mdplays_own_change_keeps_the_anchor() {
    // The same event, as the reply to mdplay's own change: the focus is the item mdplay asked for,
    // so Shift goes on from the anchor, which the reply must not take away. The anchor and the
    // focus are different items here (a click at 2, then Shift+click at 8), or the focus could
    // stand in for the anchor and the test would prove nothing.
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    let (x, y) = row_point(&a, 8);
    shift_click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(a.playlist.focus(), Some(8));
    assert_eq!(selected_items(), (2..=8).collect::<Vec<_>>());
    // foobar2000's reply to exactly what mdplay asked for.
    a.event(host::EV_SELECTION, 0.0);
    a.event(host::EV_SELECTION, host::EV_SELECTION_FOCUS);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_DOWN, shift));
    apply(&mut a);
    assert_eq!(
        selected_items(),
        (2..=9).collect::<Vec<_>>(),
        "kept from the click's anchor, not restarted at the focus"
    );
    assert_eq!(focused(), 9);
}

/// Runs the queued selection changes as foobar2000 tells them: inside the host call, the
/// selection change first — while the focus is still the old item — and the focus change after
/// it, each heard by the app at once (the window's actions run with the app unborrowed).
fn apply_as_foobar2000_tells_it(a: &mut App) {
    for act in std::mem::take(&mut a.pending) {
        let (first, count, focus) = match act {
            Action::PlSelect(i) => (i, 1, i),
            Action::PlRange(f, n, i) => (f, n, i),
            other => panic!("not a selection change: {other:?}"),
        };
        fake::with(|h| {
            for (i, s) in h.pl_selected.iter_mut().enumerate() {
                *s = i >= first && i < first + count;
            }
        });
        a.event(host::EV_SELECTION, 0.0);
        fake::with(|h| h.pl_focus = focus as i32);
        a.event(host::EV_SELECTION, host::EV_SELECTION_FOCUS);
    }
}

#[test]
fn the_selection_change_heard_before_its_focus_change_keeps_the_anchor() {
    // foobar2000 reports mdplay's own range in two callbacks, the selection before the focus. The
    // first comes while the focus is still the old item, which is no move of foobar2000's own: the
    // anchor stays, and the range grows, 10-11 then 10-12, rather than sliding to 11-12 (D-052).
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 10);
    click(&mut a, x as f32, y as f32);
    apply_as_foobar2000_tells_it(&mut a);
    a.event(host::EV_PLAYLIST, 0.0);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_DOWN, shift));
    apply_as_foobar2000_tells_it(&mut a);
    assert_eq!(selected_items(), [10, 11]);
    assert!(a.key_down(VK_DOWN, shift));
    assert_eq!(queued(&a), ["PlRange(10, 3, 12)"], "the range grows");
    apply_as_foobar2000_tells_it(&mut a);
    assert_eq!(selected_items(), [10, 11, 12]);
    assert_eq!(focused(), 12);
}

#[test]
fn a_shift_range_is_drawn_before_the_host_confirms_it() {
    // Between the key and foobar2000's reply the rows show the range the key made, not the one item
    // the host still holds (D-052).
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 2);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    a.key_down(VK_DOWN, shift);
    a.key_down(VK_DOWN, shift);
    // Nothing applied: the overlay is the range.
    assert!(
        !a.playlist.is_selected(1),
        "nothing above the anchor is selected"
    );
    for i in 2..=4 {
        assert!(a.playlist.is_selected(i), "item {i} is in the range");
    }
    assert!(
        !a.playlist.is_selected(5),
        "nothing below the focus is selected"
    );
    assert_eq!(a.playlist.focus(), Some(4));
}

#[test]
fn a_structural_playlist_change_drops_the_anchor() {
    // Items moved (a removal above it, an insert, a sort): the item the anchor named is another
    // one now, so the next Shift key starts from the focus (D-052).
    let mut a = app();
    fake_playlist(30);
    a.refresh();
    let (x, y) = row_point(&a, 3);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    fake::with(|h| {
        h.pl_selected.iter_mut().for_each(|s| *s = false);
        h.pl_selected[10] = true;
        h.pl_focus = 10;
    });
    a.event(host::EV_PLAYLIST, 0.0);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_DOWN, shift));
    assert_eq!(
        queued(&a),
        ["PlRange(10, 2, 11)"],
        "not the range from item 3 the anchor would have given"
    );
}

#[test]
fn a_right_press_on_an_item_sets_the_anchor() {
    // A click anchors item 1; the right press on item 3 makes its own selection, so the anchor is
    // item 3 and Shift extends from there, not from item 1.
    let mut a = menu_app(50);
    let (x, y) = row_point(&a, 1);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    let (x, y) = row_point(&a, 3);
    a.right_down(x, y);
    apply(&mut a);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_DOWN, shift));
    assert_eq!(queued(&a), ["PlRange(3, 2, 4)"], "not from item 1");
    apply(&mut a);
    assert_eq!(selected_items(), [3, 4]);
}

#[test]
fn a_right_press_on_a_header_sets_its_album_s_first_item_as_the_anchor() {
    let mut a = app();
    grouped_playlist(60, 10);
    fake::fake_menu();
    a.refresh();
    // A click anchors item 1; a right press on album 1's header — row 11, items 10..20 — selects
    // that album and anchors on its first item, so Shift hugs the album and goes on from there.
    let (x, y) = row_point(&a, 1);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    let (x, y) = row_point(&a, 11);
    a.right_down(x, y);
    apply(&mut a);
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    assert!(a.key_down(VK_END, shift));
    assert_eq!(queued(&a), ["PlRange(10, 50, 59)"], "not from item 1");
    apply(&mut a);
    assert_eq!(selected_items(), (10..=59).collect::<Vec<_>>());
}

#[test]
fn shift_with_the_list_keys_on_an_empty_playlist_does_nothing() {
    let mut a = app();
    fake_playlist(0);
    a.refresh();
    // The keys are the list's (it was clicked while it had items) and then the playlist empties.
    a.playlist_keys = true;
    let shift = Mods {
        shift: true,
        ..Mods::NONE
    };
    for vk in [VK_UP, VK_DOWN, VK_PRIOR, VK_NEXT, VK_HOME, VK_END] {
        assert!(
            !a.key_down(vk, shift),
            "{vk:#x} is nobody's without a playlist"
        );
    }
    assert!(queued(&a).is_empty());
    assert!(calls_of("pl_select_range").is_empty());
}

#[test]
fn mdplay_uses_swash_for_software_painted_text() {
    assert!(!app().gfx.directwrite());
}

#[test]
fn look_uses_the_form_edit_labels_for_the_row_and_picker_hex() {
    use mdshared_ui::textfield::{ContextAction, EditLabels};
    let mut a = custom_accent_app();
    a.choose(Choice::Look);
    a.paint();
    a.look_form
        .as_mut()
        .unwrap()
        .set_edit_labels(EditLabels::new("Cut", "Copy", "Paste", "Mark everything"));
    let (x, _, y) = custom_field_points(&a);
    let check = |a: &App| {
        let menu = a.look_text_menu.as_ref().unwrap().menu(0).unwrap();
        let select_all = menu
            .items
            .iter()
            .find(|item| item.id == ContextAction::SelectAll)
            .unwrap();
        assert_eq!(select_all.label, "Mark everything");
    };
    a.right_down(x as i32, y as i32);
    check(&a);
    a.key_down(VK_ESCAPE, Mods::NONE);

    open_custom_picker(&mut a);
    let hex = a.look_form.as_ref().unwrap().picker_layout().unwrap().hex;
    a.right_down(hex.cx() as i32, hex.cy() as i32);
    check(&a);
}

#[test]
fn an_other_button_closes_the_look_edit_menu_and_keeps_the_form_open() {
    let mut a = custom_accent_app();
    a.open_look();
    a.paint();
    let (x, _, y) = custom_field_points(&a);
    a.right_down(x as i32, y as i32);
    assert!(a.look_text_menu.is_some());
    assert!(a.other_button_down(x as i32, y as i32));
    assert!(a.look_text_menu.is_none());
    assert!(a.look_form.is_some());
}

#[test]
fn a_structural_playlist_event_cannot_select_or_delete_through_stale_headers() {
    for switch in [false, true] {
        let mut a = app();
        grouped_playlist(6, 3);
        a.refresh();
        let r = playlist_area(&a);
        let (x, y) = row_point(&a, 0);
        assert_eq!(a.playlist.header_at(r, x as f32, y as f32), Some((0, 3)));

        fake::with(|h| {
            h.pl.reverse();
            h.pl_keys = Some(
                ["New", "Other", "Other", "Other", "Other", "Other"]
                    .map(str::to_owned)
                    .to_vec(),
            );
            h.pl_groups_pending = true;
            if switch {
                h.pls_active = 1;
            }
        });
        a.event(host::EV_PLAYLIST, 0.0);
        assert!(a.playlist.groups_pending());
        click(&mut a, x as f32, y as f32);
        assert_eq!(
            queued(&a),
            ["PlSelect(0)"],
            "the pending view acts on a flat row"
        );
        apply(&mut a);
        assert!(
            a.key_down(0x2e, Mods::NONE) || host::key(0x2e) || a.key_unclaimed(0x2e, Mods::NONE)
        );
        apply(&mut a);
        assert_eq!(
            fake::with(|h| h.pl.len()),
            5,
            "Delete removed only the single clicked track"
        );

        fake::with(|h| h.pl_groups_pending = false);
        a.event(host::EV_GROUPS, 0.0);
        assert_eq!(a.playlist.header_at(r, x as f32, y as f32), Some((0, 5)));
    }
}

#[test]
fn an_album_retag_hides_stale_header_ranges_until_the_rebuild_finishes() {
    let mut a = app();
    grouped_playlist(3, 3);
    a.refresh();
    let r = playlist_area(&a);
    let (x, y) = row_point(&a, 0);
    assert_eq!(a.playlist.header_at(r, x as f32, y as f32), Some((0, 3)));

    fake::with(|h| {
        h.pl_keys = Some(["Solo", "Album", "Album"].map(str::to_owned).to_vec());
        h.pl_groups_pending = true;
    });
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    click(&mut a, x as f32, y as f32);
    assert_eq!(queued(&a), ["PlSelect(0)"]);
    apply(&mut a);

    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    assert_eq!(a.playlist.header_at(r, x as f32, y as f32), Some((0, 1)));
}

#[test]
fn a_reorder_below_the_view_keeps_the_top_track_when_headers_return() {
    for (track, line) in [(0, 1.25), (16, 19.25)] {
        let mut a = app();
        grouped_playlist(160, 8);
        a.refresh();
        let r = playlist_area(&a);
        a.playlist.scroll_by(line, r);
        let (x, _) = row_point(&a, 0);
        let top = |a: &App| a.playlist.row_at(r, x as f32, r.y + 1.0);
        let scroll = a.playlist.scroll();
        assert_eq!(top(&a), Some(track));

        fake::with(|h| {
            h.pl.swap(105, 121);
            h.pl_keys.as_mut().unwrap().swap(105, 121);
            h.pl_groups_pending = true;
        });
        a.event(host::EV_PLAYLIST, 0.0);
        assert_eq!(top(&a), Some(track));
        fake::with(|h| h.pl_groups_pending = false);
        a.event(host::EV_GROUPS, 0.0);
        assert_eq!(top(&a), Some(track));
        assert_eq!(a.playlist.scroll(), scroll);
    }
}

#[test]
fn a_metadata_rebuild_keeps_the_top_track_when_identical_headers_return() {
    let mut a = app();
    grouped_playlist(160, 8);
    a.refresh();
    let r = playlist_area(&a);
    a.playlist.scroll_by(19.25, r);
    let scroll = a.playlist.scroll();
    let x = r.cx();
    assert_eq!(a.playlist.row_at(r, x, r.y + 1.0), Some(16));

    fake::with(|h| h.pl_groups_pending = true);
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    assert_eq!(a.playlist.row_at(r, x, r.y + 1.0), Some(16));
    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    assert_eq!(a.playlist.row_at(r, x, r.y + 1.0), Some(16));
    assert_eq!(a.playlist.scroll(), scroll);
}

#[test]
fn clamping_the_temporary_flat_view_does_not_move_the_grouped_view_at_the_bottom() {
    let mut a = app();
    grouped_playlist(160, 8);
    a.refresh();
    let r = playlist_area(&a);
    a.playlist.scroll_by(10_000.0, r);
    let original = a.playlist.scroll();
    let flat_max = playlist::max_scroll(160, r);
    assert!(original > flat_max);

    fake::with(|h| {
        h.pl.swap(1, 2);
        h.pl_groups_pending = true;
    });
    a.event(host::EV_PLAYLIST, 0.0);
    assert_eq!(a.playlist.scroll(), flat_max);
    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    assert_eq!(a.playlist.scroll(), original);
}

#[test]
fn keyboard_folding_keeps_its_header_in_view_after_each_toggle() {
    let mut a = app();
    grouped_playlist(160, 40);
    a.refresh();
    let r = playlist_area(&a);
    assert!(a.playlist.scroll_by(20.0, r));
    let (x, y) = row_point(&a, 0);
    click(&mut a, x as f32, y as f32);
    apply(&mut a);
    assert_eq!(focused(), 19);

    for vk in [0x25, 0x27] {
        assert!(a.key_down(vk, Mods::NONE));
        assert_eq!(a.playlist.header_at(r, x as f32, y as f32), Some((0, 40)));
        assert!(a.playlist.scroll_by(20.0, r));
    }
    assert_eq!(focused(), 19);
}

fn fold_album_by_click(app: &mut App, g: usize) {
    use crate::playlist::rows::Row;
    let r = playlist_area(app);
    let x = r.x + 10.0;
    let y = (0..playlist::page(r))
        .map(|row| r.y + (row as f32 + 0.5) * playlist::ROW_H)
        .find(|&y| app.playlist.row_kind_at(r, x, y) == Some(Row::Header(g)))
        .expect("the album header is in view");
    click(app, x, y);
}

#[test]
fn keyboard_moves_and_pages_between_headers_when_every_album_is_closed() {
    let mut a = app();
    grouped_playlist(40, 4);
    a.refresh();
    for g in 0..10 {
        fold_album_by_click(&mut a, g);
    }
    assert_eq!(a.playlist.rows(), 10);
    for (key, item) in [
        (VK_END, 36),
        (VK_UP, 32),
        (VK_HOME, 0),
        (VK_DOWN, 4),
        (VK_NEXT, 36),
        (VK_PRIOR, 0),
    ] {
        assert!(a.key_down(key, Mods::NONE));
        apply(&mut a);
        assert_eq!(focused(), item as i32, "key {key:#x}");
        assert_eq!(selected_items(), [item]);
        assert_eq!(a.playlist.rows(), 10, "key {key:#x} opened a fold");
    }
}

#[test]
fn up_and_down_step_over_hidden_tracks_and_stop_once_at_their_header() {
    let mut a = app();
    grouped_playlist(12, 4);
    a.refresh();
    fold_album_by_click(&mut a, 1);
    let r = playlist_area(&a);
    let preceding = a.playlist.item_rect(r, 3).unwrap();
    click(&mut a, preceding.cx(), preceding.cy());
    apply(&mut a);
    for (key, item) in [(VK_DOWN, 4), (VK_DOWN, 8), (VK_UP, 4), (VK_UP, 3)] {
        assert!(a.key_down(key, Mods::NONE));
        apply(&mut a);
        assert_eq!(focused(), item);
        assert!(a.playlist.item_rect(r, 5).is_none());
    }
}

#[test]
fn playback_follow_keeps_the_fold_closed_until_show_now_playing() {
    let mut a = app();
    grouped_playlist(12, 4);
    a.refresh();
    fold_album_by_click(&mut a, 1);
    let r = playlist_area(&a);
    fake::with(|h| {
        h.cursor_follows = true;
        h.pl_playing = 5;
    });
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(a.playlist.item_rect(r, 5).is_none());
    a.show_now_playing();
    apply(&mut a);
    assert!(a.playlist.item_rect(r, 5).is_some());
}

#[test]
fn playback_follow_continues_from_a_visible_folded_header() {
    let mut a = app();
    grouped_playlist(160, 40);
    a.refresh();
    fold_album_by_click(&mut a, 0);
    let r = playlist_area(&a);
    fake::with(|h| h.pl_playing = 5);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(a.playlist.item_rect(r, 5).is_none());
    assert!(a.playlist.item_rect(r, 79).is_none());

    fake::with(|h| h.pl_playing = 79);
    a.event(host::EV_NEW_TRACK, 0.0);
    assert!(a.playlist.item_rect(r, 79).is_some());
    assert!(a.playlist.item_rect(r, 5).is_none());
}

#[test]
fn playback_ticks_reuse_the_selection_snapshot_for_a_50000_track_fold() {
    let mut a = app();
    grouped_playlist(50_016, 50_000);
    a.refresh();
    fold_album_by_click(&mut a, 0);
    fake::play(0.0, 240.0, false);
    a.event(host::EV_NEW_TRACK, 0.0);

    fake::with(|h| {
        h.calls.clear();
        h.pl_selected[49_999] = true;
    });
    a.event(host::EV_SELECTION, 0.0);
    assert_eq!(calls_of("pl_sel_mask"), ["pl_sel_mask"]);
    assert!(!calls_of("pl_sel ").contains(&"pl_sel 0 50000".to_owned()));

    fake::with(|h| h.calls.clear());
    for t in 1..=3 {
        fake::play(f64::from(t), 240.0, false);
        a.event(host::EV_TIME, f64::from(t));
    }
    assert!(calls_of("pl_sel_mask").is_empty());
    assert!(!calls_of("pl_sel ").contains(&"pl_sel 0 50000".to_owned()));
}

#[test]
fn the_next_reload_retries_a_failed_selection_snapshot_for_a_folded_header() {
    let mut a = app();
    grouped_playlist(4, 4);
    a.refresh();
    fold_album_by_click(&mut a, 0);
    fake::with(|h| {
        h.pl_selected[2] = true;
        h.pl_focus = 2;
        h.pl_sel_fails = true;
        h.calls.clear();
    });
    a.event(host::EV_SELECTION, 0.0);
    assert_eq!(calls_of("pl_sel_mask"), ["pl_sel_mask"]);
    assert!(!a.playlist.is_sole_selection(2));

    fake::with(|h| h.pl_sel_fails = false);
    a.event(host::EV_TIME, 1.0);
    assert_eq!(calls_of("pl_sel_mask"), ["pl_sel_mask", "pl_sel_mask"]);
    assert!(a.playlist.is_sole_selection(2));
    a.event(host::EV_TIME, 2.0);
    assert_eq!(calls_of("pl_sel_mask"), ["pl_sel_mask", "pl_sel_mask"]);
}

#[test]
fn repeated_end_leaves_the_sole_selected_folded_stop_alone() {
    let mut a = app();
    grouped_playlist(16, 4);
    a.refresh();
    for group in 0..4 {
        fold_album_by_click(&mut a, group);
    }
    assert!(a.key_down(0x23, Mods::NONE));
    apply(&mut a);
    a.event(host::EV_SELECTION, 0.0);
    assert_eq!(focused(), 12);
    assert!(a.key_down(0x23, Mods::NONE));
    assert!(queued(&a).is_empty());

    fake::with(|h| h.pl_selected[15] = true);
    a.event(host::EV_SELECTION, 0.0);
    assert!(a.key_down(0x23, Mods::NONE));
    assert_eq!(queued(&a), ["PlSelect(12)"]);
}

#[test]
fn selection_events_tint_a_collapsed_header_and_delete_removes_its_hidden_track() {
    let mut a = app();
    grouped_playlist(12, 4);
    a.refresh();
    fold_album_by_click(&mut a, 0);
    let r = playlist_area(&a);
    assert!(a.playlist.item_rect(r, 2).is_none());
    a.paint();
    let px = |a: &App| {
        let b = a.bitmap();
        let i = ((r.y + 5.0) as usize * b.width as usize + (r.right() - 60.0) as usize) * 4;
        [b.pixels[i], b.pixels[i + 1], b.pixels[i + 2]]
    };
    let plain = px(&a);
    let removed = fake::with(|h| {
        h.pl_selected[2] = true;
        h.pl_focus = 4;
        h.pl[2].clone()
    });
    a.event(host::EV_SELECTION, 0.0);
    a.paint();
    assert_ne!(
        px(&a),
        plain,
        "the hidden selection must be visible in the header"
    );
    assert!(a.key_down(0x2e, Mods::NONE) || host::key(0x2e) || a.key_unclaimed(0x2e, Mods::NONE));
    apply(&mut a);
    assert!(!fake::with(|h| h.pl.contains(&removed)));
    assert_eq!(a.playlist.count(), 11);
}

#[test]
fn stored_columns_round_trip_through_the_host_at_the_boundary() {
    use crate::playlist::columns::{Columns, MAX_TEXT};
    fake::reset();
    let mut cols = Columns::default();
    cols.set_width("track", 119.);
    for size in MAX_TEXT - 4..=MAX_TEXT {
        let mut text = cols.to_text();
        text.push_str(&"\n".repeat(size - text.len()));
        host::columns_set(&text);
        assert_eq!(host::columns_get(), text);
        assert_eq!(Columns::parse(&host::columns_get()), cols);
    }
}

#[test]
fn view_over_eight_kib_preserves_its_grouping() {
    use crate::playlist::view::{Grouping, View};
    fake::reset();
    for size in [8191, 8192, 8193, 16384] {
        let mut text = String::from("mdplay-view 1\ngroup album\n");
        text.push_str(&"\n".repeat(size - text.len()));
        host::view_set(&text);
        assert_eq!(View::parse(&host::view_get()).grouping, Grouping::Album);
    }
}

#[test]
fn a_view_too_large_to_load_cannot_be_overwritten_by_a_toggle() {
    fake::reset();
    let text = "x".repeat(crate::playlist::view::MAX_TEXT + 1);
    host::view_set(&text);
    let mut a = App::new(1., 900, 600);
    a.view.set_hide_single_tab(false);
    a.save_view();
    assert_eq!(host::view_get(), text);
    assert!(a.status_text().contains("64 KiB"));
}
