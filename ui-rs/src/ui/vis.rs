//! When mdplay's own spectrum reads and moves (D-040): only while its pane shows, playing or
//! settling, at `spectrum::FRAME_MS`; and a frame of it alone paints and sends its pane alone.

use super::{App, Depth, card_over, cast_shadows, casts_shadows, frost};
use crate::host::{self, VIS_BINS};
use crate::layout::{Node, Solved, SolvedKind};
use crate::spectrum::{self, BANDS, Levels};
use mdshared_ui::gfx::{Painter, Rect};
use std::time::{Duration, Instant};

/// The spectrum's state between frames.
pub struct Vis {
    pub levels: Levels,
    bins: Box<[f32; VIS_BINS]>,
    /// The visualisation stream is held (a read was made and it was not let go since).
    pub open: bool,
    /// When the levels last stepped; none while they rest.
    last: Option<Instant>,
    /// A frame of the spectrum alone waits to be painted and sent.
    pub pending: bool,
}

impl Default for Vis {
    fn default() -> Self {
        Vis {
            levels: Levels::default(),
            bins: Box::new([0.0; VIS_BINS]),
            open: false,
            last: None,
            pending: false,
        }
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

    fn vis_live(&self) -> bool {
        self.st.play.playing && !self.st.play.paused
    }

    /// When the spectrum's next frame is due: while its pane shows and it plays or still settles;
    /// never in Layout Editing Mode.
    pub(super) fn vis_next(&self) -> Option<Instant> {
        if self.editing || self.vis_rect().is_none() {
            return None;
        }
        let rest = self.vis.last.is_none() && !self.vis_live();
        if rest {
            return None;
        }
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        Some(match self.vis.last {
            Some(t) => t + Duration::from_millis(spectrum::FRAME_MS),
            None => now,
        })
    }

    /// A frame came: while the pane shows, the stream is read (playing) and the levels step toward
    /// it, or toward nothing; a frame of the pane alone is then asked for. The stream is let go
    /// once nothing moves or the pane is gone.
    pub(super) fn vis_frame(&mut self) {
        if self.vis_next().is_none() {
            self.vis_rest();
            return;
        }
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        // The timer is shared: a frame another motion asked for, before this one's is due, is not
        // a step (the bars rise by a share of the way each step).
        if self.vis.last.is_some_and(|t| {
            now + self.moving.slack < t + Duration::from_millis(spectrum::FRAME_MS)
        }) {
            return;
        }
        let dt = self
            .vis
            .last
            .map(|t| now.saturating_duration_since(t).as_secs_f32())
            .unwrap_or(spectrum::FRAME_MS as f32 / 1000.0);
        let mut target = None;
        if self.vis_live() {
            self.vis.open = true;
            if let Some(f) = host::vis_read(&mut self.vis.bins) {
                let bands: [f32; BANDS] = spectrum::bands(&self.vis.bins[..f.bins], f.rate);
                let meters = [
                    spectrum::meter_level(f.peaks[0]),
                    spectrum::meter_level(f.peaks[1]),
                ];
                target = Some((bands, meters));
            }
        }
        let drawn = |l: &Levels| (l.bars, l.caps, l.meters, l.meter_caps);
        let before = drawn(&self.vis.levels);
        let moving = self
            .vis
            .levels
            .step(target.as_ref().map(|(b, m)| (b, *m)), dt);
        // A step that left every bar where it was drawn (silence, a still sound) is not painted
        // (D-043): the stream is read again at the next frame, which is asked for here.
        if drawn(&self.vis.levels) != before {
            self.vis.pending = true;
        }
        if moving || self.vis_live() {
            self.vis.last = Some(now);
        } else {
            self.vis.last = None;
            self.vis_close();
        }
        if !self.vis.pending {
            self.update_frame_deadline(self.vis_next());
        }
    }

    /// The pane is not shown (or it is editing): the levels rest at nothing and the stream goes.
    pub(super) fn vis_rest(&mut self) {
        if self.vis.last.take().is_some() {
            self.vis.levels = Levels::default();
        }
        self.vis_close();
    }

    fn vis_close(&mut self) {
        if self.vis.open {
            self.vis.open = false;
            host::vis_close();
        }
    }

    /// Whether this paint can be the spectrum's pane alone: only its frame waits, and nothing else
    /// on the window moves or lies over the pane (a popup is a menu, the palette or the Look
    /// dialog).
    pub(super) fn vis_alone(&self) -> bool {
        self.vis.pending
            && !self.dirty
            && !self.moving.anim_busy
            && self.moving.ghost.is_none()
            && self.row_drag.is_none()
            && !self.popup_open()
            && !self.editing
            && self.hover_split.is_none()
            && self.rename.is_none()
            // A tooltip over the pane makes the frame the whole window's (D-064); one beside it
            // leaves the pane's frames its own (D-133).
            && !self.tip_over_pane(self.vis_rect())
    }

    /// The spectrum's pane alone painted into the frame; the rest of the frame stays as drawn.
    /// What a whole paint lays over the pane is laid over it again, in the same order: the card's
    /// corners and border (Cards), the shadow the bars and the status bar cast, and the backdrop's
    /// marks.
    pub(super) fn paint_vis(&mut self) {
        self.vis.pending = false;
        let Some((r, holder)) = self.vis_place() else {
            return;
        };
        let main = self.main_rect();
        let skin = self.skin;
        let chrome = self.chrome(&self.geom());
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        let clip = p.clip(r);
        spectrum::paint(&mut p, r, &self.vis.levels, &skin);
        if skin.depth == Depth::Cards {
            card_over(&mut p, &skin, holder);
        }
        if casts_shadows(&skin, main) {
            cast_shadows(&mut p, &skin, main);
        }
        // The backdrop's marks, as a whole paint leaves them in the pane (a card's rounded corners).
        let within = p.dev_rect(r);
        frost::mark_chrome_within(&mut p, &chrome, within);
        p.restore(clip);
    }

    /// The device pixels a frame of the spectrum alone changes (x, y, w, h), for the window to
    /// send; None when no such frame waits.
    pub fn vis_dirty_px(&self) -> Option<[i32; 4]> {
        if !self.vis_alone() {
            return None;
        }
        let r = self.vis_rect()?;
        let s = self.scale;
        let x0 = (r.x * s).floor() as i32;
        let y0 = (r.y * s).floor() as i32;
        let x1 = (r.right() * s).ceil() as i32;
        let y1 = (r.bottom() * s).ceil() as i32;
        Some([x0, y0, x1 - x0, y1 - y0])
    }
}
