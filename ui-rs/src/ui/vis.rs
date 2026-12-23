//! When mdplay's own visualizer reads and moves (D-040, D-144): only while its pane shows, playing
//! or settling, at the display's rate (D-148); and a frame of it alone paints and sends what changed in
//! its pane alone (D-145). Each frame while it plays reads the audio heard since the last
//! (`host::vis_pcm`), hands it to the analysis's worker and takes the worker's latest output; the
//! bars step toward it by time.

use super::{App, Depth, card_over, cast_shadows, casts_shadows, frost};
use crate::host::{self, VIS_PCM_CAP, VisPcm, VisSource};
use crate::layout::{Node, Solved, SolvedKind};
use crate::spectrum::settings::{Column, VisSettings};
use crate::spectrum::view::{self, Scene};
use crate::spectrum::{self, Levels, MAX_BARS};
use crate::theme::Skin;
use crate::vispro::engine::Output;
use crate::vispro::loudness::Readout;
use crate::vispro::worker::{Piece, Worker};
use mdshared_ui::gfx::{Painter, Rect};
use std::time::{Duration, Instant};

/// How often the loudness figures are refreshed: faster cannot be read, and each costs text.
pub const READOUT_EVERY: Duration = Duration::from_millis(100);
const TAP_NOTE_DELAY: Duration = Duration::from_millis(450);

/// The visualizer's state between frames.
pub struct Vis {
    pub settings: VisSettings,
    pub levels: Levels,
    /// The levels as last drawn, to tell whether a step changed anything (kept, not made anew).
    drawn: Levels,
    /// The read's buffer, kept from frame to frame.
    pcm: Box<[f32]>,
    worker: Worker,
    /// The analysis's latest output, and the spectrogram's columns not yet laid in.
    pub out: Output,
    pub columns: Vec<u8>,
    /// The loudness figures shown, and when they were last refreshed.
    pub readout: Readout,
    readout_at: Option<Instant>,
    /// What the last read said of the source (the tap live or not), for the pane's note.
    pub source: VisPcm,
    /// Short excursions to the core stream are common around playback transitions.
    tap_fallback_since: Option<Instant>,
    show_tap_fallback: bool,
    /// The spectrogram's picture (D-146).
    pub picture: spectrum::spectrogram::Picture,
    /// The bars' heights the output gives, kept.
    target: Box<[f32; MAX_BARS]>,
    /// The visualisation stream is held (a read was made and it was not let go since).
    pub open: bool,
    /// When the levels last stepped; none while they rest.
    last: Option<Instant>,
    /// The latency check (timing log on only, D-144): the track time of a click read in silence
    /// and not yet shown; whether its frame was logged.
    click: Option<f64>,
    click_logged: bool,
    /// A frame of the spectrum alone waits to be painted and sent.
    pub pending: bool,
    /// What that frame changed in the pane (logical px), D-145.
    pub dirty: Option<Rect>,
    /// The note last drawn over the plot.
    note_drawn: Option<&'static str>,
    /// The display's vertical blanks: one blank's time and the period (D-148); none where DWM cannot
    /// say (Wine), or the window is on a display of another rate.
    pub grid: Option<(Instant, Duration)>,
    /// The frames' intervals in ms, for the timing log's histogram (D-148), and when it was last
    /// written.
    intervals: Vec<f32>,
    intervals_at: Option<Instant>,
    /// A right press on the pane waits for its release (D-147).
    pub right: bool,
    /// The pointer over the pane, for the hover readout (D-147).
    pub hover: Option<(f32, f32)>,
}

impl Default for Vis {
    fn default() -> Self {
        let settings = VisSettings::default();
        let cfg = settings.config(0);
        // Tests and shots run the analysis inline, so what they draw is what they fed.
        let worker = if cfg!(test) {
            Worker::inline(cfg)
        } else {
            Worker::new(cfg)
        };
        Vis {
            levels: Levels::with_bars(settings.bars),
            drawn: Levels::with_bars(settings.bars),
            settings,
            pcm: Box::default(),
            worker,
            out: Output::default(),
            columns: Vec::new(),
            readout: Readout::default(),
            readout_at: None,
            source: VisPcm::default(),
            tap_fallback_since: None,
            show_tap_fallback: false,
            picture: Default::default(),
            target: Box::new([0.0; MAX_BARS]),
            open: false,
            last: None,
            click: None,
            click_logged: false,
            pending: false,
            dirty: None,
            note_drawn: None,
            grid: None,
            intervals: Vec::new(),
            intervals_at: None,
            right: false,
            hover: None,
        }
    }
}

impl Vis {
    /// Reads the audio heard since the last read and hands it to the analysis; takes the
    /// analysis's latest. Whether there is an output to draw.
    fn read(&mut self, source: VisSource, now: Instant) -> bool {
        if self.pcm.is_empty() {
            self.pcm = vec![0.0; VIS_PCM_CAP].into_boxed_slice();
        }
        let (got, said) = host::vis_pcm(&mut self.pcm, source);
        if got.is_some() || !said.tap_first || !self.source.tap_live {
            self.source = said;
        }
        if source == VisSource::BeforeDsp && self.source.tap_first {
            let since = *self.tap_fallback_since.get_or_insert(now);
            self.show_tap_fallback = now.saturating_duration_since(since) >= TAP_NOTE_DELAY;
        } else {
            self.clear_tap_fallback();
        }
        if let Some(p) = got {
            let n = p.frames * p.channels;
            if host::timing_on() && self.click.is_none() {
                // The first sound after silence: a click of the latency check's file.
                if let Some(i) = self.pcm[..n].iter().position(|v| *v != 0.0) {
                    let at = p.track_time + (i / p.channels.max(1)) as f64 / p.rate as f64;
                    self.click = Some(at);
                    self.click_logged = false;
                }
            }
            self.worker.push(
                Piece {
                    samples: n,
                    rate: p.rate,
                    channels: p.channels,
                    mask: p.mask,
                    track: p.track,
                    epoch: p.epoch,
                    gap: p.gap,
                    track_time: p.track_time,
                },
                &self.pcm[..n],
            );
        }
        self.worker.take(&mut self.out, &mut self.columns);
        if let Some(at) = self.click {
            if self.out.peaks[0] > 0.0 && !self.click_logged {
                self.click_logged = true;
                let pos = host::pb_position();
                host::timing(&format!(
                    "mdplay: visualizer click at {at:.4} s shown at position {pos:.4} s: {:.1} ms ({})",
                    (pos - at) * 1000.0,
                    if self.source.tap_live {
                        "before DSP, the tap"
                    } else {
                        "after DSP, the stream"
                    }
                ));
            } else if self.out.peaks[0] == 0.0 && self.click_logged {
                self.click = None;
            }
        }
        self.out.analyses > 0
    }

    /// The bars' and the meters' heights from the output.
    fn targets(&mut self) -> [f32; 2] {
        let s = &self.settings;
        spectrum::bar_levels(
            &self.out.bands,
            &self.out.layout,
            s.floor_db,
            s.top_db,
            s.tilt,
            &mut self.target,
        );
        match s.column {
            // The loudness column's bars: momentary and short-term (D-145).
            Column::Loudness => [
                view::lufs_level(self.out.meter.momentary),
                view::lufs_level(self.out.meter.short_term),
            ],
            _ => [
                spectrum::meter_level(self.out.peaks[0]),
                spectrum::meter_level(self.out.peaks[1]),
            ],
        }
    }

    /// The loudness figures shown, refreshed from the output every [`READOUT_EVERY`]: whether
    /// they changed.
    fn refresh_readout(&mut self, now: Instant) -> bool {
        if self
            .readout_at
            .is_some_and(|t| now.saturating_duration_since(t) < READOUT_EVERY)
        {
            return false;
        }
        self.readout_at = Some(now);
        if view::same_figures(&self.readout, &self.out.meter) {
            return false;
        }
        self.readout.clone_from(&self.out.meter);
        true
    }

    /// The note the pane writes over its plot: the source it reads, when it is not the one asked
    /// for (D-141: no tap in the chain reads after DSP, and says so).
    pub(super) fn note(&self) -> Option<&'static str> {
        if self.out.rate > 0 && self.settings.lo_hz > self.out.rate as f32 / 2.0 {
            return Some("Frequency range is above this track's Nyquist frequency.");
        }
        if self.settings.source != VisSource::BeforeDsp || self.source.tap_live {
            return None;
        }
        if self.source.tap_late {
            Some(
                "After DSP: mdplay tap is not first. DSPs ahead of it can be flushed on track changes, affecting gapless playback.",
            )
        } else if self.source.tap_first {
            self.show_tap_fallback
                .then_some("Using after-DSP audio. mdplay tap is first in the DSP chain, but its audio is currently unavailable.")
        } else {
            Some("After DSP: add mdplay tap first in the DSP chain to see before it")
        }
    }

    fn clear_tap_fallback(&mut self) {
        self.tap_fallback_since = None;
        self.show_tap_fallback = false;
    }

    /// The pane, whole (a paint of the window).
    pub fn paint(&self, p: &mut Painter, r: Rect, skin: &Skin) {
        let scene = Scene {
            levels: &self.levels,
            out: &self.out,
            readout: &self.readout,
            settings: &self.settings,
            spectrogram: Some(&self.picture),
            note: self.note(),
            hover: self.hover,
        };
        view::paint_pane(p, r, &scene, skin);
    }
}

/// How long before a vertical blank a frame is aimed: time to read, paint the pane and send it.
pub const GRID_LEAD: Duration = Duration::from_micros(2500);

/// The visualizer's frame period for a display period and a cap (D-148): the display's own, half
/// its rate, or at most 60 a second.
pub fn capped_period(display: Duration, cap: crate::spectrum::settings::RateCap) -> Duration {
    use crate::spectrum::settings::RateCap;
    let display = if display.is_zero() {
        Duration::from_micros(16_667)
    } else {
        display
    };
    match cap {
        RateCap::Display => display,
        RateCap::Half => display * 2,
        RateCap::Sixty => display.max(Duration::from_micros(16_667)),
    }
}

/// The first frame time on the display's grid of vertical blanks (`anchor` plus whole periods
/// `p`, less `lead` to paint and send before the blank) that is no earlier than half a period
/// before `due` (D-148). `due` itself without a grid, or with a period that is not one.
pub fn on_grid(due: Instant, grid: Option<(Instant, Duration)>, lead: Duration) -> Instant {
    let Some((anchor, p)) = grid.filter(|(_, p)| *p >= Duration::from_millis(2)) else {
        return due;
    };
    let p_s = p.as_secs_f64();
    // Signed seconds from the anchor to the earliest time the frame may take.
    let earliest = due.checked_sub(p / 2).unwrap_or(due);
    let from = if earliest >= anchor {
        earliest.duration_since(anchor).as_secs_f64()
    } else {
        -anchor.duration_since(earliest).as_secs_f64()
    } + lead.as_secs_f64();
    let k = (from / p_s).ceil();
    let at = k * p_s - lead.as_secs_f64();
    if at >= 0.0 {
        anchor + Duration::from_secs_f64(at)
    } else {
        anchor
            .checked_sub(Duration::from_secs_f64(-at))
            .unwrap_or(due)
    }
}
/// Where the slot `element` shows in the solved tree: a split's slot, or a stack's active tab
/// (its page); and the rectangle of what holds it (the slot, or the whole stack), which is the
/// card with Cards. None when it is not in the tree or is a tab behind another.
pub fn shown_rect(node: &Node, s: &Solved, element: &str) -> Option<(Rect, Rect)> {
    match (node, &s.kind) {
        (Node::Slot(slot), SolvedKind::Slot) => {
            (slot.element == element).then_some((s.rect, s.rect))
        }
        (
            Node::Tabs(t),
            SolvedKind::Tabs {
                content,
                active,
                inner,
                ..
            },
        ) => {
            let c = t.children.get(*active)?;
            match c.element() {
                Some(e) => (e == element).then_some((*content, s.rect)),
                // In a sub-layout inside the tab (D-100).
                None => shown_rect(&c.node, inner, element),
            }
        }
        (Node::Split(sp), SolvedKind::Split { children, .. }) => sp
            .children
            .iter()
            .zip(children)
            .find_map(|(n, c)| shown_rect(n, c, element)),
        _ => None,
    }
}

impl App {
    pub(crate) fn vis_clear_fallback_note(&mut self) {
        self.vis.clear_tap_fallback();
    }

    /// The spectrum's pane as it shows now; None when it is not shown.
    pub(super) fn vis_rect(&self) -> Option<Rect> {
        self.vis_place().map(|(pane, _)| pane)
    }

    /// The spectrum's pane and what holds it (its card with Cards), as they show now.
    fn vis_place(&self) -> Option<(Rect, Rect)> {
        let main = self.main_rect();
        let solved = self.lay.solve(main);
        shown_rect(self.lay.root(), &solved, spectrum::ELEMENT)
            .filter(|(r, _)| r.w > 0.0 && r.h > 0.0)
    }

    /// Which audio the visualizer reads (D-141).
    fn vis_source(&self) -> VisSource {
        self.vis.settings.source
    }

    pub(super) fn vis_prepare(&self, solved: &Solved) {
        let pane = shown_rect(self.lay.root(), solved, spectrum::ELEMENT);
        let visible = !self.editing && pane.is_some_and(|(r, _)| r.w > 0.0 && r.h > 0.0);
        host::vis_prepare(visible.then_some(self.vis_source()));
    }

    pub fn vis_clock_running(&self) -> bool {
        self.vis.open
    }

    fn vis_live(&self) -> bool {
        self.st.play.playing && !self.st.play.paused
    }

    /// When the spectrum's next frame is due: while its pane shows and it plays or still settles;
    /// never in Layout Editing Mode.
    pub(super) fn vis_next(&self) -> Option<Instant> {
        if self.editing
            || (self.vis.last.is_none() && !self.vis_live())
            || self.vis_rect().is_none()
        {
            return None;
        }
        self.vis_deadline()
    }

    fn vis_deadline(&self) -> Option<Instant> {
        if self.vis.last.is_none() && !self.vis_live() {
            return None;
        }
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        Some(match self.vis.last {
            Some(t) => on_grid(t + self.vis_period(), self.vis.grid, GRID_LEAD),
            None => now,
        })
    }

    /// A frame came: while the pane shows, the stream is read (playing) and the levels step toward
    /// it, or toward nothing; a frame of the pane alone is then asked for. The stream is let go
    /// once nothing moves or the pane is gone.
    pub(super) fn vis_frame(&mut self) {
        if self.editing || self.vis_deadline().is_none() {
            self.vis_rest();
            return;
        }
        let Some(pane) = self.vis_rect() else {
            self.vis_rest();
            return;
        };
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        // The timer is shared: a frame another motion asked for, before this one's is due, is not
        // a step (the bars rise by a share of the way each step).
        let (period, grid) = (self.vis_period(), self.vis.grid);
        if self
            .vis
            .last
            .is_some_and(|t| now + self.moving.slack < on_grid(t + period, grid, GRID_LEAD))
        {
            return;
        }
        let dt = self
            .vis
            .last
            .map(|t| now.saturating_duration_since(t).as_secs_f32())
            .unwrap_or(spectrum::FRAME_MS as f32 / 1000.0);
        if self.vis.last.is_some() {
            self.vis_log_interval(now, dt);
        }
        let mut meters = None;
        if self.vis_live() {
            self.vis.open = true;
            if self.vis.read(self.vis_source(), now) {
                meters = Some(self.vis.targets());
            }
        }
        let picture = self.vis_picture(pane, dt);
        self.vis.drawn.clone_from(&self.vis.levels);
        let target = &self.vis.target[..];
        let mo = self.vis.settings.motion;
        let moving = self
            .vis
            .levels
            .step_with(meters.map(|m| (target, m)), dt, &mo);
        let note = self.vis.note();
        let figures = self.vis.refresh_readout(now);
        // A step that left every bar where it was drawn (silence, a still sound) is not painted
        // (D-043): the stream is read again at the next frame, which is asked for here. One that
        // did paints what it changed (D-145).
        let changed = if note != self.vis.note_drawn {
            self.vis.note_drawn = note;
            Some(pane)
        } else {
            view::changed_scaled(
                pane,
                &self.vis.settings,
                &self.vis.drawn,
                &self.vis.levels,
                figures,
                self.scale,
            )
        };
        let changed = match (changed, picture) {
            (Some(a), Some(b)) => Some(view::union(a, b)),
            (a, b) => a.or(b),
        };
        if let Some(c) = changed.filter(|c| c.w > 0.0 && c.h > 0.0) {
            self.vis.pending = true;
            self.vis.dirty = Some(match self.vis.dirty {
                Some(d) => view::union(d, c),
                None => c,
            });
        }
        if moving || self.vis_live() {
            self.vis.last = Some(now);
        } else {
            self.vis.last = None;
            self.vis_close();
        }
        if !self.vis.pending {
            self.update_frame_deadline(self.vis_deadline());
        }
    }

    /// The spectrogram (D-146): its picture follows the plot's size in device pixels (and the
    /// analysis its rows), takes the columns the analysis made and moves on by the frame's time
    /// (D-262). The plot when anything in it is to be drawn again.
    fn vis_picture(&mut self, pane: Rect, dt: f32) -> Option<Rect> {
        use crate::spectrum::settings::Mode;
        if self.vis.settings.mode != Mode::Spectrogram {
            self.vis.columns.clear();
            return None;
        }
        let g = view::geom(pane, self.vis.levels.count, self.vis.settings.column)?;
        let s = self.scale;
        let rows = (g.plot.h * s).round().max(0.0) as usize;
        let cols = (g.plot.w * s).round().max(0.0) as usize;
        let mut redraw = false;
        if self.vis.picture.resize(rows, cols) {
            let cfg = self.vis.settings.config(self.vis.picture.size().0);
            self.vis.worker.set_config(cfg);
            self.vis.columns.clear();
            redraw = true;
        }
        let skin = self.skin;
        let vis = &mut self.vis;
        vis.picture.feed(&vis.columns, vis.out.rows);
        vis.columns.clear();
        // A new palette, range or scheme recolours it, moving or not.
        redraw |= vis.picture.add(&[], rows, &vis.settings, &skin);
        redraw |= vis
            .picture
            .advance(dt, vis.settings.px_per_s, &vis.settings, &skin);
        redraw.then_some(g.plot)
    }

    /// The visualizer's frame period now (D-148).
    pub(super) fn vis_period(&self) -> Duration {
        capped_period(self.moving.slack * 2, self.vis.settings.rate_cap)
    }

    /// The display's vertical blanks, from the window (D-148): a blank's time and the period.
    pub fn set_vis_grid(&mut self, grid: Option<(Instant, Duration)>) {
        self.vis.grid = grid;
    }

    /// The timing log's frame histogram (D-148): every two seconds of frames, their intervals'
    /// 10th, 50th and 90th percentile and the longest, against the period asked for.
    fn vis_log_interval(&mut self, now: Instant, dt: f32) {
        if !host::timing_on() {
            return;
        }
        if self.vis.intervals.len() < 1024 {
            self.vis.intervals.push(dt * 1000.0);
        }
        let since = *self.vis.intervals_at.get_or_insert(now);
        if now.saturating_duration_since(since) < Duration::from_secs(2) {
            return;
        }
        let mut v = std::mem::take(&mut self.vis.intervals);
        v.sort_by(f32::total_cmp);
        let at = |p: f32| v[((v.len() - 1) as f32 * p).round() as usize];
        host::timing(&format!(
            "mdplay: visualizer frames: {} in 2 s, period {:.2} ms, intervals p10 {:.2} p50 {:.2} p90 {:.2} max {:.2} ms, grid {}",
            v.len(),
            self.vis_period().as_secs_f32() * 1000.0,
            at(0.1),
            at(0.5),
            at(0.9),
            at(1.0),
            if self.vis.grid.is_some() { "on" } else { "off" },
        ));
        v.clear();
        self.vis.intervals = v;
        self.vis.intervals_at = Some(now);
    }

    /// The look's visualizer settings, when they are not the pane's yet (a look loaded, a look
    /// file opened, the menu's change saved).
    pub(super) fn apply_vis_look(&mut self) {
        if self.vis.settings != self.look.vis {
            let old = &self.vis.settings;
            if (old.lo_hz, old.hi_hz) != (self.look.vis.lo_hz, self.look.vis.hi_hz) {
                self.vis.picture.resize(0, 0);
                self.vis.columns.clear();
            }
            self.vis.settings = self.look.vis.clone();
            self.vis_settings_changed();
        }
        if self.vis.settings.mode == crate::spectrum::settings::Mode::Spectrogram {
            let rows = self.vis.picture.size().0;
            if self
                .vis
                .picture
                .add(&[], rows, &self.vis.settings, &self.skin)
            {
                self.dirty = true;
            }
        }
    }

    /// The visualizer's settings changed (D-147): the analysis follows, the bars are laid out
    /// again, the spectrogram's picture is let go when it is not the view, and the window is
    /// painted whole.
    pub(super) fn vis_settings_changed(&mut self) {
        use crate::spectrum::settings::Mode;
        let s = &self.vis.settings;
        if s.mode != Mode::Spectrogram {
            self.vis.picture.resize(0, 0);
        }
        let cfg = s.config(self.vis.picture.size().0);
        let bars = s.bars.clamp(1, MAX_BARS);
        self.vis.worker.set_config(cfg);
        if self.vis.levels.count != bars {
            self.vis.levels = Levels::with_bars(bars);
            self.vis.drawn = Levels::with_bars(bars);
        }
        self.vis.readout_at = None;
        self.dirty = true;
    }

    /// The pane is not shown (or it is editing): the levels rest at nothing and the stream goes.
    pub(super) fn vis_rest(&mut self) {
        if self.vis.last.take().is_some() {
            self.vis.levels = Levels::with_bars(self.vis.settings.bars);
            self.vis.dirty = None;
        }
        self.vis_close();
    }

    fn vis_close(&mut self) {
        if self.vis.open {
            self.vis.open = false;
            self.vis.clear_tap_fallback();
            host::vis_close();
        }
    }

    /// Whether a motion may be drawn in the pane: a tab stack's page coming in, or one whose place
    /// is not known.
    fn vis_moved(&self) -> bool {
        use super::motion::{LOOSE, PANES};
        self.moving.parts == 0 || self.moving.parts & (PANES | LOOSE) != 0
    }

    /// Whether one of mdplay's popups, or one fading out, lies over `r` (D-263).
    pub(super) fn covered(&self, r: Rect) -> bool {
        // A popup just opened has no place yet.
        let unplaced = self.popup_open() && self.moving.drawn.is_none();
        unplaced
            || self.popup_cuts().iter().any(|c| {
                let c = c.inset(-mdshared_ui::menu::MENU_DROP - 4.0);
                c.x < r.right() && r.x < c.right() && c.y < r.bottom() && r.y < c.bottom()
            })
    }

    /// Whether this paint can be the spectrum's pane alone: nothing waits for a whole paint, and
    /// nothing moves in the pane or lies over it. A menu open elsewhere leaves its frames its own
    /// (D-263).
    pub(super) fn vis_alone(&self) -> bool {
        self.vis.pending
            && !self.dirty
            && !(self.moving.anim_busy && self.vis_moved())
            && self.row_drag.is_none()
            && !self.modal_form_open()
            && self.palette.is_none()
            && !self.vis_rect().is_some_and(|r| self.covered(r))
            && !self.editing
            && self.hover_split.is_none()
            && self.rename.is_none()
            // A tooltip over the pane makes the frame the whole window's (D-064); one beside it
            // leaves the pane's frames its own (D-133).
            && (!self.tip_over_window() || !self.tip_over_pane(self.vis_rect()))
    }

    /// What a frame of the pane alone paints: its changed part, out to whole device pixels so
    /// the paint and the blit cover the same ones; the pane when nothing narrower is known.
    fn vis_paint_rect(&self) -> Option<(Rect, Rect, Rect)> {
        let (r, holder) = self.vis_place()?;
        let d = self.vis.dirty.unwrap_or(r);
        let s = self.scale;
        let x0 = (d.x.max(r.x) * s).floor() / s;
        let y0 = (d.y.max(r.y) * s).floor() / s;
        let x1 = (d.right().min(r.right()) * s).ceil() / s;
        let y1 = (d.bottom().min(r.bottom()) * s).ceil() / s;
        (x1 > x0 && y1 > y0).then(|| (Rect::new(x0, y0, x1 - x0, y1 - y0), r, holder))
    }

    /// The spectrum's pane alone painted into the frame, within what changed (D-145); the rest of
    /// the frame stays as drawn. What a whole paint lays over the pane is laid over it again, in
    /// the same order: the card's corners and border (Cards), the shadow the bars and the status
    /// bar cast, and the backdrop's marks.
    pub(super) fn paint_vis(&mut self) {
        self.vis.pending = false;
        let place = self.vis_paint_rect();
        self.vis.dirty = None;
        let Some((d, r, holder)) = place else {
            return;
        };
        let main = self.main_rect();
        let skin = self.skin;
        let chrome = self.chrome(&self.geom());
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        let clip = p.clip(d);
        self.vis.paint(&mut p, r, &skin);
        if skin.depth == Depth::Cards {
            card_over(&mut p, &skin, holder);
        }
        if casts_shadows(&skin, main) {
            cast_shadows(&mut p, &skin, main);
        }
        // The backdrop's marks, as a whole paint leaves them in the pane (a card's rounded corners).
        let within = p.dev_rect(d);
        frost::mark_chrome_within(&mut p, &chrome, within);
        p.restore(clip);
        self.sent.painted_part(super::device_area(within));
    }

    /// The device pixels a frame of the spectrum alone changes (x, y, w, h), for the window to
    /// send; None when no such frame waits.
    #[cfg(test)]
    pub fn vis_dirty_px(&self) -> Option<[i32; 4]> {
        if !self.vis_alone() {
            return None;
        }
        let (r, _, _) = self.vis_paint_rect()?;
        let s = self.scale;
        let x0 = (r.x * s).round() as i32;
        let y0 = (r.y * s).round() as i32;
        let x1 = (r.right() * s).round() as i32;
        let y1 = (r.bottom() * s).round() as i32;
        Some([x0, y0, x1 - x0, y1 - y0])
    }
}

#[cfg(test)]
mod pcm_tests {
    use super::*;

    #[test]
    fn the_pcm_buffer_is_allocated_at_first_read_and_reused() {
        let mut vis = Vis::default();
        let now = Instant::now();
        assert!(vis.pcm.is_empty());
        vis.read(VisSource::AfterDsp, now);
        let storage = vis.pcm.as_ptr();
        assert_eq!(vis.pcm.len(), VIS_PCM_CAP);
        vis.read(VisSource::AfterDsp, now);
        assert_eq!(vis.pcm.as_ptr(), storage);
    }
}
