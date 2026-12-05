# State

The performance baseline is main at `f784805`, the merge that brought the native visualizer into mdplay.
`mdplay-vis` carries its review fixes and the follow-up budget work (D-151 and D-152). The shared toolkit remains pinned at
`1fe58d6` in the UI and mockup. The plan is in `PLAN.md`, the code and testbed recipes
in `CODE.md`, and the decisions in `DECISIONS.md`.

## What is built

- The x64 foobar2000 UI module paints one Win32 window through a C++ SDK shim and a Rust
  static library. The shim delegates playback, DSP, library, playlists, title formatting,
  shortcuts and hosted Default UI elements to foobar2000.
- The playlist has virtual rows, grouping, artwork, headers and sorting, keyboard editing,
  queue marks, tabs and the playlist manager. Layout Editing Mode supports tabs containing
  sub-layouts, named tabs, saved layouts, hidden panes, stored hosted-element settings and
  locked dividers. The look, toolbar, titlebar, status bar, tooltips, tray and menu bar are
  event-driven. The Album art and Now playing panes are native.
- The Spectrum element draws bars or a spectrogram and a loudness or peaks column. Its
  worker reads the core stream after DSP by default. The optional first-in-chain mdplay tap
  provides before-DSP samples. The reader removes the active decoder's ReplayGain scale and
  refreshes it when playback restarts or changes track.
  Its reader retires stale heads on seek and track changes. The tap is armed before output
  fills when its pane is ready, and a mid-track chain change uses the buffered output frontier
  to estimate the new run's origin.
- 7.1 rear channels have unit BS.1770 weight. A spectrogram resize drops pending columns at the
  old height. The visualizer follows the window's monitor refresh, using DWM's blank phase
  on the primary display when its rate agrees.

## Verification

- Windows release checks passed for the UI (fmt, Clippy with warnings denied, 1304 tests,
  256 shots), mockup (fmt, Clippy, 350 tests), the shim and the DLL package. The Spectrum
  and Spectrogram shots were inspected. The build used MSBuild without file tracking in
  the sandbox and linked the built SDK project outputs.
- The tap sizes its FIFO from the actual audio format and the device buffer. It learns from
  queue pressure, preserves unread audio through growth and frees the buffer on stop or removal.
  Regression tests cover initial size, growth and order, 8-channel 192 kHz throughput, release
  during a write, stale capture generations, and first-use PCM and DWM timing.
- The muted testbed ran the tap across stereo and 8-channel 192 kHz WAVs. The first burst of the
  gapless track arrived at 0.125 s with no capture gaps before removing the tap. Backward and
  forward seeks resumed, and removing, re-adding and stopping the tap were checked. The tap
  reported a release both on removal and at stop. Earlier D-151 checks covered ReplayGain
  and a spectrogram resize.
- Original review item 11 remains unconfirmed. The Tilt menu label was independently corrected.
  A physical move across monitors, Wine, and timing through a duration-changing DSP remain open.

## Budgets

Matched muted, off-screen moving-bar samples on one 144 Hz monitor. Playing measurements are
20 s per build. UI startup is the shim's entry-to-return time, before the first paint.
Startup entries show the median of three launches and the range in parentheses.

| Measure | main f784805 | Previous 1b97231 | D-152 |
|---|---:|---:|---:|
| Playing CPU, one core | 14.21% | 11.87% | 12.34% |
| Analysis worker CPU, one core | 9.76% | 8.82% | 9.06% |
| UI thread CPU, one core | 3.90% | 2.65% | 2.50% |
| Playing private memory | 27.27 MiB | 58.32 MiB | 26.60 MiB |
| Stopped private memory after playback | 22.20 MiB | 51.39 MiB | 18.55 MiB |
| Stopped CPU | 15.6 ms / 15 s | 0 ms / 15 s | 0 ms / 60 s |
| UI startup without tap | 78.06 (72.22–127.95) ms | 103.75 (85.25–104.20) ms | 72.56 (72.47–73.09) ms |
| UI startup with tap | 80.21 (71.57–133.66) ms | 74.46 (73.99–79.72) ms | 74.95 (74.01–82.72) ms |

The stereo PCM queue settled at 231,525 samples, about 0.88 MiB. The earlier 19.05% sample
from D-151 did not recur under the matched fixture. In each build the analysis worker accounted
for most of the process CPU. The moving bars ran near 288 frames per two seconds.
The PCM scratch buffer and DWM blank-phase lookup are deferred until the visualizer runs.
The same-profile Default UI comparison measured 26.3 vs 16.3 MiB playing and 14.9 vs
7.6 MiB stopped before playback. The final build used 0 ms CPU in the 8 s paused sample.
The shot runner measured full Spectrum paint at 1.01 ms at 100% and 2.25 ms at 150%, and
Spectrogram at 0.97 ms and 2.15 ms respectively.

Startup remains over 50 ms on every tested revision. The matched candidate timing attributes
67–76 ms to general `App::new` construction, with under 0.1 ms in frame clock setup.
The startup budget is still open.

## Next

The owner reviews the visualizer's appearance in the shots. Column widths, column order
and a column editor, group collapsing, and dragging playlist rows out remain open.
Wine verification is deferred until before the first release. The release workflow
has yet to run.
