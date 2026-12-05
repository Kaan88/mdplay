use super::*;

#[test]
fn four_times_up_to_88_2_khz_twice_to_176_4_none_above() {
    assert_eq!(factor(44_100), 4);
    assert_eq!(factor(48_000), 4);
    assert_eq!(factor(88_200), 2);
    assert_eq!(factor(96_000), 2);
    assert_eq!(factor(176_400), 1);
    assert_eq!(factor(192_000), 1);
    assert!(design(1).is_empty());
}

#[test]
fn each_phase_sums_to_one_and_a_constant_passes_unchanged() {
    let phases = design(4);
    assert_eq!(phases.len(), 3);
    for p in &phases {
        let s: f32 = p.iter().sum();
        assert!((s - 1.0).abs() < 1e-6, "{s}");
    }
    let mut t = TruePeak::default();
    let mut last = 0.0;
    for _ in 0..100 {
        last = t.push(0.5, &phases);
    }
    assert!((last - 0.5).abs() < 1e-5, "{last}");
}

#[test]
fn it_never_reads_below_the_sample_and_reads_an_impulse_ringing_no_higher() {
    let phases = design(4);
    let mut t = TruePeak::default();
    let mut peak = 0.0_f32;
    for i in 0..64 {
        let x = if i == 20 { -0.8 } else { 0.0 };
        let p = t.push(x, &phases);
        assert!(p >= x.abs());
        peak = peak.max(p);
    }
    assert!((peak - 0.8).abs() < 1e-6, "{peak}");
}

#[test]
fn every_phase_passes_up_to_0_4_of_the_rate_within_half_a_db_and_never_gains() {
    for phase in design(4) {
        for i in 0..=80 {
            let f = i as f64 / 200.0;
            let (mut re, mut im) = (0.0, 0.0);
            for (m, t) in phase.iter().enumerate() {
                let a = 2.0 * std::f64::consts::PI * f * m as f64;
                re += *t as f64 * a.cos();
                im += *t as f64 * a.sin();
            }
            let g = 20.0 * (re * re + im * im).sqrt().log10();
            assert!(g <= 0.01 && g > -0.5, "{f} cycles a sample: {g} dB");
        }
    }
}
