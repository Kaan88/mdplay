//! The shared blink cycle on mdplay's single frame clock. Its deadline is separate from
//! animation (including the user's motion speed), so losing the keyboard can clear it at once.

use super::App;
use mdshared_ui::anim::{Animator, Policy};
use mdshared_ui::settings::Row;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Query,
    Rename,
    Tag,
    /// A saved layout's name in Layout Editing Mode's banner (D-070).
    Name,
    Look(u32),
    Group(usize),
    Hex,
}

#[derive(Default)]
pub(super) struct Blink {
    window: bool,
    period: Option<Option<Duration>>,
    anim: Option<Box<Animator>>,
    field: Option<Field>,
    next: Option<Instant>,
}

impl App {
    fn caret_field(&self) -> Option<Field> {
        if !self.caret.window {
            return None;
        }
        if let Some(form) = &self.group_form {
            return (!form.menu_open()).then_some(Field::Group(form.focus));
        }
        if let Some(f) = &self.look_form {
            if self.look_text_menu.is_some() {
                return None;
            }
            if f.colour_open().is_some() {
                // The form says which stop has the keyboard (D-090).
                return (f.picker_focus() == Some(mdshared_ui::colour_picker::PickerFocus::Hex)
                    && f.picker_layout()
                        .is_some_and(|l| l.hex.w > 0.0 && l.hex.h > 0.0))
                .then_some(Field::Hex);
            }
            if f.popup_open() {
                return None;
            }
            let id = f.focus_id()?;
            let i = f
                .rows()
                .iter()
                .position(|r| matches!(r, Row::Text { id: row, .. } if *row == id))?;
            let (r, body) = (f.control_rect(i), f.body_rect());
            return (r.w > 0.0 && r.y < body.bottom() && r.bottom() > body.y)
                .then_some(Field::Look(id));
        }
        if let Some(open) = &self.palette {
            return (!open.palette.edit_menu_open()).then_some(Field::Query);
        }
        if self.tag_edit.is_some() {
            return self.tag_caret_shown().then_some(Field::Tag);
        }
        if self.rename.is_none() {
            return self.name_caret_shown().then_some(Field::Name);
        }
        let r = self.rename.as_ref()?;
        let (at, within) = self.rename_rect()?;
        (!r.input.menu_open()
            && !r.field.has_selection()
            && at.x < within.right()
            && at.right() > within.x
            && at.y < within.bottom()
            && at.bottom() > within.y)
            .then_some(Field::Rename)
    }

    /// Keyboard focus and visibility together, from win.rs. True if a previous caret deadline
    /// must be disarmed immediately, without waiting for the frame we just invalidated.
    pub fn set_caret_window(&mut self, active: bool) -> bool {
        if self.caret.window == active {
            return false;
        }
        let before = self.caret_field();
        self.caret.window = active;
        let after = self.caret_field();
        self.dirty |= before.is_some() || after.is_some();
        let disarm = self.caret.next.is_some();
        self.caret.clear();
        disarm
    }

    pub fn read_caret_period(&mut self) {
        if !cfg!(test) {
            // Defer the first read until an edit field needs it, even on WM_SETTINGCHANGE.
            let had_period = self.caret.period.take().is_some();
            if had_period && self.caret_field().is_some() {
                self.caret.period = Some(mdshared_ui::platform::caret_blink_time());
                self.reset_caret();
                self.dirty = true;
            }
        }
    }

    #[cfg(test)]
    pub(super) fn caret_period_for_test(&mut self, period: Option<Duration>) {
        self.caret.period = Some(period);
        self.set_caret_window(true);
    }

    pub(super) fn reset_caret(&mut self) {
        if self.caret.next.take().is_some() {
            if let Some(anim) = &mut self.caret.anim {
                anim.forget("caret");
            }
            self.dirty = true;
        }
    }

    pub(super) fn caret_phase(&mut self, now: Instant) -> bool {
        // Unit tests and shots have no keyboard and use a steady caret unless they opt in.
        if cfg!(test) && self.caret.period.is_none() {
            return true;
        }
        let Some(field) = self.caret_field() else {
            self.caret.clear();
            return false;
        };
        let period = self
            .caret
            .period
            .get_or_insert_with(mdshared_ui::platform::caret_blink_time);
        let Some(half) = period.filter(|d| !d.is_zero()) else {
            self.caret.clear();
            return true;
        };
        let anim = self.caret.anim.get_or_insert_with(|| {
            let mut anim = Animator::new();
            anim.set_policy(Policy::Always);
            Box::new(anim)
        });
        if self.caret.field.replace(field) != Some(field) {
            anim.forget("caret");
        }
        // A frame scheduled by the display clock may arrive half a refresh early.
        let at = self
            .caret
            .next
            .filter(|&at| at <= now + self.moving.slack)
            .unwrap_or(now)
            .max(now);
        anim.begin_frame(at);
        let on = anim.blink("caret", half, half);
        self.caret.next = anim.end_frame();
        on
    }

    pub(super) fn caret_next(&self) -> Option<Instant> {
        self.caret
            .next
            .filter(|_| self.caret_field() == self.caret.field)
    }

    pub(super) fn caret_frame(&mut self, now: Instant) {
        self.dirty |= self
            .caret_next()
            .is_some_and(|at| at <= now + self.moving.slack);
    }
}

impl Blink {
    fn clear(&mut self) {
        self.anim = None;
        self.field = None;
        self.next = None;
    }
}
