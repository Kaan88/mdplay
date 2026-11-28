use super::*;
use crate::vispro::engine::{Channel, Config, Engine, Pcm, fft_size};
use crate::vispro::signal;

fn engine(rate: u32, bars: usize, lo: f32, hi: f32, channel: Channel) -> Engine {
    let mut e = Engine::new(Config {
        bars,
        lo_hz: lo,
        hi_hz: hi,
        channel,
        ..Config::default()
    });
    // Format it now so the bands' bins are known.
    e.feed(&pcm(&[], rate, 2));
    e
}

fn pcm(samples: &[f32], rate: u32, channels: usize) -> Pcm<'_> {
    Pcm {
        samples,
        rate,
        channels,
        mask: if channels == 2 { 3 } else { 4 },
        track: 1,
        epoch: 1,
        gap: false,
        track_time: 0.0,
    }
}

/// The band of `hz` among `count` from `lo` to `hi`.
fn band_of(hz: f32, count: usize, lo: f32, hi: f32) -> usize {
    ((hz / lo).ln() / (hi / lo).ln() * count as f32).floor() as usize
}

#[test]
fn a_band_is_at_least_four_bins_wide_about_its_middle_and_none_lies_past_half_the_rate() {
    let l = layout(80, 20.0, 20_000.0, 8192, 48_000);
    assert_eq!(l.len(), 80);
    for b in &l {
        let span: f32 = (b.k0..b.k1)
            .map(|k| {
                if k == b.k0 {
                    b.w0
                } else if k + 1 == b.k1 {
                    b.w1
                } else {
                    1.0
                }
            })
            .sum();
        assert!(span >= MIN_SPAN - 1e-3, "{b:?} spans {span}");
    }
    // At 22.05 kHz half the rate is 11 025 Hz: bands past it are empty, the one across it cut.
    let l = layout(10, 1000.0, 20_000.0, 1024, 22_050);
    assert!(l.last().unwrap().is_empty(), "{:?}", l.last());
    assert!(l.iter().all(|b| b.k1 <= 513));
    assert!(
        layout(4, 0.0, 100.0, 1024, 48_000)
            .iter()
            .all(Band::is_empty)
    );
    assert!(
        layout(4, 100.0, 50.0, 1024, 48_000)
            .iter()
            .all(Band::is_empty)
    );
}

/// The level each sine reads in its band, against its own, at four rates, on a bin and half
/// way between two, at 0, -20 and -60 dBFS.
#[test]
fn a_sine_reads_its_level_in_its_band_within_a_tenth_of_a_db() {
    let (count, lo, hi) = (80, 20.0, 20_000.0);
    for rate in [44_100, 48_000, 96_000, 192_000] {
        let n = fft_size(8192, rate);
        let df = rate as f32 / n as f32;
        for want in [50.0_f32, 1000.0, 19_000.0] {
            let b = band_of(want, count, lo, hi);
            let centre = edge(b, count, lo, hi) * 0.5 + edge(b + 1, count, lo, hi) * 0.5;
            let on_bin = (centre / df).round() * df;
            for hz in [on_bin, on_bin + df / 2.0] {
                for db in [0.0, -20.0, -60.0] {
                    let mut e = engine(rate, count, lo, hi, Channel::All);
                    let s = signal::sine(rate, 0.5, hz as f64, db, 2);
                    e.feed(&pcm(&s, rate, 2));
                    let got = e.output().bands[b];
                    assert!(
                        (got - db as f32).abs() < 0.1,
                        "{rate} Hz, a sine of {hz} Hz at {db} dBFS reads {got} in band {b}"
                    );
                }
            }
        }
    }
}

#[test]
fn channels_in_antiphase_still_read_and_mid_and_side_split_them() {
    let rate = 48_000;
    let mut s = signal::sine(rate, 0.5, 1000.0, -20.0, 2);
    for f in s.as_chunks_mut::<2>().0 {
        f[1] = -f[1];
    }
    let b = band_of(1000.0, 48, 30.0, 16_000.0);
    let read = |c: Channel| {
        let mut e = engine(rate, 48, 30.0, 16_000.0, c);
        e.feed(&pcm(&s, rate, 2));
        e.output().bands[b]
    };
    for c in [Channel::All, Channel::Left, Channel::Right, Channel::Side] {
        let v = read(c);
        assert!((v + 20.0).abs() < 0.1, "{c:?}: {v}");
    }
    assert!(read(Channel::Mid) < -100.0, "they cancel in the middle");
}

/// The mean of each bar's power over `secs` of a signal, in dB.
fn mean_levels(s: &[f32], rate: u32, count: usize, lo: f32, hi: f32, tilt: f32) -> Vec<f32> {
    let mut e = engine(rate, count, lo, hi, Channel::All);
    let mut sum = vec![0.0f64; count];
    let mut n = 0;
    for piece in s.chunks(rate as usize / 50 * 2) {
        e.feed(&pcm(piece, rate, 2));
        let out = e.output();
        for (acc, v) in sum.iter_mut().zip(&out.bands) {
            *acc += 10f64.powf(*v as f64 / 10.0);
        }
        n += 1;
    }
    let l = layout(count, lo, hi, e.fft_len(), rate);
    sum.iter()
        .zip(&l)
        .map(|(p, b)| tilted(10.0 * (p / n as f64).log10() as f32, b.centre_hz(), tilt))
        .collect()
}

fn spread(v: &[f32]) -> (f32, f32) {
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    let worst = v.iter().map(|x| (x - mean).abs()).fold(0.0, f32::max);
    (mean, worst)
}

#[test]
fn pink_noise_is_flat_across_the_bars_and_white_rises_three_db_an_octave_until_tilted() {
    let rate = 44_100;
    // Bands at least MIN_SPAN bins wide (from 200 Hz at 44.1 kHz and 8192 points): a band
    // narrower than that is widened for tones, so it reads broadband noise high (below).
    let (count, lo, hi) = (16, 200.0, 16_000.0);
    let pink = signal::pink(rate, 12.0, 2, 1.0, 3);
    let (_, worst) = spread(&mean_levels(&pink, rate, count, lo, hi, 0.0));
    assert!(worst < 1.0, "pink: {worst} dB from flat");
    let white = signal::white(rate, 12.0, 2, 0.3, 5);
    let raw = mean_levels(&white, rate, count, lo, hi, 0.0);
    // Each band's width in octaves is the same, so each octave up holds twice the power.
    let octaves = (hi / lo).log2();
    let slope = (raw[count - 1] - raw[0]) / (octaves * (count - 1) as f32 / count as f32);
    assert!(
        (slope - 3.0).abs() < 0.3,
        "white rises {slope} dB an octave"
    );
    let (_, worst) = spread(&mean_levels(&white, rate, count, lo, hi, -3.0));
    assert!(
        worst < 1.0,
        "white tilted -3 dB an octave: {worst} dB from flat"
    );
}

#[test]
fn nothing_reads_silent_and_a_tilt_turns_about_1_khz() {
    assert_eq!(power_db(0.0), SILENT_DB);
    assert_eq!(power_db(f32::NAN), SILENT_DB);
    assert_eq!(power_db(f32::INFINITY), SILENT_DB);
    assert!((power_db(0.01) + 20.0).abs() < 1e-4);
    assert_eq!(tilted(-20.0, 1000.0, 4.5), -20.0);
    assert!((tilted(-20.0, 2000.0, 4.5) + 15.5).abs() < 1e-4);
    assert_eq!(tilted(SILENT_DB, 2000.0, 4.5), SILENT_DB);
}

#[test]
fn a_band_narrower_than_the_resolution_reads_noise_high_by_its_widening() {
    // The cost of reading a tone whole in a narrow band (D-142): broadband noise in it reads
    // 10·log10(MIN_SPAN / its width in bins) high, the noise of the bins it was widened to.
    let rate = 44_100;
    let l = layout(48, 30.0, 16_000.0, 8192, rate);
    let df = rate as f32 / 8192.0;
    let width = (l[0].hi_hz - l[0].lo_hz) / df;
    assert!(width < MIN_SPAN);
    let over = 10.0 * (MIN_SPAN / width).log10();
    let white = signal::white(rate, 12.0, 2, 0.3, 5);
    let raw = mean_levels(&white, rate, 48, 30.0, 16_000.0, 0.0);
    // White noise: a band's power is its width times the density; a wide band's (the 30th,
    // resolved) says what the density is.
    let w30 = (l[30].hi_hz - l[30].lo_hz) / df;
    let expect = raw[30] - 10.0 * (w30 / width).log10() + over;
    assert!((raw[0] - expect).abs() < 1.0, "{} against {expect}", raw[0]);
}
