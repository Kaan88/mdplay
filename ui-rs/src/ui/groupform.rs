//! The playlist's title-format editor. Each field owns a toolkit FieldInput, and the
//! draft becomes the saved grouping only when Apply is chosen.
use super::*;
use crate::playlist::view::{Custom, Grouping, SCRIPT_MAX};
use mdshared_ui::keys::KeyName;
use mdshared_ui::overlay;
use mdshared_ui::textfield::{
    EditLabels, FieldArea, FieldColors, FieldHit, FieldInput, FieldOutcome, TextField,
};
use std::time::Instant;

const LABELS: [&str; 4] = [
    "Group by",
    "Group header text",
    "Then group by",
    "Subgroup header text",
];
const PLACEHOLDERS: [&str; 4] = [
    "[%album artist%]",
    "Same as group key",
    "Optional",
    "Same as subgroup key",
];

struct ScriptField {
    text: TextField,
    input: FieldInput,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
    Apply,
    Cancel,
}

pub(super) struct GroupForm {
    fields: [ScriptField; 4],
    pub(super) focus: usize,
    held: Option<Button>,
    pointer: (f32, f32),
}

struct Geometry {
    card: Rect,
    fields: [Rect; 4],
    apply: Rect,
    cancel: Rect,
}

impl Geometry {
    fn new(window: Rect) -> Self {
        let w = (window.w - 24.0).clamp(0.0, 540.0);
        let h = (window.h - 16.0).clamp(0.0, 340.0);
        let card = Rect::new(window.cx() - w * 0.5, window.cy() - h * 0.5, w, h);
        let spacing = ((h - 105.0) / 4.0).clamp(0.0, 53.0);
        let y = card.y + 54.0;
        let fields = std::array::from_fn(|i| {
            Rect::new(
                card.x + 16.0,
                y + i as f32 * spacing + 16.0,
                (w - 32.0).max(0.0),
                (spacing - 16.0).clamp(0.0, 28.0),
            )
        });
        let apply = Rect::new(card.right() - 94.0, card.bottom() - 40.0, 78.0, 30.0);
        let cancel = Rect::new(apply.x - 84.0, apply.y, apply.w, apply.h);
        Self {
            card,
            fields,
            apply,
            cancel,
        }
    }

    fn button(&self, at: (f32, f32)) -> Option<Button> {
        if self.apply.contains(at.0, at.1) {
            Some(Button::Apply)
        } else if self.cancel.contains(at.0, at.1) {
            Some(Button::Cancel)
        } else {
            None
        }
    }

    fn area(&self, i: usize, scale: f32) -> FieldArea {
        let frame = self.fields[i];
        let area = Rect::new(frame.x + 8.0, frame.y, (frame.w - 16.0).max(0.0), frame.h);
        FieldArea::new(
            frame,
            FieldHit {
                area,
                face: Face::Ui,
                size: 13.0,
                scale,
            },
        )
    }
}

impl GroupForm {
    fn new(custom: Custom) -> Self {
        let values = [custom.key, custom.head, custom.sub_key, custom.sub_head];
        Self {
            fields: values.map(|value| {
                let mut text = TextField::new();
                text.set_text(&value);
                text.set_undo(true);
                ScriptField {
                    text,
                    input: FieldInput::new()
                        .labels(EditLabels::ENGLISH)
                        .undo_rows(true),
                }
            }),
            focus: 0,
            held: None,
            pointer: (f32::MIN, f32::MIN),
        }
    }

    pub(super) fn menu_open(&self) -> bool {
        self.fields[self.focus].input.menu_open()
    }

    pub(super) fn dragging(&self) -> bool {
        self.fields[self.focus].input.is_dragging() || self.held.is_some()
    }

    fn invalid_field(&self) -> Option<usize> {
        self.fields
            .iter()
            .position(|field| field.text.text().len() > SCRIPT_MAX)
    }

    pub(super) fn draw(&mut self, p: &mut Painter, skin: &Skin, window: Rect, caret: bool) {
        let pal = &skin.pal;
        let layout = Geometry::new(window);
        let card = layout.card;
        overlay::draw_backdrop(p, pal, window.w, window.h);
        overlay::draw_dialog_card_footer(p, pal, card, skin.radius, None, 50.0);
        let clip = p.clip(card);
        let width = (card.w - 32.0).max(0.0);
        p.text(
            Face::Semibold,
            17.0,
            card.x + 16.0,
            card.y + 22.0,
            "Custom grouping",
            pal.text,
            width,
        );
        p.text(
            Face::Ui,
            12.0,
            card.x + 16.0,
            card.y + 45.0,
            "Adjacent tracks with the same title-format key share a group.",
            pal.muted,
            width,
        );
        let menu = self.menu_open();
        let invalid = self.invalid_field().is_some();
        for (i, field) in self.fields.iter_mut().enumerate() {
            let frame = layout.fields[i];
            let focus = i == self.focus;
            p.text(
                Face::Ui,
                12.0,
                frame.x,
                frame.y - 9.0,
                LABELS[i],
                pal.text,
                width,
            );
            p.frame(
                frame,
                5.0,
                pal.field,
                if field.text.text().len() > SCRIPT_MAX {
                    pal.danger
                } else if focus {
                    pal.accent
                } else {
                    pal.line
                },
            );
            field.text.draw(
                p,
                layout.area(i, p.scale).text().area,
                Face::Ui,
                13.0,
                &FieldColors {
                    text: pal.text,
                    placeholder: pal.muted,
                    selection: pal.accent,
                    caret: pal.text,
                },
                PLACEHOLDERS[i],
                focus,
                caret && !menu,
            );
        }
        if invalid {
            p.text(
                Face::Ui,
                12.0,
                card.x + 16.0,
                layout.apply.cy(),
                &format!("Limit each script to {SCRIPT_MAX} UTF-8 bytes."),
                pal.danger,
                (layout.cancel.x - card.x - 24.0).max(0.0),
            );
        }
        let hover = layout.button(self.pointer);
        for (button, rect, label) in [
            (Button::Cancel, layout.cancel, "Cancel"),
            (Button::Apply, layout.apply, "Apply"),
        ] {
            if invalid && button == Button::Apply {
                overlay::draw_dialog_button_disabled(p, pal, rect, label, true);
                continue;
            }
            overlay::draw_dialog_button(
                p,
                pal,
                rect,
                label,
                button == Button::Apply,
                hover == Some(button),
                self.held == Some(button),
            );
        }
        p.restore(clip);
        self.fields[self.focus]
            .input
            .draw_menu(p, &skin.menu_pal, window);
    }
}

impl App {
    fn group_geometry(&self) -> Geometry {
        Geometry::new(Rect::new(
            0.0,
            0.0,
            self.bmp.width as f32 / self.scale,
            self.bmp.height as f32 / self.scale,
        ))
    }

    pub(super) fn open_group_form(&mut self) {
        self.tag_cancel();
        self.menu = None;
        self.close_context();
        self.close_edit_menu();
        self.files_drag_leave();
        self.column_editor = None;
        self.look_form = None;
        self.look_presets = None;
        self.group_form = Some(GroupForm::new(self.view.custom_seed()));
        self.look_held = false;
        self.look_text_menu = None;
        self.edit_chip_refresh();
        self.dirty = true;
    }

    fn finish_group_form(&mut self, button: Button) {
        if button == Button::Apply
            && let Some(form) = &mut self.group_form
            && let Some(invalid) = form.invalid_field()
        {
            form.fields[form.focus].input.cancel();
            form.focus = invalid;
            self.dirty = true;
            return;
        }
        let Some(form) = self.group_form.take() else {
            return;
        };
        if button == Button::Apply {
            for (i, field) in form.fields.iter().enumerate() {
                self.view.custom.set(i, field.text.text());
            }
            self.view.set_grouping(Grouping::Custom);
            self.apply_grouping();
        }
        self.edit_chip_refresh();
        self.dirty = true;
    }

    pub(super) fn group_cursor(&self, at: (f32, f32)) -> Option<Cursor> {
        let form = self.group_form.as_ref()?;
        let layout = self.group_geometry();
        Some(
            if !form.menu_open()
                && form.fields.iter().enumerate().any(|(i, field)| {
                    field.input.cursor_at(layout.area(i, self.scale), at)
                        == Some(mdshared_ui::cursor::Cursor::Text)
                })
            {
                Cursor::Text
            } else {
                Cursor::Arrow
            },
        )
    }

    pub(super) fn group_press(&mut self, at: (f32, f32), mods: Mods, right: bool) {
        let layout = self.group_geometry();
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(form) = self.group_form.as_mut() else {
            return;
        };
        form.held = None;
        if !form.menu_open() || right {
            if let Some(i) = layout.fields.iter().position(|r| r.contains(at.0, at.1)) {
                if form.focus != i {
                    form.fields[form.focus].input.cancel();
                    form.focus = i;
                }
            } else if !right && !form.menu_open() {
                form.held = layout.button(at);
            }
        }
        let field = &mut form.fields[form.focus];
        let area = layout.area(form.focus, self.scale);
        let out = if right {
            field
                .input
                .secondary_press(&mut field.text, &mut self.gfx, area, at, now)
        } else {
            field.input.press(
                &mut field.text,
                &mut self.gfx,
                area,
                at,
                lookform::key_mods(mods),
                now,
            )
        };
        self.dirty |= out.redraw() || form.held.is_some();
        if out == FieldOutcome::Focus {
            self.reset_caret();
        }
    }

    pub(super) fn group_pointer(&mut self, at: (f32, f32)) {
        let layout = self.group_geometry();
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(form) = self.group_form.as_mut() else {
            return;
        };
        self.dirty |= layout.button(form.pointer) != layout.button(at);
        form.pointer = at;
        let field = &mut form.fields[form.focus];
        self.dirty |= field
            .input
            .pointer_move(
                &mut field.text,
                &mut self.gfx,
                layout.area(form.focus, self.scale),
                at,
                now,
            )
            .redraw();
    }

    pub(super) fn group_release(&mut self, at: (f32, f32)) {
        let layout = self.group_geometry();
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(form) = self.group_form.as_mut() else {
            return;
        };
        let field = &mut form.fields[form.focus];
        self.dirty |= field
            .input
            .release(
                &mut field.text,
                &mut self.gfx,
                layout.area(form.focus, self.scale),
                at,
                now,
            )
            .redraw();
        if let Some(button) = form.held.take() {
            self.dirty = true;
            if layout.button(at) == Some(button) {
                self.finish_group_form(button);
            }
        }
    }

    pub(super) fn group_key(&mut self, key: &KeyName, mods: Mods) -> bool {
        let layout = self.group_geometry();
        let Some(form) = self.group_form.as_mut() else {
            return false;
        };
        let f = &mut form.fields[form.focus];
        let out = f.input.key(
            &mut f.text,
            &mut self.gfx,
            layout.area(form.focus, self.scale),
            key,
            lookform::key_mods(mods),
            None,
        );
        self.dirty |= out.redraw();
        if !out.taken() {
            match key {
                KeyName::Escape => self.finish_group_form(Button::Cancel),
                KeyName::Enter if !mods.ctrl && !mods.alt => self.finish_group_form(Button::Apply),
                KeyName::Tab => {
                    f.input.cancel();
                    form.focus = (form.focus + if mods.shift { 3 } else { 1 }) % form.fields.len();
                    self.dirty = true;
                }
                _ => {}
            }
        }
        self.reset_caret();
        true
    }

    pub(super) fn group_text(&mut self, ch: char) -> bool {
        let Some(form) = self.group_form.as_mut() else {
            return false;
        };
        if !ch.is_control() {
            let f = &mut form.fields[form.focus];
            self.dirty |= f
                .input
                .text(&mut f.text, ch.encode_utf8(&mut [0; 4]))
                .redraw();
        }
        true
    }

    pub(super) fn group_cancel_press(&mut self) {
        if let Some(form) = self.group_form.as_mut() {
            self.dirty |= form.held.take().is_some();
            self.dirty |= form.fields[form.focus].input.cancel();
        }
    }

    pub(super) fn group_other_press(&mut self, at: (f32, f32)) -> bool {
        let Some(form) = self.group_form.as_mut() else {
            return false;
        };
        self.dirty |= form.held.take().is_some();
        self.dirty |= form.fields[form.focus].input.other_press(at).redraw();
        true
    }

    pub(super) fn group_wheel(&mut self, at: (f32, f32), dy: f32) {
        if let Some(form) = self.group_form.as_mut() {
            self.dirty |= form.fields[form.focus].input.wheel(at, dy).redraw();
        }
    }

    pub(super) fn group_deadline(&self) -> Option<Instant> {
        let form = self.group_form.as_ref()?;
        form.fields[form.focus].input.deadline()
    }

    pub(super) fn group_tick(&mut self, now: Instant) {
        let layout = self.group_geometry();
        if let Some(form) = self.group_form.as_mut() {
            let f = &mut form.fields[form.focus];
            self.dirty |= f
                .input
                .tick(
                    &mut f.text,
                    &mut self.gfx,
                    layout.area(form.focus, self.scale),
                    now,
                )
                .redraw();
        }
    }
}

#[cfg(test)]
#[path = "groupform_tests.rs"]
mod tests;
