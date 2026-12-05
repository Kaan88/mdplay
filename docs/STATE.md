# State

`mdplay-shadowscroll` builds on `main` at `f904c6a`. Both Rust workspaces use the
toolkit at `487c9bf8` and Swash glyph coverage. The component composes the interface
in a software bitmap and presents it with GDI. See [CODE.md](CODE.md) for the code
map, [DESIGN.md](DESIGN.md) for the interface and [DECISIONS.md](DECISIONS.md) for
its decisions.

## What is built

- **Window and rendering** (D-011, D-015, D-057, D-151). Win32 and GDI, device-scale
  painting, persisted placement and layout, an event-driven status bar and one-shot
  animation frames. The shim registers foobar2000's `user_interface_v3`.
- **Playlist** (D-016 to D-021, D-035 to D-037, D-050 to D-051, D-058 to D-060, D-085
  to D-088, D-158). Virtual rows, group headers and album covers, column sorting
  and grouping presets, selection and queue marks, editing through foobar2000,
  internal reorder and file drops. The scrollbar uses the toolkit pointer, with
  f64 scroll offsets, hover and Windows-style track paging. Switches and count changes
  cancel the hold. Navigation supersedes a pending track repeat (D-159). Idle hover is
  rechecked after a row update, and a deferred metadata-only event preserves a valid
  scrollbar press (D-160).
- **Tabs and tools** (D-038, D-062 to D-066, D-080, D-131, D-132). Playlist and layout
  tab keyboard navigation, playlist management and a command palette that searches
  the main menu. Tooltips include the seek position.
- **Layout and elements** (D-022, D-039, D-055, D-057, D-070 to D-072, D-076 to D-081).
  Layout Editing Mode handles splits, tabs, reordering and undo. Saved layouts can
  be imported, exported or switched. Panes can be hidden and dividers locked.
  Album art and Now playing are built in. Default UI elements, including the Spotify
  pane, Console and Properties, can be hosted as child windows.
- **Look** (D-024 to D-034, D-042 to D-048, D-053 to D-056, D-074, D-075, D-090,
  D-153, D-157). The shared form sets schemes, accent, corners, shadows, motion,
  caption, backdrop, toolbar and status text. Shadows also govern the colour picker,
  field menus, command palette and tips. Look files retain the appearance settings.
  The mockup uses its own style presets and the toolkit default for overlay shadows.
  Saved Shadows is a component setting.
- **Notification area** (D-110 to D-114, D-152, D-155). The tray can appear always or
  while hidden. The tray menu controls playback, visibility and exit. The toolkit
  re-adds the icon on Explorer restart, and mdplay restores a hidden window when
  the icon is lost. A refusal starts a 10 s backoff, with one immediate retry if
  Explorer restarted during the pending add.
- **Visualizer** (D-141 to D-150). Spectrum and spectrogram, loudness and peaks, and
  display-rate frame timing. The optional pass-through `mdplay tap` reads before DSP
  when first in the chain. foobar2000 owns playback and the DSP chain.

## Verified on Windows

Formatting and release Clippy with warnings denied passed in both Rust workspaces. The
component passed 1,312 Rust tests, and the mockup passed 355. The shim's pure
tests, MSBuild x64 Release package and DLL import check passed. No pin or
dependency changes. The shadow endpoint, track paging and Win32 timer tests each
failed at their expected assertion in a reversion probe. Each of the 256 baseline
states matched pixel for pixel at both endpoints. The 0% reference was main with
toolkit shadow drawing disabled. The 100% reference was main at full strength.
Both comparisons loaded the setting before opening menus. The 60% tests calculate
expected darkening from sampled 0% and 100% reference pixels for the tip, field edit
menu, colour picker and command palette. Each check failed when its test build
applied the scale twice.

Of 256 baseline shots, 232 are pixel-identical and 24 have lighter shadows at
the default 60%. The differences are in `look-colour*`, `look-picker-edit-menu`,
`look-row-edit-menu`, `layouts-name-menu`, `playlist-tabs-rename-edit-menu`,
`palette*`, `tip-*`, `seek-drag`, `seek-tip` and `tools-seek-toolbar`.
`look-picker-edit-menu-no-shadow` and `tip-button-no-shadow` show 0%.
`playlist-scrollbar-hover` shows the wide thumb under hover.
`playlist-scrollbar-track-repeat` shows the visible rows after the first page and
one repeat. All changed and added shots were reviewed. The previous 100% Look
dialog shot and the existing playlist thumb-drag shot matched main. All 260 old
shots match the pre-fix branch. `playlist-scrollbar-hover-after-append` shows the
wide thumb under a stationary pointer after an appended track.

A posted-message testbed with 100,000 tracks and 25,000 groups moved exactly
365.9 logical px per page. The first repeat frame arrived 204 ms after the first
page and the next intervals were 52–67 ms. Logged frame intervals include the
Windows timer resolution and message dispatch. Release and posted capture loss
ended repeat, and a stale timer message after cancellation moved no rows. The
testbed also handled 20 posted thumb moves from top to bottom. Review tests cover
same-count playlist switches, clear and refill, group-row changes, mockup deactivation,
popup hover, and wheel and keyboard interruption. The test timer registry confirms the
Win32 kill path removes the registration, including when a held timer is cancelled.
The follow-up tests cover hover during a same-count event, append and disappearing
or returning bar. They also deliver events after a borrow and verify that structural
changes subsume metadata in both arrival orders. All seven reversion probes failed
at their expected assertions.

## Budgets

The off-screen main and branch runs used the same saved 100,000-track profile.
Native paint timings come from trace builds of each revision. The headless shot
runner measures warm paints after the visible rows have been formatted.

| Measurement | Main | mdplay-shadowscroll |
|---|---:|---:|
| Shim `ui_init` in the traced run | 42.90 ms | 47.02 ms |
| Shim `ui_init` in the idle run | 31.44 ms | 26.65 ms |
| Stopped private memory | 15.57 MiB | 15.52 MiB |
| Stopped CPU over 60 s | 0 ms | 0 ms |
| Stopped and minimized CPU over 60 s | 0 ms | 0 ms |
| Start of window creation through first paint, traced | 91.92 ms | 100.29 ms |
| Native track press, paint | 11.97 ms (jump) | 1.50 ms median, 1.74 ms max (paging, 10 frames) |
| Native thumb drag, paint | 1.57 ms median, 12.01 ms max | 1.47 ms median, 1.59 ms max |
| Component DLL | 6,158,336 bytes | 6,167,552 bytes |

The headless 100,000-track fixture took 0.90 / 1.98 ms median for paging at
100% / 150%, and 0.91 / 2.12 ms for dragging. Its slowest paging and drag
frames were 2.00 ms and 3.22 ms respectively. The stopped and 150% scale shots
painted in 0.83 and 1.85 ms. The 100,000-track native
startup trace exceeded the 50 ms budget on both builds. Compilation was also
running during the trace. Default UI showed its window after 99 ms in its own
hidden desktop and used 11.61 MiB private. That window timing measures process
launch to visibility. The branch added 3.91 MiB private over Default UI in this
profile. The Default UI fixture needed a forced exit after its posted close. The
mdplay testbeds closed cleanly.

The scrollbar review comparison used pre-review commit `7bd8677` and the reviewed
DLL on the same 100,000-item fixture. Stopped and minimized CPU were each 0 ms
per build over 60 s. Stopped private memory was 15.88 MiB before and 15.61 MiB after. Shim `ui_init`
was 25.51 ms before and 25.71 ms after. The DLL grew from 6,167,552 to 6,169,088
bytes. The review measured shim initialization. The first-paint trace above is from
before review. The repeated testbeds closed cleanly after an initial baseline run
required forced cleanup.

The 20-frame headless paging and thumb-drag medians at 100% were 0.93 / 0.94 ms
before review and 0.91 / 0.92 ms after. At 150% they were 2.02 / 2.00 ms before
and 1.97 / 1.97 ms after. The stopped shot took 0.84 ms before and 0.83 ms after.
The 150% scale shot took 1.85 ms on both runs.

For D-160, both 100,000-item testbeds used 0 ms CPU in each 60 s stopped and
minimized sample and closed cleanly. Shim `ui_init` was 28.26 / 27.16 ms and
stopped private memory was 15.89 / 15.28 MiB before / after. The DLL grew by
2,048 bytes. Headless paging and dragging medians were 1.08 / 1.00 ms at 100%
and 2.03 / 2.17 ms at 150%. The first-paint trace was outside this recheck.

## Open items

- Latch scrollbar cancellation when capture or focus is lost during a re-entrant host call.
- Record the scrollbar deadline as armed after `SetTimer` succeeds.
- Set the neutral shadow multiplier before the visualizer-only paint returns early.
- If foobar2000 returns a non-null `HICON` that `CopyIcon` refuses, the tray still needs
  the accent fallback. If the font warm-up starts painting glyphs, it must select
  Swash before doing so. The pin and tray review's measurements are in D-151 to D-156.
- Owner approval of the new shots, real gestures, real 150% display DPI, a live
  Explorer restart and the release Wine pass remain pending.
- Column width and order editing, group collapse, and dragging rows to other
  applications are open. Layout work still includes nested splits in tabs, repeat
  hosted elements and their saved settings, tab names and empty elements.
- A component-locked playlist and foobar2000's native playlist dialogs retain the
  live-test gaps in D-080 to D-088.
