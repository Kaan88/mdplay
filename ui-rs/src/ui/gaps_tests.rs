//! The layout gaps the owner's Default UI layout showed (D-100 to D-104), in the window: a split
//! inside a tab, element instances, element settings in a layout file, tab names, the empty
//! element.

use super::*;
use crate::host::fake;
use crate::layout::edit::{CATALOG, EMPTY};
use edit::{
    CMD_RENAME_TAB, CMD_TAB_DEFAULT_NAME, KIND_IN_TAB_RIGHT, KIND_RIGHT, KIND_TAB, element_cmd,
};

const CONSOLE: &str = "5b652d25-ce44-4737-99bb-a3ab2c0506ff";
const VK_RETURN: u32 = 0x0D;
const VK_Z: u32 = 0x5A;

fn ctrl() -> Mods {
    Mods {
        ctrl: true,
        ..Mods::NONE
    }
}

fn app() -> App {
    fake::reset();
    fake::with(|h| {
        h.dui = vec![(CONSOLE.into(), "Console".into(), "Utility".into())];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.paint();
    a
}

fn calls() -> Vec<String> {
    fake::with(|h| std::mem::take(&mut h.calls))
}

fn con(n: u32) -> String {
    crate::layout::edit::instance_id(&dui::slot_id(CONSOLE), n)
}

fn cat(id: &str) -> usize {
    CATALOG.iter().position(|c| *c == id).expect(id)
}

/// A tab holding foobar2000's Console twice, side by side, and a tab with the playlist.
fn two_consoles() -> Layout {
    Layout::parse(&format!(
        "(mdplay-layout 3 (tabs 0 (split h 1 0 1 0 (slot {}) (slot {})) (slot playlist)))",
        con(1),
        con(2)
    ))
    .expect("the format")
}

#[test]
fn two_instances_in_a_tab_s_sub_layout_are_made_and_placed_apart() {
    let mut a = app();
    a.set_layout(two_consoles());
    a.paint();
    calls();
    a.dui_sync();
    let c = calls();
    let made: Vec<&String> = c.iter().filter(|c| c.starts_with("dui_create")).collect();
    assert_eq!(
        made,
        [
            &format!("dui_create 1 {CONSOLE}"),
            &format!("dui_create 2 {CONSOLE} #2")
        ],
        "instance 1 as it always was, instance 2 by its own call (D-101)"
    );
    let placed: Vec<&String> = c.iter().filter(|c| c.starts_with("dui_place")).collect();
    assert_eq!(placed.len(), 2, "{c:?}");
    assert!(
        placed.iter().all(|p| p.contains(" 1 []")),
        "both shown: {placed:?}"
    );
    assert_ne!(
        placed[0].split(' ').nth(2),
        placed[1].split(' ').nth(2),
        "each in its own rect"
    );
    // The other tab chosen: both kept, hidden.
    let path = Vec::new();
    assert!(a.lay.set_active(&path, 1));
    a.paint();
    a.dui_sync();
    let c = calls();
    let hidden = c
        .iter()
        .filter(|c| c.starts_with("dui_place") && c.contains(" 0 []"))
        .count();
    assert_eq!(hidden, 2, "{c:?}");
    assert!(!c.iter().any(|c| c.starts_with("dui_destroy")));
}

#[test]
fn an_element_asking_to_show_brings_every_tab_holding_it_forward() {
    let mut a = app();
    let lay = Layout::parse(&format!(
        "(mdplay-layout 3 (tabs 1 (split h 1 0 1 0 (slot playlist) (tabs 1 (slot {}) (slot console))) (slot album-art)))",
        con(1)
    ))
    .expect("the format");
    a.set_layout(lay);
    a.paint();
    a.dui_sync();
    let handle = fake::with(|h| h.dui_live.first().map(|(k, _)| *k)).expect("made, hidden");
    calls();
    a.dui_activate(handle as f64);
    assert_eq!(
        a.lay.tabs_holding(&con(1)),
        vec![(vec![], 0), (vec![0, 1], 0)]
    );
    let Node::Tabs(outer) = a.lay.root() else {
        panic!("a stack")
    };
    assert_eq!(outer.active, 0);
    let Some(Node::Tabs(inner)) = crate::layout::node_at(a.lay.root(), &[0, 1]) else {
        panic!("the inner stack")
    };
    assert_eq!(inner.active, 0);
    assert_eq!(
        calls()
            .iter()
            .filter(|c| c.starts_with("layout set "))
            .count(),
        1,
        "saved once"
    );
}

#[test]
fn an_export_carries_each_hosted_element_s_settings_and_an_import_puts_them_back() {
    let mut a = app();
    a.set_layout(two_consoles());
    a.paint();
    a.dui_sync();
    fake::with(|h| {
        h.dui_configs = vec![
            (CONSOLE.into(), 1, vec![0xC0, 0x01]),
            (CONSOLE.into(), 2, vec![0xBE, 0xEF]),
        ]
    });
    calls();
    let text = a.export_layout_text();
    assert!(
        text.contains(&format!("(settings {} c001)", con(1))),
        "{text}"
    );
    assert!(
        text.contains(&format!("(settings {} beef)", con(2))),
        "{text}"
    );
    let c = calls();
    assert!(c.contains(&format!("dui_config_get {CONSOLE} #2")), "{c:?}");
    // Another file: instance 2 shows something else.
    let other = text.replace("beef", "0a0b0c");
    a.enter_edit();
    calls();
    assert!(a.import_layout(&other));
    let c = calls();
    let destroy = c
        .iter()
        .position(|c| c == "dui_destroy 2")
        .expect("instance 2 closed");
    let set = c
        .iter()
        .position(|c| *c == format!("dui_config_set {CONSOLE} #2 3"))
        .expect("its settings replaced");
    assert!(
        destroy < set,
        "closed (and saved) first, then replaced: {c:?}"
    );
    assert!(fake::with(|h| h.dui_configs.contains(&(
        CONSOLE.into(),
        2,
        vec![10, 11, 12]
    ))));
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("That file holds the layout already shown; its elements' settings were read.")
    );
    // Made again with them at the next sync.
    a.leave_edit();
    a.paint();
    calls();
    a.dui_sync();
    assert!(
        calls()
            .iter()
            .any(|c| c.ends_with(&format!("{CONSOLE} #2")))
    );
}

#[test]
fn a_tab_is_named_from_the_layout_menu_and_given_its_own_name_back() {
    let mut a = app();
    a.enter_edit();
    a.paint();
    let level = a.build_edit_menu("spectrum");
    let labels: Vec<&str> = level.nodes.iter().map(|n| n.label.as_str()).collect();
    let at = |l: &str| labels.iter().position(|x| *x == l).expect(l);
    assert!(at("Split inside the tab") < at("Rename tab...") && at("Rename tab...") < at("Cut"));
    let default = &level.nodes[at("Default tab name")];
    assert!(!default.enabled, "it has mdplay's name");
    let playlist = a.build_edit_menu("playlist");
    assert!(
        !playlist
            .nodes
            .iter()
            .any(|n| n.label == "Rename tab..." || n.label == "Split inside the tab"),
        "the playlist is in no tab"
    );
    a.edit_command("spectrum", CMD_RENAME_TAB);
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("Name the tab (empty for its element's name)")
    );
    assert_eq!(a.layouts_accept_label(), Some("Rename"));
    a.paint();
    a.key_down(0x41, ctrl());
    for ch in "Visuals".chars() {
        assert!(a.char_in(ch));
    }
    calls();
    assert!(a.key_down(VK_RETURN, Mods::NONE));
    assert!(a.lays.ask.is_none());
    assert_eq!(a.lay.tab_name("spectrum"), Some("Visuals"));
    let (path, i) = a.lay.stack_of("spectrum").expect("a tab");
    let Some(Node::Tabs(t)) = crate::layout::node_at(a.lay.root(), &path) else {
        panic!("a stack")
    };
    assert_eq!(dui::tab_title(&a.dui, &t.children[i]), "Visuals");
    let saved = calls();
    assert_eq!(
        saved
            .iter()
            .filter(|c| c.starts_with("layout set "))
            .count(),
        1,
        "saved once"
    );
    // One undo step; then the name given back from the menu.
    a.key_down(VK_Z, ctrl());
    assert_eq!(a.lay.tab_name("spectrum"), None);
    a.key_down(0x59, ctrl());
    assert_eq!(a.lay.tab_name("spectrum"), Some("Visuals"));
    a.edit_command("spectrum", CMD_TAB_DEFAULT_NAME);
    assert_eq!(a.lay.tab_name("spectrum"), None);
    // A name a tab cannot have is said, the field kept.
    a.edit_command("spectrum", CMD_RENAME_TAB);
    a.paint();
    a.key_down(0x41, ctrl());
    for ch in "x".repeat(crate::layout::MAX_TAB_NAME + 1).chars() {
        a.char_in(ch);
    }
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.lays.ask.is_some());
    assert_eq!(a.lay.tab_name("spectrum"), None);
}

#[test]
fn the_layout_menu_splits_a_tab_inside_and_adds_empty_panes() {
    let mut a = app();
    a.enter_edit();
    a.paint();
    a.edit_command(
        "spectrum",
        element_cmd(KIND_IN_TAB_RIGHT, cat("properties")),
    );
    assert_eq!(
        a.lay.stack_of("spectrum"),
        None,
        "no longer the tab's whole content"
    );
    let holding = a.lay.tabs_holding("properties");
    assert_eq!(holding, a.lay.tabs_holding("spectrum"));
    assert_eq!(holding.len(), 1);
    assert!(a.history.can_undo());
    // The empty element, as often as wanted: each its own instance (D-104).
    a.edit_command("playlist", element_cmd(KIND_RIGHT, cat(EMPTY)));
    a.edit_command("playlist", element_cmd(KIND_TAB, cat(EMPTY)));
    assert!(a.lay.contains("empty") && a.lay.contains("empty.2"));
    // A refused in-tab split (a pane in no tab) changes nothing.
    let before = a.lay.clone();
    a.edit_command("album-art", element_cmd(KIND_IN_TAB_RIGHT, cat("console")));
    assert_eq!(a.lay, before);
}
