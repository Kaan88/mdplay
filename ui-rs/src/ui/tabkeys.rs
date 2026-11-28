//! The tab strips by keyboard (D-065): Tab and Shift+Tab move the keyboard between the playlist
//! view, the playlists' strip and each tab stack of the layout; on a strip, Left and Right (Home,
//! End) switch its tabs; Ctrl+Tab and Ctrl+Shift+Tab switch the tabs of the strip the keyboard is
//! on, the playlists' from the view. Tab and Ctrl+Tab are taken only when foobar2000 has no
//! shortcut on them (`key_unclaimed`, after its keyboard shortcuts). The shared `focus::Focus`
//! holds which strip has the keyboard and shows its ring only after a key; a press puts the
//! keyboard back on the view and hides it.

use super::*;
use crate::layout::Node;

const VK_TAB: u32 = 0x09;
const VK_ESCAPE: u32 = 0x1B;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;

/// What the keyboard can be on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum FocusId {
    /// The playlist view: the list keys.
    List,
    /// The playlists' tab strip over the view.
    Playlists,
    /// The `n`th tab stack of the layout, in the tree's order.
    Stack(u16),
}

/// Where a strip's tabs go for a key: the next or previous (wrapping) for Ctrl+Tab, Left and
/// Right (`step`), or the first or last (Home, End). None for a strip of no tabs.
fn step_to(active: usize, count: usize, key: Step) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let active = active.min(last);
    Some(match key {
        Step::Next => (active + 1) % count,
        Step::Previous => (active + last) % count,
        Step::First => 0,
        Step::Last => last,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Next,
    Previous,
    First,
    Last,
}

/// The paths of the layout's tab stacks, in the tree's order (depth first, left to right).
fn stack_paths(root: &Node) -> Vec<Vec<usize>> {
    fn walk(node: &Node, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        match node {
            Node::Tabs(_) => out.push(path.clone()),
            Node::Split(sp) => {
                for (i, child) in sp.children.iter().enumerate() {
                    path.push(i);
                    walk(child, path, out);
                    path.pop();
                }
            }
            Node::Slot(_) => {}
        }
    }
    let mut out = Vec::new();
    walk(root, &mut Vec::new(), &mut out);
    out
}

impl App {
    /// Declares what the keyboard can be on now, in Tab's order: the view, the playlists' strip
    /// when it shows, the tab stacks. A strip that went is left by the focus (the shared model
    /// moves it on).
    pub(super) fn declare_focus(&mut self) {
        let strip = self.pls_strip_rect().is_some();
        let stacks = stack_paths(self.lay.root()).len();
        self.focus.begin_frame();
        self.focus.add(FocusId::List);
        if strip {
            self.focus.add(FocusId::Playlists);
        }
        for n in 0..stacks.min(u16::MAX as usize) {
            self.focus.add(FocusId::Stack(n as u16));
        }
        self.focus.end_frame();
    }

    /// The strip the keyboard is on, if it is on one.
    fn focused_strip(&self) -> Option<FocusId> {
        self.focus.focused().filter(|f| *f != FocusId::List)
    }

    /// A press: the keyboard goes back to the view, and a ring that showed goes.
    pub(super) fn tab_focus_pointer(&mut self) {
        if self.focused_strip().is_some() || self.focus.ring_visible(FocusId::List) {
            self.dirty = true;
        }
        self.focus.focus(FocusId::List);
    }

    /// Tab, Shift+Tab, Ctrl+Tab and Ctrl+Shift+Tab when foobar2000 has no shortcut on them. True
    /// when used.
    pub(super) fn tab_keys_unclaimed(&mut self, vk: u32, mods: Mods) -> bool {
        if vk != VK_TAB || mods.alt || self.editing || self.popup_open() || self.rename.is_some() {
            return false;
        }
        self.declare_focus();
        if mods.ctrl {
            let target = self.focused_strip().unwrap_or(FocusId::Playlists);
            let step = if mods.shift {
                Step::Previous
            } else {
                Step::Next
            };
            return self.step_strip(target, step);
        }
        if self.focus.focused().is_none() {
            self.focus.focus(FocusId::List);
        }
        let moved = self.focus.tab(mods.shift);
        self.keys_to_list_if_focused();
        self.reveal_focused_tab();
        self.dirty = true;
        moved
    }

    /// A key while a strip has the keyboard: Left, Right, Home and End switch its tabs, Escape
    /// gives the keyboard back to the view. Any other key gives it back too and goes on to the
    /// view. None when no strip has the keyboard.
    pub(super) fn tab_focus_key(&mut self, vk: u32, mods: Mods) -> Option<bool> {
        let strip = self.focused_strip()?;
        let step = match vk {
            VK_LEFT => Some(Step::Previous),
            VK_RIGHT => Some(Step::Next),
            VK_HOME => Some(Step::First),
            VK_END => Some(Step::Last),
            _ => None,
        };
        match step {
            Some(s) if !mods.shift => {
                self.focus.key_used();
                self.step_strip(strip, s);
                self.dirty = true;
                Some(true)
            }
            _ if vk == VK_ESCAPE => {
                self.focus.focus(FocusId::List);
                self.keys_to_list_if_focused();
                self.dirty = true;
                Some(true)
            }
            // A modifier alone changes nothing.
            _ if matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5) => Some(false),
            _ => {
                self.focus.focus(FocusId::List);
                self.keys_to_list_if_focused();
                self.dirty = true;
                None
            }
        }
    }

    /// Switches strip `target`'s tabs by `step`: the playlists' through foobar2000 (the strip
    /// scrolled to the tab), a stack's in the layout. True when the strip has tabs to switch.
    fn step_strip(&mut self, target: FocusId, step: Step) -> bool {
        match target {
            FocusId::List => false,
            FocusId::Playlists => {
                if self.pls_strip_rect().is_none() {
                    return false;
                }
                let n = self.playlists.count();
                let Some(to) = step_to(self.playlists.active().unwrap_or(0), n, step) else {
                    return false;
                };
                if Some(to) != self.playlists.active() {
                    self.pending.push(Action::PlsActivate(to));
                }
                if let Some(s) = self.pls_strip_rect()
                    && self.playlists.reveal_tab(s, to)
                {
                    self.dirty = true;
                }
                true
            }
            FocusId::Stack(k) => {
                let Some(path) = stack_paths(self.lay.root()).into_iter().nth(k as usize) else {
                    return false;
                };
                let Some((active, count)) = self.stack_state(&path) else {
                    return false;
                };
                let Some(index) = step_to(active, count, step) else {
                    return false;
                };
                self.activate_tab(&TabHit { path, index });
                true
            }
        }
    }

    /// A tab stack's active tab and its number of tabs.
    fn stack_state(&self, path: &[usize]) -> Option<(usize, usize)> {
        let mut node = self.lay.root();
        for &i in path {
            node = match node {
                Node::Split(sp) => sp.children.get(i)?,
                _ => return None,
            };
        }
        match node {
            Node::Tabs(t) => Some((t.active, t.children.len())),
            _ => None,
        }
    }

    /// The keyboard put on the view by a key: the list keys go to it, as after a click on it.
    fn keys_to_list_if_focused(&mut self) {
        if self.focus.focused() == Some(FocusId::List) && self.playlist_rect().is_some() {
            self.playlist_keys = true;
        }
    }

    /// The playlists' strip, given the keyboard, scrolls its active tab into view.
    fn reveal_focused_tab(&mut self) {
        if self.focus.focused() == Some(FocusId::Playlists) {
            self.reveal_active_tab();
        }
    }

    /// The active tab of the strip with the keyboard, when its ring shows: where the ring goes.
    pub(super) fn focus_ring_rect(&self) -> Option<Rect> {
        let strip = self.focused_strip()?;
        if !self.focus.ring_visible(strip) {
            return None;
        }
        match strip {
            FocusId::List => None,
            FocusId::Playlists => {
                let s = self.pls_strip_rect()?;
                let r = self.playlists.tab_rect(s, self.playlists.active()?);
                Some(ring_box(r, s))
            }
            FocusId::Stack(k) => {
                let path = stack_paths(self.lay.root()).into_iter().nth(k as usize)?;
                let solved = self.lay.solve(self.main_rect());
                let crate::layout::SolvedKind::Tabs {
                    strip,
                    tabs,
                    active,
                    ..
                } = &solved.find(&path)?.kind
                else {
                    return None;
                };
                Some(ring_box(*tabs.get(*active)?, *strip))
            }
        }
    }

    /// Which strip has the keyboard, for the tests.
    #[cfg(test)]
    pub(super) fn focused_for_test(&self) -> Option<FocusId> {
        self.focus.focused()
    }
}

/// The ring's rectangle for tab `r` of `strip`: inside the tab, clear of its underline, held in
/// the strip, so the ring (drawn just outside it) stays on the tab.
fn ring_box(r: Rect, strip: Rect) -> Rect {
    let gap = mdshared_ui::focus::RING + 2.0;
    let x0 = r.x.max(strip.x) + gap;
    let x1 = r.right().min(strip.right()) - gap;
    let y0 = r.y + gap;
    let y1 = r.bottom() - gap - 1.0;
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_steps_round_at_its_ends_and_jumps_to_them() {
        assert_eq!(step_to(0, 3, Step::Next), Some(1));
        assert_eq!(
            step_to(2, 3, Step::Next),
            Some(0),
            "past the last: the first"
        );
        assert_eq!(
            step_to(0, 3, Step::Previous),
            Some(2),
            "before the first: the last"
        );
        assert_eq!(step_to(1, 3, Step::First), Some(0));
        assert_eq!(step_to(1, 3, Step::Last), Some(2));
        assert_eq!(step_to(0, 0, Step::Next), None, "no tabs");
        assert_eq!(
            step_to(9, 3, Step::Next),
            Some(0),
            "an active index past the end"
        );
    }
}
