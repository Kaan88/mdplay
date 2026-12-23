//! The shadow of mdplay's popups over a hosted element (D-267).

use super::*;
use crate::host::fake;
use mdshared_app::backdrop::Backdrop;
use mdshared_ui::appearance::Scheme;

const PEAK: &str = "0f1a7b3d-4c25-4e6b-9a8f-2d7c6e5b4a39";
const MINIBAR: &str = "22163e17-cef9-40fb-a546-149473f649d0";

/// An app with `element` right under the toolbar, over the playlist, at rest.
fn over_playlist(
    element: &str,
    works: bool,
    scale: f32,
    look: impl FnOnce(&mut crate::look::Look),
) -> App {
    fake::reset();
    fake::with(|h| {
        h.dui = vec![(element.into(), "An element".into(), "Playback".into())];
        h.dui_shade_works = works;
    });
    let mut a = App::new(scale, (1100.0 * scale) as u32, (700.0 * scale) as u32);
    look(&mut a.look);
    a.apply_look();
    let text =
        format!("(mdplay-layout 1 (split v 0.6 300 0.4 200 (slot dui.{element}) (slot playlist)))");
    a.set_layout(Layout::parse(&text).expect("the layout reads"));
    frames(&mut a);
    a
}

/// Paints and syncs as `WM_PAINT` does, while a frame is asked for.
fn frames(a: &mut App) {
    for _ in 0..4 {
        a.paint_if_needed();
        a.changed_px();
        a.dui_sync();
    }
    assert!(!a.dirty, "it comes to rest");
}

fn click(a: &mut App, at: Rect) {
    a.mouse_down((at.cx() * a.scale) as i32, (at.cy() * a.scale) as i32);
    a.mouse_up((at.cx() * a.scale) as i32, (at.cy() * a.scale) as i32);
}

/// The playback order's menu, hanging over the element.
fn open_order(a: &mut App) {
    let at = a.geom().order;
    click(a, at);
    assert!(a.menu.is_some());
}

/// The element's window: where it is and the cuts it was last given.
fn placed() -> Option<(PxRect, Vec<PxRect>)> {
    fake::with(|h| {
        let c = h
            .calls
            .iter()
            .rev()
            .find(|c| c.starts_with("dui_place 1 "))?;
        let n: Vec<i32> = c
            .split(|c: char| !c.is_ascii_digit() && c != '-')
            .filter(|t| !t.is_empty())
            .map(|t| t.parse().expect("a number"))
            .collect();
        let rects = n[6..].as_chunks::<4>().0.to_vec();
        Some(([n[1], n[2], n[3], n[4]], rects))
    })
}

fn picture() -> Option<(PxRect, Vec<u32>)> {
    fake::with(|h| h.dui_shade.clone())
}

fn inside([x, y, w, h]: PxRect, px: i32, py: i32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

fn px_at(b: &Bitmap, x: i32, y: i32) -> u32 {
    let o = (y as usize * b.width as usize + x as usize) * 4;
    u32::from_le_bytes(b.pixels[o..o + 4].try_into().unwrap())
}

/// `top`, premultiplied, over `under`.
fn blend(under: u32, top: u32) -> [i32; 3] {
    let a = top >> 24;
    [16, 8, 0].map(|s| {
        let (u, t) = ((under >> s) & 0xff, (top >> s) & 0xff);
        (t + (u * (255 - a) + 127) / 255) as i32
    })
}

fn rgb_of(v: u32) -> [i32; 3] {
    [16, 8, 0].map(|s| ((v >> s) & 0xff) as i32)
}

fn off(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).max().unwrap()
}

#[test]
fn what_is_taken_off_a_tone_gives_the_same_pixel_back_on_it() {
    for under in [0xff20_2020_u32, 0xfff3_f3f3, 0xff1c_2430, 0xff00_0000] {
        for over in (0..=0xff_ffff_u32).step_by(7919) {
            for floor in [0, 90, 255] {
                let px = unblend(under, over, floor);
                assert!(px >> 24 >= floor);
                for s in [0, 8, 16] {
                    assert!((px >> s) & 0xff <= px >> 24, "premultiplied");
                }
                let got = blend(under, px);
                assert!(
                    off(got, rgb_of(over)) <= 1,
                    "{under:08x} {over:06x} {floor}: {got:?}"
                );
            }
        }
    }
    // A shadow is black, at its own strength.
    let px = unblend(0xffff_ffff, 0xffcc_cccc, 0);
    assert_eq!((px >> 24, px & 0xff_ffff), (51, 0));
    assert_eq!(unblend(0xff20_2020, 0xff20_2020, 0), 0);
}

#[test]
fn a_cards_rows_are_the_pixels_the_painter_covers_by_half_or_more() {
    let mut gfx = Gfx::new();
    for (w, h, r) in [(60, 40, 8.0), (61, 47, 12.0), (30, 9, 7.5), (20, 20, 0.0)] {
        let mut b = Bitmap::new(80, 60);
        b.pixels.fill(0);
        let card = Rect::new(7.0, 5.0, w as f32, h as f32);
        Painter::new(&mut b, &mut gfx, 1.0).rbox_a(card, r, [255; 3], 1.0);
        let rows = card_rows([7, 5, w, h], r);
        for y in 0..60 {
            for x in 0..80 {
                let n = rows.iter().filter(|q| inside(**q, x, y)).count();
                let c = px_at(&b, x, y) & 0xff;
                assert!(n <= 1, "once");
                if c > 150 {
                    assert_eq!(n, 1, "{x},{y} covered {c} ({w}x{h}, {r})");
                } else if c < 105 {
                    assert_eq!(n, 0, "{x},{y} covered {c} ({w}x{h}, {r})");
                }
            }
        }
    }
    assert!(card_rows([3, 3, 0, 10], 4.0).is_empty());
}

#[test]
fn an_open_menu_cuts_its_card_alone_and_its_shadow_goes_over_the_element() {
    for scale in [1.0, 1.5] {
        for depth in [Depth::Tones, Depth::TonesShadows, Depth::Cards] {
            for scheme in [Scheme::Light, Scheme::Dark] {
                let what = format!("{scale} {depth:?} {scheme:?}");
                let mut a = over_playlist(PEAK, true, scale, |l| {
                    l.depth = depth;
                    l.base.scheme = scheme;
                });
                open_order(&mut a);
                frames(&mut a);
                let (at, cuts) = placed().expect("placed");
                let m = a.menu.as_ref().unwrap();
                let (card, all) = (
                    dui::to_px(m.rect(), scale),
                    dui::to_px(m.drawn_bounds(), scale),
                );
                assert!(!cuts.is_empty(), "{what}");
                for c in &cuts {
                    assert_eq!(meet(*c, card), Some(*c), "{what}: only the card is cut");
                }
                let (o, px) = picture().expect("a shadow over the element");
                assert_eq!(meet(o, at), Some(o), "{what}: over the element alone");
                // Over the element's background, which is the pane's tone, it is what mdplay drew.
                let page = dui::hex(a.skin.pal.page);
                let mut shadow = 0;
                for y in o[1]..o[1] + o[3] {
                    for x in o[0]..o[0] + o[2] {
                        let p = px[((y - o[1]) * o[2] + x - o[0]) as usize];
                        if cuts.iter().any(|c| inside(*c, x, y)) {
                            assert_eq!(p, 0, "{what}: nothing over the cut at {x},{y}");
                            continue;
                        }
                        let (got, drawn) = (blend(page, p), rgb_of(px_at(&a.bmp, x, y)));
                        assert!(
                            off(got, drawn) <= 1,
                            "{what} at {x},{y}: {got:?}, drawn {drawn:?}"
                        );
                        shadow += usize::from(p != 0);
                        if p != 0 {
                            assert!(inside(all, x, y), "{what}: past the shadow at {x},{y}");
                        }
                    }
                }
                assert!(shadow > 500, "{what}: {shadow} pixels of shadow");
            }
        }
    }
}

#[test]
fn over_the_elements_own_picture_it_is_the_menu_drawn_there() {
    // A dark page has few levels to tell the shadow's strength from. A soft corner pixel is part
    // card and part shadow, which the frame gives as one.
    for (scheme, shadow, soft) in [(Scheme::Light, 2, 16), (Scheme::Dark, 6, 34)] {
        let mut a = over_playlist(PEAK, true, 1.0, |l| l.base.scheme = scheme);
        open_order(&mut a);
        frames(&mut a);
        let (at, cuts) = placed().unwrap();
        let (o, px) = picture().unwrap();
        // Stripes of the page and of a strong colour, as text and pictures are.
        let mut element = Bitmap::new(a.bmp.width, a.bmp.height);
        let page = dui::hex(a.skin.pal.page) | 0xff00_0000;
        for (i, p) in element.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let c = if i / 3 % 2 == 0 { page } else { 0xffb0_c850 };
            *p = c.to_le_bytes();
        }
        let mut want = element.clone();
        let pal = a.skin.menu_pal;
        // mdplay's own menus are drawn at a scale of 1; every test running shares it.
        let strength = crate::theme::ShadowScale::borrow();
        strength.set(1.0);
        let m = a.menu.as_mut().unwrap();
        let mut p = Painter::new(&mut want, &mut a.gfx, 1.0);
        m.draw_in(&mut p, &pal, Rect::new(0.0, 0.0, 1100.0, 700.0));
        // Under the tab the menu is joined to the two differ; the element is below it.
        let card = dui::to_px(m.rect(), 1.0);
        let top = card[1] + 24;
        let (mut round, mut corner, mut seen) = (0, 0, 0);
        for y in top.max(at[1])..o[1] + o[3] {
            for x in o[0]..o[0] + o[2] {
                if cuts.iter().any(|c| inside(*c, x, y)) {
                    continue;
                }
                let p = px[((y - o[1]) * o[2] + x - o[0]) as usize];
                let got = blend(px_at(&element, x, y), p);
                let worst = if inside(card, x, y) {
                    &mut corner
                } else {
                    &mut round
                };
                *worst = off(got, rgb_of(px_at(&want, x, y))).max(*worst);
                seen += 1;
            }
        }
        assert!(seen > 1000);
        assert!(round <= shadow, "{scheme:?}: the shadow is off by {round}");
        assert!(corner <= soft, "{scheme:?}: a corner is off by {corner}");
    }
}

#[test]
fn a_closing_menu_fades_over_the_whole_element_and_leaves_nothing() {
    let mut a = over_playlist(PEAK, true, 1.0, |_| {});
    a.moving.in_tests = true;
    a.apply_look();
    open_order(&mut a);
    for _ in 0..60 {
        a.paint_if_needed();
        a.dui_sync();
        a.moving.clock.advance_ms(10);
        a.frame_due();
    }
    let card = dui::to_px(a.menu.as_ref().unwrap().rect(), 1.0);
    let (x, y) = (card[0] + card[2] / 2, card[1] + card[3] / 2);
    a.child_pressed();
    let mut last = 256;
    let mut faded = 0;
    for _ in 0..80 {
        a.paint_if_needed();
        a.dui_sync();
        let (_, cuts) = placed().unwrap();
        assert!(cuts.is_empty(), "the element is whole again at once");
        if let Some((o, px)) = picture() {
            assert!(a.moving.ghost.is_some());
            let p = px[((y - o[1]) * o[2] + x - o[0]) as usize];
            assert!(p >> 24 <= last, "it only fades");
            assert!(p >> 24 > 0);
            let got = blend(dui::hex(a.skin.pal.page), p);
            assert!(off(got, rgb_of(px_at(&a.bmp, x, y))) <= 1);
            last = p >> 24;
            faded += 1;
        }
        a.moving.clock.advance_ms(10);
        a.frame_due();
    }
    assert!(faded > 3, "{faded} frames");
    assert!(last < 128, "down to {last}");
    assert!(a.moving.ghost.is_none());
    assert_eq!(picture(), None, "nothing is kept");
    assert!(a.shade.over.is_none() && a.shade.root.is_none() && a.shade.hosts.is_empty());
}

/// The minibar with the backdrop over the whole window showing through it, and motion on.
fn moving_glass() -> App {
    let mut a = over_playlist(MINIBAR, true, 1.0, |l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
        l.base.scheme = Scheme::Light;
    });
    a.set_focused(true);
    a.sync_frost(&mut Shows);
    frames(&mut a);
    a.moving.in_tests = true;
    a.apply_look();
    a
}

#[test]
fn over_the_glass_minibar_a_closing_menus_shadow_only_fades() {
    let mut a = moving_glass();
    open_order(&mut a);
    for _ in 0..60 {
        a.paint_if_needed();
        a.dui_sync();
        a.moving.clock.advance_ms(10);
        a.frame_due();
    }
    let card = dui::to_px(a.menu.as_ref().unwrap().rect(), 1.0);
    let round = |(o, px): (PxRect, Vec<u32>)| {
        (px.iter().enumerate())
            .filter(|(i, _)| !inside(card, o[0] + *i as i32 % o[2], o[1] + *i as i32 / o[2]))
            .map(|(_, p)| p >> 24)
            .max()
            .unwrap()
    };
    let open = round(picture().expect("a shadow"));
    assert!(open < 90, "{open}");
    a.child_pressed();
    let mut faded = 0;
    for _ in 0..40 {
        a.paint_if_needed();
        a.dui_sync();
        if let Some(p) = picture() {
            let now = round(p);
            assert!(
                now <= open + 2,
                "{now} of 255 round a menu leaving, {open} open"
            );
            faded += 1;
        }
        a.moving.clock.advance_ms(10);
        a.frame_due();
    }
    assert!(faded > 3);
}

#[test]
fn a_menu_unfolding_cuts_the_element_only_as_far_as_it_has_come() {
    for glass in [false, true] {
        let mut a = if glass {
            moving_glass()
        } else {
            over_playlist(PEAK, true, 1.0, |_| {})
        };
        a.moving.in_tests = true;
        a.look.entrance = crate::theme::Entrance::Unfold;
        a.apply_look();
        open_order(&mut a);
        let mut feet = Vec::new();
        for _ in 0..30 {
            a.paint_if_needed();
            a.dui_sync();
            let foot = |c: &[PxRect]| c.iter().map(|r| r[1] + r[3]).max();
            if let Some(y) = placed().and_then(|(_, c)| foot(&c)) {
                feet.push(y);
            }
            a.moving.clock.advance_ms(10);
            a.frame_due();
        }
        let card = dui::to_px(a.menu.as_ref().unwrap().rect(), 1.0);
        assert!(feet.is_sorted(), "{feet:?}");
        assert!(feet[0] < card[1] + card[3] - 20, "{feet:?} of {card:?}");
        assert_eq!(*feet.last().unwrap(), card[1] + card[3]);
    }
}

#[test]
fn a_tooltip_goes_over_the_element_without_cutting_it() {
    let mut a = over_playlist(PEAK, true, 1.0, |_| {});
    fake::play(61.0, 245.0, false);
    a.refresh();
    frames(&mut a);
    let seek = a.geom().seek;
    fake::with(|h| h.calls.clear());
    a.mouse_move(seek.cx() as i32, seek.cy() as i32, false);
    frames(&mut a);
    let tip = dui::to_px(a.tip_drawn.expect("the seek time"), 1.0);
    let (o, px) = picture().expect("over the element");
    assert!(meet(o, tip).is_some());
    // Its middle hides what is under it.
    let (x, y) = (tip[0] + tip[2] / 2, tip[1] + tip[3] / 2);
    if inside(o, x, y) {
        assert_eq!(px[((y - o[1]) * o[2] + x - o[0]) as usize] >> 24, 255);
    }
    assert_eq!(placed(), None, "the element's window is left alone");
    a.mouse_leave();
    frames(&mut a);
    assert_eq!(picture(), None);
    assert_eq!(placed(), None);
}

#[test]
fn a_submenu_and_the_way_into_it_are_cut_and_nothing_round_them() {
    let mut a = over_playlist(PEAK, true, 1.0, |_| {});
    fake::fake_menu();
    fake::with(|h| {
        h.pl = (1..=30)
            .map(|i| format!("{i}. Artist - Track {i}"))
            .collect();
        h.pl_selected = vec![false; 30];
    });
    a.refresh();
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 1).expect("a row");
    a.right_down(row.cx() as i32, row.cy() as i32);
    a.right_up(row.cx() as i32, row.cy() as i32, false);
    a.apply_actions();
    frames(&mut a);
    let top = a.ctx.as_ref().expect("the menu").menu(0).expect("a level");
    let utilities = top.row_rect(super::pledit::OWN_ROWS + 4);
    click(&mut a, utilities);
    a.apply_actions();
    frames(&mut a);
    assert_eq!(a.ctx.as_ref().unwrap().levels(), 2, "Utilities opened");
    let c = a.ctx.as_ref().unwrap();
    let (one, two) = (c.menu(0).unwrap().rect(), c.menu(1).unwrap().rect());
    let cuts = a.element_cuts();
    let cut = |x: f32, y: f32| cuts.iter().any(|r| r.contains(x, y));
    // From the one into the other the pointer stays over mdplay's window.
    let y = one.y.max(two.y) + 20.0;
    let (from, to) = (one.cx().min(two.cx()), one.cx().max(two.cx()));
    assert!((from as i32..to as i32).all(|x| cut(x as f32 + 0.5, y)));
    // Round them the element stays.
    for r in [one, two] {
        for (x, y) in [(r.cx(), r.bottom() + 4.0), (r.right() + 4.0, r.cy())] {
            assert_eq!(
                cut(x, y),
                one.contains(x, y) || two.contains(x, y),
                "{x},{y}"
            );
        }
    }
}

#[test]
fn the_menu_of_a_name_being_typed_is_not_hidden_by_an_element() {
    for works in [true, false] {
        let mut a = over_playlist(PEAK, works, 1.0, |_| {});
        let text = format!(
            "(mdplay-layout 1 (split v 0.2 100 0.8 300 (slot playlist) (slot dui.{PEAK})))"
        );
        a.set_layout(Layout::parse(&text).expect("the layout reads"));
        fake::fake_playlists(3);
        a.refresh();
        a.event(host::EV_PLAYLISTS, 0.0);
        frames(&mut a);
        a.start_rename(0, true);
        a.paint();
        let at = a.rename_rect().expect("the tab's field").0;
        assert!(a.rename_right_press(at.cx(), at.cy()));
        assert!(a.rename_menu_open());
        fake::with(|h| h.calls.clear());
        frames(&mut a);
        let (_, cuts) = placed().expect("cut");
        assert!(!cuts.is_empty());
        assert_eq!(picture().is_some(), works);
    }
}

#[test]
fn a_refused_window_cuts_the_popup_out_with_its_shadow_as_before() {
    // Refused at once, and refused later (with a frame drawn again for it).
    for late in [false, true] {
        let mut a = over_playlist(PEAK, late, 1.0, |_| {});
        if late {
            open_order(&mut a);
            a.paint_if_needed();
            fake::with(|h| h.dui_shade_works = false);
        } else {
            open_order(&mut a);
        }
        frames(&mut a);
        assert!(!a.shade.works());
        assert_eq!(picture(), None);
        let (at, cuts) = placed().unwrap();
        let want: Vec<PxRect> = a
            .popup_cuts()
            .into_iter()
            .map(|r| dui::to_px(r, 1.0))
            .filter(|r| meet(*r, at).is_some())
            .collect();
        assert_eq!(cuts, want);
    }
}

#[test]
fn the_frame_outside_the_elements_does_not_change() {
    for backdrop in [Backdrop::Off, Backdrop::Mica] {
        let shot = |works| {
            let mut a = over_playlist(PEAK, works, 1.0, |l| l.backdrop = backdrop);
            open_order(&mut a);
            frames(&mut a);
            (a.element_places()[0].1, a.bmp.clone())
        };
        let ((at, with), (_, without)) = (shot(true), shot(false));
        for y in 0..with.height as i32 {
            for x in 0..with.width as i32 {
                if !inside(at, x, y) {
                    assert_eq!(px_at(&with, x, y), px_at(&without, x, y), "{x},{y}");
                }
            }
        }
    }
}

struct Shows;
impl mdshared_ui::frost::System for Shows {
    fn available(&mut self) -> bool {
        true
    }
    fn set(&mut self, _: Backdrop) -> bool {
        true
    }
}

#[test]
fn under_the_glass_minibar_the_frame_stays_clear_round_an_open_menu() {
    let mut a = over_playlist(MINIBAR, true, 1.0, |l| {
        l.backdrop = Backdrop::Acrylic;
        l.reach = Reach::Window;
    });
    a.set_focused(true);
    a.sync_frost(&mut Shows);
    frames(&mut a);
    assert!(!a.glass.is_empty());
    for _ in 0..2 {
        open_order(&mut a);
        frames(&mut a);
        let (_, cuts) = placed().unwrap();
        let (o, px) = picture().expect("a shadow");
        let mut shadow = 0;
        for y in o[1]..o[1] + o[3] {
            for x in o[0]..o[0] + o[2] {
                let cut = cuts.iter().any(|c| inside(*c, x, y));
                assert_eq!(sent(&a, x, y) != 0, cut, "{x},{y}: the card alone is sent");
                shadow += usize::from(px[((y - o[1]) * o[2] + x - o[0]) as usize] != 0);
            }
        }
        assert!(shadow > 300, "{shadow}");
        a.key_down(0x1b, Mods::NONE);
        frames(&mut a);
        assert_eq!(picture(), None);
        assert_eq!(sent(&a, o[0] + o[2] / 2, o[1] + o[3] / 2), 0, "clear again");
    }
}

#[test]
fn under_the_glass_minibar_the_frame_stays_clear_while_a_menu_moves() {
    let mut a = moving_glass();
    open_order(&mut a);
    let mut moving = 0;
    for step in 0..90 {
        if step == 45 {
            a.child_pressed();
        }
        a.paint_if_needed();
        moving += usize::from(a.glass_cuts.is_some());
        a.dui_sync();
        let (_, cuts) = placed().unwrap();
        if let Some((o, _)) = picture() {
            for y in o[1]..o[1] + o[3] {
                for x in o[0]..o[0] + o[2] {
                    if !cuts.iter().any(|c| inside(*c, x, y)) {
                        assert_eq!(sent(&a, x, y), 0, "{x},{y} at step {step}");
                    }
                }
            }
        }
        a.moving.clock.advance_ms(10);
        a.frame_due();
    }
    assert!(moving > 6, "{moving} frames decoded for the menu's way");
}
/// The pixel the window is sent at a device px.
fn sent(a: &App, x: i32, y: i32) -> u32 {
    let mut v = [px_at(&a.bmp, x, y)];
    let (x, y) = (x as usize, y as usize);
    a.key_sent((x, y, x + 1, y + 1), &mut v);
    v[0]
}

#[test]
fn where_the_element_is_cut_the_menu_is_sent_as_it_always_was() {
    for (element, backdrop) in [
        (PEAK, Backdrop::Off),
        (MINIBAR, Backdrop::Acrylic),
        (MINIBAR, Backdrop::Mica),
    ] {
        let open = |works| {
            let mut a = over_playlist(element, works, 1.0, |l| {
                l.backdrop = backdrop;
                l.reach = Reach::Window;
                l.base.scheme = Scheme::Light;
            });
            a.set_focused(true);
            a.sync_frost(&mut Shows);
            frames(&mut a);
            open_order(&mut a);
            frames(&mut a);
            a
        };
        let new = open(true);
        let (_, cuts) = placed().unwrap();
        let old = open(false);
        assert!(!cuts.is_empty());
        for [x0, y0, w, h] in cuts {
            for (x, y) in (y0..y0 + h).flat_map(|y| (x0..x0 + w).map(move |x| (x, y))) {
                let (n, o) = (sent(&new, x, y), sent(&old, x, y));
                assert_eq!(n, o, "{backdrop:?} at {x},{y}: {n:08x}, was {o:08x}");
            }
        }
    }
}

#[test]
fn at_rest_nothing_is_asked_of_the_system() {
    let mut a = over_playlist(PEAK, true, 1.0, |_| {});
    let asked = || fake::with(|h| h.dui_shades);
    assert_eq!(asked(), 0, "no popup yet");
    open_order(&mut a);
    frames(&mut a);
    let n = asked();
    assert!(n > 0);
    // Frames with the menu open and nothing of it changed: the picture is not sent again.
    for _ in 0..5 {
        a.dirty = true;
        frames(&mut a);
    }
    assert_eq!(asked(), n);
    a.key_down(0x1b, Mods::NONE);
    frames(&mut a);
    assert_eq!(asked(), n + 1, "taken away once");
    for _ in 0..5 {
        a.dirty = true;
        frames(&mut a);
    }
    assert_eq!(asked(), n + 1);
}
