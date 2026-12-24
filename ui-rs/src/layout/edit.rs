//! Layout Editing Mode's tree edits (D-022): replace, insert beside or as a tab, remove and move,
//! all by element id.
//!
//! Every operation builds the new tree on a copy, normalises it and swaps it in only when the
//! result still reads back identically through `Layout::parse` (which also enforces the depth and
//! node limits), so a refused edit never leaves a half-made tree.

use super::{Dir, Layout, Node, Slot, Split, Tab, Tabs, clean_tab_name, node_mut, valid_id};

/// The elements mdplay knows, in the order the menus list them.
pub const CATALOG: &[&str] = &[
    "playlist",
    "album-art",
    "now-playing",
    "spectrum",
    "console",
    "properties",
    "playlists",
    "lyrics",
    "listenbrainz",
    EMPTY,
];

/// The empty placeholder element (D-104): a pane that shows nothing. There may be any number of
/// them, each its own instance (`empty`, `empty.2`, ...).
pub const EMPTY: &str = "empty";

/// The most instances of one element a tree may name (D-101).
pub const MAX_INSTANCE: u32 = 99;

/// The element an id is an instance of, and which instance: `dui.<guid>.3` is instance 3 of
/// `dui.<guid>`, any id without a numeric suffix of 2 to `MAX_INSTANCE` is instance 1 of itself.
pub fn instance_of(id: &str) -> (&str, u32) {
    if let Some((base, n)) = id.rsplit_once('.')
        && !n.is_empty()
        && n.len() <= 2
        && !n.starts_with('0')
        && n.bytes().all(|b| b.is_ascii_digit())
        && let Ok(k) = n.parse::<u32>()
        && (2..=MAX_INSTANCE).contains(&k)
    {
        return (base, k);
    }
    (id, 1)
}

/// The id of instance `n` of `base` (`base` itself for 1).
pub fn instance_id(base: &str, n: u32) -> String {
    if n <= 1 {
        base.to_string()
    } else {
        format!("{base}.{n}")
    }
}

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

    /// The stack whose tab is `element` alone, and that tab's index; `None` for an element that
    /// is no stack's whole tab (in a split, or in a sub-layout inside a tab).
    pub fn stack_of(&self, element: &str) -> Option<(Vec<usize>, usize)> {
        let mut path = Vec::new();
        if !find_pane(&self.root, element, &mut path) {
            return None;
        }
        match node_ref(&self.root, &path)? {
            Node::Tabs(t) => t
                .children
                .iter()
                .position(|c| c.element() == Some(element))
                .map(|i| (path, i)),
            _ => None,
        }
    }

    /// Every stack with a tab that holds `element`, at whatever depth, outermost first, each with
    /// that tab's index: what must be the active tabs for the element to show (D-100).
    pub fn tabs_holding(&self, element: &str) -> Vec<(Vec<usize>, usize)> {
        fn walk(
            n: &Node,
            element: &str,
            path: &mut Vec<usize>,
            out: &mut Vec<(Vec<usize>, usize)>,
        ) -> bool {
            match n {
                Node::Slot(s) => s.element == element,
                Node::Tabs(t) => {
                    for (i, c) in t.children.iter().enumerate() {
                        out.push((path.clone(), i));
                        path.push(i);
                        let found = walk(&c.node, element, path, out);
                        path.pop();
                        if found {
                            return true;
                        }
                        out.pop();
                    }
                    false
                }
                Node::Split(sp) => {
                    for (i, c) in sp.children.iter().enumerate() {
                        path.push(i);
                        let found = walk(c, element, path, out);
                        path.pop();
                        if found {
                            return true;
                        }
                    }
                    false
                }
            }
        }
        let mut out = Vec::new();
        if !walk(&self.root, element, &mut Vec::new(), &mut out) {
            out.clear();
        }
        out
    }

    /// The innermost tab holding `element`: its stack's path in the whole tree and its index.
    pub fn innermost_tab(&self, element: &str) -> Option<(Vec<usize>, usize)> {
        self.tabs_holding(element).pop()
    }

    /// The name the owner gave the innermost tab holding `element` (D-103); `None` when it has
    /// mdplay's own, or the element is in no tab.
    pub fn tab_name(&self, element: &str) -> Option<&str> {
        let (path, i) = self.innermost_tab(element)?;
        self.tab_name_at(&path, i)
    }

    /// The name the owner gave tab `i` of the stack at `path` (the whole tree's), D-103.
    pub fn tab_name_at(&self, path: &[usize], i: usize) -> Option<&str> {
        match node_ref(&self.root, path)? {
            Node::Tabs(t) => t.children.get(i)?.name.as_deref(),
            _ => None,
        }
    }

    /// Names the innermost tab holding `element` (D-103), as `set_tab_name_at`.
    pub fn set_tab_name(&mut self, element: &str, name: Option<&str>) -> bool {
        match self.innermost_tab(element) {
            Some((path, i)) => self.set_tab_name_at(&path, i, name),
            None => false,
        }
    }

    /// Names tab `i` of the stack at `path` (the whole tree's), D-103: `None`, or a name that is
    /// empty once trimmed, gives it mdplay's name back. False when there is no such tab, the name
    /// is not one a tab may have, or it was already so.
    pub fn set_tab_name_at(&mut self, path: &[usize], i: usize, name: Option<&str>) -> bool {
        let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            None => None,
            Some(n) => match clean_tab_name(n) {
                Some(n) => Some(n),
                None => return false,
            },
        };
        let mut root = self.root.clone();
        let Some(Node::Tabs(t)) = node_mut(&mut root, path) else {
            return false;
        };
        let Some(tab) = t.children.get_mut(i) else {
            return false;
        };
        if tab.name == name {
            return false;
        }
        tab.name = name;
        self.commit(root)
    }

    pub fn contains(&self, element: &str) -> bool {
        find_pane(&self.root, element, &mut Vec::new())
    }

    /// The catalog's elements the tree does not show, in catalog order. The empty element is
    /// always among them: another instance of it can always be added (D-104).
    pub fn free_elements(&self) -> Vec<&'static str> {
        CATALOG
            .iter()
            .copied()
            .filter(|id| *id == EMPTY || !self.contains(id))
            .collect()
    }

    /// The id a new instance of `base` gets (D-101): `base` itself while the tree does not hold
    /// it, else the lowest `base.N` it does not. `None` when every instance is taken.
    pub fn fresh_id(&self, base: &str) -> Option<String> {
        (1..=MAX_INSTANCE)
            .map(|n| instance_id(base, n))
            .find(|id| !self.contains(id))
    }

    /// Splits the tab that is `target` alone (D-100): it holds `target` and `element` side by
    /// side, `side` saying where `element` goes. Refused when `target` is no stack's whole tab.
    pub fn insert_in_tab(&mut self, target: &str, element: &str, side: Side) -> bool {
        let Some((path, i)) = self.stack_of(target) else {
            return false;
        };
        if !valid_id(element) || self.contains(element) {
            return false;
        }
        let Some(mut root) = self.working() else {
            return false;
        };
        let mut at = path;
        at.push(i);
        // Normal form may differ from the tree as stored: the tab is found again in it.
        let Some(Node::Slot(s)) = node_mut(&mut root, &at) else {
            return false;
        };
        if s.element != target {
            return false;
        }
        let (dir, before) = side_dir(side);
        let old = Node::Slot(s.clone());
        let new = Node::Slot(Slot::new(element));
        let Some(node) = node_mut(&mut root, &at) else {
            return false;
        };
        *node = Node::Split(Split {
            dir,
            sizes: vec![0.5, 0.5],
            mins: vec![NEW_MIN, NEW_MIN],
            children: if before {
                vec![new, old]
            } else {
                vec![old, new]
            },
        });
        self.commit_normalised(root)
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
                && t.children.iter().any(|c| c.element() == Some(element))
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
        // The lock, and the hidden panes and backdrop choices still in the tree, go with it
        // (D-071, D-072, D-268).
        cand.keep_options(self);
        if Layout::parse(&cand.to_text()).as_ref() != Some(&cand) {
            return false;
        }
        *self = cand;
        true
    }
}

fn collect(node: &Node, out: &mut Vec<String>) {
    super::every_element(node, out);
}

/// Where `side` puts a new pane: the split's direction, and whether it goes first.
fn side_dir(side: Side) -> (Dir, bool) {
    match side {
        Side::Left => (Dir::H, true),
        Side::Right => (Dir::H, false),
        Side::Top => (Dir::V, true),
        Side::Bottom => (Dir::V, false),
    }
}

/// Finds the pane showing `element` (a plain slot, or the stack whose tab it is alone), leaving
/// the child indices from the root in `path` (a step into a stack is a tab's index).
fn find_pane(node: &Node, element: &str, path: &mut Vec<usize>) -> bool {
    match node {
        Node::Slot(s) => s.element == element,
        Node::Tabs(t) => {
            if t.children.iter().any(|c| c.element() == Some(element)) {
                return true;
            }
            // In a sub-layout inside a tab (D-100).
            for (i, c) in t.children.iter().enumerate() {
                if matches!(c.node, Node::Slot(_)) {
                    continue;
                }
                path.push(i);
                if find_pane(&c.node, element, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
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
    super::node_at(node, path)
}

fn slot_mut<'a>(node: &'a mut Node, element: &str) -> Option<&'a mut Slot> {
    match node {
        Node::Slot(s) => (s.element == element).then_some(s),
        Node::Tabs(t) => t
            .children
            .iter_mut()
            .find_map(|c| slot_mut(&mut c.node, element)),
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
                    t.children.push(Tab {
                        name: None,
                        node: Node::Slot(new),
                    });
                    t.active = t.children.len() - 1;
                }
                Node::Slot(s) => {
                    let old = std::mem::replace(s, Slot::new(""));
                    *node = Node::Tabs(Tabs::of(vec![old, new], 1));
                }
                Node::Split(_) => return false,
            }
            return true;
        }
        Place::Side(s) => s,
    };
    let (dir, before) = side_dir(side);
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
        let Some(idx) = t.children.iter().position(|c| c.element() == Some(element)) else {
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
/// fewer than two tabs (one tab is what it holds, its name gone), `active` in range, and each
/// tab's own node normal. `None` when nothing is left of the node.
fn normalise(node: Node) -> Option<Node> {
    match node {
        Node::Slot(_) => Some(node),
        Node::Tabs(t) => {
            let mut active = t.active;
            let mut kept = Vec::new();
            for (i, c) in t.children.into_iter().enumerate() {
                match normalise(c.node) {
                    Some(node) => kept.push(Tab { name: c.name, node }),
                    // A tab left empty goes; the active one stays on the tab it was.
                    None if i < t.active => active = active.saturating_sub(1),
                    None => {}
                }
            }
            match kept.len() {
                0 => None,
                1 => kept.pop().map(|c| c.node),
                n => Some(Node::Tabs(Tabs {
                    children: kept,
                    active: active.min(n - 1),
                })),
            }
        }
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
