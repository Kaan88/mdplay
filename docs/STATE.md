# State

`main` is at `f784805`, the merge that brings the native visualizer into mdplay.
`mdplay-vis` carries its review fixes (D-151). The shared toolkit remains pinned at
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

- Windows release checks passed for the UI (fmt, Clippy with warnings denied, 1302 tests,
  256 shots), mockup (fmt, Clippy, 350 tests), the shim and the DLL package. The sandbox
  needed MSBuild's tracking disabled and a forced rebuild. The Spectrum and Spectrogram
  shots show the bars and meter, and the sweep and frequency rows, respectively.
- In a muted, off-screen testbed driven by posted messages, two 45 s sweep files played with
  the tap first. It captured the first burst at 0.125 s, continued after seeks to 7 s and 41 s,
  captured the next track from zero across a gapless transition, and recovered from removing
  and re-adding the tap on the second track. The rebuilt run's burst timestamps were 3.3 ms
  early against the WAV. Volume stayed muted. The testbed was closed.
- The first-run and gapless shots showed integrated loudness without a partial marker.
  A separate after-DSP run also read the first burst at startup and on a gapless transition.
  The mid-track re-add showed partial figures after the source changed. Both sources retained
  the original scale until foobar2000 restarted the decoder with the new -6 dB preamp.
  The spectrogram cleared and began filling at the new height during a posted testbed resize.
- The 8-channel 192 kHz capacity, 7.1 weighting and spectrogram column handoff are covered
  by regression tests. Tested on one 144 Hz monitor. A physical monitor move, Wine,
  8-channel playback through a device, timing through a duration-changing DSP, and a
  sample-exact gain transition after DSP remain unverified.

## Budgets

A 15 s sample in the same muted stereo testbed, one process core, with moving bars.
These are individual runs with timing logging enabled.

| Measure | Before | After |
|---|---:|---:|
| Playing CPU | 2218.8 ms (14.78%) | 2859.4 ms (19.05%) |
| Stopped CPU | 15.6 ms (0.10%) | 0.0 ms (0.00%) |
| Playing private memory | 29.56 MiB | 57.68 MiB |
| Stopped private memory after playback | 23.93 MiB | 51.49 MiB |
| Logged UI startup, one sample | 135.19 ms | 101.13 ms |

The ring accounts for about 28 MiB of the private-memory increase. It is allocated when
before-DSP capture is first armed and retained until unload. That exceeds the original memory
budget with the tap in use. No before-DSP buffer is allocated for after-DSP-only playback.
Steady playback delivered 284–289 frames per 2 s at a requested period of about 6.95 ms.
The median interval was about 7.0 ms. Both startup samples exceeded the 50 ms budget.
The full-window shot runner took 1.05 ms for Spectrum
and 1.40 ms for Spectrogram, and 2.13 ms and 2.14 ms at 150%.

## Next

The owner reviews the visualizer's appearance in the shots. Column widths, column order
and a column editor, group collapsing, and dragging playlist rows out remain open.
Wine verification is deferred until before the first release. The release workflow
has yet to run.
