//! The column draft uses the same Form input, edit menu and caret routes as Look.
//! The live playlist sees only the final validated model.
use super::*;
use crate::playlist::columns::{self, Align, Col, Columns, Width, cstring};
use mdshared_ui::{
    menu::ChipTone,
    settings::{Form, Outcome, Row, Value},
    textfield::EditLabels,
};

const PICK: u32 = 301;
const SHOW: u32 = 302;
const LEFT: u32 = 303;
const RIGHT: u32 = 304;
const ADD: u32 = 305;
const DELETE: u32 = 306;
const RESET: u32 = 307;
const APPLY: u32 = 308;
const NAME: u32 = 309;
const SCRIPT: u32 = 310;
const SORT: u32 = 311;
const ALIGN: u32 = 312;
const FLEX: u32 = 313;
const SIZE: u32 = 314;
const CANCEL: u32 = 315;
const KEEP: u32 = 316;

pub(super) struct Editor {
    model: Columns,
    baseline: Columns,
    confirming: Option<usize>,
    selected: usize,
    available: bool,
    widths: Vec<String>,
}
fn width(c: &Col) -> String {
    match c.width {
        Width::Fixed(n) | Width::Flex(n) => n.to_string(),
    }
}
fn stock(c: &Col) -> bool {
    columns::STOCK_IDS.contains(&c.id.as_str()) || c.is_rating()
}
impl Editor {
    fn new(mut model: Columns, selected: usize, available: bool) -> Self {
        if model.get("rating").is_none()
            && model.cols.len() < columns::MAX_COLUMNS
            && let Some(rating) = Col::stock("rating")
        {
            model.cols.push(rating);
        }
        let widths = model.cols.iter().map(width).collect();
        Self {
            baseline: model.clone(),
            confirming: None,
            model,
            selected,
            available,
            widths,
        }
    }
    fn dirty(&self) -> bool {
        self.baseline != self.model
            || self
                .widths
                .iter()
                .zip(&self.model.cols)
                .any(|(draft, col)| *draft != width(col))
    }
    fn form(&self) -> Form {
        let names: Vec<_> = self
            .model
            .cols
            .iter()
            .enumerate()
            .map(|(i, c)| {
                format!(
                    "{}. {}{}",
                    i + 1,
                    if c.name.is_empty() {
                        "Playing"
                    } else {
                        &c.name
                    },
                    if c.shown { "" } else { " (hidden)" }
                )
            })
            .collect();
        let labels = names.iter().map(String::as_str).collect::<Vec<_>>();
        let c = &self.model.cols[self.selected];
        let mut rows = vec![
            Row::header("Columns"),
            Row::choice(PICK, "Selected column", &labels, self.selected),
            Row::toggle(SHOW, "Show in playlist", c.shown).help(if !self.available {
                "Rating requires Playback Statistics (foo_playcount)."
            } else {
                "Up to 16 text columns can be shown."
            }),
            Row::action(LEFT, "Move toward the start", "Move left"),
            Row::action(RIGHT, "Move toward the end", "Move right"),
            Row::action(ADD, "Custom column", "Add"),
            Row::action(DELETE, "Remove selected custom column", "Delete"),
            Row::action(RESET, "Restore stock columns", "Reset"),
            Row::action(CANCEL, "Discard changes", "Cancel"),
            Row::header("Format"),
        ];
        if !stock(c) {
            rows.extend([
                Row::text(NAME, "Title", c.name.clone()),
                Row::text(SCRIPT, "Display script", c.script.to_string_lossy())
                    .help("Use foobar2000 title formatting."),
                Row::text(
                    SORT,
                    "Sort script",
                    c.sort
                        .as_ref()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                )
                .help("Leave empty to sort by the display script."),
            ]);
        }
        rows.extend([
            Row::choice(
                ALIGN,
                "Alignment",
                &["Left", "Centre", "Right"],
                match c.align {
                    Align::Left => 0,
                    Align::Center => 1,
                    Align::Right => 2,
                },
            ),
            Row::choice(
                FLEX,
                "Width",
                &["Fixed", "Flexible"],
                usize::from(matches!(c.width, Width::Flex(_))),
            ),
            Row::text(
                SIZE,
                if matches!(c.width, Width::Flex(_)) {
                    "Share (>0 to 100)"
                } else {
                    "Width (16–4000 px)"
                },
                self.widths[self.selected].clone(),
            ),
        ]);
        let mut f = Form::new("Playlist columns", rows).category_pages();
        f.set_edit_labels(EditLabels::ENGLISH);
        f.set_footer_action(Some((APPLY, "Apply".into())));
        f.set_disabled(DELETE, stock(c).then(|| "Stock column".into()));
        f.set_disabled(LEFT, (self.selected == 0).then(|| "First column".into()));
        f.set_disabled(
            RIGHT,
            (self.selected + 1 == names.len()).then(|| "Last column".into()),
        );
        f
    }
    fn change(&mut self, id: u32, value: Value) -> bool {
        let i = self.selected;
        let n = self.model.cols.len();
        let c = &mut self.model.cols[i];
        match (id, value) {
            (PICK, Value::Choice(k)) if k < n => {
                self.selected = k;
                return true;
            }
            (SHOW, Value::Bool(b)) => {
                c.shown = b;
                return true;
            }
            (NAME, Value::Text(s)) => c.name = s,
            (SCRIPT, Value::Text(s)) => c.script = cstring(&s),
            (SORT, Value::Text(s)) => c.sort = (!s.is_empty()).then(|| cstring(&s)),
            (ALIGN, Value::Choice(k)) => {
                c.align = match k {
                    1 => Align::Center,
                    2 => Align::Right,
                    _ => Align::Left,
                }
            }
            (FLEX, Value::Choice(k)) => {
                c.width = if k == 0 {
                    Width::Fixed(100.)
                } else {
                    Width::Flex(1.)
                };
                self.widths[i] = width(c);
                return true;
            }
            (SIZE, Value::Text(s)) => self.widths[i] = s,
            _ => {}
        }
        false
    }
    fn action(&mut self, id: u32) -> Result<(), &'static str> {
        let i = self.selected;
        let cols = &mut self.model.cols;
        match id {
            LEFT | RIGHT => {
                let k = if id == LEFT {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(cols.len() - 1)
                };
                cols.swap(i, k);
                self.widths.swap(i, k);
                self.selected = k;
            }
            ADD => {
                if cols.len() >= columns::MAX_COLUMNS {
                    return Err("The limit is 32 columns.");
                }
                let Some(id) = (1..=columns::MAX_COLUMNS)
                    .map(|v| format!("custom-{v}"))
                    .find(|s| !cols.iter().any(|c| c.id == *s))
                else {
                    return Err("No free column ID.");
                };
                let mut c = Col::custom(&id);
                c.script = cstring("[%genre%]");
                self.widths.push(width(&c));
                self.selected = cols.len();
                cols.push(c);
            }
            DELETE if !stock(&cols[i]) && cols.len() > 1 => {
                cols.remove(i);
                self.widths.remove(i);
                self.selected = i.min(cols.len() - 1);
            }
            RESET => {
                self.model.reset_stock();
                self.widths = self.model.cols.iter().map(width).collect();
                self.selected = 0;
            }
            _ => {}
        }
        Ok(())
    }
    fn validate(&mut self) -> Result<(), (usize, u32, &'static str)> {
        if self.model.to_text().len() > columns::MAX_TEXT {
            return Err((
                self.selected,
                PICK,
                "Cannot save these columns within 64 KiB.",
            ));
        }
        // A later invalid field must not leave parsed widths in the draft.
        let mut model = self.model.clone();
        let mut shown = 0;
        for (i, c) in model.cols.iter_mut().enumerate() {
            if c.shown && c.has_script() {
                shown += 1;
            }
            if shown > columns::MAX_SHOWN_TEXT {
                return Err((i, SHOW, "Hide a text column first. The limit is 16."));
            }
            if !stock(c) {
                if c.name.trim().is_empty() || c.name.chars().count() > 256 {
                    return Err((i, NAME, "Enter a title of up to 256 characters."));
                }
                if !host::tf_valid(&c.script) {
                    return Err((i, SCRIPT, "Invalid display script."));
                }
                if c.sort.as_ref().is_some_and(|s| !host::tf_valid(s)) {
                    return Err((i, SORT, "Invalid sort script."));
                }
            }
            let n = self.widths[i].trim().parse::<f32>().unwrap_or(f32::NAN);
            c.width = match c.width {
                Width::Flex(_) if n > 0. && n <= 100. => Width::Flex(n),
                Width::Fixed(_) if (columns::MIN_WIDTH..=columns::MAX_WIDTH).contains(&n) => {
                    Width::Fixed(n)
                }
                _ => return Err((i, SIZE, "Enter a positive width within the range.")),
            };
        }
        if !model.cols.iter().any(|c| c.shown) {
            return Err((0, SHOW, "Show at least one column."));
        }
        let text = model.to_text();
        if text.len() > columns::MAX_TEXT {
            return Err((
                self.selected,
                PICK,
                "Cannot save these columns within 64 KiB.",
            ));
        }
        let saved = Columns::parse(&text);
        for (i, c) in model.cols.iter().enumerate() {
            let Some(other) = saved.cols.get(i).filter(|k| k.id == c.id) else {
                return Err((i, PICK, "The column ID is invalid or duplicated."));
            };
            if other.name != c.name {
                return Err((i, NAME, "The title changes when saved."));
            }
            if other.script != c.script {
                return Err((i, SCRIPT, "The display script changes when saved."));
            }
            if other.sort != c.sort {
                return Err((i, SORT, "The sort script changes when saved."));
            }
            if other.width != c.width {
                return Err((i, SIZE, "The width changes when saved."));
            }
            if other.shown != c.shown {
                return Err((i, SHOW, "The visibility changes when saved."));
            }
            if other.align != c.align {
                return Err((i, ALIGN, "The alignment changes when saved."));
            }
            if other.kind != c.kind {
                return Err((i, PICK, "The column type changes when saved."));
            }
        }
        if saved != model {
            return Err((0, PICK, "Extra column settings cannot be preserved."));
        }
        self.model = model;
        Ok(())
    }
}
impl App {
    pub(super) const COLUMN_EDITOR: bool = true;
    pub(super) fn rating_at(&self, x: f32, y: f32) -> Option<(usize, i32)> {
        let r = self.playlist_rect()?;
        let row = self.playlist.row_at(r, x, y)?;
        let k = self.playlist.head_column_at(r, x)?;
        let cols = self.playlist.columns();
        if !cols.get(k)?.is_rating() {
            return None;
        }
        let (sx, sw) = *self.playlist.spans(r).get(k)?;
        if sw <= 0. {
            return None;
        }
        let n = (((x - sx) * 5. / sw) as i32).clamp(0, 4) + 1;
        let index = cols[..k].iter().filter(|c| c.has_script()).count();
        let old = self.playlist.cell(row, index).trim().parse::<i32>().ok();
        Some((row, if old == Some(n) { 0 } else { n }))
    }
    pub(super) fn open_columns(&mut self, col: Option<usize>) {
        self.tag_cancel();
        self.group_form = None;
        self.menu = None;
        self.close_context();
        self.close_edit_menu();
        self.look_presets = None;
        let selected = col
            .and_then(|k| self.playlist.columns().get(k))
            .and_then(|c| self.columns.index_of(&c.id))
            .unwrap_or(0);
        let editor = Editor::new(self.columns.clone(), selected, host::extensions() & 1 != 0);
        self.look_form = Some(editor.form().style(self.scaled_form_style()));
        self.column_editor = Some(editor);
        self.look_held = false;
        self.look_text_menu = None;
        self.dirty = true;
    }
    pub(super) fn column_outcome(&mut self, out: Outcome) {
        if matches!(out, Outcome::Unused | Outcome::None) {
            return;
        }
        let Some(mut e) = self.column_editor.take() else {
            return;
        };
        self.dirty = true;
        let mut page = self.look_form.as_ref().map_or(0, Form::current_category);
        let mut error = None;
        let rebuild = match out {
            Outcome::Closed | Outcome::Action(KEEP) if e.confirming.is_some() => {
                page = e.confirming.take().unwrap_or_default();
                true
            }
            Outcome::Closed if e.dirty() => {
                e.confirming = Some(page);
                self.look_form = Some(
                    Form::new(
                        "Apply changes to playlist columns?",
                        vec![
                            Row::action(APPLY, "Save these columns", "Apply"),
                            Row::action(CANCEL, "Leave the playlist unchanged", "Discard"),
                            Row::action(KEEP, "Return to the draft", "Keep editing"),
                        ],
                    )
                    .style(self.scaled_form_style()),
                );
                self.column_editor = Some(e);
                return;
            }
            Outcome::Closed | Outcome::Action(CANCEL) => {
                self.finish_columns();
                return;
            }
            Outcome::Action(APPLY) => match e.validate() {
                Ok(()) => {
                    self.columns = e.model;
                    self.playlist.set_columns(self.columns.shown());
                    host::columns_set(&self.columns.to_text());
                    self.finish_columns();
                    self.reload_playlist();
                    return;
                }
                Err((i, id, msg)) => {
                    e.confirming = None;
                    e.selected = i;
                    page = usize::from(matches!(id, NAME | SCRIPT | SORT | SIZE));
                    error = Some((id, msg));
                    true
                }
            },
            Outcome::Action(id) => {
                if let Err(msg) = e.action(id) {
                    error = Some((id, msg));
                } else if id == ADD {
                    page = 1;
                }
                true
            }
            Outcome::Changed { id, value } => {
                if let Some(f) = &mut self.look_form {
                    f.set_status(id, None);
                }
                e.change(id, value)
            }
            _ => false,
        };
        if rebuild {
            let mut form = e.form().style(self.scaled_form_style());
            form.jump_to_category(page);
            if let Some((id, msg)) = error {
                form.set_status(id, Some((msg.into(), ChipTone::Error)));
            }
            self.look_form = Some(form);
        }
        self.column_editor = Some(e);
    }
    #[cfg(test)]
    pub(super) fn column_fixture(&mut self, k: usize) {
        self.open_columns(None);
        if k == 0 {
            return;
        }
        self.column_outcome(Outcome::Action(ADD));
        if k == 1 {
            return;
        }
        if k == 7 {
            let e = self.column_editor.as_mut().unwrap();
            for c in &mut e.model.cols {
                c.shown = false;
            }
        } else if k == 8 {
            let e = self.column_editor.as_mut().unwrap();
            while e.model.cols.len() < columns::MAX_COLUMNS {
                e.action(ADD).unwrap();
            }
            self.look_form.as_mut().unwrap().jump_to_category(0);
            self.column_outcome(Outcome::Action(ADD));
            return;
        } else if k == 9 {
            self.column_outcome(Outcome::Changed {
                id: SCRIPT,
                value: Value::Text("x".repeat(columns::MAX_TEXT)),
            });
        } else if k == 6 {
            for _ in 0..12 {
                self.column_outcome(Outcome::Action(ADD));
            }
        } else {
            let (id, text) = [
                (NAME, ""),
                (SCRIPT, "$invalid("),
                (SORT, "$invalid("),
                (SIZE, "-5"),
            ][k - 2];
            self.column_outcome(Outcome::Changed {
                id,
                value: Value::Text(text.into()),
            });
        }
        self.column_outcome(Outcome::Action(APPLY));
        assert!(self.column_editor.is_some());
    }
    fn finish_columns(&mut self) {
        self.look_form = None;
        self.look_text_menu = None;
        self.look_held = false;
        self.edit_chip_refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draft_survives_errors_then_saves_or_cancels() {
        host::fake::reset();
        let mut a = App::new(1., 1100, 700);
        let before = a.columns.clone();
        let mut visible = before.shown();
        a.playlist.set_sorted(Some((3, true)));
        visible[3].sort = Some(cstring("[%composer%]"));
        a.playlist.set_columns(visible);
        assert!(a.playlist.sorted().is_none());
        a.playlist.set_columns(before.shown());
        a.open_columns(None);
        a.column_outcome(Outcome::Action(ADD));
        a.column_outcome(Outcome::Changed {
            id: SCRIPT,
            value: Value::Text("$invalid(".into()),
        });
        a.column_outcome(Outcome::Action(APPLY));
        assert!(a.column_editor.is_some());
        assert_eq!(a.columns, before);
        a.column_outcome(Outcome::Closed);
        assert!(a.column_editor.as_ref().unwrap().confirming.is_some());
        a.column_outcome(Outcome::Action(CANCEL));
        assert_eq!(a.columns, before);
        assert!(host::columns_get().is_empty());
        let mut e = Editor::new(before.clone(), 0, true);
        e.action(ADD).unwrap();
        e.change(NAME, Value::Text("Kind".into()));
        e.change(SORT, Value::Text("%date%".into()));
        e.change(ALIGN, Value::Choice(2));
        e.change(FLEX, Value::Choice(0));
        e.change(SIZE, Value::Text("123".into()));
        e.action(LEFT).unwrap();
        e.validate().unwrap();
        assert_eq!(e.model.cols[e.selected].width, Width::Fixed(123.));
        e.action(RIGHT).unwrap();
        e.action(DELETE).unwrap();
        assert_eq!(e.model, before);
        e.action(RESET).unwrap();
        assert_eq!(e.model, Columns::default());
        a.open_columns(None);
        a.column_outcome(Outcome::Changed {
            id: SHOW,
            value: Value::Bool(false),
        });
        a.column_outcome(Outcome::Action(APPLY));
        assert_eq!(Columns::parse(&host::columns_get()), a.columns);
        assert!(!a.columns.cols[0].shown);
    }

    #[test]
    fn dirty_close_keeps_the_draft_for_confirmation() {
        host::fake::reset();
        let mut a = App::new(1., 1100, 700);
        a.open_columns(None);
        a.column_outcome(Outcome::Closed);
        assert!(a.column_editor.is_none());
        a.open_columns(None);
        a.column_outcome(Outcome::Action(ADD));
        a.column_outcome(Outcome::Closed);
        assert!(a.column_editor.is_some());
        assert!(host::columns_get().is_empty());
    }
    #[test]
    fn reset_keeps_unknown_settings() {
        let text = mdshared_ui::appearance::to_text(
            "mdplay-columns",
            1,
            &[
                ("future-key".into(), "fixture".into()),
                ("column".into(), "title".into()),
            ],
        );
        let mut e = Editor::new(Columns::parse(&text), 0, true);
        assert!(e.model.to_text().contains("future-key"));
        e.action(RESET).unwrap();
        assert!(e.model.to_text().contains("future-key"));
        assert_eq!(e.model.shown(), Columns::default().shown());
    }
    #[test]
    fn round_trip_mismatch_is_not_reported_as_a_size_error() {
        let mut e = Editor::new(Columns::default(), 0, true);
        e.action(ADD).unwrap();
        e.model.cols[e.selected].id.clear();
        assert!(e.model.to_text().len() < columns::MAX_TEXT);
        let (i, field, err) = e.validate().unwrap_err();
        assert!(!err.contains("64 KiB"));
        assert_eq!((i, field), (e.selected, PICK));
        assert!(err.contains("ID"));
    }

    #[test]
    fn escape_and_outside_preserve_unapplied_width() {
        host::fake::reset();
        let mut a = App::new(1., 1100, 700);
        a.open_columns(None);
        a.column_outcome(Outcome::Changed {
            id: SIZE,
            value: Value::Text("bad".into()),
        });
        a.paint();
        assert!(a.look_key(0x1b, Mods::default()));
        assert!(a.column_editor.as_ref().unwrap().confirming.is_some());
        a.column_outcome(Outcome::Action(KEEP));
        assert_eq!(a.column_editor.as_ref().unwrap().widths[0], "bad");
        a.paint();
        a.look_press(1., 1., Mods::default(), 1);
        assert!(a.column_editor.as_ref().unwrap().confirming.is_some());
        a.column_outcome(Outcome::Action(APPLY));
        assert!(a.column_editor.as_ref().unwrap().confirming.is_none());
        assert!(host::columns_get().is_empty());
        a.column_outcome(Outcome::Action(RESET));
        a.column_outcome(Outcome::Action(ADD));
        a.column_outcome(Outcome::Closed);
        a.column_outcome(Outcome::Closed);
        assert!(a.column_editor.as_ref().unwrap().confirming.is_none());
        a.column_outcome(Outcome::Closed);
        a.column_outcome(Outcome::Action(APPLY));
        assert!(a.column_editor.is_none());
        assert!(a.columns.get("custom-1").is_some());
        assert_eq!(Columns::parse(&host::columns_get()), a.columns);
    }

    #[test]
    fn reverting_widths_after_a_failed_apply_is_clean() {
        let mut e = Editor::new(Columns::default(), 0, true);
        let saved = e.widths.clone();
        e.widths[0] = "57".into();
        e.widths[1] = "bad".into();
        let (i, field, _) = e.validate().unwrap_err();
        assert_eq!((i, field), (1, SIZE));
        e.widths = saved;
        assert!(!e.dirty());
    }
}
