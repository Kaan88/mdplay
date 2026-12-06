use super::*;
use crate::vispro::signal;

#[test]
fn resize_discards_untaken_columns_at_the_old_height() {
    let mut pending = Output {
        rows: 3,
        columns: vec![23; 6],
        ..Output::default()
    };
    let resized = Output {
        rows: 2,
        ..Output::default()
    };
    copy_into(&mut pending, &resized);
    pending.columns.extend_from_slice(&[71, 72]);
    assert_eq!(pending.columns, [71, 72]);
}

fn piece(samples: usize) -> Piece {
    Piece {
        samples,
        rate: 48_000,
        channels: 2,
        mask: 3,
        track: 1,
        epoch: 1,
        gap: false,
        track_time: 0.0,
    }
}

fn cfg() -> Config {
    Config {
        rows: 50,
        ..Config::default()
    }
}

fn wait_for_pending_columns(shared: &Shared, timeout: std::time::Duration) -> bool {
    let start = std::time::Instant::now();
    while shared.lock().out.columns.is_empty() && start.elapsed() < timeout {
        std::thread::yield_now();
    }
    !shared.lock().out.columns.is_empty()
}

#[test]
fn waiting_for_columns_ignores_initial_config_publication() {
    let shared = Arc::new(Shared {
        inbox: Mutex::new(Inbox {
            fresh: true,
            ..Inbox::default()
        }),
        wake: Condvar::new(),
    });
    assert!(!wait_for_pending_columns(
        &shared,
        std::time::Duration::ZERO
    ));
    shared.lock().out.columns.push(1);
    assert!(wait_for_pending_columns(&shared, std::time::Duration::ZERO));
}

#[test]
fn unchanged_configuration_preserves_pending_spectrogram_columns() {
    let s = signal::sine(48_000, 0.5, 1000.0, -20.0, 2);
    for threaded in [false, true] {
        let mut w = if threaded {
            Worker::new(cfg())
        } else {
            Worker::inline(cfg())
        };
        w.push(piece(s.len()), &s);
        if let Run::Thread { shared, .. } = &w.run {
            assert!(wait_for_pending_columns(
                shared,
                std::time::Duration::from_secs(5)
            ));
        }
        w.set_config(cfg());
        let (mut out, mut columns) = (Output::default(), Vec::new());
        assert!(w.take(&mut out, &mut columns));
        assert!(!columns.is_empty(), "threaded={threaded}");
    }
}

#[test]
fn changing_fft_preserves_columns_on_the_same_frequency_grid() {
    let s = signal::sine(48_000, 0.5, 1000.0, -20.0, 2);
    for threaded in [false, true] {
        let mut w = if threaded {
            Worker::new(cfg())
        } else {
            Worker::inline(cfg())
        };
        w.push(piece(s.len()), &s);
        let generation = if let Run::Thread { shared, .. } = &w.run {
            assert!(wait_for_pending_columns(
                shared,
                std::time::Duration::from_secs(5)
            ));
            Some(shared.lock().generation)
        } else {
            None
        };
        let mut changed = cfg();
        changed.fft *= 2;
        w.set_config(changed);
        if let Run::Thread { shared, .. } = &w.run {
            assert_eq!(Some(shared.lock().generation), generation);
        }
        let (mut out, mut columns) = (Output::default(), Vec::new());
        assert!(w.take(&mut out, &mut columns));
        assert!(!columns.is_empty(), "threaded={threaded}");
    }
}

#[test]
fn changing_frequency_discards_untaken_columns_without_resetting_the_meter() {
    let s = signal::sine(48_000, 1.0, 1000.0, -20.0, 2);
    let mut w = Worker::inline(cfg());
    w.push(piece(s.len()), &s);
    let mut c = cfg();
    c.lo_hz = 100.0;
    w.set_config(c);
    let (mut out, mut cols) = (Output::default(), Vec::new());
    w.take(&mut out, &mut cols);
    assert!(cols.is_empty());
    assert!(out.meter.integrated.is_some());
}

/// Takes until the worker has caught up with `analyses`, for up to 5 s.
fn settle(w: &mut Worker, out: &mut Output, cols: &mut Vec<u8>, analyses: u64) {
    let t = std::time::Instant::now();
    while out.analyses < analyses && t.elapsed().as_secs() < 5 {
        w.take(out, cols);
        std::thread::yield_now();
    }
}

#[test]
fn the_thread_starts_at_the_first_piece_and_gives_what_the_engine_inline_gives() {
    let s = signal::pink(48_000, 2.0, 2, 1.0, 4);
    let mut w = Worker::new(cfg());
    assert!(!w.has_thread(), "nothing before audio comes");
    let (mut out, mut cols) = (Output::default(), Vec::new());
    assert!(!w.take(&mut out, &mut cols));
    let mut inline = Worker::inline(cfg());
    for chunk in s.chunks(1600) {
        w.push(piece(chunk.len()), chunk);
        inline.push(piece(chunk.len()), chunk);
    }
    assert!(w.has_thread());
    let (mut want, mut want_cols) = (Output::default(), Vec::new());
    inline.take(&mut want, &mut want_cols);
    settle(&mut w, &mut out, &mut cols, want.analyses);
    assert_eq!(out.analyses, want.analyses);
    assert_eq!(out.bands, want.bands);
    assert_eq!(out.meter, want.meter);
    assert_eq!(cols, want_cols, "every column, in order");
    assert!(!w.take(&mut out, &mut cols), "nothing new since");
}

#[test]
fn a_configuration_reaches_the_thread_and_dropping_the_worker_ends_it() {
    let s = signal::sine(48_000, 0.5, 1000.0, -20.0, 2);
    let mut w = Worker::new(cfg());
    w.push(piece(s.len()), &s);
    let mut c = cfg();
    c.bars = 12;
    w.set_config(c);
    w.push(piece(s.len()), &s);
    let (mut out, mut cols) = (Output::default(), Vec::new());
    let t = std::time::Instant::now();
    while out.bands.len() != 12 && t.elapsed().as_secs() < 5 {
        w.take(&mut out, &mut cols);
        std::thread::yield_now();
    }
    assert_eq!(out.bands.len(), 12);
    drop(w);
}

#[test]
fn silence_empties_the_bars() {
    let s = signal::sine(48_000, 0.5, 1000.0, -20.0, 2);
    let mut w = Worker::inline(cfg());
    w.push(piece(s.len()), &s);
    let (mut out, mut cols) = (Output::default(), Vec::new());
    w.take(&mut out, &mut cols);
    assert!(out.bands.iter().any(|b| *b > -30.0));
    w.silence();
    w.take(&mut out, &mut cols);
    assert!(out.bands.iter().all(|b| *b <= -199.0));
}
