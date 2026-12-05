use super::*;

fn skin() -> Skin {
    crate::look::Look::default().skin(None, None)
}

#[test]
fn narrow_db_range_reaches_the_selected_ceiling_colour() {
    let s = VisSettings {
        spec_floor_db: -80.5,
        spec_top_db: -80.0,
        ..Default::default()
    };
    let mut p = Picture::default();
    p.resize(1, 1);
    p.add(&[crate::vispro::engine::db_byte(-80.0)], 1, &s, &skin());
    assert_eq!(&p.image.as_ref().unwrap().pixels[..3], &[255, 255, 255]);
}

#[test]
fn silence_stays_at_the_floor_even_for_an_old_unrepresentable_range() {
    let s = VisSettings {
        spec_floor_db: -140.0,
        spec_top_db: -130.0,
        ..Default::default()
    };
    let mut p = Picture::default();
    p.resize(1, 1);
    p.add(&[0], 1, &s, &skin());
    let page = skin().pal.page;
    assert_eq!(
        &p.image.as_ref().unwrap().pixels[..3],
        &[page[2], page[1], page[0]]
    );
}

#[test]
fn a_new_size_starts_empty_and_columns_come_in_at_the_right() {
    let s = VisSettings::default();
    let mut p = Picture::default();
    assert!(p.resize(4, 5));
    assert!(!p.resize(4, 5), "the same size changes nothing");
    assert_eq!(p.filled(), 0);
    // Two columns of four rows: 10..13 and 20..23.
    let cols = [10, 11, 12, 13, 20, 21, 22, 23];
    assert!(p.add(&cols, 4, &s, &skin()));
    assert_eq!(p.filled(), 2);
    assert_eq!(p.byte_at(0, 0), Some(20), "the newest at the right");
    assert_eq!(p.byte_at(3, 1), Some(13));
    assert_eq!(p.byte_at(0, 2), None, "not filled");
    // Seven more: only the newest five fit, the oldest went out at the left.
    let more: Vec<u8> = (0..7).flat_map(|c| [c as u8 * 4; 4]).collect();
    p.add(&more, 4, &s, &skin());
    assert_eq!(p.filled(), 5);
    assert_eq!(p.byte_at(0, 0), Some(24));
    assert_eq!(p.byte_at(0, 4), Some(8));
    // Columns of another height are not laid in (the analysis has not followed a resize yet).
    assert!(!p.add(&[1, 2, 3], 3, &s, &skin()));
    assert_eq!(p.byte_at(0, 0), Some(24));
    assert!(p.resize(6, 5));
    assert_eq!(p.filled(), 0);
}

#[test]
fn the_pixels_are_the_bytes_through_the_table_and_recolour_whole_when_it_changes() {
    let mut s = VisSettings::default();
    let sk = skin();
    let mut p = Picture::default();
    p.resize(2, 3);
    // A loud column (at the top of the range) and a silent one.
    let loud = crate::vispro::engine::db_byte(s.spec_top_db);
    p.add(&[loud, 0, 0, loud], 2, &s, &sk);
    let img = p.image.as_ref().unwrap();
    let px = |x: usize, y: usize| {
        let i = (y * 3 + x) * 4;
        [img.pixels[i + 2], img.pixels[i + 1], img.pixels[i]]
    };
    assert_eq!(px(1, 0), [255, 255, 255], "the top of the range: white");
    assert_eq!(px(1, 1), sk.pal.page, "silence: the page");
    assert_eq!(px(2, 1), [255, 255, 255]);
    s.palette = Palette::Fire;
    assert!(p.add(&[], 2, &s, &sk), "a new palette recolours");
    let img = p.image.as_ref().unwrap();
    let i = (3 + 1) * 4;
    assert_eq!(
        [img.pixels[i + 2], img.pixels[i + 1], img.pixels[i]],
        [0, 0, 0]
    );
}

#[test]
fn every_palette_runs_from_its_first_stop_to_its_last() {
    let (page, accent, text) = ([10, 10, 10], [0, 128, 128], [230, 230, 230]);
    for (p, _) in <Palette as crate::spectrum::settings::Named>::NAMES
        .iter()
        .copied()
    {
        let a = colour(p, 0.0, page, accent, text);
        let b = colour(p, 1.0, page, accent, text);
        assert_ne!(a, b, "{p:?}");
        assert_eq!(colour(p, -1.0, page, accent, text), a);
        assert_eq!(colour(p, 2.0, page, accent, text), b);
    }
    assert_eq!(colour(Palette::Accent, 0.5, page, accent, text), accent);
}

/// A sweep draws a line: each column's loudest row is a step up from the last's.
#[test]
fn a_rising_sweep_draws_a_line_that_climbs() {
    use crate::vispro::engine::{Config, Engine, Pcm};
    let rate = 48_000;
    let rows = 200;
    let mut e = Engine::new(Config {
        rows,
        px_per_s: 50,
        lo_hz: 100.0,
        hi_hz: 10_000.0,
        ..Config::default()
    });
    // A log sweep from 200 Hz to 5 kHz over 2 s.
    let n = rate as usize * 2;
    let (f0, f1) = (200.0_f64, 5000.0_f64);
    let k = (f1 / f0).ln() / 2.0;
    let mut s = Vec::with_capacity(n * 2);
    for j in 0..n {
        let t = j as f64 / rate as f64;
        let phase = 2.0 * std::f64::consts::PI * f0 * ((k * t).exp() - 1.0) / k;
        let v = (0.3 * phase.sin()) as f32;
        s.extend([v, v]);
    }
    e.feed(&Pcm {
        samples: &s,
        rate,
        channels: 2,
        mask: 3,
        track: 1,
        epoch: 1,
        gap: false,
        track_time: 0.0,
    });
    let mut cols = Vec::new();
    e.take_columns(&mut cols);
    let tops: Vec<usize> = cols
        .chunks(rows)
        .map(|c| (0..rows).max_by_key(|r| c[*r]).unwrap())
        .collect();
    // Rows run from the top (high) down: a rising tone's row number falls, column on column,
    // after the window has filled.
    let late = &tops[20..];
    assert!(
        late.windows(2).all(|w| w[1] <= w[0]),
        "the line climbs steadily: {late:?}"
    );
    // On a log scale a log sweep is straight: equal steps.
    let steps: Vec<i64> = late.windows(2).map(|w| w[0] as i64 - w[1] as i64).collect();
    let mean = steps.iter().sum::<i64>() as f64 / steps.len() as f64;
    assert!(
        steps.iter().all(|d| (*d as f64 - mean).abs() <= 2.0),
        "{steps:?}"
    );
}
