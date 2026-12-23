//! The shadow of mdplay's popups over a hosted element (D-267). An element's window lies over
//! mdplay's, so a popup shows there only where the element is cut away. Only the popup's card is
//! cut; what the popup draws round it (its shadow, the soft pixels of its corners), and all of one
//! that takes no mouse (a tooltip, a closed menu fading out), goes over the element in a small
//! window of its own with an alpha per pixel (the shim's `mdp_host_dui_shade`), and the element
//! goes on drawing under it.
//!
//! The picture is taken from the frame. Before the popups are drawn the frame under each element is
//! set to one tone (nothing shows it but the element's cuts); after them, a pixel that is not that
//! tone is a popup's, and `unblend` gives the colour and alpha that make it. So it is what mdplay
//! draws over its own panes, whatever the look, the scale or the motion. With no popup over an
//! element there is no window and no picture. Where the system refuses the window (Wine), a popup
//! is cut out with its shadow, as before.

use super::*;
use crate::host::PxRect;
use mdshared_ui::frost::MARK;
use mdshared_ui::menu::MENU_DROP;
use mdshared_ui::overlay::Bubble;
use mdshared_ui::submenu::Cascade;

/// A tooltip's and the command palette's corner radius, the toolkit's (logical px).
const TIP_RADIUS: f32 = 5.0;
const PALETTE_RADIUS: f32 = 10.0;
/// The room the toolkit leaves round a menu for its shadow (logical px).
const MENU_SHADOW: f32 = 18.0;

/// A popup's body, without its shadow: its rectangle and corner radius (logical px).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Card {
    pub rect: Rect,
    pub radius: f32,
}

/// What lies over the elements: where (device px, x, y, w, h) and its premultiplied pixels.
#[derive(PartialEq)]
struct Over {
    at: PxRect,
    px: Vec<u32>,
}

#[derive(Default)]
pub(super) struct Shade {
    /// Whether the system shows such a window; None until a popup is first drawn with an element
    /// in the layout.
    works: Option<bool>,
    /// The elements showing in the frame being painted, and the tone the frame has under each;
    /// none without a popup.
    hosts: Vec<(PxRect, u32)>,
    /// The open menu's first level as last drawn: the card of the one that fades out.
    root: Option<Card>,
    over: Option<Over>,
    /// `over` changed since the shim was given it.
    changed: bool,
}

impl Shade {
    pub fn works(&self) -> bool {
        self.works == Some(true)
    }
}

/// A rounded card's whole pixels as rectangles, device px: those at least half covered.
pub(super) fn card_rows([x, y, w, h]: PxRect, radius: f32) -> Vec<PxRect> {
    if w <= 0 || h <= 0 {
        return Vec::new();
    }
    let radius = radius.max(0.0).min(w.min(h) as f32 / 2.0);
    let ends = (radius.ceil() as i32).min(h / 2);
    let inset = |row: i32| {
        let dy = radius - (row as f32 + 0.5);
        let half = (radius * radius - dy * dy).max(0.0).sqrt();
        ((radius - half - 0.5).ceil() as i32).clamp(0, w / 2)
    };
    let mut top: Vec<PxRect> = Vec::new();
    for row in 0..ends {
        let k = inset(row);
        match top.last_mut() {
            Some(r) if r[0] == x + k => r[3] += 1,
            _ => top.push([x + k, y + row, w - 2 * k, 1]),
        }
    }
    let foot: Vec<PxRect> = top
        .iter()
        .rev()
        .map(|r| [r[0], 2 * y + h - r[1] - r[3], r[2], r[3]])
        .collect();
    top.push([x, y + ends, w, h - 2 * ends]);
    top.extend(foot);
    top.retain(|r| r[2] > 0 && r[3] > 0);
    top
}

/// The premultiplied pixel that turns `under` into `over` when blended on it, at the least alpha
/// that can and no less than `floor`. A shadow comes out black.
pub(super) fn unblend(under: u32, over: u32, floor: u32) -> u32 {
    let of = |v: u32, shift: u32| (v >> shift) & 0xff;
    let mut a = floor.min(255);
    for shift in [0, 8, 16] {
        let (u, o) = (of(under, shift), of(over, shift));
        a = a.max(match o.cmp(&u) {
            std::cmp::Ordering::Less => ((u - o) * 255).div_ceil(u),
            std::cmp::Ordering::Greater => ((o - u) * 255).div_ceil(255 - u),
            std::cmp::Ordering::Equal => 0,
        });
    }
    let mut px = a << 24;
    for shift in [0, 8, 16] {
        let through = ((255 - a) * of(under, shift) + 127) / 255;
        px |= of(over, shift).saturating_sub(through).min(a) << shift;
    }
    px
}

/// The part of `a` inside `b`, device px; None when they do not meet.
fn meet([ax, ay, aw, ah]: PxRect, [bx, by, bw, bh]: PxRect) -> Option<PxRect> {
    let (x, y) = (ax.max(bx), ay.max(by));
    let (w, h) = ((ax + aw).min(bx + bw) - x, (ay + ah).min(by + bh) - y);
    (w > 0 && h > 0).then_some([x, y, w, h])
}

fn around([ax, ay, aw, ah]: PxRect, [bx, by, bw, bh]: PxRect) -> PxRect {
    let (x, y) = (ax.min(bx), ay.min(by));
    [x, y, (ax + aw).max(bx + bw) - x, (ay + ah).max(by + bh) - y]
}

fn card_of<T: Clone>(m: &Menu<T>) -> Card {
    Card {
        rect: m.rect(),
        radius: m.look().radius,
    }
}

/// The open levels of one of the toolkit's cascades.
fn levels<T: Clone>(c: Option<&Cascade<T>>) -> impl Iterator<Item = &Menu<T>> {
    c.into_iter()
        .flat_map(|c| (0..c.depth()).filter_map(|k| c.menu(k)))
}

impl App {
    /// The text field with a menu of its own that can lie over an element.
    fn field_over_panes(&self) -> Option<&mdshared_ui::textfield::FieldInput> {
        self.tag_edit
            .as_ref()
            .map(|e| &e.input)
            .or_else(|| self.rename.as_ref().map(|r| &r.input))
    }

    /// What that field's menu covers, its shadow included.
    pub(super) fn field_menu_bounds(&self) -> Vec<Rect> {
        let mut v = Vec::new();
        if let Some(f) = self.field_over_panes() {
            v.extend(levels(f.edit_menu()).map(Menu::drawn_bounds));
            v.extend(levels(f.menu()).map(Menu::drawn_bounds));
        }
        v
    }

    /// The cards of the open popups that take the mouse, as last drawn.
    fn popup_cards(&self) -> Vec<Card> {
        let mut v = Vec::new();
        v.extend(self.menu.as_ref().map(card_of));
        for c in [self.ctx.as_ref(), self.edit_menu.as_ref().map(|(c, _)| c)]
            .into_iter()
            .flatten()
        {
            v.extend((0..c.levels()).filter_map(|k| c.menu(k).map(card_of)));
        }
        if let Some(open) = &self.palette {
            v.push(Card {
                rect: open.palette.rect(),
                radius: PALETTE_RADIUS,
            });
            if let Some(r) = open.palette.edit_menu_bounds() {
                v.push(Card {
                    rect: r.inset(MENU_SHADOW),
                    radius: menu::Look::ROUNDED.radius,
                });
            }
        }
        if let Some(f) = self.field_over_panes() {
            v.extend(levels(f.edit_menu()).map(card_of));
            v.extend(levels(f.menu()).map(card_of));
        }
        v
    }

    /// Where the edge of a menu unfolding from its control is now (logical px); None at rest and
    /// for one that enters another way.
    fn unfolded_to(&self) -> Option<f32> {
        let hangs = self.menu.is_some() || (self.ctx.is_some() && self.bar_menu.is_some());
        if self.skin.entrance != Entrance::Unfold || !hangs || !self.moving.anim.animates() {
            return None;
        }
        let (r, above) = match &self.menu {
            Some(m) => (m.rect(), m.opened_above()),
            None => (self.ctx.as_ref()?.menu(0)).map(|m| (m.rect(), m.opened_above()))?,
        };
        let t: f32 = self.moving.anim.get(("menu-in", self.moving.menu_gen))?;
        (!above && t < 1.0).then_some(r.y + r.h * t.max(0.0))
    }

    /// What is cut out of the elements' windows (logical px, whole device pixels): the open popups'
    /// cards, or with nothing to draw their shadows over the elements with, all they cover.
    pub(super) fn element_cuts(&self) -> Vec<Rect> {
        if !self.shade.works() {
            return self.popup_cuts();
        }
        let s = self.scale;
        // A menu unfolding (the first card) is cut out as far as it has come.
        let line = self
            .unfolded_to()
            .map_or(i32::MAX, |y| (y * s).round() as i32);
        self.popup_cards()
            .into_iter()
            .enumerate()
            .flat_map(|(i, c)| {
                let foot = if i == 0 { line } else { i32::MAX };
                let mut rows = card_rows(dui::to_px(c.rect, s), c.radius * s);
                rows.retain_mut(|r| {
                    r[3] = r[3].min(foot.saturating_sub(r[1]));
                    r[3] > 0
                });
                rows
            })
            .map(|[x, y, w, h]| Rect::new(x as f32 / s, y as f32 / s, w as f32 / s, h as f32 / s))
            .collect()
    }

    /// Before the popups of a frame are drawn: the frame under each element showing is set to one
    /// tone, the pane's (as it is sent, where the backdrop shows through). `popup`: one is drawn.
    pub(super) fn shade_under(&mut self, popup: bool, part: Option<Rect>) {
        self.shade.hosts.clear();
        if !(popup || self.moving.ghost.is_some() || self.tip_drawn.is_some()) {
            return;
        }
        let hosts = self.element_places();
        if hosts.is_empty()
            || !*self
                .shade
                .works
                .get_or_insert_with(|| crate::host::dui_shade([0; 4], &[]))
        {
            return;
        }
        let frame = [0, 0, self.bmp.width as i32, self.bmp.height as i32];
        let clip = part.map_or(Some(frame), |r| meet(dui::to_px(r, self.scale), frame));
        let page = dui::hex(self.skin.pal.page);
        for (element, at) in hosts {
            let Some([x, y, w, h]) = meet(at, frame) else {
                continue;
            };
            let mut tone = [page | 0xff00_0000];
            if self.glass.iter().any(|g| g.element == element) {
                tone = [page | u32::from(MARK) << 24];
                // As the rest of the pane is in this frame: marked, or decoded for a menu on its way
                // in or out (`resolve_menu_layers`).
                if self.glass_cuts.is_some() {
                    let (x, y) = ((x + w / 2) as usize, (y + h / 2) as usize);
                    self.key_layers((x, y, x + 1, y + 1), &mut tone);
                    if tone[0] >> 24 == u32::from(MARK) {
                        tone[0] |= 0xff00_0000;
                    }
                }
            }
            self.shade.hosts.push(([x, y, w, h], tone[0]));
            if let Some([x, y, w, h]) = clip.and_then(|c| meet([x, y, w, h], c)) {
                let bytes = tone[0].to_le_bytes();
                for row in y..y + h {
                    let o = (row as usize * self.bmp.width as usize + x as usize) * 4;
                    self.bmp.pixels[o..o + w as usize * 4]
                        .as_chunks_mut::<4>()
                        .0
                        .fill(bytes);
                }
            }
        }
    }

    /// After the popups of a frame were drawn: what of them goes over the elements.
    pub(super) fn shade_over(&mut self) {
        let root = (self.menu.as_ref().map(card_of))
            .or_else(|| self.ctx.as_ref()?.menu(0).map(card_of))
            .or_else(|| self.edit_menu.as_ref()?.0.menu(0).map(card_of));
        if root.is_some() {
            self.shade.root = root;
        } else if self.moving.ghost.is_none() {
            self.shade.root = None;
        }
        let over = self.shade_picture();
        if over != self.shade.over {
            self.shade.over = over;
            self.shade.changed = true;
        }
    }

    /// The cards that are over the elements whole, not cut out of them, and how opaque each is.
    fn floating_cards(&mut self) -> Vec<(Card, u32)> {
        let level = |t: f32| (t.clamp(0.0, 1.0) * 255.0).round() as u32;
        let mut v = Vec::new();
        if let (Some((_, n)), Some(c)) = (&self.moving.ghost, self.shade.root) {
            let t = self.moving.anim.get::<f32>(("menu-out", *n));
            v.push((c, level(t.unwrap_or(0.0))));
        }
        if let (Some(_), Some(t)) = (self.tip_drawn, self.tip_fade.alive().cloned()) {
            let shown = self.moving.anim.get::<f32>("tip").unwrap_or(1.0);
            let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
            let rect = Bubble::tip(&mut p, &t.text, t.anchor, self.w, self.h).rect;
            let radius = TIP_RADIUS;
            v.push((Card { rect, radius }, level(shown)));
        }
        v
    }

    fn shade_picture(&mut self) -> Option<Over> {
        let hosts = std::mem::take(&mut self.shade.hosts);
        if hosts.is_empty() {
            return None;
        }
        let s = self.scale;
        // An entrance draws a menu this far off its place.
        let bounds: Vec<PxRect> = self
            .popup_cuts()
            .into_iter()
            .map(|r| dui::to_px(r.inset(-MENU_DROP - 1.0), s))
            .collect();
        let at = hosts
            .iter()
            .flat_map(|(h, _)| bounds.iter().filter_map(|b| meet(*h, *b)))
            .reduce(around)?;
        let floating = self.floating_cards();
        let cards: Vec<(Card, u32)> = self.popup_cards().into_iter().map(|c| (c, 255)).collect();
        let width = self.bmp.width as usize;
        let frame = self.bmp.pixels.as_chunks::<4>().0;
        let mut px = vec![0_u32; at[2] as usize * at[3] as usize];
        let mut each = |r: PxRect, f: &mut dyn FnMut(&mut u32, u32, i32, i32)| {
            for y in r[1]..r[1] + r[3] {
                let to = ((y - at[1]) * at[2] + r[0] - at[0]) as usize;
                let from = y as usize * width + r[0] as usize;
                let n = r[2] as usize;
                let row = px[to..to + n].iter_mut().zip(&frame[from..from + n]);
                for (x, (d, o)) in (r[0]..).zip(row) {
                    f(d, u32::from_le_bytes(*o), x, y);
                }
            }
        };
        for (h, tone) in &hosts {
            let Some(r) = meet(*h, at) else { continue };
            // A pixel marked where the tone is not was left out of this paint: no popup's.
            let mark = u32::from(MARK);
            let drawn = |o: u32| o >> 24 != mark || *tone >> 24 == mark;
            let shows = |o: u32| o != *tone && drawn(o);
            each(r, &mut |d, o, _, _| {
                if shows(o) {
                    *d = unblend(*tone, o, 0);
                }
            });
            for (c, level) in &floating {
                for q in card_rows(dui::to_px(c.rect, s), c.radius * s) {
                    if let Some(q) = meet(q, r) {
                        each(q, &mut |d, o, _, _| {
                            if drawn(o) {
                                *d = unblend(*tone, o, *level);
                            }
                        });
                    }
                }
            }
            // A corner's soft pixels hide as much of the element as the card covers of them.
            for (c, level) in cards.iter().chain(&floating) {
                let ([x, y, w, h], radius) = (dui::to_px(c.rect, s), c.radius * s);
                let k = (radius.ceil() as i32).min(w).min(h);
                for (x0, y0) in [
                    (x, y),
                    (x + w - k, y),
                    (x, y + h - k),
                    (x + w - k, y + h - k),
                ] {
                    let Some(q) = meet([x0, y0, k, k], r) else {
                        continue;
                    };
                    each(q, &mut |d, o, px, py| {
                        if shows(o) {
                            let c = frost::card_coverage((x, y, x + w, y + h), radius, px, py);
                            *d = unblend(*tone, o, (c * *level as f32).round() as u32);
                        }
                    });
                }
            }
        }
        for c in self.element_cuts() {
            if let Some(q) = meet(dui::to_px(c, s), at) {
                each(q, &mut |d, _, _, _| *d = 0);
            }
        }
        px.iter().any(|p| *p != 0).then_some(Over { at, px })
    }

    /// Gives the shim the picture the frame just drawn has over the elements, if it changed: before
    /// the elements are cut, so no cut shows without the shadow round it. Refused, the popups are
    /// cut out whole from now on and the frame is drawn for that.
    pub(super) fn shade_send(&mut self) {
        if !std::mem::take(&mut self.shade.changed) {
            return;
        }
        let shown = match &self.shade.over {
            Some(o) => crate::host::dui_shade(o.at, &o.px),
            None => {
                crate::host::dui_shade([0; 4], &[]);
                true
            }
        };
        if !shown {
            crate::host::dui_shade([0; 4], &[]);
            self.shade.over = None;
            self.shade.works = Some(false);
            self.dirty = true;
        }
    }
}

/// For the shots, which have no windows: an element of lines of text, cut and shaded as its window
/// would be, laid on the frame.
#[cfg(test)]
pub(super) fn preview(a: &mut App) {
    let s = a.scale;
    let cuts: Vec<PxRect> = (a.element_cuts().into_iter())
        .map(|r| dui::to_px(r, s))
        .collect();
    let over = a.shade.over.take();
    let (page, text) = (a.skin.pal.page, a.skin.pal.text);
    for (_, at) in a.element_places() {
        let frame = a.bmp.clone();
        let [x, y, w, h] = at.map(|v| v as f32 / s);
        let mut p = Painter::new(&mut a.bmp, &mut a.gfx, s);
        let old = p.clip(Rect::new(x, y, w, h));
        p.fill(Rect::new(x, y, w, h), page);
        for row in 0..(h / 18.0) as i32 {
            let line =
                "A line of the element's own text, which goes on under the shadow. ".repeat(4);
            let cy = y + 12.0 + 18.0 * row as f32;
            p.text(Face::Ui, 13.0, x + 6.0, cy, &line, text, w);
        }
        p.restore(old);
        let stride = a.bmp.width as i32;
        for q in cuts.iter().filter_map(|c| meet(*c, at)) {
            for row in q[1]..q[1] + q[3] {
                let o = ((row * stride + q[0]) * 4) as usize;
                let n = o..o + q[2] as usize * 4;
                a.bmp.pixels[n.clone()].copy_from_slice(&frame.pixels[n]);
            }
        }
    }
    let Some(Over {
        at: [x, y, w, _],
        px,
    }) = over
    else {
        return;
    };
    for (i, top) in px.iter().enumerate() {
        let (cx, cy) = (x + i as i32 % w, y + i as i32 / w);
        let o = ((cy * a.bmp.width as i32 + cx) * 4) as usize;
        for (k, d) in a.bmp.pixels[o..o + 3].iter_mut().enumerate() {
            let under = u32::from(*d) * (255 - (top >> 24));
            *d = ((top >> (8 * k) & 0xff) + (under + 127) / 255) as u8;
        }
    }
}

#[cfg(test)]
#[path = "shade_tests.rs"]
mod tests;
