//! The playlist's right-click menu (D-020): foobar2000's rows as a tree, and the cascade of
//! mdshared `Menu` levels drawn for them.
//!
//! Everything here is pure: no host call, no Win32 call, and drawing goes through a `Painter` the
//! caller owns. `tree` turns the shim's depth-first rows into one `Level` per menu, `Cascade`
//! opens them, moves the pointer and the keyboard through them, and draws them.

use crate::host::{CTX_DEPTH_MAX, CtxKind, CtxRow};
use mdshared_ui::gfx::{Painter, Rect};
use mdshared_ui::glyph;
use mdshared_ui::menu::{
    Entrance, Item, Look, MarkedItem, Menu, escape_access, parse_access, row_span_with,
};
use mdshared_ui::theme::Palette;

/// Two spaces of room on the right of a popup row, where the arrow is drawn: the shared menu
/// measures its hint column, so a popup reserves the room a shortcut hint would take.
const ARROW_HINT: &str = "\u{2002}\u{2002}";
/// The arrow's size and how far its centre sits from the row's right edge.
const ARROW: f32 = 12.0;
const ARROW_INSET: f32 = 12.0;

/// One item of a menu level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// The name foobar2000 gave it, as it gave it: `&` is a literal `&`, already free of any tab.
    pub label: String,
    /// The shortcut after the tab, empty when the name had none.
    pub hint: String,
    pub enabled: bool,
    pub checked: bool,
    /// One of a group of choices (foobar2000's `flag_radiochecked`): it shows the toolkit's radio
    /// dot, not a check, when `checked`, and a blank mark when not (D-063, D-090).
    pub radio: bool,
    /// A rule is drawn above this item.
    pub danger: bool,
    pub sep_before: bool,
    /// An access key chosen for this item (an ASCII letter or digit it holds), taken before
    /// the automatic ones so it is the same in every menu the item is in; `None`: automatic.
    pub access: Option<u8>,
    pub kind: Entry,
}

/// What an item does: run a command, or open a submenu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Command(u32),
    Sub(Level),
}

/// One menu: its items, top to bottom.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub nodes: Vec<Node>,
}

/// The menu as a tree, from the shim's depth-first rows. An empty list is an empty level. None when
/// the rows are not a menu: a first row below the top, a jump of two depths, children under a
/// command or a separator, a depth at the cap, or a command without an id. Such a menu is not
/// shown at all rather than shown with the wrong items under the pointer.
pub fn tree(rows: &[CtxRow]) -> Option<Level> {
    let mut root = Level::default();
    // The path to each level still open, deepest last, and whether a rule in it waits for its item.
    let mut paths: Vec<Vec<usize>> = vec![Vec::new()];
    let mut pending: Vec<bool> = vec![false];
    let mut last: Option<(usize, bool)> = None; // (depth, was a popup)
    for row in rows {
        let d = row.depth;
        if d >= CTX_DEPTH_MAX {
            return None;
        }
        if let Some((pd, popup)) = last {
            if d > pd + 1 {
                return None;
            }
            if d == pd + 1 && !popup {
                return None;
            }
        } else if d != 0 {
            return None;
        }
        // Back up to the level this row belongs to; the deeper ones are closed for good.
        if paths.len() > d + 1 {
            paths.truncate(d + 1);
            pending.truncate(d + 1);
        }
        let path = paths.get(d)?.clone();
        let popup = matches!(row.kind, CtxKind::Popup);
        if matches!(row.kind, CtxKind::Separator) {
            // A rule first in its level, after another rule, or last (nothing consumes the flag)
            // is dropped.
            let level = level_mut(&mut root, &path)?;
            let alone = level.nodes.is_empty() || *pending.get(d)?;
            if !alone && let Some(p) = pending.get_mut(d) {
                *p = true;
            }
            last = Some((d, false));
            continue;
        }
        let (label, hint) = split_label(&row.label);
        let node = Node {
            label,
            hint,
            enabled: row.enabled,
            checked: row.checked,
            radio: row.radio,
            danger: false,

            sep_before: *pending.get(d)?,
            access: None,
            kind: if popup {
                Entry::Sub(Level::default())
            } else {
                match row.kind {
                    CtxKind::Command(id) => Entry::Command(id),
                    CtxKind::Popup | CtxKind::Separator => return None,
                }
            },
        };
        if let Some(p) = pending.get_mut(d) {
            *p = false;
        }
        let index = {
            let level = level_mut(&mut root, &path)?;
            let index = level.nodes.len();
            level.nodes.push(node);
            index
        };
        if popup {
            let mut child = path;
            child.push(index);
            paths.push(child);
            pending.push(false);
        }
        last = Some((d, popup));
    }
    Some(root)
}

/// The level a path of node indices reaches.
fn level_mut<'a>(root: &'a mut Level, path: &[usize]) -> Option<&'a mut Level> {
    let mut level = root;
    for &i in path {
        match &mut level.nodes.get_mut(i)?.kind {
            Entry::Sub(sub) => level = sub,
            Entry::Command(_) => return None,
        }
    }
    Some(level)
}

/// A name split at its first tab: the label, and the shortcut after the tab trimmed. A name
/// without a tab has no shortcut.
fn split_label(name: &str) -> (String, String) {
    match name.split_once('\t') {
        Some((label, hint)) => (label.to_string(), hint.trim().to_string()),
        None => (name.to_string(), String::new()),
    }
}

/// foobar2000's own access-key rule (`menu_helpers::win32_auto_mnemonics`), over the labels of one
/// level in item order: at each word start take the first ASCII letter or digit whose lower case is
/// unused; else the first unused ASCII letter or digit anywhere; else none. A taken letter is
/// remembered in lower case, so `Copy` and `copy` do not both take `c`. Labels arrive with their
/// `&` escaped, so a literal `&` is never chosen.
pub fn auto_access(labels: &[String]) -> Vec<String> {
    auto_access_with(labels, &[])
}

/// `auto_access` with some items' keys chosen (`fixed[i]`, an ASCII letter or digit): those are
/// placed first, at a word start holding that key if there is one, else at its first place, and
/// the others' keys are chosen around them as `auto_access` chooses. A chosen key the label does
/// not hold, or one taken by an item before it, leaves that item to the automatic rule.
pub fn auto_access_with(labels: &[String], fixed: &[Option<u8>]) -> Vec<String> {
    let mut used: Vec<u8> = Vec::new();
    let mut at: Vec<Option<usize>> = vec![None; labels.len()];
    for (i, label) in labels.iter().enumerate() {
        let Some(k) = fixed
            .get(i)
            .copied()
            .flatten()
            .map(|k| k.to_ascii_lowercase())
        else {
            continue;
        };
        if !k.is_ascii_alphanumeric() || used.contains(&k) {
            continue;
        }
        // Every key but `k` counts as taken, so the rule's own search finds `k` alone.
        let others: Vec<u8> = (0u8..=127).filter(|b| *b != k).collect();
        let bytes = label.as_bytes();
        if let Some(p) = word_start(bytes, &others).or_else(|| anywhere(bytes, &others)) {
            used.push(k);
            at[i] = Some(p);
        }
    }
    for (i, label) in labels.iter().enumerate() {
        if at[i].is_some() {
            continue;
        }
        let bytes = label.as_bytes();
        if let Some(p) = word_start(bytes, &used).or_else(|| anywhere(bytes, &used)) {
            used.push(bytes[p].to_ascii_lowercase());
            at[i] = Some(p);
        }
    }
    labels
        .iter()
        .zip(at)
        .map(|(label, p)| match p {
            Some(p) => {
                let mut marked = String::with_capacity(label.len() + 1);
                marked.push_str(label.get(..p).unwrap_or(""));
                marked.push('&');
                marked.push_str(label.get(p..).unwrap_or(""));
                marked
            }
            None => label.clone(),
        })
        .collect()
}

fn takeable(b: u8, used: &[u8]) -> bool {
    b.is_ascii_alphanumeric() && !used.contains(&b.to_ascii_lowercase())
}

/// The first character of a word (the start, or after a space), up to any tab.
fn word_start(bytes: &[u8], used: &[u8]) -> Option<usize> {
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'\t' {
            return None;
        }
        let starts_word = i == 0 || bytes.get(i.wrapping_sub(1)) == Some(&b' ');
        if starts_word && takeable(*b, used) {
            return Some(i);
        }
    }
    None
}

/// The first character anywhere in the label, up to any tab.
fn anywhere(bytes: &[u8], used: &[u8]) -> Option<usize> {
    bytes
        .iter()
        .take_while(|b| **b != b'\t')
        .position(|b| takeable(*b, used))
}

/// One open menu of the cascade.
struct Open {
    /// The node indices from the root to this level's parent: empty for the top level.
    path: Vec<usize>,
    menu: Menu<usize>,
    /// The node of the level above whose submenu this is; None for the top level.
    opener: Option<usize>,
    /// Where the level hangs from, logical px: the pointer for the top level, the parenting row
    /// for a submenu. The first placement may move it once; after that it stays.
    anchor: (f32, f32),
    /// The first placement decided the side; a later one only re-places.
    placed: bool,
}

/// What a key, a click or a typed character asks the caller to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    /// Consumed, nothing to do.
    None,
    /// The menu changed: repaint.
    Changed,
    /// Run this command of the playlist menu, then close it.
    Run(u32),
    /// Close the whole cascade.
    Close,
    /// Not a key of this menu: the caller closes it and passes the key on.
    Pass,
}

/// The open menu and its submenus, the top level first.
pub struct Cascade {
    root: Level,
    open: Vec<Open>,
    /// The level and row whose submenu a rest opens.
    dwell: Option<(usize, usize)>,
    /// Whether the access-key underlines are drawn: a menu opened by the keyboard shows them until
    /// a key is used.
    cues: bool,
    /// The look every level is drawn in (D-024).
    look: Look,
    /// The top level hangs from a control (a menu bar's title) rather than a point: the shared
    /// placer keeps it on screen, and it is never rebuilt around a point.
    around: bool,
}

impl Cascade {
    /// Opens the menu at a logical point. None for an empty menu. `keyboard` says the menu was
    /// opened by the keyboard, whose convention is to show the access-key underlines.
    pub fn new(root: Level, x: f32, y: f32, keyboard: bool) -> Option<Cascade> {
        if root.nodes.is_empty() {
            return None;
        }
        let cues = keyboard;
        let mut menu = make(items_of(&root), x, y, false, false, cues, Look::ROUNDED);
        if keyboard {
            // Underlines shown and the first item the keyboard can act on lit.
            menu.step(true);
        }
        Some(Cascade {
            root,
            open: vec![Open {
                path: Vec::new(),
                menu,
                opener: None,
                anchor: (x, y),
                placed: false,
            }],
            dwell: None,
            cues,
            look: Look::ROUNDED,
            around: false,
        })
    }

    /// The top level hung from `control` instead of the point it was made at: below it, its left
    /// edge at the control's, above it when there is no room below (the shared `Menu::around`).
    pub fn around(mut self, control: Rect) -> Cascade {
        if let Some(o) = self.open.first_mut() {
            let menu = std::mem::replace(&mut o.menu, Menu::new(Vec::new(), 0.0, 0.0, false));
            o.menu = menu.around(control);
            o.anchor = (control.x, control.bottom());
        }
        self.around = true;
        self
    }

    /// The same cascade drawn in `look`, its submenus too: corners, shadow and rows.
    pub fn with_look(mut self, look: Look) -> Cascade {
        self.look = look.sane();
        for o in &mut self.open {
            o.menu.set_look(self.look);
        }
        self
    }

    /// How many levels are open: one for the top menu alone.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn levels(&self) -> usize {
        self.open.len()
    }

    /// Level `k`'s menu, for the tests and the shot runner.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn menu(&self, k: usize) -> Option<&Menu<usize>> {
        self.open.get(k).map(|o| &o.menu)
    }

    /// Level `k`'s menu, to scroll or inspect it (the tests' own).
    #[cfg(test)]
    pub fn menu_mut(&mut self, k: usize) -> Option<&mut Menu<usize>> {
        self.open.get_mut(k).map(|o| &mut o.menu)
    }

    /// The node `row` of level `k`.
    fn node(&self, k: usize, row: usize) -> Option<&Node> {
        let open = self.open.get(k)?;
        self.level(&open.path)?.nodes.get(row)
    }

    /// The level a path of node indices reaches.
    fn level(&self, path: &[usize]) -> Option<&Level> {
        let mut level = &self.root;
        for &i in path {
            match &level.nodes.get(i)?.kind {
                Entry::Sub(sub) => level = sub,
                Entry::Command(_) => return None,
            }
        }
        Some(level)
    }

    /// Places every level, deciding each one's side the first time and never again, so a steady
    /// repaint neither rebuilds a menu nor moves it, and keeps its scroll.
    pub fn layout(&mut self, p: &mut Painter, area: Rect) {
        for k in 0..self.open.len() {
            if self.open[k].placed {
                if let Some(o) = self.open.get_mut(k) {
                    o.menu.place_in(p, area);
                }
                continue;
            }
            let (ax, ay) = self.open[k].anchor;
            self.open[k].menu.place_in(p, area);
            if k == 0 && self.around {
                // Placed by the shared placer around its control, flipped there if need be.
            } else if k == 0 {
                // The shared placer moved it left or up to keep it in the window: the same menu
                // hangs from the pointer's other side (left, above, or both in one rebuild).
                let left = self.open[k].menu.rect().x < ax - 0.5;
                let up = self.open[k].menu.rect().y < ay - 0.5;
                if left || up {
                    self.rebuild(k, ax, ay, left, up);
                    self.open[k].menu.place_in(p, area);
                }
            } else if self.open[k].menu.rect().x < ax - 0.5 {
                // No room on the parent's right: open on its left.
                let x = self
                    .open
                    .get(k.wrapping_sub(1))
                    .map_or(0.0, |o| o.menu.rect().x + 2.0);
                self.rebuild(k, x, ay, true, false);
                self.open[k].menu.place_in(p, area);
            }
            if let Some(o) = self.open.get_mut(k) {
                o.placed = true;
            }
        }
    }

    /// Rebuilds level `k` around `(x, y)` with the side it was pushed to, through `make`, so the
    /// access keys, the underline state and the keyboard highlight survive it.
    fn rebuild(&mut self, k: usize, x: f32, y: f32, right: bool, above: bool) {
        let cues = self.cues;
        let Some(o) = self.open.get_mut(k) else {
            return;
        };
        // The rows keep their kind of mark: a radio row stays one (D-090).
        let radios: Vec<bool> = (0..o.menu.items.len())
            .map(|i| o.menu.is_radio(i))
            .collect();
        let dangers: Vec<bool> = (0..o.menu.items.len())
            .map(|i| o.menu.is_danger(i))
            .collect();
        let items = std::mem::take(&mut o.menu.items)
            .into_iter()
            .zip(radios)
            .zip(dangers)
            .map(|((item, radio), danger)| {
                let item = marked(item, radio);
                if danger { item.danger() } else { item }
            });
        let hover = o.menu.hover;
        let mut menu = make(items, x, y, right, above, cues, self.look);
        menu.hover = hover;
        o.menu = menu;
        o.anchor = (x, y);
    }

    /// Draws every level, then the arrow of each popup row that is whole inside its menu.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn draw(&mut self, p: &mut Painter, pal: &Palette, area: Rect) {
        self.draw_entering(p, pal, area, |_, _| (1.0, Entrance::Fade));
    }

    /// As [`draw`](Self::draw), each level at the presence and with the entrance `how(k, path)`
    /// gives it (L4): the top level as its opener asks, a submenu sliding in from beside its row.
    /// A level's arrows move and fade with it.
    pub fn draw_entering(
        &mut self,
        p: &mut Painter,
        pal: &Palette,
        area: Rect,
        mut how: impl FnMut(usize, &[usize]) -> (f32, Entrance),
    ) {
        self.draw_levels(p, pal, area, 0..usize::MAX, &mut how);
    }

    /// The same for the open levels in `levels` only: the top level alone, then the rest over it,
    /// so what the top level looks like on its own can be kept between the two (L4: a closing
    /// menu fades only its top level, as the prototype's do).
    pub fn draw_levels(
        &mut self,
        p: &mut Painter,
        pal: &Palette,
        area: Rect,
        levels: std::ops::Range<usize>,
        how: &mut impl FnMut(usize, &[usize]) -> (f32, Entrance),
    ) {
        self.layout(p, area);
        for k in levels.start..levels.end.min(self.open.len()) {
            let popups: Vec<usize> = self.open[k]
                .menu
                .items
                .iter()
                .enumerate()
                .filter(|(row, _)| {
                    matches!(self.node(k, *row).map(|n| &n.kind), Some(Entry::Sub(_)))
                })
                .map(|(row, _)| row)
                .collect();
            let (t, entrance) = how(k, &self.open[k].path);
            let Some(o) = self.open.get_mut(k) else {
                continue;
            };
            o.menu.draw_entering_with(p, area, t, entrance, |p, menu| {
                menu.draw_in(p, pal, area);
                let rect = menu.rect();
                let old = p.clip(rect);
                for row in popups {
                    let r = menu.row_rect(row);
                    if r.h <= 0.0 || r.y < rect.y || r.bottom() > rect.bottom() {
                        continue;
                    }
                    let enabled = menu.items.get(row).is_some_and(|i| i.enabled);
                    let color = if enabled { pal.muted } else { pal.faint };
                    p.icon(glyph::RIGHT, ARROW, r.right() - ARROW_INSET, r.cy(), color);
                }
                p.restore(old);
            });
        }
    }

    /// Whether level `k` opened on its parent's left (no room on its right): its entrance comes
    /// from that side.
    pub fn leftward(&self, k: usize) -> bool {
        match (
            k.checked_sub(1).and_then(|j| self.open.get(j)),
            self.open.get(k),
        ) {
            (Some(parent), Some(o)) => o.menu.rect().x < parent.menu.rect().x,
            _ => false,
        }
    }

    /// The deepest level containing the point, if any.
    fn level_at(&self, x: f32, y: f32) -> Option<usize> {
        self.open.iter().rposition(|o| o.menu.contains(x, y))
    }

    /// Moves the highlight under the pointer. True when anything drawn changed.
    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        match self.level_at(x, y) {
            Some(k) => {
                let mut changed = false;
                if let Some(o) = self.open.get_mut(k)
                    && o.menu.pointer(x, y)
                {
                    changed = true;
                }
                let hover = self.open.get(k).and_then(|o| o.menu.hover);
                let child = self.open.get(k + 1).and_then(|o| o.opener);
                // The row whose submenu is already open, a gap between rows, and a disabled row
                // keep no dwell; every other row of a level with a child open, and an enabled
                // popup row, do. So the pointer can cross rows on its way into a submenu.
                let want = match hover {
                    Some(r) if child == Some(r) => None,
                    Some(r) => {
                        let popup = matches!(self.node(k, r).map(|n| &n.kind), Some(Entry::Sub(_)));
                        (child.is_some() || popup).then_some((k, r))
                    }
                    None => None,
                };
                self.dwell = want;
                changed
            }
            None => {
                // Outside every menu: the cascade stays, and the deepest level's highlight clears
                // (it is the deepest, so it has no child open); the openers above stay lit.
                let last = self.open.len().wrapping_sub(1);
                let changed = self.clear_hover(last);
                self.dwell = None;
                changed
            }
        }
    }

    /// Clears level `k`'s highlight; true when there was one.
    fn clear_hover(&mut self, k: usize) -> bool {
        self.open
            .get_mut(k)
            .is_some_and(|o| o.menu.hover.take().is_some())
    }

    /// The pointer left the window: the deepest level's highlight clears, the parents keep their
    /// opener lit, and no dwell is pending.
    pub fn leave(&mut self) -> bool {
        let last = self.open.len().wrapping_sub(1);
        let changed = self.clear_hover(last);
        self.dwell = None;
        changed
    }

    /// The level and row a rest would open a submenu on, which is what win.rs arms its timer for.
    pub fn dwell_key(&self) -> Option<(usize, usize)> {
        let (k, row) = self.dwell?;
        let lit = self.open.get(k)?.menu.hover;
        (lit == Some(row)).then_some((k, row))
    }

    /// The dwell passed: close the levels below and open the submenu of the row rested on.
    pub fn dwell_elapsed(&mut self) -> bool {
        let Some((k, row)) = self.dwell_key() else {
            return false;
        };
        self.dwell = None;
        let mut changed = self.close_below(k + 1);
        changed |= self.open_sub(k, row, false);
        changed
    }

    /// Opens the submenu of row `row` of level `k`, with its first item lit when `lit`.
    fn open_sub(&mut self, k: usize, row: usize, lit: bool) -> bool {
        let Some((parent_level, parent)) = self
            .open
            .get(k)
            .and_then(|o| Some((self.level(&o.path)?, o)))
        else {
            return false;
        };
        let Some(Node {
            kind: Entry::Sub(sub),
            ..
        }) = parent_level.nodes.get(row)
        else {
            return false;
        };
        let mut path = parent.path.clone();
        path.push(row);
        let row_rect = parent.menu.row_rect(row);
        let ax = parent.menu.rect().right() - 2.0;
        let ay = row_rect.y - row_span_with(&parent.menu.items, 0, &self.look).0;
        let mut menu = make(items_of(sub), ax, ay, false, false, self.cues, self.look);
        if lit {
            menu.step(true);
        }
        self.open.truncate(k + 1);
        self.open.push(Open {
            path,
            menu,
            opener: Some(row),
            anchor: (ax, ay),
            placed: false,
        });
        self.dwell = None;
        true
    }

    /// Closes every level from `n` down, keeping the level at `n` itself. True when one closed.
    fn close_below(&mut self, n: usize) -> bool {
        if self.open.len() > n {
            self.open.truncate(n);
            self.dwell = None;
            return true;
        }
        false
    }

    /// A press inside some menu: the highlight moves there and the cascade stays. False when the
    /// point is outside every level, and the caller closes the cascade.
    pub fn press(&mut self, x: f32, y: f32) -> bool {
        let Some(k) = self.level_at(x, y) else {
            return false;
        };
        if let Some(o) = self.open.get_mut(k) {
            o.menu.pointer(x, y);
        }
        true
    }

    /// A button released over the cascade (left or right: a native menu takes either).
    pub fn release(&mut self, x: f32, y: f32) -> Pick {
        let Some(k) = self.level_at(x, y) else {
            return Pick::None;
        };
        let Some(row) = self.open.get(k).and_then(|o| o.menu.hover) else {
            return Pick::None;
        };
        let Some(node) = self.node(k, row) else {
            return Pick::None;
        };
        if !node.enabled {
            return Pick::None;
        }
        let command = match node.kind {
            Entry::Command(id) => Some(id),
            Entry::Sub(_) => None,
        };
        match command {
            Some(id) => Pick::Run(id),
            None if self.open_sub(k, row, false) => Pick::Changed,
            None => Pick::None,
        }
    }

    /// The key `vk` with `mods` held, on the deepest level.
    pub fn key(&mut self, vk: u32, mods: crate::ui::Mods) -> Pick {
        const VK_ESCAPE: u32 = 0x1B;
        const VK_RETURN: u32 = 0x0D;
        const VK_LEFT: u32 = 0x25;
        const VK_UP: u32 = 0x26;
        const VK_RIGHT: u32 = 0x27;
        const VK_DOWN: u32 = 0x28;
        const VK_HOME: u32 = 0x24;
        const VK_END: u32 = 0x23;
        const VK_APPS: u32 = 0x5D;
        const VK_F10: u32 = 0x79;
        let k = self.open.len().wrapping_sub(1);
        let pick = match vk {
            VK_UP => {
                self.step(k, false);
                Pick::Changed
            }
            VK_DOWN => {
                self.step(k, true);
                Pick::Changed
            }
            VK_HOME => {
                self.light(k, None);
                self.step(k, true);
                Pick::Changed
            }
            VK_END => {
                self.light(k, None);
                self.step(k, false);
                Pick::Changed
            }
            VK_RIGHT | VK_RETURN => self.enter(k),
            VK_LEFT => {
                if k > 0 {
                    self.close_below(k);
                    Pick::Changed
                } else {
                    Pick::None
                }
            }
            VK_ESCAPE => {
                if k > 0 {
                    self.close_below(k);
                    Pick::Changed
                } else {
                    Pick::Close
                }
            }
            // A letter, a digit or an OEM key: its character arrives as WM_CHAR, which is what the
            // layout typed (`char_in`). The bare modifiers, the Menu key, and Shift+F10 (which
            // DefWindowProc turns into a WM_CONTEXTMENU) are consumed and do nothing.
            0x41..=0x5A | 0x30..=0x39 | 0x60..=0x69 | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2
                if !mods.ctrl && !mods.alt =>
            {
                Pick::None
            }
            0x10 | 0x11 | 0x12 | 0xA0..=0xA5 | VK_APPS | VK_F10 => Pick::None,
            _ => Pick::Pass,
        };
        if pick != Pick::Pass {
            self.set_cues();
            self.dwell = None;
        }
        pick
    }

    /// The typed character (from `WM_CHAR`): an access key runs its command or opens its submenu.
    /// Matching the character rather than the virtual key is what makes the layout's own letters
    /// count: on a Turkish Q layout the dotted `i` key types `i` and is not `VK_I`.
    pub fn char_in(&mut self, ch: char) -> Pick {
        let k = self.open.len().wrapping_sub(1);
        let chosen = self.open.get_mut(k).and_then(|o| o.menu.access_key(ch));
        self.set_cues();
        self.dwell = None;
        let Some(row) = chosen else {
            return Pick::None;
        };
        let Some(node) = self.node(k, row) else {
            return Pick::None;
        };
        if !node.enabled {
            return Pick::None;
        }
        let command = match node.kind {
            Entry::Command(id) => Some(id),
            Entry::Sub(_) => None,
        };
        match command {
            Some(id) => Pick::Run(id),
            None if self.open_sub(k, row, true) => Pick::Changed,
            None => Pick::None,
        }
    }

    /// Whether the deepest level's highlight is on an enabled submenu, which Right opens.
    pub fn hover_opens_sub(&self) -> bool {
        let k = self.open.len().wrapping_sub(1);
        self.open
            .get(k)
            .and_then(|o| o.menu.hover)
            .and_then(|row| self.node(k, row))
            .is_some_and(|n| n.enabled && matches!(n.kind, Entry::Sub(_)))
    }

    /// Where the deepest level's highlight is.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn hover(&self) -> Option<usize> {
        self.open.last().and_then(|o| o.menu.hover)
    }

    /// Whether the underlines are drawn.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn cues(&self) -> bool {
        self.cues
    }

    /// Right or Enter on the lit row: open its submenu with the first item lit, or run it.
    fn enter(&mut self, k: usize) -> Pick {
        let Some(row) = self.open.get(k).and_then(|o| o.menu.hover) else {
            return Pick::None;
        };
        let Some(node) = self.node(k, row) else {
            return Pick::None;
        };
        if !node.enabled {
            return Pick::None;
        }
        let command = match node.kind {
            Entry::Command(id) => Some(id),
            Entry::Sub(_) => None,
        };
        match command {
            Some(id) => Pick::Run(id),
            None if self.open_sub(k, row, true) => Pick::Changed,
            None => Pick::None,
        }
    }

    fn step(&mut self, k: usize, forward: bool) {
        if let Some(o) = self.open.get_mut(k) {
            o.menu.step(forward);
        }
        self.dwell = None;
    }

    fn light(&mut self, k: usize, row: Option<usize>) {
        if let Some(o) = self.open.get_mut(k) {
            o.menu.hover = row;
        }
        self.dwell = None;
    }

    /// From now on the underlines are drawn, on every level.
    fn set_cues(&mut self) {
        if self.cues {
            return;
        }
        self.cues = true;
        for o in &mut self.open {
            o.menu.set_access_visible(true);
        }
    }

    /// The wheel over the cascade: the deepest level under the point scrolls when it has more rows
    /// than it shows, and the levels below it close (their anchors moved with the rows).
    pub fn wheel(&mut self, x: f32, y: f32, notches: f32) -> bool {
        let Some(k) = self.level_at(x, y) else {
            return false;
        };
        let scrolled = self
            .open
            .get_mut(k)
            .is_some_and(|o| o.menu.scrolls() && o.menu.scroll_by(-notches * 32.0));
        let closed = self.close_below(k + 1);
        scrolled || closed
    }
}

/// `item` as one of a group of choices when `radio`: the toolkit's radio mark, a dot in the
/// accent in the check column when `item.checked`, blank when not; never the check mark, which
/// is a toggle's (D-063, D-090). Otherwise the item as it is, a toggle or a plain command.
pub fn marked<T>(item: Item<T>, radio: bool) -> MarkedItem<T> {
    if radio {
        let on = item.checked;
        item.radio(on)
    } else {
        item.into()
    }
}

/// The items of one level as the shared menu takes them: the id is the node index, the label
/// carries its access key, a popup reserves the arrow's room in its hint column.
fn items_of(level: &Level) -> Vec<MarkedItem<usize>> {
    let escaped: Vec<String> = level
        .nodes
        .iter()
        .map(|n| escape_access(&n.label))
        .collect();
    let fixed: Vec<Option<u8>> = level.nodes.iter().map(|n| n.access).collect();
    let labels = auto_access_with(&escaped, &fixed);
    let dots = radio_rows(&level.nodes);
    level
        .nodes
        .iter()
        .zip(labels)
        .zip(dots)
        .enumerate()
        .map(|(i, ((node, label), radio))| {
            // A popup with nothing under it cannot be opened: it is shown disabled.
            let empty = matches!(&node.kind, Entry::Sub(sub) if sub.nodes.is_empty());
            let mut item = Item::new(i, label).enabled(node.enabled && !empty);
            if node.checked {
                item = item.checked(true);
            }
            if node.sep_before {
                item = item.sep();
            }
            // Set as a field: `Item::hint` runs the text through `keys::label` and its cache, and
            // the arrow's room is not a shortcut.
            item.hint = match node.kind {
                Entry::Command(_) => node.hint.clone(),
                Entry::Sub(_) => ARROW_HINT.to_string(),
            };
            if node.danger && !radio {
                item.danger()
            } else {
                let item = marked(item, radio);
                if node.danger { item.danger() } else { item }
            }
        })
        .collect()
}

/// Which rows of a level carry the toolkit's radio mark: a radio row whose group has a chosen
/// row. A group is a run of radio rows, ended by a rule or a row that is not one. The toolkit
/// keeps the check column for any radio row, chosen or not; a group with nothing chosen (Layouts
/// after a divider drag, a size not in the list) reserves no column, as before D-090.
fn radio_rows(nodes: &[Node]) -> Vec<bool> {
    let mut out = vec![false; nodes.len()];
    let mut i = 0;
    while i < nodes.len() {
        if !nodes[i].radio {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < nodes.len() && nodes[end].radio && !nodes[end].sep_before {
            end += 1;
        }
        let chosen = nodes[i..end].iter().any(|n| n.checked);
        out[i..end].fill(chosen);
        i = end;
    }
    out
}

/// One menu, made the one way every level is made and rebuilt: it reads access keys, draws their
/// underlines only when `cues`, and stands on its anchor when `above`.
fn make(
    items: impl IntoIterator<Item = MarkedItem<usize>>,
    x: f32,
    y: f32,
    right: bool,
    above: bool,
    cues: bool,
    look: Look,
) -> Menu<usize> {
    let mut menu = Menu::new_marked(items, x, y, right)
        .access_keys(true)
        .with_look(look);
    menu.set_access_visible(cues);
    if above { menu.above() } else { menu }
}

/// The drawn text of `label`, its access key mark taken out.
#[cfg_attr(not(test), allow(dead_code))]
pub fn drawn(label: &str) -> String {
    parse_access(label).text
}

#[cfg(test)]
mod tests;
