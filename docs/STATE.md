# State

Where mdplay stands: what `main` has, what this branch adds, what is built, what is next, what is
known to be wrong. Rewritten in place, never appended to; under 150 lines. The plan is
`docs/PLAN.md`, the choices are `docs/DECISIONS.md`, the code map is `docs/CODE.md`.

Written 2026-11-23, on branch `phase3-playlist`.

## Branches

| Branch | Head | What it is |
|---|---|---|
| `main` | `9044886` | Phase 1 merged: the component, its window, toolbar, status bar and placement; 43 unit tests, the shot runner, D-011's timer, CI, docs. `conventions` is at the same commit. |
| `phase2-layout` | `c96d074` | `main` plus the layout tree, its solver and text format, drawing it and dragging its splitters, four layout shots, and the docs. |
| `phase3-playlist` | this branch | `phase2-layout` plus Phase 3 slice 1: the playlist view (`7717ea0`), then the documentation commit. |
| `phase1` | `0a25771` | The Phase 1 line, merged into `main`; history. |

No remote and no tag: nothing has been pushed, and the CI workflow has never run.

## What is built

**Phase 1, the skeleton.** `foo_ui_mdplay.dll` registers a `user_interface_v2`; the Rust side owns
one plain Win32 window (`mdplay_main_window`), paints the whole frame into a software bitmap and
blits it with one `SetDIBitsToDevice`. Toolbar (transport, playback order, volume, menu), seekbar
row, status bar with foobar2000's title format, placement in a `cfg_string`, DPI-aware, and a 200 ms
timer that runs only while a track plays, unpaused, in a visible window (D-011). Every foobar2000
call crosses the C ABI in `component/src/mdplay_abi.h`.

**Phase 2, slice 1: the layout tree** (D-013). `ui-rs/src/layout.rs`, pure and Win32-free: `Split`
(h/v, one fraction and one minimum logical-px size per child), `Tabs` (a stack of slots, one active)
and `Slot` (an element id), solved into rectangles, minimums respected, minimums that do not fit
shrunk together, `set_boundary` moving one divider. The versioned text format `(mdplay-layout 1 ...)`
with a parser that never panics. Each slot painted as a placeholder panel with the element's name, a
tab strip over the active slot, a split a hairline divider, splitters grabbed in a 5 px band and
dragged with both neighbours at their minimums. The layout is not saved and tabs take no click.

**Phase 3, slice 1: the playlist view** (D-014). The slot named `playlist` draws
`ui-rs/src/playlist.rs` instead of a placeholder:

- **Virtualised.** Only the rows a view of the slot shows are asked of foobar2000, and only the ones
  that changed are formatted again; a 10 000-item playlist formats 19 rows. Titles come from one
  title-format string, `%list_index%. %artist% - %title%`; the cache is bounded at 256 rows.
- **Marks.** The playing row is filled and marked with an `ACCENT` triangle, selected rows tinted,
  the focused row framed; an empty playlist says "The active playlist is empty.".
- **Input.** Click selects and focuses, double click also plays, the wheel moves three rows a notch,
  the overlay scrollbar drags, Up/Down/PageUp/PageDown/Home/End select and reveal, Enter plays. The
  list keys go to the playlist only after it has been clicked or scrolled; every other key still
  goes to foobar2000's shortcut manager.
- **The ABI.** `mdp_host_pl_count`, `pl_focus`, `pl_playing`, `pl_format_item`, `pl_selection`
  (one byte per item, for the window shown), `pl_select` and `pl_play`, all under `MDP_TRY`; two new
  events, `MDP_EV_PLAYLIST` (items changed, titles dropped) and `MDP_EV_SELECTION` (selection or
  focus, titles kept).
- Not built yet: playlist tabs and the playlist manager, drag and drop, the context menu, album
  grouping with the art column, inline search, columns beyond the one format string. The playing row
  is not scrolled into view by itself.

**Tests: 117** — 67 in `ui-rs/src/ui/tests.rs`, 27 in `ui-rs/src/layout/tests.rs`, 22 in
`ui-rs/src/playlist/tests.rs`, and the shot runner, which renders eighteen states.

## What was verified, and what was not

Verified on Windows on this machine, for this slice: `cargo fmt --all --check` clean; `cargo clippy
--release --workspace --all-targets -- -D warnings` clean; `cargo test --release --workspace` 117
passed; `tests/shots.ps1` wrote all eighteen PNGs and every state differs from every other of its
size; `scripts/build.ps1` built the DLL (2682 KB) and `scripts/check_dll.ps1` found no C++ runtime
import and `shared.dll` present. Frame time, warm paint into the bitmap: 0.79–0.93 ms for the three
new states, 1.41–1.96 ms for the heaviest existing ones.

In the testbed (`testbed/`, off-screen, silent, posted input only, never the owner's foobar2000),
with tagged silent WAVs added through `foobar2000.exe /add` (12, then 36, then 42 items): the rows
showed `01. Boards of Canada - Roygbiv` … with `%list_index%` numbering; a click on row 5 selected
and focused it; a double click on row 2 played it (title "Aphex Twin - Olson [mdplay]", status
`PCM | 1411 kbps | 44100 Hz | stereo`, the playing mark on that row); three wheel notches scrolled
to rows 10–27; End selected the last row and scrolled it into view; Enter played it; Up moved to the
row above; the scrollbar drag put the view back at the top; adding files from outside reached the
view (36 → 42 items); the toolbar's Play and Stop still start and stop playback. Idle CPU with the
playlist showing, stopped and off-screen: 0 ms of processor time over 20 s; private bytes 16.1 MiB
for the whole process.

Not verified:

- **Wine.** The Phase 1 Wine check (D-004) is still not done; nothing in this slice was run there.
- **DPI on a display.** 150% exists only as a rendered shot, not on a monitor.
- **Startup time and private memory added.** Still not measured against Default UI; the new work on
  the launch path is one count/focus/playing read and one window of titles.
- **A large playlist on a display.** 10 000 rows are covered by unit tests and 42 rows by the
  testbed; nothing in between was tried with a real mouse.
- **A key into a system shortcut.** Whether an arrow key with the playlist not holding the list keys
  reaches foobar2000's shortcut manager is covered by the existing ABI path, not by a live test.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | not measured |
| Private memory added | under 15 MiB | not measured |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | 0.79–1.96 ms warm paint per shot state at 100%, 1.96 ms at 150%, into the bitmap only, not the blit |
| CPU at idle | nothing while stopped, paused or minimized | 0 ms over 20 s stopped with the playlist showing, off-screen, silent (testbed); the playing timer is unchanged |
| Launch path | nothing scanned, loaded or fetched in `init` | no change: the default tree is built in code and the first window of playlist titles is formatted by foobar2000 |

## Known problems and open items

- **The layout is not saved.** Every start shows the default tree; a dragged splitter lasts until
  the window closes. The text format is ready for the `cfg_var`; layout persistence is being built
  on another branch.
- **Tabs are drawn, not switched.** Clicking a tab does nothing yet.
- **No elements yet except the playlist.** Album art, Now playing, Spectrum and Console are still
  placeholder panels.
- **The playlist shows one column.** The owner's columns, album grouping and the art column are not
  built; the playing row is not scrolled into view.
- **Small windows compress the layout.** When the minimums of a split do not fit they shrink
  proportionally; at 660x260 the tab stack is 52 px high. Only seen in the `narrow` shot.
- **`scripts/screenshot.ps1` needs Windows PowerShell.** Under PowerShell 7 its `Add-Type` cannot
  reference `System.Drawing`; run it as `powershell.exe -File scripts/screenshot.ps1 ...`, as
  `docs/CODE.md` says.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install: without it foobar2000 stops with
  "one or more of the installed components have been damaged", even with mdplay selected. Default UI
  stays as the way back.
- **Core dialogs** (Preferences, error popups) are real windows the component cannot move off-screen,
  so automated runs avoid opening them.
- **CI has never run.** The workflow is committed, but the repository has no remote.
- **`docs/PHASE1.md`** describes the always-on 200 ms poll; D-011 replaced it. That document is the
  record of Phase 1, not of what the code does now.

## Next

1. Playlist slice 2: the owner's columns (multiple format strings, widths), album grouping with the
   art column, the context menu from `contextmenu_manager`, drag and drop, and inline search.
2. Playlist tabs and the playlist manager over `playlist_manager`.
3. The saved layout (`cfg_var` + export file) and tab clicks, once `phase2-persist` lands.
4. Layout Editing Mode: replace, split, add tab, remove, move, copy-paste elements.
5. A menu bar built from `mainmenu_commands`, and a command palette over the same.

Before Phase 3 is called done: the Phase 1 Wine check, a first CI run once the repository has a
remote, and the startup and memory measurements.
