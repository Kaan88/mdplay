//! Read the host on status events and paint only the cached display text.

use super::{App, Face, Painter, Palette, Rect, STATUS_PLAYING, STATUS_STOPPED, fmt_time, host};
use crate::look::{STATUS_MARKS, STATUS_SUMMARY, STATUS_TRACK, StatusLook};

const LOCKED: u32 = 1;
const STOP_AFTER: u32 = 2;

#[derive(Default)]
pub(super) struct Status {
    pub(super) track: String,
    summary: String,
    flags: u32,
}

impl Status {
    pub(super) fn right(&self, look: &StatusLook, order: Option<&str>) -> String {
        let mut right = String::new();
        let mut push = |text: &str| {
            if !text.is_empty() {
                if !right.is_empty() {
                    right.push_str("  ·  ");
                }
                right.push_str(text);
            }
        };
        if look.shows(STATUS_SUMMARY) {
            push(&self.summary);
        }
        if look.shows(STATUS_MARKS) {
            if self.flags & LOCKED != 0 {
                push("Locked");
            }
            if self.flags & STOP_AFTER != 0 {
                push("Stop after current");
            }
            if let Some(name) = order {
                push(&format!("Order: {name}"));
            }
        }
        right
    }
}

fn summary(total: host::StatusTotal) -> String {
    let mut text = match (total.selected, total.count) {
        (true, n) => format!("{n} items selected"),
        (false, 1) => "1 item".into(),
        (false, n) => format!("{n} items"),
    };
    if let Some(seconds) = total.seconds {
        text.push_str(", ");
        text.push_str(&fmt_time(seconds));
    }
    text
}

impl App {
    pub(super) fn read_status_track(&mut self, playing: bool) {
        let track = if !self.look.status.shows(STATUS_TRACK) {
            String::new()
        } else if playing {
            let script = self.look.status.script();
            host::format_status(script, script == STATUS_PLAYING)
                .or_else(|| {
                    (script != STATUS_PLAYING)
                        .then(|| host::format_status(STATUS_PLAYING, true))
                        .flatten()
                })
                .unwrap_or_default()
        } else {
            STATUS_STOPPED.into()
        };
        if track != self.status.track {
            self.status.track = track;
            self.dirty = true;
        }
    }

    pub(super) fn read_status_summary(&mut self) {
        let text = if self.look.status.shows(STATUS_SUMMARY) {
            host::status_total().map(summary).unwrap_or_default()
        } else {
            String::new()
        };
        if self.status.summary != text {
            self.status.summary = text;
            self.dirty = true;
        }
    }

    pub(super) fn read_status_flags(&mut self) {
        let flags = if self.look.status.shows(STATUS_MARKS) {
            host::status_flags()
        } else {
            0
        };
        if self.status.flags != flags {
            self.status.flags = flags;
            self.dirty = true;
        }
    }

    pub(super) fn status_settings_changed(&mut self) {
        self.read_status_track(self.st.play.playing);
        self.read_status_summary();
        self.read_status_flags();
    }

    pub(super) fn status_right(&self, order_in_toolbar: bool) -> String {
        // foobar2000's menu hint, or a refused sort's note (D-058), takes the whole bar while it lasts.
        if self.status_override.is_some() || self.playlist_note.is_some() {
            return String::new();
        }
        let order = (!order_in_toolbar && self.st.order_active > 0)
            .then(|| self.st.order_names.get(self.st.order_active as usize))
            .flatten()
            .filter(|name| !name.is_empty())
            .map(String::as_str);
        self.status.right(&self.look.status, order)
    }
}

/// Where the two sides of the status bar go: the left text's start and room, the right text as
/// drawn (elided to its share) and its width. `paint`'s, and the tooltip's (D-064).
struct Parts {
    left_x: f32,
    left_room: f32,
    right: String,
    right_w: f32,
}

fn parts(p: &mut Painter<'_>, bar: Rect, left: &str, right: &str) -> Parts {
    let width = (bar.w - 20.0).max(0.0);
    if right.is_empty() {
        return Parts {
            left_x: bar.x + 10.0,
            left_room: width,
            right: String::new(),
            right_w: 0.0,
        };
    }
    let cap = if left.is_empty() { width } else { width * 0.60 };
    let right = p.elide(Face::Ui, 12.0, right, cap);
    let right_w = p.measure(Face::Ui, 12.0, &right);
    let gap = if right.is_empty() { 0.0 } else { 16.0 };
    Parts {
        left_x: bar.x + 10.0,
        left_room: (width - right_w - gap).max(0.0),
        right,
        right_w,
    }
}

pub(super) fn paint(p: &mut Painter<'_>, bar: Rect, pal: &Palette, left: &str, right: &str) {
    let y = bar.cy() + 0.5;
    let at = parts(p, bar, left, right);
    if !at.right.is_empty() {
        p.text_right(Face::Ui, 12.0, bar.right() - 10.0, y, &at.right, pal.muted);
    }
    p.text(Face::Ui, 12.0, at.left_x, y, left, pal.muted, at.left_room);
}

/// The side of the status bar under `(x, y)` whose text is cut off: `false` the left, `true` the
/// right, the part of the bar it is drawn in and its whole text. None where the text fits.
pub(super) fn cut_at(
    p: &mut Painter<'_>,
    bar: Rect,
    left: &str,
    right: &str,
    x: f32,
    y: f32,
) -> Option<(bool, Rect, String)> {
    if !bar.contains(x, y) {
        return None;
    }
    let at = parts(p, bar, left, right);
    let right_x = bar.right() - 10.0 - at.right_w;
    if !at.right.is_empty() && x >= right_x {
        let r = Rect::new(right_x, bar.y, at.right_w, bar.h);
        return (at.right != right).then(|| (true, r, right.to_string()));
    }
    let left_w = p.measure(Face::Ui, 12.0, left);
    let shown = left_w.min(at.left_room);
    if left.is_empty() || x > at.left_x + shown {
        return None;
    }
    let r = Rect::new(at.left_x, bar.y, shown, bar.h);
    (left_w > at.left_room).then(|| (false, r, left.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{host::fake, look::*};
    use mdshared_ui::settings::{Outcome, Value};

    fn app() -> App {
        fake::reset();
        fake::with(|h| {
            h.pl = vec![String::new(); 4];
            h.status_lengths = Some(vec![180.0, 185.0, 396.0, 39.0]);
            h.pl_selected = vec![true, false, false, false];
        });
        App::new(1.0, 1100, 700)
    }

    #[test]
    fn status_uses_playlist_for_zero_or_one_selected_and_duration_of_a_multi_selection() {
        let mut a = app();
        assert_eq!(a.status_right(true), "4 items, 13:20");
        fake::with(|h| h.pl_selected = vec![false; 4]);
        a.event(host::EV_SELECTION, 0.0);
        assert_eq!(a.status_right(true), "4 items, 13:20");
        fake::with(|h| h.pl_selected = vec![true, true, true, false]);
        a.event(host::EV_SELECTION, 0.0);
        assert_eq!(a.status_right(true), "3 items selected, 12:41");
        fake::with(|h| h.status_lengths = Some(vec![42.0]));
        a.event(host::EV_PLAYLIST, 0.0);
        assert_eq!(a.status_right(true), "1 item, 0:42");
    }

    #[test]
    fn status_pending_never_shows_an_old_duration_and_completion_refreshes_it() {
        let mut a = app();
        fake::with(|h| {
            h.status_lengths = Some(vec![3600.0, 61.0, -1.0]);
            h.status_pending = true;
        });
        a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
        assert_eq!(a.status_right(true), "3 items");
        fake::with(|h| h.status_pending = false);
        a.event(host::EV_STATUS_TOTAL, 0.0);
        assert_eq!(a.status_right(true), "3 items, 1:01:01");
    }

    #[test]
    fn status_total_is_never_requested_on_a_paint_tick_focus_or_playback_change() {
        let mut a = app();
        let reads = fake::with(|h| h.status_reads);
        a.paint();
        a.tick();
        a.event(host::EV_TIME, 1.0);
        a.event(host::EV_NEW_TRACK, 0.0);
        a.event(host::EV_SELECTION, host::EV_SELECTION_FOCUS);
        assert_eq!(fake::with(|h| h.status_reads), reads);
        a.event(host::EV_SELECTION, 0.0);
        assert_eq!(fake::with(|h| h.status_reads), reads + 1);
    }

    #[test]
    fn status_flags_follow_events_and_order_is_not_duplicated_in_the_toolbar() {
        let mut a = app();
        fake::with(|h| h.status_flags = LOCKED);
        a.event(host::EV_PLAYLISTS, 0.0);
        assert_eq!(a.status_right(true), "4 items, 13:20  ·  Locked");
        fake::with(|h| {
            h.status_flags |= STOP_AFTER;
            h.order = 1;
        });
        a.event(host::EV_STATUS_FLAGS, 0.0);
        a.refresh();
        assert_eq!(
            a.status_right(true),
            "4 items, 13:20  ·  Locked  ·  Stop after current"
        );
        assert_eq!(
            a.status_right(false),
            "4 items, 13:20  ·  Locked  ·  Stop after current  ·  Order: Repeat"
        );
        fake::with(|h| h.status_flags = 0);
        a.event(host::EV_STATUS_FLAGS, 0.0);
        assert_eq!(a.status_right(true), "4 items, 13:20");
    }

    #[test]
    fn status_script_refreshes_on_playback_events_not_the_timer_and_bad_script_uses_default() {
        let mut a = app();
        let script = "$upper(%title%)";
        fake::with(|h| {
            h.state = 1;
            h.status_formats.insert(script.into(), Some("TITLE".into()));
            h.status_formats.insert("$bad(".into(), None);
            h.status_text = "Default text".into();
        });
        a.look_outcome(Outcome::Changed {
            id: ID_STATUS_FORMAT,
            value: Value::Text(script.into()),
        });
        a.event(host::EV_NEW_TRACK, 0.0);
        assert_eq!(a.status_text(), "TITLE");
        let reads = fake::with(|h| h.status_format_reads);
        a.tick();
        assert_eq!(fake::with(|h| h.status_format_reads), reads);
        fake::with(|h| {
            h.status_formats
                .insert(script.into(), Some("UPDATED".into()))
        });
        a.event(host::EV_TIME, 2.0);
        assert_eq!(a.status_text(), "UPDATED");
        a.look_outcome(Outcome::Changed {
            id: ID_STATUS_FORMAT,
            value: Value::Text("$bad(".into()),
        });
        assert_eq!(a.status_text(), "Default text");
    }

    #[test]
    fn status_look_edits_save_and_each_segment_can_be_disabled() {
        let mut a = app();
        fake::with(|h| h.status_flags = LOCKED);
        a.event(host::EV_STATUS_FLAGS, 0.0);
        a.look_outcome(Outcome::Changed {
            id: ID_STATUS_SUMMARY,
            value: Value::Bool(false),
        });
        assert_eq!(a.status_right(true), "Locked");
        a.look_outcome(Outcome::Changed {
            id: ID_STATUS_MARKS,
            value: Value::Bool(false),
        });
        assert_eq!(a.status_right(false), "");
        a.look_outcome(Outcome::Changed {
            id: ID_STATUS_TRACK,
            value: Value::Bool(false),
        });
        assert_eq!(a.status_text(), "");
        a.look_outcome(Outcome::Changed {
            id: ID_STATUS_FORMAT,
            value: Value::Text("%artist% | %title%".into()),
        });
        let restart = App::new(1.0, 1100, 700);
        assert_eq!(restart.look.status.script(), "%artist% | %title%");
        assert_eq!(restart.status_text(), "");
        assert_eq!(restart.status_right(false), "");
        assert!(restart.look.status == a.look.status);
    }

    #[test]
    fn status_menu_hint_replaces_both_sides_and_reverting_restores_the_summary() {
        let mut a = app();
        a.set_status_override(Some("Menu help".into()));
        assert_eq!(a.status_text(), "Menu help");
        assert_eq!(a.status_right(true), "");
        a.set_status_override(None);
        assert_eq!(a.status_right(true), "4 items, 13:20");
    }
}
