# State

Where mdplay stands: what `main` has, what this branch adds, what is built, what is next, what is
known to be wrong. Rewritten in place, never appended to; under 150 lines. The plan is
`docs/PLAN.md`, the choices are `docs/DECISIONS.md`, the code map is `docs/CODE.md`.

Written 2026-11-23, on branch `phase2-layout`.

## Branches

| Branch | Head | What it is |
|---|---|---|
| `main` | `9044886` | Phase 1 merged: the component, its window, toolbar, status bar and placement; 43 unit tests, the shot runner, D-011's timer, CI, docs. `conventions` is at the same commit. |
| `phase2-layout` | this branch | `main` plus Phase 2 slice 1: the layout tree, its solver and text format (`07b3482`), drawing it and dragging its splitters (`2d694de`), and four shots for it (`0816e8d`), then the documentation commit. |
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
- Not built yet: the layout is not saved (no `cfg_var`, no export file), tabs take no click, there
  is no editing mode and no element yet (the panels are placeholders).

**Tests: 78.** 55 in `ui-rs/src/ui/tests.rs`, 22 in `ui-rs/src/layout/tests.rs`, and the shot
runner, which renders fifteen states.

## What was verified, and what was not

Verified on Windows on this machine, for this slice: `cargo fmt --all --check` clean;
`cargo clippy --release --workspace --all-targets -- -D warnings` clean; `cargo test --release
--workspace` 78 passed; `tests/shots.ps1` wrote all fifteen PNGs and every state differs from every
other of its size. The four new shots were looked at: `layout-default` (the shipped tree, album art
left, playlist over a Now playing/Spectrum/Console stack right), `layout-splitter-hover` (the first
divider drawn 3 px in `ACCENT` with the resize cursor state), `layout-splitter-drag` (the same
divider 140 px right, the columns resized), `layout-tabs` (one tab stack filling the area, second tab
active).

Not verified:

- **A live window.** This slice ran no foobar2000 and no testbed; the component was not built and
  the cursor, the drag and the repaint behaviour were not seen with a real mouse. They are unit
  tested over the fake host only.
- **Wine.** The Phase 1 Wine check (D-004) is still not done; nothing in this slice was run there.
- **DPI on a display.** 150% exists only as a rendered shot, not on a monitor.
- **CPU at idle.** No testbed run was made this slice and the figure was not re-measured; the
  reason it cannot move: no timer was added, and solving runs only from a paint or a pointer move.
- **Startup time and private memory.** Still not measured.
- **Persistence.** Nothing is read from or written to foobar2000 yet, so a drag is lost on exit.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | not measured |
| Private memory added | under 15 MiB | not measured |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | 0.22–1.61 ms warm paint per shot state at 100%, 2.22 ms at 150% (the layout states 0.98–1.61 ms), into the bitmap only, not the blit (`0816e8d`) |
| CPU at idle | nothing while stopped, paused or minimized | unchanged from Phase 1 (stopped 0.08%, paused 0.04% of one core) by construction: no new timer, no polling (`2d694de`) |
| Launch path | nothing scanned, loaded or fetched in `init` | no change: the default tree is built in code, nothing is parsed at startup |

## Known problems and open items

- **The layout is not saved.** Every start shows the default tree; a dragged splitter lasts until
  the window closes. The text format is ready for the `cfg_var` and export step.
- **Tabs are drawn, not switched.** Clicking a tab does nothing yet; the active tab comes from the
  tree, which nothing but the default and the tests sets today.
- **No elements yet.** Every slot is a placeholder panel with its name; the playlist, album art and
  the rest arrive in Phases 3–5.
- **Small windows compress the layout.** When the minimums of a split do not fit, they shrink
  proportionally instead of the window growing or the pane disappearing; at 660x260 the tab stack is
  52 px high. By design, but the look was only seen in the `narrow` shot.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install: without it foobar2000 stops with
  "one or more of the installed components have been damaged", even with mdplay selected. Default UI
  stays as the way back.
- **Core dialogs** (Preferences, error popups) are real windows the component cannot move off-screen,
  so automated runs avoid opening them.
- **CI has never run.** The workflow is committed, but the repository has no remote.
- **`docs/PHASE1.md`** describes the always-on 200 ms poll; D-011 replaced it. That document is the
  record of Phase 1, not of what the code does now.

## Next

1. Phase 2, the saved layout: store the tree in a `cfg_var` through the shim, read it on `init`,
   write it on `WM_EXITSIZEMOVE`/shutdown, and an export/import file. Then tick the PLAN item.
2. Tab clicks: make the strip choose the active slot, with a repaint and no idle cost.
3. Layout Editing Mode: replace, split, add tab, remove, move, copy-paste elements.
4. A menu bar built from `mainmenu_commands`, and a command palette over the same.

Before Phase 2 is called done: the Phase 1 Wine check, a first CI run once the repository has a
remote, and the budget measurements this slice could not make.
