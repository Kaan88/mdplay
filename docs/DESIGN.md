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
| `component/src/ui.cpp` | the `user_interface_v2` service |
| `component/src/host.cpp` | SDK wrappers behind the C ABI, and the callbacks |
| `component/src/mdplay_abi.h` | the C ABI, both directions |
| `component/src/main.cpp` | the component's version block and file-name check |
| `ui-rs/src/lib.rs` | the exported `mdp_ui_*` functions, `guard` |
| `ui-rs/src/win.rs` | the window, its procedure, placement, the timer, the blit |
| `ui-rs/src/ui.rs` | `App`: state, layout, painting, input; no Win32 calls |
| `ui-rs/src/ui/tests.rs` | the unit tests, over the fake host |
| `ui-rs/src/ui/shots.rs` | the shot runner: eleven states to PNG, no window |
| `ui-rs/src/host.rs` | safe wrappers of the shim's functions; a fake of the host under test |
| `ui-rs/src/theme.rs` | the colours, as constants and as an mdshared `Palette` |

## The shim

`ui.cpp` is a `user_interface_v2` with a fixed GUID. `init` calls `mdp_ui_init` and throws if the
window could not be made; `shutdown` calls `mdp_ui_shutdown` and then `mdp_host_shutdown` (releases
the cached compiled title-format scripts). `activate`, `hide`, `is_visible`, the status bar override
and `show_now_playing` forward to Rust. `query_capability` answers no to everything.

`host.cpp` holds the wrappers. Every `mdp_host_*` except `mdp_host_shutdown` (which only clears the
script cache) runs under `MDP_TRY`/`MDP_CATCH`: a C++ exception is reported with `console::complain`
and the function returns a safe default (D-007). Compiled title-format scripts are cached in a
file-scope map and cleared at shutdown. It registers two callbacks, both forwarding to
`mdp_ui_event`: a `play_callback_static` (new track, stop, pause, seek, time, volume, dynamic info,
edited) and, between `initquit::on_init` and `on_quit`, a `playlist_callback_single_impl_base` for the
playback order.

## The C ABI

`component/src/mdplay_abi.h` is the contract: a comment on each direction, and a trailing comment on
most declarations. In short, Rust exports `mdp_ui_init(hook, flags) -> HWND`, `mdp_ui_shutdown`, `mdp_ui_activate`, `mdp_ui_hide`,
`mdp_ui_is_visible`, `mdp_ui_override_status(text|NULL)`, `mdp_ui_show_now_playing` (does nothing
yet) and `mdp_ui_event(kind, value)`. The shim exports `mdp_host_pb_command`, `pb_state`
(bit 0 playing, bit 1 paused, bit 2 seekable), `pb_position`, `pb_length`, `pb_seek`,
`volume_get/set` (dB, -100 to 0), `order_count/name/get/set`, `format_playing(script, buf, cap)`
(-1 when nothing plays), `cmd` (preferences, exit, switch to Default UI), `key(vk)` (foobar2000's
keyboard shortcuts through `keyboard_shortcut_manager::on_keydown_auto`), `cfg_get/cfg_set` (the
saved placement), `log` (the console) and `shutdown`. Strings are UTF-8. Buffer functions return
the length or -1. Everything is called on the main thread only.

When the ABI changes, change the header, the C++ side, `host.rs` and the fake in `host.rs`
together; the fake is why a missed function fails to compile under test.

## The window

`win::create` registers the class `mdplay_main_window` and creates a `WS_OVERLAPPEDWINDOW` (1100x700
logical px, at the system DPI) with a native caption in Windows 11 dark mode
(`DWMWA_USE_IMMERSIVE_DARK_MODE`, caption and text colours set to the toolbar's). The caption
buttons of mdshared are left for later: they need hit-testing and snap handling that is easier once
the layout engine exists. The window procedure calls foobar2000's `HookProc` first for every
message (global shortcuts, taskbar, session end), then its own handler (D-006).

State lives in thread-locals (`APP`, `HOOK`, the window handle); `with_app` runs a closure unless
the app is already borrowed, which is how a re-entrant call from the host is survived. Input only
queues `Action`s; `run_actions` runs them after the borrow is released, because a host call (Exit)
can call `shutdown` synchronously. Every `extern "C"` entry and the window procedure are wrapped in
`catch_unwind` (D-007). Closing the window runs foobar2000's Exit command; `shutdown` then destroys
the window.

DPI: the scale is `GetDpiForWindow`; the bitmap is the client size in pixels and layout is in
logical px (pixels divided by the scale). `WM_DPICHANGED` applies the suggested rectangle;
`WM_GETMINMAXINFO` enforces a minimum size (660x260 logical). Per-monitor awareness comes from
foobar2000.exe's manifest. Only 100% has been seen on a real display.

**The timer** (D-011): there is none while stopped, paused or minimized. `sync_timer` (called from
`sync_window`, which every path ends in) starts a 200 ms timer only when a track plays, is not
paused, and the window is visible and not minimized; it stops it otherwise. The tick re-reads the
position so the seekbar moves smoothly between foobar2000's once-a-second time events.

**Test mode:** `MDPLAY_TEST_OFFSCREEN=1` creates the window at -32000,-32000 with
`SW_SHOWNOACTIVATE`, never calls `SetForegroundWindow`, and neither reads nor writes the saved
placement (D-010).

## Painting

`App::paint` composes the whole frame, top to bottom, with mdshared's `Painter` into an mdshared
`Bitmap` (BGRA, premultiplied alpha handled by the painter), then `WM_PAINT` blits it with a single
`SetDIBitsToDevice`. `WM_ERASEBKGND` is swallowed. `dirty` says whether a repaint is needed;
`sync_window` invalidates the window when it is set. The painter's font family list is fixed in the
shared crate ("Segoe UI Variable Text, Segoe UI, Inter, ..."), so Segoe UI wins over Inter;
changing that is a change in the shared repo.

Colours are the constants in `theme.rs` (the owner's dark foobar2000 look) and the same colours as a
`Palette`, so mdshared's menu draws in them.

## The toolbar

Logical px, in `layout()`: a toolbar 46 high with six transport buttons (stop, play, pause,
previous, next, random; 34 square, 2 apart), the playback-order dropdown (150 wide), the volume
slider (120 wide) with its dB text, and the menu button (≡) at the right edge; under it the seekbar
row (30 high) with the elapsed time at the left and the length at the right. The main area below is
a placeholder until Phase 2. The status bar is 26 high at the bottom.

- **Buttons:** Play is "unpause if paused, else start". Stop and Pause are dimmed while stopped. Play
  is tinted while playing, Pause while paused.
- **Playback order:** a dropdown of foobar2000's playback orders (`order_names`), opened as a popup
  menu; the active one is checked. Choosing sends `Action::Order(i)`. `refresh` re-reads the list only
  when it is empty, or when the active order moved and no popup is open; opening the dropdown
  (`open_order_menu`) re-reads it every time.
- **Volume:** foobar2000's -100..0 dB mapped with a square-root curve, `dB = -100 (1-t)^2`, so the
  quiet end is not crammed into the first pixels; the left end is -100 (mute, drawn "mute"); the
  wheel moves 2 dB per notch.
- **Seekbar:** the groove is drawn whenever the window is; the fill only while a track plays with a
  length above zero — the same test that shows the length text (`st.play.playing && len > 0.0`) — and
  the knob on top of that only while the pointer is over the seekbar or a drag is in progress. A drag
  shows the position; the seek is sent on release, and a drag only starts while playing a track that
  foobar2000 says is seekable, so a non-seekable stream moves nothing.
- **Menu (≡):** Preferences, Switch to Default UI (opens Preferences > Display, because the core has
  no API to set the module), Exit.

## The status bar

Left-aligned muted text. While playing, the title-format
`%codec% | %bitrate% kbps | %samplerate% Hz | %channels% | %playback_time%[ / %length%]`
formatted by foobar2000; "Playback stopped." otherwise. foobar2000 can override it (menu hints:
`override_statusbar_text`), and the override wins until it reverts. The window title is
"`[%artist% - ]%title% [mdplay]`" while a track plays or is paused, and "mdplay" when stopped or when
the title is empty.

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
and by any `WM_MOUSEMOVE` without `MK_LBUTTON` (a missed button-up). In test mode, a posted click
sets a flag so that the button-less move Windows sends on `SetCapture` counts as held.

Keyboard: an open popup consumes only Esc (close), Up and Down (step), Enter (choose) and the bare
modifier keys; any other key (Alt+F4, a shortcut) closes the popup and passes through to
foobar2000's shortcut manager (`mdp_host_key`). With no popup open, every key goes to the shortcut
manager. There are no tooltips yet.
