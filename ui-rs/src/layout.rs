//! The layout tree: horizontal and vertical splits, tab stacks and element slots, solved into
//! rectangles for the content area between the toolbar and the status bar. Pure and Win32-free
//! (D-014) so it is unit-tested without a window; everything is in logical px and the painter's
//! scale turns that into device px.
//!
//! A split keeps one fraction and one minimum size (logical px) per child. The fractions are
//! normalised when solving, so a hand-edited or dragged tree never has to add up to one, and a
//! child never goes below its minimum unless the whole area is too small for all of them.
//!
//! The tree is saved as the versioned text `to_text` writes and `parse` reads. Parsing never
//! panics and never trusts its input: anything it cannot understand is `None`, and the caller
//! falls back to [`Layout::default_layout`].

use mdshared_ui::gfx::Rect;
use std::fmt::Write;

pub mod dock;
pub mod edit;
pub mod history;
pub mod presets;

/// The first two atoms of the text format: the name and the version.
pub const FORMAT: &str = "mdplay-layout";
pub const VERSION: u32 = 1;
/// The version a tree is written in when it carries an option (locked dividers, hidden panes,
/// D-070; playlists locked against reordering, D-080); a tree without one is still written as
/// `VERSION`, byte for byte as before.
pub const VERSION_OPTIONS: u32 = 2;

/// The width a splitter is drawn at, and how far either side of it a grab counts (logical px).
pub const SPLIT_W: f32 = 1.0;
pub const GRAB: f32 = 5.0;
/// The height of a tab stack's strip, and the widest a tab is drawn.
pub const TAB_H: f32 = 26.0;
pub const TAB_W: f32 = 120.0;

/// Limits that keep a malformed or hostile layout from recursing or allocating without end.
const MAX_DEPTH: usize = 24;
const MAX_NODES: usize = 256;
/// The longest text `parse` accepts; the window reads no more than this from the configuration.
pub const MAX_TEXT: usize = 64 * 1024;
const MAX_ID: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    /// Children side by side, the splitter vertical.
    H,
    /// Children stacked, the splitter horizontal.
    V,
}

impl Dir {
    fn len(self, r: Rect) -> f32 {
        match self {
            Dir::H => r.w,
            Dir::V => r.h,
        }
    }

    fn start(self, r: Rect) -> f32 {
        match self {
            Dir::H => r.x,
            Dir::V => r.y,
        }
    }

    fn child(self, area: Rect, at: f32, len: f32) -> Rect {
        match self {
            Dir::H => Rect::new(at, area.y, len, area.h),
            Dir::V => Rect::new(area.x, at, area.w, len),
        }
    }

    fn divider(self, area: Rect, at: f32, gap: f32) -> Rect {
        match self {
            Dir::H => Rect::new(at, area.y, gap, area.h),
            Dir::V => Rect::new(area.x, at, area.w, gap),
        }
    }

    /// A divider's rect grown by `by` across its axis, the band a grab is hit in.
    pub fn expand(self, r: Rect, by: f32) -> Rect {
        match self {
            Dir::H => Rect::new(r.x - by, r.y, r.w + 2.0 * by, r.h),
            Dir::V => Rect::new(r.x, r.y - by, r.w, r.h + 2.0 * by),
        }
    }
}

/// One element's place in the layout, by id ("playlist", "album-art", ...).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Slot {
    pub element: String,
}

impl Slot {
    pub fn new(element: impl Into<String>) -> Slot {
        Slot {
            element: element.into(),
        }
    }

    /// The name a placeholder draws: a known element's name, else the id as it is written.
    pub fn title(&self) -> &str {
        match self.element.as_str() {
            "album-art" => "Album art",
            "now-playing" => "Now playing",
            "playlist" => "Playlist",
            "spectrum" => "Spectrum",
            "console" => "Console",
            "properties" => "Properties",
            "playlists" => "Playlists",
            other => other,
        }
    }
}

/// A stack of element slots with one showing. Only slots sit in a stack: a split inside a tab is
/// not a thing the layout offers.
#[derive(Clone, PartialEq, Debug)]
pub struct Tabs {
    pub children: Vec<Slot>,
    pub active: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Split {
    pub dir: Dir,
    /// One fraction per child, normalised when solved. They need not sum to one.
    pub sizes: Vec<f32>,
    /// One minimum size per child, in logical px.
    pub mins: Vec<f32>,
    pub children: Vec<Node>,
}

impl Split {
    /// Puts the divider after child `index` so that child covers `size` logical px of the
    /// split's available extent (`avail`, the sum of all its children), keeping both neighbours
    /// at their minimums. Returns whether a fraction moved; a drag already against a minimum
    /// reports false, so no repaint is asked for.
    pub fn set_boundary(&mut self, index: usize, size: f32, avail: f32) -> bool {
        if index + 1 >= self.sizes.len() || self.sizes.len() != self.children.len() {
            return false;
        }
        if !size.is_finite() || !avail.is_finite() || avail <= 0.0 {
            return false;
        }
        let total: f32 = self.sizes.iter().sum();
        if !total.is_finite() || total <= 0.0 {
            return false;
        }
        let pair = self.sizes[index] + self.sizes[index + 1];
        let pair_px = pair / total * avail;
        let lo = self.min(index);
        let hi = pair_px - self.min(index + 1);
        if !hi.is_finite() || hi < lo {
            return false;
        }
        // The px -> fraction round trip can land an ulp outside [0, pair]; `parse` refuses a
        // negative fraction, so an unclamped remainder would make the saved layout unloadable.
        let frac = (size.clamp(lo, hi) / avail * total).clamp(0.0, pair);
        if (frac - self.sizes[index]).abs() < 1e-6 {
            return false;
        }
        self.sizes[index] = frac;
        self.sizes[index + 1] = pair - frac;
        true
    }

    fn min(&self, i: usize) -> f32 {
        self.mins.get(i).copied().unwrap_or(0.0).max(0.0)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Node {
    Split(Split),
    Tabs(Tabs),
    Slot(Slot),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    root: Node,
    /// The width of every divider, `SPLIT_W` unless the look's depth asks for room between the
    /// panes (L5). Not part of the saved text: the look owns it.
    gap: f32,
    /// Elements in the tree that are not drawn (D-071): hidden from a menu, the tree kept. Only
    /// ids the tree holds, in the order they were hidden.
    hidden: Vec<String>,
    /// The dividers do not move outside Layout Editing Mode (D-072).
    locked: bool,
    /// The tabs and the manager's rows are not dragged to reorder the playlists (D-080): Default
    /// UI's Lock reordering.
    order_locked: bool,
    /// The tree as drawn: `root` without its hidden elements. `None` when nothing is hidden (the
    /// tree is drawn as it is) or when hiding would leave nothing (then everything shows).
    shown: Option<Node>,
}

impl Layout {
    pub fn new(root: Node) -> Layout {
        Layout {
            root,
            gap: SPLIT_W,
            hidden: Vec::new(),
            locked: false,
            order_locked: false,
            shown: None,
        }
    }

    /// The width of the dividers from now on; a number that is not finite, or under `SPLIT_W`,
    /// is taken as `SPLIT_W`.
    pub fn set_gap(&mut self, gap: f32) {
        self.gap = if gap.is_finite() {
            gap.max(SPLIT_W)
        } else {
            SPLIT_W
        };
    }

    pub fn gap(&self) -> f32 {
        self.gap
    }

    /// The tree as it is drawn: every element but the hidden ones (D-071). What `solve` solves,
    /// so the two are always walked side by side. The edits work on the whole tree.
    pub fn root(&self) -> &Node {
        self.shown.as_ref().unwrap_or(&self.root)
    }

    /// The whole tree, hidden elements and all.
    pub fn full(&self) -> &Node {
        &self.root
    }

    /// The elements not drawn, in the order they were hidden.
    pub fn hidden(&self) -> &[String] {
        &self.hidden
    }

    pub fn is_hidden(&self, element: &str) -> bool {
        self.hidden.iter().any(|h| h == element)
    }

    /// Hides or shows `element`'s pane, the tree kept (D-071). False when nothing changed: an
    /// element the tree does not hold, one already so, or the last element shown (something is
    /// always drawn).
    pub fn set_hidden(&mut self, element: &str, hide: bool) -> bool {
        if hide == self.is_hidden(element) || !self.holds(element) {
            return false;
        }
        let before = self.hidden.clone();
        if hide {
            if self.shown_elements().len() <= 1 {
                return false;
            }
            self.hidden.push(element.to_string());
        } else {
            self.hidden.retain(|h| h != element);
        }
        self.refresh();
        // A text longer than `parse` reads would not come back: refused, as it was.
        if self.to_text().len() > MAX_TEXT {
            self.hidden = before;
            self.refresh();
            return false;
        }
        true
    }

    /// The elements drawn, depth-first.
    pub fn shown_elements(&self) -> Vec<String> {
        let mut out = Vec::new();
        every_element(self.root(), &mut out);
        out
    }

    fn holds(&self, element: &str) -> bool {
        let mut all = Vec::new();
        every_element(&self.root, &mut all);
        all.iter().any(|e| e == element)
    }

    /// Whether the dividers are held still outside Layout Editing Mode (D-072).
    pub fn locked(&self) -> bool {
        self.locked
    }

    /// False when it already was so.
    pub fn set_locked(&mut self, on: bool) -> bool {
        if self.locked == on {
            return false;
        }
        self.locked = on;
        if self.to_text().len() > MAX_TEXT {
            self.locked = !on;
            return false;
        }
        true
    }

    /// Whether a drag of a tab or a manager row is refused (D-080).
    pub fn order_locked(&self) -> bool {
        self.order_locked
    }

    /// False when it already was so.
    pub fn set_order_locked(&mut self, on: bool) -> bool {
        if self.order_locked == on {
            return false;
        }
        self.order_locked = on;
        if self.to_text().len() > MAX_TEXT {
            self.order_locked = !on;
            return false;
        }
        true
    }

    /// Takes the options (hidden elements, the locks) of `from` onto this tree, keeping only the
    /// hidden elements it still holds: what an edit of the tree does with them.
    pub(crate) fn keep_options(&mut self, from: &Layout) {
        self.locked = from.locked;
        self.order_locked = from.order_locked;
        self.hidden = from.hidden.clone();
        self.refresh();
    }

    /// Drops hidden ids the tree no longer holds and prunes `shown` again.
    fn refresh(&mut self) {
        let mut all = Vec::new();
        every_element(&self.root, &mut all);
        self.hidden.retain(|h| all.contains(h));
        self.shown = if self.hidden.is_empty() {
            None
        } else {
            prune(&self.root, &self.hidden)
        };
        // Nothing would be left to draw (an edit took the last shown pane): everything shows.
        if self.shown.is_none() {
            self.hidden.clear();
        }
    }

    /// Makes tab `index` of the drawn stack at `path` (a path into [`root`](Self::root), as a
    /// solve gives it) the one showing. False when there is no such tab or it already shows.
    pub fn set_active_shown(&mut self, path: &[usize], index: usize) -> bool {
        if self.shown.is_none() {
            return self.set_active(path, index);
        }
        // The drawn active tab may stand for a hidden active one: choosing it changes nothing.
        let mut drawn = self.root();
        for &v in path {
            match drawn {
                Node::Split(s) => match s.children.get(v) {
                    Some(c) => drawn = c,
                    None => return false,
                },
                _ => return false,
            }
        }
        if matches!(drawn, Node::Tabs(t) if t.active == index) {
            return false;
        }
        let Some((full, Some(i))) = self.to_full(path, Some(index)) else {
            return false;
        };
        self.set_active(&full, i)
    }

    /// Puts the drawn divider after child `index` of the drawn split at `path` (as a solve gives
    /// them) so that child covers `size` of `avail`, as [`Split::set_boundary`]. Hidden children
    /// between the two neighbours keep their fractions.
    pub fn set_boundary_shown(
        &mut self,
        path: &[usize],
        index: usize,
        size: f32,
        avail: f32,
    ) -> bool {
        if self.shown.is_none() {
            return self
                .split_mut(path)
                .is_some_and(|s| s.set_boundary(index, size, avail));
        }
        let Some((full, _)) = self.to_full(path, None) else {
            return false;
        };
        let hidden = self.hidden.clone();
        let Some(split) = self.split_mut(&full) else {
            return false;
        };
        let kept: Vec<usize> = (0..split.children.len())
            .filter(|&i| prune(&split.children[i], &hidden).is_some())
            .collect();
        let (Some(&a), Some(&b)) = (kept.get(index), kept.get(index + 1)) else {
            return false;
        };
        if a >= split.sizes.len() || b >= split.sizes.len() {
            return false;
        }
        let at = |v: &[f32], i: usize| v.get(i).copied().unwrap_or(0.0);
        let mut part = Split {
            dir: split.dir,
            sizes: kept.iter().map(|&i| at(&split.sizes, i)).collect(),
            mins: kept.iter().map(|&i| at(&split.mins, i)).collect(),
            children: kept.iter().map(|_| Node::Slot(Slot::new(""))).collect(),
        };
        if !part.set_boundary(index, size, avail) {
            return false;
        }
        split.sizes[a] = part.sizes[index];
        split.sizes[b] = part.sizes[index + 1];
        self.refresh();
        true
    }

    /// A path into the drawn tree (and a tab index of the stack it ends at) as one into the whole
    /// tree.
    fn to_full(&self, path: &[usize], tab: Option<usize>) -> Option<(Vec<usize>, Option<usize>)> {
        let mut node = &self.root;
        let mut out = Vec::with_capacity(path.len());
        for &v in path {
            let Node::Split(s) = node else {
                return None;
            };
            let i = (0..s.children.len())
                .filter(|&i| prune(&s.children[i], &self.hidden).is_some())
                .nth(v)?;
            out.push(i);
            node = s.children.get(i)?;
        }
        let tab = match (tab, node) {
            (None, _) => None,
            (Some(v), Node::Tabs(t)) => Some(
                (0..t.children.len())
                    .filter(|&i| !self.hidden.contains(&t.children[i].element))
                    .nth(v)?,
            ),
            (Some(_), _) => return None,
        };
        Some((out, tab))
    }

    /// The layout mdplay draws until a saved one replaces it: album art on the left, the playlist
    /// under a now playing / spectrum / console tab stack on the right.
    pub fn default_layout() -> Layout {
        Layout::new(Node::Split(Split {
            dir: Dir::H,
            sizes: vec![0.25, 0.75],
            mins: vec![150.0, 240.0],
            children: vec![
                Node::Slot(Slot::new("album-art")),
                Node::Split(Split {
                    dir: Dir::V,
                    sizes: vec![0.7, 0.3],
                    mins: vec![200.0, 100.0],
                    children: vec![
                        Node::Slot(Slot::new("playlist")),
                        Node::Tabs(Tabs {
                            children: vec![
                                Slot::new("now-playing"),
                                Slot::new("spectrum"),
                                Slot::new("console"),
                            ],
                            active: 0,
                        }),
                    ],
                }),
            ],
        }))
    }

    /// Solves the tree into rectangles inside `area` (logical px). A negative width or height is
    /// taken as zero, so no solved rect is ever negative.
    pub fn solve(&self, area: Rect) -> Solved {
        let area = Rect::new(area.x, area.y, area.w.max(0.0), area.h.max(0.0));
        solve_node(self.root(), area, self.gap)
    }

    /// The rectangle the element `element` is drawn in, or None when the tree has no such slot
    /// (a tab stack counts only its active slot). This is how an element finds its own area.
    pub fn element_rect(&self, area: Rect, element: &str) -> Option<Rect> {
        self.solve(area).element(self.root(), element)
    }

    /// The split a path names, for a drag to write its new fractions into.
    pub fn split_mut(&mut self, path: &[usize]) -> Option<&mut Split> {
        split_mut(&mut self.root, path)
    }

    /// Makes tab `index` of the stack at `path` the one showing. False when there is no such tab
    /// or it was already showing, so a click on the active tab asks for nothing.
    pub fn set_active(&mut self, path: &[usize], index: usize) -> bool {
        let Some(Node::Tabs(t)) = node_mut(&mut self.root, path) else {
            return false;
        };
        if index >= t.children.len() || t.active == index {
            return false;
        }
        t.active = index;
        self.refresh();
        true
    }

    /// The text format, versioned (`FORMAT` and `VERSION` first).
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        if !self.locked && !self.order_locked && self.hidden.is_empty() {
            let _ = writeln!(&mut out, "({FORMAT} {VERSION}");
        } else {
            let _ = writeln!(&mut out, "({FORMAT} {VERSION_OPTIONS}");
            if self.locked {
                out.push_str("  (locked)\n");
            }
            if self.order_locked {
                out.push_str("  (order-locked)\n");
            }
            if !self.hidden.is_empty() {
                let _ = writeln!(&mut out, "  (hidden {})", self.hidden.join(" "));
            }
        }
        write_node(&self.root, 1, &mut out);
        out.push_str("\n)\n");
        out
    }

    /// Reads what `to_text` wrote. `None` for anything else: a different format or version, a
    /// malformed form, an id that is not a plain token, too deep or too many nodes.
    pub fn parse(text: &str) -> Option<Layout> {
        if text.len() > MAX_TEXT {
            return None;
        }
        let toks = tokenize(text);
        let mut p = Parser {
            toks: &toks,
            at: 0,
            nodes: 0,
            ids: Vec::new(),
        };
        p.open()?;
        if p.atom()? != FORMAT {
            return None;
        }
        let version = p.atom()?.parse::<u32>().ok()?;
        if version != VERSION && version != VERSION_OPTIONS {
            return None;
        }
        // Version 2 is version 1 with options before the tree: at least one, each once (D-070).
        let mut locked = false;
        let mut order_locked = false;
        let mut hidden: Vec<&str> = Vec::new();
        if version == VERSION_OPTIONS {
            let mut options = 0;
            while p.peek() == Some(Tok::Open) {
                match p.toks.get(p.at + 1) {
                    Some(Tok::Atom("locked")) if !locked => {
                        p.at += 2;
                        p.close()?;
                        locked = true;
                    }
                    Some(Tok::Atom("order-locked")) if !order_locked => {
                        p.at += 2;
                        p.close()?;
                        order_locked = true;
                    }
                    Some(Tok::Atom("hidden")) if hidden.is_empty() => {
                        p.at += 2;
                        while let Some(Tok::Atom(id)) = p.peek() {
                            p.at += 1;
                            if !valid_id(id) || hidden.contains(&id) || hidden.len() >= MAX_NODES {
                                return None;
                            }
                            hidden.push(id);
                        }
                        p.close()?;
                        if hidden.is_empty() {
                            return None;
                        }
                    }
                    Some(Tok::Atom("locked" | "order-locked" | "hidden")) => return None,
                    _ => break,
                }
                options += 1;
            }
            if options == 0 {
                return None;
            }
        }
        let root = p.node(1)?;
        p.close()?;
        if p.at != toks.len() {
            return None;
        }
        // A hidden id the tree does not hold is never written: such a text is not this format.
        if hidden.iter().any(|h| !p.ids.contains(h)) {
            return None;
        }
        let mut l = Layout::new(root);
        l.locked = locked;
        l.order_locked = order_locked;
        l.hidden = hidden.iter().map(|h| h.to_string()).collect();
        l.refresh();
        Some(l)
    }

    /// The saved layout if it was readable, else the one mdplay ships with.
    pub fn parse_or_default(text: &str) -> Layout {
        Layout::parse(text).unwrap_or_else(Layout::default_layout)
    }
}

/// Every element id under `node`, depth-first, a stack's slots in order.
fn every_element(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Slot(s) => out.push(s.element.clone()),
        Node::Tabs(t) => out.extend(t.children.iter().map(|s| s.element.clone())),
        Node::Split(sp) => sp.children.iter().for_each(|c| every_element(c, out)),
    }
}

/// `node` without the elements in `hidden`: a stack keeps its shown slots (its active one, or
/// the first shown when the active one is hidden), a split its children with anything left. A
/// split or stack keeps its kind even with one child left, so a path into this tree maps onto
/// the whole one child by child. `None` when nothing of the node is shown.
fn prune(node: &Node, hidden: &[String]) -> Option<Node> {
    match node {
        Node::Slot(s) => (!hidden.contains(&s.element)).then(|| node.clone()),
        Node::Tabs(t) => {
            let keep: Vec<usize> = (0..t.children.len())
                .filter(|&i| !hidden.contains(&t.children[i].element))
                .collect();
            if keep.is_empty() {
                return None;
            }
            let active = keep.iter().position(|&i| i == t.active).unwrap_or(0);
            Some(Node::Tabs(Tabs {
                children: keep.iter().map(|&i| t.children[i].clone()).collect(),
                active,
            }))
        }
        Node::Split(sp) => {
            let mut sizes = Vec::new();
            let mut mins = Vec::new();
            let mut children = Vec::new();
            for (i, c) in sp.children.iter().enumerate() {
                if let Some(c) = prune(c, hidden) {
                    sizes.push(sp.sizes.get(i).copied().unwrap_or(0.0));
                    mins.push(sp.mins.get(i).copied().unwrap_or(0.0));
                    children.push(c);
                }
            }
            if children.is_empty() {
                return None;
            }
            // Every shown fraction may be zero (a hand-written tree): they share alike then.
            if sizes.iter().sum::<f32>() <= 0.0 {
                sizes.iter_mut().for_each(|f| *f = 1.0);
            }
            Some(Node::Split(Split {
                dir: sp.dir,
                sizes,
                mins,
                children,
            }))
        }
    }
}

/// A layout file's text (D-070): at most `MAX_TEXT` bytes (no more is read), UTF-8, a byte order
/// mark dropped. `None` when it cannot be opened or read, is longer, or is not UTF-8.
pub fn read_file(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_TEXT as u64 + 4)
        .read_to_end(&mut bytes)
        .ok()?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    if bytes.len() > MAX_TEXT {
        return None;
    }
    String::from_utf8(bytes.to_vec()).ok()
}

fn node_mut<'a>(node: &'a mut Node, path: &[usize]) -> Option<&'a mut Node> {
    let Some((&i, rest)) = path.split_first() else {
        return Some(node);
    };
    match node {
        Node::Split(s) => node_mut(s.children.get_mut(i)?, rest),
        _ => None,
    }
}

fn split_mut<'a>(node: &'a mut Node, path: &[usize]) -> Option<&'a mut Split> {
    match node_mut(node, path)? {
        Node::Split(s) => Some(s),
        _ => None,
    }
}

// ---- solving ----

/// A node solved into its rectangle, with what painting and grabbing need.
#[derive(Clone, PartialEq, Debug)]
pub struct Solved {
    pub rect: Rect,
    pub kind: SolvedKind,
}

#[derive(Clone, PartialEq, Debug)]
pub enum SolvedKind {
    Slot,
    Tabs {
        strip: Rect,
        /// One rect per tab; they may run past the strip and are clipped when drawn.
        tabs: Vec<Rect>,
        content: Rect,
        active: usize,
    },
    Split {
        dir: Dir,
        /// One divider per boundary between two children.
        splitters: Vec<Rect>,
        children: Vec<Solved>,
    },
}

/// A solve's divider, and where in the tree it is.
#[derive(Clone, PartialEq, Debug)]
pub struct Splitter {
    /// Child indices from the root to the split that holds the divider.
    pub path: Vec<usize>,
    /// The boundary after child `index`.
    pub index: usize,
    pub dir: Dir,
    pub rect: Rect,
}

/// A tab under the pointer, and the stack it belongs to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TabHit {
    /// Child indices from the root to the tab stack.
    pub path: Vec<usize>,
    /// Which of that stack's tabs.
    pub index: usize,
}

impl Solved {
    /// The solved node at a path (an empty path is the root).
    pub fn find(&self, path: &[usize]) -> Option<&Solved> {
        match path.split_first() {
            None => Some(self),
            Some((&i, rest)) => match &self.kind {
                SolvedKind::Split { children, .. } => children.get(i)?.find(rest),
                _ => None,
            },
        }
    }

    /// Every divider in the tree, deepest first is not promised; the order is depth-first.
    pub fn splitters(&self) -> Vec<Splitter> {
        let mut out = Vec::new();
        self.collect_splitters(&mut Vec::new(), &mut out);
        out
    }

    fn collect_splitters(&self, path: &mut Vec<usize>, out: &mut Vec<Splitter>) {
        if let SolvedKind::Split {
            dir,
            splitters,
            children,
        } = &self.kind
        {
            for (i, rect) in splitters.iter().enumerate() {
                out.push(Splitter {
                    path: path.clone(),
                    index: i,
                    dir: *dir,
                    rect: *rect,
                });
            }
            for (i, child) in children.iter().enumerate() {
                path.push(i);
                child.collect_splitters(path, out);
                path.pop();
            }
        }
    }

    /// The divider whose grab band holds a point.
    pub fn splitter_at(&self, x: f32, y: f32) -> Option<Splitter> {
        self.splitters()
            .into_iter()
            .find(|s| s.dir.expand(s.rect, GRAB).contains(x, y))
    }

    /// The divider's rect at a path and boundary, if the layout still has one there.
    pub fn splitter(&self, path: &[usize], index: usize) -> Option<Rect> {
        match &self.find(path)?.kind {
            SolvedKind::Split { splitters, .. } => splitters.get(index).copied(),
            _ => None,
        }
    }

    /// The tab under a point, if any. A tab's rect is its own part of the stack's strip, so a
    /// point in the content below the strip is no tab.
    pub fn tab_at(&self, x: f32, y: f32) -> Option<TabHit> {
        self.tab_at_in(&mut Vec::new(), x, y)
    }

    fn tab_at_in(&self, path: &mut Vec<usize>, x: f32, y: f32) -> Option<TabHit> {
        match &self.kind {
            SolvedKind::Tabs { tabs, .. } => {
                tabs.iter()
                    .position(|r| r.contains(x, y))
                    .map(|index| TabHit {
                        path: path.clone(),
                        index,
                    })
            }
            SolvedKind::Split { children, .. } => {
                for (i, child) in children.iter().enumerate() {
                    path.push(i);
                    let hit = child.tab_at_in(path, x, y);
                    path.pop();
                    if hit.is_some() {
                        return hit;
                    }
                }
                None
            }
            SolvedKind::Slot => None,
        }
    }

    /// The rectangle the element `element` is drawn in within this solve, walking `tree` beside it.
    /// A tab stack counts only its active slot, whose area is the one under the strip.
    pub fn element(&self, tree: &Node, element: &str) -> Option<Rect> {
        match (tree, &self.kind) {
            (Node::Slot(slot), _) => (slot.element == element).then_some(self.rect),
            (
                Node::Tabs(t),
                SolvedKind::Tabs {
                    content, active, ..
                },
            ) => {
                let slot = t.children.get(*active)?;
                (slot.element == element).then_some(*content)
            }
            (Node::Split(sp), SolvedKind::Split { children, .. }) => sp
                .children
                .iter()
                .zip(children.iter())
                .find_map(|(child, solved)| solved.element(child, element)),
            _ => None,
        }
    }
}

fn solve_node(node: &Node, area: Rect, gap: f32) -> Solved {
    match node {
        Node::Slot(_) => Solved {
            rect: area,
            kind: SolvedKind::Slot,
        },
        Node::Tabs(t) => {
            let strip_h = TAB_H.clamp(0.0, area.h.max(0.0));
            let strip = Rect::new(area.x, area.y, area.w, strip_h);
            let content = Rect::new(
                area.x,
                area.y + strip_h,
                area.w,
                (area.h - strip_h).max(0.0),
            );
            let n = t.children.len();
            let w = if n == 0 {
                0.0
            } else {
                (area.w / n as f32).min(TAB_W)
            };
            let tabs = (0..n)
                .map(|i| Rect::new(area.x + i as f32 * w, strip.y, w, strip_h))
                .collect();
            let active = t.active.min(n.saturating_sub(1));
            Solved {
                rect: area,
                kind: SolvedKind::Tabs {
                    strip,
                    tabs,
                    content,
                    active,
                },
            }
        }
        Node::Split(s) => {
            let n = s.children.len();
            let gaps = gap * n.saturating_sub(1) as f32;
            let avail = (s.dir.len(area) - gaps).max(0.0);
            let fracs: Vec<f32> = (0..n)
                .map(|i| s.sizes.get(i).copied().unwrap_or(0.0))
                .collect();
            let mins: Vec<f32> = (0..n)
                .map(|i| s.mins.get(i).copied().unwrap_or(0.0))
                .collect();
            let sizes = solve_sizes(avail, &fracs, &mins);
            let mut at = s.dir.start(area);
            let mut children = Vec::with_capacity(n);
            let mut splitters = Vec::new();
            for (i, child) in s.children.iter().enumerate() {
                let len = sizes.get(i).copied().unwrap_or(0.0);
                children.push(solve_node(child, s.dir.child(area, at, len), gap));
                at += len;
                if i + 1 < n {
                    splitters.push(s.dir.divider(area, at, gap));
                    at += gap;
                }
            }
            Solved {
                rect: area,
                kind: SolvedKind::Split {
                    dir: s.dir,
                    splitters,
                    children,
                },
            }
        }
    }
}

/// Each child's extent along the split axis: its fraction of `total`, at least its minimum. When
/// the minimums alone do not fit, they are scaled down together so the children still fill the
/// area instead of overflowing it.
fn solve_sizes(total: f32, fracs: &[f32], mins: &[f32]) -> Vec<f32> {
    let n = fracs.len();
    if n == 0 {
        return Vec::new();
    }
    let total = if total.is_finite() {
        total.max(0.0)
    } else {
        0.0
    };
    let mins: Vec<f32> = mins
        .iter()
        .map(|m| if m.is_finite() { m.max(0.0) } else { 0.0 })
        .collect();
    let min_sum: f32 = mins.iter().sum();
    if min_sum >= total {
        if min_sum <= 0.0 {
            return vec![total / n as f32; n];
        }
        return mins.iter().map(|m| m / min_sum * total).collect();
    }
    let sum: f32 = fracs.iter().filter(|f| f.is_finite()).sum();
    let mut out = Vec::with_capacity(n);
    let mut left = total;
    for i in 0..n {
        let rest: f32 = mins[i + 1..].iter().sum();
        let cap = (left - rest).max(mins[i]);
        let want = if sum > 0.0 {
            total * fracs[i].max(0.0) / sum
        } else {
            total / n as f32
        };
        let size = want.clamp(mins[i], cap);
        out.push(size);
        left -= size;
    }
    out
}

// ---- the text format ----

fn write_node(node: &Node, depth: usize, out: &mut String) {
    let pad: String = "  ".repeat(depth);
    out.push_str(&pad);
    match node {
        Node::Slot(s) => write_slot(s, out),
        Node::Tabs(t) => {
            let _ = write!(out, "(tabs {}", t.active);
            for child in &t.children {
                out.push('\n');
                out.push_str(&"  ".repeat(depth + 1));
                write_slot(child, out);
            }
            out.push(')');
        }
        Node::Split(s) => {
            out.push_str("(split ");
            out.push(match s.dir {
                Dir::H => 'h',
                Dir::V => 'v',
            });
            for i in 0..s.children.len() {
                let frac = s.sizes.get(i).copied().unwrap_or(0.0);
                let min = s.mins.get(i).copied().unwrap_or(0.0);
                let _ = write!(out, " {frac} {min}");
            }
            for child in &s.children {
                out.push('\n');
                write_node(child, depth + 1, out);
            }
            out.push(')');
        }
    }
}

fn write_slot(s: &Slot, out: &mut String) {
    let _ = write!(out, "(slot {})", s.element);
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tok<'a> {
    Open,
    Close,
    Atom(&'a str),
}

fn tokenize(s: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices() {
        match c {
            '(' | ')' => {
                if let Some(b) = start.take() {
                    out.push(Tok::Atom(&s[b..i]));
                }
                out.push(if c == '(' { Tok::Open } else { Tok::Close });
            }
            c if c.is_whitespace() => {
                if let Some(b) = start.take() {
                    out.push(Tok::Atom(&s[b..i]));
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(i);
                }
            }
        }
    }
    if let Some(b) = start {
        out.push(Tok::Atom(&s[b..]));
    }
    out
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

struct Parser<'t, 'a> {
    toks: &'t [Tok<'a>],
    at: usize,
    nodes: usize,
    /// Every element id read so far, so a second one for the same element is refused.
    ids: Vec<&'a str>,
}

impl<'t, 'a> Parser<'t, 'a> {
    fn peek(&self) -> Option<Tok<'a>> {
        self.toks.get(self.at).copied()
    }

    fn next(&mut self) -> Option<Tok<'a>> {
        let t = *self.toks.get(self.at)?;
        self.at += 1;
        Some(t)
    }

    fn open(&mut self) -> Option<()> {
        (self.next()? == Tok::Open).then_some(())
    }

    fn close(&mut self) -> Option<()> {
        (self.next()? == Tok::Close).then_some(())
    }

    fn atom(&mut self) -> Option<&'a str> {
        match self.next()? {
            Tok::Atom(s) => Some(s),
            _ => None,
        }
    }

    /// `(slot id)`, `(tabs active (slot id)...)` or `(split h|v frac min ... child...)`.
    /// Malformed text is refused rather than guessed at: a negative or non-finite number, a
    /// fraction sum of zero, fewer children than sizes, and a repeated element id all return None.
    /// A repeated id matters because there is one of each element: a tree naming `playlist` twice
    /// would draw two playlists reading one set of rows.
    fn node(&mut self, depth: usize) -> Option<Node> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return None;
        }
        self.open()?;
        let node = match self.atom()? {
            "slot" => {
                let id = self.atom()?;
                // One element, one place: a tree that names the same element twice would draw it
                // twice, and there is one of each. The second one makes the tree unreadable.
                if !valid_id(id) || self.ids.contains(&id) {
                    return None;
                }
                self.ids.push(id);
                self.close()?;
                Node::Slot(Slot::new(id))
            }
            "tabs" => {
                let active = self.atom()?.parse::<usize>().ok()?;
                let mut children = Vec::new();
                while self.peek() == Some(Tok::Open) {
                    match self.node(depth + 1)? {
                        Node::Slot(s) => children.push(s),
                        _ => return None,
                    }
                }
                self.close()?;
                if children.is_empty() || active >= children.len() {
                    return None;
                }
                Node::Tabs(Tabs { children, active })
            }
            "split" => {
                let dir = match self.atom()? {
                    "h" => Dir::H,
                    "v" => Dir::V,
                    _ => return None,
                };
                let mut sizes = Vec::new();
                let mut mins = Vec::new();
                loop {
                    match self.peek() {
                        Some(Tok::Atom(a)) => {
                            self.at += 1;
                            let frac = a.parse::<f32>().ok()?;
                            let min = self.atom()?.parse::<f32>().ok()?;
                            if !frac.is_finite() || frac < 0.0 || !min.is_finite() || min < 0.0 {
                                return None;
                            }
                            sizes.push(frac);
                            mins.push(min);
                        }
                        Some(Tok::Open) => break,
                        _ => return None,
                    }
                }
                let mut children = Vec::new();
                while self.peek() == Some(Tok::Open) {
                    children.push(self.node(depth + 1)?);
                }
                self.close()?;
                let sum: f32 = sizes.iter().sum();
                if children.is_empty()
                    || children.len() != sizes.len()
                    || !sum.is_finite()
                    || sum <= 0.0
                {
                    return None;
                }
                Node::Split(Split {
                    dir,
                    sizes,
                    mins,
                    children,
                })
            }
            _ => return None,
        };
        Some(node)
    }
}

#[cfg(test)]
mod hide_tests;
#[cfg(test)]
mod tests;
