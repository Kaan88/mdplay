# State

mdplay 1.0.0 was released on 2026-12-07. `main` adds a newer toolkit pin, JPEG decoder and Windows
bindings, which are not released yet. Branch `vis-smooth` adds D-261 to D-268: even spectrogram
scrolling, partial repaints and sends, the visualizer's stream kept over a minimize, taskbar preview
buttons, the backdrop through hosted elements, and popups over them without flicker or a blank band.
It is a pull request, and the owner's copy runs it.

The x64 UI uses Rust, Swash and GDI. The C++ shim delegates playback, DSP, playlists, library, title
formatting, shortcuts and hosted Default UI elements to foobar2000. Both Rust workspaces pin
`0c39faaa`. See [CODE.md](CODE.md), [DESIGN.md](DESIGN.md) and [DECISIONS.md](DECISIONS.md).

## Interface

- Look has six category pages with a headed scroll below 700 logical px. Its Theme page applies
  built-in and profile presets. Reset and the dialog's single-step Undo preserve the pane layout. A
  later edit or successful Save as… disarms Undo. An omitted behaviour key retains its value. Save
  as… writes a complete look. The preset row reports a missing source as Custom and marks changes to
  known appearance keys (D-251 to D-255).
- Header dividers resize columns and title drags reorder them by stable ID (D-180/D-181). F2 reveals
  the focused display row before editing its raw tag. Folded tracks have no display row. Escape,
  outside presses, blur and a row leaving the view discard the draft (D-246, D-249). Unlisted
  multi-value fields require Properties. The asynchronous updater checks permissions and reports
  failures (D-182 to D-189).
- Grouping supports two levels, custom title-format keys and labels, and folds at either level.
  Rebuilds preserve the viewport and update drop markers. Folded headers use cached selection and
  count as visible for playback follow (D-190 to D-199, D-247, D-248).
- Slow covers yield after three seconds and can still arrive. Network transports cache no art.
  Hosted extractors can serve remote private paths, with two workers shared across sources. Startup
  requests wait for core initialization. Failed covers wait for a view change (D-021.3, D-021.6).
  Playlists support virtual rows, groups, art, sorting, editing, selection, queue marks, tabs and a
  manager. The playlist's own Remove uses danger ink (D-158). Layout editing supports splits, named
  tabs, saved layouts, hidden panes, hosted elements and locked dividers. Playlist, saved-layout and
  tab names have undo and redo (D-157). Accepting an unchanged automatic tab title leaves it
  automatic, clears errors and accepts long host titles (D-161/D-164).
- Outgoing rows use foobar2000's OLE data object. A held Shift-drag can Move captured rows from a
  valid source. Deactivation and selection changes leave the outgoing drag running. Structural
  origin edits cancel it, and a close waits for cleanup (D-200/D-201, D-203 to D-205). Tab reorder
  uses the release point and honours the lock. Middle click closes a tab and double click on the
  empty strip creates a playlist (D-202).
- Hosted Default UI panes use mdplay's page colour and edge. The SDK routes report the Look's
  colours and DPI-scaled fonts. Components paint their own windows (D-210 to D-214). Startup
  preserves the early maximize state. If a hosted callback requests shutdown during an app borrow,
  teardown waits for its release. Deferred child creation applies queued DPI and theme changes
  first. Shutdown from the early paint cancels the window return. Failed theme and edit-mode
  publications can retry (D-215 to D-219). Modal forms hide the children and restore backdrop
  through their panes (D-212). The whole-window backdrop shows through the waveform minibar, and any
  element whose "Show backdrop" is chosen (D-265, D-268). An open popup cuts only its card out of
  an element, its shadow lies over it in a small layered window, and only what a popup uncovers is
  redrawn (D-266, D-267).
- A paint sends the tiles that changed, and a motion repaints its own part of the window (D-263).
  Previous, Play/Pause and Next are under the taskbar preview (D-264).
- The playlist scrollbar uses the toolkit's `BarPointer`. Paging repeats at 200 ms and then 50 ms.
  Lost presses, structural changes, wheel and keyboard navigation cancel it. Row updates recheck
  idle hover and metadata-only events preserve valid holds (D-172 to D-174).
- Soft menus open linearly in 250.5 ms and close linearly in 150 ms. Fluent and Snappy retain their
  original curves. Every speed uses the frost key and releases toolbar Preferences after dismissal
  or on hide (D-031.2).
- The Look form's Shadows setting reaches the colour picker, field edit menus, command palette and
  tips. The picker skips shadow work under its fill. Field menus and the palette draw the legacy
  shadow only on the visible strips and blend toward it at the requested scale (D-171, D-175,
  D-176). The mockup uses its own presets and the toolkit's default overlay shadow scale.
- Cards retain the backdrop through shadowed and antialiased corners. The layout-editing banner
  stays opaque, and art below a tab strip keeps the bars key at its lower corners (D-159, D-160,
  D-163).
- The toolkit owns the tray. If its icon disappears, mdplay restores the hidden window. A failed add
  starts a 10-second backoff with one immediate retry after a pending Explorer restart (D-152,
  D-155).

## Visualizer

- The Look form accepts exact frequency, bars and spectrogram range endpoints. It saves valid
  ordered pairs, clamps finite values to the existing limits and explains invalid entries. The pane
  menu's presets remain available (D-220). Paired drafts revalidate together; frequency changes
  discard old history, idle pictures recolour, and unavailable frequencies show a note
  (D-221–D-224). One-percent frequency spans are accepted, dense-bar damage follows painted pixels,
  and FFT changes preserve columns on an unchanged frequency grid. Spectrogram hover uses the
  painted device-pixel column and row, including the newest column at fractional DPI; unpainted rows
  have no readout.
- Spectrum draws bars or a spectrogram with loudness or peaks. The optional first-in-chain tap
  distinguishes same-file gapless repeats, retires stale runs after seeks and track changes, and
  follows the clock through restart or device reopen. ReplayGain follows the decoder, channel masks
  set BS.1770 weights, resize discards old-height columns, and pacing follows the window's monitor
  (D-141 to D-150, D-166, D-169).
- Unavailable tap PCM falls back to the core stream. Both sources share one analysis epoch and
  playhead snapshot. Contiguous queued tap PCM stays live while it waits for the playhead. Batched
  DSP output no longer retires the tap (D-250). Capture sizes the queue to the device buffer and
  format with a 64 MiB PCM cap. Pause retains tap PCM, hiding frees it and keeps the core backlog,
  and stop frees both (D-167, D-169, D-170). A minimized window keeps the core stream unread and
  does not capture the tap (D-261). The spectrogram moves by time, between columns (D-262). D-235 to
  D-245 cover seek flushes, queued tap identities, source changes and tray timers.

## Verification and budgets

On `vis-smooth`, 1,623 UI tests, the shim suites, 334 shots, fmt and release Clippy pass locally. CI
runs on its pull request. CI is green on `main`: 1,555 UI tests, 395 mockup tests, the shim suites, 329
shots, the album art testbed, fmt and release Clippy. The toolkit and bindings moves after 1.0.0
have not been measured against the budgets or looked at in foobar2000 by a person. The portable
fixture covers remote private sources, overlapping filesystem claims, pre-init requests, slow
covers, blocked workers, live playback, lost replies and shutdown.

Idle CPU, memory, first-frame samples and earlier fade, Preferences, tap and startup comparisons are
in [CODE.md](CODE.md). D-166 and D-170 document the visualizer memory exceptions. The seek ordering
observation in D-245 is specific to its probe. Phase 7 direct Default UI layout import was dropped
(D-230).

## Wine

1.0.0 passed the runtime checks on Wine 10 with Openbox at 96 DPI. At 150% scaling, resizing or
maximizing clips the window, as it does Default UI; the owner accepted that as Wine's limit (D-258,
D-259). Not checked there: scaling changes while running, fonts for other scripts, the tray icon,
WebView2, dragging between programs, memory and idle CPU.

## Open items

- The layout menu opened on a tab that is not in front can grey or offer "Show backdrop" wrongly when
  the tab shares its pane with the album art or the playlist (`hosted_veil`, D-268).
- `vis-smooth`: look at "Show backdrop" on real panels and at 150% DPI, run it under Wine, and
  measure its startup and memory before release.
- Rarer remote schemes (`webdav://`, an archive inside a URL) can still reach an art source that
  claims them by file extension. The usual web schemes are blocked (D-021.6).
- f32 rounding can hide the clamp warning for `24000.0001`. A preset over 4 KiB cannot be saved.
- Grouping still has edge cases around worker failure notification and the 8 KiB view read limit.
  Startup registers playlist listeners before its first snapshot.
- For F2, reject remapped field names, release captures on quit, allow clearing a mixed selection to
  empty. Preserve stored columns at the 64 KiB boundary and keep header drop indices consistent with
  more than 16 text columns configured.
- Have toolkit `flyout::draw_card` call `shadow_under_frame` before `frame` so the picker can return
  to one form draw. Use the same helper for stock menu cards and make the fractional blend fast for
  all covered shadows, including the palette (D-175/D-176).
- Monitor first grouping stalls, minimized first-frame spans and font warm-up overlap. Check the
  early-paint hook and element message pumping on additional hosts.
- Move the ReplayGain settings read off the playback thread when the SDK provides a supported route.
- Handle a seek during a chain-edit flush. Burst confirmation now rejects a flush already published
  when the latest seek was notified; if the matching flush arrived before that notification, capture
  can stay on the core stream until a later flush or track change.
- Handle a spill-cap hit during format growth. Bound the native-icon failure and fallback to 1 s.
- Latch other held presses when capture is lost during a re-entrant host call.
- Share card corner coverage with the toolkit.
- Verify with a tempo or skip-silence DSP, physical monitor moves, real 150% DPI, manual Windows
  gestures and live Explorer restart. Visualizer review item 11 and owner visual approval remain
  open.
- Check the returned effect for mdplay's object in Default UI and for Explorer on Shift-move. Also
  check actual OLE cursor feedback, handback and Escape.
- Review edge cases: duplicates or stale indices when a foreign view targets the origin, Escape or
  close during a target's `Drop` reporting Cancelled, a marker left when `dt_drop` finds the app
  borrowed, and rebuilding the data object when the pointer repeatedly crosses the window edge.
- A column editor, nested splits in tabs, repeat hosted elements and empty elements remain open.
  Locked playlists and native playlist dialogs retain the gaps in D-080 to D-088.
