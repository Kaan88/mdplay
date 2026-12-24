//! Motion (L4, D-031): the shared `anim` driven from mdplay's whole-frame paint. Each paint asks
//! the animator for what moves, and the animator says when the next frame is due; win.rs arms a
//! one-shot timer for it, and none at all once everything has arrived (D-011: no CPU at rest).
//! The look's speed scales the Fluent timings, Off and the system's wish for less motion stop
//! them; the tests and the shot runner draw at rest unless a test asks for motion.

use super::App;
use mdshared_ui::anim::{Animator, AsId, Easing, Motion, Policy, Snapshot, fluent};
use mdshared_ui::appearance::Speed;
use mdshared_ui::gfx::Rect;
use std::time::Instant;

/// The frames' clock: the system's in foobar2000, one moved by hand in the tests.
#[cfg(test)]
pub(crate) type MotionClock = mdshared_ui::anim::ManualClock;
#[cfg(not(test))]
pub(crate) type MotionClock = mdshared_ui::anim::SystemClock;

/// The prototype's motions (`--t-fade`, `--t-fast`, `--t-normal` with their curves) at a speed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Motions {
    /// 83 ms, linear: a hover, a press, a colour.
    pub fade: Motion,
    /// 167 ms, linear: a colour that changes with a state (`transition: color var(--t-fast)`).
    pub fade_fast: Motion,
    /// 167 ms, decelerating: something entering or growing.
    pub enter: Motion,
    /// The common progress for a menu's opacity and displacement.
    pub menu_enter: Motion,
    /// Accelerating dismissal, or the shorter linear dismissal at Soft.
    pub exit: Motion,
    /// 167 ms, point to point: a part moving to a new place.
    pub travel: Motion,
    /// 250 ms, decelerating: a page or a pane.
    pub page: Motion,
}

impl Motions {
    pub fn at(speed: Speed) -> Motions {
        let m = |d, e: Easing| Motion::tween(speed.scale(d), e);
        Motions {
            fade: m(fluent::FASTER, Easing::Linear),
            fade_fast: m(fluent::FAST, Easing::Linear),
            enter: m(fluent::FAST, fluent::DECELERATE),
            menu_enter: m(
                fluent::FAST,
                if speed == Speed::Soft {
                    Easing::Linear
                } else {
                    fluent::DECELERATE
                },
            ),
            exit: if speed == Speed::Soft {
                m(fluent::web::DURATION_FASTER, Easing::Linear)
            } else {
                m(fluent::FAST, fluent::ACCELERATE)
            },
            travel: m(fluent::FAST, fluent::POINT_TO_POINT),
            page: m(fluent::NORMAL, fluent::DECELERATE),
        }
    }
}

/// What the animator and its clock need between paints.
pub(crate) struct Moving {
    pub anim: Animator,
    pub clock: MotionClock,
    /// When the next frame is due, from the last paint; none while nothing moves.
    pub next: Option<Instant>,
    /// The animator's deadline from the last full paint, not the combined deadline.
    pub anim_next: Option<Instant>,
    /// How early a frame may come and still be the one due: half the display's period, as the
    /// window takes it (D-043). A frame the window runs is then never one that changes nothing.
    pub slack: std::time::Duration,
    /// The animator asked for a frame at the last full paint: a frame of the spectrum alone
    /// would leave its motion behind (D-040).
    pub anim_busy: bool,
    /// Which parts of the window it moves (`BARS`, ...), as of the last full paint (D-263).
    pub parts: u8,
    /// A frame of those parts alone waits to be painted.
    pub step: bool,
    /// The tests' switch: motion is off in a test (every value at its target) unless it is set.
    pub in_tests: bool,
    /// The menu drawn last frame: what is open (`MenuKey`) and everything it covered, its tab
    /// included, so its closing can fade the pixels it left.
    pub drawn: Option<(MenuKey, Rect)>,
    /// A closed menu's last pixels, fading out (`.menu.leaving`), and the name of that fade.
    pub ghost: Option<(Snapshot, u64)>,
    /// Where that ghost is: what a hosted element keeps cut out of it while it fades (D-039).
    pub ghost_at: Option<Rect>,
    /// Last frame's top level on its own, under its open submenus: what a closing cascade fades
    /// (its submenus go at once, as in the prototype). None while no submenu is open.
    pub top_only: Option<Snapshot>,
    /// The generation of the open menu, moved on each time another one opens.
    pub menu_gen: u64,
    /// A native Preferences command waiting for the closing menu to be presented.
    pub dialog_after_menu: Option<i32>,
}

impl Moving {
    pub fn new() -> Moving {
        Moving {
            anim: Animator::new(),
            clock: MotionClock::default(),
            next: None,
            anim_next: None,
            slack: std::time::Duration::from_secs_f64(0.5 / crate::frameclock::MIN_HZ),
            anim_busy: false,
            parts: 0,
            step: false,
            in_tests: false,
            drawn: None,
            ghost: None,
            ghost_at: None,
            top_only: None,
            menu_gen: 0,
            dialog_after_menu: None,
        }
    }
}

/// The parts of the window motions are grouped by, the animator's group names (D-263): a frame of
/// motion alone draws the parts that move, not the window.
pub(super) const BARS: u8 = 1;
pub(super) const PANES: u8 = 2;
pub(super) const MENUS: u8 = 4;
pub(super) const TIP: u8 = 8;
/// A motion in no group: anywhere.
pub(super) const LOOSE: u8 = 16;

/// Which menu is open: which of the toolbar's, the playlist's or a main menu (by its title), or
/// the layout menu. A change of it between two frames is a menu closing or opening.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuKey {
    Toolbar(bool),
    Context(u32),
    Bar(usize, u32),
    Edit,
    /// The playlists' own menu (D-037), by how many have opened.
    Playlists(u32),
    /// The toolbar's menu (D-045), by how many have opened.
    ToolItems(u32),
    /// The Album art pane's menu (D-076), by how many have opened.
    Pane(u32),
    /// The playlist's column header menu (D-058), by how many have opened.
    Head(u32),
}

impl App {
    /// The look's motions.
    pub(crate) fn motions(&self) -> Motions {
        Motions::at(self.skin.motion)
    }

    /// The animator's policy: the look's speed (Off never moves, the others follow the system's
    /// wish), and never in a test that did not ask for motion.
    pub(super) fn apply_motion(&mut self) {
        let policy = if cfg!(test) && !self.moving.in_tests {
            Policy::Never
        } else {
            self.skin.motion.policy()
        };
        self.moving.anim.set_policy(policy);
    }

    /// The system's "Animation effects" read again (at start and on `WM_SETTINGCHANGE`).
    pub fn read_reduced_motion(&mut self) {
        if !cfg!(test) {
            let reduced = mdshared_ui::platform::motion_reduced();
            self.moving.anim.set_system_reduced(reduced);
        }
    }

    /// When the next frame is due, if something is on its way.
    pub fn next_frame(&self) -> Option<Instant> {
        self.moving.next.into_iter().chain(self.caret_next()).min()
    }

    /// Recombine every frame source after a full or partial paint, or a spectrum tick that
    /// did not paint. Keep the caret separate so loss of focus can disarm it immediately.
    pub(super) fn update_frame_deadline(&mut self, vis_next: Option<Instant>) {
        self.moving.next = [
            self.moving.anim_next,
            self.row_drag_next(),
            vis_next,
            self.seek_due,
            self.panes.lyrics.due,
            self.panes.gallery.due,
            self.palette_next(),
            self.rename_next(),
            self.tag_next(),
            self.name_next(),
            self.look_next(),
        ]
        .into_iter()
        .flatten()
        .min();
    }

    /// The time between frames, the display's (D-043): the animator asks for its frames at it.
    pub fn set_frame_period(&mut self, period: std::time::Duration) {
        self.moving.anim.set_frame_interval(period);
        self.moving.slack = period / 2;
    }

    /// The parts with something on its way, once the animator's frame has ended.
    pub(super) fn moving_parts(&self) -> u8 {
        let anim = &self.moving.anim;
        let mut parts = [BARS, PANES, MENUS, TIP]
            .into_iter()
            .filter(|p| anim.group_deadlines().iter().any(|(g, _)| *g == p.as_id()))
            .fold(0, |a, p| a | p);
        if anim.ungrouped_deadline().is_some() {
            parts |= LOOSE;
        }
        parts
    }

    /// Whether a frame may be of the moving parts alone: what moves is known, and nothing is open
    /// that is drawn over the whole window or follows the pointer across it.
    fn step_alone(&self) -> bool {
        !self.dirty
            && (!self.moving.anim_busy || self.moving.parts & !LOOSE == self.moving.parts)
            && (!self.moving.anim_busy || self.moving.parts != 0)
            && !self.editing
            && !self.modal_form_open()
            && self.palette.is_none()
            && self.row_drag.is_none()
            && self.rename.is_none()
            && self.tag_edit.is_none()
            && self.head_drag.is_none()
    }

    /// What a frame of the moving parts alone draws (logical px): they, and the spectrum's or the
    /// seek bar's change when that cannot be painted on its own.
    pub(super) fn step_area(&self) -> Option<Rect> {
        let mut area: Option<Rect> = None;
        let mut add = |r: Rect| area = Some(area.map_or(r, |a| super::hull(a, r)));
        if self.moving.anim_busy {
            let parts = self.moving.parts;
            if parts & BARS != 0 {
                add(Rect::new(0.0, 0.0, self.w, self.geom().bars_end));
            }
            if parts & PANES != 0 {
                add(self.main_rect());
            }
            if parts & MENUS != 0 {
                for r in self.popup_cuts() {
                    // An entrance is drawn as far off its place as this.
                    add(r.inset(-mdshared_ui::menu::MENU_DROP - 4.0));
                }
            }
            if parts & TIP != 0
                && let Some(r) = self.tip_drawn
            {
                add(r.inset(-4.0));
            }
        }
        if self.vis.pending
            && let Some(r) = self.vis.dirty.or_else(|| self.vis_rect())
        {
            add(r);
        }
        if self.seek_pending
            && let Some(r) = self.seek_row()
        {
            add(r);
        }
        area
    }

    /// The frame the animator asked for is due: the window is painted again.
    pub fn frame_due(&mut self) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        self.seek_frame(now);
        self.gallery_frame(now);
        if self
            .panes
            .lyrics
            .due
            .is_some_and(|at| at <= now + self.moving.slack)
        {
            self.dirty = true
        }
        self.row_drag_frame();
        self.palette_frame(now);
        self.rename_frame(now);
        self.tag_frame(now);
        self.name_frame(now);
        self.look_frame(now);
        self.caret_frame(now);
        if self.moving.anim_busy || self.row_drag.is_some() {
            if self.step_alone() {
                self.moving.step = true;
            } else {
                self.dirty = true;
            }
        }
        // The spectrum's frame (D-040): its pane alone when nothing else needs drawing, else the
        // whole window.
        self.vis_frame();
        if self.vis.pending && !self.vis_alone() {
            self.step_or_whole();
        }
        // The bar's step likewise (D-043).
        if self.seek_pending && !self.seek_alone() {
            self.step_or_whole();
        }
    }

    /// Something changed whose place is known but which other things may lie over: its place is
    /// drawn again with all that is there, or the window when that is not possible.
    fn step_or_whole(&mut self) {
        if self.step_alone() {
            self.moving.step = true;
        } else {
            self.dirty = true;
        }
    }
}
