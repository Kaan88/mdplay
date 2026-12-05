# State

`mdplay-vis` integrates `main` at `019b5db` and the visualizer review branch at
`1587aed`. The code map is [CODE.md](CODE.md), the plan is [PLAN.md](PLAN.md),
and the design and decisions are in [DESIGN.md](DESIGN.md) and
[DECISIONS.md](DECISIONS.md).

## Component and interface

- The x64 foobar2000 UI component paints a software bitmap in Rust and presents
  it through GDI. The C++ shim delegates playback, DSP, playlists, library,
  title formatting, shortcuts and hosted Default UI elements to foobar2000.
- The UI and mockup pin the toolkit at `487c9bf8` and use Swash for glyphs.
  The native UI uses `windows-sys` 0.61.2 and the shim imports OLE helpers from
  `combase.dll` (D-151 to D-154). The toolkit owns the tray and mdplay restores
  a window hidden to an icon that was lost (D-152, D-155).
- The playlist supports virtual rows, grouping, art, sorting, keyboard editing,
  queue marks, tabs and a manager. Layout Editing Mode supports splits, named
  tabs, saved layouts, hidden panes, hosted elements and locked dividers.
- Playlist, saved-layout and layout-tab name fields have undo and redo
  (D-157). mdplay's own playlist Remove uses danger ink (D-158). Rounded cards
  preserve the backdrop through antialiased and shadowed edges, the editing
  banner stays opaque, and frosted art keeps the bars key through its lower
  corners (D-159, D-160, D-163). Accepting an unchanged automatic tab title
  leaves it automatic, clears validation errors and accepts host titles beyond
  the override length limit (D-161, D-164).

## Visualizer

- The Spectrum element draws bars or a spectrogram with loudness or peaks.
  Its optional first-in-chain tap distinguishes gapless repeats of the same
  file, retires stale runs after seeks and track changes, and follows the
  output clock through restart and device reopen. ReplayGain follows the
  active decoder. Channel masks set BS.1770 weights, spectrogram resize
  discards old-height columns and pacing follows the window's monitor
  (D-141 to D-150, D-166, D-169).
- The tap falls back to the core stream when it has no playable audio.
  Both sources share an analysis epoch and a playhead snapshot. The note
  waits 450 ms on the existing frame clock. The wrong-position note warns
  that track changes can flush earlier DSPs and affect gapless playback
  (D-169, D-170).
- Capture sizes the queue from the device buffer and stream format, with a
  64 MiB PCM cap. Pause retains the tap queue, hiding the pane frees it and
  keeps the core backlog, and stop frees both (D-167, D-169, D-170).

## Verification

On Windows, both Rust workspaces passed fmt and release Clippy with warnings
denied. The UI passed 1,323 release tests and the mockup passed 353. The shim
tests and MSBuild component package build passed.

All 268 shared shots match `019b5db` byte for byte. The merge also renders
`spectrum-tap-fallback` (the note after sustained fallback) and
`spectrum-tap-late` (the gapless warning). Both match `1587aed` and were
inspected, along with `backdrop-cards-bars`.

The visualizer's earlier muted testbed runs covered same-file gapless repeat,
seek, restart, Null Output reopen, tap removal and re-add, and pause and tab
return with 1 s and 5 s buffers. Earlier runs also covered a gapless format
change at 8-channel 192 kHz. The D-170 probe retained one analysis epoch through
stream-to-tap handoff. The large buffer needs the core backlog on tab return.

D-151 to D-156 record the toolkit and tray verification. The tray test used a
private taskbar fixture for the native menu, tooltip, refusal, re-add and retry.

## Budgets

The 64 MiB PCM cap and retaining the tap queue during a visible pause are
accepted exceptions to the 15 MiB added private-memory budget. In a same-profile
stereo test with a 5 s buffer, mdplay used 30.0 MiB playing and paused versus
22.8 MiB for Default UI. At stop the pair was 12.6 versus 10.1 MiB (D-170).
The queue scales with the stream format and configured device buffer.

In D-170, two matched 18 s samples of silent playback gave these ranges for
main `f904c6a` and the visualizer branch `2fd6b87`. CPU is a share of one core.

| State | Main CPU / private MiB | Visualizer branch CPU / private MiB |
|---|---|---|
| Hidden tab | 1.48–1.65% / 27.14–27.24 | 0.52–1.82% / 27.74–28.00 |
| Minimized | 0.17–0.61% / 27.71–27.80 | 0.26–0.78% / 28.05–28.84 |

The `1587aed` package gave 1.82% / 27.59 MiB hidden and 0.78% / 28.61 MiB
minimized, and 0 ms CPU over each 5 s paused and stopped sample. Releasing the
core stream caused a buffer-length gap on tab return, so retention remains.

The earlier adaptive tap work reduced playing private memory from 58.32 MiB
at `1b97231` to 26.60 MiB at `b871719`. Matched moving-bar playback used
11.87% and 12.34% of one core, with `f784805` at 14.21% and 27.27 MiB.
D-168 records the startup context comparison on `f904c6a`. Its median shim
`ui_init` was 13.64 ms under the normal Windows account and 91.60 ms in the
managed sandbox.

In an off-screen stopped smoke test with the same empty profile, the shim's
`ui_init` median and range over three launches were 11.28 (10.21–11.36) ms on
`019b5db` and 10.26 (9.11–11.63) ms on the merge. The final 10 s stopped
samples recorded 0 and 0 ms of CPU and private memory of
12.89 and 12.72 MiB respectively. All six launches closed cleanly.

The main card work recorded a median warm `backdrop-cards-bars` paint of
2.06 ms, with a maximum of 3.54 ms over ten runner executions (D-165). The two merge shot runs
measured 3.30 ms on main and 2.08 ms on the merge for that shot.

## To-do

- Startup through first paint exceeded 50 ms in 2 of 3 runs on `f904c6a` (`Gfx::new` dominates in sandbox). It needs its own task.
- `component/src/tap.cpp:47` — a Converter chain can claim the tap writer.
- `component/src/pure.h:1615` — account for 32-bit run epoch wraparound.
- `component/src/pure.h:1201` — a queued raw track address could be reused.
- `component/src/pure.h:1397` — capture destruction can wait indefinitely if the playback thread was killed during a write.
- `component/src/tap.cpp:61` — move the ReplayGain settings read off the playback thread. SDK `replaygain.h:53` gives no worker-thread guarantee.
- `component/src/pure.h:1617` — handle a seek during a chain-edit flush.
- `component/src/pure.h:1637` — prevent burst confirmation from matching an earlier flush.
- `component/src/pure.h:1451` — a cap hit during a spill leaves the tap on the stream until the next seek or track.
- `component/src/vis.cpp:363` — release a leftover stream after switching to After DSP while closed.
- Live checks with a tempo or skip-silence DSP, physical monitor moves, and Wine.
  Original visualizer review item 11 remains unconfirmed.
- `ui-rs/src/ui/pltabs.rs:849` — undoing to a host playlist name with surrounding whitespace and pressing Enter can queue a trimmed rename.
- The card backdrop matches the painter with local coverage geometry. A shared
  primitive could keep both in sync.
- The accent fallback if `CopyIcon` rejects foobar2000's icon and explicit Swash
  selection if the warm-up worker starts drawing glyphs.
- Owner review of the shots, real 150% DPI and manual Windows gestures, and an
  actual Explorer restart. Column editing, group collapse, dragging rows to
  other apps, repeated hosted elements, empty elements and release remain open.
