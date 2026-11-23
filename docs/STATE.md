# State

Where mdplay stands: what `main` has, what this branch adds, what is built, what is next, what is
known to be wrong. Rewritten in place, never appended to; under 150 lines. The plan is
`docs/PLAN.md`, the choices are `docs/DECISIONS.md`, the code map is `docs/CODE.md`.

Written 2026-11-23, on branch `phase2-persist`.

## Branches

| Branch | Head | What it is |
|---|---|---|
| `main` | `9044886` | Phase 1 merged: the component, its window, toolbar, status bar and placement; 43 unit tests, the shot runner, D-011's timer, CI, docs. `conventions` is at the same commit. |
| `phase2-layout` | `c96d074` | `main` plus Phase 2 slice 1: the layout tree, its solver and text format (`07b3482`), drawing it and dragging its splitters (`2d694de`), four shots for it (`0816e8d`), then documentation. |
| `phase2-persist` | this branch | `phase2-layout` plus Phase 2 slice 2: tab clicks and the saved layout (`8de55ff`), then the documentation commit. |
| `phase1` | `0a25771` | The Phase 1 line, merged into `main`; history. |

No remote and no tag: nothing has been pushed, and the CI workflow has never run.

## What is built

**Phase 1, the skeleton.** `foo_ui_mdplay.dll` registers a `user_interface_v2`; the Rust side owns
one plain Win32 window (`mdplay_main_window`), paints the whole frame into a software bitmap and
blits it with one `SetDIBitsToDevice`. Toolbar (transport, playback order, volume, menu), seekbar
row, status bar with foobar2000's title format, placement in a `cfg_string`, DPI-aware, and a 200 ms
timer that runs only while a track plays, unpaused, in a visible window (D-011). Every foobar2000
call crosses the C ABI in `component/src/mdplay_abi.h`.

**Phase 2, slice 1: the layout tree** (D-013).

- `ui-rs/src/layout.rs`, pure and Win32-free: `Split` (h/v, one fraction and one minimum logical-px
  size per child), `Tabs` (a stack of slots, one active) and `Slot` (an element id); solved into
  rectangles, minimums respected, minimums that do not fit shrunk together; `set_boundary` moves one
  divider.
- The versioned text format `(mdplay-layout 1 ...)`: `to_text`, `parse` (never panics; refuses bad
  form, version, ids, counts, numbers, depth and size) and `parse_or_default`.
- Painting between the seekbar row and the status bar: each slot a placeholder panel with the
  element's name, a tab stack a strip over the active slot, a split a hairline divider.
- Input: a divider is grabbed in a 5 px band, shows the `SizeWe`/`SizeNs` cursor via `WM_SETCURSOR`,
  highlights in `ACCENT`, and drags with both neighbours kept at their minimums. Hover and drag
  repaint only when the thing under the pointer changed; no timer was added.

**Phase 2, slice 2: tab clicks and the saved layout** (D-014).

- A tab in a tab stack is hit tested (`Solved::tab_at`) and takes the press: `Layout::set_active`
  moves the index and the panel shows that slot. A tab under the pointer is filled `HOVER` and its
  text goes `TEXT`; hovering repaints only when the tab under the pointer changes. No keyboard yet.
- The tree lives in its own `cfg_string` (GUID `7C41D2A6-…`) through `mdp_host_layout_get/set`.
  `App::new` reads it through `parse_or_default`, so a missing, truncated or unreadable tree is the
  shipped one. It is written only when the tree changed: the button-up of a divider drag that moved,
  and a tab that was chosen; a click on the divider without a move, a cancelled drag, a hover, a
  pointer move and a start write nothing.
- Export/import of the layout text to a file is not built: it is not needed to survive a restart.

**Not built yet:** Layout Editing Mode (replace, split, add tab, remove, move, copy-paste), the menu
bar and command palette, any element (every slot is a placeholder panel).

**Tests: 96.** 67 in `ui-rs/src/ui/tests.rs`, 28 in `ui-rs/src/layout/tests.rs`, and the shot
runner, which renders seventeen states.

## What was verified, and what was not

Verified on Windows on this machine, for this slice: `cargo fmt --all --check` clean; `cargo clippy
--release --workspace --all-targets -- -D warnings` clean; `cargo test --release --workspace` 96
passed; `tests/shots.ps1` wrote all seventeen PNGs and every state differs from every other of its
size. The two new shots were looked at: `layout-tab-hover` (the second tab of a three-tab stack
filled, the first still showing) and `layout-tab-click` (the third tab clicked, active, its content
panel now "Console"). `scripts/build.ps1` built the DLL (2678 KB) and `check_dll.ps1` found no C++
runtime import.

Verified on the testbed (off-screen, silent, posted messages only, never the owner's install):

- A fresh start drew the shipped tree; a posted drag of the vertical divider from client x 271 to
  511 (240 px) moved it and drew it 3 px in `ACCENT` while hovered.
- `stop-testbed.ps1` closed it cleanly; `testbed\profile\config.sqlite` then held the tree as plain
  ASCII: `(mdplay-layout 1 (split h 0.47160664 150 0.5283934 240 (slot album-art) …))`.
- A restart drew the divider at 511 again.
- A posted click on the third tab (`Console`) made it active and its panel show "Console"; the
  profile then held `(tabs 2 …)`, and a further restart drew that tab active.
- Every testbed instance was closed; `Get-Process foobar2000` afterwards showed none from this
  checkout's `testbed\` (another agent's testbed in `..\mdplay-wt-playlist` was left alone).

Not verified:

- **Wine.** The Phase 1 Wine check (D-004) is still not done; nothing in this slice was run there.
- **DPI on a display.** 150% exists only as rendered shots and unit tests, not on a monitor.
- **Startup time and private memory.** Still not measured. The launch path gained one `cfg_string`
  read (211 bytes for the shipped tree) and one parse: 1.00 µs a parse in the release build, printed
  by the shot runner, against a 50 ms budget. That is not a measurement of `mdp_ui_init` to first
  frame.
- **CPU at idle.** Not re-measured this slice; it cannot move: no timer or poll was added, and the
  only new work is one config read at start and one config write per finished change (D-011).
- **A keyboard for tabs.** Not built; the strip is mouse-only.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | not measured; one 211 byte cfg_string read and one 1.00 µs parse added (`8de55ff`) |
| Private memory added | under 15 MiB | not measured |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | 0.23–1.72 ms warm paint per state at 100%, 2.26 ms at 150% (the six layout states 0.98–1.72 ms), into the bitmap only, not the blit |
| CPU at idle | nothing while stopped, paused or minimized | unchanged from Phase 1 (stopped 0.08%, paused 0.04% of one core) by construction: no new timer, no polling |
| Launch path | `init` creates a window and paints once; nothing is scanned, loaded or fetched | one `cfg_string` read and one bounded parse of the layout text; no file, no scan, no fetch |

## Known problems and open items

- **Tabs are mouse-only.** A press chooses one; there is no keyboard, no drag to reorder and no
  close button.
- **No elements yet.** Every slot is a placeholder panel with its name; the playlist, album art and
  the rest arrive in Phases 3–5.
- **The layout is not a file.** It is not exported or imported, by decision (D-014); sharing a layout
  between machines would need that step.
- **Small windows compress the layout.** When the minimums of a split do not fit, they shrink
  proportionally instead of the window growing or the pane disappearing; at 660x260 the tab stack is
  52 px high. By design, but the look was only seen in the `narrow` shot.
- **`screenshot.ps1` needs Windows PowerShell.** Its `Add-Type` references `System.Drawing`, which
  does not compile under PowerShell 7 (`List<>` and `Bitmap` not found); run it with
  `powershell.exe -File scripts\screenshot.ps1 …`.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install: without it foobar2000 stops with
  "one or more of the installed components have been damaged", even with mdplay selected. Default UI
  stays as the way back.
- **Core dialogs** (Preferences, error popups) are real windows the component cannot move off-screen,
  so automated runs avoid opening them.
- **CI has never run.** The workflow is committed, but the repository has no remote.
- **`docs/PHASE1.md`** describes the always-on 200 ms poll; D-011 replaced it. That document is the
  record of Phase 1, not of what the code does now.

## Next

1. Layout Editing Mode: replace, split, add tab, remove, move, copy-paste elements, and what a
   finished edit saves (D-014 already writes a changed tree).
2. A menu bar built from `mainmenu_commands`, and a command palette over the same.
3. Phase 3: the playlist view, virtualised, with foobar2000's columns and title format.
4. Export/import of the layout text, if the owner wants it: a file next to the profile, then a new
   decision.

Before Phase 2 is called done: the Phase 1 Wine check, a first CI run once the repository has a
remote, and the startup and memory measurements this branch could not make.
