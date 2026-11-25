# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-25 on `main`, with the look's
first two steps (L1, D-024 to D-027; L2, the menu bar, D-028) and shared `wk/menulook` pinned.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phase 1, the releases
machinery, Phase 2's layout tree and saved layout, Phase 3's playlist view (columns, album groups,
right-click menu, album art), Layout Editing Mode, the look as a setting (L1) and the menu bar
(L2). GitHub's `main` ends at the faint name chips (266863f); L1 and L2 go up once L2's review
passes, under the owner's roadmap goal. `ui-rs` and `mockup/` pin shared a335d1b, the pushed
tip of `wk/menulook` (`appearance`, joined menus, soft shadows, the form's style, a menu's text size
and lead column; roadmap L11, L12; not merged into `feat/anim`). No local `[patch]` is in use.
The pushed history was scrubbed of personal data; an older local clone must not be pushed.

## What is built

**Phases 1 and 2** (D-011, D-014, D-015). `foo_ui_mdplay.dll` (x64, static CRT) registers a
`user_interface_v2`; one Win32 window painted into a software bitmap, blitted with
`SetDIBitsToDevice`; toolbar, seekbar, status bar, title, placement, DPI-aware, a 200 ms timer only
while a visible window plays; every call crosses the C ABI in `mdplay_abi.h`. The layout tree
(`layout.rs`, pure, a `parse` that never panics) is saved in its own `cfg_string`.

**Phase 3, the playlist view** (D-016 to D-018, D-020, D-021). Virtualised, with the stock five
columns (one `mdp_host_pl_format_row` per visible row) and album headers (groups on a below-normal
worker above 2000 items, `MDP_EV_GROUPS`); foobar2000's own right-click menu drawn by `ctxmenu.rs`
as an in-window cascade; album art in a 100 px column (fetched on a below-normal task, decoded by
`mdp_ui_art_decode`, cached 4 MiB, at most 8 requests a load). Events re-read; nothing polls.

**Layout Editing Mode** (D-022, D-023). A banner (Undo, Redo, Reset..., Done), frames and name
chips; a right-click layout menu (replace, split, tab, cut and paste, remove); chips and tabs
dragged onto a side or a tab. Pure edits (`layout/edit.rs`, `layout/dock.rs`), undo up to 64 texts
or 1 MiB a side. No timer, no host calls of its own.

**The look, L1** (D-024 to D-027; `docs/DESIGN.md` "The look"). `look.rs`, its own `cfg_string`;
☰ > Look... opens the shared `settings::Form`, each change applied and saved at once. Four themes
(the title bar through DWM), accents from the theme, Windows, the playing cover or a hex; corners,
shadows computed as the prototype's box-shadows, joined menus, menu rows, row and scrollbar
styles; the default is the owner's. The dialog has every input while open.

**The menu bar, L2** (D-028; `docs/DESIGN.md` "The menu bar"). foobar2000's own main menu
(`mainmenu_manager_v2`, the shim's `mm_*`, kept in the right-click menu's one slot), its titles in
`menubar.rs`, its menus the `ctxmenu` cascade hung flush under the title. Hidden until Alt (the
default), its own row, or in the toolbar (Look..., Menu bar). Alt, F10, Alt+letter and the arrows
as in Windows (`AltKeys`, pure); Shift shows foobar2000's hidden items. Titles are measured at the
first paint, not in `ui_init`.

**Not built yet:** a column title bar, resizing, sorting and editor, a left click on a header
selecting its album, collapsing, a setting for the art column, the command palette, elements
in the other slots, playlist tabs, inline search and drag and drop.

**Tests: 454** unit tests (beside each module), the shot runner (65 states) and the shim's
`pure_test`. Every fix has a test that fails with it reverted.

## Releases

Never run (D-013): `CHANGELOG.md`'s `## Unreleased` covers everything through L2, and nothing
is released until the owner names a version. `release.yml` and its recovery: `docs/CI.md`.

## What was verified, and what was not

Verified on Windows for L2 (2026-11-25): fmt and clippy clean; 454 tests (the mockup's 208);
`test-shim.ps1`; 65 shots, the seven `menubar-*` looked at; the DLL 3734 KB (3692 before).
An Opus review against the prototype found twelve faults (Alt with Ctrl, F10's release, a taken
chord's beep, a right press under a hidden bar's menu, the playlist not re-read when the row
comes or goes, the toolbar's 14 px, flush menus and others), all fixed, each test failing with
its fix reverted; a re-review found one more (Alt's release eaten), fixed. On the testbed: foobar2000's real six menus with their shortcuts and
submenus; Alt, Enter, Right, Escape, Alt+P, F10 down and up, and Play run from Playback, all as
posted messages.

L1 (D-024 to D-027): 416 tests then, 58 shots, `look-dialog`, `order-open` and the covers
compared with the prototype in headless Edge; reviews' faults fixed; shared `wk/menulook`'s nine
CI commands pass. Earlier slices (2a to 2c, Layout Editing Mode, L1) were seen on the testbed:
real items and menus, the worker at 20 000 items, covers, a dragged pane surviving a restart,
Light and the DWM title bar. The testbed profile keeps the Light look.

Not verified:

- **The look in foobar2000, beyond Dark and Light**: Warm, Cool, the cover and custom accents and
  the system accent on `WM_SETTINGCHANGE` were seen in shots and unit tests only. D-026's shadows
  were shown on the testbed for the owner to look at; nothing there was checked by a script.
  The joined ☰ menu at 125% and 150%: shared's tests only (a9b9890), no shot.
- **Embedded art, and any type but JPEG and PNG** (only folder `cover.jpg` files were used). **A
  real 150% monitor** (shots and unit tests only). **A cover over the 4096 limit on the testbed.**
- **Hover, dwell and keys in foobar2000's loop** (the playlist menu's, the layout mode's, the Look
  dialog's): unit-tested only; posted moves hold no hover. Access keys on a Turkish layout: not tried.
- **The menu bar with real keys**: posted messages only. AltGr, Alt+Tab, a foobar2000 Alt
  shortcut's swallowed character, the bar in the toolbar and on its own row in foobar2000 are
  unit-tested, not seen there. A main-menu command's run path (`ctx_run`) has no `pure_test`.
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
| Startup time | under 50 ms | shim's `ui_init` (first paint not included). L2: 7.93–10.95 ms warm (28–37 ms before the titles' measure moved to the first paint, which loads the font as before L2). 2a, cold: empty 5.6–6.3 ms; 2000 items 10.5–16.2 ms; 20 000 items 10.1–17.1 ms (groups on the worker). 2b, empty: 4.28 ms. 2c, 24 items with covers: 6.06–10.78 ms warm, 44.24 ms on the first start after installing the DLL (cold page cache); requests are only queued in `init`, nothing decodes on the main thread. L1: 7.54–9.28 ms |
| Private memory added | under 15 MiB | not measured against Default UI. mdplay's testbed at 20 000 items (2a): 12.9 MiB stopped, 21.5 MiB playing. 2c, 24 items: 12.5 MiB without covers, 12.7–13.2 MiB with them cached; a 3000x3000 decode peaks 26 MiB above that for its 60 ms (10 ms samples). L1: 12.8 MiB stopped, 21.3 playing (the DLL 3647 KB, 3256 before). L2: 12.8 stopped, 20.9 playing |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | warm paint into the bitmap: `menubar-*` 1.09–1.39 ms, `menubar-150` 3.30; `look-dialog` 2.57 ms, `-150` 5.75 (14.2 before shared f6e10ea), `-150-max` (largest corners, shadow 100%) 5.64, `menu-open-150-max` 2.59, the other `look-*` 1.02 to 2.08, `order-open` 1.20, `menu-open` 1.14; `layout-edit-150` 2.42; `playlist-art-150` 2.46; `playlist-menu-150` 2.92; a 500-row menu level 2.40; older states under 2.4 ms |
| Art jobs | off the main thread | fetch 0.9–1.2 ms; decode and fit of a cover 1.6–2.5 ms, of a 3000x3000 one 60 ms; no art 0.5 ms |
| CPU at idle | nothing while stopped, paused or minimized | 2a, `measure.ps1`, 45 s per state, 20 000 items: stopped 0.03%, paused 0.07%, minimized 0.00%, playing 0.90%. 2c: stopped with covers cached, 0 ms over 45 s. L1: stopped 0 ms (0.00%), paused 0.07%, stopped and minimized 0.03%, playing 0.80%, playing minimized 0.38%. L2 (two runs): stopped 78 then 16 ms over 45 s (0.17%, 0.03%), paused 0.07% and 0.03%, minimized 0.03% and 0.00%, playing 1.0–1.3%, playing minimized 0.45–0.49% |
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
  submenu delay, backdrop and title bar wait for L3 to L7.
- **The menu stays inside mdplay's window**: taller scrolls, wider is elided at 420 px. **Radio
  items show a check.** **The order dropdown and the main menu stay open on focus loss.**
- **The release has never run**; its tag is pushed before `gh release create` (`docs/CI.md`).
- **A change between the first load and `on_init` that keeps the item count** is not seen by the
  groups until the next change; **a build whose completion could not be posted** stays pending
  (D-018). **Page Up/Down move a page of items**, not of rows.
- **Tabs are mouse-only**; **the layout is not a file** (D-015); **small windows compress the
  layout**.
- **Phase 1 gaps**: no tooltips; `show_now_playing` does nothing; `hide` minimizes;
  the playing row is not scrolled into view. `docs/PLAN.md` ticks "CI" though no workflow has run.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install. **Core dialogs** are real windows;
  automated runs avoid them.

## Next

1. **The owner looks at L1 and L2** (L1 was installed in the owner's foobar2000 at the owner's
   word; L2 was not). Merging shared `wk/menulook` into `feat/anim` is the owner's.
2. **The look, L3 to L7** (`docs/PLAN.md`): toolbar choices next (one Play/Pause or separate
   buttons; the seek bar's row).
3. The rest of Phase 3: inline search, drag and drop, playlist tabs.
4. Last: the Wine check of everything (D-019), with a window manager.

The look was chosen (D-024) in the HTML prototype `mockup/html`; the Rust `mockup/` runs mdplay's
real modules on a fake shim. Elsewhere: `foobar_plugin\NATIVE_METER_SCOPE.md`, `docs/PANELS.md`.
The first release is the owner renaming `## Unreleased` in `CHANGELOG.md`.
