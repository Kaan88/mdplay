# mdplay mockup

A window that runs mdplay's real interface code with no foobar2000, with the new pieces from
markdown-shared-rs `feat/anim` (e08f3dc) put where they would go, and the menus' look from the
branch `wk/menulook` made off it. It is a mockup for the owner to look at. Nothing here is part
of `foo_ui_mdplay.dll`, and `ui-rs/` is not changed by it.

It builds against the shared worktree `..\..\mds-wt\menulook` through a `[patch]` in
`Cargo.toml` (that branch is not pushed), so it builds on this PC only until the branch is.

```powershell
cd mockup
cargo run --release
```

## The HTML prototype (`html/`)

`html/index.html` and `html/app.js` are the look in plain HTML and script, made to compare every
open choice by eye: themes, accents, Mica and Acrylic, corners, shadows, depth, joined menus,
motion, title bar, menu bar, seek bar, transport, rows and scrollbars, all in a tweaks panel.
Its defaults are the owner's choice (D-024); "Copy choices" gives the panel's state as JSON.
No build and nothing fetched; the browser pane will not run it from a file, so serve it:

```powershell
python -m http.server 8765 --bind 127.0.0.1 --directory mockup\html
```

and open `http://127.0.0.1:8765/`. From a console, `__set({theme: 'light'})` changes a choice and
`__at(x, y, zoom)` shows the window at a point and a zoom, for close looks.

## How it is made

- **mdplay's own code, unchanged.** `src/main.rs` compiles `art`, `ctxmenu`, `host`, `layout`
  and `playlist` (with their children) and `theme` straight from `../ui-rs/src`, against the
  shared crates at e08f3dc. That is the same source mdplay builds today.
- **A fake foobar2000.** `src/shim.rs` answers every `mdp_host_*` function of the C ABI from a
  made-up library (`src/data.rs`, seven fictional albums with painted covers, `src/covers.rs`).
  Playback is a clock; it starts 13 minutes into a 58-minute mix that has chapters.
- **Three forks.** `src/ui.rs`, `src/win.rs` and `src/ctxmenu.rs` are copies of mdplay's, changed
  where the new pieces go. Every change is marked `MOCKUP:`, so `git diff --no-index ui-rs/src/ui.rs mockup/src/ui.rs`
  shows what wiring them into the real UI would touch. The `ctxmenu` fork changes one line (each
  level takes the style's menu look); its 23 tests stay with the original.
- **The new pieces** live in `src/extras.rs`. Two more files were written for this:
  `src/sections_list.rs` (the playlist on `sections`) and `src/signal.rs` (made-up audio levels).

## Where each new piece is

| Piece | Where |
|---|---|
| `submenu` | A menu bar above the toolbar: File, Edit, View, Playback, Library, Help, with cascades. F10 opens it. The playlist's right-click menu is still mdplay's own (D-020) |
| `knob` | Volume, in place of the slider: drag up and down, wheel, double click for 0 dB |
| `seek` | The seekbar row: chapter marks cut into the track, and a tooltip with the time and chapter under the pointer |
| `spectrum`, `meter` | The **Spectrum** tab: 48 bars on a log axis with held peaks, and a stereo peak meter. View > Visualisations > Spectrum in meter zones |
| `cover` | The **Album art** pane, and the **Now playing** tab's background and text colours taken from the cover |
| `waveform` | The **Now playing** tab: the track's waveform, with the part played in the accent |
| `tokens` | View > Accent from album art: the cover's accent, made readable on mdplay's page, used by the new pieces |
| `sections`, `viewport`, `hscrollbar`, `table` | View > Playlist view > Sections: album headers that stick and collapse (chevron, or double click the header), a column title bar with resizable columns, six extra columns and sideways scrolling (Shift+wheel or a tilt wheel) |
| `cursor` | The resize cursors on dividers, the knob and the column edges |
| `anim` | The frame timer: armed only while something moves, killed when nothing does |
| `menu::Look` (`wk/menulook`) | View > Style (mockup): **Square and flat**, **Slightly rounded** (4 px corners, no shadow) and **Raised, with shadows** (6 px corners, mdplay's 6 px controls). It sets every menu (menu bar, order, ☰, right click, layout) and the toolbar controls' corners |
| The join | An open menu hangs flush from the title or control that opened it, and the two are one piece: the control takes the menu's colour and line round its top and sides, the menu's line opens under it, and the corner it stands on is square. Menu bar titles and the order field join on the left, ☰ on the right. Not the right-click menu, which hangs from the pointer |
| Depth | View > Depth (mockup), on by default, apart from the style: the bars and tab strips lit from above with a lit top edge, a shadow cast by the toolbar and the status bar onto the panes, the order field sunk (shaded under its top line), buttons lit at the top when hovered and shaded when pressed (and with a shadow in Raised), the active tab's top edge lit. On a dark theme shadows barely read, so most of the lift is from lighter raised surfaces |

For scripted shots, `MDPLAY_MOCKUP_STYLE=flat|soft|raised` and `MDPLAY_MOCKUP_DEPTH=0|1` set
the style and depth at start.

The console tab stays a placeholder. Edit layout (View, or the ☰ menu) is mdplay's own mode.

## The readout in the menu bar

`frames` counts paints, `paint` is the average time of one, and the frame timer is on only while
something moves. Measured on this machine (release build, 1100x700, off-screen):

| State | CPU over 5 s |
|---|---|
| Playing, Now playing tab in front (only mdplay's 200 ms seekbar timer) | 141 ms |
| Playing, Spectrum tab in front (audio at 30 frames a second) | 625 ms |
| Paused, Spectrum tab in front, once the bars have fallen | 0 ms |

The 625 ms is a whole-window repaint (about 2.4 ms) and blit at 30 frames a second. A real
element would repaint only its own rectangle.

The styles and depth cost nothing measurable (after about 86 frames, Now playing tab in front):

| Style | Paint | CPU playing, over 10 s | CPU paused, over 10 s |
|---|---|---|---|
| Square and flat, no depth | 3.18 ms | 109 ms | 0 ms |
| Raised, with depth | 3.02 ms | 156 ms | 0 ms |
