# State

Where mdplay stands: what `main` has, what this branch adds, what is built, what is next, what is
known to be wrong. Rewritten in place, never appended to; under 150 lines. The plan is
`docs/PLAN.md`, the choices are `docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written
2026-11-23, on branch `integ-phase2-3` (Phase 2 and Phase 3 slice 1 merged).

## Branches

| Branch | Head | What it is |
|---|---|---|
| `main` | `9044886` | Phase 1: the component, window, toolbar, status bar, placement, the shot runner, D-011's timer, CI, docs. `conventions` is at the same commit. |
| `phase2-layout` | `c96d074` | `main` plus the layout tree, its solver and text format, drawing and dragging it. |
| `phase2-persist` | `24622ee` | `phase2-layout` plus tab clicks and the saved layout (D-014). |
| `phase3-playlist` | `8c947ea` | `phase2-layout` plus the playlist view (D-015), its ABI, silent tagged WAVs. |
| `integ-phase2-3` | this branch | Both, merged by hand, with the fixes below and the documentation rewritten. |

No remote and no tag: nothing has been pushed, and the CI workflow has never run.

## What is built

**Phase 1, the skeleton.** `foo_ui_mdplay.dll` registers a `user_interface_v2`; the Rust side owns
one plain Win32 window (`mdplay_main_window`), paints the whole frame into a software bitmap and
blits it with one `SetDIBitsToDevice`. Toolbar, seekbar row, status bar with foobar2000's title
format, placement in a `cfg_string`, DPI-aware, and a 200 ms timer that runs only while a track
plays, unpaused, in a visible window (D-011). Every call crosses the C ABI in `mdplay_abi.h`.

**Phase 2: the layout tree and the saved layout** (D-013, D-014).

- `ui-rs/src/layout.rs`, pure and Win32-free: `Split` (h/v, one fraction and one minimum logical-px
  size per child), `Tabs` (a stack of slots, one active) and `Slot` (an element id), solved into
  rectangles with minimums respected or shrunk together; `set_boundary` moves a divider;
  `element_rect`/`element` finds an element's own area; `tab_at` hit tests a strip.
- The versioned text format `(mdplay-layout 1 ...)`: `to_text`, and `parse` (never panics; refuses
  bad form, version, ids — including the same element twice — counts, numbers, depth and size) with
  `parse_or_default` behind it for anything unreadable.
- Painting between the seekbar row and the status bar: each slot draws its element, a tab stack a
  strip over the active slot (hovered tab in `HOVER`/`TEXT`), a split a hairline divider, the divider
  a pointer is on drawn 3 px in `ACCENT`; the `SizeWe`/`SizeNs` cursor. A press takes the divider's
  grab band first inside the main area, so it can be grabbed where the playlist reaches it, then the
  point's own hit, then a tab when nothing was hit. A tab takes the press.
- The tree lives in its own `cfg_string` (GUID `7C41D2A6-…`) through `mdp_host_layout_get/set`, read
  by `App::new` through `parse_or_default`. It is written on a divider drag that moved — on the
  button-up, and also when the drag's capture is lost after it moved (Alt+Tab), because the divider
  stays where it was dragged — and on a tab that was chosen. Hover, a pointer move, a press that
  moved nothing and a start write nothing. Export/import to a file is not built.

**Phase 3, slice 1: the playlist view** (D-015).

- The slot named `playlist` draws foobar2000's active playlist, virtualised: `Playlist::load` asks
  for the count, focus and playing item, then only the selection and titles of the rows on screen (19
  at 1100x700); a 100 000-item playlist costs what a ten-item one costs. Titles are
  `%list_index%. %artist% - %title%` through foobar2000's formatter, cached in a map bounded at 256
  and trimmed *before* a window is formatted, so a long scroll never blanks the rows on screen.
- Marks: the playing row filled with `PLAYING` and an `ACCENT` triangle, selected rows tinted 16%
  `ACCENT`, the focused row framed in `ACCENT`; a click selects and focuses at once (an overlay the
  next read clears) and asks foobar2000 to match; a double click also plays, unless on the scrollbar;
  wheel, scrollbar drag and a press in the track; Up/Down/Page/Home/End/Enter once clicked.
- Events: `MDP_EV_PLAYLIST` drops the formatted titles, `MDP_EV_SELECTION` only re-reads; nothing
  polls and nothing subscribes to `on_items_modified_fromplayback`. A resize or DPI change, a new
  layout and a tab that comes to the front re-read at once, so a stopped window has no blank rows.

**Not built yet:** Layout Editing Mode (replace, split, add tab, remove, move, copy-paste), the menu
bar and command palette, real elements in every other slot, playlist tabs, columns beyond the one
format string, album grouping, inline search and drag and drop.

**Tests: 142** — 85 in `ui-rs/src/ui/tests.rs`, 32 in `layout/tests.rs`, 24 in `playlist/tests.rs`,
and the shot runner's twenty-one states. Every fix below has a test that fails with it reverted.

## What was verified, and what was not

Verified on Windows on this machine: `cargo fmt --all --check` clean; `cargo clippy --release
--workspace --all-targets -- -D warnings` clean; `cargo test --release --workspace` 142 passed;
`tests/shots.ps1` wrote all twenty-one PNGs and every state differs from every other of its size.
The shots were looked at: `layout-default` (album art placeholder left, the playlist right showing
"The active playlist is empty." where its placeholder used to be, the Now playing / Spectrum /
Console strip below), `layout-tab-hover` (Playlist active and its empty message, Album art filled
`HOVER`), `layout-tab-click` (Console active, its panel "Console"), `playlist-tab` (a tab stack's
second tab clicked: 26 rows at once, playing mark on row 2, focus frame on row 4),
`playlist-selection` (playing mark, three selected rows, focus frame), `playlist-many` (rows 181-199
after a wheel scroll, scrollbar thumb). `scripts/build.ps1` built the DLL (2700 KB) and
`check_dll.ps1` found no C++ runtime import.

Verified on the testbed (off-screen, silent, posted messages only, never the owner's install):

- A fresh start drew the shipped tree over five `/add` runs of the silent tagged WAVs: 60 items, 18
  rows visible, foobar2000's own titles, its selection and focus.
- A posted drag of the vertical divider from client x 271 to 511 moved it; a click on the Console tab
  made it active; resizing to client 1100x700 and 1084x861 left every visible row drawn, including
  rows never yet on screen. A press low in the scrollbar track jumped the view to rows 42-60, all
  titled, with no drag follow-up.
- A wheel scroll moved six rows; a click selected and focused row 46; a posted double click played
  row 49 (title, status bar and playing mark followed); two Downs moved the focus to row 51 and Enter
  played it; Stop showed "Playback stopped." and "mdplay", Play started again.
- `stop-testbed.ps1` closed it cleanly; `config.sqlite` then held, in `configStrings` under
  `cfg_var.7C41D2A6-…`, `(split h 0.47160664 150 0.5283934 240 …` and `(tabs 2 …)`; a restart drew
  the divider at 511 with the Console tab active. `Get-Process foobar2000` afterwards showed none.

Not verified:

- **Wine and a DPI display.** The Phase 1 Wine check (D-004) is still not done and nothing in Phases
  2–3 was run there; 150% exists only as rendered shots and unit tests, not on a monitor.
- **A playlist inside a tab, on the testbed.** The shipped tree has no tab holding the playlist and
  layout editing does not exist yet: the `playlist-tab` shot and its unit test are the evidence.
- **Startup time, private memory and CPU at idle.** Still not measured. The launch path gained one
  `cfg_string` read (211 bytes for the shipped tree) and one 1.05 µs parse in the release build,
  against a 50 ms budget; that is not `mdp_ui_init` to first frame. Idle cannot have moved: no timer
  or poll was added, and the playlist reads only on events and on a press or a resize (D-011).
- **Playlist size beyond 60 rows.** Unit-tested at 10 000 items; no large playlist went through the
  testbed.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | not measured; one 211 byte cfg_string read and one 1.05 µs parse added (`8de55ff`) |
| Private memory added | under 15 MiB | not measured |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | 0.21–1.38 ms warm paint per state at 100%, 1.89 ms at 150%, into the bitmap only, not the blit |
| CPU at idle | nothing while stopped, paused or minimized | unchanged from Phase 1 (stopped 0.08%, paused 0.04% of one core) by construction: no new timer, no polling |
| Launch path | `init` creates a window and paints once; nothing is scanned, loaded or fetched | one `cfg_string` read and one bounded parse; no file, no scan, no fetch |

## Known problems and open items

- **Tabs are mouse-only.** A press chooses one; no keyboard, no drag to reorder, no close button.
- **Most elements are placeholders**, every slot but `playlist`; one column and no album grouping, art
  column, inline search, context menu or drag and drop; the playing row is not scrolled into view.
- **The layout is not a file.** Not exported or imported, by decision (D-014).
- **Small windows compress the layout.** When the minimums of a split do not fit, they shrink
  proportionally instead of the window growing or the pane disappearing; at 660x260 the tab stack is
  52 px high. By design, but the look was only seen in the `narrow` shot.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install: without it foobar2000 stops with
  "one or more of the installed components have been damaged", even with mdplay selected.
- **Core dialogs** (Preferences, error popups) are real windows the component cannot move off-screen,
  so automated runs avoid opening them.
- **CI has never run.** The workflow is committed, but the repository has no remote.
- **`docs/PHASE1.md`** describes the always-on 200 ms poll; D-011 replaced it, so that document is the
  record of Phase 1, not of what the code does now.

## Next
1. Phase 3, slice 2: the owner's columns, album grouping with an art column, and the right-click menu
   from `contextmenu_manager`.
2. Layout Editing Mode: replace, split, add tab, remove, move, copy-paste elements, and what a
   finished edit saves (D-014 already writes a changed tree).
3. A menu bar built from `mainmenu_commands`, and a command palette over the same.
4. Export/import of the layout text, if the owner wants it: a file next to the profile, then a new
   decision.

Before Phase 2 and 3 are called done: the Phase 1 Wine check, a first CI run once the repository has
a remote, and the startup and memory measurements this branch could not make.
