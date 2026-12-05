//! The meter against EBU Tech 3341 (loudness, true peak) and Tech 3342 (loudness range).
//!
//! The signals are synthesised as those documents describe theirs (written without them at hand:
//! the cases below are the ones this author could establish, and each expected value is worked
//! out from the signal by BS.1770's own arithmetic, which for these sines agrees with the
//! documents' figures as far as they are remembered). Cases 7 and 8 of Tech 3341 and 5 and 6
//! of Tech 3342 are real programme and cannot be synthesised: not covered. Tech 3341's case 6
//! (5.0) is replaced by a 5.0 and a 5.1 signal of levels chosen here, its expected value
//! computed from the weights; its cases 10, 11, 13 and 14 (maximum S and M of varying signals)
//! are not covered.

use super::*;

#[test]
fn seven_one_back_channels_have_unit_weight() {
    // Windows/foobar2000 order: FL, FR, FC, LFE, BL, BR, SL, SR.
    assert_eq!(
        weights(8, 0x63f),
        [1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.41, 1.41]
    );
}
use crate::vispro::signal;

fn meter(s: &[f32], rate: u32, channels: usize, chmask: u32) -> Readout {
    let mut m = Meter::new(rate, channels, chmask);
    m.push(s);
    m.readout()
}

fn stereo(s: &[f32], rate: u32) -> Readout {
    meter(s, rate, 2, mask::STEREO)
}

fn near(got: Option<f64>, want: f64, tol: f64, what: &str) {
    let g = got.unwrap_or_else(|| panic!("{what}: no value"));
    assert!(
        (g - want).abs() <= tol,
        "{what}: {g} against {want} ± {tol}"
    );
}

#[test]
fn the_k_filter_at_48_khz_is_the_standards_table() {
    let [s1, s2] = k_filter(48_000);
    // BS.1770-4, Table 1 and Table 2.
    let table = [
        (s1.b0, 1.535_124_859_586_97),
        (s1.b1, -2.691_696_189_406_38),
        (s1.b2, 1.198_392_810_852_85),
        (s1.a1, -1.690_659_293_182_41),
        (s1.a2, 0.732_480_774_215_85),
        (s2.b0, 1.0),
        (s2.b1, -2.0),
        (s2.b2, 1.0),
        (s2.a1, -1.990_047_454_833_98),
        (s2.a2, 0.990_072_250_366_21),
    ];
    for (i, (got, want)) in table.iter().enumerate() {
        assert!(
            (got - want).abs() < 1e-9,
            "coefficient {i}: {got} against {want}"
        );
    }
}

/// |H| of the two stages at `hz`.
fn gain_db(rate: u32, hz: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * hz / rate as f64;
    let (c1, s1) = (w.cos(), w.sin());
    let (c2, s2) = ((2.0 * w).cos(), (2.0 * w).sin());
    let mut g = 1.0;
    for c in k_filter(rate) {
        let num = ((c.b0 + c.b1 * c1 + c.b2 * c2).powi(2) + (c.b1 * s1 + c.b2 * s2).powi(2)).sqrt();
        let den = ((1.0 + c.a1 * c1 + c.a2 * c2).powi(2) + (c.a1 * s1 + c.a2 * s2).powi(2)).sqrt();
        g *= num / den;
    }
    20.0 * g.log10()
}

#[test]
fn at_997_hz_the_k_filter_gains_what_the_constant_takes_off() {
    // The constant was made for the 48 kHz table; the same analytic filter at another rate is a
    // little different (the bilinear transform's warping), 0.017 dB at 96 kHz: within the
    // meter's ±0.1 LU, and the same for every meter built this way.
    for (rate, tol) in [
        (44_100, 0.005),
        (48_000, 0.005),
        (96_000, 0.03),
        (192_000, 0.03),
    ] {
        let g = gain_db(rate, 997.0);
        assert!((g - 0.691).abs() < tol, "{rate}: {g} dB");
    }
}

#[test]
fn case_1_and_2_a_stereo_sine_at_minus_23_and_minus_33_dbfs() {
    for rate in [44_100, 48_000] {
        for db in [-23.0, -33.0] {
            let r = stereo(&signal::sine(rate, 20.0, 1000.0, db, 2), rate);
            near(r.momentary, db, 0.1, "M");
            near(r.short_term, db, 0.1, "S");
            near(r.integrated, db, 0.1, "I");
        }
    }
}

#[test]
fn cases_3_4_5_the_gates_leave_minus_23() {
    let rate = 48_000;
    let cases: [&[(f64, f64)]; 3] = [
        &[(10.0, -36.0), (60.0, -23.0), (10.0, -36.0)],
        &[
            (10.0, -72.0),
            (10.0, -36.0),
            (60.0, -23.0),
            (10.0, -36.0),
            (10.0, -72.0),
        ],
        &[(20.0, -26.0), (20.1, -20.0), (20.0, -26.0)],
    ];
    for (i, pieces) in cases.iter().enumerate() {
        let r = stereo(&signal::sequence(rate, 1000.0, pieces, 2), rate);
        near(r.integrated, -23.0, 0.1, &format!("case {}", i + 3));
    }
}

#[test]
fn surrounds_weigh_1_41_and_the_lfe_nothing() {
    let rate = 48_000;
    let five = mask::STEREO | mask::FRONT_CENTER | mask::BACK_LEFT | mask::BACK_RIGHT;
    let levels = [-30.0, -30.0, -30.0, -30.0, -30.0];
    let r = meter(
        &signal::sine_channels(rate, 10.0, 1000.0, &levels),
        rate,
        5,
        five,
    );
    // Each channel's mean square is a²/2; three weigh 1, two 1.41.
    let e = signal::amp(-30.0).powi(2) / 2.0 * (3.0 + 2.0 * 1.41);
    near(r.integrated, -0.691 + 10.0 * e.log10() + 0.691, 0.1, "5.0");
    let six = five | mask::LFE;
    // In foobar2000's order the LFE is the fourth channel.
    let r6 = meter(
        &signal::sine_channels(
            rate,
            10.0,
            1000.0,
            &[-30.0, -30.0, -30.0, 0.0, -30.0, -30.0],
        ),
        rate,
        6,
        six,
    );
    near(
        r6.integrated,
        r.integrated.unwrap(),
        0.01,
        "5.1, its LFE at 0 dBFS",
    );
    assert_eq!(weights(2, 0), vec![1.0, 1.0], "a mask that does not fit");
}

#[test]
fn case_9_short_term_holds_minus_23_through_alternating_levels() {
    let rate = 48_000;
    let mut pieces = Vec::new();
    for _ in 0..5 {
        pieces.push((1.34, -20.0));
        pieces.push((1.66, -30.0));
    }
    let s = signal::sequence(rate, 1000.0, &pieces, 2);
    let mut m = Meter::new(rate, 2, mask::STEREO);
    // From 3 s on, every 10 ms.
    let step = rate as usize / 100 * 2;
    for (i, piece) in s.chunks(step).enumerate() {
        m.push(piece);
        if i >= 300 {
            near(
                m.readout().short_term,
                -23.0,
                0.1,
                &format!("S at {} ms", i * 10),
            );
        }
    }
}

#[test]
fn case_12_momentary_holds_minus_23_through_alternating_levels() {
    let rate = 48_000;
    let mut pieces = Vec::new();
    for _ in 0..20 {
        pieces.push((0.18, -20.0));
        pieces.push((0.22, -30.0));
    }
    let s = signal::sequence(rate, 1000.0, &pieces, 2);
    let mut m = Meter::new(rate, 2, mask::STEREO);
    let step = rate as usize / 100 * 2;
    for (i, piece) in s.chunks(step).enumerate() {
        m.push(piece);
        // Each 400 ms window holds one whole period from the first on.
        if i >= 40 && (i + 1) % 40 == 0 {
            near(
                m.readout().momentary,
                -23.0,
                0.1,
                &format!("M at {} ms", i * 10),
            );
        }
    }
}

/// True peak, Tech 3341's kind of case: a sine whose peaks fall between samples. +0.2/-0.4 dB.
#[test]
fn true_peak_reads_a_sines_peak_between_its_samples() {
    // (rate, frequency as a share of the rate, phase in degrees, peak dB)
    let cases = [
        (48_000, 0.25, 45.0, -6.0),
        (48_000, 0.25, 45.0, 3.0),
        (48_000, 1.0 / 6.0, 60.0, -6.0),
        (48_000, 1.0 / 8.0, 22.5, -6.0),
        (48_000, 997.0 / 48_000.0, 0.0, -6.0),
        (44_100, 0.25, 45.0, -6.0),
        (96_000, 0.25, 45.0, -6.0),
        (192_000, 997.0 / 192_000.0, 0.0, 0.0),
    ];
    for (rate, share, deg, db) in cases {
        let mut s = signal::sine_at(
            rate,
            1.0,
            share * rate as f64,
            db,
            2,
            deg * std::f64::consts::PI / 180.0,
        );
        // A sine that starts at full height is a step, whose band-limited shape does ring over
        // it (a true-peak meter is right to read that): the test's sines come in over 20 ms.
        let fade = rate as usize / 50;
        for (j, f) in s.as_chunks_mut::<2>().0.iter_mut().take(fade).enumerate() {
            let g = 0.5 - 0.5 * (std::f64::consts::PI * j as f64 / fade as f64).cos();
            f.iter_mut().for_each(|v| *v *= g as f32);
        }
        let sample_peak = s.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        let r = stereo(&s, rate);
        let tp = r.true_peak_max.unwrap();
        assert!(
            tp - db <= 0.2 && db - tp <= 0.4,
            "{rate} Hz, {share} of the rate at {deg}°, {db} dB: reads {tp} (samples {})",
            20.0 * (sample_peak as f64).log10()
        );
    }
}

#[test]
fn lra_cases_1_to_4() {
    let rate = 48_000;
    let cases: [(&[(f64, f64)], f64); 4] = [
        (&[(20.0, -20.0), (20.0, -30.0)], 10.0),
        (&[(20.0, -20.0), (20.0, -15.0)], 5.0),
        (&[(20.0, -40.0), (20.0, -20.0)], 20.0),
        (
            &[
                (20.0, -50.0),
                (20.0, -35.0),
                (20.0, -20.0),
                (20.0, -35.0),
                (20.0, -50.0),
            ],
            15.0,
        ),
    ];
    for (i, (pieces, want)) in cases.iter().enumerate() {
        let r = stereo(&signal::sequence(rate, 1000.0, pieces, 2), rate);
        near(r.lra, *want, 1.0, &format!("Tech 3342 case {}", i + 1));
    }
}

#[test]
fn psr_is_the_last_3_s_true_peak_over_short_term_loudness() {
    let rate = 48_000;
    let r = stereo(&signal::sine(rate, 5.0, 1000.0, -23.0, 2), rate);
    // The peak -23 dBTP over S -23 LUFS.
    near(r.psr, 0.0, 0.15, "PSR of a sine");
}

#[test]
fn a_new_track_starts_over_and_a_jump_marks_the_figures_partial() {
    let rate = 48_000;
    let mut m = Meter::new(rate, 2, mask::STEREO);
    m.push(&signal::sine(rate, 4.0, 1000.0, -20.0, 2));
    assert!(m.readout().integrated.is_some() && !m.readout().partial);
    m.discontinuity();
    let r = m.readout();
    assert!(r.partial && r.momentary.is_none() && r.short_term.is_none());
    assert!(r.integrated.is_some(), "the track's figure stands, partial");
    m.new_track(mask::STEREO);
    let r = m.readout();
    assert_eq!(r, Readout::default());
}

#[test]
fn nothing_measured_reads_nothing_and_silence_never_passes_the_gate() {
    let rate = 44_100;
    assert_eq!(
        Meter::new(rate, 2, mask::STEREO).readout(),
        Readout::default()
    );
    let r = stereo(&vec![0.0; rate as usize * 8], rate);
    assert_eq!(r.integrated, None);
    assert_eq!(r.lra, None);
    assert_eq!(r.momentary, None, "silence has no loudness");
    let junk = [f32::NAN, f32::INFINITY, -f32::INFINITY, 0.5];
    let r = stereo(&junk.repeat(30_000), rate);
    assert!(r.integrated.is_some_and(|v| v.is_finite()));
}

/// Throughput: how long a second of 48 kHz stereo takes to measure.
#[test]
fn a_second_of_stereo_is_measured_in_a_few_milliseconds() {
    let rate = 48_000;
    let s = signal::pink(rate, 10.0, 2, 1.0, 9);
    let mut m = Meter::new(rate, 2, mask::STEREO);
    let t = std::time::Instant::now();
    m.push(&s);
    let per_s = t.elapsed().as_secs_f64() * 1000.0 / 10.0;
    println!("loudness: {per_s:.3} ms for a second of 48 kHz stereo");
    assert!(m.readout().integrated.is_some());
    assert!(per_s < 50.0, "{per_s} ms a second");
}
