# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-25 on `main`, through
D-036 (drag and drop), with shared `wk/menulook` pinned.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phase 1, the releases
machinery, Phase 2's layout tree and saved layout, Phase 3's playlist view (columns, album groups,
right-click menu, album art), Layout Editing Mode, the look's steps L1 to L7 (D-024 to D-034),
type-to-find (D-035) and drag and drop (D-036), each pushed under the owner's roadmap goal once
an Opus review passed it. `ui-rs` and `mockup/` pin shared
`wk/menulook`'s pushed tip (`appearance`, joined menus, soft shadows, the form's style, a
menu's text size and lead column, menu entrances, `round_off` and `outline`; roadmap L11, L12;
not merged into `feat/anim`). No local `[patch]` is in use.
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

**L2 to L4** (D-028, D-029, D-031; `docs/DESIGN.md`). The menu bar: foobar2000's main menu as
the `ctxmenu` cascade under its titles, hidden until Alt (the default), its own row or in the
toolbar, Alt, F10 and the arrows as in Windows. The toolbar's choices: one Play/Pause or two, the
seek bar's row, a narrow toolbar dropping parts. Motion: the shared animator asked by each paint,
a frame timer only while something moves; speed, menu entrance and submenu delay in Look....

**Cards, L5** (D-032). Look..., Depth: each pane a rounded, bordered, shadowed card 6 px apart.
**The title bar, L6** (D-033). Drawn by mdplay by default (`.tb`: mark, muted title, 46 px
buttons, close red), the row `HTCAPTION`, maximize `HTMAXBUTTON` (snap layouts); or Windows' own.
**The backdrop, L7** (D-034). Acrylic by default (or Mica, or Off) through the bars, the status
bar and the art pane (or the bars only), by shared `frost`; opaque menus, dialog and playlist.
**Type-to-find** (D-035): letters typed into the playlist move to the next artist/album or
title that starts with them; no timer; a key foobar2000's shortcuts used is not searched.
**Drag and drop** (D-036): the selection dragged within the playlist (an accent line, edge
scrolling, Escape) and files or folders from Explorer (`WM_DROPFILES`), each one undo step.

**Not built yet:** a column title bar, resizing, sorting and editor, a left click on a header
selecting its album, collapsing, a setting for the art column, the command palette, elements
in the other slots, playlist tabs, rows dragged out of mdplay or between playlists.

**Tests: 594** unit tests (beside each module), the shot runner (98 states) and the shim's
`pure_test`. Every fix has a test that fails with it reverted.

## Releases

Never run (D-013): `## Unreleased` covers L1 to L7, type-to-find and drag and drop (`docs/CI.md`).

## What was verified, and what was not

Verified on Windows for drag and drop (2026-11-25): fmt and clippy clean; 594 tests and
`pure_test` (each fix reverted fails its test, the review's fixes too); 98 shots, `playlist-drag`
looked at; in the testbed (24 tracks, posted messages) tracks dragged down and up landed where
the marker showed, a drag held at the bottom edge (or over the pane below) scrolled, Escape and
a release outside the window left the order alone (the final DLL, after both reviews' fixes). Type-to-find: posted `WM_CHAR`s moved the focus
as designed; 20 000 items timed; its fold, miss memo and the bar's keys are unit-tested only.
Earlier: L7's bars composited under Acrylic; L6's hit tests; Cards; menus, Alt, F10 (posted).
**A rule 7 breach (L6):** a posted maximize put the testbed on the owner's monitor; never again.

Not verified:
- **The look in foobar2000 beyond Dark and Light** (other schemes and accents), D-026's shadows
  by script, the joined ☰ menu at 125% and 150%: shots, unit tests and shared's tests only.
- **Embedded art, other types than JPEG and PNG, a real 150% monitor, a cover over 4096.**
- **Hover, dwell and keys in foobar2000's loop** (the playlist menu's, the layout mode's, the Look
  dialog's): unit-tested only; posted moves hold no hover. Access keys on a Turkish layout: not tried.
- **The menu bar with real keys** (AltGr, Alt+Tab, a swallowed Alt character) and in the toolbar
  or its own row in foobar2000: unit-tested only. `ctx_run` for a main menu has no `pure_test`.
- **Shift and Ctrl with the list keys on Windows** (Wine only). **Regroup after a removal; a
  playlist switch during a worker build or art job; a long multibyte tag** (`pure_test` only).
- **Wine**: one run of slice 2a (D-019), the full check last. **CI**: no run (Actions budget).
- **L3's choices and motion in foobar2000** beyond the default toggle and the order menu: the
  strip, hover fades, the tab slide and glides in tests and shots only; frame pacing not watched.
- **The backdrop by eye**: an off-screen window shows no desktop behind it; the look over a real
  desktop, Mica, Light, Cards, cover art in the art pane, a real focus change, the focus read at
  creation (an off-screen start is never active) and Windows' own title bar beside it: not seen.
- **Real keys and a real pointer** for type-to-find and row drags (posted messages only): a key
  bound to a shortcut, dead keys, an IME, AltGr; a multiple selection dragged, and its undo.
- **Files dropped from Explorer**: a built `HDROP` through the window procedure on the fake host
  only; `mdp_host_pl_add_paths` never ran (a drop cannot be posted across processes), nor a locked
  playlist (either call) or a playlist removed during the read.
- **The title bar by hand**: the snap flyout (a real pointer), drag, double click, snap, the system
  menu, hover, an auto-hide taskbar; a maximized top only through unit tests.
- **Memory added over Default UI**, **`override_statusbar_text`**, **placement restore**: unchecked.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | shim's `ui_init` (first paint not included). L2: 7.93–10.95 ms warm (28–37 ms before the titles' measure moved to the first paint, which loads the font as before L2). 2a, cold: empty 5.6–6.3 ms; 2000 items 10.5–16.2 ms; 20 000 items 10.1–17.1 ms (groups on the worker). 2b, empty: 4.28 ms. 2c, 24 items with covers: 6.06–10.78 ms warm, 44.24 ms on the first start after installing the DLL (cold page cache); requests are only queued in `init`, nothing decodes on the main thread. L1: 7.54–9.28 ms. L3: 7.77–8.84 ms. L6: 6.66–7.94 ms (three warm starts). L7: 6.74–7.38 ms (four). Type-to-find: 7.67–8.96 ms (four; it adds nothing at start). Drag and drop: 7.20–8.28 ms (three; `DragAcceptFiles` is its one call at start). L4 not timed: it adds an animator and a clock read, no host call |
| Private memory added | under 15 MiB | not measured against Default UI. mdplay's testbed at 20 000 items (2a): 12.9 MiB stopped, 21.5 MiB playing. 2c, 24 items: 12.5 MiB without covers, 12.7–13.2 MiB with them cached; a 3000x3000 decode peaks 26 MiB above that for its 60 ms (10 ms samples). L1: 12.8 MiB stopped, 21.3 playing (the DLL 3647 KB, 3256 before). L2: 12.8 stopped, 20.9 playing. L4: 12.8 stopped, 20.9 playing (the DLL 3801 KB). L5 with Cards: 13.0 stopped, 21.3 playing. L6: 12.9 stopped, 21.4 playing (the DLL 3828 KB). L7 (Acrylic asked for, unfocused): 13.0 stopped, 21.0 playing (the DLL 3846 KB); while frosted a buffer of the largest frosted area is kept (about 0.6 MB at 1100x700, 2.5 MB with Cards). Type-to-find: 13.2 stopped, 21.2 playing (the DLL 3852 KB). Drag and drop: 13.2 stopped, 21.2 playing (the DLL 3876 KB) |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | warm paint into the bitmap: `playlist-drag` 1.04 ms, `playlist-find` 1.11 ms; a search on a key: 0.1 ms found near, 17.7–23.8 ms over 20 000 items with no match; `backdrop-*` 1.10–1.81 ms, `-150` 2.49, plus 0.28 ms keying at the blit; `caption-*` 1.41–1.95 ms, `caption-150` 2.37; `depth-cards` 1.52 ms, `-150` 3.32, `layout-edit-cards` 1.87; `motion-*` mid-motion 0.87–1.60 ms, `motion-tab` (a pane rising) 2.61; `tools-*` 0.77–1.21 ms, `tools-np-150` 2.42; `menubar-*` 1.09–1.39 ms, `menubar-150` 3.30; `look-dialog` 2.57 ms, `-150` 5.75 (14.2 before shared f6e10ea), `-150-max` (largest corners, shadow 100%) 5.64, `menu-open-150-max` 2.59, the other `look-*` 1.02 to 2.08, `order-open` 1.20, `menu-open` 1.14; `layout-edit-150` 2.42; `playlist-art-150` 2.46; `playlist-menu-150` 2.92; a 500-row menu level 2.40; older states under 2.4 ms |
| Art jobs | off the main thread | fetch 0.9–1.2 ms; decode and fit of a cover 1.6–2.5 ms, of a 3000x3000 one 60 ms; no art 0.5 ms |
| CPU at idle | nothing while stopped, paused or minimized | 2a, `measure.ps1`, 45 s per state, 20 000 items: stopped 0.03%, paused 0.07%, minimized 0.00%, playing 0.90%. 2c: stopped with covers cached, 0 ms over 45 s. L1: stopped 0 ms (0.00%), paused 0.07%, stopped and minimized 0.03%, playing 0.80%, playing minimized 0.38%. L2 (two runs): stopped 78 then 16 ms over 45 s (0.17%, 0.03%), paused 0.07% and 0.03%, minimized 0.03% and 0.00%, playing 1.0–1.3%, playing minimized 0.45–0.49%. L4 (final build): stopped 31 ms over 45 s (0.07%), paused 62 ms (0.14%), stopped minimized 16 ms (0.03%), playing 1.32%, playing minimized 0.42%; an earlier L4 build gave stopped and paused 0 ms. L6 (30 s per state): stopped 0 ms, paused 16 ms (0.05%), stopped minimized 0, playing 1.72%, playing minimized 0.21%. L7 (30 s, final build, unfocused): stopped 16 ms (0.05%), paused 47 ms (0.16%), stopped minimized 0, playing 1.46%, playing minimized 0.31%; two earlier builds: stopped and paused 0 to 31 ms. Type-to-find (30 s): stopped 16 ms, paused 47 ms, stopped minimized 16 ms, playing 1.93%, playing minimized 0.31% (it adds no per-frame work; the playing figure varies run to run). Drag and drop (30 s, two builds): stopped 0 and 16 ms, paused 0 and 16, stopped minimized 0 and 16, playing 1.25% and 1.61%, playing minimized 0.36% and 0.52% (nothing runs without a drag) |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read, one bounded parse, one group pass (up to 2000 items) or a handle snapshot, and at most 8 queued art requests. Layout Editing Mode adds nothing here and was not measured for startup, memory or idle CPU: it starts off with an empty history, has no timer, and its history (at most 1 MiB a side) is freed on leaving |

## Known problems and open items

- **While editing, a faint chip's name overlaps the pane's text** (D-023); its hover is stale after
  an undo or resize. **Elements other than the playlist are placeholders.**
- **The art column has no setting** (hide, size), and **a cover changed on disk shows after a
  restart** (D-021). Covers smaller than 88 px are drawn at their own size, not enlarged.
- **The cover accent needs the art column** (a flat view, a narrow window or a hidden playlist
  keeps the last; D-025). **The system accent's registry read**: a bad value gives the theme's.
- **The Look dialog has no caret blink** (no timer). **Motion left for later** (D-031): menu
  rows' hover fade, the bar row growing, the old pane fading, the scrollbar, the dialog's entrance.
- **The menu stays inside mdplay's window**: taller scrolls, wider is elided at 420 px. **Radio
  items show a check.** **The order dropdown and the main menu stay open on focus loss.**
- **PrintWindow captures of the testbed lag**: white just after a start or resize, stale for a
  frame or two after posted input; the window itself was not watched.
- **No marker while files are dragged over** the playlist (`WM_DROPFILES` says nothing before
  the drop; D-036). **Rows cannot be dragged out** of mdplay.
- **A change between the first load and `on_init` that keeps the item count** is not seen by the
  groups until the next change; **a build whose completion could not be posted** stays pending
  (D-018). **Page Up/Down move a page of items**, not of rows.
- **Tabs are mouse-only**; **the layout is not a file** (D-015). **Phase 1 gaps**: no tooltips; `show_now_playing` does nothing; `hide` minimizes;
  the playing row is not scrolled into view. `docs/PLAN.md` ticks "CI" though no workflow has run.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install. **Core dialogs** are real windows.

## Next

1. **The owner looks at L1 to L7, type-to-find and drag and drop** (only L1 was installed in the
   owner's foobar2000, at the owner's word). Merging shared `wk/menulook` is the owner's.
2. Phase 3's playlist tabs and manager, with dragging between playlists; last, Wine (D-019).

The look's prototype is `mockup/html`; `mockup/` runs mdplay's modules on a fake shim. Elsewhere:
`foobar_plugin\NATIVE_METER_SCOPE.md`, `docs/PANELS.md`.
