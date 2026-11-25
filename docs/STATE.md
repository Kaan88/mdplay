# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-26 on `main`, through
D-049 (the picker's cursor answered by shared), with shared `main` 95bbf87 pinned.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phases 1 to 3 (the playlist
view), the releases machinery, Layout Editing Mode, the look's steps L1 to L7 (D-024 to D-034) and
D-035 to D-049 (below), each committed once an Opus review passed it, then pushed (the goal).
`ui-rs` and `mockup/` pin shared `main` at 95bbf87 (PR #30, the picker's cursor, D-049). No
local `[patch]`; CI does not build `mockup/`: check it by hand. The pushed history was scrubbed
of personal data; an older local clone must not be pushed.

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
dragged onto a side or a tab; undo up to 64 texts or 1 MiB a side. No timer, no host calls.

**The look, L1** (D-024 to D-027; `docs/DESIGN.md` "The look"). `look.rs`, its own `cfg_string`;
☰ > Look... opens the shared `settings::Form`, each change applied and saved at once. Four themes
(the title bar through DWM), accents from the theme, Windows, the playing cover or a hex; corners,
shadows computed as the prototype's box-shadows, joined menus, menu rows, row and scrollbar
styles; the default is the owner's. The dialog has every input while open.

**L2 to L4** (D-028, D-029, D-031; `docs/DESIGN.md`). The menu bar: foobar2000's main menu as
the `ctxmenu` cascade under its titles, hidden until Alt (the default), its own row or in the
toolbar, Alt, F10 and the arrows as in Windows. The toolbar's choices: one Play/Pause or two, the
seek bar's row, a narrow toolbar dropping parts. Motion: the shared animator asked by each paint,
frames only while something moves; speed, menu entrance and submenu delay in Look....

**Cards, L5** (D-032): each pane a rounded, shadowed card. **The title bar, L6** (D-033): drawn by
mdplay by default (`HTCAPTION`, `HTMAXBUTTON` for snap layouts), or Windows' own. **The backdrop,
L7** (D-034). Acrylic by default (or Mica, or Off) through the bars, the status bar and the art pane
(or the bars only), by shared `frost`; opaque menus and dialog. **The whole window** (D-044): the
panes too, letting through less (35%), the playlist its own amount (0% solid).
**Type-to-find** (D-035): letters typed move to the next artist/album or title starting with them.
**Drag and drop** (D-036): the selection within the playlist, and files from Explorer.
**Playlist tabs** (D-037): a strip over the view with two playlists or more (rename, remove,
reorder, New) and the `playlists` manager element; rows dragged onto a playlist are copied there.
**The command palette** (D-038): Ctrl+Shift+P or ☰ > Command palette... runs any main menu command.
**Hosted elements** (D-039, Phase 4's first slice): any of foobar2000's Default UI elements
takes a slot (`dui.<guid>`), offered by group in the layout menu, a child window in its pane,
themed through the element callback, cut around mdplay's popups, its settings kept per element.
**The spectrum** (D-040): the Spectrum pane draws the prototype's 48 bars and L/R peak meters with
the Painter from foobar2000's visualisation stream, a frame each 16 ms only while it shows and
plays or still falls; a frame of it alone paints and sends its pane alone. **The look file**
(D-042): Look... > Look file saves and opens the look's text; `colour.<name>` sets a colour.
**60 frames a second** (D-043): frames at the display's rate (60–240 Hz) from a one-shot clock
thread; the seek bar runs on between reads, half a pixel a step, painting its row alone.
**Toolbar items** (D-045): replaced, removed, moved, added by right click; the field from the bar.
**Look...'s numbers** (D-047) drag left and right; **the custom accent** has a picker (D-048).
**Phase 7** (D-046): measured against Default UI to 100 000 items; the first font lookup on a worker.

**Not built yet:** a column title bar, resizing, sorting and editor, a header click selecting its
album, collapsing, an art column setting, rows dragged out of mdplay, keyboard access to the tabs.
**Tests: 816** unit tests, the shot runner (141 states), the shim's `pure_test`. **Releases**: never run (D-013).

## What was verified, and what was not

Verified for D-043 to D-049 (2026-11-26): fmt, clippy, 816 tests (78 reversions probed), the
`backdrop-window*`, `toolbar-*`, `backdrop-order-light`, `look-drag`, `look-colour*` shots looked at; the toolbar's menus opened
in the testbed; CPU in the testbed (Budgets), whose window is never focused, so the backdrop there
is flat; the whole window's keying timed off-screen (D-044). Not seen: motion by eye, real audio, a
60 Hz display, Wine. The look file: its shots looked at, its dialogs never run in foobar2000. The
spectrum: the stream answered in the testbed (1024 bins at 44.1 kHz), let go once paused. Hosted
elements (D-039): the Console placed, kept across a restart, cut around the palette; on Wine 10 the
Direct2D Spectrum hosted. Acrylic's flicker seen gone by the owner. Earlier: palette, tabs, row
drags, type-to-find, L5 to L7, menus, Alt, F10. D-046: `vs-dui.ps1`'s runs (Budgets), probe builds'
split of the start (removed); not timed at 100 000: type-to-find, a frame, minimized idle. **Rule 7 breaches:** a posted maximize (L6), `/runcmd` (tabs): windows on the owner's monitor.

Not verified:
- **The look beyond Dark and Light** (other schemes and accents), D-026's shadows by script, the
  joined ☰ menu at 125% and 150%, embedded art, types other than JPEG and PNG, a real 150% monitor,
  a cover over 4096: shots and unit tests only.
- **Hover, dwell and real keys in foobar2000's loop** (menus, layout mode, Look dialog, tabs,
  the menu bar's AltGr, Alt+Tab, a swallowed Alt character; dead keys, an IME, a key bound to a
  shortcut for type-to-find and a rename): unit-tested only; posted moves hold no hover.
  `ctx_run` for a main menu has no `pure_test`. Access keys on a Turkish layout: not tried.
  **Ctrl+Shift+P in foobar2000** (`GetKeyState` does not see posted modifiers; unit-tested).
- **Shift and Ctrl with the list keys on Windows** (Wine only). **Regroup after a removal, a
  playlist switch during a worker build or art job, a long multibyte tag**: `pure_test` only.
  **Wine**: one run of slice 2a (D-019), the full check last. **CI**: no run (Actions budget).
  **L3's choices and motion in foobar2000** beyond the default toggle and the order menu; frame
  pacing not watched. **The backdrop by eye** over a real desktop (Mica, Light, Cards, covers,
  a real focus change, Windows' own title bar): an off-screen window shows no desktop.
- **The playlists manager element in foobar2000**, a locked playlist, many tabs scrolled by hand,
  a click with jitter, a real pointer's drag and its undo, **files dropped from Explorer**
  (`mdp_host_pl_add_paths` never ran): fake host and posted messages only.
- **Hosted elements**: the Console and foo_webview2 with the owner's visualiser (Windows, D-041),
  the Spectrum (Wine); a press in one, activation, Cards' insets, frost beside one: unit tests and shots only.
- **The title bar by hand** (snap flyout, drag, system menu, hover, auto-hide taskbar),
  **`override_statusbar_text`**, **placement restore**, **the look file's dialogs**: unchecked.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | shim's `ui_init`; the first paint is not in it and was not timed before D-046. D-046 at 100 000 items (probe build): the first paint 21–30 ms, nearly all the first text's font lookup, so `ui_init` plus it was 46–58 ms; with the lookup on a worker the first paint is 5.8–9.1 ms and the two 32–44 ms (entry to first blit 64–94 ms, 31–50 ms between them not attributed); the released build's `ui_init` 26.1–29.1 ms warm (29.26 with the join), 48.2 on the first start after installing it, over 50 with the first paint (a cold page cache). D-046, against Default UI (hidden desktop, two runs: two starts at 40 000, three at 100 000): 40 000 items `ui_init` 16.5–20.7 ms, the window up 33–71 ms against 74–182; 100 000 items 23.8–42.7 ms, about 11 ms of it the first `pl_count` in a probe build, probably foobar2000 loading the playlist (not confirmed), the window 28–132 ms against 77–147; groups on the worker 35–58 ms. Before, 2 items: the window up 38–46 ms after start with mdplay, 67–89 ms with Default UI. D-043: 9.61–17.53 ms (nothing at start but a clock thread waiting). Look file: 8.60–9.48 ms (three; nothing at start). Spectrum: 8.14 and 9.85 ms (two starts; nothing at start). L2: 7.93–10.95 ms warm (28–37 ms before the titles' measure moved to the first paint, which loads the font as before L2). 2a, cold: empty 5.6–6.3 ms; 2000 items 10.5–16.2 ms; 20 000 items 10.1–17.1 ms (groups on the worker). 2b, empty: 4.28 ms. 2c, 24 items with covers: 6.06–10.78 ms warm, 44.24 ms on the first start after installing the DLL (cold page cache); requests are only queued in `init`, nothing decodes on the main thread. L1: 7.54–9.28 ms. L3: 7.77–8.84 ms. L6: 6.66–7.94 ms (three warm starts). L7: 6.74–7.38 ms (four). Type-to-find: 7.67–8.96 ms (four; it adds nothing at start). Drag and drop: 7.20–8.28 ms (three; `DragAcceptFiles` is its one call at start). Playlist tabs: 7.27–9.41 ms (three, before the review's fixes; one read of the playlists at start). Palette: 7.16–10.83 ms (three; nothing at start); opening it builds 75 rows in 0.78–4.41 ms. Hosted elements: 7.57 and 8.55 ms (two starts) with a Console in the layout (the catalogue read and the instance made at the first paint, not in `init`). L4 not timed: it adds an animator and a clock read, no host call |
| Private memory added | under 15 MiB | against Default UI (hidden desktop, the same testbed with and without mdplay, 2 items): +4.5 MiB stopped (15.0 against 10.5), +4.1 playing (23.3, 19.2), +2.7 paused (21.8, 19.1). D-046 (240 s tracks): 40 000 items +5.0–5.3 MiB stopped (16.3 against 11.0–11.3), +7.0–7.8 playing (22.8, 15.0–15.8); 100 000 items +5.3–5.5 stopped (16.9–17.1, 11.6), +7.8–8.0 playing (23.4–23.7, 15.6–15.7). mdplay's testbed at 20 000 items (2a): 12.9 MiB stopped, 21.5 MiB playing. 2c, 24 items: 12.5 MiB without covers, 12.7–13.2 MiB with them cached; a 3000x3000 decode peaks 26 MiB above that for its 60 ms (10 ms samples). L1: 12.8 MiB stopped, 21.3 playing (the DLL 3647 KB, 3256 before). L2: 12.8 stopped, 20.9 playing. L4: 12.8 stopped, 20.9 playing (the DLL 3801 KB). L5 with Cards: 13.0 stopped, 21.3 playing. L6: 12.9 stopped, 21.4 playing (the DLL 3828 KB). L7 (Acrylic asked for, unfocused): 13.0 stopped, 21.0 playing (the DLL 3846 KB); while frosted a buffer of the largest frosted area is kept (about 0.6 MB at 1100x700, 2.5 MB with Cards). Type-to-find: 13.2 stopped, 21.2 playing (the DLL 3852 KB). Drag and drop: 13.2 stopped, 21.2 playing (the DLL 3876 KB). Playlist tabs: 13.3–13.6 stopped, 21.1–21.2 playing (the DLL 3912 KB). Palette: 13.0 stopped, 20.9 playing (the DLL 3982 KB). Hosted elements, a Console in the layout: 13.5 stopped, 21.3 playing (the Console's own cost included; the DLL 4052 KB). Spectrum shown: 13.5 stopped, 22.9 playing (foobar2000 keeps audio for the stream; the DLL 4076 KB). Look file: 13.4 stopped, 23.4 playing (the DLL 4107 KB). D-045 (20 s runs): 14.9–15.4 stopped, 24.2–25.2 playing, against D-044's 15.0 and 24.4–26.1 in the same testbed the same day (the DLL 4206 KB, 4180 before) |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | warm paint into the bitmap (release, LTO): `spectrum` 1.13 ms whole, `-light` 1.07, `-cards` 1.51, `-150` 2.28, `-still` 1.00 (fast build; a frame of the pane alone paints less); `dui-editing` 1.09 ms, `dui-missing` 1.04, `dui-edit-menu` 1.84 (a hosted element draws itself, outside this); `palette` 3.5 ms, `-query` 2.0, `-light` 3.6, **`-150` 7.8–10.2, over budget** (the shared card shadow; 3.9 with a one-line shared fix, not committed, the owner's call); `playlist-tabs*` and `playlists-manager*` 0.98–2.29 ms (the menu the most), `playlist-drag` 1.04 ms, `playlist-find` 1.11 ms; a search on a key: 0.1 ms found near, 17.7–23.8 ms over 20 000 items with no match; `backdrop-*` 1.10–1.81 ms, `-150` 2.49, plus 0.28 ms keying at the blit (0.24 measured again with the copy; the whole window 1.43 ms, with Cards at 150% 3.49, D-044); `caption-*` 1.41–1.95 ms, `caption-150` 2.37; `depth-cards` 1.52 ms, `-150` 3.32, `layout-edit-cards` 1.87; `motion-*` mid-motion 0.87–1.60 ms, `motion-tab` (a pane rising) 2.61; `tools-*` 0.77–1.21 ms, `tools-np-150` 2.42; `menubar-*` 1.09–1.39 ms, `menubar-150` 3.30; `look-dialog` 2.57 ms, `look-drag` 2.58, `look-colour` 4.16, `-light` 3.43, `-150` 7.59, `-keys` 3.34, `-not-a-colour` 2.76, `look-dialog-file` 2.65, `look-file-opened` 1.45 (fast build), `look-dialog-150` 5.75 (14.2 before shared f6e10ea), `look-dialog-150-max` (largest corners, shadow 100%) 5.64, `menu-open-150-max` 2.59, the other `look-*` 1.02 to 2.08, `order-open` 1.20, `menu-open` 1.14; `layout-edit-150` 2.42; `playlist-art-150` 2.46; `playlist-menu-150` 2.92; a 500-row menu level 2.40; older states under 2.4 ms; a step of the seek bar alone 20–30 µs (unit test), 0.035 ms in the testbed |
| Art jobs | off the main thread | fetch 0.9–1.2 ms; decode and fit of a cover 1.6–2.5 ms, of a 3000x3000 one 60 ms; no art 0.5 ms |
| CPU at idle | nothing while stopped, paused or minimized | D-046 (20 s, against Default UI): stopped and paused 0–31 ms on both sides at 40 000 and 100 000 items; playing no more than Default UI in each paired run, 16–109 ms against 63–188 (with 2 s tracks the seek bar's steps and a track every 2 s made it 578–672 ms: not a playlist cost). 2a, `measure.ps1`, 45 s per state, 20 000 items: stopped 0.03%, paused 0.07%, minimized 0.00%, playing 0.90%. 2c: stopped with covers cached, 0 ms over 45 s. L1: stopped 0 ms (0.00%), paused 0.07%, stopped and minimized 0.03%, playing 0.80%, playing minimized 0.38%. L2 (two runs): stopped 78 then 16 ms over 45 s (0.17%, 0.03%), paused 0.07% and 0.03%, minimized 0.03% and 0.00%, playing 1.0–1.3%, playing minimized 0.45–0.49%. L4 (final build): stopped 31 ms over 45 s (0.07%), paused 62 ms (0.14%), stopped minimized 16 ms (0.03%), playing 1.32%, playing minimized 0.42%; an earlier L4 build gave stopped and paused 0 ms. L6 (30 s per state): stopped 0 ms, paused 16 ms (0.05%), stopped minimized 0, playing 1.72%, playing minimized 0.21%. L7 (30 s, final build, unfocused): stopped 16 ms (0.05%), paused 47 ms (0.16%), stopped minimized 0, playing 1.46%, playing minimized 0.31%; two earlier builds: stopped and paused 0 to 31 ms. Type-to-find (30 s): stopped 16 ms, paused 47 ms, stopped minimized 16 ms, playing 1.93%, playing minimized 0.31% (it adds no per-frame work; the playing figure varies run to run). Drag and drop (30 s, two builds): stopped 0 and 16 ms, paused 0 and 16, stopped minimized 0 and 16, playing 1.25% and 1.61%, playing minimized 0.36% and 0.52% (nothing runs without a drag). Playlist tabs (30 s, two runs): stopped 78 and 31 ms, paused 31 and 31, stopped minimized 0 and 0, playing 1.77%, playing minimized 0.31% and 0.52% (no timer; a read only after an event). Palette (30 s): stopped 31 ms, paused 31, stopped minimized 0, playing 1.25%, playing minimized 0.26%. Hosted elements (30 s, a Console in the layout): stopped 47 ms, paused 16, stopped minimized 31, playing 1.61%, playing minimized 0.47% (mdplay places only on a change; the Console's own work included). Spectrum shown (20 s): stopped 0 ms, paused 0, playing 0.78%, playing minimized 0, stopped minimized 16 ms. Look file (20 s, foo_webview2 set aside): stopped 0, paused 16 ms, playing 0.63%, playing minimized 47 ms, stopped minimized 0. D-043 (20 s, the Spectrum shown on a silent track, a 144 Hz display): stopped 0–31 ms, paused 0–16, stopped minimized 0, playing 1.4–2.0% (the spectrum's 62 reads a second and the bar's steps), playing minimized 47–63 ms. D-045 (20 s): quiet, its first build, stopped 31–47 ms, paused 16–31, playing 1.25–1.8%; its final build with a fuzzer and two VMs running on the machine, stopped 47–109 ms, playing 2.3–2.6% (D-044's build measured 1.72% between them; nothing of D-045 runs per frame) |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read, one bounded parse, one group pass (up to 2000 items) or a handle snapshot, at most 8 queued art requests, and one short-lived thread that measures three samples, the first paint's font lookup started earlier (a departure from PLAN's "Nothing new on the launch path", D-046). Layout Editing Mode adds nothing here and was not measured for startup, memory or idle CPU: it starts off with an empty history, has no timer, and its history (at most 1 MiB a side) is freed on leaving |

## Known problems and open items

- **While editing, a faint chip's name overlaps the pane's text** (D-023); its hover is stale after
  an undo or resize.
- **A hosted element's colours are its own reading of ours**: the Console lightens the page it is
  given for its log box (D-039); one drawn with Direct2D is not frosted. **Two "Console"s, "Spectrum"s**: mdplay's own and foobar2000's elements
  share names in the layout menu and the tabs (the owner's call, D-039).
- **foo_webview2 minimizes the testbed window** after start, not via `hide` (D-041). **The
  spectrum's lowest bars pair up** (a bin is 21.5 Hz); minimized, it holds the stream (D-040).
- **The art column has no setting** (hide, size), and **a cover changed on disk shows after a
  restart** (D-021). Covers smaller than 88 px are drawn at their own size, not enlarged.
- **The cover accent needs the art column** (a flat view, a narrow window or a hidden playlist
  keeps the last; D-025). **The system accent's registry read**: a bad value gives the theme's.
- **Playing costs more since D-043**: 1.4–2.0% with the Spectrum shown, 0.6% at 30 frames
  before, both with 2 s tracks (the bar steps at the display's rate; 0.1–0.5% with 240 s tracks in the default layout, D-046); on real audio the spectrum paints every frame. **No caret blink** (Look dialog, rename). **Motion left for later** (D-031): menu rows' hover
  fade, the bar row growing, the old pane fading, the scrollbar, the dialog's entrance. **The
  look file has no fonts** (a shared opt-in, D-042). **Still open in shared** (D-049): an IME's composition while the colour picker is open, and the hover it keeps as it was when it opened.
- **The menu stays inside mdplay's window**; **radio items show a check**; **the order dropdown and
  main menu stay open on focus loss.** **The palette at 150% is over the frame budget** (D-038; a
  one-line shared fix awaits the owner). **No marker while files are dragged over** the playlist (D-036); **rows cannot be dragged out**; **testbed captures lag** a frame or two.
- **A change between the first load and `on_init` that keeps the item count** is not seen by the groups until the next change; **a build whose completion could not be posted** stays pending (D-018). **Page Up/Down move a page of items**, not of rows. **Type-to-find with no match** formats every item once per needle: about 100 ms at 100 000 items, scaled from 20 000 (D-046).
- **Tabs are mouse-only**; **the layout is not a file** (D-015); **core dialogs** are real windows. **Phase 1 gaps**: no tooltips; `show_now_playing` does nothing; `hide` minimizes; the playing row is not scrolled into view; **`foo_ui_std.dll` cannot be removed** (2.26.3).

## Next

1. **The owner looks** at the motion at 60 frames and more (D-043), foo_webview2 (D-041), a look
   file (D-042), the whole window's backdrop (D-044), the toolbar's items and order field (D-045), the
   numbers dragged (D-047) and the custom accent's picker (D-048).
2. `theme.fth` waits; Wine deferred: `defer/wine-phase8` (its D-047 to be renumbered).
