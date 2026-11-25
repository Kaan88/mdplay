//! The frame clock (D-043): what paces everything that moves at the display's rate, at least
//! 60 frames a second. A window timer cannot: `SetTimer` wakes on the system's 15.6 ms tick, so a
//! 16 ms frame came after 31 ms (32 frames a second). A thread of its own sleeps to the next
//! frame's time instead (Rust's `thread::sleep` is a high-resolution wait on Windows) and posts
//! the window a message; the window's thread does all the work.
//!
//! It is one-shot: the window says when its next frame is due, and the thread wakes for that and
//! nothing else, not on every period of a fast display. While nothing is due it waits on a
//! condition variable and costs nothing (D-011); one frame is posted at a time, so a slow paint
//! never piles them up. A frame is asked for here only when it is near (the window's
//! `CLOCK_WITHIN`): the sleep to it cannot be cut short, so a frame asked for earlier meanwhile
//! comes when that sleep ends.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The slowest frame rate the clock runs at, whatever the display says.
pub const MIN_HZ: f64 = 60.0;
/// The fastest: a 360 Hz panel is not worth six times a 60 Hz one's work.
pub const MAX_HZ: f64 = 240.0;

/// The time between frames for a display refreshed `hz` times a second: its own period from 60
/// to 240 Hz, 60 Hz's for a slower one or one that could not be read.
pub fn period(hz: Option<f64>) -> Duration {
    let hz = hz
        .filter(|h| h.is_finite() && *h > 0.0)
        .unwrap_or(MIN_HZ)
        .clamp(MIN_HZ, MAX_HZ);
    Duration::from_secs_f64(1.0 / hz)
}

struct State {
    due: Option<Instant>,
    quit: bool,
    period: Duration,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    /// A frame was posted and the window has not taken it yet.
    posted: AtomicBool,
}

/// A frame posted this long ago and never taken was lost (a message loop dropped it): the next
/// is posted anyway. A duplicate frame is harmless; frames that never came again would not be.
pub const LOST_AFTER: Duration = Duration::from_millis(250);

/// Whether a frame may be posted now: none is waiting, or the one posted at `at` was lost.
fn may_post(waiting: bool, posted_at: Option<Instant>, now: Instant) -> bool {
    !waiting || posted_at.is_none_or(|at| now.saturating_duration_since(at) >= LOST_AFTER)
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct FrameClock {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl FrameClock {
    /// A clock whose frames are `post` (true when it reached the window), with no frame due.
    pub fn new(period: Duration, post: Box<dyn Fn() -> bool + Send>) -> FrameClock {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                due: None,
                quit: false,
                period,
            }),
            wake: Condvar::new(),
            posted: AtomicBool::new(false),
        });
        let s = shared.clone();
        let thread = std::thread::Builder::new()
            .name("mdplay frame clock".into())
            .spawn(move || run(&s, &*post))
            .ok();
        FrameClock { shared, thread }
    }

    /// The next frame is due at `at`, or none is.
    pub fn set_due(&self, at: Option<Instant>) {
        let mut st = self.shared.lock();
        if st.due != at {
            st.due = at;
            drop(st);
            self.shared.wake.notify_all();
        }
    }

    /// The display's period: how long a failed post waits before it is tried again, and what
    /// the window takes as a frame's slack.
    pub fn set_period(&self, period: Duration) {
        self.shared.lock().period = period;
    }

    pub fn period(&self) -> Duration {
        self.shared.lock().period
    }

    /// Whether its thread runs: without it (it could not be started) the window's timer paces
    /// every frame.
    pub fn works(&self) -> bool {
        self.thread.is_some()
    }

    /// The window took the frame posted: the next may be posted.
    pub fn taken(&self) {
        self.shared.posted.store(false, Ordering::Release);
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        self.shared.lock().quit = true;
        self.shared.wake.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What the thread does once it wakes at `now` for a frame it slept to.
#[derive(Debug, PartialEq, Eq)]
enum Woke {
    /// The frame is due: post it (unless one is still waiting to be taken).
    Post,
    /// The frame was moved later, or none is due: sleep again.
    Again,
}

fn woke(due: Option<Instant>, now: Instant) -> Woke {
    match due {
        Some(at) if at <= now => Woke::Post,
        _ => Woke::Again,
    }
}

fn run(s: &Shared, post: &dyn Fn() -> bool) {
    let mut posted_at: Option<Instant> = None;
    loop {
        let (at, lost) = {
            let mut st = s.lock();
            loop {
                if st.quit {
                    return;
                }
                if let Some(at) = st.due {
                    break (at, false);
                }
                // A frame posted and not taken: a watch for it being lost on the way, so it is
                // posted again without waiting for another paint to ask.
                let watch = posted_at
                    .filter(|_| s.posted.load(Ordering::Acquire))
                    .map(|t| t + LOST_AFTER);
                st = match watch {
                    Some(w) => {
                        let now = Instant::now();
                        if now >= w {
                            break (now, true);
                        }
                        s.wake
                            .wait_timeout(st, w - now)
                            .map_or_else(|e| e.into_inner().0, |r| r.0)
                    }
                    None => s.wake.wait(st).unwrap_or_else(|e| e.into_inner()),
                };
            }
        };
        if !lost {
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
        }
        let mut st = s.lock();
        if st.quit {
            return;
        }
        // A frame asked for since the watch woke goes the usual way.
        if (lost && st.due.is_some()) || (!lost && woke(st.due, Instant::now()) == Woke::Again) {
            continue;
        }
        st.due = None;
        let now = Instant::now();
        if !may_post(s.posted.load(Ordering::Acquire), posted_at, now) {
            continue;
        }
        s.posted.store(true, Ordering::Release);
        posted_at = Some(now);
        if !post() {
            // Not posted (the queue was full): tried again a period on.
            s.posted.store(false, Ordering::Release);
            st.due = Some(now + st.period);
        }
    }
}

#[cfg(test)]
mod tests;
