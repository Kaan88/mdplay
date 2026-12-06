//! The engine off the main thread (D-144). The main thread hands each read of audio over (a copy
//! into a buffer kept from read to read) and takes the latest output; one thread of mdplay's own
//! does the analysis, parked on a condition variable while nothing comes (no CPU at rest, D-011),
//! started at the first read, never before. Its body runs under `catch_unwind`: a panic there
//! ends the thread and the pane rests; nothing unwinds into foobar2000 (D-007). Tests and shots
//! run the engine inline instead, so what they draw is what they fed.

use super::engine::{Config, Engine, Output, Pcm};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;

/// The audio waiting for the worker, at most: a second of 8 channels at 192 kHz. Past it the
/// oldest is dropped and a gap said (the worker fell behind).
const MAX_WAITING: usize = 192_000 * 8;

/// One piece's description (its samples are in the inbox's buffer, in order).
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub samples: usize,
    pub rate: u32,
    pub channels: usize,
    pub mask: u32,
    pub track: u32,
    pub epoch: u32,
    pub gap: bool,
    pub track_time: f64,
}

#[derive(Default)]
struct Inbox {
    samples: Vec<f32>,
    pieces: Vec<Piece>,
    cfg: Option<Config>,
    discard_columns: bool,
    generation: u64,
    silence: bool,
    quit: bool,
    out: Output,
    /// The engine made a new output since the main thread last took one.
    fresh: bool,
    /// The worker has died (a panic).
    dead: bool,
}

struct Shared {
    inbox: Mutex<Inbox>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inbox> {
        self.inbox.lock().unwrap_or_else(|e| e.into_inner())
    }
}

enum Run {
    /// Not started yet: started at the first piece.
    Idle(Config),
    Thread {
        shared: Arc<Shared>,
        thread: Option<JoinHandle<()>>,
    },
    /// The engine on the caller's thread (tests, shots).
    Inline(Box<Engine>),
}

pub struct Worker {
    run: Run,
    cfg: Config,
}

impl Worker {
    /// A worker whose thread starts at the first piece.
    pub fn new(cfg: Config) -> Worker {
        Worker {
            run: Run::Idle(cfg.clone()),
            cfg,
        }
    }

    /// The engine run inline, on the caller's thread.
    pub fn inline(cfg: Config) -> Worker {
        Worker {
            run: Run::Inline(Box::new(Engine::new(cfg.clone()))),
            cfg,
        }
    }

    /// Whether a thread of its own runs.
    #[cfg(test)]
    pub fn has_thread(&self) -> bool {
        matches!(self.run, Run::Thread { .. })
    }

    fn start(cfg: Config) -> Run {
        let shared = Arc::new(Shared {
            inbox: Mutex::new(Inbox {
                cfg: Some(cfg.clone()),
                ..Inbox::default()
            }),
            wake: Condvar::new(),
        });
        let s = shared.clone();
        let thread = std::thread::Builder::new()
            .name("mdplay visualizer".into())
            .spawn(move || {
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&s)));
                if caught.is_err() {
                    s.lock().dead = true;
                }
            })
            .ok();
        match thread {
            Some(t) => Run::Thread {
                shared,
                thread: Some(t),
            },
            // No thread could be made: the engine inline, so the pane still works.
            None => Run::Inline(Box::new(Engine::new(cfg))),
        }
    }

    /// A new configuration, applied before the next piece.
    pub fn set_config(&mut self, cfg: Config) {
        // Even with an unchanged grid, avoid queuing redundant work and waking the worker.
        if self.cfg == cfg {
            return;
        }
        let grid_changed =
            (self.cfg.lo_hz, self.cfg.hi_hz, self.cfg.rows) != (cfg.lo_hz, cfg.hi_hz, cfg.rows);
        self.cfg = cfg.clone();
        match &mut self.run {
            Run::Idle(c) => *c = cfg,
            Run::Inline(e) => {
                if grid_changed {
                    let mut discarded = Vec::new();
                    e.take_columns(&mut discarded);
                }
                e.set_config(cfg);
            }
            Run::Thread { shared, .. } => {
                let mut ib = shared.lock();
                if grid_changed {
                    ib.generation = ib.generation.wrapping_add(1);
                    ib.out.columns.clear();
                    ib.fresh = false;
                    ib.discard_columns = true;
                }
                ib.cfg = Some(cfg);
                drop(ib);
                shared.wake.notify_one();
            }
        }
    }

    /// Hands a piece of audio over.
    pub fn push(&mut self, p: Piece, samples: &[f32]) {
        if let Run::Idle(cfg) = &self.run {
            self.run = Worker::start(cfg.clone());
        }
        match &mut self.run {
            Run::Idle(_) => {}
            Run::Inline(e) => e.feed(&pcm(&p, samples)),
            Run::Thread { shared, .. } => {
                let mut ib = shared.lock();
                if ib.dead {
                    return;
                }
                let mut p = p;
                if ib.samples.len() + samples.len() > MAX_WAITING {
                    ib.samples.clear();
                    ib.pieces.clear();
                    p.gap = true;
                }
                ib.samples.extend_from_slice(samples);
                p.samples = samples.len();
                ib.pieces.push(p);
                drop(ib);
                shared.wake.notify_one();
            }
        }
    }

    /// Nothing plays: the bars read nothing.
    #[cfg(test)]
    pub fn silence(&mut self) {
        match &mut self.run {
            Run::Idle(_) => {}
            Run::Inline(e) => e.silence(),
            Run::Thread { shared, .. } => {
                let mut ib = shared.lock();
                ib.silence = true;
                ib.pieces.clear();
                ib.samples.clear();
                drop(ib);
                shared.wake.notify_one();
            }
        }
    }

    /// The latest output into `out` (its columns appended to `columns`); false when there is
    /// nothing new since the last take.
    pub fn take(&mut self, out: &mut Output, columns: &mut Vec<u8>) -> bool {
        match &mut self.run {
            Run::Idle(_) => false,
            Run::Inline(e) => {
                let mut cols = std::mem::take(columns);
                let o = e.output();
                copy_into(out, o);
                let mut taken = Vec::new();
                e.take_columns(&mut taken);
                cols.extend_from_slice(&taken);
                *columns = cols;
                true
            }
            Run::Thread { shared, .. } => {
                let mut ib = shared.lock();
                if !ib.fresh {
                    return false;
                }
                ib.fresh = false;
                copy_into(out, &ib.out);
                columns.extend_from_slice(&ib.out.columns);
                ib.out.columns.clear();
                true
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Run::Thread { shared, thread } = &mut self.run {
            shared.lock().quit = true;
            shared.wake.notify_all();
            if let Some(t) = thread.take() {
                let _ = t.join();
            }
        }
    }
}

fn pcm<'a>(p: &Piece, samples: &'a [f32]) -> Pcm<'a> {
    Pcm {
        samples,
        rate: p.rate,
        channels: p.channels,
        mask: p.mask,
        track: p.track,
        epoch: p.epoch,
        gap: p.gap,
        track_time: p.track_time,
    }
}

/// `src` into `dst`, its vectors' room kept (no allocation once they are the size).
fn copy_into(dst: &mut Output, src: &Output) {
    if dst.rows != src.rows {
        // Pending bytes are laid out using the previous number of rows.
        dst.columns.clear();
    }
    dst.rate = src.rate;
    dst.bands.clear();
    dst.bands.extend_from_slice(&src.bands);
    dst.layout.clear();
    dst.layout.extend_from_slice(&src.layout);
    dst.peaks = src.peaks;
    dst.meter = src.meter.clone();
    dst.analyses = src.analyses;
    dst.rows = src.rows;
}

fn run(s: &Shared) {
    let mut engine = Engine::default();
    let mut samples: Vec<f32> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut columns: Vec<u8> = Vec::new();
    loop {
        let (cfg, silence, generation, discard_columns) = {
            let mut ib = s.lock();
            while !ib.quit && ib.pieces.is_empty() && ib.cfg.is_none() && !ib.silence {
                ib = s.wake.wait(ib).unwrap_or_else(|e| e.into_inner());
            }
            if ib.quit {
                return;
            }
            std::mem::swap(&mut samples, &mut ib.samples);
            std::mem::swap(&mut pieces, &mut ib.pieces);
            (
                ib.cfg.take(),
                std::mem::take(&mut ib.silence),
                ib.generation,
                std::mem::take(&mut ib.discard_columns),
            )
        };
        if let Some(c) = cfg {
            if discard_columns {
                engine.take_columns(&mut columns);
            }
            engine.set_config(c);
        }
        if silence {
            engine.silence();
        }
        let mut at = 0;
        for p in &pieces {
            let end = (at + p.samples).min(samples.len());
            engine.feed(&pcm(p, &samples[at..end]));
            at = end;
        }
        samples.clear();
        pieces.clear();
        engine.take_columns(&mut columns);
        let mut ib = s.lock();
        if generation != ib.generation {
            columns.clear();
            continue;
        }
        copy_into(&mut ib.out, engine.output());
        let rows = ib.out.rows;
        let pending = &mut ib.out.columns;
        pending.extend_from_slice(&columns);
        let max = super::engine::MAX_PENDING_COLUMNS * rows.max(1);
        if pending.len() > max {
            let cut = pending.len() - max;
            pending.drain(..cut);
        }
        ib.fresh = true;
    }
}

#[cfg(test)]
mod tests;
