//! The tab strips by keyboard (D-065): Tab and Shift+Tab move the keyboard between the playlist
//! view, the playlists' strip and each tab stack of the layout; on a strip, Left and Right (Home,
//! End) switch its tabs; Ctrl+Tab and Ctrl+Shift+Tab switch the tabs of the strip the keyboard is
//! on, the playlists' from the view. Tab and Ctrl+Tab are taken only when foobar2000 has no
//! shortcut on them (`key_unclaimed`, after its keyboard shortcuts). The shared `focus::Focus`
//! holds which strip has the keyboard and shows its ring only after a key; a press puts the
//! keyboard back on the view and hides it.

use super::*;
use crate::layout::Node;
use mdshared_ui::keys::KeyName;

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

/// Where Ctrl+Tab (`back`: Ctrl+Shift+Tab) takes a strip of `count` tabs from `active`: the next
/// or the previous, round at the ends, as Ctrl+Tab goes round a Windows property sheet. The
/// arrows do not wrap (shared `segments::selector_key`, as a Windows tab strip). None for a strip
/// of no tabs.
fn cycle(active: usize, count: usize, back: bool) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let active = active.min(last);
    Some(if back {
        (active + last) % count
    } else {
        (active + 1) % count
    })
}

/// The arrow, Home or End key a strip takes, as the shared selector reads them.
fn strip_key(vk: u32) -> Option<KeyName> {
    match vk {
        VK_LEFT => Some(KeyName::Left),
        VK_RIGHT => Some(KeyName::Right),
        VK_HOME => Some(KeyName::Home),
        VK_END => Some(KeyName::End),
        _ => None,
    }
}

/// The paths of the layout's tab stacks, in the tree's order (depth first, left to right).
fn stack_paths(root: &Node) -> Vec<Vec<usize>> {
    fn walk(node: &Node, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        match node {
            Node::Tabs(t) => {
                out.push(path.clone());
                // A stack inside the shown tab's sub-layout (D-100).
                if let Some(c) = t.children.get(t.active) {
                    path.push(t.active);
                    walk(&c.node, path, out);
                    path.pop();
                }
            }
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
    pub(super) fn focused_strip(&self) -> Option<FocusId> {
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
    /// when used. A Tab that closed a popup does only that (`popup_at_key`).
    pub(super) fn tab_keys_unclaimed(&mut self, vk: u32, mods: Mods) -> bool {
        if vk != VK_TAB
            || mods.alt
            || self.editing
            || self.popup_open()
            || self.popup_at_key
            || self.rename.is_some()
        {
            return false;
        }
        self.declare_focus();
        if mods.ctrl {
            let target = self.focused_strip().unwrap_or(FocusId::Playlists);
            let Some((active, count)) = self.strip_state(target) else {
                return false;
            };
            let Some(to) = cycle(active, count, mods.shift) else {
                return false;
            };
            self.activate_in(target, to);
            return true;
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

    /// A key while a strip has the keyboard: Left, Right, Home and End (no modifier) switch its
    /// tabs, Escape gives the keyboard back to the view. Tab and every chord with Ctrl or Alt are
    /// left as they are, the focus too, for `key_unclaimed` and foobar2000's shortcuts. Any other
    /// key gives the keyboard back to the view and goes on to it. None when no strip has the
    /// keyboard, or the key goes on.
    pub(super) fn tab_focus_key(&mut self, vk: u32, mods: Mods) -> Option<bool> {
        let strip = self.focused_strip()?;
        if vk == VK_TAB {
            return None;
        }
        // A modifier alone changes nothing; a chord is foobar2000's.
        if matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5) || mods.ctrl || mods.alt {
            return Some(false);
        }
        if let Some(key) = strip_key(vk).filter(|_| !mods.shift) {
            self.focus.key_used();
            if let Some((active, count)) = self.strip_state(strip)
                && let Some(to) = mdshared_ui::segments::selector_key(Some(active), count, &key)
            {
                self.activate_in(strip, to);
            }
            self.dirty = true;
            return Some(true);
        }
        self.focus.focus(FocusId::List);
        self.keys_to_list_if_focused();
        self.dirty = true;
        (vk == VK_ESCAPE).then_some(true)
    }

    /// A strip's active tab and its number of tabs; None for the view, a strip not shown or a
    /// stack that went.
    fn strip_state(&self, target: FocusId) -> Option<(usize, usize)> {
        match target {
            FocusId::List => None,
            FocusId::Playlists => {
                self.pls_strip_rect()?;
                Some((self.playlists.active().unwrap_or(0), self.playlists.count()))
            }
            FocusId::Stack(k) => {
                let path = stack_paths(self.lay.root()).into_iter().nth(k as usize)?;
                self.stack_state(&path)
            }
        }
    }

    /// Makes tab `to` of strip `target` the active one: a playlist through foobar2000 (the strip
    /// scrolled to its tab), a stack's tab in the layout, saved as a click saves it.
    fn activate_in(&mut self, target: FocusId, to: usize) {
        match target {
            FocusId::List => {}
            FocusId::Playlists => {
                if Some(to) != self.playlists.active() {
                    self.pending.push(Action::PlsActivate(to));
                }
                if let Some(s) = self.pls_strip_rect()
                    && self.playlists.reveal_tab(s, to)
                {
                    self.dirty = true;
                }
            }
            FocusId::Stack(k) => {
                if let Some(path) = stack_paths(self.lay.root()).into_iter().nth(k as usize) {
                    self.activate_tab(&TabHit { path, index: to });
                }
            }
        }
    }

    /// A tab stack's active tab and its number of tabs.
    fn stack_state(&self, path: &[usize]) -> Option<(usize, usize)> {
        match crate::layout::node_at(self.lay.root(), path)? {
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
    fn ctrl_tab_goes_round_at_the_ends() {
        assert_eq!(cycle(0, 3, false), Some(1));
        assert_eq!(cycle(2, 3, false), Some(0), "past the last: the first");
        assert_eq!(cycle(0, 3, true), Some(2), "before the first: the last");
        assert_eq!(cycle(0, 0, false), None, "no tabs");
        assert_eq!(cycle(9, 3, false), Some(0), "an active index past the end");
    }
}
