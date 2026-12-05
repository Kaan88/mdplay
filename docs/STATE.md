# State

`mdplay-columns` includes `main` at `84e67b1`. The x64 foobar2000 UI
paints a software bitmap in Rust and presents it through GDI. The C++ shim
delegates playback, DSP, playlists, library, title formatting, shortcuts and
hosted Default UI elements to foobar2000. Both Rust workspaces pin the toolkit
at `487c9bf8` and use Swash. The native UI uses `windows-sys` 0.61.2.
See [CODE.md](CODE.md), [DESIGN.md](DESIGN.md) and [DECISIONS.md](DECISIONS.md).

## Interface

- Playlist header dividers resize columns and title drags reorder them.
  Widths and order persist by column ID. Sorting remains a click gesture
  (D-180, D-181).
- F2 edits the focused cell's raw tag on the selected tracks, or the focused
  track alone when it is outside the selection. The editor shows the batch
  size. Escape, outside presses and blur discard the draft. Open and Enter
  use cached file attributes. Enter reads foobar2000's multi-value setting
  and submits through its asynchronous updater (D-182 to D-187).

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

Both Rust workspaces passed fmt, release Clippy with warnings denied, and
release tests (1,371 UI and 365 mockup). Shim tests, package build and DLL
import checks passed. In isolated copies, all 18 new Rust tests, four shot
omission checks and ten C++ rule mutations failed as expected. The 286 shots
include three editor states in Light at 150% and the 500-track count in Track
no. The existing mixed shot shows the count. The other 281 shots match.

The hidden testbed wrote one literal Title value, “Allegro; Adagio”, to its
WAV. A WAV made read-only after F2 stayed byte-identical. In three trials
with 20,000 selected entries referencing four WAVs, F2 took 1,792.40–2,650.87 ms
before review and 4.03–4.31 ms after. Enter took 1,636.53–2,287.32 ms before
and 13.00–14.37 ms after, including enqueueing the update.

The paired 20,000-item testbed measured shim init at 18.85–22.59 ms before
and 18.02–32.65 ms after. Stopped private memory was 15.6 MiB on both builds,
or 5.3 and 5.5 MiB above Default UI. Stopped CPU went from 0 to 16 ms over
60 s. A separate final 60 s sample on the four-WAV fixture saw 0 ms CPU.
The 100,000-item, 150% warm-paint peak was 3.00 ms before and 2.74 ms after.
The new shots painted in 1.14–2.09 ms. Shim init excludes first paint and
shot timing excludes the GDI blit.

D-176 to D-178 record the overlay frame benchmarks and shadow-path tests.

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

D-168 records the startup split and full-span overruns in earlier runs.
D-174's 100,000-item off-screen test measured 28.02 ms shim init and zero CPU
growth over 60 s stopped and minimized. Its posted minimize and hide messages
cleared the held scrollbar repeat. D-151 to D-156 record toolkit and tray checks.

## Open items

- Reject remapped field names such as %track number% in single_field.
- Deduplicate track handles before the metadata updater.
- Release captured field handles on quit.
- Allow explicitly clearing a mixed selection to empty.
- Use the same drop index when more than 16 text columns are configured.
- Preserve stored columns when a rewrite crosses 64 KiB.
- End a tag draft when its row leaves the view.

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
- A column editor, group collapse, external row dragging, nested splits in
  tabs, repeat hosted elements and empty elements remain open. Locked playlists
  and native playlist dialogs retain the gaps in D-080 to D-088.
