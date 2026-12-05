//! The title bar mdplay draws (L6, D-033): the prototype's `.tb` row, 32 px of the bars' tone with
//! the app's mark, the window's title (muted, centred) and the three caption buttons, the menu
//! bar's titles in it when the bar has its own row.
//!
//! What is drawn here is the client area; win.rs makes it the caption. It asks `nc_hit` what a
//! point is: the row itself is Windows' caption (dragging, a double click, snapping, the system
//! menu), the maximize button is Windows' maximize button so the snap layouts flyout opens over
//! it, and everything else, minimize and close among them, is mdplay's to handle as any button.

use super::*;
use mdshared_ui::chrome::WinButton;
use mdshared_ui::gfx::Path;

/// The row's height (`.tb`).
pub const CAPTION_H: f32 = 32.0;
/// One caption button's width (`.cap`).
const CAP_W: f32 = 46.0;
/// The mark: 16 px, 12 before it and 10 after (`.tb .appicon`), its corners 4.
const MARK: f32 = 16.0;
const MARK_LEFT: f32 = 12.0;
const MARK_AFTER: f32 = 10.0;
const MARK_RADIUS: f32 = 4.0;
/// Where the menu bar's titles start in the row.
pub(super) const TITLES_X: f32 = MARK_LEFT + MARK + MARK_AFTER;
/// The title's size, and the room either side of the space it is centred in (`.tb .center`).
const TITLE_TEXT: f32 = 12.0;
const TITLE_PAD: f32 = 12.0;
/// The close button's hover, white on Windows' red (`.cap.close:hover`).
const CLOSE_RED: Rgb = [0xc4, 0x2b, 0x1c];
const CLOSE_INK: Rgb = [255, 255, 255];

/// The caption buttons from the left: minimize, maximize (restore), close.
pub(super) const CAP_BUTTONS: [WinButton; 3] = [WinButton::Min, WinButton::Max, WinButton::Close];

/// What Windows is told a point of the window is (`WM_NCHITTEST`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NcHit {
    /// mdplay's own: every control, minimize and close included.
    Client,
    /// The title bar: Windows drags, snaps, maximizes on a double click and shows the system menu.
    Caption,
    /// The maximize button, so that Windows 11 offers its snap layouts over it.
    MaxButton,
}

impl App {
    /// Whether mdplay draws the title bar.
    pub(super) fn custom_caption(&self) -> bool {
        self.skin.titlebar == TitleBar::Custom
    }

    /// The height the title bar takes from the client area: none under Windows' own.
    pub(super) fn caption_h(&self) -> f32 {
        if self.custom_caption() {
            CAPTION_H
        } else {
            0.0
        }
    }

    /// Whether the menu bar's titles are in the title bar: the bar on its own row with the title
    /// bar drawn by mdplay, as the prototype places them (`#tbtitles`).
    pub(super) fn titles_in_caption(&self) -> bool {
        self.custom_caption() && self.skin.menubar == MenuBar::Row
    }

    /// The caption buttons' rectangles, minimize first; empty under Windows' title bar.
    pub(super) fn cap_buttons(&self) -> [Rect; 3] {
        if !self.custom_caption() {
            return [Rect::default(); 3];
        }
        let w = self.w;
        [2.0, 1.0, 0.0].map(|n| Rect::new(w - (n + 1.0) * CAP_W, 0.0, CAP_W, CAPTION_H))
    }

    /// The caption button at a point, if any.
    pub(super) fn cap_at(&self, x: f32, y: f32) -> Option<WinButton> {
        self.cap_buttons()
            .iter()
            .position(|r| r.contains(x, y))
            .map(|i| CAP_BUTTONS[i])
    }

    /// What a point of the client area (device pixels) is to Windows. Only the title bar row is
    /// ever anything but `Client`, and within it only what no title, button or open popup covers.
    pub fn nc_hit(&self, px: i32, py: i32) -> NcHit {
        if !self.custom_caption() {
            return NcHit::Client;
        }
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        if !(0.0..CAPTION_H).contains(&y) || x < 0.0 || x >= self.w {
            return NcHit::Client;
        }
        if self.popup_covers(x, y) {
            return NcHit::Client;
        }
        match self.cap_at(x, y) {
            Some(WinButton::Max) => return NcHit::MaxButton,
            Some(_) => return NcHit::Client,
            None => {}
        }
        if menubar::title_at(&self.title_rects(), x, y).is_some() {
            return NcHit::Client;
        }
        NcHit::Caption
    }

    /// Whether one of mdplay's popups is drawn over a point. The Look dialog is modal and dims
    /// the whole window, the title bar with it: while it is open nothing is the caption, as an
    /// owner window is not while its dialog is up.
    fn popup_covers(&self, x: f32, y: f32) -> bool {
        if self.look_form.is_some() {
            return true;
        }
        let over = |c: &ctxmenu::Cascade| {
            (0..c.levels()).any(|k| c.menu(k).is_some_and(|m| m.rect().contains(x, y)))
        };
        self.ctx.as_ref().is_some_and(over)
            || self.edit_menu.as_ref().is_some_and(|(c, _)| over(c))
            || self.menu.as_ref().is_some_and(|m| m.contains(x, y))
    }

    /// Windows maximized or restored the window: the maximize button shows which.
    pub fn set_maximized(&mut self, on: bool) {
        if self.maximized != on {
            self.maximized = on;
            if self.custom_caption() {
                self.dirty = true;
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn caption_is_maximized(&self) -> bool {
        self.maximized
    }

    /// A caption button was clicked: Windows is asked to do what it says.
    pub(super) fn press_cap(&mut self, b: WinButton) {
        self.pending.push(Action::Window(b));
    }
}

/// The title bar row: the mark, the menu bar's titles when they are there (drawn by the caller),
/// the title centred in what is left before the buttons, and the buttons, each lit by `lit`
/// (0 to 1, its hover fading in) and pressed when `pressed`.
#[allow(clippy::too_many_arguments)] // drawing call: the row's parts, no natural grouping
pub(super) fn paint_caption(
    p: &mut Painter,
    skin: &Skin,
    row: Rect,
    titles_end: f32,
    title: &str,
    buttons: &[Rect; 3],
    lit: [f32; 3],
    maximized: bool,
) {
    let pal = &skin.pal;
    // The mark: a note on the accent (`.appicon`).
    let mark = Rect::new(MARK_LEFT, row.y + (row.h - MARK) / 2.0, MARK, MARK);
    p.rbox(mark, MARK_RADIUS, pal.accent);
    note(p, mark.cx(), mark.cy(), pal.on_accent);
    // The title, muted and centred in the room between the titles and the buttons (`.center`).
    let left = titles_end.max(TITLES_X) + TITLE_PAD;
    let right = buttons[0].x - TITLE_PAD;
    if right > left && !title.is_empty() {
        let room = right - left;
        let w = p.measure(Face::Ui, TITLE_TEXT, title).min(room);
        let x = left + (room - w) / 2.0;
        p.text(Face::Ui, TITLE_TEXT, x, row.cy(), title, pal.muted, room);
    }
    for (i, (r, kind)) in buttons.iter().zip(CAP_BUTTONS).enumerate() {
        if r.w <= 0.0 {
            continue;
        }
        let a = lit[i].clamp(0.0, 1.0);
        let close = kind == WinButton::Close;
        let ink = if a > 0.0 {
            p.fill_a(*r, if close { CLOSE_RED } else { skin.cap_hover }, a);
            if close {
                mix(pal.text, CLOSE_INK, a)
            } else {
                pal.text
            }
        } else {
            pal.text
        };
        cap_glyph(p, kind, maximized, r.cx(), r.cy(), ink);
    }
}

/// A caption button's glyph, 10 px, its strokes 1 px (`.cap svg`).
fn cap_glyph(p: &mut Painter, kind: WinButton, maximized: bool, cx: f32, cy: f32, c: Rgb) {
    let (x, y) = (cx - 5.0, cy - 5.0);
    let w = 1.0;
    match kind {
        WinButton::Min => p.fill(Rect::new(x + 1.0, cy - w / 2.0, 8.0, w), c),
        WinButton::Max if maximized => {
            // Two windows, the back one showing above and to the right of the front.
            frame(p, Rect::new(x + 0.5, y + 2.5, 7.0, 7.0), c);
            let back = Path::new()
                .move_to(x + 2.5, y + 2.5)
                .line_to(x + 2.5, y + 0.5)
                .line_to(x + 9.5, y + 0.5)
                .line_to(x + 9.5, y + 7.5)
                .line_to(x + 7.5, y + 7.5);
            p.stroke_path(&back, w, c, 1.0);
        }
        WinButton::Max => frame(p, Rect::new(x + 1.0, y + 1.0, 8.0, 8.0), c),
        WinButton::Close => {
            let path = Path::new()
                .move_to(x + 1.2, y + 1.2)
                .line_to(x + 8.8, y + 8.8)
                .move_to(x + 8.8, y + 1.2)
                .line_to(x + 1.2, y + 8.8);
            p.stroke_path(&path, w, c, 1.0);
        }
    }
}

/// A 1 px square outline with the prototype's 1.2 px corners.
fn frame(p: &mut Painter, r: Rect, c: Rgb) {
    p.outline(r, 1.2, c);
}

/// The prototype's note (`I.note`, a 16 px drawing shown at 10): a beamed pair of stems, two
/// filled heads.
fn note(p: &mut Painter, cx: f32, cy: f32, c: Rgb) {
    let k = 10.0 / 16.0;
    let at = |x: f32, y: f32| (cx + (x - 8.0) * k, cy + (y - 8.0) * k);
    let (a, b, d, e) = (at(6.0, 12.5), at(6.0, 4.0), at(13.0, 2.5), at(13.0, 11.0));
    let stems = Path::new()
        .move_to(a.0, a.1)
        .line_to(b.0, b.1)
        .line_to(d.0, d.1)
        .line_to(e.0, e.1);
    p.stroke_path(&stems, 2.0 * k, c, 1.0);
    for (x, y) in [at(4.5, 12.5), at(11.5, 11.0)] {
        let r = 2.0 * k;
        p.rbox(Rect::new(x - r, y - r, 2.0 * r, 2.0 * r), r, c);
    }
}

#[cfg(test)]
#[path = "caption_tests.rs"]
mod tests;
