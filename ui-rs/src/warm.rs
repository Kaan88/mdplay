//! The first text's font lookup, done on a worker before the first paint (D-046).
//!
//! The first `measure` in a process costs 18–21 ms, nearly all of it DirectWrite building its
//! system font collection, which the process shares (fontique's own context stays per thread).
//! Whether Wine shares the collection the same way is for Phase 8 (D-019).
//! Asked first by a short-lived thread of its own, started in window creation, the main thread's
//! first paint finds it ready (2.7–3.6 ms instead): 31–50 ms pass between `init` returning and the
//! first paint, and the worker takes about 24. The thread draws nothing and keeps nothing; its
//! `Gfx` and its fonts go with it, and the window's destruction joins it.

use mdshared_text::Bitmap;
use mdshared_ui::gfx::{Face, Gfx, Painter};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

/// Whether the warm-up was started in this process: it runs at most once.
static STARTED: AtomicBool = AtomicBool::new(false);

/// The running warm-up, joined by [`join`].
static THREAD: Mutex<Option<JoinHandle<bool>>> = Mutex::new(None);

#[cfg(test)]
thread_local! {
    static TEST_RUN_DIRECTWRITE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// What the worker measures: the faces mdplay draws with, and a character of the symbol
/// fallback (the ☰ button).
const SAMPLES: [(Face, &str); 3] = [
    (Face::Ui, "Playback stopped. \u{2630}"),
    (Face::Semibold, "Playback stopped."),
    (Face::Ui, "0:00"),
];

/// Starts the warm-up, once a process; true when this call started it. False when it was
/// started before or the thread could not be made, which only leaves the first paint to look the
/// fonts up itself, as it did before.
pub fn start() -> bool {
    if STARTED.swap(true, Ordering::SeqCst) {
        return false;
    }
    let Ok(t) = std::thread::Builder::new()
        .name("mdplay fonts".into())
        .spawn(|| std::panic::catch_unwind(run).is_ok())
    else {
        return false;
    };
    if let Ok(mut slot) = THREAD.lock() {
        *slot = Some(t);
    }
    true
}

/// Waits for a started warm-up to end (it ends by itself within about 25 ms), so no thread of
/// mdplay's runs once the window is gone. Some(whether it ran to its end), None when there was
/// none to wait for.
pub fn join() -> Option<bool> {
    let t = THREAD.lock().ok()?.take()?;
    Some(t.join().unwrap_or(false))
}

/// The worker's whole job: one throwaway measure of each sample. Returns the widths, for the
/// tests.
fn run() -> Vec<f32> {
    let mut gfx = warm_gfx();
    #[cfg(test)]
    TEST_RUN_DIRECTWRITE.set(Some(gfx.directwrite()));
    let mut bmp = Bitmap::new(8, 8);
    let mut p = Painter::new(&mut bmp, &mut gfx, 1.0);
    SAMPLES
        .iter()
        .map(|(face, text)| p.measure(*face, 13.0, text))
        .collect()
}

fn warm_gfx() -> Gfx {
    let mut gfx = Gfx::new();
    gfx.set_directwrite(false);
    gfx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_selects_swash() {
        TEST_RUN_DIRECTWRITE.set(None);
        run();
        assert_eq!(TEST_RUN_DIRECTWRITE.get(), Some(false));
    }

    /// One warm-up a process, which a join waits for, and it finishes without a panic; a second
    /// start does nothing, and there is nothing left to join. (The only test that calls `start`
    /// and `join`, so the process-wide state is its own.)
    #[test]
    fn starts_once_and_is_joined() {
        assert!(start(), "the first start makes the thread");
        assert_eq!(join(), Some(true), "the warm-up ran to its end");
        assert!(!start(), "a second start makes no thread");
        assert_eq!(join(), None, "nothing is left to wait for");
    }

    /// The worker measures real text, so the lookup it warms is the one the paint makes.
    #[test]
    fn measures_every_sample() {
        let widths = run();
        assert_eq!(widths.len(), SAMPLES.len());
        assert!(widths.iter().all(|w| *w > 0.0), "{widths:?}");
    }

    /// A width measured after a warm-up on another thread is the width measured without one.
    #[test]
    fn warm_widths_match_cold() {
        let cold = run();
        let warm = std::thread::spawn(run).join().unwrap();
        assert_eq!(cold, warm);
        assert_eq!(run(), cold);
    }
}
