# State

`mdplay-shadowscroll` includes `main` at `019b5db`. Both Rust workspaces pin the
toolkit at `487c9bf8` and use Swash glyph coverage. The component uses direct
`windows-sys` 0.61.2 and presents a software bitmap with GDI.
[CODE.md](CODE.md) maps the code, [DESIGN.md](DESIGN.md) describes the interface,
and [DECISIONS.md](DECISIONS.md) records its decisions.

## Current component

- The C++ shim registers foobar2000's `user_interface_v3`. The Rust static
  library paints the UI, and foobar2000 owns playback, playlists, the library
  and host commands. Win32 messages drive repaint, status, and one-shot deadlines.
- The playlist supports virtual rows, groups and covers, sorting and grouping,
  selection and queue marks, editing, reorder and file drops. The playlist
  menu's own Remove uses danger ink (D-158). Host rows keep their own appearance.
- The playlist scrollbar uses `BarPointer` with f64 offsets and Windows-style
  track paging (D-167). A structural playlist event or changed row count
  cancels a hold. Wheel or keyboard navigation supersedes the pending repeat,
  and an idle pointer is hit-tested again after a row update (D-168 to D-169).
  The component and mockup latches preserve a deferred metadata-only event when
  no structural event is pending.
- Playlist, saved-layout and layout-tab name fields support undo and redo
  (D-157). Accepting an unchanged automatic tab title leaves it automatic,
  clears earlier validation errors and accepts long host-supplied titles
  (D-161, D-164). Layout editing, saved layouts, hosted elements, keyboard tab
  navigation and the command palette remain available.
- The Look form sets schemes, accent, corners, shadows, motion, caption,
  backdrop, toolbar and status text. Shadows reach the colour picker, field
  menus, palette and tips (D-166). The picker skips the shadow work underneath
  its opaque fill at fractional strengths (D-170). Field edit menus and the
  command palette also skip covered work and use the toolkit's full-strength
  shadow to compose the visible strips (D-171). The mockup uses separate
  style presets and the toolkit's default overlay shadow scale.
- Cards retain backdrop coverage through shadowed and partially covered
  corner pixels. The layout-editing banner stays opaque, and a frosted
  art pane inside a tab card keeps the bars key at its lower corners
  (D-159, D-160, D-163).
- The tray can appear always or while hidden. It controls playback and window
  visibility, and restores a hidden window if the icon is lost. A failed add
  starts a 10-second backoff with one immediate retry after a pending Explorer
  restart (D-152, D-155).
- The visualizer supports spectrum, spectrogram, loudness and peaks at display
  frame timing. The optional `mdplay tap` reads before DSP when first in the
  chain (D-141 to D-150).

## Verification

The release build passed formatting and Clippy with warnings denied in both
workspaces, all 1,325 ui-rs tests, all 355 mockup tests, the shim checks, and the
DLL import check. The picker clip test compares the whole form against a single
toolkit draw at 100%, 125% and 150% DPI, including the first frame after resize.
All 273 shots match the pre-fix branch pixel for pixel. Against main's 268 shots,
244 match, 24 have the intended shadow changes, and five are new.

The Shadows branch previously verified all 256 original states at 0% against
a shadow-free reference and at 100% against the original rendering. Pixel
samples for the tip, field edit menu, picker and command palette checked
single scaling at 60%. Regression probes covered track paging, timer
cancellation, playlist changes while held, stationary hover, and the
precedence of deferred structural events over metadata-only events.

## Budgets

Main's ten-run warm backdrop-card sample measured a 2.06 ms median and 3.54 ms
maximum before the keyed blit (D-165). The merged shot runner continues to
time whole-window paint and the 100,000-track paging and drag fixtures.
The stopped frame measured 0.83 ms on both main and the merge. The standard
150% frame measured 1.84 ms on main and 1.83 ms on the merge. On the merge
rerun, warm 100,000-track paging took 0.93 ms median and 1.36 ms maximum at
100%, and 2.03/3.11 ms at 150%. Dragging took 0.92/1.06 ms at 100% and
2.06/2.93 ms at 150%. Each used 20 frames. The default 150% picker now paints
in 7.13 ms median and 7.73 ms maximum, down from 11.76 ms median and close to
main's 6.61 ms median (D-170). The same 8 ms median gate fails on the build
with the optimization reverted. The DLL grew by 1 KiB to 6,181,888 bytes.
Startup, native private memory and idle CPU were not remeasured for D-170.
The new code only runs during an open Look form's existing paints and adds no
retained buffers or timer work.

The pre-merge off-screen 100,000-item comparison for D-169 used 0 ms CPU in each
60-second stopped or minimized sample. Shim initialization was 28.26 ms before
that change and 27.16 ms after. Stopped private memory was 15.89 MiB and
15.28 MiB. The original paging trace first repeated after 204 ms, then at
52–67 ms frame intervals. In that earlier trace the window-creation-to-first-paint
span exceeded 50 ms on both builds during concurrent compilation. The merge
did not repeat native timing or idle measurements because the scrollbar and
timer implementation merged without conflicts. The toolkit and tray review's
measurements remain in D-151 to D-156.

## Open items

- Remove the picker workaround when toolkit `flyout::draw_card` calls
  `shadow_under_frame` before `frame`. The menu card can use the same helper.
  A faster fractional blend within that helper also benefits the palette.
- Latch scrollbar cancellation when capture or focus is lost during a re-entrant host call.
- Record the scrollbar deadline as armed after `SetTimer` succeeds.
- Set the neutral shadow multiplier before the visualizer-only paint returns early.
- Undoing to a host playlist name with surrounding whitespace and pressing Enter
  can queue a trimmed rename.
- A shared rounded-coverage primitive would keep the toolkit painter and local
  card backdrop geometry in sync.
- Use the accent fallback when `CopyIcon` refuses a non-null icon. Select Swash
  before font warm-up if it begins painting glyphs.
- Owner visual approval, manual Windows gestures, real 150% DPI, live Explorer
  restart and the final Wine pass remain pending.
- Column editing, group collapse, external row dragging, nested splits in
  tabs, repeat hosted elements and empty elements remain open. Component-locked
  playlists and native playlist dialogs retain the gaps in D-080 to D-088.
