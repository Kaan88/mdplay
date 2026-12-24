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

#[test]
fn whole_window_backdrops_keep_a_hosted_surround_at_the_sdk_page_colour() {
    let guid = "0f1a7b3d-4c25-4e6b-9a8f-2d7c6e5b4a39";
    let slot = dui::slot_id(guid);
    for backdrop in [Backdrop::Mica, Backdrop::Acrylic] {
        for depth in [Depth::Tones, Depth::Cards] {
            let (mut a, _) = frosted(|l| {
                l.backdrop = backdrop;
                l.reach = Reach::Window;
                l.depth = depth;
            });
            fake::with(|h| {
                h.dui
                    .push((guid.into(), "Peak meter".into(), "Utility".into()))
            });
            let mut layout = Layout::default_layout();
            assert!(layout.replace("album-art", &slot));
            assert!(layout.set_backdrop(&slot, Some(false)));
            a.set_layout(layout);
            a.dui_sync();
            a.paint();
            let pane = a.lay.element_rect(a.main_rect(), &slot).unwrap();
            let [x, y, _, h] = dui::to_px(pane, a.scale);
            let (x, y) = ((x + 1) as usize, (y + h / 2) as usize);
            let b = a.bitmap();
            let i = (y * b.width as usize + x) * 4;
            let mut sent = [u32::from_le_bytes(b.pixels[i..i + 4].try_into().unwrap())];
            a.key_sent((x, y, x + 1, y + 1), &mut sent);
            assert_eq!(
                sent[0],
                0xff00_0000 | dui::hex(a.skin.pal.page),
                "{backdrop:?} {depth:?}"
            );
            assert_eq!(
                alpha(&a, 300.0, 4.0),
                MARK,
                "the title still shows the backdrop"
            );
        }
    }
}

const MINIBAR: &str = "22163e17-cef9-40fb-a546-149473f649d0";
const PEAK_METER: &str = "0f1a7b3d-4c25-4e6b-9a8f-2d7c6e5b4a39";

/// The frosted app with the minibar in a pane over the playlist and a peak meter in place of the
/// album art, its backdrop turned off, synced and painted until nothing is left to draw.
fn with_minibar(look: impl FnOnce(&mut crate::look::Look)) -> App {
    let (mut a, _) = frosted(look);
    fake::with(|h| {
        for (g, n) in [(MINIBAR, "Waveform minibar (mod)"), (PEAK_METER, "Peak")] {
            h.dui.push((g.into(), n.into(), "Playback".into()));
        }
        h.calls.clear();
    });
    let text = format!(
        "(mdplay-layout 2 (backdrop dui.{PEAK_METER} off) \
         (split v 0.4 100 0.6 200 (slot dui.{MINIBAR}) \
         (split h 0.3 150 0.7 240 (slot dui.{PEAK_METER}) (slot playlist))))"
    );
    a.set_layout(Layout::parse(&text).expect("the layout reads"));
    settle(&mut a);
    a
}

/// Paints and syncs as the window does while a frame is asked for.
fn settle(a: &mut App) {
    for _ in 0..4 {
        a.paint_if_needed();
        a.dui_sync();
    }
    assert!(!a.dirty, "it comes to rest");
}

/// The alphas the elements' windows were given since the last ask, in order.
fn window_alphas() -> Vec<u8> {
    fake::with(|h| {
        std::mem::take(&mut h.calls)
            .iter()
            .filter(|c| c.starts_with("dui_alpha "))
            .map(|c| c.rsplit(' ').next().unwrap().parse().unwrap())
            .collect()
    })
}

/// The pixel the window sends at a device px.
fn sent_at(a: &App, x: usize, y: usize) -> u32 {
    let b = a.bitmap();
    let i = (y * b.width as usize + x) * 4;
    let mut px = [u32::from_le_bytes(b.pixels[i..i + 4].try_into().unwrap())];
    a.key_sent((x, y, x + 1, y + 1), &mut px);
    px[0]
}

/// The middle of the minibar's window, and a pixel of the page just left of it.
fn minibar_px(a: &App) -> ((usize, usize), (usize, usize)) {
    let pane = a
        .lay
        .element_rect(a.main_rect(), &dui::slot_id(MINIBAR))
        .unwrap();
    let [x, y, w, h] = dui::to_px(pane, a.scale);
    let mid = (y + h / 2) as usize;
    (((x + w / 2) as usize, mid), ((x + 1) as usize, mid))
}

#[test]
fn the_whole_window_backdrop_shows_through_the_minibar_as_through_its_pane() {
    for (backdrop, veil) in [(Backdrop::Acrylic, 219), (Backdrop::Mica, 166)] {
        for depth in [Depth::Tones, Depth::Cards] {
            for style in [true, false] {
                let a = with_minibar(|l| {
                    l.backdrop = backdrop;
                    l.reach = Reach::Window;
                    l.depth = depth;
                    l.pane_frost = 35;
                    l.hosted_panel_style = style;
                });
                let what = format!("{backdrop:?} {depth:?} {style}");
                // Its window at the pane's veil, and nothing else's; under it no second veil, so
                // page and backdrop mix as they do in the pane around it.
                assert_eq!(window_alphas(), [veil], "{what}");
                let (mid, edge) = minibar_px(&a);
                if style {
                    assert_eq!(sent_at(&a, mid.0, mid.1), 0, "{what}");
                    let page = a.skin.pal.page;
                    let pane = Key::new(page, veil).apply(0xfe00_0000 | dui::hex(page));
                    assert_eq!(pane >> 24, u32::from(veil));
                    assert_eq!(sent_at(&a, edge.0, edge.1), pane, "{what}");
                    // The peak meter beside it keeps its opaque surround (D-212).
                    let slot = dui::slot_id(PEAK_METER);
                    let r = a.lay.element_rect(a.main_rect(), &slot).unwrap();
                    let [x, y, _, h] = dui::to_px(r, a.scale);
                    assert_eq!(
                        sent_at(&a, (x + 1) as usize, (y + h / 2) as usize),
                        0xff00_0000 | dui::hex(page),
                        "{what}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_minibar_is_opaque_wherever_the_whole_window_is_not_frosted() {
    for (backdrop, reach, frost) in [
        (Backdrop::Acrylic, Reach::Bars, 35),
        (Backdrop::Acrylic, Reach::Side, 35),
        (Backdrop::Off, Reach::Window, 35),
        // Panes the Look makes solid.
        (Backdrop::Mica, Reach::Window, 0),
    ] {
        let mut a = with_minibar(|l| {
            l.backdrop = backdrop;
            l.reach = reach;
            l.pane_frost = frost;
        });
        assert!(window_alphas().is_empty(), "{backdrop:?} {reach:?} {frost}");
        assert!(a.glass.is_empty());
        if backdrop == Backdrop::Off || reach != Reach::Window {
            // Its window moved: no frame is asked for that nobody would see.
            a.resize(1200, 760, 1.0);
            a.paint_if_needed();
            a.dui_sync();
            assert!(!a.dirty, "{backdrop:?} {reach:?}");
        }
        let (mid, _) = minibar_px(&a);
        assert_eq!(sent_at(&a, mid.0, mid.1) >> 24, 255);
    }
}

#[test]
fn a_clear_pane_still_leaves_the_minibar_half_solid() {
    let _a = with_minibar(|l| {
        l.backdrop = Backdrop::Mica;
        l.reach = Reach::Window;
        l.pane_frost = 100;
    });
    // The pane has no veil at all: the waveform would be gone, and its clicks with it.
    assert_eq!(window_alphas(), [128]);
}

#[test]
fn the_minibar_is_opaque_again_without_the_keyboard_and_hidden_under_a_form() {
    let mut a = with_minibar(|l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
    });
    window_alphas();
    let mut sys = Sys::new();
    a.set_focused(false);
    a.sync_frost(&mut sys);
    settle(&mut a);
    assert_eq!(window_alphas(), [255]);
    let (mid, _) = minibar_px(&a);
    let page = 0xff00_0000 | dui::hex(a.skin.pal.page);
    assert_eq!(sent_at(&a, mid.0, mid.1), page, "as without a backdrop");
    a.set_focused(true);
    a.sync_frost(&mut sys);
    settle(&mut a);
    assert_eq!(window_alphas(), [219]);
    // Hidden, its pane is a pane like any other: no hole in the veil where its window was.
    a.choose(Choice::Look);
    assert!(a.modal_form_open());
    settle(&mut a);
    assert!(a.glass.is_empty());
    assert_ne!(sent_at(&a, mid.0, mid.1) >> 24, 0);
}

#[test]
fn the_frame_is_clear_only_where_the_minibar_already_stands() {
    let mut a = with_minibar(|l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
    });
    // Its window follows the frame: a larger pane is not bare glass until the window has grown.
    let (mid, _) = minibar_px(&a);
    let old = a.glass[0].at;
    a.resize(1400, 900, 1.0);
    a.paint_if_needed();
    assert_eq!(sent_at(&a, mid.0, mid.1), 0);
    let grown = ((old[0] + old[2] + 20) as usize, mid.1);
    assert_ne!(sent_at(&a, grown.0, grown.1) >> 24, 0);
    a.dui_sync();
    assert!(a.dirty, "drawn again for where it is now");
    settle(&mut a);
    assert_eq!(sent_at(&a, grown.0, grown.1), 0);

    // Behind another tab, then shown again: opaque for the frame before its window shows.
    let text = format!(
        "(mdplay-layout 1 (split v 0.4 100 0.6 200 \
         (tabs 1 (slot dui.{MINIBAR}) (slot now-playing)) (slot playlist)))"
    );
    a.set_layout(Layout::parse(&text).unwrap());
    settle(&mut a);
    assert!(a.glass.is_empty());
    let (path, _) = a.lay.tabs_holding(&dui::slot_id(MINIBAR))[0].clone();
    assert!(a.lay.set_active(&path, 0));
    a.dirty = true;
    a.paint_if_needed();
    assert_ne!(sent_at(&a, mid.0, mid.1) >> 24, 0);
    a.dui_sync();
    settle(&mut a);
    assert_eq!(sent_at(&a, mid.0, mid.1), 0);
}

#[test]
fn a_menu_over_the_minibar_shows_the_pane_around_it_and_leaves_no_veil_behind() {
    let mut a = with_minibar(|l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
    });
    a.moving.in_tests = true;
    a.apply_look();
    settle(&mut a);
    let order = a.geom().order;
    let (x, y) = (order.cx() as i32, order.cy() as i32);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.mouse_move(0, 690, false);
    let run = |a: &mut App| {
        for _ in 0..200 {
            a.paint_if_needed();
            a.dui_sync();
            if a.moving.anim_next.is_none() && !a.dirty {
                return;
            }
            a.moving.clock.advance_ms(16);
            a.frame_due();
        }
        panic!("never at rest");
    };
    run(&mut a);
    let glass = a.glass[0].at;
    let menu = dui::to_px(a.menu.as_ref().expect("open").drawn_bounds(), a.scale);
    // Just inside the corner of what is cut out of the element for the menu: the frame itself
    // shows there, so it has the pane's veil (under the menu's shadow); beside it, none.
    let (cx, cy) = (
        (menu[0] + menu[2] / 2) as usize,
        (menu[1] + menu[3]) as usize,
    );
    let cy = cy.min((glass[1] + glass[3]) as usize) - 1;
    assert!(cy as i32 > glass[1], "the menu lies over the element");
    assert!(sent_at(&a, cx, cy) >> 24 >= 219);
    a.key_down(0x1b, Mods::NONE);
    run(&mut a);
    assert!(a.moving.ghost.is_none());
    for x in (glass[0]..glass[0] + glass[2]).step_by(7) {
        for y in (glass[1]..glass[1] + glass[3]).step_by(5) {
            assert_eq!(sent_at(&a, x as usize, y as usize), 0, "{x},{y}");
        }
    }
}

/// Every pixel of the frame as it would be sent now.
fn all_keyed(a: &App) -> Vec<u32> {
    let (w, h) = (a.bmp.width as usize, a.bmp.height as usize);
    let mut buf: Vec<u32> = (a.bmp.pixels.as_chunks::<4>().0.iter())
        .map(|p| u32::from_le_bytes(*p))
        .collect();
    a.key_sent((0, 0, w, h), &mut buf);
    buf
}

#[test]
fn what_the_window_was_sent_is_the_whole_frame_as_menus_come_and_go_over_the_minibar() {
    use crate::theme::Entrance;
    // With the shadow's window (cuts of a card's rows) and where it is refused (one large cut).
    for works in [false, true] {
        for entrance in [Entrance::Unfold, Entrance::Drop] {
            sent_as_menus_come_and_go(works, entrance);
        }
    }
}

fn sent_as_menus_come_and_go(works: bool, entrance: crate::theme::Entrance) {
    let mut a = with_minibar(|l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
        l.entrance = entrance;
    });
    fake::fake_menu();
    fake::with(|h| h.dui_shade_works = works);
    // Two see-through elements side by side, over the playlist.
    let text = format!(
        "(mdplay-layout 2 (backdrop dui.{PEAK_METER} on) (split v 0.6 300 0.4 200 \
         (split h 0.3 150 0.7 240 (slot dui.{MINIBAR}) (slot dui.{PEAK_METER})) (slot playlist)))"
    );
    a.set_layout(Layout::parse(&text).expect("the layout reads"));
    a.moving.in_tests = true;
    a.apply_look();
    let mut sys = Sys::new();
    let mut screen = Vec::new();
    let mut run = |a: &mut App, what: &str| {
        for n in 0..200 {
            // As `WM_PAINT` does: drawn, sent, then the elements placed.
            a.paint_if_needed();
            let parts = a.changed_px();
            let now = all_keyed(a);
            screen.resize(now.len(), 0);
            let w = a.bmp.width as i32;
            for [x, y, pw, ph] in parts {
                for r in y..y + ph {
                    let at = (r * w + x) as usize..(r * w + x + pw) as usize;
                    screen[at.clone()].copy_from_slice(&now[at]);
                }
            }
            let stale = screen.iter().zip(&now).filter(|(s, n)| s != n).count();
            assert_eq!(
                stale, 0,
                "{what}, frame {n}: pixels the window was not sent"
            );
            a.dui_sync();
            if a.moving.anim_next.is_none() && !a.wants_paint() {
                return;
            }
            a.moving.clock.advance_ms(16);
            a.frame_due();
        }
        panic!("{what}: never at rest");
    };
    run(&mut a, "at first");
    assert_eq!(a.glass.len(), 2);
    for _ in 0..2 {
        let order = a.geom().order;
        let (x, y) = (order.cx() as i32, order.cy() as i32);
        a.mouse_down(x, y);
        a.mouse_up(x, y);
        a.mouse_move(0, 690, false);
        run(&mut a, "a menu opened");
        assert!(!a.glass_covers().is_empty(), "over the minibar");
        assert_eq!(a.shade.works(), works);
        a.key_down(0x1b, Mods::NONE);
        run(&mut a, "closed");
        assert!(a.glass_covers().is_empty());
    }
    // A menu and its submenu, up from the playlist.
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 1).expect("a row");
    a.right_down(row.cx() as i32, row.cy() as i32);
    a.right_up(row.cx() as i32, row.cy() as i32, false);
    a.apply_actions();
    run(&mut a, "the playlist's menu");
    assert!(!a.glass_covers().is_empty());
    let top = a.ctx.as_ref().expect("the menu").menu(0).expect("a level");
    let sub = top.row_rect(pledit::OWN_ROWS + 4);
    a.mouse_down(sub.cx() as i32, sub.cy() as i32);
    a.mouse_up(sub.cx() as i32, sub.cy() as i32);
    a.apply_actions();
    run(&mut a, "its submenu");
    assert_eq!(a.ctx.as_ref().unwrap().levels(), 2);
    for _ in 0..2 {
        a.key_down(0x1b, Mods::NONE);
        run(&mut a, "a level closed");
    }
    assert!(a.ctx.is_none() && a.glass_covers().is_empty());
    for on in [false, true] {
        a.set_focused(on);
        a.sync_frost(&mut sys);
        run(&mut a, "the keyboard");
        assert_eq!(a.glass.is_empty(), !on);
    }
    a.resize(1300, 800, 1.0);
    run(&mut a, "another size");
}

#[test]
fn a_menu_gone_from_over_the_minibar_leaves_nothing_while_a_button_still_fades() {
    for wait in [80, 96, 112, 128, 144, 160] {
        let mut a = with_minibar(|l| {
            l.backdrop = Backdrop::Acrylic;
            l.reach = Reach::Window;
        });
        a.moving.in_tests = true;
        a.apply_look();
        let tick = |a: &mut App| {
            a.moving.clock.advance_ms(4);
            a.frame_due();
            a.paint_if_needed();
            a.dui_sync();
        };
        let rest = |a: &mut App| {
            for _ in 0..500 {
                if a.moving.anim_next.is_none() && !a.wants_paint() {
                    return;
                }
                tick(a);
            }
            panic!("never at rest");
        };
        a.paint_if_needed();
        a.dui_sync();
        rest(&mut a);
        let order = a.geom().order;
        let (x, y) = (order.cx() as i32, order.cy() as i32);
        a.mouse_down(x, y);
        a.mouse_up(x, y);
        a.mouse_move(0, 690, false);
        a.paint_if_needed();
        a.dui_sync();
        rest(&mut a);
        a.key_down(0x1b, Mods::NONE);
        a.paint_if_needed();
        a.dui_sync();
        for _ in 0..wait / 4 {
            tick(&mut a);
        }
        let b = a.geom().buttons[1];
        a.mouse_move(b.cx() as i32, b.cy() as i32, false);
        rest(&mut a);
        let left = all_keyed(&a);
        a.dirty = true;
        a.paint();
        let whole = all_keyed(&a);
        let stale = left.iter().zip(&whole).filter(|(l, w)| l != w).count();
        assert_eq!(stale, 0, "the pointer on a button {wait} ms after");
    }
}

#[test]
fn modal_forms_restore_mica_to_the_hidden_hosted_card() {
    use crate::playlist::view::Grouping;

    let guid = "0f1a7b3d-4c25-4e6b-9a8f-2d7c6e5b4a39";
    let slot = dui::slot_id(guid);
    let (mut a, _) = frosted(|l| {
        l.backdrop = Backdrop::Mica;
        l.reach = Reach::Window;
        l.depth = Depth::Cards;
        l.hosted_panel_style = true;
    });
    fake::with(|h| {
        h.dui
            .push((guid.into(), "Peak meter".into(), "Utility".into()))
    });
    let mut layout = Layout::default_layout();
    assert!(layout.replace("album-art", &slot));
    a.set_layout(layout);
    let pane = a.lay.element_rect(a.main_rect(), &slot).unwrap();
    // Sample the body of the side card, clear of the dialog and its shadow.
    let (x, y) = ((pane.x + 12.0) as usize, pane.cy() as usize);
    let sent_alpha = |a: &mut App| {
        a.paint();
        a.dui_sync();
        let b = a.bitmap();
        let i = (y * b.width as usize + x) * 4;
        let mut sent = [u32::from_le_bytes(b.pixels[i..i + 4].try_into().unwrap())];
        a.key_sent((x, y, x + 1, y + 1), &mut sent);
        (sent[0] >> 24) as u8
    };
    a.look.hosted_panel_style = false;
    a.apply_look();
    a.choose(Choice::Look);
    assert!(a.modal_form_open());
    let look_control_alpha = sent_alpha(&mut a);
    assert_eq!(
        look_control_alpha, 0xb8,
        "Look dims the unstyled control pane"
    );
    a.key_down(0x1b, Mods::NONE);
    assert!(!a.modal_form_open());
    a.look.hosted_panel_style = true;
    a.apply_look();

    assert_eq!(sent_alpha(&mut a), 0xff, "a visible hosted card is opaque");
    for (name, open, expected) in [
        (
            "Custom grouping",
            (|a: &mut App| a.set_grouping(Grouping::Custom)) as fn(&mut App),
            0xcf,
        ),
        (
            "Look",
            |a: &mut App| a.choose(Choice::Look),
            look_control_alpha,
        ),
    ] {
        open(&mut a);
        assert!(a.modal_form_open());
        assert_eq!(
            sent_alpha(&mut a),
            expected,
            "{name} hides the child and restores Mica"
        );
        a.key_down(0x1b, Mods::NONE);
        assert!(!a.modal_form_open());
        assert_eq!(
            sent_alpha(&mut a),
            0xff,
            "closing {name} restores the hosted card"
        );
    }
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
fn the_whole_window_keys_the_panes_and_the_playlist_apart_each_with_its_own_veil() {
    let (a, _) = frosted(|l| {
        l.reach = Reach::Window;
        l.pane_frost = 40;
        l.playlist_frost = 0;
    });
    let pl = a.playlist_rect().expect("a playlist");
    assert_eq!(alpha(&a, pl.cx(), pl.cy()), MARK, "the playlist is marked");
    let art = a
        .lay
        .element_rect(a.main_rect(), "album-art")
        .expect("an art pane");
    assert_eq!(alpha(&a, art.cx(), art.cy()), MARK, "the art pane");
    // Every pixel is frosted but the dividers between the panes, drawn lines that stay opaque.
    let mut panes = Vec::new();
    super::leaves(&a.lay.solve(a.main_rect()), &mut panes);
    let b = a.bitmap();
    let w = b.width as usize;
    let inside = |r: &Rect, x: usize, y: usize| {
        let (x, y) = (x as f32 / a.scale, y as f32 / a.scale);
        x >= r.x.ceil() && x + 1.0 <= r.right().floor() && y >= r.y.ceil() && y + 1.0 <= r.bottom()
    };
    for (i, c) in b.pixels.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % w, i / w);
        if c[3] == 255 {
            assert!(
                y as f32 >= a.main_rect().y && !panes.iter().any(|r| inside(r, x, y)),
                "an opaque pixel at {x},{y} is in a pane or the bars"
            );
        }
    }
    assert_eq!(all_alphas(&a), vec![MARK, 255]);
    // The playlist's pane is a layer of its own, the other panes another; the art pane is the
    // bars'.
    let (pk, pareas) = a.frosted_playlist().expect("the playlist keyed");
    let (sk, sareas) = a.frosted_panes().expect("the panes keyed");
    let dev = |v: f32| (v * a.scale) as usize;
    let holds = |areas: &[Area], x: f32, y: f32| {
        areas
            .iter()
            .any(|r| r.0 <= dev(x) && dev(x) < r.2 && r.1 <= dev(y) && dev(y) < r.3)
    };
    assert!(holds(pareas, pl.cx(), pl.cy()));
    assert!(
        !holds(sareas, pl.cx(), pl.cy()),
        "not among the other panes"
    );
    assert!(!holds(pareas, art.cx(), art.cy()) && !holds(sareas, art.cx(), art.cy()));
    let (page, back) = (a.skin.pal.page, a.skin.backdrop);
    assert_eq!(
        pk,
        Key::new(page, 255),
        "at 0% the playlist is the page colour, solid"
    );
    assert_eq!(sk, Key::new(page, super::pane_veil(back, 40)));
    assert!(
        frost::veil(back) < super::pane_veil(back, 40),
        "the panes let through less than the bars"
    );
    // Adjusted, the playlist's veil follows; at 100% it lets through as much as the bars.
    let mut b = a;
    b.look.playlist_frost = 100;
    b.apply_look();
    b.paint();
    let (pk, _) = b.frosted_playlist().expect("keyed");
    assert_eq!(pk, Key::new(page, frost::veil(back)));
}

#[test]
fn with_the_playlist_in_a_hidden_tab_no_pane_is_keyed_as_the_playlist() {
    let (mut a, _) = frosted(|l| l.reach = Reach::Window);
    assert!(a.frosted_playlist().is_some());
    a.lay =
        crate::layout::Layout::parse("(mdplay-layout 1 (tabs 1 (slot playlist) (slot console)))")
            .expect("a layout");
    a.dirty = true;
    a.paint();
    assert_eq!(a.frosted_playlist(), None, "the console shows");
    assert!(a.frosted_panes().is_some(), "the stack is a pane");
}

#[test]
fn with_cards_the_whole_window_leaves_the_playlists_card_marked() {
    let (a, _) = frosted(|l| {
        l.reach = Reach::Window;
        l.depth = crate::theme::Depth::Cards;
    });
    let pl = a.playlist_rect().expect("a playlist");
    assert_eq!(alpha(&a, pl.cx(), pl.cy()), MARK, "the playlist's card");
    assert!(a.frosted_playlist().is_some());
}

#[test]
fn the_bars_or_side_reach_key_no_panes() {
    for reach in [Reach::Bars, Reach::Side] {
        let (a, _) = frosted(|l| l.reach = reach);
        assert_eq!(a.frosted_panes(), None, "{reach:?}");
        assert_eq!(a.frosted_playlist(), None, "{reach:?}");
    }
}

/// What the window sends for `area` of `a`'s frame: its pixels copied out and keyed.
fn sent(a: &App, area: Area) -> Vec<u32> {
    let w = a.bitmap().width as usize;
    let px: Vec<u32> = a
        .bitmap()
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let mut buf: Vec<u32> = (area.1..area.3)
        .flat_map(|y| px[y * w + area.0..y * w + area.2].iter().copied())
        .collect();
    a.key_sent(area, &mut buf);
    buf
}

/// Whether two device-px areas share a pixel.
fn meet(p: &Area, q: &Area) -> bool {
    frost::overlap(*p, *q).is_some()
}

#[test]
fn every_frosted_pixel_is_sent_once() {
    for depth in [
        crate::theme::Depth::TonesShadows,
        crate::theme::Depth::Cards,
    ] {
        let (a, _) = frosted(|l| {
            l.reach = Reach::Window;
            l.depth = depth;
        });
        let sends = a.frost_sends();
        for (i, p) in sends.iter().enumerate() {
            for q in &sends[i + 1..] {
                assert!(!meet(p, q), "{depth:?}: {p:?} and {q:?} sent twice");
            }
        }
        // Every pane and the playlist lie in what is sent.
        let (_, panes) = a.frosted_panes().expect("panes");
        let (_, pl) = a.frosted_playlist().expect("the playlist");
        for r in panes.iter().chain(pl) {
            assert!(
                sends
                    .iter()
                    .any(|s| s.0 <= r.0 && s.1 <= r.1 && r.2 <= s.2 && r.3 <= s.3),
                "{depth:?}: {r:?} not sent"
            );
        }
    }
}

#[test]
fn an_area_given_twice_is_sent_once_and_not_left_out() {
    let (mut a, _) = frosted(|l| l.reach = Reach::Window);
    let pane = a.frosted_panes().expect("panes").1[0];
    a.frost_playlist = vec![pane];
    let sends = a.frost_sends();
    assert_eq!(sends.iter().filter(|s| **s == pane).count(), 1, "{sends:?}");
}

#[test]
fn with_cards_a_cards_rounded_corner_is_keyed_as_the_bars_and_its_inside_as_its_pane() {
    let (a, _) = frosted(|l| {
        l.reach = Reach::Window;
        l.depth = crate::theme::Depth::Cards;
        l.playlist_frost = 0;
    });
    let (bars, _) = a.frosted().expect("frosted");
    let bars = *bars;
    let (pk, pl) = a.frosted_playlist().expect("the playlist");
    let card = pl[0];
    let w = a.bitmap().width as usize;
    let at = |x: usize, y: usize| {
        let o = (y * w + x) * 4;
        let b = &a.bitmap().pixels[o..o + 4];
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    };
    // Sent within the area it lies in (with Cards, the bars' area of the cards).
    let area = *a
        .frost_sends()
        .iter()
        .find(|s| s.0 <= card.0 && s.1 <= card.1 && card.2 <= s.2 && card.3 <= s.3)
        .expect("sent");
    let buf = sent(&a, area);
    let got = |x: usize, y: usize| buf[(y - area.1) * (area.2 - area.0) + (x - area.0)];
    // The very corner pixel is the rounding's: the bars' tone, keyed as the gap beside it is.
    let corner = at(card.0, card.1);
    assert_eq!(corner >> 24, u32::from(MARK));
    assert_eq!(
        got(card.0, card.1),
        bars.apply(corner),
        "the corner is the bars'"
    );
    let inside = at((card.0 + card.2) / 2, (card.1 + card.3) / 2);
    assert_eq!(
        got((card.0 + card.2) / 2, (card.1 + card.3) / 2),
        pk.apply(inside),
        "the card's inside is the playlist's"
    );
    assert_ne!(bars.apply(corner), pk.apply(corner), "the two keys differ");
}

#[test]
fn the_art_pane_in_a_tab_stack_is_the_bars_tabs_and_all() {
    let (mut a, _) = frosted(|l| l.reach = Reach::Window);
    a.lay = crate::layout::Layout::parse(
        "(mdplay-layout 1 (split h 0.3 0 0.7 0 (tabs 0 (slot album-art) (slot console))          (slot playlist)))",
    )
    .expect("a layout");
    a.dirty = true;
    a.paint();
    let mut leaves = Vec::new();
    super::leaves(&a.lay.solve(a.main_rect()), &mut leaves);
    let stack = leaves[0];
    let dev = |v: f32| (v * a.scale) as usize;
    let (bars_k, bars) = a.frosted().expect("frosted");
    assert!(
        bars.iter()
            .any(|r| r.0 == dev(stack.x) && r.1 == dev(stack.y) && r.3 == dev(stack.bottom())),
        "the stack, tab strip and all, is in the bars' layer"
    );
    let _ = bars_k;
    assert_eq!(a.frosted_panes(), None, "no other pane");
    assert!(a.frosted_playlist().is_some());
    assert_eq!(alpha(&a, stack.cx(), stack.y + 4.0), MARK, "the tab strip");
}

#[test]
fn in_layout_editing_mode_the_panes_are_opaque() {
    let (mut a, _) = frosted(|l| l.reach = Reach::Window);
    assert!(a.frosted_panes().is_some());
    a.editing = true;
    a.dirty = true;
    a.paint();
    assert_eq!(a.frosted_panes(), None);
    assert_eq!(a.frosted_playlist(), None);
    let pl = a.playlist_rect().expect("a playlist");
    assert_eq!(alpha(&a, pl.cx(), pl.cy()), 255, "the playlist is opaque");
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
    super::unmark_card(&mut bmp, (0, 0, 20, 20), (0, 0, 20, 20), Some(bar), 4, 4.0);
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

#[test]
fn shadowed_rounded_card_corners_remain_backdrop_at_both_scales_and_schemes() {
    for scale in [1.0, 1.5] {
        for scheme in [
            mdshared_ui::appearance::Scheme::Light,
            mdshared_ui::appearance::Scheme::Dark,
        ] {
            fake::reset();
            playlist(30);
            let mut a = App::new(scale, (1100.0 * scale) as u32, (700.0 * scale) as u32);
            a.look.depth = crate::theme::Depth::Cards;
            a.look.reach = Reach::Bars;
            a.look.base.scheme = scheme;
            a.apply_look();
            a.refresh();
            a.set_focused(true);
            a.sync_frost(&mut Sys::new());
            a.paint();
            let mut cards = Vec::new();
            super::leaves(&a.lay.solve(a.main_rect()), &mut cards);
            let r = cards[0];
            let x = (r.right() * scale).round() as usize - 2;
            let y = (r.y * scale).round() as usize;
            let bmp = a.bitmap();
            let i = (y * bmp.width as usize + x) * 4;
            assert_eq!(
                bmp.pixels[i + 3],
                MARK,
                "shadowed outside corner at {scale} {scheme:?}"
            );
        }
    }
}

#[test]
fn shadowed_card_corner_uses_bar_key_when_the_whole_window_is_frosted() {
    let (a, _) = frosted(|l| {
        l.depth = crate::theme::Depth::Cards;
        l.reach = Reach::Window;
        l.base.scheme = mdshared_ui::appearance::Scheme::Light;
    });
    let mut cards = Vec::new();
    super::leaves(&a.lay.solve(a.main_rect()), &mut cards);
    let pl = a.playlist_rect().unwrap();
    let r = *cards.iter().find(|r| super::centre_in(r, &pl)).unwrap();
    let x = r.right().round() as usize - 2;
    let y = r.y.round() as usize;
    let b = a.bitmap();
    let i = (y * b.width as usize + x) * 4;
    let original = u32::from_le_bytes(b.pixels[i..i + 4].try_into().unwrap());
    let bar = a.frosted().unwrap().0;
    let page = a.frosted_playlist().unwrap().0;
    let rgb = (u32::from(a.skin.pal.bar[0]) << 16)
        | (u32::from(a.skin.pal.bar[1]) << 8)
        | u32::from(a.skin.pal.bar[2]);
    assert_ne!(original & 0xffffff, rgb, "shadowed pixel");
    assert_ne!(bar.apply(original), page.apply(original), "different keys");
    let expected = bar.apply(original);
    let mut sent = [original];
    a.key_sent((x, y, x + 1, y + 1), &mut sent);
    assert_eq!(sent[0], expected);
}

#[test]
fn editing_banner_stays_opaque_at_each_corner_and_bottom_rule() {
    let (mut a, mut sys) = frosted(|l| {
        l.depth = crate::theme::Depth::Cards;
        l.reach = Reach::Bars;
    });
    a.enter_edit();
    a.sync_frost(&mut sys);
    a.paint();
    let r = a.banner_rect();
    for x in [r.x, r.right() - 1.0] {
        for y in [r.y, r.bottom() - 1.0] {
            assert_eq!(alpha(&a, x, y), 255, "banner at {x},{y}");
        }
    }
}

#[test]
fn a_nearly_covered_corner_keeps_almost_all_its_card_colour() {
    fake::reset();
    playlist(30);
    let mut a = App::new(1.5, 1650, 1050);
    a.look.depth = crate::theme::Depth::Cards;
    a.look.reach = Reach::Bars;
    a.look.base.scheme = mdshared_ui::appearance::Scheme::Light;
    a.apply_look();
    a.refresh();
    a.set_focused(true);
    a.sync_frost(&mut Sys::new());
    a.paint();
    let pl = a.playlist_rect().unwrap();
    let mut cards = Vec::new();
    super::leaves(&a.lay.solve(a.main_rect()), &mut cards);
    let r = *cards.iter().find(|r| super::centre_in(r, &pl)).unwrap();
    let d = (
        (r.x * 1.5).round() as i32,
        (r.y * 1.5).round() as i32,
        (r.right() * 1.5).round() as i32,
        (r.bottom() * 1.5).round() as i32,
    );
    let radius = super::super::card_radius(&a.skin) * 1.5;
    let (x, y, c) = (d.1..d.1 + 15)
        .flat_map(|y| (d.0..d.0 + 15).map(move |x| (x, y)))
        .map(|(x, y)| (x, y, super::card_coverage(d, radius, x, y)))
        .find(|(_, _, c)| *c > 0.95 && *c < 0.999)
        .expect("partly covered pixel");
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    let original = u32::from_le_bytes(b.pixels[i..i + 4].try_into().unwrap());
    assert_eq!(original >> 24, u32::from(MARK));
    let keyed = a.frosted().unwrap().0.apply(original);
    let opaque = original | 0xff000000;
    assert_ne!(keyed, opaque);
    let mut sent = [original];
    a.key_sent(
        (x as usize, y as usize, x as usize + 1, y as usize + 1),
        &mut sent,
    );
    assert_eq!(sent[0], super::mix_premultiplied(opaque, keyed, 1.0 - c));
    assert_ne!(sent[0], keyed);
}

#[test]
fn side_frost_keeps_the_art_in_a_tab_stacks_lower_corners_keyed_as_bars() {
    for scale in [1.0, 1.5] {
        fake::reset();
        playlist(30);
        let mut a = App::new(scale, (1100.0 * scale) as u32, (700.0 * scale) as u32);
        a.look.depth = crate::theme::Depth::Cards;
        a.look.reach = Reach::Side;
        a.look.base.scheme = mdshared_ui::appearance::Scheme::Light;
        a.apply_look();
        a.set_layout(crate::layout::Layout::parse("(mdplay-layout 1 (split h 0.3 0 0.7 0 (tabs 0 (slot album-art) (slot console)) (slot playlist)))").unwrap());
        a.refresh();
        a.set_focused(true);
        a.sync_frost(&mut Sys::new());
        a.paint();
        let art = a.lay.element_rect(a.main_rect(), "album-art").unwrap();
        let mut cards = Vec::new();
        super::leaves(&a.lay.solve(a.main_rect()), &mut cards);
        let card = cards[0];
        let d = (
            (card.x * scale).round() as i32,
            (card.y * scale).round() as i32,
            (card.right() * scale).round() as i32,
            (card.bottom() * scale).round() as i32,
        );
        let radius = super::super::card_radius(&a.skin) * scale;
        let art_top = (art.y * scale).round() as i32;
        let bars = a.frosted().unwrap().0;
        let bmp = a.bitmap();
        let (x, y, v) = (d.3 - 16..d.3)
            .filter(|&y| y >= art_top)
            .flat_map(|y| (d.0..d.0 + 16).map(move |x| (x, y)))
            .filter_map(|(x, y)| {
                let cov = super::card_coverage(d, radius, x, y);
                let i = (y as usize * bmp.width as usize + x as usize) * 4;
                let v = u32::from_le_bytes(bmp.pixels[i..i + 4].try_into().unwrap());
                (cov > 0.0
                    && cov < 1.0
                    && v >> 24 == u32::from(MARK)
                    && bars.apply(v) != (v | 0xff00_0000))
                    .then_some((x, y, v))
            })
            .next()
            .expect("partially covered art pixel");
        let mut pixel = [v];
        a.key_sent(
            (x as usize, y as usize, x as usize + 1, y as usize + 1),
            &mut pixel,
        );
        assert_eq!(
            pixel[0],
            bars.apply(v),
            "art must use the bar key at {scale}"
        );
    }
}

/// Drive the real painter at its requested deadlines. Sample the backdrop alpha after
/// the same key pass as the window blit, inside the menu and clear of text and its edges.
#[test]
fn dropdown_opacity_progresses_on_each_display_frame_over_acrylic() {
    use mdshared_ui::{anim::Clock, appearance::Speed};
    let timed = std::env::var_os("MDPLAY_MOTION_TIMINGS").is_some();
    let mut mismatches = Vec::new();
    for reach in [Reach::Side, Reach::Window] {
        for speed in [Speed::Snappy, Speed::Fluent, Speed::Soft] {
            let (mut a, _) = frosted(|l| {
                l.base.motion = speed;
                l.reach = reach;
                l.playlist_frost = 35;
                l.depth = Depth::Cards;
                l.entrance = Entrance::Drop;
                l.pane_frost = 35;
            });
            a.moving.in_tests = true;
            a.apply_look();
            let period = crate::frameclock::period(Some(60.0));
            a.set_frame_period(period);
            let field = a.geom().order;
            let (x, y) = (field.cx() as i32, field.cy() as i32);
            a.mouse_down(x, y);
            a.mouse_up(x, y);
            a.mouse_move(0, 690, false);
            a.paint();
            let r = a.menu.as_ref().unwrap().rect();
            let inset = if reach == Reach::Window {
                r.w - 14.0
            } else {
                14.0
            };
            let (x, y) = ((r.x + inset) as usize, (r.y + 36.0) as usize);
            for opening in [true, false] {
                if !opening {
                    a.key_down(0x1b, Mods::NONE);
                    a.paint();
                }
                let start = a.moving.clock.now();
                let mut samples = Vec::new();
                let wall_start = Instant::now();
                let (send, receive) = std::sync::mpsc::channel();
                let clock = timed.then(|| {
                    crate::frameclock::FrameClock::new(
                        period,
                        Box::new(move || send.send(()).is_ok()),
                    )
                });
                let mut paints = Vec::new();
                loop {
                    let now = a.moving.clock.now();
                    let i = (y * a.bitmap().width as usize + x) * 4;
                    let mut pixel = [u32::from_le_bytes(
                        a.bitmap().pixels[i..i + 4].try_into().unwrap(),
                    )];
                    a.key_sent((x, y, x + 1, y + 1), &mut pixel);
                    let name = if opening { "menu-in" } else { "menu-out" };
                    let opacity = a
                        .moving
                        .anim
                        .get::<f32>((name, a.moving.menu_gen))
                        .unwrap_or(0.0);
                    samples.push((
                        (now - start).as_secs_f64() * 1000.0,
                        opacity,
                        pixel[0] >> 24,
                    ));
                    let Some(due) = a.moving.anim_next else { break };
                    assert_eq!(due - now, period);
                    if let Some(clock) = &clock {
                        clock.set_due(Some(wall_start + (due - start)));
                        receive
                            .recv_timeout(std::time::Duration::from_secs(2))
                            .expect("frame clock");
                        clock.taken();
                        a.moving
                            .clock
                            .advance(wall_start.elapsed().saturating_sub(now - start));
                    } else {
                        a.moving.clock.advance(period);
                    }
                    let before_paint = Instant::now();
                    a.frame_due();
                    a.paint();
                    paints.push(before_paint.elapsed().as_secs_f64() * 1000.0);
                    assert!(samples.len() < 32);
                }
                if timed {
                    eprintln!(
                        "{reach:?} {speed:?} open={opening} frames={samples:?} paint_ms={paints:?}"
                    );
                }
                let lo = samples.iter().map(|v| v.2).min().unwrap();
                let hi = samples.iter().map(|v| v.2).max().unwrap();
                assert!(hi - lo > 20);
                for (_, opacity, alpha) in samples {
                    let expected = lo as f32 + opacity * (hi - lo) as f32;
                    if (alpha as f32 - expected).abs() > 2.0 {
                        mismatches.push((reach, speed, opening, alpha, expected));
                    }
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

/// The layout menu's "Show backdrop" for a pane: whether it is there, enabled and checked.
fn backdrop_item(a: &App, element: &str) -> Option<(bool, bool)> {
    a.build_edit_menu(element)
        .nodes
        .iter()
        .find(|n| n.label == "Show backdrop")
        .map(|n| (n.enabled, n.checked))
}

#[test]
fn each_hosted_pane_shows_the_backdrop_or_not_as_its_menu_says() {
    let mut a = with_minibar(|l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
    });
    let (bar, peak) = (dui::slot_id(MINIBAR), dui::slot_id(PEAK_METER));
    assert_eq!(window_alphas(), [219], "the peak meter's is off");
    assert_eq!(backdrop_item(&a, &bar), Some((true, true)));
    assert_eq!(backdrop_item(&a, &peak), Some((true, false)));
    assert_eq!(backdrop_item(&a, "playlist"), None, "mdplay's own panes");
    let first = a.lay.to_text();

    a.edit_command(&peak, edit::CMD_BACKDROP);
    settle(&mut a);
    assert_eq!(window_alphas(), [219]);
    assert_eq!(a.glass.len(), 2);
    assert_eq!(backdrop_item(&a, &peak), Some((true, true)));
    let r = a.lay.element_rect(a.main_rect(), &peak).unwrap();
    let [x, y, w, h] = dui::to_px(r, a.scale);
    let mid = ((x + w / 2) as usize, (y + h / 2) as usize);
    assert_eq!(sent_at(&a, mid.0, mid.1), 0, "no second veil under it");

    a.edit_command(&bar, edit::CMD_BACKDROP);
    settle(&mut a);
    assert_eq!(window_alphas(), [255]);
    assert_eq!(backdrop_item(&a, &bar), Some((true, false)));
    let (at, _) = minibar_px(&a);
    assert_eq!(sent_at(&a, at.0, at.1) >> 24, 255);
    // Kept with the layout.
    let kept = Layout::parse(&a.lay.to_text()).unwrap();
    assert_eq!(kept.backdrop_of(&bar), Some(false));
    assert_eq!(kept.backdrop_of(&peak), None, "on, as any other");

    // Undone, and chosen back: the layout as it was.
    a.edit_undo();
    settle(&mut a);
    assert_eq!(window_alphas(), [219]);
    a.edit_command(&peak, edit::CMD_BACKDROP);
    settle(&mut a);
    assert_eq!(window_alphas(), [255]);
    assert_eq!(a.lay.to_text(), first);
}

#[test]
fn show_backdrop_is_greyed_where_no_backdrop_reaches_the_panes() {
    for (backdrop, reach, enabled) in [
        (Backdrop::Acrylic, Reach::Window, true),
        (Backdrop::Acrylic, Reach::Bars, false),
        (Backdrop::Off, Reach::Window, false),
    ] {
        let a = with_minibar(|l| {
            l.backdrop = backdrop;
            l.reach = reach;
        });
        assert_eq!(
            backdrop_item(&a, &dui::slot_id(MINIBAR)),
            Some((enabled, true)),
            "{backdrop:?} {reach:?}"
        );
    }
}

#[test]
fn a_cut_pane_is_pasted_with_its_backdrop_choice_and_the_choice_shows_on_leaving_the_mode() {
    let mut a = with_minibar(|l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
    });
    let (bar, peak) = (dui::slot_id(MINIBAR), dui::slot_id(PEAK_METER));
    a.enter_edit();
    a.edit_command(&peak, edit::CMD_BACKDROP);
    a.edit_command(&bar, edit::CMD_BACKDROP);
    settle(&mut a);
    assert!(a.glass.is_empty(), "the elements are hidden in the mode");
    a.edit_command(&peak, edit::CMD_CUT);
    a.edit_command("playlist", edit::CMD_PASTE_RIGHT);
    assert_eq!(a.lay.backdrop_of(&peak), None);
    a.edit_undo();
    assert!(!a.lay.contains(&peak), "one step");
    a.edit_redo();
    a.edit_command(&bar, edit::CMD_CUT);
    a.edit_command("playlist", edit::CMD_PASTE_ABOVE);
    assert_eq!(a.lay.backdrop_of(&bar), Some(false));
    a.leave_edit();
    settle(&mut a);
    let through: Vec<&str> = a.glass.iter().map(|g| g.element.as_str()).collect();
    assert_eq!(through, [peak.as_str()]);
}

#[test]
fn show_backdrop_is_greyed_in_a_pane_the_look_makes_solid() {
    // The minibar alone, in the playlist's tabs and in the album art's.
    let alone = format!("(split v 0.4 100 0.6 200 (slot dui.{MINIBAR}) (slot playlist))");
    let listed = format!("(tabs 0 (slot dui.{MINIBAR}) (slot playlist))");
    let art = format!(
        "(split v 0.4 100 0.6 200 (tabs 0 (slot dui.{MINIBAR}) (slot album-art)) (slot playlist))"
    );
    for (tree, panes, playlist) in [
        (&alone, 0, 35),
        (&alone, 35, 0),
        (&listed, 0, 35),
        (&listed, 35, 0),
        (&art, 0, 0),
    ] {
        let mut a = with_minibar(|l| {
            l.backdrop = Backdrop::Acrylic;
            l.reach = Reach::Window;
            l.pane_frost = panes;
            l.playlist_frost = playlist;
        });
        a.set_layout(Layout::parse(&format!("(mdplay-layout 1 {tree})")).unwrap());
        settle(&mut a);
        // Enabled exactly where the element shows the backdrop.
        assert_eq!(
            backdrop_item(&a, &dui::slot_id(MINIBAR)),
            Some((!a.glass.is_empty(), true)),
            "{tree} {panes} {playlist}"
        );
    }
}

#[test]
fn a_panel_just_added_shows_the_backdrop() {
    let mut a = with_minibar(|l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
    });
    let mut l = Layout::default_layout();
    let peak = dui::slot_id(PEAK_METER);
    assert!(l.replace("album-art", &peak));
    a.set_layout(l);
    settle(&mut a);
    assert_eq!(a.glass.len(), 1);
    assert_eq!(a.glass[0].element, peak);
    assert_eq!(backdrop_item(&a, &peak), Some((true, true)));
}

#[test]
fn an_element_whose_window_takes_no_alpha_stays_on_an_opaque_pane() {
    let (mut a, _) = frosted(|l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
    });
    fake::with(|h| {
        h.dui
            .push((MINIBAR.into(), "Minibar".into(), "Playback".into()));
        h.dui_alpha_refused = true;
        h.calls.clear();
    });
    let text =
        format!("(mdplay-layout 1 (split v 0.4 100 0.6 200 (slot dui.{MINIBAR}) (slot playlist)))");
    a.set_layout(Layout::parse(&text).unwrap());
    settle(&mut a);
    assert!(a.glass.is_empty());
    let (mid, edge) = minibar_px(&a);
    for (x, y) in [mid, edge] {
        assert_eq!(sent_at(&a, x, y) >> 24, 255, "no bare backdrop");
    }
    // Asked once, then left alone, whatever is drawn after.
    assert_eq!(window_alphas(), [219, 255]);
    a.dirty = true;
    settle(&mut a);
    assert!(window_alphas().is_empty());
    let item = backdrop_item(&a, &dui::slot_id(MINIBAR));
    assert_eq!(item, Some((false, true)), "greyed: it can do nothing");
    // The backdrop off and on again: asked anew.
    let mut sys = Sys::new();
    fake::with(|h| h.dui_alpha_refused = false);
    for backdrop in [Backdrop::Off, Backdrop::Acrylic] {
        a.look.backdrop = backdrop;
        a.apply_look();
        a.sync_frost(&mut sys);
        settle(&mut a);
    }
    assert_eq!(a.glass.len(), 1);
    let item = backdrop_item(&a, &dui::slot_id(MINIBAR));
    assert_eq!(item, Some((true, true)));
}

#[test]
fn show_backdrop_on_a_tab_behind_another_is_as_it_will_be_in_front() {
    let slot = dui::slot_id(MINIBAR);
    for (beside, panes, playlist, enabled) in [
        ("album-art", 0, 0, true),
        ("playlist", 0, 35, true),
        ("playlist", 35, 0, false),
        ("console", 35, 0, true),
        ("console", 0, 35, false),
    ] {
        let mut a = with_minibar(|l| {
            l.backdrop = Backdrop::Acrylic;
            l.reach = Reach::Window;
            l.pane_frost = panes;
            l.playlist_frost = playlist;
        });
        // The element beside `beside` in the first tab, the second in front.
        let text = format!(
            "(mdplay-layout 3 (tabs 1 (split h 0.5 100 0.5 100 (slot {slot}) (slot {beside})) \
             (slot spectrum)))"
        );
        a.set_layout(Layout::parse(&text).expect("the layout reads"));
        settle(&mut a);
        let what = format!("beside {beside}, {panes} {playlist}");
        assert!(a.glass.is_empty(), "{what}: behind");
        assert_eq!(backdrop_item(&a, &slot), Some((enabled, true)), "{what}");
        assert!(a.lay.set_active(&[], 0));
        a.dirty = true;
        settle(&mut a);
        assert_eq!(a.glass.len(), usize::from(enabled), "{what}: in front");
        assert_eq!(backdrop_item(&a, &slot), Some((enabled, true)), "{what}");
    }
}
