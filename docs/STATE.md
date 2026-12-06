# State

`mdplay-groups` includes `main` at `8a22521`. The x64 foobar2000 UI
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
- Grouping supports two header levels, custom title-format keys and labels,
  and folds at either level. Metadata rebuilds show flat rows. Folded
  headers use cached selection and count as visible for playback follow
  (D-190 to D-199).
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

Formatting, release Clippy, 1,450 UI and 384 mockup tests, 298 shots, the shim,
package build and import checks passed after merging `8a22521`. All 285 shared
shots matched. The 13 additions cover columns, F2, and outgoing row drag. All seven
re-check regressions and two existing grouping checks failed in the reversion
build. Posted native input opened F2 on a grouped track and collapsed the album
after cancelling. The headless driver covers OLE handback and cancellation.

With 50,000 folded tracks, the native playback callback median fell from
856.2 µs to 60.0 µs. On 100,000 tracks, peak warm nested-group paint at 100%
and 150% DPI went from 1.99 to 1.89 ms. Three native starts through first paint took
144.16–186.72 ms before and 128.71–174.64 ms after. Both missed 50 ms.
Stopped private bytes above Default UI fell from 8.9 to 8.2 MiB. Stopped and
minimized samples used 0 ms CPU per 60 seconds in both builds. The matched
settled pause samples each used 31.25 ms over 60 seconds.

Earlier native drag checks exercised tab creation, reorder and closure, local
Escape, `CF_HDROP` for a local WAV, and origin invalidation after Undo (D-200
to D-205). The outgoing shot shows selected rows after the marker clears.

The earlier F2 run on 20,000 entries referencing four WAVs measured 0.79–1.02 ms
at F2 and 1.44–1.76 ms at Enter. The corresponding startup control measured
76.25–77.65 ms before first paint. D-186 to D-189 record the native tag tests.
D-168 records the startup phase split, D-174 the 100,000-track scrollbar test,
and D-176 to D-178 the overlay frame benchmarks. The earlier visualizer testbed
runs cover gapless repeats, seeks, restarts, buffer changes and multichannel
weights. D-166 and D-170 record their memory and idle comparisons.
D-151 to D-156 record toolkit and tray checks.

Phase 7 direct Default UI layout import was dropped (D-230).

## Open items

- Grouping still has edge cases around a same-count replacement before callback
  registration, worker failure notification and the 8 KiB view read limit.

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
- A column editor, nested splits in tabs, repeat hosted elements
  and empty elements remain open. Locked playlists and native playlist dialogs
  retain the gaps in D-080 to D-088.
