//! Tests of the playlists' right-click menu as Default UI's tabs and manager offer it (D-080):
//! the core's commands, the contents menu other components add to, the lock and the removed
//! playlists.

use super::*;
use crate::host::{CTX_COMMAND, CTX_POPUP, fake};

/// An app over `n` playlists (the first active, playlist `i` with `10 * (i + 1)` items) and an
/// active playlist of ten items.
fn tabs_app(n: usize) -> App {
    fake::reset();
    fake::fake_main_menus();
    fake::fake_playlists(n);
    fake::with(|h| {
        h.pl = (0..10).map(|i| format!("Item {i}")).collect();
        h.pl_selected = vec![false; 10];
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a
}

/// The same with the playlist manager in the layout, left of the playlist.
fn manager_app(n: usize) -> App {
    let mut a = tabs_app(n);
    let text = "(mdplay-layout 1 (split h 0.3 100 0.7 200 (slot playlists) (slot playlist)))";
    a.set_layout(Layout::parse(text).expect("a layout"));
    a.refresh();
    a
}

fn tab(a: &App, i: usize) -> (i32, i32) {
    let r = a
        .playlists
        .tab_rect(a.pls_strip_rect().expect("the strip"), i);
    (r.cx() as i32, r.cy() as i32)
}

fn row(a: &App, i: usize) -> (i32, i32) {
    let r = a
        .playlists
        .row_rect(a.pls_list_rect().expect("the manager"), i);
    (r.cx() as i32, r.cy() as i32)
}

/// A right click and the host's part of the menu it asks for.
fn right(a: &mut App, (x, y): (i32, i32)) {
    a.right_down(x, y);
    a.right_up(x, y, false);
    a.apply_actions();
}

fn right_tab(a: &mut App, i: usize) {
    let p = tab(a, i);
    right(a, p);
}

fn right_row(a: &mut App, i: usize) {
    let p = row(a, i);
    right(a, p);
}

fn queued(a: &App) -> Vec<String> {
    a.pending.iter().map(|x| format!("{x:?}")).collect()
}

fn calls() -> Vec<String> {
    fake::with(|h| h.calls.clone())
}

/// The open menu's level `depth` (0 the top), as it reads.
fn labels(a: &App, depth: usize) -> Vec<String> {
    a.ctx
        .as_ref()
        .and_then(|c| c.menu(depth))
        .map(|m| m.items.iter().map(|i| i.label.clone()).collect())
        .unwrap_or_default()
}

/// The top level of the menu `pls_menu_level` builds, a row's label, the command it runs (none
/// for a submenu), its check and whether it can be chosen.
fn rows(level: &Level) -> Vec<(String, Option<u32>, bool, bool)> {
    level
        .nodes
        .iter()
        .map(|n| {
            let id = match &n.kind {
                Entry::Command(id) => Some(*id),
                Entry::Sub(_) => None,
            };
            (n.label.clone(), id, n.checked, n.enabled)
        })
        .collect()
}

fn sub<'a>(level: &'a Level, label: &str) -> &'a Level {
    level
        .nodes
        .iter()
        .find_map(|n| match &n.kind {
            Entry::Sub(l) if n.label == label => Some(l),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no submenu {label:?}"))
}

/// Playlist 1's contents menu, as foobar2000 builds it with a component's item in a group.
fn contents_of_1() {
    fake::with(|h| {
        h.pls_ctx.insert(
            1,
            vec![
                (CTX_COMMAND, 0, 0, 7, "Play".into()),
                (CTX_POPUP, 0, 0, -1, "Utilities".into()),
                (CTX_COMMAND, 1, 0, 8, "Detach from Spotify".into()),
            ],
        );
    });
}

#[test]
fn a_tab_with_items_has_its_contents_menu_whose_commands_are_the_shims() {
    let mut a = tabs_app(3);
    contents_of_1();
    right_tab(&mut a, 1);
    assert!(
        calls().iter().any(|c| c == "pls_ctx_build 1 0"),
        "{:?}",
        calls()
    );
    let generation = fake::with(|h| h.ctx_kept).expect("the contents menu is kept");
    let top = labels(&a, 0);
    assert_eq!(
        top.last().map(String::as_str),
        Some("\u{201c}List &1\u{201d} contents"),
        "{top:?}"
    );
    // Its rows run as the shim's, under the generation it was built with.
    let m = a.pls_menu.as_ref().expect("the playlists' menu");
    let level = a
        .pls_menu_level(m.target, m.strip, &host::pls_menu_read(Some(1)))
        .0;
    a.apply_actions();
    let contents = sub(&level, "\u{201c}List 1\u{201d} contents");
    let ids = rows(contents);
    assert_eq!(ids[0], ("Play".into(), Some(CMD_CONTENTS | 7), false, true));
    assert_eq!(
        rows(sub(contents, "Utilities")),
        [(
            "Detach from Spotify".into(),
            Some(CMD_CONTENTS | 8),
            false,
            true
        )]
    );
    // (The read above built it again; open the menu afresh for the choice.)
    a.close_context();
    a.apply_actions();
    right_tab(&mut a, 1);
    let generation2 = fake::with(|h| h.ctx_kept).expect("kept");
    assert_ne!(generation, generation2);
    a.choose_context(CMD_CONTENTS | 8);
    assert_eq!(
        queued(&a),
        [format!("CtxRun {{ generation: {generation2}, id: 8 }}")]
    );
    assert!(a.pls_menu.is_none() && !a.popup_open());
}

#[test]
fn closing_or_choosing_one_of_mdplays_rows_lets_go_of_the_contents_menu() {
    let mut a = tabs_app(3);
    contents_of_1();
    right_tab(&mut a, 1);
    let generation = fake::with(|h| h.ctx_kept).expect("kept");
    a.close_context();
    assert_eq!(queued(&a), [format!("CtxClose({generation})")]);
    a.apply_actions();
    assert_eq!(fake::with(|h| h.ctx_kept), None);
    // One of mdplay's own: the contents menu goes first, then the command.
    right_tab(&mut a, 1);
    let generation = fake::with(|h| h.ctx_kept).expect("kept");
    a.choose_context(CMD_REMOVE);
    assert_eq!(
        queued(&a),
        [format!("CtxClose({generation})"), "PlsRemove(1)".into()]
    );
    a.apply_actions();
    // Another menu put in its place lets go of it too.
    a.event(host::EV_PLAYLISTS, 0.0);
    right_tab(&mut a, 1);
    let generation = fake::with(|h| h.ctx_kept).expect("kept");
    a.forget_pls_menu();
    assert_eq!(queued(&a), [format!("CtxClose({generation})")]);
}

#[test]
fn an_empty_playlist_and_the_empty_part_have_no_contents_menu_and_keep_nothing() {
    let mut a = tabs_app(3);
    fake::with(|h| {
        h.pls[1].items = 0;
        h.pls_ctx
            .insert(1, vec![(CTX_COMMAND, 0, 0, 7, "Play".into())]);
    });
    a.event(host::EV_PLAYLISTS, 0.0);
    right_tab(&mut a, 1);
    let top = labels(&a, 0);
    assert!(!top.iter().any(|l| l.contains("contents")), "{top:?}");
    // Default UI offers no Save playlist... for an empty playlist either.
    assert!(!top.iter().any(|l| l.contains("Sa&ve")), "{top:?}");
    assert_eq!(fake::with(|h| h.ctx_kept), None);
    a.close_context();
    assert!(a.pending.is_empty(), "{:?}", queued(&a));
    let s = a.pls_strip_rect().expect("the strip");
    fake::with(|h| h.calls.clear());
    right(&mut a, ((s.right() - 20.0) as i32, s.cy() as i32));
    assert!(a.popup_open());
    assert!(
        !calls().iter().any(|c| c.starts_with("pls_ctx_build")),
        "{:?}",
        calls()
    );
    assert_eq!(fake::with(|h| h.ctx_kept), None);
}

#[test]
fn a_menu_whose_playlist_went_before_it_opened_is_not_shown() {
    let mut a = tabs_app(3);
    contents_of_1();
    let (x, y) = tab(&a, 2);
    a.right_down(x, y);
    a.right_up(x, y, false);
    // Playlist 2 is removed by another component before the actions run.
    fake::with(|h| {
        h.pls.truncate(2);
    });
    a.event(host::EV_PLAYLISTS, 0.0);
    a.apply_actions();
    assert!(a.pls_menu.is_none() && !a.popup_open());
    // And contents rows that are no menu are let go of, the rest of it shown.
    fake::with(|h| {
        h.pls_ctx
            .insert(1, vec![(CTX_COMMAND, 1, 0, 7, "Below the top".into())]);
    });
    right_tab(&mut a, 1);
    assert!(a.popup_open());
    assert!(!labels(&a, 0).iter().any(|l| l.contains("contents")));
    a.apply_actions();
    assert_eq!(fake::with(|h| h.ctx_kept), None, "released at once");
}

#[test]
fn move_left_and_right_move_the_playlist_one_place_and_stop_at_the_ends() {
    let mut a = tabs_app(3);
    right_tab(&mut a, 1);
    a.choose_context(CMD_LEFT);
    assert_eq!(queued(&a), ["PlsMove(1, 0)"]);
    a.pending.clear();
    right_tab(&mut a, 1);
    a.choose_context(CMD_RIGHT);
    assert_eq!(queued(&a), ["PlsMove(1, 3)"]);
    a.apply_actions();
    a.event(host::EV_PLAYLISTS, 0.0);
    assert_eq!(
        fake::with(|h| h.pls.iter().map(|p| p.name.clone()).collect::<Vec<_>>()),
        ["List 0", "List 2", "List 1"]
    );
    let data = host::PlsMenuData::default();
    let first = rows(&a.pls_menu_level(Some(0), true, &data).0);
    let last = rows(&a.pls_menu_level(Some(2), true, &data).0);
    let state = |r: &[(String, Option<u32>, bool, bool)], id| {
        r.iter().find(|x| x.1 == Some(id)).map(|x| x.3)
    };
    assert_eq!(state(&first, CMD_LEFT), Some(false));
    assert_eq!(state(&first, CMD_RIGHT), Some(true));
    assert_eq!(state(&last, CMD_LEFT), Some(true));
    assert_eq!(state(&last, CMD_RIGHT), Some(false));
}

#[test]
fn save_save_all_and_load_are_foobar2000s_own_commands() {
    let mut a = tabs_app(3);
    for (id, want) in [
        (CMD_SAVE, "PlsSave(2)"),
        (CMD_SAVE_ALL, "PlsSaveAll"),
        (CMD_LOAD, "PlsLoad"),
    ] {
        right_tab(&mut a, 2);
        a.choose_context(id);
        assert_eq!(queued(&a), [want]);
        a.apply_actions();
    }
    let c = calls();
    for want in ["pls_save 2", "pls_save_all", "pls_load"] {
        assert!(c.iter().any(|x| x == want), "{want}: {c:?}");
    }
}

#[test]
fn a_removed_playlist_is_listed_under_restore_and_comes_back() {
    let mut a = tabs_app(3);
    right_tab(&mut a, 0);
    assert!(!labels(&a, 0).iter().any(|l| l.contains("Restore")));
    a.choose_context(CMD_REMOVE);
    a.apply_actions();
    a.event(host::EV_PLAYLISTS, 0.0);
    right_tab(&mut a, 0);
    let data = host::pls_menu_read(Some(0));
    assert_eq!(data.recycled, [(1, "List 0".to_string())]);
    let level = a.pls_menu_level(Some(0), true, &data).0;
    let restore = rows(sub(&level, "Restore"));
    assert_eq!(
        restore,
        [
            ("List 0".into(), Some(CMD_RESTORE), false, true),
            ("Clear history".into(), Some(CMD_CLEAR), false, true)
        ]
    );
    a.choose_context(CMD_RESTORE);
    assert_eq!(queued(&a), ["PlsRestore(1)"]);
    a.apply_actions();
    a.event(host::EV_PLAYLISTS, 0.0);
    assert_eq!(
        fake::with(|h| h.pls.iter().map(|p| p.name.clone()).collect::<Vec<_>>()),
        ["List 1", "List 2", "List 0"]
    );
    // Clear history forgets them.
    right_tab(&mut a, 0);
    a.choose_context(CMD_REMOVE);
    a.apply_actions();
    a.event(host::EV_PLAYLISTS, 0.0);
    right_tab(&mut a, 0);
    a.choose_context(CMD_CLEAR);
    assert_eq!(queued(&a), ["PlsRecycledClear"]);
    a.apply_actions();
    assert!(host::pls_menu_read(None).recycled.is_empty());
}

#[test]
fn a_locked_playlist_has_a_checked_row_that_opens_its_lock() {
    let mut a = tabs_app(3);
    fake::with(|h| {
        h.pls[1].locks = host::PLS_LOCKED | host::PLS_NO_ADD;
        h.pls_lock_names.insert(1, "Synced with Spotify".into());
    });
    a.event(host::EV_PLAYLISTS, 0.0);
    right_tab(&mut a, 1);
    let level = a
        .pls_menu_level(Some(1), true, &host::pls_menu_read(Some(1)))
        .0;
    let lock = rows(&level)
        .into_iter()
        .find(|r| r.1 == Some(CMD_LOCK_SHOW))
        .expect("the lock's row");
    assert_eq!(
        lock,
        (
            "Locked: Synced with Spotify".into(),
            Some(CMD_LOCK_SHOW),
            true,
            true
        )
    );
    a.choose_context(CMD_LOCK_SHOW);
    assert_eq!(queued(&a), ["PlsLockShow(1)"]);
    a.apply_actions();
    assert!(calls().iter().any(|c| c == "pls_lock_show 1"));
    // An unlocked playlist has none.
    let level = a
        .pls_menu_level(Some(0), true, &host::pls_menu_read(Some(0)))
        .0;
    assert!(!rows(&level).iter().any(|r| r.1 == Some(CMD_LOCK_SHOW)));
}

#[test]
fn a_locked_tab_and_row_leave_room_for_the_lock_mark() {
    let r = Rect::new(0.0, 0.0, 120.0, 26.0);
    let (x, room) = tab_label(r, false, false);
    let (lx, lroom) = tab_label(r, false, true);
    assert_eq!(x, lx);
    assert_eq!(room - lroom, LOCK_ROOM);
    let (_, room) = list_label(r, 20.0, false);
    let (_, lroom) = list_label(r, 20.0, true);
    assert_eq!(room - lroom, LOCK_ROOM);
}

#[test]
fn lock_reordering_is_a_checked_toggle_of_its_own_and_stops_drags_and_moves() {
    let mut a = tabs_app(3);
    right_tab(&mut a, 1);
    let layout = a.lay.to_text();
    a.choose_context(CMD_ORDER_LOCK);
    assert!(a.view.reorder_locked);
    // Saved as the view's own setting; the layout is not touched (its text, its saved layouts'
    // match), and a layout installed later leaves it on.
    assert!(
        fake::with(|h| h.view.contains("playlists-order")),
        "saved: {}",
        fake::with(|h| h.view.clone())
    );
    assert!(!calls().iter().any(|c| c.starts_with("layout set")));
    assert_eq!(a.lay.to_text(), layout);
    a.set_layout(Layout::default_layout());
    assert!(a.view.reorder_locked);
    a.refresh();
    let level = a
        .pls_menu_level(Some(1), true, &host::PlsMenuData::default())
        .0;
    let toggle = rows(&level)
        .into_iter()
        .find(|r| r.1 == Some(CMD_ORDER_LOCK))
        .expect("Lock reordering");
    assert!(toggle.2, "checked while on");
    // Move left and right are greyed, and refused if chosen anyway.
    let state = |id| {
        rows(&level)
            .into_iter()
            .find(|r| r.1 == Some(id))
            .map(|r| r.3)
    };
    assert_eq!(state(CMD_LEFT), Some(false));
    assert_eq!(state(CMD_RIGHT), Some(false));
    right_tab(&mut a, 1);
    a.choose_context(CMD_RIGHT);
    assert!(
        !queued(&a).iter().any(|q| q.starts_with("PlsMove")),
        "{:?}",
        queued(&a)
    );
    // A drag of a tab activates it and moves nothing.
    a.pending.clear();
    let (fx, fy) = tab(&a, 1);
    let (tx, _) = tab(&a, 2);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(fx + 6, fy, true);
    a.mouse_move(tx + 20, fy, true);
    assert!(a.pls_view().gap.is_none());
    a.mouse_up(tx + 20, fy);
    assert_eq!(queued(&a), ["PlsActivate(1)"]);
    // Off again: the drag moves.
    a.apply_actions();
    a.event(host::EV_PLAYLISTS, 0.0);
    right_tab(&mut a, 1);
    a.choose_context(CMD_ORDER_LOCK);
    assert!(!a.view.reorder_locked);
    a.pending.clear();
    let (fx, fy) = tab(&a, 0);
    let (tx, _) = tab(&a, 2);
    a.mouse_move(fx, fy, false);
    a.mouse_down(fx, fy);
    a.mouse_move(fx + 6, fy, true);
    a.mouse_move(tx + 20, fy, true);
    a.mouse_up(tx + 20, fy);
    assert!(
        queued(&a).iter().any(|q| q.starts_with("PlsMove(0")),
        "{:?}",
        queued(&a)
    );
}

#[test]
fn the_managers_menu_is_default_uis_with_its_contents() {
    let mut a = manager_app(3);
    contents_of_1();
    right_row(&mut a, 1);
    assert_eq!(
        labels(&a, 0),
        [
            "&Activate",
            "&Rename",
            "R&emove",
            "&Create new",
            "Loc&k reordering",
            "C&ontents"
        ]
    );
    a.choose_context(CMD_ACTIVATE);
    let generation = fake::with(|h| h.ctx_kept).expect("kept");
    assert_eq!(
        queued(&a),
        [format!("CtxClose({generation})"), "PlsActivate(1)".into()]
    );
    // New after the row it was opened on; Rename in the row.
    a.apply_actions();
    right_row(&mut a, 1);
    a.choose_context(CMD_NEW);
    assert!(queued(&a).iter().any(|q| q == "PlsCreate(2)"));
    a.apply_actions();
    a.event(host::EV_PLAYLISTS, 0.0);
    right_row(&mut a, 0);
    a.choose_context(CMD_RENAME);
    assert_eq!(
        a.rename.as_ref().map(|r| (r.index, r.strip)),
        Some((0, false))
    );
    // Below the rows nothing names a playlist: Activate, Rename and Remove are greyed.
    a.rename_cancel();
    let level = a
        .pls_menu_level(None, false, &host::PlsMenuData::default())
        .0;
    let enabled: Vec<bool> = rows(&level).iter().map(|r| r.3).collect();
    assert_eq!(enabled, [false, false, false, true, true]);
}

#[test]
fn the_menus_read_lists_at_most_the_cap_and_builds_nothing_for_the_empty_part() {
    fake::reset();
    fake::fake_playlists(2);
    fake::with(|h| {
        h.pls_recycled = (1..=70)
            .map(|k| {
                (
                    k,
                    host::PlaylistInfo {
                        name: format!("Gone {k}"),
                        ..Default::default()
                    },
                )
            })
            .collect();
    });
    let data = host::pls_menu_read(None);
    assert_eq!(data.recycled.len(), host::PLS_RECYCLED_MAX);
    assert_eq!(data.contents, None);
    assert_eq!(data.lock, None);
    // No contents for the empty part: nothing was built.
    assert!(!calls().iter().any(|c| c.starts_with("pls_ctx_build")));
}

#[test]
fn a_main_menu_shown_over_the_playlists_menu_runs_its_own_commands() {
    let mut a = tabs_app(3);
    right_tab(&mut a, 1);
    assert!(a.pls_menu.is_some());
    let (generation, rows) = host::mm_build(0, false).expect("File");
    assert!(a.show_bar_menu(0, generation, rows, false));
    assert!(a.pls_menu.is_none(), "the bar's menu took its place");
    a.pending.clear();
    a.choose_context(CMD_REMOVE);
    assert_eq!(
        queued(&a),
        [format!(
            "CtxRun {{ generation: {generation}, id: {CMD_REMOVE} }}"
        )]
    );
}

#[test]
fn the_contents_menu_shares_the_shims_slot_but_not_the_track_menus_rows() {
    let mut a = tabs_app(3);
    fake::fake_menu();
    contents_of_1();
    let track = fake::with(|h| h.ctx_rows.clone());
    right_tab(&mut a, 1);
    // The slot holds the contents now; the track menu's own rows are as they were.
    assert_eq!(fake::with(|h| h.ctx_slot.len()), 3);
    assert_eq!(fake::with(|h| h.ctx_rows.clone()), track);
    a.close_context();
    a.apply_actions();
    let (_, rows) = host::ctx_build(false).expect("the track menu");
    assert_eq!(rows.len(), track.len());
    // Each build is logged once, as itself.
    let builds: Vec<String> = calls()
        .into_iter()
        .filter(|c| c.contains("build"))
        .collect();
    assert_eq!(builds, ["pls_ctx_build 1 0", "ctx_build 0"]);
}

#[test]
fn a_menu_asked_for_a_playlist_whose_index_now_names_another_is_refused() {
    // Playlist 0 removed elsewhere after the click on tab 1 and before the menu opens: index 1
    // is still in range, but names List 2 now.
    let remove_first = || {
        fake::with(|h| {
            h.pls.remove(0);
            h.pls_active = 0;
        })
    };
    // The app has read the change: the list's edits moved on.
    let mut a = tabs_app(3);
    contents_of_1();
    let (x, y) = tab(&a, 1);
    a.right_down(x, y);
    a.right_up(x, y, false);
    remove_first();
    a.event(host::EV_PLAYLISTS, 0.0);
    a.apply_actions();
    assert!(a.pls_menu.is_none() && !a.popup_open());
    assert_eq!(fake::with(|h| h.ctx_kept), None, "nothing kept");
    // The app has not read it yet: foobar2000's name at that index tells, and nothing is built
    // for the other playlist.
    let mut a = tabs_app(3);
    fake::with(|h| {
        h.pls_ctx
            .insert(2, vec![(CTX_COMMAND, 0, 0, 7, "Play".into())])
    });
    let (x, y) = tab(&a, 1);
    a.right_down(x, y);
    a.right_up(x, y, false);
    remove_first();
    fake::with(|h| h.calls.clear());
    a.apply_actions();
    assert!(a.pls_menu.is_none() && !a.popup_open());
    assert!(
        !calls().iter().any(|c| c.starts_with("pls_ctx_build")),
        "{:?}",
        calls()
    );
    // Two playlists of one name: the one clicked removed, the other takes its index and name;
    // only the list's edit count tells them apart.
    let mut a = tabs_app(3);
    fake::with(|h| h.pls[2].name = "List 1".into());
    a.event(host::EV_PLAYLISTS, 0.0);
    let (x, y) = tab(&a, 1);
    a.right_down(x, y);
    a.right_up(x, y, false);
    fake::with(|h| {
        h.pls.remove(1);
    });
    a.event(host::EV_PLAYLISTS, 0.0);
    a.apply_actions();
    assert!(
        a.pls_menu.is_none(),
        "the other List 1 is not the one clicked"
    );
    // A rename in between is a change too.
    let mut a = tabs_app(3);
    let (x, y) = tab(&a, 1);
    a.right_down(x, y);
    a.right_up(x, y, false);
    fake::with(|h| h.pls[1].name = "Renamed".into());
    a.event(host::EV_PLAYLISTS, 0.0);
    a.apply_actions();
    assert!(a.pls_menu.is_none());
}

#[test]
fn a_lock_whose_name_cannot_be_read_still_has_its_row() {
    let mut a = tabs_app(3);
    fake::with(|h| h.pls[1].locks = host::PLS_LOCKED);
    a.event(host::EV_PLAYLISTS, 0.0);
    let data = host::pls_menu_read(Some(1));
    assert_eq!(data.lock, None, "the name is not to be had");
    let level = a.pls_menu_level(Some(1), true, &data).0;
    let lock = rows(&level)
        .into_iter()
        .find(|r| r.1 == Some(CMD_LOCK_SHOW))
        .expect("the lock's row");
    assert_eq!(lock, ("Locked".into(), Some(CMD_LOCK_SHOW), true, true));
}

#[test]
fn lock_reorderings_access_key_is_the_same_in_every_playlists_menu() {
    let mut a = manager_app(3);
    let key = |a: &App| {
        labels(a, 0)
            .into_iter()
            .find(|l| l.replace('&', "") == "Lock reordering")
            .expect("Lock reordering")
    };
    right_tab(&mut a, 1);
    let on_tab = key(&a);
    a.close_context();
    let s = a.pls_strip_rect().expect("the strip");
    right(&mut a, ((s.right() - 20.0) as i32, s.cy() as i32));
    let on_strip = key(&a);
    a.close_context();
    right_row(&mut a, 1);
    let on_row = key(&a);
    assert_eq!(on_tab, "Loc&k reordering");
    assert_eq!(on_strip, on_tab);
    assert_eq!(on_row, on_tab);
}
