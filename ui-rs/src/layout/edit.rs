//! Layout Editing Mode's tree edits (D-022): replace, insert beside or as a tab, remove and move,
//! all by element id.
//!
//! Every operation builds the new tree on a copy, normalises it and swaps it in only when the
//! result still reads back identically through `Layout::parse` (which also enforces the depth and
//! node limits), so a refused edit never leaves a half-made tree.

use super::{Dir, Layout, Node, Slot, Split, Tabs, node_mut, valid_id};

/// The elements mdplay knows, in the order the menus list them.
pub const CATALOG: &[&str] = &[
    "playlist",
    "album-art",
    "now-playing",
    "spectrum",
    "console",
    "properties",
    "playlists",
];

/// The minimum size (logical px) a pane made by an edit gets.
pub const NEW_MIN: f32 = 100.0;

/// A side of a target pane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Where an element goes relative to a target pane: beside it, or into its tab stack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Side(Side),
    Tab,
}

impl Layout {
    /// Every element id in the tree, depth-first, a stack's slots in order.
    pub fn elements(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect(&self.root, &mut out);
        out
    }

    /// The stack holding `element` and its index there; `None` for an element in no stack.
    pub fn stack_of(&self, element: &str) -> Option<(Vec<usize>, usize)> {
        let mut path = Vec::new();
        if !find_pane(&self.root, element, &mut path) {
            return None;
        }
        match node_ref(&self.root, &path)? {
            Node::Tabs(t) => t
                .children
                .iter()
                .position(|s| s.element == element)
                .map(|i| (path, i)),
            _ => None,
        }
    }

    pub fn contains(&self, element: &str) -> bool {
        find_pane(&self.root, element, &mut Vec::new())
    }

    /// The catalog's elements the tree does not show, in catalog order.
    pub fn free_elements(&self) -> Vec<&'static str> {
        CATALOG
            .iter()
            .copied()
            .filter(|id| !self.contains(id))
            .collect()
    }

    /// The slot `old` shows `new` instead. Refused when `old` is absent, `new` is already in the
    /// tree or `new` is not a valid id.
    pub fn replace(&mut self, old: &str, new: &str) -> bool {
        if !valid_id(new) || self.contains(new) || !self.contains(old) {
            return false;
        }
        let Some(mut root) = self.working() else {
            return false;
        };
        match slot_mut(&mut root, old) {
            Some(slot) => slot.element = new.to_string(),
            None => return false,
        }
        self.commit_normalised(root)
    }

    /// Puts `element` beside `target`'s pane (the whole stack when `target` is in one), or into
    /// its tab stack.
    pub fn insert(&mut self, target: &str, element: &str, place: Place) -> bool {
        let Some(mut root) = self.working() else {
            return false;
        };
        if !insert_in(&mut root, target, element, place) {
            return false;
        }
        self.commit_normalised(root)
    }

    /// Takes `element` out of the tree. Refused when absent or the only element.
    pub fn remove(&mut self, element: &str) -> bool {
        let Some(mut root) = self.working() else {
            return false;
        };
        if !remove_in(&mut root, element) {
            return false;
        }
        self.commit_normalised(root)
    }

    /// `remove` then `insert` on a copy, kept only when both worked and the tree changed.
    pub fn move_element(&mut self, element: &str, target: &str, place: Place) -> bool {
        if element == target || !self.contains(element) || !self.contains(target) {
            return false;
        }
        if place == Place::Tab {
            let mut pane = Vec::new();
            find_pane(&self.root, target, &mut pane);
            if let Some(Node::Tabs(t)) = node_ref(&self.root, &pane)
                && t.children.iter().any(|s| s.element == element)
            {
                return false;
            }
        }
        let Some(mut root) = self.working() else {
            return false;
        };
        if !remove_in(&mut root, element) {
            return false;
        }
        let Some(mut root) = normalise(root) else {
            return false;
        };
        if !insert_in(&mut root, target, element, place) || root == self.root {
            return false;
        }
        self.commit_normalised(root)
    }

    /// A copy of the tree in normal form, the one every edit works on: the rules (halving a
    /// target's fraction, wrapping, collapsing) are about the tree as it will be solved.
    fn working(&self) -> Option<Node> {
        normalise(self.root.clone())
    }

    /// Normalises `root`, then `commit`s it: whatever the tree started as, a successful edit
    /// leaves a normal one.
    fn commit_normalised(&mut self, root: Node) -> bool {
        match normalise(root) {
            Some(root) => self.commit(root),
            None => false,
        }
    }

    /// Swaps `root` in if it reads back identically (this also holds it to the parser's limits).
    fn commit(&mut self, root: Node) -> bool {
        let mut cand = Layout::new(root);
        // The lock and the hidden panes still in the tree go with it (D-071, D-072).
        cand.keep_options(self);
        if Layout::parse(&cand.to_text()).as_ref() != Some(&cand) {
            return false;
        }
        *self = cand;
        true
    }
}

fn collect(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Slot(s) => out.push(s.element.clone()),
        Node::Tabs(t) => out.extend(t.children.iter().map(|s| s.element.clone())),
        Node::Split(sp) => sp.children.iter().for_each(|c| collect(c, out)),
    }
}

/// Finds the pane showing `element` (a plain slot, or the stack holding it), leaving the child
/// indices from the root in `path`.
fn find_pane(node: &Node, element: &str, path: &mut Vec<usize>) -> bool {
    match node {
        Node::Slot(s) => s.element == element,
        Node::Tabs(t) => t.children.iter().any(|s| s.element == element),
        Node::Split(sp) => {
            for (i, child) in sp.children.iter().enumerate() {
                path.push(i);
                if find_pane(child, element, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
    }
}

fn node_ref<'a>(node: &'a Node, path: &[usize]) -> Option<&'a Node> {
    match path.split_first() {
        None => Some(node),
        Some((&i, rest)) => match node {
            Node::Split(s) => node_ref(s.children.get(i)?, rest),
            _ => None,
        },
    }
}

fn slot_mut<'a>(node: &'a mut Node, element: &str) -> Option<&'a mut Slot> {
    match node {
        Node::Slot(s) => (s.element == element).then_some(s),
        Node::Tabs(t) => t.children.iter_mut().find(|s| s.element == element),
        Node::Split(sp) => sp.children.iter_mut().find_map(|c| slot_mut(c, element)),
    }
}

fn insert_in(root: &mut Node, target: &str, element: &str, place: Place) -> bool {
    if !valid_id(element) || find_pane(root, element, &mut Vec::new()) {
        return false;
    }
    let mut path = Vec::new();
    if !find_pane(root, target, &mut path) {
        return false;
    }
    let new = Slot::new(element);
    let side = match place {
        Place::Tab => {
            let Some(node) = node_mut(root, &path) else {
                return false;
            };
            match node {
                Node::Tabs(t) => {
                    t.children.push(new);
                    t.active = t.children.len() - 1;
                }
                Node::Slot(s) => {
                    let old = std::mem::replace(s, Slot::new(""));
                    *node = Node::Tabs(Tabs {
                        children: vec![old, new],
                        active: 1,
                    });
                }
                Node::Split(_) => return false,
            }
            return true;
        }
        Place::Side(s) => s,
    };
    let (dir, before) = match side {
        Side::Left => (Dir::H, true),
        Side::Right => (Dir::H, false),
        Side::Top => (Dir::V, true),
        Side::Bottom => (Dir::V, false),
    };
    if let Some((&i, parent_path)) = path.split_last()
        && let Some(Node::Split(sp)) = node_mut(root, parent_path)
        && sp.dir == dir
        && i < sp.children.len()
        && sp.sizes.len() == sp.children.len()
    {
        let half = sp.sizes[i] / 2.0;
        sp.sizes[i] = half;
        let at = if before { i } else { i + 1 };
        sp.sizes.insert(at, half);
        sp.mins.insert(at.min(sp.mins.len()), NEW_MIN);
        sp.children.insert(at, Node::Slot(new));
        return true;
    }
    let Some(node) = node_mut(root, &path) else {
        return false;
    };
    let old = std::mem::replace(node, Node::Slot(Slot::new("")));
    let children = if before {
        vec![Node::Slot(new), old]
    } else {
        vec![old, Node::Slot(new)]
    };
    *node = Node::Split(Split {
        dir,
        sizes: vec![0.5, 0.5],
        mins: vec![NEW_MIN, NEW_MIN],
        children,
    });
    true
}

/// Takes the slot out without normalising; false when absent or the only element.
fn remove_in(root: &mut Node, element: &str) -> bool {
    let mut all = Vec::new();
    collect(root, &mut all);
    if all.len() < 2 {
        return false;
    }
    let mut path = Vec::new();
    if !find_pane(root, element, &mut path) {
        return false;
    }
    let Some(node) = node_mut(root, &path) else {
        return false;
    };
    if let Node::Tabs(t) = node {
        let Some(idx) = t.children.iter().position(|s| s.element == element) else {
            return false;
        };
        t.children.remove(idx);
        if idx < t.active || (idx == t.active && idx > 0) {
            t.active -= 1;
        }
        return true;
    }
    let Some((&i, parent_path)) = path.split_last() else {
        return false;
    };
    let Some(Node::Split(sp)) = node_mut(root, parent_path) else {
        return false;
    };
    sp.children.remove(i);
    if i < sp.sizes.len() {
        sp.sizes.remove(i);
    }
    if i < sp.mins.len() {
        sp.mins.remove(i);
    }
    true
}

/// The tree in its canonical form: no empty split or stack (dropped from their parent), no split
/// of fewer than two children, none directly inside a split of its own direction, no stack of
/// fewer than two slots, `active` in range. `None` when nothing is left of the node.
fn normalise(node: Node) -> Option<Node> {
    match node {
        Node::Slot(_) => Some(node),
        Node::Tabs(mut t) => match t.children.len() {
            0 => None,
            1 => Some(Node::Slot(t.children.remove(0))),
            n => {
                t.active = t.active.min(n - 1);
                Some(Node::Tabs(t))
            }
        },
        Node::Split(sp) => {
            let Split {
                dir,
                sizes,
                mins,
                children,
            } = sp;
            let mut ns = Vec::new();
            let mut nm = Vec::new();
            let mut nc = Vec::new();
            for (i, child) in children.into_iter().enumerate() {
                let f = sizes.get(i).copied().unwrap_or(0.0);
                let m = mins.get(i).copied().unwrap_or(0.0);
                match normalise(child) {
                    None => {}
                    Some(Node::Split(inner)) if inner.dir == dir => {
                        let total: f32 = inner.sizes.iter().sum();
                        let n = inner.children.len().max(1) as f32;
                        for (j, c) in inner.children.into_iter().enumerate() {
                            let own = inner.sizes.get(j).copied().unwrap_or(0.0);
                            let share = if total > 0.0 { own / total } else { 1.0 / n };
                            ns.push(f * share);
                            nm.push(inner.mins.get(j).copied().unwrap_or(0.0));
                            nc.push(c);
                        }
                    }
                    Some(other) => {
                        ns.push(f);
                        nm.push(m);
                        nc.push(other);
                    }
                }
            }
            if nc.len() <= 1 {
                return nc.pop();
            }
            // Fractions are not rescaled (solving normalises), but they must stay a usable set.
            let sum: f32 = ns.iter().sum();
            if sum.is_nan() || sum <= 0.0 {
                ns.iter_mut().for_each(|f| *f = 1.0);
            }
            Some(Node::Split(Split {
                dir,
                sizes: ns,
                mins: nm,
                children: nc,
            }))
        }
    }
}

#[cfg(test)]
mod tests;
