//! The shared Look form (D-024) over the window. Choices save as they change, except for the
//! colour picker's draft (D-056). The form, its picker and its text edit menu take input here.

use super::*;
use crate::look;
use mdshared_ui::appearance::AccentFrom;
use mdshared_ui::keys::{KeyName, Mods as KeyMods};
use mdshared_ui::settings::{Outcome, Value};
use mdshared_ui::submenu::{Cascade, Outcome as MenuOutcome};
use mdshared_ui::textfield::ContextAction;

pub(super) type TextMenu = Cascade<ContextAction>;

fn range_status(
    result: &Result<(bool, Option<f32>), &'static str>,
    applied: bool,
) -> Option<(String, mdshared_ui::menu::ChipTone)> {
    match result {
        Err(message) => Some(((*message).to_owned(), mdshared_ui::menu::ChipTone::Error)),
        Ok((_, clamped)) => clamped.map(|n| {
            let message = if applied {
                format!("Applied {n} (limit).")
            } else {
                format!("Will clamp to {n} when the range is valid.")
            };
            (message, mdshared_ui::menu::ChipTone::Warning)
        }),
    }
}

fn range_pair(id: u32) -> Option<(u32, u32)> {
    use crate::look::*;
    match id {
        ID_VIS_LOW | ID_VIS_HIGH => Some((ID_VIS_LOW, ID_VIS_HIGH)),
        ID_VIS_FLOOR | ID_VIS_CEILING => Some((ID_VIS_FLOOR, ID_VIS_CEILING)),
        ID_VIS_SPEC_FLOOR | ID_VIS_SPEC_CEILING => Some((ID_VIS_SPEC_FLOOR, ID_VIS_SPEC_CEILING)),
        _ => None,
    }
}

/// Apply a finite typed endpoint only if the resulting range remains ordered.
fn typed_vis_range(
    vis: &mut crate::spectrum::settings::VisSettings,
    id: u32,
    text: &str,
) -> Option<Result<(bool, Option<f32>), &'static str>> {
    use crate::look::*;
    let (low, high, min, max, is_low) = match id {
        ID_VIS_LOW => (&mut vis.lo_hz, &mut vis.hi_hz, 10.0, 24_000.0, true),
        ID_VIS_HIGH => (&mut vis.lo_hz, &mut vis.hi_hz, 10.0, 24_000.0, false),
        ID_VIS_FLOOR => (&mut vis.floor_db, &mut vis.top_db, -140.0, 0.0, true),
        ID_VIS_CEILING => (&mut vis.floor_db, &mut vis.top_db, -140.0, 0.0, false),
        ID_VIS_SPEC_FLOOR => (
            &mut vis.spec_floor_db,
            &mut vis.spec_top_db,
            -127.0,
            0.0,
            true,
        ),
        ID_VIS_SPEC_CEILING => (
            &mut vis.spec_floor_db,
            &mut vis.spec_top_db,
            -127.0,
            0.0,
            false,
        ),
        _ => return None,
    };
    let Ok(value) = text.trim().parse::<f64>() else {
        return Some(Err("Enter a number."));
    };
    if !value.is_finite() {
        return Some(Err("Enter a finite number."));
    }
    let clamped = value.clamp(min, max);
    let bounded = clamped as f32;
    if (is_low && bounded >= *high) || (!is_low && bounded <= *low) {
        return Some(Err("Low must be less than high."));
    }
    let target = if is_low { low } else { high };
    let changed = *target != bounded;
    *target = bounded;
    Some(Ok((changed, (clamped != value).then_some(bounded))))
}

#[cfg(test)]
mod typed_range_tests {
    use super::*;
    use crate::look::*;
    use crate::spectrum::settings::VisSettings;

    #[test]
    fn a_clamped_draft_does_not_claim_to_have_been_applied() {
        let clamped = Ok((true, Some(10.0)));
        assert!(
            range_status(&clamped, false)
                .unwrap()
                .0
                .starts_with("Will clamp")
        );
        assert!(
            range_status(&clamped, true)
                .unwrap()
                .0
                .starts_with("Applied")
        );
    }

    #[test]
    fn endpoints_are_applied_and_round_trip_in_the_look() {
        for (id, value) in [
            (ID_VIS_LOW, "42.5"),
            (ID_VIS_HIGH, "18000"),
            (ID_VIS_FLOOR, "-88.5"),
            (ID_VIS_CEILING, "-3"),
            (ID_VIS_SPEC_FLOOR, "-110"),
            (ID_VIS_SPEC_CEILING, "-8"),
        ] {
            let mut look = Look::default();
            assert!(
                typed_vis_range(&mut look.vis, id, value)
                    .unwrap()
                    .unwrap()
                    .0
            );
            assert_eq!(Look::parse(&look.to_text()).vis, look.vis, "endpoint {id}");
        }
    }

    #[test]
    fn invalid_and_inverted_values_do_not_change_the_saved_range() {
        for text in ["", "abc", "NaN", "inf", "16000", "20000"] {
            let mut vis = VisSettings::default();
            let old = vis.clone();
            assert!(
                typed_vis_range(&mut vis, ID_VIS_LOW, text)
                    .unwrap()
                    .is_err(),
                "{text}"
            );
            assert_eq!(vis, old);
        }
    }

    #[test]
    fn values_outside_limits_are_clamped_before_order_checking() {
        let mut vis = VisSettings::default();
        assert_eq!(
            typed_vis_range(&mut vis, ID_VIS_LOW, "-20"),
            Some(Ok((true, Some(10.0))))
        );
        assert_eq!(
            typed_vis_range(&mut vis, ID_VIS_FLOOR, "-200"),
            Some(Ok((true, Some(-140.0))))
        );
        assert_eq!(
            typed_vis_range(&mut vis, ID_VIS_HIGH, "99999"),
            Some(Ok((true, Some(24000.0))))
        );
        assert!(
            typed_vis_range(&mut vis, ID_VIS_CEILING, "-999")
                .unwrap()
                .is_err()
        );
    }

    #[test]
    fn spectrogram_limits_follow_the_encoded_signal_range() {
        let mut vis = VisSettings::default();
        assert_eq!(
            typed_vis_range(&mut vis, ID_VIS_SPEC_FLOOR, "-140"),
            Some(Ok((true, Some(-127.0))))
        );
        assert!(
            typed_vis_range(&mut vis, ID_VIS_SPEC_CEILING, "-140")
                .unwrap()
                .is_err()
        );
    }
}

/// Dim only the part of the background still visible around the Look card. This keeps
/// repaints of the field edit menu from blending the opaque card's backing every time.
pub(super) fn paint_form_behind_menu(
    form: &mut mdshared_ui::settings::Form,
    p: &mut Painter,
    pal: &Palette,
    window: Rect,
    caret_on: bool,
    style: mdshared_ui::settings::Style,
    (shadow, strength): (&theme::ShadowScale, f32),
) {
    let card = form.layout(p, window);
    let radius = if (0.0..=32.0).contains(&style.radius) {
        style.radius
    } else {
        mdshared_ui::settings::Style::CLASSIC.radius
    };
    dim_around_card(p, pal, window, card, radius, style.backdrop);
    let mut undimmed = style;
    undimmed.backdrop = 0.0;
    form.set_style(undimmed);
    paint_form(form, p, pal, window, caret_on, shadow, strength);
    form.set_style(style);
}

fn dim_around_card(
    p: &mut Painter,
    pal: &Palette,
    window: Rect,
    card: Rect,
    radius: f32,
    dim: f32,
) {
    let inside = popup_shadow::opaque_band(p, card, radius);
    let clip = p.clip(window);
    for strip in popup_shadow::outside(clip, inside) {
        p.restore(strip);
        mdshared_ui::overlay::draw_backdrop_presence(p, pal, window.w, window.h, dim);
    }
    p.restore(clip);
}

#[cfg(test)]
#[test]
fn backdrop_dim_leaves_the_cards_opaque_band_alone() {
    let mut bmp = Bitmap::new(180, 120);
    bmp.clear([100; 3]);
    let mut gfx = Gfx::new();
    dim_around_card(
        &mut Painter::new(&mut bmp, &mut gfx, 1.5),
        &mdshared_ui::theme::DARK,
        Rect::new(0.0, 0.0, 120.0, 80.0),
        Rect::new(20.0, 20.0, 80.0, 40.0),
        8.0,
        0.35,
    );
    let pixel = |x: usize, y: usize| bmp.pixels[(y * 180 + x) * 4];
    assert!(pixel(0, 0) < 100, "dim reaches the outside of the card");
    assert_eq!(
        pixel(90, 60),
        100,
        "the card covers this part of the backdrop"
    );
    assert_eq!(pixel(30, 30), pixel(0, 0), "dim reaches the rounded corner");
}

pub(super) fn paint_form(
    form: &mut mdshared_ui::settings::Form,
    p: &mut Painter,
    pal: &Palette,
    window: Rect,
    caret_on: bool,
    shadow: &crate::theme::ShadowScale,
    strength: f32,
) {
    let picker = form.picker_rect();
    // The toolkit's fractional flyout shadow evaluates ten round boxes per pixel, even
    // where the opaque picker will overwrite it. Use the ordinary scaled draw around the
    // picker and omit the shadow work under its solid fill. Keep the border and rounded
    // ends on the ordinary path. Between the rounded ends the fill spans the entire width.
    if !popup_shadow::fractional(strength) || picker.w <= 0.0 || picker.h <= 0.0 {
        form.draw(p, pal, window, caret_on);
        return;
    }

    let clip = p.clip(window);
    let (x0, y0, x1, y1) = popup_shadow::opaque_band(p, picker, mdshared_ui::flyout::RADIUS);
    let inside = (
        x0.max(clip.0),
        y0.max(clip.1),
        x1.min(clip.2),
        y1.min(clip.3),
    );
    let (l, t, r, b) = inside;
    if l >= r || t >= b || inside == clip {
        p.restore(clip);
        form.draw(p, pal, window, caret_on);
        return;
    }
    for piece in popup_shadow::outside(clip, inside) {
        p.restore(piece);
        form.draw(p, pal, window, caret_on);
    }
    // The first draw places the picker again. On resize or layout changes, the old
    // interior may now contain visible shadow, so finish that frame at the original scale.
    p.restore(inside);
    if form.picker_rect() == picker {
        shadow.set(0.0);
    }
    form.draw(p, pal, window, caret_on);
    shadow.set(strength);
    p.restore(clip);
}

impl App {
    /// Opens the dialog, built from the look as it is now.
    pub(super) fn open_look(&mut self) {
        self.column_editor = None;
        self.tag_cancel();
        self.group_form = None;
        self.menu = None;
        self.close_context();
        self.close_edit_menu();
        self.panes.listening.invalidate();
        let mut form = look::form(&self.look).style(self.scaled_form_style());
        if let Some(access) = self.panes.listening.stored_access() {
            form.set_value(look::ID_TOKEN, Value::Text(access.value().to_owned()));
        }
        self.look_form = Some(form);
        self.open_look_presets();
        self.look_held = false;
        self.look_text_menu = None;
        self.edit_chip_refresh();
        self.dirty = true;
    }

    #[cfg(test)]
    pub(super) fn select_look_page(&mut self, page: usize) {
        self.look_form.as_mut().unwrap().jump_to_category(page);
        self.dirty = true;
    }

    /// Whether the dialog is open (it then has the input).
    pub fn modal_form_open(&self) -> bool {
        self.look_form.is_some() || self.group_form.is_some()
    }

    /// The Look dialog and the command palette take the pointer while they are open: no chip
    /// under them lights (D-055).
    pub(super) fn edit_pointer_modal(&self) -> bool {
        self.modal_form_open() || self.palette.is_some()
    }

    /// The pointer moved: a held number's value (its pace following Shift), a text drag in a
    /// row or in the colour picker's hex field (wherever the pointer is), the hover.
    pub(super) fn look_pointer(&mut self, x: f32, y: f32, mods: Mods) {
        if self.group_form.is_some() {
            self.group_pointer((x, y));
            return;
        }
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if let Some(menu) = &mut self.look_text_menu {
            self.dirty |= menu.pointer(x, y, now);
            return;
        }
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
        if self.group_form.is_some() {
            self.group_press((x, y), mods, false);
            return;
        }
        if let Some(menu) = &mut self.look_text_menu {
            let out = menu.click(x, y);
            self.look_menu_answer(out);
            self.closing_click = true;
            return;
        }
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let scale = self.scale;
        let Some(f) = &mut self.look_form else {
            return;
        };
        let open_row = f.colour_open();
        let out = f.pointer_press((x, y), key_mods(mods), clicks, now, &mut self.gfx, scale);
        let picker_closed = open_row.is_some() && f.colour_open().is_none();
        self.closing_click = matches!(out, Outcome::Closed) || picker_closed;
        self.look_held = !self.closing_click;
        self.look_picker_outcome(out);
    }

    /// When a text drag held past a field's end scrolls next (a frame, D-043); none while
    /// nothing is held.
    pub(super) fn look_next(&self) -> Option<std::time::Instant> {
        self.group_deadline()
            .or_else(|| self.look_form.as_ref()?.text_scroll_deadline())
    }

    /// A frame came: a text drag held past a field's end scrolls a step when one is due.
    pub(super) fn look_frame(&mut self, now: std::time::Instant) {
        if self.group_form.is_some() {
            self.group_tick(now);
            return;
        }
        if self
            .look_form
            .as_mut()
            .is_some_and(|f| f.tick_text_scroll(now, &mut self.gfx))
        {
            self.dirty = true;
        }
    }

    /// Whether the open form has a colour picker open in it. Its square and hue strip follow a
    /// held pointer, so the far-off leave point must not reach them (D-048).
    pub(super) fn look_colour_open(&self) -> bool {
        self.look_form
            .as_ref()
            .is_some_and(|f| f.colour_open().is_some())
    }

    /// A capture change or a move with no button. After an ordinary button-up, the pointer
    /// route kept the click sequence: don't clear it with `Form::cancel`.
    pub(super) fn look_let_go(&mut self) {
        if self.look_held
            || self
                .group_form
                .as_ref()
                .is_some_and(groupform::GroupForm::dragging)
        {
            self.look_cancel();
        }
    }

    /// Cancel a lost press, or break the click sequence on actual keyboard focus loss or
    /// another button. A dragged value stays where it was; a pressed control does not act.
    pub(super) fn look_cancel(&mut self) {
        self.group_cancel_press();
        self.look_held = false;
        if let Some(f) = &mut self.look_form {
            let out = f.cancel();
            self.look_outcome(out);
        }
    }

    pub(super) fn look_release(&mut self, x: f32, y: f32) {
        if self.group_form.is_some() {
            self.group_release((x, y));
            return;
        }
        if !std::mem::take(&mut self.look_held) {
            return;
        }
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let Some(f) = &mut self.look_form else {
            return;
        };
        let out = f.pointer_release((x, y), now, &mut self.gfx);
        self.look_picker_outcome(out);
    }

    pub(super) fn look_wheel(&mut self, x: f32, y: f32, notches: f32) {
        if self.group_form.is_some() {
            self.group_wheel((x, y), -notches * 32.0);
            return;
        }
        if let Some(menu) = &mut self.look_text_menu {
            self.dirty |= menu.wheel(x, y, -notches * 32.0);
            return;
        }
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
        if let Some(form) = &self.group_form {
            if (mods.alt && !mods.ctrl) || (vk == VK_F10 && !mods.shift && !form.menu_open()) {
                return false;
            }
            let name = if vk == 0x5D {
                return self.look_keyboard_menu();
            } else if mods.ctrl && (0x41..=0x5A).contains(&vk) {
                Some(KeyName::Char(char::from(vk as u8).to_ascii_lowercase()))
            } else {
                key_name(vk)
            };
            return name.is_none_or(|name| self.group_key(&name, mods));
        }
        // F10 and Alt chords (not AltGr, which is Ctrl+Alt and types) are the system's: the
        // form never sees them.
        if (vk == VK_F10 && mods.shift || vk == 0x5D)
            && !mods.ctrl
            && !mods.alt
            && self.look_text_menu.is_none()
            && self.look_keyboard_menu()
        {
            return true;
        }
        if (vk == VK_F10 && self.look_text_menu.is_none()) || (mods.alt && !mods.ctrl) {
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
        if let Some(menu) = &mut self.look_text_menu {
            let answer = menu.key(&name);
            self.look_menu_answer(answer);
            return true;
        }
        let Some(f) = &mut self.look_form else {
            return false;
        };
        let out = f.key(&name, key_mods(mods), None);
        self.look_picker_outcome(out);
        true
    }

    /// The system's colours changed (`WM_SETTINGCHANGE`): the desktop's accent is read again,
    /// and the look applied if it uses it.
    pub fn system_changed(&mut self) {
        self.set_system_accent(system_accent());
    }

    /// DWM also announces colour changes separately from the system settings broadcast.
    pub fn colorization_changed(&mut self, color: Rgb) {
        self.set_system_accent(system_accent().or(Some(color)));
    }

    /// The desktop's accent as now read; the look is applied again when it changed.
    pub(super) fn set_system_accent(&mut self, accent: Option<Rgb>) {
        if accent != self.system_accent {
            self.system_accent = accent;
            if self.look.base.accent == AccentFrom::System {
                self.apply_look();
            }
        }
    }

    /// A typed character while the dialog is open: text for its text field.
    pub(super) fn look_char(&mut self, ch: char) -> bool {
        if self.group_form.is_some() {
            return self.group_text(ch);
        }
        let Some(f) = &mut self.look_form else {
            return false;
        };
        if ch.is_control() || self.look_text_menu.is_some() {
            return true;
        }
        let typed = ch.to_string();
        let name = KeyName::Char(ch.to_lowercase().next().unwrap_or(ch));
        let out = f.key(&name, KeyMods::default(), Some(&typed));
        self.look_outcome(out);
        true
    }

    pub(super) fn look_right_press(&mut self, x: f32, y: f32) {
        if self.group_form.is_some() {
            self.group_press((x, y), Mods::NONE, true);
            return;
        }
        self.look_close_text_menu();
        self.look_cancel();
        self.look_open_text_menu(Some((x, y)), (x, y));
    }

    pub(super) fn look_close_text_menu(&mut self) {
        self.dirty |= self.look_text_menu.take().is_some();
    }

    pub(super) fn look_keyboard_menu(&mut self) -> bool {
        if self.group_form.is_some() {
            return self.group_key(
                &KeyName::F(10),
                Mods {
                    shift: true,
                    ..Mods::NONE
                },
            );
        }
        let Some(f) = &self.look_form else {
            return false;
        };
        let at = if f.colour_open().is_some() {
            f.picker_layout().map(|p| p.hex)
        } else {
            f.rows()
                .iter()
                .position(|r| r.id().is_some() && r.id() == f.focus_id())
                .map(|i| f.control_rect(i))
        };
        at.is_some_and(|r| self.look_open_text_menu(None, (r.right(), r.bottom())))
    }

    fn look_open_text_menu(&mut self, field: Option<(f32, f32)>, at: (f32, f32)) -> bool {
        let Some(f) = &mut self.look_form else {
            return false;
        };
        let Some(items) = f.context_menu(field) else {
            return false;
        };
        self.look_text_menu = Some(Cascade::at(
            items.into_iter().map(Into::into).collect(),
            at.0,
            at.1,
        ));
        self.dirty = true;
        true
    }

    fn look_menu_answer(&mut self, out: MenuOutcome<ContextAction>) {
        match out {
            MenuOutcome::Chosen(action) => {
                self.look_close_text_menu();
                if let Some(f) = &mut self.look_form {
                    let out = f.apply_context_action(action);
                    self.look_outcome(out);
                }
            }
            MenuOutcome::Close | MenuOutcome::Outside => self.look_close_text_menu(),
            MenuOutcome::Changed => self.dirty = true,
            MenuOutcome::Nothing | MenuOutcome::Ignored => {}
        }
    }

    /// Explicit Apply also chooses the same hex (D-056). A changed colour already reports
    /// `Changed`, including a draft confirmed by an outside press.
    fn look_picker_outcome(&mut self, out: Outcome) {
        let custom = crate::look::ID_CUSTOM;
        if let Some(form) = &mut self.look_form
            && form.take_colour_applied() == Some(custom)
            && matches!(out, Outcome::Redraw)
            && let Some(value @ Value::Text(_)) = form.value(custom)
        {
            self.look_outcome_with_commit(Outcome::Changed { id: custom, value }, true);
        } else {
            self.look_outcome(out);
        }
    }

    pub(super) fn look_outcome(&mut self, out: Outcome) {
        self.look_outcome_with_commit(out, false);
    }

    fn look_outcome_with_commit(&mut self, out: Outcome, commit_colour: bool) {
        if self.column_editor.is_some() {
            self.column_outcome(out);
            return;
        }
        match out {
            Outcome::None | Outcome::Unused => {}
            Outcome::Changed {
                id: look::ID_TOKEN, ..
            } => self.dirty = true,
            Outcome::Action(look::ID_CLEAR_TOKEN) => {
                if let Some(f) = &mut self.look_form {
                    f.set_value(look::ID_TOKEN, Value::Text(String::new()));
                }
                self.dirty = true;
            }
            Outcome::Action(look::ID_PRESET) => self.preset_action(),
            Outcome::Action(look::ID_LOOK_RESET) => self.reset_or_undo_look(),
            Outcome::Redraw | Outcome::Action(_) => self.dirty = true,
            Outcome::Changed { id, value } => {
                self.clear_look_undo();
                if let Value::Text(_) = &value
                    && let Some((low_id, high_id)) = range_pair(id)
                {
                    let Some(form) = &self.look_form else {
                        return;
                    };
                    let (Some(Value::Text(low)), Some(Value::Text(high))) =
                        (form.value(low_id), form.value(high_id))
                    else {
                        return;
                    };
                    let mut next = self.look.vis.clone();
                    match low_id {
                        crate::look::ID_VIS_LOW => {
                            next.lo_hz = 10.0;
                            next.hi_hz = 24_000.0;
                        }
                        crate::look::ID_VIS_FLOOR => {
                            next.floor_db = -140.0;
                            next.top_db = 0.0;
                        }
                        _ => {
                            next.spec_floor_db = -127.0;
                            next.spec_top_db = 0.0;
                        }
                    }
                    let low_result = typed_vis_range(&mut next, low_id, &low).unwrap();
                    let high_result = typed_vis_range(&mut next, high_id, &high).unwrap();
                    let span_ok = match low_id {
                        crate::look::ID_VIS_LOW => {
                            crate::spectrum::settings::valid_hz_span(next.lo_hz, next.hi_hz)
                        }
                        crate::look::ID_VIS_FLOOR => {
                            crate::spectrum::settings::valid_db_span(next.floor_db, next.top_db)
                        }
                        _ => crate::spectrum::settings::valid_db_span(
                            next.spec_floor_db,
                            next.spec_top_db,
                        ),
                    };
                    let applied = low_result.is_ok() && high_result.is_ok() && span_ok;
                    let (mut low_status, mut high_status) = (
                        range_status(&low_result, applied),
                        range_status(&high_result, applied),
                    );
                    if applied {
                        if self.look.vis != next {
                            self.look.vis = next;
                            self.save_look_edit();
                            self.apply_vis_look();
                        }
                    } else if low_result.is_ok() && high_result.is_ok() && !span_ok {
                        let message = if low_id == crate::look::ID_VIS_LOW {
                            "Frequency range must span at least 1%."
                        } else {
                            "Level range must span at least 1 dB."
                        };
                        let status = Some((message.to_owned(), mdshared_ui::menu::ChipTone::Error));
                        low_status = status.clone();
                        high_status = status;
                    } else if matches!(high_result, Err("Low must be less than high."))
                        && low_result.is_ok()
                    {
                        low_status = high_status.clone();
                    }
                    if let Some(form) = &mut self.look_form {
                        form.set_status(low_id, low_status);
                        form.set_status(high_id, high_status.take());
                    }
                    self.dirty = true;
                    return;
                }
                let mut changed = self.look.set(id, &value);
                // A colour given to the Custom accent row, picked or typed, is the accent the
                // user wants: the accent becomes Custom, and the dialog's Accent row says so
                // (D-054). A text that is not a colour changes nothing.
                if id == crate::look::ID_CUSTOM
                    && matches!(&value, Value::Text(t) if crate::look::parse_hex(t).is_some())
                {
                    changed |= self.set_accent(AccentFrom::Custom(self.look.custom));
                    if !changed && commit_colour {
                        self.save_look_edit();
                    }
                }
                if changed {
                    self.save_look_edit();
                    self.apply_look();
                    if id == look::ID_ACCENT {
                        self.update_accent_row();
                    }
                    if matches!(id, look::ID_BACKDROP | look::ID_REACH)
                        && let Some(form) = &mut self.look_form
                    {
                        look::update_glass_rows(form, &self.look);
                    }
                    if matches!(
                        id,
                        crate::look::ID_STATUS_TRACK
                            | crate::look::ID_STATUS_SUMMARY
                            | crate::look::ID_STATUS_MARKS
                            | crate::look::ID_STATUS_FORMAT
                    ) {
                        self.status_settings_changed();
                    }
                    if matches!(
                        id,
                        crate::look::ID_TITLE_FORMAT | crate::look::ID_TRAY_FORMAT
                    ) {
                        self.read_title(host::pb_state().playing);
                    }
                }
                self.dirty = true;
            }
            Outcome::Closed => {
                // Only commit complete input. Editing the same value does not
                // reset a rejected credential or send partial values.
                let state = &mut self.panes.listening;
                if let Some(Value::Text(value)) = self
                    .look_form
                    .as_ref()
                    .and_then(|f| f.value(look::ID_TOKEN))
                    && value.trim() != state.access.as_ref().map_or("", |a| a.value())
                {
                    state.invalidate();
                    state.access = crate::listening::Access::new(&value);
                    host::token_set(value.trim());
                }
                self.look_form = None;
                self.look_presets = None;
                self.listening_sync(false);
                self.look_held = false;
                self.look_close_text_menu();
                self.edit_chip_refresh();
                self.dirty = true;
            }
        }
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

    fn update_accent_row(&mut self) {
        let Some(form) = &mut self.look_form else {
            return;
        };
        let custom = matches!(self.look.base.accent, AccentFrom::Custom(_));
        let had_custom = form.value(look::ID_CUSTOM).is_some();
        if custom == had_custom {
            return;
        }
        let mut rows = form.rows().to_vec();
        if custom {
            let fresh = look::form_rows(&self.look);
            if let Some(i) = fresh.iter().position(|r| r.id() == Some(look::ID_CUSTOM)) {
                rows.insert(i, fresh[i].clone());
            }
        } else {
            rows.retain(|r| r.id() != Some(look::ID_CUSTOM));
        }
        form.set_rows(rows);
    }

    /// Builds the skin from the look, the system's accent and the playing cover's, and tells the
    /// window to colour its title bar when that changed.
    pub(super) fn apply_look(&mut self) {
        self.toolkit_shadow = self.look.base.shadow.min(1.0);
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
        // The cover column's size or its hiding, from a look file too (D-076).
        self.apply_art_column();
        self.apply_motion();
        self.apply_vis_look();
        self.lyrics_sync(false);
        // Do not send partial account names while the form is being edited.
        if self.look_form.is_none()
            || !self.look.listenbrainz
            || !self.look.biography && self.panes.listening.playing
        {
            self.listening_sync(false);
        }
        // The strip comes or goes with the seek bar's place, its text read or dropped at once.
        if self.skin.seek != old.seek {
            self.read_np(host::pb_state().playing);
        }
        // The open dialog takes the new corners and shadow strength in its next frame.
        let style = self.scaled_form_style();
        if let Some(f) = &mut self.look_form
            && f.set_style(style)
        {
            self.dirty = true;
        }
        self.send_theme();
    }

    /// The card uses the same painter scale as the form's edit menus. Keep the portion
    /// above 100% for saved looks that use it.
    pub(super) fn scaled_form_style(&self) -> mdshared_ui::settings::Style {
        let mut style = self.look.form_style();
        style.soft_shadow = style.soft_shadow.map(|k| k.max(1.0));
        style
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
        // The art column's cover of the playing album, else the playing track's own (D-076).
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
            // The pane's cover, its accent read when it arrived (D-076).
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

#[test]
fn fine_overflow_warns_before_rounding_to_a_float() {
    let mut look = crate::look::Look::default();
    let result = typed_vis_range(&mut look.vis, crate::look::ID_VIS_HIGH, "24000.0001")
        .unwrap()
        .unwrap();
    assert_eq!(result.1, Some(24000.));
}
