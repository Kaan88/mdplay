//! The main menu's bar (L2, D-028): foobar2000's top-level menus (File, Edit, View, Playback,
//! Library, Help and any a component adds) as titles, drawn as the prototype draws them, on their
//! own row above the toolbar or at the toolbar's start. Hidden by default: Alt shows it, as the
//! prototype's "Hidden (Alt)" and Windows' own hidden menu bars do.
//!
//! Pure: the titles come from the shim once, at start; their menus are the shim's (built when one
//! opens, `host::mm_build`) and are shown by the playlist menu's cascade (`ctxmenu`).

use crate::ctxmenu::auto_access;
use crate::theme::{MenuBar, Skin};
use mdshared_ui::gfx::{Face, Painter, Rect};
use mdshared_ui::menu::{parse_access, same_letter};

/// The bar's own row: the prototype's `.mbrow`.
pub const ROW_H: f32 = 28.0;
/// The titles' text size: the prototype's `.mt`.
pub const TEXT: f32 = 12.5;
/// The room each side of a title's text.
const PAD: f32 = 10.0;
/// Before the first title on the bar's own row.
const ROW_INSET: f32 = 4.0;
/// A title's hover fill is the title less this much at the sides and at the top and bottom
/// (the prototype's `inset: 3px 1px`).
const FILL_X: f32 = 1.0;
const FILL_Y: f32 = 3.0;
/// In the toolbar: where the first title starts (where the buttons started), the titles' height,
/// the room after the last one, and the rule between them and the buttons (`.vsep`, 1 x 20, 4
/// before and 8 after it).
const TOOL_LEFT: f32 = 14.0;
const TOOL_TITLE_H: f32 = 34.0;
const TOOL_GAP: f32 = 6.0;
const SEP_BEFORE: f32 = 4.0;
const SEP_H: f32 = 20.0;
const SEP_AFTER: f32 = 8.0;

/// What the bar takes from the window: a row above the toolbar, and room at the toolbar's start.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Space {
    pub row: f32,
    pub inline: f32,
}

impl Space {
    pub const NONE: Space = Space {
        row: 0.0,
        inline: 0.0,
    };
}

/// The titles and what the keyboard has done to them.
#[derive(Clone, Debug, Default)]
pub struct Bar {
    /// Each title with its access key marked (`&`), foobar2000's own rule over the names.
    labels: Vec<String>,
    /// Each title's width with its padding, rounded up to a whole pixel; empty until `measure`
    /// (the first paint), so starting mdplay loads no font for them.
    widths: Vec<f32>,
    /// Hidden: shown by an Alt press until the next, a click elsewhere or a command.
    pub shown: bool,
    /// The title the keyboard is on while no menu is open (after Alt), lit and underlined.
    pub focus: Option<usize>,
}

impl Bar {
    /// The bar for foobar2000's titles, not yet measured.
    pub fn new(names: &[String]) -> Bar {
        let escaped: Vec<String> = names.iter().map(|n| n.replace('&', "&&")).collect();
        Bar {
            labels: auto_access(&escaped),
            widths: Vec::new(),
            shown: false,
            focus: None,
        }
    }

    /// Whether the titles still need `measure` (never, or not since the scale changed).
    pub fn needs_measure(&self) -> bool {
        self.widths.len() != self.labels.len()
    }

    /// Measures the titles with `p` at their size; `forget` makes the next paint do it again.
    pub fn measure(&mut self, p: &mut Painter) {
        self.widths = self
            .labels
            .iter()
            // Whole pixels, so the titles and a menu joined under one line up exactly.
            .map(|l| (p.measure(Face::Ui, TEXT, &parse_access(l).text) + 2.0 * PAD).ceil())
            .collect();
    }

    /// The scale changed: the titles are measured again at the next paint.
    pub fn forget(&mut self) {
        self.widths.clear();
    }

    pub fn len(&self) -> usize {
        self.labels.len()
    }

    pub fn is_empty(&self) -> bool {
        self.labels.is_empty()
    }

    /// Title `i` as drawn, its access mark taken out.
    #[cfg(test)]
    pub fn title(&self, i: usize) -> Option<String> {
        self.labels.get(i).map(|l| parse_access(l).text)
    }

    /// Title `i`'s label with its access mark, for the tab of a joined menu.
    pub fn label(&self, i: usize) -> Option<&str> {
        self.labels.get(i).map(String::as_str)
    }

    /// Whether the bar's own row shows for `place`: always on its row, while shown or while one of
    /// its menus is open when hidden, never in the toolbar.
    pub fn row_visible(&self, place: MenuBar, menu_open: bool) -> bool {
        !self.is_empty()
            && match place {
                MenuBar::Row => true,
                MenuBar::Hidden => self.shown || menu_open,
                MenuBar::Toolbar => false,
            }
    }

    /// What the bar takes from the window for `place`.
    pub fn space(&self, place: MenuBar, menu_open: bool) -> Space {
        if self.is_empty() {
            return Space::NONE;
        }
        match place {
            MenuBar::Toolbar => Space {
                row: 0.0,
                inline: self.widths.iter().sum::<f32>() + TOOL_GAP + SEP_BEFORE + 1.0 + SEP_AFTER,
            },
            _ if self.row_visible(place, menu_open) => Space {
                row: ROW_H,
                inline: 0.0,
            },
            _ => Space::NONE,
        }
    }

    /// Each title's rectangle: along the bar's row from its top, or in the toolbar whose top is
    /// `tool_y` and height `tool_h`. Empty when the bar is not shown.
    pub fn rects(&self, place: MenuBar, menu_open: bool, tool_y: f32, tool_h: f32) -> Vec<Rect> {
        let (mut x, y, h) = match place {
            MenuBar::Toolbar if !self.is_empty() => (
                TOOL_LEFT,
                tool_y + (tool_h - TOOL_TITLE_H) / 2.0,
                TOOL_TITLE_H,
            ),
            _ if self.row_visible(place, menu_open) => (ROW_INSET, 0.0, ROW_H),
            _ => return Vec::new(),
        };
        self.widths
            .iter()
            .map(|w| {
                let r = Rect::new(x, y, *w, h);
                x += w;
                r
            })
            .collect()
    }

    /// Each title's rectangle along a row from `x`, at `y`, `h` high: the titles in the title
    /// bar mdplay draws (L6). Empty when there are none.
    pub fn rects_from(&self, x: f32, y: f32, h: f32) -> Vec<Rect> {
        let mut x = x;
        self.widths
            .iter()
            .map(|w| {
                let r = Rect::new(x, y, *w, h);
                x += w;
                r
            })
            .collect()
    }

    /// The rule between the titles and the buttons, in the toolbar only.
    pub fn rule(&self, place: MenuBar, tool_y: f32, tool_h: f32) -> Option<Rect> {
        if place != MenuBar::Toolbar || self.is_empty() {
            return None;
        }
        let x = TOOL_LEFT + self.widths.iter().sum::<f32>() + TOOL_GAP + SEP_BEFORE;
        Some(Rect::new(x, tool_y + (tool_h - SEP_H) / 2.0, 1.0, SEP_H))
    }

    /// The title an access key names: the typed character against each title's key, as a menu's
    /// own access keys are matched (the layout's letter, either case).
    pub fn access(&self, typed: char) -> Option<usize> {
        self.labels.iter().position(|l| {
            let parsed = parse_access(l);
            parsed
                .key
                .and_then(|k| parsed.text.get(k).and_then(|s| s.chars().next()))
                .is_some_and(|key| same_letter(key, typed))
        })
    }

    /// Draws the titles in `rects`: `lit` has the hover fill (pointed at, the keyboard's, or its
    /// menu open), and the access keys are underlined while `cues`.
    pub fn draw(&self, p: &mut Painter, skin: &Skin, rects: &[Rect], glow: &[f32], cues: bool) {
        let pal = &skin.pal;
        for (i, (label, r)) in self.labels.iter().zip(rects).enumerate() {
            // How lit the title is: 1 under the pointer or open, on its way there or back (L4).
            let a = glow.get(i).copied().unwrap_or(0.0);
            if a > 0.0 {
                let fill = Rect::new(
                    r.x + FILL_X,
                    r.y + FILL_Y,
                    (r.w - 2.0 * FILL_X).max(0.0),
                    (r.h - 2.0 * FILL_Y).max(0.0),
                );
                p.rbox_a(fill, skin.radius, pal.hover, a);
            }
            draw_label(p, label, *r, pal.text, cues);
        }
    }
}

/// One title's text in `r`, its access key underlined when `cues`; also what a joined menu's tab
/// redraws over the tab.
pub fn draw_label(p: &mut Painter, label: &str, r: Rect, c: mdshared_ui::gfx::Rgb, cues: bool) {
    let parsed = parse_access(label);
    let x = r.x + PAD;
    p.text(Face::Ui, TEXT, x, r.cy(), &parsed.text, c, r.w);
    if cues && let Some(k) = parsed.key {
        p.underline_range(Face::Ui, TEXT, x, r.cy(), &parsed.text, k, c);
    }
}

/// The title under a point.
pub fn title_at(rects: &[Rect], x: f32, y: f32) -> Option<usize> {
    rects.iter().position(|r| r.contains(x, y))
}

/// The Alt key as Windows' menu bars read it, kept apart from the window so it can be tested: what
/// a press, a release and a `WM_SYSCHAR` mean for the bar. win.rs feeds it every key message.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AltKeys {
    /// Alt is down and nothing else has happened since: its release is a tap.
    alone: bool,
    /// foobar2000's shortcuts took the last Alt chord: its character is nobody's.
    chord_taken: bool,
    /// A system key mdplay consumed (F10, an Alt chord): its release is not DefWindowProc's, which
    /// would enter the system menu's invisible mode on F10's.
    eat_up: Option<u32>,
}

/// What `WM_SYSCHAR` is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SysChar {
    /// A title's letter, if one has it (`App::alt_char`); DefWindowProc's otherwise.
    Title,
    /// foobar2000's shortcut took the chord: consumed, so DefWindowProc does not beep.
    Swallow,
}

const VK_MENU: u32 = 0x12;

impl AltKeys {
    /// A key pressed (`WM_KEYDOWN` or `WM_SYSKEYDOWN`); `ctrl`: Ctrl is held, so Alt is AltGr or
    /// a Ctrl+Alt chord, never a tap.
    pub fn down(&mut self, vk: u32, repeat: bool, ctrl: bool) {
        if vk == VK_MENU {
            if !repeat {
                self.alone = !ctrl;
            }
        } else {
            self.alone = false;
        }
        self.chord_taken = false;
    }

    /// A press of any mouse button, the wheel, or the window losing activation: no tap.
    pub fn other_input(&mut self) {
        self.alone = false;
    }

    /// What became of a system key's press: `mdplay` consumed it, or `host`, foobar2000's
    /// shortcuts, took it.
    pub fn sys_down_taken(&mut self, vk: u32, mdplay: bool, host: bool) {
        self.chord_taken = host;
        // A modifier's release is never eaten: Alt's is the tap that closes a menu or leaves the
        // titles, whoever consumed its press.
        let modifier = matches!(vk, 0x10..=0x12 | 0xA0..=0xA5);
        self.eat_up = ((mdplay || host) && !modifier).then_some(vk);
    }

    /// A key released: true when it is Alt's after a tap.
    pub fn up_is_tap(&mut self, vk: u32, ctrl: bool) -> bool {
        vk == VK_MENU && std::mem::take(&mut self.alone) && !ctrl
    }

    /// A key's release: true when its press was consumed and the release is eaten with it.
    pub fn up_eaten(&mut self, vk: u32) -> bool {
        if self.eat_up == Some(vk) {
            self.eat_up = None;
            true
        } else {
            false
        }
    }

    /// `WM_SYSCHAR`: whose the character is.
    pub fn sys_char(&mut self) -> SysChar {
        if std::mem::take(&mut self.chord_taken) {
            SysChar::Swallow
        } else {
            SysChar::Title
        }
    }
}

#[cfg(test)]
mod tests;
