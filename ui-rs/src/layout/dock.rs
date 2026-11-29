//! Where a dragged pane would land (D-022): the drop zones over each pane, the preview, and the
//! name chips a pane is dragged by.

use super::edit::{Place, Side};
use super::{Layout, Node, Solved, SolvedKind};
use mdshared_ui::gfx::Rect;

/// The name chip drawn at a pane's top-left in edit mode: its inset, height and widest width.
pub const CHIP_INSET: f32 = 6.0;
pub const CHIP_H: f32 = 20.0;
pub const CHIP_W: f32 = 140.0;
pub const CHIP_BAND: f32 = CHIP_H + 2.0 * CHIP_INSET;

/// The space available for a chip before measuring its label.
pub fn chip_rect(r: Rect) -> Option<Rect> {
    (r.w >= CHIP_BAND && r.h >= CHIP_BAND).then(|| {
        Rect::new(
            r.x + CHIP_INSET,
            r.y + CHIP_INSET,
            CHIP_W.min(r.w - 2.0 * CHIP_INSET),
            CHIP_H,
        )
    })
}

/// A plain pane's edit body; stacks already have a separate strip for their drag handles.
pub fn slot_body(r: Rect) -> Rect {
    if chip_rect(r).is_some() {
        Rect::new(r.x, r.y + CHIP_BAND, r.w, r.h - CHIP_BAND)
    } else {
        r
    }
}

/// What a drop at a point would do.
#[derive(Clone, PartialEq, Debug)]
pub struct DockTarget {
    /// The element whose pane (or tab stack) is the target.
    pub target: String,
    pub place: Place,
    /// The rect drawn as the preview of where the dragged pane would go.
    pub preview: Rect,
}

/// A pane's drag handle: its name chip, or its tab in a stack.
#[derive(Clone, PartialEq, Debug)]
pub struct Handle {
    pub element: String,
    pub rect: Rect,
    /// The handle is a tab of a stack, not a chip.
    pub tab: bool,
}

/// A pane of the solved tree: a plain slot or a whole tab stack.
enum Pane<'a> {
    Slot {
        element: &'a str,
        rect: Rect,
    },
    Stack {
        /// One per tab: its element, `None` for a tab holding a sub-layout (D-100), which has no
        /// handle (its panes have theirs).
        elements: Vec<Option<&'a str>>,
        active: usize,
        rect: Rect,
        strip: Rect,
        tabs: &'a [Rect],
        /// The active tab is one element, so the stack is where a drop lands; with a sub-layout
        /// showing, its own panes are.
        target: bool,
    },
}

impl Pane<'_> {
    fn rect(&self) -> Rect {
        match self {
            Pane::Slot { rect, .. } | Pane::Stack { rect, .. } => *rect,
        }
    }

    fn is_target(&self) -> bool {
        match self {
            Pane::Slot { .. } => true,
            Pane::Stack { target, .. } => *target,
        }
    }
}

/// Every pane, depth-first, walking the solved tree beside the node tree.
fn panes<'a>(node: &'a Node, solved: &'a Solved, out: &mut Vec<Pane<'a>>) {
    match (node, &solved.kind) {
        (Node::Slot(s), _) => out.push(Pane::Slot {
            element: &s.element,
            rect: solved.rect,
        }),
        (
            Node::Tabs(t),
            SolvedKind::Tabs {
                strip,
                tabs,
                active,
                inner,
                ..
            },
        ) => {
            let shown = t.children.get(*active);
            let target = shown.is_some_and(|c| c.element().is_some());
            out.push(Pane::Stack {
                elements: t.children.iter().map(|c| c.element()).collect(),
                active: *active,
                rect: solved.rect,
                strip: *strip,
                tabs,
                target,
            });
            if let Some(c) = shown.filter(|_| !target) {
                panes(&c.node, inner, out);
            }
        }
        (Node::Split(sp), SolvedKind::Split { children, .. }) => {
            for (n, s) in sp.children.iter().zip(children) {
                panes(n, s, out);
            }
        }
        _ => {}
    }
}

fn all_panes<'a>(tree: &'a Layout, solved: &'a Solved) -> Vec<Pane<'a>> {
    let mut out = Vec::new();
    panes(tree.root(), solved, &mut out);
    out
}

/// `a` clipped to `b`, or None when nothing is left.
fn clip(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let r = a.right().min(b.right());
    let btm = a.bottom().min(b.bottom());
    (r > x && btm > y).then(|| Rect::new(x, y, r - x, btm - y))
}

/// One handle per element, in the tree's depth-first order: a chip for a plain slot (none when
/// the slot is too small for it), a clipped tab for a slot in a stack (none when outside the strip).
pub fn handles(tree: &Layout, area: Rect) -> Vec<Handle> {
    let solved = tree.solve(area);
    let mut out = Vec::new();
    for pane in all_panes(tree, &solved) {
        match pane {
            Pane::Slot { element, rect: r } => {
                if let Some(rect) = chip_rect(r) {
                    out.push(Handle {
                        element: element.to_string(),
                        rect,
                        tab: false,
                    });
                }
            }
            Pane::Stack {
                elements,
                strip,
                tabs,
                ..
            } => {
                for (element, tab) in elements.iter().zip(tabs) {
                    let Some(element) = element else {
                        continue;
                    };
                    if let Some(rect) = clip(*tab, strip) {
                        out.push(Handle {
                            element: element.to_string(),
                            rect,
                            tab: true,
                        });
                    }
                }
            }
        }
    }
    out
}

/// The element whose handle holds the point.
#[cfg(test)]
pub fn handle_at(tree: &Layout, area: Rect, x: f32, y: f32) -> Option<String> {
    handles(tree, area)
        .into_iter()
        .find(|h| h.rect.contains(x, y))
        .map(|h| h.element)
}

/// What dropping `dragged` at the point would do, or None when it would do nothing.
pub fn dock_at(tree: &Layout, area: Rect, dragged: &str, x: f32, y: f32) -> Option<DockTarget> {
    if !area.contains(x, y) {
        return None;
    }
    let solved = tree.solve(area);
    let panes = all_panes(tree, &solved);
    let holds = |p: &Pane| match p {
        Pane::Slot { element, .. } => *element == dragged,
        Pane::Stack { elements, .. } => elements.contains(&Some(dragged)),
    };
    if !panes.iter().any(holds) {
        return None;
    }
    let pane = panes
        .iter()
        .find(|p| p.is_target() && p.rect().contains(x, y))?;
    let (target, own) = match pane {
        Pane::Slot { element, .. } => (*element, *element == dragged),
        Pane::Stack {
            elements, active, ..
        } => {
            let active = (*elements.get(*active)?)?;
            // Dragging a stack's own active tab: the target is another member, since an element
            // cannot be moved beside itself (one that is a whole tab: a sub-layout's tab names
            // no single pane).
            let target = if active == dragged {
                elements.iter().flatten().copied().find(|e| *e != dragged)
            } else {
                Some(active)
            };
            (target.unwrap_or(active), target.is_none())
        }
    };
    if own {
        return None;
    }
    let r = pane.rect();
    let inner = Rect::new(r.x + r.w * 0.25, r.y + r.h * 0.25, r.w * 0.5, r.h * 0.5);
    let place = if inner.contains(x, y) {
        Place::Tab
    } else {
        let d = [
            ((x - r.x) / r.w, Side::Left),
            ((r.right() - x) / r.w, Side::Right),
            ((y - r.y) / r.h, Side::Top),
            ((r.bottom() - y) / r.h, Side::Bottom),
        ];
        let mut best = d[0];
        for c in &d[1..] {
            if c.0 < best.0 {
                best = *c;
            }
        }
        Place::Side(best.1)
    };
    if place == Place::Tab && holds(pane) {
        return None;
    }
    let preview = match place {
        Place::Tab => r,
        Place::Side(Side::Left) => Rect::new(r.x, r.y, r.w / 2.0, r.h),
        Place::Side(Side::Right) => Rect::new(r.x + r.w / 2.0, r.y, r.w / 2.0, r.h),
        Place::Side(Side::Top) => Rect::new(r.x, r.y, r.w, r.h / 2.0),
        Place::Side(Side::Bottom) => Rect::new(r.x, r.y + r.h / 2.0, r.w, r.h / 2.0),
    };
    Some(DockTarget {
        target: target.to_string(),
        place,
        preview,
    })
}

#[cfg(test)]
mod tests;
