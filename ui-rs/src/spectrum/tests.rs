use super::*;
use crate::vispro::signal;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn frequencies_sit_on_a_log_scale_from_30_hz_to_16_khz() {
    assert_eq!(freq_pos(LO_HZ), 0.0);
    assert_eq!(freq_pos(HI_HZ), 1.0);
    assert_eq!(freq_pos(10.0), 0.0, "below the range: the left edge");
    assert_eq!(freq_pos(40_000.0), 1.0);
    // A decade is the same width wherever it is.
    let d1 = freq_pos(1000.0) - freq_pos(100.0);
    let d2 = freq_pos(10_000.0) - freq_pos(1000.0);
    assert!(close(d1, d2), "{d1} {d2}");
}

#[test]
fn narrow_frequency_range_keeps_the_label_at_its_true_position() {
    let s = settings::VisSettings {
        lo_hz: 999.0,
        hi_hz: 1001.0,
        ..Default::default()
    };
    let g = view::geom(
        Rect::new(0.0, 0.0, 600.0, 300.0),
        48,
        settings::Column::None,
    )
    .unwrap();
    let fraction = (view::freq_x(&g, &s, 1000.0) - g.plot.x) / g.plot.w;
    assert!((fraction - 0.5).abs() < 0.002, "{fraction}");
}

#[test]
fn a_magnitude_is_read_in_decibels_between_the_floor_and_the_top() {
    for nothing in [0.0, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(db_level(nothing, FLOOR_DB, TOP_DB), 0.0, "{nothing}");
    }
    let at = |db: f32| 10f32.powf(db / 20.0);
    assert!(close(db_level(at(FLOOR_DB), FLOOR_DB, TOP_DB), 0.0));
    assert!(close(db_level(at(TOP_DB), FLOOR_DB, TOP_DB), 1.0));
    assert!(close(db_level(at(-42.0), FLOOR_DB, TOP_DB), 0.5));
    assert_eq!(db_level(1.0, FLOOR_DB, TOP_DB), 1.0, "past the top: full");
    assert_eq!(
        db_level(at(-90.0), FLOOR_DB, TOP_DB),
        0.0,
        "under the floor: none"
    );
    assert!(close(meter_level(1.0), 1.0));
    assert!(close(meter_level(at(-24.0)), 0.5));
    assert_eq!(meter_level(at(-60.0)), 0.0);
}

/// The bars' heights an engine reads from `secs` of `samples` at `rate` (D-142's band power).
fn bars_of(samples: &[f32], rate: u32) -> [f32; MAX_BARS] {
    use crate::vispro::engine::{Config, Engine, Pcm};
    let mut e = Engine::new(Config::default());
    e.feed(&Pcm {
        samples,
        rate,
        channels: 2,
        mask: 3,
        track: 1,
        epoch: 1,
        gap: false,
        track_time: 0.0,
    });
    let o = e.output();
    let mut out = [0.0; MAX_BARS];
    bar_levels(&o.bands, &o.layout, FLOOR_DB, TOP_DB, 0.0, &mut out);
    out
}

#[test]
fn a_tone_lights_the_bar_of_its_frequency_and_no_other() {
    let b = bars_of(&signal::sine(44_100, 0.5, 1000.0, -18.0, 2), 44_100);
    let lit: Vec<usize> = (0..BANDS).filter(|i| b[*i] > 0.0).collect();
    assert!(!lit.is_empty() && lit.len() <= 2, "{lit:?}");
    let at = (freq_pos(1000.0) * BANDS as f32) as usize;
    assert!(lit.contains(&at), "1 kHz is bar {at}: {lit:?}");
    // Its band reads its level: -18 dBFS, 54 dB of the 60 above the floor.
    assert!((b[at] - 0.9).abs() < 0.01, "{}", b[at]);
    // The low bars, narrower than a bin, still show a low tone.
    let low = bars_of(&signal::sine(44_100, 0.5, 60.0, -18.0, 2), 44_100);
    assert!(low.iter().any(|v| *v > 0.0));
}

#[test]
fn nothing_past_half_the_rate_and_nothing_from_nothing() {
    // At 8 kHz the bins stop at 4 kHz: the bars above it stay empty, however loud the noise.
    let b = bars_of(&signal::white(8000, 1.0, 2, 1.0, 3), 8000);
    let edge = (freq_pos(4000.0) * BANDS as f32) as usize;
    assert!(b[..edge - 1].iter().all(|v| *v > 0.5), "{:?}", &b[..edge]);
    assert!(b[edge + 1..].iter().all(|v| *v == 0.0), "{:?}", &b[..BANDS]);
    let mut out = [1.0; MAX_BARS];
    bar_levels(&[], &[], FLOOR_DB, TOP_DB, 0.0, &mut out);
    assert_eq!(out, [0.0; MAX_BARS]);
    // A band that is not a number, or a range that is not one, is no bar.
    bar_levels(&[f32::NAN; 4], &[], FLOOR_DB, TOP_DB, 0.0, &mut out);
    assert_eq!(out, [0.0; MAX_BARS]);
    bar_levels(&[0.0; 4], &[], TOP_DB, FLOOR_DB, 0.0, &mut out);
    assert_eq!(out, [0.0; MAX_BARS]);
}

#[test]
fn bars_rise_most_of_the_way_fall_steadily_and_their_caps_hold_then_fall() {
    let mut lv = Levels::default();
    let mut target = [0.0; BANDS];
    target[5] = 1.0;
    let frame = 1.0 / 60.0;
    assert!(lv.step(Some((&target, [0.0; 2])), frame));
    assert!(close(lv.bars[5], 0.6), "60% of the way: {}", lv.bars[5]);
    lv.step(Some((&target, [0.0; 2])), frame);
    assert!(close(lv.bars[5], 0.84));
    assert!(close(lv.caps[5], 0.84), "the cap rides the bar up");
    // Silence: the bar falls 1.6 a second; the cap holds half a second (steps of a 32nd, exact in
    // binary).
    let s = 0.03125;
    lv.step(None, s);
    assert!(close(lv.bars[5], 0.79));
    assert!(close(lv.caps[5], 0.84));
    for _ in 0..15 {
        lv.step(None, s);
    }
    assert!(close(lv.bars[5], 0.04), "{}", lv.bars[5]);
    assert!(close(lv.caps[5], 0.84), "held: {}", lv.caps[5]);
    lv.step(None, s); // the half second is out: 0.7 a second
    assert!(close(lv.caps[5], 0.818125), "{}", lv.caps[5]);
    assert_eq!(lv.bars[5], 0.0);
    // Everything comes to rest, and then nothing moves.
    let mut n = 0;
    while lv.step(None, 0.1) {
        n += 1;
        assert!(n < 100);
    }
    assert_eq!(lv, Levels::default().with_hold_spent(&lv));
}

#[test]
fn meters_jump_up_and_fall_with_their_caps_behind() {
    let mut lv = Levels::default();
    lv.step(Some((&[0.0; BANDS], [0.9, 0.5])), 0.033);
    assert_eq!(lv.meters, [0.9, 0.5], "a peak shows at once");
    assert_eq!(lv.meter_caps, [0.9, 0.5]);
    lv.step(None, 0.05);
    assert!(close(lv.meters[0], 0.84), "1.2 a second: {}", lv.meters[0]);
    assert!(
        close(lv.meter_caps[0], 0.88),
        "the cap 0.4 a second: {}",
        lv.meter_caps[0]
    );
}

#[test]
fn a_step_of_no_time_a_huge_one_or_one_that_is_not_a_number_is_held_in_bounds() {
    let mut lv = Levels::default();
    lv.step(Some((&[1.0; BANDS], [1.0, 1.0])), 0.033);
    let before = lv.clone();
    lv.step(None, f32::NAN);
    assert_eq!(lv.bars, before.bars, "no time passed");
    lv.step(None, 1000.0);
    assert!(
        close(lv.bars[0], before.bars[0] - FALL * 0.05),
        "at most a twentieth of a second, as the prototype's"
    );
    // Targets past the range are held to it.
    let mut lv = Levels::default();
    lv.step(Some((&[7.0; BANDS], [-3.0, 9.0])), 0.033);
    assert!(lv.bars.iter().all(|v| *v <= 1.0) && lv.meters == [0.0, 1.0]);
}

impl Levels {
    /// `self` with the caps' hold times of `other`, which are not drawn.
    fn with_hold_spent(mut self, other: &Levels) -> Levels {
        self.hold = other.hold;
        self
    }
}

#[test]
fn the_pane_is_the_page_and_its_bars_stand_square_on_the_baseline() {
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::Gfx;
    let skin = crate::look::Look::default().skin(None, None);
    assert!(skin.radius >= 2.0, "rounded corners to look for");
    let mut bmp = Bitmap::new(600, 200);
    let mut gfx = Gfx::new();
    let r = Rect::new(0.0, 0.0, 600.0, 200.0);
    let lv = Levels {
        bars: [0.5; MAX_BARS],
        meters: [0.5; 2],
        ..Levels::default()
    };
    paint(&mut Painter::new(&mut bmp, &mut gfx, 1.0), r, &lv, &skin);
    let at = |x: f32, y: f32| {
        let i = (y as usize * 600 + x as usize) * 4;
        [bmp.pixels[i + 2], bmp.pixels[i + 1], bmp.pixels[i]]
    };
    // The prototype's pane is the page, framed by nothing of its own.
    assert_eq!(at(1.0, 1.0), skin.pal.page);
    assert_eq!(at(599.0, 199.0), skin.pal.page);
    // The canvas, as `paint` places it: the first bar and the left meter, on the baseline.
    let c = Rect::new(16.0, 10.0, 568.0, 180.0);
    let base = c.bottom() - 14.0;
    let bw = (c.w - METERS_W - 14.0) / BANDS as f32;
    let foot = |x: f32| at(x, base - 0.5);
    let top = |x: f32, h: f32| at(x, base - h + 0.5);
    let span = base - (c.y + 4.0);
    let (bar, meter) = (c.x + 1.0, c.right() - METERS_W + 6.0);
    // Feet square: the very corner pixel is filled as the middle is.
    assert_eq!(foot(bar), foot(bar + bw / 2.0), "the bar's foot corner");
    assert_eq!(
        foot(meter),
        foot(meter + METER_W / 2.0),
        "the meter's foot corner"
    );
    // Tops round: the very corner pixel is not.
    assert_eq!(top(bar, 0.5 * span), skin.pal.page, "the bar's top corner");
    assert_ne!(top(bar + bw / 2.0, 0.5 * span), skin.pal.page);
}

#[test]
fn dense_bars_each_leave_a_visible_device_pixel() {
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::Gfx;
    let skin = crate::look::Look::default().skin(None, None);
    let mut bmp = Bitmap::new(544, 200);
    let mut gfx = Gfx::new();
    let mut levels = Levels::with_bars(256);
    levels.bars.fill(0.8);
    let settings = settings::VisSettings {
        bars: 256,
        column: settings::Column::None,
        caps: false,
        labels: false,
        ..Default::default()
    };
    let out = crate::vispro::engine::Output::default();
    let readout = crate::vispro::loudness::Readout::default();
    let scene = view::Scene {
        levels: &levels,
        out: &out,
        readout: &readout,
        settings: &settings,
        spectrogram: None,
        note: None,
        hover: None,
    };
    view::paint_pane(
        &mut Painter::new(&mut bmp, &mut gfx, 1.0),
        Rect::new(0.0, 0.0, 544.0, 200.0),
        &scene,
        &skin,
    );
    let y = 160;
    for x in (16..528).step_by(2) {
        let i = (y * 544 + x) * 4;
        assert_ne!(
            &bmp.pixels[i..i + 3],
            &[skin.pal.page[2], skin.pal.page[1], skin.pal.page[0]],
            "bar at {x}"
        );
    }
}

#[test]
fn a_plot_narrower_than_its_bar_count_is_still_drawn() {
    let g = view::geom(
        Rect::new(0.0, 0.0, 180.0, 100.0),
        256,
        settings::Column::None,
    );
    assert!(g.is_some());
}

#[test]
fn dense_bars_do_not_paint_past_the_plots_right_edge() {
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::Gfx;
    use view::View;
    let skin = crate::look::Look::default().skin(None, None);
    let mut bmp = Bitmap::new(60, 100);
    let mut gfx = Gfx::new();
    let mut levels = Levels::with_bars(256);
    levels.bars.fill(0.8);
    let settings = settings::VisSettings {
        bars: 256,
        column: settings::Column::None,
        caps: false,
        labels: false,
        ..Default::default()
    };
    let out = crate::vispro::engine::Output::default();
    let readout = crate::vispro::loudness::Readout::default();
    let scene = view::Scene {
        levels: &levels,
        out: &out,
        readout: &readout,
        settings: &settings,
        spectrogram: None,
        note: None,
        hover: None,
    };
    let g = view::geom(
        Rect::new(0.0, 0.0, 33.1, 100.0),
        256,
        settings::Column::None,
    )
    .unwrap();
    view::Bars.paint(
        &mut Painter::new(&mut bmp, &mut gfx, 1.0),
        &g,
        &scene,
        &skin,
    );
    let pixel = |x: usize| &bmp.pixels[(60 * 60 + x) * 4..(60 * 60 + x) * 4 + 3];
    assert_ne!(pixel(16), &[0, 0, 0]);
    assert_eq!(pixel(17), &[0, 0, 0]);
}

#[test]
fn the_last_dense_bar_remains_visible_inside_the_plot() {
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::Gfx;
    use view::View;
    let skin = crate::look::Look::default().skin(None, None);
    let mut bmp = Bitmap::new(100, 100);
    let mut gfx = Gfx::new();
    let mut levels = Levels::with_bars(256);
    levels.bars[255] = 0.8;
    let settings = settings::VisSettings {
        bars: 256,
        column: settings::Column::None,
        caps: false,
        labels: false,
        ..Default::default()
    };
    let out = crate::vispro::engine::Output::default();
    let readout = crate::vispro::loudness::Readout::default();
    let scene = view::Scene {
        levels: &levels,
        out: &out,
        readout: &readout,
        settings: &settings,
        spectrogram: None,
        note: None,
        hover: None,
    };
    let g = view::geom(
        Rect::new(0.0, 0.0, 96.0, 100.0),
        256,
        settings::Column::None,
    )
    .unwrap();
    assert_eq!((g.plot.x, g.plot.right()), (16.0, 80.0));
    view::Bars.paint(
        &mut Painter::new(&mut bmp, &mut gfx, 1.0),
        &g,
        &scene,
        &skin,
    );
    let pixel = |x: usize| &bmp.pixels[(60 * 100 + x) * 4..(60 * 100 + x) * 4 + 3];
    assert_ne!(pixel(79), &[0, 0, 0]);
    assert_eq!(pixel(80), &[0, 0, 0]);
}

#[test]
fn tooltip_uses_the_painters_exact_fractional_dpi_scale() {
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::Gfx;
    let scale = 110.0 / 96.0;
    let g = view::geom(
        Rect::new(0.0, 0.0, 96.0, 100.0),
        256,
        settings::Column::None,
    )
    .unwrap();
    let mut levels = Levels::with_bars(256);
    let mut bands = vec![crate::vispro::bands::SILENT_DB; 256];
    let readout = crate::vispro::loudness::Readout::default();
    let settings = settings::VisSettings {
        bars: 256,
        column: settings::Column::None,
        caps: false,
        ..Default::default()
    };
    let mut gfx = Gfx::new();
    let skin = crate::look::Look::default().skin(None, None);
    let mut found = false;
    for bar in 0..256 {
        levels.bars[bar] = 0.8;
        bands[bar] = -24.0;
        let out = crate::vispro::engine::Output {
            bands: bands.clone(),
            layout: vec![(1000.0, 1100.0); 256],
            ..Default::default()
        };
        let scene = view::Scene {
            levels: &levels,
            out: &out,
            readout: &readout,
            settings: &settings,
            spectrogram: None,
            note: None,
            hover: None,
        };
        for pixel in 20..90 {
            let x = pixel as f32 / scale;
            let y = g.plot.cy();
            let exact = view::hover_text(&g, &scene, x, y, scale);
            let rounded = view::hover_text(&g, &scene, x, y, 1.15);
            if exact != rounded && exact.as_deref().is_some_and(|t| t.contains("-24.0 dBFS")) {
                let reference = crate::vispro::engine::Output {
                    bands: vec![-24.0; 256],
                    layout: vec![(1000.0, 1100.0); 256],
                    ..Default::default()
                };
                let actual_scene = view::Scene {
                    hover: Some((x, y)),
                    ..scene
                };
                let expected_scene = view::Scene {
                    out: &reference,
                    ..actual_scene
                };
                let mut actual = Bitmap::new(200, 200);
                let mut expected = Bitmap::new(200, 200);
                let rect = Rect::new(0.0, 0.0, 96.0, 100.0);
                view::paint_pane(
                    &mut Painter::new(&mut actual, &mut gfx, scale),
                    rect,
                    &actual_scene,
                    &skin,
                );
                view::paint_pane(
                    &mut Painter::new(&mut expected, &mut gfx, scale),
                    rect,
                    &expected_scene,
                    &skin,
                );
                assert!(
                    actual.pixels == expected.pixels,
                    "tooltip must describe the painted bar"
                );
                found = true;
                break;
            }
        }
        levels.bars[bar] = 0.0;
        bands[bar] = crate::vispro::bands::SILENT_DB;
        if found {
            break;
        }
    }
    assert!(found, "fixture must distinguish 110 DPI from 115%");
}

#[test]
fn hover_matches_every_painted_spectrogram_pixel_across_dpis() {
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::Gfx;
    use view::View;
    let skin = crate::look::Look::default().skin(None, None);
    let mut gfx = Gfx::new();
    for rect in [
        Rect::new(0.0, 2.0, 112.0, 99.0),
        Rect::new(0.0, 0.0, 112.0, 100.0),
    ] {
        let g = view::geom(rect, 48, settings::Column::None).unwrap();
        for scale in [128.0 / 96.0, 1.0, 1.1, 110.0 / 96.0, 1.25, 1.5, 1.75] {
            let mut bmp = Bitmap::new(256, 256);
            let (x0, y0, x1, y1) = Painter::new(&mut bmp, &mut gfx, scale).dev_rect(g.plot);
            if scale == 128.0 / 96.0 {
                assert_eq!(x1, 128, "the reported 128-DPI edge");
            }
            let rows = (g.plot.h * scale).round() as usize;
            let cols = (g.plot.w * scale).round() as usize;
            let settings = settings::VisSettings {
                mode: settings::Mode::Spectrogram,
                labels: false,
                column: settings::Column::None,
                ..Default::default()
            };
            for filled in [0, 1, 2, 7, cols] {
                let mut picture = spectrogram::Picture::default();
                picture.resize(rows, cols);
                let values: Vec<u8> = (0..filled)
                    .map(|i| {
                        if i + 1 == filled {
                            crate::vispro::engine::db_byte(-24.0)
                        } else if i + 2 == filled {
                            crate::vispro::engine::db_byte(-60.0)
                        } else {
                            80 + (i * 2 % 150) as u8
                        }
                    })
                    .collect();
                let data: Vec<u8> = values
                    .iter()
                    .enumerate()
                    .flat_map(|(column, &value)| {
                        (0..rows).map(move |row| {
                            if column + 2 >= filled {
                                value
                            } else {
                                80 + ((column * 11 + row * 3) % 150) as u8
                            }
                        })
                    })
                    .collect();
                picture.add(&data, rows, &settings, &skin);
                let levels = Levels::with_bars(48);
                let out = crate::vispro::engine::Output::default();
                let readout = crate::vispro::loudness::Readout::default();
                let scene = view::Scene {
                    levels: &levels,
                    out: &out,
                    readout: &readout,
                    settings: &settings,
                    spectrogram: Some(&picture),
                    note: None,
                    hover: None,
                };
                let mut drawn = Bitmap::new(256, 256);
                view::Spectrogram.paint(
                    &mut Painter::new(&mut drawn, &mut gfx, scale),
                    &g,
                    &scene,
                    &skin,
                );
                let image = picture.image.as_ref().unwrap();
                if rect.y == 2.0 && scale == 128.0 / 96.0 && filled == 1 {
                    let pixel = (102 * 256 + 127) * 4;
                    assert_eq!(drawn.pixels[pixel + 3], 0, "the bottom row is unpainted");
                    assert!(
                        view::hover_text(&g, &scene, 127.0 / scale, 102.0 / scale, scale).is_none(),
                        "the unpainted bottom row has no readout"
                    );
                }
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = ((y as usize * 256) + x as usize) * 4;
                        let text =
                            view::hover_text(&g, &scene, x as f32 / scale, y as f32 / scale, scale);
                        let painted = drawn.pixels[i + 3] != 0;
                        let expected_painted =
                            y < y0 + rows as i32 && x >= x0.max(x1 - filled as i32);
                        assert_eq!(
                            painted, expected_painted,
                            "paint coverage scale={scale} rect={rect:?} filled={filled} pixel={x},{y}"
                        );
                        if !painted {
                            assert!(
                                text.is_none(),
                                "unpainted pixel scale={scale} rect={rect:?} filled={filled} pixel={x},{y} got={text:?}"
                            );
                            continue;
                        }
                        let back = (x1 - 1 - x) as usize;
                        let b = data[(filled - 1 - back) * rows + (y - y0) as usize];
                        let j = (((y - y0) as usize * cols) + cols - 1 - back) * 4;
                        assert_eq!(
                            &drawn.pixels[i..i + 4],
                            &image.pixels[j..j + 4],
                            "scale={scale} filled={filled} pixel={x},{y} not painted"
                        );
                        let expected = format!("{:.1} dBFS", crate::vispro::engine::byte_db(b));
                        assert!(
                            text.as_deref().is_some_and(|t| t.contains(&expected)),
                            "scale={scale} filled={filled} pixel={x},{y} expected={expected} got={text:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn hover_matches_every_lit_bar_pixel_across_dpis() {
    use mdshared_text::Bitmap;
    use mdshared_ui::gfx::Gfx;
    use view::View;
    let skin = crate::look::Look::default().skin(None, None);
    let mut gfx = Gfx::new();
    // Include 110 DPI as well as the 110% scale.
    for scale in [1.0, 1.1, 110.0 / 96.0, 1.25, 1.5, 1.75] {
        for count in [8, 48, 256] {
            let g = view::geom(
                Rect::new(0.0, 0.0, 96.0, 100.0),
                count,
                settings::Column::None,
            )
            .unwrap();
            for bar in 0..count {
                let mut levels = Levels::with_bars(count);
                levels.bars[bar] = 0.8;
                let mut bands = vec![crate::vispro::bands::SILENT_DB; count];
                bands[bar] = -24.0;
                let out = crate::vispro::engine::Output {
                    bands,
                    layout: vec![(1000.0, 1100.0); count],
                    ..Default::default()
                };
                let readout = crate::vispro::loudness::Readout::default();
                let settings = settings::VisSettings {
                    bars: count,
                    column: settings::Column::None,
                    caps: false,
                    labels: false,
                    grid: false,
                    ..Default::default()
                };
                let scene = view::Scene {
                    levels: &levels,
                    out: &out,
                    readout: &readout,
                    settings: &settings,
                    spectrogram: None,
                    note: None,
                    hover: None,
                };
                let mut bmp = Bitmap::new(200, 200);
                view::Bars.paint(
                    &mut Painter::new(&mut bmp, &mut gfx, scale),
                    &g,
                    &scene,
                    &skin,
                );
                let mut lit = 0;
                for y in 0..200usize {
                    for x in 0..200usize {
                        let pixel = &bmp.pixels[(y * 200 + x) * 4..][..3];
                        if pixel != [0, 0, 0] {
                            lit += 1;
                            let text = view::hover_text(
                                &g,
                                &scene,
                                x as f32 / scale,
                                y as f32 / scale,
                                scale,
                            );
                            assert!(
                                text.as_deref().is_some_and(|t| t.contains("-24.0 dBFS")),
                                "scale={scale} count={count} bar={bar} pixel={x},{y} {text:?}"
                            );
                        }
                    }
                }
                assert!(lit > 0, "scale={scale} count={count} bar={bar}");
            }
        }
    }
}

#[test]
fn dense_hover_selects_the_bar_painted_on_the_pixel() {
    let g = view::geom(
        Rect::new(0.0, 0.0, 96.0, 100.0),
        256,
        settings::Column::None,
    )
    .unwrap();
    let mut levels = Levels::with_bars(256);
    levels.bars[255] = 0.8;
    let mut bands = vec![crate::vispro::bands::SILENT_DB; 256];
    bands[255] = -24.0;
    let out = crate::vispro::engine::Output {
        bands,
        layout: vec![(1000.0, 1100.0); 256],
        ..Default::default()
    };
    let readout = crate::vispro::loudness::Readout::default();
    let settings = settings::VisSettings {
        bars: 256,
        column: settings::Column::None,
        caps: false,
        ..Default::default()
    };
    let scene = view::Scene {
        levels: &levels,
        out: &out,
        readout: &readout,
        settings: &settings,
        spectrogram: None,
        note: None,
        hover: None,
    };
    let text = view::hover_text(&g, &scene, 79.0, g.plot.cy(), 1.0).unwrap();
    assert!(text.contains("-24.0 dBFS"), "{text}");
}

#[test]
fn dense_hover_prefers_the_bar_covering_the_hovered_row() {
    let g = view::geom(
        Rect::new(0.0, 0.0, 96.0, 100.0),
        256,
        settings::Column::None,
    )
    .unwrap();
    let mut levels = Levels::with_bars(256);
    levels.bars[254] = 0.9;
    levels.bars[255] = 0.2;
    let mut bands = vec![crate::vispro::bands::SILENT_DB; 256];
    bands[254] = -30.0;
    bands[255] = -24.0;
    let out = crate::vispro::engine::Output {
        bands,
        layout: vec![(1000.0, 1100.0); 256],
        ..Default::default()
    };
    let readout = crate::vispro::loudness::Readout::default();
    let settings = settings::VisSettings {
        bars: 256,
        column: settings::Column::None,
        caps: false,
        ..Default::default()
    };
    let scene = view::Scene {
        levels: &levels,
        out: &out,
        readout: &readout,
        settings: &settings,
        spectrogram: None,
        note: None,
        hover: None,
    };
    let text = view::hover_text(&g, &scene, 79.0, g.plot.y + g.span * 0.2, 1.0).unwrap();
    assert!(text.contains("-30.0 dBFS"), "{text}");
}

#[test]
fn dense_bar_damage_covers_the_pixel_that_is_painted() {
    let r = Rect::new(0.0, 0.0, 96.0, 100.0);
    let before = Levels::with_bars(256);
    let mut after = before.clone();
    after.bars[3] = 0.8;
    let s = settings::VisSettings {
        bars: 256,
        column: settings::Column::None,
        ..Default::default()
    };
    let dirty = view::changed(r, &s, &before, &after, false).unwrap();
    assert_eq!((dirty.x, dirty.right()), (17.0, 18.0));
}

#[test]
fn a_bar_rises_as_far_in_the_same_time_at_any_frame_rate() {
    let mut target = [0.0; BANDS];
    target[3] = 1.0;
    let rise = |steps: usize, hz: f32| {
        let mut lv = Levels::default();
        for _ in 0..steps {
            lv.step(Some((&target, [0.0; 2])), 1.0 / hz);
        }
        lv.bars[3]
    };
    // A 30th of a second: two frames at 60 Hz, one at 30 Hz, four at 120 Hz.
    let at60 = rise(2, 60.0);
    assert!(close(at60, 0.84), "{at60}");
    assert!(close(rise(1, 30.0), at60), "{}", rise(1, 30.0));
    assert!(close(rise(4, 120.0), at60), "{}", rise(4, 120.0));
}
