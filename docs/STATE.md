# State

`mdplay-vis` merges `main` at `f904c6a` with the visualizer review and budget branch at
`b871719`. The plan is in [PLAN.md](PLAN.md), the build and measurement recipes are in
[CODE.md](CODE.md), and the design and its history are in [DESIGN.md](DESIGN.md) and
[DECISIONS.md](DECISIONS.md).

## Toolkit and Windows

- The UI and mockup pin `markdown-shared-rs` at `487c9bf8`. Both painters use Swash for
  glyph rasterization, with fontique's Windows font enumeration and GDI presentation
  (D-151). The native UI uses `windows-sys` 0.61.2. The toolkit and mockup use 0.59.
  The shim imports the existing OLE helpers from `combase.dll` (D-154).
- The toolkit owns the tray icon and uses foobar2000's native icon handle. mdplay
  restores a window hidden to an icon that the toolkit loses. A failed add waits 10 s
  before retrying on ordinary events. If `TaskbarCreated` arrived during the attempt,
  the next sync retries immediately (D-152, D-155).
- The Look form uses explicit Apply for the hex field. Applying an unchanged hex
  selects Custom, an outside press saves a changed draft, and Cancel or Escape
  discards it. The app supplies English edit-menu labels. The toolkit draws the
  focused field's accent outline and inner glow (D-151, D-153).

## What is built

- A Win32 window paints a software bitmap through the Rust static library. A C++
  shim registers foobar2000's `user_interface_v3` and delegates playback, DSP,
  playlists, library, title formatting, shortcuts and hosted Default UI elements.
- The playlist has virtual rows, group headers, art, sorting, keyboard editing,
  queue marks, tabs and a manager. Layout Editing Mode supports splits, named tabs,
  saved layouts, hidden panes, hosted-element settings and locked dividers.
  Album art and Now playing are native panes. The Look, toolbar, titlebar, status
  bar, tooltips, tray and menu bar respond to events.
- The Spectrum element draws bars or a spectrogram with loudness or peaks.
  It opens the after-DSP stream at playback start and catches up from the track or
  seek boundary. The optional first-in-chain tap captures before DSP, retires stale
  chunks on seek and gapless track changes, and estimates a rebuilt chain's origin
  from the output frontier. ReplayGain tracks the active decoder's scale through
  track changes and playback restarts. BS.1770 weights depend on the channel mask.
  The spectrogram drops old-height columns on resize. The frame clock follows the
  window's monitor and uses DWM phase on the primary at its matching refresh
  (D-141 to D-150, D-157).
- The tap sizes its FIFO from the stream format and device buffer, learns from queue
  pressure, preserves pending audio through growth and frees its storage at stop or
  removal. Capture generation checks and single-writer ownership protect setup
  and teardown. UI scratch PCM and DWM phase lookup are deferred until needed
  (D-158).

## Windows verification

UI format, release Clippy with warnings denied, and 1,310 release tests passed.
Mockup format, release Clippy with warnings denied, and 353 release tests passed.
The C++ shim tests and the component package build passed. The sandbox build
linked the existing SDK project outputs with MSBuild file tracking disabled.

Each revision rendered 256 PNGs from a separate Cargo target. All 256 PNGs were
byte-identical to `f904c6a`, including the inspected Spectrum and Spectrogram
shots. Main and the merge both started in the off-screen testbed.

The separate pin review exercised the native tray menu on a hidden desktop with a
private taskbar fixture. Posted playback and shell events covered menu dismissal,
tooltip updates, re-add, refusal, restoration, and retry across `TaskbarCreated`.
Eleven pin-migration reversion probes and two tray regression tests failed at their
expected assertions. The older pin comparison changed the focused hex field in
`look-colour-keys` and `look-picker-edit-menu` (D-151 to D-156).

Before the merge, the muted visualizer testbed exercised continuous and gapless
capture at stereo and 8-channel 192 kHz. The first burst arrived at 0.125 s with
no gaps before removing the tap. Backward and forward seek, tap removal and re-add,
and stop were exercised. Regression tests cover FIFO size, growth, order and
throughput, release during a write, stale capture generations, first-sample delivery,
ReplayGain, spectrogram resize and clock setup (D-157, D-158).

## Budgets

The pre-merge visualizer comparison used 20 s of moving bars at 144 Hz in a muted,
off-screen testbed. CPU is total process time as a share of one core.

| Measure | `f784805` | `1b97231` | `b871719` |
|---|---:|---:|---:|
| Playing CPU | 14.21% | 11.87% | 12.34% |
| Playing private memory | 27.27 MiB | 58.32 MiB | 26.60 MiB |
| Stopped private memory after playback | 22.20 MiB | 51.39 MiB | 18.55 MiB |
| Stopped CPU | 15.6 ms / 15 s | 0 ms / 15 s | 0 ms / 60 s |

The adaptive stereo queue settled at 231,525 samples (0.88 MiB). The worker
accounted for 9.06% of a core and the UI thread 2.50% on `b871719`. The bars ran
near 288 frames per two seconds. The same-profile comparison with Default UI
measured 26.3 vs 16.3 MiB playing and 14.9 vs 7.6 MiB before playback.
The pin review separately found one 15.625 ms tick across three 45 s stopped runs
for each revision and zero in each of the six minimized runs. Its DLL grew
533,504 bytes, mainly shared toolkit code and data (D-156).

A single matched tap-first stereo playback sample on the new pin ran the bars at
about 144 Hz on both builds. The merged tap reclaimed its storage after stop.

| Measure | Main `f904c6a` | Merged DLL |
|---|---:|---:|
| Playing over 20 s, one core | 12.10% | 12.88% |
| Playing private memory | 27.96 MiB | 24.45 MiB |
| Stopped private memory | 20.03 MiB | 16.38 MiB |
| Stopped CPU over 15 s | 0 ms | 0 ms |

The startup rerun used three fresh launches with the same persisted two-item
playlist under each Windows launch context. The documented shim timing stops
before the first paint. Values are medians with ranges in ms (D-159).

| DLL | Normal account `ui_init` | Managed sandbox `ui_init` |
|---|---:|---:|
| `f784805`, pin worker build | 17.76 (16.35–19.51) | 74.45 (72.41–77.47) |
| `f784805`, visualizer baseline build | 16.35 (15.18–20.00) | 80.77 (75.55–165.39) |
| `f904c6a` | 13.64 (11.84–17.92) | 91.60 (77.65–133.52) |
| Merged DLL | 15.37 (13.35–27.73) | 128.47 (77.11–137.91) |

The main probe spent 0.32–0.79 ms in the graphics constructor under the normal
account and 66.99–122.88 ms in the sandbox. With the normal account, `ui_init`
plus the first paint was 17.61, 59.59 and 27.77 ms. The wall span to the first
blit was 40.72, 142.50 and 67.53 ms. The component's main-thread work passed the
50 ms target in two of three runs. The full wall span passed in one.

## Open items

- Startup budget, physical monitor moves, duration-changing DSP, and Wine. The
  original visualizer review item 11 remains unconfirmed. The Tilt label was
  independently corrected.
- The accent fallback if foobar2000 supplies a non-null icon that `CopyIcon`
  rejects. If the warm-up worker begins drawing glyphs, it needs to select Swash.
- Owner review of the shots, real 150% DPI and remaining manual Windows gestures.
  An actual Explorer restart is outside the tray fixture.
- The column editor, adjustable widths and order, group collapse, and dragging rows
  to other apps. Locked playlists and foobar2000's own save, load and clipboard
  dialogs retain their earlier live-test gaps. The release workflow has yet to run.
