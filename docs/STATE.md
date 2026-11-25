# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-25 on `main`, with the look's
first step (L1, D-024 to D-027) on shared `wk/menulook`.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phase 1, the releases
machinery, Phase 2's layout tree and saved layout, Phase 3's playlist view (columns, album groups,
right-click menu, album art), Layout Editing Mode and the look as a setting (L1); none of it since
slice 2a is pushed (pushing is the owner's). `ui-rs` and `mockup/` pin shared a9b9890 on
`wk/menulook` (`appearance`, joined menus, a menu's shadow strength; roadmap L11, L12). **The soft
shadows (D-026) and D-027's menu text, lead column and backdrop are in later, unpushed `wk/menulook` commits**, reached through the untracked
`[patch]` in a repository-root `.cargo/config.toml`: `main` since 2698825 does not build from a fresh
clone until the owner pushes the branch and the pin moves. `Cargo.lock` is left as it was.
The pushed history was scrubbed of personal data; an older local clone must not be pushed.

## What is built

**Phases 1 and 2** (D-011, D-014, D-015). `foo_ui_mdplay.dll` (x64, static CRT) registers a
`user_interface_v2`; one Win32 window painted into a software bitmap, blitted with
`SetDIBitsToDevice`; toolbar, seekbar, status bar, title, placement, DPI-aware, a 200 ms timer only
while a visible window plays. Every call crosses the C ABI in `mdplay_abi.h`. The layout tree
(`layout.rs`, pure; `(mdplay-layout 1 ...)`, a `parse` that never panics) is saved in its own
`cfg_string` when a drag that moved ends or a tab is chosen.

**Phase 3, the playlist view** (D-016 to D-018, D-020, D-021). Virtualised, with the stock five
columns (one `mdp_host_pl_format_row` per visible row) and album headers (groups on a below-normal
worker above 2000 items, `MDP_EV_GROUPS`); foobar2000's own right-click menu drawn by `ctxmenu.rs`
as an in-window cascade; album art in a 100 px column (fetched on a below-normal task, decoded by
`mdp_ui_art_decode`, cached 4 MiB, at most 8 requests a load). Events re-read; nothing polls.

**Layout Editing Mode** (D-022, D-023). A banner (Undo, Redo, Reset..., Done), frames and name
chips; a right-click layout menu (replace, split, tab, cut and paste, remove); chips and tabs
dragged onto a side or a tab. Pure edits (`layout/edit.rs`, `layout/dock.rs`), undo up to 64 texts
or 1 MiB a side. No timer, no host calls of its own.

**The look, L1** (D-024, D-025; `docs/DESIGN.md` "The look"). `look.rs` holds the saved look over
shared `appearance`, its own `cfg_string`, `mdplay-look 1` text; ☰ > Look... opens the shared
`settings::Form`, every change applied and saved at once. Dark (mdplay's own), Light, Warm, Cool,
the title bar coloured through DWM; accent from the theme, Windows (re-read on
`WM_SETTINGCHANGE`), the playing album's cover in the art column, or a hex; corners, shadow
strength, the bars' cast shadows, joined order and ☰ menus, menu rows, the playing row as tint,
bar or rounded box, thin or full scrollbars. The default is the owner's (dark, album-art accent,
bar rows, tones and shadows, joined). Shadows are the prototype's box-shadows computed (D-026):
menus, the joined tab, the dialog card and the album covers; the dialog in the prototype's style
(neutral pills, small-capital headings). D-027: the prototype's rows (30% selection, the playing
title semibold in the accent), menus (13 px, one lead column, its highlight), field and backdrop. While the dialog is open it has every input; Alt chords and
F10 go to Windows, never to foobar2000's shortcuts.

**Not built yet:** a column title bar, resizing, sorting and editor, a left click on a header
selecting its album, collapsing, a setting for the art column, the menu bar and palette, elements
in the other slots, playlist tabs, inline search and drag and drop.

**Tests: 416** unit tests (`ui/tests.rs`, `playlist/tests.rs`, `look/tests.rs`, `layout/`,
`ctxmenu/`, `art/`, `win.rs`, `lib.rs`, `host.rs`), the shot runner (58 states), and the shim's
`pure_test`. Every fix has a test that fails with it reverted.

## Releases

Never run (D-013). `CHANGELOG.md` has `## Unreleased` and no version heading, so nothing is
released; it covers up to Layout Editing Mode. `release.yml` and its recovery: `docs/CI.md`.

## What was verified, and what was not

Verified on Windows (2026-11-25, L1, D-026 and D-027): fmt and clippy (`-D warnings`) clean; `cargo test
--release` 416 passed (the mockup's 207); `tests/shots.ps1` wrote 58 PNGs, `look-dialog`, `order-open` and the covers
compared side by side with the prototype captured in headless Edge; `build.ps1` built the DLL
(3692 KB; 3256 before L1). Reviews (cc-reviewer, four passes; cc-fable against the prototype, its six differences fixed in D-027) found faults, all fixed, each
fix's test failing with it reverted. Shared `wk/menulook` at its tip: the nine CI commands pass
(the two clipboard tests failed in a full run while other processes used the clipboard and passed
alone).
Earlier slices: `test-shim.ps1`; 2a to 2c and Layout Editing Mode seen on the testbed (headers and
columns over real items, the worker path at 20 000 items, foobar2000's real menu, covers beside
their albums, a dragged pane surviving a restart). L1 on the testbed: the dialog opened from ☰,
Light applied and the title bar turned light through DWM; `ui_init` 7.54 and 9.28 ms; `measure.ps1`
(45 s a state) in Budgets. The testbed profile keeps the Light look.

Not verified:

- **The look in foobar2000, beyond Dark and Light**: Warm, Cool, the cover and custom accents and
  the system accent on `WM_SETTINGCHANGE` were seen in shots and unit tests only. D-026's shadows
  were shown on the testbed for the owner to look at; nothing there was checked by a script.
  The joined ☰ menu at 125% and 150%: shared's tests only (a9b9890), no shot.
- **Embedded art, and any type but JPEG and PNG** (only folder `cover.jpg` files were used). **A
  real 150% monitor** (shots and unit tests only). **A cover over the 4096 limit on the testbed.**
- **Hover, dwell and keys in foobar2000's loop** (the playlist menu's, the layout mode's, the Look
  dialog's): unit-tested only; posted moves hold no hover. Access keys on a Turkish layout: not tried.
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
| Startup time | under 50 ms | shim's `ui_init` (first paint not included). 2a, cold: empty 5.6–6.3 ms; 2000 items 10.5–16.2 ms; 20 000 items 10.1–17.1 ms (groups on the worker). 2b, empty: 4.28 ms. 2c, 24 items with covers: 6.06–10.78 ms warm, 44.24 ms on the first start after installing the DLL (cold page cache); requests are only queued in `init`, nothing decodes on the main thread. L1: 7.54–9.28 ms |
| Private memory added | under 15 MiB | not measured against Default UI. mdplay's testbed at 20 000 items (2a): 12.9 MiB stopped, 21.5 MiB playing. 2c, 24 items: 12.5 MiB without covers, 12.7–13.2 MiB with them cached; a 3000x3000 decode peaks 26 MiB above that for its 60 ms (10 ms samples). L1: 12.8 MiB stopped, 21.3 playing (the DLL 3647 KB, 3256 before) |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | warm paint into the bitmap: `look-dialog` 2.57 ms, `-150` 5.75 (14.2 before shared f6e10ea), `-150-max` (largest corners, shadow 100%) 5.64, `menu-open-150-max` 2.59, the other `look-*` 1.02 to 2.08, `order-open` 1.20, `menu-open` 1.14; `layout-edit-150` 2.42; `playlist-art-150` 2.46; `playlist-menu-150` 2.92; a 500-row menu level 2.40; older states under 2.4 ms |
| Art jobs | off the main thread | fetch 0.9–1.2 ms; decode and fit of a cover 1.6–2.5 ms, of a 3000x3000 one 60 ms; no art 0.5 ms |
| CPU at idle | nothing while stopped, paused or minimized | 2a, `measure.ps1`, 45 s per state, 20 000 items: stopped 0.03%, paused 0.07%, minimized 0.00%, playing 0.90%. 2c: stopped with covers cached, 0 ms over 45 s. L1: stopped 0 ms (0.00%), paused 0.07%, stopped and minimized 0.03%, playing 0.80%, playing minimized 0.38% |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read, one bounded parse, one group pass (up to 2000 items) or a handle snapshot, and at most 8 queued art requests. Layout Editing Mode adds nothing here and was not measured for startup, memory or idle CPU: it starts off with an empty history, has no timer, and its history (at most 1 MiB a side) is freed on leaving |

## Known problems and open items

- **While editing, a faint chip's name overlaps the pane's text** under it (D-023), and its hover
  is stale after an undo or resize until the pointer moves. **Elements other than the playlist are
  placeholders.** **The testbed playlist holds a stray `C:/Program Files/Git/add` item** from an
  old run.
- **The art column has no setting** (hide, size), and **a cover changed on disk shows after a
  restart** (D-021). Covers smaller than 88 px are drawn at their own size, not enlarged.
- **The cover accent needs the art column**: a flat view, a window too narrow for the column or a
  hidden playlist keeps the last accent (D-025). **The system accent's registry read** is the only
  outside value; a bad one falls back to the theme's.
- **The Look dialog has no caret blink** (no timer) and **offers only what is drawn**: motion,
  submenu delay, backdrop, title bar and menu bar wait for L2 to L7.
- **The menu stays inside mdplay's window**: taller scrolls, wider is elided at 420 px. **Radio
  items show a check.** **The order dropdown and the main menu stay open on focus loss.**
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

1. **The owner looks at L1 with D-026's shadows and D-027's rows and menus** (the testbed, `tests/shots.ps1`), then pushes
   shared `wk/menulook`; the pin moves to its tip and the local `[patch]` goes. Merging it into
   `feat/anim` is the owner's.
2. **The look, L2 to L7** (`docs/PLAN.md`): the menu bar next.
3. The rest of Phase 3: inline search, drag and drop, playlist tabs.
4. Last: the Wine check of everything (D-019), with a window manager.

The look was chosen (D-024) in the HTML prototype `mockup/html`; the Rust `mockup/` runs mdplay's
real modules on a fake shim (classic look). Elsewhere: a native meter
(`foobar_plugin\NATIVE_METER_SCOPE.md`) and `docs/PANELS.md`. The first release is the owner
renaming `## Unreleased` in `CHANGELOG.md`.
