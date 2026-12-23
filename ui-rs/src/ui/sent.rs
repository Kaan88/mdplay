//! What of a frame has to go to the window (D-263). Most repaints of the whole window change little
//! of it: a hover, a selected row, the clock in the status bar. Keying the whole window for the
//! backdrop and copying it costs more than drawing it (9 ms at 2480x1270, more than a 144 Hz frame),
//! so after a paint the frame is compared with the last one sent, tile by tile, by a sum of each
//! tile's pixels, and only the tiles that differ are sent. The sums are a few KB; no second frame is kept.

use super::App;
use super::dui::Glass;
use super::frost::Area;
use crate::host::PxRect;
use mdshared_text::Bitmap;
use mdshared_ui::frost::Key;

/// A tile's size, device pixels.
const TILE_W: usize = 128;
const TILE_H: usize = 32;
/// More rectangles than this go as the one around them.
const MOST: usize = 64;

/// How the marked pixels are keyed as they are sent: a change of it changes pixels the frame does
/// not show.
#[derive(Clone, PartialEq, Default)]
struct Keying {
    keys: [Option<Key>; 3],
    areas: [Vec<Area>; 4],
    corner: usize,
    /// Where the frame is sent clear, and the popups over that (D-265).
    glass: Vec<Glass>,
    cuts: Vec<PxRect>,
}

impl Keying {
    /// Moves on to `to`. None when it keys the whole window anew; else the rectangles that alone
    /// are keyed another way: a popup's cut that came, went or grew, as a menu unfolding over the
    /// glass does at each frame.
    fn step(&mut self, mut to: Keying) -> Option<Vec<PxRect>> {
        let cuts = std::mem::take(&mut self.cuts);
        let now = std::mem::take(&mut to.cuts);
        let same = *self == to;
        *self = to;
        let moved = (cuts.iter().filter(|c| !now.contains(c)))
            .chain(now.iter().filter(|c| !cuts.contains(c)))
            .copied()
            .collect();
        self.cuts = now;
        same.then_some(moved)
    }
}

/// The last frame sent, as its tiles' sums, and what was painted since.
#[derive(Default)]
pub(super) struct Sent {
    size: (usize, usize),
    sums: Vec<u64>,
    keying: Keying,
    whole: bool,
    parts: Vec<Area>,
}

impl Sent {
    /// The whole frame was painted.
    pub fn painted(&mut self) {
        self.whole = true;
        self.parts.clear();
    }

    /// `part` of it was, and nothing else.
    pub fn painted_part(&mut self, part: Area) {
        if !self.whole && part.0 < part.2 && part.1 < part.3 {
            self.parts.push(part);
        }
    }

    fn changed(&mut self, bmp: &Bitmap, keying: Keying) -> Vec<[i32; 4]> {
        let (w, h) = (bmp.width as usize, bmp.height as usize);
        let whole = std::mem::take(&mut self.whole);
        let parts = std::mem::take(&mut self.parts);
        if w == 0 || h == 0 {
            return Vec::new();
        }
        let (cols, rows) = (w.div_ceil(TILE_W), h.div_ceil(TILE_H));
        let moved = self.keying.step(keying);
        let all = self.size != (w, h) || moved.is_none();
        if all {
            self.size = (w, h);
            self.sums = vec![0; cols * rows];
        }
        let mut out = Vec::new();
        // Two parts can lie in one tile: each is compared with what was sent before them all.
        let was = self.sums.clone();
        if all || whole {
            self.tiles(bmp, (0, 0, w, h), &was, &mut out);
        } else {
            for p in parts {
                self.tiles(
                    bmp,
                    (p.0.min(w), p.1.min(h), p.2.min(w), p.3.min(h)),
                    &was,
                    &mut out,
                );
            }
        }
        if all {
            return vec![[0, 0, w as i32, h as i32]];
        }
        for [x, y, cw, ch] in moved.into_iter().flatten() {
            let (x0, y0) = (x.max(0), y.max(0));
            let (x1, y1) = ((x + cw).min(w as i32), (y + ch).min(h as i32));
            if x0 < x1 && y0 < y1 {
                out.push([x0, y0, x1 - x0, y1 - y0]);
            }
        }
        if out.len() > MOST {
            let x0 = out.iter().map(|r| r[0]).min().unwrap_or(0);
            let y0 = out.iter().map(|r| r[1]).min().unwrap_or(0);
            let x1 = out.iter().map(|r| r[0] + r[2]).max().unwrap_or(0);
            let y1 = out.iter().map(|r| r[1] + r[3]).max().unwrap_or(0);
            return vec![[x0, y0, x1 - x0, y1 - y0]];
        }
        out
    }

    /// The tiles `part` touches summed again: those that differ from `was`, cut to it, runs of them
    /// joined.
    fn tiles(&mut self, bmp: &Bitmap, part: Area, was: &[u64], out: &mut Vec<[i32; 4]>) {
        let (w, h) = self.size;
        let cols = w.div_ceil(TILE_W);
        if part.0 >= part.2 || part.1 >= part.3 {
            return;
        }
        let first = out.len();
        for r in part.1 / TILE_H..part.3.div_ceil(TILE_H) {
            let (y0, y1) = (r * TILE_H, ((r + 1) * TILE_H).min(h));
            let mut run: Option<(usize, usize)> = None;
            let mut end = |run: Option<(usize, usize)>| {
                let Some((a, b)) = run else { return };
                let (x0, x1) = ((a * TILE_W).max(part.0), (b * TILE_W).min(part.2));
                let (y0, y1) = (y0.max(part.1), y1.min(part.3));
                let rect = [x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32];
                // The same run in the row above: one rectangle.
                if let Some(up) = out[first..]
                    .iter_mut()
                    .find(|u| u[0] == rect[0] && u[2] == rect[2] && u[1] + u[3] == rect[1])
                {
                    up[3] += rect[3];
                } else {
                    out.push(rect);
                }
            };
            for c in part.0 / TILE_W..part.2.div_ceil(TILE_W) {
                let (x0, x1) = (c * TILE_W, ((c + 1) * TILE_W).min(w));
                let sum = sum(bmp, w, (x0, y0, x1, y1));
                self.sums[r * cols + c] = sum;
                if was[r * cols + c] != sum {
                    run = Some(run.map_or((c, c + 1), |(a, _)| (a, c + 1)));
                } else {
                    end(run.take());
                }
            }
            end(run);
        }
    }
}

/// A tile's sum: each pixel and its place count, in four lanes the compiler can run side by side.
fn sum(bmp: &Bitmap, stride: usize, (x0, y0, x1, y1): Area) -> u64 {
    const M: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut lanes = [M, M ^ 1, M ^ 2, M ^ 3];
    for y in y0..y1 {
        let row = &bmp.pixels[(y * stride + x0) * 4..(y * stride + x1) * 4];
        let (blocks, rest) = row.as_chunks::<32>();
        for b in blocks {
            for (lane, v) in lanes.iter_mut().zip(b.as_chunks::<8>().0) {
                *lane = (*lane ^ u64::from_le_bytes(*v))
                    .wrapping_mul(M)
                    .rotate_left(29);
            }
        }
        for v in rest.as_chunks::<4>().0 {
            lanes[0] = (lanes[0] ^ u64::from(u32::from_le_bytes(*v)))
                .wrapping_mul(M)
                .rotate_left(29);
        }
    }
    // Never 0, a tile not summed yet.
    lanes
        .iter()
        .fold(M, |a, l| (a ^ l).wrapping_mul(M).rotate_left(31))
        | 1
}

impl App {
    /// The device pixels painted since the last call that differ from what was sent before
    /// (x, y, w, h): what the window sends.
    pub fn changed_px(&mut self) -> Vec<[i32; 4]> {
        let keying = Keying {
            keys: [
                self.frosted().map(|(k, _)| *k),
                self.frosted_panes().map(|(k, _)| k),
                self.frosted_playlist().map(|(k, _)| k),
            ],
            areas: [
                self.frost.areas.clone(),
                self.frost_panes.clone(),
                self.frost_playlist.clone(),
                self.frost_cards.clone(),
            ],
            corner: self.frost_corner,
            glass: self.glass.clone(),
            cuts: self.glass_covers(),
        };
        self.sent.changed(&self.bmp, keying)
    }
}

#[cfg(test)]
#[path = "sent_tests.rs"]
mod tests;
