//! The toolbar's items and their right-click menu (D-045): replace an item with one the toolbar
//! does not hold, remove it, move it, add one after it, or reset the toolbar. The list is the
//! look's (`Look::toolbar`, saved as `toolbar`); the layout places what it holds, in its order.

use super::*;
use crate::ctxmenu::{Entry, Level, Node as MenuNode};
use crate::theme::{ToolItem, ToolList};

const CMD_REMOVE: u32 = 1;
const CMD_LEFT: u32 = 2;
const CMD_RIGHT: u32 = 3;
const CMD_RESET: u32 = 4;
/// "Replace with" item `k` of `ToolItem::ALL` is `CMD_REPLACE + k`; "Add" is `CMD_ADD + k`.
const CMD_REPLACE: u32 = 100;
const CMD_ADD: u32 = 200;

impl App {
    /// What a right press at a logical point is for, as the toolbar's menu: an item (`Some(Some)`),
    /// the toolbar's empty part (`Some(None)`), or not the toolbar (`None`): ≡, the seek bar, the
    /// menu bar's titles and the title bar have menus or uses of their own.
    pub(super) fn tool_target(&self, x: f32, y: f32) -> Option<Option<ToolItem>> {
        let lay = self.geom();
        if !lay.tool.contains(x, y) {
            return None;
        }
        // The menu bar's titles in the toolbar, and the seek block in it (its times, its bar and
        // the gaps between them), are not the toolbar's.
        let inline = self.bar_space().inline;
        if inline > 0.0 && x < 10.0 + inline {
            return None;
        }
        let block: Vec<Rect> = [lay.time_l, lay.seek, lay.time_r]
            .into_iter()
            .filter(|r| r.w > 0.0 && lay.tool.contains(r.cx(), r.cy()))
            .collect();
        if let (Some(first), Some(last)) = (block.first(), block.last())
            && x >= first.x
            && x <= last.right()
        {
            return None;
        }
        match self.hit(x, y) {
            Hit::Button(i) => ToolItem::ALL
                .iter()
                .copied()
                .find(|t| t.button() == Some(i))
                .map(Some),
            Hit::Order => Some(Some(ToolItem::Order)),
            Hit::Volume => Some(Some(ToolItem::Volume)),
            Hit::None if lay.volume_text.contains(x, y) => Some(Some(ToolItem::Volume)),
            Hit::None if !lay.time_l.contains(x, y) && !lay.time_r.contains(x, y) => Some(None),
            _ => None,
        }
    }

    /// A right press on the toolbar: kept for its release. True when the press was the toolbar's.
    pub(super) fn tool_right_down(&mut self, x: f32, y: f32) -> bool {
        let Some(target) = self.tool_target(x, y) else {
            return false;
        };
        self.tool_right = Some(target);
        true
    }

    /// The right release: the toolbar's menu for what the press was on, if the release is still
    /// over it. True when a right press was the toolbar's.
    pub(super) fn tool_right_up(&mut self, x: f32, y: f32) -> bool {
        let Some(pressed) = self.tool_right.take() else {
            return false;
        };
        if self.tool_target(x, y) == Some(pressed) {
            self.open_tool_menu(pressed, x, y);
        }
        true
    }

    /// The item the toolbar holds but does not show: Pause beside one Play/Pause.
    fn tool_hidden(&self) -> Option<ToolItem> {
        (self.skin.transport == Transport::Toggle).then_some(ToolItem::Pause)
    }

    /// The items the toolbar can take that it does not hold. Beside one Play/Pause, Pause has no
    /// place, so it is not offered.
    fn tools_missing(&self) -> Vec<ToolItem> {
        let hidden = self.tool_hidden();
        ToolItem::ALL
            .iter()
            .copied()
            .filter(|t| !self.look.toolbar.contains(*t) && Some(*t) != hidden)
            .collect()
    }

    /// Opens the toolbar's menu at a logical point, for `target` (none: the toolbar's empty part).
    pub(super) fn open_tool_menu(&mut self, target: Option<ToolItem>, x: f32, y: f32) {
        let toggle = self.skin.transport == Transport::Toggle;
        let node = |label: String, enabled: bool, sep: bool, kind: Entry| MenuNode {
            label,
            hint: String::new(),
            enabled,
            checked: false,
            radio: false,
            danger: false,

            sep_before: sep,
            access: None,
            kind,
        };
        let missing = self.tools_missing();
        let choices = |base: u32| {
            let nodes = missing
                .iter()
                .map(|t| {
                    let k = ToolItem::ALL.iter().position(|a| a == t).unwrap_or(0) as u32;
                    node(
                        t.label(toggle).to_string(),
                        true,
                        false,
                        Entry::Command(base + k),
                    )
                })
                .collect();
            Entry::Sub(Level { nodes })
        };
        // A submenu with nothing in it is drawn disabled by the cascade.
        let sub =
            |label: &str, base: u32, sep: bool| node(label.to_string(), true, sep, choices(base));
        // Moves and Reset are judged by what shows: a hidden Pause is passed over.
        let hidden = self.tool_hidden();
        let list = self.look.toolbar.visible(hidden);
        let mut nodes = Vec::new();
        if let Some(t) = target {
            let at = list.position(t);
            nodes.push(sub("Replace with", CMD_REPLACE, false));
            nodes.push(node(
                format!("Remove {}", t.label(toggle)),
                true,
                false,
                Entry::Command(CMD_REMOVE),
            ));
            nodes.push(node(
                "Move left".into(),
                at.is_some_and(|i| i > 0),
                true,
                Entry::Command(CMD_LEFT),
            ));
            nodes.push(node(
                "Move right".into(),
                at.is_some_and(|i| i + 1 < list.len()),
                false,
                Entry::Command(CMD_RIGHT),
            ));
            nodes.push(sub("Add after it", CMD_ADD, true));
        } else {
            nodes.push(sub("Add", CMD_ADD, false));
        }
        nodes.push(node(
            "Reset toolbar".into(),
            list != ToolList::DEFAULT.visible(hidden),
            true,
            Entry::Command(CMD_RESET),
        ));
        let Some(cascade) = ctxmenu::Cascade::new(Level { nodes }, x, y, false)
            .map(|c| c.with_look(self.skin.menu))
        else {
            return;
        };
        self.menu = None;
        self.bar_menu = None;
        self.forget_pls_menu();
        self.pane_menu = false;
        self.ctx = Some(cascade);
        self.tool_menu_gen = self.tool_menu_gen.wrapping_add(1);
        self.tool_menu = Some(target);
        self.dirty = true;
    }

    /// Runs a command of the toolbar's menu on the look's list, then saves and applies the look.
    pub(super) fn run_tool_menu(&mut self, target: Option<ToolItem>, id: u32) {
        let pick = |base: u32| {
            id.checked_sub(base)
                .and_then(|k| ToolItem::ALL.get(k as usize).copied())
        };
        let hidden = self.tool_hidden();
        let list = &mut self.look.toolbar;
        let before = *list;
        match (id, target) {
            (CMD_REMOVE, Some(t)) => list.remove(t, hidden),
            (CMD_LEFT, Some(t)) => list.shift(t, -1, hidden),
            (CMD_RIGHT, Some(t)) => list.shift(t, 1, hidden),
            (CMD_RESET, _) => *list = ToolList::DEFAULT,
            (CMD_REPLACE..CMD_ADD, Some(t)) => {
                if let Some(new) = pick(CMD_REPLACE) {
                    list.replace(t, new, hidden);
                }
            }
            (CMD_ADD.., _) => {
                if let Some(new) = pick(CMD_ADD) {
                    list.insert_after(target, new, hidden);
                }
            }
            _ => {}
        }
        if *list != before {
            host::look_set(&self.look.to_text());
            self.apply_look();
        }
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "toolmenu_tests.rs"]
mod tests;
