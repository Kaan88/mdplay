//! The backdrop behind the bars (L7, D-034): Windows 11's Mica or Acrylic showing through the
//! title bar, the toolbar's rows, the status bar and, as the look says, the album art pane, as
//! the prototype's `.chrome` and `data-reach="side"` have it. With the Cards depth the gaps
//! between the cards are the bars' tone too, and show it as well.
//!
//! The drawing is shared `frost`: the frame is drawn exactly as without a backdrop, the chrome's
//! pixels are marked once the chrome is drawn and before any popup goes over it, and as the frame
//! goes to the window the marked pixels have their flat colour taken out again (win.rs). The
//! menus, the Look dialog and the panes stay opaque. When the compositor is asked for what is
//! `Frost`'s: only while the look names a backdrop, the system shows one, and the window has
//! the keyboard. Nothing here runs at rest; with the backdrop Off a sync is one comparison.

use super::*;
use mdshared_app::backdrop::Backdrop;
use mdshared_ui::frost::{self, Key, System};

/// The window system as `Frost::sync` sees it, noting what it last set: refused, the window is
/// left with none (`Frost` then asks for Off).
struct Seen<'a> {
    inner: &'a mut dyn System,
    last: Option<Backdrop>,
}

impl System for Seen<'_> {
    fn available(&mut self) -> bool {
        self.inner.available()
    }
    fn set(&mut self, backdrop: Backdrop) -> bool {
        let took = self.inner.set(backdrop);
        self.last = Some(if took { backdrop } else { Backdrop::Off });
        took
    }
}

/// A device-px rectangle of the frame: x0, y0, x1, y1.
pub type Area = (usize, usize, usize, usize);

/// What the backdrop needs of a frame, worked out before it is painted.
pub(super) struct Chrome {
    /// Whether the chrome is frosted this frame.
    pub on: bool,
    /// The chrome's rectangles (logical px): the bars above the panes, the status bar and, as
    /// the look says, the album art pane.
    pub rects: Vec<Rect>,
    /// With the Cards depth: the area the cards stand in, whose gaps are chrome, and each card
    /// (logical px), opaque but for the bars' tone left in its rounded-off corners.
    pub cards: Option<(Rect, Vec<Rect>)>,
    pub opaque_banner: Option<Rect>,
    /// With the whole window frosted: the panes (logical px), keyed with their own, heavier veil
    /// (`App::frosted_panes`). With Cards these are the cards, left marked.
    pub panes: Vec<Rect>,
    /// With the whole window frosted: the pane showing the playlist, keyed with a veil of its own
    /// (`App::frosted_playlist`); one of the cards with Cards.
    pub playlist: Vec<Rect>,
    /// Styled, visible hosted pane bodies and their card bounds, kept opaque to match the SDK.
    pub opaque_hosts: Vec<(Rect, Rect)>,
    /// Hosted elements the backdrop shows through (D-265): their panes are keyed as any other.
    pub glass: Vec<dui::Glass>,
    /// The bars' tone, what a card's rounded-off corner is filled with.
    pub bar: Rgb,
    /// A card's corner radius (logical px): only within that of each corner is the bars' tone
    /// the rounding's.
    pub radius: f32,
}

/// The keyed colours already worked out, for each key in use (D-263): a frame has few colours, and
/// taking one off its key is three divisions. Direct-mapped, by the colour.
#[derive(Default)]
pub(super) struct KeyCache(Vec<(Key, Slots)>);

/// A drawn colour and the one it is sent as, by slot.
type Slots = Box<[(u32, u32)]>;

const KEY_SLOTS_LOG2: u32 = 12;

impl KeyCache {
    fn slots(&mut self, key: &Key) -> &mut [(u32, u32)] {
        let at = self
            .0
            .iter()
            .position(|(k, _)| k == key)
            .unwrap_or_else(|| {
                // The bars', the panes' and the playlist's; an old look's go.
                if self.0.len() >= 3 {
                    self.0.remove(0);
                }
                self.0
                    .push((*key, vec![(0, 0); 1 << KEY_SLOTS_LOG2].into_boxed_slice()));
                self.0.len() - 1
            });
        &mut self.0[at].1
    }

    /// The shared `frost::key_out`, pixel for pixel.
    fn key_out(&mut self, key: &Key, pixels: &mut [u32], stride: usize, rect: Area) {
        if stride == 0 {
            return;
        }
        let rows = pixels.len() / stride;
        let (x0, x1) = (rect.0.min(stride), rect.2.min(stride));
        let (y0, y1) = (rect.1.min(rows), rect.3.min(rows));
        if x0 >= x1 {
            return;
        }
        let slots = self.slots(key);
        let mark = u32::from(frost::MARK) << 24;
        // A marked pixel is never 0, so an empty slot is no colour's.
        let mut last = (0, 0);
        for y in y0..y1 {
            for px in &mut pixels[y * stride + x0..y * stride + x1] {
                if *px & 0xff00_0000 != mark {
                    continue;
                }
                if *px != last.0 {
                    let slot = &mut slots
                        [(px.wrapping_mul(0x9E37_79B1) >> (32 - KEY_SLOTS_LOG2)) as usize];
                    if slot.0 != *px {
                        *slot = (*px, key.apply(*px));
                    }
                    last = *slot;
                }
                *px = last.1;
            }
        }
    }
}

impl App {
    /// The window gained or lost the keyboard: the backdrop shows only while it has it, as
    /// Windows' own does.
    /// `sync_frost` then repaints if what is frosted changed.
    pub fn set_focused(&mut self, on: bool) {
        self.focused = on;
    }

    /// Whether the window has the keyboard, as last told.
    #[cfg(test)]
    pub fn focused(&self) -> bool {
        self.focused
    }

    /// Brings what the compositor was asked for in line with the look, the focus and the
    /// palette (shared `Frost::sync`); the whole frame is drawn again when the chrome changed.
    /// One comparison while the backdrop is Off and was.
    pub fn sync_frost(&mut self, sys: &mut dyn System) {
        if !self.frost.concerns(self.skin.backdrop) {
            return;
        }
        let mut seen = Seen {
            inner: sys,
            last: None,
        };
        if self
            .frost
            .sync(self.skin.backdrop, self.focused, &self.skin.pal, &mut seen)
        {
            self.dirty = true;
        }
        // What the compositor now has, whether or not the window has the keyboard (D-057).
        if let Some(b) = seen.last {
            let on = b != Backdrop::Off;
            if on != self.alpha_window {
                self.alpha_window = on;
                self.dirty = true;
                // At once, before the frame the compositor shows with the backdrop: a live
                // element would show it through for that frame (D-057).
                if self.dui.any() {
                    self.dui.set_opaque(on);
                }
            }
        }
    }

    /// Whether the compositor honours every pixel's alpha (a backdrop is set on the window,
    /// shown or not): a hosted element's own window must then be opaque (D-057).
    #[cfg(test)]
    pub fn alpha_window(&self) -> bool {
        self.alpha_window
    }

    /// The key and the frosted areas of the last frame, for the window to take out as it copies
    /// the frame; None while the chrome is not frosted.
    pub fn frosted(&self) -> Option<(&Key, &[Area])> {
        self.frost.key().map(|k| (k, self.frost.areas.as_slice()))
    }

    /// The panes' key and areas with the whole window frosted: the page colour taken out, with a
    /// veil that lets through `pane_frost` percent of what the bars let through. None otherwise.
    pub fn frosted_panes(&self) -> Option<(Key, &[Area])> {
        self.pane_layer(&self.frost_panes, self.skin.pane_frost)
    }

    /// The playlist's pane's key and areas with the whole window frosted, as `frosted_panes`
    /// with `playlist_frost` percent: at 0 the page colour, solid. None otherwise.
    pub fn frosted_playlist(&self) -> Option<(Key, &[Area])> {
        self.pane_layer(&self.frost_playlist, self.skin.playlist_frost)
    }

    /// The areas the window sends keyed (device px): the bars' and, of the panes and the
    /// playlist, those outside them (with Cards the cards lie in the bars' area). Each pixel is
    /// in one area, sent once.
    pub fn frost_sends(&self) -> Vec<Area> {
        let bars = self.frosted().map_or(&[][..], |(_, a)| a);
        let all: Vec<Area> = bars
            .iter()
            .chain(
                [self.frosted_panes(), self.frosted_playlist()]
                    .into_iter()
                    .flatten()
                    .flat_map(|(_, a)| a.iter()),
            )
            .copied()
            .collect();
        let within = |p: &Area, b: &Area| b.0 <= p.0 && b.1 <= p.1 && p.2 <= b.2 && p.3 <= b.3;
        // An area inside another (the art card, the cards, in the cards' area) goes with it.
        all.iter()
            .enumerate()
            .filter(|(i, p)| {
                !all.iter()
                    .enumerate()
                    .any(|(j, b)| j != *i && within(p, b) && (p != &b || j < *i))
            })
            .map(|(_, p)| *p)
            .collect()
    }

    /// Keys `buf`, the frame's pixels of `area` (device px, inside the frame) copied out as they
    /// were drawn, rows of its width: each marked pixel with its layer's key, once. A pane's or
    /// the playlist's pixels take theirs, but for the bars' tone the rounding left in a card's
    /// corners, which is the bars' as are the rest.
    pub fn key_sent(&self, area: Area, buf: &mut [u32]) {
        self.key_layers(area, buf);
        self.clear_under_glass(area, buf);
    }

    /// `key_sent` as if no element let the backdrop through.
    pub(super) fn key_layers(&self, area: Area, buf: &mut [u32]) {
        let Some((bars, _)) = self.frosted() else {
            return;
        };
        let (w, h) = (area.2 - area.0, area.3 - area.1);
        let local = |r: &Area| {
            frost::overlap(*r, area)
                .map(|o| (o.0 - area.0, o.1 - area.1, o.2 - area.0, o.3 - area.1))
        };
        let layers: Vec<(Key, &[Area])> = [self.frosted_panes(), self.frosted_playlist()]
            .into_iter()
            .flatten()
            .collect();
        let holes: Vec<Area> = layers
            .iter()
            .flat_map(|(_, rs)| rs.iter().filter_map(local))
            .collect();
        let cache = &mut *self.key_cache.borrow_mut();
        key_outside(cache, bars, buf, w, h, &holes);
        for (key, rs) in &layers {
            for r in rs.iter().filter_map(local) {
                cache.key_out(key, buf, w, r);
            }
        }
        let c = self.frost_corner;
        let [r0, g0, b0] = self.skin.pal.bar;
        let bar = (u32::from(r0) << 16) | (u32::from(g0) << 8) | u32::from(b0);
        let mark = u32::from(frost::MARK) << 24;
        let stride = self.bmp.width as usize;
        for d in &self.frost_cards {
            if self.frost.areas.contains(d) {
                continue;
            }
            // A frosted child can occupy only part of a tab-stack card (for example,
            // album art below its tab strip). Those pixels already use the bars' key.
            let bar_children: Vec<_> = self
                .frost
                .areas
                .iter()
                .filter(|r| r.0 >= d.0 && r.1 >= d.1 && r.2 <= d.2 && r.3 <= d.3)
                .collect();
            let pane = layers
                .iter()
                .find(|(_, rs)| rs.contains(d))
                .map(|(key, _)| key);
            let (cw, ch) = (
                c.min(d.2.saturating_sub(d.0)),
                c.min(d.3.saturating_sub(d.1)),
            );
            let (right, foot) = (d.2.saturating_sub(cw), d.3.saturating_sub(ch));
            for (x, y) in [(d.0, d.1), (right, d.1), (d.0, foot), (right, foot)] {
                let Some(s) = frost::overlap((x, y, x + cw, y + ch), area) else {
                    continue;
                };
                for y in s.1..s.3 {
                    for x in s.0..s.2 {
                        if bar_children
                            .iter()
                            .any(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3)
                        {
                            continue;
                        }
                        let o = (y * stride + x) * 4;
                        let v = u32::from_le_bytes(
                            self.bmp.pixels[o..o + 4].try_into().expect("pixel"),
                        );
                        if v & 0xff00_0000 != mark {
                            continue;
                        }
                        let coverage = card_coverage(
                            (d.0 as i32, d.1 as i32, d.2 as i32, d.3 as i32),
                            super::card_radius(&self.skin) * self.scale,
                            x as i32,
                            y as i32,
                        );
                        if coverage < 1.0 {
                            let inner = pane.map_or(v | 0xff00_0000, |key| key.apply(v));
                            buf[(y - area.1) * w + (x - area.0)] =
                                mix_premultiplied(inner, bars.apply(v), 1.0 - coverage);
                        } else if pane.is_some() && v & 0xffffff == bar {
                            buf[(y - area.1) * w + (x - area.0)] = bars.apply(v);
                        }
                    }
                }
            }
        }
    }

    /// Under an element the backdrop shows through (D-265) the frame is clear, whatever was drawn
    /// there (a bar's shadow): the element's window, its background the page colour at the pane's
    /// veil, is the veil. Not where a popup is cut out of that window, which shows the frame.
    /// The popups' shadows drawn there go too where they lie over the element (D-267).
    fn clear_under_glass(&self, area: Area, buf: &mut [u32]) {
        if self.glass.is_empty() {
            return;
        }
        let of = |[x, y, w, h]: [i32; 4]| {
            let u = |v: i32| v.max(0) as usize;
            (u(x), u(y), u(x + w), u(y + h))
        };
        let mark = u32::from(frost::MARK) << 24;
        let stride = self.bmp.width as usize;
        for g in &self.glass {
            let Some(s) = frost::overlap(of(g.at), area) else {
                continue;
            };
            let cuts: Vec<Area> = self
                .glass_covers()
                .into_iter()
                .filter_map(|r| frost::overlap(of(r), s))
                .collect();
            for y in s.1..s.3 {
                for x in s.0..s.2 {
                    let o = (y * stride + x) * 4;
                    let v =
                        u32::from_le_bytes(self.bmp.pixels[o..o + 4].try_into().expect("pixel"));
                    if (self.shade.works() || v & 0xff00_0000 == mark)
                        && !cuts
                            .iter()
                            .any(|c| x >= c.0 && x < c.2 && y >= c.1 && y < c.3)
                    {
                        buf[(y - area.1) * (area.2 - area.0) + (x - area.0)] = 0;
                    }
                }
            }
        }
    }

    /// The toolkit painter accepts one key. Resolve the moving menu footprint where
    /// mdplay uses separate pane veils and card corner coverage.
    pub(super) fn prepare_menu_layers(&mut self, menu_t: f32) {
        if self.frost_panes.is_empty() && self.frost_playlist.is_empty() {
            return;
        }
        let area = Rect::new(0.0, 0.0, self.w, self.h);
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        let mut bounds = self.moving.ghost.as_ref().and(self.moving.ghost_at);
        if menu_t < 1.0
            && let Some(menu) = &mut self.menu
        {
            menu.place_in(&mut p, area);
            bounds = Some(menu.drawn_bounds());
        }
        for cascade in self
            .ctx
            .iter_mut()
            .chain(self.edit_menu.iter_mut().map(|(c, _)| c))
        {
            if self.moving.anim.animates() && (menu_t < 1.0 || cascade.levels() > 1) {
                cascade.layout(&mut p, area);
                for level in 0..cascade.levels() {
                    if let Some(menu) = cascade.menu(level) {
                        let r = menu.drawn_bounds();
                        bounds = Some(bounds.map_or(r, |prev| hull(prev, r)));
                    }
                }
            }
        }
        if let Some(r) = bounds {
            self.resolve_menu_layers(r.inset(-mdshared_ui::menu::MENU_DROP - 1.0 / self.scale));
        }
    }

    /// Decode a popup footprint before blending when bars and panes use different keys.
    /// Keep alpha 254 reserved for chrome that still needs keying at presentation.
    pub(super) fn resolve_menu_layers(&mut self, bounds: Rect) {
        if self.frost_panes.is_empty() && self.frost_playlist.is_empty() {
            return;
        }
        let p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        let (x0, y0, x1, y1) = p.dev_rect(bounds);
        let Some(area) = frost::overlap(
            (
                x0.max(0) as usize,
                y0.max(0) as usize,
                x1.max(0) as usize,
                y1.max(0) as usize,
            ),
            (0, 0, self.bmp.width as usize, self.bmp.height as usize),
        ) else {
            return;
        };
        let (x, y, right, bottom) = area;
        let stride = self.bmp.width as usize * 4;
        let range = |row| row * stride + x * 4..row * stride + right * 4;
        let mut pixels: Vec<_> = (y..bottom)
            .flat_map(|row| {
                self.bmp.pixels[range(row)]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .copied()
                    .map(u32::from_le_bytes)
            })
            .collect();
        self.key_layers(area, &mut pixels);
        // What lies over an element is taken off the pane's tone, which stays (D-267).
        if !self.shade.works() {
            self.clear_under_glass(area, &mut pixels);
        }
        if !self.glass.is_empty() {
            self.glass_cuts = Some(self.popup_cuts());
        }
        for (row, decoded) in (y..bottom).zip(pixels.chunks_exact(right - x)) {
            for (dst, pixel) in self.bmp.pixels[range(row)]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(decoded)
            {
                *dst = pixel.to_le_bytes();
            }
        }
        frost::finish_premultiplied(
            &mut self.bmp,
            (x as i32, y as i32, right as i32, bottom as i32),
        );
    }

    /// Areas keyed against the page colour, letting through `percent` of what the bars do.
    fn pane_layer<'a>(&self, areas: &'a [Area], percent: u8) -> Option<(Key, &'a [Area])> {
        if areas.is_empty() {
            return None;
        }
        self.frost.key()?;
        Some((
            Key::new(self.skin.pal.page, pane_veil(self.skin.backdrop, percent)),
            areas,
        ))
    }

    /// The veil of the pane `element` is in when the backdrop is on the whole window, as `chrome`
    /// has it: the album art's pane is the bars'. For one behind another tab, as with its tab in
    /// front.
    pub(super) fn hosted_veil(&self, element: &str) -> u8 {
        let main = self.main_rect();
        let mut lay = self.lay.clone();
        for (path, i) in self.lay.tabs_holding(element) {
            lay.set_active(&path, i);
        }
        let mut panes = Vec::new();
        leaves(&lay.solve(main), &mut panes);
        let pane_of = |e: &str| {
            let r = lay.element_rect(main, e)?;
            panes.iter().position(|p| centre_in(p, &r))
        };
        let pane = pane_of(element);
        let percent = if pane.is_some() && pane == pane_of("album-art") {
            100
        } else if pane.is_some() && pane == pane_of(crate::playlist::ELEMENT) {
            self.skin.playlist_frost
        } else {
            self.skin.pane_frost
        };
        pane_veil(self.skin.backdrop, percent)
    }

    /// What the backdrop needs of the frame about to be drawn in `lay`.
    pub(super) fn chrome(&self, lay: &Lay) -> Chrome {
        let on = self.frost.key().is_some();
        let mut rects = Vec::new();
        let mut cards = None;
        let mut panes = Vec::new();
        let mut playlist = Vec::new();
        let mut opaque_hosts = Vec::new();
        let mut glass = Vec::new();
        if on {
            rects.push(Rect::new(0.0, 0.0, self.w, lay.bars_end));
            rects.push(Rect::new(0.0, lay.status.y, self.w, self.h - lay.status.y));
            // The panes' area: inside the cards' margins, under Layout Editing Mode's banner.
            let main = self.main_rect();
            let mut art = if matches!(self.skin.reach, Reach::Side | Reach::Window) {
                self.lay.element_rect(main, "album-art")
            } else {
                None
            };
            // With the whole window, every pane but the art's; the art's (its slot, or the tab
            // stack it shows in, tabs and all) is the bars', so no pixel is in two layers.
            let whole = self.skin.reach == Reach::Window && !self.editing;
            if whole {
                let solved = self.lay.solve(main);
                leaves(&solved, &mut panes);
                if let Some(a) = art
                    && let Some(i) = panes.iter().position(|r| centre_in(r, &a))
                {
                    art = Some(panes.remove(i));
                }
                // The pane the playlist shows in (a slot, or the tab stack it is the tab of).
                if let Some(pl) = self.lay.element_rect(main, crate::playlist::ELEMENT)
                    && let Some(i) = panes.iter().position(|r| centre_in(r, &pl))
                {
                    playlist.push(panes.remove(i));
                }
                if !self.modal_form_open() && dui::has_slot(self.lay.root()) {
                    let mut hosted = Vec::new();
                    dui::wants(self.lay.root(), &solved, &mut hosted);
                    for w in &hosted {
                        // As see-through as the pane it is in: the art's is the bars'.
                        let percent = if playlist.iter().any(|r| centre_in(r, &w.rect)) {
                            self.skin.playlist_frost
                        } else if panes.iter().any(|r| centre_in(r, &w.rect)) {
                            self.skin.pane_frost
                        } else {
                            100
                        };
                        if let Some(g) = self.glass_of(w, pane_veil(self.skin.backdrop, percent)) {
                            glass.push(g);
                        } else if self.look.hosted_panel_style
                            && w.shown
                            && !self.dui.has_failed(&w.element)
                        {
                            opaque_hosts.push((w.rect, w.card));
                        }
                    }
                }
            }
            if let Some(r) = art {
                rects.push(r);
            }
            if self.skin.depth == Depth::Cards {
                let mut all = Vec::new();
                leaves(&self.lay.solve(main), &mut all);
                cards = Some((
                    Rect::new(0.0, lay.bars_end, self.w, lay.status.y - lay.bars_end),
                    all,
                ));
            }
        }
        Chrome {
            on,
            rects,
            cards,
            opaque_banner: (on && self.editing && self.skin.depth == Depth::Cards)
                .then(|| self.banner_rect()),
            panes,
            playlist,
            opaque_hosts,
            glass,
            bar: self.skin.pal.bar,
            radius: card_radius(&self.skin),
        }
    }
}

/// Whether the centre of `inner` lies in `r`.
fn centre_in(r: &Rect, inner: &Rect) -> bool {
    let (x, y) = (inner.cx(), inner.cy());
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

/// Keys with `key` the marked pixels of `buf` (rows of `w`, `h` of them) outside every one of
/// `holes` (rectangles of `buf`): the rest of the area is cut into bands at the holes' edges, and
/// each band's spans between them keyed.
fn key_outside(
    cache: &mut KeyCache,
    key: &Key,
    buf: &mut [u32],
    w: usize,
    h: usize,
    holes: &[Area],
) {
    let mut ys: Vec<usize> = vec![0, h];
    for r in holes {
        ys.extend([r.1.min(h), r.3.min(h)]);
    }
    ys.sort_unstable();
    ys.dedup();
    for band in ys.windows(2) {
        let (y0, y1) = (band[0], band[1]);
        let mut spans: Vec<(usize, usize)> = holes
            .iter()
            .filter(|r| r.1 <= y0 && r.3 >= y1)
            .map(|r| (r.0, r.2))
            .collect();
        spans.sort_unstable();
        let mut x = 0;
        for (a, b) in spans {
            if a > x {
                cache.key_out(key, buf, w, (x, y0, a, y1));
            }
            x = x.max(b);
        }
        if x < w {
            cache.key_out(key, buf, w, (x, y0, w, y1));
        }
    }
}

/// The veil of a pane letting through `percent` of what the bars do over `backdrop`.
pub(super) fn pane_veil(backdrop: mdshared_app::backdrop::Backdrop, percent: u8) -> u8 {
    let through = 255 - u32::from(frost::veil(backdrop));
    let through = through * u32::from(percent.min(100)) / 100;
    (255 - through) as u8
}

/// Every pane (a slot, or a tab stack as a whole) of a solve: the cards.
pub(super) fn leaves(s: &Solved, out: &mut Vec<Rect>) {
    match &s.kind {
        SolvedKind::Split { children, .. } => children.iter().for_each(|c| leaves(c, out)),
        _ => out.push(s.rect),
    }
}

/// Marks the chrome of a frame just drawn (and nothing over it yet) for the window to key out,
/// and returns where it lies in device px. Nothing is marked while the chrome is not frosted.
pub(super) fn mark_chrome(p: &mut Painter, c: &Chrome) -> Marked {
    mark_chrome_within(p, c, (0, 0, i32::MAX, i32::MAX))
}

/// Where a frame's chrome was marked, device px: the bars' areas, and the panes' (keyed apart).
#[derive(Default)]
pub(super) struct Marked {
    pub bars: Vec<Area>,
    pub panes: Vec<Area>,
    pub playlist: Vec<Area>,
    /// With Cards, the side of the square at each card's corner (device px) where the bars'
    /// tone is the rounding's; 0 otherwise.
    pub corner: usize,
    pub cards: Vec<Area>,
}

/// `mark_chrome` for the device px of `within` alone (x0, y0, x1, y1): what a whole paint marks
/// there, for a frame that repainted only that part (the spectrum's pane, D-040).
pub(super) fn mark_chrome_within(
    p: &mut Painter,
    c: &Chrome,
    within: (i32, i32, i32, i32),
) -> Marked {
    if !c.on {
        return Marked::default();
    }
    let cut = |d: (i32, i32, i32, i32)| {
        (
            d.0.max(within.0),
            d.1.max(within.1),
            d.2.min(within.2),
            d.3.min(within.3),
        )
    };
    let mut areas = Vec::new();
    let mut pane_areas = Vec::new();
    let mut playlist_areas = Vec::new();
    let mut corner_px = 0;
    let mut card_areas = Vec::new();
    let mark = |p: &mut Painter, r: Rect, to: &mut Vec<Area>| {
        let d = cut(p.dev_rect(r));
        frost::mark(p.bmp, d);
        let u = |v: i32| v.max(0) as usize;
        to.push((u(d.0), u(d.1), u(d.2), u(d.3)));
    };
    if let Some((area, cards)) = &c.cards {
        // The gaps: all of the area, then each card opaque again but for the bars' tone the
        // rounding left at its corners (a square of the radius and a pixel at each).
        mark(p, *area, &mut areas);
        let r = p.dev_rect(Rect::new(0.0, 0.0, c.radius, c.radius));
        let corner = (r.2 - r.0).max(0) + 1;
        corner_px = corner as usize;
        for card in cards {
            let d = p.dev_rect(*card);
            card_areas.push((
                d.0.max(0) as usize,
                d.1.max(0) as usize,
                d.2.max(0) as usize,
                d.3.max(0) as usize,
            ));
            // With the whole window frosted a card stays marked, keyed as a pane.
            if c.panes.contains(card) || c.playlist.contains(card) {
                continue;
            }
            let d = p.dev_rect(*card);
            unmark_card(p.bmp, d, cut(d), Some(c.bar), corner, c.radius * p.scale);
        }
    }
    // Then the bars and, as the look says, the art pane, whether it is a card or not.
    for r in &c.rects {
        mark(p, *r, &mut areas);
    }
    for r in &c.panes {
        mark(p, *r, &mut pane_areas);
    }
    for r in &c.playlist {
        mark(p, *r, &mut playlist_areas);
    }
    for (body, card) in &c.opaque_hosts {
        // Keep the page around the opaque child out of the key pass. Rounded corners and
        // the area outside the hosted body still take their usual backdrop.
        let d = p.dev_rect(*card);
        let body = cut(p.dev_rect(*body));
        unmark_card(p.bmp, d, body, None, corner_px as i32, c.radius * p.scale);
    }
    if let Some(banner) = c.opaque_banner {
        frost::finish_premultiplied(p.bmp, cut(p.dev_rect(banner)));
    }
    Marked {
        bars: areas,
        panes: pane_areas,
        playlist: playlist_areas,
        corner: corner_px,
        cards: card_areas,
    }
}

/// Interpolates premultiplied BGRA pixels without changing their alpha convention.
fn mix_premultiplied(inner: u32, outer: u32, outside: f32) -> u32 {
    let mut result = 0;
    for shift in [0, 8, 16, 24] {
        let a = ((inner >> shift) & 255) as f32;
        let b = ((outer >> shift) & 255) as f32;
        result |= ((a + (b - a) * outside).round() as u32) << shift;
    }
    result
}

/// Whether a device pixel is partially or wholly outside the card's rounded shape.
pub(super) fn card_coverage(d: (i32, i32, i32, i32), radius: f32, x: i32, y: i32) -> f32 {
    let radius = radius
        .max(0.0)
        .min((d.2 - d.0) as f32 / 2.0)
        .min((d.3 - d.1) as f32 / 2.0);
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    let dx = (d.0 as f32 + radius - x)
        .max(x - (d.2 as f32 - radius))
        .max(0.0);
    let dy = (d.1 as f32 + radius - y)
        .max(y - (d.3 as f32 - radius))
        .max(0.0);
    if dx <= 0.0 || dy <= 0.0 {
        1.0
    } else {
        (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)
    }
}

/// Makes the card opaque except for its rounded edge and bar-colored corner pixels.
/// Shadowed pixels outside the arc still belong to the backdrop.
/// Only the pixels inside `only` are touched.
fn unmark_card(
    bmp: &mut mdshared_text::Bitmap,
    d: (i32, i32, i32, i32),
    only: (i32, i32, i32, i32),
    bar: Option<Rgb>,
    corner: i32,
    radius: f32,
) {
    let (w, h) = (bmp.width as i32, bmp.height as i32);
    let (x0, x1) = (only.0.clamp(0, w) as usize, only.2.clamp(0, w) as usize);
    let (y0, y1) = (only.1.clamp(0, h) as usize, only.3.clamp(0, h) as usize);
    let stride = bmp.width as usize;
    let near = |v: i32, lo: i32, hi: i32| v < lo + corner || v >= hi - corner;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * stride + x) * 4;
            let px = &mut bmp.pixels[i..i + 4];
            let in_corner = near(x as i32, d.0, d.2) && near(y as i32, d.1, d.3);
            if !in_corner
                || (!bar.is_some_and(|bar| [px[2], px[1], px[0]] == bar)
                    && card_coverage(d, radius, x as i32, y as i32) >= 1.0)
            {
                px[3] = 255;
            }
        }
    }
}

/// The chrome of a frame keyed out and laid over a made-up backdrop (a diagonal of two colours),
/// as the window would show it: for the shots, which have no compositor. The frame's colours are
/// replaced; nothing else changes.
#[cfg(test)]
pub(super) fn preview(app: &mut App) {
    let dark = app.skin.pal.dark;
    let (w, h) = (app.bmp.width as usize, app.bmp.height as usize);
    let mut px: Vec<u32> = app
        .bmp
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    // As the window sends them: each area copied out of the frame and keyed (`key_sent`).
    let drawn = px.clone();
    for a in app.frost_sends() {
        let a = (a.0.min(w), a.1.min(h), a.2.min(w), a.3.min(h));
        if a.0 >= a.2 || a.1 >= a.3 {
            continue;
        }
        let mut buf: Vec<u32> = (a.1..a.3)
            .flat_map(|y| drawn[y * w + a.0..y * w + a.2].iter().copied())
            .collect();
        app.key_sent(a, &mut buf);
        let aw = a.2 - a.0;
        for (i, y) in (a.1..a.3).enumerate() {
            px[y * w + a.0..y * w + a.2].copy_from_slice(&buf[i * aw..(i + 1) * aw]);
        }
    }
    let bmp = &mut app.bmp;
    let (a0, b0): ([u32; 3], [u32; 3]) = if dark {
        ([0x1c, 0x3c, 0x64], [0x5a, 0x24, 0x52])
    } else {
        ([0xb4, 0xd2, 0xf0], [0xf0, 0xc4, 0xd8])
    };
    for y in 0..h {
        for x in 0..w {
            let v = px[y * w + x];
            let alpha = v >> 24;
            let t = ((x * 255 / w.max(1)) + (y * 255 / h.max(1))) as u32 / 2;
            let bg = [0, 1, 2].map(|i| (a0[i] * (255 - t) + b0[i] * t) / 255);
            let ch = |shift: u32, i: usize| {
                let c = (v >> shift) & 0xff;
                if alpha >= 254 {
                    c
                } else {
                    (c + bg[i] * (255 - alpha) / 255).min(255)
                }
            };
            let o = (y * w + x) * 4;
            bmp.pixels[o + 2] = ch(16, 0) as u8;
            bmp.pixels[o + 1] = ch(8, 1) as u8;
            bmp.pixels[o] = ch(0, 2) as u8;
            bmp.pixels[o + 3] = 255;
        }
    }
    // The background of an element the backdrop shows through, as its window lies over that.
    let page = app.skin.pal.page;
    for g in &app.glass {
        let [x, y, gw, gh] = g.at.map(|v| v.max(0) as usize);
        for y in y..(y + gh).min(h) {
            for x in x..(x + gw).min(w) {
                let o = (y * w + x) * 4;
                for (i, c) in [page[2], page[1], page[0]].into_iter().enumerate() {
                    let (c, a) = (u32::from(c), u32::from(g.alpha));
                    let under = u32::from(app.bmp.pixels[o + i]);
                    app.bmp.pixels[o + i] = ((c * a + under * (255 - a) + 127) / 255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "frost_tests.rs"]
mod tests;
