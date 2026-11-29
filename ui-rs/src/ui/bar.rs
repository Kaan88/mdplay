//! The main menu's bar in the window (L2, D-028): foobar2000's menus opened from their titles by
//! the pointer and the keyboard. The titles are `menubar::Bar`; an open title's menu is the
//! playlist menu's cascade (`ctx`), `bar_menu` naming the title it belongs to, so it is drawn,
//! pointed at, scrolled and keyed as that menu is.
//!
//! As Windows' own menu bars behave: a press on a title opens its menu, and while one is open
//! pointing at another title opens that one; Left and Right go to the neighbouring menu; Alt
//! alone puts the keyboard on the titles (and shows a hidden bar), F10 opens the first menu, Alt
//! with a title's letter opens that title's.

use super::*;

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
pub(super) const VK_F10: u32 = 0x79;

impl App {
    /// What the bar takes from the window now.
    pub(super) fn bar_space(&self) -> menubar::Space {
        // In the title bar mdplay draws, the bar's own row is the title bar's (L6).
        if self.titles_in_caption() {
            return menubar::Space::NONE;
        }
        self.bar.space(self.skin.menubar, self.bar_menu.is_some())
    }

    /// The window's places with the bar where the look puts it.
    pub(super) fn geom(&self) -> Lay {
        layout_with(
            self.w,
            self.h,
            self.bar_space(),
            Tools::of(&self.skin),
            self.caption_h(),
        )
    }

    /// The titles' rectangles as drawn now; empty while the bar is hidden.
    pub(super) fn title_rects(&self) -> Vec<Rect> {
        if self.titles_in_caption() {
            return self
                .bar
                .rects_from(caption::TITLES_X, 0.0, caption::CAPTION_H);
        }
        let lay = self.geom();
        let mut rects = self.bar.rects(
            self.skin.menubar,
            self.bar_menu.is_some(),
            lay.tool.y,
            lay.tool.h,
        );
        // The bar's own row is under the title bar mdplay draws.
        if self.skin.menubar != MenuBar::Toolbar {
            let top = self.caption_h();
            for r in &mut rects {
                r.y += top;
            }
        }
        rects
    }

    /// Measures the titles if they are not (the first paint, or the first after a new scale,
    /// which draws them with other hinting).
    pub(super) fn measure_bar(&mut self) {
        if self.bar.needs_measure() {
            let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
            self.bar.measure(&mut p);
        }
    }

    /// Asks for title `i`'s menu: any popup open closes (another title's too) and the shim builds
    /// this one when the actions run (`show_bar_menu`).
    pub(super) fn open_bar(&mut self, i: usize, keyboard: bool) {
        if i >= self.bar.len() {
            return;
        }
        self.close_context();
        self.menu = None;
        self.bar.focus = None;
        self.pending.push(Action::BarOpen { menu: i, keyboard });
        self.dirty = true;
    }

    /// Shows the menu the shim built for title `i` under its title, joined to it as the toolbar's
    /// menus are to theirs. False when the rows are not a menu or it is empty: the caller
    /// releases `generation`.
    pub fn show_bar_menu(
        &mut self,
        i: usize,
        generation: u32,
        rows: Vec<CtxRow>,
        keyboard: bool,
    ) -> bool {
        let Some(root) = ctxmenu::tree(&rows) else {
            return false;
        };
        // A key can open a menu before the first paint has measured the titles.
        self.measure_bar();
        // Set first: a hidden bar's row shows while its menu is open, and the title is placed there.
        let was = self.bar_menu.replace(i);
        let Some(title) = self.title_rects().get(i).copied() else {
            self.bar_menu = was;
            return false;
        };
        // Flush under its title whether or not the look joins menus, as the prototype hangs them.
        let Some(cascade) = ctxmenu::Cascade::new(root, title.x, title.bottom(), keyboard)
            .map(|c| c.with_look(self.skin.menu).around(title))
        else {
            self.bar_menu = was;
            return false;
        };
        self.ctx = Some(cascade);
        self.ctx_gen = generation;
        self.menu = None;
        // The menu in `ctx` is the bar's now: no other menu's routing may take its choice. The
        // shim's slot was refilled by this menu's build, so nothing of theirs is left to release.
        self.pls_menu = None;
        self.tool_menu = None;
        self.head_menu = None;
        self.pane_menu = false;
        self.dirty = true;
        true
    }

    /// Title `i`'s menu could not be shown (no rows, a failed build): a hidden bar stays in sight
    /// and, when the keyboard asked, the keyboard stays on that title, rather than all vanishing.
    pub fn bar_open_failed(&mut self, i: usize, keyboard: bool) {
        if i < self.bar.len() {
            // A pointer's open leaves no keyboard on the titles.
            self.bar.focus = keyboard.then_some(i);
            self.bar.shown = true;
            self.dirty = true;
        }
    }

    /// The bar's row appeared or went (Alt, a menu of a hidden bar, the Look's setting): the
    /// playlist's slot moved, so its rows and scroll are read again for the new height.
    pub(super) fn follow_bar_space(&mut self) {
        let row = self.bar_space().row;
        if row != self.bar_row {
            self.bar_row = row;
            self.reload_playlist();
        }
    }

    /// Whether a point is on the bar's own row (a click there keeps a bar Alt showed).
    pub(super) fn on_bar_row(&self, y: f32) -> bool {
        let top = self.caption_h();
        y >= top && y < top + self.bar_space().row
    }

    /// F10 as Windows' menu bars take it: an open popup closes, otherwise the first title's menu
    /// opens. False when there is no bar to open.
    pub(super) fn f10(&mut self) -> bool {
        if self.bar.is_empty() {
            return false;
        }
        if self.ctx.is_some() || self.menu.is_some() {
            self.close_context();
            self.close_menu();
            self.bar_leave();
        } else {
            self.open_bar(0, true);
        }
        self.dirty = true;
        true
    }

    /// The title under the pointer while a title's menu is open: another one opens its menu.
    pub(super) fn bar_menu_pointer(&mut self, x: f32, y: f32) -> bool {
        let Some(i) = self.bar_menu else {
            return false;
        };
        match menubar::title_at(&self.title_rects(), x, y) {
            Some(j) if j != i => {
                self.open_bar(j, false);
                true
            }
            _ => false,
        }
    }

    /// A press while a title's menu is open: on that title it closes the menu, on another it opens
    /// that one's. False when it is on no title.
    pub(super) fn bar_menu_press(&mut self, x: f32, y: f32) -> bool {
        let Some(i) = self.bar_menu else {
            return false;
        };
        match menubar::title_at(&self.title_rects(), x, y) {
            Some(j) if j == i => {
                self.close_context();
                true
            }
            Some(j) => {
                self.open_bar(j, false);
                true
            }
            None => false,
        }
    }

    /// Left and Right while a title's menu is open: to the neighbouring title's menu, unless Left
    /// closes a submenu or Right opens one. False when the cascade has the key.
    pub(super) fn bar_menu_key(&mut self, vk: u32) -> bool {
        let (Some(i), Some(c)) = (self.bar_menu, self.ctx.as_ref()) else {
            return false;
        };
        let n = self.bar.len().max(1);
        match vk {
            VK_LEFT if c.levels() == 1 => {
                self.open_bar((i + n - 1) % n, true);
                true
            }
            VK_RIGHT if !c.hover_opens_sub() => {
                self.open_bar((i + 1) % n, true);
                true
            }
            _ => false,
        }
    }

    /// A key while the keyboard is on the titles (after Alt) and no menu is open: Left and Right
    /// move along them, Down, Up and Enter open the one it is on, Escape leaves. None when the
    /// keyboard is not on the titles; Some(false) for a key that leaves them and goes on.
    pub(super) fn bar_focus_key(&mut self, vk: u32, mods: Mods) -> Option<bool> {
        let i = self.bar.focus?;
        let n = self.bar.len().max(1);
        match vk {
            VK_LEFT => self.bar.focus = Some((i + n - 1) % n),
            VK_RIGHT => self.bar.focus = Some((i + 1) % n),
            VK_DOWN | VK_UP | VK_RETURN => {
                self.open_bar(i, true);
                return Some(true);
            }
            VK_ESCAPE => self.bar_leave(),
            // Modifiers alone change nothing; a letter, a digit or an OEM key (a Turkish ö or
            // ı) arrives as its character, as in the right-click menu.
            0x10 | 0x11 | 0x12 | 0xA0..=0xA5 => return Some(true),
            0x30..=0x39 | 0x41..=0x5A | 0x60..=0x69 | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2
                if !mods.ctrl =>
            {
                return Some(true);
            }
            _ => {
                self.bar_leave();
                return Some(false);
            }
        }
        self.dirty = true;
        Some(true)
    }

    /// The typed character while the keyboard is on the titles: a title's letter opens its menu.
    pub(super) fn bar_focus_char(&mut self, ch: char) -> bool {
        if self.bar.focus.is_none() {
            return false;
        }
        if let Some(i) = self.bar.access(ch) {
            self.open_bar(i, true);
        }
        true
    }

    /// The keyboard leaves the titles; a hidden bar goes out of sight again.
    pub(super) fn bar_leave(&mut self) {
        let focused = self.bar.focus.take().is_some();
        let shown = std::mem::take(&mut self.bar.shown);
        if focused || shown {
            self.dirty = true;
        }
    }

    /// Alt with a character (`WM_SYSCHAR`): the title it names opens its menu. False when no
    /// title has that letter, or the Look dialog or the layout menu has the keyboard.
    pub fn alt_char(&mut self, ch: char) -> bool {
        if self.look_form.is_some() || self.palette.is_some() || self.edit_menu.is_some() {
            return false;
        }
        // A row drag holds the keyboard: Alt and a letter open nothing (and are not the system's).
        if self.row_dragging() || self.pls_dragging() {
            return true;
        }
        // A name being edited is kept, and the menu has the keys.
        self.rename_commit();
        let Some(i) = self.bar.access(ch) else {
            return false;
        };
        self.open_bar(i, true);
        true
    }

    /// Alt pressed and let go with nothing between: an open menu closes; otherwise the keyboard
    /// goes to the titles (a hidden bar shows) or leaves them. False when the bar has no titles or
    /// the Look dialog or the layout menu has the keyboard: the key is then the system's.
    pub fn alt_tap(&mut self) -> bool {
        if self.row_dragging() || self.pls_dragging() {
            return true;
        }
        // Alt keeps a name being edited, as an edit box losing the keyboard does.
        self.rename_commit();
        if self.look_form.is_some()
            || self.palette.is_some()
            || self.edit_menu.is_some()
            || self.bar.is_empty()
        {
            return false;
        }
        if self.ctx.is_some() || self.menu.is_some() {
            self.close_context();
            self.close_menu();
            self.bar_leave();
            return true;
        }
        if self.bar.focus.is_some() {
            self.bar_leave();
        } else {
            self.bar.focus = Some(0);
            self.bar.shown = true;
            self.dirty = true;
        }
        true
    }
}

#[cfg(test)]
mod tests;
