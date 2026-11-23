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
- 43 unit tests over a fake foobar2000 host, a shot runner that draws eleven interface states to PNG
  without a window, and CI on Windows that runs fmt, clippy, the tests, the shots and the whole
  component build, and fails if the DLL imports the C++ runtime.

### Notes

- mdplay is the interface only. Playback, output, DSP, the library, playlists, Preferences and the
  keyboard shortcuts are foobar2000's; mdplay has no audio engine, decoder or network use of its own.
- Windows x64 so far. Linux is in scope through Wine and is not checked yet.
