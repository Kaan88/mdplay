//! Tooltips (D-064): the toolbar's icon-only buttons say what they are, and a name or a cell the
//! window cuts off shows whole. The timing is shared `tooltip::Tooltip` (the wait counted from
//! the pointer coming to rest, a neighbour's tip at once, none on a control just pressed until
//! the pointer leaves it); the bubble is shared `overlay::Bubble::tip`, drawn by mdplay over
//! everything. win.rs arms one one-shot timer for a tip that waits (`tip_deadline`) and none
//! otherwise, so a pointer at rest costs nothing.

use super::*;
use crate::layout::Node;
use mdshared_ui::overlay::Bubble;
use mdshared_ui::tooltip::{Over, Tooltip};

/// What has a tip: a control, or a text the window cuts off.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum TipKey {
    /// A toolbar button, by its place in `Lay::buttons`.
    Button(usize),
    /// The ☰ button.
    Menu,
    /// A playlist's tab in the strip.
    PlsTab(usize),
    /// A playlist's row in the manager.
    PlsRow(usize),
    /// A tab of a layout's tab stack: the stack's path and the tab.
    StackTab(Vec<usize>, usize),
    /// A side of the status bar whose text is cut: `true` the right (D-074's segments).
    Status(bool),
    /// A column's name in the playlist's column header (D-058), by its column.
    Head(usize),
    /// A playlist cell, by its item: one control per row, so moving from one cut cell to
    /// another of the row shows the other's text at once.
    Cell(usize),
}

/// What the ☰ button's tip says.
pub(super) const MENU_TIP: &str = "Menu";

impl App {
    /// The tooltip waits `ms` before a first tip shows: the system's hover time (win.rs).
    /// Read again on `WM_SETTINGCHANGE`; a tip waiting or showing is kept.
    pub fn set_tip_delay(&mut self, ms: u32) {
        let delay = std::time::Duration::from_millis(u64::from(ms));
        self.tip = std::mem::take(&mut self.tip).with_delay(delay);
    }

    /// When the tip waiting to show is due: what win.rs arms its one-shot timer for. None while
    /// nothing waits, a tip shows included.
    pub fn tip_deadline(&self) -> Option<std::time::Instant> {
        self.tip.deadline()
    }

    /// The tooltip timer fired: the waiting tip shows if its time has come.
    pub fn tip_due(&mut self) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if self.tip.tick(now) {
            self.dirty = true;
        }
    }

    /// The tip goes, showing or waiting: a key, the wheel, a popup, the window losing the focus.
    pub(super) fn tip_hide(&mut self) {
        if self.tip.shown().is_some() {
            self.dirty = true;
        }
        self.tip.hide();
    }

    /// A press (any button): the tip goes, and the control pressed shows none until the
    /// pointer has left it.
    pub(super) fn tip_press(&mut self, x: f32, y: f32) {
        if self.tip.shown().is_some() {
            self.dirty = true;
        }
        let key = self.tip_key_at(x, y);
        self.tip.press(key);
    }

    /// The pointer moved to `(x, y)` (logical px), the left button held or not: the tip under it
    /// waits, shows on or goes. With a button held, a popup or dialog open, a name being edited
    /// or the layout being edited, nothing has a tip.
    pub(super) fn tip_pointer(&mut self, x: f32, y: f32, left_down: bool) {
        // A row or tab drag holds the left button: `left_down` covers both.
        let quiet = left_down || self.popup_open() || self.rename.is_some() || self.editing;
        let over = if quiet { None } else { self.tip_over(x, y) };
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if self.tip.hover_at(now, over, (x, y)) {
            self.dirty = true;
        }
    }

    /// The pointer left the window.
    pub(super) fn tip_leave(&mut self) {
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if self.tip.hover(now, None) {
            self.dirty = true;
        }
    }

    /// What could have a tip at a point, without asking whether its text is cut: what a press
    /// blocks.
    fn tip_key_at(&self, x: f32, y: f32) -> Option<TipKey> {
        match self.hit(x, y) {
            Hit::Button(i) => return Some(TipKey::Button(i)),
            Hit::Menu => return Some(TipKey::Menu),
            _ => {}
        }
        match self.pls_hit(x, y) {
            Some(pltabs::PlsHit::Tab(i)) => return Some(TipKey::PlsTab(i)),
            Some(pltabs::PlsHit::Row(i)) => return Some(TipKey::PlsRow(i)),
            Some(_) => return None,
            None => {}
        }
        if let Some(t) = self.tab_at(x, y) {
            return Some(TipKey::StackTab(t.path, t.index));
        }
        if let Some(col) = self.head_at(x, y) {
            return col.map(TipKey::Head);
        }
        let bar = self.geom().status;
        if bar.contains(x, y) {
            // Which side is only known once measured: the right's when it is under the pointer.
            return Some(TipKey::Status(false));
        }
        let r = self.playlist_rect()?;
        let item = self.playlist.row_at(r, x, y)?;
        Some(TipKey::Cell(item))
    }

    /// The tip at a point, if what is there has one: a toolbar button's name, or the whole of a
    /// name or cell the window cuts off. The one waiting or showing is kept as it is while the
    /// pointer stays on it, so a move along it measures nothing.
    fn tip_over(&mut self, x: f32, y: f32) -> Option<Over<TipKey>> {
        let key = self.tip_key_at(x, y)?;
        let current = self.tip.shown().or(self.tip.waiting());
        if let Some(o) = current.filter(|o| o.key == key) {
            // A cell keeps its tip only on the same column: another one is another text.
            if !matches!(key, TipKey::Cell(_)) || o.anchor.contains(x, y) {
                return Some(o.clone());
            }
        }
        let lay = self.geom();
        match key {
            TipKey::Button(i) => {
                let item = ToolItem::ALL.get(i).copied()?;
                let toggle = self.skin.transport == Transport::Toggle;
                Some(Over {
                    key,
                    text: item.label(toggle).to_string(),
                    anchor: *lay.buttons.get(i)?,
                })
            }
            TipKey::Menu => Some(Over {
                key,
                text: MENU_TIP.to_string(),
                anchor: lay.menu,
            }),
            TipKey::PlsTab(i) => {
                let strip = self.pls_strip_rect()?;
                let r = self.playlists.tab_rect(strip, i);
                let info = self.playlists.get(i)?;
                let (name, locked) = (info.name.clone(), info.locks & host::PLS_LOCKED != 0);
                let (_, room) = pltabs::tab_label(r, self.playlists.playing() == Some(i), locked);
                let clipped = r.x < strip.x - 0.5 || r.right() > strip.right() + 0.5;
                (clipped || self.text_w(Face::Ui, 12.0, &name) > room).then_some(Over {
                    key,
                    text: name,
                    anchor: meet(r, strip),
                })
            }
            TipKey::PlsRow(i) => {
                let view = self.pls_list_rect()?;
                let r = self.playlists.row_rect(view, i);
                let info = self.playlists.get(i)?;
                let (name, count) = (info.name.clone(), info.items.to_string());
                let locked = info.locks & host::PLS_LOCKED != 0;
                let cw = self.text_w(Face::Ui, 12.0, &count);
                let (_, room) = pltabs::list_label(r, cw, locked);
                (self.text_w(Face::Ui, 13.0, &name) > room).then_some(Over {
                    key,
                    text: name,
                    anchor: r,
                })
            }
            TipKey::StackTab(ref path, index) => {
                let solved = self.lay.solve(self.main_rect());
                let SolvedKind::Tabs { strip, tabs, .. } = &solved.find(path)?.kind else {
                    return None;
                };
                let (strip, r) = (*strip, *tabs.get(index)?);
                let slot = stack_slot(self.lay.root(), path, index)?;
                let title = dui::slot_title(&self.dui, slot);
                let (_, room) = stack_tab_label(r);
                let clipped = r.x < strip.x - 0.5 || r.right() > strip.right() + 0.5;
                (clipped || self.text_w(Face::Ui, 12.0, &title) > room).then_some(Over {
                    key,
                    text: title,
                    anchor: meet(r, strip),
                })
            }
            TipKey::Status(_) => {
                let bar = lay.status;
                let left = self.status_text().to_string();
                let right = self.status_right(lay.order.w > 0.0);
                let (gfx, bmp, scale) = (&mut self.gfx, &mut self.bmp, self.scale);
                let mut p = Painter::new(bmp, gfx, scale);
                let (side, r, text) = status::cut_at(&mut p, bar, &left, &right, x, y)?;
                Some(Over {
                    key: TipKey::Status(side),
                    text,
                    anchor: r,
                })
            }
            TipKey::Head(_) => {
                let head = self.playlist_head_rect()?;
                let list = self.playlist_rect()?;
                let (gfx, bmp, scale) = (&mut self.gfx, &mut self.bmp, self.scale);
                let mut p = Painter::new(bmp, gfx, scale);
                let mut measure = |face: Face, size: f32, s: &str| p.measure(face, size, s);
                let (k, r, name) = self.playlist.cut_head_at(head, list, x, y, &mut measure)?;
                Some(Over {
                    key: TipKey::Head(k),
                    text: name.to_string(),
                    anchor: meet(r, head),
                })
            }
            TipKey::Cell(_) => {
                let r = self.playlist_rect()?;
                let skin = self.skin;
                let (gfx, bmp, scale) = (&mut self.gfx, &mut self.bmp, self.scale);
                let mut p = Painter::new(bmp, gfx, scale);
                let mut measure = |face: Face, s: &str| p.measure(face, 13.0, s);
                let cut = self.playlist.cut_cell_at(r, x, y, &skin, &mut measure)?;
                Some(Over {
                    key: TipKey::Cell(cut.item),
                    text: cut.text,
                    anchor: meet(cut.rect, r),
                })
            }
        }
    }

    /// A text's width in logical px, as the paint measures it.
    fn text_w(&mut self, face: Face, size: f32, s: &str) -> f32 {
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        p.measure(face, size, s)
    }

    /// The tip that shows, drawn over everything: the shared bubble under its control (above it
    /// at the window's foot), held inside the window.
    /// Returns what it covers, its shadow included, for the hosted elements' cuts.
    pub(super) fn paint_tip(
        p: &mut Painter,
        tip: &Tooltip<TipKey>,
        pal: &Palette,
        w: f32,
        h: f32,
    ) -> Option<Rect> {
        let o = tip.shown()?;
        let bubble = Bubble::tip(p, &o.text, o.anchor, w, h);
        bubble.draw(p, pal);
        Some(bubble.bounds())
    }

    /// The tip shown at the last full paint, as the hosted elements' cuts take it.
    pub(super) fn tip_cut(&self) -> Option<Rect> {
        self.tip_drawn.filter(|_| self.tip.shown().is_some())
    }

    /// The text of the tip that shows, for the tests.
    #[cfg(test)]
    pub(super) fn tip_shown(&self) -> Option<&str> {
        self.tip.shown().map(|o| o.text.as_str())
    }
}

/// The part of `a` inside `b` (`a` itself when they do not meet): a tab half past its strip is
/// anchored on what shows of it.
fn meet(a: Rect, b: Rect) -> Rect {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
    if x1 > x0 && y1 > y0 {
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    } else {
        a
    }
}

/// The slot of tab `index` of the tab stack at `path` (child indices from the root).
fn stack_slot<'a>(root: &'a Node, path: &[usize], index: usize) -> Option<&'a crate::layout::Slot> {
    let mut node = root;
    for &i in path {
        node = match node {
            Node::Split(sp) => sp.children.get(i)?,
            _ => return None,
        };
    }
    match node {
        Node::Tabs(t) => t.children.get(index),
        _ => None,
    }
}
