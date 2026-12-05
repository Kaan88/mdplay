//! foobar2000's own UI elements hosted in the layout (D-039): a slot named `dui.<guid>` shows that
//! Default UI element as a child window of mdplay's. mdplay owns where it goes and when it is
//! shown; the shim owns the instance, the callback it talks to and the configuration it saves.
//!
//! After each frame `App::dui_sync` turns the solved layout into what should exist (`wants`):
//! slots that left the layout are destroyed, new ones are made, and each live one is put at its
//! pane's place, shown when its pane is (a stack's active tab, outside Layout Editing Mode and the
//! Look dialog), with mdplay's own popups that overlap it cut out of it. The host is told only what
//! changed, so a frame that moves nothing costs no call.

use crate::host::{self, DuiElement, DuiMade, PxRect};
use crate::layout::{Node, Solved, SolvedKind, Tab, edit::instance_of};
use mdshared_ui::gfx::{Rect, Rgb};

/// What a hosted slot's id starts with; the rest is the element's GUID text.
pub const PREFIX: &str = "dui.";

/// The slot id that hosts element `guid`.
pub fn slot_id(guid: &str) -> String {
    format!("{PREFIX}{guid}")
}

/// The GUID text of a hosted slot's id; `None` for any other id, or a GUID that does not read.
/// `dui.<guid>.N` is instance N of the element (D-101); its GUID is the same.
pub fn guid_of(element: &str) -> Option<&str> {
    hosted(element).map(|(g, _)| g)
}

/// A hosted slot's GUID text and instance (1 for `dui.<guid>`, D-101).
pub fn hosted(element: &str) -> Option<(&str, u32)> {
    let (base, n) = instance_of(element);
    base.strip_prefix(PREFIX)
        .filter(|g| host::is_guid_text(g))
        .map(|g| (g, n))
}

/// A hosted slot the layout shows: where its pane is (logical px) and whether it is the pane
/// showing (a stack's other tabs are kept, hidden).
#[derive(Clone, PartialEq, Debug)]
pub struct Want {
    pub element: String,
    pub rect: Rect,
    pub shown: bool,
}

/// Whether the tree has a hosted slot anywhere, without solving it.
pub fn has_slot(node: &Node) -> bool {
    match node {
        Node::Slot(slot) => guid_of(&slot.element).is_some(),
        Node::Tabs(t) => t.children.iter().any(|c| has_slot(&c.node)),
        Node::Split(sp) => sp.children.iter().any(has_slot),
    }
}

/// Every hosted slot under `node`, kept and not shown, at `rect` (a tab behind another).
fn kept(node: &Node, rect: Rect, out: &mut Vec<Want>) {
    match node {
        Node::Slot(slot) => {
            if guid_of(&slot.element).is_some() {
                out.push(Want {
                    element: slot.element.clone(),
                    rect,
                    shown: false,
                });
            }
        }
        Node::Tabs(t) => t.children.iter().for_each(|c| kept(&c.node, rect, out)),
        Node::Split(sp) => sp.children.iter().for_each(|c| kept(c, rect, out)),
    }
}

/// Every hosted slot of the solved tree, depth first.
pub fn wants(node: &Node, s: &Solved, out: &mut Vec<Want>) {
    match (node, &s.kind) {
        (Node::Slot(slot), SolvedKind::Slot) => {
            if guid_of(&slot.element).is_some() {
                out.push(Want {
                    element: slot.element.clone(),
                    rect: s.rect,
                    shown: true,
                });
            }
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
            for (i, c) in t.children.iter().enumerate() {
                if i == *active {
                    // A sub-layout in the tab places each of its elements (D-100).
                    wants(&c.node, inner, out);
                } else {
                    kept(&c.node, *content, out);
                }
            }
        }
        (Node::Split(sp), SolvedKind::Split { children, .. }) => {
            for (n, c) in sp.children.iter().zip(children) {
                wants(n, c, out);
            }
        }
        _ => {}
    }
}

/// The colours and font size the elements are asked to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Theme {
    pub text: u32,
    pub back: u32,
    pub highlight: u32,
    pub selection: u32,
    pub dark: bool,
    pub font_px: i32,
}

/// How the controls inside the elements are drawn (D-160): whether mdplay draws them, and the
/// colours and sizes it draws them with beyond the theme's (colours 0xRRGGBB, sizes in pixels).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Controls {
    pub on: bool,
    /// An edit box's fill and its edge.
    pub field: u32,
    pub line: u32,
    /// A tree's or a list's row under the pointer.
    pub hover: u32,
    /// Text that cannot be used.
    pub muted: u32,
    /// A tree's row height.
    pub row_px: i32,
}

pub fn hex(c: Rgb) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

/// A logical rect in physical pixels, its edges rounded so neighbours meet.
pub fn to_px(r: Rect, scale: f32) -> PxRect {
    let x0 = (r.x * scale).round() as i32;
    let y0 = (r.y * scale).round() as i32;
    let x1 = ((r.x + r.w) * scale).round() as i32;
    let y1 = ((r.y + r.h) * scale).round() as i32;
    [x0, y0, (x1 - x0).max(0), (y1 - y0).max(0)]
}

fn overlaps(a: PxRect, b: PxRect) -> bool {
    a[2] > 0
        && a[3] > 0
        && b[2] > 0
        && b[3] > 0
        && a[0] < b[0] + b[2]
        && b[0] < a[0] + a[2]
        && a[1] < b[1] + b[3]
        && b[1] < a[1] + a[3]
}

/// Where a live element was last put: its rect, shown, and what was cut out of it.
type Placed = (PxRect, bool, Vec<PxRect>);

struct Child {
    element: String,
    handle: u32,
    placed: Option<Placed>,
}

/// The hosted elements, as mdplay sees them.
#[derive(Default)]
pub struct Hosted {
    catalog: Option<Vec<DuiElement>>,
    live: Vec<Child>,
    /// Slots whose element could not be made (missing from foobar2000, or it failed): drawn as a
    /// placeholder and not tried again until the slot leaves the layout.
    failed: Vec<String>,
    next: u32,
    theme: Option<Theme>,
    edit: Option<bool>,
    opaque: Option<bool>,
    controls: Option<Controls>,
    /// Settings an imported layout file carries, by slot (D-102, D-106): handed to the shim when
    /// the slot's element is next made, and kept there only once it was made with them.
    imported: Vec<(String, Vec<u8>)>,
}

impl Hosted {
    /// The elements one can add, read from the shim at the first ask.
    pub fn catalog(&mut self) -> &[DuiElement] {
        self.catalog.get_or_insert_with(host::dui_catalog)
    }

    /// The catalog if it has been read; nothing is asked of the shim.
    pub fn catalog_read(&self) -> Option<&[DuiElement]> {
        self.catalog.as_deref()
    }

    /// A hosted slot's name as foobar2000 gives it, once the catalog is read.
    pub fn name(&self, element: &str) -> Option<&str> {
        let guid = guid_of(element)?;
        self.catalog
            .as_ref()?
            .iter()
            .find(|e| e.guid == guid)
            .map(|e| e.name.as_str())
    }

    pub fn is_live(&self, element: &str) -> bool {
        self.live.iter().any(|c| c.element == element)
    }

    pub fn has_failed(&self, element: &str) -> bool {
        self.failed.iter().any(|f| f == element)
    }

    /// The slot a handle belongs to.
    pub fn element_of(&self, handle: u32) -> Option<&str> {
        self.live
            .iter()
            .find(|c| c.handle == handle)
            .map(|c| c.element.as_str())
    }

    fn failed_count(&self) -> usize {
        self.failed.len()
    }

    /// Whether anything is held for a slot: an element hosted, or one that failed (forgotten
    /// once its slot leaves, so it is tried again when the slot comes back).
    pub fn any(&self) -> bool {
        !self.live.is_empty() || !self.failed.is_empty()
    }

    fn fresh_handle(&mut self) -> u32 {
        loop {
            self.next = self.next.wrapping_add(1);
            if self.next != 0 && !self.live.iter().any(|c| c.handle == self.next) {
                return self.next;
            }
        }
    }

    /// Makes, places and destroys so that what is hosted is `wants`. `hide` hides every element
    /// (Layout Editing Mode, the Look dialog); `cuts` are mdplay's popups (logical px), cut out of
    /// any element they overlap.
    pub fn sync(&mut self, wants: &[Want], hide: bool, cuts: &[Rect], scale: f32) {
        // Gone from the layout: saved and destroyed, and a failed slot may be tried again later.
        let mut k = 0;
        while k < self.live.len() {
            if wants.iter().any(|w| w.element == self.live[k].element) {
                k += 1;
            } else {
                let c = self.live.remove(k);
                host::dui_destroy(c.handle);
            }
        }
        self.failed
            .retain(|f| wants.iter().any(|w| &w.element == f));
        // Imported settings for a slot the layout no longer holds are never used.
        self.imported
            .retain(|(e, _)| wants.iter().any(|w| w.element == *e));
        let cuts_px: Vec<PxRect> = cuts.iter().map(|r| to_px(*r, scale)).collect();
        for w in wants {
            if !self.is_live(&w.element) && !self.has_failed(&w.element) {
                let Some((guid, instance)) = hosted(&w.element) else {
                    continue;
                };
                let handle = self.fresh_handle();
                // Settings an import handed over go with this one making only (D-106).
                let imported = self
                    .imported
                    .iter()
                    .position(|(e, _)| *e == w.element)
                    .map(|k| self.imported.remove(k).1);
                // Instance 1 is made as it always was; another has its own settings (D-101).
                let made = match (&imported, instance) {
                    (Some(bytes), _) => host::dui_create_with(handle, guid, instance, bytes),
                    (None, 1) => host::dui_create(handle, guid),
                    (None, _) => host::dui_create_instance(handle, guid, instance),
                };
                match made {
                    DuiMade::Made => self.live.push(Child {
                        element: w.element.clone(),
                        handle,
                        placed: None,
                    }),
                    DuiMade::Not | DuiMade::Failed => {
                        self.failed.push(w.element.clone());
                        // Its placeholder names it, if foobar2000 still lists it.
                        self.catalog();
                        continue;
                    }
                }
            }
            let Some(c) = self.live.iter_mut().find(|c| c.element == w.element) else {
                continue;
            };
            let r = to_px(w.rect, scale);
            let shown = w.shown && !hide && r[2] > 0 && r[3] > 0;
            let mine: Vec<PxRect> = if shown {
                cuts_px
                    .iter()
                    .copied()
                    .filter(|q| overlaps(*q, r))
                    .collect()
            } else {
                Vec::new()
            };
            let now = (r, shown, mine);
            if c.placed.as_ref() != Some(&now) {
                host::dui_place(c.handle, now.0, now.1, &now.2);
                c.placed = Some(now);
            }
        }
    }

    /// One slot's element saved and destroyed now, and a failure forgotten: the next sync makes
    /// it again (with settings an import has just put in its place, D-102).
    pub fn forget(&mut self, element: &str) {
        if let Some(k) = self.live.iter().position(|c| c.element == element) {
            let c = self.live.remove(k);
            host::dui_destroy(c.handle);
        }
        self.failed.retain(|f| f != element);
    }

    /// Settings an imported layout file carries for slot `element` (D-102, D-106): its element is
    /// saved and closed now, and the next sync makes it with them. Nothing is stored until the
    /// element was made with them, so bytes it cannot take never reach the next start.
    pub fn import(&mut self, element: &str, bytes: Vec<u8>) {
        self.forget(element);
        self.imported.retain(|(e, _)| e != element);
        self.imported.push((element.to_string(), bytes));
    }

    /// Slot `element` is a new instance (D-106): what an instance of its number deleted before
    /// it saved is forgotten, so it starts from the element's default. Instance 1 keeps its
    /// settings as it always has.
    pub fn new_instance(&mut self, element: &str) {
        let Some((guid, n)) = hosted(element) else {
            return;
        };
        if n < 2 {
            return;
        }
        // A deleted one not yet closed is closed (and saves) first, or it would save again after.
        self.forget(element);
        self.imported.retain(|(e, _)| e != element);
        host::dui_config_drop(guid, n);
    }

    /// The saved settings of instances past the first that no kept layout names are forgotten
    /// (D-106). `shown` is the layout's elements, `kept` every element a kept layout (the shown one,
    /// the saved ones) names. An element the layout no longer holds is closed first (saving), as
    /// the next sync would.
    pub fn prune(&mut self, shown: &[String], kept: &[String]) {
        let mut k = 0;
        while k < self.live.len() {
            if shown.contains(&self.live[k].element) {
                k += 1;
            } else {
                let c = self.live.remove(k);
                host::dui_destroy(c.handle);
            }
        }
        let refs: Vec<(&str, u32)> = kept
            .iter()
            .filter_map(|e| hosted(e))
            .filter(|(_, n)| *n >= 2)
            .collect();
        host::dui_config_prune(&refs);
    }

    /// Every element saved and destroyed: before mdplay's window goes.
    pub fn destroy_all(&mut self) {
        for c in self.live.drain(..) {
            host::dui_destroy(c.handle);
        }
        self.failed.clear();
    }

    /// Tells the shim the theme, when it changed.
    pub fn set_theme(&mut self, t: Theme) {
        if self.theme != Some(t) {
            self.theme = Some(t);
            host::dui_theme(t.text, t.back, t.highlight, t.selection, t.dark, t.font_px);
        }
    }

    /// Tells the shim how the elements' controls are drawn (D-160), when that changed.
    pub fn set_controls(&mut self, c: Controls) {
        if self.controls != Some(c) {
            self.controls = Some(c);
            host::dui_controls(c);
        }
    }

    /// Tells the shim whether the elements' windows must be opaque (the compositor honours the
    /// alpha of mdplay's window, D-057), when that changed.
    pub fn set_opaque(&mut self, on: bool) {
        if self.opaque != Some(on) {
            self.opaque = Some(on);
            host::dui_opaque(on);
        }
    }

    /// Tells the shim whether the layout is being edited, when that changed.
    pub fn set_edit_mode(&mut self, on: bool) {
        if self.edit != Some(on) {
            self.edit = Some(on);
            host::dui_edit_mode(on);
        }
    }
}

/// What a hosted slot's pane says under its element: nothing while the element shows, its name
/// while it is hidden, and that it is missing when foobar2000 could not make it.
pub fn pane_title(h: &Hosted, element: &str, hidden: bool) -> String {
    let name = h.name(element);
    if h.has_failed(element) {
        return match name {
            Some(n) => format!("{n} could not be shown"),
            None => "This element is not installed".to_string(),
        };
    }
    if h.is_live(element) && !hidden {
        return String::new();
    }
    name.unwrap_or("").to_string()
}

/// The name a slot's tab and chip show: a hosted element's name as foobar2000 gives it (once
/// the catalog is read), else mdplay's own name for the slot.
pub fn slot_title(h: &Hosted, slot: &crate::layout::Slot) -> String {
    match hosted(&slot.element) {
        Some((_, n)) => {
            let name = h.name(&slot.element).unwrap_or(
                if h.has_failed(&slot.element) || h.catalog_read().is_some() {
                    "Missing element"
                } else {
                    "Element"
                },
            );
            // Another instance of the same element says which (D-101).
            if n > 1 {
                format!("{name} {n}")
            } else {
                name.to_string()
            }
        }
        None => slot.title().to_string(),
    }
}

/// The name a tab shows (D-103): the one the owner gave it, else its element's, else (a
/// sub-layout) its first element's.
pub fn tab_title(h: &Hosted, tab: &Tab) -> String {
    if let Some(n) = &tab.name {
        return n.clone();
    }
    match tab.first_element() {
        Some(e) => slot_title(h, &crate::layout::Slot::new(e)),
        None => String::new(),
    }
}

impl super::App {
    /// Brings what is hosted in line with the layout as it is drawn now (after each frame).
    pub fn dui_sync(&mut self) {
        // The theme first, hosted slot or not: foobar2000 answers its UI configuration (its dark
        // mode, colours and fonts, for every element and core dialog) from it (D-057). One
        // comparison when nothing changed.
        self.send_theme();
        // No hosted slot and nothing held: nothing more to do, not even a solve.
        if !self.dui.any() && !has_slot(self.lay.root()) {
            return;
        }
        self.send_controls();
        let solved = self.lay.solve(self.main_rect());
        let mut want = Vec::new();
        wants(self.lay.root(), &solved, &mut want);
        // Inside the pane's hairline, and with Cards inside its rounded corners.
        let inset = if self.skin.depth == Depth::Cards {
            (super::card_radius(&self.skin) * 0.3).max(1.0)
        } else {
            1.0
        };
        for w in &mut want {
            w.rect = w.rect.inset(inset);
        }
        let hide = self.editing || self.look_form.is_some();
        // The tabs and chips name the elements: the catalog is read once, the first time a hosted
        // slot is in the layout, and the frame drawn before it is drawn again.
        if self.dui.catalog_read().is_none() {
            self.dui.catalog();
            self.dirty = true;
        }
        self.dui.set_edit_mode(self.editing);
        // Before any element is made or placed this frame, so none shows see-through (D-057).
        self.dui.set_opaque(self.alpha_window);
        let cuts = self.popup_cuts();
        let scale = self.scale;
        let failed_before = self.dui.failed_count();
        self.dui.sync(&want, hide, &cuts, scale);
        // A slot that just failed draws its notice.
        if self.dui.failed_count() != failed_before {
            self.dirty = true;
        }
    }

    /// mdplay's own popups as they were last drawn: menus, the palette, a menu fading out.
    pub(super) fn popup_cuts(&self) -> Vec<Rect> {
        let mut v = Vec::new();
        if let Some(m) = &self.menu {
            v.push(m.drawn_bounds());
        }
        for c in [self.ctx.as_ref(), self.edit_menu.as_ref().map(|(c, _)| c)]
            .into_iter()
            .flatten()
        {
            for k in 0..c.levels() {
                if let Some(m) = c.menu(k) {
                    v.push(m.drawn_bounds());
                }
            }
        }
        if let Some((_, r)) = self.moving.drawn {
            v.push(r);
        }
        if self.moving.ghost.is_some()
            && let Some(r) = self.moving.ghost_at
        {
            v.push(r);
        }
        if let Some(open) = &self.palette {
            // Its shadow too.
            v.push(open.palette.rect().inset(-PALETTE_SHADOW));
        }
        // A tooltip over a hosted element is drawn, not hidden behind its window (D-064).
        if let Some(r) = self.tip_cut() {
            v.push(r);
        }
        v
    }

    /// Tells the shim the theme when it changed: one comparison otherwise. foobar2000 answers its
    /// UI configuration from it whatever the layout holds (D-057).
    pub(super) fn send_theme(&mut self) {
        let theme = self.dui_theme();
        self.dui.set_theme(theme);
    }

    /// Tells the shim how the elements' controls are drawn (D-160), when that changed, and gives
    /// the button painter the palette. Only with something hosted, after the theme and before
    /// any element is made or placed.
    fn send_controls(&mut self) {
        let controls = self.dui_controls();
        self.dui.set_controls(controls);
        crate::hostbutton::set_look(self.skin.pal, self.scale);
    }

    fn dui_controls(&self) -> Controls {
        let pal = &self.skin.pal;
        Controls {
            on: self.look.hosted_controls,
            field: hex(self.skin.field_fill),
            line: hex(self.skin.field_line),
            hover: hex(pal.hover),
            muted: hex(pal.muted),
            row_px: (crate::playlist::ROW_H * self.scale).round() as i32,
        }
    }

    fn dui_theme(&self) -> Theme {
        let pal = &self.skin.pal;
        Theme {
            text: hex(pal.text),
            back: hex(pal.page),
            highlight: hex(pal.accent),
            selection: hex(pal.selection),
            dark: pal.dark,
            font_px: (13.0 * self.scale).round() as i32,
        }
    }

    /// A hosted element asked to be shown (`EV_DUI_ACTIVATE`): the tab holding it comes to the
    /// front, and the tree is saved as a click on that tab would save it.
    pub(super) fn dui_activate(&mut self, value: f64) {
        if !(1.0..=u32::MAX as f64).contains(&value) {
            return;
        }
        let Some(element) = self.dui.element_of(value as u32).map(str::to_string) else {
            return;
        };
        // Every tab holding it comes forward, outermost first: it may be in a sub-layout inside
        // a tab (D-100).
        let mut changed = false;
        for (path, index) in self.lay.tabs_holding(&element) {
            changed |= self.lay.set_active(&path, index);
        }
        if changed {
            self.dirty = true;
            self.save_layout();
        }
    }

    /// A press went to a hosted element's window: mdplay's popups close, as a press anywhere
    /// outside them does.
    pub fn child_pressed(&mut self) {
        self.close_popups_on_deactivate();
        // The keyboard goes to the element: a strip's ring goes (D-065).
        self.tab_focus_pointer();
        if self.menu.take().is_some() {
            self.dirty = true;
        }
    }

    /// Every hosted element saved and destroyed, before the window goes.
    pub fn dui_destroy_all(&mut self) {
        self.dui.destroy_all();
    }
}

/// How far the palette's shadow reaches past its card, logical px.
const PALETTE_SHADOW: f32 = 16.0;

use super::Depth;
