//! Tests of the backdrop behind the bars (L7): when the compositor is asked, which pixels of a
//! frame are marked for it, and that everything over the chrome stays opaque.

use super::*;
use crate::host::fake;
use mdshared_app::backdrop::Backdrop;
use mdshared_ui::frost::MARK;

/// A window system that answers as told and notes what it was asked.
struct Sys {
    shows: bool,
    takes: bool,
    asked: Vec<Backdrop>,
    looked: usize,
}

impl Sys {
    fn new() -> Sys {
        Sys {
            shows: true,
            takes: true,
            asked: Vec::new(),
            looked: 0,
        }
    }
}

impl System for Sys {
    fn available(&mut self) -> bool {
        self.looked += 1;
        self.shows
    }
    fn set(&mut self, b: Backdrop) -> bool {
        self.asked.push(b);
        self.takes || b == Backdrop::Off
    }
}

fn playlist(n: usize) {
    fake::with(|h| {
        h.pl = (1..=n)
            .map(|i| format!("{i}. Artist - Track {i}"))
            .collect();
        h.pl_selected = vec![false; n];
        h.pl_focus = -1;
        h.pl_playing = -1;
    });
}

/// A stopped 1100x700 app with a playlist, the look as `look` makes it, painted once.
fn frost_app(look: impl FnOnce(&mut crate::look::Look)) -> App {
    fake::reset();
    fake::fake_main_menus();
    playlist(30);
    let mut a = App::new(1.0, 1100, 700);
    look(&mut a.look);
    a.apply_look();
    a.refresh();
    a.pending.clear();
    a.mouse_move(0, 690, false);
    a.paint();
    a
}

/// The app focused and synced with a system that shows the backdrop, then painted.
fn frosted(look: impl FnOnce(&mut crate::look::Look)) -> (App, Sys) {
    let mut a = frost_app(look);
    let mut sys = Sys::new();
    a.set_focused(true);
    a.sync_frost(&mut sys);
    a.paint();
    (a, sys)
}

fn alpha(a: &App, x: f32, y: f32) -> u8 {
    let b = a.bitmap();
    let (x, y) = ((x * a.scale) as usize, (y * a.scale) as usize);
    b.pixels[(y * b.width as usize + x) * 4 + 3]
}

fn all_alphas(a: &App) -> Vec<u8> {
    let mut v: Vec<u8> = a
        .bitmap()
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| c[3])
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

#[test]
fn the_owners_look_asks_for_acrylic_behind_the_bars_and_the_art_pane() {
    let look = crate::look::Look::default();
    assert_eq!(look.backdrop, Backdrop::Acrylic);
    assert_eq!(look.reach, Reach::Side);
    let (a, sys) = frosted(|_| {});
    assert_eq!(sys.asked, vec![Backdrop::Acrylic]);
    assert!(a.frosted().is_some());
}

#[test]
fn the_bars_status_and_art_pane_are_marked_and_the_playlist_is_not() {
    let (a, _) = frosted(|_| {});
    let lay = a.geom();
    assert_eq!(alpha(&a, 300.0, 4.0), MARK, "the title bar");
    assert_eq!(alpha(&a, 300.0, lay.tool.cy()), MARK, "the toolbar");
    assert_eq!(alpha(&a, 300.0, lay.bars_end - 1.0), MARK, "the seek row");
    assert_eq!(alpha(&a, 300.0, lay.status.cy()), MARK, "the status bar");
    let art = a
        .lay
        .element_rect(a.main_rect(), "album-art")
        .expect("an art pane");
    assert_eq!(alpha(&a, art.cx(), art.cy()), MARK, "the art pane");
    let pl = a.playlist_rect().expect("a playlist");
    assert_eq!(
        alpha(&a, pl.cx(), pl.cy()),
        255,
        "the playlist stays opaque"
    );
    // Every other pixel is opaque: the compositor honours each pixel's alpha.
    assert_eq!(all_alphas(&a), vec![MARK, 255]);
    // The areas the window keys out cover the marks.
    let (_, areas) = a.frosted().expect("frosted");
    assert!(
        areas
            .iter()
            .any(|r| r.0 == 0 && r.1 == 0 && r.3 as f32 == lay.bars_end)
    );
}

#[test]
fn reaching_the_bars_only_leaves_the_art_pane_opaque() {
    let (a, _) = frosted(|l| l.reach = Reach::Bars);
    let lay = a.geom();
    let art = a
        .lay
        .element_rect(a.main_rect(), "album-art")
        .expect("an art pane");
    assert_eq!(alpha(&a, art.cx(), art.cy()), 255);
    assert_eq!(alpha(&a, 300.0, lay.tool.cy()), MARK);
}

#[test]
fn with_the_backdrop_off_nothing_is_asked_or_marked() {
    let mut a = frost_app(|l| l.backdrop = Backdrop::Off);
    let mut sys = Sys::new();
    a.set_focused(true);
    a.sync_frost(&mut sys);
    a.paint();
    assert!(sys.asked.is_empty() && sys.looked == 0, "one comparison");
    assert!(a.frosted().is_none());
    assert_eq!(all_alphas(&a), vec![255]);
}

#[test]
fn unfocused_or_where_the_system_has_none_the_bars_are_solid() {
    // Not focused: asked for, but drawn flat, as Windows' own backdrop goes flat.
    let mut a = frost_app(|_| {});
    let mut sys = Sys::new();
    a.sync_frost(&mut sys);
    a.paint();
    assert!(a.frosted().is_none());
    assert_eq!(all_alphas(&a), vec![255]);
    // Focused again: frosted, and the whole frame drawn again.
    a.dirty = false;
    a.set_focused(true);
    a.sync_frost(&mut sys);
    assert!(a.dirty);
    a.paint();
    assert!(a.frosted().is_some());
    // Losing it puts the flat colours back.
    a.set_focused(false);
    a.sync_frost(&mut sys);
    a.paint();
    assert!(a.frosted().is_none());
    assert_eq!(all_alphas(&a), vec![255]);
    // A system with no backdrop (Windows 10, Wine, transparency off): nothing is asked.
    let mut a = frost_app(|_| {});
    let mut none = Sys::new();
    none.shows = false;
    a.set_focused(true);
    a.sync_frost(&mut none);
    a.paint();
    assert!(none.asked.is_empty());
    assert!(a.frosted().is_none());
    // One that refuses: asked, then put back to Off.
    let mut a = frost_app(|_| {});
    let mut refuses = Sys::new();
    refuses.takes = false;
    a.set_focused(true);
    a.sync_frost(&mut refuses);
    assert_eq!(refuses.asked, vec![Backdrop::Acrylic, Backdrop::Off]);
    assert!(a.frosted().is_none());
}

#[test]
fn choosing_another_backdrop_asks_for_it_and_off_takes_it_away() {
    let (mut a, mut sys) = frosted(|_| {});
    a.look.backdrop = Backdrop::Mica;
    a.apply_look();
    a.sync_frost(&mut sys);
    a.look.backdrop = Backdrop::Off;
    a.apply_look();
    a.sync_frost(&mut sys);
    a.paint();
    assert_eq!(
        sys.asked,
        vec![Backdrop::Acrylic, Backdrop::Mica, Backdrop::Off]
    );
    assert!(a.frosted().is_none());
    assert_eq!(all_alphas(&a), vec![255]);
}

#[test]
fn a_menu_over_the_bars_and_the_look_dialog_stay_opaque() {
    let (mut a, mut sys) = frosted(|_| {});
    let lay = a.geom();
    let (x, y) = (lay.order.cx() as i32, lay.order.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.sync_frost(&mut sys);
    a.paint();
    let m = a.menu.as_ref().expect("the order menu").rect();
    assert_eq!(alpha(&a, m.cx(), m.y + 6.0), 255, "the menu");
    assert_eq!(
        alpha(&a, lay.order.cx(), lay.order.cy()),
        255,
        "its joined tab"
    );
    assert_eq!(alpha(&a, 40.0, lay.tool.cy()), MARK, "the rest of the bar");
    a.menu = None;
    a.open_look();
    a.paint();
    let c = a.look_form.as_ref().expect("the dialog").rect();
    assert_eq!(alpha(&a, c.cx(), c.y + 20.0), 255, "the dialog's card");
}

#[test]
fn with_cards_the_gaps_and_the_cards_corners_show_it_and_the_cards_do_not() {
    let (a, _) = frosted(|l| {
        l.depth = crate::theme::Depth::Cards;
        l.reach = Reach::Bars;
    });
    let mut cards = Vec::new();
    super::leaves(&a.lay.solve(a.main_rect()), &mut cards);
    let first = cards[0];
    // The gap at the window's side, and between the first card and the next.
    assert_eq!(alpha(&a, 2.0, first.cy()), MARK, "the side gap");
    assert_eq!(
        alpha(&a, first.right() + 3.0, first.cy()),
        MARK,
        "between cards"
    );
    assert_eq!(alpha(&a, first.cx(), first.cy()), 255, "inside a card");
    // The very corner pixel of a card is rounded off to the bars' tone: chrome.
    assert_eq!(alpha(&a, first.x, first.y), MARK, "a rounded corner");
    assert_eq!(all_alphas(&a), vec![MARK, 255]);
}

#[test]
fn at_150_percent_the_marks_are_in_device_pixels() {
    fake::reset();
    playlist(30);
    let mut a = App::new(1.5, 1650, 1050);
    a.apply_look();
    a.refresh();
    let mut sys = Sys::new();
    a.set_focused(true);
    a.sync_frost(&mut sys);
    a.paint();
    let lay = a.geom();
    assert_eq!(alpha(&a, 300.0, lay.bars_end - 0.7), MARK);
    assert_eq!(alpha(&a, 300.0, lay.bars_end + 0.7), 255);
}

#[test]
fn with_cards_the_art_pane_is_frosted_too() {
    let (a, _) = frosted(|l| l.depth = crate::theme::Depth::Cards);
    let art = a
        .lay
        .element_rect(a.main_rect(), "album-art")
        .expect("an art pane");
    assert_eq!(alpha(&a, art.cx(), art.cy()), MARK, "the art card");
    let pl = a.playlist_rect().expect("a playlist");
    assert_eq!(alpha(&a, pl.cx(), pl.cy()), 255, "the playlist's card");
}

#[test]
fn the_bars_tone_inside_a_card_away_from_its_corners_stays_opaque() {
    // A card of 20x20 device px filled with the bars' tone everywhere (as Layout Editing Mode's
    // chips are, inside a card), all of it marked: only its 4 px corners stay chrome.
    let bar = [27, 27, 27];
    let mut bmp = mdshared_text::Bitmap::new(20, 20);
    for px in bmp.pixels.chunks_mut(4) {
        px.copy_from_slice(&[bar[2], bar[1], bar[0], MARK]);
    }
    super::unmark_card(&mut bmp, (0, 0, 20, 20), (0, 0, 20, 20), bar, 4);
    let a = |x: usize, y: usize| bmp.pixels[(y * 20 + x) * 4 + 3];
    assert_eq!(a(0, 0), MARK, "a corner");
    assert_eq!(a(19, 19), MARK, "the opposite corner");
    assert_eq!(a(3, 3), MARK, "the corner square's last pixel");
    assert_eq!(a(10, 10), 255, "the middle");
    assert_eq!(a(10, 0), 255, "the top edge between the corners");
    assert_eq!(a(4, 0), 255, "just past a corner");
}

#[test]
fn another_scheme_while_frosted_keys_another_colour_and_repaints() {
    let (mut a, mut sys) = frosted(|_| {});
    let dark = *a.frosted().expect("frosted").0;
    a.look.base.scheme = mdshared_ui::appearance::Scheme::Light;
    a.apply_look();
    a.paint();
    a.dirty = false;
    a.sync_frost(&mut sys);
    assert!(a.dirty, "the whole frame again");
    assert_ne!(*a.frosted().expect("frosted").0, dark);
    assert_eq!(
        sys.asked,
        vec![Backdrop::Acrylic],
        "nothing new asked of the system"
    );
}
