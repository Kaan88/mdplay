# mdplay

[![ci](https://github.com/Kaan88/mdplay/actions/workflows/ci.yml/badge.svg)](https://github.com/Kaan88/mdplay/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/Kaan88/mdplay)](https://github.com/Kaan88/mdplay/releases/latest)
[![licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

A light, hand-drawn user interface for [foobar2000](https://www.foobar2000.org/) (x64).

foobar2000 keeps doing playback, output, DSP, the library, playlists and every other component.
mdplay replaces only the window, the way Default UI and Columns UI do. Default UI stays installed,
so you can always switch back.

![mdplay with album art, a grouped playlist and the Now playing pane](docs/screenshots/main.png)

## What you get

- **Playlist:** album groups on up to two levels that fold, covers beside them, sorting, movable
  columns, tag editing with F2, type-to-find, drag and drop, and playlist tabs.
  For different tag values, press Delete on the empty F2 field and then Enter to clear
  the selection's tag. Enter alone leaves it unchanged. Escape discards the draft.
- **Layout:** splits and tabs you arrange by dragging, saved layouts, import and export, undo.
- **Other components' panels:** Default UI elements, both foobar2000's own and those of installed
  components, can sit in any pane.
- **Visualizer:** spectrum bars or a spectrogram, with a loudness meter (EBU R 128).
- **Look:** dark, light, warm and cool themes, an accent taken from the album art, presets,
  Mica and Acrylic, and animations you can turn off. Presets can be up to 16 KiB.
- **Keyboard:** foobar2000's own shortcuts, plus a command palette over the whole main menu.
- **Artwork and lyrics** follows the playing track. Add it in Edit layout. Put
  `Artist - Title.lrc` or `.txt` files in the `lyrics` folder of the foobar2000 profile.
  The pane checks that folder first, then the track's synced and plain lyrics tags.

### Listening history and biographies

Add **ListenBrainz** in Edit layout. In **Look > Advanced**, turn on ListenBrainz
and enter a public user name for **Profile**. Click **Recent** to cycle through
artists, albums and tracks, and click the period to change the time range. **Refresh**
refreshes public data. No account key is needed for Profile. mdplay submits no listens.

**Playing** shows the local title and album. For the artist's top tracks and albums,
enter a ListenBrainz token in **Look > Advanced**. mdplay stores it in the profile, encrypted
for your Windows user, so another user or computer has to enter it again. Use **Clear** to
remove it and close Look to apply. Only these two
requests use it. The lists refresh after a day. After rejection, change the token
to try again. Biographies work without it. For online artist details, mdplay uses
a tagged MusicBrainz artist ID or sends the artist name to MusicBrainz. It may
also send the album and track titles to disambiguate artists.
Enable **Wikipedia biographies** separately to follow the artist's link through
Wikidata to English Wikipedia. The button opens the source article. Excerpts by
Wikipedia contributors are under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
With [foo_scrobbler](https://www.foobar2000.org/components/view/foo_scrobbler)
installed, **Love** and **Unlove** use that component's account and commands. Turn on
**Enable "Love" and "Unlove"** in its preferences first; it is off by default.

Both switches start off. The profile keeps them and the user name out of exported
looks. Public replies may include listening history and use up to 8 MiB in
`%TEMP%\mdplay\listenbrainz`. You can delete this cache while the player is closed.

### Playlist columns

Right-click the playlist header or the playlist in Edit layout and choose **Edit columns…**.
Select a column to show, hide or move it. Choose **Add** for a custom column, then
enter a title and a foobar2000 display script on **Format**. The optional sort script
overrides the display script for sorting. **Apply** saves the draft. **Cancel** discards it.
Closing a changed draft offers **Apply**, **Discard** or **Keep editing**.

To rate tracks, install [Playback Statistics](https://www.foobar2000.org/components/view/foo_playcount)
and show **Rating**. Click one of the five dots to set that row's rating. Click the
current rating again to clear it. The component owns the rating. Both rating and
Love require the corresponding English context commands to be available.

### Artwork and lyrics

Online lookup is **off by default**. Turn on **Look > Advanced > Look up lyrics online (LRCLIB)**
to send artist, title, album and duration to [LRCLIB](https://lrclib.net/) when local lyrics
are missing. Right-click the pane to search for another version, switch to plain text, adjust
timing or save a copy. Only **Save to lyrics folder** writes there. Downloads otherwise stay
in a 16 MiB temporary cache. Positive offsets show lines earlier. Click a timed line to seek.
Scrolling by hand suspends follow for five seconds.

Use **Lyrics** on the picture or **Show lyrics** in the menu to switch between bright art
and text over a dimmed picture. The profile remembers your choice. With no text the cover
stays bright. The pane asks for front, back, disc and artist pictures. In Look > Advanced
you can separately allow [Deezer](https://www.deezer.com/), [MusicBrainz](https://musicbrainz.org/)
with the [Cover Art Archive](https://coverartarchive.org/) and [TheAudioDB](https://www.theaudiodb.com/)
to look up the album artist (otherwise artist) and album. Presets carry no consent. These
services and the rights holders set their own terms. TheAudioDB's free access is for
development projects and excludes app-store distribution.

With multiple pictures the slideshow advances every ten seconds during visible playback.
Right-click for Pause, Next, Previous and the picture source. Downloads use up to 200 MiB
in `%TEMP%\mdplay\artwork`. **Save to album folder** writes the front cover selected when you opened the menu as
`cover.jpg` or `cover.png` beside a local track. Confirm the named file to replace it.

| | |
|---|---|
| ![Spectrum and loudness meter](docs/screenshots/spectrum.png) | ![Spectrogram](docs/screenshots/spectrogram.png) |
| ![The Look dialog](docs/screenshots/look.png) | ![Layout Editing Mode](docs/screenshots/layout-editing.png) |

The pictures are drawn by the test suite with made-up tracks.

## Install

You need foobar2000 **2.26 or newer, x64**, on Windows.

1. Download `foo_ui_mdplay-<version>.fb2k-component` from the
   [latest release](https://github.com/Kaan88/mdplay/releases/latest).
2. In foobar2000, open Preferences > Components, choose Install, pick the file, and restart.
3. When foobar2000 says it found a new user interface module, pick **mdplay**. If it doesn't ask,
   choose it in Preferences > Display > User interface module.

**To go back:** mdplay's ☰ menu > Switch to Default UI, then choose Default User Interface.

The component is not signed. Each release has a `SHA256SUMS` file to check the download against.

### Linux

mdplay 1.0.0 was checked under Wine 10 at normal scaling (96 DPI). At 150% scaling, resizing or
maximizing cuts off part of the window. foobar2000's own Default UI does the same there.

## Build it

You need Rust 1.99.1 (MSVC), Visual Studio with the C++ x64 tools, and a foobar2000 x64 to copy for
testing. The foobar2000 SDK is downloaded on the first build.

```powershell
.\scripts\build.ps1                       # writes dist\foo_ui_mdplay.fb2k-component
.\scripts\testbed.ps1 -Source <install>   # a separate copy of foobar2000 with a fresh profile
.\scripts\install.ps1                     # installs the build into that copy
```

Run the tests with `cargo test --release` in `ui-rs`. Always try a build in the test copy, not in
the foobar2000 you use.

## How it is made

A small C++ part (`component/`) talks to the foobar2000 SDK. A Rust library (`ui-rs/`) owns the
window and draws everything in it with
[markdown-shared-rs](https://github.com/Kaan88/markdown-shared-rs).

| Read | For |
|---|---|
| [docs/STATE.md](docs/STATE.md) | what works now and what is open |
| [docs/CODE.md](docs/CODE.md) | building, testing and measuring |
| [docs/DESIGN.md](docs/DESIGN.md) | how each part works |
| [docs/DECISIONS.md](docs/DECISIONS.md) | why things are the way they are |
| [CHANGELOG.md](CHANGELOG.md) | what changed in each version |

## Problems and ideas

Open an [issue](https://github.com/Kaan88/mdplay/issues). Report security problems privately, as
[SECURITY.md](SECURITY.md) explains.

## Licence

[MIT](LICENSE). The foobar2000 SDK, which the build downloads, has its own licence.
mdplay is not affiliated with foobar2000.
