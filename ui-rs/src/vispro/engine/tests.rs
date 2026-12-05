use super::*;
use crate::vispro::signal;

fn pcm(samples: &[f32], rate: u32, track: u32, epoch: u32) -> Pcm<'_> {
    Pcm {
        samples,
        rate,
        channels: 2,
        mask: 3,
        track,
        epoch,
        gap: false,
        track_time: 0.0,
    }
}

fn cfg() -> Config {
    Config {
        rows: 120,
        px_per_s: 100,
        ..Config::default()
    }
}

#[test]
fn the_transform_follows_the_rate_so_a_bin_stays_as_wide() {
    assert_eq!(fft_size(8192, 44_100), 8192);
    assert_eq!(fft_size(8192, 48_000), 8192);
    assert_eq!(fft_size(8192, 96_000), 16384);
    assert_eq!(fft_size(8192, 192_000), 32768);
    assert_eq!(fft_size(16384, 384_000), MAX_FFT, "never past the largest");
    assert_eq!(fft_size(3000, 48_000), 4096, "a size is a power of two");
    let mut e = Engine::new(cfg());
    e.feed(&pcm(&[0.0; 4], 96_000, 1, 1));
    assert_eq!(e.fft_len(), 16384);
}

#[test]
fn pieces_cut_anywhere_give_what_one_piece_gives() {
    let rate = 44_100;
    let s = signal::pink(rate, 4.0, 2, 1.0, 11);
    let mut whole = Engine::new(cfg());
    whole.feed(&pcm(&s, rate, 1, 1));
    let mut cut = Engine::new(cfg());
    let mut g = signal::Noise::new(2);
    let mut at = 0;
    let frames = s.len() / 2;
    while at < frames {
        let n = ((g.next().abs() * 3000.0) as usize).clamp(1, frames - at);
        cut.feed(&pcm(&s[at * 2..(at + n) * 2], rate, 1, 1));
        at += n;
    }
    let (a, b) = (whole.output().clone(), cut.output().clone());
    assert_eq!(a.analyses, b.analyses);
    assert_eq!(a.bands, b.bands);
    assert_eq!(a.meter, b.meter);
    assert_eq!(a.columns, b.columns);
    assert_eq!(a.columns.len(), 120 * 400, "100 columns a second, exactly");
}

#[test]
fn analyses_come_at_their_rate_by_the_samples() {
    let rate = 48_000;
    let mut e = Engine::new(cfg());
    e.feed(&pcm(&signal::sine(rate, 2.0, 440.0, -10.0, 2), rate, 1, 1));
    assert_eq!(e.output().analyses, 120);
}

#[test]
fn a_seek_or_a_gap_marks_the_track_partial_and_a_new_track_or_format_starts_over() {
    let rate = 48_000;
    let s = signal::sine(rate, 4.0, 1000.0, -20.0, 2);
    let mut e = Engine::new(cfg());
    e.feed(&pcm(&s, rate, 1, 1));
    assert!(!e.output().meter.partial);
    let i = e.output().meter.integrated;
    e.feed(&pcm(&s[..200], rate, 1, 2));
    let o = e.output().clone();
    assert!(o.meter.partial, "a seek");
    assert_eq!(o.meter.integrated, i, "the track's figure stands");
    assert_eq!(o.meter.momentary, None, "the windows start again");
    // A new track starts again, whole.
    e.feed(&pcm(&s, rate, 2, 2));
    assert!(!e.output().meter.partial);
    // A gap.
    let mut g = pcm(&s[..200], rate, 2, 2);
    g.gap = true;
    e.feed(&g);
    assert!(e.output().meter.partial);
    // A new rate: everything again.
    e.feed(&pcm(&s, 44_100, 2, 2));
    assert_eq!(e.output().rate, 44_100);
    assert!(!e.output().meter.partial);
    // A track picked up in its middle is partial from the start.
    let mut mid = pcm(&s, 44_100, 3, 3);
    mid.track_time = 30.0;
    e.feed(&mid);
    assert!(e.output().meter.partial);
}

#[test]
fn columns_are_taken_once_and_bounded() {
    let rate = 8_000;
    let mut e = Engine::new(Config {
        rows: 10,
        px_per_s: 200,
        analyses: 200,
        fft: 512,
        ..Config::default()
    });
    let s = signal::sine(rate, 1.0, 500.0, -6.0, 2);
    e.feed(&pcm(&s, rate, 1, 1));
    let mut cols = Vec::new();
    e.take_columns(&mut cols);
    assert_eq!(cols.len(), 10 * 200);
    e.take_columns(&mut cols);
    assert!(cols.is_empty());
    let long = signal::sine(rate, 12.0, 500.0, -6.0, 2);
    e.feed(&pcm(&long, rate, 1, 1));
    e.take_columns(&mut cols);
    assert_eq!(cols.len(), 10 * MAX_PENDING_COLUMNS, "the oldest dropped");
    // The tone's row is the loudest, and reads its level.
    let last = &cols[cols.len() - 10..];
    let loudest = last.iter().copied().max().unwrap();
    assert!(
        (byte_db(loudest) + 6.0).abs() <= 0.5,
        "{}",
        byte_db(loudest)
    );
}

#[test]
fn a_byte_is_half_a_db() {
    assert_eq!(db_byte(0.0), 255);
    assert_eq!(db_byte(10.0), 255);
    assert_eq!(db_byte(-127.5), 0);
    assert_eq!(db_byte(-300.0), 0);
    assert_eq!(db_byte(f32::NAN), 0);
    assert_eq!(byte_db(db_byte(-20.0)), -20.0);
}

#[test]
fn a_change_of_configuration_lays_the_bands_out_again() {
    let mut e = Engine::new(cfg());
    assert_eq!(e.output().bands.len(), 48);
    let mut c = cfg();
    c.bars = 80;
    e.set_config(c.clone());
    assert_eq!(e.output().bands.len(), 80);
    assert_eq!(e.output().layout.len(), 80);
    c.fft = 4096;
    e.set_config(c);
    assert_eq!(e.fft_len(), 4096);
}

#[test]
fn the_peaks_follow_the_first_two_channels() {
    let rate = 48_000;
    let mut s = signal::sine(rate, 0.2, 1000.0, -6.0, 2);
    for f in s.as_chunks_mut::<2>().0 {
        f[1] *= 0.5;
    }
    let mut e = Engine::new(cfg());
    e.feed(&pcm(&s, rate, 1, 1));
    let p = e.output().peaks;
    assert!(
        (p[0] - 0.501).abs() < 0.01 && (p[1] - 0.25).abs() < 0.01,
        "{p:?}"
    );
    e.silence();
    assert_eq!(e.output().peaks, [0.0, 0.0]);
    assert!(
        e.output()
            .bands
            .iter()
            .all(|b| *b == crate::vispro::bands::SILENT_DB)
    );
}

/// What an analysis costs, printed: the plan's estimate was 80 µs for 8192 points.
#[test]
fn an_analysis_is_timed() {
    let rate = 48_000;
    let s = signal::pink(rate, 10.0, 2, 1.0, 1);
    for (fft, rows) in [(4096, 0), (8192, 0), (8192, 600), (16384, 0)] {
        let mut e = Engine::new(Config {
            fft,
            rows,
            ..Config::default()
        });
        let t = std::time::Instant::now();
        e.feed(&pcm(&s, rate, 1, 1));
        let total = t.elapsed().as_secs_f64();
        let n = e.output().analyses as f64;
        println!(
            "engine: {fft} points, {rows} rows: {:.1} µs an analysis with the meter, {:.2}% of a core at 100 a second",
            total / n * 1e6,
            total / 10.0 * 100.0
        );
        assert!(total < 10.0);
    }
}
