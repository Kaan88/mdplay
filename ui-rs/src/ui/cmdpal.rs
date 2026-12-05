//! The command palette (D-038): every command of foobar2000's main menu in one list, found by
//! typing. The list is the shim's main menus built all at once (`mdp_host_mm_build_all`), each
//! command named by its path ("File › New playlist") with its shortcut beside it; the card, the
//! query box, the ranking, the selection and the scroll are the shared `palette::Palette`. A
//! chosen command runs as a main menu's does, through the kept slot and its generation.
//!
//! It opens from the ☰ menu or Ctrl+Shift+P when foobar2000's own shortcuts left that key alone,
//! and while it is open it has the input, as the Look dialog does: no key reaches the playlist or
//! foobar2000's shortcuts, and a press outside its card closes it.

use super::*;
use crate::host::{CtxKind, CtxRow};
use mdshared_ui::keys::KeyName;
use mdshared_ui::palette::{Entry, Outcome, Palette as CmdPalette};
use mdshared_ui::textfield::EditLabels;

/// The open palette and the generation of the menus its ids name.
pub(super) struct PaletteOpen {
    pub(super) palette: CmdPalette,
    pub(super) generation: u32,
    /// A left press of the palette's is held (its release not yet seen), so a lost one can be
    /// let go of (`palette_let_go`).
    held: bool,
}

impl PaletteOpen {
    pub(super) fn paint(
        &mut self,
        p: &mut Painter,
        pal: &Palette,
        window: Rect,
        title_h: f32,
        caret_on: bool,
        scale: (&theme::ShadowScale, f32),
    ) {
        let (shadow, strength) = scale;
        let palette = &mut self.palette;
        if !popup_shadow::fractional(strength) {
            palette.draw(p, pal, window, title_h, caret_on);
            return;
        }
        let card = palette.layout(window, title_h);
        let edit = if palette.edit_menu_open() {
            // The toolkit draws the query's edit menu internally. Place it without writing
            // pixels so we can save its background even on its first frame or after resize.
            let clip = p.clip(Rect::default());
            palette.draw(p, pal, window, title_h, caret_on);
            p.restore(clip);
            let Some(bounds) = palette.edit_menu_bounds() else {
                palette.draw(p, pal, window, title_h, caret_on);
                return;
            };
            Some((bounds, p.snapshot(bounds)))
        } else {
            None
        };

        // Matches the toolkit palette's frame and stock shadow.
        let mut look = menu::Look::ROUNDED;
        look.radius = 10.0;
        popup_shadow::draw_card(p, card, look, pal.dark, shadow, strength, |p| {
            palette.draw(p, pal, window, title_h, caret_on);
        });
        if let Some((bounds, under)) = edit {
            // Redraw the overlapping part with both shadows in their original order.
            let clip = p.clip(bounds);
            under.restore(p.bmp);
            palette.draw(p, pal, window, title_h, caret_on);
            p.restore(clip);
        }
    }
}

/// Between a command's menus and its name, in its label.
pub(super) const PATH_SEP: &str = " › ";
/// What a checked command shows in its hint.
pub(super) const CHECK: &str = "✓";
/// What the wheel moves the list by, a notch, in logical px.
const WHEEL_PX: f32 = 100.0;

/// The palette's entries from the rows the shim built: a command per entry, named by the menus
/// above it and its own name, its shortcut (after a tab in foobar2000's name) as the hint, greyed
/// when foobar2000 has it disabled, a check before the hint when it is checked. Popups name the
/// path (an empty name is skipped); separators are left out.
pub(super) fn entries(rows: &[CtxRow]) -> Vec<Entry> {
    let mut path: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for r in rows {
        let (name, hint) = match r.label.split_once('\t') {
            Some((n, h)) => (n.trim(), h.trim()),
            None => (r.label.trim(), ""),
        };
        path.truncate(r.depth);
        match r.kind {
            CtxKind::Popup => path.push(name.to_string()),
            CtxKind::Command(id) => {
                if name.is_empty() {
                    continue;
                }
                // A popup with no name is no step of the path.
                let mut label = path
                    .iter()
                    .filter(|p| !p.is_empty())
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(PATH_SEP);
                if !label.is_empty() {
                    label.push_str(PATH_SEP);
                }
                label.push_str(name);
                // A checked item (an option on, the order in use) says so before its shortcut.
                let hint = match (r.checked, hint.is_empty()) {
                    (false, _) => hint.to_string(),
                    (true, true) => CHECK.to_string(),
                    (true, false) => format!("{CHECK}  {hint}"),
                };
                out.push(Entry::new(id, label).hint(hint).enabled(r.enabled));
            }
            CtxKind::Separator => {}
        }
    }
    out
}

impl App {
    /// Whether the palette is open (it then has the input).
    pub fn palette_open(&self) -> bool {
        self.palette.is_some()
    }

    /// Asks for the palette: win.rs builds the main menus and hands them to `show_palette`. Not
    /// while the layout is edited, a dialog is open or something is being dragged.
    pub(super) fn open_palette(&mut self) {
        if self.editing
            || self.look_form.is_some()
            || self.palette.is_some()
            || self.row_dragging()
            || self.pls_dragging()
        {
            return;
        }
        self.rename_commit();
        self.menu = None;
        self.close_context();
        self.close_edit_menu();
        self.bar_leave();
        self.pending.push(Action::PaletteOpen);
        self.dirty = true;
    }

    /// Shows the palette over the menus the shim built under `generation`. False when they hold
    /// no command: the caller releases `generation`.
    pub fn show_palette(&mut self, generation: u32, rows: Vec<CtxRow>) -> bool {
        let list = entries(&rows);
        if list.is_empty() || self.palette.is_some() {
            return false;
        }
        let mut palette = CmdPalette::new();
        palette.set_edit_labels(EditLabels::ENGLISH);
        palette.set_placeholder("Type a command");
        palette.set_entries(list);
        palette.open("");
        self.cancel_scrollbar();
        self.palette = Some(PaletteOpen {
            palette,
            generation,
            held: false,
        });
        self.edit_chip_refresh();
        self.dirty = true;
        true
    }

    /// Closes the palette and lets the shim release its menus.
    pub(super) fn palette_close(&mut self) {
        if let Some(open) = self.palette.take() {
            self.pending.push(Action::CtxClose(open.generation));
            self.edit_chip_refresh();
            self.dirty = true;
        }
    }

    fn palette_outcome(&mut self, out: Outcome) {
        match out {
            Outcome::Chosen(id) => {
                // Only the run is queued: a close before it would release the menus it needs.
                if let Some(open) = self.palette.take() {
                    self.pending.push(Action::CtxRun {
                        generation: open.generation,
                        id,
                    });
                    self.edit_chip_refresh();
                }
                self.dirty = true;
            }
            Outcome::Closed => self.palette_close(),
            Outcome::Redraw | Outcome::QueryChanged => self.dirty = true,
            Outcome::Submitted | Outcome::None | Outcome::Unused => {}
        }
    }

    /// A key while the palette is open. The palette holds the keyboard; only Alt chords it has no
    /// use for (Alt+F4) are left to the system. Ctrl+Shift+P again closes it.
    pub(super) fn palette_key(&mut self, vk: u32, mods: Mods) -> bool {
        const VK_APPS: u32 = 0x5D;
        // The toolkit only exposes Shift+F10 for opening the query's menu at the caret.
        let (vk, mods) = if vk == VK_APPS && !mods.ctrl && !mods.alt {
            (
                bar::VK_F10,
                Mods {
                    shift: true,
                    ..mods
                },
            )
        } else {
            (vk, mods)
        };
        let name = if mods.ctrl && (0x41..=0x5A).contains(&vk) {
            Some(KeyName::Char(char::from(vk as u8).to_ascii_lowercase()))
        } else {
            lookform::key_name(vk)
        };
        let Some(name) = name else {
            return !mods.alt;
        };
        let Some(open) = self.palette.as_mut() else {
            return false;
        };
        // The query box's edit menu, when open, takes every key first (Escape closes it, not the
        // palette); Shift+F10 opens it at the caret.
        match open
            .palette
            .key_with_menu(&name, lookform::key_mods(mods), None, &mut self.gfx)
        {
            Outcome::Unused => {
                if is_opener(vk, mods) {
                    self.palette_close();
                    return true;
                }
                !mods.alt
            }
            out => {
                self.palette_outcome(out);
                true
            }
        }
    }

    /// A typed character: text for the query.
    pub(super) fn palette_char(&mut self, ch: char) -> bool {
        if ch.is_control() {
            return true;
        }
        let s = ch.to_string();
        if let Some(open) = self.palette.as_mut() {
            // An open edit menu drops typed text.
            let out = open.palette.key_with_menu(
                &KeyName::Char(ch),
                Default::default(),
                Some(&s),
                &mut self.gfx,
            );
            self.palette_outcome(out);
        }
        true
    }

    /// The pointer moved: the rows' highlight, the query box's drag (wherever the pointer is
    /// while the button is held) and its open edit menu's rows.
    pub(super) fn palette_pointer(&mut self, x: f32, y: f32) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if self
            .palette
            .as_mut()
            .is_some_and(|o| o.palette.pointer_motion((x, y), now, &mut self.gfx))
        {
            self.dirty = true;
        }
    }

    /// A left press (`clicks` 2 for a double click): in the card it is the palette's; outside it
    /// closes the palette and does nothing else. The query box counts its own clicks (a double
    /// click selects a word, a triple one everything), takes Shift and a press in its padding,
    /// and a press held in it is a drag: the shared pointer route.
    pub(super) fn palette_press(&mut self, x: f32, y: f32, mods: Mods, clicks: u8) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if let Some(open) = self.palette.as_mut() {
            let out = open.palette.pointer_press(
                (x, y),
                lookform::key_mods(mods),
                clicks,
                now,
                &mut self.gfx,
            );
            open.held = true;
            // The rest of a click that closed it or ran a command is not the playlist's.
            self.closing_click = matches!(out, Outcome::Closed | Outcome::Chosen(_));
            self.palette_outcome(out);
        }
    }

    pub(super) fn palette_release(&mut self, x: f32, y: f32) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if let Some(open) = self.palette.as_mut() {
            open.held = false;
            let out = open.palette.pointer_release((x, y), now, &mut self.gfx);
            self.closing_click = matches!(out, Outcome::Closed | Outcome::Chosen(_));
            self.palette_outcome(out);
        }
    }

    /// A right press while the palette is open: on the query box it opens the box's edit menu
    /// (Cut, Copy, Paste, Select all), which the palette draws over its card; outside the card
    /// it closes the palette, as a left press does; elsewhere on the card it does nothing.
    pub(super) fn palette_right_press(&mut self, x: f32, y: f32) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if let Some(open) = self.palette.as_mut() {
            let out = open.palette.secondary_press((x, y), now, &mut self.gfx);
            self.palette_outcome(out);
        }
    }

    /// A left press the window lost (capture taken, a button-up missed): the query box's drag
    /// ends where it is and a pressed row or thumb chooses nothing. Only while a left press of
    /// the palette's is held: `cancel_drag` runs on every move without the button, and the
    /// shared `cancel` also closes the box's edit menu, which a plain move over it must not.
    pub(super) fn palette_let_go(&mut self) {
        let Some(open) = self.palette.as_mut() else {
            return;
        };
        if std::mem::take(&mut open.held) && open.palette.cancel() {
            self.dirty = true;
        }
    }

    /// Closes the query box's edit menu (a press of another button on the card), and lets go
    /// of anything held.
    pub(super) fn palette_cancel(&mut self) {
        if let Some(open) = self.palette.as_mut() {
            open.held = false;
            if open.palette.cancel() {
                self.dirty = true;
            }
        }
    }

    /// When the query box's drag, held past an end of the box, scrolls next: a frame (D-043).
    /// None while nothing is held, so an open palette asks for no frames at rest.
    pub(super) fn palette_next(&self) -> Option<std::time::Instant> {
        self.palette.as_ref()?.palette.text_deadline()
    }

    /// A frame came: the query box's held drag scrolls a step when one is due.
    pub(super) fn palette_frame(&mut self, now: std::time::Instant) {
        if self
            .palette
            .as_mut()
            .is_some_and(|o| o.palette.tick_text(now, &mut self.gfx))
        {
            self.dirty = true;
        }
    }

    pub(super) fn palette_wheel(&mut self, notches: f32) {
        if self
            .palette
            .as_mut()
            .is_some_and(|o| o.palette.wheel(-notches * WHEEL_PX))
        {
            self.dirty = true;
        }
    }

    /// Whether the palette's card is over a point.
    pub(super) fn palette_covers(&self, x: f32, y: f32) -> bool {
        self.palette
            .as_ref()
            .is_some_and(|o| o.palette.contains(x, y))
    }

    /// A key nobody took, neither mdplay's popups nor foobar2000's shortcuts: Ctrl+Shift+P opens
    /// the palette. True when it was used. A menu open when it was pressed has already closed
    /// (`key_down` closes one on a key it has no use for); `open_palette` refuses the rest.
    pub fn key_unclaimed(&mut self, vk: u32, mods: Mods) -> bool {
        // Tab and Ctrl+Tab move between and along the tab strips (D-065).
        if self.tab_keys_unclaimed(vk, mods) {
            return true;
        }
        // The playlist's editing keys, which foobar2000 binds to nothing by default (D-085).
        if self.edit_keys(vk, mods) {
            return true;
        }
        if !is_opener(vk, mods) {
            return false;
        }
        self.open_palette();
        self.pending
            .iter()
            .any(|a| matches!(a, Action::PaletteOpen))
    }
}

/// Ctrl+Shift+P, the key that opens (and closes) the palette.
fn is_opener(vk: u32, mods: Mods) -> bool {
    vk == 0x50 && mods.ctrl && mods.shift && !mods.alt
}

#[cfg(test)]
#[path = "cmdpal_tests.rs"]
mod tests;
