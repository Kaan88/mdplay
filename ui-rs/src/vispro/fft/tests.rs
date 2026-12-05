use super::*;

/// The transform by its definition, in f64.
fn dft(x: &[f32]) -> Vec<(f64, f64)> {
    let n = x.len();
    (0..=n / 2)
        .map(|k| {
            let (mut re, mut im) = (0.0, 0.0);
            for (j, v) in x.iter().enumerate() {
                let a = -2.0 * std::f64::consts::PI * (j * k) as f64 / n as f64;
                re += *v as f64 * a.cos();
                im += *v as f64 * a.sin();
            }
            (re, im)
        })
        .collect()
}

/// A repeatable noise in -1..1.
fn noise(n: usize, seed: u32) -> Vec<f32> {
    let mut s = seed.wrapping_mul(2_654_435_761).max(1);
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s as f32 / u32::MAX as f32) * 2.0 - 1.0
        })
        .collect()
}

#[test]
fn it_matches_the_direct_transform_from_16_to_8192_points() {
    let mut n = 16;
    while n <= 8192 {
        let x = noise(n, n as u32);
        let mut f = RealFft::new(n).unwrap();
        let mut out = vec![C32::ZERO; n / 2 + 1];
        f.forward(&x, &mut out);
        let want = dft(&x);
        // f32 rounding grows with log n; the bins' scale is about sqrt(n).
        let tol = 2e-6 * (n as f64) * (n as f64).log2();
        for (k, (o, w)) in out.iter().zip(&want).enumerate() {
            let err = ((o.re as f64 - w.0).powi(2) + (o.im as f64 - w.1).powi(2)).sqrt();
            assert!(
                err < tol,
                "n {n} bin {k}: {o:?} against {w:?} ({err} > {tol})"
            );
        }
        n *= 2;
    }
}

#[test]
fn parseval_holds() {
    for n in [64, 1024, 8192] {
        let x = noise(n, 7);
        let mut f = RealFft::new(n).unwrap();
        let mut out = vec![C32::ZERO; n / 2 + 1];
        f.forward(&x, &mut out);
        let time: f64 = x.iter().map(|v| (*v as f64).powi(2)).sum();
        // The real transform's bins 1..n/2-1 stand for two each (their mirror images).
        let freq: f64 = out
            .iter()
            .enumerate()
            .map(|(k, c)| {
                let w = if k == 0 || k == n / 2 { 1.0 } else { 2.0 };
                w * c.norm_sqr() as f64
            })
            .sum::<f64>()
            / n as f64;
        assert!((time - freq).abs() / time < 1e-5, "n {n}: {time} {freq}");
    }
}

#[test]
fn only_powers_of_two_in_range_make_a_plan() {
    for bad in [0, 1, 8, 100, 1000, 1 << 17] {
        assert!(RealFft::new(bad).is_none(), "{bad}");
    }
    assert_eq!(RealFft::new(16).unwrap().len(), 16);
    assert_eq!(RealFft::new(1 << 16).unwrap().len(), 1 << 16);
}

#[test]
fn a_short_input_is_padded_and_a_short_output_takes_the_first_bins() {
    let mut f = RealFft::new(16).unwrap();
    let mut out = [C32::ZERO; 3];
    f.forward(&[1.0], &mut out);
    for c in out {
        assert!((c.re - 1.0).abs() < 1e-6 && c.im.abs() < 1e-6, "{c:?}");
    }
}

#[test]
fn a_hann_window_sums_to_half_its_length_and_a_sine_on_a_bin_reads_a_quarter() {
    let n = 1024;
    let w = hann(n);
    let sum: f64 = w.iter().map(|v| *v as f64).sum();
    assert!((sum - n as f64 / 2.0).abs() < 1e-3);
    let k = 37;
    let x: Vec<f32> = (0..n)
        .map(|j| 0.5 * (2.0 * std::f64::consts::PI * (k * j) as f64 / n as f64).cos() as f32 * w[j])
        .collect();
    let mut f = RealFft::new(n).unwrap();
    let mut out = vec![C32::ZERO; n / 2 + 1];
    f.forward(&x, &mut out);
    let amp = out[k].norm_sqr().sqrt() * 4.0 / n as f32;
    assert!((amp - 0.5).abs() < 1e-4, "{amp}");
    // The tone's bins' powers sum to 1.5 times its peak's (Hann's noise bandwidth).
    let total: f32 = out.iter().map(|c| c.norm_sqr()).sum();
    assert!((total / out[k].norm_sqr() - HANN_ENBW).abs() < 1e-3);
}
