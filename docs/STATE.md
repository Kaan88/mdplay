# State

`mdplay-groups` includes `main` at `6b02030`. The x64 foobar2000 UI
paints a software bitmap in Rust and presents it through GDI. The C++ shim
delegates playback, DSP, playlists, library, title formatting, shortcuts and
hosted Default UI elements to foobar2000. Both Rust workspaces pin the toolkit
at `487c9bf8` and use Swash. The native UI uses `windows-sys` 0.61.2.
See [CODE.md](CODE.md), [DESIGN.md](DESIGN.md) and [DECISIONS.md](DECISIONS.md).

## Interface

- Header dividers resize playlist columns and title drags reorder them. Widths
  and order persist by stable ID (D-180/D-181). F2 edits the focused cell's raw
  tag for distinct local targets when the row is visible. Escape, outside presses,
  blur and a row leaving the view discard the draft (D-246). Unlisted multi-value fields go to Properties. The asynchronous updater
  checks file permissions and reports failures (D-182 to D-189).
- Grouping supports two levels, custom title-format keys and labels, and folds
  at either level. Rebuilds preserve the viewport and update drop markers.
  Folded headers use cached selection and count as visible for playback follow
  (D-190 to D-199, D-247, D-248).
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

After merging `6b02030`, formatting, release Clippy, 1,465 UI tests, 384 mockup
tests, all three shim checks, the package and its DLL import check passed.
All six regressions failed with their fixes reverted. All 298 shots match
`d714eb1`. Against `6b02030`, 93 match, 195 differ and 10 show grouping states
present only on this branch. Posted native input exercised F2 on an expanded
track and then on a folded selection. Both disposable WAVs kept their hashes.

On 100,000 tracks, peak warm paint went from 1.89 to 2.28 ms for nested
grouping and from 2.17 to 2.69 ms for scrollbar interaction. Three native
starts through first paint took 116.55–136.58 ms before and 113.57–210.18 ms
after, above the 50 ms target. Stopped private memory was 17.4 MiB in both
builds, 8.8 and 8.1 MiB above their respective Default UI samples. Stopped and
minimized samples used 0 ms CPU over 60 seconds. The paused samples each used 63 ms.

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

D-200 to D-205 record native tab and drag checks and the OLE headless driver.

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
  a mixed selection to empty.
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
- A column editor, nested splits in tabs, repeat hosted elements
  and empty elements remain open. Locked playlists and native playlist dialogs
  retain the gaps in D-080 to D-088.
