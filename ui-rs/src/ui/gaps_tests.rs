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
    // Saved before the elements are made: a live element's settings are its own (D-106).
    fake::with(|h| {
        h.dui_configs = vec![
            (CONSOLE.into(), 1, vec![0xC0, 0x01]),
            (CONSOLE.into(), 2, vec![0xBE, 0xEF]),
        ]
    });
    a.set_layout(two_consoles());
    a.paint();
    a.dui_sync();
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
    assert!(
        c.contains(&"dui_destroy 2".to_string()),
        "instance 2 closed (and saved): {c:?}"
    );
    // Nothing of the file is stored before the element was made with it (D-106): instance 2's
    // saved settings are still the ones it saved when it closed.
    assert!(fake::with(|h| h.dui_configs.contains(&(
        CONSOLE.into(),
        2,
        vec![0xBE, 0xEF]
    ))));
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("That file holds the layout already shown; its elements' settings were read.")
    );
    // Made again with them at the next sync, and only then kept.
    a.leave_edit();
    a.paint();
    calls();
    a.dui_sync();
    let c = calls();
    assert!(
        c.iter()
            .any(|c| c.starts_with("dui_create_with ") && c.ends_with(&format!("{CONSOLE} #2 3"))),
        "{c:?}"
    );
    assert!(fake::with(|h| h.dui_configs.contains(&(
        CONSOLE.into(),
        2,
        vec![10, 11, 12]
    ))));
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

/// The tab under a point of the main area, as the window's own hit test finds it.
fn tab_point(a: &App, path: &[usize], index: usize) -> (i32, i32) {
    fn find(s: &Solved, path: &[usize]) -> Option<Vec<Rect>> {
        match (&s.kind, path.split_first()) {
            (SolvedKind::Tabs { tabs, .. }, None) => Some(tabs.clone()),
            (SolvedKind::Tabs { inner, .. }, Some((_, rest))) => find(inner, rest),
            (SolvedKind::Split { children, .. }, Some((i, rest))) => find(children.get(*i)?, rest),
            _ => None,
        }
    }
    let solved = a.lay.solve(a.main_rect());
    let r = find(&solved, path).expect("a drawn stack")[index];
    ((r.x + r.w / 2.0) as i32, (r.y + r.h / 2.0) as i32)
}

#[test]
fn a_tab_holding_a_sub_layout_is_named_from_its_own_strip_not_its_first_element_s_tab() {
    let mut a = app();
    a.set_layout(
        Layout::parse(
            "(mdplay-layout 3 (tabs 0 (split h 1 0 1 0 (tabs 0 (slot album-art) (slot spectrum)) \
             (tabs 0 (slot console) (slot properties))) (slot playlist)))",
        )
        .expect("the format"),
    );
    a.enter_edit();
    a.paint();
    // The layout menu opened on the outer stack's first tab, which holds the sub-layout.
    let (x, y) = tab_point(&a, &[], 0);
    a.right_down(x, y);
    a.right_up(x, y, false);
    let element = a
        .edit_menu
        .as_ref()
        .map(|m| m.1.clone())
        .expect("the layout menu");
    a.edit_command(&element, CMD_RENAME_TAB);
    a.paint();
    a.key_down(0x41, ctrl());
    for ch in "Outer".chars() {
        assert!(a.char_in(ch));
    }
    assert!(a.key_down(VK_RETURN, Mods::NONE));
    assert_eq!(a.lay.tab_name_at(&[], 0), Some("Outer"), "the tab clicked");
    assert_eq!(
        a.lay.tab_name_at(&[0, 0], 0),
        None,
        "not the innermost tab of its first element"
    );
    // Its "Default tab name" is offered, and gives the outer tab its own name back.
    a.close_edit_menu();
    a.right_down(x, y);
    a.right_up(x, y, false);
    let element = a
        .edit_menu
        .as_ref()
        .map(|m| m.1.clone())
        .expect("the layout menu");
    let level = a.build_edit_menu(&element);
    let default = level
        .nodes
        .iter()
        .find(|n| n.label == "Default tab name")
        .expect("offered");
    assert!(default.enabled, "the outer tab has a name of the owner's");
    a.edit_command(&element, CMD_TAB_DEFAULT_NAME);
    assert_eq!(a.lay.tab_name_at(&[], 0), None);
    // Opened in a pane's body, the tab commands still name the pane's innermost tab.
    a.close_edit_menu();
    a.edit_command("console", CMD_RENAME_TAB);
    a.paint();
    a.key_down(0x41, ctrl());
    for ch in "Inner".chars() {
        assert!(a.char_in(ch));
    }
    assert!(a.key_down(VK_RETURN, Mods::NONE));
    assert_eq!(a.lay.tab_name_at(&[0, 1], 0), Some("Inner"));
    assert_eq!(a.lay.tab_name_at(&[], 0), None);
}

/// The fake's instance (handle) holding `instance` of the Console, and what it holds.
fn held(instance: u32) -> Option<(u32, Vec<u8>)> {
    fake::with(|h| {
        h.dui_held
            .iter()
            .find(|(_, n, _)| *n == instance)
            .map(|(k, _, d)| (*k, d.clone()))
    })
}

fn saved(instance: u32) -> Option<Vec<u8>> {
    fake::with(|h| {
        h.dui_configs
            .iter()
            .find(|(g, n, _)| g == CONSOLE && *n == instance)
            .map(|(_, _, d)| d.clone())
    })
}

#[test]
fn two_live_instances_keep_their_own_settings_and_an_export_reads_each_as_it_is_now() {
    let mut a = app();
    fake::with(|h| {
        h.dui_configs = vec![(CONSOLE.into(), 1, vec![1]), (CONSOLE.into(), 2, vec![2])]
    });
    a.set_layout(two_consoles());
    a.paint();
    a.dui_sync();
    assert_eq!(held(1).map(|h| h.1), Some(vec![1]), "each from its own");
    assert_eq!(held(2).map(|h| h.1), Some(vec![2]));
    // Instance 2 changes its settings while it is live: an export reads them as they are now.
    fake::with(|h| {
        h.dui_held.iter_mut().for_each(|(_, n, d)| {
            if *n == 2 {
                *d = vec![0x22]
            }
        })
    });
    let text = a.export_layout_text();
    assert!(
        text.contains(&format!("(settings {} 22)", con(2))),
        "{text}"
    );
    assert!(
        text.contains(&format!("(settings {} 01)", con(1))),
        "{text}"
    );
    // Closed, each saves its own.
    a.dui_destroy_all();
    assert_eq!(saved(1), Some(vec![1]));
    assert_eq!(saved(2), Some(vec![0x22]));
}

#[test]
fn imported_settings_are_kept_only_once_an_element_was_made_with_them() {
    let mut a = app();
    fake::with(|h| {
        h.dui_configs = vec![(CONSOLE.into(), 2, vec![2])];
        // The element throws on these bytes.
        h.dui_rejects = vec![vec![0xBA, 0xD0]];
    });
    a.set_layout(two_consoles());
    a.paint();
    a.dui_sync();
    let other = two_consoles().to_file_text(&[(con(2), vec![0xBA, 0xD0])]);
    calls();
    assert!(a.import_layout(&other));
    assert_eq!(saved(2), Some(vec![2]), "nothing stored at the import");
    a.paint();
    a.dui_sync();
    let c = calls();
    assert!(
        c.contains(&format!("dui_create_with 3 {CONSOLE} #2 2")),
        "{c:?}"
    );
    assert_eq!(
        held(2).map(|h| h.1),
        Some(vec![2]),
        "made from its saved ones"
    );
    assert_eq!(
        saved(2),
        Some(vec![2]),
        "the bytes it threw on are never stored"
    );
    // Once made with them, they are its saved settings.
    let good = two_consoles().to_file_text(&[(con(2), vec![0x60, 0x0D])]);
    assert!(a.import_layout(&good));
    a.paint();
    a.dui_sync();
    assert_eq!(saved(2), Some(vec![0x60, 0x0D]));
}

#[test]
fn an_import_leaves_out_settings_for_elements_foobar2000_does_not_have_and_says_so() {
    let mut a = app();
    const GONE: &str = "00000000-1111-2222-3333-444444444444";
    let file = format!(
        "(mdplay-layout 3 (settings dui.{GONE} 0102) (settings {} 0a) \
         (split h 1 0 1 0 (slot dui.{GONE}) (slot {})))",
        con(1),
        con(1)
    );
    calls();
    assert!(a.import_layout(&file));
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("Settings for 1 element foobar2000 does not have were left out.")
    );
    a.paint();
    a.dui_sync();
    let c = calls();
    assert!(
        !c.iter()
            .any(|c| c.contains(GONE) && c.starts_with("dui_create_with")),
        "{c:?}"
    );
    assert!(
        c.iter()
            .any(|c| c.starts_with("dui_create_with ") && c.ends_with(&format!("{CONSOLE} #1 1"))),
        "{c:?}"
    );
    assert_eq!(saved(1), Some(vec![0x0a]));
}

#[test]
fn a_new_instance_starts_from_its_default_not_from_a_deleted_one_of_its_number() {
    let mut a = app();
    fake::with(|h| h.dui_configs = vec![(CONSOLE.into(), 2, vec![2])]);
    a.set_layout(two_consoles());
    a.paint();
    a.dui_sync();
    a.enter_edit();
    a.edit_command(&con(2), edit::CMD_REMOVE);
    assert!(!a.lay.contains(&con(2)));
    // The Console added again takes number 2.
    a.edit_command("playlist", element_cmd(KIND_RIGHT, CATALOG.len()));
    assert!(a.lay.contains(&con(2)));
    a.leave_edit();
    a.paint();
    a.dui_sync();
    assert_eq!(held(2).map(|h| h.1), Some(vec![]), "its default");
}

#[test]
fn leaving_the_mode_forgets_the_settings_of_instances_no_kept_layout_holds() {
    let mut a = app();
    fake::with(|h| {
        h.dui_configs = vec![
            (CONSOLE.into(), 1, vec![1]),
            (CONSOLE.into(), 2, vec![2]),
            (CONSOLE.into(), 3, vec![3]),
            (CONSOLE.into(), 4, vec![4]),
        ]
    });
    // A saved layout holds instance 3.
    let three = Layout::parse(&format!(
        "(mdplay-layout 1 (split h 1 0 1 0 (slot {}) (slot playlist)))",
        con(3)
    ))
    .expect("the format");
    a.lays.presets.save("Three", &three).expect("saved");
    a.set_layout(two_consoles());
    a.paint();
    a.dui_sync();
    a.enter_edit();
    a.edit_command(&con(2), edit::CMD_REMOVE);
    // While editing an undo may bring it back: nothing is forgotten yet.
    assert_eq!(saved(2), Some(vec![2]));
    calls();
    a.leave_edit();
    let c = calls();
    assert!(c.iter().any(|c| c.starts_with("dui_config_prune")), "{c:?}");
    assert_eq!(
        saved(1),
        Some(vec![1]),
        "instance 1 keeps its own, as always"
    );
    assert_eq!(saved(2), None, "deleted, and no layout holds it");
    assert_eq!(saved(3), Some(vec![3]), "a saved layout holds it");
    assert_eq!(saved(4), None);
}
