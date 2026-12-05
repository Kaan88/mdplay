use super::*;
use crate::vispro::signal;

#[test]
fn a_sine_reads_zero_and_a_square_no_less() {
    // TT's RMS is √2 times the usual: a sine's equals its peak, so its DR is 0 (the plan's
    // "3.0" was the usual RMS); a square's is √2 above its peak, below zero, held at 0.
    let rate = 44_100;
    let mut d = Dr14::new(rate, 2);
    for f in signal::sine(rate, 9.0, 1000.0, -6.0, 2).as_chunks::<2>().0 {
        d.push(f);
    }
    assert_eq!(d.blocks(), 3);
    assert!(d.value().unwrap().abs() < 0.01, "{:?}", d.value());
    let mut d = Dr14::new(rate, 1);
    for i in 0..rate as usize * 6 {
        d.push(&[if (i / 50) % 2 == 0 { 0.5 } else { -0.5 }]);
    }
    assert_eq!(d.value(), Some(0.0));
}

/// The figure by TT's description, directly: every block kept and sorted.
fn direct(blocks: &[(f64, f64)]) -> f64 {
    let mut rms: Vec<f64> = blocks.iter().map(|b| b.0).collect();
    rms.sort_by(|a, b| b.total_cmp(a));
    let take = ((rms.len() as f64 * 0.2).floor() as usize).max(1);
    let top = (rms[..take].iter().map(|r| r * r).sum::<f64>() / take as f64).sqrt();
    let mut peaks: Vec<f64> = blocks.iter().map(|b| b.1).collect();
    peaks.sort_by(|a, b| b.total_cmp(a));
    (20.0 * (peaks[1] / top).log10()).max(0.0)
}

#[test]
fn a_built_signal_reads_what_its_blocks_say() {
    // Ten 3 s blocks of noise at their own levels, each with one spike of its own height.
    let rate = 8_000;
    let levels = [0.05, 0.3, 0.1, 0.02, 0.2, 0.15, 0.08, 0.25, 0.01, 0.12];
    let spikes = [0.4, 0.9, 0.5, 0.3, 0.95, 0.6, 0.45, 0.7, 0.2, 0.55];
    let mut d = Dr14::new(rate, 1);
    let mut g = signal::Noise::new(4);
    let mut blocks = Vec::new();
    for (a, s) in levels.iter().zip(spikes) {
        let n = rate as usize * 3;
        let (mut sq, mut pk) = (0.0f64, 0.0f64);
        for j in 0..n {
            let x = if j == n / 2 { s } else { (g.next() * a) as f32 };
            sq += (x as f64).powi(2);
            pk = pk.max(x.abs() as f64);
            d.push(&[x]);
        }
        blocks.push(((2.0 * sq / n as f64).sqrt(), pk));
    }
    let want = direct(&blocks);
    let got = d.value().unwrap();
    assert!((got - want).abs() < 0.05, "{got} against {want}");
}

#[test]
fn nothing_until_a_whole_block() {
    let mut d = Dr14::new(1000, 2);
    for _ in 0..2999 {
        d.push(&[0.5, 0.5]);
    }
    assert_eq!(d.value(), None);
    d.push(&[0.5, 0.5]);
    assert!(d.value().is_some());
}
