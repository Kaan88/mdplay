# State

Where mdplay stands: what `main` has, what is built, what is next, what is known to be wrong.
Rewritten in place, never appended to; under 150 lines. The plan is `docs/PLAN.md`, the choices are
`docs/DECISIONS.md`, the code map is `docs/CODE.md`. Written 2026-11-24 on `main`, with Phase 3
slice 2a (columns and album grouping) built.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`). `main` holds Phase 1, the releases
machinery, Phase 2's layout tree and saved layout, Phase 3's first playlist view and, from this
slice, its columns and album groups. Slice 2a is not pushed; pushing is the owner's. The pushed
history was scrubbed of personal data, so an older local clone has different hashes and must not
be pushed.

## What is built

**Phase 1, the skeleton.** `foo_ui_mdplay.dll` (x64, static CRT) registers a `user_interface_v2`;
Rust owns one Win32 window, paints it into a software bitmap and blits it with `SetDIBitsToDevice`.
Toolbar, seekbar row, status bar, window title, saved placement, DPI-aware, and a 200 ms timer only
while a track plays in a visible window (D-011). Every call crosses the C ABI in `mdplay_abi.h`.

**Phase 2: the layout tree and the saved layout** (D-014, D-015). `ui-rs/src/layout.rs`, pure:
splits, tab stacks and slots solved into rectangles; the versioned text `(mdplay-layout 1 ...)`
with a `parse` that never panics; dividers and tabs drawn and dragged; the tree in its own
`cfg_string`, written only when a drag that moved ends or a tab is chosen.

**Phase 3, slice 1: the playlist view** (D-016). The slot named `playlist` draws foobar2000's
active playlist, virtualised: only the rows on screen are read and formatted. Marks for playing,
selected and focused rows; click, double click, wheel, scrollbar drag and track press;
Up/Down/Page/Home/End/Enter once the playlist has been clicked or scrolled, bare keys only. Events
re-read; nothing polls.

**Phase 3, slice 2a: columns and album groups** (D-017, D-018).

- Default UI's stock five columns, the owner's own (their configuration has no custom ones):
  Playing, Artist/album, Track no, Title / track artist, Duration, fixed and flexible widths,
  right-aligned numbers, each cell clipped to its column and elided. Fixed in code, not stored.
- One `mdp_host_pl_format_row` call per visible row formats all four scripts;
  `mdp_host_pl_format_item` is gone.
- A header row above each album, keyed on `[%album artist% - ]['['%date%']' ]%album%`, its text
  formatted by the same code as the key. The shim builds the group starts on the main thread up to
  2000 items and on a below-normal worker above that (announced by `MDP_EV_GROUPS`), both through
  `metadb_v2::queryMulti_` and one state machine; the view maps them to rows with binary searches.
- While a build is pending the view keeps its headers if the count is unchanged; the top item stays
  put when the headers arrive. Headers are never selected, focused or played.
- Events lost to a borrowed app (playlist, groups, selection) are latched in `win.rs` and delivered
  on the next `sync_window`.
- The shim's arithmetic is in an SDK-free `pure.h`, tested by `pure_test.cpp`
  (`scripts/test-shim.ps1`, also a step of `ci.yml`'s component job).
- `MDPLAY_LOG_TIMING=1` (with `MDPLAY_LOG_FILE=<path>`) logs `ui_init` and each group build;
  `MDPLAY_GROUP_SYNC_MAX` moves the threshold for tests (`docs/CODE.md`).

**Not built yet:** the right-click menu (2b), the art column (2c), a column title bar, resizing,
sorting and editor, header click to select an album, collapsing, Layout Editing Mode, the menu bar
and palette, elements in the other slots, playlist tabs, inline search and drag and drop.

**Tests: 173**: 92 in `ui-rs/src/ui/tests.rs`, 33 in `layout/tests.rs`, 45 in `playlist/tests.rs`,
2 in `win.rs`, and the shot runner's twenty-eight states; plus the shim's `pure_test`. Every fix has
a test that fails with it reverted.

## Releases

Never run (D-013). `CHANGELOG.md` has `## Unreleased` and no version heading, so nothing is
released; it describes Phases 1 and 2 and slice 1, not 2a. `release.yml` and its recovery are in
`docs/CI.md`. The version lives in `CHANGELOG.md` only.

## What was verified, and what was not

Verified on Windows (2026-11-24): `cargo fmt --all --check` and `cargo clippy --release
--workspace --all-targets -- -D warnings` clean; `cargo test --release --workspace` 173 passed;
`tests/shots.ps1` wrote all twenty-eight PNGs; `scripts/test-shim.ps1` passed; `scripts/build.ps1`
built the DLL (2796 KB) and `check_dll.ps1` found no C++ runtime import.

Seen on the testbed (off-screen, silent, posted messages only):

- Headers and the five columns draw over real foobar2000 items, and each header reads as its key.
  Track no shows `?` for a file with no track number, as Default UI's stock column does.
- The groups are rebuilt after an `/add`.
- The worker path (`MDPLAY_GROUP_SYNC_MAX=0`) at 20 000 items: grouped, End reaches the last row,
  the window stays responsive.
- `stop-testbed.ps1` during and after a 20 000-item `/add` closed cleanly in 0.5 s (whether a build
  was in flight at that moment is not proven).
- The slice 1 review fixes: click then Down moves the focus, a posted Alt+Down (`WM_SYSKEYDOWN`) is
  ignored, Enter plays, a divider drag while stopped leaves the rows drawn, and the dragged
  divider survives a restart.

Not verified:

- **Shift and Ctrl with the list keys on Windows.** Posted messages cannot set `GetKeyState`; seen
  left alone only under Wine (D-019).
- **Regroup after a removal.** A posted Delete does not reach foobar2000's shortcuts.
- **A playlist switch during a worker build**, and the new playlist's groups winning.
- **A tag over 1023 bytes of multibyte text** on the testbed (WAV INFO tags are ASCII); bound by
  `pure_test` only.
- **The first header shown when the groups arrive under the view**: unit-tested only.
- **Wine.** One run of slice 2a (D-019): painting, fonts, input, playback and the saved layout
  work; resize and placement from the X side with no window manager did not. The full check is the
  roadmap's last goal, under a real window manager.
- **CI and the release.** No workflow has run: GitHub refuses to start the jobs because the
  account's Actions budget is used up.
- **DPI and monitors.** Only 100% on one monitor live; 150% exists as shots and unit tests only.
- **Memory added over Default UI.** Not measured; only mdplay's own private bytes are.
- **`override_statusbar_text`** never provoked; **placement restore** not checked since test mode;
  no pixel baseline.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | shim's `ui_init` (the first paint not included), cold, 3 starts each: empty playlist 5.6–6.3 ms; 2000 items persisted 10.5–16.2 ms (group pass 4.75–4.99 ms on the main thread, 1.50 ms warm); 20 000 persisted 10.1–17.1 ms (pass 38–43 ms on the worker, off the main thread); 20 000 forced onto the main thread 24.70 ms (pass 13.78 ms). No figure from before this slice: the line is new |
| Private memory added | under 15 MiB | not measured against Default UI; mdplay's testbed at 20 000 items: 12.9 MiB private stopped, 21.5 MiB playing |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | new states, warm paint: `playlist-columns` 1.02 ms, `playlist-grouped` 1.05, `-scrolled` 1.10, `-narrow` 0.45, `-150` 2.34; the older states 0.21–1.38 ms (1.89 at 150%) when last recorded; into the bitmap only |
| CPU at idle | nothing while stopped, paused or minimized | `measure.ps1`, 45 s per state, 20 000 items: stopped 0.03%, paused 0.07%, stopped minimized 0.00%, playing 0.90%, playing minimized 0.45% of one core; no timer or poll added |
| Launch path | `init` creates a window and paints once | plus one `cfg_string` read, one bounded parse, and one group pass (main thread up to 2000 items) or a handle snapshot (above) |

## Known problems and open items

- **`CHANGELOG.md` does not mention slice 2a.** Add it under `## Unreleased` before the first
  release.
- **The release has never run**; its tag is pushed before `gh release create` (recovery in
  `docs/CI.md`).
- **A change between the first load and `on_init` that keeps the item count** (a tag edit, an
  in-place replace) is not seen by the groups: the headers show the old text until the next change
  (D-018).
- **A build whose completion could not be posted** stays pending until the next change (D-018).
  **Page Up/Down move a page of items**, more than a screen of rows when headers show.
- **Partial info** completing without a playlist `on_items_modified` would leave a merged group
  until the next change. Not checked.
- **Tabs are mouse-only** (no keyboard, reordering or close button); **the layout is not a file**,
  by decision (D-015); **small windows compress the layout** (at 660x260 the tab stack is 52 px).
- **Phase 1 gaps still open**: no menu bar, no tooltips; `show_now_playing` does nothing; `hide`
  minimizes; the playing row is not scrolled into view. `docs/PLAN.md` ticks "CI" in Phase 1,
  but no workflow has run.
- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install, even with mdplay selected. **Core
  dialogs** (Preferences, error popups) are real windows; automated runs avoid them.
- **`docs/PHASE1.md`** describes the always-on 200 ms poll that D-011 replaced; it is a record.

## Next

1. Phase 3, slice 2b: the right-click menu from `contextmenu_manager`, drawn by mdplay (the owner
   chose an own-drawn menu over the native one).
2. Slice 2c: an album art column through `album_art_manager_v2`, loaded off the main thread.
3. Layout Editing Mode; then the menu bar from `mainmenu_commands` and a command palette.
4. Last: the Wine check of everything (D-019), with a window manager.

Being worked on in other sessions: a native loudness meter and visualizer for mdplay and Default UI
(`foobar_plugin\NATIVE_METER_SCOPE.md`), and `docs/PANELS.md`, which plans the other panels.
The first release is the owner renaming `## Unreleased` in `CHANGELOG.md`, after the above.
