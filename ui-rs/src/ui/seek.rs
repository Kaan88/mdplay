//! The seek bar's smooth progress (D-043). foobar2000 is asked for the position on the 200 ms
//! tick; between two reads the bar shows the position as it runs on from the last read, by the
//! frames' clock. A frame is asked for only when the fill reaches the next half device pixel or
//! the time's second turns over, and never sooner than a display period after the last, so a long
//! track costs a few frames a second and a short one at most the display's rate. A read close to
//! the running position keeps it (no step back at normal speed); one that is not (a seek, a new
//! track, a stall, a tempo other than 1x) starts it again from the read.

use super::{App, Painter, frost, paint_seek_row, seek_fraction};
use mdshared_ui::gfx::Rect;
use std::time::{Duration, Instant};

/// How far a read may be from the running position before the bar takes the read: beyond what
/// the tick's own lag and foobar2000's output buffer explain.
pub(super) const RESYNC_S: f64 = 0.35;
/// The fill moves in steps of this many device pixels: its end is drawn anti-aliased, so half a
/// pixel shows.
pub(super) const STEP_PX: f64 = 0.5;
/// Half the band a step paints: the thumb at its largest (6) and the times' 12 px line, with room.
const BAND: f32 = 9.0;
/// The least time between two steps of the bar that each repaint the whole window (D-043).
pub(super) const WHOLE_STEP: Duration = Duration::from_millis(50);

impl App {
    fn running(&self) -> bool {
        self.st.play.playing && !self.st.play.paused && self.seek_drag.is_none()
    }

    /// The position the bar and the time show now.
    pub(super) fn shown_position(&self, now: Instant) -> f64 {
        match self.pos_base {
            Some((pos, at)) if self.running() => {
                let p = pos + now.saturating_duration_since(at).as_secs_f64();
                if self.st.length > 0.0 {
                    p.min(self.st.length)
                } else {
                    p
                }
            }
            _ => self.st.position,
        }
    }

    /// A position read from foobar2000 at `now`, while it plays (`running`): true when the bar
    /// takes it, false when the running position is kept (the read is within `RESYNC_S`).
    pub(super) fn position_read(&mut self, read: f64, running: bool, now: Instant) -> bool {
        if !running {
            self.pos_base = None;
            return true;
        }
        let keep = self
            .pos_base
            .is_some_and(|_| (read - self.shown_position(now)).abs() <= RESYNC_S);
        if !keep {
            self.pos_base = Some((read, now));
        }
        !keep
    }

    /// The position jumped to `pos` (a seek the user made): the bar runs on from there.
    pub(super) fn position_set(&mut self, pos: f64, now: Instant) {
        self.st.position = pos;
        if self.pos_base.is_some() {
            self.pos_base = Some((pos, now));
        }
    }

    /// The seek bar's track in device pixels; 0 when the bar is not shown.
    pub(super) fn seek_track_px(&self) -> f64 {
        let seek = self.geom().seek;
        if seek.w > 12.0 {
            f64::from((seek.w - 12.0) * self.scale)
        } else {
            0.0
        }
    }

    /// A frame came: the bar is drawn again when it is due to move, or within the frame's slack
    /// of it (the frame after would be later than this one is early).
    pub(super) fn seek_frame(&mut self, now: Instant) {
        if self
            .seek_due
            .is_some_and(|at| at <= now + self.moving.slack)
        {
            self.seek_pending = true;
        }
    }

    /// The time a paint at `now` draws the bar for: its step's when that is waiting and was due a
    /// little after now (within the frame's slack), so the step shows the half pixel it was for and
    /// the next is a whole step on, not the same one again a frame later.
    pub(super) fn seek_time(&self, now: Instant) -> Instant {
        match self.seek_due {
            Some(at) if self.seek_pending && at > now => at,
            _ => now,
        }
    }

    /// Whether the step waiting is the frame's only change: then its row alone is painted and
    /// sent. Anything else moving, open or changed makes the frame the whole window's.
    pub(super) fn seek_alone(&self) -> bool {
        self.seek_pending && !self.dirty && self.seek_clear()
    }

    /// Whether the row can be painted on its own: it shows, and nothing moves in it or lies over it.
    pub(super) fn seek_clear(&self) -> bool {
        use super::motion::{BARS, LOOSE};
        let busy = self.moving.anim_busy
            && (self.moving.parts == 0 || self.moving.parts & (BARS | LOOSE) != 0);
        !busy
            && !self.modal_form_open()
            && self.palette.is_none()
            && !self.editing
            && self
                .seek_row()
                .is_some_and(|row| !self.covered(row) && !self.tip_over_pane(Some(row)))
    }

    /// Whether something open or held (a popup, Layout Editing Mode, a drag, a rename) makes each
    /// step of the bar a paint of the whole window: then the steps come `WHOLE_STEP` apart at
    /// least, not at the display's rate.
    fn seek_over_whole(&self) -> bool {
        self.row_drag.is_some()
            || self.popup_open()
            // A tooltip may lie over the bar's row (D-064).
            || self.tip_over_window()
            || self.editing
            || self.hover_split.is_some()
            || self.rename.is_some()
    }

    /// What a step of the bar changes: the bar and the times either side, across, and the band
    /// they are drawn in, `BAND` either side of the row's middle, so what reaches into the row's
    /// edges (the cards' shadows, the bars' hairline) is left as drawn. None when none shows.
    pub(super) fn seek_row(&self) -> Option<Rect> {
        let lay = self.geom();
        let row = [lay.time_l, lay.seek, lay.time_r]
            .into_iter()
            .filter(|r| r.w > 0.0 && r.h > 0.0)
            .reduce(|a, b| {
                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                Rect::new(
                    x,
                    y,
                    a.right().max(b.right()) - x,
                    a.bottom().max(b.bottom()) - y,
                )
            })?;
        let top = (row.cy() - BAND).max(row.y);
        let bottom = (row.cy() + BAND).min(row.bottom());
        Some(Rect::new(row.x, top, row.w, bottom - top))
    }

    /// The seek row alone painted into the frame, as a whole paint draws it: the bars' tone, the
    /// times and the bar at rest (no glide, the thumb settled), then the backdrop's marks.
    pub(super) fn paint_seek(&mut self, at: Instant) {
        self.seek_pending = false;
        let Some(r) = self.seek_row() else {
            return;
        };
        let lay = self.geom();
        let pal = self.skin.pal;
        let (playing, len) = (self.st.play.playing, self.st.length.max(0.0));
        let pos = self.shown_position(at);
        let seekable = playing && len > 0.0;
        let thumb = if seekable && self.hover == super::Hit::Seek {
            1.0
        } else {
            0.0
        };
        let chrome = self.chrome(&lay);
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        let clip = p.clip(r);
        p.fill(r, pal.bar);
        paint_seek_row(
            &mut p,
            &pal,
            &lay,
            playing,
            pos,
            len,
            seek_fraction(pos, len),
            thumb,
        );
        let within = p.dev_rect(r);
        frost::mark_chrome_within(&mut p, &chrome, within);
        p.restore(clip);
        self.sent.painted_part(super::device_area(within));
    }

    /// The device pixels a step of the bar alone changes (x, y, w, h); None when none waits.
    #[cfg(test)]
    pub fn seek_dirty_px(&self) -> Option<[i32; 4]> {
        if !self.seek_alone() {
            return None;
        }
        let r = self.seek_row()?;
        let s = self.scale;
        let x0 = (r.x * s).floor() as i32;
        let y0 = (r.y * s).floor() as i32;
        let x1 = (r.right() * s).ceil() as i32;
        let y1 = (r.bottom() * s).ceil() as i32;
        Some([x0, y0, x1 - x0, y1 - y0])
    }

    /// The bar's next step after a paint at `now`, kept for the frame that comes for it.
    pub(super) fn seek_schedule(&mut self, now: Instant) -> Option<Instant> {
        // Nothing of the row shows (a toolbar too narrow for the block): no steps.
        let due = if self.seek_row().is_some() {
            self.seek_next(self.seek_track_px(), now)
        } else {
            None
        };
        self.seek_due = if self.seek_over_whole() {
            due.map(|at| at.max(now + WHOLE_STEP))
        } else {
            due
        };
        self.seek_due
    }

    /// When the bar or the time next changes while it plays: the fill's next half pixel along a
    /// track `track_px` device pixels wide (0 when the bar is not shown), or the next second; at
    /// least a display period on, so a short track asks for no more frames than are shown.
    pub(super) fn seek_next(&self, track_px: f64, now: Instant) -> Option<Instant> {
        let len = self.st.length;
        if !self.running() || self.pos_base.is_none() || len.is_nan() || len <= 0.0 {
            return None;
        }
        let pos = self.shown_position(now);
        if pos >= len {
            return None;
        }
        let mut wait = pos.floor() + 1.0 - pos;
        if track_px > 0.0 {
            let speed = track_px / len;
            let px = pos * speed;
            let next = ((px / STEP_PX).floor() + 1.0) * STEP_PX;
            wait = wait.min((next - px) / speed);
        }
        let period = (self.moving.slack * 2).as_secs_f64();
        Some(now + Duration::from_secs_f64(wait.max(period).max(0.001)))
    }
}
