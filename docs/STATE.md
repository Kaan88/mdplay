# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-23 on `main`, after
`integ-phase2-3` was merged into it.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` now holds Phase 1, the releases
machinery, Phase 2's layout tree and saved layout, and Phase 3's first playlist view. The merge is
local until the owner pushes it. `integ-phase2-3` is merged and can be deleted. The pushed history
was scrubbed of personal data, so an older local clone has different hashes and must not be pushed.

## What is built

**Phase 1, the skeleton.** `foo_ui_mdplay.dll` (x64, static CRT) registers a `user_interface_v2`;
the Rust side owns one plain Win32 window (`mdplay_main_window`), paints the whole frame into a
software bitmap and blits it with one `SetDIBitsToDevice`. Toolbar (transport, order dropdown,
volume, menu), seekbar row, status bar with foobar2000's title format, window title, placement in a
`cfg_string` restored onto the nearest monitor, DPI-aware, and a 200 ms timer that runs only while a
track plays, unpaused, in a visible window (D-011). Every call crosses the C ABI in `mdplay_abi.h`.

**Phase 2: the layout tree and the saved layout** (D-014, D-015).

- `ui-rs/src/layout.rs`, pure and Win32-free: `Split` (h/v, one fraction and one minimum per child),
  `Tabs` (a stack of slots, one active) and `Slot` (an element id), solved into rectangles with
  minimums respected or shrunk together; `set_boundary` moves a divider and keeps both fractions in
  `[0, pair]`, so a drag to the end never saves a value `parse` refuses.
- The versioned text format `(mdplay-layout 1 ...)`: `to_text`, and `parse` (never panics; refuses
  bad form, version, ids, counts, numbers, depth and size), with `parse_or_default` behind it.
- Painting between the seekbar row and the status bar: slots, tab strips, hairline dividers, the
  divider under the pointer drawn 3 px in `ACCENT`, and the resize cursors. A divider's grab band
  wins over the element under it. A tab takes a press.
- The tree lives in its own `cfg_string` (GUID `7C41D2A6-…`), read by `App::new`. It is written when
  a divider drag that moved ends (or loses capture), and when a tab is chosen; nothing else writes.

**Phase 3, slice 1: the playlist view** (D-016).

- The slot named `playlist` draws foobar2000's active playlist, virtualised: only the selection and
  titles of the rows on screen are read, so a 100 000-item playlist costs what a ten-item one costs.
  Titles are `%list_index%. %artist% - %title%`, cached in a map bounded at 256.
- Marks for playing, selected and focused rows; click, double click, wheel, scrollbar drag and track
  press; Up/Down/Page/Home/End/Enter once the playlist has been clicked or scrolled. Only bare keys
  are list keys: with Shift, Ctrl or Alt held they stay foobar2000's shortcuts.
- Events re-read; nothing polls. A resize, DPI change, new layout, tab change, divider drag or a key
  that scrolls back to the focus re-reads at once, so a stopped window has no blank rows.

**Not built yet:** Layout Editing Mode, the menu bar and command palette, real elements in every
slot but `playlist`, playlist tabs, columns beyond the one format string, album grouping, inline
search, context menu and drag and drop.

**Tests: 146**: 88 in `ui-rs/src/ui/tests.rs`, 33 in `layout/tests.rs`, 24 in `playlist/tests.rs`,
and the shot runner's twenty-three states. Every fix has a test that fails with it reverted.

## Releases

On `main`, never run (D-013; the branch's layout and playlist decisions were renumbered D-014 to
D-016 when it was merged, so `main`'s published numbers stay as they were):

- **`CHANGELOG.md`** in Keep a Changelog form with `## Unreleased` and no version heading, so
  nothing is released. It describes Phase 1 only; Phases 2 and 3 are not in it yet.
- **`.github/workflows/release.yml`**: on a push to `main` that touches `CHANGELOG.md`, or
  `workflow_dispatch`. It reads the first version heading with `tools/changelog-notes.ps1`, builds
  and checks like `ci.yml`, packages `foo_ui_mdplay-<version>.fb2k-component` with `SHA256SUMS`,
  tags `v<version>` and publishes a GitHub release. `docs/CI.md` has the steps and the recovery.
- **The version lives in `CHANGELOG.md` only.** The DLL has no version resource.

## What was verified, and what was not

Verified on Windows for the merged tree: `cargo fmt --all --check` and `cargo clippy --release
--workspace --all-targets -- -D warnings` clean; `cargo test --release --workspace` 146 passed;
`tests/shots.ps1` wrote all twenty-three PNGs; `scripts/build.ps1` built the DLL (2700 KB) and
`check_dll.ps1` found no C++ runtime import. For the releases: both workflows parse as YAML,
`tools/test-changelog-notes.ps1` passes (39 checks), and every PowerShell step of both jobs was run
against a scratch repository with `gh` stubbed (29 checks).

Verified on the testbed (off-screen, silent, posted messages only) for `integ-phase2-3` before the
review fixes: a fresh start drew the shipped tree over 60 silent tagged items; a divider drag, a tab
click, resizes, a scrollbar-track press, wheel, click, double click, Down and Enter all behaved; a
playlist in a tab stack's second tab drew at once; the saved tree survived `stop-testbed.ps1` and a
restart. Phase 1's controls were checked there when it was built (`docs/PHASE1.md`).

Not verified:

- **The review fixes on the testbed.** The four fixes after the branch review (negative fraction,
  divider-drag reload, modified keys, scroll-only key) are unit-tested only; a real Shift+Down was
  never pressed. The DLL with them was built but not loaded.
- **Wine.** The Phase 1 check (D-004) is still owed, and nothing from Phases 2 and 3 ran there.
- **CI and the release.** No workflow has run: GitHub refuses to start the jobs because the
  account's Actions budget is used up. So the job graph, actions, runners and `gh release create`
  are unproven.
- **DPI and monitors.** Only 100% on one monitor; 150% exists as shots and unit tests only.
- **Startup time and private memory.** Not measured (see the budgets).
- **Large playlists on the testbed.** Unit-tested at 10 000 items; the testbed had 60.
- **`override_statusbar_text`**: implemented, never provoked by the core.
- **Placement restore**: checked in an on-screen run before test mode existed, not since.
- **Pixels.** Shots must render, differ and paint quickly; there is no pixel baseline.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | not measured; Phase 2 added one 211-byte `cfg_string` read and one 1.05 µs parse |
| Private memory added | under 15 MiB | not measured |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | 0.21–1.38 ms warm paint per state at 100%, 1.89 ms at 150%, into the bitmap only |
| CPU at idle | nothing while stopped, paused or minimized | stopped 0.08%, paused 0.04% of one core (`86f087e`); no timer or poll added since |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read and one bounded parse; nothing scanned or fetched |

## Known problems and open items

- **The release has never run**, and its second half cannot be undone in one step: the tag is pushed
  before `gh release create`, so a failure between them leaves a tag without a release, and the next
  push reports `nothing to release`. `docs/CI.md` has the recovery.
- **`CHANGELOG.md` does not mention Phases 2 and 3.** Add them under `## Unreleased` before the first
  release.
- **Tabs are mouse-only**: no keyboard, no reordering, no close button.
- **The layout is not a file**: not exported or imported, by decision (D-015).
- **Phase 1 gaps still open**: no menu bar, no tooltips; `show_now_playing` does nothing; `hide`
  minimizes. The playing row is not scrolled into view.
- **`docs/PLAN.md` ticks "CI" as done in Phase 1**, but no workflow has run (see above).
- **Small windows compress the layout**: minimums that do not fit shrink together; at 660x260 the
  tab stack is 52 px high.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install, even with mdplay selected.
- **Core dialogs** (Preferences, error popups) are real windows; automated runs avoid them.
- **`docs/PHASE1.md`** describes the always-on 200 ms poll that D-011 replaced; it is a record of
  Phase 1, not of what the code does now.

## Next

1. Run the merged build on the testbed: the review fixes, especially Shift/Ctrl/Alt with the list
   keys, and a divider drag while stopped.
2. The Phase 1 Wine check (D-004), now with Phases 2 and 3 included.
3. Phase 3, slice 2: the owner's columns, album grouping with an art column, and the right-click
   menu from `contextmenu_manager`.
4. Layout Editing Mode; then the menu bar from `mainmenu_commands` and a command palette.

Being worked on in other sessions: a native loudness meter and visualizer that runs in both mdplay
and Default UI (`foobar_plugin\NATIVE_METER_SCOPE.md`), and `docs/PANELS.md`, which plans lyrics,
artist info, covers and other panels and what goes into `markdown-shared-rs`.
The first release is the owner renaming `## Unreleased` in `CHANGELOG.md`, after the above.
