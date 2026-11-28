# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-28, through D-069 (the Album
art and Now playing panes, the art column's setting, covers re-read, their review), with shared `main` 01d2213
pinned. D-056 to D-065 are other branches' (in flight), not on this one.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phases 1 to 3 (the playlist
view), the releases machinery, Layout Editing Mode, the look's steps L1 to L7 (D-024 to D-034) and
D-035 to D-051 (below), each committed once an Opus review passed it, then pushed (the goal).
The Shift ranges (aa08da4, 660a48c, cited as D-052, no entry yet) and PR #4's pin to 48eedb8
are merged; D-053 sits on both. `ui-rs` and `mockup/` pin shared `main` at 01d2213 (D-053). No local `[patch]`; CI does
not build `mockup/`: check it by hand. An older clone must not be pushed. D-055 is on `main`
(014a05d); D-066 to D-068 are ecc39ce on `mdplay-panes`; D-069 (the review's fixes) is uncommitted there.

## What is built

**Phases 1 and 2** (D-011, D-014, D-015). `foo_ui_mdplay.dll` (x64, static CRT) registers a
`user_interface_v2`: one Win32 window painted into a software bitmap and blitted with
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
`settings::Form`, each change applied and saved at once: four themes (the title bar through DWM),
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
**Page keys and the playing row** (D-050): Page Up/Down move a page of view rows (headers counted)
and land on an item; a new track's row is followed when the row that played was whole on screen or
foobar2000's "cursor follows playback" is on, never for a tag write, a repeat, a stop, a structural
change or a held view; `show_now_playing` activates the playing playlist and centres its row. **The
marker a file drag shows** (D-051, D-036's gap): the window is OLE's drop target, so a drag from
Explorer lands where the marker shows and holds the view.
**Shared fields' pointer route** (D-053): drag, edge scroll, triple click, `cancel`; the palette's
box has shared's edit menu. **A picked or typed custom colour is the accent** (D-054).
**The Album art and Now playing panes** (D-066, `ui/panes.rs`): the default layout's two slots drawn
by mdplay (`.art`, `.np`), text read on events, covers from the art worker; the pane's track and the
art column (Hidden, 64, 88, 128) from the layout menu, saved in the look.
Covers re-read on a new track and on activation after 5 s away (D-067, D-069); small covers scaled up
(D-068); one cover per pane at its size, none held for a hidden pane; no art lookup for a stream (D-069).

**Not built yet:** a column title bar, resizing, sorting and editor, a header click selecting its
album, collapsing, rows dragged out of mdplay, keyboard access to the tabs, native `console` and
`properties` panes (still blank cards with a name; foobar2000's can be hosted by hand, D-039).
**Tests: 939**, the shot runner (168 states), the shim's `pure_test`. **Releases**: never run (D-013).

## What was verified, and what was not

D-066 to D-069: fmt, clippy, 939 tests (31 new, each probed by reverting its fix), 168 shots,
`build.ps1`, `check_dll.ps1`, `test-shim.ps1`, `mockup/` (234); in the testbed (off-screen, posted
input, generated covers of 88 to 3000 px): both panes stopped and playing, the time line moving,
activation re-reading nothing after 0 s away and everything on screen after 6 s; `vs-dui.ps1` and
`measure.ps1` (below). **Not verified:** the menus' new rows in foobar2000 (shots only), a cover
changed on disk by hand, a stream (the remote-path guard never ran), 150% in foobar2000, Wine.
D-055: 908 tests probed, 155 shots, `mockup/`; the owner kept the band. D-054: 883 tests probed.
D-053: 880 tests probed, 150 shots, `pure_test`, `check_dll.ps1`, `vs-dui.ps1`; its input in
foobar2000 (drag, triple click, right press), the clipboard items and the text by eye are not.
D-050/D-051: 851 tests, OLE on the window. D-043 to D-049: 816 tests, menus and CPU in the
testbed, the Console across a restart. **Rule 7 breaches:** a posted maximize (L6), `/runcmd` (tabs).

Not verified:
- **The look beyond Dark and Light**, D-026's shadows by script, the joined ☰ menu at 125% and 150%,
  embedded art, types other than JPEG and PNG, a real 150% monitor, a cover over 4096, motion by
  eye, real audio, a 60 Hz display, Wine: shots and tests only.
- **Hover, dwell and real keys in foobar2000's loop** (menus, layout mode, Look dialog, tabs, AltGr,
  Alt+Tab, dead keys, an IME, type-to-find against a bound key, a rename): unit-tested only; posted
  moves hold no hover. `ctx_run` for a main menu has no `pure_test`; Turkish access keys and
  **Ctrl+Shift+P in foobar2000** (posted modifiers are not seen) are untried.
- **Shift and Ctrl with the list keys on Windows** (Wine only); **regroup after a removal, a playlist
  switch during a worker build or art job, a long multibyte tag**: `pure_test` only. **Wine**: one
  run of slice 2a (D-019). **CI**: no run (Actions budget). **L3's choices and motion**; **the
  backdrop by eye** (an off-screen window shows no desktop).
- **The playlists manager in foobar2000**, a locked playlist, many tabs scrolled, a click with
  jitter, a real drag and its undo, **files dropped or dragged from Explorer** and the marker, the
  page keys, the follow and `show_now_playing` by hand; **`MDP_EV_TRACK_INFO`** has no test of its
  own; Shift ranges: tests only.
- **Hosted elements**: the Console and foo_webview2 (Windows, D-041), the Spectrum (Wine); a press,
  activation, Cards' insets, frost beside one: tests and shots. **The title bar by hand**,
  **`override_statusbar_text`**, **placement restore**, **the look file's dialogs**: unchecked.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | shim's `ui_init`; the first paint is not in it and was not timed before D-046. D-046 at 100 000 items (probe build): the first paint 21–30 ms, nearly all the first text's font lookup, so `ui_init` plus it was 46–58 ms; with the lookup on a worker the first paint is 5.8–9.1 ms and the two 32–44 ms (entry to first blit 64–94 ms, 31–50 ms between them not attributed); the released build's `ui_init` 26.1–29.1 ms warm (29.26 with the join), 48.2 on the first start after installing it, over 50 with the first paint (a cold page cache). D-046, against Default UI (hidden desktop, two runs: two starts at 40 000, three at 100 000): 40 000 items `ui_init` 16.5–20.7 ms, the window up 33–71 ms against 74–182; 100 000 items 23.8–42.7 ms, about 11 ms of it the first `pl_count` in a probe build, probably foobar2000 loading the playlist (not confirmed), the window 28–132 ms against 77–147; groups on the worker 35–58 ms. Before, 2 items: the window up 38–46 ms after start with mdplay, 67–89 ms with Default UI. D-043: 9.61–17.53 ms (nothing at start but a clock thread waiting). Look file: 8.60–9.48 ms (three; nothing at start). Spectrum: 8.14 and 9.85 ms (two starts; nothing at start). L2: 7.93–10.95 ms warm (28–37 ms before the titles' measure moved to the first paint, which loads the font as before L2). 2a, cold: empty 5.6–6.3 ms; 2000 items 10.5–16.2 ms; 20 000 items 10.1–17.1 ms (groups on the worker). 2b, empty: 4.28 ms. 2c, 24 items with covers: 6.06–10.78 ms warm, 44.24 ms on the first start after installing the DLL (cold page cache); requests are only queued in `init`, nothing decodes on the main thread. L1: 7.54–9.28 ms. L3: 7.77–8.84 ms. L6: 6.66–7.94 ms (three warm starts). L7: 6.74–7.38 ms (four). Type-to-find: 7.67–8.96 ms (four; it adds nothing at start). Drag and drop: 7.20–8.28 ms (three; `DragAcceptFiles` is its one call at start). Playlist tabs: 7.27–9.41 ms (three, before the review's fixes; one read of the playlists at start). Palette: 7.16–10.83 ms (three; nothing at start); opening it builds 75 rows in 0.78–4.41 ms. Hosted elements: 7.57 and 8.55 ms (two starts) with a Console in the layout (the catalogue read and the instance made at the first paint, not in `init`). L4 not timed: it adds an animator and a clock read, no host call D-050/D-051 at fd043d7 (testbed-p7, `vs-dui.ps1 -Items 20000 -Seconds 20 -Starts 3 -Runs 2`, two runs of three warm starts): `ui_init` 19.87/18.48/20.43 and 20.24/17.20/16.48 ms, 1.2–5.6 above D-049's 14.8/15.3 and within run-to-run noise, D-051's `OleInitialize` and `RegisterDragDrop` the only launch-path addition; the window up 26–58 ms against Default UI's 56–688; groups on the worker 32–43 ms (the first, cold, 254); no cold first start captured. D-053 (01d2213, `vs-dui.ps1` at 20 000 items, two runs of three warm starts): `ui_init` 12.15/12.50/12.97 and 13.51/13.09/25.36 ms, the window up 19–42 ms against 46–201. D-066 to D-068 (the same, testbed with 240 s tracks, no covers): `ui_init` 13.48/13.61/14.71 and 16.15/15.32/13.95 ms, the window up 25–33 ms against 49–71; the panes add two formats of the playing track and one art request at the first load, queued, not decoded. D-069 (generated covers, its own log): panes shown `ui_init` 14.95–15.43 ms, the window up 27–36 ms against 51–54; panes hidden 12.92–14.41 ms, 22–34 against 42–55. |
| Private memory added | under 15 MiB | against Default UI (hidden desktop, the same testbed with and without mdplay, 2 items): +4.5 MiB stopped (15.0 against 10.5), +4.1 playing (23.3, 19.2), +2.7 paused (21.8, 19.1). D-046 (240 s tracks): 40 000 items +5.0–5.3 MiB stopped (16.3 against 11.0–11.3), +7.0–7.8 playing (22.8, 15.0–15.8); 100 000 items +5.3–5.5 stopped (16.9–17.1, 11.6), +7.8–8.0 playing (23.4–23.7, 15.6–15.7). mdplay's testbed at 20 000 items (2a): 12.9 MiB stopped, 21.5 MiB playing. 2c, 24 items: 12.5 MiB without covers, 12.7–13.2 MiB with them cached; a 3000x3000 decode peaks 26 MiB above that for its 60 ms (10 ms samples). L1: 12.8 MiB stopped, 21.3 playing (the DLL 3647 KB, 3256 before). L2: 12.8 stopped, 20.9 playing. L4: 12.8 stopped, 20.9 playing (the DLL 3801 KB). L5 with Cards: 13.0 stopped, 21.3 playing. L6: 12.9 stopped, 21.4 playing (the DLL 3828 KB). L7 (Acrylic asked for, unfocused): 13.0 stopped, 21.0 playing (the DLL 3846 KB); while frosted a buffer of the largest frosted area is kept (about 0.6 MB at 1100x700, 2.5 MB with Cards). Type-to-find: 13.2 stopped, 21.2 playing (the DLL 3852 KB). Drag and drop: 13.2 stopped, 21.2 playing (the DLL 3876 KB). Playlist tabs: 13.3–13.6 stopped, 21.1–21.2 playing (the DLL 3912 KB). Palette: 13.0 stopped, 20.9 playing (the DLL 3982 KB). Hosted elements, a Console in the layout: 13.5 stopped, 21.3 playing (the Console's own cost included; the DLL 4052 KB). Spectrum shown: 13.5 stopped, 22.9 playing (foobar2000 keeps audio for the stream; the DLL 4076 KB). Look file: 13.4 stopped, 23.4 playing (the DLL 4107 KB). D-045 (20 s runs): 14.9–15.4 stopped, 24.2–25.2 playing, against D-044's 15.0 and 24.4–26.1 in the same testbed the same day (the DLL 4206 KB, 4180 before). D-050/D-051: +5.3/+5.0 MiB stopped, +8.0/+7.7 playing, +7.6/+7.3 paused against Default UI (D-049 +5.3/+7.3/+7.2); mdplay 16.0/15.7, 22.7/22.4, 22.7/22.4 MiB against 10.7, 14.7, 15.1. D-053: +5.2/+4.9 stopped, +7.1/+7.6 playing, +6.9/+7.2 paused (the DLL 4644 KB). D-066 to D-068: +5.5/+5.1 stopped, +8.0/+7.9 playing, +7.6/+7.4 paused (mdplay 15.8/15.5, 22.7/22.4, 22.6/22.3 against 10.3/10.4, 14.7/14.5, 15.0/14.9; the DLL 4710 KB); the panes then held no cover (covers-less tracks). D-069, generated covers of 88 to 3000 px (`vs-dui.ps1`, 20 000 items, the first album's 300 px cover playing): panes shown +6.3/+6.3/+5.7 stopped, +9.5/+9.6/+8.8 playing, +8.9/+9.3/+8.3 paused; panes hidden +5.2/+5.2, +8.0/+7.9, +7.6/+7.5 (D-066's "up to 1 MiB" was wrong; corrected in D-069). `measure.ps1` (panes shown, silent track): 15.1 stopped, 24.1 playing, 18.8 stopped minimized. |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | warm paint into the bitmap (release, LTO): `spectrum` 1.13 ms whole, `-light` 1.07, `-cards` 1.51, `-150` 2.28, `-still` 1.00 (fast build; a frame of the pane alone paints less); `dui-editing` 1.09 ms, `dui-missing` 1.04, `dui-edit-menu` 1.84 (a hosted element draws itself, outside this); `palette` 3.5 ms, `-query` 2.0, `-light` 3.6, **`-150` 7.8–10.2, over budget** (the shared card shadow; 3.9 with a one-line shared fix, not committed, the owner's call); `playlist-tabs*` and `playlists-manager*` 0.98–2.29 ms (the menu the most), `playlist-drag` 1.04 ms, `playlist-find` 1.11 ms; a search on a key: 0.1 ms found near, 17.7–23.8 ms over 20 000 items with no match; `backdrop-*` 1.10–1.81 ms, `-150` 2.49, plus 0.28 ms keying at the blit (0.24 measured again with the copy; the whole window 1.43 ms, with Cards at 150% 3.49, D-044); `caption-*` 1.41–1.95 ms, `caption-150` 2.37; `depth-cards` 1.52 ms, `-150` 3.32, `layout-edit-cards` 1.87; `motion-*` mid-motion 0.87–1.60 ms, `motion-tab` (a pane rising) 2.61; `tools-*` 0.77–1.21 ms, `tools-np-150` 2.42; `menubar-*` 1.09–1.39 ms, `menubar-150` 3.30; `look-dialog` 2.57 ms, `look-drag` 2.58, `look-colour` 4.16, `-light` 3.43, `-150` 7.59, `-keys` 3.34, `-not-a-colour` 2.76, `look-dialog-file` 2.65, `look-file-opened` 1.45 (fast build), `look-dialog-150` 5.75 (14.2 before shared f6e10ea), `look-dialog-150-max` (largest corners, shadow 100%) 5.64, `menu-open-150-max` 2.59, the other `look-*` 1.02 to 2.08, `order-open` 1.20, `menu-open` 1.14; `layout-edit-150` 2.42; `playlist-art-150` 2.46; `playlist-menu-150` 2.92; a 500-row menu level 2.40; older states under 2.4 ms; a step of the seek bar alone 20–30 µs (unit test), 0.035 ms in the testbed. D-050's and D-051's states: `playlist-page-down` 1.01 ms, `playlist-now-playing` 1.11, `playlist-drop-marker*` 0.87–2.20. D-053: `palette-edit-menu` 2.23 ms (no LTO). D-055 (LTO): `layout-edit` 1.60 ms, `-150` 3.49, `-light` 2.88, `-150-light` 3.69, `-strip` 1.61 (1.05 after the fixes, `-strip-end` 1.05), `-drag-cards` 4.21. D-069: `panes-playing` 2.27 ms, `-150` 4.86. D-066 to D-068 (LTO, 1400x900): `panes-playing` 2.30 ms, `-light` 2.35, `-150` 4.87 (2100x1350; 6.31 before the covers were kept prepared), `panes-wide-cover` 2.10, `panes-no-cover*` 1.75–1.77, `panes-stopped-*` 1.38–2.27, `panes-art-menu` 3.13, `panes-column-menu` 3.01, `playlist-art-hidden` 2.09, `-large` 2.38; `playing` at 1100x700 0.82. |
| Art jobs | off the main thread | fetch 0.9–1.2 ms; decode and fit of a cover 1.6–2.5 ms, of a 3000x3000 one 60 ms; no art 0.5 ms |
| CPU at idle | nothing while stopped, paused or minimized | D-046 (20 s, against Default UI): stopped and paused 0–31 ms on both sides at 40 000 and 100 000 items; playing no more than Default UI in each paired run, 16–109 ms against 63–188 (with 2 s tracks the seek bar's steps and a track every 2 s made it 578–672 ms: not a playlist cost). 2a, `measure.ps1`, 45 s per state, 20 000 items: stopped 0.03%, paused 0.07%, minimized 0.00%, playing 0.90%. 2c: stopped with covers cached, 0 ms over 45 s. L1: stopped 0 ms (0.00%), paused 0.07%, stopped and minimized 0.03%, playing 0.80%, playing minimized 0.38%. L2 (two runs): stopped 78 then 16 ms over 45 s (0.17%, 0.03%), paused 0.07% and 0.03%, minimized 0.03% and 0.00%, playing 1.0–1.3%, playing minimized 0.45–0.49%. L4 (final build): stopped 31 ms over 45 s (0.07%), paused 62 ms (0.14%), stopped minimized 16 ms (0.03%), playing 1.32%, playing minimized 0.42%; an earlier L4 build gave stopped and paused 0 ms. L6 (30 s per state): stopped 0 ms, paused 16 ms (0.05%), stopped minimized 0, playing 1.72%, playing minimized 0.21%. L7 (30 s, final build, unfocused): stopped 16 ms (0.05%), paused 47 ms (0.16%), stopped minimized 0, playing 1.46%, playing minimized 0.31%; two earlier builds: stopped and paused 0 to 31 ms. Type-to-find (30 s): stopped 16 ms, paused 47 ms, stopped minimized 16 ms, playing 1.93%, playing minimized 0.31% (it adds no per-frame work; the playing figure varies run to run). Drag and drop (30 s, two builds): stopped 0 and 16 ms, paused 0 and 16, stopped minimized 0 and 16, playing 1.25% and 1.61%, playing minimized 0.36% and 0.52% (nothing runs without a drag). Playlist tabs (30 s, two runs): stopped 78 and 31 ms, paused 31 and 31, stopped minimized 0 and 0, playing 1.77%, playing minimized 0.31% and 0.52% (no timer; a read only after an event). Palette (30 s): stopped 31 ms, paused 31, stopped minimized 0, playing 1.25%, playing minimized 0.26%. Hosted elements (30 s, a Console in the layout): stopped 47 ms, paused 16, stopped minimized 31, playing 1.61%, playing minimized 0.47% (mdplay places only on a change; the Console's own work included). Spectrum shown (20 s): stopped 0 ms, paused 0, playing 0.78%, playing minimized 0, stopped minimized 16 ms. Look file (20 s, foo_webview2 set aside): stopped 0, paused 16 ms, playing 0.63%, playing minimized 47 ms, stopped minimized 0. D-043 (20 s, the Spectrum shown on a silent track, a 144 Hz display): stopped 0–31 ms, paused 0–16, stopped minimized 0, playing 1.4–2.0% (the spectrum's 62 reads a second and the bar's steps), playing minimized 47–63 ms. D-045 (20 s): quiet, its first build, stopped 31–47 ms, paused 16–31, playing 1.25–1.8%; its final build with a fuzzer and two VMs running on the machine, stopped 47–109 ms, playing 2.3–2.6% (D-044's build measured 1.72% between them; nothing of D-045 runs per frame). D-050/D-051 (20 s): stopped 16/0 ms against Default UI's 31, playing 156/125 against 563/547, paused 16/16 against 172/125; minimized not sampled. D-053 (20 s): stopped 16/16 ms, playing 188/156, paused 16/0 against Default UI's 0/0, 1969/2516, 1594/2016. D-069 (`measure.ps1 -Seconds 20`, the panes shown): stopped 0 ms, paused 16, playing 1.25%, playing minimized 47 ms, stopped minimized 0; `vs-dui.ps1` with covers: stopped 0–16 ms, paused 0–16, playing 47–172 against Default UI's 359–625. One activation after 5 s away re-reads every cover on screen (7 jobs, about 200 ms on the worker with a 3000 px cover playing, 266 ms of process CPU over 3 s); one sooner reads nothing (31–62 ms over 3 s, playback's own), against 6 jobs and 188–203 ms for every activation before D-069. |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read, one bounded parse, one group pass (up to 2000 items) or a handle snapshot, at most 8 queued art requests, and one short-lived thread that measures three samples, the first paint's font lookup started earlier (a departure from PLAN's "Nothing new on the launch path", D-046). Layout Editing Mode adds nothing here and was not measured for startup, memory or idle CPU: it starts off with an empty history, has no timer, and its history (at most 1 MiB a side) is freed on leaving. D-051 adds two calls at create (`OleInitialize`, `RegisterDragDrop`), inside the noise above. |

## Known problems and open items

- **A hosted element's colours are its own reading of ours** (the Console lightens its log box);
  Direct2D ones are not frosted; **two "Console"s and "Spectrum"s** in the menus (the owner's call, D-039).
- **foo_webview2 minimizes the testbed window** after start, not via `hide` (D-041). **The
  spectrum's lowest bars pair up** (a bin is 21.5 Hz); minimized, it holds the stream (D-040).
- **A cover changed on disk** shows at the next play or an activation after 5 s away (D-067, D-069);
  **each pane decodes its own copy** (a new track or a re-read decodes a 3000 px cover twice).
  **The panes' scripts are constants** (no setting); the art pane follows the active playlist's
  focus, not foobar2000's selection anywhere (D-066). **The system accent's registry read**: a bad
  value gives the theme's.
- **Playing costs more since D-043**: 1.4–2.0% with the Spectrum shown, 0.6% at 30 frames before,
  both with 2 s tracks (0.1–0.5% with 240 s tracks, D-046); on real audio the spectrum paints every
  frame. **No caret blink** (Look dialog, rename). **Motion left for later** (D-031): menu rows'
  hover fade, the bar row growing, the old pane fading, the scrollbar, the dialog's entrance. **The
  look file has no fonts** (D-042). **Still open in shared** (D-049): an IME's composition while the
  colour picker is open, and the hover it keeps while it opens. **No edit menu on the rename or
  the Look dialog's text, no I-beam; the palette's edit menu is in shared's look** (D-053).
- **The menu stays inside mdplay's window**; **radio items show a check**; **the order dropdown and
  main menu stay open on focus loss.** **The palette at 150% is over the frame budget** (D-038; a
  one-line shared fix awaits the owner). **Rows cannot be dragged out**; **testbed captures lag**.
- **A change between the first load and `on_init` that keeps the item count** is not seen by the groups until the next change; **a build whose completion could not be posted** stays pending (D-018). **Type-to-find with no match** formats every item once per needle: about 100 ms at 100 000 items, scaled from 20 000 (D-046). **A real drag from Explorer** is not verified (D-051); **`MDP_EV_TRACK_INFO` has no test of its own**.
- **Tabs are mouse-only**; **the layout is not a file** (D-015); **core dialogs** are real windows.
  **Phase 1 gaps**: no tooltips; `hide` minimizes; **`foo_ui_std.dll` cannot be removed** (2.26.3).

## Next

0. **Write D-052** (Shift ranges); review D-053's input. **Review D-069, commit it**; decide
   the `console` and `properties` slots: foobar2000's Console and Properties hosted there by default
   (their GUIDs, D-039's "two Consoles" call, a hosted element's start cost) or drawn natively.
1. **The owner looks** at the panes and the art column (D-066 to D-068: `panes-*`, `playlist-art-hidden`, `-large`), D-054 (a pick sets the accent), D-053 (the crisper text, the palette's edit menu), D-050, D-051, D-043,
   D-041, D-042, D-044, D-045, D-047 and D-048.
2. `theme.fth` waits; Wine deferred: `defer/wine-phase8` (its D-047 to be renumbered).
