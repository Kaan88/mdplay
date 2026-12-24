//! Album art for the playlist (D-021): decode a picture, fit and scale it, and keep the thumbnails
//! the view draws.
//!
//! Everything here is pure: no host call, no window, no globals. `decode` is what the shim's art
//! worker runs (through `mdp_ui_art_decode`), and it is also what the test fake answers requests
//! with, so the bytes a test installs took the same path the component takes.

use crate::host::{self, Taken};
use mdshared_text::bitmap::decode_png_rgba;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A thumbnail's side in pixels at most (`MDP_ART_SIZE_MAX`).
pub const MAX_SIZE: u32 = 512;
/// A picture's bytes at most (`MDP_ART_BYTES_MAX`): a bigger one is no art.
pub const MAX_BYTES: usize = 16 << 20;
/// A picture's pixels at most, read from its header before anything is decoded.
pub const MAX_PIXELS: u64 = 4096 * 4096;

/// RGBA bytes the cache keeps at most before the least recently drawn entry goes.
pub const CACHE_BYTES: usize = 4 << 20;
/// Entries the cache keeps at most (a `Missing` costs no bytes, so it is bounded by count).
pub const CACHE_ENTRIES: usize = 4096;
/// New art requests one load makes at most.
pub const REQUESTS_PER_LOAD: usize = 8;

/// One finished thumbnail: rows packed, RGBA straight alpha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Art {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    /// The square it was fitted into, in device px: what `wants` compares.
    pub size: u32,
}

/// Decode `bytes` and fit it inside `size` x `size`: the thumbnail's RGBA, its width and height.
/// None for anything that is not a JPEG or PNG, a picture over `MAX_PIXELS` or `MAX_BYTES`, bytes
/// a decoder refuses, and a decoder that panics (it is third-party code: a panic is no art, not a
/// crash). Only the requested size is ever allocated: the picture is never widened to RGBA first.
pub fn decode(bytes: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES || size == 0 || size > MAX_SIZE {
        return None;
    }
    let inner = AssertUnwindSafe(|| decode_scaled(bytes, size).map(|(b, w, h, _)| (b, w, h)));
    catch_unwind(inner).ok().flatten()
}

/// The large pane has a separate two-picture budget. No other caller
/// (including the public thumbnail ABI) can request a 1024 px picture.
pub fn artwork(bytes: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32, u64)> {
    if bytes.len() > MAX_BYTES || !(1..=1024).contains(&size) {
        return None;
    }
    catch_unwind(|| decode_scaled(bytes, size)).ok().flatten()
}

/// `decode` with the panic guard left to its caller.
fn decode_scaled(bytes: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32, u64)> {
    // The magic bytes pick the decoder; anything else is no art, whatever it might be.
    let (px, channels, w, h) = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        jpeg(bytes)?
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        // The pinned shared decoder: RGBA, and it refuses a side over 4096 itself.
        let (rgba, w, h) = decode_png_rgba(bytes)?;
        (rgba, 4usize, w, h)
    } else {
        return None;
    };
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    if px.len() < w as usize * h as usize * channels {
        return None;
    }
    let (dw, dh) = fit(w, h, size);
    let out = scale_area(&px, channels, w, h, dw, dh);
    (out.len() == dw as usize * dh as usize * 4).then_some((
        out,
        dw,
        dh,
        u64::from(w) * u64::from(h),
    ))
}

/// A JPEG: its header first, so a picture over `MAX_PIXELS` is refused before anything is decoded,
/// then its own channels (1, 3 or 4) as the decoder produces them.
fn jpeg(bytes: &[u8]) -> Option<(Vec<u8>, usize, u32, u32)> {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::bytestream::ZCursor;
    let mut d = JpegDecoder::new(ZCursor::new(bytes));
    d.decode_headers().ok()?;
    let info = d.info()?;
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    let len = d.output_buffer_size()?;
    let mut px = vec![0u8; len];
    d.decode_into(&mut px).ok()?;
    let channels = len / (w as usize * h as usize);
    (matches!(channels, 1 | 3 | 4)).then_some((px, channels, w, h))
}

/// The largest `w` x `h` keeping the aspect inside `size` x `size`, each side at least 1. A picture
/// already inside is kept at its own size: this never enlarges.
pub fn fit(w: u32, h: u32, size: u32) -> (u32, u32) {
    if w == 0 || h == 0 || size == 0 {
        return (0, 0);
    }
    if w <= size && h <= size {
        return (w, h);
    }
    if w >= h {
        let dh = ((u64::from(h) * u64::from(size) + u64::from(w) / 2) / u64::from(w)) as u32;
        (size, dh.max(1).min(size))
    } else {
        let dw = ((u64::from(w) * u64::from(size) + u64::from(h) / 2) / u64::from(h)) as u32;
        (dw.max(1).min(size), size)
    }
}

/// The size a `w` x `h` picture is drawn at in a `side` x `side` square (logical px): the largest
/// keeping its aspect, a picture smaller than the square scaled up as a larger one is scaled down
/// (D-078). (0, 0) for an empty picture or square.
pub fn contain(w: u32, h: u32, side: f32) -> (f32, f32) {
    if w == 0 || h == 0 || !side.is_finite() || side <= 0.0 {
        return (0.0, 0.0);
    }
    let k = side / w.max(h) as f32;
    (w as f32 * k, h as f32 * k)
}

/// `src` (1, 3 or 4 channels, `w` x `h`) box-filtered to `dw` x `dh` RGBA: each target pixel is the
/// coverage-weighted mean of the source pixels under it, averaged in premultiplied alpha so a
/// transparent pixel adds no colour, and written back as straight alpha.
pub fn scale_area(src: &[u8], channels: usize, w: u32, h: u32, dw: u32, dh: u32) -> Vec<u8> {
    let (w, h, dw, dh) = (w as usize, h as usize, dw as usize, dh as usize);
    if !matches!(channels, 1 | 3 | 4) || w == 0 || h == 0 || dw == 0 || dh == 0 {
        return Vec::new();
    }
    if src.len() < w * h * channels {
        return Vec::new();
    }
    let mut out = vec![0u8; dw * dh * 4];
    let sx = w as f64 / dw as f64;
    let sy = h as f64 / dh as f64;
    for dy in 0..dh {
        let y0 = dy as f64 * sy;
        let y1 = (((dy + 1) as f64 * sy).min(h as f64)).max(y0);
        let iy0 = (y0.floor() as usize).min(h - 1);
        let iy1 = (y1.ceil() as usize).clamp(iy0 + 1, h);
        for dx in 0..dw {
            let x0 = dx as f64 * sx;
            let x1 = (((dx + 1) as f64 * sx).min(w as f64)).max(x0);
            let ix0 = (x0.floor() as usize).min(w - 1);
            let ix1 = (x1.ceil() as usize).clamp(ix0 + 1, w);
            let (mut r, mut g, mut b, mut a, mut sum) = (0.0f64, 0.0, 0.0, 0.0, 0.0);
            for yy in iy0..iy1 {
                let cy = (y1.min((yy + 1) as f64) - y0.max(yy as f64)).max(0.0);
                if cy <= 0.0 {
                    continue;
                }
                let row = yy * w;
                for xx in ix0..ix1 {
                    let cx = (x1.min((xx + 1) as f64) - x0.max(xx as f64)).max(0.0);
                    let wt = cx * cy;
                    if wt <= 0.0 {
                        continue;
                    }
                    let o = (row + xx) * channels;
                    let (cr, cg, cb, ca) = match channels {
                        1 => (src[o], src[o], src[o], 255),
                        3 => (src[o], src[o + 1], src[o + 2], 255),
                        _ => (src[o], src[o + 1], src[o + 2], src[o + 3]),
                    };
                    let af = f64::from(ca) / 255.0;
                    r += f64::from(cr) * af * wt;
                    g += f64::from(cg) * af * wt;
                    b += f64::from(cb) * af * wt;
                    a += af * wt;
                    sum += wt;
                }
            }
            let o = (dy * dw + dx) * 4;
            if sum <= 0.0 {
                continue;
            }
            let alpha = a / sum;
            if a > 0.0 {
                out[o] = (r / a).round().clamp(0.0, 255.0) as u8;
                out[o + 1] = (g / a).round().clamp(0.0, 255.0) as u8;
                out[o + 2] = (b / a).round().clamp(0.0, 255.0) as u8;
            }
            out[o + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// One cache entry: a thumbnail, or the fact that an album had none at a size.
enum Entry {
    /// The art, and when it was last drawn (the eviction order).
    Art(Art, Cell<u64>),
    Missing(Cell<u64>),
}

/// The thumbnails the view has, keyed by an album's header text (its group key), plus the jobs it
/// is waiting for. Bounded by bytes (RGBA lengths) and by entry count; the least recently drawn
/// entry goes first.
#[derive(Default)]
pub struct ArtCache {
    entries: HashMap<String, Entry>,
    /// RGBA bytes held by `Art` entries.
    bytes: usize,
    /// A stamp given to every touch, so eviction has an order.
    clock: Cell<u64>,
    /// Jobs asked for and not answered yet: (id, key, size).
    pending: Vec<(u32, String, u32)>,
    /// One buffer the polls reuse, so a load allocates nothing.
    scratch: Vec<u8>,
    /// Keys held from before a re-read was asked for (D-077): drawn as they are, wanted again.
    stale: HashSet<String>,
    /// Extractor failures held until the view or requested size changes.
    failed: HashMap<String, u32>,
    /// RGBA bytes the column needs held at once (its albums on screen at its size), when that is
    /// more than [`CACHE_BYTES`] (D-079): a large column at 200% does not evict what it draws.
    budget: usize,
}

impl ArtCache {
    /// Whether an album needs a request at `size`: no entry of that size and nothing pending for
    /// it. An entry of another size (after a scale change) is not asked for again here: it draws
    /// scaled until the new one arrives.
    pub fn wants(&self, key: &str, size: u32) -> bool {
        if self.failed.get(key) == Some(&size) || self.pending.iter().any(|(_, k, _)| k == key) {
            return false;
        }
        if self.stale.contains(key) {
            return true;
        }
        match self.entries.get(key) {
            Some(Entry::Art(a, _)) => a.size != size,
            Some(Entry::Missing(_)) => false,
            None => true,
        }
    }

    /// The thumbnail for `key`, if one is held; drawing it counts as a use.
    pub fn get(&self, key: &str) -> Option<&Art> {
        let stamp = self.tick();
        match self.entries.get(key)? {
            Entry::Art(a, used) => {
                used.set(stamp);
                Some(a)
            }
            Entry::Missing(used) => {
                used.set(stamp);
                None
            }
        }
    }

    /// RGBA bytes the thumbnails held take (a test reads it).
    #[cfg(test)]
    pub fn held_bytes(&self) -> usize {
        self.bytes
    }

    /// Whether an album is known to have no art at this size.
    pub fn missing(&self, key: &str) -> bool {
        matches!(self.entries.get(key), Some(Entry::Missing(_)))
    }

    /// Jobs still waiting for an answer.
    pub fn pending(&self) -> &[(u32, String, u32)] {
        &self.pending
    }

    /// Remembers a request the host accepted.
    pub fn asked(&mut self, id: u32, key: String, size: u32) {
        if id != 0 {
            self.pending.push((id, key, size));
        }
    }

    /// Installs a thumbnail; the entry it replaces gives its bytes back.
    pub fn install(&mut self, key: String, art: Art) {
        self.stale.remove(&key);
        self.take_bytes(&key);
        self.bytes += art.rgba.len();
        let stamp = self.tick();
        self.entries.insert(key, Entry::Art(art, Cell::new(stamp)));
        self.evict();
    }

    /// Remembers that an album has no art at `size`, so it is not asked for again.
    pub fn install_missing(&mut self, key: String, size: u32) {
        let _ = size; // one size is remembered: a scale change is a new question, as for art
        self.stale.remove(&key);
        // A cover held before (a re-read that found it gone) gives its bytes back.
        self.take_bytes(&key);
        let stamp = self.tick();
        self.entries.insert(key, Entry::Missing(Cell::new(stamp)));
        self.evict();
    }

    /// Asks the host for every pending job's result and installs what is ready (-2 keeps it
    /// waiting, -1 and -3 forget it: it is asked for again on the next load if still wanted).
    /// Returns whether a thumbnail for a key `visible` accepts was installed, which is what the
    /// view repaints for: art that arrived for an album off screen changes no pixel.
    pub fn take_finished(&mut self, visible: &dyn Fn(&str) -> bool) -> bool {
        if self.pending.is_empty() {
            return false;
        }
        let mut still: Vec<(u32, String, u32)> = Vec::new();
        let mut installed = false;
        for (id, key, size) in std::mem::take(&mut self.pending) {
            let need = size as usize * size as usize * 4;
            if self.scratch.len() < need {
                self.scratch.resize(need, 0);
            }
            let (taken, w, h) = host::art_take(id, &mut self.scratch[..need]);
            match taken {
                Taken::Done(1) => {
                    let n = w as usize * h as usize * 4;
                    if w > 0 && h > 0 && n <= need {
                        // A re-read that found the same picture (D-079): nothing to install or
                        // repaint.
                        if self.same_art(&key, &self.scratch[..n], size) {
                            self.stale.remove(&key);
                            continue;
                        }
                        let rgba = self.scratch[..n].to_vec();
                        installed |= visible(&key);
                        self.install(key, Art { rgba, w, h, size });
                    }
                }
                Taken::Done(_) => self.install_missing(key, size),
                Taken::Running => still.push((id, key, size)),
                Taken::Failed => {
                    self.failed.insert(key, size);
                }
                // Unknown or a buffer the shim refused: asked for again on the next load if the
                // album still wants art.
                Taken::Unknown | Taken::Small => {}
            }
        }
        self.pending = still;
        installed
    }

    /// Whether `key` holds exactly these pixels at `size` already.
    fn same_art(&self, key: &str, rgba: &[u8], size: u32) -> bool {
        matches!(self.entries.get(key), Some(Entry::Art(a, _)) if a.size == size && a.rgba == rgba)
    }

    /// Whether a job for `key` is on its way.
    pub fn is_pending(&self, key: &str) -> bool {
        self.pending.iter().any(|(_, k, _)| k == key)
    }

    /// The bytes the view needs held at once (D-079); the cache keeps at least [`CACHE_BYTES`].
    pub fn set_budget(&mut self, bytes: usize) {
        self.budget = bytes;
    }

    /// The bytes the cache keeps at most now (a test reads it).
    #[cfg(test)]
    pub fn budget(&self) -> usize {
        self.budget.max(CACHE_BYTES)
    }

    /// Every key held is asked for again the next time it is wanted, and drawn as it is until its
    /// answer comes (D-077): a cover changed, added or removed on disk shows then.
    pub fn mark_stale(&mut self) {
        self.stale = self.entries.keys().cloned().collect();
    }

    pub fn retry_failures(&mut self) {
        self.failed.clear();
    }

    /// Forgets every pending job (the window is going, or the host cancelled them).
    pub fn clear_pending(&mut self) {
        self.pending.clear();
    }

    fn tick(&self) -> u64 {
        let t = self.clock.get() + 1;
        self.clock.set(t);
        t
    }

    /// Drops `key`'s bytes from the total, if it held any.
    fn take_bytes(&mut self, key: &str) {
        if let Some(Entry::Art(a, _)) = self.entries.get(key) {
            self.bytes = self.bytes.saturating_sub(a.rgba.len());
        }
    }

    /// Evicts the least recently drawn entry while too many bytes or too many entries are held.
    fn evict(&mut self) {
        while self.bytes > self.budget.max(CACHE_BYTES) || self.entries.len() > CACHE_ENTRIES {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| match e {
                    Entry::Art(_, used) => used.get(),
                    Entry::Missing(used) => used.get(),
                })
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.stale.remove(&oldest);
            if let Some(Entry::Art(a, _)) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(a.rgba.len());
            }
        }
    }
}

/// The test fixtures: small pictures written once with `System.Drawing` (see `art/tests.rs`), so
/// the decoder, the fake host and the shots all read real files. Embedded at compile time.
#[cfg(test)]
pub mod fixtures {
    pub const RGB: &[u8] = include_bytes!("../tests/fixtures/art/cover-rgb.jpg");
    pub const WIDE: &[u8] = include_bytes!("../tests/fixtures/art/cover-wide.jpg");
    pub const GREY: &[u8] = include_bytes!("../tests/fixtures/art/cover-grey.jpg");
    pub const ALPHA: &[u8] = include_bytes!("../tests/fixtures/art/cover-alpha.png");
    pub const TRUNCATED: &[u8] = include_bytes!("../tests/fixtures/art/cover-truncated.jpg");
    pub const UNSUPPORTED: &[u8] = include_bytes!("../tests/fixtures/art/cover.webp");
}

#[cfg(test)]
mod tests;
