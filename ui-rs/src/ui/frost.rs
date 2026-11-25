//! The backdrop behind the bars (L7, D-034): Windows 11's Mica or Acrylic showing through the
//! title bar, the toolbar's rows, the status bar and, as the look says, the album art pane, as
//! the prototype's `.chrome` and `data-reach="side"` have it. With the Cards depth the gaps
//! between the cards are the bars' tone too, and show it as well.
//!
//! The drawing is shared `frost`: the frame is drawn exactly as without a backdrop, the chrome's
//! pixels are marked once the chrome is drawn and before any popup goes over it, and as the frame
//! goes to the window the marked pixels have their flat colour taken out again (win.rs). The
//! menus, the Look dialog and the panes stay opaque. When the compositor is asked for what is
//! `Frost`'s: only while the look names a backdrop, the system shows one, and the window has
//! the keyboard. Nothing here runs at rest; with the backdrop Off a sync is one comparison.

use super::*;
use mdshared_ui::frost::{self, Key, System};

/// A device-px rectangle of the frame: x0, y0, x1, y1.
pub type Area = (usize, usize, usize, usize);

/// What the backdrop needs of a frame, worked out before it is painted.
pub(super) struct Chrome {
    /// Whether the chrome is frosted this frame.
    pub on: bool,
    /// The chrome's rectangles (logical px): the bars above the panes, the status bar and, as
    /// the look says, the album art pane.
    pub rects: Vec<Rect>,
    /// With the Cards depth: the area the cards stand in, whose gaps are chrome, and each card
    /// (logical px), opaque but for the bars' tone left in its rounded-off corners.
    pub cards: Option<(Rect, Vec<Rect>)>,
    /// The bars' tone, what a card's rounded-off corner is filled with.
    pub bar: Rgb,
    /// A card's corner radius (logical px): only within that of each corner is the bars' tone
    /// the rounding's.
    pub radius: f32,
}

impl App {
    /// The window gained or lost the keyboard: the backdrop shows only while it has it, as
    /// Windows' own does.
    /// `sync_frost` then repaints if what is frosted changed.
    pub fn set_focused(&mut self, on: bool) {
        self.focused = on;
    }

    /// Whether the window has the keyboard, as last told.
    #[cfg(test)]
    pub fn focused(&self) -> bool {
        self.focused
    }

    /// Brings what the compositor was asked for in line with the look, the focus and the
    /// palette (shared `Frost::sync`); the whole frame is drawn again when the chrome changed.
    /// One comparison while the backdrop is Off and was.
    pub fn sync_frost(&mut self, sys: &mut dyn System) {
        if !self.frost.concerns(self.skin.backdrop) {
            return;
        }
        if self
            .frost
            .sync(self.skin.backdrop, self.focused, &self.skin.pal, sys)
        {
            self.dirty = true;
        }
    }

    /// The key and the frosted areas of the last frame, for the window to take out as it copies
    /// the frame; None while the chrome is not frosted.
    pub fn frosted(&self) -> Option<(&Key, &[Area])> {
        self.frost.key().map(|k| (k, self.frost.areas.as_slice()))
    }

    /// What the backdrop needs of the frame about to be drawn in `lay`.
    pub(super) fn chrome(&self, lay: &Lay) -> Chrome {
        let on = self.frost.key().is_some();
        let mut rects = Vec::new();
        let mut cards = None;
        if on {
            rects.push(Rect::new(0.0, 0.0, self.w, lay.bars_end));
            rects.push(Rect::new(0.0, lay.status.y, self.w, self.h - lay.status.y));
            // The panes' area: inside the cards' margins, under Layout Editing Mode's banner.
            let main = self.main_rect();
            if self.skin.reach == Reach::Side
                && let Some(r) = self.lay.element_rect(main, "album-art")
            {
                rects.push(r);
            }
            if self.skin.depth == Depth::Cards {
                let mut all = Vec::new();
                leaves(&self.lay.solve(main), &mut all);
                if self.editing {
                    // The banner is drawn over the cards' area: opaque, as a card.
                    all.push(self.banner_rect());
                }
                cards = Some((
                    Rect::new(0.0, lay.bars_end, self.w, lay.status.y - lay.bars_end),
                    all,
                ));
            }
        }
        Chrome {
            on,
            rects,
            cards,
            bar: self.skin.pal.bar,
            radius: card_radius(&self.skin),
        }
    }
}

/// Every pane (a slot, or a tab stack as a whole) of a solve: the cards.
fn leaves(s: &Solved, out: &mut Vec<Rect>) {
    match &s.kind {
        SolvedKind::Split { children, .. } => children.iter().for_each(|c| leaves(c, out)),
        _ => out.push(s.rect),
    }
}

/// Marks the chrome of a frame just drawn (and nothing over it yet) for the window to key out,
/// and returns where it lies in device px. Nothing is marked while the chrome is not frosted.
pub(super) fn mark_chrome(p: &mut Painter, c: &Chrome) -> Vec<Area> {
    mark_chrome_within(p, c, (0, 0, i32::MAX, i32::MAX))
}

/// `mark_chrome` for the device px of `within` alone (x0, y0, x1, y1): what a whole paint marks
/// there, for a frame that repainted only that part (the spectrum's pane, D-040).
pub(super) fn mark_chrome_within(
    p: &mut Painter,
    c: &Chrome,
    within: (i32, i32, i32, i32),
) -> Vec<Area> {
    if !c.on {
        return Vec::new();
    }
    let cut = |d: (i32, i32, i32, i32)| {
        (
            d.0.max(within.0),
            d.1.max(within.1),
            d.2.min(within.2),
            d.3.min(within.3),
        )
    };
    let mut areas = Vec::new();
    let mut mark = |p: &mut Painter, r: Rect| {
        let d = cut(p.dev_rect(r));
        frost::mark(p.bmp, d);
        let u = |v: i32| v.max(0) as usize;
        areas.push((u(d.0), u(d.1), u(d.2), u(d.3)));
    };
    if let Some((area, cards)) = &c.cards {
        // The gaps: all of the area, then each card opaque again but for the bars' tone the
        // rounding left at its corners (a square of the radius and a pixel at each).
        mark(p, *area);
        let r = p.dev_rect(Rect::new(0.0, 0.0, c.radius, c.radius));
        let corner = (r.2 - r.0).max(0) + 1;
        for card in cards {
            let d = p.dev_rect(*card);
            unmark_card(p.bmp, d, cut(d), c.bar, corner);
        }
    }
    // Then the bars and, as the look says, the art pane, whether it is a card or not.
    for r in &c.rects {
        mark(p, *r);
    }
    areas
}

/// Gives the pixels of a card back their full alpha, except those of exactly the bars' tone within
/// `corner` device px of a corner, which are the corners rounded off (`round_off`) and stay
/// chrome. Anything else of the bars' tone inside the card (a chip of Layout Editing Mode) is
/// the card's.
/// Only the pixels inside `only` are touched.
fn unmark_card(
    bmp: &mut mdshared_text::Bitmap,
    d: (i32, i32, i32, i32),
    only: (i32, i32, i32, i32),
    bar: Rgb,
    corner: i32,
) {
    let (w, h) = (bmp.width as i32, bmp.height as i32);
    let (x0, x1) = (only.0.clamp(0, w) as usize, only.2.clamp(0, w) as usize);
    let (y0, y1) = (only.1.clamp(0, h) as usize, only.3.clamp(0, h) as usize);
    let stride = bmp.width as usize;
    let near = |v: i32, lo: i32, hi: i32| v < lo + corner || v >= hi - corner;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * stride + x) * 4;
            let px = &mut bmp.pixels[i..i + 4];
            let in_corner = near(x as i32, d.0, d.2) && near(y as i32, d.1, d.3);
            if !in_corner || [px[2], px[1], px[0]] != bar {
                px[3] = 255;
            }
        }
    }
}

/// The chrome of a frame keyed out and laid over a made-up backdrop (a diagonal of two colours),
/// as the window would show it: for the shots, which have no compositor. The frame's colours are
/// replaced; nothing else changes.
#[cfg(test)]
pub(super) fn preview(bmp: &mut mdshared_text::Bitmap, key: &Key, areas: &[Area], dark: bool) {
    let (w, h) = (bmp.width as usize, bmp.height as usize);
    let mut px: Vec<u32> = bmp
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    for a in areas {
        frost::key_out(key, &mut px, w, *a);
    }
    let (a0, b0): ([u32; 3], [u32; 3]) = if dark {
        ([0x1c, 0x3c, 0x64], [0x5a, 0x24, 0x52])
    } else {
        ([0xb4, 0xd2, 0xf0], [0xf0, 0xc4, 0xd8])
    };
    for y in 0..h {
        for x in 0..w {
            let v = px[y * w + x];
            let alpha = v >> 24;
            let t = ((x * 255 / w.max(1)) + (y * 255 / h.max(1))) as u32 / 2;
            let bg = [0, 1, 2].map(|i| (a0[i] * (255 - t) + b0[i] * t) / 255);
            let ch = |shift: u32, i: usize| {
                let c = (v >> shift) & 0xff;
                if alpha >= 254 {
                    c
                } else {
                    (c + bg[i] * (255 - alpha) / 255).min(255)
                }
            };
            let o = (y * w + x) * 4;
            bmp.pixels[o + 2] = ch(16, 0) as u8;
            bmp.pixels[o + 1] = ch(8, 1) as u8;
            bmp.pixels[o] = ch(0, 2) as u8;
            bmp.pixels[o + 3] = 255;
        }
    }
}

#[cfg(test)]
#[path = "frost_tests.rs"]
mod tests;
