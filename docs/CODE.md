# Code

Where the code is, what it is pinned to, and how to build, test, look at, measure and install it.
What is on the branch is `docs/STATE.md`; how each part is built is `docs/DESIGN.md`.

Commands are run from the repository root in PowerShell unless a step changes directory. The scripts
are the ones in `scripts/` and `tests/`; the names and arguments below are theirs.

## The tree

| Path | What it holds |
|---|---|
| `component/` | The C++ shim (MSVC, foobar2000 SDK). `src/ui.cpp` the `user_interface_v3` (D-057), `src/host.cpp` the SDK wrappers, callbacks and album groups, `src/mdplay_abi.h` the C ABI, `src/pure.h` the shim's SDK-free arithmetic and `src/pure_test.cpp` its test program (not in the DLL), `src/dui.cpp` and `src/dui.h` the Default UI elements mdplay hosts (catalogue, instances, their saved configurations), `src/vis.cpp` and `src/vis.h` the visualizer's reads of the audio heard (D-144), `src/tap.cpp` and `src/tap.h` "mdplay tap", the pass-through DSP and its ring (D-149), `src/timing.h` the timing sink, `foo_ui_mdplay.vcxproj`, `Directory.Build.targets` (static CRT, `/MT`). |
| `ui-rs/` | The Rust staticlib `mdplay-ui`, its own `[workspace]`. `win.rs` the window and messages, `ui.rs` state, toolbar geometry, painting and input, `layout.rs` the layout tree and its text format with `layout/edit.rs` (the tree edits), `layout/dock.rs` (drop zones and drag handles) and `layout/history.rs` (undo), `playlist.rs` the playlist element with `playlist/columns.rs` (the column model and its geometry), `playlist/rows.rs` (the row map) and `playlist/view.rs` (the grouping presets and their saved text, D-059), `ui/plhead.rs` the column header's sorting and menu with `ui/plhead_tests.rs` (D-058), `ctxmenu.rs` the right-click menu's cascade of levels with `ctxmenu/tests.rs`, `art.rs` album art decoding, fitting and the thumbnail cache with `art/tests.rs`, `ui/edit.rs` Layout Editing Mode in the window, `ui/tests.rs`, `layout/tests.rs`, `layout/edit/tests.rs`, `layout/dock/tests.rs`, `layout/history/tests.rs` and `playlist/tests.rs` the unit tests, `ui/shots.rs` the shot runner, `host.rs` safe wrappers of the C ABI plus a fake host, `lib.rs` the exported `mdp_ui_*` (`mdp_ui_art_decode` the one called off the main thread), `theme.rs` the colours and the `Skin` each paint reads, `look.rs` the saved look and its dialog's rows with `look/tests.rs`, `ui/lookform.rs` the Look dialog in the window, `ui/caption.rs` the title bar mdplay draws with `ui/caption_tests.rs`, `ui/frost.rs` the backdrop behind the bars with `ui/frost_tests.rs`, `ui/find.rs` type-to-find in the playlist with `ui/find_tests.rs`, `ui/rowdrag.rs` dragging rows and dropped files with `ui/rowdrag_tests.rs`, `playlists.rs` foobar2000's playlists and the geometry of their tabs and manager with `playlists/tests.rs`, `ui/pltabs.rs` the tabs and the manager in the window with `ui/pltabs_tests.rs`, `ui/cmdpal.rs` the command palette over the main menu with `ui/cmdpal_tests.rs`, `ui/dui.rs` foobar2000's Default UI elements hosted in the layout's panes with `ui/dui_tests.rs`, `ui/shade.rs` the popups' shadows over them with `ui/shade_tests.rs` (D-267), `vispro/` the visualizer's analysis (`fft.rs`, `bands.rs`, `loudness.rs`, `truepeak.rs`, `dr.rs`, `engine.rs`, `worker.rs`, each with its `tests.rs`; `signal.rs` the test signals, D-141 to D-144), `spectrum.rs` the visualizer's levels and motion with `spectrum/tests.rs`, `spectrum/view.rs` its views, `spectrum/spectrogram.rs` and `spectrum/settings.rs` (each with tests), `ui/vis.rs` when it reads and paints with `ui/vis_tests.rs`, `ui/vismenu.rs` its menu and hover readout (D-147), `frameclock.rs` the frame clock's thread with `frameclock/tests.rs`, `ui/seek.rs` the seek bar's run between reads and its row painted alone (D-043), `ui/panes.rs` the Album art and Now playing panes with `ui/panes_tests.rs` (D-076). |
| `scripts/` | `fetch_sdk.ps1`, `build.ps1`, `check_dll.ps1`, `testbed.ps1`, `install.ps1`, `start-testbed.ps1`, `stop-testbed.ps1`, `post.ps1`, `screenshot.ps1`, `testbed-resize.ps1`, `measure.ps1`, `test-wavs.ps1`, `test-shim.ps1`; `seed/config.sqlite` (the profile that selects mdplay). |
| `tests/` | `shots.ps1`, the shot runner's wrapper. |
| `ui-rs/tests/fixtures/art/` | Six small cover pictures (JPEG colour, wide and greyscale, an RGBA PNG, a truncated JPEG, a WebP) embedded by the art tests, the fake host and the shots; its `README.md` says how they were made. |
| `tools/` | The release's scripts: `changelog-notes.ps1` reads `CHANGELOG.md` for the version, the notes and whether anything is due; `test-changelog-notes.ps1` is its self-test. |
| `mockup/` | Not the component: its own workspace, `cargo run --release`. Compiles mdplay's modules from `ui-rs/src` against the shared crates at the same pin as `ui-rs`, with a fake shim (`shim.rs`), forks of `ui.rs`, `win.rs` and `ctxmenu.rs` (changes marked `MOCKUP:`), the new shared pieces in `extras.rs` and the styles in `style.rs`. `mockup/html` is the look's HTML prototype (D-024): plain HTML and script, no build, served with `python -m http.server`. See its `README.md`. |
| `docs/` | `STATE.md`, `PLAN.md`, `DECISIONS.md`, `DESIGN.md`, `CODE.md`, `CI.md`, `PHASE1.md` (the first phase as it was built, history), `COMMITS.md` (old commit IDs), `screenshots/`. |
| `CHANGELOG.md` | The versions, newest first, and the release notes: the first `## <x.y.z>` heading is the release. See `docs/CI.md`. |
| `archive/standalone/` | The first mdplay, a player with its own audio engine and Slint UI. History; it does not build the component. |
| `dist/` | Build output: `foo_ui_mdplay.fb2k-component`. Ignored. |
| `testbed/` | The throw-away foobar2000 the scripts make. Ignored. |
| `component/third_party/`, `component/build/`, `ui-rs/target/` | The SDK, MSVC output, Cargo output. Ignored. |

The component's DLL goes to `component\build\Release\x64\foo_ui_mdplay.dll`.

## Pins and toolchain

| What | Pinned to |
|---|---|
| Rust | 1.99.1, `x86_64-pc-windows-msvc` (`README.md`, and `RUST_TOOLCHAIN` in `.github/workflows/ci.yml`). There is no `rust-toolchain` file: the installed toolchain is used, and this checkout has 1.99.1. |
| Rust edition | 2024 (`ui-rs/Cargo.toml`). |
| markdown-shared-rs | `mdshared-text`, `mdshared-ui` and `mdshared-app` at `0c39faaa06efab1d620fba6bc70399148600c7bd` in both workspaces. mdplay opts out of the default DirectWrite glyph rasteriser (D-151). The tray and Look form opt-ins are in D-152, D-153 and D-255. |
| serde_json | `ui-rs` pins `=1.0.157` for LRCLIB records. See D-272 for the cost and transport. |
| windows-sys | `ui-rs` uses `0.101.0` (D-260). The OLE file-drop bridge enables `Win32_System_Com_StructuredStorage` for its existing medium type and release function. `mockup/` and the toolkit still use `0.59`. |
| Rust target settings | `ui-rs/.cargo/config.toml`: target `x86_64-pc-windows-msvc`; `rustflags = ["-C", "target-feature=+crt-static", "--cfg", "windows_raw_dylib"]` — the static CRT to match `/MT` on the C++ side, and raw-dylib so the MSVC link needs no import library directory. |
| Release profile | `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "unwind"` (D-007: the component must not abort foobar2000). |
| C++ | MSVC, Release x64 only. `build.ps1` picks the toolset: `v145` for MSVC 14.5x, else `v143`; `-PlatformToolset` overrides it. |
| foobar2000 SDK | `component/third_party/foobar2000_sdk` (ignored), put there by `fetch_sdk.ps1`: it keeps an existing copy; else copies from `-From` or the sibling `foobar_plugin` checkout; else downloads `SDK-2026-10-01.7z` (`-Version`) into a fresh temporary folder, checks the archive against a pinned SHA-256 and unpacks it with Windows' own `tar.exe`. `-From none` skips the local copy, so only the download runs; CI does not pass it — `build.ps1` calls the script with no arguments and the default local path does not exist on a runner, so the download is what CI gets. `-Dest` is refused if it exists, is not empty and holds no `foobar2000\SDK\foobar2000_SDK.vcxproj` (a half-made copy must be deleted, or a new `-Dest` given). |

Move the shared pin in all three dependency lines in each manifest. Review toolkit changes,
run both mdplay workspaces' checks, compare shots and prepare the toolkit catalogue update.

## Build

```powershell
.\scripts\build.ps1              # incremental
.\scripts\build.ps1 -Clean       # rebuild everything from scratch
```

Prerequisites: Rust 1.99.1 with the MSVC target, Visual Studio with the C++ x64 tools (`vswhere`
looks for `Microsoft.VisualStudio.Component.VC.Tools.x86.x64`), and PowerShell. The SDK is fetched
on the first run.

`build.ps1` runs `fetch_sdk.ps1`, then `cargo build --release` in `ui-rs/`, then MSBuild on
`component/foo_ui_mdplay.vcxproj` (`/p:Configuration=Release /p:Platform=x64`), then packages
`dist\foo_ui_mdplay.fb2k-component` with the DLL under `x64\` so an x86 foobar2000 ignores it.
Cargo and MSBuild use `ui-rs/target` by default. If `CARGO_TARGET_DIR` is set, both use it;
a relative path is resolved from `ui-rs/`.
Debug is not offered: a Debug MSBuild configuration would mix `/MTd` with the release Rust lib.

`scripts/check_dll.ps1` runs `dumpbin /dependents` on the DLL, fails if anything imports the C++
runtime (`msvcp*`, `vcruntime*`, `concrt*`, `vccorlib*`, `ucrtbase`, `api-ms-win-crt*`), and fails if
`shared.dll` is not imported (D-007). It fails with a clear message when there is no Visual Studio
with the C++ tools to take `dumpbin` from.

## Unit tests, fmt and clippy

```powershell
cd ui-rs
cargo fmt --all --check
cargo clippy --release --workspace --all-targets -- -D warnings
cargo test --release --workspace --no-fail-fast
```

The tests need no foobar2000 and no window: `host.rs` has a fake of the shim, `ui.rs` has no Win32
calls, and `layout.rs`, `playlist/columns.rs` and `playlist/rows.rs`, `ctxmenu.rs`, `art.rs` and `layout/edit.rs`, `dock.rs` and `history.rs`
are pure. The Lyrics tests use invented text, temporary files and an HTTP fake restricted to
IPv4 loopback. Run them with `cargo test --release lyrics`. The fake implements the GET ABI,
so these tests exercise URL construction and reply handling independently of the SDK client.
Use `cargo test --release artwork` for service, size, cache, matching and file
tests and `cargo test --release gallery` for pane and deadline tests. The service tests
route requests to a loopback server. The native admission and cancel checks live in
`component/src/pure_test.cpp`. The lists below cover the main files.

`cargo test --release listening` covers the profile, artist and biography workers,
loopback HTTP, cancellation and consent. `ui/listening.rs` handles the pane and
`listening.rs` handles the replies. Use `cargo test --release columnedit` for the
form and `cargo test --release rating` for row input and persistence. The fake in
`host.rs` supplies the extension bits, compiler and action recorder. The SDK-free
shim tests exercise full command paths. Manually check installed and missing
components, English menu paths and actual field updates in a Windows testbed.

`ui-rs/src/ui/tests.rs` covers the volume curve and its wheel, seek math and
drags, `fmt_time`, the order list and dropdown, popup keys and clicks, `cancel_drag` (a cancelled
drag keeps and saves what it moved to), status override and title, layout at several sizes and at
150%, the timer rules, the layout area (divider hover and cursor, drag from the centre and off it,
minimums, no repaint without a change, tab stacks, tab hover and click, and what is saved and when
it is), the playlist in the window (a click selects and focuses, a double click plays but not on
the scrollbar, the wheel scrolls, the list keys move/select/play and go to foobar2000 until the
playlist is clicked, a scrollbar press reads the rows it jumped to, a resize and a DPI change read
the rows that came into view, a tab or a layout that newly shows the playlist reads its rows at
once, the scrollbar drags, an event drops edited titles, `MDP_EV_GROUPS` regroups and keeps the
cells, a click or a double click on a header selects and plays nothing, Down steps over a header
onto the next album, Page Up/Down moving a page of rows and landing on an item with both ends and
an empty list, a short page inside one album, Shift moving nothing, a new track followed only when
the row before it was on screen or the preference is on — never for an info change, a repeat, a stop,
a removal onto the old index, a held view or a file drag's marker — and `show_now_playing`
activating, centring, switching nothing while held and dropping a request on a scroll), the
right-click menu in the app (what a right press selects, what the release
asks for, Shift for the full menu, the menu key at the focused row, a right press elsewhere closing
and reopening, what closes and releases it: a choice, Esc, a press outside, a playlist or selection
change, deactivation, a resize or new scale, an older menu's run or close doing nothing), album art in the window (`MDP_EV_ART` installs and
repaints, a lost event costs a load, a DPI change asks at the new size, a click or right press on a
pad row selects nothing), Layout Editing Mode (entering and leaving, the banner moving the
layout down, the playlist taking no presses or keys but the wheel, the layout menu instead of
foobar2000's, its contents and disabled rows, each command saving once and recording one step,
a refused edit saving nothing, cut and paste, dragging a chip or a tab onto a side, a drop on
nothing or on itself, a tab press that never moves choosing the tab, Esc and a lost capture
cancelling, Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z, the banner's buttons, the reset question, a
divider drag recorded only when it changed something and put back by Esc, undo and redo inert
while a drag is held, what closes the layout menu, leaving forgetting everything, and the name
chips (D-055): opaque in every state on page and bar, the same grip, measured to their names
and hit only there, inside the pane's frame at 150%, the band keeping the first album header and
the playlist's tabs clear of them, the scroll kept on leaving; the hover lit only under the
pointer and repainting only on a change, found again on entering, after an edit, undo, resize,
release, Esc or lost capture, held while the layout menu is open and found again by every close
of it, the active tab kept whole on entering and on a resize, the tabs on the chip's middle,
lighting nothing while a pane, divider, volume, seek or scrollbar
drag is held or Look or the palette is open, nor after the pointer left) and painting every state.

In `ui-rs/src/layout/edit/tests.rs`: replace, insert on every side and as a tab
(halving inside a split of the same direction, wrapping otherwise, a pane in a stack meaning the
stack), remove (collapsing, merging, the active tab following its slot, the last refused, a
zero sum reset), move (each side, as a tab onto a slot and onto another stack, out of a stack,
no-ops refused), saved trees that are valid but not normalised, the depth and node limits, and a
seeded sequence of edits from five starting trees checking every invariant.

In `ui-rs/src/layout/dock/tests.rs`: the chips and tab handles of the default
layout, a chip's width and minimum, the five zones with their previews, the 25% boundary, the
tie order, distance relative to the pane, a divider and points outside, a pane dropped on
itself, stacks holding the dragged element (the active one included), and a stack of one.

In `ui-rs/src/layout/history/tests.rs`: order, record clearing redo, empty sides,
clear, the depth cap, and the byte cap on both sides, at exactly 1 MiB and for one oversized
newest entry.

In `ui-rs/src/layout/tests.rs`: fractions, minimums, dividers, tab strips and their
hit test, the active tab, an element finding its own area, the default layout, drag clamping, the
text format's round trip, and its refusal of malformed input, of a repeated element id, of trees
too deep, of trees with too many nodes, and of oversized text.

In `ui-rs/src/ctxmenu/tests.rs`: rows becoming a tree and malformed lists refused,
separators folded, disabled, checked and empty popups, the tab shortcut hint, access keys and
`&&`, the dwell and the lit parent, clicks, the keys, placement at the window edges and of
submenus, a steady repaint, and leaving the window.

In `ui-rs/src/playlist/tests.rs`: the visible-row window, row hit testing through the
scroll, clamping, that only on-screen rows are formatted and kept (and that a long scroll past the
cache limit leaves the visible rows titled), the selection window, a failed selection read that is
not an empty playlist, the click's own selection, the scrollbar and its drag, an item index outside
the playlist, and that the marks, the partly scrolled row and the empty state are drawn; and, for
the columns and groups, the column spans with their minimum and their cut, right alignment,
`split_cells` on malformed replies, one host call per row, the row map and the maps it refuses,
that only the headers on screen are formatted and the groups are read once per change, pending
groups (flat with no map, the old headers kept at the same count, nothing asked until the event),
the scroll limit counting headers, revealing an album's first item with its header, the top item
kept and the first header shown when the groups arrive, the selection read for items rather than
rows, a header never drawn selected, a map built for another count, a cell cut on a character, and
that `host.rs`'s event numbers and limits match `mdplay_abi.h` (D-050's `MDP_EV_TRACK_INFO` among
them); and, for album art, pad rows after
a short album and not a long one, rows and groups across the pads, a press on a pad selecting
nothing, the column only in a grouped view wide enough for it, a cover drawn below its header and
cut at the list's top, requests only for albums on screen and at most eight a load, an album
without art asked once, and a scale change asking at the new size.

In `ui-rs/src/ui/rowdrag_tests.rs` for a file drag (D-051): files over a row, a header
(and below the rows), and over an empty playlist each showing the marker where the drop would insert
them, the marker taken away on a leave or a drop, and a drop landing where its marker showed. And 8
more of the drop target alone in `win.rs` over a fake `IDataObject`: what it answers
`QueryInterface`, a drag taken only when it carries files the source offers and the app takes, the
marker a drag over the rows sets and the drop that uses it, a medium that is not a shared handle
carrying no names, a refusal leaving no marker, the reference count freeing the target once,
`RegisterDragDrop`'s own reference given back, and an `OleInitialize` that answered `S_FALSE` undone
at destroy.

In `ui-rs/src/art/tests.rs`: a colour, a wide and a one-channel JPEG and an RGBA PNG
decoded and fitted, a truncated JPEG and a WebP refused, a JPEG over the pixel bound refused from
its header, a panicking decoder being no art, `fit` keeping the aspect and never enlarging, the box
filter's averages and its refusals, transparent pixels adding no colour, and the cache: eviction by
bytes and recency, missing entries, asking once per size, installing what is finished, and
forgetting every job.

In `ui-rs/src/win.rs`: an event the borrowed app could not take is latched and
delivered once it is free, the dwell timer, `WM_CONTEXTMENU` read in client pixels, Shift with the
menu key, only two timers ever started, a key that closed a menu not repeating into the list, and
the menu released when an event arrives outside a handler. One is in `host.rs`: a failed row read or
an unknown kind refuses the menu. One more test is the shot runner below.

The shim tests run independently of the foobar2000 process and Cargo.

```powershell
.\scripts\test-shim.ps1
```

It finds Visual Studio as `build.ps1` does, builds `component\src\pure_test.cpp` with
`cl /std:c++20 /EHsc /W4 /WX` into `component\build\pure_test\`, runs it, and fails on a compile
error or a non-zero exit. Its checks bind `pure.h`: the UTF-8 cut, row packing, the group starts and
the group state machine (an out-of-date completion, an info-only change during a build, a failed
build). It also builds `tap_callsite_test.cpp`, which includes the real `tap.cpp`
against SDK stand-ins, and `vis_callsite_test.cpp`, which compiles the actual
reader, seek, prepare, PCM and close functions extracted from `vis.cpp` against
stand-ins. These programs are not in the vcxproj or the DLL.
The script also builds `dui_appearance_test.cpp` with the SDK's GUIDs and Win32 GDI
to exercise the production font routing, notifications, handle lifetime and lazy allocation.

fmt and clippy must be clean before a push; CI fails on either.

The off-screen art regression runs from `tests/art-testbed.ps1 -Source <portable-program-copy>`
after the production build. The runner builds a separate fixture DLL and starts two portable
sessions. Synthetic extractors exercise five-second covers, saturated leases, lost replies,
a cover arriving after the 60-second lost-delivery check, cancellation and timer cleanup. A fresh startup checks slow covers
taken by the Rust playlist after asynchronous grouping and measures whether a persistent error
stops generating work. To compare a reverted scheduler,
pass `-HostSource` pointing to its host.cpp in a checkout with matching headers.
The Windows component CI job provisions the program files from the pinned x64 installer.

## Shots

```powershell
.\tests\shots.ps1                        # into ui-rs\target\shots
.\tests\shots.ps1 -Out <dir>
```

The wrapper reads the names from `NAMES` in `ui-rs/src/ui/shots.rs`, sets `MDPLAY_SHOTS_DIR`, runs
`cargo test --release shots -- --nocapture` in `ui-rs/`, then checks that every named PNG exists, is
a PNG and is not empty. There is no pixel comparison: fonts differ between machines.

There are 431 states. The 66 `listening-*` shots pair normal and light 150%
renderings. They cover disabled, missing user, unknown, offline, empty and loading
notes, Profile rankings and recent listens, Playing with and without biographies,
Love and Unlove, settings, all six rating values, both editor pages and validation
errors, a changed draft on close, local playback details, rejected access
and a refused Love.
They use invented content and no live requests.

`playlist-tag-clear` and its light 150% counterpart show the
confirmation before clearing mixed values. `playlist-view-limit` and
`look-dialog-preset-limit` show the two size warnings.
The SDK-free checks exercise a format increase with under one packet left below the
64 MiB PCM cap, archive wrappers, grouping notifications and drag index adjustment.
The Rust window tests simulate lost capture and close during a target's drop.
The 16 `artwork-*` pictures include the disabled save command
on a back cover in both themes.
Bright, dim, missing lyrics, button hover, menu, replace and switches each have a
light 150% counterpart. The `lyrics-*` shots include timed and plain text, empty and
searching panes, both themes, the commands, alternative versions and the Look switch.
`NAMES` is the full list. The other shots include
`stopped`, `playing`, `seek-drag`,
`volume-drag`, `paused`, `order-open`, `menu-open`, `status-override`, `narrow`, `scale-150`,
`long-title-hour`, `layout-default`, `layout-splitter-hover`, `layout-splitter-hover-h`,
`layout-splitter-drag`, `layout-tabs`, `layout-tab-hover`, `layout-tab-click`, `playlist-empty`,
`playlist-many`, `playlist-scrollbar-drag`, `playlist-selection`, `playlist-tab`,
`playlist-columns`, `playlist-grouped`, `playlist-grouped-scrolled`, `playlist-grouped-narrow`,
`playlist-grouped-150`. A new visible state goes into both `NAMES` and the test. The
test prints the warm paint time of each state and fails at 100 ms, and prints the time of 100 parses
of the shipped layout tree (the one thing the launch path adds, D-015).

`layout-default` is the shipped tree with the playlist drawing its rows (or its empty message) where
the placeholder used to be; `layout-tab-hover` and `layout-tab-click` show a whole-area tab stack with
the pointer on a tab and with another tab chosen; `layout-splitter-hover-h` the horizontal divider
between the playlist and the tab stack hovered. The playlist states: `playlist-empty` the playlist
in a tab stack with the empty message, `playlist-many` five hundred rows scrolled down with the
scrollbar thumb, `playlist-scrollbar-drag` the same rows with the thumb held mid-drag,
`playlist-selection` a playing mark on one row, three selected rows and the focus
frame, and `playlist-tab` the playlist's tab clicked in a stack of three, its rows drawn at once.
The columns and groups: `playlist-columns` 40 flat rows in the five columns at 1100x700 (numbers
right-aligned, a playing row, a selected and focused row); `playlist-grouped` six albums of ten
under their headers (one album with no date, one track with a guest artist), with a playing row, a
selection of three and the focus; `playlist-grouped-scrolled` the same scrolled 13.5 rows, a header
mid-view and the top row cut; `playlist-grouped-narrow` at 660x420, the flexible columns at their
minimum, cells elided and the right columns cut; `playlist-grouped-150` `playlist-grouped` at
150%; the column header (D-058 to D-060): `playlist-head-light` on Light, `playlist-head-150` at 150%
sorted by Track no descending, `playlist-sorted-asc` and `-desc` a click and a second click on Title
/ track artist, `playlist-sort-locked` the status bar's note for a locked playlist,
`playlist-column-width-guide` and `playlist-column-order-guide` the active drag guides at 150%,
`playlist-columns-arranged` the saved width and order with the sort arrow on its original column,
`playlist-tag-selected` the selected raw tag, `playlist-tag-menu` the toolkit's edit menu,
`playlist-tag-mixed` the mixed selection placeholder, `playlist-tag-unwritable` the refused edit,
`playlist-tag-needs-properties` the note for an unlisted field with multiple values,
`playlist-tag-open-light-150`, `playlist-tag-mixed-light-150` and
`playlist-tag-unwritable-light-150` the open, mixed and refused states in Light at 150%,
`playlist-tag-batch-500` the narrow Track no editor with a 500-track count,
`playlist-head-menu` the header's menu with Group by open, `playlist-group-none`, `-album`,
`-artist`, `-directory` and `-date` each preset over the six albums (Grouper's undated album a
blank group by date), `playlist-streams` a radio playlist of made-up streams with no header band,
`playlist-streams-mixed` an album before them; `layout-edit-menu-group` the layout menu's Group by; `playlist-page-down` PageDown from the first row, the focus a page of rows down (the headers
taken too) and the view scrolled with it. The grouping shots cover the expanded artist and
album hierarchy (`grouping-artist-album`), its collapsed artist (`grouping-artist-collapsed`),
an album with disc subheaders (`grouping-album-disc`) and a collapsed disc
(`grouping-disc-collapsed`). Custom labels appear in `grouping-custom-headers`, with the script
editor and its edit menu in `grouping-custom-editor` and `grouping-custom-edit-menu`. The shot
runner also times expanded and folded views of 100,000 tracks at 100% and 150%. The review shots cover the script-size error, keyboard focus on a closed header, and a hidden selection tint.
`playlist-now-playing` `show_now_playing` with the
playing row scrolled out of sight, its row centred under its album's header (D-050). The
right-click menu: `playlist-menu` opened by a right click, the row under it selected and Sort
lit with no submenu yet (a check mark, a disabled row, rules, a shortcut hint, arrows, no
underlines); `playlist-menu-submenu` Utilities and its ReplayGain open, both parents lit;
`playlist-menu-keyboard` opened by the Menu key at the focused row, the first item lit and the
access keys underlined; `playlist-menu-edge` near the bottom-right corner, hanging left of and
above the pointer, Sort's submenu opening on the left; `playlist-menu-full` the Shift menu in a
small window, scrolling; `playlist-menu-150` `playlist-menu` at 150%. Album art: `playlist-art`
three albums at 1100x700, a square cover, a wide one letterboxed and a greyscale one, the short
albums padded so the next header sits below the cover, and the playing mark in the cells;
`playlist-art-scrolled` the same scrolled so the first cover is cut at the list's top;
`playlist-art-pending` the covers still loading, the column blank; `playlist-art-150`
`playlist-art` at 150%. Drag and drop: `playlist-drag` the two selected tracks of Low's album held
over Nadia Reid's sixth, the marker below it; `playlist-drop-marker` files dragged from Explorer
over the upper half of a row, the marker above it (D-051); `playlist-drop-marker-end` below the last
row of a flat list, the marker under it; `playlist-drop-marker-empty` files over an empty playlist,
the marker at its top; `playlist-drop-marker-150` the first at 150%; `playlist-drop-marker-light`
the same on Light. Layout Editing Mode: `layout-edit` the banner, the accent frames, the
chips and the tabs; `layout-edit-menu` the layout menu on the playlist with Split right open;
`layout-edit-drag` Album art held over the right half of the tab stack, the preview shown;
`layout-edit-confirm` the reset question in the banner; `layout-edit-150` `layout-edit` at 150%;
`layout-edit-light` and `layout-edit-150-light` the mode on the light scheme, its solid labels
above the unobscured first album header, at 100% and 150%; `layout-edit-chip-hover` the pointer
tinting the Playlist chip;
`layout-edit-chip-entry` the pointer resting on the Album art chip as the mode is entered, that
chip tinted with no move; `layout-edit-strip` thirty playlists, the second active, with the solid
Playlist chip occupying its own space before the first tab, the tabs' text on the chip's line;
`layout-edit-strip-end` the same with Mix 29 of 30 active, scrolled back whole into the strip
narrowed by the chip.
Saved layouts and panes (D-070 to D-072): `layouts-menu` the banner's Layouts menu, two saved, the
layout shown checked, Save as... lit; `layouts-name` its name asked in the banner, Replace since
the name is taken; `layouts-name-taken` a rename to another's name refused, the field kept; `layouts-name-menu` the
field's edit menu by a right press, a lone caret, Select all lit;
`layouts-delete` the delete question; `layouts-import-refused` a file that is not a layout said in
the banner; `panes-menu` ☰ > Panes, Album art hidden (unchecked); `pane-hidden` the layout with
it hidden; `pane-hidden-tab` the stack with Spectrum hidden, two tabs.
The command palette (D-038): `palette` open over a playing playlist, `palette-query` narrowed by
"play", `palette-edit-menu` the query box's edit menu opened by a right press (Cut and Copy greyed
with nothing selected, D-053), `palette-light`, `palette-150`.
Hosted elements (D-039; the shots have no foobar2000, so a pane shows what stands in for its
element): `dui-editing` Layout Editing Mode over a layout with a Peak meter and a Console, each pane
named while its element is hidden; `dui-missing` a slot whose element is not installed and one
that could not be made; `dui-edit-menu` the layout menu's Replace with open on Playback
visualisation, foobar2000's elements grouped as foobar2000 groups them; `dui-backdrop-menu` the
layout menu of a hosted element's pane, "Show backdrop" checked (D-268).
`backdrop-window-hosted-glass` and `-light-150` the waveform minibar's background over the playlist
with Mica on the whole window, as see-through as the playlist, and below it an element with its
backdrop turned off (D-265, D-269).
Menus, tooltips and the tabs by keyboard (D-063 to D-065), ten states: `menubar-radio`
Playback's Order submenu, Shuffle (tracks) with the radio dot beside Stop after current's check;
`menubar-radio-none` the same with no order chosen, its labels at the plain lead, no mark column
(D-090);
`tip-button` the Next button's tip; `tip-tab` a playlist's cut name whole under its tab;
`tip-stack-tab` Now playing whole under its tab in a narrow stack; `tip-cell` a cut title whole
under its cell (700x500); `focus-ring-playlists` the ring on the active playlist tab after Tab;
`focus-ring-stack` Tab again and Right, Spectrum chosen and ringed; `tip-head` Artist/album cut by
the column header in a 300 px window, whole under it; `tip-status` the playing track's line cut by the
playlist's total in a 500 px window, whole above the status bar. `seek-tip` the seek bar's time
under the pointer at a third of a playing track, in the tip's bubble under the bar (D-131);
`playlist-single-tab` the tab strip over the one playlist, with the layout menu's "Hide tabs with
one playlist" unchecked (D-132). `order-open` shows the dot too.
`playlist-grouped` shows the column empty (its albums have no art), and
`playlist-grouped-narrow` has none (too narrow for it and the columns).
The visualizer (D-141 to D-149), twenty states fed generated audio through the fake host: `spectrum` the default (48 bars, the loudness column with 8 s of a track measured, the caps held above the bars), `-light`, `-cards`, `-150`, `-still` (stopped: caps on the floor, no figures), `spectrum-peaks` D-040's L and R meters in the column, `spectrum-partial` a seek in the middle (I, LRA and DR muted with a tilde), `spectrum-psr-grid` 80 bars, the grid, the PSR and true-peak badge and a target line at -14 LUFS, `spectrum-note` before DSP asked for with no tap in the chain, `spectrogram` 12 s of a log sweep over the track (the sweep a straight rising line, the track's tones flat lines), `spectrogram-spek`, `-fire`, `-ice`, `-mono` its palettes, `spectrogram-light`, `spectrogram-150`, `spectrum-menu` the pane's menu by a right click, `spectrum-hover` the readout over the 440 Hz bar, `spectrogram-hover` over the picture.

Run without `MDPLAY_SHOTS_DIR`, the test still renders every state, checks that no two frames of the
same size are identical, and writes nothing.

The `backdrop-soft-drop` and `backdrop-soft-closing` shots show half-opacity on acrylic
with Cards and the Soft drop entrance. To trace clock deliveries from the release unit
harness, set `MDPLAY_MOTION_TIMINGS=1` and run
`cargo test --release dropdown_opacity_progresses -- --nocapture` in `ui-rs`.
Each sample contains elapsed milliseconds, animation opacity and the alpha sent to
the compositor. The separate paint times exclude the window blit. With the variable
unset, the regression test advances the same scene at exact 60 Hz deadlines.

For the overlay paint budget, set `MDPLAY_OVERLAY_TIMINGS=1` and run
`cargo test --release overlay_paint_timings -- --nocapture` from `ui-rs` on an idle
machine after other builds finish. Use `MDPLAY_OVERLAY_TIMINGS=edit-menu` to time
just that case. It renders off-screen and reports warm whole-frame paint for the picker, a
toolbar tooltip, a Look field edit menu and the command palette at 100% and 150% DPI.
Each case measures 121 warm frames. The picker sweep holds the rest of Look at its
default and includes the original style and shadow settings used on main. At default
Shadows and 150% DPI, the picker median and both the field edit menu and command
palette's 95th percentiles must stay under 8 ms.
The test acquires the shared toolkit shadow lock before timing the batch so
the reported wall time excludes other tests' paint-lock waits.

The typed visualizer range shots show the Look form's fields
(`visualizer-range-fields`), an inverted range (`visualizer-range-error`), a
clamped endpoint (`visualizer-range-clamped`), and the spectrum drawn with custom
frequency and level ranges (`spectrum-custom-range`).
`visualizer-range-pending-clamp` shows a clamp awaiting a valid pair and
`visualizer-range-too-narrow` shows the minimum-span error.
`spectrum-above-nyquist` shows the unavailable-frequency note;
`spectrum-dense-bars` shows 256 bars; `spectrum-last-dense-bar` isolates the
last bar in a narrow plot and `spectrum-dense-hover` shows its readout.

## The testbed

mdplay is never tried on a foobar2000 that is in use (D-009). Every run in foobar2000 happens in
`testbed\`: a copy of the **program** files of an install (the profile is not copied), with a fresh
profile in which mdplay is already selected.

```powershell
.\scripts\testbed.ps1                      # from Desktop\foobar2000 into testbed\
.\scripts\testbed.ps1 -Source <install>    # another foobar2000 install to copy (x64, 2.26+)
.\scripts\testbed.ps1 -Dest testbed-std -NoSeed   # a default-UI testbed for comparison
```

`-Dest` must be strictly inside the repository, must not overlap the source, and is only deleted if
it carries the `.mdplay-testbed` marker. The script writes `portable_mode_enabled`, copies
`scripts/seed/config.sqlite` into `profile\` (unless `-NoSeed`) so mdplay is the selected module,
and writes `test_silent.wav`: 60 s, stereo, 44100 Hz, amplitude 0, so automated runs are inaudible.
`foo_ui_std.dll` is kept on purpose (see `docs/STATE.md`); `-RemoveDefaultUI` exists only to show
why.

### Running it without disturbing anyone

```powershell
$id = [int](.\scripts\start-testbed.ps1)     # prints the pid; sets MDPLAY_TEST_OFFSCREEN for it
.\scripts\stop-testbed.ps1                   # always, before reporting
```

`start-testbed.ps1` refuses a directory without the marker, clears a stale `profile\running`, starts
`foobar2000.exe` hidden with `MDPLAY_TEST_OFFSCREEN=1`, waits 5 s and prints the process id. With
that variable set the window is created at -32000,-32000 with `SW_SHOWNOACTIVATE`, is never brought
to the foreground, and neither reads nor writes the saved placement (D-010).

`stop-testbed.ps1` posts `WM_CLOSE` (which runs foobar2000's Exit) to every foobar2000 whose exe is
the testbed's, waits 8 s, and force-kills as a last resort. It only ever touches a process whose exe
is strictly inside the repository.

Driving and looking at it — posted window messages only, no synthetic input, no cursor, no focus:

```powershell
.\scripts\post.ps1 -ProcessId $id -X 416 -Y 23          # click, client px
.\scripts\post.ps1 -ProcessId $id -X 450 -Y 23 -Wheel 1 # one wheel notch
.\scripts\post.ps1 -ProcessId $id -X 271 -Y 350 -Drag -DragX 511 -DragY 350  # press, move in steps, release
.\scripts\post.ps1 -ProcessId $id -Close                # WM_CLOSE
.\scripts\post.ps1 -ProcessId $id -Key -Vk 0x0D         # WM_KEYDOWN
.\scripts\post.ps1 -ProcessId $id -Raw 0x215 -Wp 0 -Lp 1  # any message verbatim
.\scripts\testbed-resize.ps1 -ProcessId $id -Width 1116 -Height 739   # client 1100x700 at 100%
.\scripts\screenshot.ps1 -ProcessId $id -Out docs\screenshots\shot.png
```

`post.ps1` finds the window by class (`mdplay_main_window`) in that process. `testbed-resize.ps1`
finds it the same way and gives it a new size with `SetWindowPos` (no move, no activate), so `WM_SIZE`
arrives as it does from a resize by hand; `-Width 1116 -Height 739` is a 1100x700 client at 100%.
`screenshot.ps1` uses
`PrintWindow` on the largest visible window of the process — or the largest of those whose title
matches `-TitleLike` — so it works off-screen, and writes a PNG. Run `screenshot.ps1` with Windows
PowerShell (`powershell.exe -File scripts\screenshot.ps1 ...`): its `Add-Type` references
`System.Drawing`, which does not compile under PowerShell 7 (`List<>` and `Bitmap` are not found).

Playback for a testbed can also be started from the command line, without sending anything to the
window — **only for a testbed that is already running off-screen**, started with
`start-testbed.ps1` as above:

```powershell
.\testbed\foobar2000.exe /play .\testbed\test_silent.wav    # /pause and /stop too
```

`/play` goes to whichever instance owns that profile, so first confirm the instance you started is
still alive and its exe is the testbed's own — exactly the check in `scripts/measure.ps1`. Running
`.\testbed\foobar2000.exe` by itself, with no such instance, starts a visible, unguarded foobar2000
on the desktop, which is what rule 7 forbids.

### Checking the saved layout (D-015)

The layout is saved when a drag ends or a tab changes, so it can be checked end to end: start the
testbed, drag a divider with `-Drag`, take a screenshot, `stop-testbed.ps1`, start it again and take
another. The divider comes back where it was left. foobar2000 2.26 keeps `cfg_var` values in
`profile\config.sqlite`, and the tree sits in it as plain ASCII: after a clean exit
`[Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("testbed\profile\config.sqlite"))` holds
`(mdplay-layout 1 ...)` with the dragged fractions and the active tab index.

### Checking the playlist (D-016)

To give the playlist rows to show, write silent WAVs that carry tags and `/add` them to the running
instance (also no window is touched):

```powershell
.\scripts\test-wavs.ps1                        # 12 tagged, silent 2 s WAVs in testbed\tracks
.\testbed\foobar2000.exe /add .\testbed\tracks\*.wav
```

`-Albums <n>` splits the tracks into `n` runs of consecutive tracks, each its own album
(`Test Album 1`, ...) with one artist, so album grouping has real groups to draw; without it every
track is on `Test Album` with cycling artists, which makes nearly one group per track.

```powershell
.\scripts\test-wavs.ps1 -Count 12 -Albums 3    # three albums of four tracks
```

`-Covers` (with `-Albums 2` or more) puts each album in its own folder and writes a `cover.jpg`
beside some of them: a coloured square, a wide one, a 3000x3000 one (the slow decode) and a
greyscale one; the rest have none. Add them with `/add .\testbed\tracks\*\*.wav`.

```powershell
.\scripts\test-wavs.ps1 -Count 24 -Albums 6 -Covers
```

They are digital silence, so a run is inaudible. Each is two seconds long, so playback moves on by
itself; take a shot within a second of starting one. `/add` of the same path adds it again, which
is how a playlist gets long enough to scroll.

Coordinates at 100% in a wide window, from `docs/PHASE1.md` and `layout()`: transport buttons centred
at x = 27, 63, 99, 135, 171, 207, y = 23; order dropdown x 240..390; volume x 408..528 (its groove is
inset 8, so the drawn track is 416..520); seekbar y 46..76; menu button x = client width - 27. The
default layout's playlist slot at 1100x700 is x 276..1100, y 76..494, one row 22 px, so row `i` is
centred at y = 87 + 22·`i` in a flat playlist (a grouped one has a header row above each album's
first track, so count rows, not items); its scrollbar is the last 12 px of that slot. Prefer deriving positions
from `layout()` the way `shots.rs` does.

### The shim's environment variables

Read once, at the first `mdp_host_pl_groups` or the first timing line, whichever comes first; an
absent, empty or malformed value is ignored. Set them in the shell before `start-testbed.ps1`, whose
foobar2000 inherits them.

| Variable | Effect |
|---|---|
| `MDPLAY_GROUP_SYNC_MAX=<n>` | the largest playlist whose groups are built on the main thread (default 2000); `0` sends every build to the worker, so the 60-item testbed can drive that path |
| `MDPLAY_LOG_TIMING=1` | one console line per start, `mdplay timing: ui_init X ms` (all of `mdp_ui_init`: `App::new`, the first load and a main-thread group pass; the first presentation and file-drop setup have separate timing lines), and one per group build, `mdplay: groups: N items, G groups, X ms (main thread` or `worker`, `batch` or `fallback`, `first` or `later)`, one per menu built, `mdplay timing: ctx_build N rows X ms`, one per column sort, `mdplay timing: sort N items X ms (order Y ms)` or `(in order already)` (D-058), and art request, start, finish, detach and expiry lines with job ids. Dispatch and finish carry the attempt token. Queue events report depth and the worker reports elapsed time. An installed thumbnail logs `mdplay timing: art B bytes WxH X ms (fetch Y ms)` on the main thread, and for each visualisation stream the visualizer opens its first read, `mdplay: visualizer stream: N frames of C channels at R Hz from T s, ReplayGain S`, and `mdplay: visualizer stream let go` when it is released, every 2 s of visualizer frames `mdplay: visualizer frames: ...` (their intervals, D-148), and for a file of silence with a click a second `mdplay: visualizer click at T s shown at position P s: X ms` (the latency check, D-144), and `mdplay: foobar2000 asked to hide the window` or `... to activate the window` each time foobar2000 does |
| `MDPLAY_LOG_FILE=<path>` | with `MDPLAY_LOG_TIMING`, the same lines appended to that file, one open-append-close each, so an off-screen run whose console cannot be read gets them too |

## Measure

With timing enabled, `F2` reports the captured track count and draft preparation time.
`Enter` reports the track count and time to enqueue the asynchronous update.

The budgets are in `docs/PLAN.md`; the figures reached so far are in `docs/STATE.md`. Measure before
and after a change that could move one.

```powershell
.\scripts\measure.ps1                 # 45 s per state
.\scripts\measure.ps1 -Seconds 60 -Dir testbed
```

It starts a testbed instance itself; with `start-testbed.ps1`'s own 5 s wait, that is 10 s before the
first sample. It samples the process's total processor time and private bytes in five states:
stopped, playing, paused, playing minimized, stopped minimized. It then stops the instance. Before
sending anything it refuses to continue if the process it started has exited or its exe is not the
testbed's own. The budget is that stopped, paused and minimized cost nothing; compare against an idle
foobar2000 of the same build, where a few ms over the window is noise.

Frame time comes from the shot runner's per-state warm paint time. That is the paint into the
bitmap, not the `SetDIBitsToDevice` blit, and it runs off-screen, so it is a lower bound for what a
window costs.

Use the `full` field of `mdplay: first frame (ms)` for the 50 ms budget. Enable
`MDPLAY_LOG_TIMING=1` and set `MDPLAY_LOG_FILE` to a worktree-local path. Run on the
never-shown desktop in `vs-dui.ps1`. A window positioned at −32000,−32000 can get an empty
paint rectangle. Only a nonempty client paint produces a sample.

`startup phases` breaks window creation down by wall time. The app phase includes graphics
construction and any synchronous playlist group build. `to_paint` runs from entry to
`win::create` to the start of the first qualifying WM_PAINT, `draw` includes BeginPaint and
software painting, and `present` ends immediately after the last GDI blit. The shim still
times the entry and return of `mdp_ui_init`. It emits that line after `mdp_ui_ready` has
serviced the pending paint and registered file drops. A hidden or minimized window waits
for its ordinary paint when shown.

For a matched run, persist a stopped playlist of silent tracks and close the testbed.
Keep the media at paths that resolve from every testbed copy, including the Default UI
copy. Check the saved paths in `profile/playlists-v2.0/*.fplite`. Copy the profile into
two fresh testbeds per build and launch context. Use `-Items 0` to keep the
playlist, with `-Starts 4` on one and `-Starts 3` on the other. Count each first process as
profile-cold and the five repeat processes as warm. Windows file and font caches stay enabled.
Keep DLL, profile, desktop and DPI matched across accounts. Report the measured graphics
phase and wall span separately for each account (D-225). Add `-CheckFirstFrame` on the fixed
build to check a nonempty presentation, successful OLE drop registration and the return order
on each start. The drop trace ends in `registered` or `failed <API> <HRESULT>`. CI exercises
the trace parser and the window startup sequence without a portable host.

For the hosted comparison, install the same Spotify component in both marked testbeds.
Keep the ordinary layout in one. Import this layout in the other and save the stopped
profile before making its cold copies. Both hosted children should be visible alongside
the playlist. The Console GUID here comes from the installed element catalog.

```
(mdplay-layout 1
  (split h 0.45 0 0.275 0 0.275 0
    (slot playlist)
    (slot dui.5b652d25-ce44-4737-99bb-a3cf2aeb35cc)
    (slot dui.c8a54f61-2b7d-4e93-910c-5a6e24f83bd7)))
```

Against Default UI, and for large playlists (D-046), on a testbed of the script's own:

```powershell
.\scripts\testbed.ps1 -Dest testbed-p7
.\scripts\install.ps1 -Target testbed-p7
.\scripts\test-wavs.ps1 -Count 24 -Albums 6 -Seconds 240 -Dir testbed-p7\tracks
powershell.exe -NoProfile -File .\scripts\vs-dui.ps1 -Dir testbed-p7 -Items 100000 -Runs 2
```

`vs-dui.ps1` (Windows PowerShell 5) starts every foobar2000, and every `/add`, `/play` and `/exit`,
on a desktop of its own that is never shown, so nothing reaches the screen or takes focus. It makes
a fresh playlist of `-Items` entries (removing the testbed's `playlists-v2.0`; `-Items 0` keeps
what is there), copies the testbed without foo_ui_mdplay as the Default UI side, and for each side
prints the time until the main window shows over `-Starts` starts, the startup, first-frame
and group timing lines, and CPU time and private bytes over `-Seconds` stopped, playing and
paused. The memory added is mdplay's private bytes less Default UI's. Use four-minute tracks (`-Seconds 240`
on `test-wavs.ps1`): with 2 s ones the seek bar crosses its width every 2 s and a track starts
every 2 s, which is not what playing costs. The first `pl_count` of a start loads the playlist's
contents in foobar2000, probably (11 ms at 100 000 items in a probe build): it is counted in
mdplay's `ui_init`. D-046 records the timings with the earlier message-loop paint.

### The 1.2.0 panes

One silent track in a testbed on a never-shown desktop, 1100 by 700, every online source on, on a
PC busy with other work. The base has only the playlist. The other two add the ListenBrainz pane
and the Artwork and lyrics pane, with lyrics hidden or shown. CPU is process time over 30 seconds
at `55fd4ce`, in two runs each with two playing samples.

| | Playlist only | Artwork | Lyrics over artwork |
|---|---|---|---|
| CPU stopped, ms | 0-16 | 0-16 | 0-31 |
| CPU playing, ms | 156-422 | 234-516 | 500-813 |
| CPU paused, ms | 31-47 | 0-31 | 16-31 |
| CPU playing minimized, ms | 63-359 | 109-125 | 63-78 |
| Private MiB playing | 22-23 | 30-31 | 30-31, or 95 with new downloads |

Each downloaded picture kept its 16 MiB receive buffer. With an empty picture cache, private memory
after 80 seconds of playback was 94-111 MiB in three runs. With replies copied to their own size it
was 31 MiB in two runs, as with a filled cache. A sample during a download can show 16 MiB more.
Startup and first-frame time were not measured again.

### Lyrics against eda0f62

Windows x64, installed Rust 1.100, default layout, 24 silent items, one three-start
`vs-dui.ps1` run per build with `-CheckFirstFrame` and 15 seconds per state.
The host measurements predate the final changes to Save, clipping and caching a manual
choice. The layout had no Lyrics slot. Paint times come from the final shots.

| Measure | Before | With Lyrics available |
|---|---:|---:|
| First frame, full (ms) | 19.70 / 30.76 / 28.31 | 20.98 / 18.36 / 28.80 |
| Window (ms) | 34 / 60 / 46 | 35 / 40 / 38 |
| Default UI window (ms) | 128 / 74 / 90 | 156 / 83 / 63 |
| Private MiB over Default UI, stopped / playing / paused | 4.9 / 8.3 / 8.1 | 4.9 / 7.7 / 7.5 |
| Warm paint (ms), stopped / playing / scale-150 | 1.16 / 0.87 / 3.25 | 0.84 / 0.84 / 2.28 |

`measure.ps1 -Seconds 60` in the five states above gave 0 / 469 / 31 / 438 / 0 ms
before and 0 / 672 / 16 / 406 / 0 ms after. These are whole-process times, including
playback. A separate paused minute with local synced lyrics visible used 15.6 ms and
22.7 MiB private. These samples cannot isolate the UI's CPU or establish zero cost.
A separate 25-second run per state in the Lyrics layout, with synced tags every
five seconds, gave 0 / 703 / 0 / 172 / 0 ms. Its silent track was one minute long
and the playlist had one item, so the playing cost is not directly comparable.
Warm paints of the 11 Lyrics shots ranged from 0.92 to 7.13 ms.

### The Look redesign against main at 28eacc9

The earlier Look run measured 4.8 and 4.6 MiB above Default UI and 0 ms stopped CPU over 15 s on both
builds. Opening medians were 2.98/2.69 ms at 100% and 6.80/6.02 ms at 150%. Navigation medians were
2.77/2.74 ms at 100% and 6.09/5.99 ms at 150%.

The quiet startup comparison with `28eacc9` reached its 30-minute limit with zero samples
because Cargo, Rustc or another foobar2000 process kept running. Startup still reads the
stored Look settings. Preset directory enumeration starts when Look or its dropdown opens.

### Private art sources and early requests (D-021.6)

The CI art fixture registers both a remote filesystem and a cover extractor for
one private path. It checks the decoded result and the focused Album art pane.
A second path has two filesystem owners. The fixture seeds the SDK cache with
the local owner and checks that mdplay still uses the remote owner's art route.
A third extractor starts claiming its path after core initialization. The fixture
requests it before UI initialization and reads the picture from the original ID.

Restoring D-021.5 failed both the remote-filesystem lookup and its focus-pane check.
Restoring first-match classification alone failed the overlapping-owner case. Eager
routing lost the early request. Removing the network scheme check sent HTTP and
HTTPS MP3 paths to dispatch, where the fixture refused their timers before any open.

With the same 24-item portable profile, first frames at `3582246` took 39.72,
37.35 and 37.53 ms. With D-021.6 they took 49.56, 40.61 and 37.14 ms. Both
used 0 ms CPU over 15 seconds stopped. Private bytes were 12.49 and 12.22 MiB.

### Recognized remote MP3 URLs (D-021.5)

On portable foobar2000 2.26.3, both `http://radio.invalid/stream.mp3` and the HTTPS
equivalent had a remote filesystem owner. The SDK selected extractor
`BE201A57-47B5-4685-9383-607E8B3741B8` for both. At `f0b1f0a` each request entered
the work queue and returned −4 when the fixture refused its dispatch timers. The
filesystem check returns 0 (cacheable no art) immediately for both URLs. The fixture
also covers a claimed private scheme, an unclaimed private scheme and a throwing claim.

With the same 24-item portable profile, first frames took 41.74, 39.71 and 38.38 ms
at `f0b1f0a`, and 38.14, 36.26 and 36.50 ms with the filesystem check. Both builds
used 0 ms CPU over 15 seconds stopped. Private memory was 12.92 and 12.52 MiB.

### Registered non-local art sources (D-021.4)

The portable fixture registers an extractor for `fixture-stream://`. The SDK classifies
the private scheme through its real filesystem services. The fixture also checks an
unclaimed HTTP radio URL and a throwing claim check. Restoring the old scheme gate
rejects the private source. Removing the immediate no-art answer queues the radio URL.
Restoring the named worker cap admits a third non-local lookup and prevents the local
thumbnail from arriving while those lookups are blocked.

On the same 24-item testbed profile, first frames took 41.69, 39.68 and 38.34 ms at
`f181bf3`, and 36.53, 35.35 and 33.53 ms with registered-source selection. Both
processes used 0 ms CPU over 15 seconds stopped. Private memory was 12.47 and 12.21 MiB.

### Off-screen art retries and shutdown (D-021.3)

The fixture uses an isolated portable host and four tagged 90-second WAVs. The second
album always fails extraction. The grouped test samples its open count at rest and again
while the playback position advances, using foobar2000's null output. The direct phase
also tests an unsupported radio URL, a worker held beyond its watchdog, and a delivery
lost after the watchdog fired. It probes the SDK shutdown signal and closes mdplay with a
worker inside extraction. Each phase has a 300-second deadline. The fast-cover ordering
check takes the fast answer from its delivery callback while the slow source is still open.

Reverting both Rust failure holds produced 22 column and 42 pane requests after 20
playback ticks, up from two each. The previous host failed the immediate stream-none,
single-watchdog and shutdown checks. The old 120-second trace deadline expired during
the passing direct fixture. The reference shots also caught a premature pane result
read during a view change. Extra draining is now limited to a known abandoned reply.
Independently reverting the immediate no-art answer, one-shot timer, late-loss check
and shutdown forwarding failed their respective off-screen probes.
In a separate portable session, an external foobar2000 `/exit` reached the running
extractor's abort callback and the host exited in 0.05 seconds. In the full fixture,
playback advanced from 23.99 to 32.00 seconds while the failing source stayed at five opens.

Three private-desktop first-frame samples with the same 24-item profile were 38.83,
36.22 and 36.35 ms at `2a6fabf`, and 40.18, 45.06 and 33.39 ms with this change.
Each process used 0 ms CPU over 15 seconds stopped. Private memory was 12.88 and
12.51 MiB respectively.

### Off-screen art handoff (D-021.2)

The portable x64 2.26.3 fixture took the fast thumbnail while the five-second request was
still running, then took the slow thumbnail once. A 61-second request also delivered.
Two blocked Spotify extractors left a worker for a local path. The grouped playlist took
two slow covers and stopped asking a persistently failing source. At rest the art scheduler
held zero timers. Reverting the error notification alone caused 162 opens by the grouped
check at 22 seconds. The old three-second abort delivered zero grouped column covers.
Disabling handoff alone failed the fast-before-slow check. Reverting the timer guard,
stream reservation, live-delivery check, attempt-token check and timer cleanup failed
their respective fixture checks. The Rust tests also failed with the previous pane code.

With the same 24-item testbed profile on a private desktop, three first-frame totals
were 52.67, 47.74 and 54.71 ms on main (f8d7328), and 38.76, 38.66 and 41.15 ms with
the handoff. Each stopped process accumulated 0 ms CPU over 15 seconds. Private memory
at the end of those samples was 12.29 and 12.54 MiB respectively. These short samples
used synthetic local media. The testbed does not contact a live Spotify service.

### Off-screen art queue comparison at 030ee02

On main at `28eacc9` the fake extractor threw an abort at fresh startup. The async
group worker published four albums, the extractor opened once, and the Rust
column took zero covers. With D-021.1 the same profile opened five times and
the column took three covers. Separate runs removed the generation check, retry
limit, timer release or handling of a refused timer. Each corresponding regression
failed. The full fixture also left its extractor blocked across the start of
another job and dropped a worker's main-thread reply.

All 319 shot PNGs matched main by SHA-256. Warm grouped paints at 100% and 150%
took 1.19 and 2.21 ms on main, and 1.12 and 2.86 ms on the art branch. The
production DLLs were also measured with `MDPLAY_TEST_OFFSCREEN=1` on a never-shown
desktop. For a nonempty first paint the harness moved only that process's window
into the private desktop's drawable area without activation. The time includes
waiting for that move. Three first-blit samples were 72.17, 66.36 and 60.37 ms
on main and 48.95, 47.81 and 48.14 ms on the art branch. An earlier matched
run gave median times of 47.37 and 47.33 ms.

With 24 silent items in six albums, ten stopped seconds used 0 ms of host CPU
on each build. Stopped private memory above Default UI was 3.1 MiB on main and
3.6 MiB on the art branch. Ten paused seconds used 0 and 16 ms of host CPU.
The fixture counted zero art timer callbacks during four seconds at rest.

### Off-screen fade, Preferences and tap comparison

The comparison used foobar2000 2.26.3 x64, fresh portable profiles and a
never-shown desktop. Posted clicks and Escape exercised the toolbar menu and
order dropdown on the same display. The trace sampled menu progress and
completed blits. Each cell gives median frame interval in ms, frame count
including both endpoints, and fade duration in ms. The intervals and durations
span the medians of two batches of three fades, and the counts span all six.

| Plain layout | a70be45 | 2ccecee |
|---|---|---|
| Menu in | 7.66–7.67 / 18–23 / 168.3–173.4 | 7.59–7.63 / 23–24 / 167.9–168.2 |
| Menu out | 7.63–7.68 / 23 / 168.4–169.2 | 7.58–7.59 / 23–24 / 167.7–169.4 |
| Order in | 7.58–7.66 / 23 / 168.4–168.9 | 7.59–7.61 / 22–23 / 167.9–168.0 |
| Order out | 7.61–7.64 / 23 / 168.3–168.5 | 7.61–7.62 / 23–24 / 167.6–170.7 |

A light layout with hosted Console and 1,200 silent playlist entries gave
7.55–7.67 / 22–24 / 169.6–173.4 on a70be45 and
7.61–7.63 / 23–24 / 168.1–173.0 on 2ccecee across all four fade cases.
With tracing sent only to a file, this fixture's 95th-percentile
paint-and-blit time was at most 4.78 / 3.51 ms. A quiet stopped process
sample accumulated 0 / 31.25 ms CPU over 60 seconds with tracing off.
The settled menu and order shots matched byte for byte. The fallback
caption matched, with changed grouping in the playlist above it.

The full overlay sweep exceeded the 8 ms budget for the 150% Look field
edit menu at p95 8.45 / 9.44 ms. Both focused repeats passed per build,
with p95 of 6.28–7.21 / 6.46–7.74 ms.

The first native Preferences paint completed 56.2 and 66.2 ms after the
host command on a70be45, and 56.9 and 51.1 ms on 2ccecee in the plain
fixture. Opening immediately after startup gave 46.2 / 33.3 ms, and the
hosted fixture gave 41.2 / 36.7 ms. There were zero mdplay frame-clock
messages and zero mdplay window paints during the host call in these
traces. The retained-bitmap branch in 5ba1bae served exposures separately
from the sampled fades, which rasterized their animation frames. The timing
probes yielded no failing endpoint for a bisect. Windows compositor
presentation on the visible desktop remains unverified.

With the tap first in the actual chain, both builds read 44.1 kHz stereo tap
PCM from the silent file. On 2ccecee the DSP instance received the playback
flag and an empty preset. The empty-chain control read the core stream.
The before-DSP pane displays the add-tap instruction for an empty chain and
the separate 450 ms fallback note when the first tap has no usable audio.
The fallback branch dates to 2fd6b87 and its current text to 1587aed.
This check covered fresh playback with a single tap. The owner's chain,
output device and transport state at the time of the warning remain unknown.

## Install

Into the testbed, which is the default target:

```powershell
.\scripts\build.ps1
.\scripts\install.ps1            # -> testbed\profile\user-components-x64\foo_ui_mdplay\
```

`install.ps1` refuses if a foobar2000 is running from that target, or if any foobar2000 process has
an unreadable path (an elevated one) and it therefore cannot tell.

**Never install into a foobar2000 that is in use, and never test against one** (CLAUDE.md rule 6).
An agent installs into the owner's copy only when the owner asks, and only while it is closed.
By hand:

1. Close foobar2000. `.\scripts\build.ps1`, then `.\scripts\install.ps1 -Target <install>`, or
   install `dist\foo_ui_mdplay.fb2k-component` through Preferences > Components.
2. Start foobar2000. "New user interface module(s) found" offers mdplay; pick it. Otherwise
   Preferences > Display > User interface module > mdplay > OK, which restarts foobar2000.
3. Back: mdplay's menu > "Switch to Default UI...", which opens Preferences > Display (the core has
   no API to set the module); choose Default User Interface, OK, confirm the restart. If mdplay's
   window is unusable, start foobar2000 in safe mode, or delete
   `profile\user-components-x64\foo_ui_mdplay\` and choose Default UI in the dialog.

Default UI stays installed: without `foo_ui_std.dll` foobar2000 2.26.3 refuses to start at all.

## CI

`.github/workflows/ci.yml` runs fmt, clippy, the tests, the shot runner, the DLL build and its
check, and the shim's pure test on `windows-latest`; `docs/CI.md` lists the steps. Run all of it locally first and let CI confirm.

## Release

`.github/workflows/release.yml` releases without being tagged by hand: a push to `main` that touches
`CHANGELOG.md` reads its first `## <x.y.z>` heading, builds and checks the component, tags the commit
`v<version>` and publishes a GitHub release with the entry as its notes (D-013). Renaming
`## Unreleased` is the owner's act, and nothing releases while it is still called that.
`docs/CI.md` has the steps and the recovery; the two scripts run on their own:

```powershell
pwsh tools\test-changelog-notes.ps1     # the parser's self-test, no git and no network
pwsh tools\changelog-notes.ps1          # version, notes, or "nothing to release"
```
