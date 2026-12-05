# State

`mdplay-vis` includes `main` at `f904c6a`, the visualizer review and budget work,
and the tap resynchronization follow-up (D-160). The plan is in [PLAN.md](PLAN.md),
the measurement and build recipes are in [CODE.md](CODE.md), and the design and
its history are in [DESIGN.md](DESIGN.md) and [DECISIONS.md](DECISIONS.md).

## Toolkit and Windows

- The UI and mockup pin `markdown-shared-rs` at `487c9bf8`. Both painters use
  Swash, fontique's Windows font enumeration and GDI presentation (D-151).
  The native UI uses `windows-sys` 0.61.2. The toolkit and mockup use 0.59.
  The shim imports its OLE helpers from `combase.dll` (D-154).
- The toolkit owns the tray icon. mdplay restores a window hidden to an icon
  the toolkit loses. A failed add waits 10 s before ordinary retries, with an
  immediate retry after `TaskbarCreated` (D-152, D-155).
- The Look form uses explicit Apply for the hex field. Applying an unchanged hex
  selects Custom, an outside press saves a changed draft, and Cancel or Escape
  discards it. The app supplies English edit-menu labels (D-151, D-153).

## What is built

- A Win32 window paints a software bitmap through Rust. The C++ shim delegates
  playback, DSP, playlists, library, title formatting, shortcuts and hosted
  Default UI elements to foobar2000. The playlist has virtual rows, grouping,
  art, sorting, keyboard editing, queue marks, tabs and a manager. Layout
  Editing Mode handles splits, tabs, saved layouts and hosted-element settings.
- The visualizer draws Spectrum or Spectrogram with loudness or peaks. The
  optional first-in-chain tap uses track-end markers for gapless repeats of the
  same file. The reader retires obsolete runs on seeks and track changes,
  tracks output clock resets independently of ReplayGain, and tries the core
  stream whenever the tap has no playable audio (D-157, D-160).
- Pausing retains queued tap audio. Hiding the pane releases the tap buffer and
  keeps the core backlog available until playback stops. The tap's format-sized
  queue grows within a 64 MiB PCM limit and frees storage at stop or removal.
  Source changes use one playhead snapshot to avoid rereading the same audio
  (D-158, D-160).
- The 7.1 rear pair has unit BS.1770 weight. Spectrogram resize discards old
  pending columns. The frame clock follows the window's monitor. UI scratch
  PCM and DWM phase lookup are deferred until needed (D-157, D-158).

## Windows verification

UI format, release Clippy with warnings denied, and 1,311 release tests passed.
Mockup format, release Clippy with warnings denied, and 353 release tests passed.
The shim tests and component package build passed. All 256 existing PNGs matched
`77b8370` byte for byte. The new `spectrum-tap-fallback` shot shows the after-DSP
source note above moving bars. Spectrum and Spectrogram were inspected.
Independent reversion builds failed at their targeted C++ assertions.

The muted off-screen testbed repeated the same 8 s WAV gaplessly with one DSP
instance and new tap runs. Playback restart and a real switch to Null Output
reset the output clock and created fresh DSP instances. Unpause and tab return
used available audio with both the 1 s and 5 s output buffers. The core stream
covered tab return until the tap resumed. Two posted seeks anchored the final
7 s target. The retained-instance restart and clock regression are covered by
the pure tests. Both testbed runs closed cleanly.

Previous muted runs covered gapless format changes at stereo and 8-channel
192 kHz, seek, tap removal and re-add, and stop. The tray review used a private
taskbar fixture to exercise native menus, tooltip updates, re-add, refusal,
restoration and retry. D-151 to D-156 record the pin comparison.

## Budgets

The earlier matched stereo comparison used 20 s of moving bars at 144 Hz. The
adaptive queue reduced playing private memory from 58.32 MiB at `1b97231` to
26.60 MiB at `b871719` (27.27 MiB on `f784805`). Playing CPU on those three
builds was 11.87%, 12.34% and 14.21% of a core respectively. The first pin-merge
comparison measured 12.88% of a core and 24.45 MiB playing on `77b8370`, and
0 ms of CPU over 15 s stopped.

The follow-up used one 10 s muted stereo tap playback sample per build with a
5 s output setting. The measurements are the full process. Both drew near
144 Hz. The paused queue stays allocated until playback resumes, the pane is
hidden, or playback stops.

| Measure | `77b8370` | D-160 |
|---|---:|---:|
| Playing CPU, one core | 17.63% | 13.43% |
| Playing private memory | 33.34 MiB | 33.22 MiB |
| Paused private memory | 28.25 MiB | 35.84 MiB |
| Stopped private memory | 20.14 MiB | 20.1 MiB |
| Stopped CPU over 5 s | 0 ms | 0 ms |

D-159 records startup with three fresh launches per context and a persisted
two-item playlist. Current main `f904c6a` had a median `ui_init` of 13.64 ms
under the normal account and 91.60 ms in the managed sandbox. The instrumented
main tracked both the first paint and the wall span to the first blit. The
visualizer follow-up adds no startup setup. The SDK work starts with the pane or
playback.

## To-do

- Startup through first paint exceeded 50 ms in 2 of 3 runs on main (`Gfx::new` dominates in sandbox). It needs its own task.
- `component/src/tap.cpp:47` — a Converter chain can claim the tap writer.
- `component/src/pure.h:1611` — account for 32-bit run epoch wraparound.
- `component/src/pure.h:1197` — a queued raw track address could be reused.
- `component/src/pure.h:1393` — capture destruction can wait indefinitely if the playback thread was killed during a write.
- `component/src/tap.cpp:61` — move the ReplayGain settings read off the playback thread. SDK `replaygain.h:53` gives no worker-thread guarantee.
- Live checks with a tempo or skip-silence DSP, physical monitor moves, and Wine.
  Original visualizer review item 11 remains unconfirmed.
- The accent fallback if `CopyIcon` rejects foobar2000's icon and explicit Swash
  selection if the warm-up worker begins drawing glyphs.
- Owner review of the shots, physical 150% DPI, Windows gestures and an actual
  Explorer restart. The column editor, group collapse, dragging rows to other
  apps and the release workflow remain open.
