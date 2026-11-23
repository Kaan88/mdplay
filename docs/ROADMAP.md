# mdplay roadmap: stock foobar2000 parity

Goal: behave like a stock foobar2000 2.x install (no third-party components), with the user's own
look and their WebView panels (`profile\foo_uie_webview\*.html`) running unmodified.

Architecture (decided 2026-11-23):
- **Rust core** (audio, playlists, library, tags, title formatting), UI-independent and testable.
- **Native UI on [markdown-shared-rs](https://github.com/Kaan88/markdown-shared-rs)**, the stack mdview and
  mdedit use: winit window, software painter (`mdshared-ui::gfx`), parley text (`mdshared-text`), and its
  menus, menu bar, text field, scrollbar, tooltips/toasts, dialog frame, caption buttons/tabs, panes,
  settings form, command palette, palette/theme, keys, platform layer, placement and shadow.
  From `mdshared-app`: settings files, single instance (open files into the running player), file
  watching (library monitoring), fuzzy matching (quick search), crash reports, self-update.
  Not used: `mdshared-highlight`, the markdown-specific parts of `mdshared-app`.
  Portable: Windows first, Linux next. No web UI, no Slint, no Skia.
- **Pinned like the sister apps:** a git dependency on one commit of markdown-shared-rs, following its exact
  version pins (winit 0.30.13, parley 0.12) and edition 2024 (Rust 1.85+).
- **The shared repo stays lean.** Nothing mdplay-only goes into markdown-shared-rs, so it never lands in
  mdview's or mdedit's exe. mdplay's own widgets (multi-column playlist view with grouping, splitter/tab layout
  engine and Layout Editing Mode, seek/volume sliders, drag and drop between elements, album-art scaling,
  webview panel element) live in this repo. A widget moves to the shared repo only if it is truly generic
  and another app wants it, behind a feature flag if it adds dependencies.
- **User panels** are embedded webviews (`wry`: WebView2 on Windows, WebKitGTK on Linux) placed in layout
  slots, with a host API that reproduces foo_uie_webview's, so the same HTML files work in foobar2000 and in
  mdplay (on Linux through a small `chrome.webview` compatibility shim). Known limit: wry embeds child
  webviews only under X11, so Wayland sessions need XWayland or another hosting approach.
- **Platform layer** (mdshared-ui's, plus mdplay's audio output and media keys).
- **Layout editing** like Default UI: splitters, tab stacks, any element anywhere, saved to `layout.json`.
- Theme is a data file (colors, fonts, metrics) on top of mdshared palettes, defaulting to the user's dark Inter look.

Out of scope (third-party in the user's setup): ReFacets, waveform minibar,
UPnP, ASIO/WASAPI-exclusive outputs, DR meter, OpenLyrics, scrobbling, Discogs/MusicBrainz taggers.
Spotify is not dropped: it comes back as mdplay's first plugin (Phase 5).

## Phase 1: UI shell on markdown-shared-rs
- [ ] Window loop on mdshared-ui (window, chrome, painter, DPI, redraw on demand with damage rectangles)
- [ ] Element base in mdplay: hit-testing, focus, keyboard, mouse capture, reusing mdshared menus/text field/scrollbar/tooltips
- [ ] Layout engine: splitter (h/v), tab stack, element slots; drag-resize; persisted `layout.json`
- [ ] Layout Editing Mode: replace/split/add-tab/remove/move elements via right-click
- [ ] Elements: menu bar, toolbar (transport, order, volume, seekbar), playlist view, playlist tabs,
      playlist manager, status bar, album art, item properties, console
- [ ] Playlist view: virtualised rows, user columns (title format), album grouping with art column
- [ ] Theme file (colors, fonts, sizes); default matches the user's foobar2000 look
- [ ] WebView panel element: one embedded webview per panel, resized/hidden with its slot

## Phase 2: title formatting and metadata
- [ ] Full metadata model: every tag field (multi-value), technical info (codec, bitrate, rate, channels)
- [ ] Title formatting engine: `%field%`, `[...]`, `'literal'`, `$functions` (stock set), `%<multi>%`
- [ ] Columns, grouping, status bar, window title, sorting all driven by title-format strings

## Phase 3: panel host API parity (foo_uie_webview)
- [ ] `getFormattedText`, `getArtwork`, `requestSharedBuffer`, file/dir read, `execute`, metadb handles
- [ ] Page callbacks: `onPlaybackNewTrack`, `onPlaybackStop`, `onPlaybackPause`, `onPlaybackSeek`,
      `onVolumeChange`, `onTimer`, playlist callbacks
- [ ] **Visualizer feed improvements** (the WebView-in-foobar2000 shortcomings):
  - foobar2000 sends a sliding window with no position, so pages guess new frames from wall time and
    seam-match overlaps. mdplay adds `Position` (absolute frame of the window start), `StreamId`
    (changes on new track/seek), and `Latency` to `additionalData`; pages take exactly the new frames.
  - Window is aligned with what is audible (output latency compensated), not what was decoded.
  - Tick follows the display refresh instead of a fixed 50 Hz.
  - Pause/stop are explicit events instead of fingerprinting repeated buffers.
  - Pre-DSP ("source") and post-DSP ("what you hear") taps both available.
  - `visualizer_pro.html` gets a small patch to prefer `Position` when present (still works in foobar2000).

## Phase 4: stock feature parity
- [ ] Playback: orders (incl. Shuffle albums/directories, Random), stop after current, queue, follow modes
- [ ] Output device choice, buffer length, fade on pause/stop/seek, gapless
- [ ] ReplayGain (modes, preamp, clipping prevention), scanner (track/album)
- [ ] DSP Manager: stock DSPs (EQ, resampler, skip silence, downmix, etc. per foo_dsp_std)
- [ ] Media Library: folders, monitoring, Album List (view by title format), library search
- [ ] Search / filter (stock query syntax: `artist IS x`, `HAS`, `AND/OR/NOT`, `DURING LAST`)
- [ ] Properties dialog (metadata editing incl. multi-select, technical info, ReplayGain fields)
- [ ] Converter (stock encoders via command line), File Operations (move/copy/rename by pattern)
- [ ] Playlists: autoplaylists, sorting by pattern, remove duplicates/dead, locks, `.fpl`/m3u8 import
- [ ] Context menus (stock layout), keyboard shortcuts (editable), global hotkeys, media keys
- [ ] Preferences pages mirroring stock structure
- [ ] Stock visualisations (spectrum, oscilloscope, peak meter, spectrogram) as built-in elements
- [ ] Console, Playback statistics, Album art viewer, Selection properties, Quick search

## Phase 5: plugins, Spotify first
- [ ] Plugin API (Rust trait objects, loaded from `plugins\` as DLLs/.so): input sources for custom URI schemes,
      UI elements (panels), context-menu commands, preference pages, metadata/artwork providers
- [ ] **Spotify plugin**, ported from `Desktop\foobar_plugin` (foo_librespot):
  - Reuses `librespot-bridge` (go-librespot) and its protocol (`proto/PROTOCOL.md`) unchanged; only the
    client side moves from the C++ foobar2000 component to a Rust plugin. Transport: named pipe on Windows,
    Unix socket on Linux.
  - Playback through mdplay's own pipeline (DSP, ReplayGain, visualizer feed), sample-accurate seeks,
    tags, ReplayGain from Spotify loudness, album art, "Add Spotify link", login/bitrate preferences.
  - Then its planned features: Spotify tab (library, made-for-you, playlists, search), synced
    "Spotify · <name>" playlists, Spotify context submenu, link drag-and-drop, `%__spotify%`/`SOURCE` field.

## Phase 6: polish
- [ ] Startup speed, large libraries (100k+ tracks), memory
- [ ] Import foobar2000 config bits where practical (playlists, columns, layout as a starting point)
