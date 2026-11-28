# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Updated 2026-11-28: `main` includes D-057 (Phase 6 hosting),
D-074/D-075 (status bar) and D-058 to D-060 (column header, sorting, grouping presets);
`mdplay-layouts` adds D-070 to D-072 (saved layouts, a layout file, hidden panes, locked dividers);
`mdplay-menus` adds D-062 to D-066 (menus, tooltips, tabs by keyboard) merged with all of it.
Shared `main` 01d2213 is pinned.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phases 1 to 3 (the playlist
view), the releases machinery, Layout Editing Mode, the look's steps L1 to L7 (D-024 to D-034) and
D-035 to D-051 (below), each committed once an Opus review passed it, then pushed (the goal).
The Shift ranges (aa08da4, 660a48c; D-052) and PR #4's pin to 48eedb8
are merged; D-053 sits on both. `ui-rs` and `mockup/` pin shared `main` at 01d2213 (D-053). No local `[patch]`;
CI does not build `mockup/`: check it by hand. `main` includes D-055 and D-056 as well as D-057.
D-058 to D-060 are on `mdplay-playlist`, merged with that `main`. `mdplay-layouts` adds D-070 to D-072 (511fdb9, a242f06, e56a675, fd290aa). D-062 to D-066 on `mdplay-menus`.

## What is built

**Phases 1 and 2** (D-011, D-014, D-015). `foo_ui_mdplay.dll` (x64, static CRT) registers a
`user_interface_v3` (D-057): one Win32 window painted into a software bitmap and blitted with
`SetDIBitsToDevice`; toolbar, seekbar, status bar, title, placement, DPI; a 200 ms timer only while
a visible window plays; every call crosses the C ABI in `mdplay_abi.h`; the layout tree
(`layout.rs`, pure) in its own `cfg_string`.

**Phase 3, the playlist view** (D-016 to D-018, D-020, D-021). Virtualised, the stock five columns
(one `mdp_host_pl_format_row` per visible row) and album headers (a below-normal worker above 2000
items, `MDP_EV_GROUPS`); foobar2000's right-click menu drawn by `ctxmenu.rs` as an in-window
cascade; album art in a 100 px column (a below-normal job, `mdp_ui_art_decode`, 4 MiB cached, at
most 8 requests a load). Events re-read; nothing polls.

**Layout Editing Mode** (D-022, D-055). A banner, frames, solid name chips in a 32 px band over
each plain pane (the playlist's tabs beside, the active one kept whole), the hover found again when
the panes move or a menu closes; a layout menu; drags onto a side or a tab; undo (64 texts, 1 MiB).

**The look, L1** (D-024 to D-027). `look.rs`, its own `cfg_string`; ☰ > Look... opens the shared
`settings::Form`: four themes (the title bar through DWM),
accents from the theme, Windows, the playing cover or a hex; corners, shadows, joined menus, rows.

**L2 to L4** (D-028, D-029, D-031). The menu bar: foobar2000's main menu as the `ctxmenu` cascade
under its titles, hidden until Alt (the default), its own row or in the toolbar; Alt, F10 and the
arrows as in Windows. The toolbar: one Play/Pause or two, the seek bar's row, a narrow toolbar
dropping parts. Motion: the shared animator asked by each paint, frames only while it moves.

**Cards, L5** (D-032): each pane a rounded, shadowed card. **The title bar, L6** (D-033): drawn by
mdplay (`HTCAPTION`, `HTMAXBUTTON` for snap layouts), or Windows' own. **The backdrop, L7** (D-034):
Acrylic, Mica or Off through the bars, the status bar and the art pane, by shared `frost`; opaque
menus and dialog; **the whole window** (D-044) lets through 35%, the playlist 0%.
**Type-to-find** (D-035) jumps to the next artist/album or title typed; **drag and drop** (D-036)
moves the selection and adds files from Explorer; **playlist tabs** (D-037) are a strip with two
playlists or more plus the `playlists` element; **the palette** (D-038) runs any main menu command;
**hosted elements** (D-039) put any Default UI element in a slot, a child window in its pane;
**the spectrum** (D-040) draws the prototype's bars from foobar2000's visualisation stream; **the
look file** (D-042) saves and opens the look; frames come at the display's rate (D-043); toolbar
items (D-045), Look...'s numbers (D-047) and its accent (D-048) by hand; **Phase 7** (D-046)
measured to 100 000 items.

**Page keys and the playing row** (D-050): a page of view rows; a new track's row followed when
the old one was in sight or "cursor follows playback" is on. **A file drag's marker** (D-051).
**Shared text fields** (D-053, D-056): click runs survive capture release and edge scroll
keeps its frame with playback; edit menus, I-beams and focus-only system caret blink. **The
Look picker** reopens on the square; an outside press saves a changed draft even from incomplete hex (D-075).
**Phase 6, Spotify** (D-057): foo_librespot's own Spotify element, hosted as any other, unchanged;
under Mica or Acrylic every hosted element's window is a layered child at full opacity (they showed
the backdrop through before); foobar2000's `ui_config_manager` is answered by mdplay
(`user_interface_v3`), so elements' controls and dark mode follow mdplay's scheme; an element with
the keyboard gets it back on activation.
**Saved layouts, a layout file, panes** (D-070 to D-072): the banner's Layouts button switches
(one undo step), saves, renames, deletes, exports and imports (common item dialog) layouts kept in
their own `cfg_string`; ☰ > Panes hides a pane (layout text version 2) and locks the dividers.
**Status bar** (D-074): event-driven track text, playlist or selection total and indicators;
Look saves segments and script. Small scopes do not wait on large sums; failed sums are retryable.
**The column header** (D-058): names over their cells; a click sorts through foobar2000 (`mdp_host_pl_sort`, one undo step, a second click descending, an arrow until the items change; a locked playlist refused by a status bar note that holds the bar until the next press). **Grouping presets** (D-059) from the header's menu and the layout menu, in their own `cfg_string`. **Blank keys** (D-060): streams and untagged runs get no header, no pads; no `?` in Track no.

**Menus** (D-062, D-063): toolbar menus close on deactivation; radio items have a dot. **Tips**
(D-064): buttons, ☰, a cut tab, row, header name, cell or status text, one one-shot timer only
while one waits. **Tabs by keyboard** (D-065): Tab, arrows, Ctrl+Tab, a ring after a key.
**Not built yet:** column widths and order on the header, a column editor (D-058), a header click
selecting its album, collapsing, an art column setting, rows dragged out, a tray icon.
**Tests: 1063**, the shot runner (208 states), the shim's `pure_test`. **Releases**: never run (D-013).

## What was verified, and what was not

D-062 to D-066 merged with D-055 to D-075: fmt, clippy, 1063 tests (each fix probed by reverting
it), 208 shots, `build.ps1`, `test-shim.ps1`, `mockup/`, Tab in the testbed with 3 playlists.
D-058 to D-060 (merged with D-057/D-074/D-075): fmt, clippy, the tests and `pure_test` (each new behaviour probed by reverting its fix before the merge), 190 shots, `build.ps1`, `check_dll.ps1`, `mockup/`. Testbed before the merge (posted, off-screen): the header, Title sorted both ways, Album and Directory from the header's menu, kept across a restart, made-up `http://127.0.0.1:9/` streams (never played) headerless; `//` unquoted cut in a script, quoted not; an identity reorder answers true.
**Not verified (D-058 to D-060):** a locked playlist or refused reorder in foobar2000, dated tags, the menus' hover, the layout menu's Group by in foobar2000, 150% there, the quoted Title column by eye; no testbed run after the merge.
Combined D-057/D-074/D-075: fmt, release Clippy, 951 UI and 238 mockup tests, all 26 shim check groups, DLL and imports; all 176 shots byte-identical to the status branch before the merge. No live testbed rerun or new startup, memory or idle samples.
Merged D-055/D-056: fmt, clippy, 935 UI and 236 mockup tests, hover reversion probes, both builds and shim. Shots: 145 unchanged, 10 edit views changed, five added; warm edit paint 1.10/1.04 ms, at 150% 2.46/2.20 ms.
Merged testbed: edit strip and posted Look open/close; 0 ms stopped CPU in 15 s, 13.3 MiB private, one `ui_init` 34.15 ms. The testbed process bound UDP 1900 and 55950 (`foo_out_upnp`, now left out of the testbed); no TCP listener seen.
D-057 before merge: 914 tests and `pure_test` (`opaque_decide`, `cfg_listeners`, `theme_cycle`), each fix probed by reverting it, 155 shots, both builds; in the testbed (foo_librespot 0.3.1 with its bridge, no account, `APPDATA` redirected) the Phase 6 checks, a `PrintWindow` survey of five elements under Off, Mica, Acrylic and the whole window, Spotify and the Console in Dark and Light before and after, private bytes with the backdrop on and off (no change). Not: by eye on a desktop, a real Alt+Tab or click activation, a resize by hand, core dialogs, foo_librespot 0.4.0, Wine.
D-070 to D-072: 947 tests before merge (fixes probed), `vs-dui.ps1` (below); merged, the name field wired as D-056's (5 tests probed, shot `layouts-name-menu`): 985 tests, 169 shots, `build.ps1`, `mockup/` 254; merged with D-074/D-075 and D-058 to D-060: 1021 tests, 199 shots, `build.ps1`, `test-shim.ps1`, `mockup/`. Not run in foobar2000 (dialog, export, import, presets, Panes, the field's menu and blink).
D-074/D-075 before merge: 945 tests and reversion probes, 176 shots, DLL and shim checked. Posted selection, Stop after current, custom status text and picker save checked, including restart. At 20,000 items, pre-/post-review: window 26–50/30–48 ms, stopped private 15.5/15.5 MiB, stopped/playing/paused CPU 0/141/16 vs 0/78/0 ms per 20 s, snapshot 0.30/0.59 ms main, sum 0.80/1.37 ms worker.

Not verified:
- **The look beyond Dark and Light** (other schemes and accents), D-026's shadows by script, the
  joined ☰ menu at 125% and 150%, embedded art, types other than JPEG and PNG, a real 150%
  monitor, a cover over 4096, motion by eye, real audio, a 60 Hz display, Wine: shots and tests only.
- **Hover, dwell, tooltips and real keys in foobar2000's loop** (AltGr, Alt+Tab, dead keys, an IME,
  a rename): unit-tested; posted moves hold no hover. No `pure_test` for `ctx_run`; a Turkish layout,
  **Ctrl+Shift+P and Ctrl+Tab in foobar2000** (posted modifiers unseen): untried.
- **Shift and Ctrl with the list keys on Windows** (Wine only); **a regroup during a worker build
  or art job**: `pure_test` only; **Wine**: slice 2a once (D-019); **CI**: no run; **the backdrop by
  eye**: an off-screen window shows no desktop.
- **The playlists manager in foobar2000**, a locked playlist, a real drag and its undo, **files and
  drags from Explorer**, the page keys, the follow and `show_now_playing` by hand (D-050, D-051);
  **`MDP_EV_TRACK_INFO`** (no `pure_test` reaches `play_callback`); Shift ranges: tests only.
- **Hosted elements**: a press in one, activation, Cards' insets: tests and shots. **The title bar by hand** (snap flyout, drag, system menu, hover, auto-hide taskbar),
  **`override_statusbar_text`**, **placement restore**, **the look file's dialogs**: unchecked.

## Budgets (`docs/PLAN.md`)
| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | shim's `ui_init`; the first paint is not in it and was not timed before D-046. D-046 at 100 000 items (probe build): the first paint 21–30 ms, nearly all the first text's font lookup, so `ui_init` plus it was 46–58 ms; with the lookup on a worker the first paint is 5.8–9.1 ms and the two 32–44 ms (entry to first blit 64–94 ms, 31–50 ms between them not attributed); the released build's `ui_init` 26.1–29.1 ms warm (29.26 with the join), 48.2 on the first start after installing it, over 50 with the first paint (a cold page cache). D-046, against Default UI (hidden desktop, two runs: two starts at 40 000, three at 100 000): 40 000 items `ui_init` 16.5–20.7 ms, the window up 33–71 ms against 74–182; 100 000 items 23.8–42.7 ms, about 11 ms of it the first `pl_count` in a probe build, probably foobar2000 loading the playlist (not confirmed), the window 28–132 ms against 77–147; groups on the worker 35–58 ms. Before, 2 items: the window up 38–46 ms after start with mdplay, 67–89 ms with Default UI. D-043: 9.61–17.53 ms (nothing at start but a clock thread waiting). Look file: 8.60–9.48 ms (three; nothing at start). Spectrum: 8.14 and 9.85 ms (two starts; nothing at start). L2: 7.93–10.95 ms warm (28–37 ms before the titles' measure moved to the first paint, which loads the font as before L2). 2a, cold: empty 5.6–6.3 ms; 2000 items 10.5–16.2 ms; 20 000 items 10.1–17.1 ms (groups on the worker). 2b, empty: 4.28 ms. 2c, 24 items with covers: 6.06–10.78 ms warm, 44.24 ms on the first start after installing the DLL (cold page cache); requests are only queued in `init`, nothing decodes on the main thread. L1: 7.54–9.28 ms. L3: 7.77–8.84 ms. L6: 6.66–7.94 ms (three warm starts). L7: 6.74–7.38 ms (four). Type-to-find: 7.67–8.96 ms (four; it adds nothing at start). Drag and drop: 7.20–8.28 ms (three; `DragAcceptFiles` is its one call at start). Playlist tabs: 7.27–9.41 ms (three, before the review's fixes; one read of the playlists at start). Palette: 7.16–10.83 ms (three; nothing at start); opening it builds 75 rows in 0.78–4.41 ms. Hosted elements: 7.57 and 8.55 ms (two starts) with a Console in the layout (the catalogue read and the instance made at the first paint, not in `init`). L4 not timed: it adds an animator and a clock read, no host call D-050/D-051 at fd043d7 (testbed-p7, `vs-dui.ps1 -Items 20000 -Seconds 20 -Starts 3 -Runs 2`, two runs of three warm starts): `ui_init` 19.87/18.48/20.43 and 20.24/17.20/16.48 ms, 1.2–5.6 above D-049's 14.8/15.3 and within run-to-run noise, D-051's `OleInitialize` and `RegisterDragDrop` the only launch-path addition; the window up 26–58 ms against Default UI's 56–688; groups on the worker 32–43 ms (the first, cold, 254); no cold first start captured. D-053 (01d2213, `vs-dui.ps1` at 20 000 items, two runs of three warm starts): `ui_init` 12.15/12.50/12.97 and 13.51/13.09/25.36 ms, the window up 19–42 ms against 46–201. D-058 to D-060 (`vs-dui.ps1 -Items 20000 -Seconds 20 -Starts 3 -Runs 2`, the busy machine of other builds): `ui_init` 14.91/17.07/12.83 and 14.98/13.50/17.91 ms, the window up 26–35 ms against Default UI's 61–126; groups on the worker at start 25.4–39.6 ms (Artist / album). The column sort on the main thread: 18.8–73.8 ms at 20 000 items, 75.7–220 ms at 100 000 (D-058). A change of grouping at 20 000 items (worker, warm): Artist / album 17.6–20.8 ms (one 223 ms outlier), Album 5.1–7.7, Artist 6.5, Directory 30.1–32.1, Date 4.5–5.1 (no dates: one blank group), None no build. The launch path adds one `cfg_string` read (the view text). D-070 to D-072 (`vs-dui.ps1`, 20 000 items, two runs of three warm starts): `ui_init` 14.91/17.07/12.83 and 14.98/13.50/17.91 ms, the window up 26–35 ms against 61–126; one more `cfg_string` read and parse at start. |
| Private memory added | under 15 MiB | against Default UI (hidden desktop, the same testbed with and without mdplay, 2 items): +4.5 MiB stopped (15.0 against 10.5), +4.1 playing (23.3, 19.2), +2.7 paused (21.8, 19.1). D-046 (240 s tracks): 40 000 items +5.0–5.3 MiB stopped (16.3 against 11.0–11.3), +7.0–7.8 playing (22.8, 15.0–15.8); 100 000 items +5.3–5.5 stopped (16.9–17.1, 11.6), +7.8–8.0 playing (23.4–23.7, 15.6–15.7). mdplay's testbed at 20 000 items (2a): 12.9 MiB stopped, 21.5 MiB playing. 2c, 24 items: 12.5 MiB without covers, 12.7–13.2 MiB with them cached; a 3000x3000 decode peaks 26 MiB above that for its 60 ms (10 ms samples). L1: 12.8 MiB stopped, 21.3 playing (the DLL 3647 KB, 3256 before). L2: 12.8 stopped, 20.9 playing. L4: 12.8 stopped, 20.9 playing (the DLL 3801 KB). L5 with Cards: 13.0 stopped, 21.3 playing. L6: 12.9 stopped, 21.4 playing (the DLL 3828 KB). L7 (Acrylic asked for, unfocused): 13.0 stopped, 21.0 playing (the DLL 3846 KB); while frosted a buffer of the largest frosted area is kept (about 0.6 MB at 1100x700, 2.5 MB with Cards). Type-to-find: 13.2 stopped, 21.2 playing (the DLL 3852 KB). Drag and drop: 13.2 stopped, 21.2 playing (the DLL 3876 KB). Playlist tabs: 13.3–13.6 stopped, 21.1–21.2 playing (the DLL 3912 KB). Palette: 13.0 stopped, 20.9 playing (the DLL 3982 KB). Hosted elements, a Console in the layout: 13.5 stopped, 21.3 playing (the Console's own cost included; the DLL 4052 KB). Spectrum shown: 13.5 stopped, 22.9 playing (foobar2000 keeps audio for the stream; the DLL 4076 KB). Look file: 13.4 stopped, 23.4 playing (the DLL 4107 KB). D-045 (20 s runs): 14.9–15.4 stopped, 24.2–25.2 playing, against D-044's 15.0 and 24.4–26.1 in the same testbed the same day (the DLL 4206 KB, 4180 before). D-050/D-051: +5.3/+5.0 MiB stopped, +8.0/+7.7 playing, +7.6/+7.3 paused against Default UI (D-049 +5.3/+7.3/+7.2); mdplay 16.0/15.7, 22.7/22.4, 22.7/22.4 MiB against 10.7, 14.7, 15.1. D-053: +5.2/+4.9 stopped, +7.1/+7.6 playing, +6.9/+7.2 paused (the DLL 4644 KB). D-057, five elements hosted at 1900x1000: 20.5–20.6 MiB with the backdrop on or off alike (the DLL 4678 KB). D-058 to D-060: +5.0/+5.1 MiB stopped (15.5/15.4 against 10.5/10.3), +8.8/+7.7 playing (23.3/22.1 against 14.5/14.4), +8.4/+7.7 paused (the DLL 4702 KB). D-070 to D-072: +5.0/+5.1 MiB stopped, +8.8/+7.7 playing, +8.4/+7.7 paused (the DLL 4737 KB). D-062 to D-066: 12.6 MiB stopped, 21.7 playing, 20.2 paused (no Default UI pair run; the DLL 4700 KB). |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | warm paint into the bitmap (release, LTO): `spectrum` 1.13 ms whole, `-light` 1.07, `-cards` 1.51, `-150` 2.28, `-still` 1.00 (fast build; a frame of the pane alone paints less); `dui-editing` 1.09 ms, `dui-missing` 1.04, `dui-edit-menu` 1.84 (a hosted element draws itself, outside this); `palette` 3.5 ms, `-query` 2.0, `-light` 3.6, **`-150` 7.8–10.2, over budget** (the shared card shadow; 3.9 with a one-line shared fix, not committed, the owner's call); `playlist-tabs*` and `playlists-manager*` 0.98–2.29 ms (the menu the most), `playlist-drag` 1.04 ms, `playlist-find` 1.11 ms; a search on a key: 0.1 ms found near, 17.7–23.8 ms over 20 000 items with no match; `backdrop-*` 1.10–1.81 ms, `-150` 2.49, plus 0.28 ms keying at the blit (0.24 measured again with the copy; the whole window 1.43 ms, with Cards at 150% 3.49, D-044); `caption-*` 1.41–1.95 ms, `caption-150` 2.37; `depth-cards` 1.52 ms, `-150` 3.32, `layout-edit-cards` 1.87; `motion-*` mid-motion 0.87–1.60 ms, `motion-tab` (a pane rising) 2.61; `tools-*` 0.77–1.21 ms, `tools-np-150` 2.42; `menubar-*` 1.09–1.39 ms, `menubar-150` 3.30; `look-dialog` 2.57 ms, `look-drag` 2.58, `look-colour` 4.16, `-light` 3.43, `-150` 7.59, `-keys` 3.34, `-not-a-colour` 2.76, `look-dialog-file` 2.65, `look-file-opened` 1.45 (fast build), `look-dialog-150` 5.75 (14.2 before shared f6e10ea), `look-dialog-150-max` (largest corners, shadow 100%) 5.64, `menu-open-150-max` 2.59, the other `look-*` 1.02 to 2.08, `order-open` 1.20, `menu-open` 1.14; `layout-edit-150` 2.42; `playlist-art-150` 2.46; `playlist-menu-150` 2.92; a 500-row menu level 2.40; older states under 2.4 ms; a step of the seek bar alone 20–30 µs (unit test), 0.035 ms in the testbed. D-050's and D-051's states: `playlist-page-down` 1.01 ms, `playlist-now-playing` 1.11, `playlist-drop-marker*` 0.87–2.20. D-053: `palette-edit-menu` 2.23 ms (no LTO). D-055 (LTO): `layout-edit` 1.60 ms, `-150` 3.49, `-light` 2.88, `-150-light` 3.69, `-strip` 1.61 (1.05 after the fixes, `-strip-end` 1.05), `-drag-cards` 4.21. D-058 to D-060 (no LTO tests build): `playlist-head-light` 1.39 ms, `-head-150` 2.64, `-sorted-*` 0.99–1.00, `-sort-locked` 1.03, `-head-menu` 1.55, `-group-*` 1.04–1.26, `-streams*` 1.01–1.03, `layout-edit-menu-group` 1.91. D-070 to D-072: `layouts-*` 1.01–1.55 ms, `panes-menu` 1.25, `pane-hidden*` 0.99–1.07 (no LTO). D-064/D-065 (LTO): `tip-button` 1.04 ms, `tip-tab` 1.08, `tip-stack-tab` 1.02, `tip-cell` 0.51 (700x500), `focus-ring-playlists` 1.00, `focus-ring-stack` 0.95, `menubar-radio` 1.68, `order-open` 1.19. |
| Art jobs | off the main thread | fetch 0.9–1.2 ms; decode and fit of a cover 1.6–2.5 ms, of a 3000x3000 one 60 ms; no art 0.5 ms |
| CPU at idle | nothing while stopped, paused or minimized | D-046 (20 s, against Default UI): stopped and paused 0–31 ms on both sides at 40 000 and 100 000 items; playing no more than Default UI in each paired run, 16–109 ms against 63–188 (with 2 s tracks the seek bar's steps and a track every 2 s made it 578–672 ms: not a playlist cost). 2a, `measure.ps1`, 45 s per state, 20 000 items: stopped 0.03%, paused 0.07%, minimized 0.00%, playing 0.90%. 2c: stopped with covers cached, 0 ms over 45 s. L1: stopped 0 ms (0.00%), paused 0.07%, stopped and minimized 0.03%, playing 0.80%, playing minimized 0.38%. L2 (two runs): stopped 78 then 16 ms over 45 s (0.17%, 0.03%), paused 0.07% and 0.03%, minimized 0.03% and 0.00%, playing 1.0–1.3%, playing minimized 0.45–0.49%. L4 (final build): stopped 31 ms over 45 s (0.07%), paused 62 ms (0.14%), stopped minimized 16 ms (0.03%), playing 1.32%, playing minimized 0.42%; an earlier L4 build gave stopped and paused 0 ms. L6 (30 s per state): stopped 0 ms, paused 16 ms (0.05%), stopped minimized 0, playing 1.72%, playing minimized 0.21%. L7 (30 s, final build, unfocused): stopped 16 ms (0.05%), paused 47 ms (0.16%), stopped minimized 0, playing 1.46%, playing minimized 0.31%; two earlier builds: stopped and paused 0 to 31 ms. Type-to-find (30 s): stopped 16 ms, paused 47 ms, stopped minimized 16 ms, playing 1.93%, playing minimized 0.31% (it adds no per-frame work; the playing figure varies run to run). Drag and drop (30 s, two builds): stopped 0 and 16 ms, paused 0 and 16, stopped minimized 0 and 16, playing 1.25% and 1.61%, playing minimized 0.36% and 0.52% (nothing runs without a drag). Playlist tabs (30 s, two runs): stopped 78 and 31 ms, paused 31 and 31, stopped minimized 0 and 0, playing 1.77%, playing minimized 0.31% and 0.52% (no timer; a read only after an event). Palette (30 s): stopped 31 ms, paused 31, stopped minimized 0, playing 1.25%, playing minimized 0.26%. Hosted elements (30 s, a Console in the layout): stopped 47 ms, paused 16, stopped minimized 31, playing 1.61%, playing minimized 0.47% (mdplay places only on a change; the Console's own work included). Spectrum shown (20 s): stopped 0 ms, paused 0, playing 0.78%, playing minimized 0, stopped minimized 16 ms. Look file (20 s, foo_webview2 set aside): stopped 0, paused 16 ms, playing 0.63%, playing minimized 47 ms, stopped minimized 0. D-043 (20 s, the Spectrum shown on a silent track, a 144 Hz display): stopped 0–31 ms, paused 0–16, stopped minimized 0, playing 1.4–2.0% (the spectrum's 62 reads a second and the bar's steps), playing minimized 47–63 ms. D-045 (20 s): quiet, its first build, stopped 31–47 ms, paused 16–31, playing 1.25–1.8%; its final build with a fuzzer and two VMs running on the machine, stopped 47–109 ms, playing 2.3–2.6% (D-044's build measured 1.72% between them; nothing of D-045 runs per frame). D-050/D-051 (20 s): stopped 16/0 ms against Default UI's 31, playing 156/125 against 563/547, paused 16/16 against 172/125; minimized not sampled. D-053 (20 s): stopped 16/16 ms, playing 188/156, paused 16/0 against Default UI's 0/0, 1969/2516, 1594/2016. D-058 to D-060 (20 s): stopped 16/16 ms against Default UI's 16/0, playing 78/78 against 547/594, paused 0/16 against 359/203; nothing of them runs without input or an event. D-070 to D-072 (20 s): stopped 16/16 ms, playing 78/78, paused 0/16 against Default UI's 16/0, 547/594, 359/203. D-062 to D-066 (20 s, testbed, empty playlist): stopped 0 ms, paused 16, stopped minimized 0, playing 1.88% (the 60 s silent file), playing minimized 47 ms; the tooltip timer runs only while a tip waits (not measurable with posted moves, which get a leave at once). |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read, one bounded parse, one group pass (up to 2000 items) or a handle snapshot, at most 8 queued art requests, and one short-lived thread that measures three samples, the first paint's font lookup started earlier (a departure from PLAN's "Nothing new on the launch path", D-046). Layout Editing Mode adds nothing here and was not measured for startup, memory or idle CPU: it starts off with an empty history, has no timer, and its history (at most 1 MiB a side) is freed on leaving. D-051 adds two calls at create (`OleInitialize`, `RegisterDragDrop`), inside the noise above. |

## Known problems and open items

- **A hosted element's colours are its own reading of ours** (the Console's lighter log box, D-039; its own controls' shapes and focus rectangles, D-057). **Two "Console"s, "Spectrum"s** share names in the layout menu (D-039). **A removed element's slot** reads "Missing element".
- **foo_webview2 minimizes the testbed window** after start, not via `hide` (D-041). **The spectrum's lowest bars pair up** (a bin is 21.5 Hz); minimized, it holds the stream (D-040).
- **The art column has no setting** (hide, size); **a cover changed on disk shows after a restart** (D-021); covers under 88 px are drawn at their own size. **The cover accent needs the art column** (D-025). **The system accent's registry read**: a bad value gives the theme's.
- **A grouped playlist sorted by a column** breaks into one-track groups, each padded to the cover's
  height (D-021's pads): as Default UI groups, but sparse; Group by None reads it flat (D-058).
- **Playing costs more since D-043**: 1.4–2.0% with the Spectrum shown, 0.6% at 30 frames before,
  both with 2 s tracks (0.1–0.5% with 240 s tracks, D-046); on real audio the spectrum paints every
  frame. **Motion left for later** (D-031): menu rows' hover fade, the bar row growing, the old pane fading, the scrollbar, the dialog's entrance. **The
  look file has no fonts** (D-042). **Still open in shared** (D-049): an IME's composition while the
  colour picker is open, and the hover it keeps while it opens.
- **The menu stays inside mdplay's window**. **The radio dot is the menu's icon** (muted, in the
  icons' column beside a check; requested of the toolkit, D-063). **The palette at 150% is over the frame budget** (D-038; a
  one-line shared fix awaits the owner). **Rows cannot be dragged out**; **testbed captures lag**.
- **A change between the first load and `on_init` that keeps the item count** is not seen by the groups until the next change; **a build whose completion could not be posted** stays pending (D-018). **Type-to-find with no match** formats every item once per needle: about 100 ms at 100 000 items, scaled from 20 000 (D-046). **A real drag from Explorer** is not verified (D-051); **`MDP_EV_TRACK_INFO` has no test of its own**.
- **Core dialogs** are real windows. **Saved layouts are snapshots**, in the banner only; **hidden panes stay hidden while editing** (D-070, D-071). **No tray icon**: `hide` minimizes (D-066); **no tips** on the order field, the seek bar or the caption buttons (D-064); **`foo_ui_std.dll` cannot be removed** (2.26.3).

## Next

1. **The owner looks** at D-062 to D-066 (tips, the radio dot, the focus ring), D-070 to D-072 (`layouts-*`, `panes-menu`, `pane-hidden*`), D-058 to D-060 (the header, sorting, grouping, streams), D-057 (hosted elements under Acrylic and Mica, in Light and Dark, the
   Spotify panel), D-056 (colour confirmation, field menus, I-beam and blink), D-053, D-050, D-051,
   D-043, D-041, D-042, D-044, D-045 and D-047.
2. `theme.fth` waits; Wine deferred: `defer/wine-phase8` (its D-047 to be renumbered).
