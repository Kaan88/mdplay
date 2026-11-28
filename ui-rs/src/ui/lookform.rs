//! The Look dialog (D-024): the shared settings form over the window. Every choice applies and is
//! saved as it changes; there is no OK or Cancel. While it is open it takes the pointer, the wheel
//! and the keys, and nothing reaches the window under it.

use super::*;
use mdshared_ui::appearance::AccentFrom;
use mdshared_ui::keys::{KeyName, Mods as KeyMods};
use mdshared_ui::settings::{Form, Outcome, Value};

impl App {
    /// Opens the dialog, built from the look as it is now.
    pub(super) fn open_look(&mut self) {
        self.menu = None;
        self.close_context();
        self.close_edit_menu();
        self.look_form = Some(crate::look::form(&self.look));
        self.look_colour_kept = None;
        self.edit_chip_refresh();
        self.dirty = true;
    }

    /// Whether the dialog is open (it then has the input).
    pub fn look_open(&self) -> bool {
        self.look_form.is_some()
    }

    /// The Look dialog and the command palette take the pointer while they are open: no chip
    /// under them lights (D-055).
    pub(super) fn edit_pointer_modal(&self) -> bool {
        self.look_form.is_some() || self.palette.is_some()
    }

    /// The pointer moved: a held number's value (its pace following Shift), a text drag in a
    /// row or in the colour picker's hex field (wherever the pointer is), the hover.
    pub(super) fn look_pointer(&mut self, x: f32, y: f32, mods: Mods) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(f) = &mut self.look_form else {
            return;
        };
        let out = f.pointer_motion((x, y), key_mods(mods), now, &mut self.gfx);
        self.look_outcome(out);
    }

    /// A left press (`clicks` 2 for Windows' double click). On the shared form's pointer route:
    /// a text row and the colour picker's hex field place the caret by the shaped text, take
    /// Shift, a press in their padding, and count their own clicks (a double click a word, a
    /// triple one everything); every other control answers as `press` does.
    pub(super) fn look_press(&mut self, x: f32, y: f32, mods: Mods, clicks: u8) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let scale = self.scale;
        let Some(f) = &mut self.look_form else {
            return;
        };
        let out = f.pointer_press((x, y), key_mods(mods), clicks, now, &mut self.gfx, scale);
        self.closing_click = matches!(out, Outcome::Closed);
        self.look_outcome(out);
    }

    /// When a text drag held past a field's end scrolls next (a frame, D-043); none while
    /// nothing is held.
    pub(super) fn look_next(&self) -> Option<std::time::Instant> {
        self.look_form.as_ref()?.text_scroll_deadline()
    }

    /// A frame came: a text drag held past a field's end scrolls a step when one is due.
    pub(super) fn look_frame(&mut self, now: std::time::Instant) {
        if self
            .look_form
            .as_mut()
            .is_some_and(|f| f.tick_text_scroll(now, &mut self.gfx))
        {
            self.dirty = true;
        }
    }

    /// Whether the open form has a number value in hand (a drag under way). The form has no
    /// query for it, but `cursor_at` answers `Some(ResizeEw)` all through a drag wherever the
    /// pointer is and `None` off the form otherwise, so a point far off the card is `Some` only
    /// while a value is in hand.
    pub(super) fn look_dragging(&self) -> bool {
        self.look_form
            .as_ref()
            .is_some_and(|f| f.cursor_at(-1.0e6, -1.0e6).is_some())
    }

    /// Whether the open form has a colour picker open in it. Its square and hue strip follow a
    /// held pointer, so the far-off leave point must not reach them (D-048).
    pub(super) fn look_colour_open(&self) -> bool {
        self.look_form
            .as_ref()
            .is_some_and(|f| f.colour_open().is_some())
    }

    /// A press in the dialog that lost its release (capture lost, a button-up missed): the
    /// shared form's `cancel`, so a scrollbar or text drag does not carry on with the button up,
    /// a pressed control does not act and a dropdown's pressed item is not chosen. A value in
    /// hand keeps what it was dragged to, reported as a release reports it.
    pub(super) fn look_cancel(&mut self) {
        if let Some(f) = &mut self.look_form {
            let out = f.cancel();
            self.look_outcome(out);
        }
    }

    pub(super) fn look_release(&mut self, x: f32, y: f32) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(f) = &mut self.look_form else {
            return;
        };
        let out = f.pointer_release((x, y), now, &mut self.gfx);
        self.look_outcome(out);
    }

    pub(super) fn look_wheel(&mut self, x: f32, y: f32, notches: f32) {
        // The form scrolls by logical px, positive towards its end; a notch up is +1.
        if let Some(f) = &mut self.look_form
            && f.wheel(x, y, -notches * 32.0)
        {
            self.dirty = true;
        }
    }

    /// A key while the dialog is open. Printable keys come as characters (`look_char`), and
    /// Ctrl with a letter as that letter, for the text field's select-all and clipboard keys.
    /// The dialog keeps every key, so foobar2000's shortcuts wait until it closes, except the
    /// system's own: F10 and every Alt chord go to Windows alone (Alt+F4, Alt+Space), which is
    /// what false says; win.rs then gives them to `DefWindowProc`, not to foobar2000.
    pub(super) fn look_key(&mut self, vk: u32, mods: Mods) -> bool {
        const VK_F10: u32 = 0x79;
        // F10 and Alt chords (not AltGr, which is Ctrl+Alt and types) are the system's: the
        // form never sees them.
        if vk == VK_F10 || (mods.alt && !mods.ctrl) {
            return false;
        }
        let name = if mods.ctrl && (0x41..=0x5A).contains(&vk) {
            Some(KeyName::Char(char::from(vk as u8).to_ascii_lowercase()))
        } else {
            key_name(vk)
        };
        let Some(name) = name else {
            return true;
        };
        let Some(f) = &mut self.look_form else {
            return false;
        };
        let out = f.key(&name, key_mods(mods), None);
        self.look_outcome(out);
        true
    }

    /// The system's colours changed (`WM_SETTINGCHANGE`): the desktop's accent is read again,
    /// and the look applied if it uses it.
    pub fn system_changed(&mut self) {
        self.set_system_accent(system_accent());
    }

    /// The desktop's accent as now read; the look is applied again when it changed.
    pub(super) fn set_system_accent(&mut self, accent: Option<Rgb>) {
        if accent != self.system_accent {
            self.system_accent = accent;
            self.apply_look();
        }
    }

    /// A typed character while the dialog is open: text for its text field.
    pub(super) fn look_char(&mut self, ch: char) -> bool {
        let Some(f) = &mut self.look_form else {
            return false;
        };
        if ch.is_control() {
            return true;
        }
        let typed = ch.to_string();
        let name = KeyName::Char(ch.to_lowercase().next().unwrap_or(ch));
        let out = f.key(&name, KeyMods::default(), Some(&typed));
        self.look_outcome(out);
        true
    }

    pub(super) fn look_outcome(&mut self, out: Outcome) {
        match out {
            Outcome::None | Outcome::Unused => {}
            Outcome::Action(id @ (crate::look::ID_OPEN_FILE | crate::look::ID_SAVE_FILE)) => {
                self.pending
                    .push(Action::LookFile(id == crate::look::ID_SAVE_FILE));
                self.dirty = true;
            }
            Outcome::Redraw | Outcome::Action(_) => self.dirty = true,
            Outcome::Changed { id, value } => {
                let mut changed = self.look.set(id, &value);
                // A colour given to the Custom accent row, picked or typed, is the accent the
                // user wants: the accent becomes Custom, and the dialog's Accent row says so
                // (D-054). A text that is not a colour changes nothing.
                if id == crate::look::ID_CUSTOM
                    && matches!(&value, Value::Text(t) if crate::look::parse_hex(t).is_some())
                {
                    changed |= self.set_accent(AccentFrom::Custom(self.look.custom));
                }
                if changed {
                    host::look_set(&self.look.to_text());
                    self.apply_look();
                }
                self.dirty = true;
            }
            Outcome::Closed => {
                self.look_form = None;
                self.edit_chip_refresh();
                self.dirty = true;
            }
        }
        self.look_colour_restore();
    }

    /// Follows the Custom accent's picker opening and closing (D-048). It opens on the row's
    /// text, which need not be a colour: a pick then changes the look at once, and a cancel puts
    /// the text back, which `Look::set` ignores when it is not a colour, so the colour the look
    /// had when the picker opened is put back here. Called after every form call that may open
    /// or close a picker.
    fn look_colour_restore(&mut self) {
        // A form that is gone says nothing about its row: a pick already made and saved must not
        // be undone as if the row held no colour.
        if self.look_form.is_none() {
            self.look_colour_kept = None;
            return;
        }
        let open = self
            .look_form
            .as_ref()
            .is_some_and(|f| f.colour_open().is_some());
        if open {
            if self.look_colour_kept.is_none() {
                self.look_colour_kept = Some((self.look.custom, self.look.base.accent));
            }
            return;
        }
        let Some((kept, accent)) = self.look_colour_kept.take() else {
            return;
        };
        // Nothing was picked, or the picks were cancelled: the look holds the colour the picker
        // opened with again. The accent a pick made Custom goes back to what it was (D-054).
        if kept == self.look.custom {
            if self.set_accent(accent) {
                host::look_set(&self.look.to_text());
                self.apply_look();
                self.dirty = true;
            }
            return;
        }
        // A picker closed over a row that holds a colour has put it into the look already.
        let colour = self
            .look_form
            .as_ref()
            .and_then(|f| f.colour(crate::look::ID_CUSTOM));
        if colour.is_some() {
            return;
        }
        self.look.custom = kept;
        self.set_accent(accent);
        host::look_set(&self.look.to_text());
        self.apply_look();
        self.dirty = true;
    }

    /// Makes `accent` the look's accent and shows it in the open dialog's Accent row; true when
    /// it was another. Saving and applying are the caller's.
    fn set_accent(&mut self, accent: AccentFrom) -> bool {
        if self.look.base.accent == accent {
            return false;
        }
        self.look.base.accent = accent;
        if let Some(f) = &mut self.look_form {
            f.set_value(
                crate::look::ID_ACCENT,
                Value::Choice(crate::look::accent_index(accent)),
            );
        }
        true
    }

    /// A look file's text, opened (D-042): it becomes the look, saved and applied, and the open
    /// dialog shows it. False, and nothing changes, when the text is not a look file.
    pub fn open_look_file(&mut self, text: &str) -> bool {
        let Some(look) = crate::look::Look::from_file(text) else {
            return false;
        };
        self.look = look;
        host::look_set(&self.look.to_text());
        self.apply_look();
        if let Some(f) = &mut self.look_form {
            f.set_rows(crate::look::form(&self.look).rows().to_vec());
        }
        self.dirty = true;
        true
    }

    /// The text a look file is saved with: the look as foobar2000 keeps it.
    pub fn look_file_text(&self) -> String {
        self.look.to_text()
    }

    /// Builds the skin from the look, the system's accent and the playing cover's, and tells the
    /// window to colour its title bar when that changed.
    pub(super) fn apply_look(&mut self) {
        let old = self.skin;
        self.skin = self.look.skin(self.system_accent, self.cover_accent());
        let (dark, bar, text) = (self.skin.pal.dark, self.skin.pal.bar, self.skin.pal.text);
        if (dark, bar, text) != (old.pal.dark, old.pal.bar, old.pal.text) {
            self.pending.push(Action::Caption { dark, bar, text });
        }
        if self.skin != old {
            self.dirty = true;
        }
        // The title bar changed hands: Windows is told, and everything under it moved.
        if self.skin.titlebar != old.titlebar {
            self.pending
                .push(Action::Frame(self.skin.titlebar == TitleBar::Custom));
            self.follow_bar_space();
            self.reload_playlist();
        }
        // Cards move the panes in and apart: the layout's dividers widen, and the playlist may
        // show other rows.
        if self.skin.depth != old.depth {
            self.lay.set_gap(self.skin.depth.split_gap());
            self.reload_playlist();
        }
        // The cover column's size or its hiding, from a look file too (D-066).
        self.apply_art_column();
        self.apply_motion();
        // The strip comes or goes with the seek bar's place, its text read or dropped at once.
        if self.skin.seek != old.seek {
            self.read_np(host::pb_state().playing);
        }
        // The open dialog takes the new corners and shadow strength in its next frame.
        if let Some(f) = &mut self.look_form
            && f.set_style(self.look.form_style())
        {
            self.dirty = true;
        }
    }

    /// The accent the playing album's cover gives, once its thumbnail is here; the last one stays
    /// while nothing plays, so stopping does not change the colours.
    fn cover_accent(&self) -> Option<Rgb> {
        self.cover.as_ref().and_then(|(_, c)| *c)
    }

    /// Reads the playing album's cover colours when a new cover arrived, or forgets the last
    /// one when the playing album is known to have none; true when the accent changed. While
    /// its cover is still on its way, the last accent stays.
    pub(super) fn update_cover(&mut self) -> bool {
        // The art column's cover of the playing album, else the playing track's own (D-066).
        // Each read once per album: a key already read changes nothing.
        let same = |k: &str| self.cover.as_ref().is_some_and(|(c, _)| c == k);
        let (key, accent) = if let Some((key, art)) = self.playlist.playing_cover() {
            if same(key) {
                return false;
            }
            let accent =
                art.and_then(|a| mdshared_ui::cover::colors(&a.rgba, a.w, a.h).map(|c| c.accent));
            (key.to_string(), accent)
        } else if let Some((key, accent)) = self.pane_accent() {
            // The pane's cover, its accent read when it arrived (D-066).
            if same(key) {
                return false;
            }
            (key.to_string(), accent)
        } else {
            return false;
        };
        let old = self.cover_accent();
        self.cover = Some((key, accent));
        accent != old
    }
}

pub(super) fn key_mods(m: Mods) -> KeyMods {
    KeyMods {
        ctrl: m.ctrl,
        shift: m.shift,
        alt: m.alt,
        ..KeyMods::default()
    }
}

/// A virtual-key code as the toolkit names it; None for a key the dialog has no use for.
/// Printable keys come as characters through `WM_CHAR`, so they are not named here.
pub(super) fn key_name(vk: u32) -> Option<KeyName> {
    Some(match vk {
        0x09 => KeyName::Tab,
        0x1B => KeyName::Escape,
        0x0D => KeyName::Enter,
        0x08 => KeyName::Backspace,
        0x2E => KeyName::Delete,
        0x24 => KeyName::Home,
        0x23 => KeyName::End,
        0x21 => KeyName::PageUp,
        0x22 => KeyName::PageDown,
        0x25 => KeyName::Left,
        0x26 => KeyName::Up,
        0x27 => KeyName::Right,
        0x28 => KeyName::Down,
        0x20 => KeyName::Space,
        0x70..=0x7B => KeyName::F((vk - 0x6F) as u8),
        _ => return None,
    })
}

/// The dialog drawn over the window, last.
pub(super) fn paint_look(p: &mut Painter, form: Option<&mut Form>, pal: &Palette, w: f32, h: f32) {
    if let Some(f) = form {
        // No caret blink: a blinking caret would need a timer (D-011).
        f.draw(p, pal, Rect::new(0.0, 0.0, w, h), true);
    }
}
