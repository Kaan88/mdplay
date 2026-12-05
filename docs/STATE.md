# State

`main` is `f904c6a`; `mdplay-small` builds on it. The code map is [CODE.md](CODE.md),
the interface is described in [DESIGN.md](DESIGN.md), and choices are in [DECISIONS.md](DECISIONS.md).

## Current component

- mdplay is a foobar2000 UI component: the C++ shim and Rust static library use a C ABI;
  playback, playlists, library and host commands remain foobar2000's.
- Both Rust workspaces pin the shared toolkit at `487c9bf8`. The component uses direct
  `windows-sys` 0.61.2, GDI presentation and Swash glyphs (D-151 to D-154).
- The window supports layout editing, saved layouts, hosted elements, playlist tabs and
  manager, playlist editing, album art, the Look dialog, tray, and the visualizer. Its
  event-driven painting and animation clock avoid a continuous idle repaint.
- Playlist, saved-layout and layout-tab name fields support undo and redo without recording
  their initial names (D-157). The playlist menu's own Remove uses danger ink, while host rows
  keep their appearance (D-158). Rounded cards retain the backdrop through shadowed and
  antialiased corner pixels (D-159). Frosted art inside a tab card keeps the bars key at
  its lower corners (D-163). Accepting an unchanged automatic title clears prior errors and
  accepts host titles beyond the override limit (D-164).

## Verification and budgets

The Windows release suite passed 1,315 tests, and the shot runner rendered 268 states.
Both workspaces passed fmt and release Clippy with warnings denied; the mockup passed 351
tests. The component built with MSBuild. The new regressions failed at their expected assertions
before the fixes. No testbed was started.

Warm `backdrop-cards-bars` paint over ten independent runner executions: main median 1.855 ms,
maximum 2.69 ms; current branch median 2.06 ms, maximum 3.54 ms (D-165). The runner times paint,
not the later keyed blit. Startup, private memory and idle CPU were not remeasured; owner visual
approval remains pending.

The earlier pin review and tray measurements are in D-151 to D-156. Its DLL was 6,158,336
bytes; stopped and minimized idle samples showed no repeatable increase over its baseline.
The pin and its focused Look field shots still need owner visual approval. Wine is deferred
until the final release pass (D-019).

## Open items

- `ui-rs/src/ui/pltabs.rs:849`: undoing to a host playlist name with surrounding whitespace and pressing Enter can queue a trimmed rename.
- The card backdrop uses local rounded-coverage geometry matching the pinned painter; a shared
  primitive carrying coverage into backdrop composition would avoid keeping those in sync.
- Check real 150% DPI, manual Windows gestures and the final Wine pass. The owner approves the
  interface by looking at the shots.
- The column editor, adjustable column widths and order, group collapse and external row dragging
  remain open. Repeated hosted elements and their saved settings and empty elements need further
  layout work. Component-locked playlists and foobar2000's save, load and clipboard dialogs retain
  their live-test gaps (D-080 to D-088).
- `ui-rs/src/win/notify_icon.rs`: use the accent fallback if `CopyIcon` rejects a non-null icon.
  Select the toolkit-wide Swash default before warm-up if `warm.rs` begins drawing glyphs.
