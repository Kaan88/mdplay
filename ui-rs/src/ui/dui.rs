//! foobar2000's own UI elements hosted in the layout (D-039): a slot named `dui.<guid>` shows that
//! Default UI element as a child window of mdplay's. mdplay owns where it goes and when it is
//! shown; the shim owns the instance, the callback it talks to and the configuration it saves.
//!
//! After each frame `App::dui_sync` turns the solved layout into what should exist (`wants`):
//! slots that left the layout are destroyed, new ones are made, and each live one is put at its
//! pane's place, shown when its pane is (a stack's active tab, outside Layout Editing Mode and the
//! Look dialog), with mdplay's own popups that overlap it cut out of it. The host is told only what
//! changed, so a frame that moves nothing costs no call.

use crate::host::{self, DuiElement, DuiMade, DuiTheme, PxRect};
use crate::layout::{Layout, Node, Solved, SolvedKind, Tab, edit::instance_of};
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

/// The least opaque a see-through element's window gets: its drawing fades with its background,
/// and stays at half its contrast or more whatever the Look says.
const GLASS_FLOOR: u8 = 128;

/// Whether a hosted slot of `lay` shows the whole-window backdrop: every one does unless its menu's
/// "Show backdrop" was turned off (D-268, D-269).
pub fn takes_glass(lay: &Layout, element: &str) -> bool {
    guid_of(element).is_some() && lay.backdrop_of(element).unwrap_or(true)
}

/// A hosted element the backdrop shows through in the frame last drawn (D-265).
#[derive(Clone, PartialEq, Debug)]
pub struct Glass {
    pub element: String,
    /// Where its window stands and stays, device px: x, y, w, h.
    pub at: PxRect,
    /// Its window's constant alpha.
    pub alpha: u8,
}

/// A hosted slot the layout shows: where its pane is (logical px) and whether it is the pane
/// showing (a stack's other tabs are kept, hidden).
#[derive(Clone, PartialEq, Debug)]
pub struct Want {
    pub element: String,
    pub rect: Rect,
    /// The slot's card, or the enclosing tab's card when the slot is its direct child.
    pub card: Rect,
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

// Tab captions can acquire an element name when the catalog arrives. In a
// plain split, a successfully hosted child covers an already blank pane.
fn hosted_tab(node: &Node) -> bool {
    match node {
        Node::Tabs(_) => has_slot(node),
        Node::Split(split) => split.children.iter().any(hosted_tab),
        Node::Slot(_) => false,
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
                    card: rect,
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
    wants_in(node, s, None, out);
}

fn wants_in(node: &Node, s: &Solved, tab_card: Option<Rect>, out: &mut Vec<Want>) {
    match (node, &s.kind) {
        (Node::Slot(slot), SolvedKind::Slot) => {
            if guid_of(&slot.element).is_some() {
                out.push(Want {
                    element: slot.element.clone(),
                    rect: s.rect,
                    card: tab_card.unwrap_or(s.rect),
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
                    wants_in(&c.node, inner, c.as_slot().map(|_| s.rect), out);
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

/// Where an element's window goes in its pane `r`: `inset_px` device px in from each edge.
fn child_px(r: Rect, scale: f32, inset_px: i32) -> PxRect {
    let [x, y, w, h] = to_px(r, scale);
    [
        x + inset_px,
        y + inset_px,
        (w - 2 * inset_px).max(0),
        (h - 2 * inset_px).max(0),
    ]
}

/// Clearance from a rounded card's snapped edges to the child window, in device pixels.
fn card_clearance(radius: f32) -> i32 {
    // The border's inner arc has one pixel less radius. Move half a pixel inside it
    // to clear the antialiasing ramp, then project that distance onto the corner's
    // diagonal. The first pixel centre is half a pixel past the child window's edge.
    let inside = (radius - 1.5).max(0.0) * std::f32::consts::FRAC_1_SQRT_2;
    (radius - inside - 0.5).ceil().max(1.0) as i32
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
    /// The constant alpha the shim was last given for it (D-265).
    alpha: u8,
    /// Its window did not take one: it stays opaque (D-269).
    solid: bool,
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
    theme: Option<DuiTheme>,
    theme_pending: bool,
    edit: Option<bool>,
    opaque: Option<bool>,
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
    pub fn sync(&mut self, wants: &[Want], hide: bool, cuts: &[Rect], scale: f32, inset_px: i32) {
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
                        alpha: 255,
                        solid: false,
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
            let r = child_px(w.rect, scale, inset_px);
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

    /// Tells the shim the theme and retains the last publication it acknowledged.
    pub fn set_theme(&mut self, t: DuiTheme) {
        self.theme_pending = self.theme != Some(t) && !host::dui_theme(t);
        if !self.theme_pending {
            self.theme = Some(t);
        }
    }

    /// Tells the shim whether the elements' windows must be opaque (the compositor honours the
    /// alpha of mdplay's window, D-057), when that changed.
    pub fn set_opaque(&mut self, on: bool) {
        if self.opaque != Some(on) {
            self.opaque = Some(on);
            host::dui_opaque(on);
            // Each window is layered anew: one that took no alpha is asked again (D-269).
            for c in &mut self.live {
                c.solid = false;
            }
        }
    }

    /// Where the window of `element` stands, if it is showing (device px).
    fn shown_at(&self, element: &str) -> Option<PxRect> {
        let c = self.live.iter().find(|c| c.element == element)?;
        let (at, shown, _) = c.placed.as_ref()?;
        shown.then_some(*at)
    }

    /// Where the windows of the see-through elements stand that are showing.
    fn glass_places(&self, lay: &Layout) -> Vec<(String, PxRect)> {
        self.live
            .iter()
            .filter(|c| takes_glass(lay, &c.element))
            .filter_map(|c| Some((c.element.clone(), self.shown_at(&c.element)?)))
            .collect()
    }

    /// Gives each element's window the alpha the frame just drawn was drawn for (D-265): 255 but
    /// for the elements in `glass`. The shim is told only what changed. True when a window did not
    /// take it: the frame must be drawn again without counting on that one (D-269).
    fn set_glass(&mut self, glass: &[Glass]) -> bool {
        let mut refused = false;
        for c in &mut self.live {
            let alpha = glass
                .iter()
                .find(|g| g.element == c.element)
                .map_or(255, |g| g.alpha);
            if c.alpha != alpha {
                c.alpha = alpha;
                if !host::dui_alpha(c.handle, alpha) && alpha != 255 {
                    c.solid = true;
                    refused = true;
                }
            }
        }
        refused
    }

    /// Whether the window of `element` is one that does not take an alpha.
    pub fn is_solid(&self, element: &str) -> bool {
        self.live.iter().any(|c| c.element == element && c.solid)
    }

    /// Tells the shim whether the layout is being edited, when that changed.
    pub fn set_edit_mode(&mut self, on: bool) {
        if self.edit != Some(on) && host::dui_edit_mode(on) {
            self.edit = Some(on);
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
        if self.dui.theme_pending {
            self.send_theme();
        }
        self.shade_send();
        // No hosted slot and nothing held: nothing more to do, not even a solve.
        if !self.dui.any() && !has_slot(self.lay.root()) {
            return;
        }
        let solved = self.lay.solve(self.main_rect());
        let mut want = Vec::new();
        wants(self.lay.root(), &solved, &mut want);
        for w in &mut want {
            w.rect = self.hosted_rect(w.rect);
        }
        let hide = self.editing || self.modal_form_open();
        // The tabs and chips name the elements: the catalog is read once, the first time a hosted
        // slot is in the layout. Only visible labels or failure notices need another frame.
        if self.dui.catalog_read().is_none() {
            self.dui.catalog();
            self.dirty |= hide || hosted_tab(self.lay.root());
        }
        self.dui.set_edit_mode(self.editing);
        // Before any element is made or placed this frame, so none shows see-through (D-057).
        self.dui.set_opaque(self.alpha_window);
        let cuts = self.popup_cuts();
        let scale = self.scale;
        let inset_px = self.hosted_inset_px();
        let failed_before = self.dui.failed_count();
        let glass_before = self.dui.glass_places(&self.lay);
        let made_before = self.dui.next;
        let cut = self.element_cuts();
        self.dui.sync(&want, hide, &cut, scale, inset_px);
        self.dirty |= self.dui.set_glass(&self.glass);
        // A menu decoded into the frame before its place was final (its last, faded out): what is
        // under the element there is drawn once more. While a menu still moves its next frame does
        // it; one of anything else that moves draws its own part alone (D-263).
        let settled = self.moving.parts & super::motion::MENUS == 0;
        if self.glass_cuts.take().is_some_and(|c| settled && c != cuts) {
            self.dirty = true;
        }
        // One just made, shown or moved was drawn for where it stood before: the next frame lets
        // the backdrop through it where it is.
        if self.frost.key().is_some()
            && self.skin.reach == Reach::Window
            && self.dui.glass_places(&self.lay) != glass_before
        {
            self.dirty = true;
        }
        // One just made under an open popup: the shadow over it is drawn at the next frame.
        if self.dui.next != made_before && !cuts.is_empty() {
            self.dirty = true;
        }
        // A slot that just failed draws its notice.
        if self.dui.failed_count() != failed_before {
            self.dirty = true;
        }
    }

    /// The part of a pane its element is placed in, before `hosted_inset_px` (logical px).
    fn hosted_rect(&self, pane: Rect) -> Rect {
        if self.skin.depth != Depth::Cards && !self.look.hosted_panel_style {
            pane.inset(1.0)
        } else {
            pane
        }
    }

    /// Device px between the pane's snapped edges and the element's window.
    fn hosted_inset_px(&self) -> i32 {
        // Snap the pane's edges first, just as Painter::frame does. Leave one pixel for the
        // outline and one for the page on each edge, regardless of fractional pane coordinates.
        if self.skin.depth == Depth::Cards {
            card_clearance(super::card_radius(&self.skin) * self.scale)
        } else if self.look.hosted_panel_style {
            2
        } else {
            0
        }
    }

    /// How the element of `w` lets the backdrop through in a pane of veil `veil` (D-265); None
    /// for one that stays opaque: turned off, not showing, a solid pane, a window that takes no alpha. The frame goes to
    /// the window before the element's window follows it: only where that already stands may the
    /// frame count on it, or the backdrop shows bare for a moment.
    pub(super) fn glass_of(&self, w: &Want, veil: u8) -> Option<Glass> {
        if veil == 255
            || !w.shown
            || !takes_glass(&self.lay, &w.element)
            || self.dui.is_solid(&w.element)
        {
            return None;
        }
        let now = self.dui.shown_at(&w.element)?;
        let next = child_px(self.hosted_rect(w.rect), self.scale, self.hosted_inset_px());
        if !overlaps(now, next) {
            return None;
        }
        let (x, y) = (now[0].max(next[0]), now[1].max(next[1]));
        let right = (now[0] + now[2]).min(next[0] + next[2]);
        let bottom = (now[1] + now[3]).min(next[1] + next[3]);
        Some(Glass {
            element: w.element.clone(),
            at: [x, y, right - x, bottom - y],
            alpha: veil.max(GLASS_FLOOR),
        })
    }

    /// The layout menu's "Show backdrop" for `element`: whether it can do anything, and whether it
    /// is on. None for a pane of mdplay's own. Only the backdrop over the whole window reaches the
    /// panes, and not one the Look makes solid (D-268) or an element whose window stays opaque
    /// (D-269).
    pub(super) fn backdrop_choice(&self, element: &str) -> Option<(bool, bool)> {
        guid_of(element)?;
        let reaches = self.look.reach == Reach::Window
            && self.look.backdrop != mdshared_app::backdrop::Backdrop::Off
            && self.hosted_veil(element) != 255
            && !self.dui.is_solid(element);
        Some((reaches, takes_glass(&self.lay, element)))
    }

    /// Turns it off, or on again: one step of the layout's history.
    pub(super) fn toggle_backdrop(&mut self, element: &str) {
        let choice = takes_glass(&self.lay, element).then_some(false);
        self.apply_edit(|l| l.set_backdrop(element, choice));
    }

    /// The popups cut out of the elements the backdrop shows through, device px: there the frame is
    /// not sent clear (D-265).
    pub(super) fn glass_covers(&self) -> Vec<PxRect> {
        if self.glass.is_empty() {
            return Vec::new();
        }
        self.element_cuts()
            .into_iter()
            .map(|r| to_px(r, self.scale))
            .filter(|c| self.glass.iter().any(|g| overlaps(*c, g.at)))
            .collect()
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
        v.extend(self.field_menu_bounds());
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

    /// The elements showing in the layout as it is drawn now, and where the window of each goes.
    pub(super) fn element_places(&self) -> Vec<(String, PxRect)> {
        if self.editing || self.modal_form_open() || !has_slot(self.lay.root()) {
            return Vec::new();
        }
        let mut want = Vec::new();
        let solved = self.lay.solve(self.main_rect());
        wants(self.lay.root(), &solved, &mut want);
        want.into_iter()
            .filter(|w| w.shown && self.dui.is_live(&w.element))
            .map(|w| {
                let at = child_px(self.hosted_rect(w.rect), self.scale, self.hosted_inset_px());
                (w.element, at)
            })
            .collect()
    }

    /// Tells the shim the theme when it changed: one comparison otherwise. foobar2000 answers its
    /// UI configuration from it whatever the layout holds (D-057).
    pub(super) fn send_theme(&mut self) {
        let theme = self.dui_theme();
        self.dui.set_theme(theme);
    }

    fn dui_theme(&self) -> DuiTheme {
        let pal = &self.skin.pal;
        DuiTheme {
            text: hex(pal.text),
            back: hex(pal.page),
            highlight: hex(pal.accent),
            selection: hex(pal.selection),
            dark: pal.dark,
            font_px: (13.0 * self.scale).round() as i32,
            compact_font_px: (12.0 * self.scale).round() as i32,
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

use super::{Depth, Reach};
