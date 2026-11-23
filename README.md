# mdplay

**mdplay is becoming a custom user interface component for foobar2000** (x64), drawn with [markdown-shared-rs](https://github.com/Kaan88/markdown-shared-rs) and hosting the user's WebView panels; see [`docs/ROADMAP.md`](docs/ROADMAP.md).

**Phase 1 (skeleton) is built**: `component/` (C++ shim) + `ui-rs/` (Rust UI staticlib) produce `foo_ui_mdplay.dll`. Build with `scripts/build.ps1`, try it with `scripts/testbed.ps1` + `scripts\install.ps1`; see [`docs/PHASE1.md`](docs/PHASE1.md).

The code currently in `src/` and `ui/` is the earlier standalone player (Rust + Slint, own audio engine), kept until the component replaces it.
Playback rules were taken from a static analysis of `foobar2000.exe` (see [`docs/MECHANICS.md`](docs/MECHANICS.md)).

![mdplay](docs/screenshots/current.png)

## Features
- Playlists with undo/redo, playback queue, resume of last track/position
- Playback orders: Default, Repeat (playlist), Repeat (track), Shuffle (tracks); cursor/playback follow modes
- Formats via rodio/symphonia (MP3, FLAC, WAV, OGG, M4A/AAC) plus Opus (`opus` + `ogg`)
- Media library (folder scan, artist/album tree, search)
- 10-band equalizer with preamp & presets, spectrum + peak visualizer
- ReplayGain (track/album) and an EBU R128 scanner that writes tags
- File tools: convert to WAV, rename from tags, move, send to recycle bin
- Global media keys, light/dark theme

## Build & run
Requirements: Rust (stable, MSVC toolchain) and CMake (needed by the `opus` crate; `.cargo/config.toml` sets `CMAKE_POLICY_VERSION_MINIMUM`).

```powershell
cargo run --release
```

`mdplay.exe --screenshot out.png` renders the window for ~2 s, saves a PNG and exits.

## Layout
| Path | Contents |
|---|---|
| `src/main.rs` | App entry, UI wiring and event handlers |
| `src/core.rs` | Player state, playlists, playback orders, persistence |
| `src/dsp.rs` | Equalizer, sample tap, spectrum/peak analysis |
| `src/tools.rs` | Library scan, ReplayGain scan, convert/rename/move, media keys |
| `src/opusfile.rs` | Opus/Ogg decoder |
| `ui/app.slint` | Slint UI definition (Fluent style) |
| `build.rs` | Slint compile + Windows manifest |
| `docs/` | Mechanics sheet (`MECHANICS.md`, `mechanics.json`), screenshots, reverse-engineering notes and evidence (`reverse-engineering/`) |
| `archive/legacy-nwg/` | Earlier native-windows-gui prototype fragments (not built) |
| `archive/patch-scripts/` | One-off Python scripts used to apply feature batches (already applied) |
| `research/craft-run/` | Metadata and logs from the generation run (checks, activity log, usage) |

## Status
Builds and starts; playback mechanics are documented but not yet measured against the original at runtime.
Private project — not affiliated with foobar2000.
