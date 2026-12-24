# Design: how each part is built

Reference. One section per part. When a part changes, **correct its section in place**; do not add a
dated note under it. What is being worked on is in `docs/STATE.md`, and why things were decided is in
`docs/DECISIONS.md` (named here as D-0xx).

## The whole, in one screen

foobar2000 loads `foo_ui_mdplay.dll`. Its C++ shim registers the `user_interface` service. On
`init` the shim calls `mdp_ui_init`, and Rust creates one Win32 window on foobar2000's main thread.
Everything the window shows is read from foobar2000 through `mdp_host_*` calls and re-read when
foobar2000's callbacks arrive as `mdp_ui_event`. What the user does (a click, a key) becomes an
`Action`; the actions are run after the app state is released, and the app re-reads.

```
foobar2000 ──user_interface──▶ ui.cpp ──mdp_ui_*──▶ lib.rs ─▶ win.rs (window, messages)
     ▲  ▲                                                        │
     │  └─play_callback / playlist_callback ─▶ host.cpp ─mdp_ui_event─▶ ui.rs (state, layout, paint, input)
     └──────────── mdp_host_* ◀── host.rs (safe wrappers) ◀───────────┘
```

| File | What it holds |
|---|---|
| `component/src/ui.cpp` | the `user_interface_v3` service (D-057) |
| `component/src/host.cpp` | SDK wrappers behind the C ABI, the callbacks, the album groups |
| `component/src/mdplay_abi.h` | the C ABI, both directions |
| `component/src/pure.h` | the shim's SDK-free arithmetic: UTF-8 cut, row packing, key hash, group starts, the group state machine |
| `component/src/pure_test.cpp` | the test program for `pure.h`; not part of the DLL (`scripts/test-shim.ps1`) |
| `component/src/timing.h` | `mdplay_timing`, the shim's timing sink (`MDPLAY_LOG_TIMING`); not part of the ABI |
| `component/src/main.cpp` | the component's version block and file-name check |
| `ui-rs/src/lib.rs` | the exported `mdp_ui_*` functions, `guard` |
| `ui-rs/src/win.rs` | the window, its procedure, placement, the timer, the blit |
| `ui-rs/src/ui.rs` | `App`: state, toolbar geometry, painting, input; no Win32 calls |
| `ui-rs/src/layout.rs` | the layout tree: splits, tab stacks, slots, the solver and the text format; no Win32 |
| `ui-rs/src/layout/tests.rs` | tests of the tree, the solver and the format |
| `ui-rs/src/playlist.rs` | the playlist element: virtualised rows, columns, group headers, selection and marks, scroll; no Win32 |
| `ui-rs/src/playlist/columns.rs` | the shipped column model, the group script, and the pure column geometry |
| `ui-rs/src/playlist/rows.rs` | `RowMap`: which row is a header and which an item, pure |
| `ui-rs/src/playlist/tests.rs` | tests of the element's rows, columns, groups, geometry, selection and drawing |
| `ui-rs/src/ui/tests.rs` | the unit tests, over the fake host |
| `ui-rs/src/ui/shots.rs` | the shot runner: every named state to PNG, no window |
| `ui-rs/src/host.rs` | safe wrappers of the shim's functions; a fake of the host under test |
| `ui-rs/src/theme.rs` | the colours, as constants and as an mdshared `Palette` |

## The shim

`ui.cpp` is a `user_interface_v3` with a fixed GUID; its `get_config_manager` answers foobar2000's UI configuration from `dui.cpp` (D-057). `init` calls `mdp_ui_init` and throws if the
window could not be made; `shutdown` calls `mdp_ui_shutdown` and then `mdp_host_shutdown` (releases
the cached compiled title-format scripts). `activate`, `hide`, `is_visible`, the status bar override
and `show_now_playing` forward to Rust. `hide` hides the window to the notification area icon
(D-110). `mdp_host_main_icon` returns an owned Win32 icon handle to the tray maker.
See [The notification area icon](#the-notification-area-icon). `query_capability` answers
no to each query.

`host.cpp` holds the wrappers. Every `mdp_host_*` runs under `MDP_TRY`/`MDP_CATCH`: a C++ exception
is reported with `console::complain` and the function returns a safe default (D-007). Compiled
title-format scripts for the window title, columns and group key share a file-scope map:
looked up by `string_view` (no allocation for a hit), a script that does
not compile kept as a null entry (one compile, not one per row per frame), bounded at 256 entries
with a wholesale clear as the last resort. The status bar keeps one draft and one fallback
separately, so editing cannot evict column scripts. All are cleared at shutdown. The shim registers
callbacks, both forwarding to `mdp_ui_event`: a `play_callback_static` (new track, stop, pause,
seek, time, volume, dynamic info, edited) and three playlist listeners for order, active playlist
content and selection, and the playlist list. mdplay registers the listeners before reading the
initial snapshot. They observe same-count replacements and metadata edits through startup.
Construction unwinds all three on failure. If the listeners are absent at `initquit::on_init`,
the shim retries, invalidates groups and reconciles the strip before the rows. It releases the
listeners at quit. Nothing subscribes to `on_items_modified_fromplayback`, which would fire on
every playback tick. Every playlist content callback marks the album groups stale before raising
`MDP_EV_PLAYLIST`. A metadata edit uses info-only invalidation.
`mdp_host_shutdown` marks the groups stale too, which aborts a running build and makes its late
completion find a newer generation.

The arithmetic of the shim (the UTF-8 cut, row packing, the FNV-1a key hash, the group starts and
the group state machine) is in `pure.h`, which includes no SDK header; `host.cpp` reaches that
arithmetic only through it, so `pure_test.cpp` tests the code the DLL ships. `ui.cpp` times
`mdp_ui_init` with `QueryPerformanceCounter` and, only with `MDPLAY_LOG_TIMING` set, reports it
through `mdplay_timing` (`timing.h`) as `mdplay timing: ui_init X ms`, to the console and, with
`MDPLAY_LOG_FILE` set, appended to that file; a failure on the way is ignored.

## The C ABI

`component/src/mdplay_abi.h` is the contract: a comment on each direction, and a trailing comment on
most declarations. In short, Rust exports `mdp_ui_init(hook, flags) -> HWND`, `mdp_ui_shutdown`, `mdp_ui_activate`, `mdp_ui_hide`,
`mdp_ui_is_visible`, `mdp_ui_override_status(text|NULL)`, `mdp_ui_show_now_playing` (the playing
playlist made active, its row shown, D-050) and `mdp_ui_event(kind, value)`. The shim exports `mdp_host_pb_command`, `pb_state`
(bit 0 playing, bit 1 paused, bit 2 seekable), `pb_position`, `pb_length`, `pb_seek`,
`volume_get/set` (dB, -100 to 0), `order_count/name/get/set`, `format_playing(script, buf, cap)`
(-1 when nothing plays), `cmd` (preferences, exit, switch to Default UI), `key(vk)` (foobar2000's
keyboard shortcuts through `keyboard_shortcut_manager::on_keydown_auto`), `cfg_get/cfg_set` (the
saved placement), `cfg_cursor_follows` (foobar2000's own "cursor follows playback", D-050),
`layout_get/layout_set` (the saved layout tree, its own `cfg_string`, D-015),
`view_get/view_set` (the playlist view's grouping, its own `cfg_string`, D-059),
`pl_sort(script, descending)` (1 sorted, 0 nothing to sort, -1 locked, -2 failed, D-058),
`log` (the console) and `shutdown`, plus the active playlist's `pl_count`, `pl_focus`,
`pl_playing`, `pl_format_row`, `pl_groups`, `pl_group_text`, `pl_selection(first, buf, cap)` (one
byte per item, for the window the view shows) and the actions `pl_select(item)` and `pl_play(item)`, the
right-click menu's `pl_context_select`, `ctx_build`, `ctx_row`, `ctx_run` and `ctx_close`, and the
main menu's `mm_count`, `mm_title` and `mm_build` (which keep their menu in the same slot).
Strings are UTF-8. Buffer functions return the number of bytes written without the NUL, or -1;
three answer otherwise:

- `pl_selection` fills no string: it returns the active playlist's item count, or -1 when it could
  not read, which is why `host::pl_selection` answers `Option` and a failed read is not an empty
  playlist.
- `pl_format_row(index, scripts, count, buf, cap)` formats `count` scripts (1 to
  `MDP_ROW_SCRIPTS_MAX` = 16) against one item through the playlist's own formatter and writes the
  texts in order, each followed by a NUL, each cut on a UTF-8 boundary to `MDP_CELL_MAX - 1` = 1023
  bytes and to what leaves room for the NULs after it. It returns the bytes written with every NUL
  included, or -1. `host::split_cells` parses the reply and refuses anything that is not exactly
  `count` pieces ending in a NUL, with no path that can panic.
- `pl_groups(script, starts, blank, cap)` returns the number of album groups and writes the first
  `cap` start items and, when `blank` is not NULL, one byte per group, 1 where its key formatted
  empty (D-060) (a NULL `starts` or `cap` <= 0 asks the count only); 0 for an empty or absent
  playlist, -1 for no groups (no script, one that does not compile, a failed build), and -2 while a
  build runs on the worker, after which `MDP_EV_GROUPS` (10) says to ask again. `host::pl_groups`
  answers `Groups::Ready(starts, blank)`, `Pending` or `Off`, and `Off` unless its second call (the fill)
  answers the count its first one did.

`pl_group_text(index, script, buf, cap)` formats the group script for one item exactly as the key
is formatted (static info, no playlist or playback fields), so a header reads as its key. Events
from the shim are `MDP_EV_NEW_TRACK` (1), `MDP_EV_STOP` (2), `MDP_EV_PAUSE` (3), `MDP_EV_SEEK` (4),
`MDP_EV_TIME` (5), `MDP_EV_VOLUME` (6), `MDP_EV_ORDER` (7), `MDP_EV_PLAYLIST` (8), `MDP_EV_SELECTION`
(9), `MDP_EV_GROUPS` (10), `MDP_EV_ART` (11), `MDP_EV_PLAYLISTS` (12), `MDP_EV_DUI_ACTIVATE` (13),
`MDP_EV_TRACK_INFO` (14, the playing item's own info or stream title), `MDP_EV_STATUS_TOTAL` (15),
`MDP_EV_STATUS_FLAGS` (16), `MDP_EV_QUEUE` (17), `MDP_EV_DRAG_ORIGIN` (18), `MDP_EV_LYRICS` (19)
and `MDP_EV_READY` (20).
`MDP_EV_GROUPS` is raised from an `fb2k::inMainThread` callback, never inside another `mdp_host_*`
call. `playlist/tests.rs` reads `mdplay_abi.h` with `include_str!` and fails if its event numbers
and its two limits differ from `host.rs`'s constants.
The main thread owns the UI and SDK snapshots. Workers handle art decoding and the jobs
and HTTP calls described under Lyrics.

When the ABI changes, change the header, the C++ side, `host.rs` and the fake in `host.rs`
together; the fake is why a missed function fails to compile under test.

## The window

`win::create` registers the class `mdplay_main_window` and creates a `WS_OVERLAPPEDWINDOW` (1100x700
logical px, at the system DPI) with a native caption in Windows 11 dark mode
(`DWMWA_USE_IMMERSIVE_DARK_MODE`, caption and text colours set to the toolbar's). By default
mdplay draws the title bar itself ("The title bar" below); Windows' own, coloured, is the look's
other choice. The window procedure calls foobar2000's `HookProc` first for every
message (global shortcuts, taskbar, session end), then its own handler (D-006).

State lives in thread-locals (`APP`, `HOOK`, the window handle); `with_app` runs a closure unless
the app is already borrowed, which is how a re-entrant call from the host is survived. Input only
queues `Action`s; `run_actions` runs them after the borrow is released, because a host call (Exit)
can call `shutdown` synchronously. Every `extern "C"` entry and the window procedure are wrapped in
`catch_unwind` (D-007). Closing the window runs foobar2000's Exit command. A shutdown requested
while the app is borrowed is completed at an entry-point boundary once the borrow is free.
Rust detaches the app before destroying its children and window, then calls the shim's shutdown
(D-218). Completed teardown stays latched until the next initialization. If the host's hook
shuts down inside `CreateWindowExW`, initialization destroys the returned HWND before storing it
or constructing the app.

DPI: the scale is `GetDpiForWindow`; the bitmap is the client size in pixels and layout is in
logical px (pixels divided by the scale). `WM_DPICHANGED` applies the suggested rectangle;
`WM_GETMINMAXINFO` enforces a minimum size (660x260 logical). Per-monitor awareness comes from
foobar2000.exe's manifest. Only 100% has been seen on a real display.

**The playback timer** (D-011): there is none while stopped, paused or minimized. `sync_timer` (called from
`sync_window`, which every path ends in) starts a 200 ms timer only when a track plays, is not
paused, and the window is visible and not minimized; it stops it otherwise. The tick re-reads the
position; between reads the bar runs on by itself (D-043, "Motion" below). The window's other
timers are one-shots for submenu dwell, the next frame, a tooltip's wait (D-064) and a held
scrollbar track's next page (D-172). Each is armed while its deadline is pending.

**Test mode:** `MDPLAY_TEST_OFFSCREEN=1` creates the window at -32000,-32000 with
`SW_SHOWNOACTIVATE`, never calls `SetForegroundWindow`, and neither reads nor writes the saved
placement (D-010). The layout is the exception: it is read and written in test mode too, because it
holds no screen position and the restart check needs it (D-015).


## The title bar

D-033, roadmap L6; `ui/caption.rs` (the row, its hit test and its buttons), `win.rs` (the frame).

- **Geometry:** `CAPTION_H` 32 px at the top of the client area; `layout_with` takes it, so the
  toolbar, the menu bar's row, the panes and every hit test move down under it. Buttons are 46 px
  from the right (`cap_buttons`), the mark 16 px at x 12, the menu bar's titles from x 38
  (`TITLES_X`) when the bar is on its own row (`titles_in_caption`; the bar then takes no row of
  its own). Under Windows' title bar the row has no height and `cap_buttons` are empty.
- **Painting:** `paint_caption` after the bars' fill: mark, title (muted 12 px, centred in what
  is left between the titles and the buttons), buttons lit by the animator's `("cap", n)` fades
  (`cap_hover`, close red). Glyphs are 10 px with 1 px strokes; restore is two windows.
- **Hit testing** (`App::nc_hit`, device pixels): `Client` outside the row, over an open popup
  (the right-click cascade, the edit menu, the menu), over minimize, close or a title; `MaxButton`
  over maximize; `Caption` otherwise. `win.rs` asks it only after Windows' own answer is
  `HTCLIENT` and the restored window's top band (`top_edge`, the frame's depth at the window's DPI)
  is passed. `WM_CONTEXTMENU` over the caption is left to Windows: the system menu.
- **The frame** (`win.rs`): `WM_NCCALCSIZE` keeps Windows' sides and foot and restores the top
  (`client_top`); maximized adds `SM_CYSIZEFRAME + SM_CXPADDEDBORDER` and leaves 2 px on an
  edge with an auto-hide taskbar (`autohide_inset`, `SHAppBarMessage`). `WM_NCMOUSEMOVE` over
  the caption or the maximize button feeds `mouse_move` (with `TME_NONCLIENT` leave tracking) and
  then Windows' own handling, which opens the snap layouts; over any other code the hover goes
  out (`nc_move_feeds`). Either leave asks where the pointer is (`after_leave`): still on the
  window's client or row, it is a move there (`leave_stays`). `WM_NCLBUTTONDOWN`/`UP` on
  `HTMAXBUTTON` capture and press mdplay's button. Each button posts its `WM_SYSCOMMAND`
  (`button_command`). `WM_GETMINMAXINFO` counts no caption (`min_track`). `WM_SIZE` tells the
  app whether it is maximized. Startup applies an early `WM_SIZE` to the caption before publishing
  the app (D-215). `Action::Frame` (the look changed hands) sets `CUSTOM_FRAME` and
  sends `SWP_FRAMECHANGED`. While the Look dialog is open the row is the client's (modal).
- **Not verified:** the snap layouts flyout needs a real pointer over the button; dragging,
  double clicks and Aero snap by hand; a real 150% monitor; Wine.

## Painting

`App::paint` composes the whole frame, top to bottom, with mdshared's `Painter` into an mdshared
`Bitmap` (BGRA, premultiplied alpha handled by the painter). `WM_PAINT` draws what waits
(`wants_paint`), asks what of the frame differs from what the window has (`changed_px`, `ui/sent.rs`:
a sum per tile of 128x32 px), marks that, and sends those rectangles alone with
`SetDIBitsToDevice` (`paint_parts`, `blit`). When Windows uncovered something too (`uncovered`), all
of the update rectangle is sent (D-263). `WM_ERASEBKGND` is swallowed. `sync_window` marks one pixel
(`ASK`) when a paint is wanted; what else is to be sent is known only once the frame is drawn.
The painter's font family list is fixed in the shared crate ("Segoe UI Variable Text, Segoe UI,
Inter, ..."), so Segoe UI wins over Inter;
changing that is a change in the shared repo. The component and mockup use Swash for glyph
coverage by opting out of the toolkit's DirectWrite rasteriser on their painters (D-151).
Font enumeration still uses fontique's Windows backend, and GDI presents the software bitmap.
The first text in a process costs 18–21 ms, nearly all DirectWrite building its system font
collection, which the process shares (fontique's own context stays per thread): `warm.rs` makes
that first lookup on a short-lived worker started first in `win::create`, a throwaway `Gfx`
measuring a few samples with Swash explicitly selected. It can overlap window creation.
`win::destroy` joins it (D-046, D-237).
Whether Wine shares the collection the same way is for Phase 8 (D-019).

Window creation reads the saved Look once for the frame and the app. Once the shim has
installed the parent HWND for hosted elements, `mdp_ui_ready` calls `UpdateWindow` for a
visible, restored or maximized window. This services the pending update region through the
normal hook, software paint, frosted regions and GDI blits. Hidden and minimized windows
paint when shown. File-drop registration follows on the same thread before the shim returns
the window to foobar2000 (D-226). If the first paint hook shuts down the UI, readiness reports
cancellation to the shim and skips drop registration. A message posted from `initquit::on_init` enables hosted
element creation. A refused post opens the gate and requests a client paint. A readiness
message received during an app borrow also requests a later paint. Before painting or creating
children, mdplay delivers pending DPI and theme changes. Earlier paints draw the parent bitmap.
A rejected saved configuration falls
back to the default. A failed slot shows a notice. Removing and re-adding the slot or importing
its configuration permits another attempt.
Exposures reuse the retained bitmap until a full frame or a spectrum or seek band changes. Catalog discovery redraws captions in tabbed
or editing layouts and redraws failure notices. Plain successful child panes remain blank underneath.
The core clears its status override at startup. An unchanged override reuses the painted status.

Colours and shapes are read from a `Skin` (`theme.rs`), copied once per paint: the palette with
the accent applied, the playing row's fill, the corners, the shadow strength, the playlist's row
and scrollbar styles, the depth, whether menus are joined, and the menus' own look. The next
section says where it comes from.

## The look

D-024, D-025. `look.rs` holds the look as saved: the shared toolkit's `appearance::Appearance`
(scheme, accent source, corners, shadow, menu rows, joined menus, motion, submenu delay) and
mdplay's own three choices (the playing row's style, the scrollbars, the depth), plus the colour
a Custom accent uses while another is chosen. Its `Default` is the owner's pick from the HTML
prototype.

- **Saved** as one text in its own `cfg_string` (`mdp_host_look_get` / `mdp_host_look_set`, like
  the layout's): a header line `mdplay-look 1`, then `key value` lines (the toolkit's
  `appearance::to_text` / `parse`). Read at startup, up to 64 KiB with a 4 KiB first read; a key it
  does not know is kept and written back, a value out of reason keeps the default, and no input
  can panic it. Written on every change in the dialog, nothing else.
- **Schemes:** Dark is mdplay's own palette (`theme::palette()`); Light, Warm and Cool are the
  prototype's tokens (`LIGHT_PALETTE`, `WARM_PALETTE`, `COOL_PALETTE`, with a darker teal as their
  own accent). The title bar follows the scheme through DWM (`Action::Caption`: dark mode, caption
  and text colour), set when the window is made and when the scheme changes.
- **Accent:** Teal (the scheme's own), System (the desktop's accent, read from the registry at start
  and on `WM_SETTINGCHANGE`), Album art, or Custom (`#rrggbb`). A source with no colour now gives
  the scheme's own, so the default with no cover draws mdplay's dark and teal pixel for pixel, its
  playing row included; any other accent tints the playing row at 14% over the page. Album art is
  the playing album's cover in the playlist's art column: its colours are read once per cover
  (`cover::colors`, made readable on the page), and the playing album's thumbnail is asked for
  before the rows on screen, within the eight per load. It is kept while stopped. Covers exist only
  in the grouped view, so a flat playlist keeps the last accent, or the scheme's own.
- **Cards** (D-032): `theme::Depth::Cards` fills the window with the bars' tone, sets the panes
  in by `CARD_GAP` (6) from the sides and foot (`cards_area`, applied in `main_rect`, so every
  solve sees it) and gives the layout that gap between panes (`Layout::set_gap`, from
  `Depth::split_gap`; `set_layout` and a cancelled drag keep it). `paint_layout` draws each slot
  and tab stack as a card: the pane draws square (a rising tab pane clipped to its content),
  then `card_over` rounds it off on the bars' tone, casts the soft shadow (`CARD_SHADOW`, after
  the rounding so it follows the corners) and draws the border (shared `Painter::round_off`,
  `outline`; radius `card_radius`, the look's + 2). No divider lines, no bar or status hairlines;
  a tab strip and a placeholder are on the card's page, and a tab pane rising into place fades
  in over that page. Layout Editing Mode's frames and drop preview follow the card's corners
  (`edit::round_stroke`); a divider's highlight has round ends at every depth.
- **Shapes:** the corners are the radius of the toolbar's hover fills, the order field and the
  menu button. The playing row is a tint, a tint with a 3 px accent bar at its left end, or a
  rounded box (the selection and the focus frame then rounded too). Full scrollbars draw the track
  and the wide thumb at rest. Tones and shadows adds one shadow under the toolbar onto the panes
  (12 px, 36% falling to nothing) and a shorter one above the status bar (8 px), an alpha per
  device row so it does not band, under half as dark on a light page; the shadow setting scales
  both. With that depth the bars have no hairline under them; it comes back whenever no shadow is
  cast: a setting under 15% (too faint to mark the edge; a light page casts from the same setting),
  or a list under 24 px high. Tones alone keeps the hairline, where the prototype has none: its
  bars and page are only seven levels apart. Covers have the corners (at most 6) and the
  prototype's soft shadow (`0 2px 8px 30%`), clipped to the art column and their album's rows
  (`playlist::paint_soft_cover`, `Skin::soft_covers`).
- **Rows** (D-027, `Skin::prototype`): the selection is 30% of the accent; the playing row's
  number and title are in the accent, the title semibold (`playlist::cell_style`), with no ▶;
  numbers and durations are muted; the focus frame is at 55% and left off a selected row.
- **Shadows** follow the Look setting when the saved look loads and when the open form
  changes (D-171). Every paint starts at the neutral toolkit multiplier, including a
  visualizer-only or seek-only paint, before applying the overlay setting (D-235).
  Covers, pane cards, the bars' cast shadows and mdplay menus keep their explicit
  strengths and the light-scheme factor where used. The painter applies the toolkit scale
  to the command palette, Look form, field edit menus and tooltips. The Look card passes
  a strength of 1 through 100%, and passes the full strength above 100% for imported settings
  that use it. The painter restores the process-wide toolkit setting after the frame. The
  shot tests sample the darkening at 60% against the 0% and 100% pixels for the tip, edit
  menu, picker and command palette. The expected darkening is calculated from the two
  reference pixels. With a picker open and fractional Shadows, mdplay clips the Look form
  into disjoint areas and skips shadow blending inside the opaque part of the picker.
  The border, rounded ends, and surrounding shadow use the normal toolkit path. If the
  picker moves during layout, the exposed area gets the normal shadow for that frame
  (D-175). Text-field edit menus and the command palette use the toolkit's fast
  full-strength shadow on the visible strips. mdplay interpolates those pixels toward
  the original background and lets the toolkit draw the card contents with shadows
  disabled. When the palette's edit menu overlaps the card, its bounds are redrawn from
  the original backing pixels with both shadows in toolkit order (D-176).
  While a Look field edit menu is open, the form dims the background only outside
  its opaque band. The rounded edges, card shadow, and menu still use their normal
  draw order (D-178).
- **Menus** take the look's `menu_look()` (corners, rows, shadow strength), the order field's, the
  ☰ menu, the playlist's cascade and the layout menu alike, with the shared soft shadow on
  (`soft_shadow`, the prototype's popup shadow, D-026) and 11 px separators; their labels are 13 px
  with the mark and the icon in one 30 px column (`Look::text`, `one_lead`), and their highlight is
  the prototype's veil over the popup (`look::menu_palette`, `Skin::menu_pal`, D-027). The order field's
  arrow points up while its menu is open; its outline is the scheme's field line, open or not, its
  foot darker on a light scheme (`look::field_line`, `Skin::field_line`, `field_foot`). Joined, the order and ☰ menus open
  flush under their control (`Menu::around`) and the control is drawn as the menu's tab
  (`menu::join_under`, `join_over`), its label redrawn over it; a menu that could not open flush
  (no room below) is drawn apart.
- **The Look dialog** (☰ > Look...) is the toolkit's `settings::Form` drawn over the window last,
  in mdplay's form style (`look::form_style`: the card's corners are the look's + 2 with the soft
  shadow, the chosen segment a neutral pill, headings in small capitals, the window dimmed at 35% of the classic backdrop), restyled when the look
  changes while it is open.
  Changes apply and save at once except the colour picker's draft. Escape, its close button or a click outside shuts it (that
  click, double click included, goes no further). While it is open it has the pointer, the wheel
  and every key, so foobar2000's shortcuts wait; bare F10 and Alt chords go to Windows alone
  (`DefWindowProc`), AltGr types, and Ctrl with a letter reaches its text field.
  Theme, Window, Bars, Playlist, Visualizer and Advanced are real category pages (D-251).
  At 700 logical px and above, layout, painting, pointer routing and keyboard stops belong
  to the selected page. Below that the groups share a headed scroll. The Window page
  disables Glass covers when Glass is Off and the two see-through controls until Glass
  covers the whole window. The three pane menus keep their own commands.
  The pointer takes the form's opt-in pointer route (D-053): `look_press` is
  `Form::pointer_press` (the event's time from the frames' clock, `gfx`, the scale),
  `look_pointer` `pointer_motion`, `look_release` `pointer_release`, so a text row and the open
  colour picker's hex field place the caret by the shaped text, take Shift and a press in their
  padding, and count their own clicks (a triple click selects all); a text drag held past a
  field's end scrolls on frames (`look_next`, `look_frame`). `look_let_go` cancels a held press
  on capture loss, but leaves the click count alone after a normal release. Losing keyboard
  focus always calls `look_cancel`. Right-click, Shift+F10 or the Menu key asks
  `Form::context_menu` for the row's or picker's hex edit actions (D-056). A shared
  `Cascade` draws them above the form, takes presses and keys first, and dispatches through
  `Form::apply_context_action`; Escape or an outside press closes only the edit menu.
  `look::form` configures the English words through `Form::set_edit_labels`, which gives them
  to both the form's text rows and the picker hex menu (D-153).
  Its number rows (`look::DRAGGABLE`) are dragged by their value (D-047): a move goes to
  `pointer_motion` with the mouse message's Shift and Ctrl (`pointer_with` for a number), each
  step a `Changed`; `Form::pointer_cursor_at` at `last_pointer` gives resize over a draggable
  number and the I-beam over text, including the hex field in the open picker. A positionless
  window leave during a held press is not forwarded as a far-off move: it would jump a number
  to its minimum or break the text click run. Real captured moves still reach the form.
  Accent colour appears for Custom and uses `show_as_colour_with_confirmation` (D-056).
  A changed draft applies on Apply, Enter or a consumed primary press outside. Cancel and
  Escape discard the draft. The grey fallback for incomplete hex follows D-075 and D-090.
  The hex caret blinks on `Form::picker_focus`'s `Hex` stop and Space activates Apply on its
  own stop. The focused hex field uses the accent outline and inner glow (D-151).
- **Presets** (D-252 and D-253). The Theme page's Preset dropdown and Save as… share an action
  row. The host supplies its native profile path. The dialog reads at most 48 names from
  `mdplay/looks` on opening and opening the dropdown. It reads the file only on selection,
  with a 16 KiB cap and `mdplay-look` header. The app saves the applied look and its
  source and signature, then updates the current page's rows. A missing source shows Custom.
  Only known appearance keys affect the modified label. The preset keeps any omitted
  behaviour key. Save as… omits online consent, writes the other behaviour keys and sets
  the saved file as current. The two native file chooser calls run outside the app's borrow.
  The red error below Preset is also written to the console.
- **Reset and Undo** (D-253 and D-254). The left footer applies Default or restores the
  last look replaced by Reset or a preset choice. The next edit, a successful Save as…,
  or closing the dialog discards the snapshot.
  Reset keeps the behaviour settings, online consent and layout. The same apply path refreshes the
  toolbar, art, visualizer, status, title and hosted appearance as needed.
- **Preset colours.** `colour.<name>` keys (`look::COLOURS`) are kept in `Look::colours`, in that order, and put over
  the scheme's palette by `Look::coloured` before the accent and again after it (which rewrites
  `on`, `on_accent`, `selection`), in `skin` and `caption`; each line's indent is taken off before it is
  parsed (`look::tidy`). Another scheme chosen in the dialog clears them.

## The backdrop

Card edges use the rounded coverage to blend their own premultiplied pixel with the bars’ keyed
backdrop. A bars-keyed art child below a tab strip retains its key through the card’s lower
corners (D-163). The layout-edit banner stays square and opaque (D-160).

D-034, roadmap L7; `ui/frost.rs` (what is chrome, the marks), `win.rs` (the keyed blit).

- **The setting:** `Look.backdrop` (shared `Backdrop`: Off, Mica, Acrylic; saved as `backdrop`)
  and `Look.reach` (`Reach::Bars`, `Side` or `Window`; saved as `reach chrome`, `side` or
  `window`), in the Skin; with `Window`, `Look.pane_frost` and `Look.playlist_frost` (percent,
  saved as `pane-frost` and `playlist-frost`, D-044).
- **When:** `App::sync_frost` runs shared `Frost::sync` from win.rs's `sync_window` with
  `WindowSystem(hwnd)`. The focus reaches the app through win.rs's `FOCUS`: `create` sets it
  from `GetForegroundWindow` (the first `WM_ACTIVATE` comes before the app exists),
  `WM_ACTIVATE` sets it, and `sync_window`'s `deliver_focus` hands it to `set_focused`, keeping
  it while the app is borrowed. A change of what is frosted repaints.
- **What is chrome** (`App::chrome`, before the painter exists): `0..bars_end` across the window,
  the status bar from its line down, the `album-art` element's rectangle with `Reach::Side`, and
  with Cards the area between the bars and the status bar, the cards (`leaves` of the solve of
  `main_rect`, and Layout Editing Mode's banner) unmarked except rounded-edge pixels and the
  bars' tone near a corner (`unmark_card`); the bars and the art pane are marked
  after the cards, so the art card is frosted under Cards too.
- **The whole window** (D-044, `Reach::Window`, not in Layout Editing Mode): `Chrome::panes` is
  every leaf of the solve but the art pane's (its slot, or the tab stack it shows in, which takes
  the art's place in the bars' rectangles), and `Chrome::playlist` the one holding the centre of the
  `playlist` element's rectangle (a slot, or the tab stack it is the showing tab of); a card in
  either stays marked. `mark_chrome` returns `Marked { bars, panes, playlist }`; the app keeps the
  last two in `frost_panes` and `frost_playlist`. `frosted_panes` and `frosted_playlist` key them
  against the page colour with `pane_veil(backdrop, percent)`: of what the bars let through
  (`255 - veil`), that percent. The 1 px dividers between panes are not marked: drawn lines.
- **Marking** (`mark_chrome`): in `paint`, right after the status bar's text and before the
  closing menu's ghost, the menus and the Look dialog, so all of those are opaque once shown.
  A fade blends over the marked pixels and keeps their mark, so for the frames of a menu's Drop
  or Side entrance and the closing ghost the part over the bars is keyed with them. The areas
  (device px) are kept in `Frost::areas`.
- **Over the art pane:** with `Reach::Side` the whole pane is marked, cover art included; only
  pixels near the key colour change much when keyed (shared `key_out`).
- **Present** (`blit_frosted`): after a part is blitted (`frost_sends` cut out of it), what it covers
  of each of `App::frost_sends` (the bars' areas and the panes outside them; an area inside another
  goes with it) is copied into a thread-local buffer (`keyed_area`), keyed by `App::key_sent`
  and sent once with `SetDIBitsToDevice` at its place. `key_sent` keys each marked pixel once:
  inside a pane or the playlist with its key, elsewhere with the bars' (`key_outside`: bands cut
  at the panes' edges), through a cache of the colours already worked out (`KeyCache`). With Cards, each rounded edge blends its inner premultiplied pixel
  with the bars' keyed pixel by its coverage; the editing banner remains opaque (D-160).
  `frost::preview` keys the shots the same way.
  The buffer (`KEYED`) grows to the largest area, about 2.5 MB with Cards at 1100x700, and is
  freed when the chrome is not frosted. Blur-behind makes every pixel's alpha count (D-034).
- **Shots:** `backdrop-*` lay the keyed frame over a made-up diagonal backdrop (`frost::preview`),
  as the prototype's desktop pictures do; nothing there is what Windows draws.

## Motion

D-031. `ui/motion.rs` holds the animator (shared `anim::Animator`), its clock (the system's;
a `ManualClock` in tests), the look's `Motions` (the prototype's timings at the chosen speed:
`fade` 83 ms linear, `fade_fast` 167 linear, `enter` 167 decelerating,
`travel` 167 point to point, `page` 250 decelerating) and what menus need between frames.

- **The frame loop.** `paint` begins an animator frame, asks for each moving value by name, and
  saves its deadline separately. Full paints, partial paints and spectrum ticks that did not
  repaint all use `update_frame_deadline`: the earliest of the animator, row drag, spectrum,
  seek bar and shared fields' scroll deadlines. The caret deadline joins at `next_frame`.
  After the blit win.rs (`sync_frame`,
  `frame_source`) gives a frame due within `CLOCK_WITHIN` (25 ms) to the frame clock and a later
  one to `ANIM_ID` (3), one-shot, clamped to 1..1000 ms; nothing moving, neither runs. A frame only
  marks what changed. A frame that painted nothing (`after_frame`: no update region) asks for the
  app's next frame still to come, while the window shows. A frame of motion alone
  (`Moving::step`, `step_alone`) paints only the parts that move (`step_area`), clipped: motions are
  grouped as `BARS`, `PANES`, `MENUS` and `TIP`, and one in no group paints the window (D-263).
  A name not asked for in a frame is
  forgotten, so a part that stops being drawn leaves nothing behind.
- **The frame clock** (D-043, `frameclock.rs`): a thread that sleeps (`thread::sleep`,
  high-resolution) to the one frame it is given (`set_due`) and posts `WM_FRAME` (`WM_APP+0x31`),
  one at a time (`taken`; one not taken in `LOST_AFTER`, 250 ms, counts as lost and is posted
  again, the thread waiting for that on the condition variable with a timeout); a failed post is
  tried a period on; dropped with the window, the thread ends. A `WM_FRAME` or `after_frame` that
  finds the app borrowed sets `PAINT_MISSED`, so the paint once it is free asks again. The period
  is the display's (`DwmGetCompositionTimingInfo`, 60 to 240 Hz, `period`), read
  at start and on `WM_DISPLAYCHANGE`; the animator asks for frames at it (`set_frame_period`), and
  `Moving::slack`, half of it, is how early a frame may come and still be the one due: the window's
  `WM_FRAME` runs a frame due within it, and the seek bar and the spectrum take one within it.
- **The seek bar's run** (D-043, `ui/seek.rs`). `pos_base` is the last position taken and when;
  `shown_position` runs it on while playing (not paused, not dragged), never past the length. A
  read (`position_read`, on the tick and on events) within `RESYNC_S` (0.35 s) of the shown
  position is kept; a farther one, or a seek (`position_set`), starts the run again. `seek_next`
  is the fill's next `STEP_PX` (half a device pixel) or the time's next second, whichever is first,
  never sooner than a display period (twice the slack), and none while no seek row shows;
  `seek_schedule` holds it `WHOLE_STEP` (50 ms) on while something open makes each step a paint of
  the whole window (`seek_over_whole`: a popup, Layout Editing Mode, a drag, a split, a rename);
  `seek_schedule` keeps it in `seek_due` after each paint, and `seek_frame` marks the step pending
  (`seek_pending`) when a frame comes within the slack of it. `seek_time` draws a step taken early
  for the time it was due. A pending step alone (`seek_alone`: nothing else dirty, moving or open)
  paints only `seek_row`, the time, bar and length in a band `BAND` (9 px) either side of the row's
  middle (`paint_seek`: the bars' tone, `paint_seek_row`, the backdrop's marks). With something
  over the row, the row is drawn again with it (`step_or_whole`), or the window is.
- **What moves.** Hover and press shades (buttons, ≡, the menu bar's titles, the order field's
  fill) fade in 83 ms. The toggle's two icons cross-fade; the order field's arrow cross-fades
  from down to up (no rotation in the painter); the volume glides after a wheel notch
  (`vol_glide`, dropped once it has arrived), and a press on the seek bar glides there for one
  `travel` from the press (`seek_glide`, a deadline), so a drag, a click on the volume, playback's steps and foobar2000's own
  volume changes move them directly; the seek thumb grows and fades in under the pointer. The divider's
  highlight fades. Tabs: the hover shade follows the pointer from tab to tab; the active tab's page
  and underline slide to a new one (`("tab-on", path)`), both animated as a tab index and mapped
  onto the tabs of the frame (`tab_between`), so a strip that moves or narrows carries them; labels change colour over 167 ms; a newly
  chosen pane fades in rising 4 px (`anim::pop`). The playlist's thin scrollbar widens as it is
  taken (shared `draw_scrollbar_animated`).
- **Menus.** A change of the open menu between frames (`MenuKey`) starts a new entrance
  (`("menu-in", gen)`); shared `Menu::draw_in_entering` and `draw_entering_with` draw it as
  `Entrance::Unfold`, `Drop`, `Side` or `Fade`. The toolbar's menus hang (Unfold or Drop, the
  look's); the playlist's menu drops; a main menu hangs; each submenu slides from its side
  (`("menu-sub", gen, path)`). From one main menu to the next is instant. Each frame records what
  the open menu covered (`Moving::drawn`, its joined control included); when it closes, the next
  paint fades those pixels from the previous frame over the new one (`Moving::ghost`). A cascade is drawn in two steps (`Cascade::draw_levels`): while a submenu is open the
  top level alone is kept between them (`Moving::top_only`), and that is what a closing cascade
  fades. A frame of a part that does not hold the whole menu keeps the picture it had. A menu opening drops a ghost still fading; a resize keeps which menu is open (so it does
  not enter again) and drops the pixels. Opacity and displacement share the entrance
  curve. Fluent decelerates on entry and accelerates on dismissal, each over 167 ms.
  Snappy scales both to 110.22 ms. Soft uses linear entry over 250.5 ms and linear
  dismissal over 150 ms.
  The painter receives the chrome frost key. Where pane veils differ, the menu footprint
  uses the same keys and card-corner coverage as the window blit before blending.
  The toolbar's Preferences commands run after the last dismissal paint. Hiding or
  minimizing the window releases a waiting command immediately (D-031.2).
- **Off.** The look's Off, Windows' Animation effects off (`set_system_reduced`), and every test
  that does not set `Moving::in_tests` give the animator the policy Never: each value is at its
  target in the frame it changes.
- **The submenu delay** is the look's (`Skin::submenu_delay_ms`, 0 to 600), the dwell timer's
  floor 10 ms.

## The toolbar

Logical px, in `layout_with(w, h, bar, tools)`: a toolbar 46 high with the look's items in the
look's order (`Tools.items`, D-045; by default the transport: stop, play, pause, previous, next,
random, 34 square, 2 apart; the playback-order dropdown, 150 wide; the volume slider, 120 wide,
with its dB text 8 px after it), placed by `place_items` (16 px between a button and a field, 18
between two fields), and the menu button (≡) at the right edge, outside the list; under it
the seekbar row (30 high) with the elapsed time at the left and the length at the right. The area
below is the layout tree (next section). The status bar is 26 high at the bottom. `Lay.bars_end`
is where the bars end, the hairline or their shadow drawn there.

The look's choices (L3, D-029), read as `Tools` from the skin:

- **Transport:** two buttons, or one Play/Pause in Play's place (the default). Pause then has an
  empty rectangle, never drawn or hit, and the rest close up; it stays in the toolbar's list, hidden
  (D-045). The toggle draws what a press does (Pause's bars while playing, else Play's triangle) in
  the text's colour, and sends `PB_PAUSE` while playing, else `PB_PLAY` (`button_command`).
- **Seek bar:** on its own row (the default); in the toolbar, as the prototype's `.tool .seekblk`:
  12 px after the first run of buttons (first, when the list starts with a field; D-045), the times
  52 wide and the bar 8 px from each, 28 px before what follows (its 14 and the field's), no seek
  row; with no room even for the bar, what follows closes up to the buttons. The block and the room
  before ≡ share what the fields leave (both `flex: 1` there), the room giving up its half first. Or
  on its row after a now-playing strip (`Lay.np`, 250 wide, at most half the row): the playing
  album's cover at 20 px (the playlist's cached thumbnail; its place kept empty while there is
  none), the title, and " · artist" muted, from one `format_playing` of `NP_SCRIPT` (tabs in the
  tags made spaces). The text is read on events and when the seek bar's place changes, never on the
  200 ms tick or the time's once-a-second event (`App::tick`), and only while the strip shows.
- **What does not fit is dropped**, never drawn under ≡: an element whose right edge passes ≡ less
  8 px gets an empty rectangle, the transport's last buttons included (a long menu bar in the
  toolbar). The menu bar's own titles are not cut: at 660 px they would need over 600 px to
  reach ≡ (foobar2000's six take about 330). In the toolbar the seek block keeps 160 px by dropping the volume's text, then the
  volume, then the order field; below 160 its times go, below 24 the bar. With the seek bar on its
  row, a custom list is dropped from the right, whatever comes last (D-045). Painting and hit
  testing skip an empty rectangle.

- **The items' menu** (`ui/toolmenu.rs`, D-045): a right press and release on an item opens the
  `ctxmenu` cascade (`tool_menu` holds its target): Replace with ▸ and Add after it ▸ list the items
  the toolbar lacks (Pause not beside one Play/Pause; an empty one is drawn disabled), Remove, Move
  left and right (disabled at the ends), Reset toolbar (disabled at the default). On the toolbar's
  empty part: Add ▸ and Reset. `tool_target` decides: a button, the order field or the volume and
  its text are items; the seek block in the toolbar (times, bar and the gaps), ≡ and the menu bar's
  titles are not the toolbar's. Beside one Play/Pause the menu judges by what shows
  (`ToolList::visible`); every edit works on units, an item and the hidden items right after it
  (`ToolList::units`), so Pause stays after Play. `run_tool_menu` edits `Look::toolbar`, saves the
  look (`look_set`) and applies it, so the layout follows at once.
- **Buttons:** Play is "unpause if paused, else start". Stop and Pause are dimmed while stopped. Play
  is tinted while playing, Pause while paused (two buttons only).
- **Playback order:** a dropdown of foobar2000's playback orders (`order_names`), opened as a popup
  menu; the active one has the toolkit's radio dot (`Item::radio`, `Menu::new_marked`, D-063, D-090). Its fill is the bar halfway to the page (`Skin.field_fill`),
  its line the bar a sixth toward the text (`look::field_line`), its foot on a light scheme 30%
  further toward the text: drawn from the bar, it fits every theme and is part glass under the
  backdrop (D-045). Choosing sends `Action::Order(i)`. `refresh` re-reads the list only
  when it is empty, or when the active order moved and no popup is open; opening the dropdown
  (`open_order_menu`) re-reads it every time.
- **Volume:** foobar2000's -100..0 dB mapped with a square-root curve, `dB = -100 (1-t)^2`, so the
  quiet end is not crammed into the first pixels; the left end is -100 (mute, drawn "mute"); the
  wheel moves 2 dB per notch.
- **Seekbar:** it runs on between foobar2000's reads, half a device pixel a step ("Motion",
  D-043). The groove is drawn whenever the window is; the fill only while a track plays with a
  length above zero — the same test that shows the length text (`st.play.playing && len > 0.0`) — and
  the knob on top of that only while the pointer is over the seekbar or a drag is in progress. A drag
  shows the position; the seek is sent on release, and a drag only starts while playing a track that
  foobar2000 says is seekable, so a non-seekable stream moves nothing.
  While the pointer is on the bar, or a drag holds it, the time there shows in a tooltip bubble under
  the bar, at once and following the pointer (a drag's over the thumb); `tip::seek_tip`, D-131.
- **Menu (≡):** Edit layout, Look... (the look's dialog), Preferences, Switch to Default UI
  (opens Preferences > Display, because the core has no API to set the module), Exit.
- Both menus close when the window loses activation, as foobar2000's do (D-062).
- **Tooltips** (`ui/tip.rs`, D-064): each button and ≡ name themselves after the system's hover
  time; see "Input and capture".

## The layout tree

The area between the seekbar row and the status bar is mdplay's layout: a tree in
`ui-rs/src/layout.rs` of

- **`Slot`** — one element, by id (`"playlist"`, `"album-art"`, ...). Until the elements
  themselves exist it draws as a placeholder panel with the element's name (`console` and
  `properties` still do; `album-art` and `now-playing` are drawn, D-076).
- **`Tabs`** — a stack of tabs with one `active`; a strip over the active tab. A `Tab` holds any
  node (one slot, or a whole sub-layout: a split inside a tab, D-100) and may have a name of the
  owner's (D-103); with none it shows its element's name, or a sub-layout's first element's.
- **`Split`** — horizontal or vertical children, each with a fraction of the split's extent and a
  minimum size in logical px.

The tree is pure: no Win32, no painter, no host. `Layout::solve(area)` turns it into `Solved`
rectangles, `Solved::splitters()` lists every divider with the path of the split that holds it, and
`Split::set_boundary` moves one boundary. That purity is why the model is tested without a window
(D-014, D-010).

**Solving.** The fractions are normalised when solving, so a hand-edited or dragged tree never has
to add up to one. Each child gets its fraction of the area minus the dividers (`SPLIT_W` = 1 logical
px each), then is raised to its minimum; if the minimums alone do not fit, they are scaled down
together so the children still fill the area instead of overflowing it. Solving the same tree
twice gives the same rectangles, so nothing repaints unless the tree or the area changed.

**Drawing.** `App::paint` fills the main area with the tree: a slot draws its element — the playlist
its rows (next section), the panes theirs (D-076) — and every other element is still a placeholder `BAR` panel with a `LINE`
frame and its title centred in `MUTED` (the card's page, with Cards); a tab stack is a 26 px strip (`TAB_H`) over the active slot,
its tabs at most 120 px wide (`TAB_W`) and shrinking evenly when the strip is narrow, the active one
filled with `BG` and underlined in `ACCENT`, a tab under the pointer filled with `HOVER` and in
`TEXT`, the others separated by hairlines; a split draws its children and a `LINE` hairline in each
gap (with Cards the gap is 6 px and empty). The tab strip is clipped to itself, so tabs past its right edge are cut instead of drawn over
the next pane. Only the playlist element draws its own content; every other slot is still a
placeholder panel until Phases 4–5 supply the element.

**Input.** `WM_SETCURSOR` asks `App::cursor` and gets `SizeWe` over a vertical divider and `SizeNs`
over a horizontal one, else the arrow; splitter hover and drag are the only cursors the layout
adds, and a tab keeps the arrow. `WM_SETCURSOR` arrives before the move that changes a hover, so
the move syncs the cursor after updating it; a lost capture or a missed button-up clears the hover
with the drag, so the arrow comes back with it. A pointer within 5 logical px of a divider (`GRAB`)
is a splitter hover: it repaints once, drawing the divider 3 px wide in `ACCENT`. Pressing there
starts a drag that remembers the pointer's offset from the divider's edge, so the divider neither
jumps on the press nor lags the pointer; each move computes the child's new extent in px, writes it
through `Split::set_boundary` (which clamps both neighbours to their minimums) and solves again. A
drag against a minimum changes nothing and asks for no repaint. `cancel_drag` (lost capture,
button-up missed, Alt+Tab) ends the drag, keeps the sizes it reached and saves them if the divider
moved: a drag that visibly moved the divider is a change even when its button-up never arrives;
nothing there talks to foobar2000 but that save. A press on a tab in a stack's strip makes it the
active one and completes on
the press, as a tab strip does elsewhere: `Solved::tab_at` says which stack and which tab (a point
in the content below the strip is no tab), `Layout::set_active` moves the index, the active tab's
slot is what the panel then shows. A press is ordered the same way: the divider's grab band first
inside the main area (so it can be taken where the playlist reaches it), then the point's own hit,
then a tab when nothing was hit. `paint_layout` carries the tree path it is drawing so only the
tab under the pointer is the hovered one. Hovering a tab repaints only when the tab under the
pointer changes. All of it is event-driven, so a still pointer costs nothing (D-011).

**The text format.** `Layout::to_text` writes one versioned s-expression, `Layout::parse` reads it:

```
(mdplay-layout 1
  (split h 0.25 150 0.75 240
    (slot album-art)
    (split v 0.7 200 0.3 100
      (slot playlist)
      (tabs 0
        (slot now-playing)
        (slot spectrum)
        (slot console)))))
```

A split lists one `fraction minimum` pair per child before the children; a tab stack writes its
active index then its slots. Indentation is cosmetic: parsing is token-based. It never panics and
never trusts input: it refuses a different format or version, an unknown form, an id that is not a
plain token (letters, digits, `.`, `-`, `_`, at most 64), a child count that does not match the
fraction count, an active tab out of range, a non-finite or negative fraction or minimum, a zero
fraction sum, an element named twice, more than 24 levels of nesting, more than 256 nodes, or more
than 64 KiB of text (a layout file may be up to 1 MiB, D-102). The tokenizer stops past
`MAX_TOKENS` (32 per node allowed), so no text becomes more tokens than a layout may have (D-107).
Anything refused leaves the caller to `Layout::parse_or_default`, which returns the shipped
layout. The format is mdplay's own, not Default UI's `.fth`.

A tree with options is written as **version 2** (D-070): the same, with `(locked)` and
`(hidden id ...)` lines before the tree, at least one, each once, every hidden id one the tree
holds. A tree without options is written as version 1, byte for byte as before; version 1 refuses
the options and version 2 refuses a text without one. `(backdrop id on|off ...)` is one more, for a
hosted element whose "Show backdrop" was chosen, today only `off` (D-268, D-269); 1.0.0 passes over it.

**Version 3** (D-100 to D-103) is written only when a tree needs it: a tab holding a sub-layout, a
tab with a name of its own, or (in a layout file) an element's settings. Otherwise the text is
version 1 or 2 byte for byte as before. A tab's child is any node, or `(tab "name" node)` for a
named one; a name is 1 to 64 characters, no control character, trimmed, written in double quotes
with `"` and `\` escaped by a backslash (the tokenizer reads a quoted string as one token and
refuses one left open). Options may be absent in version 3. `(settings id hex)` lines (also before
the tree) give an element's `ui_element_config` bytes in lowercase hex (`(settings id)` for none):
each id once and held by the tree, at most 64 KiB of bytes each (`MAX_SETTING`), the whole file at
most 1 MiB (`MAX_FILE`). `Layout::parse` reads them and drops them (the stored text never has
them); `Layout::parse_file` returns them; `to_file_text` writes them, leaving out an id the tree
does not hold and settings that would not fit. A path into the tree steps into a split by child
and into a stack by tab, and a solve carries the active tab's own node solved in its content
(`SolvedKind::Tabs::inner`), so every walk (painting, dividers, tab hits, hosted elements, the
spectrum's rect, the chips) goes on into a tab's sub-layout. An older mdplay refuses a version 3
text and draws the shipped layout; it reads the element ids `dui.<guid>.N` and `empty` (both
expressible in version 1) as unknown elements, a placeholder named by the id.

**Hidden panes** (D-071). `Layout` keeps the whole tree (`full`, what the edits change) and the
ids in `hidden`; `root` is the tree as drawn, the whole one pruned of them (`prune`: a stack keeps
its shown slots, the active one or else the first; a split its children with anything left, its
kind kept even with one child, so a drawn path maps onto the whole tree child by child). It is
cached in `shown` and made again after every change of the tree through `Layout`'s methods (none
while nothing is hidden). `solve` and `element_rect` use it, so every walk beside a solve (painting,
hosted elements, the spectrum, the backdrop, the chips) sees the drawn tree. A divider drag and a
tab click arrive with drawn paths: `set_boundary_shown` moves the two drawn neighbours' fractions in
the whole split (a hidden child between keeps its own), `set_active_shown` counts only shown tabs.
`set_hidden` refuses the last pane shown; when an edit leaves only hidden panes the list is cleared.
`split_mut` writes the whole tree and does not prune again: only tests use it now. A hosted Default UI element in a hidden pane is not in the drawn tree, so
`dui_sync` destroys it after saving its configuration and makes it again when the pane shows; one
in an inactive tab that is not hidden is kept. A hidden playlist takes its column header (D-058) with it: the header is laid out from the playlist's drawn rect, so it neither draws nor takes a click. `set_active_shown` refuses the drawn active tab
even when the whole tree's active one is hidden (nothing is written for a click that changes
nothing drawn); `set_hidden` and `set_locked` refuse a change whose text would pass `MAX_TEXT`
(the node and id limits keep the largest tree under it). Builds before D-070 refuse a version 2
text and draw the shipped layout.

**Locked dividers** (D-072). `locked` is part of the text. `App::splitter_at` and the press's grab
test answer nothing while it is set and the mode is off, so no hover, no cursor and no drag.

**Saving** (D-015). The text goes to its own `cfg_string` through `mdp_host_layout_set`, read back
with `mdp_host_layout_get` (up to `layout::MAX_TEXT` bytes, so a tree written here reads back
whole), and `App::new` installs what was read through `parse_or_default`. Three things write it: the
button-up that ends a divider drag the drag actually moved, a drag whose capture was lost after it
moved (Alt+Tab, another window taking the mouse: the divider stayed where it was dragged, so that
is saved too), and a tab chosen by a press. Nothing else does: not a hover, not a pointer move, not a
press that changed nothing, not a cancelled drag that never moved, and not a start (which only
reads). `App::set_layout` installs a tree, forgets hover and drag from the old one, reads the
playlist if the new tree shows it, and writes nothing. In test mode the layout is read and written
like anywhere else (D-015), unlike the placement.

`Layout::element_rect(area, "playlist")` (or `Solved::element`) answers where a named slot is
drawn, which is how an element finds its own area and where input asks whether it hit one; a tab
stack answers only for its active slot.

## Layout Editing Mode

(D-022.) Three pure modules under `layout/`, and the window's side in `ui/edit.rs`.

**`layout/edit.rs`, the tree edits.** `CATALOG` lists the elements mdplay knows (`playlist`,
`album-art`, `now-playing`, `spectrum`, `console`, `properties`); `free_elements` is the catalog
minus what the tree holds. `replace`, `insert(target, element, Place)`, `remove` and `move_element`
each work on a copy: the copy is normalised, edited, normalised again, and committed only if its
text parses back to the same tree (which also enforces the ids, the 24 levels and the 256 nodes),
so a refusal leaves `self` untouched. `Place` is `Side(Left|Right|Top|Bottom)` or `Tab`. A side
beside a pane in a split of that direction splits the pane's fraction in two (the new pane's
minimum `NEW_MIN`, 100 px); otherwise the pane is replaced by a `[0.5, 0.5]` split of it and the new
one, both minimums `NEW_MIN`. A target inside a stack means the stack; `Tab` appends and makes the
new tab active. Normalising drops empty splits and stacks, turns a split or stack of one into its
child, merges a split into a parent of the same direction (its children share its fraction in
proportion), resets fractions that sum to zero to equal ones, and clamps the active tab. `remove`
keeps the active tab on the same slot when an earlier one goes, and refuses the last element.
`move_element` is remove then insert on one copy, refused when the result equals the start.
A stack's tab that holds a sub-layout is walked like the tree: an element in it is found, edited,
removed and moved like any other, and `insert` beside one of its panes stays inside the tab.
`insert_in_tab(target, element, side)` turns the tab that is `target` alone into a `[0.5, 0.5]`
split of it and the new element (D-100); `stack_of` answers only for an element that is a tab's
whole content, `tabs_holding` every stack with a tab holding an element at any depth (what must be
active for it to show). Normalising a stack normalises each tab's node, drops an empty tab and
turns a stack of one tab into its node (a name goes with it). `set_tab_name_at(path, index)` names
a tab of the stack at a path of the whole tree, `None` giving mdplay's name back (D-103, D-107);
`set_tab_name` and `tab_name` name the innermost tab holding an element; `Layout::tab_full` maps a
drawn tab hit (hidden panes not counted) to the whole tree. `CATALOG` ends with `empty`
(D-104), always free: `fresh_id` gives a new instance's id, `empty`, `empty.2`, ..., up to 99.

**`layout/dock.rs`, where a drag lands.** `handles` lists what can be dragged: each slot's chip
(`CHIP_INSET` 6, `CHIP_H` 20, at most `CHIP_W` 140 wide, none in a pane too small for it) and each
tab, clipped to its strip. `dock_at(tree, area, dragged, x, y)` finds the pane under the point:
its inner rect inset by 25% is `Tab`, otherwise the nearest edge by distance relative to the pane's
width or height, ties in the order left, right, top, bottom. The preview is that half of the pane,
or all of it for `Tab`. It answers None over a divider, outside the area, on the dragged pane
itself, for `Tab` on a stack that already holds it, and for a stack of one that holds it. A stack's
target is its active element, or another member when the active one is being dragged (a pane cannot
be put beside itself).

**`layout/history.rs`, undo.** Two stacks of layout texts. `record(before)` pushes and clears redo;
`undo(current)` and `redo(current)` pop one side and push `current` on the other. Each push trims
that side to `DEPTH` (64) and `MAX_BYTES` (1 MiB), oldest first, keeping the newest even when it
alone is over.

**`ui/edit.rs`, the mode in the window.** `editing` is a flag on `App`; nothing runs on a timer.
`main_rect` is the layout area less the banner (`BANNER_H` 30) while editing, and everything (the
solve, dividers, tabs, the playlist's rect, handles, drop zones, painting) uses it. Input while
editing goes to the mode first: banner buttons; a press on a chip or tab starts an `EditDrag`,
active after `DRAG_THRESHOLD` (4 px), its `dock_at` result the preview; the release applies
`move_element`, or chooses the tab if it never moved; a right release opens the layout menu (a
`Cascade` of its own, command ids `kind << 8 | catalog index` for the element submenus); keys
through `edit_key`. Anything else pressed in a pane is the mode's: the playlist selects, plays and
takes keys from nothing while editing (D-022), and the wheel still scrolls it. Every change goes
through `apply_edit`: it snapshots the text, runs the edit,
and only on success records the snapshot and saves. A divider drag in the mode keeps the text from
its press and records and saves only if the text at the release differs. Esc cancels a pane drag or
puts a divider back, then answers the reset question, then leaves; Ctrl+Z and Ctrl+Y do nothing
while a drag is held. A resize, a new scale or deactivation closes the layout menu; leaving clears
the menu, drags, the question, the cut element and the history.

**The chips and their band (D-055).** `paint_edit` draws the banner, the accent frames and the drop
preview over the normal frame, then the chips, so the preview never tints a name. A chip
(`paint_chip`) is one opaque rounded label: the look's radius capped at the menu's, a six-dot grip
and the name in 12 px. At rest it is the `press` tone with `muted` ink; under the pointer its fill
takes 18% of the accent and its ink is `text`; held (pressed or dragged) it is the accent with
`on_accent`. Only colours change between the states, never the rect. `edit_handles` measures each
name (`chip_width`) and narrows the handle `dock::handles` gives to it, so paint and hit-testing
use one rect. The Playlist chip's width is measured once, on entering the mode
(`edit_playlist_width`), because the playlists' strip is laid out from it before any paint; the
width is logical px and the same at every scale, so a new scale does not measure it again.

While editing, a plain slot with room for a chip puts its body below a `CHIP_BAND` (32 px: the chip
and its inset above and below, `dock::slot_body`), filled with `page` under Cards and `bar`
otherwise; the element paints clipped to the body. The playlist's strip, when it shows, starts
`CHIP_INSET` after the chip in that band, its middle on the chip's (3 px down: it ends 3 px above
the band's foot), and its rows start below the band (`strip_split` with the chip's width). The
narrower strip can push the active tab off its end, so `reveal_active_tab` scrolls it back whole
on entering the mode and on every resize while editing; `playlist_rect`, `pls_strip_rect` and `pls_list_rect` answer the same geometry for
input, reads and scrolling. A slot in a tab stack needs no band: its handle is its tab. Hosted
elements are hidden while editing and their placeholders take the band too. Leaving takes the band
and the banner away without touching the scroll offset; the larger view reads the rows it now shows.

`edit_chip_refresh` finds the chip under `last_pointer` and repaints only when that changes
(D-011). It runs on a move, at every left and right release (which records its own point first,
since Windows sends no move after a release in place), when a drag ends or is abandoned (a lost
capture, Esc on a pane or a divider), on entering the mode, and whenever the panes move under a
still pointer: an edit, an undo or redo, a resize or a new scale. While a pane, a divider, the
volume, the seek bar or the playlist's scrollbar is held, and while the Look dialog or the command
palette has the pointer (`edit_pointer_modal`), it lights nothing; closing either of them looks
again. While the layout menu is open it changes nothing (the hover is held), and every close of the
menu looks again: `close_edit_menu` (Esc, a click outside, deactivation, a key the menu passes on)
and `run_edit_menu` after its command, which may have been refused or changed nothing. The divider's own move no longer refreshes: the release does.
A pointer leave records a place far off, so an undo after it lights nothing; a new scale keeps the
pointer at its device pixel.

**Saved layouts, the layout file and the panes' menu (`ui/layouts.rs`, D-070 to D-072).** The
banner's first button, Layouts, opens a `Cascade` of the mode's own (in `edit_menu`, with no
element) under it: each saved layout, checked when `Presets::matching` the layout shown; Save
as...; Rename and Delete, a submenu of names each; Export... and Import...; Panes. The main menu's
Panes opens the panes' level the same way under the menu button, in or out of the mode: a checked
row per element of the whole tree (the last one shown disabled) and Lock dividers. Out of the mode
its right press outside closes it and a key it does not take closes it and goes on. The cascade
escapes an `&` in a name, so it is drawn. Commands share the layout menu's
numbering: `CMD_SAVE_AS` 0x20 to `CMD_LOCK` 0x23, `KIND_USE` 7, `KIND_RENAME` 8, `KIND_DELETE` 9,
`KIND_PANE` 10 with an index.

`Layouts` on `App` holds the list (read once in `App::new`), the question (`Ask::Name(None)` to
save, `Ask::Name(Some(old))` to rename, `Ask::Delete`), its name field (a shared `TextField` with
`FieldInput` wired as the rename field is (D-056): press, drag, release, a lost press, the deadline,
keys and characters through the input; a right press on it, Shift+F10 or the menu key opens the
English Cut/Copy/Paste/Select all menu, drawn last, which takes clicks, keys, typing and the wheel
first, closes on a press elsewhere, a middle press or the window's deactivation; the I-beam over
the field, the arrow over the menu; the caret blinks on the shared `text_caret` cycle
(`Field::Name`) while it has no selection and no menu; drawn after the banner and kept as its
`FieldArea`) and a note. While a question is asked the banner's line is it (or the
note, which says why a name was refused), the field sits after the line, and the buttons are
Save/Replace/Rename/Delete and Cancel; Enter accepts, Escape drops the question. A switch or an
import goes through `install`: the layout shown already is no change; otherwise the text before
is recorded as one undo step, the tree installed and saved. The list is written
(`mdp_host_layout_presets_set`) only after a save, a rename or a delete. Export and Import queue
`Action::LayoutFile`; win.rs's `layout_file` shows the shim's common item dialog with no borrow of
the app, writes `export_layout_text` or reads `layout::read_file` (1 MiB, UTF-8) and hands it to
`import_layout`, and puts what failed in the banner's note: a dialog that failed
(`layout_file_dialog` answers `Err` for the shim's -1 or a path too long, `Ok(None)` for a cancel,
which says nothing), a file that could not be read, a write that failed. A reset asked for while a
saved layout's question is open drops that question first, so the banner asks one thing. Entering or leaving the mode drops the
question and the note.

**Tabs in the mode (D-100, D-103).** The layout menu of a pane that is a tab's whole content has
"Split inside the tab" (Left, Right, Above, Below, each with the free elements; kinds 11 to 14),
and of any pane in a tab "Rename tab..." and "Default tab name" (`CMD_RENAME_TAB` 0x15,
`CMD_TAB_DEFAULT_NAME` 0x16), before Cut. They name the tab the menu was opened on, kept as
`edit_tab` (a tab holding a sub-layout included), or, opened on a pane's body, the pane's innermost
tab (`menu_tab`, D-107). Rename asks in the banner with the same name field
(`Ask::TabName(path, index)`, "Rename"), holding the name the tab shows; an empty name gives mdplay's
back, one a tab cannot have is said in the note with the field kept; the change is one undo step.
A tab holding a sub-layout has no handle of its own (it is chosen, not dragged); the panes of its
sub-layout have chips, drop zones and frames like any pane, and a stack showing one is no drop
target itself. The empty element (D-104) is drawn as a plain pane with no title; its chip says
"Empty".

## The playlist view

Only mdplay’s own Remove command uses the toolkit danger ink; host rows retain their appearance. This state survives menu placement (D-158).

The element in the slot named `playlist` is the active playlist, drawn from foobar2000's own data
(D-016), in columns (D-017) under a header row per group (D-018, D-059), below a column header
that sorts (D-058). It is in `ui-rs/src/playlist.rs`, with the column model in
`playlist/columns.rs`, the row map in `playlist/rows.rs` and the grouping and its saved text in
`playlist/view.rs`, state and geometry only; the header's input is `ui/plhead.rs`. The one place
that reads the host is
`Playlist::load` (and `reveal`, which formats rows it scrolls into view), and painting reads what
they read, so a paint never calls into foobar2000.

**Columns.** The default model is Default UI's stock five: Playing (24 px, the
playing mark), Artist/album `[%album artist%][ - %album%]` (flex 1.0), Track no
`$if(%tracknumber%,[%discnumber%.]%tracknumber%)` (60 px, right; nothing, not `?`, without a
number, D-060), Title / track artist `%title%[ '//' %track artist%]` (flex 1.4; the `//` quoted, as foobar2000 otherwise reads a comment, D-058) and Duration
`[%length%]` (64 px, right; both widened from 44 and 56 for their header names, D-058). Each but Playing has a sort script (`Column::sort`, D-058). `columns::spans` gives each its span across
the row less the scrollbar gutter: the fixed ones their width, the rest shared by weight with each
flexible one at least `FLEX_MIN` = 48 px, left to right, cut at the right edge and never negative.
`columns::text_x` places a cell's text `PAD` = 6 px inside its span; right-aligned text that does
not fit is laid out as left-aligned, so it is elided at its own right and never drawn over the
column to its left. Both are pure, so a resize re-formats nothing. D-180 gives the columns stable
IDs. `App::new` reads widths and order from their own foobar2000 configuration key before the
first load. The header and rows consume the same ordered spans, and the sort arrow follows its
column ID after a move.

**The column header** (D-058). `playlist::split_head` takes `HEAD_H` = 24 px off the top of the
rows' area (under the tab strip or the edit band) when it has room for that and one row;
`App::playlist_rect` is the rows below it and `playlist_head_rect` the header. `paint_head` lays the
names out with the rows' own `column_layout` (the cover column's width, the scrollbar's band, the
spans), so a name sits over its cells: 12 px muted, right-aligned where the cells are, a hairline
between columns and under the header, the pressed column shaded, the sorted one in the text colour
under a triangle at the middle of its top edge (up ascending). A press on a column with a sort script is held
(`head_press`, let go by `cancel_drag`); its release on the same column queues
`Action::PlSort(col, desc)`, desc when the view is sorted ascending by it already. `ui::run_sort`
(win.rs's and the tests' one path) delivers the latched events, calls `mdp_host_pl_sort` (stable
`sort_by_format_get_order`; an order already in place leaves no undo step; else one undo step and
the reorder; -1 for `filter_reorder` or a refused reorder; a `sort` timing line), delivers again
(the reorder's own `MDP_EV_PLAYLIST` came inside the call), then `sort_done` sets the arrow, or on a refusal the playlist note, which the status bar
shows until the next press or structural playlist change. A structural `MDP_EV_PLAYLIST` clears the
arrow. A right press and release on the header opens its menu on `ctx` (`head_menu`, its own
`MenuKey::Head`): Sort by <column> either way, Group by.

**Header drags** (D-181). The nearest divider in the toolkit's four-pixel grip uses the
horizontal resize cursor. Dragging shows an accent guide and releasing saves the width in logical
pixels, clamped to 16–4000. A resized flexible column becomes fixed. A five-pixel movement of a
title leaves the sort gesture and places a guide at the insertion gap. Release in the header
saves the order. Escape, lost capture, and focus loss discard the current gesture.

**F2 tag editing** (D-182, D-183, D-246, D-249). With the playlist focused, F2 brings the focused
track's row into view and opens the last editable cell, or Title by default. A folded track has
no display row for F2. Stock Title and Track no edit `title` and
`tracknumber` respectively. The shim captures foobar2000 track handles and reads raw metadata
from the focused track, or from the selection when it includes the focus. The shared
`FieldInput` handles caret and selection gestures, keys,
clipboard, the edit menu and its deadlines. Remapped names in custom scripts have no raw edit target.
Delete on the empty mixed-value placeholder arms removal and shows “Clear on Enter”.
Only that explicit choice or a changed draft submitted with Enter queues a write.
Both window teardown and shim quit release captured handles. Escape, a press outside, focus loss, and a structural
playlist or selection change release the captured handles. Reloading also ends the edit if its
row becomes folded or leaves the viewport. The editor shows the distinct handle
count for a batch (D-187, D-189). The shim checks the local path at open and submit (D-189).
The Properties Dialog's Multivalue fields setting controls which drafts split at semicolons.
Other fields can be edited here when every target holds at most one value (D-188).
A field-only filter goes to `metadb_io_v2::update_info_async`.
Foobar2000 handles current file permissions and writes on its updater thread, then reports
the resulting metadata event to the playlist.

**Playlist boundaries** (D-276). Header moves rotate the drawn columns and leave excess
text scripts behind the first sixteen. Columns and view text have separate 64 KiB
limits. A view longer than the initial 8 KiB read gets a second read. Beyond the limit,
the app warns and leaves the stored view intact. A completed current group build sends
the same event on success or failure. A stale generation sends none.

**Groups** (D-059, D-060, D-190 to D-193). The column header and layout menus share
the Group by choices. Artist / album is the default. Artist, then album has one
artist header and an album header for each album, with art at the album level.
Album, then disc keeps art at the album level and shows subheaders for albums
split into several disc runs. A blank key suppresses its header. A view with
no visible groups uses the flat list.

Custom grouping edits a separate key and header script for each level. Tracks
with equal adjacent keys share a run. Empty header scripts use their key text,
and an empty subgroup key leaves one level. Applying stores the scripts in
the existing view configuration. The draft uses one toolkit FieldInput per
field and is seeded from the current preset until a custom configuration has
been saved. The form owns input, hides hosted panes, and rejects drafts longer
than 400 UTF-8 bytes per script. All four fields keep their complete drafts
while the limit is exceeded. Headers and covers use separate cached keys when custom label text
or repeated album names could otherwise combine cover entries.

The shim evaluates both grouping scripts against the same metadata read.
A change in either key starts a run. The returned flags say whether it starts a
top-level group and whether either key is empty. Foobar2000 formats metadata
in batches with the existing fallback for older versions. Above 2,000 items
the work uses the existing abortable worker and generation checks. A failed
subgroup script behaves like empty subgroup keys. The view uses flat rows
while rebuilding after a key, structure or metadata change. Metadata callbacks
do not name specific fields, and custom scripts can use any field. Reuse folds
after a metadata rebuild only when the new map has the same runs (D-195).
Grouping is event-driven.

A header's disclosure toggles its body. The header text keeps selection and
double-click playback behaviour. Left and Right fold or unfold around the
focused track and keep the affected header in view. Show Now Playing opens
enclosing folds. Ordinary focus and playback-follow reveals use the visible
header for a hidden track.
Closing a parent keeps child folds for when the parent reopens. Fold state
follows the current run structure and resets after switching playlists,
reordering, inserting or removing tracks, or changing grouping keys.

RowMap holds visible row offsets and cover padding per run. Toggling
recomputes offsets once. Hit testing and painting look up visible runs by
binary search, skipping collapsed rows. Visible tracks use contiguous
selection reads. Folded ranges use a cached packed selection snapshot, read
in one SDK enumeration when a folded header needs it after a selection or
structural change. A failed read leaves the mask missing, so the next load
can retry. The snapshot also identifies a sole selection when all visible
stops are folded (D-197, D-248). Formatting and cover requests happen before
painting, at load or reveal time.
**Installing a new map** keeps the item represented by the top row in view.
An initial group map shows the group header when the top item starts a group.
A structural or metadata rebuild remembers the top track's pixel offset through
the flat view, including when the scroll limit clamps that temporary view. If
the user scrolls while groups build, take the anchor from the new viewport (D-247).

**Virtualised.** `load(rect)` asks for the item count, the focus and the playing item, then for the
selection of the items whose rows a view of `rect` shows — `visible_rows` turns the scroll offset
and the height into a `(first, count)` window of rows (19 at 1100x700), and the row map turns that
into visible item ranges and their headers. Only those are formatted: one
`pl_format_row` call per new item with the visible column scripts and one `pl_group_text` per new header.
Each cache is trimmed against a 256-entry limit, so scrolling back costs no host
call; each map is trimmed *before* a window is formatted, keeping the rows about to be drawn, so a
long scroll never blanks the rows on screen. A row the host could not answer is kept blank and not
asked for again until the playlist changes. If the selection read's item count differs from
`pl_count`'s, the count is taken from it and the groups are asked for again. `MDP_EV_PLAYLIST`
(items added, removed, reordered, replaced, edited, playlist switched) throws the cells, headers and
groups away; `MDP_EV_GROUPS` re-reads the groups only; `MDP_EV_SELECTION` re-reads the selection
and focus. `App::resize` (a new size or DPI), `App::set_layout` and a tab that comes to the front
re-read at once, because each of them can bring a different window of rows into view or show the
playlist where it was not shown.

**The playing row, followed and shown** (D-050; `ui.rs`, `playlist.rs`). A new track brings its row
into view only where the user would expect it. `MDP_EV_NEW_TRACK` alone counts (an info change is
its own event, `MDP_EV_TRACK_INFO`), the item must differ from `last_followed` — the item the last
new-track event was about, cleared by `MDP_EV_STOP` and by a structural `MDP_EV_PLAYLIST`, so a
repeat of the item, a restart, a removal above it or a playlist switch are each answered right — the
app must not be holding the view (`view_held`: a row or tab drag, the scrollbar's thumb, a drop
marker, a name being typed, Layout Editing Mode), and either the row that played before was whole on
screen (`prev_playing`, kept across a stop) or foobar2000's own "cursor follows playback"
(`mdp_host_cfg_cursor_follows`) is on. `reveal_playing` scrolls the least that brings the row whole,
as a key's move does. `show_now_playing` queues `Action::ShowNowPlaying`: the playing playlist
becomes the active one — nothing at all while the view is held — then `show_playing_row` re-reads
and centres the row (`centre_playing`) when it was not whole in view, leaving the view as it was
when it was; a playlist whose groups are still building on a worker keeps the request
(`show_playing_pending`) and answers it again, centred, on `MDP_EV_GROUPS`, while any scroll, a
press on a row or a held view drops it. The request is latched in `win.rs` (`PENDING_SHOW_NOW`,
`apply_show_now`), so one that arrives while the app is borrowed is applied on the next turn.

**Drawing.** Rows are `ROW_H` = 22 logical px. An item row: the playing row is filled with
`PLAYING` and marked with an `ACCENT` triangle in the Playing column, selected rows are tinted with
`ACCENT` at 16%, and the focused row carries a one-device-pixel `ACCENT` frame drawn inside the row
so the selection under it still shows. Each text cell is `Face::Ui` at 13 in `TEXT`, drawn inside
its own span's clip, so nothing spills into a neighbour; its width is measured once and kept beside
the text until the text is dropped or the Painter's scale changes, so a steady repaint measures
nothing, and a cell that does not fit is elided. A header row: the header text in `Face::Semibold`
at 13 from `PAD`, elided at the row's end, then a `LINE` hairline at the row's centre to the right
edge when at least 16 px are left; never filled, tinted or framed. Rows keep a 16 px gutter clear
when the scrollbar shows. `mdshared-ui`'s overlay scrollbar (`scroll::scrollbar`) is drawn in the
last 12 px while the rows are longer than the view, thin at rest and wider while hovered or
held. An empty playlist says "The active playlist is empty." centred in `MUTED`.

**Input.** A press on a row selects it and focuses it at once (`mark_selected` sets an overlay the
next `load` clears) and asks foobar2000 to match through `pl_select`, which clears the old
selection, selects that item, focuses it and makes foobar2000 show it; a double-click
(`WM_LBUTTONDBLCLK`) also sends `pl_play`, foobar2000's own default action for that item, unless
the pointer is on the scrollbar, which scrolls and plays nothing. A press on a header row selects
its album (`header_at`; Shift adds it, Ctrl toggles it) and a double click plays its first item
(D-086, below); `row_at` still answers the *item* at a point, none on a header. The wheel
moves three rows a notch. The scrollbar uses `scroll::BarPointer` (D-172). It preserves the
thumb's grab point and moves the playlist in f64 logical pixels. A track press moves one page
and repeats after 200 ms, then every 50 ms, while the pointer remains beyond the thumb in the
direction pressed. The Win32 loop arms a one-shot timer for that deadline. Release, capture
loss, deactivation or hiding ends the hold. A structural playlist event or a change in the
track or row count invalidates a grab. Once the updated rows are loaded, the playlist
rechecks the last idle pointer position against the current scrollbar. Deferred metadata-only
changes retain their classification unless a structural playlist event is pending (D-174).
A wheel scroll or playlist navigation key gives the
new offset priority over the old track target. The press stays held until release, with
repeat suspended for that press. Popup drawing clears underlying scrollbar hover. The
keyboard-opened palette clears it on open, including if it closes before a frame is drawn.
Each moved page or drag step formats the incoming
visible rows before repaint. The wheel and scrollbar both clamp at the ends.
Up, Down, Page Up/Down, Home and End move between visible tracks and collapsed
headers (D-199). A collapsed header represents its first track in foobar2000.
Expanded headers and pads count towards a page's height. A closed header is
one stop, including when every group is closed. The view scrolls the chosen
stop into view. Enter plays the focused track.
The list keys go to the playlist only after it has been clicked or scrolled (or after any press
inside it); a press anywhere else gives them back to foobar2000's shortcut manager. Ctrl and
Alt chords go to the shortcut manager first; the editing ones it leaves alone are mdplay's
(D-085, below). Shift with arrows, pages, Home/End or a click
extends the inclusive range from `sel_anchor` to the new focus (D-052); a Shift double-click
also selects without playing. `select_span` draws that range immediately and queues one
`Action::PlRange`. Structural changes or a focus move from foobar2000 drop the anchor, not a
callback reporting mdplay's own move. A key that only scrolls back to the focus reads the
selection of the rows it brings in, as a divider drag that resizes the playlist does.
A press on a divider still wins over the element inside its 5 px grab band, so a splitter
next to the playlist can be taken hold of.

**Events while the app is borrowed.** `win::event` reaches the app through `with_app`, which does
nothing while the app is already borrowed (a call back from the host inside one of the app's own
calls). `MDP_EV_PLAYLIST`, `MDP_EV_GROUPS`, `MDP_EV_SELECTION` and `MDP_EV_ART` that arrive then are latched.
Playlist metadata, focus and retryable art failures have separate bits. `sync_window`, which every event and every run of actions ends in, delivers them
through `deliver_latched`, playlist first, each once; still borrowed, they stay latched for the next
turn. So an `MDP_EV_GROUPS` that came at the wrong moment cannot leave the view without its headers.

Header dragging and the column form share the v1 model (D-180, D-181, D-279).
The draft owns its widths as text until Apply. It validates the whole model, including
title and sort expressions via the SDK compiler, and checks a serialization round trip.
An error selects its column and page. Escape, Close and outside clicks ask before
dropping a changed draft. Reset keeps unknown settings. Changing a sort
expression clears the old arrow. A repeated expression may need a fresh row load.

Rating occupies a text cell in the existing batched row call. Paint and hit testing
divide the same span into five. A release over the armed value queues a command for
one item. A playlist change, focus loss or capture loss cancels the press. Double
clicking a rating cannot play a row. The shim enumerates component filenames when
needed and builds the full context tree only for the explicit command. It checks the
complete enabled path and rejects ambiguity, truncation or absence.

**Editing** (D-085 to D-088; `ui/pledit.rs`, the shim's `mdp_host_pl_select_mod`, `_remove`,
`_copy`, `_can_paste`, `_paste`, `_undo`, `_queue`). *Keys:* win.rs sends a key `key_down` first
(the list keys, popups), then foobar2000's shortcuts (`mdp_host_key`), then `key_unclaimed`, which
asks `edit_keys`: with the list keys, no popup open at the key (`popup_at_key`), no row or tab
drag, rename or Layout Editing Mode, no tab strip holding the keyboard (`focused_strip`), a bare Delete queues `PlRemove(false)`, Ctrl+X `PlCopy(true)`,
Ctrl+C `PlCopy(false)`, Ctrl+V `PlPaste`, Ctrl+Z/Y `PlUndo`, Ctrl+A `PlSelectMod(0, n, Add, None)`.
A shortcut the user bound to one of them wins. `run_edit` is the one place both runners (win.rs's
`run_actions`, the tests' `apply_actions`) make the host call; `edit_done` turns a refusal into the
status bar note a refused sort uses (`sort_note`: locked against removing or adding, the
clipboard not set), cleared by the next press or structural playlist change. *In the shim:*
removal, crop and cut are `remove_selected` (`pure.h`): `playlist_undo_backup` then
`playlist_remove_selection`, after
`remove_plan` (nothing selected, or a crop of everything: nothing; `filter_remove`: -1 before
any undo step). Copy is `ole_interaction::create_dataobject` of the selected handles and
`OleSetClipboard` (no flush: the data object stays foobar2000's, as Default UI's and Columns UI's);
cut checks the lock first, then copies, then removes as one undo step. `can_paste` and `paste` read
`OleGetClipboard` and `ole_interaction::check_dataobject`; the paste goes through
`playlist_incoming_item_filter_v2::process_dropped_files_async` with the same completion as a file
drop (`insert_notify`, shared with `mdp_host_pl_add_paths`): found again by the playlist's GUID,
refused if locked against adds, one undo step, selected, the first focused, inserted at
`paste_at` (after the focus, the end without one). Undo and redo are
`activeplaylist_undo_restore`/`redo_restore`.
*Mouse:* in `mouse_down_mods`, a Ctrl press on an item goes to `ctrl_press` before the Shift
path: alone it toggles the item (`SelMode::Toggle`) and moves the focus and the anchor there;
with Shift it adds the range from the anchor (`SelMode::Add`), the anchor kept; neither starts a
row drag. A press on a header (`Playlist::header_at`, not on the scrollbar) goes to
`header_press`: the album replaces the selection (`Replace`), is added with Shift, toggled with
Ctrl; its first item is focused and becomes the anchor. A plain double click on a header plays its
first item (`header_double_click`). `mdp_host_pl_select_mod` is `select_playlist_mode` in `pure.h`:
one active playlist read, the range clamped, Toggle selecting the range when none of it is
selected and clearing it otherwise (libPPUI's `ToggleRangeSelection`), the focus set and shown, or
left for a negative focus. The view draws the change at once through its overlay, now an
`Overlay { first, count, focus, keep, on }`: `keep` false is the range as the whole selection (a
click, Shift), true the range drawn `on` or off over the selection as read (Ctrl, Shift on a
header, Select all); `is_sole_selection` answers false for a kept overlay. *Menu:*
`with_own_rows` puts Default UI's own rows above foobar2000's in the playlist's menu, in both
runners' `CtxOpen`: Play; Remove, Crop; Cut Ctrl+X, Copy Ctrl+C, Paste Ctrl+V (only while
`can_paste`); rules between (folded into `sep_before`). Their ids are `0xFFFF_FF00` and up, above
any id the shim answers; `choose_context` sends one of them to `own_command`, lets the shim's
menu go (`CtxClose`) and queues the edit. No rows when foobar2000 built none. *Queue:* the shim's
`playback_queue_callback` raises `MDP_EV_QUEUE` (latched like the others; the latch is a `u16` now
that it has nine kinds); `read_queue` (on that event and on a structural `MDP_EV_PLAYLIST`, never
on a paint, a load or a timer) asks `mdp_host_pl_queue` for the queue's entries in the active
playlist (`queue_marks` in `pure.h`) and keeps each item's first place
(`Playlist::set_queue`); `paint_item` draws the place plus one in the accent, semibold 11, centred
in the Playing column's span, unless the item is playing.

**Type-to-find** (D-035; `ui/find.rs`, `Playlist::find`). win.rs's `WM_CHAR` goes through
`typed`: `App::char_in` (popups, the menu bar, the Look dialog) first, then, if the key's
`WM_KEYDOWN` was not used (`KEY_TAKEN`), `App::find_char`. That needs the list keys, no popup,
no Layout Editing Mode and a printable character. `Find` keeps the letters and the last key's
time (the motion clock, moved by hand in tests); over `PAUSE` (1 s) the letters start again. A
new search or one repeated letter looks from the item after the focus, a longer one from the
focus. `Playlist::find(from, needle)` walks the items round from `from`: a row's cells from the
cache, else `pl_format_row` with the artist/album and title scripts only (not cached);
`starts_with` compares after leading spaces, both sides through `fold` (lower case, Turkish
i's as `i`, final sigma as sigma, the combining dot above dropped). A needle that found nothing is
kept in `Find::missed` with the item count; its extensions are answered without a walk until the
pause. The match goes through `select_row` and `reveal`, as an arrow key does. The menu bar's
keyboard mode (`bar_focus_key`) keeps OEM and numpad keys so their characters stay the bar's.

**Drag and drop** (D-036; `ui/rowdrag.rs`, `Playlist::insert_at`). A press on an item row starts
a `RowDrag` (the item, the press point, whether it was selected already); an unselected item is
selected at once, a selected one on a release with no drag. `mouse_move` hands the pointer to
`row_drag_move` after the scrollbar's drag: past `START` (4 px) the drag runs and each move sets
`Playlist::set_insert(insert_at(rect, y))`, an `Insert { to, line }`: the item the selection
would go before and the row whose top edge the marker is drawn on (`paint_moving`, inside the
list's clip, after the covers, over the selection band's width). `row_drop_at` gives no
`Insert` with the pointer outside the view; `row_scroll_zone` (over its columns, in the window)
is where the edge steps may run. `release` pushes
`Action::PlMove(to)` (`row_release`); Escape (`key_down`, which takes every key while `row_dragging`),
`cancel_drag`, `enter_edit` and a non-info `EV_PLAYLIST` or a selection `EV_SELECTION` (not
`EV_SELECTION_FOCUS`, the shim's value for a focus move; an event latched while the app was
borrowed is delivered with value 0, so a latched focus move would end a drag too, though nothing a
drag calls raises one) drop it; `char_in`, `find_char`,
`context_key`, `alt_tap` and `alt_char` do nothing during it. `reload_playlist`
calls `row_drag_mark`, so any scroll (the wheel, the edge steps) moves the marker. At an edge,
`edge_speed` gives rows a second; `row_drag_mark` starts the step clock and asks for a paint,
`paint` merges `row_drag_next` into `moving.next` so the window's one-shot frame timer comes, and
`frame_due` runs `row_drag_frame`, which scrolls by the time since the last step (at most 0.1 s);
with no view or a popup open it clears the clock and asks for no more frames. The shim's `mdp_host_pl_move_selection` reads the
selection mask, builds `move_order` (unselected before `to`, the selection, the rest) and calls
`activeplaylist_undo_backup` and `activeplaylist_reorder_items`, doing nothing for an order that
is unchanged or a playlist locked against reordering. Files: `create` calls `DragAcceptFiles`; `WM_DROPFILES` reads the names
(`read_drop`, `DragQueryFileW`, strict UTF-16) and the point, `DragFinish`es, then
`App::files_dropped` pushes `Action::PlAdd(paths, to)` with `to` from `insert_at` on the playlist
or `usize::MAX` (the end) elsewhere. `mdp_host_pl_add_paths` takes the names NUL-separated,
keeps the active playlist's GUID (`playlist_manager_v5`) and starts `process_locations_async`
with `op_flag_delay_ui`; its completion, inside its own try, finds the playlist again and, unless
it is locked against adds, inserts there (clamped to its length) with an undo backup, the items
selected and the first focused.

**Rows dragged out** (D-200, D-201, D-203 to D-205; `win/drag_out.rs`). A moving row drag that leaves the
mdplay surface hands off to `DoDragDrop`. A hosted child window can also be a destination.
The shim exports the selected tracks through `ole_interaction::create_dataobject`. The
default offer is Copy. Holding Shift at the handoff adds Move if the source allows removal.
Releasing Shift cancels a Move-capable drag because OLE's offered effects are fixed. Removing
the captured rows requires a Shift-held release and a successful, unambiguous Move. The shim
rechecks the source playlist by GUID, the positions and handles of all captured rows, and the
lock. During an accepted Shift release one exact insertion of the payload into the source
can shift those indices (D-277). Any other structural edit invalidates the snapshot and signals the driver,
even if an identical duplicate remains at an old index or another playlist is now active.

During OLE's main-thread message loop, mdplay leaves the Rust app unborrowed. The source's
callbacks and the modal driver catch panics. The modal scope owns cleanup of the source,
the held press and the host data object. A held handback transfers the payload to the row
drag for reuse. Escape and close can cancel until release. Once the target has accepted a
drop its reported effect stands. Close is reposted after cleanup. `WM_NCDESTROY` proceeds and discards a pending close, while the driver's OLE reference
keeps COM initialized until cleanup. Deactivation leaves the drag running. A selection change
keeps the captured payload and clears the local handback, which would use the new selection.
A handback over mdplay uses the point from the source and restores capture only if the drag
still exists and the button remains held.
The off-screen testbed bypasses the native OLE source loop, which reads physical pointer and
keyboard state. Headless tests deliver simulated OLE outcomes and re-entrant messages.

**A file drag over the window** (D-051; the same `ui/rowdrag.rs`). Windows tells a window nothing
of a drag over it until the drop (`WM_DROPFILES`) unless the window is OLE's drop target, so
`create` makes it one: `OleInitialize` (foobar2000's own usually did it already, which answers
S_FALSE and raises this thread's count as much as S_OK does, so `destroy` undoes one count for
the call), and `RegisterDragDrop` with a hand-written `IDropTarget` in `win.rs`, whose own
reference goes back once OLE holds one -- those two calls are all that app start gained. The
target probes foobar2000's native formats through `ole_interaction::check_dataobject`, with
`CF_HDROP` for filesystem drops, and sends the point to the window as `WM_DROP_OVER`; `DragLeave` sends
`WM_DROP_LEAVE`; `Drop` reads the names as `WM_DROPFILES`'s are (strict UTF-16, the medium released
at once) and sends `WM_DROP_FILES`. All of it is on the thread that owns the window, inside the
message loop the drag is running: foobar2000's own for a drag from Explorer, a hosted element's
when the drag started there, or a popup's. Each call runs under `catch_unwind` (D-007). OLE is
Native data goes through `playlist_incoming_item_filter_v2::process_dropped_files_async`,
preserving foobar2000 track and subsong identity. OLE is
told Copy only when the data object offers native items or `CF_HDROP`, the source allows a copy, and the app would
take the drop (the Look dialog, the palette and Layout Editing Mode refuse it), so the pointer's
cursor and the marker agree; an Enter or Over that answers `DROPEFFECT_NONE` sends the leave too, so
a marker an earlier moment of the drag showed never outlives a refusal, and a `Drop` that read no
names answers NONE and leaves, whatever Enter promised. `files_drag_over` puts `files_insert_at`'s
`Insert` into the playlist's one marker -- the row drag's, drawn by `paint_moving`'s
`paint_insert`, on an empty playlist too -- and `files_drag_leave`, a lost capture, entering Layout
Editing Mode and `files_dropped` take it away. A reload refreshes the marker at the last reported
client point. Both drop routes use `files_insert_at`, the same lookup used to draw the marker
(D-247). While the marker is there the view is
held for D-050's sake: `view_held` counts it, so a new track does not scroll the rows out from under
the pointer and a Show now playing is dropped until the drag is gone. Nothing runs while no drag is over the window: no
timer, no polling, and a move that keeps the same row edge asks for no repaint. A repaint is the
whole frame, as a row drag's marker already is: only the spectrum's pane and the seek bar's row
have a partial path. Should OLE not initialize on the thread (a multi-threaded apartment), no
marker is drawn, it is said in foobar2000's console, and `WM_DROPFILES` still adds the drop; both
are kept.

## Playlist tabs and the manager

The playlist rename and banner name fields enable field undo after setting and selecting the
initial name. Ctrl+Z and Ctrl+Y edit the name without undoing initialization (D-157). Accepting
an unchanged automatic tab title leaves it automatic without a layout undo step (D-161). This
check precedes override-length validation and clears a previous validation note (D-164).

D-037. `playlists.rs` keeps foobar2000's list as last read (`PlaylistInfo`: name, items, locks;
the active and playing index), a `stale` flag set by `invalidate` (`MDP_EV_PLAYLISTS`,
`MDP_EV_NEW_TRACK`, `MDP_EV_STOP`) and read by `load` from `read_state` before the playlist is
reloaded, and the geometry of both views: tabs (`tab_w`, `tab_rect`, `tab_at`, `tab_gap_at`,
`scroll_strip`, `reveal_tab`) and manager rows (`row_rect`, `row_at`, `row_gap_at`,
`scroll_list`, `reveal_row`); `move_to` drops a move to its own place. Pure, tested without a
window (`playlists/tests.rs`).

`ui/pltabs.rs` is the window's part. `strip_split` takes the strip (`layout::TAB_H`) off the top
of the playlist element when `strip_shown` (two playlists or more; one too with the layout menu's
"Hide tabs with one playlist" off, D-132: `Playlists::set_hide_single`, saved as the view's
`single-tab show`, `App::set_hide_single_tab`); `playlist_rect` is what is left. `sync_playlists`
loads, and when the names or their order changed closes the tabs' menu and forgets the press,
the right and middle presses, the rename and the drop target; it reveals the active tab and
row, and reloads the view when the strip came or went (its rows moved, and a removal may bring
no other event). The late-registration fallback delivers `MDP_EV_PLAYLISTS` before `MDP_EV_PLAYLIST` for the same
reason. A rename is committed when another playlist made active scrolls the strip, and a press
outside its visible part (`shown`) is not the field's. `MDP_EV_PLAYLISTS` runs it
alone; other events through `refresh`. Input: `pls_mouse_down` (activate, start a press), `pls_drag_move`
(the gap inside the strip or the list, filtered by `move_to`; never started while the view's
`reorder_locked` is on, D-080), `pls_release` (`PlsMove` at the button-up position if reordering
is still unlocked, D-202),
`middle_down`/`middle_up` (`PlsRemove` on the same playlist), `pls_double_click` (rename, or
create on the empty part), `pls_wheel`, `pls_right_down`/`pls_right_up` and `open_pls_menu`
(queues `PlsMenu`; the menu itself is below), `run_pls_menu`. The rename (`Rename`: the index, the field, its shared `FieldInput`
and the `FieldArea` last drawn, D-053) takes a left press anywhere in its box (`rename_press`:
the caret by the shaped text, Shift, a press in the padding at the nearer end, the input's own
count of clicks, so a double click selects a word and a triple one the name), a held press's
moves wherever the pointer is (`rename_drag_move`) and its release (`rename_release`); a drag held
past an end scrolls on frames (`rename_next`, `rename_frame`), and `cancel_drag` lets go of it
(`rename_let_go`). `FieldInput::secondary_press` opens the shared edit menu without
losing a selection; Shift+F10 and the Menu key open it at the caret. `FieldInput` takes the
menu's input first; Escape or an outside press dismisses it without ending the rename.
The rename takes keys and characters before anything but the Look dialog and palette;
bare F10 and Alt chords commit it and go on
to their usual handlers (`rename_key` returns false, `alt_char` commits too). It commits on a
press outside, Alt, a right press, the wheel and deactivation, is cancelled by Layout Editing
Mode, and is drawn clipped to its strip or list (`rename_rect` gives both), its tab or row
revealed at the start. An exact unchanged host name stays unchanged even if it has surrounding
whitespace; new names are trimmed (D-236). A right or middle press (`pls_right`, `pls_middle`) keeps `mouse_move`
from calling `cancel_drag` until its release, and `mouse_leave` forgets it. A row drag (`ui/rowdrag.rs`)
asks `pls_drop_at` for another playlist under the pointer that takes adds; with one, the row line
is hidden and the release pushes `PlsSend`.

Painting: `paint_strip` draws the layout's tab style (the hover shade `pls-tab-hover`, the
sliding indicator `pls-tab-on`, the accent-tinted drop target, the playing triangle, the name
clipped, a padlock (`paint_lock`) at the end of a tab whose playlist carries `PLS_LOCKED`, the gap
line); `paint_list` draws rows as the playlist view does (hover, the active one selected, the drop
target, the count muted right, the padlock before it); `tab_label` and `list_label` leave the
padlock its `LOCK_ROOM`, for the tooltips too. The rename field is painted over the layout, and
its toolkit menu is drawn last, outside the strip or row's clip.

### The right-click menu (D-080)

**What Default UI offers**, read from foobar2000 2.26.3's Default UI in a testbed on a hidden
desktop (each popup's `HMENU` read through `MN_GETHMENU`; the reading script is not kept):

- A tab: Rename playlist, Remove playlist, Add new playlist | Move left, Move right (greyed at the
  ends) | Save all playlists..., Save playlist... (only when the playlist has items), Load
  playlist..., Restore ▸ (only while foobar2000 keeps removed playlists: their names, a rule,
  Clear history) | Lock reordering (a check; Default UI's tab control setting: tabs are not
  dragged) | `"<name>" contents` ▸ (only with items).
- The strip right of the tabs: Add new playlist | Save all playlists..., Load playlist...,
  Restore ▸ | Lock reordering.
- A manager row: Activate, Rename, Remove, Create new | Cut, Copy, Paste (playlists through the
  clipboard), Restore ▸ | Contents ▸. Below the rows the same, acting on the manager's selection.
- Where each comes from: Rename, Remove, Add/Create, Move, Activate are `playlist_manager`
  calls; Save playlist... is the context command "Save as playlist..." over the playlist's items;
  Save all playlists... and Load playlist... are the core's File menu commands
  (`standard_commands`); Restore is `playlist_manager_v3`'s recycler (`recycler_get_name`,
  `recycler_restore`, `recycler_purge`), filled by every removal, `remove_playlist_user` included;
  "contents" is `contextmenu_manager::init_context_ex(items, flags, caller_playlist_manager)` over
  every item of the playlist, so every `contextmenu_item` that answers that caller is in it: the
  core's (Play only for a single item, Add to playback queue, Open containing folder, Tagging,
  File Operations, Convert, Utilities, ReplayGain, Properties) and other components' (foo_librespot's
  "Detach from Spotify" asks for exactly that caller). The SDK has no other service for a
  playlist's menu: no playlist-switcher menu interface, and `playlist_lock` has no menu of its own.
- **Locks.** foobar2000 has no "lock this playlist" command. A lock is a component's
  `playlist_lock` (`playlist_lock_install`): an autoplaylist's, foo_librespot's "Synced with
  Spotify"; it is offered and removed by its component's own commands, which reach the menu
  through "contents". The only "lock" item Default UI has is Lock reordering. Not seen: what
  Default UI adds for a locked playlist (no component in the testbed installs one).

**mdplay's menu** follows it (`pltabs.rs`, `pls_menu_level`): a tab's and the strip's rows as
above in that order, with foobar2000's automatic access keys, Lock reordering's fixed to K
(`Node::access`, placed before the automatic ones by `ctxmenu::auto_access_with`); a manager
row's Activate, Rename, Remove, Create new, Restore ▸, then Lock reordering (one
setting for the strip and the manager) and Contents ▸, Activate/Rename/Remove greyed below the
rows. A playlist with a lock gets a checked row `Locked: <the lock's name>` (`Locked` when
the name cannot be read) that asks the lock to show its own interface (`playlist_lock::show_ui`). Left out: the manager's Cut, Copy and
Paste of playlists. New is made after the playlist the menu was opened on, at the end from the
empty part.

How it opens: the right release queues `Action::PlsMenu(PlsMenuAsk)`: the point, the strip or
the manager, the playlist's index and name and `Playlists::edits` (a count of reads that changed
the names or their order). `run_actions` (win.rs, and `apply_actions` in the tests) delivers
latched events, calls `host::pls_menu_read_for` with the app unborrowed (`None`, nothing built,
when foobar2000's playlist at that index has another name; else it builds the contents menu,
which runs other components' code, and reads the lock's name and up to 64 removed playlists),
then `show_pls_menu`, which refuses when the edit count or the name no longer match, builds the
level, and keeps `PlsMenu { target, strip, contents, recycled }` in
`pls_menu`. The contents menu lives in the shim's one kept slot under its generation: its rows'
ids carry `CMD_CONTENTS` (bit 31) and run as `CtxRun`; closing the menu, choosing one of mdplay's
rows, or another menu taking its place (`forget_pls_menu`) queues `CtxClose`; rows that do not
make a menu are let go of at once. mdplay's own rows queue `PlsActivate`, `PlsCreate`,
`PlsRemove`, `PlsMove(i, i - 1)`/`PlsMove(i, i + 2)`, `PlsSave`, `PlsSaveAll`, `PlsLoad`,
`PlsRestore(id)` (by foobar2000's recycler id, not its place), `PlsRecycledClear`,
`PlsLockShow`; the dialogs and the lock's interface release mdplay's mouse capture first, as any
third-party command does. Lock reordering is `View::reorder_locked` (the playlist view's stored
text, key `playlists-order`), saved at once with `view_set`; Move left and Move right are greyed
and refused while it is on. `MenuKey::Playlists(gen)` is still its entrance. Any other menu put in
`ctx` (`show_context_menu`, `show_bar_menu`, the pane's, the header's, the toolbar's) clears
`pls_menu`, so its choice is never routed to `run_pls_menu`.

The shim (`host.cpp`): `mdp_host_pls_*` over `playlist_manager`. `locks` answers
`pure.h`'s `pls_lock_bits`: what the lock refuses, and `MDP_PLS_LOCKED` whenever one is present.
`pls_ctx_build` builds the contents menu into the slot `ctx_build` uses (both now share
`ctx_keep`); `pls_lock_name`, `pls_lock_show`, `pls_recycled_count`/`pls_recycled`/`pls_restore`/
`pls_recycled_clear`, `pls_save`, `pls_save_all` and `pls_load` are the menu's. `create` uses
`create_playlist_autoname` and activates it; `rename` refuses an empty or unchanged name and a
locked playlist; `remove` is `remove_playlist_user`; `move` builds a `move_order` and calls
`reorder`; `send` copies the active playlist's selection to the target's end
(`playlist_undo_backup`, the old selection cleared, the copies selected and the first focused),
refused when the target is locked against adds. `mdplay_playlists_callback` posts
`MDP_EV_PLAYLISTS`.

## The album art column

D-021. Code: `ui-rs/src/art.rs` (decode, fit, the cache), `playlist.rs` (`art_step`, `paint_cover`),
`playlist/rows.rs` (`Row::Pad`), `component/src/host.cpp` (the fetch) and `pure.h` (its queue).

**Where it is.** A grouped view whose width holds both the 100 px column and the five columns'
minimums (`columns_min`) puts the column at the left; header rows still span the whole width, item
and pad rows start their cells at 100 px. The cover is 88 px square (`ART_SIZE`), 6 px in
(`ART_PAD`), drawn from the album's first item row down, letterboxed when it is not square. Its size
is the look's `art-column` (D-076): Hidden, 64, 88 (the default) or 128 from the layout menu on the
playlist's pane, any of 32 to 256 from a look file; `Playlist::set_art_side` maps the groups again,
since the pad rows follow the column's height (`art_rows`). A cover is drawn with `art::contain`, so
one smaller than the square is scaled up (D-078). Every
group is at least `1 + ART_ROWS` rows (5 rows of 22 px hold 6 + 88 + 6): an album shorter than that
gets `Row::Pad` rows after its tracks. `RowMap::grouped(count, starts, min_rows)` keeps one first
row per group, so a row lookup stays a binary search; `min_rows` 0 is the map without art, exactly
as before. A pad row is no item: a click or right press there selects nothing (the right press
opens the empty selection's menu), and the keys and scroll limit count it as a row. The playing
triangle sits at the cells' left edge, so it never lands on the cover. A cover is skipped if its
square is not wholly inside the list horizontally; vertically it is cut at the list's top and bottom
by cropping the thumbnail's own rows, since the shared `Bitmap::image` writes into the frame and
ignores the painter's clip.

**Asking.** After each load, `art_step` looks at the groups on screen and, for each whose key (the
header text) the cache does not hold at the current device size, calls `mdp_host_art_request(first
item, ART_SIZE x scale)`: at most 8 per load, each key asked once. A new scale (`set_scale`, on a
DPI change) makes the next load ask again at the new size; what is held draws scaled meanwhile.

**The shim's job.** Requests made before host initialization completes keep their
pending IDs. Once ready, the shim rejects standard network transport schemes before
testing extractor claims. Local items use `album_art_manager_v2`. A remote or
unrecognized item goes directly to the first registered extractor whose
`is_our_path` accepts it. A remote owner takes precedence when multiple filesystems
claim a private path. An unclaimed item receives immediate no art. The column caches
that answer and both art panes show their usual note (D-021.6).

The queue holds 16 waiting IDs and favours the newest eligible request. Each worker owns
an abort callback. After three seconds the foreground slot becomes available and its
original request remains pending. Up to three workers can be live, with at most two for
one path and at most two for all non-local sources combined. A request that cannot acquire a
lease stays queued. Even a cancelled worker wakes the queue when it finishes.

The main thread installs results by request ID and attempt token. A one-shot 60-second SDK
timer checks a weak reference to the reply. As long as the worker or a queued delivery owns
it, the request stays valid. Subsequent result reads can detect a later abandoned reply.
Abandonment, extractor errors and unusable images return a retryable failure. All art timers
share the D-007 exception guard. A pane accepting a newer answer
discards older outstanding answers for that track. Only a real not-found for every
requested kind can install Missing. A real startup miss can
receive one delayed reread. The worker opens the extractor for the item,
queries `cover_front` under an abort, and hands the bytes to the Rust export `mdp_ui_art_decode`,
which runs on that thread, touches nothing of the app, and is under `catch_unwind`. The result is
moved to the main thread with `fb2k::inMainThread` and stored by ID. `MDP_EV_ART` normally
refreshes the view. For a retryable failure its distinct latched value drains pending results
without starting a new load. The column and panes remember failed lookups across playback
ticks. A change of scroll position, size, track or playlist, or regaining focus, allows a retry.
`mdp_host_art_take(id, buf, cap, &w, &h)` answers 1 (a thumbnail, removed), 0 (no art,
removed), -1 (unknown), -2 (running), -3 (buffer too small, kept) or -4 (failed, removed).
`mdp_host_art_cancel_all` signals live workers and drops timers and IDs before mdplay
delegates Exit and during teardown. Workers also subscribe to the core shutdown signal while
inside the extractor. The queue and the results table are in `pure.h`, tested by `pure_test.cpp`.

**Decoding.** `art::decode(bytes, size)`: JPEG by `zune-jpeg` (one or three channels widened to
RGBA), PNG by the shared `decode_png_rgba`, anything else no art. Over 16 MiB of bytes or 4096x4096
pixels is no art; a JPEG's size is checked from its header before any pixel is decoded, a PNG's
by the shared decoder. `fit` keeps the aspect and
never enlarges the thumbnail (a cover smaller than the square is scaled up when drawn, D-078); `scale_area` is a box filter over premultiplied alpha, so transparent pixels add no
colour.

**The cache.** `ArtCache` is keyed by the header text and holds an entry per key: asked (with the id
and size), a thumbnail, or missing (no art; not asked again while the entry is held). On `MDP_EV_ART` the UI
polls every asked id; `take_finished` installs what is done and repaints only when one of them is on
screen. Entries are evicted least recently drawn first past 4 MiB of thumbnails (about 130 covers at 100%), or past what the albums on screen and three more take at the column's device size when that is more (D-079),
or past `CACHE_ENTRIES` entries, since a missing one costs no bytes.
Nothing is stored across restarts. `mark_stale` (on the window's activation, D-077) makes every key
held wanted again: drawn as it is, asked again when next on screen, its answer replacing it (a
`Missing` replacing an `Art` gives its bytes back).

**The viewer (D-120).** A double click inside an album's drawn cover (`Playlist::cover_at`: the
fitted picture in the art column, cut at the album's rows) queues `Action::ArtView(Item(first
item))`; `run_actions` lets go of the mouse and calls `mdp_host_art_view_item(item, front)`, which
opens foobar2000's own picture viewer (`fb2k::imageViewer::load_and_show`) on the main window. It
does not play the row beside it; a double click elsewhere on the row still does.

## The Album art and Now playing panes

D-076 to D-079, D-120. Code: `ui-rs/src/ui/panes.rs` (state, reads, menus, paint), its tests in
`ui/panes_tests.rs` and `ui/art_tests.rs` (the kinds and the viewer); `art.rs` (`contain`,
`ArtCache::mark_stale`, its budget); the shim's `mdp_host_art_request_track`,
`mdp_host_art_request_track_kind`, `mdp_host_art_take_kind` and `mdp_host_art_view_*` in `host.cpp`,
`art_kind_order` in `pure.h`.

**State.** `Panes` holds three `TrackArt`s: the playing track's at the Album art pane's size (also
the accent's when nothing else gives one), the playing track's at the Now playing pane's size, and
the focused one's; plus the Album art pane's subject and caption and the Now playing pane's five
lines. A `TrackArt` knows the track it is about now (`album<tab>path|subsong`), the last answer
(`Held`: the shared `Picture` owning the only copy of the pixels, the accent read when it came, a
sum of the bytes) and the track it was for, the jobs on their way, whether a re-read is due and
whether a pane wants its pixels (when none does they are let go, the accent kept). `shown()` is the
cover, "no art", or nothing yet; the last cover stays while the next track's is on its way only for
the same album. A smaller answer than the cover held for the track is dropped unless it answers a
re-read; one with the same bytes changes nothing (D-079).

**Reading.** `panes_read` runs in `read_state` after every foobar2000 event but the timer's tick:
the playing key, and for each pane that shows its subject (`art-pane`: the playing track, else the
focused item; or the focused item always), key and caption, or its lines; a hidden pane is marked
stale and read by the next load once it shows. `panes_ask` runs in every playlist load (events,
resizes, tab and tree changes): it asks each `TrackArt` for a cover at the size its pane draws it,
in 64 px device steps up to 512, and a 64 px one for the accent when no pane shows the playing
cover, the art column has none and is not fetching it. `MDP_EV_ART` takes the answers
(`panes_art_finished`); `MDP_EV_NEW_TRACK`, and the window's activation after 5 s away
(`focus_changed`), ask again for the same track (D-077, D-079). `MDP_EV_TIME` reads the Now playing
pane's stream and time lines while it shows, the window is not minimized and a track plays
(`panes_time`).

**Drawing.** `paint_art`: the bars' tone (so the backdrop frosts it), a square 16 px in at the top
holding the cover (`art::contain`, the look's corners plus 2, the prototype's shadow), the album and
artist under it when the pane is tall enough; a field with a note for "no art", the note and "No
track" with no subject. `paint_now`: the page, a 110 px cover 14 px down and 16 in (dropped when the
text would have under 140 px), then the five lines at 17 semibold, 13, and three of 12 muted, each
elided; "Nothing playing" when stopped.

**Kinds of picture (D-120).** Each `TrackArt` has a kind wanted (the Album art pane's
`art-kind` for its subject, the front for the accent's and the Now playing pane's) and remembers the
kind its answer was asked for (`held_asked`) and the kind it shows (`Held::kind`); a held answer for
another kind is asked again, and drawn meanwhile. The front is asked as before
(`mdp_host_art_request_track`); another kind with `mdp_host_art_request_track_kind(which, size,
kind, 0)`, which the worker answers with the first of that kind and the front that it finds and
decodes (`art_first_shown`: a found picture that does not decode is passed over). A left press on
the pane (`pane_left_down`) or the wheel (`pane_wheel`, whose turns add up in `art_wheel` to one
cycle per whole notch of 120, so a touchpad's small turns do not cycle at each) marks a cycle: the
next `ask` sends step 1 or -1 from the kind after the one shown (`shown_kind`: the kind of the
picture held for this track, else the front), the worker tries all four from there and answers the
first found; the answer's kind is the choice, written to the look (`panes_art_finished`). A cycle
the shim refused or lost stays pending for the next view load. A retryable art failure drains
results and leaves that load to a later event. A job carries its kind and step. The pane drops
an answer for a kind it no longer wants, and a
kind chosen from the menu marks a cycle on its way unwanted (`cancel_cycle`). Only a front cover
gives the accent: while the pane holds another kind of the playing track (not merely chose one: a
front shown in its place gives the accent itself) and nothing else gives one, `now_art` asks a 64
px front for it, once that answer is in. A double click's first press cycles; the second
(`pane_double_click`, with `art_second_press` set only around its `mouse_down_mods` so that press
does not cycle again) restores the choice from before the first press (`art_click`, which any other
press forgets), marks an unanswered cycle unwanted (`cancel_cycle`), and queues
`Action::ArtView(Track(subject, kind shown))` for foobar2000's viewer.

**Menus.** A right click on the Album art pane opens its own menu (`pane_menu`, a cascade in `ctx`
like the toolbar's): Front cover, Back cover, Disc and Artist (D-120), then the playing track
(selected when stopped) or the selected track, each chosen one with the radio dot (D-063); tooltips stay quiet while it is open, as for any menu. The layout menu
adds, before Undo, "Album art shows" on that pane and "Album art column" (Hidden, Small 64, Medium
88, Large 128, radio dots) on the playlist's, after its "Group by" (D-059). Both write the look and
save it (`pane_command`). A pane hidden from ☰ Panes (D-071) is hidden like one behind another
tab: its track is marked stale and read when it shows again.

## ListenBrainz

The optional `listenbrainz` element has no default slot. After `MDP_EV_READY`, a
visible Profile uses the public user's count and either recent listens or one
ranking and range. Playing keeps the title and album locally. For online details
use the first valid tagged ID or a unique exact artist name. Resolve ties with
matching release or recording credits. A separate opt-in allows
a linked English Wikipedia introduction. User names stay local to the profile
settings and go to ListenBrainz only for Profile. A Look in progress defers requests.

`ui/listening.rs` owns the active request and scroll position. Visibility, tab,
view and track changes retire obsolete work. A worker posts the existing completion
event. No timer polls the service. Refresh bypasses public cache reads.
`listening.rs` bounds JSON at 1 MiB and uses the shared admission gate. MusicBrainz
requests share the artwork clock. The HTTP shim's optional four integers report
status, remaining requests, reset delay and Retry-After. A long wait leaves the
deadline in place and returns unavailable. Normal replies last 15 minutes, explicit
misses one day, with an 8 MiB limit under `%TEMP%\mdplay\listenbrainz`.

D-281 limits the exception to the two artist lists. The masked token is
stored through DPAPI for the Windows user and read when first needed (D-282). The
worker passes a validated artist ID and list index to the shim. WinHTTP connects to a
fixed HTTPS host with redirects disabled. An abort closes the request, which ends a
blocked call.
Only these responses allow 4 MiB. Keep the three displayed rows per list for a
day and hold failures in memory for ten minutes. A 401 blocks both lists until
the token changes. Public requests never receive a credential.

The article button checks the HTTPS English Wikipedia article address on release
and again before ShellExecute. Love and Unlove use the same single-handle command
path as Rating, with the playing item in place of a playlist row.

## Lyrics

D-272 to D-275. The optional `lyrics` slot uses the existing layout catalogue. The shipped
tree stays the same. `ui/lyrics.rs` owns selection, the pane menu and scroll state.
`lyrics.rs` reads local files and parses the text. `lyrics/online.rs` implements LRCLIB v1.

**Lifecycle.** The shim's deferred post-init callback raises `MDP_EV_READY` (20). Only then
can a visible Lyrics slot snapshot the playing item's identity, artist, title, album, duration
and multiline tags. The core runs the owned job through `mdp_host_start_work` and
`mdp_ui_work` under a panic guard. Source work is serialized by a worker-only mutex.
A new request has its own reply slot and live flag. A track change, hiding the pane or
changing the switch retires the old slot and aborts a running GET. `MDP_EV_LYRICS` (19)
on the main thread drains only the current slot. Both notifications can be latched.

**Sources.** A flat profile index records the normalized halves at each possible dash.
The worker checks folder modification time on lookup, rebuilds on a miss and prefers
LRC to TXT. Ambiguity passes the track to tags. A return to the window after five seconds
rechecks automatic results without clearing the text. Equal answers keep the view. A manual
choice lasts until a different track or an explicit lookup. Connection failures leave
the previous result and show a failure note. UTF-8 with or without BOM, UTF-16LE and the Windows legacy
code page are supported. A file or response is limited to 1 MiB. A parsed song holds
at most 20,000 rows and 2 MiB of expanded text. Unstamped text stays with its preceding
cue and timed empty rows clear the highlight. The saved source retains its original
timestamps. User offsets live in a separate host configuration string, up to 4,096
entries keyed by a hash of the playing identity and metadata.

**Online.** The Advanced toggle is stored only in the profile. Presets cannot grant
consent. Automatic lookup needs artist, title and a known duration. It checks the cache,
tries `/api/get` with the album and length when supported and falls back to `/api/search`
by artist and title. Search online goes straight to search. Both responses require matching
normalized artist and title and at most three seconds' difference. The pane menu shows
matching alternatives. A manual choice replaces the automatic cache entry. Results
and one-day misses live under
`%TEMP%\mdplay\lyrics`. The worker evicts old entries first. Missing cache files are
ordinary misses. Only the explicit Save command writes the profile's lyrics folder.
A new file uses exclusive creation. Replacing one requires a second menu choice naming
the destination and writes a temporary file alongside it before renaming.

Look for exact names before trying the same Windows substitutions as Save.
Track information notifications compare the current identity, lookup tags and
switch. A worker panic delivers a failure answer to the active generation.

**Artwork.** The `lyrics` slot is labelled Artwork and lyrics. `ui/gallery.rs` takes one
exact kind at a time through the existing art queue. Internal size zero requests the
original instead of a thumbnail. Only this pane uses the 1024 px worker decode. The
playlist and the other panes keep their 512 px maximum. The slideshow holds originals,
16 px comparison samples and at most two display pictures. A ten-second deadline joins
the frame clock only during visible, unpaused playback with multiple pictures. The
animator follows the Look policy. Track changes and hiding retire jobs and pictures.

`artwork.rs` matches normalized artist and album, keeps online portraits after album
covers and reads and writes a 200 MiB temporary cache. Positive entries hold the
original with a checksum. Cache directories hold at most 512 managed files each.
Try CAA front-1200 first. Empty searches and all-404 candidates last a day.
After a MusicBrainz 503, retry once respecting Retry-After. Suppress a repeated
503 for five minutes. Probes allocate no original buffer until the exact byte
count is known. Retry one evicted or failed extraction per kind. `network.rs` validates
image authorities and serializes each service's requests. The SDK bridge admits two
GETs across all panes and checks each borrowed live flag under the cancellation lock.
Saving checks a local playing handle and requires explicit confirmation to replace
the file for the front cover captured by the menu. The profile stores switches and overlay visibility
separately from presets.

**View.** The cover stays bright with lyrics off or missing. With text it is drawn
at 17% opacity. The painter wraps each row in logical pixels, caching its line ranges
until width or DPI changes. The seek bar's `shown_position` selects a line and the next
deadline. A seek forces a new sample. Pause and hiding disarm the deadline. A wheel
turn or a `BarPointer` drag or page defers following for five seconds. The existing
animator drives `SmoothScroll` between positions. Plain mode has no playback deadline.

## The right-click menu

foobar2000's own menu for the playlist's selection, drawn by mdplay (D-020). Three parts.

**The shim** (`host.cpp`, arithmetic in `pure.h`). `mdp_host_pl_context_select(first, count)` makes
the selection a right press makes (`ctx_select_plan`: count 0 clears; an invalid or overflowing
range does nothing; an all-selected range keeps the selection; otherwise it becomes the range;
`first` takes the focus). `mdp_host_ctx_build(view, &gen)` releases any kept menu, takes a new
generation (never 0), runs `contextmenu_manager::init_context_playlist` with the reduced or full
view and shortcuts, and flattens the tree with `ctx_flatten` into depth-first rows (kind, depth,
flags, id, label cut at 511 bytes on a character boundary), at most 4096 rows and depth 16, with a
console line when cut. The manager and rows are kept until `mdp_host_ctx_run`, `mdp_host_ctx_close`
with the same generation, the next build or shutdown. `ctx_run` checks the generation, copies the
manager, releases the globals, then calls `find_by_id` and the node's `execute` inside the shim's
`try`. `on_items_modified` now sends `MDP_EV_PLAYLIST` with value 1 (info only); every other
playlist change sends 0.

**The cascade** (`ui-rs/src/ctxmenu.rs`, pure). `tree` turns the rows into nested `Level`s,
refusing a malformed list (a first row below the top, a jump of two depths, children under a
command or separator); separators become a rule on the next item, and edge or doubled ones are
dropped. A tab in a name splits it into the label and its shortcut hint. Access keys follow
foobar2000's `win32_auto_mnemonics` over the `&`-escaped labels of each level. `Cascade` holds one
mdshared `Menu<usize>` per open level: the top level hangs from the pointer and flips left or up
once if the window's edge pushes it; a radio row is the toolkit's radio item (`ctxmenu::marked`,
`Menu::new_marked`): chosen, a dot in the accent in the check column, not the check (D-063, D-090);
only a group (a run of radio rows a rule or another row ends) with a chosen row is made radio,
since the toolkit keeps the check column for any radio row, so a group with nothing chosen
reserves no column (`ctxmenu::radio_rows`); and a rebuilt level keeps each row's kind of mark; a submenu lines its first row up with its parent row on the
parent's right, or on its left when there is no room; the side is decided once, so a repaint
neither moves nor rebuilds a level and a scrolled level keeps its scroll. A popup row draws a right
arrow; an empty popup is disabled. The pointer lights rows in the deepest level under it; resting
on a popup row (or on any row while a child is open) sets a dwell that win.rs times; a click, Right,
Enter or an access key opens a submenu at once; Left and Esc close one level; Esc at the top closes
all. Underlines show when the menu was opened by the keyboard, and from the first key on.

**The app and the window.** `App::right_down` selects as above (marking the row at once) and arms;
`right_up` over the playlist queues `CtxOpen` with Shift from the message's `MK_SHIFT`. A right press
while a menu is open and outside it closes that menu and goes on as a new press, so the release
opens a new menu there; outside the playlist it only closes. The keyboard's `WM_CONTEXTMENU`
(`lp` = -1) opens at the focused row, revealed first, the full menu only with Shift+Menu key; one
with a point is converted to client pixels and treated as a click there if it is inside the client
area, else left to `DefWindowProc`. `run_actions` does the build (delivering latched events first),
the run (with the mouse capture released) and the close, with the app unborrowed; `sync_window`
drains actions queued outside any handler. The menu closes on a left press outside, Esc, losing
activation, `WM_CANCELMODE`, a frame press, `WM_ENTERSIZEMOVE`, a resize or scale change, a
selection change or a structural playlist change; an info-only playlist change (value 1) leaves it.
The dwell timer (id 2, the look's submenu delay with a 10 ms floor, D-031) is one-shot and
armed only while a row is rested on. Access keys arrive as `WM_CHAR`, so the layout's own
characters count. A key whose press closed a popup has its auto-repeat swallowed.

## The menu bar

foobar2000's main menu in the window (D-028). Three parts, sharing the right-click menu's.

**The shim** (`host.cpp`, flattening in `pure.h`). `mdp_host_mm_count` and `mdp_host_mm_title(i)`
answer the top-level menus: every `mainmenu_group_popup` whose parent is `guid_null`, sorted by
priority, read once per call (at most `MDP_MM_MAX` = 32). `mdp_host_mm_build(menu, view, &gen)`
releases any kept menu (a main menu or the playlist's), takes the next generation, instantiates
that group through `mainmenu_manager_v2`, generates its tree (`mm_flags`: shortcuts always,
default-hidden items only for the full view) and flattens it with `mm_flatten` into the rows
`ctx_flatten` writes, a command's id being its index in the kept items. `mdp_host_ctx_run` runs a
kept main-menu command through `execute(nullptr)` after releasing the menu; `ctx_row` and
`ctx_close` serve either kind.

**The titles** (`ui-rs/src/menubar.rs`, pure). `Bar` holds the titles, `&`-escaped with
foobar2000's auto mnemonics, and their widths measured once per scale (rounded up so a joined menu
meets its title on a whole pixel). `Space` says what the bar takes: a 28 px row (own row, or a
hidden bar while it is shown) or an inline width in the toolbar (titles from 14 px in, 34 px high
and side by side, 6 px after the last, then a 1×20 rule with 4 px before and 8 after).
`AltKeys` is the Alt key as a menu bar reads it, pure so it is tested: a tap (Alt down and up with
nothing between, Ctrl not held), a chord foobar2000 took (its `WM_SYSCHAR` swallowed), and a
consumed system key whose release is eaten. `rects`, `title_at`, `access` and `draw`
(a 3/1 px inset fill on the lit title, underlines when cued) work from that.

**The app** (`ui/bar.rs`). `layout_with` moves everything below the row down and the toolbar's
buttons right by the bar's space. A press on a title queues `BarOpen`; `run_actions` builds it
(Shift for the full view) and `show_bar_menu` hangs the cascade under the title with
`Cascade::around`, `bar_menu` naming the title. While one is open, pointing at another title opens
that one, a press on the open title closes it, Left at the top level and Right on a row that opens
nothing go to the neighbouring menu. `win.rs` feeds every key message, mouse press, wheel
and deactivation to its `AltKeys`; a tap calls `alt_tap` (an open menu closes; otherwise the
keyboard goes to the titles, `bar.focus`, and a hidden bar shows, or leaves them) and is not
passed to `DefWindowProc`. `WM_SYSCHAR` calls `alt_char` unless foobar2000 took the chord. F10
closes an open popup or opens the first title. A failed build leaves the keyboard on that title
(`bar_open_failed`). A right press outside a main menu only closes it. When the bar's row comes
or goes, the next paint reads the playlist again for the new slot (`follow_bar_space`); a new
scale measures the titles at once. A hidden bar hides again when its menu
closes, a command runs, the keyboard leaves the titles or the window loses activation. Selection
and playlist changes do not close a main menu.

## The command palette

D-038. **The shim**: `mdp_host_mm_build_all(view, &gen)` releases any kept menu, takes the next
generation and, for each top-level menu `mm_tops_read` found, instantiates a
`mainmenu_manager_v2` (`tryGet`, one per menu), generates its tree with the same flags as
`mdp_host_mm_build`; `mm_flatten_all` (`pure.h`, tested in `pure_test`) pushes each title as a
popup row at depth 0 and flattens its tree under it with `mm_flatten(root, 1, …)`, command ids
running on across the menus, and begins no menu at the row cap. The managers
(`g_mm_all`), items and rows are kept only once every menu is built; `ctx_held`,
`ctx_release` and the main-menu branch of `mdp_host_ctx_run` treat `g_mm_all` as they treat
`g_mm`. The fake host concatenates `mm_menus` under `mm_titles` the same way.

**The app** (`ui/cmdpal.rs`). `entries` turns the rows into `palette::Entry`s: a path stack cut
to each row's depth, a popup pushing its name, a command labelled by the path joined with
`PATH_SEP` (" › ") and its name (unnamed popups skipped), the text after a tab as the hint
(`CHECK` before it when the row is checked), `enabled` from the row.
`open_palette` (the ☰ item, or `key_unclaimed` for Ctrl+Shift+P: `win.rs`'s `pass_key` sends a
key no popup used to nothing while a dialog holds the keyboard, then to `host::key`, then to
`key_unclaimed`) commits a rename, closes the other popups and queues
`PaletteOpen`; `run_actions` delivers latched events, builds with `mm_build_all(false)` and
calls `show_palette` (neither copy builds while one is open), which keeps the generation in `PaletteOpen` (or the caller releases it
when there is no command). `App`'s input entry points hand everything to the palette while it
is open, after the Look dialog, on the palette's shared pointer route (D-053): `palette_key`
(named keys and Ctrl+letters to `Palette::key_with_menu`, so an open edit menu takes them first.
Shift+F10 and the Menu key open it at the caret; Windows' system Shift+F10 without Alt is
routed as an edit key. An unused key closes the palette when it is the opener, and an unnamed
key or chord is held unless Alt is down), `palette_char` (`key_with_menu` with the text),
`palette_pointer` (`pointer_motion`), `palette_press`/`palette_release` (`pointer_press` with
the press's modifiers and `clicks` for the card, `pointer_release`: the query box counts its own
clicks, takes Shift and its padding, and drags), `palette_wheel` (100 px a notch);
`palette_right_press` (`secondary_press`) opens the query box's edit menu (Cut, Copy, Paste,
Select all, drawn by `Palette::draw` over the card) and closes the palette outside the card;
`middle_down` closes the palette outside the card and the edit menu inside it
(`palette_cancel`); the right press also forgets a right press from before it opened, and
`right_up` does nothing while it is open. A held left press (`PaletteOpen::held`) is let go
by `cancel_drag` (`palette_let_go`, `Palette::cancel`), only while held, since a plain move
must not close the edit menu; the box's drag held past an end scrolls on frames
(`palette_next`, `palette_frame`); `files_dropped` adds nothing; `closing_click` (the Look dialog's flag, made
general) eats the rest of a click that closed it or ran a command; `popup_open` counts it, so the menu key, type-to-find and the
double click do nothing under it; `alt_char` and `alt_tap` leave Alt to the system.
`palette_outcome` queues `CtxRun` for a chosen command (no `CtxClose` before it, which would
release the menus) and `CtxClose` when it closes. It is painted after the layout and before
the Look dialog, with the menus' palette, under the title row (`caption_h`). The cursor is the
toolkit's I-beam over the query and its drag; the edit menu keeps the arrow. Unit tests and shots
redirect clipboard calls to a fixture in the test executable; `palette-edit-menu` starts empty.

## Hosted Default UI elements

D-039. **The shim** (`component/src/dui.cpp`). `catalog_read` walks every `ui_element`, leaves out
containers and elements that are not user-addable, takes the group from `get_element_group` (else
"Other") and sorts by group, then name (`stricmp_ascii`), at most `MDP_DUI_MAX`;
`mdp_host_dui_count` and `mdp_host_dui_info` hand it over by index, the GUID as text
(`guid_text`, `pure.h`). `mdp_host_dui_create(handle, guid)` finds the element (`ui_element::g_find`),
makes a `dui_child` (the `ui_element_instance_callback_receiver`) and instantiates it under the
window `mdplay_dui_parent` was given, with the saved configuration (`cfg_find`) or, when there is
none or the saved one throws, the default; it answers 1 made, 0 not installed, -1 failed.
`mdp_host_dui_place` builds a region of the rectangle minus the cuts (at most 64; `SetWindowRgn`
with NULL when there are none). When only the cuts changed (`dui_cuts_only`), the element is
redrawn only where it shows again and mdplay's window where it shows anew (`rects_minus`, D-266).
Otherwise it moves and shows or hides the window with `SetWindowPos`, redraws it
and its children (`RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN`) when shown, and
sends `ui_element_notify_visibility_changed`. `mdp_host_dui_destroy` and `_destroy_all` save the
configuration first (`cfg_save`: `get_configuration`, `dui_cfgs_set`, `g_cfg_dui.set`; the blob
is `dui_cfgs_write`'s "MDE1" format, parsed back by `dui_cfgs_parse`, both tested in
`pure_test`). The receiver answers `query_color` from `mdp_host_dui_theme` using the Look's
text, page, accent, selection and dark flag. The same values reach the active
`ui_config_manager`. Both font routes use Segoe UI at 13 logical px for body and list text
and 12 for tabs and status text, with Consolas at 13 for the console (D-211).
Win32 GDI creates the handles at the current DPI. A font-change cycle prepares
the delivery sequence and snapshots before publishing (D-217), then keeps the
old handles valid until listeners and elements have been notified. The compact handle
is created on the first tabs or status query (D-214). The Look, desktop accent and
DPI routes publish theme changes immediately. Window sync applies latched geometry
and settings after a re-entrant call releases the app (D-213).
The receiver answers `is_edit_mode_enabled` from `mdp_host_dui_edit_mode`
and `is_elem_visible` from the last place. `request_activation`
posts `MDP_EV_DUI_ACTIVATE` with the handle through `fb2k::inMainThread`. A theme or edit-mode
change holds strong references to the current instances and skips any removed during delivery
(D-216). The shim takes the edit-mode snapshot before changing the flag. Rust caches theme and
edit-mode changes after the shim acknowledges them. A failed change can retry in the next hosted
sync (D-219). `mdp_host_shutdown` calls `mdplay_dui_shutdown`.

**The app** (`ui/dui.rs`). A slot is `dui.<guid>` (`slot_id`, `guid_of`). `wants` walks the solved
layout: a split's slot is shown, a stack's tab gets the stack's content rectangle and is shown only
while it is the active tab. `Hosted` holds the catalog (read once, `catalog`), the live handles by
element, the elements that failed, the last theme and edit mode. `sync(wants, hide, cuts, scale)`
destroys what is no longer wanted, skips failed slots, creates what is new and calls
`dui_place` only when the pixel rectangle, the shown flag or the cuts that overlap it changed.
`App::dui_sync` (from `win.rs`'s `WM_PAINT`, after `EndPaint`, the app borrowed: a paint pumped
meanwhile is asked for again) returns at once, before any solve, when the tree has no hosted slot
(`has_slot`) and nothing is live or failed. A square hosted pane reserves two device pixels at
each snapped edge for the hairline and the page colour the element is offered (D-210).
The Cards clearance fits inside the antialiased border. Whole-window Mica and Acrylic keep the
surround of a visible hosted child opaque (D-212; not of one that shows the backdrop, D-265). The Look
toggle restores the previous square-pane surround and reads `hosted-controls off` from a saved look. mdplay draws the surround in its own
window, and each component paints its own client area and controls. Failed and hidden elements
use the normal placeholder. `dui_sync` hides the children in Layout Editing Mode and under modal
forms such as Look and Custom grouping. The backdrop uses the same modal-form check and keys
the hidden child's pane normally. `popup_cuts` gathers the menu bar's menu, the right-click cascade, the
layout menu's levels, the menu of a name or tag being typed, the open menu's outline around its
control (`moving.drawn`), a menu still fading out (`ghost_at`) and the palette with its shadow.
`element_cuts` is what is cut out of the elements: the cards of the open ones alone (D-267, below).
`child_pressed` (`WM_PARENTNOTIFY` for a button press) closes the
popups as a press outside them does. `dui_activate` brings the element's tab to the front
(`Layout::stack_of`) and saves the layout. A pane with a hosted slot is drawn as a plain panel with
`pane_title`: nothing over a live element, its name while it is hidden, "<name> could not be
shown", "This element is not installed". Tabs and chips read `slot_title`. The layout menu
(`ui/edit.rs`) packs a command as `kind << 16 | index`; indexes past mdplay's own `CATALOG` are the
foobar2000 catalog's, one submenu per group; an element already in the layout is added as another
instance (D-101): `dui.<guid>.N`, N from 2 to 99, made by `mdp_host_dui_create_instance` with that
instance's own saved configuration (the old `dui.<guid>` is instance 1, made and saved as before).
The shim keeps instance 1's configurations in the first `cfg_blob` as "MDE1", byte for byte as
before, and the others in a second blob as "MDE2" (`dui_cfgs_write_more`: a record also carries its
instance), so a build before D-101 still reads the first. A tab or chip names an instance past the
first with its number ("WebView2 2"). `mdp_host_dui_config_get` reads an instance's configuration
(a live one is saved first); an export writes them into the file. An import keeps each listed
element's bytes in `Hosted` (`import`: the live instance closed, saving), and the next sync makes
it with `mdp_host_dui_create_with`: the bytes first, then its saved ones, then its default, and the
bytes are stored only once the element was made with them (D-106); settings for an element
foobar2000 does not list are left out and the banner says so. The shim keeps both blobs in one
`dui_store` (pure.h): a blob that failed to read is never written back, a full one (256 records)
refuses a new record with a console line, `mdp_host_dui_config_drop` forgets a number a new
instance takes (`Hosted::new_instance`), and `mdp_host_dui_config_prune` forgets instances past the
first that neither the layout nor a saved layout names (`App::dui_prune`: leaving the mode, or an
import or a deleted saved layout outside it).
`win.rs`'s `destroy` destroys every instance before the window goes. `win.rs` answers
`WM_SETCURSOR` only when it is for its own window (`cursor_is_ours`), and its own button presses
take the focus back (`take_focus`); the shim's `focus_back` gives it to mdplay's window when an
element holding it is hidden or destroyed, and `request_activation` is refused in Layout Editing
Mode.

**Under a backdrop, and across activation** (D-057). `App::sync_frost` wraps the window system in
`Seen`, which notes what `Frost::sync` last set (Off when refused), and keeps it as
`alpha_window`: true while a backdrop is set on the window, focused or not. When it flips and
something is hosted, `Hosted::set_opaque` is called there and then, before the next frame;
`dui_sync` calls it again (a comparison) before any create or place. The shim's `opaque_apply`
follows pure.h's `opaque_decide` (tested in `pure_test`): it keeps the HWND it made layered
(`dui_child::layered`), makes the element's window `WS_EX_LAYERED` with
`SetLayeredWindowAttributes(0, 255, LWA_ALPHA)` unless it is layered of its own accord, makes it
layered again when the element replaced its extended style (checked with one
`GetWindowLongPtr` at each `mdp_host_dui_place` while opaque), and on Off clears the style only on
the window it marked and only while `GetLayeredWindowAttributes` still shows the alpha it gave and `LWA_ALPHA`
alone. Either change redraws a shown window and its children with `RDW_UPDATENOW`, and while opaque
every place that shows a window draws it the same way, so a resize never shows an unpainted
surface.

**A popup over an element** (D-267, `ui/shade.rs`). Only the card of a popup that takes the mouse is
cut out of the element: `card_rows` gives the rounded card as rectangles, every pixel it covers by
half or more. Its shadow and the soft pixels of its corners, a tooltip, and a closed menu fading out
go over the element in one child window of the shim's (`mdp_host_dui_shade`): layered with an alpha
per pixel (`UpdateLayeredWindow`), transparent to the mouse, never activated. A layered child clips
neither its siblings nor its parent, so the element and mdplay's window go on painting under it.
The picture comes from the frame. `shade_under`, once the chrome is drawn, fills the frame under
each showing element with one tone: the page colour, or for an element the backdrop shows through the
pane's own state (marked, or decoded while a menu enters or leaves). `shade_over`, after the popups,
turns each pixel that is not the tone into the least alpha and the colour that make it (`unblend`);
a shadow comes out black. A soft corner pixel gets at least the card's coverage as its alpha
(`card_coverage`), a floating card at least its presence. `shade_send` gives the shim the picture
only when it changed, before `dui_sync` cuts the elements, and an empty one destroys the window.
Under an element the backdrop shows through, `key_sent` clears the frame everywhere but in the
cuts. Where the shim refuses (Wine, a failed call) `Shade::works` is false for the rest of the run and
`element_cuts` is `popup_cuts`: a popup is cut out with its shadow, which lies on the pane's tone.

**Elements the backdrop shows through** (D-265, D-268, D-269). `takes_glass` answers for a slot: on,
unless the layout holds `off` for it (`Layout::backdrop_of`, set by the layout menu's "Show
backdrop"). An element whose window refuses the alpha (`mdp_host_dui_alpha` answers 0) is `is_solid`
until the backdrop goes off and on: its pane is opaque and the item greyed. A window made anew by its
component is layered again before it is given the alpha. The choices are kept in
the tree's order, and Cut and Paste carry one (`clip_backdrop`). The item is greyed as the Look has it:
no whole-window backdrop, or a solid pane (`hosted_veil`). With the whole window frosted, `App::chrome` asks `glass_of` for each such
element that is made and showing, and keys its pane as any other pane instead of keeping the
surround opaque. The element's window gets a constant alpha equal to that pane's veil (`pane_veil`
of the pane frost, the playlist's when it shares its pane, the bars' beside the album art), 128 at
the least. `clear_under_glass` sends the frame clear under that window, so the page colour at the
veil over the backdrop is the same mix as the pane around it. A popup's cut keeps the pane's own
veil, since the frame itself shows there. The frame is sent first and `dui_sync` then tells the
shim (`mdp_host_dui_alpha`, only on a change); while the two disagree a showing element is at most
too opaque. The frame is cleared only where the element's window already stands (`shown_at`): one
just made, shown by its tab or moved is drawn for once more after it. A menu's footprint is decoded
into the frame while it is painted, with the cuts known then; when those were not the final ones
(`glass_cuts`, the menu's last fading frame), one more frame is drawn. A cut that changes sends only
the old and the new cut, not the window (`Keying::step`), so a menu unfolding over the element costs
what it does elsewhere. Without the keyboard, in Layout Editing Mode, under a modal form, and with any other reach
the element has alpha 255 or is hidden, as D-057 and D-212 have it.

`win.rs` keeps the keyboard's window in `CHILD_FOCUS`, a `KeptFocus` that `WM_ACTIVATE` and
`WM_SIZE` only feed: `deactivated` keeps the focus window when it is one of mdplay's children;
`activated` gives it back (`SetFocus`, `DefWindowProc` skipped) unless the activation came
minimized (kept for `restored`, from `WM_SIZE` while active), came by a click that is not on it
(`WA_CLICKACTIVE`, the pointer from `GetCursorPos`: `GetMessagePos` there can be the message before the click), or the window is no longer a shown, enabled
window of a hosted element (`mdp_host_dui_owns`).

**foobar2000's UI configuration** (D-057). The shim's user interface is a `user_interface_v3`, and
its `get_config_manager` answers foobar2000's `ui_config_manager` from the same theme the element
callbacks answer from (`theme_color`, `theme_font`): colours, dark mode, Segoe UI and Consolas at
13 px times the scale; before a theme, no colour and Windows' message font (`system_font`, made once
and kept). foobar2000 hands that to everything that asks, so an element's own dark mode hooks
(`fb2k::coreDarkMode`, auto), its scroll bars, edit boxes and buttons, and core dialogs follow
mdplay's scheme. Its listeners live in pure.h's `cfg_listeners` (once each; a cycle runs over a copy
and skips one removed meanwhile), on the heap and never freed; a change runs pure.h's `theme_cycle`:
listeners before elements (a dark mode hook puts a control back to its theme's colours, and the
element's own must come after it), fonts before colours, the old fonts deleted last. The theme is
sent when the app is made (`App::new`, `send_theme`) and from every `dui_sync` on a change, hosted
slot or not. At shutdown mdplay lets go of its config manager's reference (`g_mgr`) and leaves the
theme and its fonts alive: foobar2000 may still hold them, and no cycle runs after.

foo_librespot's Spotify panel is one such element (Media Library Viewers, GUID
`c8a54f61-2b7d-4e93-910c-5a6e24f83bd7`); nothing in mdplay names it.

## The visualizer

The Look form offers text fields for each frequency, bars and spectrogram range
endpoint alongside the pane menu's presets (D-220). The shared settings form
owns text input, selection, edit menus and undo. On each edit mdplay accepts only
finite numbers, clamps frequencies to 10–24000 Hz, bars to -140–0 dBFS and
spectrogram levels to -127–0 dBFS,
and saves an endpoint only when the resulting pair is strictly ordered. A status
under the field explains an invalid entry or a clamped value. The last valid
settings remain in force while an invalid draft is visible. Both drafts are
revalidated together. A frequency change discards history and queued columns;
an idle picture is recoloured when its level range changes. A range entirely
above the source's Nyquist frequency shows a note (D-221 to D-224).
Queued and in-flight columns survive analyser changes such as FFT size when
the frequency endpoints and row count stay the same; a changed grid discards
the old columns before drawing them under the new axis.

The minimum spans supersede D-223's acceptance of arbitrarily narrow ranges.
The form and Look reader reject frequency ranges whose high/low ratio is less
than 1.01, and level ranges narrower than 1 dB. Both check the shortest
round-trip decimal representation of the stored f32 endpoints, with a small
tolerance for decimal arithmetic. The writer uses that same representation;
rejected drafts show
the required minimum. An older, narrower range is ignored; the last accepted
pair (or its default) remains in force.

D-141 to D-150, D-166 to D-167 and D-169 to D-170. D-040 supplies the default look and motion. The analysis is
`ui-rs/src/vispro/` (pure); the pane is `spectrum.rs` (the levels and their motion),
`spectrum/view.rs` (the views), `spectrum/spectrogram.rs`, `spectrum/settings.rs`; the window's
side is `ui/vis.rs` (when it reads and paints) and `ui/vismenu.rs` (its menu and hover); the
shim's is `component/src/vis.cpp` (the reads) and `component/src/tap.cpp` (the tap).

- **The read** (`host::vis_pcm`, `mdp_host_vis_pcm`): while the pane plays, returns interleaved
  floats with format, track, epoch, gap, first-frame track time and the ReplayGain scale divided
  out. The pane tells the shim its source before playback starts. After DSP the playback-start
  hook opens the core stream before output fills. At the start of each track or seek the reader
  tries the segment boundary and catches up from there in ABI-sized pieces while the backlog is
  available. Later reads continue by sample index. A missing interval falls back to the newest
  0.2 s and marks a gap.
- **The tap** (`tap.cpp`) passes audio through and is placed first by the owner. Its v4 DSP entry
  allows only an explicitly identified playback instance to capture; conversion and unknown
  contexts stay passive. A malformed preset also yields a valid passive instance instead of a
  null result reported as successful by the SDK. The main thread arms capture with the device's
  configured buffer duration. The first active playback tap instance owns
  the writer and allocates PCM storage on its first chunk using the rate and channel count plus
  750 ms of headroom. A larger format or pressure from a deeper device queue opens a new section.
  The reader drains each sealed section in order and releases it. Further sections use the
  capacity learned for that capture. Same-run PCM bursts at the same format can open eight
  sections instead of four. Across sections there is a 64 MiB limit on PCM storage.
  The playback thread initializes only samples it copies. A format that needs more than the
  cap falls back to the core stream; a transient spill at the cap drops a chunk and retries as
  the reader makes room. At stop or tap removal the main thread closes the capture generation
  and waits for an in-flight copy and its notification before freeing its storage. A packet
  prepared for a previous generation is rejected.
- Each published chunk carries its track identity, run, time in that run, format and ReplayGain
  scale. A shared track handle keeps the identity alive until the head is consumed. The DSP
  requests track-end markers to distinguish consecutive plays of the same file.
  The reader discards obsolete heads and holds each current chunk until playback reaches it.
  It refreshes the flush epoch for each head. For closely spaced seeks it waits for the stream
  clock to confirm the new position and requires a flush newer than the latest seek notification
  before anchoring it. An ambiguous earlier flush stays on the core stream. An output clock reset
  independently invalidates the tap clock. A fresh DSP can use the new stream origin. A retained
  run or mid-track rebuild uses the output frontier, allowing for one in-flight chunk.
  For an anchored run with DSPs after the tap, the reader measures changes in the offset
  between the playback position and the audible stream clock. A sustained change sends the
  run to the core stream. Different input and output queue depths are normal for a DSP
  that releases PCM in batches. The reader keeps draining queued PCM between writer calls.
- **Fallback**: every empty tap read tries the core stream. Both reads use the same playhead
  snapshot and skip audio the other source has delivered. On pause the tap keeps its queued
  PCM. Minimizing closes the reader and keeps the core stream, unread (D-261). Hiding the pane
  releases the tap buffer and retains the core stream backlog through
  playback, so the pane can read after DSP until the tap has caught up. Both sources share the
  transport's analysis epoch. A paused pane whose reader has closed releases that retained
  stream when switched to After DSP; an open reader keeps it (D-242). If a contiguous tap
  sample is queued and the playhead has yet to reach it, the reader waits. Substituting
  core PCM for that empty poll could reset the analysis at the resampler's output rate.
  After 450 ms of fallback the pane shows “Using after-DSP audio. mdplay tap is first in
  the DSP chain, but its audio is currently unavailable.” The wrong-position note appears
  immediately and warns that the SDK's
  track mark can flush DSPs ahead of the tap and affect gapless playback.
- **ReplayGain**: the reader holds the gain in effect for the current decoder. It refreshes
  on a new track or when the core stream clock resets on a playback restart. Ordinary seeks
  preserve the decoder's gain. A mid-track DSP edit keeps it too. The core stream has no
  per-chunk gain metadata.
- **The worker** (`vispro/worker.rs`): the pane allocates its PCM scratch space at the first read.
  One thread starts at the first audio, parked while
  nothing comes, its loop under `catch_unwind`; `push` copies a read into its inbox (a second at
  most waiting, else a gap), `take` copies out the latest output and appends the spectrogram's
  columns. A change in column height discards pending columns at the old height.
  `Worker::inline` runs the engine on the caller's thread (tests, shots).
- **The engine** (`vispro/engine.rs`): per channel a history of the transform's length (8192 at
  48 kHz by default, doubled at 88.2/96 and 176.4/192, `fft_size`); an analysis every
  `rate / analyses` samples by a fractional counter (60 a second by default): periodic Hann,
  `fft::RealFft` (own radix-2, f32), bin powers `(4|X|/n)²` averaged over the channels (Stereo)
  or of Left, Right, (L+R)/2, (L−R)/2; each bar's band power (`bands::layout`, `band_power`:
  log-spaced, at least four bins wide, the partial bins weighed, over the window's noise
  bandwidth) in dBFS; the spectrogram's rows the same way, the loudest of the column's analyses,
  a column every `rate / px_per_s` samples as half-dB bytes; the first two channels' peaks over
  a 60th of a second; every sample into `loudness::Meter`. A new rate, channel count or mask
  starts everything again; a new track starts the meter; a new epoch or a gap empties the history
  and marks the meter partial.
- **The meter** (`vispro/loudness.rs`): BS.1770-4 K weighting at any rate, channel weights from
  the mask (1.41 for side surrounds and for the 5.1 surround pair, 1.0 for the 7.1 backs),
  10 ms sub-blocks into a ring of 300; M over the last 40 and S over the last 300 at
  each; a gating block every 10 into a 0.1 LU histogram (count and energy), an S value every 10
  into a 0.05 LU one; integrated with the -70 and -10 LU gates, LRA as Tech 3342 from the second;
  M max, S max, the true peak (`truepeak.rs`, a polyphase interpolator, 4x to 88.2 kHz, 2x to
  176.4), PSR over the last 3 s and DR14 (`dr.rs`, 3 s blocks into a histogram).
- **The levels** (`spectrum::Levels`, up to 256 bars): `bar_levels` maps the bands between the
  range with the tilt; the column's two bars are M and S on -46 to -6 LUFS (`view::lufs_level`)
  or the L and R peaks; `step_with` moves them with the settings' motion (D-040's by default).
- **The frames** (`App::vis_next`, `vis_frame`): due at the display's period or the cap's
  (`capped_period`), aimed 2.5 ms before DWM's next vertical blank when the window's monitor runs
  at DWM's rate and is the primary display (`on_grid`). Other monitors use their mode's refresh
  rate with no DWM phase. Window moves and display changes refresh the selected monitor. The
  primary's grid is first read when the visualizer is running and refreshed every 5 s. A frame
  earlier than half the display's period before is ignored. Each step
  reads, takes the output, queues new columns for the spectrogram's picture and moves it on by the
  frame's time, drawn between two columns (`vis_picture`, `Picture::feed`, `advance` and `shown`,
  D-262; its size follows the plot in device pixels and the analysis its rows), refreshes the figures shown
  at most every 100 ms (`READOUT_EVERY`), and works out what changed (`view::changed`: the bars
  that moved between their lowest and highest tops and caps, the column, the plot when the
  picture changed, the pane when the note changed). With nothing changed it paints nothing and
  asks for the next frame itself. At rest the frames stop. Playback stop releases both sources.
- **The pane alone** (`vis_alone`, `paint_vis`): as D-040's, but clipped to what changed, out to
  whole device pixels (`vis_paint_rect`). A menu that does not cover the pane leaves it its own
  frames (`covered`, D-263).
- **The drawing** (`view::paint_pane`): the page; the canvas 16 px in, 10 down (the prototype's);
  the main view (`MAIN_VIEWS`: `Bars`, `Spectrogram`) over the plot and the column (`COLUMNS`:
  `Loudness`, 118 px; `Peaks`, D-040's 40 px) at the right, 14 apart; the note over the plot; the
  hover readout last. The bars: D-040's, the grid at the labels' frequencies and every 12 dB
  when on. The loudness column: the M and S bars on a 6% track with the meters' caps, a target
  line when set, and M, S, I, LRA and the badge (DR, or PSR and TP) right-aligned, a tilde and the
  muted colour on what is partial, a dash below -99 or with nothing measured. The spectrogram:
  the picture's filled columns at the plot's right, 100, 1k and 10k on backings at the left,
  seconds back under it.
- **Settings** (`spectrum/settings.rs` `VisSettings`): read and written as `vis-*` keys of the
  look (`Look::vis`; only what differs from the default is written; `apply_vis_look` makes them
  the pane's, `vis_settings_changed` tells the worker, lays out the bars, lets the picture go).
  The menu (`ui/vismenu.rs`): a right press and release on the pane (not its tab) opens `nodes`
  as the panes' cascade; a choice goes through `pane_command` to `vis_command`, which saves the
  look and applies it. The hover (`vis_hover`): the pointer over the pane, with no press, popup or
  editing, paints the window whole with `view::hover_text` (the band's or row's frequency, the
  nearest note and cents, the level, and on the spectrogram how long ago). Bar
  hit-testing uses the painter's scale and the same snapped device pixels as
  the bars, including at fractional DPI. Spectrogram hover counts columns from
  the last painted pixel before the exclusive right edge and rows from the
  painted top; its filled-column clip uses that same painter scale. Pixels
  outside the retained picture have no spectrogram hover readout.
- **The timing log** (`MDPLAY_LOG_TIMING`): the stream's first read; the latency check's line
  (`mdplay: visualizer click at T s shown at position P s: X ms`) for a file of silence with a
  click a second; every 2 s of frames, their intervals' percentiles.

## The status bar

D-074. The left segment is foobar2000's title formatting (the default remains
`%codec% | %bitrate% kbps | %samplerate% Hz | %channels% | %playback_time%[ / %length%]`),
or “Playback stopped.” The host's playback time, seek and track events update it, not mdplay's
seekbar timer. The right segment counts and totals the selection when at least two items are
selected, otherwise the active playlist; unknown lengths do not add to the total. While a sum is
pending, only the count is shown. It also shows a lock and Stop after current when set, and the
non-default playback order only if the toolbar is not displaying it. A foobar2000 menu hint
(`override_statusbar_text`) replaces both sides until it reverts. On narrow bars the right side
gets space first, within a cap that leaves room for the track text.

Look > Bars stores three switches (playing track, playlist/selection and indicators) and
the single-line title-format script with the look. At most 512 UTF-8 bytes (1536 escaped),
plus the other fields and an escaped 1 KiB allowance for unknown keys, fit the 16 KiB file
limit. The status field decodes only `%25`, `%0A` and `%0D`, leaving hand-written fields such
as `%date%` alone. Clearing the script restores the default;
if foobar2000 cannot run a custom script, the default is tried. The Look field uses the shared
form's existing text input, menu and caret routes.

The shim caches two totals for the active playlist. Item changes and playlist switches invalidate
both; a selection change invalidates only the selected total. The current scope's handle snapshot
is read on the main thread. Sums up to 256 items run inline even if a large job is pending;
larger sums run on a single below-normal worker. Changes invalidate the affected version before
notifying the UI; a late result cannot overwrite a newer scope. A failed sum is not cached, and
if the worker cannot post completion, the next request can start a new job.
Paint only reads the cached text and the toolbar geometry, never playlist handles. Lock events
use `MDP_EV_PLAYLISTS`; the Stop after current config notification triggers a read from playback
control. The window title is the look's `title-format` script's text (D-113), or with none
"`[%artist% - ]%title% [mdplay]`", while a track plays or is paused, and "mdplay" when stopped or when
the title is empty; read on events only.

## The notification area icon

`tray.rs` holds the look's choices (`WindowClose`, `TrayShow`), the tray's status and the
window action for that status, the menu, tooltip and fallback accent icon. `ClickGate`
suppresses the repeated click within the shell's double-click interval.

`win/notify_icon.rs` owns the toolkit's `Tray` on the main thread. The shim loads the
foobar2000 icon there and transfers the owned `HICON` to mdplay's maker thread. The toolkit
copies it in `Tray::from_hicon` and mdplay releases the original. If the host gives no icon or
native icon creation fails without a timeout, the maker calls `Tray::new_within` with the
fallback image. Both initial shell waits are
bounded at one second. The maker posts its result to the window so ordinary window events
can return promptly. A request to hide can wait up to a second for that result, then
minimizes if the icon is unavailable. Dropping an icon can wait on the toolkit's worker,
so mdplay drops it off the main thread during normal use and joins its own workers at shutdown.

The toolkit handles Explorer's `TaskbarCreated` while it owns a tray. It tries to add the icon
again and then to update an existing shell entry. If both fail, it wakes mdplay. `WM_TRAY`
reads `Tray::is_shown`, drops a lost tray and restores a window hidden to it. A refusal
starts a 10 s delay before the next event can retry. mdplay's own `TaskbarCreated`
handler retries immediately when the tray is missing. During creation it records the broadcast
on the pending attempt. If that attempt fails, the next sync retries immediately once (D-155).
The hide that takes a failed pending attempt waits up to one second for its retry (D-244).
A shell that never answers can keep a timed-out toolkit thread alive until the process exits
(D-152).

The tooltip and menu are sent when they change. The toolkit's native popup handles updates
during its modal menu loop, including closing the popup before finishing a drop. Title and
tooltip scripts have dedicated compilation slots in the shim (`mdp_host_format_own`, D-111).
`WM_CLOSE` and `SC_MINIMIZE` read the settings cached in `WINDOW_LOOK`. A system minimize
observed in `WM_SIZE` posts `MINIMIZED` so mdplay can hide after Windows finishes minimizing.
foobar2000's `hide` and `activate` go through the same window routing.

Windows 11 may keep an icon it accepted in the taskbar's overflow (`^`), out of sight. The window
is still never lost: starting foobar2000 again calls `activate`, which brings it back.

## The taskbar preview's buttons

Previous, Play or Pause, and Next under the window's taskbar preview (D-264). `thumbbar.rs` is the
generic part: `ITaskbarList3` by hand, the icons, and `ThumbBar`, which gives the shell only a
change. It names nothing of mdplay's and is meant for the toolkit. `win/thumb_buttons.rs` is
mdplay's part: the ids and commands of the notification area icon's menu, and the toolbar's glyphs
(`transport_icon`) drawn white for a dark taskbar and near black for a light one
(`SystemUsesLightTheme`), or in the contrast theme's text colour, at the small icon's size for the
window's DPI.

Nothing is made until Explorer sends the registered `TaskbarButtonCreated`. It does so for each
taskbar button it makes, so the buttons are added again each time it comes. The add is always
followed by an update, because Windows answers `S_OK` to an add it ignores. After that
`sync_window` compares the play state and the pictures' size and colour with what was last asked,
and posts `WM_THUMBS` on a difference. The shell's calls let sent messages in while they wait, so
they run from that posted message with the app not borrowed, one at a time; a change that arrives
during one is given after it.

A click is `WM_COMMAND` with `THBN_CLICKED`, and reads the play state when it comes. Where COM or
the taskbar refuses, nothing more is tried until another `TaskbarButtonCreated`.

## Placement

Saved to a `cfg_string` as `left,top,right,bottom,maximized` in **screen** coordinates (converted
from and to the workspace coordinates of `WINDOWPLACEMENT`), on `WM_EXITSIZEMOVE` and at shutdown.
On restore a saved rectangle of at least 200x150 is taken with `MONITOR_DEFAULTTONEAREST` and shifted
and shrunk into that monitor's work area, so a changed monitor layout moves the window rather than
losing it; it is never dropped for being off every monitor. Only a string that does not parse to five
numbers, or a rectangle under 200x150, is ignored. A window minimized from maximized is saved as
maximized. In test mode nothing is read or written.

## Input and capture

Mouse: capture is set on button-down and released only **after** the button-up has been handled,
because `ReleaseCapture` sends `WM_CAPTURECHANGED` synchronously, which would cancel the press that
is about to complete. A drag or press is cancelled on `WM_CAPTURECHANGED` (capture went elsewhere)
and by any `WM_MOUSEMOVE` without `MK_LBUTTON` (a missed button-up): `cancel_drag`, which gives the
shared widgets their own answer to a lost press (`Form::cancel` and `Palette::cancel` only while
they hold a press, `FieldInput::cancel` while the rename drags). An ordinary button-up clears
the held flag before capture changes, preserving the click sequence. Real focus loss cancels
the widgets even between clicks. mdplay has its own
window loop, so the toolkit host's `Event::PressLost` does not reach it; these messages stand for
it. The shared text fields' drags held past a field's end step on the frame clock (D-043), each
asking for a frame only while held there. In test mode (read once per process), a posted press
sets a flag so the button-less move Windows sends on `SetCapture` counts as held.
An input-driven cursor update asks Windows for the current hit only if the requested cursor
changed; it sets the cursor only on mdplay's own `HTCLIENT`, not over the frame or a hosted child.
If Space closes a popup, its translated character is suppressed even when it arrives after
key-up, so it cannot edit the field that just regained the keyboard.

The caret (`ui/text_caret.rs`, D-056) takes the system half-period from the toolkit and uses its
`Animator::blink` independently of the look's motion speed. Its deadline joins the frame clock
only while a visible text field has the keyboard; no new timer is added. Typing, a caret move
or a focus change starts it visible. Disabled system blinking shows a steady caret without a
deadline. Keyboard focus is distinct from activation (a hosted child can own it); Windows
disarms the caret when focus goes or the window is hidden or minimized. A blink marks the full
bitmap dirty; a field-only path would have to restore or redraw that field's background and
respect clipping and overlays before blitting its bounds. The off-screen testbed never takes
keyboard focus; the unit tests drive the phase with a manual clock.

Keyboard: an open popup consumes only Esc (close), Up and Down (step), Enter (choose) and the bare
modifier keys; any other key (Alt+F4, a shortcut) closes the popup and passes through to
foobar2000's shortcut manager (`mdp_host_key`). With no popup open and the playlist holding the
list keys, the list keys are consumed as described above; every other key goes to the shortcut
manager.

Tab strips (`ui/tabkeys.rs`, D-065): Tab and Shift+Tab go through `key_unclaimed` (after
foobar2000's shortcuts) and move the shared `focus::Focus` over `FocusId::List`, `Playlists` and
`Stack(n)` (the layout's tab stacks in tree order), declared again by `declare_focus` on each full
paint and before each move. With a strip focused, `tab_focus_key` (in `key_down`, before the list
keys) takes Left, Right, Home and End with no modifier (`segments::selector_key`, then
`activate_in`: `PlsActivate`, or `activate_tab` for a stack) and Escape; it leaves Tab and Ctrl or
Alt chords alone, focus and all, and gives the keyboard back to the view on any other key.
Ctrl+Tab and Ctrl+Shift+Tab go round the focused strip (`cycle`), the playlists' from the view.
`popup_at_key` (set by `key_down`) keeps a Tab that closed a popup from doing more.
`focus_ring_rect` is the active tab, inset, while `ring_visible`; `draw_ring` draws it after the
layout. Every press (left, right, middle, double, a hosted element's) calls `tab_focus_pointer`.

Tooltips (`ui/tip.rs`, `playlist/tip.rs`, D-064): `mouse_move_mods` runs the move
(`pointer_moved`) and then `tip_pointer`, which asks `tip_over` (a toolbar button, ≡, a cut
playlist tab or manager row, a cut stack tab, a cut column name by `Playlist::cut_head_at`, a cut
cell by `Playlist::cut_cell_at`, a cut side of the status bar by `status::cut_at`; none with a
held button, a popup or dialog, a rename, a drag or while editing) and gives it to the shared
`Tooltip::hover_at`. `tip_press` on every press, `tip_hide` on a key, the wheel and deactivation,
`tip_leave` on `mouse_leave`; foobar2000's structural events, a resize and `show_playing_now`
hide it too. win.rs's `sync_tip` (end of `sync_window`) arms the one-shot `TIP_ID` for
`tip_deadline`, moves it and kills it when nothing waits (`tip_change`); `WM_TIMER` calls
`tip_due`. The delay is `SPI_GETMOUSEHOVERTIME`, read at create and on `WM_SETTINGCHANGE`.
`tip::paint_tip` draws `Bubble::tip` last through `Bubble::draw_presence`: the bubble a frame
wants (`tip_want`: the seek bar's time, D-131, else the tip that shows) goes into a shared
`anim::Transient` (`tip_fade`) that fades it in and out by the look's `fade` motion (83 ms linear
at Fluent, scaled by the speed; Off shows and hides it in one paint), D-130. Its frames are the
animator's, so a timer runs only while it fades. It keeps the bounds drawn (`tip_drawn`, the
presence bounds), over which `shade.rs` lays the bubble on a hosted element while it is alive;
`seek_alone` is false while one is drawn or shows (`tip_over_window`), `vis_alone` only while one
lies over the spectrum's pane (`tip_over_pane`), D-133. With a popup or the Look dialog open a
bubble still fading out is dropped (`Transient::clear`). `tip_hide` also quiets the seek bar's time
(`seek_tip_quiet`), as does `cancel_drag` dropping a seek drag, until the next pointer move over
the bar; a move along the bar repaints only when the time or its place changes
(`seek_tip_moved`), and the hosted elements' cuts are sent only when they change (`Hosted::sync`). The name and
room each paint uses are shared with the tip (`pltabs::tab_label`, `list_label`,
`stack_tab_label`), so a tip shows exactly when the text is cut.

### Recovery at host boundaries (D-276 and D-277)

A capture change while the app is borrowed defers full press cancellation to the next
borrow. A refused external drop defers marker removal in the same way. Tray icon creation
subtracts elapsed native time from the fallback budget. A typed visualizer limit is
compared in double precision before storage in single precision. If the tap cannot open
another section during format growth, the current ring can take a packet using the new
head's format. Unread samples remain protected by its ordinary free-space check.
Archive paths are unwrapped iteratively, including the SDK's length-prefixed spelling,
before testing the source scheme.
