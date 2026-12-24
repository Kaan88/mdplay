//! F2 edits the raw tag over the focused playlist row (D-182).

use super::*;
use mdshared_ui::keys::KeyName;
use mdshared_ui::textfield::{EditLabels, FieldArea, FieldColors, FieldHit, FieldInput, TextField};

#[cfg(test)]
#[path = "tag_edit_tests.rs"]
mod tests;

pub(super) const UNWRITABLE: &str =
    "Tag editing needs a writable local file for every selected track.";
pub(super) const NEEDS_PROPERTIES: &str = "Field has several values. Edit it in Properties.";
const WRITE_FAILED: &str = "Foobar2000 could not start the tag update.";
const VALUE_TOO_LONG: &str = "This tag is too long to edit here.";
const FIELD_PAD: f32 = 5.0;
const BATCH_TEXT_SIZE: f32 = 11.0;
const BATCH_GAP: f32 = 8.0;
const BATCH_INPUT_WIDTH: f32 = 64.0;

fn valid_tag_value(value: &str) -> bool {
    value.len() < host::FIELD_MAX && !value.contains(['\0', '\r', '\n'])
}

struct BatchLabel {
    text: String,
    width: f32,
}

pub(super) struct TagEdit {
    row: usize,
    col: usize,
    original: String,
    mixed: bool,
    clear_mixed: bool,
    batch: Option<BatchLabel>,
    field: TextField,
    pub(super) input: FieldInput,
}

impl App {
    pub(super) fn start_tag_edit(&mut self) -> bool {
        if !self.playlist_keys {
            return false;
        }
        let Some((list, row)) = self.playlist_rect().zip(self.playlist.focus()) else {
            return false;
        };
        if self.playlist.item_row(row).is_none() || list.h < playlist::ROW_H {
            return true;
        }
        let cols = self.playlist.columns();
        let col = self
            .tag_column
            .as_ref()
            .and_then(|id| cols.iter().position(|c| &c.id == id))
            .or_else(|| cols.iter().position(|c| c.id == "title"));
        let Some((col, field)) = col.and_then(|i| cols[i].edit_field().map(|f| (i, f))) else {
            return false;
        };
        if !self
            .playlist
            .spans(list)
            .get(col)
            .is_some_and(|s| s.1 >= 12.0)
        {
            return false;
        }
        let read = match host::pl_field_begin(&field) {
            Ok(read) if read.count != 0 => read,
            refusal => {
                self.playlist_note = Some(if refusal == Err(host::FIELD_NEEDS_PROPERTIES) {
                    NEEDS_PROPERTIES
                } else {
                    UNWRITABLE
                });
                self.dirty = true;
                return true;
            }
        };
        self.playlist_note = None;
        self.playlist.reveal(list);
        let mut text = TextField::new();
        text.set_text(&read.value);
        text.select_all();
        let batch = (read.count > 1).then(|| {
            let text = format!("Editing {} tracks", read.count);
            let width = self.text_w(Face::Ui, BATCH_TEXT_SIZE, &text);
            BatchLabel { text, width }
        });
        self.tag_edit = Some(Box::new(TagEdit {
            row,
            col,
            original: read.value,
            mixed: read.multiple,
            clear_mixed: false,
            batch,
            field: text,
            input: FieldInput::new().labels(EditLabels::ENGLISH),
        }));
        self.dirty = true;
        true
    }

    pub(crate) fn tag_cancel(&mut self) {
        if let Some(mut edit) = self.tag_edit.take() {
            edit.input.cancel();
            host::pl_field_end();
            self.dirty = true;
        }
    }

    fn tag_commit(&mut self) {
        if self.tag_area().is_none() {
            self.tag_cancel();
            return;
        }
        let Some(mut edit) = self.tag_edit.take() else {
            return;
        };
        edit.input.cancel();
        let value = edit.field.text();
        if value == edit.original && !(edit.clear_mixed && value.is_empty()) {
            host::pl_field_end();
        } else if !valid_tag_value(value) {
            self.playlist_note = Some(VALUE_TOO_LONG);
            host::pl_field_end();
        } else {
            self.pending.push(Action::PlFieldCommit(value.to_owned()));
        }
        self.dirty = true;
    }

    pub(crate) fn tag_write_done(&mut self, answer: i32) {
        if answer <= 0 {
            self.playlist_note = Some(match answer {
                0 => UNWRITABLE,
                host::FIELD_NEEDS_PROPERTIES => NEEDS_PROPERTIES,
                _ => WRITE_FAILED,
            });
            self.dirty = true;
        }
    }

    pub(super) fn tag_area(&self) -> Option<FieldArea> {
        let edit = self.tag_edit.as_ref()?;
        let list = self.playlist_rect()?;
        let row = self.playlist.item_rect(list, edit.row)?;
        let spans = self.playlist.spans(list);
        let (mut x, mut w) = *spans.get(edit.col)?;
        let y = (row.y + 1.0).max(list.y);
        let h = (row.bottom() - 1.0).min(list.bottom()) - y;
        if w < 12.0 || h <= 0.0 {
            return None;
        }
        let label_room = if let Some(batch) = &edit.batch {
            let (right_x, right_w) = *spans.last()?;
            let right = right_x + right_w;
            let label_room = batch.width.ceil() + BATCH_GAP + 1.0;
            // A narrow track-number cell can borrow space on the same row for the count.
            w = w
                .max(BATCH_INPUT_WIDTH + label_room + 2.0 * FIELD_PAD)
                .min(right - list.x);
            x = x.min(right - w);
            label_room.min((w - 2.0 * FIELD_PAD - 12.0).max(0.0))
        } else {
            0.0
        };
        let frame = Rect::new(x, y, w, h);
        Some(FieldArea::new(
            frame,
            FieldHit {
                area: Rect::new(x + FIELD_PAD, y, w - 2.0 * FIELD_PAD - label_room, h),
                face: Face::Ui,
                size: 12.0,
                scale: self.scale,
            },
        ))
    }

    pub(super) fn tag_cursor(&self, at: (f32, f32)) -> Option<Cursor> {
        let edit = self.tag_edit.as_ref()?;
        Some(
            if !edit.input.menu_open()
                && (edit.input.is_dragging() || self.tag_area().is_some_and(|a| a.contains(at)))
            {
                Cursor::Text
            } else {
                Cursor::Arrow
            },
        )
    }

    pub(super) fn tag_press(&mut self, at: (f32, f32), mods: Mods, right: bool) -> bool {
        let area = self.tag_area();
        let Some(edit) = &mut self.tag_edit else {
            return false;
        };
        let Some(area) = area.filter(|a| a.contains(at) || edit.input.menu_open()) else {
            self.tag_cancel();
            return false;
        };
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        self.dirty |= std::mem::take(&mut edit.clear_mixed);
        let out = if right {
            edit.input
                .secondary_press(&mut edit.field, &mut self.gfx, area, at, now)
        } else {
            edit.input.press(
                &mut edit.field,
                &mut self.gfx,
                area,
                at,
                lookform::key_mods(mods),
                now,
            )
        };
        self.dirty |= out.redraw();
        true
    }

    pub(super) fn tag_pointer(&mut self, at: (f32, f32), release: bool, left_down: bool) -> bool {
        let area = self.tag_area();
        let Some(edit) = &mut self.tag_edit else {
            return false;
        };
        if !release && !left_down && edit.input.is_dragging() {
            self.dirty |= edit.input.cancel();
        }
        if let Some(area) = area {
            let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
            let out = if release {
                edit.input
                    .release(&mut edit.field, &mut self.gfx, area, at, now)
            } else {
                edit.input
                    .pointer_move(&mut edit.field, &mut self.gfx, area, at, now)
            };
            self.dirty |= out.redraw();
        }
        true
    }

    pub(super) fn tag_let_go(&mut self) {
        if let Some(edit) = &mut self.tag_edit
            && edit.input.is_dragging()
        {
            edit.input.cancel();
            self.dirty = true;
        }
    }

    pub(super) fn tag_wheel(&mut self, at: (f32, f32), notches: f32) -> bool {
        let Some(edit) = &mut self.tag_edit else {
            return false;
        };
        let out = edit.input.wheel(at, -notches * 32.0);
        self.dirty |= out.redraw();
        if out.taken() {
            return true;
        }
        self.tag_cancel();
        false
    }

    pub(super) fn tag_other_press(&mut self, at: (f32, f32)) -> bool {
        let Some(edit) = &mut self.tag_edit else {
            return false;
        };
        let out = edit.input.other_press(at);
        self.dirty |= out.redraw();
        if out.taken() {
            return true;
        }
        self.tag_cancel();
        false
    }

    pub(super) fn tag_key(&mut self, vk: u32, mods: Mods) -> bool {
        let area = self.tag_area();
        let Some(edit) = &mut self.tag_edit else {
            return false;
        };
        if vk == 0x1b {
            self.tag_cancel();
            return true;
        }
        if mods.alt && !mods.ctrl {
            self.tag_cancel();
            return false;
        }
        // An empty draft is the initial state for different values. Require a
        // separate Delete there, and make the pending removal visible before Enter.
        if vk != 0x0d && !edit.input.menu_open() {
            let clear =
                vk == 0x2e && mods == Mods::NONE && edit.mixed && edit.field.text().is_empty();
            self.dirty |= edit.clear_mixed != clear;
            edit.clear_mixed = clear;
            if clear {
                return true;
            }
        }
        let menu_key = vk == 0x5d || (vk == 0x79 && mods.shift);
        let key = if menu_key {
            Some(KeyName::F(10))
        } else if mods.ctrl && (0x41..=0x5a).contains(&vk) {
            Some(KeyName::Char(char::from(vk as u8).to_ascii_lowercase()))
        } else {
            lookform::key_name(vk)
        };
        if let (Some(area), Some(key)) = (area, &key) {
            let mut mods = lookform::key_mods(mods);
            mods.shift |= menu_key;
            let out = edit
                .input
                .key(&mut edit.field, &mut self.gfx, area, key, mods, None);
            self.dirty |= out.redraw();
            if out.taken() {
                return true;
            }
        }
        if key == Some(KeyName::Enter) && mods == Mods::NONE {
            self.tag_commit();
        }
        true
    }

    pub(super) fn tag_char(&mut self, ch: char) -> bool {
        let Some(edit) = &mut self.tag_edit else {
            return false;
        };
        if !ch.is_control() {
            edit.clear_mixed = false;
            self.dirty |= edit.input.text(&mut edit.field, &ch.to_string()).redraw();
        }
        true
    }

    pub(super) fn tag_caret_shown(&self) -> bool {
        self.tag_edit
            .as_ref()
            .is_some_and(|e| !e.field.has_selection() && !e.input.menu_open())
            && self.tag_area().is_some()
    }

    pub(super) fn tag_menu_open(&self) -> bool {
        self.tag_edit.as_ref().is_some_and(|e| e.input.menu_open())
    }

    pub(super) fn tag_next(&self) -> Option<Instant> {
        self.tag_edit.as_ref()?.input.deadline()
    }

    pub(super) fn tag_frame(&mut self, now: Instant) {
        if let Some(area) = self.tag_area()
            && let Some(edit) = &mut self.tag_edit
        {
            self.dirty |= edit
                .input
                .tick(&mut edit.field, &mut self.gfx, area, now)
                .redraw();
        }
    }
}

pub(super) fn paint(
    p: &mut Painter,
    edit: &mut TagEdit,
    area: FieldArea,
    skin: &Skin,
    caret: bool,
) {
    let pal = &skin.pal;
    let frame = area.frame();
    let clip = p.clip(frame);
    p.frame(frame, skin.radius.min(4.0), pal.page, pal.accent);
    let colors = FieldColors {
        text: pal.text,
        placeholder: pal.muted,
        selection: pal.accent,
        caret: pal.text,
    };
    let text = area.text();
    let placeholder = if edit.clear_mixed {
        "Clear on Enter"
    } else if edit.mixed {
        "Multiple values"
    } else {
        ""
    };
    edit.field.draw(
        p,
        text.area,
        text.face,
        text.size,
        &colors,
        placeholder,
        true,
        caret,
    );
    if let Some(batch) = &edit.batch {
        let right = frame.right() - FIELD_PAD;
        let room = (right - text.area.right() - BATCH_GAP).max(0.0);
        p.text(
            Face::Ui,
            BATCH_TEXT_SIZE,
            right - batch.width.min(room),
            frame.cy(),
            &batch.text,
            pal.muted,
            room,
        );
    }
    p.restore(clip);
}
