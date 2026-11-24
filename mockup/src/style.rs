//! The mockup's three looks for the owner to compare (View > Style): square and flat, slightly
//! rounded, and raised with shadows. Each sets the shared menu's look (`menu::Look`, branch
//! `wk/menulook` of markdown-shared-rs) and the radius of the toolbar's controls. "Depth" (View >
//! Depth) is apart from the style: light from above on the bars, a shadow the toolbar casts on
//! the panes, sunken fields and raised buttons.
//!
//! The join: an open menu hangs from the control or the title that opened it, flush with its
//! bottom edge, and the two are drawn as one piece: the control in the menu's colour with the
//! menu's line round its top and sides, the menu's line opened under it, and the menu's corner
//! square where the control stands on it.

use crate::theme::{BAR, BG, HOVER, PRESS};
use mdshared_ui::gfx::{Painter, Rect, Rgb, mix, rgb};
use mdshared_ui::menu::Look;
use mdshared_ui::theme::Palette;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Flat,
    Soft,
    Raised,
}

pub const ALL: [Style; 3] = [Style::Flat, Style::Soft, Style::Raised];

static STYLE: AtomicU8 = AtomicU8::new(1);
static DEPTH: AtomicBool = AtomicBool::new(true);

const WHITE: Rgb = rgb(0xffffff);
const BLACK: Rgb = rgb(0x000000);

/// For scripted shots: MDPLAY_MOCKUP_STYLE=flat|soft|raised, MDPLAY_MOCKUP_DEPTH=0|1.
pub fn init_from_env() {
    match std::env::var("MDPLAY_MOCKUP_STYLE").as_deref() {
        Ok("flat") => set(Style::Flat),
        Ok("raised") => set(Style::Raised),
        Ok("soft") => set(Style::Soft),
        _ => {}
    }
    if let Ok(v) = std::env::var("MDPLAY_MOCKUP_DEPTH") {
        set_depth(v.trim() != "0");
    }
}

pub fn current() -> Style {
    match STYLE.load(Ordering::Relaxed) {
        0 => Style::Flat,
        2 => Style::Raised,
        _ => Style::Soft,
    }
}

pub fn set(s: Style) {
    STYLE.store(s as u8, Ordering::Relaxed);
}

pub fn depth() -> bool {
    DEPTH.load(Ordering::Relaxed)
}

pub fn set_depth(on: bool) {
    DEPTH.store(on, Ordering::Relaxed);
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Flat => "Square and flat",
            Style::Soft => "Slightly rounded",
            Style::Raised => "Raised, with shadows",
        }
    }

    /// The menus' look.
    pub fn menu_look(self) -> Look {
        match self {
            Style::Flat => Look::FLAT,
            Style::Soft => {
                let mut l = Look::FLAT;
                l.radius = 4.0;
                l.row = 28.0;
                l.inset = 4.0;
                l.hover_radius = 3.0;
                l.gap = 1.0;
                l
            }
            Style::Raised => {
                let mut l = Look::ROUNDED;
                l.radius = 6.0;
                l.row = 30.0;
                l.hover_radius = 4.0;
                l
            }
        }
    }

    /// The radius of the toolbar's buttons' highlight and of the order field (mdplay's own is 6).
    pub fn radius(self) -> f32 {
        match self {
            Style::Flat => 0.0,
            Style::Soft => 4.0,
            Style::Raised => 6.0,
        }
    }
}

pub fn menu_look() -> Look {
    current().menu_look()
}

pub fn radius() -> f32 {
    current().radius()
}

// ---- depth ----

/// A bar's background: flat `BAR`, or with depth lit from above, a little lighter at its top.
pub fn fill_bar(p: &mut Painter, r: Rect) {
    if !depth() {
        p.fill(r, BAR);
        return;
    }
    let top = mix(BAR, WHITE, 0.075);
    let px = p.px();
    let rows = (r.h / px).ceil().max(1.0) as usize;
    for i in 0..rows {
        let t = i as f32 / rows as f32;
        let y = r.y + i as f32 * px;
        p.fill(
            Rect::new(r.x, y, r.w, px.min(r.bottom() - y)),
            mix(top, BAR, t),
        );
    }
    // The lit top edge.
    p.fill(Rect::new(r.x, r.y, r.w, px), mix(BAR, WHITE, 0.13));
}

/// The shadow a bar casts down (or up, `up`) onto what is under its edge at `y`.
pub fn cast(p: &mut Painter, x: f32, w: f32, y: f32, up: bool) {
    if !depth() {
        return;
    }
    let steps: &[f32] = &[0.55, 0.38, 0.25, 0.15, 0.08, 0.04, 0.015];
    let px = p.px();
    for (i, a) in steps.iter().enumerate() {
        let off = i as f32 * px;
        let yy = if up { y - px - off } else { y + off };
        p.fill_a(Rect::new(x, yy, w, px), BLACK, *a);
    }
}

/// A toolbar button's highlight: flat, or with depth a little lit at its top and shaded at its
/// foot when hovered, and pressed in (shaded at its top) when held or open.
pub fn button(p: &mut Painter, r: Rect, pressed: bool) {
    let rad = radius();
    if depth() && !pressed && current() == Style::Raised {
        p.shadow(r, rad, true);
    }
    p.rbox(r, rad, if pressed { PRESS } else { HOVER });
    if !depth() {
        return;
    }
    let px = p.px();
    let inner = Rect::new(r.x + rad.min(3.0), r.y, r.w - 2.0 * rad.min(3.0), px);
    let foot = Rect::new(inner.x, r.bottom() - px, inner.w, px);
    if pressed {
        p.fill_a(inner, BLACK, 0.35);
        p.fill_a(Rect::new(inner.x, inner.y + px, inner.w, px), BLACK, 0.15);
    } else {
        p.fill_a(inner, WHITE, 0.10);
        p.fill_a(foot, BLACK, 0.25);
    }
}

/// A field (the order field): with depth, sunk into the bar, shaded under its top line.
pub fn field(p: &mut Painter, r: Rect, fill: Rgb, line: Rgb) {
    let rad = radius();
    p.frame(r, rad, fill, line);
    if !depth() {
        return;
    }
    let px = p.px();
    let w = r.w - 2.0 * rad.max(px);
    let x = r.x + rad.max(px);
    p.fill_a(Rect::new(x, r.y + px, w, px), BLACK, 0.45);
    p.fill_a(Rect::new(x, r.y + 2.0 * px, w, px), BLACK, 0.2);
    // The bar's light catches the field's lower lip.
    p.fill_a(Rect::new(x, r.bottom(), w, px), WHITE, 0.06);
}

/// A tab strip's ground (the layout's tab stacks): flat, or lit from above as the bars are.
pub fn fill_strip(p: &mut Painter, r: Rect) {
    fill_bar(p, r);
}

/// The active tab, joined to its pane below: with depth, its top edge lit.
pub fn active_tab(p: &mut Painter, r: Rect) {
    p.fill(r, BG);
    if depth() {
        let px = p.px();
        p.fill(Rect::new(r.x, r.y, r.w, px), mix(BG, WHITE, 0.10));
        p.fill_a(Rect::new(r.x - px, r.y, px, r.h), BLACK, 0.5);
        p.fill_a(Rect::new(r.right(), r.y, px, r.h), BLACK, 0.5);
    }
}

// ---- the join ----

/// Before the menu is drawn: the shadow of the control the menu hangs from, in a style with
/// shadows, so the two cast one shadow.
pub fn join_under(p: &mut Painter, pal: &Palette, tab: Rect) {
    let look = menu_look();
    if look.shadow {
        p.shadow(tab, look.radius, pal.dark);
    }
}

/// After the menu is drawn: `tab` (the open title or control) in the menu's colour with the
/// menu's line round its top and sides, rounded at the top as the menu is, joined to `menu`
/// (the menu's rectangle, flush under it). Nothing is drawn when the menu is not flush under
/// the tab (it was flipped above it, or pushed sideways off it). The caller then draws the
/// tab's label or icon again over it.
pub fn join_over(p: &mut Painter, pal: &Palette, tab: Rect, menu: Rect) -> bool {
    if (menu.y - tab.bottom()).abs() > 0.5
        || menu.x > tab.x + 0.5
        || menu.right() < tab.right() - 0.5
    {
        return false;
    }
    let r = menu_look().radius;
    let px = p.px();
    // The tab, open at its foot: its frame drawn taller and cut at the menu's top.
    let clip = p.clip(Rect::new(tab.x, tab.y, tab.w, menu.y - tab.y));
    p.frame(
        Rect::new(tab.x, tab.y, tab.w, tab.h + r + 4.0),
        r,
        pal.popup,
        pal.popup_line,
    );
    p.restore(clip);
    // The seam: the menu's line under the tab opened.
    p.fill(
        Rect::new(tab.x + px, menu.y, tab.w - 2.0 * px, px),
        pal.popup,
    );
    // The corner the tab stands on, made square.
    let side = r + px;
    if (tab.x - menu.x).abs() < 0.5 {
        p.fill(Rect::new(menu.x, menu.y, side, side), pal.popup);
        p.fill(Rect::new(menu.x, menu.y, px, side), pal.popup_line);
    }
    if (tab.right() - menu.right()).abs() < 0.5 {
        p.fill(
            Rect::new(menu.right() - side, menu.y, side, side),
            pal.popup,
        );
        p.fill(
            Rect::new(menu.right() - px, menu.y, px, side),
            pal.popup_line,
        );
    }
    true
}
