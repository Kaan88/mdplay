# State

`mdplay-vranges` includes `main` at `a70be45`. The x64 foobar2000 UI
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
  track alone when it is outside the selection. The editor counts distinct
  handles. Escape, outside presses and blur discard the draft. Unlisted
  fields with multiple values go to Properties. The asynchronous updater
  checks local file permissions and reports errors (D-182 to D-189).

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

The re-check fixes pass formatting, release Clippy, 1,365 UI and 361 mockup tests,
shim, package and import checks. The 283 shots include pending-clamp and minimum-
span messages. Each of 14 fixes failed its selected test when reverted at its
own revision; latest-code checks also used conflict-resolved inverses.
Paired 60-second samples under concurrent build load used 14.7/14.7 MiB stopped
and 18.4/18.2 MiB paused before/after. Stopped CPU grew 16/0 ms; paused and
stopped/minimized stayed at zero. Playing used 641/859 ms and playing minimized
297/141 ms. `ui_init` was 118.34/116.32 ms, above target; the span through first
paint was not measured. The preceding round's baseline and this round's loaded
shot runs measured 0.82/0.82 ms stopped, 1.85/1.84 ms at 150%, and 7.54/9.11 ms
for the 150% colour picker. The latter exceeds the 8 ms target. An after-
only 10-second comparison under load measured 7.5 MiB added over Default UI
stopped and 5.8 MiB paused; no new baseline comparison was taken.

At the earlier merge, all 275 shots matched `c5a989f` pixel for pixel, and all 273 shots
shared with the pre-merge branch still match.
Against `885bb13`, 246 match, including both visualizer notes. The 24 existing
differences are overlay shadows. Five new shots cover Shadows at zero and
scrollbar hover and repeat.
The merged main revision previously passed 1,372 UI and 365 mockup tests,
shim and package checks; its 287 shots cover the Properties note and tag editor.

The tag editor was checked against native Preferences, multi-value FLAC and
read-only WAV files. For 20,000 entries F2 took 0.79–1.02 ms and Enter
1.44–1.76 ms. Shim init was 76.25–77.65 ms; stopped private memory was
15.5 MiB, 7.7 MiB above Default UI, with zero CPU in 60-second idle samples.

D-176 to D-178 record the overlay frame benchmarks and shadow-path tests.

Earlier visualizer runs covered gapless playback, seek, restart, tap changes,
pause, tab return and multichannel format changes (D-166/D-170). The 64 MiB
cap and visible pause retention are accepted exceptions to the memory budget.

D-168 records the startup split and full-span overruns in earlier runs.
D-174's 100,000-item off-screen test measured 28.02 ms shim init and zero CPU
growth over 60 s stopped and minimized. Its posted minimize and hide messages
cleared the held scrollbar repeat. D-151 to D-156 record toolkit and tray checks.

Phase 7 direct Default UI layout import was dropped (D-230).

## Open items

- f32 rounding can hide the clamp warning for `24000.0001`.
- Heavily escaped scripts can make a Look exceed the 4096-byte read limit and
  lose its visualizer ranges on reload.
- Reject remapped field names such as %track number% in single_field.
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
