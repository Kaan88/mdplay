# State

`mdplay-vranges` includes `main` at `6b02030`. The x64 foobar2000 UI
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
  Spectrogram hover uses the painted device-pixel column and row, including
  the newest column at fractional DPI; unpainted rows have no readout.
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

Main's cleanup retains queued tap identities, rejects earlier seek flushes,
releases paused streams on source change and hardens tray and timer handling
(D-235 to D-245).

## Verification and budgets

Formatting and release Clippy pass in both workspaces. The branch passes 1,455
UI tests, 373 mockup tests, all three shim executables, the component build and
import check. All 299 shots match the parent byte for byte. The cross-DPI test
checks painted and unpainted plot pixels; it failed on the reported 128-DPI
bottom row when the lookup fix alone was reverted, then passed when restored.

Under concurrent load, 60-second samples before/after used 14.7/14.7 MiB
stopped and 19.4/18.5 MiB paused. CPU growth was zero in stopped and paused
samples; stopped/minimized used 0/16 ms, playing 797/703 ms, and playing
minimized 203/188 ms. The loaded `ui_init` samples were 97.52/77.16 ms, above
target without first paint; short comparison runs gave 76.09/76.17 ms, also
above. Loaded 10-second Default UI comparisons found 7.6/7.1 MiB added stopped
and 6.2/5.6 MiB paused. Loaded warm-shot samples for the 150% spectrum were
2.26/2.20 ms before and 2.16 ms after; the 150% colour picker was 12.43/9.08 ms
before and 7.73 ms after. These are single samples under load, not an
uncontended frame or startup comparison; minimized idle had nonzero growth.

Main's earlier seek probe recorded 30 notifications and flushes in that order;
this observation does not establish an SDK ordering guarantee (D-245). D-166
and D-170 document visualizer memory and idle comparisons; the 64 MiB cap and
visible pause retention are exceptions to the 15 MiB added-memory budget.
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
- Profile startup through first paint. `Gfx::new` dominates under the managed
  sandbox and the full span exceeded 50 ms in two of three `f904c6a` runs.
- Move the ReplayGain settings read off the playback thread when the SDK
  provides a supported route.
- Handle a seek during a chain-edit flush. Burst confirmation now rejects a
  flush already published when the latest seek was notified; if the matching
  flush arrived before that notification, capture can stay on the core stream
  until a later flush or track change.
- Handle a spill-cap hit during format growth.
- Bound the combined native-icon failure and fallback wait to one second.
- Latch other held presses when capture is lost during a re-entrant host call.
- Share card corner coverage with the toolkit.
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
