# State

`mdplay-cleanup` includes `main` at `8a22521`. The x64 foobar2000 UI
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

After merging `8a22521`, formatting and release Clippy passed in both Rust
workspaces, along with 1,415 UI tests, 365 mockup tests and all three shim
executables. The release DLL built and its import check passed. All 288 shots
matched main byte for byte. At 150% scale the 100k-row paging and dragging
warm-paint medians were 1.99 and 2.03 ms (maxima 2.25 and 2.30 ms).

An off-screen testbed probe recorded 30 seek callbacks and 30 DSP flushes,
with 20 inter-seek intervals below 250 ms. Every flush began after its paired
callback, by 0.363–0.743 ms, and every flush was published after the callback's
generation snapshot. The probe used the performance counter and was removed
from the final build. This observation does not prove every scheduling order.

Before this merge, back-to-back off-screen 10 s samples of main `8a22521` and
the cleanup branch were guarded against Cargo and Rust compiler activity.
Stopped and paused CPU were 0/0 ms; stopped private memory was 14.9/14.8 MiB
and paused was 26.4/26.4 MiB. Playing CPU was 844/531 ms and private memory
26.4/26.4 MiB. Playing minimized was 31/31 ms; stopped minimized was 0/0 ms
and 18.4/18.2 MiB. Managed-context `ui_init` was 81.00/141.88 ms; this single
pair does not explain the variability, and first paint was not timed. A second
pair was discarded when a build overlapped it.

Earlier main verification: formatting, release Clippy, 1,406 UI and 365 mockup tests, the shim, package
build and import checks passed. All 287 shots shared with `a70be45` match byte
for byte. The branch's sole additional shot, `playlist-drag-out`, shows selected
tracks after the insertion marker clears. The ABI test passed at event value
18 and failed at 19. Separate C++ reverts caught a false invalidation return
and a missing ABI event call.
Posted testbed gestures verified empty-strip creation, tab reorder, middle
click closure, and local Escape. The headless driver covers the modal outcomes.

A posted diagnostic in foobar2000 2.26.3 verified a native data object and
`CF_HDROP` for a local WAV. `SetData` and `GetData` both succeeded for the Copy
preference. Undoing a row insertion notified and invalidated the captured origin.

One off-screen start per build, from main `a70be45` to merged `53960f5`, measured
13.20/13.12 ms of shim startup before first paint. Stopped private memory was
12.80/12.37 MiB with 16/0 ms CPU over 60 seconds. Warm row-drag paint was
1.02/1.03 ms, tab reorder 0.98/0.98 ms, and the outgoing state 0.99 ms before
the GDI blit.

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
