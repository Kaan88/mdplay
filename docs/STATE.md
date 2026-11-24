# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-24 on `main`, with Layout
Editing Mode built, after Phase 3 slice 2c (album art) completed the playlist view.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phase 1, the releases
machinery, Phase 2's layout tree and saved layout, and Phase 3's playlist view with its columns,
album groups, right-click menu and album art, and Layout Editing Mode. Slices 2a, 2b and 2c and
the mode are not pushed; pushing is the
owner's. The pushed history was scrubbed of personal data, so an older local clone has different
hashes and must not be pushed.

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

**Slice 2a: columns and album groups** (D-017, D-018). Default UI's stock five columns, fixed in
code, one `mdp_host_pl_format_row` call per visible row. A header row above each album; the group
starts are built on the main thread up to 2000 items and on a below-normal worker above
(`MDP_EV_GROUPS`). Headers are never selected, focused or played. Events lost to a borrowed app are
latched in `win.rs`. The shim's arithmetic is in an SDK-free `pure.h`, tested by `pure_test.cpp`.

**Slice 2b: the playlist's right-click menu** (D-020). foobar2000's `contextmenu_manager`,
flattened by the shim and drawn by `ctxmenu.rs` as a cascade inside the window, with the app
unborrowed; right press, Shift, the Menu key, Shift+F10 and access keys open and drive it.

**Slice 2c: album art** (D-021). A 100 px column left of the columns in a grouped view, the album's
`cover_front` 88 px square under its header; `Row::Pad` rows keep a short album's cover whole. The
shim fetches on one below-normal task, the worker decodes through `mdp_ui_art_decode` (zune-jpeg,
the shared PNG decoder; over 4096x4096 or 16 MiB is no art), `MDP_EV_ART` installs it; `art.rs`
caches 4 MiB and asks only for albums on screen, at most 8 a load.

**Layout Editing Mode** (D-022). Edit layout, first in the main menu, shows a 30 px banner (Undo,
Redo, Reset..., Done), an accent frame and a name chip on every pane. A right click on a pane opens
mdplay's own layout menu: replace, split on four sides, add as tab, cut and paste, remove, undo,
redo, reset, done. A chip or a tab dragged past 4 px previews a side or a tab of the pane under it
and moves there on release. Tree edits are pure (`layout/edit.rs`), drop zones too
(`layout/dock.rs`); undo keeps up to 64 texts or 1 MiB a side (`layout/history.rs`), cleared on
leaving. The playlist takes only the wheel while editing. No timer, no host calls of its own.

**Not built yet:** a column title bar, resizing, sorting and editor, a left click on a header
selecting its album, collapsing, a setting for the art column, the menu bar and palette, elements
in the other slots, playlist tabs, inline search and drag and drop.

**Tests: 365**: 162 in `ui/tests.rs`, 55 in `playlist/tests.rs`, 33 in `layout/tests.rs`, 33 in
`layout/edit/tests.rs`, 23 in `ctxmenu/tests.rs`, 18 in `layout/dock/tests.rs`, 17 in `art/tests.rs`,
11 in `layout/history/tests.rs`, 9 in `win.rs`, 2 in `lib.rs`, 1 in `host.rs`, the shot runner (44
states), and the shim's `pure_test`. Every fix has a test that fails with it reverted.

## Releases

Never run (D-013). `CHANGELOG.md` has `## Unreleased` and no version heading, so nothing is
released; it describes everything up to Layout Editing Mode. `release.yml` and its recovery are in
`docs/CI.md`.

## What was verified, and what was not

Verified on Windows (2026-11-24, Layout Editing Mode): fmt and clippy (`-D warnings`) clean;
`cargo test --release --workspace` 365 passed; `tests/shots.ps1` wrote forty-four PNGs, the six
`layout-edit*` looked at; `build.ps1` built the DLL (3256 KB, 3178 before); `check_dll.ps1` found no
C++ runtime import. Each review finding's test failed with its fix reverted. For 2c,
`test-shim.ps1` passed and twelve reverted-fix mutants each failed a test.

Seen on the testbed (off-screen, silent, posted messages only):

- 2a: headers and columns over real items; the worker path at 20 000 items responsive.
- 2b: foobar2000's real menu opens, draws and runs its items; Esc closes; a right press on a header
  selects the album. Once the window was found minimized after a posted click; unexplained.
- 2c (`test-wavs.ps1 -Count 24 -Albums 6 -Covers`, folder `cover.jpg` files): covers beside their
  albums, the wide one letterboxed, the albums without art blank; scrolling asked for the next
  albums; `stop-testbed.ps1` while a 4096x4096 cover decoded closed cleanly.
- Layout Editing Mode: Edit layout in the real main menu showed the banner, frames and chips; the
  Album art chip dragged onto the tab stack's side moved it there and enabled Undo; after a restart
  the new layout came back and the mode was off.

Not verified:

- **Embedded art, and any type but JPEG and PNG** (only folder `cover.jpg` files were used). **A
  real 150% monitor** (shots and unit tests only). **A cover over the 4096 limit on the testbed.**
- **The menu's hover and dwell, the Menu key and Shift+F10, `WM_CHAR` access keys through
  foobar2000's loop, closing on `WM_ACTIVATE` and `WM_CANCELMODE`**: unit-tested only. Posted moves
  hold no hover. **The layout mode's banner hover, its menu's hover, and its keys in foobar2000**:
  unit-tested only. Access keys on a Turkish layout: not tried.
- **Shift and Ctrl with the list keys on Windows** (posted messages cannot set `GetKeyState`; seen
  only under Wine). **Regroup after a removal.** **A playlist switch during a worker build or an art
  job.** **A tag over 1023 bytes of multibyte text** (`pure_test` only).
- **Wine.** One run of slice 2a (D-019). The full check is the roadmap's last goal.
- **CI and the release.** No workflow has run: the account's Actions budget is used up.
- **Memory added over Default UI**: not measured; only mdplay's own private bytes are.
- **`override_statusbar_text`** never provoked; **placement restore** not checked since test mode.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | shim's `ui_init` (first paint not included). 2a, cold: empty 5.6–6.3 ms; 2000 items 10.5–16.2 ms; 20 000 items 10.1–17.1 ms (groups on the worker). 2b, empty: 4.28 ms. 2c, 24 items with covers: 6.06–10.78 ms warm, 44.24 ms on the first start after installing the DLL (cold page cache); requests are only queued in `init`, nothing decodes on the main thread |
| Private memory added | under 15 MiB | not measured against Default UI. mdplay's testbed at 20 000 items (2a): 12.9 MiB stopped, 21.5 MiB playing. 2c, 24 items: 12.5 MiB without covers, 12.7–13.2 MiB with them cached; a 3000x3000 decode peaks 26 MiB above that for its 60 ms (10 ms samples) |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | warm paint into the bitmap: `layout-edit` 1.09 ms, `-chip-hover` 1.09, `-menu` 1.98, `-drag` 1.15, `-confirm` 1.10, `-150` 2.45; `playlist-art` 1.18 ms, `-scrolled` 1.11, `-pending` 0.96, `-150` 2.62; `playlist-menu-150` 3.37; a 500-row menu level 2.07; older states under 2.4 ms |
| Art jobs | off the main thread | fetch 0.9–1.2 ms; decode and fit of a cover 1.6–2.5 ms, of a 3000x3000 one 60 ms; no art 0.5 ms |
| CPU at idle | nothing while stopped, paused or minimized | 2a, `measure.ps1`, 45 s per state, 20 000 items: stopped 0.03%, paused 0.07%, minimized 0.00%, playing 0.90%. 2c: stopped with covers cached, 0 ms over 45 s |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read, one bounded parse, one group pass (up to 2000 items) or a handle snapshot, and at most 8 queued art requests. Layout Editing Mode adds nothing here and was not measured for startup, memory or idle CPU: it starts off with an empty history, has no timer, and its history (at most 1 MiB a side) is freed on leaving |

## Known problems and open items

- **While editing, a faint chip's name overlaps the pane's text** under it (D-023), and its hover
  is stale after an undo or resize until the pointer moves. **Elements other than the playlist are
  placeholders.** **The testbed playlist holds a stray `C:/Program Files/Git/add` item** from an
  old run.
- **The art column has no setting** (hide, size), and **a cover changed on disk shows after a
  restart** (D-021). Covers smaller than 88 px are drawn at their own size, not enlarged.
- **The menu stays inside mdplay's window**: taller scrolls, wider is elided at 420 px; rows are the
  shared 32 px. **Radio items show a check**; no item descriptions; no icons.
- **The order dropdown and the main menu still stay open on focus loss.**
- **The release has never run**; its tag is pushed before `gh release create` (`docs/CI.md`).
- **A change between the first load and `on_init` that keeps the item count** is not seen by the
  groups until the next change; **a build whose completion could not be posted** stays pending
  (D-018). **Page Up/Down move a page of items**, not of rows.
- **Tabs are mouse-only**; **the layout is not a file** (D-015); **small windows compress the
  layout**.
- **Phase 1 gaps**: no menu bar, no tooltips; `show_now_playing` does nothing; `hide` minimizes;
  the playing row is not scrolled into view. `docs/PLAN.md` ticks "CI" though no workflow has run.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install. **Core dialogs** are real windows;
  automated runs avoid them.

## Next

1. The menu bar from `mainmenu_commands` and a command palette.
2. The rest of Phase 3: inline search, drag and drop, playlist tabs.
3. Last: the Wine check of everything (D-019), with a window manager.

Elsewhere: a native meter (`foobar_plugin\NATIVE_METER_SCOPE.md`) and `docs/PANELS.md`. The first
release is the owner renaming `## Unreleased` in `CHANGELOG.md`, after the above.
