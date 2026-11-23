# Changelog

What changed in `foo_ui_mdplay.dll`, newest first. The shape is
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the versions are
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

A release is made by writing a version here, not by tagging by hand: rename `## Unreleased` to
`## <version> - <YYYY-MM-DD>`, push that to `main`, and `.github/workflows/release.yml` builds the
component, tags the pushed commit `v<version>` and publishes a GitHub release whose notes are that
entry. While the first heading is `## Unreleased` nothing is released. `docs/CI.md` has the detail.

## Unreleased

No version has been released yet: rename this section when the first one is, and start a new empty
`## Unreleased` above it.

### Added

- The component itself: `foo_ui_mdplay.dll`, an x64 foobar2000 user interface module, chosen in
  Preferences > Display > User interface module. Default UI stays installed as the way back.
- The window: a plain Win32 frame with the native caption, dark title bar on Windows 11, DPI aware,
  a 660x260 logical-pixel minimum, the whole frame painted into one bitmap and blitted in one call.
- The toolbar: stop, play and pause, previous and next, random, and the playback order dropdown.
- The volume slider, from -100 dB ("mute") to 0 dB, 2 dB a notch on the mouse wheel.
- The seekbar: click or drag to seek; the seek is sent when the mouse button is released.
- The status bar and the title: foobar2000's own title formatting for the playing track, "Playback
  stopped." otherwise, foobar2000's menu hints while they last, and `[%artist% - ]%title% [mdplay]`
  in the window title.
- The menu button: Preferences, Switch to Default UI, Exit.
- Window placement: position and size are saved to foobar2000's configuration and restored onto the
  monitor they were last on, moved and shrunk into its work area if the monitor layout changed.
- The main area: a layout of split areas and tab stacks, each holding a panel. Dividers are dragged
  with the mouse and grow to 3 px under the pointer; each side keeps its minimum size, and a window
  too small for the minimums shrinks them together instead of overflowing.
- The layout and the tab showing are saved in foobar2000's configuration and come back on the next
  start; a saved layout that is missing or unreadable falls back to the shipped one. It is written
  only when a drag ends somewhere new or another tab is clicked, never while the mouse moves.
- The playlist: the `playlist` slot in the main area draws foobar2000's active playlist, one
  `%list_index%. %artist% - %title%` per row, with the playing row, the selection and the
  focused row marked.
- Playlist input: click to select, double click for foobar2000's default action on the item, wheel
  and scrollbar drag to scroll, and Up, Down, Page Up, Page Down, Home, End and Enter once the
  playlist has been clicked or scrolled. With Shift, Ctrl or Alt held, keys stay foobar2000's
  shortcuts.
- The playlist follows foobar2000 with no polling: items added, removed or reordered, a playlist
  switched or a selection changed redraw at once, and a resize, DPI change, new layout or tab
  switch re-reads on the spot. It costs what a ten-item playlist costs at 100 000 items, because
  only the rows on screen are read and formatted.
- 146 unit tests over a fake foobar2000 host, a shot runner that draws twenty-three interface
  states to PNG without a window, and CI on Windows that runs fmt, clippy, the tests, the shots and
  the whole component build, and fails if the DLL imports the C++ runtime.

### Notes

- mdplay is the interface only. Playback, output, DSP, the library, playlists, Preferences and the
  keyboard shortcuts are foobar2000's; mdplay has no audio engine, decoder or network use of its own.
- Windows x64 so far. Linux is in scope through Wine and is not checked yet.
- The layout lives in foobar2000's configuration and is not exported to or imported from a file;
  tabs are switched with the mouse only, and there is no layout editing mode yet.
- The playlist draws one column, `%list_index%. %artist% - %title%`, with no grouping,
  right-click menu, drag and drop or inline search, and the playing row is not scrolled into view.
