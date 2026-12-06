# State

`mdplay-vranges` includes `main` at `8a22521`. The x64 foobar2000 UI
paints a software bitmap in Rust and presents it through GDI. The C++ shim
delegates playback, DSP, playlists, library, title formatting, shortcuts and
hosted Default UI elements to foobar2000. Both Rust workspaces pin the toolkit
at `487c9bf8` and use Swash. The native UI uses `windows-sys` 0.61.2.
See [CODE.md](CODE.md), [DESIGN.md](DESIGN.md) and [DECISIONS.md](DECISIONS.md).

## Interface

- Header dividers resize playlist columns and title drags reorder them. Widths
  and order persist by stable ID (D-180/D-181). F2 edits the focused cell's raw
  tag for distinct local targets. Escape, outside presses and blur discard the
  draft. Unlisted multi-value fields go to Properties. The asynchronous updater
  checks file permissions and reports failures (D-182 to D-189).
- Playlists support virtual rows, groups, art, sorting, editing, selection and
  queue marks, tabs and a manager. The playlist's own Remove uses danger ink
  (D-158). Layout editing supports splits, named tabs, saved layouts, hidden
  panes, hosted elements and locked dividers. Playlist, saved-layout and tab
  names have undo and redo (D-157). Accepting an unchanged automatic tab title
  leaves it automatic, clears errors and accepts long host titles (D-161/D-164).
- Outgoing rows use foobar2000's OLE data object. A held Shift-drag can Move
  captured rows from a valid source. Deactivation and selection changes leave
  the outgoing drag running. Structural origin edits cancel it, and a close
  waits for cleanup (D-200/D-201, D-203 to D-205). Tab reorder uses the release
  point and honours the lock. Middle click closes a tab and double click on the
  empty strip creates a playlist (D-202).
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
  One-percent frequency spans are accepted, dense-bar damage follows painted
  pixels, and FFT changes preserve columns on an unchanged frequency grid.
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

Formatting, release Clippy, 1,441 UI and 372 mockup tests, shim, package and
import checks pass. Of 298 shots, 276 match main, 12 Look shots differ and ten
visualizer shots are new. Each of the three fixes and the overlapping-bar
follow-up failed its test on a scratch revert and passed after restoration.

Paired 60-second samples under concurrent load used 14.3/14.7 MiB stopped and
18.9/18.6 MiB paused before/after. CPU growth was zero in both stopped, paused
and stopped/minimized samples; playing used 625/750 ms, playing minimized
156/141 ms. `ui_init` was 80.62/75.82 ms, above target; the span through first
paint was not measured. Loaded main/branch warm shot samples were 0.83/0.83 ms
stopped, 1.86/1.84 ms at 150%, and 7.35/7.24 ms for the 150% colour picker.
These single-frame samples do not establish the frame budget.
An after-only 10-second comparison under load found 7.2 MiB added over Default
UI stopped and 5.2 MiB paused; no new baseline comparison was taken.

Main previously passed 1,406 UI and 365 mockup tests and 288 shots. Posted
gestures verified playlist creation, tab reorder, middle-click closure and local
Escape; its headless driver covers outgoing-drag modal outcomes. A posted test
verified a native data object and `CF_HDROP` for a local WAV.

Earlier tests cover native tag editing, gapless playback, seeks, restarts, buffer
changes and multichannel weights. D-166 and D-170 document visualizer memory and
idle comparisons; the 64 MiB cap and visible pause retention are exceptions to
the 15 MiB added-memory budget. D-168 and D-174 cover startup and scrollbar
measurements; D-176 to D-178 cover overlay frame benchmarks.

Phase 7 direct Default UI layout import was dropped (D-230).

## Open items

- f32 rounding can hide the clamp warning for `24000.0001`.
- Heavily escaped scripts can make a Look exceed the 4096-byte read limit and
  lose its visualizer ranges on reload.
- For F2, reject remapped field names, release captures on quit, allow clearing
  a mixed selection to empty, and end the draft when the row leaves the view.
  Preserve stored columns at the 64 KiB boundary and keep header drop indices
  consistent with more than 16 text columns configured.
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
- Check the returned effect for mdplay's object in Default UI and for Explorer
  on Shift-move. Also check actual OLE cursor feedback, handback and Escape.
- Review edge cases: duplicates or stale indices when a foreign view targets
  the origin, Escape or close during a target's `Drop` reporting Cancelled,
  a marker left when `dt_drop` finds the app borrowed, and rebuilding the
  data object when the pointer repeatedly crosses the window edge.
- A column editor, group collapse, nested splits in tabs, repeat hosted elements
  and empty elements remain open. Locked playlists and native playlist dialogs
  retain the gaps in D-080 to D-088.
