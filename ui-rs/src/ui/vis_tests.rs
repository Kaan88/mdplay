//! mdplay's own spectrum in the window (D-040): when it reads, moves and is drawn.

use super::*;
use crate::host::fake;
use crate::spectrum;

/// The default layout with the Spectrum tab the one showing.
fn spectrum_layout() -> Layout {
    let mut l = Layout::default_layout();
    let (path, i) = l.stack_of(spectrum::ELEMENT).expect("a Spectrum tab");
    assert!(l.set_active(&path, i));
    l
}

/// Loud bins everywhere and both channels near full: every bar and meter has somewhere to go.
fn loud() {
    fake::with(|h| h.vis = Some(fake::FakeVis::noise(0.9, 0.8)));
}

/// An app over `lay`, playing, painted once, the host's calls taken.
fn playing(lay: Layout) -> App {
    fake::reset();
    fake::play(10.0, 180.0, false);
    loud();
    let mut a = App::new(1.0, 1100, 700);
    a.set_layout(lay);
    a.refresh();
    a.paint();
    calls();
    a
}

/// The visualisation calls since the last ask.
fn calls() -> Vec<String> {
    fake::with(|h| {
        let all = std::mem::take(&mut h.calls);
        all.into_iter().filter(|c| c.starts_with("vis_")).collect()
    })
}

/// The frame timer fires `ms` after now.
fn frame(a: &mut App, ms: u64) {
    a.moving.clock.advance_ms(ms);
    a.frame_due();
}

#[test]
fn a_spectrum_that_does_not_show_reads_nothing_and_asks_for_no_frame() {
    // The default layout: its Spectrum is a tab behind Now playing.
    let mut a = playing(Layout::default_layout());
    assert_eq!(a.vis_next(), None);
    assert_eq!(a.next_frame(), a.seek_due, "the seek bar's steps alone");
    frame(&mut a, 40);
    a.paint();
    assert!(calls().is_empty());
}

#[test]
fn a_spectrum_that_shows_reads_each_frame_while_it_plays_and_its_bars_rise() {
    let mut a = playing(spectrum_layout());
    // The peak meters' column (D-040's; the loudness column is the default since D-145).
    a.vis.settings.column = crate::spectrum::settings::Column::Peaks;
    assert!(
        a.next_frame().is_some(),
        "playing and shown: a frame is due"
    );
    frame(&mut a, 0);
    assert_eq!(calls(), ["vis_read"]);
    let lv = &a.vis.levels;
    assert!(lv.bars[..lv.count].iter().all(|v| *v > 0.0));
    assert!(a.vis.levels.meters[0] > a.vis.levels.meters[1]);
    a.paint();
    let next = a.next_frame().expect("the next frame");
    let now = mdshared_ui::anim::Clock::now(&a.moving.clock);
    assert_eq!(
        next.saturating_duration_since(now).as_millis(),
        spectrum::FRAME_MS as u128,
        "60 a second"
    );
    frame(&mut a, spectrum::FRAME_MS);
    assert_eq!(calls(), ["vis_read"]);
}

#[test]
fn a_frame_another_motion_asked_for_early_is_not_a_step() {
    let mut a = playing(spectrum_layout());
    frame(&mut a, 0);
    a.paint();
    let after_one = a.vis.levels.bars[10];
    calls();
    // More than the frame's slack (half a 60 Hz period) before the step is due.
    frame(&mut a, 5);
    assert!(calls().is_empty(), "not due yet");
    assert_eq!(a.vis.levels.bars[10], after_one, "the bars did not move on");
}

#[test]
fn silence_is_read_each_frame_and_not_painted_and_the_next_frame_is_still_asked_for() {
    fake::reset();
    fake::play(10.0, 180.0, false);
    fake::with(|h| h.vis = Some(fake::FakeVis::silence()));
    let mut a = App::new(1.0, 1100, 700);
    a.set_layout(spectrum_layout());
    a.refresh();
    a.paint();
    calls();
    for _ in 0..3 {
        let due = a.next_frame().expect("a frame asked for");
        let wait = due.saturating_duration_since(mdshared_ui::anim::Clock::now(&a.moving.clock));
        frame(&mut a, wait.as_millis() as u64);
        assert_eq!(calls(), ["vis_read"], "the stream is read");
        assert!(!a.dirty && a.vis_dirty_px().is_none(), "nothing to paint");
        let next = a
            .next_frame()
            .expect("the next frame, though nothing was painted");
        assert!(next > mdshared_ui::anim::Clock::now(&a.moving.clock));
    }
    loud();
    let due = a.next_frame().expect("a frame");
    let wait = due.saturating_duration_since(mdshared_ui::anim::Clock::now(&a.moving.clock));
    frame(&mut a, wait.as_millis() as u64);
    assert!(
        a.vis_dirty_px().is_some(),
        "sound: the bars rise and are painted"
    );
}

#[test]
fn a_silent_spectrum_tick_preserves_the_earlier_field_scroll_deadline() {
    let mut a = playing(spectrum_layout());
    fake::with(|h| h.vis = Some(fake::FakeVis::silence()));
    a.look.base.accent = mdshared_ui::appearance::AccentFrom::Custom(a.look.custom);
    a.open_look();
    a.paint();
    let f = a.look_form.as_ref().unwrap();
    let i = f
        .rows()
        .iter()
        .position(|r| r.id() == Some(crate::look::ID_CUSTOM))
        .unwrap();
    let rect = f.control_rect(i);
    let (x, y) = ((rect.right() - 12.0) as i32, rect.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    for ch in "0123456789".repeat(6).chars() {
        a.char_in(ch);
    }
    a.paint();
    let left = (rect.x + 46.0) as i32;
    a.mouse_down(left, y);
    a.mouse_move(left - 80, y, true);
    a.paint();
    let due = a.look_next().expect("text edge scroll is scheduled");

    // The first spectrum tick is at 1 ms, so its following tick comes a millisecond after
    // the field's. It doesn't repaint, so it must not replace the field's earlier deadline.
    frame(&mut a, 1);
    assert_eq!(calls(), ["vis_read"]);
    assert!(!a.dirty && !a.vis.pending);
    assert!(a.vis_next().is_some_and(|at| at > due));
    assert_eq!(a.next_frame(), Some(due));
    let wait = due.duration_since(mdshared_ui::anim::Clock::now(&a.moving.clock));
    frame(&mut a, wait.as_millis() as u64);
    assert!(a.dirty, "the field scrolled on its own deadline");
}

#[test]
fn the_visualizer_and_advanced_pages_keep_their_own_editable_settings() {
    let mut a = playing(spectrum_layout());
    a.open_look();
    a.paint();
    let ids = [
        crate::look::ID_HOSTED_PANEL_STYLE,
        crate::look::ID_VIS_LOW,
        crate::look::ID_VIS_HIGH,
        crate::look::ID_VIS_FLOOR,
        crate::look::ID_VIS_CEILING,
        crate::look::ID_VIS_SPEC_FLOOR,
        crate::look::ID_VIS_SPEC_CEILING,
    ];
    let form = a.look_form.as_ref().unwrap();
    for id in ids {
        assert_eq!(
            form.rows().iter().filter(|r| r.id() == Some(id)).count(),
            1,
            "row {id}"
        );
    }
    assert!(a.look.hosted_panel_style);
    a.select_look_page(5);
    assert!(
        a.look_form
            .as_mut()
            .unwrap()
            .focus_row(crate::look::ID_HOSTED_PANEL_STYLE)
    );
    a.key_down(0x20, Mods::NONE);
    assert!(!a.look.hosted_panel_style);
    a.select_look_page(4);
    assert!(
        a.look_form
            .as_mut()
            .unwrap()
            .focus_row(crate::look::ID_VIS_LOW)
    );
    a.key_down(
        0x41,
        Mods {
            ctrl: true,
            ..Mods::NONE
        },
    );
    for ch in "42".chars() {
        a.char_in(ch);
    }
    let saved = crate::look::Look::parse(&host::look_get());
    assert!(!saved.hosted_panel_style);
    assert_eq!(saved.vis.lo_hz, 42.0);
    assert_eq!(a.vis.settings.lo_hz, 42.0);
}

#[test]
fn typed_visualizer_range_is_saved_and_undo_restores_it() {
    let mut a = playing(spectrum_layout());
    a.open_look();
    a.select_look_page(4);
    a.paint();
    assert!(
        a.look_form
            .as_mut()
            .unwrap()
            .focus_row(crate::look::ID_VIS_LOW)
    );
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    a.key_down(0x41, ctrl);
    for ch in "42".chars() {
        a.char_in(ch);
    }
    assert_eq!(a.look.vis.lo_hz, 42.0);
    assert_eq!(crate::look::Look::parse(&host::look_get()).vis.lo_hz, 42.0);
    fake::with(|h| h.vis = Some(fake::FakeVis::tone(1000.0, -20.0)));
    for _ in 0..8 {
        frame(&mut a, spectrum::FRAME_MS);
    }
    assert_eq!(a.vis.out.layout.first().unwrap().0, 42.0);
    a.key_down(0x5A, ctrl);
    assert_eq!(a.look.vis.lo_hz, 10.0);
    a.key_down(0x5A, ctrl);
    assert_eq!(a.look.vis.lo_hz, 30.0);
}

#[test]
fn changing_the_other_endpoint_revalidates_and_saves_both_drafts() {
    let mut a = playing(spectrum_layout());
    a.open_look();
    a.select_look_page(4);
    a.paint();
    let spacing = |a: &App| {
        let f = a.look_form.as_ref().unwrap();
        let index = |id| f.rows().iter().position(|r| r.id() == Some(id)).unwrap();
        let low = f.control_rect(index(crate::look::ID_VIS_LOW)).y;
        let high = f.control_rect(index(crate::look::ID_VIS_HIGH)).y;
        let floor = f.control_rect(index(crate::look::ID_VIS_FLOOR)).y;
        (high - low, floor - high)
    };
    let normal = spacing(&a);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    for (id, text) in [
        (crate::look::ID_VIS_LOW, "18000"),
        (crate::look::ID_VIS_HIGH, "20000"),
    ] {
        assert!(a.look_form.as_mut().unwrap().focus_row(id));
        a.key_down(0x41, ctrl);
        for ch in text.chars() {
            a.char_in(ch);
        }
    }
    let saved = crate::look::Look::parse(&host::look_get());
    assert_eq!((saved.vis.lo_hz, saved.vis.hi_hz), (18000.0, 20000.0));
    assert_eq!(
        (a.vis.settings.lo_hz, a.vis.settings.hi_hz),
        (18000.0, 20000.0)
    );
    a.paint();
    assert_eq!(spacing(&a), normal, "the stale low status was cleared");
}

#[test]
fn loading_a_look_clears_range_error_and_clamp_status() {
    for draft in ["bad", "-100"] {
        let mut a = playing(spectrum_layout());
        a.open_look();
        a.select_look_page(4);
        a.paint();
        let id = crate::look::ID_VIS_LOW;
        a.look_form.as_mut().unwrap().focus_row(id);
        a.paint();
        let spacing = |a: &App| {
            let f = a.look_form.as_ref().unwrap();
            let index = |id| f.rows().iter().position(|r| r.id() == Some(id)).unwrap();
            f.control_rect(index(crate::look::ID_VIS_HIGH)).y - f.control_rect(index(id)).y
        };
        let normal = spacing(&a);
        a.key_down(
            0x41,
            Mods {
                ctrl: true,
                ..Mods::NONE
            },
        );
        for ch in draft.chars() {
            a.char_in(ch);
        }
        a.paint();
        assert!(spacing(&a) > normal, "the status is visible for {draft}");
        assert!(a.open_look_file(&crate::look::Look::default().to_text()));
        a.paint();
        assert_eq!(spacing(&a), normal, "the status was cleared for {draft}");
    }
}

#[test]
fn clamp_warning_waits_for_the_other_endpoint_to_be_valid() {
    let mut a = playing(spectrum_layout());
    a.open_look();
    a.select_look_page(4);
    a.paint();
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    a.look_form
        .as_mut()
        .unwrap()
        .focus_row(crate::look::ID_VIS_HIGH);
    a.key_down(0x41, ctrl);
    a.key_down(0x08, Mods::NONE);
    a.look_form
        .as_mut()
        .unwrap()
        .focus_row(crate::look::ID_VIS_LOW);
    a.key_down(0x41, ctrl);
    for ch in "-25".chars() {
        a.char_in(ch);
    }
    a.paint();
    let drawn = a.bitmap().pixels.clone();
    a.look_form.as_mut().unwrap().set_status(
        crate::look::ID_VIS_LOW,
        Some((
            "Will clamp to 10 when the range is valid.".into(),
            mdshared_ui::menu::ChipTone::Warning,
        )),
    );
    a.dirty = true;
    a.paint();
    assert!(
        a.bitmap().pixels == drawn,
        "the displayed warning must describe the pending clamp"
    );
}

#[test]
fn the_form_rejects_frequency_and_db_spans_too_small_to_render() {
    let mut a = playing(spectrum_layout());
    a.open_look();
    a.select_look_page(4);
    a.paint();
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    for (id, text) in [
        (crate::look::ID_VIS_LOW, "1000"),
        (crate::look::ID_VIS_HIGH, "1000.01"),
        (crate::look::ID_VIS_FLOOR, "-1e-40"),
        (crate::look::ID_VIS_CEILING, "0"),
    ] {
        a.look_form.as_mut().unwrap().focus_row(id);
        a.key_down(0x41, ctrl);
        for ch in text.chars() {
            a.char_in(ch);
        }
    }
    let saved = crate::look::Look::parse(&host::look_get()).vis;
    assert_eq!((saved.lo_hz, saved.hi_hz), (1000.0, 16000.0));
    assert_eq!((saved.floor_db, saved.top_db), (-72.0, -12.0));
}

#[test]
fn the_form_accepts_the_one_percent_frequency_boundary() {
    let mut a = playing(spectrum_layout());
    a.open_look();
    a.select_look_page(4);
    a.paint();
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    for (id, text) in [
        (crate::look::ID_VIS_LOW, "1000"),
        (crate::look::ID_VIS_HIGH, "1010"),
    ] {
        a.look_form.as_mut().unwrap().focus_row(id);
        a.key_down(0x41, ctrl);
        for ch in text.chars() {
            a.char_in(ch);
        }
    }
    let v = crate::look::Look::parse(&host::look_get()).vis;
    assert_eq!((v.lo_hz, v.hi_hz), (1000.0, 1010.0));
    a.look_form
        .as_mut()
        .unwrap()
        .focus_row(crate::look::ID_VIS_HIGH);
    a.key_down(0x41, ctrl);
    for ch in "1009.999".chars() {
        a.char_in(ch);
    }
    let v = crate::look::Look::parse(&host::look_get()).vis;
    assert_eq!((v.lo_hz, v.hi_hz), (1000.0, 1010.0));
}

#[test]
fn form_rejects_ranges_that_fail_after_storage_rounding() {
    let mut a = playing(spectrum_layout());
    a.open_look();
    a.select_look_page(4);
    a.paint();
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    for (id, text) in [
        (crate::look::ID_VIS_LOW, "1000.002"),
        (crate::look::ID_VIS_HIGH, "1010.00202"),
        (crate::look::ID_VIS_CEILING, "-63.000003"),
        (crate::look::ID_VIS_FLOOR, "-64.000003"),
    ] {
        a.look_form.as_mut().unwrap().focus_row(id);
        a.key_down(0x41, ctrl);
        for ch in text.chars() {
            a.char_in(ch);
        }
    }
    let saved = crate::look::Look::parse(&host::look_get()).vis;
    assert_eq!(saved, a.look.vis);
    assert_ne!(saved.hi_hz, "1010.00202".parse::<f32>().unwrap());
    assert_ne!(saved.floor_db, -64.000003_f32);
}

#[test]
fn decimal_minimum_spans_are_accepted_by_the_form() {
    let mut a = playing(spectrum_layout());
    a.open_look();
    a.select_look_page(4);
    a.paint();
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    for (id, text) in [
        (crate::look::ID_VIS_LOW, "30"),
        (crate::look::ID_VIS_HIGH, "30.3"),
        (crate::look::ID_VIS_CEILING, "-0.3"),
        (crate::look::ID_VIS_FLOOR, "-1.3"),
    ] {
        a.look_form.as_mut().unwrap().focus_row(id);
        a.key_down(0x41, ctrl);
        for ch in text.chars() {
            a.char_in(ch);
        }
    }
    let saved = crate::look::Look::parse(&host::look_get()).vis;
    assert_eq!((saved.lo_hz, saved.hi_hz), (30.0, 30.3));
    assert_eq!((saved.floor_db, saved.top_db), (-1.3, -0.3));
}

#[test]
fn frequency_change_discards_spectrogram_history_and_pending_columns() {
    let mut a = playing(spectrum_layout());
    a.look.vis.mode = crate::spectrum::settings::Mode::Spectrogram;
    a.apply_vis_look();
    a.vis.picture.resize(8, 8);
    a.vis.picture.add(&[100; 8], 8, &a.vis.settings, &a.skin);
    a.vis.columns.extend_from_slice(&[120; 8]);
    assert_eq!(a.vis.picture.filled(), 1);
    a.look.vis.lo_hz = 100.0;
    a.apply_vis_look();
    assert_eq!(a.vis.picture.filled(), 0);
    assert!(a.vis.columns.is_empty());
    assert_eq!(a.vis.picture.size(), (0, 0));
}

#[test]
fn spectrogram_recolours_on_range_change_without_a_new_frame() {
    let mut a = playing(spectrum_layout());
    a.look.vis.mode = crate::spectrum::settings::Mode::Spectrogram;
    a.apply_vis_look();
    a.vis.picture.resize(8, 8);
    a.vis.picture.add(&[160; 8], 8, &a.vis.settings, &a.skin);
    let before = a.vis.picture.image.as_ref().unwrap().pixels.clone();
    a.look.vis.spec_top_db = -60.0;
    a.apply_vis_look();
    assert_ne!(a.vis.picture.image.as_ref().unwrap().pixels, before);
}

#[test]
fn idle_spectrogram_recolours_after_a_theme_only_change() {
    let mut a = playing(spectrum_layout());
    a.look.vis.mode = crate::spectrum::settings::Mode::Spectrogram;
    a.apply_vis_look();
    a.vis.picture.resize(8, 8);
    a.vis.picture.add(&[160; 8], 8, &a.vis.settings, &a.skin);
    let before = a.vis.picture.image.as_ref().unwrap().pixels.clone();
    fake::play(10.0, 180.0, true);
    a.refresh();
    a.look.base.scheme = mdshared_ui::appearance::Scheme::Light;
    a.apply_look();
    assert_ne!(a.vis.picture.image.as_ref().unwrap().pixels, before);
}

#[test]
fn a_frame_within_half_a_period_of_the_step_is_the_step() {
    // The window runs a clock frame due within half a period (D-043): the spectrum takes it, or
    // the frame would change nothing and the next step wait for a timer. Its steps come at the
    // display's period since D-148 (16 ms at any rate before).
    let mut a = playing(spectrum_layout());
    frame(&mut a, 0);
    a.paint();
    calls();
    frame(&mut a, 9);
    assert_eq!(calls(), ["vis_read"], "7.7 ms early at 60 Hz: the step");
    a.paint();
    calls();
    a.set_frame_period(std::time::Duration::from_secs_f64(1.0 / 144.0));
    frame(&mut a, 3);
    assert!(
        calls().is_empty(),
        "at 144 Hz 3.9 ms early is more than half a period"
    );
    frame(&mut a, 1);
    assert_eq!(calls(), ["vis_read"]);
}

#[test]
fn paused_it_reads_nothing_and_settles_then_lets_the_stream_go() {
    let mut a = playing(spectrum_layout());
    frame(&mut a, 0);
    a.paint();
    fake::play(10.0, 180.0, true);
    a.refresh();
    a.paint();
    calls();
    let mut n = 0;
    while a.next_frame().is_some() {
        frame(&mut a, spectrum::FRAME_MS);
        a.paint();
        n += 1;
        assert!(n < 200, "it settles");
    }
    let c = calls();
    assert!(!c.contains(&"vis_read".to_string()), "{c:?}");
    assert_eq!(c, ["vis_close"], "let go once, when it came to rest");
    let lv = &a.vis.levels;
    assert!(
        lv.bars
            .iter()
            .chain(&lv.caps)
            .chain(&lv.meters)
            .chain(&lv.meter_caps)
            .all(|v| *v == 0.0)
    );
}

#[test]
fn the_stream_goes_when_the_pane_stops_showing_and_layout_editing_stops_it() {
    let mut a = playing(spectrum_layout());
    frame(&mut a, 0);
    a.paint();
    calls();
    // Another tab chosen: no more frames, the stream let go.
    a.set_layout(Layout::default_layout());
    a.paint();
    assert_eq!(calls(), ["vis_close"]);
    assert_eq!(a.vis_next(), None);
    assert_eq!(a.next_frame(), a.seek_due, "only the seek bar's own steps");
    // Back, then Layout Editing Mode: the same.
    a.set_layout(spectrum_layout());
    a.paint();
    frame(&mut a, 0);
    a.paint();
    calls();
    a.enter_edit();
    a.paint();
    assert_eq!(calls(), ["vis_close"]);
    assert_eq!(a.vis_next(), None);
    assert_eq!(a.next_frame(), a.seek_due, "only the seek bar's own steps");
}

#[test]
fn a_frame_of_the_spectrum_alone_paints_its_pane_and_nothing_else() {
    let mut a = playing(spectrum_layout());
    let r = a.vis_rect().expect("shown");
    frame(&mut a, 0);
    assert!(!a.dirty, "only its pane is asked for");
    let px = |a: &App, x: f32, y: f32| {
        let i = (y as usize * a.bmp.width as usize + x as usize) * 4;
        a.bmp.pixels[i..i + 4].to_vec()
    };
    // A mark outside the pane: a whole paint would draw over it.
    let (ox, oy) = (5.0, r.y + 5.0);
    let marked = [1, 2, 3, 255];
    let i = (oy as usize * a.bmp.width as usize + ox as usize) * 4;
    a.bmp.pixels[i..i + 4].copy_from_slice(&marked);
    let inside_before = a.bmp.pixels.clone();
    let (x0, y0) = (r.x.floor() as i32, r.y.floor() as i32);
    let (x1, y1) = (r.right().ceil() as i32, r.bottom().ceil() as i32);
    // What changed in it, no more (D-145): within the pane, not the whole of it.
    let [dx, dy, dw, dh] = a.vis_dirty_px().expect("a frame of the pane alone");
    assert!(dx >= x0 && dy >= y0 && dx + dw <= x1 && dy + dh <= y1);
    assert!(dw * dh < (x1 - x0) * (y1 - y0), "less than the pane");
    a.paint();
    assert_eq!(px(&a, ox, oy), marked, "outside the pane: untouched");
    assert_ne!(a.bmp.pixels, inside_before, "the bars were drawn");
    assert!(a.next_frame().is_some(), "and the next one asked for");

    // With a menu open away from the pane the frame is still the pane's (D-263).
    let l = a.geom();
    a.mouse_down(l.menu.cx() as i32, l.menu.cy() as i32);
    a.mouse_up(l.menu.cx() as i32, l.menu.cy() as i32);
    a.paint();
    let r = a.vis_rect().expect("still shown");
    let menu = a.popup_cuts();
    assert!(!menu.is_empty(), "the menu is open");
    let over = menu.iter().any(|c| c.bottom() > r.y && c.right() > r.x);
    assert!(!over, "and hangs clear of the pane");
    frame(&mut a, spectrum::FRAME_MS);
    assert!(!a.dirty, "a popup elsewhere: only the pane is asked for");
    assert!(a.vis_dirty_px().is_some());
    // One over it is drawn over it again, and not the window.
    a.moving.drawn = None;
    assert!(a.covered(r), "a popup with no place yet may be anywhere");
    assert_eq!(a.vis_dirty_px(), None);
}

#[test]
fn the_pane_sent_alone_is_in_device_pixels() {
    fake::reset();
    fake::play(10.0, 180.0, false);
    loud();
    let mut a = App::new(1.5, 1650, 1050);
    a.set_layout(spectrum_layout());
    a.refresh();
    a.paint();
    frame(&mut a, 0);
    let r = a.vis_rect().unwrap();
    let [x, y, w, h] = a.vis_dirty_px().expect("its pane alone");
    // Within the pane's device pixels, whole ones (D-145: what changed, not the whole pane).
    assert!(x >= (r.x * 1.5).floor() as i32 && y >= (r.y * 1.5).floor() as i32);
    assert!(x + w <= (r.right() * 1.5).ceil() as i32 && y + h <= (r.bottom() * 1.5).ceil() as i32);
    assert!(w > 0 && h > 0);
}

#[test]
fn stopped_with_nothing_up_it_asks_for_nothing() {
    let mut a = playing(spectrum_layout());
    fake::with(|h| h.state = 0);
    a.refresh();
    a.paint();
    assert_eq!(a.next_frame(), None);
    assert!(calls().is_empty(), "never read, never opened");
}

/// A window system that shows the backdrop.
struct Shows;

impl mdshared_ui::frost::System for Shows {
    fn available(&mut self) -> bool {
        true
    }
    fn set(&mut self, _: mdshared_app::backdrop::Backdrop) -> bool {
        true
    }
}

/// An app over the spectrum's layout in `depth` and `scheme` at `scale`, playing, focused with the
/// backdrop showing if `frosted` (the look's Acrylic), its first frame stepped and painted whole.
fn styled(depth: Depth, scheme: mdshared_ui::appearance::Scheme, scale: f32, frosted: bool) -> App {
    fake::reset();
    fake::play(10.0, 180.0, false);
    loud();
    let mut a = App::new(scale, (1100.0 * scale) as u32, (700.0 * scale) as u32);
    a.look.depth = depth;
    a.look.base.scheme = scheme;
    a.apply_look();
    a.set_layout(spectrum_layout());
    a.refresh();
    a.paint();
    if frosted {
        a.set_focused(true);
        a.sync_frost(&mut Shows);
        a.paint();
        assert!(a.frosted().is_some(), "the backdrop shows");
    }
    frame(&mut a, 0);
    a.dirty = true;
    a.paint();
    a
}

#[test]
fn a_frame_of_the_pane_alone_is_the_same_picture_as_the_whole_window_painted() {
    use mdshared_ui::appearance::Scheme;
    for depth in [Depth::Tones, Depth::TonesShadows, Depth::Cards] {
        for scheme in [Scheme::Dark, Scheme::Light] {
            for (scale, frosted) in [(1.0, false), (1.5, false), (1.0, true), (1.5, true)] {
                let mut a = styled(depth, scheme, scale, frosted);
                frame(&mut a, spectrum::FRAME_MS);
                assert!(
                    a.vis_dirty_px().is_some(),
                    "{depth:?}: a frame of the pane alone"
                );
                a.paint();
                let alone = a.bmp.pixels.clone();
                a.dirty = true;
                a.paint();
                // Alpha too: it carries the backdrop's marks.
                let differ = alone
                    .chunks(4)
                    .zip(a.bmp.pixels.chunks(4))
                    .filter(|(x, y)| x != y)
                    .count();
                assert_eq!(
                    differ, 0,
                    "{depth:?} {scheme:?} at {scale}, frosted {frosted}: pixels differ"
                );
            }
        }
    }
}

/// Puts the app in a state.
type Setup = fn(&mut App);

#[test]
fn anything_else_moving_or_over_the_pane_makes_the_frame_the_whole_windows() {
    let cases: [(&str, Setup); 4] = [
        ("an animation", |a| a.moving.anim_busy = true),
        ("a divider under the pointer", |a| {
            let area = a.main_rect();
            a.hover_split = a.lay.solve(area).splitters().into_iter().next();
            assert!(a.hover_split.is_some());
        }),
        ("a playlist's name edited", |a| {
            fake::fake_playlists(2);
            a.event(crate::host::EV_PLAYLISTS, 0.0);
            a.refresh();
            a.start_rename(0, true);
            assert!(a.rename.is_some());
        }),
        ("the Look dialog", |a| {
            a.open_look();
            assert!(a.modal_form_open());
        }),
    ];
    for (what, set) in cases {
        let mut a = playing(spectrum_layout());
        frame(&mut a, 0);
        a.paint();
        // Come between a frame and its paint: the paint is the window's.
        frame(&mut a, spectrum::FRAME_MS);
        set(&mut a);
        a.dirty = false;
        assert_eq!(a.vis_dirty_px(), None, "{what}");
        // And at the next frame (a paint asks the animator again, so the state is set again).
        a.paint();
        set(&mut a);
        a.dirty = false;
        frame(&mut a, spectrum::FRAME_MS);
        assert!(a.dirty || a.moving.step, "{what}: not the pane alone");
        assert_eq!(a.vis_dirty_px(), None, "{what}");
        if what != "a divider under the pointer" {
            assert!(a.dirty, "{what}: the whole window is painted");
        }
    }
}

/// What the window shows: the parts sent, laid over each other as they come (D-263).
struct Screen(Vec<u8>);

impl Screen {
    fn send(&mut self, a: &mut App) -> usize {
        let parts = a.changed_px();
        let w = a.bmp.width as usize;
        self.0.resize(a.bmp.pixels.len(), 0);
        for [x, y, pw, ph] in &parts {
            for r in *y as usize..(y + ph) as usize {
                let at = (r * w + *x as usize) * 4..(r * w + (x + pw) as usize) * 4;
                self.0[at.clone()].copy_from_slice(&a.bmp.pixels[at]);
            }
        }
        parts.iter().map(|p| (p[2] * p[3]) as usize).sum()
    }
}

#[test]
fn frames_of_the_moving_parts_alone_add_up_to_the_whole_window_painted() {
    use crate::spectrum::settings::Mode;
    use mdshared_ui::appearance::Scheme;
    fn press(a: &mut App, r: Rect) {
        let (x, y) = (r.cx() as i32, r.cy() as i32);
        a.mouse_move(x, y, false);
        a.mouse_down(x, y);
        a.mouse_up(x, y);
    }
    let acts: [(&str, Setup); 7] = [
        ("nothing", |_| {}),
        ("a button under the pointer", |a| {
            let b = a.geom().buttons[1];
            a.mouse_move(b.cx() as i32, b.cy() as i32, false);
        }),
        ("another one", |a| {
            let b = a.geom().buttons[3];
            a.mouse_move(b.cx() as i32, b.cy() as i32, false);
        }),
        ("the playlist under it", |a| {
            let r = a.playlist_rect().expect("a playlist");
            a.mouse_move(r.cx() as i32, r.cy() as i32, false);
        }),
        ("a menu opened", |a| {
            let r = a.geom().order;
            press(a, r);
        }),
        ("closed", |a| {
            a.key_down(0x1B, Mods::default());
        }),
        ("a divider under it", |a| {
            let area = a.main_rect();
            let s = a.lay.solve(area).splitters().into_iter().next();
            let r = s.expect("a divider").rect;
            a.mouse_move(r.cx() as i32, r.cy() as i32, false);
        }),
    ];
    let mut steps = 0;
    // A whole paint has the seek bar and its times on by up to their next step (D-043): on a track
    // this long the bar stands still and the times alone are left out, on a short one its row.
    const STILL: f64 = 1.0e7;
    for (depth, frosted, mode, every, length) in [
        (Depth::Tones, false, Mode::Bars, 1, STILL),
        (Depth::Tones, false, Mode::Bars, 1, 180.0),
        (Depth::TonesShadows, false, Mode::Spectrogram, 4, STILL),
        (Depth::Cards, true, Mode::Bars, 1, STILL),
        (Depth::Cards, true, Mode::Bars, 1, 180.0),
        (Depth::Cards, true, Mode::Spectrogram, 4, STILL),
    ] {
        let mut a = styled(depth, Scheme::Dark, 1.25, frosted);
        fake::play(10.0, length, false);
        a.refresh();
        a.moving.in_tests = true;
        a.apply_look();
        a.look.vis.mode = mode;
        a.apply_vis_look();
        a.set_frame_period(std::time::Duration::from_secs_f64(1.0 / 144.0));
        a.paint();
        let mut screen = Screen(Vec::new());
        screen.send(&mut a);
        for (what, act) in &acts {
            act(&mut a);
            for n in 0..60 {
                if n > 0 {
                    frame(&mut a, 7);
                }
                let step = !a.dirty && a.moving.step;
                steps += usize::from(step);
                a.paint_if_needed();
                screen.send(&mut a);
                let at = format!("{depth:?} {mode:?} frosted {frosted}, {what}, frame {n}, {step}");
                assert!(
                    screen.0 == a.bmp.pixels,
                    "{at}: not all that changed was sent"
                );
                if n % every == 0 {
                    let areas = (a.frost.areas.clone(), a.frost_panes.clone());
                    a.dirty = true;
                    a.paint();
                    assert!(
                        areas == (a.frost.areas.clone(), a.frost_panes.clone()),
                        "{at}"
                    );
                    let w = a.bmp.width as usize;
                    let lay = a.geom();
                    let ahead = if length == STILL {
                        vec![lay.time_l, lay.time_r]
                    } else {
                        vec![a.seek_row().expect("the seek row")]
                    };
                    let differ: Vec<_> = (0..screen.0.len() / 4)
                        .filter(|i| screen.0[i * 4..i * 4 + 4] != a.bmp.pixels[i * 4..i * 4 + 4])
                        .map(|i| (i % w, i / w))
                        .filter(|(x, y)| {
                            let (x, y) = (*x as f32 / 1.25, *y as f32 / 1.25);
                            !ahead.iter().any(|r| r.inset(-1.0).contains(x, y))
                        })
                        .collect();
                    assert!(
                        differ.is_empty(),
                        "{at}: {} pixels differ, x {:?} to {:?}, y {:?} to {:?}",
                        differ.len(),
                        differ.iter().map(|p| p.0).min(),
                        differ.iter().map(|p| p.0).max(),
                        differ.first(),
                        differ.last()
                    );
                    screen.send(&mut a);
                }
            }
        }
    }
    assert!(steps > 100, "the frames were of the parts alone: {steps}");
}

#[test]
fn the_seek_bar_and_the_visualizer_under_it_are_both_sent_when_they_step_together() {
    use crate::spectrum::settings::Mode;
    let under = format!(
        "(mdplay-layout 1 (split v 0.4 100 0.6 200 (slot {}) (slot playlist)))",
        spectrum::ELEMENT
    );
    for mode in [Mode::Bars, Mode::Spectrogram] {
        for scale in [1.0_f32, 1.25, 1.5] {
            let mut a = styled(
                Depth::Tones,
                mdshared_ui::appearance::Scheme::Dark,
                scale,
                false,
            );
            a.set_layout(Layout::parse(&under).expect("the layout reads"));
            a.look.vis.mode = mode;
            a.apply_vis_look();
            a.set_frame_period(std::time::Duration::from_secs_f64(1.0 / 144.0));
            a.paint();
            let mut screen = Screen(Vec::new());
            screen.send(&mut a);
            let mut both = 0;
            for n in 0..400 {
                frame(&mut a, 7);
                both += usize::from(a.vis_alone() && a.seek_alone());
                a.paint_if_needed();
                screen.send(&mut a);
                assert!(screen.0 == a.bmp.pixels, "{mode:?} at {scale}, frame {n}");
            }
            assert!(both > 0, "{mode:?} at {scale}: never in one frame");
        }
    }
}

#[test]
fn the_loudness_columns_figures_leave_nothing_behind_as_they_change() {
    use crate::spectrum::settings::Column;
    for scale in [1.0_f32, 1.5] {
        let mut a = styled(
            Depth::Tones,
            mdshared_ui::appearance::Scheme::Dark,
            scale,
            false,
        );
        a.look.vis.column = Column::Loudness;
        a.apply_vis_look();
        a.paint();
        let pane = a.vis_rect().expect("the pane shows");
        let mut alone = 0;
        for n in 0..240_u32 {
            // Another level each time the figures are read: every digit comes and goes.
            if n % 7 == 0 {
                let v = [0.9, 0.02, 0.4, 0.004, 0.7, 0.1, 0.25][(n / 7) as usize % 7];
                fake::with(|h| h.vis = Some(fake::FakeVis::noise(v, v * 0.7)));
            }
            frame(&mut a, 16);
            alone += usize::from(a.vis_alone());
            a.paint_if_needed();
            if n % 3 != 0 {
                continue;
            }
            let part = a.bmp.pixels.clone();
            a.dirty = true;
            a.paint();
            let w = a.bmp.width as usize;
            let left: Vec<_> = (0..part.len() / 4)
                .filter(|i| part[i * 4..i * 4 + 4] != a.bmp.pixels[i * 4..i * 4 + 4])
                .map(|i| (i % w, i / w))
                .filter(|(x, y)| pane.contains(*x as f32 / scale, *y as f32 / scale))
                .collect();
            assert!(left.is_empty(), "at {scale}, frame {n}: {left:?}");
        }
        assert!(alone > 100, "the pane alone was painted {alone} times");
    }
}

#[test]
fn a_frame_while_an_animation_runs_paints_the_window_whether_or_not_the_spectrum_shows() {
    // The default layout: the spectrum is a tab behind, so only the animation asks for frames.
    let mut a = playing(Layout::default_layout());
    a.moving.anim_busy = true;
    a.dirty = false;
    frame(&mut a, 16);
    assert!(a.dirty, "the animation's next frame is drawn");
}

#[test]
fn a_tone_read_from_the_audio_heard_lights_its_own_bar_most() {
    let mut a = playing(spectrum_layout());
    fake::with(|h| h.vis = Some(fake::FakeVis::tone(1000.0, -18.0)));
    for _ in 0..12 {
        frame(&mut a, spectrum::FRAME_MS);
    }
    let lv = &a.vis.levels;
    let at = (spectrum::freq_pos(1000.0) * spectrum::BANDS as f32) as usize;
    let top = (0..lv.count)
        .max_by(|x, y| lv.bars[*x].total_cmp(&lv.bars[*y]))
        .unwrap();
    assert_eq!(top, at, "{:?}", &lv.bars[..lv.count]);
    assert!(
        lv.bars[at] > 0.8,
        "-18 dBFS is 0.9 of the way: {}",
        lv.bars[at]
    );
}

#[test]
fn every_read_hands_the_audio_on_in_order_and_a_gap_or_a_seek_says_so() {
    let mut a = playing(spectrum_layout());
    frame(&mut a, 0);
    let first = a.vis.out.analyses;
    assert!(first > 0, "a fifth of a second came first: analyses made");
    frame(&mut a, spectrum::FRAME_MS);
    assert!(a.vis.out.analyses > first, "the next read follows on");
    assert!(!a.vis.out.meter.partial);
    fake::with(|h| h.vis.as_mut().unwrap().epoch = 2);
    frame(&mut a, spectrum::FRAME_MS);
    assert!(
        a.vis.out.meter.partial,
        "a seek: the track's figures are partial"
    );
    fake::with(|h| {
        let v = h.vis.as_mut().unwrap();
        v.track = 2;
        v.started = false;
    });
    frame(&mut a, spectrum::FRAME_MS);
    assert!(!a.vis.out.meter.partial, "a new track starts again");
    fake::with(|h| h.vis.as_mut().unwrap().gap = true);
    frame(&mut a, spectrum::FRAME_MS);
    assert!(a.vis.out.meter.partial, "a gap");
}

#[test]
fn the_loudness_column_shows_the_measured_figures_ten_times_a_second_and_its_bars_m_and_s() {
    let mut a = playing(spectrum_layout());
    fake::with(|h| h.vis = Some(fake::FakeVis::tone(1000.0, -20.0)));
    let mut changes = 0;
    let mut last = a.vis.readout.clone();
    // 3.5 s of 16 ms frames.
    for _ in 0..220 {
        frame(&mut a, spectrum::FRAME_MS);
        a.paint();
        if a.vis.readout != last {
            changes += 1;
            last = a.vis.readout.clone();
        }
    }
    assert!(changes <= 36, "at most ten refreshes a second: {changes}");
    let m = a.vis.readout.momentary.expect("M");
    assert!(
        (m + 20.0).abs() < 0.2,
        "a -20 dBFS stereo sine reads -20 LUFS: {m}"
    );
    assert!(a.vis.readout.short_term.is_some(), "3 s measured");
    // The column's bars are M and S on -46 to -6 LUFS: -20 is 0.65 of the way.
    let lv = &a.vis.levels;
    assert!((lv.meters[0] - 0.65).abs() < 0.02, "{:?}", lv.meters);
}

#[test]
fn before_dsp_without_the_tap_reads_after_dsp_and_says_so() {
    let mut a = playing(spectrum_layout());
    a.vis.settings.source = crate::host::VisSource::BeforeDsp;
    frame(&mut a, 0);
    a.paint();
    assert!(!a.vis.source.tap);
    assert!(a.vis.note().is_some_and(|n| n.starts_with("After DSP")));
    // With the tap first in the chain, it reads before the DSP chain and says nothing.
    fake::with(|h| h.vis.as_mut().unwrap().tap_live = true);
    frame(&mut a, spectrum::FRAME_MS);
    assert!(a.vis.source.tap);
    assert_eq!(a.vis.note(), None);
    // After DSP chosen: nothing to say either way.
    a.vis.settings.source = crate::host::VisSource::AfterDsp;
    fake::with(|h| h.vis.as_mut().unwrap().tap_live = false);
    frame(&mut a, spectrum::FRAME_MS);
    assert_eq!(a.vis.note(), None);
}

#[test]
fn brief_tap_fallback_is_quiet_and_a_sustained_fallback_gets_a_note() {
    let mut a = playing(spectrum_layout());
    a.vis.settings.source = crate::host::VisSource::BeforeDsp;
    fake::with(|h| h.vis.as_mut().unwrap().tap_first = true);
    frame(&mut a, 0);
    assert!(!a.vis.source.tap);
    assert_eq!(a.vis.note(), None);
    frame(&mut a, 449);
    assert_eq!(a.vis.note(), None);
    fake::with(|h| h.vis.as_mut().unwrap().tap_live = true);
    frame(&mut a, 20);
    assert_eq!(a.vis.note(), None);
    fake::with(|h| h.vis.as_mut().unwrap().tap_live = false);
    frame(&mut a, 20);
    assert_eq!(a.vis.note(), None);
    frame(&mut a, 450);
    assert_eq!(
        a.vis.note(),
        Some(
            "Using after-DSP audio. mdplay tap is first in the DSP chain, but its audio is currently unavailable."
        )
    );
    // Pausing or hiding starts a fresh delay even if the tap still cannot deliver.
    a.vis_rest();
    assert_eq!(a.vis.note(), None);
    frame(&mut a, 1000);
    assert_eq!(a.vis.note(), None);
}

#[test]
fn a_tap_late_in_the_chain_warns_about_gapless_playback_immediately() {
    let mut a = playing(spectrum_layout());
    a.vis.settings.source = crate::host::VisSource::BeforeDsp;
    fake::with(|h| h.vis.as_mut().unwrap().tap_late = true);
    frame(&mut a, 0);
    let note = a.vis.note().expect("the tap placement note");
    assert!(note.contains("DSPs ahead of it can be flushed"));
    assert!(note.contains("gapless playback"));
}

#[test]
fn one_bar_moving_repaints_its_own_column_between_its_old_and_new_top() {
    use crate::spectrum::Levels;
    use crate::spectrum::settings::VisSettings;
    use crate::spectrum::view::{self, geom};
    let s = VisSettings::default();
    let r = Rect::new(100.0, 400.0, 800.0, 200.0);
    let g = geom(r, 48, s.column).unwrap();
    let before = Levels::default();
    let mut after = before.clone();
    after.bars[10] = 0.5;
    after.caps[10] = 0.5;
    let c = view::changed(r, &s, &before, &after, false).expect("a change");
    let bw = g.plot.w / 48.0;
    assert!(
        (c.x - (g.plot.x + 10.0 * bw + 1.0).round()).abs() < 1e-3
            && (c.right() - (g.plot.x + 11.0 * bw - 1.0).round()).abs() < 1e-3,
        "{c:?}"
    );
    assert!(
        c.y >= g.base - 0.5 * g.span - 4.0 && c.bottom() <= g.base + 0.01,
        "{c:?}"
    );
    assert_eq!(
        view::changed(r, &s, &before, &before, false),
        None,
        "nothing moved"
    );
    // The loudness figures refreshed: the column too.
    let col = view::changed(r, &s, &before, &before, true).expect("the column");
    // A cap at full level stands 2 px above the column's area.
    assert!(col.y <= g.col.y - 2.0 && col.y >= r.y, "{col:?}");
    // And a figure's smoothed edge falls 1 px beside it.
    assert_eq!(
        (col.x, col.w, col.bottom()),
        (g.col.x - 1.0, g.col.w + 2.0, g.col.bottom())
    );
}

#[test]
fn a_frame_is_aimed_just_before_the_blank_nearest_its_time() {
    use super::vis::{GRID_LEAD, on_grid};
    use std::time::{Duration, Instant};
    let anchor = Instant::now();
    let p = Duration::from_micros(6944);
    let grid = Some((anchor, p));
    for due_us in [0u64, 3000, 6944, 10_000, 20_000, 1_000_000] {
        let due = anchor + Duration::from_micros(due_us);
        let at = on_grid(due, grid, GRID_LEAD);
        // On the grid, a lead before a blank.
        let k = (at + GRID_LEAD).duration_since(anchor).as_secs_f64() / p.as_secs_f64();
        assert!((k - k.round()).abs() < 1e-3, "{due_us}: {k}");
        // No earlier than half a period before the time asked for, no later than a period after.
        assert!(at + p / 2 >= due && at <= due + p, "{due_us}");
    }
    assert_eq!(
        on_grid(anchor, None, GRID_LEAD),
        anchor,
        "no grid: the time itself"
    );
}

#[test]
fn the_frame_rate_is_the_displays_unless_capped() {
    use super::vis::capped_period;
    use crate::spectrum::settings::RateCap;
    use std::time::Duration;
    let p144 = Duration::from_micros(6944);
    assert_eq!(capped_period(p144, RateCap::Display), p144);
    assert_eq!(capped_period(p144, RateCap::Half), p144 * 2);
    assert_eq!(
        capped_period(p144, RateCap::Sixty),
        Duration::from_micros(16_667)
    );
    let p50 = Duration::from_millis(20);
    assert_eq!(
        capped_period(p50, RateCap::Sixty),
        p50,
        "never faster than the display"
    );
    // The pane's frames follow the cap.
    let mut a = playing(spectrum_layout());
    a.set_frame_period(p144);
    frame(&mut a, 0);
    let first = a.vis_next().unwrap();
    a.vis.settings.rate_cap = RateCap::Sixty;
    let capped = a.vis_next().unwrap();
    assert!(
        capped > first,
        "60 a second: later than the display's next blank"
    );
}

#[test]
fn every_choice_of_the_panes_menu_changes_its_setting_and_shows_checked() {
    use super::vismenu::{choose, nodes};
    use crate::ctxmenu::{Entry, Node};
    use crate::spectrum::settings::VisSettings;
    fn commands(n: &[Node], out: &mut Vec<(u32, bool)>) {
        for x in n {
            match &x.kind {
                Entry::Command(id) => out.push((*id, x.checked)),
                Entry::Sub(l) => commands(&l.nodes, out),
            }
        }
    }
    let s = VisSettings::default();
    let mut all = Vec::new();
    commands(&nodes(&s), &mut all);
    assert!(all.len() > 40, "{}", all.len());
    for (id, checked) in all {
        let next = choose(&s, id).expect("the menu's own id");
        let mut after = Vec::new();
        commands(&nodes(&next), &mut after);
        let now = after.iter().find(|(i, _)| *i == id).unwrap().1;
        // A choice shows checked; a check box turns over; choosing what is checked changes nothing.
        if checked && now {
            assert_eq!(next, s, "{id:#x}");
        } else {
            assert_ne!(next, s, "{id:#x}");
            assert_ne!(checked, now, "{id:#x}");
        }
    }
    assert_eq!(choose(&s, 1), None);
    assert_eq!(choose(&s, super::vismenu::BASE + 31), None);
}

#[test]
fn a_right_click_on_the_pane_opens_its_menu_and_a_choice_is_saved_in_the_look() {
    use crate::spectrum::settings::Mode;
    let mut a = playing(spectrum_layout());
    let r = a.vis_rect().unwrap();
    let (x, y) = (r.cx(), r.cy());
    a.right_down((x * a.scale) as i32, (y * a.scale) as i32);
    a.right_up((x * a.scale) as i32, (y * a.scale) as i32, false);
    assert!(a.ctx.is_some() && a.pane_menu, "the pane's menu");
    // View > Spectrogram.
    a.close_context();
    a.pane_command(super::vismenu::BASE + 1);
    assert_eq!(a.vis.settings.mode, Mode::Spectrogram);
    assert_eq!(a.look.vis.mode, Mode::Spectrogram);
    let saved = fake::with(|h| h.look.clone());
    assert!(saved.contains("vis-mode spectrogram"), "{saved}");
    // A look file without the key brings the default back.
    a.look = crate::look::Look::parse("mdplay-look 1\n");
    a.apply_vis_look();
    assert_eq!(a.vis.settings.mode, Mode::Bars);
}

#[test]
fn the_hover_readout_says_the_frequency_its_note_and_the_level() {
    use super::vismenu::note;
    assert_eq!(note(440.0), Some(("A4".to_string(), 0)));
    assert_eq!(note(261.63).map(|n| n.0), Some("C4".to_string()));
    assert_eq!(note(1000.0), Some(("B5".to_string(), 21)));
    assert_eq!(note(f32::NAN), None);
    let mut a = playing(spectrum_layout());
    fake::with(|h| h.vis = Some(fake::FakeVis::tone(1000.0, -18.0)));
    for _ in 0..10 {
        frame(&mut a, spectrum::FRAME_MS);
    }
    let r = a.vis_rect().unwrap();
    let s = &a.vis;
    let scene = crate::spectrum::view::Scene {
        levels: &s.levels,
        out: &s.out,
        readout: &s.readout,
        settings: &s.settings,
        spectrogram: Some(&s.picture),
        note: None,
        hover: None,
    };
    let g = crate::spectrum::view::geom(r, s.levels.count, s.settings.column).unwrap();
    let x = crate::spectrum::view::freq_x(&g, &s.settings, 1000.0);
    let t = crate::spectrum::view::hover_text(&g, &scene, x, g.plot.cy(), 1.0).unwrap();
    assert!(t.contains(" Hz") && t.contains("-18.0 dBFS"), "{t}");
    assert_eq!(
        crate::spectrum::view::hover_text(&g, &scene, g.plot.x - 5.0, g.plot.cy(), 1.0),
        None
    );
    // The pointer over the pane shows it; leaving takes it away.
    a.mouse_move((x * a.scale) as i32, (g.plot.cy() * a.scale) as i32, false);
    assert!(a.vis.hover.is_some());
    a.mouse_leave();
    assert!(a.vis.hover.is_none());
}

#[test]
fn bars_hover_reports_a_real_minus_130_db_signal() {
    let mut a = playing(spectrum_layout());
    a.vis.out.bands = vec![-130.0];
    a.vis.out.layout = vec![(900.0, 1100.0)];
    let s = &a.vis;
    let scene = crate::spectrum::view::Scene {
        levels: &s.levels,
        out: &s.out,
        readout: &s.readout,
        settings: &s.settings,
        spectrogram: Some(&s.picture),
        note: None,
        hover: None,
    };
    let g = crate::spectrum::view::geom(a.vis_rect().unwrap(), s.levels.count, s.settings.column)
        .unwrap();
    let text =
        crate::spectrum::view::hover_text(&g, &scene, g.plot.cx(), g.plot.cy(), 1.0).unwrap();
    assert!(text.contains("-130.0 dBFS"), "{text}");
}

#[test]
fn range_above_nyquist_shows_a_note_only_when_the_rate_is_known() {
    let mut a = playing(spectrum_layout());
    a.vis.settings.lo_hz = 23_000.0;
    a.vis.settings.hi_hz = 24_000.0;
    a.vis.out.rate = 0;
    assert_eq!(a.vis.note(), None);
    a.vis.out.rate = 44_100;
    assert!(a.vis.note().unwrap().contains("Nyquist"));
    a.vis.out.rate = 48_000;
    assert_eq!(a.vis.note(), None);
}

#[test]
fn nyquist_endpoint_is_included_in_the_available_range() {
    let mut a = playing(spectrum_layout());
    a.vis.settings.lo_hz = 22_050.0;
    a.vis.settings.hi_hz = 24_000.0;
    a.vis.out.rate = 44_100;
    assert_eq!(a.vis.note(), None);
    a.vis.settings.lo_hz = 22_051.0;
    assert!(a.vis.note().unwrap().contains("Nyquist"));
}

// ---- a tooltip beside the pane or over it (D-133) ----

fn meets(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

#[test]
fn the_seek_time_beside_the_spectrum_leaves_its_frames_its_own_and_is_not_drawn_over() {
    let mut a = playing(spectrum_layout());
    let r = a.vis_rect().expect("shown");
    let seek = a.geom().seek;
    a.mouse_move(seek.cx() as i32, seek.cy() as i32, false);
    a.paint();
    let t = a.tip_drawn.expect("the seek time shows");
    assert!(!meets(t, r), "beside the pane: {t:?} {r:?}");
    let bubble = |a: &App| {
        let w = a.bmp.width as usize;
        let mut v = Vec::new();
        for y in t.y as usize..t.bottom() as usize {
            v.extend_from_slice(
                &a.bmp.pixels[(y * w + t.x as usize) * 4..(y * w + t.right() as usize) * 4],
            );
        }
        v
    };
    let drawn = bubble(&a);
    frame(&mut a, spectrum::FRAME_MS);
    assert!(!a.dirty, "only the pane is asked for");
    assert!(
        a.vis_alone(),
        "a frame of the pane alone, not the whole window's"
    );
    assert!(a.vis_dirty_px().is_some());
    a.paint();
    assert_eq!(bubble(&a), drawn, "the bubble stays as drawn");
    assert_eq!(a.tip_drawn, Some(t));
}

#[test]
fn a_tip_drawn_or_fading_over_the_spectrum_makes_its_frames_the_whole_windows() {
    let mut a = playing(spectrum_layout());
    let r = a.vis_rect().expect("shown");
    frame(&mut a, spectrum::FRAME_MS);
    assert!(a.vis_alone());
    // A bubble over the pane, as one drawn there or still fading out leaves `tip_drawn`.
    a.tip_drawn = Some(Rect::new(r.x + 4.0, r.y + 4.0, 60.0, 24.0));
    assert!(!a.vis_alone(), "the pane's frame would draw over it");
    assert_eq!(a.vis_dirty_px(), None);
    // Beside it, the pane's own again.
    a.tip_drawn = Some(Rect::new(r.right() + 4.0, r.y, 60.0, 24.0));
    assert!(a.vis_alone());
}

#[test]
fn partial_visualizer_paint_uses_neutral_shadow_scale() {
    let mut a = playing(spectrum_layout());
    frame(&mut a, spectrum::FRAME_MS);
    assert!(a.vis_alone());
    let shadow = crate::theme::ShadowScale::borrow();
    shadow.set(0.0);
    a.paint_with_shadows(&shadow);
    assert_eq!(mdshared_ui::gfx::shadow_scale(), 1.0);
}

/// What a frame costs at the owner's window (2479x1271, Acrylic over the whole window): the
/// spectrum's pane alone against the whole window, each with its keying and its copy.
///
/// `cargo test --release frame_costs -- --ignored --nocapture --test-threads=1`
#[test]
#[ignore = "a timing benchmark; run it alone, in release"]
fn frame_costs_at_a_large_frosted_window() {
    use crate::spectrum::settings::Mode;
    use std::time::Instant;
    struct Yes;
    impl mdshared_ui::frost::System for Yes {
        fn available(&mut self) -> bool {
            true
        }
        fn set(&mut self, _: mdshared_app::backdrop::Backdrop) -> bool {
            true
        }
    }
    for mode in [Mode::Bars, Mode::Spectrogram] {
        let mut lay = playing(spectrum_layout()).lay.clone();
        if let Some(l) = Layout::parse(
            "(mdplay-layout 1 (split h 0.1984 150 0.8016 240 (split v 0.729 100 0.271 100 \
             (slot now-playing) (slot album-art)) (split v 0.82 120 0.18 60 (slot playlist) \
             (slot spectrum))))",
        ) {
            lay = l;
        }
        fake::with(|h| {
            h.pl = (1..=300)
                .map(|i| format!("{i}. Artist - Track {i}"))
                .collect();
            h.pl_selected = vec![false; 300];
        });
        let mut a = App::new(1.0, 2479, 1271);
        a.set_layout(lay);
        a.look.backdrop = mdshared_app::backdrop::Backdrop::Acrylic;
        a.look.reach = Reach::Window;
        a.look.pane_frost = 35;
        a.look.playlist_frost = 35;
        a.look.vis.mode = mode;
        a.apply_look();
        a.apply_vis_look();
        a.set_focused(true);
        a.sync_frost(&mut Yes);
        a.refresh();
        a.set_frame_period(std::time::Duration::from_secs_f64(1.0 / 144.0));
        loud();
        a.paint();
        for _ in 0..1500 {
            frame(&mut a, 7);
            a.paint_if_needed();
        }
        let sent = |a: &App, paint: [usize; 4]| {
            let mut n = 0u64;
            for s in a.frost_sends() {
                let c = (
                    s.0.max(paint[0]),
                    s.1.max(paint[1]),
                    s.2.min(paint[2]),
                    s.3.min(paint[3]),
                );
                if c.0 >= c.2 || c.1 >= c.3 {
                    continue;
                }
                let w = a.bitmap().width as usize;
                let mut buf: Vec<u32> = (c.1..c.3)
                    .flat_map(|y| {
                        a.bitmap().pixels[(y * w + c.0) * 4..(y * w + c.2) * 4]
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|p| u32::from_le_bytes(*p))
                    })
                    .collect();
                a.key_sent(c, &mut buf);
                n += buf.len() as u64;
            }
            n
        };
        let mut rows: [Vec<f64>; 7] = Default::default();
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
        for _ in 0..200 {
            let t = Instant::now();
            frame(&mut a, 7);
            rows[0].push(ms(t));
            let d = a.vis_dirty_px();
            let t = Instant::now();
            a.paint_if_needed();
            rows[1].push(ms(t));
            if let Some([x, y, w, h]) = d {
                let t = Instant::now();
                sent(&a, [x, y, x + w, y + h].map(|v| v as usize));
                rows[2].push(ms(t));
            }
            let t = Instant::now();
            a.paint();
            rows[3].push(ms(t));
            // What goes to the window after it (D-263): the tiles compared, those that differ keyed.
            let t = Instant::now();
            let parts = a.changed_px();
            rows[5].push(ms(t));
            let t = Instant::now();
            for [x, y, w, h] in parts {
                sent(&a, [x, y, x + w, y + h].map(|v| v as usize));
            }
            rows[6].push(ms(t));
        }
        for _ in 0..30 {
            let t = Instant::now();
            sent(&a, [0, 0, 2479, 1271]);
            rows[4].push(ms(t));
        }
        for (name, v) in [
            "step",
            "pane paint",
            "pane key",
            "whole paint",
            "whole key",
            "whole compared",
            "what differs keyed",
        ]
        .iter()
        .zip(&mut rows)
        {
            v.sort_by(f64::total_cmp);
            if !v.is_empty() {
                println!(
                    "{mode:?} {name}: median {:.2} ms, p95 {:.2} ms, max {:.2} ms",
                    v[v.len() / 2],
                    v[v.len() * 95 / 100],
                    v[v.len() - 1]
                );
            }
        }
    }
}
