# The standalone mdplay (superseded)

The first mdplay: a player in Rust + Slint with its own audio engine (rodio/symphonia, an Opus
decoder, a library scan, an equalizer, ReplayGain). It was replaced on 2026-11-23 by the foobar2000
user interface component at the root of this repository (`docs/DECISIONS.md`, D-001).

It is kept for reference and is not built or tested any more. To build it: in this folder,
the repository or run in place: `cargo run --release` (needs CMake for the `opus` crate; `.cargo/config.toml` sets
`CMAKE_POLICY_VERSION_MINIMUM`).

| Path | What |
|---|---|
| `src/` | `main.rs` UI wiring, `core.rs` player and playlists, `dsp.rs` equalizer and analysis, `tools.rs` library and file tools, `opusfile.rs` |
| `ui/app.slint` | the Slint UI |
| `screenshots/` | pictures of it |

The playback rules it implemented were taken from `docs/MECHANICS.md` (kept in `docs/`).
