# Plan

What mdplay is, what it is not, the budgets, and the phases. The decisions behind it are in
`docs/DECISIONS.md`; where it stands is in `docs/STATE.md`.

## What it is

A foobar2000 **user interface component** (like Default UI, `foo_ui_std`) with the owner's own look,
custom-drawn with markdown-shared-rs, hosting other components' panels, foo_webview2's included
(D-041). foobar2000 keeps
doing everything else, so its stock behaviour and every installed component come for free (D-001).

- **Target:** foobar2000 2.26+ **x64**, portable install at `Desktop\foobar2000` (D-002). An x86
  build is not planned.
- **Linux through Wine is in scope** (D-004). mdplay stays Wine-friendly: plain Win32 and GDI
  blits of a software-painted bitmap, no Direct2D, DirectComposition or other APIs Wine renders
  badly. Phases are merged once they run on Windows; Wine is checked once, as the last goal
  (D-019).
- **Install:** `profile\user-components-x64\foo_ui_mdplay\foo_ui_mdplay.dll`. Chosen in
  Preferences > Display > User interface module; Default UI stays installed as the fallback.

## What it is not

- Not a player: no audio engine, decoder, library database or playlist storage (D-001, D-008).
  The first mdplay was one; it is in `archive/standalone/`.
- Not online unless asked: lyrics, artwork and ListenBrainz lookups each have a switch, off by default
  (D-270). Scrobbling is foo_scrobbler's (D-271.1).
- Not a place for code another app could use: that goes to markdown-shared-rs first (D-012).
- Not a copy of foobar2000's stock elements: they are hosted, not rewritten (Phase 4).

## Architecture

- **C++ shim** (`component/`, MSVC, foobar2000 SDK): registers the `user_interface` service and
  wraps the SDK services mdplay needs behind a small C ABI (D-003). Static CRT (D-007).
- **Rust staticlib** (`ui-rs/`): the window, painting, toolbar, layout engine, elements and theme, linked into the DLL. It talks to foobar2000 only through the shim's C ABI
  and its callbacks (playback, playlist, library, selection).
- **markdown-shared-rs at a pinned commit** for the painter, text, menus, text field, scrollbar,
  tooltips, dialog frame, caption buttons/tabs, panes, settings form, palette/theme, keys and
  platform glue (D-005). winit cannot own the host's loop, so mdplay drives a plain Win32 window
  and uses only the painter and the widgets (D-006).
- **The shared repo stays lean.** Nothing mdplay-only goes into markdown-shared-rs, so it never
  lands in mdview's or mdedit's exe. mdplay's widgets (playlist view, layout engine and editing,
  element hosting, album-art scaling) stay here; a widget moves to the shared repo only if it is
  truly generic and another app wants it, behind a feature flag if it adds dependencies (D-012).

## The budgets

They are measured, before and after a change (`docs/CODE.md`, "Measure"). These are the targets,
set before Phase 2; tighten them by what is measured.

| Budget | Target | How it is measured |
|---|---|---|
| Added foobar2000 startup time | under 50 ms between `mdp_ui_init` being entered and the first frame painted | the time of `win::create`, and start-to-window time of the testbed against Default UI |
| Private memory added | under 15 MiB over foobar2000 with Default UI, same profile | private bytes of the testbed process with mdplay against Default UI |
| Frame time | a full repaint under 8 ms at 1100x700, at 100% and at 150% | the shot runner prints the time of each render |
| CPU at idle | none: stopped, paused or minimized, the process's CPU time does not grow | CPU time of a testbed instance over 60 s, off-screen, silent, before and after |
| Nothing new on the launch path | `init` creates a window and paints once; nothing is scanned, loaded or fetched | read the diff of `win::create` |

Which of these have been measured, and the figures, are in `docs/STATE.md`.

## What foobar2000 provides (no reimplementation)

Playback, output, DSP, ReplayGain, gapless, library, search, title formatting
(`titleformat_compiler`), album art (`album_art_manager_v2`), Properties, Converter, File
Operations, Preferences, keyboard shortcuts, media keys, playlists and autoplaylists, context
menus (`contextmenu_manager`) and main menu (`mainmenu_commands`) including every installed
component's commands, Spotify via foo_librespot.

## Wine notes

- Drawing: the software Painter + `SetDIBitsToDevice` path chosen in Phase 1 uses only GDI blits:
  safe.
- Fonts: parley/fontique enumerates system fonts and fallbacks through DirectWrite on Windows
  builds; glyphs are rasterised by swash, not DirectWrite. Wine's dwrite covers enumeration but
  needs checking (Inter, Segoe UI substitutes, CJK/emoji fallback). Fallback plan: load font files
  directly from the profile/Wine fonts folder.
- Dark title bar (`DwmSetWindowAttribute`) is a no-op under Wine; acceptable, or draw our own
  caption later.
- Hosted DUI elements (Phase 4) keep their own rendering: elements that draw with Direct2D
  (several visualisations) stay broken under Wine. mdplay's own built-in replacements (spectrum,
  peak meter) drawn with the Painter are the Wine answer, so they are in Phase 4.
- WebView2 under Wine is unreliable. foo_webview2's panels are hosted, not mdplay's (D-041), so
  whether they run under Wine is checked in Phase 8 (D-019); they may simply not, and mdplay has
  no fallback of its own for them.
- Testing: a Wine prefix with a copy of foobar2000 (Linux machine or WSL2 + WSLg); scripts like
  the Windows testbed, off-screen and silent.

## Phases

### 1. Skeleton (merged)
- [x] Shim + staticlib build (x64), install script, selectable as UI module, clean switch back to Default UI
- [x] Window: native caption in Windows 11 dark mode (custom mdshared caption later), painter running, DPI aware
- [x] Wine check of the Phase 1 build: run with Phase 3 slice 2a, 2026-11-24 (D-019); resize and
      placement with no window manager are left for the final check
- [x] Toolbar: transport, playback order, volume, seekbar, wired to `playback_control`; status bar text by title format
- [x] Unit tests, shots, no CPU at idle, CI (the conventions step)

### 2. Layout engine and editing
- [x] Splitters (h/v), tab stacks, element slots, drag-resize
- [x] Tab clicks: the strip chooses the active slot
- [x] The layout saved in foobar2000's config (cfg_var), read at start, written on a finished change
- [x] Export/import of the layout text to a file, and saved layouts switched in Layout Editing
      Mode (D-070)
- [x] Panes hidden and shown from the main menu, dividers locked (D-071, D-072)
- [x] Layout Editing Mode: replace, split, add as tab, remove, move by drag, cut and paste,
      undo and redo, reset to the default layout (D-022)
- [x] Menu bar built from `mainmenu_commands` (all components' items appear), command palette over the same
      (the menu bar L2 and D-028, the palette D-038)
- [x] What the owner's own Default UI layout needs and mdplay lacks (D-100 to D-105; found converting their
      `theme.fth` by hand, 2026-11-29; limiting now, ahead of the column model):
  - [x] A split inside a tab (a tab holds a whole sub-layout, not one element)
  - [x] More than one instance of the same hosted element (slot id and saved settings are one
        per GUID today), so several foo_webview2 pages can sit side by side
  - [x] Each hosted element's settings carried in the layout and in an exported layout file
        (the foo_webview2 page, ReFacets' facets, Playlist Manager's columns)
  - [x] Tab names set by the owner
  - [x] An empty placeholder element
  - [x] Something standing for Default UI's "Toolbar Header" container, or a documented reason not to

### 3. Playlist elements
- [x] Playlist view: virtualised, title-format columns, album grouping with art column, the owner's current columns
  - [x] S1: the active playlist with virtualised rows, one title-format column
        (`%list_index%. %artist% - %title%`), playing/selection/focus marks, wheel and scrollbar,
        click/double-click, list keys (D-016)
  - [x] S2a: the owner's columns (Default UI's stock five by default, one host call per row) and a
        header row above each album group, built off the main thread above 2000 items (D-017, D-018)
  - [x] S2b: the right-click menu from `contextmenu_manager`, drawn by mdplay (D-020)
  - [x] S2c: an album art column (`album_art_manager_v2`, fetched and decoded off the main thread,
        short albums padded so a cover is never cut) (D-021)
- [x] Inline search: type-to-find in the playlist view (D-035)
- [x] Drag and drop: rows reordered, files and folders from Explorer (D-036); rows copied to
  another playlist's tab or manager row (D-037)
- [x] Right-click menu from `contextmenu_manager` (the playlist's, S2b)
- [x] Playlist tabs over the view and the `playlists` manager element (D-037)
- [x] The Album art and Now playing panes drawn by mdplay; the art column hidden or sized from the
      layout menu; covers re-read on a new track and on activation; small covers scaled up (D-076 to D-079)
- [x] A column header over the view, sorting by a click through foobar2000 (one undo step, a second
      click descending, refused for a locked playlist) (D-058)
- [x] Grouping presets (none, artist / album, album, artist, directory, date) from the header's menu
      and the layout menu, kept in their own configuration key (D-059); no header band over streams
      and untagged files, no `?` in Track no (D-060)
- [x] Drag column dividers to change widths and drag column titles to change order (D-180, D-181).
- [x] F2 edits tags inline through foobar2000's metadata updater (D-182, D-183).
- [ ] From Default UI and Columns UI (2026-11-29, the owner's pick of what is useful):
  - [x] Rows dragged out to Explorer, other programs and other playlist windows (D-200)
  - [x] Subgroups for artist then album and album then disc (D-190)
  - [x] Custom title-format keys and header text for both grouping levels (D-191)
  - [x] Collapse and expand either grouping level (D-192)
  - [ ] A rating column set by a click (through the installed play-count component's commands)
  - [x] Playlist tabs reordered by a drag, middle click closes a tab, and double click on the
        empty strip makes a new playlist (D-202)
  - [x] The tab strip hidden when there is one playlist (Default UI's option; D-132)
  - [x] Album art: a double click opens foobar2000's viewer; front, back and disc art cycled
        (D-120: and the artist picture; from the pane's menu, a click and the wheel)
  - [x] The window title from foobar2000's own title format setting (check, then fix): Default
        UI's is not readable, so the look's own script (D-113)
  - [x] A notification area icon with Default UI's minimize, close and icon choices (D-110 to D-112)
  - [x] The seek bar: a tooltip with the time under the pointer; check the wheel on the volume
        (D-131; tooltips fade, D-130)

### The look (D-024), before the rest of Phase 3
The owner's look from `mockup/html`, as a setting with their choice as the default. In order:
- [x] L1. The look as data: the colour constants become a palette read at paint time; the four
      themes and four accents (album art made readable, System from Windows); corners, shadows,
      menu rows, joined menus (shared `menu::Look`), row and scrollbar styles; one saved setting
      and a Look dialog (D-025)
- [x] L2. The menu bar from `mainmenu_commands` (Phase 2's item), hidden until Alt or F10 by
      default, or on its own row or in the toolbar; its menus joined to their titles
- [x] L3. Toolbar choices: one Play/Pause or separate buttons; the seek bar's row
- [x] L4. Motion through the shared `anim`: menus, hover fades, tabs and panes, controls; speed
      and submenu delay; a timer only while something moves (D-011)
- [x] L5. The Cards depth
- [x] L6. The title bar drawn by mdplay, with snap layouts; Windows' own kept as a choice
      (D-033; answered by mdplay's own window procedure, shared `snap` is winit's)
- [x] L7. Acrylic and Mica behind the bars and the art pane (shared `frost`), measured; solid
      where DWM has none (D-034)

### 4. Hosting Default UI elements
- [x] Host any DUI element (`ui_element` instances) in a slot (D-039): stock ones (Album List, Properties, Console,
      Spectrum, Peak meter, Album art, ...) and components' (foo_webview2 panels, waveform minibar, OpenLyrics, ...)
- [x] Feed them mdplay's theme through the element callback (colours, fonts, dark mode), so they match (D-039)
- [x] Built-in spectrum and peak meter drawn with the Painter (Wine-safe replacements for Direct2D visualisations) (D-040)
- [x] The owner's current WebView panels keep working as-is at this point (D-041; foo_webview2 hosted; off-screen testbed, on screen unverified)
- [x] Visualizer: the owner's visualizer_pro made native (D-140 to D-149): its own analysis of the audio heard
      (after DSP from the stream, before DSP from "mdplay tap"), bars by band power, a BS.1770 / EBU R 128 loudness
      column, a spectrogram, the display's rate aimed at the blank, its settings in the look and the pane's menu
- [ ] Visualizer, on screen: the owner looks (a 1 kHz -20 dBFS tone sits on -20, a sweep draws a straight line,
      smoothness at the monitor's rate) and puts mdplay tap first in the DSP chain to see before DSP

### 5. mdplay WebView element (better visualizer feed): dropped (D-041), foo_webview2 is hosted instead
Kept as a record of what was dropped, not to be built:
- ~~mdplay's own WebView2 element, API-compatible with foo_uie_webview/foo_webview2 (`getFormattedText`,
      `getArtwork`, `requestSharedBuffer`, `onTimer`, `onPlaybackNewTrack`, ...), so the same HTML files run~~
- ~~Feed from `visualisation_stream::get_chunk_absolute`: exactly the samples since the last read, by
      timestamp, with `Position`, `StreamId` (new track/seek) and `Latency` in `additionalData`; tick at display
      rate; explicit pause/stop events; optional pre-DSP tap. Ends the overlap guessing and seam matching.~~
- ~~Small patch to `visualizer_pro.html` to prefer `Position` when present (still works under foo_webview2)~~

### 6. Spotify
- [x] foo_librespot stays a separate component (already works on x64); nothing of it is changed for mdplay
- [x] Its Spotify tab is foo_librespot's Default UI element (its ROADMAP Phase 3, v0.4.0), hosted by mdplay as
      any element (D-039, D-057): offered under Media Library Viewers, in a pane or a tab stack, kept across a
      restart, hidden and named in Layout Editing Mode, a placeholder when foo_librespot is removed; opaque under
      Mica and Acrylic, its keyboard focus kept across Alt+Tab (D-057). The synced "Spotify · <name>" playlists
      and the context submenu are foobar2000's playlists and menus, which mdplay already shows. Checked in the
      testbed with foo_librespot 0.3.1 (the built DLL there) and no Spotify account; the signed-in tree, its
      item menu by Shift+F10 or the Apps key, and the 0.4.0 build were not tried

### 7. Polish
- [x] A look file to share (colours, metrics) beside the Look submenu of D-024 (D-042; fonts
      wait on a shared opt-in, the owner's call)
- [x] Startup cost, memory, large playlists (D-046: measured against Default UI up to 100 000
      items; the first paint's font lookup moved to a worker to keep a warm start under 50 ms;
      a first start after an install, with a cold page cache, passes 50 ms)
- [ ] ~~Optional: import the current DUI layout (`profile\theme.fth`) as a starting layout~~ (dropped, D-230)

### 8. Wine (the last goal, D-019)
- [x] One check of everything built, under Wine with a real window manager, before the first release
      (D-258; clipping at 150% scaling accepted as Wine's limit, D-259):
      painting and fonts, input, resize and placement (open since the 2026-11-24 run), DPI, playback

### 9. After 1.0.0
- [x] Version 1.0.0 released, 2026-12-07
- [x] The repository made public (D-259)
- [x] The owner's layout has no foo_webview2 panel left: mdplay's own panes, OpenLyrics and the
      hosted elements cover it. foo_webview2 can still be hosted (D-041)

### 10. 1.2.0: lyrics and artwork (D-270)
- [x] Online access: one switch per service, all off by default; lookups off the main thread, cancelled
      on a track change, never on the launch path
- [x] Lyrics element: foobar2000's lyrics folder first, then tags, then LRCLIB matched on artist, title
      and length. Synced lines scroll over the dimmed cover with the current one marked; plain text;
      an offset; a search for another version; "Save to lyrics folder"
- [x] Artwork: the track's own covers first, then Deezer, MusicBrainz and TheAudioDB (D-275).
      Artist and album must both match, in any script; the largest usable returned size; duplicates dropped; a
      slideshow with artist pictures
- [x] Downloads in a size-capped folder under Windows' temp folder; "Save to album folder"
- [x] The "Show backdrop" fix held for 1.1.1 goes out here

- [ ] Owner visual approval and live service checks. iTunes is excluded under its current terms (D-275).

### 11. A scrobbler of our own: dropped (D-271.1), foo_scrobbler is used instead

### 12. 1.3.0: ListenBrainz, ratings, columns
- [ ] ListenBrainz pane (D-271.2): profile (recent, top artists, albums and tracks, stats) and info on
      the playing artist, album or track, with the artist's biography from Wikipedia (D-271.3); a love button through foo_scrobbler's commands when it is installed
- [ ] The rating column of Phase 3, through the Playback Statistics component
- [ ] A column editor

### 13. 1.3.1: what is left
- [x] F2, grouping, storage, header and drag corrections (D-276 and D-277)
- [x] Tap spill recovery during format growth, remote archive filtering and a shared tray timeout
- [ ] Correlate seeks with chain-edit flushes if the SDK provides ordering (D-245)
- [ ] Check actual inter-window drops and Explorer on the owner's PC
- [ ] One Wine check of everything since 1.0.0, last
