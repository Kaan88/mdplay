# State

`mdplay-vranges` starts from `main` at `84e67b1`. The x64 foobar2000 UI
paints a software bitmap in Rust and presents it through GDI. The C++ shim
delegates playback, DSP, playlists, library, title formatting, shortcuts and
hosted Default UI elements to foobar2000. Both Rust workspaces pin the toolkit
at `487c9bf8` and use Swash. The native UI uses `windows-sys` 0.61.2.
See [CODE.md](CODE.md), [DESIGN.md](DESIGN.md) and [DECISIONS.md](DECISIONS.md).

## Interface

- Playlists support virtual rows, groups, art, sorting, editing, selection and
  queue marks, tabs and a manager. The playlist's own Remove uses danger ink
  (D-158). Layout editing supports splits, named tabs, saved layouts, hidden
  panes, hosted elements and locked dividers. Playlist, saved-layout and tab
  names have undo and redo (D-157). Accepting an unchanged automatic tab title
  leaves it automatic, clears errors and accepts long host titles (D-161/D-164).
- The f64 playlist scrollbar uses the toolkit's `BarPointer`. Track paging
  repeats at 200 ms and then 50 ms, and cancels on lost presses or structural
  changes. Wheel or keyboard navigation disarms the repeat. A row update
  rechecks idle hover, and deferred metadata-only events preserve a valid hold
  (D-172 to D-174).
- The Look form's Shadows setting reaches the colour picker, field edit menus,
  command palette and tips. The picker skips shadow work under its fill.
  Field menus and the palette draw the legacy shadow only on the visible strips
  and blend toward it at the requested scale (D-171, D-175, D-176). The mockup
  uses its own presets and the toolkit's default overlay shadow scale.
- Cards retain the backdrop through shadowed and antialiased corners. The
  layout-editing banner stays opaque, and art below a tab strip keeps the bars
  key at its lower corners (D-159, D-160, D-163).
- The toolkit owns the tray. If its icon disappears, mdplay restores the
  hidden window. A failed add starts a 10-second backoff with one immediate
  retry after a pending Explorer restart (D-152, D-155).

## Visualizer

- The Look form accepts exact frequency, bars and spectrogram range endpoints.
  It saves valid ordered pairs, clamps finite values to the existing limits and
  explains invalid entries. The pane menu's presets remain available (D-220).
  Paired drafts revalidate together; frequency changes discard old history,
  idle pictures recolour, and unavailable frequencies show a note (D-221–D-224).
- Spectrum draws bars or a spectrogram with loudness or peaks. The optional
  first-in-chain tap distinguishes same-file gapless repeats, retires stale
  runs after seeks and track changes, and follows the clock through restart
  or device reopen. ReplayGain follows the decoder, channel masks set BS.1770
  weights, resize discards old-height columns, and pacing follows the window's
  monitor (D-141 to D-150, D-166, D-169).
- Empty tap reads fall back to the core stream. Both sources share one analysis
  epoch and playhead snapshot. The fallback note waits 450 ms, and the wrong-
  position note warns about flushing earlier DSPs and gapless playback.
  Capture sizes the queue to the device buffer and format with a 64 MiB PCM
  cap. Pause retains tap PCM, hiding frees it and keeps the core backlog,
  and stop frees both (D-167, D-169, D-170).

## Verification and budgets

The review fixes pass formatting, release Clippy, 1,357 UI and 359 mockup tests,
shim, package and import checks. The 281 shots include the range fields, messages,
Nyquist note and dense bars. Removing all eight fixes made 12 regression tests fail.
Paired 60-second testbed samples under concurrent build load used 14.6/14.3 MiB
stopped and 17.4/19.3 MiB paused before/after. Stopped, paused and stopped
minimized CPU stayed at zero; playing used 469/500 ms and playing minimized
125/125 ms. `ui_init` was 88.90/76.51 ms, above target; the span through first
paint was not measured. The ordinary stopped shot took 0.82/0.82 ms. The 150%
colour picker took 11.04/7.54 ms and the Look dialog 8.26/8.00 ms under load;
the frame budget is not established. The 100,000-row 150% paging median was
1.99/2.06 ms (maxima 2.06/2.78 ms).
An additional 10-second comparison under load measured 7.5 MiB added over
Default UI stopped and 6.6 MiB paused. Its paused CPU was 16 ms for mdplay and
438 ms for Default UI; no equivalent baseline comparison was repeated.

At the earlier merge, all 275 shots matched `c5a989f` pixel for pixel, and all 273 shots
shared with the pre-merge branch still match.
Against `885bb13`, 246 match, including both visualizer notes. The 24 existing
differences are overlay shadows. Five new shots cover Shadows at zero and
scrollbar hover and repeat.

At 150% DPI and default Shadows, four separate 121-frame edit-menu runs gave
5.63, 6.05, 5.79 and 5.69 ms p95. The slowest frame took 7.20 ms (D-178).
The palette measured 4.04 ms median and 4.51 ms p95 at the merge (D-176).
Separate real-draw tests cover the optimized edit-menu and palette paths
(D-177). The 100,000-track shot fixture measured at most 2.45 ms for paging
and 2.11 ms for dragging at 150% DPI on the merge.

The earlier visualizer testbed runs covered same-file gapless repeat, seek,
restart, Null Output reopen, tap removal and re-add, pause and tab return with
1 s and 5 s buffers, and an 8-channel 192 kHz format change. D-170 verified one
epoch through source handoffs. Retaining the core backlog avoids a buffer-
length gap on tab return. The 64 MiB cap and visible pause retention are
accepted exceptions to the 15 MiB added private-memory budget. A paired stereo
5 s run used 30.0 MiB playing and paused versus 22.8 MiB on Default UI. Stopped
was 12.6 versus 10.1 MiB. Hidden/minimized CPU ranges overlapped main in two
18 s samples (D-170).

The tap ring's earlier playing-process private memory was 58.32 MiB at
`1b97231` (D-166). The adaptive queue brought it down to 26.60 MiB at
`b871719`. Matched moving-bar playback used 11.87% and 12.34% of one core
respectively. The `f784805` comparison measured 27.27 MiB and 14.21%.
The D-166 testbed sampled 284–289 frames per two seconds of steady playback
at a requested period of about 6.95 ms. The median interval was about 7 ms.

Main's previous off-screen stopped smoke test measured 10.26 ms median shim
`ui_init`, 0 ms CPU over 10 s and 12.72 MiB private memory. D-168 records the
launch-context startup split and full-span overruns. The earlier 100,000-item
scrollbar run measured 0 ms CPU over 60 s stopped or minimized and 27.16 ms shim
init after D-174. On the merge, the off-screen 100,000-item testbed measured
28.02 ms shim `ui_init` and zero CPU growth over 60 s stopped and 60 s minimized.
Private memory was 15.64 and 15.61 MiB respectively. The posted paging and drag
probe measured 206.29 ms to the first repeat and 61.32–64.37 ms thereafter.
Paging and drag paints peaked at 1.88 ms and 1.53 ms. Posted minimize and hide
messages cleared the held repeat. Both testbed runs closed cleanly.
The overlay optimization runs on existing paints with a popup open and retains
no extra buffers. D-151 to D-156 record toolkit and tray checks.

## Open items

- f32 rounding can hide the clamp warning for `24000.0001`.
- Heavily escaped scripts can make a Look exceed the 4096-byte read limit and
  lose its visualizer ranges on reload.
- Have toolkit `flyout::draw_card` call `shadow_under_frame` before `frame` so
  the picker can return to one form draw. Use the same helper for stock menu
  cards and make the fractional blend fast for all covered shadows, including
  the palette (D-175/D-176).
- Latch scrollbar cancellation when focus or capture is lost during a
  re-entrant host call while track paging is held (`win.rs`).
- Record the scrollbar repeat deadline as armed only after `SetTimer`
  succeeds (`win.rs`).
- Set the neutral shadow multiplier before the visualizer-only paint returns
  early.
- Profile startup through first paint. `Gfx::new` dominates under the managed
  sandbox and the full span exceeded 50 ms in two of three `f904c6a` runs.
- A Converter chain can claim the tap writer. Handle run epoch wraparound,
  possible reuse of a queued track address, and destruction after an interrupted
  write. Move the ReplayGain settings read off the playback thread when the SDK
  provides a supported route.
- Handle a seek during a chain-edit flush and prevent burst confirmation from
  matching an earlier flush. A cap hit during a spill leaves the tap on the
  stream until seek or track change. Release the leftover stream after selecting
  After DSP while closed.
- Undoing to a host playlist name with surrounding whitespace can queue a
  trimmed rename on Enter. Share card corner coverage with the toolkit, fall
  back to accent on `CopyIcon` refusal, and select Swash explicitly if the warm-
  up worker begins drawing glyphs.
- Verify with a tempo or skip-silence DSP, physical monitor moves, real 150%
  DPI, manual Windows gestures, live Explorer restart and Wine. Original
  visualizer review item 11 and owner visual approval remain open.
- Column editing, group collapse, external row dragging, nested splits in
  tabs, repeat hosted elements and empty elements remain open. Locked playlists
  and native playlist dialogs retain the gaps in D-080 to D-088.
