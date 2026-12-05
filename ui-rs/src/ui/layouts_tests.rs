//! Saved layouts, layout files, hidden panes and locked dividers in the window (D-070 to D-072).

use super::*;
use crate::host::fake;
use crate::layout::presets::Presets;

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_Z: u32 = 0x5A;

fn app() -> App {
    fake::reset();
    fake::with(|h| {
        h.pl = (0..30).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 30];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.paint();
    a
}

fn edit_app() -> App {
    let mut a = app();
    a.enter_edit();
    a.paint();
    a
}

fn ctrl() -> Mods {
    Mods {
        ctrl: true,
        ..Mods::NONE
    }
}

fn click(a: &mut App, x: f32, y: f32) {
    let (px, py) = (x as i32, y as i32);
    a.mouse_move(px, py, false);
    a.mouse_down(px, py);
    a.mouse_up(px, py);
    a.apply_actions_kept();
}

fn layout_writes() -> Vec<String> {
    fake::with(|h| std::mem::take(&mut h.calls))
        .iter()
        .filter_map(|c| c.strip_prefix("layout set ").map(str::to_string))
        .collect()
}

fn stored_presets() -> Presets {
    Presets::parse(&fake::with(|h| h.layout_presets.clone())).expect("a stored list")
}

/// The labels of the open layout cascade's level `k`.
fn labels(a: &App, k: usize) -> Vec<String> {
    let m = a.edit_cascade().menu(k).expect("the level");
    m.items
        .iter()
        .map(|i| crate::ctxmenu::drawn(&i.label))
        .collect()
}

/// Clicks row `i` of the open cascade's level `k`.
fn pick(a: &mut App, k: usize, i: usize) {
    a.paint();
    let r = a.edit_cascade().menu(k).expect("the level").row_rect(i);
    click(a, r.cx(), r.cy());
    a.paint();
}

/// Clicks the row of `label` in the open cascade's top level.
fn pick_label(a: &mut App, label: &str) {
    let i = row_of(a, 0, label);
    pick(a, 0, i);
}

fn open_panes(a: &mut App) {
    let m = a.geom().menu;
    click(a, m.cx(), m.cy());
    let i = a
        .menu
        .as_ref()
        .expect("the main menu")
        .items
        .iter()
        .position(|i| i.id == Choice::Panes)
        .expect("Panes in the main menu");
    a.paint();
    let r = a.menu.as_ref().expect("open").row_rect(i);
    click(a, r.cx(), r.cy());
    assert!(a.edit_menu.is_some(), "the panes' menu opened");
}

fn banner_button(a: &App, b: BannerBtn) -> Rect {
    a.banner_buttons()
        .into_iter()
        .find(|(k, ..)| *k == b)
        .map(|(_, r, ..)| r)
        .unwrap_or_else(|| panic!("{b:?} in the banner"))
}

fn open_layouts(a: &mut App) {
    let r = banner_button(a, BannerBtn::Layouts);
    click(a, r.cx(), r.cy());
    assert!(a.edit_menu.is_some(), "the saved layouts' menu opened");
}

/// The row of `label` in the open cascade's level `k`.
fn row_of(a: &App, k: usize, label: &str) -> usize {
    labels(a, k)
        .iter()
        .position(|l| l == label)
        .unwrap_or_else(|| panic!("{label} in {:?}", labels(a, k)))
}

fn type_name(a: &mut App, name: &str) {
    a.key_down(0x41, ctrl()); // all of it, replaced by what is typed
    for ch in name.chars() {
        assert!(a.char_in(ch));
    }
}

impl App {
    /// Runs the queued host calls, keeping a layout file request for the test to answer.
    fn apply_actions_kept(&mut self) {
        let files: Vec<Action> = self
            .pending
            .iter()
            .filter(|a| matches!(a, Action::LayoutFile(_)))
            .cloned()
            .collect();
        self.pending.retain(|a| !matches!(a, Action::LayoutFile(_)));
        self.apply_actions();
        self.pending.extend(files);
    }
}

// ---- hidden panes (D-071) ----

#[test]
fn the_main_menus_panes_hide_a_pane_and_the_choice_is_saved_with_the_layout() {
    let mut a = app();
    layout_writes();
    open_panes(&mut a);
    let rows = labels(&a, 0);
    assert_eq!(
        rows,
        [
            "Album art",
            "Playlist",
            "Now playing",
            "Spectrum",
            "Console",
            "Lock dividers"
        ]
    );
    let menu = a.edit_cascade().menu(0).expect("open");
    assert!(
        menu.items[..5].iter().all(|i| i.checked),
        "every pane shows"
    );
    assert!(!menu.items[5].checked, "the dividers move");
    pick(&mut a, 0, 0);
    assert!(a.edit_menu.is_none(), "a choice closes it");
    assert!(a.lay.is_hidden("album-art"));
    assert_eq!(a.lay.element_rect(a.main_rect(), "album-art"), None);
    let pl = a.playlist_rect().expect("the playlist");
    assert!(pl.x < 2.0, "the playlist takes the art's place: {pl:?}");
    let writes = layout_writes();
    assert_eq!(writes.len(), 1, "saved once");
    assert!(writes[0].contains("(hidden album-art)"), "{}", writes[0]);
    // Remembered: a new window over the same configuration starts with it hidden.
    let b = App::new(1.0, 1100, 700);
    assert!(b.lay.is_hidden("album-art"));
    // Shown again from the same menu, unchecked now.
    open_panes(&mut a);
    assert!(!a.edit_cascade().menu(0).expect("open").items[0].checked);
    pick(&mut a, 0, 0);
    assert!(!a.lay.is_hidden("album-art"));
    assert!(a.lay.element_rect(a.main_rect(), "album-art").is_some());
    assert!(
        !a.history.can_undo(),
        "out of the mode nothing is an undo step"
    );
}

#[test]
fn the_last_pane_shown_cannot_be_hidden() {
    let mut a = app();
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (split h 1 0 1 0 (slot playlist) (slot console)))")
            .expect("a layout"),
    );
    open_panes(&mut a);
    pick(&mut a, 0, 1);
    assert!(a.lay.is_hidden("console"));
    open_panes(&mut a);
    let items = &a.edit_cascade().menu(0).expect("open").items;
    assert!(!items[0].enabled, "the playlist is all that is left");
    assert!(items[1].enabled, "the hidden one can be shown");
}

#[test]
fn a_tab_chosen_beside_a_hidden_one_is_the_one_clicked() {
    let mut a = app();
    // The stack's middle tab (Spectrum) is hidden: the second tab drawn is the Console.
    open_panes(&mut a);
    pick(&mut a, 0, 3);
    assert!(a.lay.is_hidden("spectrum"));
    let solved = a.lay.solve(a.main_rect());
    let SolvedKind::Tabs { tabs, .. } = &solved.find(&[1, 1]).expect("the stack").kind else {
        panic!("a stack");
    };
    assert_eq!(tabs.len(), 2);
    let t = tabs[1];
    click(&mut a, t.cx(), t.cy());
    let shown = a.lay.element_rect(a.main_rect(), "console");
    assert!(shown.is_some(), "the Console came to the front");
}

#[test]
fn the_panes_menu_closes_on_escape_and_on_a_right_press_outside_and_lets_the_key_go() {
    let mut a = app();
    open_panes(&mut a);
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.edit_menu.is_none());
    open_panes(&mut a);
    assert!(
        !a.key_down(VK_Z, ctrl()),
        "not the menu's: it closes and passes"
    );
    assert!(a.edit_menu.is_none());
    assert!(!a.editing);
    open_panes(&mut a);
    a.right_down(500, 400);
    a.right_up(500, 400, false);
    assert!(a.edit_menu.is_none(), "a right press outside closes it");
    assert!(a.pending.is_empty(), "and opens no playlist menu");
}

#[test]
fn in_the_mode_hiding_a_pane_is_an_undo_step() {
    let mut a = edit_app();
    open_panes(&mut a);
    pick(&mut a, 0, 4);
    assert!(a.lay.is_hidden("console"));
    assert!(a.history.can_undo());
    a.key_down(VK_Z, ctrl());
    assert!(!a.lay.is_hidden("console"), "undone");
}

// ---- locked dividers (D-072) ----

#[test]
fn locked_dividers_neither_light_nor_move_outside_the_mode_and_move_in_it() {
    let mut a = app();
    open_panes(&mut a);
    let lock = row_of(&a, 0, "Lock dividers");
    pick(&mut a, 0, lock);
    assert!(a.lay.locked());
    assert!(
        layout_writes()
            .last()
            .is_some_and(|t| t.contains("(locked)"))
    );
    let sp = a.lay.solve(a.main_rect()).splitters()[0].clone();
    let before = a.lay.to_text();
    let (x, y) = (sp.rect.cx(), sp.rect.cy());
    a.mouse_move(x as i32, y as i32, false);
    assert!(a.hover_split.is_none(), "nothing lights");
    assert_eq!(a.cursor(), Cursor::Arrow, "no resize cursor");
    a.mouse_down(x as i32, y as i32);
    a.mouse_move(x as i32 + 80, y as i32, true);
    a.mouse_up(x as i32 + 80, y as i32);
    assert_eq!(a.lay.to_text(), before, "the divider stayed");
    // In Layout Editing Mode it moves as ever.
    a.enter_edit();
    let sp = a.lay.solve(a.main_rect()).splitters()[0].clone();
    let (x, y) = (sp.rect.cx(), sp.rect.cy());
    a.mouse_move(x as i32, y as i32, false);
    assert_eq!(a.cursor(), Cursor::SizeWe);
    a.mouse_down(x as i32, y as i32);
    a.mouse_move(x as i32 + 80, y as i32, true);
    a.mouse_up(x as i32 + 80, y as i32);
    assert_ne!(a.lay.to_text(), before, "moved while editing");
    assert!(a.lay.locked(), "and still locked");
}

// ---- saved layouts (D-070) ----

#[test]
fn the_banner_saves_the_layout_under_a_name_typed() {
    let mut a = edit_app();
    open_layouts(&mut a);
    assert_eq!(labels(&a, 0)[0], "No saved layouts");
    pick_label(&mut a, "Save as...");
    assert_eq!(
        a.name_typed(),
        Some("Layout 1"),
        "a name to start from, selected"
    );
    a.paint();
    type_name(&mut a, "Wide");
    assert_eq!(a.layouts_accept_label(), Some("Save"));
    assert!(a.key_down(VK_RETURN, Mods::NONE));
    assert!(a.lays.ask.is_none());
    let p = stored_presets();
    assert_eq!(p.names(), ["Wide"]);
    assert_eq!(p.layout(0), Some(a.lay.clone()));
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("Saved as \u{201c}Wide\u{201d}.")
    );
    // The menu now lists it, marked: it is the layout shown, one of the saved layouts, so the
    // mark is the radio dot (D-063).
    open_layouts(&mut a);
    assert_eq!(labels(&a, 0)[0], "Wide");
    let menu = a.edit_cascade().menu(0).expect("open");
    assert!(menu.is_radio(0), "the radio dot, not the check (D-090)");
    assert!(menu.items[0].checked, "chosen");
    assert!(menu.items[0].icon.is_empty());
}

#[test]
fn a_name_in_use_is_replaced_on_save_and_refused_on_rename() {
    let mut a = edit_app();
    let mut p = Presets::default();
    p.save(
        "A",
        &Layout::parse("(mdplay-layout 1 (slot playlist))").unwrap(),
    )
    .unwrap();
    p.save(
        "B",
        &Layout::parse("(mdplay-layout 1 (slot console))").unwrap(),
    )
    .unwrap();
    a.lays.presets = p;
    open_layouts(&mut a);
    pick_label(&mut a, "Save as...");
    a.paint();
    type_name(&mut a, "B");
    assert_eq!(a.layouts_accept_label(), Some("Replace"));
    let r = banner_button(&a, BannerBtn::Accept);
    click(&mut a, r.cx(), r.cy());
    let s = stored_presets();
    assert_eq!(s.names(), ["A", "B"]);
    assert_eq!(
        s.layout(1),
        Some(a.lay.clone()),
        "B is the layout shown now"
    );
    // Rename A to B: refused, the field kept with what was typed.
    open_layouts(&mut a);
    let rename = row_of(&a, 0, "Rename");
    pick(&mut a, 0, rename);
    pick(&mut a, 1, 0);
    assert_eq!(a.name_typed(), Some("A"));
    a.paint();
    type_name(&mut a, "B");
    assert_eq!(a.layouts_accept_label(), Some("Rename"));
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.lays.ask.is_some(), "still asking");
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("\u{201c}B\u{201d} is another saved layout's name.")
    );
    type_name(&mut a, "C");
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.lays.ask.is_none());
    assert_eq!(stored_presets().names(), ["C", "B"]);
}

#[test]
fn switching_to_a_saved_layout_is_one_undo_step() {
    let mut a = edit_app();
    let narrow =
        Layout::parse("(mdplay-layout 1 (split h 1 0 1 0 (slot playlist) (slot console)))")
            .unwrap();
    a.lays.presets.save("Narrow", &narrow).unwrap();
    let before = a.lay.clone();
    layout_writes();
    open_layouts(&mut a);
    pick(&mut a, 0, 0);
    assert_eq!(a.lay.to_text(), narrow.to_text());
    assert_eq!(layout_writes().len(), 1, "saved as the layout");
    a.key_down(VK_Z, ctrl());
    assert_eq!(
        a.lay.to_text(),
        before.to_text(),
        "one undo brings the old one back"
    );
    assert!(!a.history.can_undo());
    // Switching to the one shown changes nothing and records nothing.
    a.key_down(0x59, ctrl());
    open_layouts(&mut a);
    pick(&mut a, 0, 0);
    a.key_down(VK_Z, ctrl());
    assert_eq!(a.lay.to_text(), before.to_text(), "no second step was made");
}

#[test]
fn a_delete_is_asked_first_and_cancel_keeps_it() {
    let mut a = edit_app();
    a.lays
        .presets
        .save("Old", &Layout::default_layout())
        .unwrap();
    open_layouts(&mut a);
    let del = row_of(&a, 0, "Delete");
    pick(&mut a, 0, del);
    pick(&mut a, 1, 0);
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("Delete the saved layout \u{201c}Old\u{201d}? It cannot be undone.")
    );
    assert_eq!(a.layouts_accept_label(), Some("Delete"));
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(a.editing, "Escape drops the question, not the mode");
    assert_eq!(a.lays.presets.names(), ["Old"]);
    open_layouts(&mut a);
    pick(&mut a, 0, del);
    pick(&mut a, 1, 0);
    let r = banner_button(&a, BannerBtn::Accept);
    click(&mut a, r.cx(), r.cy());
    assert!(a.lays.presets.is_empty());
    assert!(stored_presets().is_empty());
}

#[test]
fn saved_layouts_are_read_at_start_and_a_broken_list_is_none() {
    fake::reset();
    let mut p = Presets::default();
    p.save("Kept", &Layout::default_layout()).unwrap();
    fake::with(|h| h.layout_presets = p.to_text());
    let a = App::new(1.0, 1100, 700);
    assert_eq!(a.lays.presets.names(), ["Kept"]);
    fake::reset();
    fake::with(|h| h.layout_presets = "mdplay-layouts 1\npreset A\n(".into());
    let a = App::new(1.0, 1100, 700);
    assert!(a.lays.presets.is_empty());
}

#[test]
fn leaving_the_mode_drops_a_question_and_a_note() {
    let mut a = edit_app();
    open_layouts(&mut a);
    pick_label(&mut a, "Save as...");
    assert!(a.lays.ask.is_some());
    a.leave_edit();
    assert!(a.lays.ask.is_none() && a.lays.field.is_none());
    a.enter_edit();
    a.note("x");
    a.leave_edit();
    assert!(a.lays.note.is_none());
}

// ---- the layout file (D-070) ----

#[test]
fn export_and_import_ask_for_a_file_and_an_import_is_one_undo_step() {
    let mut a = edit_app();
    open_layouts(&mut a);
    pick_label(&mut a, "Export...");
    assert_eq!(
        a.pending
            .iter()
            .map(|x| format!("{x:?}"))
            .collect::<Vec<_>>(),
        ["LayoutFile(true)"]
    );
    a.pending.clear();
    assert_eq!(a.export_layout_text(), a.lay.to_text());
    open_layouts(&mut a);
    pick_label(&mut a, "Import...");
    assert_eq!(
        a.pending
            .iter()
            .map(|x| format!("{x:?}"))
            .collect::<Vec<_>>(),
        ["LayoutFile(false)"]
    );
    a.pending.clear();
    let before = a.lay.to_text();
    let file = "(mdplay-layout 2\n  (locked)\n  (slot playlist)\n)\n";
    assert!(a.import_layout(file));
    assert!(a.lay.locked());
    assert_eq!(a.lay.elements(), ["playlist"]);
    a.key_down(VK_Z, ctrl());
    assert_eq!(a.lay.to_text(), before);
}

#[test]
fn a_file_that_is_not_a_layout_is_refused_plainly_and_changes_nothing() {
    let mut a = edit_app();
    let before = a.lay.to_text();
    for bad in [
        "",
        "scheme light\n",
        "(mdplay-layout 9 (slot playlist))",
        "<html>",
    ] {
        assert!(!a.import_layout(bad), "{bad:?}");
        assert_eq!(a.lay.to_text(), before);
        assert!(!a.history.can_undo());
        assert!(
            a.layouts_line()
                .is_some_and(|l| l.contains("nothing was changed")),
            "{:?}",
            a.layouts_line()
        );
    }
}

#[test]
fn the_layout_file_dialog_tells_a_path_a_cancel_and_a_failure_apart() {
    fake::reset();
    assert_eq!(host::layout_file_dialog(false), Ok(None), "cancelled");
    fake::with(|h| h.layout_file = "C:/layouts/wide.mdlayout".into());
    assert_eq!(
        host::layout_file_dialog(true),
        Ok(Some("C:/layouts/wide.mdlayout".to_string()))
    );
    assert!(
        fake::with(|h| h.calls.clone()).contains(&"layout file dialog 1".to_string()),
        "asked for an export"
    );
    fake::with(|h| h.layout_file = "x".repeat(32767 * 3 + 1));
    assert_eq!(
        host::layout_file_dialog(false),
        Err(()),
        "longer than a path"
    );
    fake::with(|h| {
        h.layout_file = "C:/a.mdlayout".into();
        h.layout_file_fails = true;
    });
    assert_eq!(host::layout_file_dialog(false), Err(()), "the shim's -1");
}

#[test]
fn a_failed_dialog_and_an_unreadable_file_are_said_in_the_banner_in_one_plain_line() {
    let mut a = edit_app();
    a.layout_dialog_failed(false);
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("The file dialog failed: nothing was changed.")
    );
    a.layout_dialog_failed(true);
    assert_eq!(
        a.layouts_line().as_deref(),
        Some("The file dialog failed: nothing was exported.")
    );
    a.layout_file_unreadable("big.mdlayout");
    let line = a.layouts_line().expect("a note");
    assert_eq!(
        line,
        "big.mdlayout could not be read as a layout (unreadable, over 1 MiB or not UTF-8): \
         nothing was changed."
    );
    assert!(!line.contains("  "), "no run of spaces: {line:?}");
}

#[test]
fn a_reset_asked_while_a_saved_layout_question_is_open_drops_that_question() {
    for via_menu in [false, true] {
        let mut a = edit_app();
        a.lays
            .presets
            .save("Old", &Layout::default_layout())
            .unwrap();
        open_layouts(&mut a);
        pick_label(&mut a, "Save as...");
        assert!(a.lays.ask.is_some() && a.lays.field.is_some());
        if via_menu {
            a.edit_command("playlist", edit::CMD_RESET);
        } else {
            a.run_banner(BannerBtn::Reset);
        }
        assert!(a.confirm_reset);
        assert!(
            a.lays.ask.is_none() && a.lays.field.is_none(),
            "one question at a time"
        );
        assert_eq!(a.layouts_accept_label(), None);
        let labels: Vec<&str> = a.banner_buttons().iter().map(|b| b.2).collect();
        assert_eq!(labels, ["Reset", "Cancel"], "the reset's own buttons");
    }
}

/// a | b | c: the divider between a and c (b hidden) dragged with the mouse.
#[test]
fn a_divider_beside_a_hidden_pane_is_dragged_in_the_window_and_the_hidden_share_is_kept() {
    let mut a = app();
    a.set_layout(
        Layout::parse(
            "(mdplay-layout 1 (split h 0.2 0 0.3 0 0.5 0 (slot album-art) (slot console) \
             (slot playlist)))",
        )
        .expect("a layout"),
    );
    let mut l = a.lay.clone();
    assert!(l.set_hidden("console", true));
    a.set_layout(l);
    a.paint();
    layout_writes();
    let main = a.main_rect();
    let sp = a.lay.solve(main).splitters();
    assert_eq!(sp.len(), 1, "one drawn divider");
    let (x, y) = (sp[0].rect.x as i32, sp[0].rect.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_move(x + 100, y, true);
    a.mouse_up(x + 100, y);
    let art = a.lay.element_rect(main, "album-art").expect("the art").w;
    let pl = a
        .lay
        .element_rect(main, "playlist")
        .expect("the playlist")
        .w;
    let avail = main.w - a.lay.gap();
    assert!(
        (art - (avail * 0.2 / 0.7 + 100.0)).abs() < 1.5,
        "the art grew by 100: {art}"
    );
    assert!(
        (art + pl - avail).abs() < 0.5,
        "the two fill the area: {art} + {pl}"
    );
    let Node::Split(s) = a.lay.full() else {
        panic!("a split");
    };
    assert!(
        (s.sizes[1] - 0.3).abs() < 1e-6,
        "the hidden one's fraction is kept"
    );
    assert!((s.sizes[0] + s.sizes[2] - 0.7).abs() < 1e-5);
    assert_eq!(layout_writes().len(), 1, "saved once, at the release");
}

#[test]
fn a_layout_file_is_read_up_to_the_limit_as_utf8_with_a_mark_dropped() {
    let dir = std::env::temp_dir().join(format!("mdplay-layout-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ok = dir.join("ok.mdlayout");
    std::fs::write(&ok, b"\xef\xbb\xbf(mdplay-layout 1 (slot playlist))").unwrap();
    assert_eq!(
        crate::layout::read_file(&ok).as_deref(),
        Some("(mdplay-layout 1 (slot playlist))")
    );
    let big = dir.join("big.mdlayout");
    // A file may carry its elements' settings (D-102): its limit is `MAX_FILE`.
    std::fs::write(&big, vec![b' '; crate::layout::MAX_FILE + 1]).unwrap();
    assert_eq!(crate::layout::read_file(&big), None);
    let bin = dir.join("bin.mdlayout");
    std::fs::write(&bin, [0xFFu8, 0xFE, 0x00]).unwrap();
    assert_eq!(crate::layout::read_file(&bin), None);
    assert_eq!(crate::layout::read_file(&dir.join("missing")), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_name_with_an_ampersand_is_drawn_as_typed_not_taken_for_an_access_key() {
    let mut a = edit_app();
    a.lays
        .presets
        .save("R&B", &Layout::default_layout())
        .unwrap();
    open_layouts(&mut a);
    assert_eq!(labels(&a, 0)[0], "R&B");
}

#[test]
fn a_press_in_the_name_field_places_the_caret_and_a_double_click_selects_a_word() {
    let mut a = edit_app();
    open_layouts(&mut a);
    pick_label(&mut a, "Save as...");
    a.paint();
    let f = a.name_field_rect().expect("the field");
    // A press past the text's end: the caret goes there and the selection is gone.
    let (x, y) = ((f.right() - 4.0) as i32, f.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert!(a.char_in('!'));
    assert_eq!(a.name_typed(), Some("Layout 1!"));
    // A double click on the first word selects it; typing replaces it.
    let (x, y) = ((f.x + 12.0) as i32, f.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    a.double_click(x, y);
    a.mouse_up(x, y);
    assert!(a.char_in('Q'));
    assert_eq!(a.name_typed(), Some("Q 1!"));
    assert!(
        a.editing && a.lays.ask.is_some(),
        "the presses were the field's"
    );
}

/// Layout Editing Mode with Save as... asked: the field drawn, "Layout 1" selected.
fn naming() -> App {
    let mut a = edit_app();
    open_layouts(&mut a);
    pick_label(&mut a, "Save as...");
    a.paint();
    a
}

fn name_box(a: &mut App) -> Rect {
    a.name_field_rect().expect("the field")
}

#[test]
fn the_name_fields_edit_menu_opens_on_a_right_press_and_by_keys_and_closes_without_answering() {
    let mut a = naming();
    let f = name_box(&mut a);
    let (x, y) = (f.cx() as i32, f.cy() as i32);
    a.right_down(x, y);
    a.right_up(x, y, false);
    assert!(
        a.name_menu_open(),
        "a right press on the field opens its edit menu"
    );
    assert!(a.edit_menu.is_none(), "not the layout menu");
    a.char_in('x');
    assert_eq!(
        a.name_typed(),
        Some("Layout 1"),
        "the menu takes typed text"
    );
    assert!(a.key_down(VK_ESCAPE, Mods::NONE));
    assert!(!a.name_menu_open());
    assert!(
        a.lays.ask.is_some(),
        "Escape closed the menu, not the question"
    );
    a.key_down(
        0x79,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    assert!(a.name_menu_open(), "Shift+F10 opens it");
    a.mouse_down(4, 4);
    a.mouse_up(4, 4);
    assert!(
        !a.name_menu_open() && a.lays.ask.is_some(),
        "outside only dismisses"
    );
    a.key_down(0x5D, Mods::NONE);
    assert!(a.name_menu_open(), "the menu key opens it");
    a.key_down(0x23, Mods::NONE); // End: Select all
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(!a.name_menu_open());
    assert!(
        a.lays.ask.is_some(),
        "Enter ran the menu's item, not the save"
    );
    assert!(a.lays.presets.is_empty());
    a.key_down(0x5D, Mods::NONE);
    a.close_popups_on_deactivate();
    assert!(!a.name_menu_open(), "losing the window closes it");
}

#[test]
fn the_name_fields_edit_menu_copies_cuts_and_pastes() {
    use mdshared_ui::platform::clipboard_text;
    crate::test_clipboard::clear();
    let mut a = naming();
    let f = name_box(&mut a);
    let (x, y) = (f.cx() as i32, f.cy() as i32);
    a.right_down(x, y);
    a.key_down(0x24, Mods::NONE); // Home: Cut
    a.key_down(0x28, Mods::NONE); // Down: Copy
    a.key_down(VK_RETURN, Mods::NONE);
    assert_eq!(clipboard_text().as_deref(), Some("Layout 1"));
    assert_eq!(a.name_typed(), Some("Layout 1"), "Copy keeps the text");
    a.right_down(x, y);
    a.key_down(0x24, Mods::NONE);
    a.key_down(VK_RETURN, Mods::NONE);
    assert_eq!(a.name_typed(), Some(""), "Cut takes the selected name");
    a.right_down(x, y);
    a.key_down(0x24, Mods::NONE); // only Paste is enabled
    a.key_down(VK_RETURN, Mods::NONE);
    assert_eq!(a.name_typed(), Some("Layout 1"));
    assert!(a.lays.ask.is_some(), "still asking");
    crate::test_clipboard::clear();
}

#[test]
fn the_name_field_shows_an_ibeam_but_its_menu_an_arrow() {
    let mut a = naming();
    let f = name_box(&mut a);
    let (x, y) = (f.cx() as i32, f.cy() as i32);
    a.mouse_move(x, y, false);
    assert_eq!(a.cursor(), Cursor::Text);
    a.mouse_move(x, y + 200, false);
    assert_eq!(a.cursor(), Cursor::Arrow);
    a.mouse_move(x, y, false);
    a.right_down(x, y);
    assert_eq!(a.cursor(), Cursor::Arrow, "over the open menu");
}

#[test]
fn the_name_fields_caret_blinks_only_with_no_selection_and_stops_with_the_question() {
    let mut a = naming();
    a.caret_period_for_test(Some(std::time::Duration::from_millis(500)));
    a.paint();
    assert_eq!(a.caret_next(), None, "a selection has no caret");
    a.key_down(0x27, Mods::NONE); // Right: a lone caret
    a.paint();
    assert!(a.caret_next().is_some(), "the caret blinks");
    let on = a.bitmap().pixels.clone();
    a.moving.clock.advance_ms(500);
    a.frame_due();
    assert!(a.dirty);
    a.paint();
    assert_ne!(a.bitmap().pixels, on, "the off phase is drawn");
    a.key_down(VK_ESCAPE, Mods::NONE);
    a.paint();
    assert_eq!(a.next_frame(), None, "the question gone, nothing waits");
}

#[test]
fn a_middle_press_closes_the_name_fields_menu() {
    let mut a = naming();
    let f = name_box(&mut a);
    let (x, y) = (f.cx() as i32, f.cy() as i32);
    a.right_down(x, y);
    assert!(a.name_menu_open());
    a.middle_down(600, 400);
    assert!(!a.name_menu_open());
    assert!(a.lays.ask.is_some());
}

#[test]
fn a_hidden_playlist_pane_hides_its_column_header_too() {
    let mut a = app();
    let head = a.playlist_head_rect().expect("the header shows");
    let mut l = a.lay.clone();
    assert!(l.set_hidden("playlist", true));
    a.set_layout(l);
    a.paint();
    assert_eq!(a.playlist_head_rect(), None, "no header without its pane");
    assert_eq!(a.head_at(head.x + 40.0, head.cy()), None);
    a.pending.clear();
    click(&mut a, head.x + 40.0, head.cy());
    assert!(
        !fake::with(|h| h.calls.clone())
            .iter()
            .any(|c| c.contains("sort")),
        "a click where it was sorts nothing"
    );
    let mut l = a.lay.clone();
    assert!(l.set_hidden("playlist", false));
    a.set_layout(l);
    assert!(
        a.playlist_head_rect().is_some(),
        "shown again with the pane"
    );
    a.paint();
    click(&mut a, head.x + 40.0, head.cy());
    assert!(
        fake::with(|h| h.calls.clone())
            .iter()
            .any(|c| c.contains("sort")),
        "shown, the same click sorts"
    );
}

// ---- marks and tips (D-063, D-064) ----

#[test]
fn the_panes_and_lock_dividers_are_toggles_with_a_check_not_a_dot() {
    let mut a = app();
    open_panes(&mut a);
    let menu = a.edit_cascade().menu(0).expect("open");
    let items = &menu.items;
    let lock = items.last().expect("Lock dividers");
    assert!(lock.icon.is_empty(), "Lock dividers is a toggle: no dot");
    assert!(
        items.iter().any(|i| i.checked),
        "the panes shown are checked"
    );
    assert!(
        (0..items.len()).all(|i| !menu.is_radio(i)),
        "no radio dot among toggles"
    );
}

#[test]
fn no_tip_waits_while_the_panes_menu_or_the_banners_name_question_is_open() {
    let mut a = app();
    open_panes(&mut a);
    let b = a.geom().buttons[ToolItem::Stop as usize];
    a.mouse_move(b.cx() as i32, b.cy() as i32, false);
    assert_eq!(a.tip_deadline(), None, "the panes' menu");
    let mut a = edit_app();
    open_layouts(&mut a);
    pick_label(&mut a, "Save as...");
    assert!(a.name_field_open());
    let b = a.geom().buttons[ToolItem::Stop as usize];
    a.mouse_move(b.cx() as i32, b.cy() as i32, false);
    assert_eq!(a.tip_deadline(), None, "the name question");
}

#[test]
fn layout_and_tab_names_undo_and_redo_without_undoing_the_initial_value() {
    let mut a = edit_app();
    a.edit_command("", super::layouts::CMD_SAVE_AS);
    for tab in [false, true] {
        if tab {
            a.layouts_cancel();
            a.set_layout(
                Layout::parse("(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art)))")
                    .unwrap(),
            );
            a.ask_tab_name(vec![], 0);
        }
        let original = a.lays.field.as_ref().unwrap().field.text().to_string();
        assert!(!a.lays.field.as_ref().unwrap().field.can_undo());
        a.char_in('X');
        a.key_down(0x5A, ctrl());
        assert_eq!(a.lays.field.as_ref().unwrap().field.text(), original);
        assert!(!a.lays.field.as_ref().unwrap().field.can_undo());
        a.key_down(0x59, ctrl());
        assert_eq!(a.lays.field.as_ref().unwrap().field.text(), "X");
    }
}

#[test]
fn unchanged_automatic_tab_name_stays_automatic_even_after_undo() {
    for undo in [false, true] {
        let mut a = edit_app();
        a.set_layout(
            Layout::parse("(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art)))").unwrap(),
        );
        let before = a.lay.clone();
        a.ask_tab_name(vec![], 0);
        if undo {
            a.char_in('X');
            a.key_down(0x5A, ctrl());
        }
        a.key_down(0x0D, Mods::NONE);
        assert_eq!(a.lay, before);
        assert!(!a.history.can_undo());
    }
}

#[test]
fn automatic_tab_title_acceptance_clears_a_previous_validation_error_after_undo() {
    crate::test_clipboard::clear();
    let mut a = edit_app();
    a.set_layout(
        Layout::parse("(mdplay-layout 1 (tabs 0 (slot playlist) (slot album-art)))").unwrap(),
    );
    let before = a.lay.clone();
    a.ask_tab_name(vec![], 0);
    assert!(mdshared_ui::platform::set_clipboard_text(&"X".repeat(65)));
    a.key_down(0x56, ctrl());
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.lays.note.is_some());
    assert!(a.lays.ask.is_some());
    a.key_down(VK_Z, ctrl());
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.lays.ask.is_none());
    assert!(a.lays.note.is_none(), "old error cleared");
    assert_eq!(a.lay, before);
    assert!(!a.history.can_undo());
    crate::test_clipboard::clear();
}

#[test]
fn unchanged_long_hosted_automatic_tab_title_is_accepted() {
    const GUID: &str = "5b652d25-ce44-4737-99bb-a3ab2c0506ff";
    fake::reset();
    let long = "Long hosted element ".repeat(5);
    fake::with(|h| h.dui = vec![(GUID.into(), long.clone(), "Utility".into())]);
    let mut a = App::new(1.0, 1100, 700);
    a.enter_edit();
    a.dui.catalog();
    a.set_layout(
        Layout::parse(&format!(
            "(mdplay-layout 1 (tabs 0 (slot dui.{GUID}) (slot playlist)))"
        ))
        .unwrap(),
    );
    let before = a.lay.clone();
    a.ask_tab_name(vec![], 0);
    assert_eq!(a.name_typed(), Some(long.as_str()));
    a.key_down(VK_RETURN, Mods::NONE);
    assert!(a.lays.ask.is_none(), "unchanged automatic title accepted");
    assert!(a.lays.note.is_none());
    assert_eq!(a.lay, before);
    assert!(!a.history.can_undo());
}
