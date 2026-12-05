# State

`main` is at `f784805`. The local `mdplay-pin2` branch updates the toolkit and Windows
bindings. The code map is [CODE.md](CODE.md), the interface design is [DESIGN.md](DESIGN.md),
and the versioned decisions are in [DECISIONS.md](DECISIONS.md).

## Current pin and Windows paths

- `main` uses toolkit `1fe58d6` and direct `windows-sys` 0.59 in both Rust workspaces.
- `mdplay-pin2` uses toolkit `487c9bf8` in `ui-rs/` and `mockup/`. Both software painters
  select Swash for glyph coverage. Font enumeration still uses fontique's Windows backend.
  GDI presents the bitmap (D-151).
- The Look form supplies its own English edit-menu words and distinguishes explicit Apply
  from dismissal. Applying the same hex chooses Custom. An outside press saves a changed
  draft, and Cancel or Escape discards it (D-153).
- The tray passes the native foobar2000 icon handle to the toolkit. The toolkit re-adds
  the icon on Explorer restart and tells mdplay if it loses it. mdplay restores a window
  hidden to a lost icon and waits 10 s before retrying on ordinary events (D-152). If
  `TaskbarCreated` arrived during a failed add, the next sync retries immediately (D-155).
- `ui-rs/` uses direct `windows-sys` 0.61.2. The toolkit and mockup still use 0.59.
  The component's existing OLE helpers now import directly from `combase.dll` (D-154).

## What is built

- **Window and rendering** (D-011, D-015, D-057). A Win32 window and software bitmap,
  device-scale painting, persisted placement and layout, GDI blits, an event-driven status
  bar, and one-shot animation frames. The shim registers foobar2000's `user_interface_v3`.
- **Playlist** (D-016 to D-021, D-035 to D-037, D-050 to D-051, D-058 to D-060, D-085 to
  D-088). Virtual rows, formatting, group headers and album covers, column sorting and
  grouping presets, selection and queue marks, editing through foobar2000, internal reorder
  and file drops. The playlist's menu and main menu are drawn in the window. The keyboard
  and shortcut handling go through foobar2000 where applicable.
- **Tabs and tools** (D-038, D-062 to D-066, D-080, D-131, D-132). Playlist and layout tabs
  can be navigated by keyboard. The playlist manager and playlist tab menu use the
  foobar2000 contents commands. The command palette searches the main menu. Tooltips
  include the seek position.
- **Layout and elements** (D-022, D-039, D-055, D-057, D-070 to D-072, D-076 to D-079).
  Layout Editing Mode handles splits, tabs, reordering and undo. Saved layouts can be
  switched, imported or exported. Panes can be hidden and dividers locked. Album art and
  Now playing are built in. Default UI elements including the Spotify pane can be hosted
  as child windows. The Console and Properties can be hosted (D-081).
- **Look** (D-024 to D-034, D-042 to D-048, D-053 to D-056, D-074, D-075, D-090).
  The shared Look dialog sets schemes, accent, corners, shadows, motion, caption, backdrop,
  toolbar and status text. Look files carry the appearance settings. Edit fields use the
  toolkit's pointer, selection, menu and caret routes.
- **Notification area** (D-110 to D-114). The tray can appear always or while hidden. The
  window can hide via minimize or close, and reopens from the tray. Its menu can control
  playback, show or hide the window, or exit. The tooltip uses its own script or the title.
- **Visualizer** (D-141 to D-150). Spectrum and spectrogram, loudness and peaks, and
  display-rate frame timing. The optional pass-through `mdplay tap` reads before DSP when
  first in the chain. foobar2000 still owns playback and the DSP chain.

## Verified on Windows

`ui-rs/` fmt and release Clippy passed with warnings denied. The release suite passed 1,304
tests after the tray review. `mockup/` fmt and release Clippy passed with warnings denied,
and all 351 release tests passed. The shim's pure tests, MSBuild component and DLL import
check passed.

Main and the branch each rendered 256 states. Pixel comparison found 254 identical and two
changed. Viewed both changed shots, `look-colour-keys` (904 pixels) and
`look-picker-edit-menu` (713 pixels). The changes are confined to the focused hex field,
which gained an accent outline and inner glow from the toolkit. A separate run of the new
pin with DirectWrite glyph rasterization changed pixels in all 256 shots.

A hidden-desktop foobar2000 test used the real native tray menu and a private taskbar
fixture. The fixture received the changed tooltip while the menu was open. Posted Stop
was processed with the menu still open, and Escape dismissed it. Posted shell events
checked re-add, refusal, restoration, the retry delay and double-click suppression.
The final run exited cleanly. An earlier run needed the stop script's forced exit.
A separate stopped-playback probe exited with the menu open. Explorer's real tray and an
actual Explorer process restart were outside this fixture. All testbed processes were closed.

Eleven pin-migration reversion probes and both tray review regression tests failed at their
expected assertions when reverted. The review build's 256 shots match the previous pin build.
In the private taskbar fixture the first add was held while `TaskbarCreated` was posted,
then refused. The previous build made one add and the review build made a successful replacement
within 41 ms. Upstream CI at the new pin passed on Windows and Linux. Both macOS jobs failed
their workspace test step.

## Budgets

The tray review repeated stopped and stopped-minimized CPU samples at 45 s in identically
seeded off-screen testbeds. Each build registered one 15.625 ms tick across three stopped
windows, and all six minimized windows measured 0 ms (D-156). The review DLL remains
6,158,336 bytes. The pin's increase of 533,504 bytes is mainly `.text` (371,712 bytes),
led by `mdshared-ui`'s menu, form and field code, plus `.rdata` (155,648 bytes) and
`.pdata` (6,144 bytes). The package breakdown is in D-156.

During the pin migration, the same Windows testbed profile was used for silent off-screen
playback. The two builds were sampled on
the same machine. CPU columns are total process CPU over 20 s per state.

| Measurement | Main | mdplay-pin2 |
|---|---:|---:|
| Shim `ui_init`, 3 starts | 12.08 / 12.36 / 10.27 ms | 25.38 / 13.17 / 14.24 ms |
| Stopped CPU | 0 ms | 0 ms |
| Paused CPU | 0 ms | 0 ms |
| Stopped, minimized CPU | 0 ms | 16 ms |
| Playing CPU | 500 ms | 250 ms |
| Playing, minimized CPU | 31 ms | 94 ms |
| Stopped private memory | 12.8 MiB | 13.2 MiB |
| Warm `stopped` paint | 0.84 ms | 0.90 ms |
| Warm `scale-150` paint | 1.87 ms | 1.86 ms |
| Component DLL | 5,624,832 bytes | 6,158,336 bytes |

The shim sample ends before the first paint. The paint samples measure the software bitmap,
and the private memory samples are the full testbed process. There was one idle and
playback run per DLL. The windows-sys-only change added zero DLL bytes.

## Open items

- `ui-rs/src/win/notify_icon.rs:144`: use the accent fallback when foobar2000 returns a non-null `HICON` that `CopyIcon` rejects.
- `ui-rs/src/warm.rs:61`: select the toolkit-wide Swash default before warm-up if it begins drawing glyphs, since its new `Gfx` inherits the DirectWrite default.
- Owner review of the focused hex-field shots and the remaining visual approval items
  in the design decisions. Real 150% DPI, manual Windows gestures and the final Wine pass
  are pending. The first-paint startup span and private memory against Default UI were
  outside this comparison.
- The column editor and adjustable column width and order, group collapse, and dragging rows
  to other applications are open. The layout work still includes nested splits in tabs,
  repeated hosted elements and their saved settings, tab names and empty elements.
- A component-locked playlist and foobar2000's own save, load and clipboard dialogs retain
  their earlier live-test gaps (D-080 to D-088).
- The larger-playlist, cover and visualizer budget samples remain in D-046, D-058 to D-060,
  D-079, D-085 to D-088 and D-150. The CI workflow and release are pending the owner's
  review of the local branch.
