//! Hosting foobar2000's own UI elements in the layout (D-039).

use super::dui::{self, Hosted, Want, pane_title};
use super::*;
use crate::host::fake;
use crate::layout::edit::CATALOG;
use edit::{KIND_REPLACE, KIND_TAB, element_cmd};

const CONSOLE: &str = "5b652d25-ce44-4737-99bb-a3ab2c0506ff";
const SPECTRUM: &str = "d947777c-94c7-409a-b02c-9b0eb9e374fa";
const PEAK: &str = "0f1a7b3d-4c25-4e6b-9a8f-2d7c6e5b4a39";

fn offer() {
    fake::with(|h| {
        h.dui = vec![
            (
                PEAK.into(),
                "Peak meter".into(),
                "Playback visualisation".into(),
            ),
            (
                SPECTRUM.into(),
                "Spectrum".into(),
                "Playback visualisation".into(),
            ),
            (CONSOLE.into(), "Console".into(), "Utility".into()),
        ]
    });
}

/// The hosting calls made since the last ask, as text.
fn dui_calls() -> Vec<String> {
    fake::with(|h| {
        let all = std::mem::take(&mut h.calls);
        all.into_iter().filter(|c| c.starts_with("dui_")).collect()
    })
}

fn slot(guid: &str) -> String {
    dui::slot_id(guid)
}

/// The default layout with foobar2000's Console in place of mdplay's placeholder of that name: the
/// stack's third tab, not showing.
fn console_layout() -> Layout {
    let mut l = Layout::default_layout();
    assert!(l.replace("console", &slot(CONSOLE)));
    l
}

/// An app over `lay`, painted and synced once, its hosting calls taken.
fn hosting(lay: Layout) -> App {
    fake::reset();
    offer();
    let mut a = App::new(1.0, 1100, 700);
    a.set_layout(lay);
    a.paint();
    a.dui_sync();
    a
}

fn want(element: &str, x: f32, shown: bool) -> Want {
    Want {
        element: element.to_string(),
        rect: Rect::new(x, 10.0, 100.0, 50.0),
        card: Rect::new(x, 10.0, 100.0, 50.0),
        shown,
    }
}

#[test]
fn a_hosted_slot_is_named_by_its_guid_and_reads_back_from_the_saved_text() {
    assert_eq!(slot(CONSOLE), format!("dui.{CONSOLE}"));
    assert_eq!(dui::guid_of(&slot(CONSOLE)), Some(CONSOLE));
    for other in [
        "console",
        "dui.",
        "dui.5B652D25-CE44-4737-99BB-A3AB2C0506FF",
        "dui.5b652d25-ce44-4737-99bb-a3ab2c0506f",
        "dui.5b652d25ce44-4737-99bb-a3ab2c0506ff0",
        "dui.{5b652d25-ce44-4737-99bb-a3ab2c0506}",
    ] {
        assert_eq!(dui::guid_of(other), None, "{other}");
    }
    let l = console_layout();
    let back = Layout::parse(&l.to_text()).expect("the saved text reads back");
    assert_eq!(back, l);
    assert!(back.contains(&slot(CONSOLE)));
}

#[test]
fn the_catalog_reads_the_shims_elements_and_leaves_out_what_does_not_read() {
    fake::reset();
    offer();
    fake::with(|h| {
        h.dui
            .push(("not-a-guid".into(), "Broken".into(), "Utility".into()));
        h.dui
            .push((CONSOLE.to_uppercase(), "Shouting".into(), "Utility".into()));
        h.dui.push((PEAK.into(), "  ".into(), "Utility".into()));
    });
    let mut h = Hosted::default();
    assert!(
        h.catalog_read().is_none(),
        "nothing is asked until it is needed"
    );
    let names: Vec<String> = h.catalog().iter().map(|e| e.name.clone()).collect();
    assert_eq!(names, ["Peak meter", "Spectrum", "Console"]);
    assert_eq!(h.catalog()[2].group, "Utility");
    assert_eq!(h.name(&slot(SPECTRUM)), Some("Spectrum"));
    assert_eq!(
        h.name("spectrum"),
        None,
        "mdplay's own placeholder is not one of them"
    );
}

#[test]
fn a_split_slot_is_shown_and_a_stacks_other_tabs_are_kept_hidden() {
    let mut l = console_layout();
    assert!(l.replace("album-art", &slot(PEAK)));
    let s = l.solve(Rect::new(0.0, 0.0, 1000.0, 600.0));
    let mut w = Vec::new();
    dui::wants(l.root(), &s, &mut w);
    assert_eq!(w.len(), 2);
    assert_eq!(w[0].element, slot(PEAK));
    assert!(w[0].shown);
    assert_eq!(
        w[0].rect,
        l.element_rect(Rect::new(0.0, 0.0, 1000.0, 600.0), &slot(PEAK))
            .unwrap()
    );
    assert_eq!(w[1].element, slot(CONSOLE));
    assert!(!w[1].shown, "the stack shows its first tab");
    let SolvedKind::Split { children, .. } = &s.kind else {
        panic!("a split")
    };
    let SolvedKind::Split {
        children: right, ..
    } = &children[1].kind
    else {
        panic!("a split")
    };
    let SolvedKind::Tabs { content, .. } = &right[1].kind else {
        panic!("a stack")
    };
    assert_eq!(
        w[1].rect, *content,
        "a tab's element fills the stack's page"
    );
}

#[test]
fn sync_makes_places_once_moves_hides_and_destroys() {
    fake::reset();
    offer();
    let mut h = Hosted::default();
    h.sync(&[want(&slot(CONSOLE), 0.0, true)], false, &[], 1.5, 0);
    assert_eq!(
        dui_calls(),
        [
            format!("dui_create 1 {CONSOLE}"),
            "dui_place 1 0,15,150,75 1 []".to_string(),
        ],
        "made, then put at its place in physical pixels and shown"
    );
    assert!(h.is_live(&slot(CONSOLE)));
    assert_eq!(h.element_of(1), Some(slot(CONSOLE).as_str()));

    // The same frame again asks nothing of the host.
    h.sync(&[want(&slot(CONSOLE), 0.0, true)], false, &[], 1.5, 0);
    assert!(dui_calls().is_empty());

    // Moved; then its tab is not the one showing; then everything is hidden.
    h.sync(&[want(&slot(CONSOLE), 20.0, true)], false, &[], 1.5, 0);
    assert_eq!(dui_calls(), ["dui_place 1 30,15,150,75 1 []"]);
    h.sync(&[want(&slot(CONSOLE), 20.0, false)], false, &[], 1.5, 0);
    assert_eq!(dui_calls(), ["dui_place 1 30,15,150,75 0 []"]);
    h.sync(&[want(&slot(CONSOLE), 20.0, true)], false, &[], 1.5, 0);
    assert_eq!(dui_calls(), ["dui_place 1 30,15,150,75 1 []"]);
    h.sync(&[want(&slot(CONSOLE), 20.0, true)], true, &[], 1.5, 0);
    assert_eq!(
        dui_calls(),
        ["dui_place 1 30,15,150,75 0 []"],
        "hidden, not destroyed"
    );

    // A second element takes the next handle; the first leaves the layout and is destroyed.
    h.sync(&[want(&slot(SPECTRUM), 0.0, true)], false, &[], 1.0, 0);
    assert_eq!(
        dui_calls(),
        [
            "dui_destroy 1".to_string(),
            format!("dui_create 2 {SPECTRUM}"),
            "dui_place 2 0,10,100,50 1 []".to_string(),
        ]
    );
    assert!(!h.is_live(&slot(CONSOLE)));

    h.destroy_all();
    assert_eq!(dui_calls(), ["dui_destroy 2"]);
    assert!(!h.any());
}

#[test]
fn a_popup_over_an_element_is_cut_out_of_it_and_one_elsewhere_is_not() {
    fake::reset();
    offer();
    let mut h = Hosted::default();
    let w = [
        want(&slot(CONSOLE), 0.0, true),
        want(&slot(PEAK), 300.0, true),
    ];
    let menu = Rect::new(80.0, 0.0, 40.0, 30.0);
    h.sync(&w, false, &[menu], 1.0, 0);
    let calls = dui_calls();
    assert!(
        calls.contains(&"dui_place 1 0,10,100,50 1 [80, 0, 40, 30]".to_string()),
        "{calls:?}"
    );
    assert!(
        calls.contains(&"dui_place 2 300,10,100,50 1 []".to_string()),
        "{calls:?}"
    );
    // The popup closes: the cut goes.
    h.sync(&w, false, &[], 1.0, 0);
    assert_eq!(dui_calls(), ["dui_place 1 0,10,100,50 1 []"]);
    // A hidden element is given no cut.
    h.sync(
        &[want(&slot(CONSOLE), 0.0, false), w[1].clone()],
        false,
        &[menu],
        1.0,
        0,
    );
    assert_eq!(dui_calls(), ["dui_place 1 0,10,100,50 0 []"]);
}

#[test]
fn an_element_that_cannot_be_made_is_not_tried_again_until_its_slot_comes_back() {
    fake::reset();
    offer();
    fake::with(|h| h.dui_fails.push(SPECTRUM.into()));
    let mut h = Hosted::default();
    let missing = "dui.00000000-0000-0000-0000-000000000001";
    let w = [want(&slot(SPECTRUM), 0.0, true), want(missing, 200.0, true)];
    h.sync(&w, false, &[], 1.0, 0);
    assert_eq!(
        dui_calls(),
        [
            format!("dui_create 1 {SPECTRUM}"),
            "dui_create 2 00000000-0000-0000-0000-000000000001".to_string(),
        ]
    );
    assert!(h.has_failed(&slot(SPECTRUM)) && h.has_failed(missing));
    assert_eq!(
        pane_title(&h, &slot(SPECTRUM), false),
        "Spectrum could not be shown"
    );
    assert_eq!(
        pane_title(&h, missing, false),
        "This element is not installed"
    );
    h.sync(&w, false, &[], 1.0, 0);
    assert!(
        dui_calls().is_empty(),
        "every frame would run its failing code again"
    );
    // Out of the layout and back: tried again.
    h.sync(&[], false, &[], 1.0, 0);
    h.sync(&w[..1], false, &[], 1.0, 0);
    assert_eq!(dui_calls(), [format!("dui_create 3 {SPECTRUM}")]);
}

#[test]
fn a_pane_names_its_element_only_while_the_element_is_hidden() {
    fake::reset();
    offer();
    let mut h = Hosted::default();
    h.catalog();
    assert_eq!(
        pane_title(&h, &slot(CONSOLE), false),
        "Console",
        "not made yet"
    );
    h.sync(&[want(&slot(CONSOLE), 0.0, true)], false, &[], 1.0, 0);
    assert_eq!(
        pane_title(&h, &slot(CONSOLE), false),
        "",
        "the element covers it"
    );
    assert_eq!(pane_title(&h, &slot(CONSOLE), true), "Console");
}

#[test]
fn the_app_hosts_the_layouts_elements_after_a_frame_and_follows_its_tabs() {
    let mut a = hosting(console_layout());
    let calls = dui_calls();
    assert!(
        calls.contains(&format!("dui_create 1 {CONSOLE}")),
        "{calls:?}"
    );
    let place = calls
        .iter()
        .find(|c| c.starts_with("dui_place 1"))
        .expect("placed");
    assert!(
        place.contains(" 0 []"),
        "its tab is not the one showing: {place}"
    );
    assert!(calls.iter().any(|c| c == "dui_edit 0"));
    assert!(
        calls.iter().any(|c| c.starts_with("dui_theme")),
        "{calls:?}"
    );

    // The element asks to be shown: its tab comes to the front and the tree is saved.
    a.event(host::EV_DUI_ACTIVATE, 1.0);
    let SolvedKind::Split { children, .. } = &a.lay.solve(a.main_rect()).kind else {
        panic!()
    };
    let SolvedKind::Split {
        children: right, ..
    } = &children[1].kind
    else {
        panic!()
    };
    assert!(matches!(right[1].kind, SolvedKind::Tabs { active: 2, .. }));
    let writes: Vec<String> = fake::with(|h| h.calls.clone())
        .into_iter()
        .filter(|c| c.starts_with("layout set "))
        .collect();
    assert_eq!(writes.len(), 1, "saved once");
    a.paint();
    a.dui_sync();
    let calls = dui_calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(
        calls[0].starts_with("dui_place 1") && calls[0].contains(" 1 []"),
        "{calls:?}"
    );

    // An unknown handle, a nonsense value: nothing.
    for v in [7.0, 0.0, -1.0, f64::NAN, 1e12] {
        a.event(host::EV_DUI_ACTIVATE, v);
    }
    assert!(fake::with(|h| h
        .calls
        .iter()
        .all(|c| !c.starts_with("layout set "))));
}

#[test]
fn an_app_with_no_hosted_slot_asks_the_shim_nothing() {
    let mut a = hosting(Layout::default_layout());
    a.paint();
    a.dui_sync();
    // The theme alone, once: foobar2000's UI configuration is answered from it whatever the
    // layout holds (D-057). No catalog read, no edit mode, no element.
    let calls = dui_calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].starts_with("dui_theme "), "{calls:?}");
    a.paint();
    a.dui_sync();
    assert!(dui_calls().is_empty(), "nothing changed: nothing said");
}

#[test]
fn the_theme_is_told_when_the_app_is_made_before_any_frame() {
    // A start minimized or to the tray paints nothing, and foobar2000's dialogs ask its UI
    // configuration all the same (D-057).
    fake::reset();
    let _a = App::new(1.0, 1100, 700);
    let calls = dui_calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].starts_with("dui_theme "), "{calls:?}");
}

#[test]
fn layout_editing_and_the_look_dialog_hide_the_elements_and_the_panes_name_them() {
    let mut l = Layout::default_layout();
    assert!(l.replace("album-art", &slot(PEAK)));
    let mut a = hosting(l);
    assert!(
        dui_calls()
            .iter()
            .any(|c| c.starts_with("dui_place 1") && c.contains(" 1 []"))
    );
    a.enter_edit();
    a.paint();
    a.dui_sync();
    let calls = dui_calls();
    assert!(calls.contains(&"dui_edit 1".to_string()), "{calls:?}");
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("dui_place 1") && c.contains(" 0 []")),
        "{calls:?}"
    );
    assert_eq!(pane_title(&a.dui, &slot(PEAK), true), "Peak meter");
    a.leave_edit();
    a.paint();
    a.dui_sync();
    let calls = dui_calls();
    assert!(calls.contains(&"dui_edit 0".to_string()), "{calls:?}");
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("dui_place 1") && c.contains(" 1 []")),
        "{calls:?}"
    );

    a.open_look();
    a.paint();
    a.dui_sync();
    assert!(
        dui_calls()
            .iter()
            .any(|c| c.starts_with("dui_place 1") && c.contains(" 0 []"))
    );
}

#[test]
fn an_open_menu_over_an_element_is_cut_out_of_it() {
    let mut l = Layout::default_layout();
    assert!(l.replace("album-art", &slot(PEAK)));
    let mut a = hosting(l);
    dui_calls();
    // The palette reaches over the album art's place on the left, where the element is.
    fake::fake_main_menus();
    a.paint();
    assert!(a.key_unclaimed(
        0x50,
        Mods {
            shift: true,
            ctrl: true,
            alt: false
        }
    ));
    a.apply_actions();
    assert!(a.palette_open());
    a.paint();
    a.dui_sync();
    let calls = dui_calls();
    let place = calls
        .iter()
        .find(|c| c.starts_with("dui_place 1"))
        .expect("re-placed");
    assert!(
        !place.ends_with("[]"),
        "the palette over it is cut out: {place}"
    );
    a.child_pressed();
    assert!(
        !a.palette_open(),
        "a press in the element closes the palette"
    );
    a.paint();
    a.dui_sync();
    assert!(
        dui_calls()
            .iter()
            .any(|c| c.starts_with("dui_place 1") && c.ends_with("[]"))
    );
}

#[test]
fn the_layout_menu_offers_foobar2000s_elements_by_group_and_places_them() {
    fake::reset();
    offer();
    let mut a = App::new(1.0, 1100, 700);
    a.set_layout(console_layout());
    a.enter_edit();
    a.paint();
    let level = a.build_edit_menu("playlist");
    let sub = |n: &crate::ctxmenu::Node| match &n.kind {
        crate::ctxmenu::Entry::Sub(s) => s.clone(),
        _ => panic!("a submenu"),
    };
    let replace = sub(&level.nodes[0]);
    let labels: Vec<&str> = replace.nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Console",
            "Properties",
            "Playlists",
            "Artwork and lyrics",
            "ListenBrainz",
            "Empty",
            "Playback visualisation",
            "Utility"
        ],
        "mdplay's own free ones (the empty element always, D-104), then a submenu per group; \
         mdplay's Console in use is left out, foobar2000's Console in use is offered again \
         as another instance (D-101)"
    );
    assert!(replace.nodes[6].sep_before);
    let vis = sub(&replace.nodes[6]);
    let names: Vec<&str> = vis.nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(names, ["Peak meter", "Spectrum"]);

    // Choosing one puts its slot there.
    let crate::ctxmenu::Entry::Command(id) = vis.nodes[1].kind else {
        panic!("a command")
    };
    assert_eq!(id, element_cmd(KIND_REPLACE, CATALOG.len() + 1));
    a.edit_command("album-art", id);
    assert!(a.lay.contains(&slot(SPECTRUM)) && !a.lay.contains("album-art"));
    a.edit_command("playlist", element_cmd(KIND_TAB, CATALOG.len()));
    assert!(a.lay.contains(&slot(PEAK)));
    // An index past the catalog does nothing.
    let before = a.lay.clone();
    a.edit_command("playlist", element_cmd(KIND_TAB, CATALOG.len() + 3));
    assert_eq!(a.lay, before);
    // foobar2000's Console, already in the tree, is added as its instance 2, then 3 (D-101).
    a.edit_command("playlist", element_cmd(KIND_TAB, CATALOG.len() + 2));
    assert!(a.lay.contains(&format!("{}.2", slot(CONSOLE))));
    a.edit_command("playlist", element_cmd(KIND_TAB, CATALOG.len() + 2));
    assert!(a.lay.contains(&format!("{}.3", slot(CONSOLE))));
}

#[test]
fn the_theme_goes_to_the_shim_once_and_again_only_when_it_changes() {
    let mut a = hosting(console_layout());
    let themes = |c: &[String]| c.iter().filter(|c| c.starts_with("dui_theme")).count();
    assert_eq!(themes(&dui_calls()), 1);
    a.paint();
    a.dui_sync();
    assert_eq!(themes(&dui_calls()), 0);
    a.resize(1100, 700, 2.0);
    let calls = dui_calls();
    let t: Vec<&String> = calls
        .iter()
        .filter(|c| c.starts_with("dui_theme"))
        .collect();
    assert_eq!(t.len(), 1, "{calls:?}");
    assert!(
        t[0].ends_with(" 26 24"),
        "body and compact fonts follow the scale before a paint: {}",
        t[0]
    );
}

#[test]
fn a_failed_theme_is_retried_on_the_next_host_sync() {
    let mut a = hosting(console_layout());
    dui_calls();
    fake::with(|h| h.fail_dui_theme_once = true);
    let themes = || {
        dui_calls()
            .into_iter()
            .filter(|c| c.starts_with("dui_theme "))
            .collect::<Vec<_>>()
    };
    a.resize(1100, 700, 2.0);
    let failed = themes();
    assert_eq!(failed.len(), 1);
    assert!(failed[0].ends_with(" 26 24"));
    a.dui_sync();
    assert_eq!(themes(), failed, "retry the unpublished theme");
    a.dui_sync();
    assert!(themes().is_empty(), "cache the acknowledged theme");
}

#[test]
fn a_failed_edit_mode_change_is_retried_on_the_next_host_sync() {
    let mut a = hosting(console_layout());
    a.dui_sync();
    dui_calls();
    let edit_calls = || {
        dui_calls()
            .into_iter()
            .filter(|c| c.starts_with("dui_edit "))
            .collect::<Vec<_>>()
    };
    fake::with(|h| h.fail_dui_edit_once = true);
    a.editing = true;
    a.dui_sync();
    assert_eq!(edit_calls(), ["dui_edit 1"]);
    a.dui_sync();
    assert_eq!(
        edit_calls(),
        ["dui_edit 1"],
        "retry the unpublished edit mode"
    );
    a.dui_sync();
    assert!(edit_calls().is_empty());
}

#[test]
fn hosted_elements_receive_the_current_look_in_light_and_dark() {
    let mut a = hosting(peak_layout());
    dui_calls();
    for (scheme, dark) in [("light", 0), ("dark", 1)] {
        assert!(a.open_look_file(&format!(
            "mdplay-look 1\nscheme {scheme}\ncolour.text #123456\ncolour.page #234567\n\
             accent #345678\ncolour.selection #456789\n"
        )));
        let accent = dui::hex(a.skin.pal.accent);
        let calls = dui_calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(
            calls[0].starts_with(&format!(
                "dui_theme 123456 234567 {accent:06x} 456789 {dark} "
            )),
            "{calls:?}"
        );
    }
}

#[test]
fn the_hosted_panel_background_and_edge_use_the_look() {
    let mut a = hosting(peak_layout());
    for scheme in ["light", "dark"] {
        assert!(a.open_look_file(&format!(
            "mdplay-look 1\nscheme {scheme}\ndepth tones\nbackdrop off\n"
        )));
        a.look.hosted_panel_style = true;
        a.paint();
        let pane = a.lay.element_rect(a.main_rect(), &slot(PEAK)).unwrap();
        let [x, y, _, height] = dui::to_px(pane, 1.0);
        let pixel = |a: &App, x: i32| {
            let b = a.bitmap();
            let i = ((y + height / 2) as usize * b.width as usize + x as usize) * 4;
            [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
        };
        assert_eq!(pixel(&a, x), a.skin.pal.line, "{scheme} edge");
        assert_eq!(pixel(&a, x + 1), a.skin.pal.page, "{scheme} surround");
        assert_ne!(a.skin.pal.page, a.skin.pal.bar);
        a.look.hosted_panel_style = false;
        a.paint();
        assert_eq!(pixel(&a, x + 1), a.skin.pal.bar, "{scheme} opt-out");
    }
}

#[test]
fn styling_reserves_the_surround_outside_the_child_window() {
    let mut a = hosting(peak_layout());
    a.look.depth = Depth::Tones;
    a.look.hosted_panel_style = true;
    a.apply_look();
    for scale in [1.0, 1.25, 1.5, 1.75] {
        a.resize(1651, 1051, scale);
        let pane = a.lay.element_rect(a.main_rect(), &slot(PEAK)).unwrap();
        let [x, y, w, h] = dui::to_px(pane, scale);
        dui_calls();
        a.dui_sync();
        let [cx, cy, cw, ch] = placed_child();
        let page_pixels = [
            cx - x - 1,
            cy - y - 1,
            x + w - cx - cw - 1,
            y + h - cy - ch - 1,
        ];
        assert_eq!(page_pixels, [1, 1, 1, 1], "scale {scale}");
    }
}

fn placed_child() -> [i32; 4] {
    let calls = dui_calls();
    let rect = calls
        .iter()
        .find_map(|c| c.strip_prefix("dui_place 1 "))
        .unwrap_or_else(|| panic!("{calls:?}"));
    let (rect, placement) = rect.split_once(' ').unwrap();
    assert!(placement.starts_with("1 "), "{calls:?}");
    rect.split(',')
        .map(|v| v.parse().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

#[test]
fn closing_the_window_destroys_every_element() {
    let mut a = hosting(console_layout());
    dui_calls();
    a.dui_destroy_all();
    assert_eq!(dui_calls(), ["dui_destroy 1"]);
    a.dui_sync();
    let calls = dui_calls();
    assert!(
        calls.iter().any(|c| c.starts_with("dui_create")),
        "a later frame makes it again"
    );
}

#[test]
fn a_hosted_slots_tab_and_chip_carry_the_elements_name() {
    let mut a = hosting(console_layout());
    assert!(
        a.dui.catalog_read().is_some(),
        "read once a hosted slot is in the layout"
    );
    assert!(
        a.dirty,
        "the frame drawn before the names were known is drawn again"
    );
    let named = |a: &App, e: &str| dui::slot_title(&a.dui, &crate::layout::Slot::new(e));
    assert_eq!(named(&a, &slot(CONSOLE)), "Console");
    assert_eq!(
        named(&a, "album-art"),
        "Album art",
        "mdplay's own keep their names"
    );
    assert_eq!(
        named(&a, "dui.00000000-0000-0000-0000-000000000001"),
        "Missing element"
    );
    let before = Hosted::default();
    assert_eq!(
        dui::slot_title(&before, &crate::layout::Slot::new(slot(CONSOLE))),
        "Element",
        "never the raw id"
    );
    a.dirty = false;
    a.paint();
    a.dui_sync();
    assert!(!a.dirty, "read once");
}

/// The default layout with a Peak meter in the album art's place.
fn peak_layout() -> Layout {
    let mut l = Layout::default_layout();
    assert!(l.replace("album-art", &slot(PEAK)));
    l
}

#[test]
fn a_failed_slot_that_was_the_only_hosted_one_is_tried_again_when_it_comes_back() {
    fake::reset();
    offer();
    fake::with(|h| h.dui_fails.push(PEAK.into()));
    let mut a = App::new(1.0, 1100, 700);
    a.set_layout(peak_layout());
    a.paint();
    a.dui_sync();
    assert!(a.dui.has_failed(&slot(PEAK)));
    // It leaves the layout (nothing hosted is left), then comes back, as an undo brings it.
    a.set_layout(Layout::default_layout());
    a.paint();
    a.dui_sync();
    dui_calls();
    a.set_layout(peak_layout());
    a.paint();
    a.dui_sync();
    let calls = dui_calls();
    assert!(
        calls.iter().any(|c| c.starts_with("dui_create")),
        "tried again: {calls:?}"
    );
}

#[test]
fn the_playlists_menu_and_its_submenu_are_cut_out_of_the_elements() {
    let mut a = hosting(peak_layout());
    fake::with(|h| {
        h.pl = (1..=30)
            .map(|i| format!("{i}. Artist - Track {i}"))
            .collect();
        h.pl_selected = vec![false; 30];
        h.pl_focus = -1;
        h.pl_playing = -1;
    });
    fake::fake_menu();
    a.refresh();
    let r = a.playlist_rect().expect("a playlist");
    let row = a.playlist.item_rect(r, 2).expect("a row");
    a.right_down(row.cx() as i32, row.cy() as i32);
    a.right_up(row.cx() as i32, row.cy() as i32, false);
    a.apply_actions();
    a.paint();
    let top = a.ctx.as_ref().expect("the menu").menu(0).expect("a level");
    let top_bounds = top.drawn_bounds();
    // Row 4 of foobar2000's is Utilities (the rules fold away), under mdplay's own: open it.
    let utilities = top.row_rect(super::pledit::OWN_ROWS + 4);
    a.mouse_down(utilities.cx() as i32, utilities.cy() as i32);
    a.mouse_up(utilities.cx() as i32, utilities.cy() as i32);
    a.apply_actions();
    a.paint();
    let ctx = a.ctx.as_ref().expect("still open");
    assert_eq!(ctx.levels(), 2, "Utilities opened");
    let sub = ctx.menu(1).expect("Utilities").drawn_bounds();
    let cuts = a.popup_cuts();
    assert!(cuts.contains(&top_bounds), "{cuts:?}");
    assert!(cuts.contains(&sub), "the submenu too: {cuts:?}");
}

#[test]
fn a_menu_fading_out_stays_cut_out_until_it_has_gone() {
    let mut a = hosting(peak_layout());
    a.moving.in_tests = true;
    a.apply_look();
    a.pending.clear();
    let l = a.geom();
    a.mouse_down(l.menu.cx() as i32, l.menu.cy() as i32);
    a.mouse_up(l.menu.cx() as i32, l.menu.cy() as i32);
    a.paint();
    assert!(a.menu.is_some(), "the ☰ menu is open");
    for _ in 0..40 {
        a.moving.clock.advance_ms(10);
        a.paint();
    }
    a.child_pressed();
    assert!(
        a.menu.is_none(),
        "a press in an element closes the toolbar's menu"
    );
    a.paint();
    let at = a.moving.ghost_at.expect("the closed menu fades out");
    assert!(a.moving.ghost.is_some());
    assert!(
        a.popup_cuts().contains(&at),
        "the fading menu is still drawn there"
    );
}

#[test]
fn a_hosted_child_never_covers_a_pixel_of_the_card_border() {
    let mut a = hosting(peak_layout());
    assert!(a.open_look_file("mdplay-look 1\nscheme light\ndepth cards\n"));
    let mut gfx = Gfx::new();
    for scale in [1.0, 1.25, 1.5, 1.75] {
        let (w, h) = ((1100.0 * scale) as u32, (700.0 * scale) as u32);
        a.resize(w, h, scale);
        dui_calls();
        a.dui_sync();
        let [cx, cy, cw, ch] = placed_child();
        let pane = a.lay.element_rect(a.main_rect(), &slot(PEAK)).unwrap();
        // Rasterize the very same outline with maximum contrast so even the faintest
        // rendered part of the border is visible, then check every pixel it touches.
        let mut bitmap = Bitmap::new(w, h);
        Painter::new(&mut bitmap, &mut gfx, scale).outline(pane, card_radius(&a.skin), [255; 3]);
        let mut touched = 0;
        for (i, pixel) in bitmap.pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[0] != 0 {
                let (x, y) = (i as i32 % w as i32, i as i32 / w as i32);
                assert!(
                    x < cx || x >= cx + cw || y < cy || y >= cy + ch,
                    "border pixel ({x}, {y}) inside child at scale {scale}"
                );
                touched += 1;
            }
        }
        assert!(touched > 0, "the card has a painted outline");
    }
}

#[test]
fn the_layout_menus_command_reaches_an_element_past_the_two_hundred_and_fifty_sixth() {
    fake::reset();
    let guid = |i: usize| format!("{i:08x}-0000-4000-8000-000000000000");
    fake::with(|h| {
        h.dui = (0..300)
            .map(|i| (guid(i), format!("Element {i:03}"), "Many".to_string()))
            .collect()
    });
    let mut a = App::new(1.0, 1100, 700);
    a.enter_edit();
    a.paint();
    a.dui.catalog();
    // The catalogue's own index under 256, the command's index (after mdplay's own) past it.
    assert!(CATALOG.len() + 250 > 0xFF);
    a.edit_command("playlist", element_cmd(KIND_TAB, CATALOG.len() + 250));
    assert!(a.lay.contains(&slot(&guid(250))), "{}", a.lay.to_text());
    a.edit_command("album-art", element_cmd(KIND_REPLACE, CATALOG.len() + 255));
    assert!(a.lay.contains(&slot(&guid(255))));
    // The catalogue stops at the shim's bound: the rest are not offered.
    let before = a.lay.clone();
    a.edit_command("playlist", element_cmd(KIND_TAB, CATALOG.len() + 256));
    assert_eq!(a.lay, before);
}

/// A window system that shows a backdrop and takes it, or refuses it.
struct Dwm(bool);

impl mdshared_ui::frost::System for Dwm {
    fn available(&mut self) -> bool {
        true
    }
    fn set(&mut self, b: mdshared_app::backdrop::Backdrop) -> bool {
        self.0 || b == mdshared_app::backdrop::Backdrop::Off
    }
}

#[test]
fn with_a_backdrop_on_the_window_the_elements_are_made_opaque_before_they_are_made_or_placed() {
    use mdshared_app::backdrop::Backdrop;
    fake::reset();
    offer();
    let mut a = App::new(1.0, 1100, 700);
    a.look.backdrop = Backdrop::Acrylic;
    a.apply_look();
    // Not focused: the backdrop is set on the window though it does not show, and DWM already
    // honours every pixel's alpha (the grey panes of the testbed).
    a.sync_frost(&mut Dwm(true));
    assert!(a.alpha_window());
    a.set_layout(console_layout());
    a.paint();
    a.dui_sync();
    let calls = dui_calls();
    let opaque = calls.iter().position(|c| c == "dui_opaque 1");
    let create = calls.iter().position(|c| c.starts_with("dui_create"));
    assert!(opaque.is_some() && create.is_some(), "{calls:?}");
    assert!(
        opaque < create,
        "opaque before the element exists: {calls:?}"
    );
    // Asked once: a frame that changes nothing says nothing.
    a.paint();
    a.dui_sync();
    assert!(!dui_calls().iter().any(|c| c.starts_with("dui_opaque")));

    // Off: the style mdplay added is taken away.
    a.look.backdrop = Backdrop::Off;
    a.apply_look();
    a.sync_frost(&mut Dwm(true));
    assert!(!a.alpha_window());
    a.paint();
    a.dui_sync();
    assert!(dui_calls().contains(&"dui_opaque 0".to_string()));
}

#[test]
fn a_backdrop_the_system_refuses_takes_the_opaque_setting_away_again() {
    use mdshared_app::backdrop::Backdrop;
    let mut a = hosting(console_layout());
    // Acrylic taken: the elements are made opaque.
    a.look.backdrop = Backdrop::Acrylic;
    a.apply_look();
    a.sync_frost(&mut Dwm(true));
    assert!(a.alpha_window());
    assert!(dui_calls().contains(&"dui_opaque 1".to_string()));
    // Mica asked for and refused: Frost puts the window back to no backdrop, so the compositor no
    // longer reads alpha and the elements are made plain again; nothing says opaque meanwhile.
    a.look.backdrop = Backdrop::Mica;
    a.apply_look();
    a.sync_frost(&mut Dwm(false));
    assert!(!a.alpha_window());
    a.paint();
    a.dui_sync();
    let calls = dui_calls();
    assert!(calls.contains(&"dui_opaque 0".to_string()), "{calls:?}");
    assert!(!calls.contains(&"dui_opaque 1".to_string()), "{calls:?}");
}

#[test]
fn turning_the_backdrop_on_makes_live_elements_opaque_before_the_next_frame() {
    use mdshared_app::backdrop::Backdrop;
    let mut a = hosting(console_layout());
    dui_calls();
    a.look.backdrop = Backdrop::Acrylic;
    a.apply_look();
    // The sync alone, no paint: the frame drawn next is already composed with the backdrop.
    a.sync_frost(&mut Dwm(true));
    assert_eq!(dui_calls(), vec!["dui_opaque 1".to_string()]);
    a.look.backdrop = Backdrop::Off;
    a.apply_look();
    a.sync_frost(&mut Dwm(true));
    assert_eq!(dui_calls(), vec!["dui_opaque 0".to_string()]);
}

#[test]
fn turning_the_backdrop_on_with_nothing_hosted_asks_the_shim_nothing() {
    use mdshared_app::backdrop::Backdrop;
    let mut a = hosting(Layout::default_layout());
    dui_calls();
    a.look.backdrop = Backdrop::Acrylic;
    a.apply_look();
    a.sync_frost(&mut Dwm(true));
    assert!(dui_calls().is_empty());
}

#[test]
fn the_seek_time_recuts_a_hosted_element_only_when_its_place_changes() {
    // The seek bar's time moves with the pointer (D-131); over a hosted element its window is cut
    // where the bubble is, and only again when the bubble moves (D-133).
    let mut a = hosting(peak_layout());
    fake::play(61.0, 245.0, false);
    a.refresh();
    a.paint();
    a.dui_sync();
    let solved = a.lay.solve(a.main_rect());
    let mut want = Vec::new();
    dui::wants(a.lay.root(), &solved, &mut want);
    let pane = want
        .iter()
        .find(|w| w.shown)
        .expect("the peak meter is hosted")
        .rect;
    let seek = a.geom().seek;
    let track = seek.inset(6.0);
    // Along the bar until the bubble lies over the element.
    let mut x = track.x;
    loop {
        a.mouse_move(x as i32, seek.cy() as i32, false);
        a.paint();
        a.dui_sync();
        let t = a.tip_drawn.expect("the seek time");
        if t.x < pane.right() && pane.x < t.right() && t.y < pane.bottom() && pane.y < t.bottom() {
            break;
        }
        x += 10.0;
        assert!(
            x < track.right(),
            "the bubble never meets the element: {pane:?}"
        );
    }
    assert!(a.popup_cuts().contains(&a.tip_drawn.expect("drawn")));
    dui_calls();
    // The same place again: no paint, no recut.
    a.mouse_move(x as i32, seek.cy() as i32, false);
    assert!(!a.dirty, "nothing changed");
    a.paint();
    a.dui_sync();
    assert!(
        dui_calls().is_empty(),
        "the element's region is left as it is"
    );
    // Another place: one recut.
    a.mouse_move((x + 7.0) as i32, seek.cy() as i32, false);
    a.paint();
    a.dui_sync();
    let calls = dui_calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].starts_with("dui_place"), "{calls:?}");
}

#[test]
fn exposed_hosted_panes_reuse_the_frame_until_its_pixels_change() {
    let layout = Layout::parse(&format!("(mdplay-layout 1 (slot {}))", slot(CONSOLE))).unwrap();
    let mut app = hosting(layout);
    assert!(app.dui.is_live(&slot(CONSOLE)));
    assert!(!app.paint_if_needed(), "the child covers the blank pane");
    app.enter_edit();
    assert!(app.paint_if_needed(), "editing draws the chip");
    assert!(
        !app.paint_if_needed(),
        "an exposure can blit those pixels again"
    );
}

#[test]
fn custom_grouping_hides_hosted_panes_until_the_form_closes() {
    let mut l = Layout::default_layout();
    assert!(l.replace("album-art", &slot(PEAK)));
    let mut a = hosting(l);
    assert!(
        dui_calls()
            .iter()
            .any(|c| c.starts_with("dui_place 1") && c.contains(" 1 []"))
    );
    fake::with(|h| h.calls.clear());
    a.set_grouping(crate::playlist::view::Grouping::Custom);
    a.paint();
    a.dui_sync();
    assert!(
        dui_calls()
            .iter()
            .any(|c| c.starts_with("dui_place 1") && c.contains(" 0 []"))
    );
    a.key_down(0x1b, Mods::NONE);
    a.paint();
    a.dui_sync();
    assert!(
        dui_calls()
            .iter()
            .any(|c| c.starts_with("dui_place 1") && c.contains(" 1 []"))
    );
}

#[test]
fn an_element_made_under_an_open_popup_asks_for_the_frame_with_the_shadow_over_it() {
    let mut a = hosting(console_layout());
    fake::fake_main_menus();
    a.paint();
    a.dui_sync();
    let ctrl_shift = Mods {
        shift: true,
        ctrl: true,
        alt: false,
    };
    assert!(a.key_unclaimed(0x50, ctrl_shift));
    a.apply_actions();
    assert!(a.palette_open());
    a.paint();
    a.dui_sync();
    a.paint_if_needed();
    a.dui_sync();
    assert!(!a.dirty, "at rest");
    let mut l = a.lay.clone();
    assert!(l.replace("album-art", &slot(PEAK)));
    a.lay = l;
    a.paint();
    a.dui_sync();
    assert!(a.palette_open() && a.dirty, "one more frame");
    a.paint();
    a.dui_sync();
    assert!(!a.dirty, "and no more");
}
