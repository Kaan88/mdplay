# Changelog

What changed in `foo_ui_mdplay.dll`, newest first. The shape is
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the versions are
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

A release is made by writing a version here, not by tagging by hand: rename `## Unreleased` to
`## <version> - <YYYY-MM-DD>`, push that to `main`, and `.github/workflows/release.yml` builds the
component, tags the pushed commit `v<version>` and publishes a GitHub release whose notes are that
entry. While the first heading is `## Unreleased` nothing is released. `docs/CI.md` has the detail.

## Unreleased

### Added

- Add ListenBrainz in Edit layout for public listening history, rankings and the
  playing track. Top tracks and albums in Playing require a
  ListenBrainz token, stored encrypted for the Windows user.
  Online access and linked Wikipedia biographies
  each require opt-in. Playing can use foo_scrobbler's Love and Unlove commands.
- Edit playlist columns from the header or layout menu. Add custom title formats,
  reorder or hide columns, and choose fixed widths or shares of the remaining space.
  Confirm changes on close. The optional Rating column uses Playback Statistics.

- Artwork and lyrics shares one pane. View full-brightness covers, dim them behind
  lyrics, pause or step through the slideshow and explicitly save the original picture.
  Deezer, MusicBrainz with the Cover Art Archive and TheAudioDB each require opt-in.
- Synced and plain text from the profile's lyrics folder or track tags.
  Click a line to seek, adjust timing per track or scroll by hand over the softened cover.
- Optional LRCLIB lookup in Look > Advanced, off by default. Search for other versions
  and save a chosen copy to the lyrics folder from the pane menu.

### Fixed

- F2 skips remapped custom fields and releases tracks on quit. Delete followed by Enter
  clears mixed values. Header drags respect the visible column limit.
- Grouping failures reach the view. Larger playlist views and Look presets round-trip.
  Visualizer range warnings include small overruns.
- The tap can reuse space during format growth. Tray icon attempts share one timeout.
  Art lookup excludes WebDAV and archives on remote transports.
- Capture loss and rejected drops clear their markers. A row drag keeps one data object
  across handbacks and honours accepted drops even if the window is closing.
- Find saved lyrics with Windows filename substitutions and keep the view through
  unrelated track updates. Save only the chosen front cover. Recover from busy
  MusicBrainz replies, failed artwork requests and interrupted writes.

- Focus rechecks preserve scrolling and manual lyrics choices. Lookups have independent
  cancellation, stable timing keys and a separate failure message.
- Show backdrop is no longer greyed, or offered in vain, on a tab that is not in front.

## 1.1.0 - 2026-12-23

### Added

- Previous, Play/Pause and Next buttons under the window's preview on the Windows taskbar.
- Show backdrop, in the layout menu of another component's panel (Layout Editing Mode, right click):
  whether the backdrop shows through that panel. It is saved with the layout. Not yet checked under
  Wine or at 150% scaling.

### Changed

- With the Look's Glass on the whole window, other components' panels show the backdrop through their
  background, as mdplay's own panes do; what they draw fades a little with it. They were opaque. To
  keep one opaque, turn off its Show backdrop.
- JPEG covers are decoded by a newer version of the decoder. Pixels can differ very slightly, and an
  accent taken from a cover can come out as a different colour.
- The shared toolkit and the Windows bindings were updated.
- The window sends Windows only what a repaint changed. A hover, a click or a menu costs a fraction of
  what it did with the backdrop over the whole window, and playing with the spectrogram uses less CPU.

### Fixed

- The spectrogram scrolls evenly at every refresh rate. It moved by whole columns, 60 a second, so
  it stood still on some frames of a faster display.
- The spectrum and spectrogram no longer stand still for a second or two after the window comes back
  from minimized.
- Panels of other components no longer flicker when a menu or a tooltip opens, moves or closes over
  them.
- A menu, a tooltip or the command palette over another component's panel no longer has a blank
  band round it: the panel shows up to its edge, under its shadow.
- The menu of a playlist name or a tag being typed is no longer hidden behind such a panel.
- A full meter's peak mark no longer leaves a line above the loudness or peak column, nor a loudness
  figure a dot beside it.

## 1.0.0 - 2026-12-07

The first release. Checked under Wine 10 at 96 DPI; at 150% scaling Wine clips the window on
resize and maximize, as it does foobar2000's own Default UI (D-258).

### Fixed

- Album covers no longer stay blank for a whole session. A cover lookup that stalls or is
  cancelled no longer holds up every later one, slow covers still arrive, and only a source's own
  "no art" answer is remembered. Covers from components with their own path scheme (such as a
  streaming source) go to the art source that claims them; web streams get no cover and mdplay
  never opens them.
- Brief tap fallbacks no longer flash a source note or reset analysis on each source change.
  The note for a tap later in the chain explains the risk to gapless playback.
- The visualizer keeps reading after DSP while the tap resynchronizes on a repeat, restart,
  seek, output change or return to the pane. Tap PCM storage is capped at 64 MiB.
- The visualizer tap sizes its PCM queue to the device buffer and input format. It grows
  when the device needs more queued audio and frees the buffer when capture ends.
- The visualizer resynchronizes the tap after seeks, gapless transitions and DSP edits. It
  captures from playback start, handles 8-channel 192 kHz input, and follows ReplayGain changes.
- The loudness meter uses unit weight for 7.1 rear channels. Spectrogram resizes discard queued
  columns at the previous height. Frame pacing follows the window's monitor when it moves.
- The Tilt menu identifies zero tilt as flat for pink noise.

### Changed

- Look > Shadows also controls the shadows on tooltips, text-field edit menus and the
  command palette (D-171). A setting of 0% hides them.
- Opening the Look colour picker at fractional Shadows skips shadow work covered by
  the picker card, keeping the default 150% paint within budget (D-175).
- Field edit menus and the command palette blend fractional shadows using the fast
  stock shadow pass, with the same visible pixels (D-176).
- Pressing the playlist scrollbar track scrolls one page. Holding the press repeats after
  200 ms and then every 50 ms until release or until the thumb reaches the press (D-172).
  Changing playlists or row counts cancels the hold. Wheel and keyboard scrolling stop
  the current repeat, and opening the command palette clears scrollbar hover (D-173).
  Playlist updates recheck hover under a stationary pointer, and a deferred metadata-only
  update keeps the current scrollbar press when the rows still fit the same geometry (D-174).

- Keep album art frosted at the lower corners of a tab card with the Side backdrop.
- Clear old validation errors when an unchanged automatic tab title is accepted, including long hosted titles.

- Corrected antialiased card edges and kept the layout-edit banner opaque over a backdrop.
- Accepting an unchanged automatic tab title no longer creates a name override or undo step.

- Name fields support undo and redo; the playlist menu draws Remove in the danger color.
- Rounded card corners stay smooth over a translucent backdrop, including their shadows.

- The Spectrum pane is now a visualizer of mdplay's own (D-140 to D-149): it analyses the audio
  heard itself, every sample once, after the DSP chain (foobar2000's stream) or before it (add the
  new "mdplay tap" DSP first in the chain). Its bars read each band's level in dBFS; a loudness
  column (EBU R 128: momentary, short-term, integrated, LRA, DR or PSR and true peak, measured before
  ReplayGain) takes the L and R meters' place; a spectrogram is a view of its own. It runs at the
  display's rate, its frames aimed at the refresh, with a cap; a right click on the pane sets it, and
  the settings are kept in the look. Saved layouts naming the Spectrum keep it.
- The playlist tabs' and the playlist manager's right-click menu is Default UI's (D-080):
  Rename, Remove and Add new playlist, Move left and right, Save all playlists..., Save
  playlist..., Load playlist..., Restore (removed playlists, Clear history), Lock reordering, and
  the playlist's contents menu with foobar2000's and other components' commands for it. A
  playlist a component has locked shows a padlock on its tab and row, and its menu a checked
  row naming the lock that opens the lock's own settings. Lock reordering stops tabs and
  manager rows being dragged and greys Move left and right; it is a setting of its own, not
  the layout's.
- A layout option this version does not know no longer makes the layout, and every saved
  layout, unreadable: it is passed over (D-080).
- foobar2000's Console and Properties are not put in the default layout; they can still be
  added from the layout menu (D-081).
- A chosen radio item in mdplay's menus (the playback order, Group by, the saved layouts, the
  panes' choices, foobar2000's own radio rows) shows the shared toolkit's radio mark: a dot in
  the accent colour in the check column, where it showed a muted dot in the icons' column
  (D-090). The command palette at 150% paints in about 4 ms, inside the 8 ms frame budget (it
  took about 8 ms), from the toolkit's card shadow fix.
- The status bar shows the active playlist's count and total time, or the selection's when
  at least two items are selected. It marks locked playlists, Stop after current and a
  non-default playback order not visible in the toolbar. Look > Status bar saves which
  segments to show and the playing-track title format (D-074). Small selections show their
  duration without waiting for a pending playlist sum. Hand-written fields like `%date%`
  survive Look import, and editing the status format leaves compiled column scripts cached.

- The Look colour picker previews a draft (D-056). Apply or Enter chooses Custom even if the
  colour is unchanged. An outside click applies a changed draft even from incomplete hex;
  it preserves the incomplete text if the draft still matches the opening grey (D-075).
  Cancel or Escape discards the draft.
  Reopening the picker starts on the colour square without a stray caret blink.
- Playlist rename and the Look dialog's hex fields now have Cut, Copy, Paste and Select all.
  Those fields and the command palette show an I-beam and blink the caret at the system rate
  only while focused for editing. Shift+F10 and the Menu key open the palette's edit menu.
  Keyboard actions no longer replace the cursor over the window frame or a hosted element.
- Double and triple clicks in Look survive normal Windows capture release and window-leave
  notifications. Edge scrolling keeps its next frame while the spectrum plays.
  Shift-double-click extends the playlist range without playing (D-052); plain double-click
  still plays.

### Added
- **Playlist editing as in Default UI** (D-085 to D-088): Delete removes the selection, Ctrl+X,
  Ctrl+C and Ctrl+V cut, copy and paste items in foobar2000's own clipboard format (between
  playlists, other interfaces and Explorer; a paste goes after the focused item), Ctrl+A selects
  all, Ctrl+Z and Ctrl+Y undo and redo, each one undo step and each only when no foobar2000
  shortcut is bound to the key. A locked playlist refuses with a status bar note. Ctrl+click
  toggles a row, Ctrl+Shift+click adds a range; a click on an album's header selects the album
  (Shift adds, Ctrl toggles) and a double click plays it. The playlist's menu starts with Play,
  Remove, Crop, Cut, Copy and Paste. Queued rows show their place in the playback queue.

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
- The playlist: the `playlist` slot in the main area draws foobar2000's active playlist in Default
  UI's five stock columns — Playing, Artist/album, Track no, Title / track artist and Duration —
  numbers right-aligned and a cell too wide for its column cut with an ellipsis, with the playing
  row, the selection and the focused row marked.
- Album grouping: an album's tracks sit under a header row reading `album artist - [date] album`,
  and a header is never selected, focused or played: clicks and the keys step over it. A playlist
  of more than 2000 items is grouped in the background, so the window and playback stay
  responsive while the rows are drawn without their headers.
- Playlist input: click to select, double click for foobar2000's default action on the item, wheel
  and scrollbar drag to scroll, and Up, Down, Page Up, Page Down, Home, End and Enter once the
  playlist has been clicked or scrolled. With Shift, Ctrl or Alt held, keys stay foobar2000's
  shortcuts.
- The playlist follows foobar2000 with no polling: items added, removed or reordered, a playlist
  switched, a selection changed or the album headers arriving from the background redraw at once,
  and a resize, DPI change, new layout or tab switch re-reads on the spot. It costs what a ten-item
  playlist costs at 100 000 items, because only the rows on screen are read and formatted.
- The playlist's right-click menu: foobar2000's own context menu for the selected tracks (every
  component's commands included), drawn by mdplay in its own look, with submenus, check marks,
  disabled items, shortcut hints and access keys. A right click on a track that is not selected
  selects it first; on an album header, it selects the album. Shift with the right click, or with
  the Menu key, gives the full menu; the Menu key or Shift+F10 opens it at the focused track. A
  submenu opens on a click or when the pointer rests on its item, the keys move through it, and
  Esc, a click outside, switching away or a change to the playlist close it. A right click
  elsewhere in the playlist while it is open opens it again there.
- Album art in the playlist: each album's front cover, as foobar2000 finds it (embedded or a file
  beside the tracks, and other components' sources), sits in a column left of the tracks under the
  album's header. An album too short for its cover gets blank rows after its tracks, so the next
  album never cuts it; they are never selected or played. Covers are fetched and decoded in the
  background one at a time, only for the albums on screen, and kept for the session in at most
  4 MiB; JPEG and PNG are shown, a picture over 4096x4096 or 16 MiB is not. A view too narrow for
  the covers and the columns keeps the columns. JPEG is decoded by the `zune-jpeg` crate, a new
  dependency, which adds about 330 KB to the DLL.
- Layout Editing Mode: Edit layout in the menu shows a banner with Undo, Redo, Reset and Done,
  frames every pane and gives it a name to drag it by. A right click on a pane replaces it, splits
  it with another element on any side, adds one as a tab, cuts and pastes it elsewhere or
  removes it; dragging a pane or a tab onto another shows where it will land, on a side or as a
  tab. Every change, divider drags included, can be undone and redone (Ctrl+Z, Ctrl+Y), the
  default layout is one click and a question away, and Esc leaves. The playlist ignores clicks
  and keys while the layout is being edited. Each pane's name is a solid label in a strip of its
  own at the pane's top, so it never covers the pane's content (the playlist's tabs sit beside
  it, level with it, the active one kept in sight); the label under the pointer is tinted and the
  one held takes the accent, and that follows an undo, a resize, entering the mode or closing the
  layout menu without the mouse having to move.
- Look files (Look..., Look file): Save... writes the look to a file, Open... takes one, with
  `colour.<name> #rrggbb` lines setting any of the palette's colours over the theme's.
- Look...'s numbers (corners, shadows, menu rows, the panes' backdrop, the submenu delay) drag
  left and right by their value, a step every 4 px, finer with Shift; Escape puts the value back.
- The custom accent (Look..., Custom accent) has a colour picker: a click on its swatch opens a
  saturation and value square, a hue strip and a hex field with Apply and Cancel.
- The Look dialog's colour field shows no caret while the picker is open: the keys are the
  picker's.
- The look is a setting: ☰ > Look... opens a dialog that applies and saves changes. Four
  themes (Dark, Light, Warm, Cool, the title bar following), the accent from the theme, from
  Windows, from the playing album's cover or a colour of your own, corners, shadows, the bars'
  shadows on the panes, menus joined to the field or button that opens them, the menu rows'
  height, the playing row as a tint, a tint with a bar or a rounded box, and thin or full
  scrollbars. The default is dark, with the accent from the album art. Menus, the dialog and the
  album covers cast soft shadows drawn as the prototype draws them; the playing row has its number
  and title in the accent, and menus, the order field and the dialog follow the prototype closely.
- The menu bar: foobar2000's own main menu (File, Edit, View, Playback, Library, Help and any a
  component adds), hidden until Alt by default, or on its own row, or in the toolbar (Look...,
  Menu bar). Its menus hang joined under their titles; Alt, F10, Alt with a title's letter and the
  arrow keys work as in Windows' menu bars, and Shift shows the items foobar2000 hides by default.
- Toolbar choices (Look..., Layout): one Play/Pause button, the default, or Play and Pause apart;
  the seek bar on its own row, in the toolbar, or on its row after the playing track's cover, title
  and artist. A narrow toolbar leaves out the volume's text, then the volume, then the order
  field, rather than drawing them under the menu button.
- Motion (Look..., Motion), timed as the prototype: hovers fade, menus unfold from their control
  or fade and drop, submenus slide in from beside their row, a closed menu fades out, the tab
  underline slides and a chosen pane rises into place, the volume and a clicked seek position
  glide. Speed is Off, Snappy, Fluent (the default) or Soft, and Windows' Animation effects setting
  is followed. The submenu delay is a setting, 200 ms by default. Nothing runs while nothing moves.
- The Cards depth (Look..., Depth): each pane a rounded card with a hairline border and a small
  shadow, standing 6 px apart on the bars' tone.
- The title bar drawn by mdplay (Look..., Layout, Title bar; Windows' own is the other choice): the
  app's mark, the title centred and muted, minimize, maximize and close drawn in the look's
  colours, close turning red; Windows 11's snap layouts open over maximize, the row drags and
  snaps the window, and with the menu bar on its own row its titles sit in the title bar.
- The backdrop behind the bars (Look..., Material): Windows 11's Acrylic (the default) or Mica
  through the title bar, the toolbar, the seek row, the status bar and the album art pane, or the
  bars only; the playlist, the menus and the Look dialog stay solid. Off, on Windows 10 and where
  transparency is turned off, the bars are their flat colours.
- The backdrop through the whole window (Look..., Material, Backdrop reaches: Whole window): the
  panes let through less than the bars (Through the panes, 35% by default) and the playlist its
  own amount (Through the playlist, 0% for solid); the menus and the Look dialog stay solid.
- The toolbar's items by right click: replace an item with one the toolbar does not show,
  remove it, move it left or right, add one after it, or reset the toolbar; on its empty part,
  add one at the end. The order is kept with the look. The playback order field is drawn from
  the toolbar's own colour, so it sits in every theme and look file and lets the backdrop through
  as the toolbar does.
- Type-to-find in the playlist: once the playlist has been clicked, typing the start of an
  artist, album or title moves to the next track that matches; the same letter again goes on to
  the next one, and a pause of a second starts afresh.
- Drag and drop in the playlist: tracks dragged up or down move there (the whole selection when
  a selected track is taken), with a line showing where they will land and the list scrolling at
  its edges; Escape, or letting go outside the list, leaves them where they were. Files and folders dragged
  from Explorer are added where they are dropped. Both are one undo step in foobar2000.
- Playlist tabs: with two playlists or more, a tab for each over the playlist; a click shows it,
  a double click renames it in place, the middle button removes it, dragging moves it, and a right
  click offers New playlist, Rename and Remove. Tracks dragged onto another playlist's tab are
  copied there. A Playlists pane lists them all with their track counts, for the layout.
- A command palette: Ctrl+Shift+P, or Command palette... in the menu, lists every command of
  foobar2000's main menu by its path (File › New playlist) with its shortcut; typing narrows the
  list and Enter or a click runs the command.
- foobar2000's own Default UI elements (Console, Spectrum, Album list and every other installed
  one) in the layout: Layout Editing Mode's menus offer them by group, each lives in its pane as a
  child window, follows its tabs, is cut around mdplay's menus and the palette, and keeps its own
  settings across restarts.
- mdplay's own spectrum and peak meter in the Spectrum pane, drawn by mdplay itself so it shows
  under Wine too: 48 bars from 30 Hz to 16 kHz with caps that hold and fall, and left and right
  meters. It runs only while its pane shows and something plays or still falls, and costs nothing
  otherwise.
- Motion at the display's own rate, 60 to 240 frames a second, for menus, hovers and the spectrum,
  paced by a clock of mdplay's own rather than Windows' 15.6 ms timer tick. The seek bar and the
  time run on between foobar2000's reads, half a pixel at a time, instead of moving five times a
  second; a step draws only the bar's row.
- The first frame 15 to 20 ms sooner: the system fonts are looked up on a short-lived worker
  thread while foobar2000 finishes starting, instead of by the first paint.
- Page Up and Page Down move a page of rows in the playlist, not of items: the album headers take
  rows too, and the focus always lands on a track, keeping its place on screen as the list moves.
- The playing row follows playback where it is expected: when the track changes and the row that
  was playing was on screen, or when foobar2000's own "cursor follows playback" is on; never for a
  tag write, a repeat of the same track, a stop or a playlist change, and never while a drag is
  held. Show now playing makes the playing playlist the active one and centres its row.
- A marker where files dragged from Explorer would be added to the playlist, on an empty list too:
  the window is now OLE's drop target, so it sees the drag before the drop.
- Fuller mouse editing in the text boxes: the command palette's search, a playlist name being
  renamed and the Look dialog's text (the custom accent's, and the colour picker's hex) take a
  drag that scrolls at the ends, a triple click for everything, Shift+click, and a click in the
  box's margin; a right click in the palette's search offers Cut, Copy, Paste and Select all.
  Text is drawn with its horizontal strokes on whole pixels, which makes it crisper.
- The Album art and Now playing panes of the default layout are drawn instead of their names: the
  cover of the playing track (or of the selected one while stopped, or always, from the pane's
  right-click menu) with its album and artist; and the playing track's cover, title, artist, album,
  stream and time, the time moving each second only while the pane shows. A track with no cover
  shows a plain square; nothing playing shows a note.
- The playlist's album art column can be hidden or made Small, Medium or Large from the layout
  menu, and is remembered. A cover changed on disk shows when its track plays next or when mdplay
  comes back to the front after five seconds or more away; no cover is looked up for a stream; a
  cover smaller than its square is scaled up to fill it. The accent
  from the album art now works with the column hidden too.
- Applying or typing a custom accent colour in Look... makes it the accent, whatever
  accent was chosen before.
- Hosted elements (foo_librespot's Spotify panel, the Console, Spectrum, Album List, Selection
  Properties and the rest) are drawn solid and in mdplay's colours with Mica or Acrylic on: they
  showed the backdrop through their background and text before. A hosted element that had the
  keyboard (the Spotify panel's search box, say) gets it back when the window is activated again
  after Alt+Tab, or restored from the taskbar, instead of mdplay's own window taking it.
- Hosted elements' scroll bars, edit boxes and buttons, and foobar2000's own dialogs, follow
  mdplay's Light or Dark rather than Windows' setting: mdplay now answers foobar2000's interface
  colours, dark mode and fonts.
- A column header over the playlist, each column's name over its cells. A click on one sorts the
  playlist by that column through foobar2000, as one undo step, and a second click sorts it the
  other way; an arrow marks the sorted column until the playlist changes. A locked playlist is not
  sorted and the status bar says so.
- Grouping choices: right-click the column header (or the playlist's pane in Layout Editing Mode)
  and choose Group by: None, Artist / album (as before), Album, Artist, Directory or Date. The
  choice is kept across restarts.
- Internet streams and untagged files get no empty header band above them, and the track number
  column shows nothing for them instead of `?`.
- The Title / track artist column now shows a guest track artist after `//`; foobar2000 had been
  cutting that part of its script off.
- Saved layouts: in Layout Editing Mode the banner's Layouts button saves the layout under a
  name, switches to a saved one (one undo step), renames and deletes them, and exports the layout
  to a `.mdlayout` file or imports one, picked in Windows' file dialog; a file that is not a layout
  is refused and nothing changes.
- Panes in the main menu: hide or show a pane without editing the layout, remembered across a
  restart, and Lock dividers, which stops the dividers moving outside Layout Editing Mode.
- Tooltips: the toolbar's buttons and ☰ say what they are after the system's hover time, and a
  playlist tab, a manager row, a tab of a tab stack, a column name, a playlist cell or the status
  bar's text, when cut off, shows it
  whole, also over a hosted element. A press, a key, the wheel, leaving, or foobar2000
  changing the list hides it.
- The tabs by keyboard: Tab and Shift+Tab move between the playlist, the playlists' tabs and each
  tab stack, with a focus ring after a key; Left, Right, Home and End switch the tabs there,
  stopping at the ends; Ctrl+Tab and Ctrl+Shift+Tab go round the playlists (or the tabs of the
  strip with the keyboard), unless foobar2000 has those keys as shortcuts. With a menu open, Tab
  only closes it.
- 1096 unit tests over a fake foobar2000 host, a separate test program for the shim's own
  arithmetic, a shot runner that draws 221 interface states to PNG without a
  window, and CI on Windows that runs fmt, clippy, the tests, the shim's tests, the shots and the whole component build, and
  fails if the DLL imports the C++ runtime.

### Fixed

- The playback order dropdown and the ☰ menu now close when the window loses the focus.
- One-of-several menu items (foobar2000's playback orders, the order dropdown) show a dot, not a
  check mark.

### Notes

- mdplay is the interface only. Playback, output, DSP, the library, playlists, Preferences and the
  keyboard shortcuts are foobar2000's; mdplay has no audio engine, audio decoder or network use of its own.
- Windows x64 is what it is built and tested on. One run under Wine 10 drew the whole frame, played
  and took mouse and keyboard input, Shift and Ctrl with the list keys included; a resize or move
  from the X side with no window manager did not lay out again. Wine is checked once, over
  everything, before the first release.
- The layout lives in foobar2000's configuration and is not exported to or imported from a file. While editing, a pane's name sits faintly over the top
  left of what it shows, and is drawn solid when the pointer is over it.
- WebView panels run in foo_webview2, hosted like any Default UI element; mdplay's own WebView
  element, once planned, was dropped (D-041).
- Spotify is foo_librespot's: its Spotify panel is offered under Media Library Viewers in the
  layout menu and hosted like any Default UI element. With foo_librespot removed, its pane says
  "This element is not installed" and its tab "Missing element".
- The playlist's five columns are fixed: they cannot be resized or reordered from the header, and
  there is no column editor yet. Tracks cannot be dragged out of mdplay; a left click on a header does not select its
  album and albums cannot be collapsed; the playing row is not scrolled into view. A cover changed
  on disk while foobar2000 runs shows after a restart, and the art column has no setting to hide or
  resize it.
