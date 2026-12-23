# Phase 1: skeleton (as built)

> History: mdplay as it was on 2026-11-23. For what is true now, read [STATE.md](STATE.md).

mdplay as a foobar2000 **user interface module** (`foo_ui_mdplay.dll`, x64). Window, toolbar, status bar;
everything else is still foobar2000's. Spec: `docs/PLAN.md` (Architecture, Phases > 1).

![stopped](screenshots/phase1.png)
![playing](screenshots/phase1-playing.png)

(Both captured from the testbed with PrintWindow while the window sat off-screen; playback was digital silence, volume at -94 dB.)

## Layout of the repo
| Path | What |
|---|---|
| `component/` | C++ shim (MSVC, foobar2000 SDK). `src/ui.cpp` the `user_interface` service, `src/host.cpp` SDK wrappers + play_callback, `src/mdplay_abi.h` the C ABI, `Directory.Build.targets` static CRT, `foo_ui_mdplay.vcxproj` |
| `ui-rs/` | Rust staticlib `mdplay-ui` (own `[workspace]`, so the repo root still builds the old player). `win.rs` Win32 window, `ui.rs` state/layout/painting/input, `theme.rs`, `host.rs` safe wrappers of the shim's C ABI, `lib.rs` the exported `mdp_ui_*` functions |
| `scripts/` | `build.ps1`, `fetch_sdk.ps1`, `testbed.ps1`, `install.ps1`, `start-testbed.ps1`, `stop-testbed.ps1`, test helpers `post.ps1`, `screenshot.ps1`, `seed/config.sqlite` |
| ignored | `component/third_party/` (SDK), `component/build/`, `ui-rs/target/`, `testbed/`, `dist/` |

## Design decision: no winit, a plain Win32 window
foobar2000 owns the main thread's message loop and calls `user_interface::init` on it; winit's `EventLoop::run` wants to own
that loop, so it cannot be used. Rust creates a `WNDCLASSEX` window itself (windows-sys), with its own WndProc, inside `init`.
The WndProc calls foobar2000's `HookProc` **first** for every message (global shortcuts, taskbar, session end...),
then its own handler. Painting: mdshared's `Painter` draws into an mdshared `Bitmap` (BGRA), `WM_PAINT` blits it with one
`SetDIBitsToDevice` (whole frame composed off-screen, `WM_ERASEBKGND` swallowed: no flicker).

Evidence: `mdshared-ui` has no winit-free feature, so winit 0.30.13 is *compiled* in (a dependency of the crate), but its
event loop is never touched; `Painter`, `Gfx`, `Menu`, `Palette`, glyph icons and `Bitmap` are plain software code with no window
dependency (the crate doc says "No window loop; the application owns that"). The result links into a static-CRT DLL whose imports
are only system DLLs + foobar2000's `shared.dll` (`dumpbin /dependents`: no msvcp140/vcruntime), loads in foobar2000
2.26.3 x64 and runs (see Verification).

Other choices
- **Chrome**: native caption with Windows 11 dark mode (`DWMWA_USE_IMMERSIVE_DARK_MODE`) plus caption/text colours set to the toolbar colours. mdshared's custom caption buttons are left for later: they need hit-testing and snap handling that is easier once the layout engine exists.
- **DPI**: `GetDpiForWindow` scale, repaint on `WM_SIZE`, `WM_DPICHANGED` applies the suggested rect; min size via `WM_GETMINMAXINFO` (per-monitor awareness comes from foobar2000.exe's manifest). Only 100 % was exercised.
- **Font**: mdshared's family list is fixed in `gfx.rs` ("Segoe UI Variable Text, Segoe UI, Inter, ..."), so Segoe UI wins over Inter. Changing that needs a change in the shared repo (not done; it must stay lean).
- **Volume slider**: foobar2000's -100..0 dB mapped with a square-root curve (`dB = -100 (1-t)^2`), wheel = 2 dB per notch; left end = -100 (mute, shown "mute").
- **Seek**: drag shows the position, the seek is sent on release. Play button = unpause if paused, else start.
- **Updates**: `play_callback_static` events (new track, stop, pause, seek, time, volume) call `mdp_ui_event`, which re-reads state; a 200 ms timer also polls (position, order, state), so playback-order changes made elsewhere show up too.
- **Closing the window** runs foobar2000's Exit command; `shutdown()` then destroys the window.
- **Placement** saved to a `cfg_string` (`rcNormalPosition,maximized`) on `WM_EXITSIZEMOVE` and at shutdown; restored only if still on a monitor.
- **Re-entrancy**: input only queues `Action`s; they run after the app state's `RefCell` borrow is released, because host calls (e.g. Exit) can call `shutdown` synchronously. Every `extern "C"` entry and the WndProc are wrapped in `catch_unwind`.
- **Test mode**: `MDPLAY_TEST_OFFSCREEN=1` creates the window at -32000,-32000 with `SW_SHOWNOACTIVATE`, never calls `SetForegroundWindow`, and neither reads nor writes the saved placement.
- **Drags**: (capture is set on button-down and released only after the button-up is handled, since ReleaseCapture sends WM_CAPTURECHANGED synchronously) a drag/press is cancelled on `WM_CAPTURECHANGED` (capture went elsewhere) and by any `WM_MOUSEMOVE` without `MK_LBUTTON`. An open popup consumes only Esc/Up/Down/Enter; any other key (Alt+F4, shortcuts) closes it and passes through.
- **C++ side**: every `mdp_host_*` catches C++ exceptions (reported with `console::complain`) and returns a safe default; the title-format cache is file-scope and cleared in `shutdown()` via `mdp_host_shutdown`.
- **Placement** is stored in screen coordinates (converted from/to the workspace coordinates of `WINDOWPLACEMENT`), clamped into the nearest monitor's work area on restore; a window minimized from maximized is saved as maximized.
- **Scripts**: Release only (a Debug MSBuild config would mix `/MTd` with the release Rust lib). `testbed.ps1` only deletes a `-Dest` strictly inside the repo that carries its `.mdplay-testbed` marker and never overlaps the source install; `start/stop-testbed.ps1` require the marker; `install.ps1` refuses if any foobar2000 process has an unreadable path (elevated).

## C ABI (`component/src/mdplay_abi.h`)
Rust exports (called by the shim): `mdp_ui_init(hook, flags) -> HWND`, `mdp_ui_shutdown`, `mdp_ui_activate`, `mdp_ui_hide`, `mdp_ui_is_visible`,
`mdp_ui_override_status(text|NULL)`, `mdp_ui_show_now_playing` (no-op), `mdp_ui_event(kind, value)` (NEW_TRACK, STOP, PAUSE, SEEK, TIME, VOLUME, ORDER).

Shim exports (called by Rust, main thread only): `mdp_host_pb_command(stop|play|pause|prev|next|random)`, `pb_state/position/length/seek`,
`volume_get/set`, `order_count/name/get/set`, `format_playing(script, buf, cap)` (compiled title format cached, `playback_format_title`),
`cmd(preferences|exit|switch_default_ui)`, `key(vk)` (foobar2000 keyboard shortcuts via `keyboard_shortcut_manager::on_keydown_auto`),
`cfg_get/cfg_set` (placement), `log` (console). Strings are UTF-8; buffer functions return the length or -1.

## Build / install / test
```powershell
.\scripts\build.ps1 [-Clean]           # cargo build (ui-rs) + MSBuild Release|x64 (static CRT) -> component\build\Release\x64\foo_ui_mdplay.dll, dist\foo_ui_mdplay.fb2k-component
.\scripts\testbed.ps1                  # testbed\: copy of Desktop\foobar2000 program files (no profile), fresh profile, mdplay selected, test_silent.wav
.\scripts\install.ps1 [-Target <dir>]  # -> <dir>\profile\user-components-x64\foo_ui_mdplay\ (default testbed; refuses if that foobar2000 is running)
```
`fetch_sdk.ps1` (called by build) copies the SDK sources from the sibling `foobar_plugin` checkout (or downloads the official archive) into the ignored `component/third_party/`.

Silent, non-intrusive automated runs (no focus change, no cursor movement, no sound):
```powershell
$id = [int](.\scripts\start-testbed.ps1)             # MDPLAY_TEST_OFFSCREEN=1
.\scripts\post.ps1 -ProcessId $id -X 416 -Y 23       # POSTed WM_MOUSEMOVE/LBUTTON (client px); -Wheel n; -Close
.\testbed\foobar2000.exe /play .\testbed\test_silent.wav   # /pause /stop work too
.\scripts\screenshot.ps1 -ProcessId $id -Out x.png   # PrintWindow, works off-screen
.\scripts\stop-testbed.ps1
```
Client coordinates (100 %): buttons stop/play/pause/prev/next/random centred at x = 27, 63, 99, 135, 171, 207 and y = 23; order dropdown x 240..390; volume x 416..520; seekbar y 46..76; menu button x = client width - 27.

## Switching the real foobar2000 to mdplay and back
1. Close foobar2000. Run `.\scripts\build.ps1`, then `.\scripts\install.ps1 -Target <install>` (or install `dist\foo_ui_mdplay.fb2k-component` via Preferences > Components).
2. Start foobar2000: it shows "New user interface module(s) found"; pick **mdplay**. (Otherwise Preferences > Display > User interface module > mdplay > OK; it restarts.)
3. **Back**: mdplay's ≡ menu > "Switch to Default UI..." opens Preferences > Display (the core has no API to set the module); choose "Default User Interface", OK, confirm the restart. If mdplay's window is unusable: start foobar2000 in safe mode, or delete `profile\user-components-x64\foo_ui_mdplay\`, then pick the Default UI in the dialog.

## Verification (what was actually run, foobar2000 v2.26.3 x64 testbed)
- Clean build (`build.ps1 -Clean`) succeeds; DLL 2.6 MB, imports only system DLLs + `shared.dll`.
- Testbed starts with `foo_ui_mdplay.dll` loaded (process modules) and mdplay as the UI; window title "mdplay", status "Playback stopped."
- `/play` of a silent 60 s WAV: title `test_silent [mdplay]`, status `PCM | 1411 kbps | 44100 Hz | stereo | 0:02 / 1:00`, seekbar and times advance; pause (posted click) holds, a seek click jumps to ~0:30, stop returns the title to "mdplay" and the status to "Playback stopped."; next/prev/random buttons, the playback-order dropdown (Default <-> Random confirmed in the core), volume click (-100 dB, "mute") and wheel (-94.0 dB) work; the ≡ menu opens and its Exit item exits foobar2000 cleanly; `WM_CLOSE` (what the X button sends) exits cleanly; the placement string is written and restored on the next start (checked in an earlier on-screen run, before test mode existed).
- Fallback: with mdplay selected, ≡ > "Switch to Default UI..." opened Preferences > Display; choosing "Default User Interface" + OK + restart brought up Default UI ("foobar2000 v2.26.3"). From a profile that never selected a UI, the "New user interface module(s) found" dialog lists both and either can be chosen.

## Known limitations / risks
- **foo_ui_std.dll cannot be removed from a foobar2000 2.26.3 install**: without it the core stops at "Internal error - one or more of the installed components have been damaged", even with mdplay selected (tried). The testbed therefore keeps it and selects mdplay through a seeded `config.sqlite` (`scripts/seed`).
- No main area yet (placeholder), no menu bar, no tooltips; keyboard: keys are forwarded to foobar2000's shortcuts, Esc/Up/Down/Enter work in popups. `show_now_playing` is a no-op; `hide()` minimizes.
- `override_statusbar_text` is implemented but was not provoked in the testbed (the core calls it for menu hints), so it is untested.
- Only 100 % DPI and one monitor were exercised; `WM_DPICHANGED` is unverified. mdshared caption buttons not done.
- Core dialogs (Preferences, error popups) are real windows that mdplay cannot move off-screen; automated tests avoid opening them.
