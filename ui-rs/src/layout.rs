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
/// D-070); a tree without one is still written as `VERSION`, byte for byte as before.
pub const VERSION_OPTIONS: u32 = 2;
/// The version a tree is written in when it needs what versions 1 and 2 cannot say: a tab
/// holding more than one element (a split inside a tab), a tab's own name, or an element's
/// settings (D-100 to D-103). Anything else is still written as 1 or 2, byte for byte as before.
pub const VERSION_TABS: u32 = 3;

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
/// The longest a layout file may be (D-102): a file carries its elements' settings, which the
/// stored text does not, so it may be longer than `MAX_TEXT`.
pub const MAX_FILE: usize = 1024 * 1024;
/// The most bytes one element's settings may take in a file (D-102).
pub const MAX_SETTING: usize = 64 * 1024;
/// The most tokens a text may have: what `MAX_NODES` nodes take (a node is at most six of its
/// own: a stack's or split's open, name, number and close, a named tab's four, a split child's
/// two numbers), the options (`hidden` naming each element, a `settings` line of four for each),
/// and room to spare. Tokenizing stops past it, so a long hostile text (1 MiB of `(`) is never
/// turned into millions of tokens before the limits apply (D-102).
const MAX_TOKENS: usize = 32 * MAX_NODES;
/// The most characters a tab's own name may have (D-103).
pub const MAX_TAB_NAME: usize = 64;

/// Elements' settings as a layout file carries them (D-102): each element's id and its bytes.
pub type Settings = Vec<(String, Vec<u8>)>;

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
            "listenbrainz" => "ListenBrainz",
            "lyrics" => "Artwork and lyrics",
            "console" => "Console",
            "properties" => "Properties",
            "playlists" => "Playlists",
            other if edit::instance_of(other).0 == edit::EMPTY => "Empty",
            other => other,
        }
    }
}

/// One tab of a stack: what it shows (one element, or a whole sub-layout, D-100) and the name the
/// owner gave it (D-103), `None` for mdplay's own (its element's name).
#[derive(Clone, PartialEq, Debug)]
pub struct Tab {
    pub name: Option<String>,
    pub node: Node,
}

impl Tab {
    /// A tab showing one element, with mdplay's name.
    pub fn slot(element: impl Into<String>) -> Tab {
        Tab {
            name: None,
            node: Node::Slot(Slot::new(element)),
        }
    }

    /// The element the tab shows when it shows one; `None` for a sub-layout.
    pub fn element(&self) -> Option<&str> {
        match &self.node {
            Node::Slot(s) => Some(&s.element),
            _ => None,
        }
    }

    /// The tab's slot when it shows one element.
    pub fn as_slot(&self) -> Option<&Slot> {
        match &self.node {
            Node::Slot(s) => Some(s),
            _ => None,
        }
    }

    /// The first element of what the tab shows, depth first: what names a sub-layout's tab.
    pub fn first_element(&self) -> Option<&str> {
        first_element(&self.node)
    }
}

/// A stack of tabs with one showing. A tab holds an element or a whole sub-layout (D-100).
#[derive(Clone, PartialEq, Debug)]
pub struct Tabs {
    pub children: Vec<Tab>,
    pub active: usize,
}

impl Tabs {
    /// A stack of one element per tab, each with mdplay's name.
    pub fn of(slots: Vec<Slot>, active: usize) -> Tabs {
        Tabs {
            children: slots
                .into_iter()
                .map(|s| Tab {
                    name: None,
                    node: Node::Slot(s),
                })
                .collect(),
            active,
        }
    }
}

/// The first element under `node`, depth first.
pub fn first_element(node: &Node) -> Option<&str> {
    match node {
        Node::Slot(s) => Some(&s.element),
        Node::Tabs(t) => t.children.iter().find_map(|c| first_element(&c.node)),
        Node::Split(sp) => sp.children.iter().find_map(first_element),
    }
}

/// The node at `path` from `root`: a step into a split is a child, a step into a stack a tab.
pub fn node_at<'a>(root: &'a Node, path: &[usize]) -> Option<&'a Node> {
    match path.split_first() {
        None => Some(root),
        Some((&i, rest)) => match root {
            Node::Split(s) => node_at(s.children.get(i)?, rest),
            Node::Tabs(t) => node_at(&t.children.get(i)?.node, rest),
            Node::Slot(_) => None,
        },
    }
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
    /// Whether the window's backdrop shows through a hosted element, where the owner chose (D-268);
    /// today only "off" is written, "on" being the default (D-269). Only ids the tree holds.
    backdrop: Vec<(String, bool)>,
    /// The dividers do not move outside Layout Editing Mode (D-072).
    locked: bool,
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
            backdrop: Vec::new(),
            locked: false,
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

    /// The owner's choice of whether the backdrop shows through `element` (D-268); `None` for its
    /// default.
    pub fn backdrop_of(&self, element: &str) -> Option<bool> {
        self.backdrop
            .iter()
            .find(|(e, _)| e == element)
            .map(|(_, on)| *on)
    }

    /// Sets that choice, `None` for the default again. False when nothing changed.
    pub fn set_backdrop(&mut self, element: &str, on: Option<bool>) -> bool {
        if on == self.backdrop_of(element) || !self.holds(element) {
            return false;
        }
        let before = self.backdrop.clone();
        self.backdrop.retain(|(e, _)| e != element);
        if let Some(on) = on {
            self.backdrop.push((element.to_string(), on));
        }
        self.refresh();
        if self.to_text().len() > MAX_TEXT {
            self.backdrop = before;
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

    /// Takes the options (hidden elements, the backdrop's choices, the lock) of `from` onto this
    /// tree, keeping only those of elements it still holds: what an edit of the tree does with them.
    pub(crate) fn keep_options(&mut self, from: &Layout) {
        self.locked = from.locked;
        self.hidden = from.hidden.clone();
        self.backdrop = from.backdrop.clone();
        self.refresh();
    }

    /// Drops the options of ids the tree no longer holds and prunes `shown` again.
    fn refresh(&mut self) {
        let mut all = Vec::new();
        every_element(&self.root, &mut all);
        self.hidden.retain(|h| all.contains(h));
        self.backdrop.retain(|(e, _)| all.contains(e));
        // In the tree's order: the same choices are the same text, whichever was made first.
        self.backdrop
            .sort_by_key(|(e, _)| all.iter().position(|a| a == e));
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
        let Some(drawn) = node_at(self.root(), path) else {
            return false;
        };
        if matches!(drawn, Node::Tabs(t) if t.active == index) {
            return false;
        }
        let Some((full, Some(i))) = self.to_full(path, Some(index)) else {
            return false;
        };
        self.set_active(&full, i)
    }

    /// A tab as a solve of the drawn tree names it, in the whole tree (D-071's hidden panes are
    /// not counted in a hit): its stack's path and its index.
    pub fn tab_full(&self, hit: &TabHit) -> Option<(Vec<usize>, usize)> {
        match self.to_full(&hit.path, Some(hit.index))? {
            (path, Some(i)) => Some((path, i)),
            _ => None,
        }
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
        // The `v`th child of a split, or tab of a stack, that has anything shown.
        let shown_nth = |node: &Node, v: usize| -> Option<usize> {
            match node {
                Node::Split(s) => (0..s.children.len())
                    .filter(|&i| prune(&s.children[i], &self.hidden).is_some())
                    .nth(v),
                Node::Tabs(t) => (0..t.children.len())
                    .filter(|&i| prune(&t.children[i].node, &self.hidden).is_some())
                    .nth(v),
                Node::Slot(_) => None,
            }
        };
        for &v in path {
            let i = shown_nth(node, v)?;
            out.push(i);
            node = node_at(node, &[i])?;
        }
        let tab = match (tab, node) {
            (None, _) => None,
            (Some(v), Node::Tabs(_)) => Some(shown_nth(node, v)?),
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
                        Node::Tabs(Tabs::of(
                            vec![
                                Slot::new("now-playing"),
                                Slot::new("spectrum"),
                                Slot::new("console"),
                            ],
                            0,
                        )),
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

    /// The text format, versioned (`FORMAT` and `VERSION` first): the lowest version that says
    /// what the tree holds.
    pub fn to_text(&self) -> String {
        self.text_with(&[])
    }

    /// A layout file's text (D-102): the tree as `to_text` writes it, with each element's
    /// settings in `settings` that the tree holds and that fit (at most `MAX_SETTING` bytes each,
    /// the whole under `MAX_FILE`; one that does not fit is left out, and that element starts
    /// from what it saved itself).
    pub fn to_file_text(&self, settings: &[(String, Vec<u8>)]) -> String {
        let mut all = Vec::new();
        every_element(&self.root, &mut all);
        let mut keep: Vec<(String, Vec<u8>)> = Vec::new();
        let mut room = MAX_FILE.saturating_sub(self.text_with(&[]).len() + 64);
        for (id, bytes) in settings {
            let cost = id.len() + 2 * bytes.len() + 32;
            if all.contains(id)
                && bytes.len() <= MAX_SETTING
                && cost <= room
                && !keep.iter().any(|(k, _)| k == id)
            {
                room -= cost;
                keep.push((id.clone(), bytes.clone()));
            }
        }
        self.text_with(&keep)
    }

    /// Whether the tree needs version 3 to be written (D-100, D-103): a tab holding a
    /// sub-layout, or a tab with a name of its own.
    fn needs_tabs_version(&self) -> bool {
        fn walk(n: &Node) -> bool {
            match n {
                Node::Slot(_) => false,
                Node::Tabs(t) => t
                    .children
                    .iter()
                    .any(|c| c.name.is_some() || !matches!(c.node, Node::Slot(_)) || walk(&c.node)),
                Node::Split(sp) => sp.children.iter().any(walk),
            }
        }
        walk(&self.root)
    }

    fn text_with(&self, settings: &[(String, Vec<u8>)]) -> String {
        let mut out = String::new();
        let options = self.locked || !self.hidden.is_empty() || !self.backdrop.is_empty();
        let version = if self.needs_tabs_version() || !settings.is_empty() {
            VERSION_TABS
        } else if options {
            VERSION_OPTIONS
        } else {
            VERSION
        };
        let _ = writeln!(&mut out, "({FORMAT} {version}");
        if self.locked {
            out.push_str("  (locked)\n");
        }
        if !self.hidden.is_empty() {
            let _ = writeln!(&mut out, "  (hidden {})", self.hidden.join(" "));
        }
        if !self.backdrop.is_empty() {
            out.push_str("  (backdrop");
            for (id, on) in &self.backdrop {
                let _ = write!(&mut out, " {id} {}", if *on { "on" } else { "off" });
            }
            out.push_str(")\n");
        }
        for (id, bytes) in settings {
            let _ = write!(&mut out, "  (settings {id}");
            if !bytes.is_empty() {
                out.push(' ');
                for b in bytes {
                    let _ = write!(&mut out, "{b:02x}");
                }
            }
            out.push_str(")\n");
        }
        write_node(&self.root, 1, &mut out);
        out.push_str("\n)\n");
        out
    }

    /// Reads what `to_text` wrote. `None` for anything else: a different format or version, a
    /// malformed form, an id that is not a plain token, too deep or too many nodes. Settings a
    /// file carries are read and left out (`parse_file` keeps them).
    pub fn parse(text: &str) -> Option<Layout> {
        if text.len() > MAX_TEXT {
            return None;
        }
        Layout::parse_any(text).map(|(l, _)| l)
    }

    /// Reads a layout file (D-102): what `to_file_text` wrote, up to `MAX_FILE` bytes, and the
    /// settings it carries for its elements, in the file's order.
    pub fn parse_file(text: &str) -> Option<(Layout, Settings)> {
        if text.len() > MAX_FILE {
            return None;
        }
        Layout::parse_any(text)
    }

    fn parse_any(text: &str) -> Option<(Layout, Settings)> {
        let toks = tokenize(text, MAX_TOKENS)?;
        let mut p = Parser {
            toks: &toks,
            at: 0,
            nodes: 0,
            ids: Vec::new(),
            tabs: false,
        };
        p.open()?;
        if p.atom()? != FORMAT {
            return None;
        }
        let version = p.atom()?.parse::<u32>().ok()?;
        if version != VERSION && version != VERSION_OPTIONS && version != VERSION_TABS {
            return None;
        }
        p.tabs = version == VERSION_TABS;
        // Version 2 is version 1 with options before the tree: at least one, each once (D-070).
        // Version 3 may have options or none, and settings among them (D-102).
        // An option this version does not know, `(name ...)` with a name that is no node's, is
        // passed over whole and not written back (D-080): a newer build's option does not make
        // the layout, and every saved layout with it, unreadable here.
        let mut locked = false;
        let mut hidden: Vec<&str> = Vec::new();
        let mut backdrop: Vec<(&str, bool)> = Vec::new();
        let mut settings: Vec<(&str, Vec<u8>)> = Vec::new();
        let mut setting_bytes = 0usize;
        if version != VERSION {
            let mut options = 0;
            while p.peek() == Some(Tok::Open) {
                match p.toks.get(p.at + 1) {
                    Some(Tok::Atom("settings")) if p.tabs => {
                        p.at += 2;
                        let id = p.atom()?;
                        if !valid_id(id)
                            || settings.iter().any(|(k, _)| *k == id)
                            || settings.len() >= MAX_NODES
                        {
                            return None;
                        }
                        let bytes = match p.peek()? {
                            Tok::Atom(h) => {
                                p.at += 1;
                                unhex(h)?
                            }
                            _ => Vec::new(),
                        };
                        setting_bytes += bytes.len();
                        if bytes.len() > MAX_SETTING || setting_bytes > MAX_FILE {
                            return None;
                        }
                        p.close()?;
                        settings.push((id, bytes));
                    }
                    Some(Tok::Atom("locked")) if !locked => {
                        p.at += 2;
                        p.close()?;
                        locked = true;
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
                    Some(Tok::Atom("backdrop")) if backdrop.is_empty() => {
                        p.at += 2;
                        while let Some(Tok::Atom(id)) = p.peek() {
                            p.at += 1;
                            let on = match p.atom()? {
                                "on" => true,
                                "off" => false,
                                _ => return None,
                            };
                            if !valid_id(id)
                                || backdrop.iter().any(|(k, _)| *k == id)
                                || backdrop.len() >= MAX_NODES
                            {
                                return None;
                            }
                            backdrop.push((id, on));
                        }
                        p.close()?;
                        if backdrop.is_empty() {
                            return None;
                        }
                    }
                    Some(Tok::Atom("locked" | "hidden" | "backdrop" | "settings")) => return None,
                    Some(Tok::Atom("slot" | "tabs" | "split")) => break,
                    Some(Tok::Atom(name)) if valid_id(name) => {
                        p.at += 2;
                        p.skip_rest()?;
                    }
                    _ => return None,
                }
                options += 1;
            }
            if options == 0 && version == VERSION_OPTIONS {
                return None;
            }
        }
        let root = p.node(1)?;
        p.close()?;
        if p.at != toks.len() {
            return None;
        }
        // A hidden id, or one with settings, that the tree does not hold is never written: such a
        // text is not this format.
        if hidden.iter().any(|h| !p.ids.contains(h))
            || backdrop.iter().any(|(k, _)| !p.ids.contains(k))
            || settings.iter().any(|(k, _)| !p.ids.contains(k))
        {
            return None;
        }
        let mut l = Layout::new(root);
        l.locked = locked;
        l.hidden = hidden.iter().map(|h| h.to_string()).collect();
        l.backdrop = backdrop
            .iter()
            .map(|(e, on)| (e.to_string(), *on))
            .collect();
        l.refresh();
        Some((
            l,
            settings
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        ))
    }

    /// The saved layout if it was readable, else the one mdplay ships with.
    pub fn parse_or_default(text: &str) -> Layout {
        Layout::parse(text).unwrap_or_else(Layout::default_layout)
    }
}

/// Every element id under `node`, depth-first, a stack's slots in order.
pub(crate) fn every_element(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Slot(s) => out.push(s.element.clone()),
        Node::Tabs(t) => t.children.iter().for_each(|c| every_element(&c.node, out)),
        Node::Split(sp) => sp.children.iter().for_each(|c| every_element(c, out)),
    }
}

/// `node` without the elements in `hidden`: a stack keeps its tabs with anything shown (its active
/// one, or the first shown when the active one is hidden), a split its children with anything
/// left. A
/// split or stack keeps its kind even with one child left, so a path into this tree maps onto
/// the whole one child by child. `None` when nothing of the node is shown.
fn prune(node: &Node, hidden: &[String]) -> Option<Node> {
    match node {
        Node::Slot(s) => (!hidden.contains(&s.element)).then(|| node.clone()),
        Node::Tabs(t) => {
            let mut keep = Vec::new();
            let mut children = Vec::new();
            for (i, c) in t.children.iter().enumerate() {
                if let Some(node) = prune(&c.node, hidden) {
                    keep.push(i);
                    children.push(Tab {
                        name: c.name.clone(),
                        node,
                    });
                }
            }
            if keep.is_empty() {
                return None;
            }
            let active = keep.iter().position(|&i| i == t.active).unwrap_or(0);
            Some(Node::Tabs(Tabs { children, active }))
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

/// A layout file's text (D-070): at most `MAX_FILE` bytes (no more is read; D-102, a file carries
/// its elements' settings), UTF-8, a byte order mark dropped. `None` when it cannot be opened or
/// read, is longer, or is not UTF-8.
pub fn read_file(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FILE as u64 + 4)
        .read_to_end(&mut bytes)
        .ok()?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    if bytes.len() > MAX_FILE {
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
        Node::Tabs(t) => node_mut(&mut t.children.get_mut(i)?.node, rest),
        Node::Slot(_) => None,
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
        /// The active tab's own node solved in `content` (D-100): a path through the stack goes
        /// on into it by the active index.
        inner: Box<Solved>,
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
                // Only the active tab is solved: a path names it by its index.
                SolvedKind::Tabs { active, inner, .. } if i == *active => inner.find(rest),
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
        if let SolvedKind::Tabs { active, inner, .. } = &self.kind {
            path.push(*active);
            inner.collect_splitters(path, out);
            path.pop();
        }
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
            SolvedKind::Tabs {
                tabs,
                active,
                inner,
                ..
            } => {
                if let Some(index) = tabs.iter().position(|r| r.contains(x, y)) {
                    return Some(TabHit {
                        path: path.clone(),
                        index,
                    });
                }
                // A stack inside the active tab's sub-layout.
                path.push(*active);
                let hit = inner.tab_at_in(path, x, y);
                path.pop();
                hit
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
            (Node::Tabs(t), SolvedKind::Tabs { active, inner, .. }) => {
                inner.element(&t.children.get(*active)?.node, element)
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
            let inner = match t.children.get(active) {
                Some(c) => solve_node(&c.node, content, gap),
                None => Solved {
                    rect: content,
                    kind: SolvedKind::Slot,
                },
            };
            Solved {
                rect: area,
                kind: SolvedKind::Tabs {
                    strip,
                    tabs,
                    content,
                    active,
                    inner: Box::new(inner),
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
                match &child.name {
                    // A named tab (D-103): `(tab "name" node)`, its node one level in.
                    Some(name) => {
                        out.push_str(&"  ".repeat(depth + 1));
                        out.push_str("(tab ");
                        write_string(name, out);
                        out.push('\n');
                        write_node(&child.node, depth + 2, out);
                        out.push(')');
                    }
                    None => write_node(&child.node, depth + 1, out),
                }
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

/// A string in double quotes, `"` and `\` escaped with a backslash (D-103).
fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
}

/// Bytes from lowercase or uppercase hex, two digits a byte; `None` for anything else.
fn unhex(h: &str) -> Option<Vec<u8>> {
    let b = h.as_bytes();
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    b.chunks(2)
        .map(|p| Some(digit(*p.first()?)? << 4 | digit(*p.get(1)?)?))
        .collect()
}

/// A tab's name as it may be kept (D-103): trimmed, 1 to `MAX_TAB_NAME` characters, no control
/// characters. `None` for anything else.
pub fn clean_tab_name(name: &str) -> Option<String> {
    let t = name.trim();
    (!t.is_empty() && t.chars().count() <= MAX_TAB_NAME && !t.chars().any(char::is_control))
        .then(|| t.to_string())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tok<'a> {
    Open,
    Close,
    Atom(&'a str),
    /// A quoted string, as it is between the quotes (escapes still in).
    Str(&'a str),
}

/// The text's tokens; `None` for a string left open, or more than `max` tokens.
fn tokenize(s: &str, max: usize) -> Option<Vec<Tok<'_>>> {
    let mut out = Vec::new();
    let mut start = None;
    // The byte a string opened at, and whether the last character was its escape.
    let mut string: Option<(usize, bool)> = None;
    for (i, c) in s.char_indices() {
        if out.len() > max {
            return None;
        }
        if let Some((b, escaped)) = string {
            match c {
                _ if escaped => string = Some((b, false)),
                '\\' => string = Some((b, true)),
                '"' => {
                    out.push(Tok::Str(&s[b + 1..i]));
                    string = None;
                }
                _ => {}
            }
            continue;
        }
        match c {
            '"' => {
                if let Some(b) = start.take() {
                    out.push(Tok::Atom(&s[b..i]));
                }
                string = Some((i, false));
            }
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
    if string.is_some() {
        return None;
    }
    if let Some(b) = start {
        out.push(Tok::Atom(&s[b..]));
    }
    (out.len() <= max).then_some(out)
}

/// A string's text with its escapes taken out.
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut escaped = false;
    for c in raw.chars() {
        if !escaped && c == '\\' {
            escaped = true;
            continue;
        }
        escaped = false;
        out.push(c);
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
    /// Version 3: a tab may hold any node and have a name (D-100, D-103).
    tabs: bool,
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

    /// Passes over the rest of a form whose `(` and name were read, its own forms included, to
    /// its `)`; at most `MAX_DEPTH` deep.
    fn skip_rest(&mut self) -> Option<()> {
        let mut depth = 1usize;
        while depth > 0 {
            match self.next()? {
                Tok::Open => {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return None;
                    }
                }
                Tok::Close => depth -= 1,
                Tok::Atom(_) | Tok::Str(_) => {}
            }
        }
        Some(())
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
                    // `(tab "name" node)`: a tab with its own name (version 3).
                    if self.toks.get(self.at + 1) == Some(&Tok::Atom("tab")) {
                        if !self.tabs {
                            return None;
                        }
                        self.nodes += 1;
                        if self.nodes > MAX_NODES || depth + 1 > MAX_DEPTH {
                            return None;
                        }
                        self.at += 2;
                        let Tok::Str(raw) = self.next()? else {
                            return None;
                        };
                        let raw = unescape(raw);
                        // Only a name as `clean_tab_name` keeps it is ever written.
                        let name = clean_tab_name(&raw).filter(|n| *n == raw)?;
                        let node = self.node(depth + 2)?;
                        self.close()?;
                        children.push(Tab {
                            name: Some(name),
                            node,
                        });
                        continue;
                    }
                    let node = self.node(depth + 1)?;
                    // A sub-layout in a tab is version 3's (D-100).
                    if !self.tabs && !matches!(node, Node::Slot(_)) {
                        return None;
                    }
                    children.push(Tab { name: None, node });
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
mod tabs_tests;
#[cfg(test)]
mod tests;
