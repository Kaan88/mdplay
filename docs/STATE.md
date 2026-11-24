# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-24 on `main`, with Phase 3
slice 2b (the playlist's right-click menu) built.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phase 1, the releases
machinery, Phase 2's layout tree and saved layout, and Phase 3's playlist view with its columns,
album groups and right-click menu. Slices 2a and 2b are not pushed; pushing is the owner's. The
pushed history was scrubbed of personal data, so an older local clone has different hashes and
must not be pushed.

## What is built

**Phase 1, the skeleton.** `foo_ui_mdplay.dll` (x64, static CRT) registers a `user_interface_v2`;
Rust owns one Win32 window, paints it into a software bitmap and blits it with `SetDIBitsToDevice`.
Toolbar, seekbar row, status bar, window title, saved placement, DPI-aware, and a 200 ms timer only
while a track plays in a visible window (D-011). Every call crosses the C ABI in `mdplay_abi.h`.

**Phase 2: the layout tree and the saved layout** (D-014, D-015). `layout.rs`, pure: splits, tab
stacks and slots solved into rectangles; the versioned text `(mdplay-layout 1 ...)` with a `parse`
that never panics; dividers and tabs drawn and dragged; saved in its own `cfg_string` only when a
drag that moved ends or a tab is chosen.

**Phase 3, slice 1: the playlist view** (D-016). The `playlist` slot draws the active playlist,
virtualised; playing, selected and focused marks; click, double click, wheel, scrollbar; the bare
list keys once the playlist has been clicked or scrolled. Events re-read; nothing polls.

**Slice 2a: columns and album groups** (D-017, D-018). Default UI's stock five columns (the
owner's own), fixed in code, one `mdp_host_pl_format_row` call per visible row. A header row above
each album, keyed on `[%album artist% - ]['['%date%']' ]%album%`; the group starts are built on the
main thread up to 2000 items and on a below-normal worker above (`MDP_EV_GROUPS`). Headers are
never selected, focused or played. Events lost to a borrowed app are latched in `win.rs`. The
shim's arithmetic is in an SDK-free `pure.h`, tested by `pure_test.cpp` (`scripts/test-shim.ps1`).

**Slice 2b: the playlist's right-click menu** (D-020).

- The shim keeps one `contextmenu_manager`, guarded by a generation: `mdp_host_ctx_build`
  flattens it into at most 4096 rows (depth 16, labels 512 bytes), `mdp_host_ctx_row` hands them
  out, `mdp_host_ctx_run` releases the menu and then runs the item by `find_by_id` and `execute`,
  `mdp_host_ctx_close` releases it; an older generation's run or close does nothing.
  `mdp_host_pl_context_select` applies the right press's selection.
- `ctxmenu.rs`, pure: a cascade of shared `Menu` levels (separators folded, empty popups disabled,
  shortcut hints after a tab, foobar2000's access-key rule), kept inside the window, with a one-shot
  dwell timer (`SPI_GETMENUSHOWDELAY`).
- Build, run and close are actions `win.rs` performs with the app unborrowed and the capture
  released. A right press selects an unselected row, or a header's album; Shift gives the full
  menu; the Menu key and Shift+F10 open it at the focused row; `WM_CHAR` gives access keys. Esc, a
  press outside, deactivation, `WM_CANCELMODE`, a resize, a new scale and a structural playlist or
  selection change close it; an info-only change (`MDP_EV_PLAYLIST` value 1) does not. A right
  press elsewhere in the playlist closes it and opens one there (the owner's rule). A key that
  closed a popup does not auto-repeat into the list.

**Not built yet:** the art column (2c), a column title bar, resizing, sorting and editor, a left
click on a header selecting its album, collapsing, Layout Editing Mode, the menu bar and palette,
elements in the other slots, playlist tabs, inline search and drag and drop.

**Tests: 224**: 112 in `ui/tests.rs`, 23 in `ctxmenu/tests.rs`, 33 in `layout/tests.rs`, 45 in
`playlist/tests.rs`, 9 in `win.rs`, 1 in `host.rs`, the shot runner's thirty-four states, and the
shim's `pure_test`. Every fix has a test that fails with it reverted.

## Releases

Never run (D-013). `CHANGELOG.md` has `## Unreleased` and no version heading, so nothing is
released; it describes everything up to slice 2b. `release.yml` and its recovery are in
`docs/CI.md`.

## What was verified, and what was not

Verified on Windows (2026-11-24): fmt and clippy (`-D warnings`) clean; `cargo test --release
--workspace` 224 passed; `tests/shots.ps1` wrote thirty-four PNGs; `test-shim.ps1` passed (62
checks; each of twelve reverted-fix mutants of the menu code fails it); `build.ps1` built the DLL
(2850 KB, 2796 before); `check_dll.ps1` found no C++ runtime import.

Seen on the testbed (off-screen, silent, posted messages only):

- 2a: headers and the five columns over real items; regrouping after `/add`; the worker path at
  20 000 items (`MDPLAY_GROUP_SYNC_MAX=0`) responsive; `stop-testbed.ps1` clean during a big `/add`.
- 2b: foobar2000's real menu opens (46 rows flattened) and draws. A right press selects an
  unselected item; on an all-selected list it keeps the selection and moves the focus. Esc closes.
  A right press on a header with a menu open closes it, selects the album and opens one there. A
  click on a popup row opens its submenu (Utilities, disabled items shown). "Add to playback queue"
  ran and closed the menu; a later `/play` played the queued track, not the focused one.
- Once, after a posted click on Utilities, the window was found minimized (160x28); restored with
  `SC_RESTORE`, it did not happen again. Unexplained.

Not verified:

- **The menu's hover and dwell, the Menu key and Shift+F10, `WM_CHAR` access keys through
  foobar2000's loop, closing on `WM_ACTIVATE` and `WM_CANCELMODE`**: unit-tested only. Posted moves
  hold no hover (the real cursor is elsewhere, so `TrackMouseEvent` reports a leave at once).
  Access keys on a Turkish layout: not tried anywhere. An empty selection's menu: not looked at.
- **Memory and idle CPU with a menu open**: not measured; a menu at rest arms no timer (the dwell is
  one-shot; a test checks only the two timers are ever started).
- **Shift and Ctrl with the list keys on Windows** (posted messages cannot set `GetKeyState`; seen
  only under Wine). **Regroup after a removal** (a posted Delete does not reach the shortcuts). **A
  playlist switch during a worker build.** **A tag over 1023 bytes of multibyte text** (`pure_test`
  only). **The first header shown when groups arrive under the view** (unit-tested only).
- **Wine.** One run of slice 2a (D-019): painting, fonts, input, playback and the saved layout
  work; resize and placement from the X side with no window manager did not. The full check is the
  roadmap's last goal, under a real window manager.
- **CI and the release.** No workflow has run: the account's Actions budget is used up.
- **DPI and monitors**: only 100% on one monitor live; 150% as shots and unit tests.
- **Memory added over Default UI**: not measured; only mdplay's own private bytes are.
- **`override_statusbar_text`** never provoked; **placement restore** not checked since test mode;
  no pixel baseline.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | shim's `ui_init` (first paint not included). 2a, cold, 3 starts each: empty 5.6–6.3 ms; 2000 items 10.5–16.2 ms (group pass 4.75–4.99 ms, main thread); 20 000 items 10.1–17.1 ms (pass 38–43 ms on the worker); 20 000 forced onto the main thread 24.70 ms. 2b, empty, one start: 4.28 ms; the menu adds nothing at start. `ctx_build` (on a right press): 21.50 ms the first time in a run, 0.30–1.93 ms after |
| Private memory added | under 15 MiB | not measured against Default UI; mdplay's testbed at 20 000 items: 12.9 MiB stopped, 21.5 MiB playing |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | warm paint into the bitmap: `playlist-menu` 1.60 ms, `-submenu` 2.04, `-keyboard` 1.63, `-edge` 1.88, `-full` 0.88, `-150` 3.68, a 500-row level 2.32; `playlist-grouped` 1.05, its `-150` 2.34; older states 0.21–1.38 ms (1.89 at 150%) |
| CPU at idle | nothing while stopped, paused or minimized | `measure.ps1`, 45 s per state, 20 000 items (2a): stopped 0.03%, paused 0.07%, stopped minimized 0.00%, playing 0.90%, playing minimized 0.45% of one core. 2b adds no timer at rest; not re-measured |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read, one bounded parse, and one group pass (up to 2000 items) or a handle snapshot |

## Known problems and open items

- **The menu stays inside mdplay's window**: taller scrolls, wider is elided at 420 px (shared
  `MAX_WIDTH`), rows are the shared 32 px. Whether the reduced menu scrolls at 1100x700 was not
  checked; a shared opt-in row height would be the follow-up.
- **Radio items show a check, not a bullet**; no item descriptions in the status bar
  (`get_description` not wired); no icons.
- **The order dropdown and the main menu still stay open on focus loss.**
- **The release has never run**; its tag is pushed before `gh release create` (`docs/CI.md`).
- **A change between the first load and `on_init` that keeps the item count** is not seen by the
  groups until the next change; **a build whose completion could not be posted** stays pending
  until the next change (D-018). **Partial info** completing without `on_items_modified` would
  leave a merged group (not checked). **Page Up/Down move a page of items**, not of rows.
- **Tabs are mouse-only**; **the layout is not a file** (D-015); **small windows compress the
  layout** (at 660x260 the tab stack is 52 px).
- **Phase 1 gaps**: no menu bar, no tooltips; `show_now_playing` does nothing; `hide` minimizes;
  the playing row is not scrolled into view. `docs/PLAN.md` ticks "CI" though no workflow has run.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install. **Core dialogs** (Preferences,
  error popups) are real windows; automated runs avoid them.
- **`docs/PHASE1.md`** describes the 200 ms poll D-011 replaced; it is a record.

## Next

1. Phase 3, slice 2c: an album art column (`album_art_manager_v2`, loaded off the main thread).
2. Layout Editing Mode; then the menu bar from `mainmenu_commands` and a command palette.
3. Last: the Wine check of everything (D-019), with a window manager.

Elsewhere: a native meter (`foobar_plugin\NATIVE_METER_SCOPE.md`) and `docs/PANELS.md`. The first
release is the owner renaming `## Unreleased` in `CHANGELOG.md`, after the above.
