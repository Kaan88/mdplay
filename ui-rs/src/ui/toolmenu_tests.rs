//! Tests of the toolbar's items and their menu (D-045).

use super::*;
use crate::host::fake;
use ToolItem::*;

/// A fresh app over a stopped fake host, 1100x700 at 100%, Play and Pause apart.
fn app() -> App {
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    a.look.transport = Transport::Separate;
    a.apply_look();
    a
}

fn right_click(a: &mut App, x: f32, y: f32) {
    let (px, py) = ((x * a.scale) as i32, (y * a.scale) as i32);
    a.right_down(px, py);
    a.right_up(px, py, false);
}

/// The open menu's rows at level `k`: label (access keys taken out) and whether enabled.
fn rows(a: &App, k: usize) -> Vec<(String, bool)> {
    a.ctx
        .as_ref()
        .and_then(|c| c.menu(k))
        .map(|m| {
            m.items
                .iter()
                .map(|i| (i.label.replace('&', ""), i.enabled))
                .collect()
        })
        .unwrap_or_default()
}

/// Down lights the first row, Right opens its submenu.
fn open_first_sub(a: &mut App) {
    let c = a.ctx.as_mut().expect("menu");
    c.key(0x28, Mods::NONE);
    c.key(0x27, Mods::NONE);
}

fn labels(a: &App, k: usize) -> Vec<String> {
    rows(a, k).into_iter().map(|(l, _)| l).collect()
}

#[test]
fn a_tool_list_keeps_each_item_once_in_order_and_edits_in_place() {
    let mut l = ToolList::new([Next, Stop, Next, Order]);
    assert_eq!(
        l.as_slice(),
        [Next, Stop, Order],
        "a repeat kept at its first place"
    );
    l.insert_after(Some(Next), Random, None);
    assert_eq!(l.as_slice(), [Next, Random, Stop, Order]);
    l.insert_after(None, Volume, None);
    assert_eq!(
        l.as_slice(),
        [Next, Random, Stop, Order, Volume],
        "at the end"
    );
    l.insert_after(Some(Stop), Next, None);
    assert_eq!(l.len(), 5, "held already: nothing");
    l.replace(Stop, Play, None);
    assert_eq!(l.as_slice(), [Next, Random, Play, Order, Volume]);
    l.replace(Play, Order, None);
    assert_eq!(
        l.as_slice(),
        [Next, Random, Play, Order, Volume],
        "no repeat"
    );
    l.shift(Next, -1, None);
    assert_eq!(l.as_slice()[0], Next, "at the left end");
    l.shift(Next, 1, None);
    assert_eq!(l.as_slice()[..2], [Random, Next]);
    l.shift(Volume, 1, None);
    assert_eq!(l.as_slice()[4], Volume, "at the right end");
    l.remove(Random, None);
    assert_eq!(l.as_slice(), [Next, Play, Order, Volume]);
    assert_eq!(ToolList::DEFAULT.as_slice(), ToolItem::ALL);
}

#[test]
fn the_toolbar_is_saved_in_the_look_and_read_back() {
    use crate::look::Look;
    let d = Look::default();
    assert_eq!(d.toolbar, ToolList::DEFAULT);
    assert!(
        d.to_text()
            .contains("toolbar stop play pause previous next random order volume")
    );
    let mut l = Look::default();
    l.toolbar = ToolList::new([Order, Stop, Volume]);
    let back = Look::parse(&l.to_text());
    assert_eq!(back.toolbar.as_slice(), [Order, Stop, Volume]);
    assert_eq!(back.skin(None, None).toolbar, back.toolbar);
    // Empty is "none"; names it does not know are passed over; nothing known keeps the default.
    let mut none = Look::default();
    none.toolbar = ToolList::new([]);
    assert!(none.to_text().contains("toolbar none"));
    assert!(Look::parse(&none.to_text()).toolbar.is_empty());
    let odd = l
        .to_text()
        .replace("toolbar order stop volume", "toolbar eject next");
    assert_eq!(Look::parse(&odd).toolbar.as_slice(), [Next]);
    let odd = l
        .to_text()
        .replace("toolbar order stop volume", "toolbar eject");
    assert_eq!(Look::parse(&odd).toolbar, ToolList::DEFAULT);
}

#[test]
fn the_toolbar_places_its_items_in_its_order_and_leaves_the_rest_out() {
    let mut a = app();
    a.look.toolbar = ToolList::new([Order, Stop, Next, Volume]);
    a.apply_look();
    let l = a.geom();
    let x0 = l.order.x;
    assert_eq!(l.order.w, 150.0);
    assert_eq!(
        l.buttons[0].x,
        l.order.right() + 16.0,
        "Stop after the field"
    );
    assert_eq!(
        l.buttons[4].x,
        l.buttons[0].right() + 2.0,
        "Next beside Stop"
    );
    assert_eq!(l.volume.x, l.buttons[4].right() + 16.0);
    assert_eq!(l.volume_text.x, l.volume.right() + 8.0);
    for i in [1, 2, 3, 5] {
        assert_eq!(l.buttons[i].w, 0.0, "button {i} not on the toolbar");
    }
    // The toolbar starts where the transport did.
    let plain = App::new(1.0, 1100, 700).geom();
    assert_eq!(x0, plain.buttons[0].x);
    // Two fields side by side stand 18 apart.
    a.look.toolbar = ToolList::new([Order, Volume]);
    a.apply_look();
    let l = a.geom();
    assert_eq!(l.volume.x, l.order.right() + 18.0);
    // An empty toolbar: only ≡.
    a.look.toolbar = ToolList::new([]);
    a.apply_look();
    let l = a.geom();
    assert!(l.buttons.iter().all(|b| b.w == 0.0));
    assert_eq!((l.order.w, l.volume.w, l.volume_text.w), (0.0, 0.0, 0.0));
    assert!(l.menu.w > 0.0);
}

#[test]
fn with_the_seek_bar_in_the_toolbar_it_follows_the_first_run_of_buttons() {
    let mut a = app();
    a.look.seek = SeekBar::Toolbar;
    a.look.toolbar = ToolList::new([Stop, Next, Order, Play, Volume]);
    a.apply_look();
    let l = a.geom();
    assert_eq!(
        l.time_l.x,
        l.buttons[4].right() + 14.0,
        "after Stop and Next"
    );
    assert_eq!(
        l.order.x,
        l.time_r.right() + 28.0,
        "the rest after the block"
    );
    assert_eq!(l.buttons[1].x, l.order.right() + 16.0);
    assert_eq!(l.volume.x, l.buttons[1].right() + 16.0);
    // No buttons before a field: the block comes first.
    a.look.toolbar = ToolList::new([Order, Stop]);
    a.apply_look();
    let l = a.geom();
    assert_eq!(l.time_l.x, 10.0);
    assert_eq!(l.order.x, l.time_r.right() + 28.0);
}

#[test]
fn a_right_click_on_an_item_offers_to_replace_remove_move_add_and_reset() {
    let mut a = app();
    let next = a.geom().buttons[4];
    right_click(&mut a, next.cx(), next.cy());
    assert_eq!(a.tool_menu, Some(Some(Next)));
    assert_eq!(
        labels(&a, 0),
        [
            "Replace with",
            "Remove Next",
            "Move left",
            "Move right",
            "Add after it",
            "Reset toolbar"
        ]
    );
    // Every item is on the toolbar: nothing to replace it with or add; the toolbar is mdplay's.
    let r = rows(&a, 0);
    assert!(!r[0].1 && !r[4].1 && !r[5].1, "{r:?}");
    assert!(r[1].1 && r[2].1 && r[3].1);
    assert_eq!(a.menu_key(), Some(MenuKey::ToolItems(a.tool_menu_gen)));
    // Remove: saved, applied, gone from the toolbar.
    a.choose_context(CMD_REMOVE);
    assert!(a.ctx.is_none() && a.tool_menu.is_none());
    assert!(!a.look.toolbar.contains(Next));
    assert_eq!(a.geom().buttons[4].w, 0.0);
    assert!(
        fake::with(|h| h
            .look
            .contains("toolbar stop play pause previous random order volume")),
        "saved"
    );
}

#[test]
fn replace_with_and_add_offer_what_the_toolbar_lacks() {
    let mut a = app();
    a.look.toolbar = ToolList::new([Stop, Play, Order]);
    a.apply_look();
    let play = a.geom().buttons[1];
    right_click(&mut a, play.cx(), play.cy());
    let sub = ["Pause", "Previous", "Next", "Random", "Volume"];
    let k = |t: ToolItem| ToolItem::ALL.iter().position(|a| *a == t).unwrap_or(0) as u32;
    // Opened, "Replace with" lists them.
    open_first_sub(&mut a);
    assert_eq!(labels(&a, 1), sub);
    a.choose_context(CMD_REPLACE + k(Random));
    assert_eq!(a.look.toolbar.as_slice(), [Stop, Random, Order]);
    // Add after it.
    let random = a.geom().buttons[5];
    right_click(&mut a, random.cx(), random.cy());
    a.choose_context(CMD_ADD + k(Volume));
    assert_eq!(a.look.toolbar.as_slice(), [Stop, Random, Volume, Order]);
    // Move left, then right.
    let vol = a.geom().volume;
    right_click(&mut a, vol.cx(), vol.cy());
    a.choose_context(CMD_LEFT);
    assert_eq!(a.look.toolbar.as_slice(), [Stop, Volume, Random, Order]);
    let order = a.geom().order;
    right_click(&mut a, order.cx(), order.cy());
    assert!(!rows(&a, 0)[3].1, "Move right: at the right end");
    a.close_context();
    // Reset.
    right_click(&mut a, order.cx(), order.cy());
    a.choose_context(CMD_RESET);
    assert_eq!(a.look.toolbar, ToolList::DEFAULT);
}

#[test]
fn the_toolbars_empty_part_offers_add_and_reset_and_adds_at_the_end() {
    let mut a = app();
    a.look.toolbar = ToolList::new([Stop, Order]);
    a.apply_look();
    let l = a.geom();
    let (x, y) = (l.order.right() + 60.0, l.tool.cy());
    right_click(&mut a, x, y);
    assert_eq!(a.tool_menu, Some(None));
    assert_eq!(labels(&a, 0), ["Add", "Reset toolbar"]);
    a.choose_context(CMD_ADD + 4);
    assert_eq!(a.look.toolbar.as_slice(), [Stop, Order, Next]);
}

#[test]
fn the_volumes_text_is_the_volumes_and_menu_seek_and_titles_are_not_the_toolbars() {
    let mut a = app();
    let l = a.geom();
    assert_eq!(
        a.tool_target(l.volume_text.cx(), l.volume_text.cy()),
        Some(Some(Volume))
    );
    assert_eq!(a.tool_target(l.menu.cx(), l.menu.cy()), None, "≡");
    assert_eq!(
        a.tool_target(l.seek.cx(), l.seek.cy()),
        None,
        "the seek row"
    );
    right_click(&mut a, l.menu.cx(), l.menu.cy());
    assert!(a.ctx.is_none() && a.tool_menu.is_none());
    // A release away from the press opens nothing.
    let b = l.buttons[0];
    a.right_down(b.cx() as i32, b.cy() as i32);
    a.right_up(l.buttons[3].cx() as i32, b.cy() as i32, false);
    assert!(a.ctx.is_none());
}

#[test]
fn beside_one_play_pause_pause_is_not_offered_and_play_is_named_for_both() {
    let mut a = app();
    a.look.transport = Transport::Toggle;
    a.look.toolbar = ToolList::new([Stop, Play, Order]);
    a.apply_look();
    let play = a.geom().buttons[1];
    right_click(&mut a, play.cx(), play.cy());
    assert_eq!(labels(&a, 0)[1], "Remove Play/Pause");
    open_first_sub(&mut a);
    assert!(
        !labels(&a, 1).contains(&"Pause".to_string()),
        "{:?}",
        labels(&a, 1)
    );
}

#[test]
fn beside_one_play_pause_a_move_passes_over_the_hidden_pause() {
    // The default look: one Play/Pause, Pause held in the list after Play but not shown.
    fake::reset();
    let mut a = App::new(1.0, 1100, 700);
    assert_eq!(a.skin.transport, Transport::Toggle);
    let l = a.geom();
    let (play, prev) = (l.buttons[1], l.buttons[3]);
    // At the default, with Pause hidden, there is nothing to reset.
    right_click(&mut a, prev.cx(), prev.cy());
    assert!(!rows(&a, 0)[5].1, "Reset toolbar: the default shows");
    a.choose_context(CMD_LEFT);
    let l = a.geom();
    assert!(
        l.buttons[3].x < l.buttons[1].x,
        "Previous now left of Play/Pause"
    );
    assert_eq!(l.buttons[3].x, play.x, "in Play/Pause's place");
    assert_eq!(
        &a.look.toolbar.as_slice()[..4],
        [Stop, Previous, Play, Pause],
        "Pause kept after Play"
    );
    // And back: right of Play/Pause, past the hidden Pause.
    let p = a.geom().buttons[3];
    right_click(&mut a, p.cx(), p.cy());
    a.choose_context(CMD_RIGHT);
    assert_eq!(a.look.toolbar, ToolList::DEFAULT);
    assert_eq!(a.geom().buttons[3].x, prev.x);
    // Where the hidden Pause alone stands apart from the default, what shows is the default:
    // nothing to reset.
    a.look.toolbar = ToolList::new([Stop, Play, Previous, Next, Random, Order, Volume, Pause]);
    a.apply_look();
    right_click(&mut a, prev.cx(), prev.cy());
    assert!(!rows(&a, 0)[5].1, "Reset toolbar: the default shows");
    a.close_context();
    a.look.toolbar = ToolList::DEFAULT;
    a.apply_look();
    // Play/Pause's own move right takes its hidden Pause along.
    right_click(&mut a, play.cx(), play.cy());
    a.choose_context(CMD_RIGHT);
    let l = a.geom();
    assert!(
        l.buttons[1].x > l.buttons[3].x,
        "Play/Pause right of Previous"
    );
    assert_eq!(
        &a.look.toolbar.as_slice()[..5],
        [Stop, Previous, Play, Pause, Next]
    );
    // Add after it goes after the Pause it carries; replaced or removed, its Pause goes with it.
    a.look.toolbar = ToolList::new([Stop, Play, Pause, Previous]);
    a.apply_look();
    let play = a.geom().buttons[1];
    right_click(&mut a, play.cx(), play.cy());
    a.choose_context(CMD_ADD + 4);
    assert_eq!(
        a.look.toolbar.as_slice(),
        [Stop, Play, Pause, Next, Previous]
    );
    let play = a.geom().buttons[1];
    right_click(&mut a, play.cx(), play.cy());
    a.choose_context(CMD_REPLACE + 5);
    assert_eq!(a.look.toolbar.as_slice(), [Stop, Random, Next, Previous]);
    a.look.toolbar = ToolList::new([Stop, Play, Pause]);
    a.apply_look();
    let play = a.geom().buttons[1];
    right_click(&mut a, play.cx(), play.cy());
    // Only the hidden Pause after it: nothing to move right past.
    assert!(!rows(&a, 0)[3].1, "Move right disabled");
    assert!(rows(&a, 0)[2].1, "Move left enabled");
    a.choose_context(CMD_REMOVE);
    assert_eq!(a.look.toolbar.as_slice(), [Stop]);
}

#[test]
fn a_move_swaps_with_the_visible_neighbour_and_a_hidden_item_keeps_its_place_after_its_own() {
    // Every order of six items, Pause hidden or not, every item moved either way.
    fn perms(v: &mut Vec<ToolItem>, k: usize, out: &mut Vec<Vec<ToolItem>>) {
        if k == v.len() {
            out.push(v.clone());
            return;
        }
        for i in k..v.len() {
            v.swap(k, i);
            perms(v, k + 1, out);
            v.swap(k, i);
        }
    }
    let mut all = Vec::new();
    perms(
        &mut vec![Stop, Play, Pause, Previous, Next, Order],
        0,
        &mut all,
    );
    assert_eq!(all.len(), 720);
    for list in &all {
        for hidden in [None, Some(Pause)] {
            let l0 = ToolList::new(list.iter().copied());
            let seen0 = l0.visible(hidden);
            for &t in list {
                for by in [-1isize, 1] {
                    let mut l = l0;
                    l.shift(t, by, hidden);
                    let mut a = l.as_slice().to_vec();
                    let mut b = l0.as_slice().to_vec();
                    a.sort_by_key(|x| x.name());
                    b.sort_by_key(|x| x.name());
                    assert_eq!(a, b, "nothing added or lost");
                    // What shows: t swapped with its neighbour, or nothing at an end.
                    let mut want = seen0.as_slice().to_vec();
                    if let Some(i) = want.iter().position(|x| *x == t)
                        && let Some(j) = i.checked_add_signed(by).filter(|j| *j < want.len())
                    {
                        want.swap(i, j);
                    }
                    assert_eq!(l.visible(hidden).as_slice(), want, "{list:?} {t:?} {by}");
                    // A hidden item stays after the item it followed (or first, if it was).
                    if let Some(h) = hidden {
                        let before = |l: &ToolList| {
                            l.position(h)
                                .and_then(|i| i.checked_sub(1))
                                .map(|i| l.as_slice()[i])
                        };
                        assert_eq!(before(&l), before(&l0), "{list:?} {t:?} {by}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_tool_list_moves_among_what_shows() {
    let mut l = ToolList::new([Stop, Play, Pause, Previous]);
    l.shift(Previous, -1, Some(Pause));
    assert_eq!(l.as_slice(), [Stop, Previous, Play, Pause]);
    l.shift(Play, 1, Some(Pause));
    assert_eq!(
        l.as_slice(),
        [Stop, Previous, Play, Pause],
        "at the right end: nothing"
    );
    l.shift(Pause, -1, Some(Pause));
    assert_eq!(
        l.as_slice(),
        [Stop, Previous, Play, Pause],
        "a hidden one: nothing"
    );
    l.shift(Stop, 1, Some(Pause));
    assert_eq!(l.as_slice(), [Previous, Stop, Play, Pause]);
    l.shift(Stop, 1, Some(Pause));
    assert_eq!(
        l.as_slice(),
        [Previous, Play, Pause, Stop],
        "past Play and its Pause"
    );
    assert_eq!(l.visible(Some(Pause)).as_slice(), [Previous, Play, Stop]);
}

#[test]
fn the_toolbars_menu_stays_through_a_selection_change_and_each_opening_is_its_own() {
    let mut a = app();
    let b = a.geom().buttons[4];
    right_click(&mut a, b.cx(), b.cy());
    let first = a.menu_key();
    a.event(host::EV_SELECTION, 0.0);
    assert!(a.ctx.is_some() && a.tool_menu.is_some(), "kept open");
    a.close_context();
    right_click(&mut a, b.cx(), b.cy());
    assert_ne!(a.menu_key(), first, "a second opening has its own entrance");
}

#[test]
fn a_right_press_lost_to_capture_focus_or_the_palette_opens_nothing_on_its_release() {
    for lose in 0..3 {
        let mut a = app();
        let b = a.geom().buttons[4];
        let (px, py) = (b.cx() as i32, b.cy() as i32);
        a.right_down(px, py);
        assert!(a.tool_right.is_some());
        match lose {
            0 => a.cancel_drag(),
            1 => a.close_popups_on_deactivate(),
            _ => {
                fake::fake_main_menus();
                a.open_palette();
                a.apply_actions();
                assert!(a.palette_open());
                a.paint();
                // A right press outside the card closes the palette and starts nothing.
                a.right_down(px, py);
                assert!(a.palette.is_none());
            }
        }
        assert!(a.tool_right.is_none(), "case {lose}");
        a.right_up(px, py, false);
        assert!(a.ctx.is_none(), "case {lose}");
    }
}

#[test]
fn the_seek_block_in_the_toolbar_and_the_menu_bars_titles_are_not_the_toolbars() {
    fake::reset();
    fake::fake_main_menus();
    let mut a = App::new(1.0, 1100, 700);
    a.look.seek = SeekBar::Toolbar;
    a.look.menubar = MenuBar::Toolbar;
    a.apply_look();
    a.paint();
    let l = a.geom();
    let y = l.tool.cy();
    assert!(a.bar_space().inline > 0.0, "titles in the toolbar");
    for x in [
        l.time_l.cx(),
        l.time_l.right() + 4.0,
        l.seek.cx(),
        l.time_r.x - 4.0,
        l.time_r.cx(),
        12.0,
    ] {
        assert_eq!(a.tool_target(x, y), None, "at {x}");
    }
    // Past the block, before the order field, is the toolbar's empty part.
    assert_eq!(a.tool_target(l.time_r.right() + 6.0, y), Some(None));
}

#[test]
fn with_no_room_for_the_seek_bar_what_follows_closes_up_to_the_buttons() {
    // A long menu bar in the toolbar, at the smallest window: no room for the bar at all.
    let tools = Tools {
        toggle: false,
        seek: SeekBar::Toolbar,
        items: ToolList::new([Stop, Order, Play]),
    };
    let bar = menubar::Space {
        row: 0.0,
        inline: 480.0,
    };
    let l = layout_with(MIN_W, 700.0, bar, tools, 0.0);
    assert_eq!(l.seek.w, 0.0, "no bar");
    assert_eq!(l.order.w, 0.0, "the field dropped first");
    assert_eq!(
        l.buttons[1].x,
        l.buttons[0].right() + 16.0,
        "Play after Stop, no gap"
    );
}
