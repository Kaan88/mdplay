# Decisions

What has been decided about mdplay: what it is, what it will and will not do, and how the work is
done. How a part is *built* is in `docs/DESIGN.md`; this file is for the choices that someone
could otherwise make again, differently, without knowing.

**The rules of this file.**

- It is appended to, never edited. An entry's text does not change after it is written.
- A decision that changes gets a **new entry** that says which one it replaces. The only thing
  ever added to an old entry is one line: "Replaced by D-0xx".
- Numbers are never reused.
- Every entry has the date, the decision, why, and what would overturn it.
- Before deciding anything, search this file. If it is here, follow it or bring it to the owner.

## By subject

| Subject | Entries |
|---|---|
| What mdplay is and is not | D-001, D-002, D-003, D-008 |
| Platforms | D-002, D-004 |
| The shared crates | D-005, D-012 |
| How it is built (window, ABI, panics) | D-006, D-007 |
| How it is tested | D-009, D-010 |
| Idle cost | D-011 |
| Releases | D-013 |
| The layout tree | D-014 |
| The saved layout and tab clicks | D-015 |
| The playlist view | D-016 |
| Album art in the playlist | D-021 |
| Layout Editing Mode | D-022 |
| Faint name chips while editing | D-023 |
| The look and its settings | D-024, D-025, D-026, D-027 |
| The menu bar | D-028 |
| The toolbar's choices | D-029, D-030 |
| Motion | D-031 |
| The Cards depth | D-032 |
| The title bar drawn by mdplay | D-033 |
| The backdrop behind the bars | D-034 |
| Inline search: type-to-find | D-035 |
| Drag and drop in the playlist | D-036 |
| Playlist tabs and the playlist manager | D-037 |
| The command palette | D-038 |

---

## D-001. mdplay is a foobar2000 user interface component, not a player

**2026-11-23.** mdplay stops being a standalone player (Rust + Slint, own audio engine, commit
`6d32531` and before) and becomes a foobar2000 **user interface module**, like Default UI.
foobar2000 keeps doing everything else, so its stock behaviour and every installed component come
for free.

Why: a player with its own engine repeats work foobar2000 does better (output, DSP, ReplayGain,
gapless, library, formats), and the owner's real need is a different *look* over their own
foobar2000, not a different engine. The standalone player's playback rules were taken from a
static analysis of `foobar2000.exe` (`docs/MECHANICS.md`), which only shows how much was being
copied.

Would overturn it: foobar2000 stopping to allow third-party user interface modules.

## D-002. x64 only, and the owner's install was moved to x64

**2026-11-23.** The target is foobar2000 2.26+ **x64**. The owner's portable install
(`Desktop\foobar2000`) was migrated from x86 to x64 the same day (x86 backup kept beside it).
There is no x86 build, and none is planned.

Why: foobar2000 x64 is the current line, a component's DLL goes in `user-components-x64`, and the
other component the owner writes (foo_librespot) already works on x64. One architecture halves
the build and test surface.

Would overturn it: the owner needing to run an x86 foobar2000 again.

## D-003. The shim is C++, the interface is Rust, and the border is a C ABI

**2026-11-23.** `component/` is a small C++ shim (MSVC, the foobar2000 SDK) that registers the
`user_interface` service and wraps the SDK services mdplay needs. `ui-rs/` is a Rust staticlib
that owns the window and all drawing. They talk through the plain C ABI in
`component/src/mdplay_abi.h`: strings are UTF-8, calls are main thread only, buffer functions
return a length or -1.

Why: the SDK is C++ with its own conventions (service pointers, `pfc` strings) and is not worth
binding to Rust; the interface is where the owner's shared Rust crates are. A flat C ABI keeps
each side free of the other's types and exceptions, and the shim stays too small to hide bugs.

Would overturn it: a stable Rust binding of the SDK that the owner's other components also use.

## D-004. Linux through Wine is in scope

**2026-11-23.** foobar2000 itself runs well under Wine, and its trouble there is the interface,
mainly Direct2D. mdplay must work under Wine: plain Win32, GDI blits of a software-painted bitmap,
no Direct2D, DirectComposition or other APIs Wine renders badly. Every phase is checked under Wine
as well as on Windows before it is merged.

Why: a component that only works on Windows would leave foobar2000 under Wine with Default UI.
The constraint costs little if kept from the start (D-006 already satisfies it).

Would overturn it: Wine's `dwrite` or fonts proving unusable for the painter. The Wine check is
still to be done for Phase 1 (`docs/STATE.md`).

## D-005. markdown-shared-rs, pinned by commit

**2026-11-23.** mdplay uses `mdshared-text` and `mdshared-ui` (painter, text, menus, palette,
glyph icons, bitmap) from `Kaan88/markdown-shared-rs`, pinned by `rev` in `ui-rs/Cargo.toml`, as
mdedit, mdview and Hub pin it. The pin moves on purpose, never by `branch =`.

Why: the same look and the same drawing code as the owner's other apps; a pinned commit keeps a
change there from changing mdplay unseen.

Would overturn it: nothing foreseen.

## D-006. No winit inside the host: a plain Win32 window and `SetDIBitsToDevice`

**2026-11-23.** foobar2000 owns the main thread's message loop and calls `user_interface::init`
on it. winit's `EventLoop::run` wants to own that loop, so mdplay does not use it: Rust creates a
`WNDCLASSEXW` window itself (windows-sys), with its own window procedure that calls foobar2000's
`HookProc` first for every message, then its own handler. The painter draws into a software
`Bitmap`, and `WM_PAINT` blits it with one `SetDIBitsToDevice` (the whole frame is composed
off-screen, `WM_ERASEBKGND` is swallowed, so no flicker). `mdshared-ui` has no winit-free feature,
so winit is *compiled in* as a dependency of the crate, but its event loop is never touched.

Why: it is the only arrangement that works inside the host, and it is also the Wine-safe one
(D-004).

Would overturn it: a `mdshared-ui` feature without winit (then drop the dependency, and the
compile time with it).

## D-007. Static CRT, and `panic = "unwind"` with `catch_unwind` at every boundary

**2026-11-23.** The DLL is built with the static CRT (`/MT` on the C++ side,
`+crt-static` on the Rust side), so it needs no `msvcp140`/`vcruntime` of its own and
foobar2000's bundled copies cannot break loading (the foo_librespot lesson). The staticlib keeps
`panic = "unwind"` and every `extern "C"` entry (`guard` in `lib.rs`) and the window procedure
(`catch_wndproc` in `win.rs`) runs under `catch_unwind`; a panic is logged to foobar2000's console
and the call returns a default. The C++ side catches every exception at the border and returns a
safe default.

Why this differs from the owner's apps, whose release builds are `panic = "abort"`: an app that
panics may end itself; a component that aborts takes the owner's whole foobar2000 down (their
library, queue and playback) because of a repaint. Unwinding across `extern "C"` into C++ is
undefined behaviour, which is why nothing crosses without a catch.

Would overturn it: a way to isolate the UI in its own process (not worth its cost).

## D-008. foobar2000 does the work, mdplay does not copy it

**2026-11-23.** Playback, output, DSP, ReplayGain, gapless, library, search, title formatting,
album art, Properties, Converter, Preferences, keyboard shortcuts, playlists, context menus and
the main menu are used through the SDK, never reimplemented. mdplay has no network use of its own.
Default UI stays installed as the fallback, and `foo_ui_std.dll` must stay in the install:
foobar2000 2.26.3 stops with "one or more of the installed components have been damaged" without it,
even with another module selected (tried).

Why: it is the point of D-001, and the stock behaviour is what the owner wants to keep.

Would overturn it: a feature foobar2000 genuinely cannot offer through the SDK.

## D-009. The owner's foobar2000 is never a test target; the testbed is

**2026-11-23.** Every run of mdplay inside foobar2000 happens in `testbed/`: a copy of the
program files (the profile is not copied) with a fresh profile where mdplay is the selected module
(`scripts/seed/config.sqlite`). The scripts refuse to delete a folder that does not carry the
testbed marker or lies outside the repository, refuse to install over a running foobar2000, and
only ever stop processes whose exe is in the testbed.

Why: the owner's foobar2000 is usually open on their library and queue; a development build once
loaded there could write into a real profile or end their session.

Would overturn it: nothing. Moving the owner to mdplay is their own act (`docs/CODE.md`).

## D-010. Tests are off-screen, silent, posted, and unit tests open no window

**2026-11-23.** `MDPLAY_TEST_OFFSCREEN=1` creates the window at -32000,-32000 with
`SW_SHOWNOACTIVATE`, never calls `SetForegroundWindow`, and neither reads nor writes the saved
placement. The test file is digital silence (amplitude 0). Input is posted messages
(`scripts/post.ps1`), never synthetic input; screenshots use `PrintWindow`. Behaviour is tested
in unit tests against a fake of the host (no window, no foobar2000), and states are rendered to
PNG without a window by the shot runner.

Why: tests must never disturb the person using the machine, and most behaviour does not need a
window to be tested.

Would overturn it: a bug that only shows with real input; then the check is added to the testbed
run, still posted.

## D-011. No CPU at idle: events drive repaints, a timer runs only while playing and visible

**2026-11-23.** The 200 ms timer of Phase 1 (polling position, order and state) is gone. State is
re-read on foobar2000's callbacks (new track, stop, pause, seek, time, volume, playback order).
A timer runs only while a track is playing, not paused, and the window is visible, and only to
move the seekbar and the time smoothly between the once-a-second time callbacks.

Why: stopped, paused or minimized, mdplay must cost nothing; it sits in foobar2000's process for
hours.

Would overturn it: a visible thing that must change without any callback (then give it its own
timer that runs only when it is visible and changing).

## D-012. Shared first, with one boundary: the toolbar stays here

**2026-11-23.** Code another app could use goes to markdown-shared-rs (the owner's rule of
2026-11-13 in mdedit's `docs/DECISIONS.md`). What stays in mdplay: the toolbar, the volume and
seek sliders for now, the bridge to foobar2000, the layout engine and playlist view to come, and
anything that would otherwise add weight to mdview's or mdedit's exe. A widget moves when it is
truly generic and another app wants it, behind a feature flag if it adds dependencies; a hosted
Win32 window helper (surface, guard, drag, placement, slider, caption colours) is being added to
the shared repo, and mdplay will swap its own copies for it in a later step.

Why: no duplicate work, and the shared repo stays lean.

Would overturn it: nothing foreseen.

## D-013. A release is a version heading in CHANGELOG.md on main, never a tag by hand

**2026-11-23.** `CHANGELOG.md` at the repository root is the one place a version is written. A push
to `main` that touches it, or `workflow_dispatch` on `main`, runs `.github/workflows/release.yml`: the
first `## <x.y.z>` heading that is not `## Unreleased` is the version, the text under it is the release
notes, and the tag is `v<version>`. The workflow builds and checks the component exactly as `ci.yml`
does, packages `foo_ui_mdplay-<version>.fb2k-component`, writes `SHA256SUMS`, tags the commit it built
and publishes a GitHub release (a pre-release when the version has a suffix; never a draft). While the
first heading is `## Unreleased`, or the tag already exists, it says `nothing to release` and builds
nothing. Only the owner renames `## Unreleased`; nothing releases by itself.

Why: the component had no version anywhere — the DLL carries no version resource (`component/` has no
`.rc`), and `ui-rs/Cargo.toml`'s crate version is the staticlib's, not the component's — so a release
needs one authoritative number, and the one file a release must edit by hand should be the file it
takes its notes from. Tagging by hand would allow a tag with no notes and no build that produced it.

Would overturn it: a version that must be read from the binary (a version resource that Preferences >
Components shows) — then the resource holds the number and the workflow checks `CHANGELOG.md` against
it; or releases made somewhere other than GitHub releases of this repository.

## D-014. The layout is mdplay's own pure tree, saved as versioned text

**2026-11-23.** The main area is a tree of `Split` (horizontal or vertical, one fraction and one
minimum size in logical px per child), `Tabs` (a stack of element slots with one active) and
`Slot` (an element id). It lives in `ui-rs/src/layout.rs`, has no Win32 and no painter, and is
solved into rectangles for the content area. A child never goes below its minimum; when the
minimums alone do not fit they shrink together so the children still fill the area. Splitters are
dragged with both neighbours clamped to their minimums. The tree is written and read as one
versioned s-expression, `(mdplay-layout 1 ...)`; the parser never panics and refuses anything it
does not understand (format, version, form, id, counts, non-finite or negative numbers, depth over
24, more than 256 nodes, over 64 KiB), and an unreadable tree falls back to the shipped layout.
The format is mdplay's own, not Default UI's `theme.fth`.

Why: a pure tree is tested without a window (D-010) and keeps the window, painting and input thin;
it is also the Wine-safe shape, since nothing new touches an API Wine may render badly (D-004).
Fractions rather than pixels survive a resize, and minimums in logical px survive a DPI change.
Text that a person can read and a strict parser cannot be hurt by matters on the launch path and
in foobar2000's configuration (D-007). The toolbar, its slider math and this engine stay in mdplay
rather than markdown-shared-rs (D-012). Storing the text in a `cfg_var` and exporting it is the
step after this one; this entry covers the model and the format.

Would overturn it: hosting Default UI elements whose own layout model must be kept, or importing
`theme.fth` (Phase 7) proving that another model is needed.

## D-015. The layout is stored in its own cfg_var; a finished drag or a chosen tab writes it

**2026-11-23.** The tree is kept in foobar2000's configuration as its own `cfg_string` (GUID
`7C41D2A6-5E83-4B97-9A10-6D2F8C4E51B3`), reached through `mdp_host_layout_get` /
`mdp_host_layout_set` in the shim's C ABI, never through the placement string. `App::new` reads it,
installs `Layout::parse_or_default` and gets the shipped tree for anything missing, truncated or
unreadable. It is written only when the tree actually changed: a divider drag that ended somewhere
new, or a tab that was clicked. Never on a pointer move, a hover or a start. `App::set_layout`
(what installs a stored or edited tree) writes nothing. The active tab is part of the tree, so a
click on a tab is a layout change and is saved with it; a click on the tab already showing changes
nothing and writes nothing. A tab takes the press rather than the release, as a tab strip does
elsewhere. Exporting and importing the text as a file is dropped for now: it is not needed to carry
a layout across a restart, and it would be a new decision if it comes back.

Why: a dragged splitter that dies with the window is a broken layout editor, and a `cfg_var` is the
storage that needs no file, no path and no new dependency (D-001, D-008). Writing on every move
would put a config write on the pointer path; one write per finished change costs nothing at idle
(D-011). Its own key, not the placement's, so one broken value cannot take the other with it, and
each falls back on its own. The read at start adds one config string and one bounded parse to the
launch path: 211 bytes for the shipped tree, 1.00 µs a parse in the release build (printed by the
shot runner), against a 50 ms budget.

Unlike the placement (D-010), the layout **is** read and written in test mode. It carries no screen
position, the testbed has its own profile, and the restart check of this slice (drag a splitter,
close, start again) needs it. Nothing else about test mode changes.

Would overturn it: a layout that has to be shared between machines or edited as a file (then a file
next to the profile, and this entry is replaced), or foobar2000's configuration proving unreliable
for it.

## D-016. The playlist view reads foobar2000's active playlist, row by row, and stores nothing

**2026-11-23.** The element in the layout's `playlist` slot is mdplay's own playlist view over
**foobar2000's active playlist**. It is virtualised: `Playlist::load` asks the shim for the item
count, the focus and the playing item, and then only for the selection and titles of the rows a
view of its rectangle actually shows; a 100 000-item playlist costs the same as a ten-item one and
no title is formatted before it can be seen. Titles come from foobar2000's title formatter through
one default string, `%list_index%. %artist% - %title%`, one column for now. Selection, focus,
"which one plays", select and play are the playlist manager's own; mdplay keeps no copy of the
playlist and no list of its items. Changes arrive as `playlist_callback_single` events:
`MDP_EV_PLAYLIST` for items added, removed, reordered, replaced, edited or a playlist switch (which
drops the formatted rows), `MDP_EV_SELECTION` for selection and focus (which does not), and
`on_items_modified_fromplayback` is deliberately not subscribed, so a playing tick formats nothing.
A click selects at once (an overlay the next read clears) and then asks foobar2000 to match; a
double click also runs foobar2000's default action for the item.

Why: it follows D-001 and D-008 — foobar2000 owns playlists, title formatting and playback, and
mdplay draws them — and D-011 — nothing polls, and work happens only when a callback or a person
asks for it. Virtualising is what makes it viable at the owner's playlist sizes: formatting is the
expensive part and it happens once per visible row. Reading index by index keeps the C ABI flat
(D-003) and testable: `host.rs`'s fake answers the same calls, so the element is tested with no
window and no foobar2000 (D-010), and everything is drawn with the Painter only (D-004). The view
stays in mdplay rather than markdown-shared-rs: it is the foobar2000 bridge, not a generic list
(D-012).

Would overturn it: hosting Default UI's playlist element in Phase 4 instead, or the owner's
columns and album grouping needing more than one format string — then the element grows its own
column model, still reading foobar2000's items rather than storing them.

## D-017. The playlist view has its own column model, formatted one row per call

**2026-11-24.** Replaces D-016's one format string (D-016 named this as what would overturn it).
`ui-rs/src/playlist/columns.rs` holds the columns: a name, a cell (foobar2000's playing indicator,
drawn by mdplay, or a title-format script), a fixed or weighted width and an alignment. The shipped
model is Default UI's stock five: Playing; Artist/album `[%album artist%][ - %album%]`; Track no
`[%discnumber%.]%tracknumber%`, right; Title / track artist `%title%[ // %track artist%]`; Duration
`[%length%]`, right. A row is formatted by one `mdp_host_pl_format_row` call that takes every
script and answers NUL-separated texts, each through the playlist's own formatter, so `%list_index%`
and friends behave as before. `mdp_host_pl_format_item` is removed. The columns are not stored and
cannot be edited in this slice. The shim's title-format cache gained a larger bound (256 entries), a
no-allocation lookup and a remembered compile failure. The shim's cut, row packing, key hash, group
starts and group state machine live in an SDK-free `component/src/pure.h` with its own test program
(`pure_test.cpp`, run by `scripts/test-shim.ps1`).

Why: the owner's columns are Default UI's (their configuration holds no custom playlist-view
columns), and widths, alignment and elision need each column's text apart; NUL cannot occur in a
formatted text, so the reply is unambiguous, and one call per row keeps the cost per visible row at
one handle lookup (D-016's virtualisation is unchanged). Nothing is stored because nothing could
write it yet: a stored format with no editor is only a migration burden.

Would overturn it: a column editor (then the model gets its own cfg_string and a versioned text, as
D-015 did for the layout), or a column needing playback fields per tick.

## D-018. Album groups are found by the shim, mapped to rows by the view, built off the main thread above 2000 items

**2026-11-24.** Refines D-016's "stores nothing": the shim keeps one derived index, the group start
items of the active playlist, never a copy of its items. Item 0 starts a group and item i starts one
when `[%album artist% - ]['['%date%']' ]%album%`, formatted from its own static info, differs from
item i-1's; the header text is formatted by the same code, so it always reads as its key. Each group
gets a header row of the same height as a track row above it, never collapsed. The view turns the
starts into a row map (row of item, item or header of row, each a binary search). Groups are built
on the first `mdp_host_pl_groups` call after a playlist content change, infos read in batches of
4096 (`metadb_v2::queryMulti_`) where available, else one `get_info_ref` per item: on the main
thread up to 2000 items, otherwise on a below-normal `fb2k::splitTask` worker with `run_hook`,
installed through `fb2k::inMainThread` only if no change came since (a generation counter), and
announced by `MDP_EV_GROUPS`. Both paths use `queryMulti_`, never `queryMultiParallel_`: the plain
query calls back on the calling thread, so one compiled script is never run on two threads at once,
and the SDK does not say `run_hook` may be. Both paths go through the same state machine. An
info-only change (`on_items_modified`) during a build lets it finish and asks once more, so a burst
costs one rebuild. `initquit::on_init` keeps the groups the first load built when the active
playlist and its item count are still the ones that build saw, so a start runs one pass, not two;
the residual risk is a change between that load and `on_init` that keeps the count (a tag edit, an
in-place replace), whose headers show the old text until the next change. Until the groups arrive
the view keeps its previous headers when the item count is unchanged, and is drawn flat otherwise;
the top item stays where it was when the headers arrive, and when that item is the first of its
album and had no header above it, the new header becomes the top row. Selection changes never
regroup. A build whose completion could not be posted leaves the groups pending until the next
playlist change.

Why: header rows move every row below them, so the scroll limit, the scrollbar and hit testing need
the count of headers above any row, and that needs every item's key once; at the owner's playlist
sizes that is not cheap enough for the main thread or the 50 ms startup budget. 2000 items is kept
as the threshold because a 2000-item playlist's first pass on a fresh testbed start cost 4.75–4.99
ms (1.50 ms warm, after `/add`), under the 10 ms the threshold allows; 20 000 items took 38–43 ms on
the worker, off the main thread, and 13.78 ms when forced onto the main thread
(`MDPLAY_GROUP_SYNC_MAX=100000`, which made `ui_init` 24.70 ms). Measured as the shim's `ui_init`
(`mdp_ui_init` with `App::new`, the first load and the main-thread pass; the first `WM_PAINT`
comes after it from foobar2000's message loop and is not in the figure), a start
cost 5.6–6.3 ms with an empty playlist, 10.5–16.2 ms with 2000 items persisted and 10.1–17.1 ms
with 20 000; there is no figure from before this slice, since the timing line is new, and the empty
playlist is the nearest baseline. So the first build after a start is not sent to the worker
regardless (`g_group_first_async` stays false). Nothing polls: a build happens only after
foobar2000 says the items changed (D-011).

Would overturn it: run_hook proving unsafe off the main thread (then a chunked main-thread build), a
measured pass so fast that the worker is not needed, or collapsible groups (then the map gains state).

## D-019. Wine is checked once, as the roadmap's last goal, not at every phase

**2026-11-24.** Replaces D-004's "every phase is checked under Wine as well as on Windows before it
is merged" (the rest of D-004 stands: Linux through Wine is in scope, and mdplay keeps to plain
Win32 and GDI blits of a software-painted bitmap). On the owner's word, phases are merged once they
have run on Windows; the Wine check becomes the last goal of the roadmap, run once over everything
built, before the first release. CLAUDE.md rule 13 changes with it.

One Wine run was made before this decision, on 2026-11-24, of `main` at Phase 3 slice 2a: Debian 13,
Wine 10.0 (Debian's package, 64-bit only), foobar2000 x64 from a copy of the testbed, on a private
Xvfb display with no window manager, input by xdotool on that display, ALSA's dummy sound card. Seen
working: the window, the whole frame painted, DejaVu Sans standing in for Segoe UI; the toolbar
(pause, the volume drag, the order dropdown and the menu, both drawn by mdplay); the playlist with
its five columns and album headers; click, double click, Down and Enter; Shift+Down and Ctrl+Down
left alone (the first time the modified keys were exercised with a real key state); a divider drag
and a tab click; playback with the seekbar and the status line moving; the layout, volume, playlist
and focus all back after a clean `/exit` and a restart. Not working there: a resize or move made from
the X side reached the window but mdplay neither laid out again nor saved the placement, so the
frame drew clipped and the old position came back. With no window manager Wine may not send
`WM_SIZE` for a geometry it did not ask for; that is a guess, to be settled in the final check
under a real window manager.

Why: a Wine run per phase costs a VM session for a constraint that the architecture already keeps
(D-006: nothing Wine renders badly is used), and the one run made found nothing in the painting or
the input that a later phase is likely to break.

Would overturn it: a phase that adds an API outside plain Win32 and GDI (a hosted element, WebView2
in Phase 5), which is checked under Wine when it is built, or a Wine regression found late that a
per-phase check would have caught cheaply.

## D-020. The playlist's right-click menu is foobar2000's, drawn by mdplay, never modal

**2026-11-24.** A right-click in the playlist shows the menu foobar2000's `contextmenu_manager`
builds for the active playlist's selection (`init_context_playlist`, the reduced view, the full
one with Shift held at the release or with Shift+Menu key, shortcuts shown), every item and
submenu of every component included, drawn by mdplay with mdshared's `Menu` and `Painter` in the
toolbar's palette; there is no native `TrackPopupMenu`, on the owner's word. The shim walks the
tree once per opening into a flat, depth-first table of rows (kind, depth, flags, command id,
name), capped at 4096 rows and depth 16 with a console line when a cap cuts, and keeps the
manager until a command runs, the menu closes, another is built or foobar2000 shuts down. Each
build has a generation; a run or close names it, so nothing meant for one menu acts on another.
`mdp_host_ctx_run` lets go of the menu before the command runs and calls `find_by_id` and
`execute` itself, never the `noexcept` `execute_by_id`, so a throwing component cannot end
foobar2000. Building and running happen in `run_actions`, with no borrow of the app and no mouse
capture held, because both run other components' code (events, modal dialogs, calls back into
mdplay); no queued close waits for the next input message. The menu is an ordinary mdplay popup:
no modal loop, no capture, closed by Esc, a left press outside it, losing activation,
`WM_CANCELMODE`, a press on the frame or the start of a move or size, a resize or scale change,
or a structural playlist change or a selection change while open (its commands would act on
another selection). A right press elsewhere in the playlist closes it and opens a new one there,
with that press's selection, as Default UI and Explorer do (the owner's choice); a right press
outside the playlist only closes it. A change of item info only (a tag or statistics write)
leaves it open, as a native menu stays; the shim tells the two apart with the event's value.
Nothing is re-read while it is open. Selection follows Default UI's list (libPPUI's
`CListControlWithSelection`): an unselected row becomes the selection, a selected one keeps it,
both take the focus; a header selects its album unless all of it is selected, focusing its first
item; empty space selects nothing. The Menu key and Shift+F10 (`WM_CONTEXTMENU` with no point)
open it at the focused row, scrolled into view; a `WM_CONTEXTMENU` with a point outside the client
area is left to `DefWindowProc`, so the title bar keeps its system menu. Submenus are stacked
`Menu` levels in mdplay's own `ctxmenu.rs`: a submenu opens on a click, Right, Enter or its access
key at once, and on hover after the system's menu delay (`SPI_GETMENUSHOWDELAY`) through a
one-shot timer, the pointer crossing other rows on its way in. Names come from foobar2000 without
access keys, so mdplay escapes `&` and assigns them by foobar2000's own rule
(`win32_auto_mnemonics`), matched against the typed character (`WM_CHAR`), not the virtual key, so
the keyboard layout's own letters count; the text after a tab is the shortcut. A key that closed a
popup does not auto-repeat into the list.

Why: D-008 (foobar2000's menu, not a copy), D-011 (nothing polls; one timer, once, while a submenu
is pending), D-007 (nothing unwinds or throws across, and a component's throw is caught), D-010
(Shift comes from the message, so posted input can ask for the full menu). The cascade stays in
mdplay for now (D-012): mdshared's `Menu` at the pinned rev has no submenus but exposes `row_span`
for exactly this, mdedit keeps its own two-level cascade in its `ui.rs`, and a shared cascade
would have to serve both with mdedit opting in; that is a change to plan with mdedit, not a side
effect of this slice. The shared crate is not changed and its rev does not move.

Would overturn it: a shared cascade in markdown-shared-rs that mdedit also takes (then mdplay
moves to it); the menu proving wrong under Wine or with a component whose items must refresh while
open (`contextmenu_manager_v2`'s `menu_tree_item::refreshState`); the owner wanting the menu to
reach past the window's edges, which a drawn menu inside one window cannot.

## D-021. Album art is a padded left column, fetched by the shim on a worker, decoded by zune-jpeg in Rust

**2026-11-24.** The grouped playlist gets Default UI's album art column: the album's front cover
(`album_art_manager_v2`, `cover_front`, of the album's first item, so foobar2000's own rules for
embedded and external art and other components' fallbacks apply), 88 logical px square in a
100 px column left of the five columns, under the album's header. An album with fewer tracks than
the cover needs rows (five) gets blank pad rows after its tracks (`Row::Pad`), so a cover is never
cut by the next album; pads are never selected, focused or played, a click or right press on one
selects nothing, and the keys step over them. Only a grouped view has the column, and only when it
is wide enough for the column and the five columns' minimums; a narrower view keeps the columns and
has no covers and no pads. The shim fetches one cover at a time on a below-normal `fb2k::splitTask`
(newest request first, at most 16 waiting, the oldest dropped), calls the Rust export
`mdp_ui_art_decode` on that worker to decode and fit it, and installs the thumbnail on the main
thread, announced by `MDP_EV_ART` (latched like the other playlist events). JPEG is decoded by
`zune-jpeg` (=0.5.17, first =0.5.15, the owner's choice over WIC in the shim; adds zune-jpeg and zune-core, and
328 KB to the DLL), PNG by the shared `decode_png_rgba`; anything else, over 4096x4096 pixels or
over 16 MiB, is no art. The UI keeps the thumbnails in a 4 MiB cache keyed by the album's header
text, for the session, and requests only for albums on screen, at most 8 per load. A cover is drawn
with the shared `Bitmap::image`, which ignores the painter's clip, so a cover cut by the list's edge
is cut by cropping its own rows.

Why: the owner chose the padded column (Default UI's look) and zune-jpeg (the decoder mdview
already pins; pure Rust, so Wine runs the same code). Decoding off the main thread keeps a
3000x3000 cover's 60 ms out of the window's frame and out of startup; one job at a time bounds the
transient memory to one decoded picture (26 MiB for 3000x3000, measured).

Would overturn it: a setting to hide the column or change its size (then it is stored), art the
user changes during a session needing to show before a restart, or the decoder moving into
`mdshared-text` with mdview's (rule 5).

## D-022. Layout Editing Mode: a mode with a banner, edited by a right-click menu and by dragging, with undo

**2026-11-24.** The layout is changed in a mode, never by accident. **Edit layout**, the first item
of the main menu (checked while on), turns it on; a 30 px banner above the main area says so and
holds Undo, Redo, Reset... and Done. In the mode every pane has an accent frame and a name chip at
its top left; the playlist takes no clicks, double clicks, right clicks or keys (the wheel still
scrolls it), and foobar2000's own context menu is not opened. Two ways to change the tree:

- **A right click on a pane** opens mdplay's layout menu (the same cascade as D-020, a menu of
  mdplay's own commands): Replace with, Split left, right, above and below, and Add as tab, each a
  submenu of the elements not in the layout; Cut and Paste (left, right, above, below, as a tab);
  Remove; Undo and Redo; Reset to default layout...; Done editing. An element is in the layout at
  most once (D-015's unique ids), so Cut takes it out and Paste puts it back elsewhere; there is no
  Copy. Leaving the mode with something cut leaves it out, as Remove would.
- **Dragging a pane by its chip, or a tab by its tab,** past 4 px shows where it would land: over
  another pane, its middle (the pane inset by a quarter on each side) makes it a tab there and otherwise the nearest edge (relative to the
  pane's size; ties go left, right, top, bottom) puts it on that side, the preview filling that
  half. A drop that would change nothing shows nothing. A tab pressed and released without moving
  is chosen, as outside the mode.

The edits are pure functions of the tree (`layout/edit.rs`): a refusal leaves it untouched, and
every success leaves a tree that round-trips through the text format, with unique ids, within the
limits, and normalised (no split or stack of one, no split inside a split of the same direction).
A side beside a pane whose parent splits the same way halves that pane's share; otherwise the pane
is wrapped in a new 50/50 split; a new pane's minimum is 100 px. A pane in a tab stack means the
whole stack. The last element cannot be removed. A saved layout written by hand that is valid but
not normalised is normalised before an edit.

Undo and Redo (`layout/history.rs`) keep layout texts: up to 64 steps or 1 MiB a side, the oldest
dropped first, the newest always kept. Every change in the mode records one step and saves once,
divider drags included (only one that ends somewhere new); Reset asks in the banner first and can
be undone. Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z work in the mode; Esc cancels a drag, then the reset
question, then leaves. Leaving forgets the history.

Why: the owner chose a menu toggle with a banner (no hidden key chord, nothing changed by a stray
drag), the right-click menu plus drag (the menu for precise changes, the drag for moving), and Undo
and Redo with a reset. Pure tree edits are tested without a window, and texts in the history reuse
the format and its limits, so a step can never restore a tree the parser would refuse.

Would overturn it: elements that may appear twice (then Copy), a layout file to export and import
(D-015), or the owner wanting edits outside the mode (for example dragging tabs between stacks at
any time).

## D-023. A pane's name chip is faint until the pointer is over it

**2026-11-24.** Amends D-022's look. While editing, a chip is drawn faint (its background at 35%,
its outline at 45%, its name in the muted colour) so the pane's content reads through it; it is
drawn full, as D-022 had it, while the pointer is over it or while it is the chip pressed or
dragged. The hovered chip is followed on pointer moves and found again at a release (Windows sends
no move after a release in place); a repaint is asked only when it changes (D-011). A seek, volume
or scrollbar drag passing over a chip lights nothing.

Why: the owner looked at the opaque chip covering the start of the playlist's first album header
and chose this over moving the content down or leaving it.

Accepted: after an undo, a reset, a resize or a divider drag with the pointer still, the hover is
stale until the next move; while the layout menu is open the hover does not follow the pointer.

Would overturn it: the faint name over the content being hard to read (then the content moves down
while editing).

## D-024. The look is the owner's choice from the prototype, and the user can change it

**2026-11-24.** mdplay's look is data, not constants: the colours, shapes, motion and where the bars
sit are one saved setting, changed from a Look submenu in mdplay's own menu, with the owner's
choice as the default. The choice was made in the HTML prototype (`mockup/html`, opened over a
local server); its CSS tokens are the reference for every colour and size below, and its tweaks
panel is the list of what can be changed.

The default (the prototype's "Copy choices" output):

- **Colour:** dark theme; accent taken from the playing album's art, made readable on the page
  (3:1) before use.
- **Material:** Acrylic behind the bars and the art pane; menus solid.
- **Shape and depth:** corners 6 px; shadows at 60% of the Rust mockup's raised style; depth by
  flat tones and one smooth shadow where the bars meet the panes, never a gradient; menus joined
  to the control that opens them (shared `menu::Look`, roadmap L11, on `wk/menulook`); menu rows
  26 px.
- **Motion:** the shared toolkit's Fluent timings (83 ms fades, 167 ms changes, 250 ms pages);
  menus unfold; submenus open after 200 ms.
- **Layout:** the title bar drawn by mdplay; the menu bar hidden until Alt or F10; the seek bar on
  its own row; one Play/Pause button; playlist rows tinted with a bar on the playing row; thin
  scrollbars that grow under the pointer.

What the user can change: every choice of the prototype's panel except the two below, among them
the four themes (Dark, Light, Warm, Cool), the four accents (Teal, System, Album art, Custom), Mica
and Off beside Acrylic, the Cards depth, Windows' own title bar, the menu bar on its own row or in
the toolbar, separate Play and Pause, and the motion speed down to Off.

Not built: **acrylic menus** (mdplay paints its menus into its own frame, so DWM cannot blur under
them; mdplay would have to blur its own pixels at every open, and over the dark bars and rows it
barely shows), and the prototype's desktop pictures, which are only there to judge the backdrop.

Rules that keep it inside the budgets and D-004:

- A changed look is read once and painted; nothing polls. Animations run a timer only while
  something moves and the window is visible (D-011), and Off removes them.
- Acrylic and Mica are DWM's, through the shared `frost` module (chrome keyed to transparency as
  the frame is copied out). Where DWM has no backdrop (Windows 10, Wine) the bars are their solid
  colours; nothing else changes.
- The title bar drawn by mdplay keeps Windows' snap layouts and caption behaviour (the shared
  `snap` module). If it fails the Wine check (D-019), Wine gets Windows' title bar by default.

Why: the owner compared every option in the prototype, light and dark, and could not choose one
look for everyone; making it a setting costs almost nothing while running (values read while
painting), and most of the cost is turning the nine colour constants into a palette read at paint
time, done once.

Would overturn it: the frame time or the startup budget broken by the look being data or by the
backdrop, the custom title bar proving unworkable on Windows, or the owner wanting a look file to
share (Phase 7's theme file) instead of a menu.

## D-025. The look is changed in a dialog, saved as one text, and its pieces live in the toolkit

**2026-11-24.** Changes how D-024 is reached; D-024's defaults and its list of choices stand.

- **A Look dialog, not a Look submenu.** ☰ > Look... opens the toolkit's `settings::Form` over the
  window. A submenu would need a row per value of ten settings, steppers for the sizes and a text
  field for the custom colour; the form has all of them, keyboard included, and applies each
  change at once, so the owner sees it as the prototype's panel shows it. It offers only what is
  drawn today: motion, the submenu delay, the backdrop, the title bar and the menu bar are saved
  but join the dialog with their steps (L2 to L7), so no row in it does nothing.
- **One text in its own `cfg_string`**, `mdplay-look 1` and then `key value` lines, the toolkit's
  `appearance` format. A key it does not know survives a save, so a later mdplay's choices are not
  lost by an earlier one; a value out of reason keeps the default; at most 4 KiB is read.
- **The shared toolkit holds what another app can use** (the owner, "most stuff will be useful for
  other apps"): the schemes, the accent sources and their rules, the motion factors, the text
  format, a menu's shadow strength and joined menus (`markdown-shared-rs`, roadmap L12, on
  `wk/menulook`). mdplay keeps its own dark palette, its three light palettes, the row, scrollbar
  and depth styles, the cast shadows and the dialog's rows.
- **The album-art accent is the playing album's cover in the playlist's art column**, read once
  per cover. With no cover yet (stopped since start, a flat view, an album without art) the
  scheme's own accent is used, so the default draws exactly the old dark and teal; once read, an
  accent stays while stopped, so stopping does not repaint everything.
- **The desktop's accent is read at start and again on `WM_SETTINGCHANGE`**, the message Windows
  sends when its colours change: nothing polls.
- **While the dialog is open it has every input**, and what it has no use for is the system's, not
  foobar2000's: F10 and Alt chords go to `DefWindowProc` (Alt+F4, Alt+Space), never to the
  keyboard shortcuts; a click that closes it is eaten whole, double click included.

Would overturn it: the owner wanting the submenu after all, a setting text that has to be shared
with other apps (then it becomes Phase 7's look file), or the cover accent wanted in the flat view
(it would need the playing track's art asked for on its own).

## D-026. Shadows are the prototype's box-shadows, computed, not stacked boxes

**2026-11-25.** Refines D-024 (the look) and D-025 (its shared pieces); both stand.

The owner, looking at L1: "close but not exactly there. especially the drop shadows". Measured
against the prototype at full resolution (headless Edge), the Look dialog's shadow was a black band
(the toolkit's stacked boxes, each blended and rounded down, so a dimmed page went to 0 for 9 px),
and menus' shadows were as tall above as below.

- **A soft shadow is the CSS box-shadow it imitates**: a rounded box blurred by a Gaussian (sigma =
  blur / 2), offset, blended once per pixel and rounded to nearest (shared `Painter::soft_shadow`,
  `Shade::POPUP` = `0 8px 24px 55%, 0 2px 6px 35%`, `Shade::TAB`; ×0.45 on light pages). Under
  the order menu and the covers it matches the prototype within 1/255. Corners are cut into strips
  by the blur, not by the pixels, so a big corner costs no more than a small one (the dialog at
  150% with the largest corners: 5.5 ms).
- **Every one of them is an opt-in in shared** (`menu::Look::soft_shadow`,
  `overlay::draw_dialog_card_with`, `settings::Style`): no other app's pixels change.
- **mdplay draws as the prototype does**: menus, the joined tab and the dialog card cast the soft
  shadow; the dialog's card has the corners + 2, its chosen segment is a neutral raised pill and its
  headings small capitals; menu separators are 11 px; the order field's arrow points up while its
  menu is open; covers have rounded corners and a shadow; under "tones and shadows" the bars end in
  their shadow, not a hairline (the hairline comes back whenever no shadow is cast; under 15% none is,
  since it would move the page by a level or two).
- **Not matched, on purpose**: sliders and a two-way Joined/Apart instead of steppers and a toggle
  (the shared form has no such rows yet), letter-spacing on headings (the painter has none), the
  prototype's 13 px menu text (shared, every app's menus would change), and the dimmed backdrop
  stays (the prototype has no modal dialog to compare with).

Would overturn it: the owner preferring a lighter or heavier shadow than the prototype's (the
Shadows setting already scales it), or a shadow showing in a profile run.

## D-027. The prototype's rows, menus, field and backdrop, closer

**2026-11-25.** Refines D-026 (its "not matched, on purpose" list loses the 13 px menu text and
the backdrop) and D-024; both stand.

A review against the prototype (`mockup/html`) after D-026 found six differences left; the owner:
"Fix all six". In the look (`Skin::prototype`; the classic skin of the Rust mockup is unchanged):

- **Playlist rows**: the selection is 30% of the accent (16% before); the playing row's number and
  title are in the accent, the title semibold, and it has no ▶ (its style, tint, bar or box,
  marks it); numbers and durations are muted; the focus frame is at 55% and only on a row that is
  not selected.
- **Menus** have the prototype's highlight (`--mhover`: white 10% on dark, black 6.5% on light,
  a warm and a cool ink on Warm and Cool, over the popup), not the toolkit's hover; their labels are
  13 px and the check mark and the icon share one 30 px column (shared `menu::Look::text`,
  `one_lead`, opt-in, so no other app changes).
- **The Look dialog** dims the window at 35% of the classic backdrop (shared
  `settings::Style::backdrop`): the prototype has no modal dimming, and a look being changed
  should stay in view; a little remains so the card reads as on top.
- **The order field** keeps the prototype's field line (per scheme, `--fieldline`) while its menu
  is open, where it took the accent; on a light scheme its foot is darker (30% toward the text),
  as the prototype's `border-bottom-color`.

Would overturn it: the owner wanting the window dimmed as before, or row hover (the prototype has
36% on a hovered selected row; mdplay has no row hover and none was added).

## D-028. The menu bar: foobar2000's main menu, hidden until Alt by default

**2026-11-25.** L2 of the look (D-024). Adds to D-020 (one shim-kept menu at a time), which stands.

- **What it shows.** foobar2000's own main menu: every top-level `mainmenu_group_popup` (parent
  `guid_null`), in priority order, built on demand through `mainmenu_manager_v2` with the shim's
  flattening (`mm_flatten`, the right-click menu's row format and caps). Shift held while it opens
  shows the items foobar2000 hides by default. mdplay adds and removes nothing.
- **One kept menu.** A main menu and the playlist's menu share the shim's one slot and its
  generation; opening either releases the other. A command runs after the menu is released, as
  the right-click menu's does.
- **Where it goes** is a setting (`menubar`): *Hidden (Alt)*, the default, as the prototype's;
  *Own row*; *In toolbar*, titles from 14 px in, before the transport behind a 1×20 rule. The
  prototype's measures: titles 12.5 px with 10 px padding on a 28 px row, 34 px high in the
  toolbar. A click on the bar's own row keeps a bar Alt showed, as the prototype's does.
- **Its menus** are the right-click menu's cascade (`ctxmenu::Cascade::around`), hung under the
  title and joined to it, flush whether or not the look joins the toolbar's menus (D-024), as the
  prototype hangs every bar menu.
- **The keyboard is Windows'**, which the prototype only sketches: Alt alone puts the keyboard on
  the titles (and shows a hidden bar), Left and Right walk them, Down, Up or Enter open one, Alt
  with a title's letter opens it, F10 opens the first (or closes an open menu), Left and Right
  move between open menus. An Alt chord foobar2000's shortcuts took opens no title and does not
  beep; Alt with Ctrl (AltGr) is never a tap; Alt+Space stays the system menu's; the release of
  an F10 mdplay used is not passed on (it would start the system menu's invisible mode). A menu
  that cannot open leaves the keyboard on its title.
- **No new idle cost**: titles are measured when the scale changes, nothing is built until a menu
  opens, no timer is added.

Would overturn it: the owner wanting Alt to show the bar without the keyboard focus (as the
prototype does), or foobar2000's own menu bar (a native `HMENU`) for compatibility with a
component that expects one.

## D-029. The toolbar's choices: one Play/Pause by default, the seek bar's place

**2026-11-25.** L3 of the look (D-024). Two settings in the Look dialog's Layout section, as the
prototype offers them, with its defaults:

- **Transport**: *One Play/Pause* (the default) or *Play + Pause*. The toggle sits in Play's place,
  shows what a press does, and is not lit in the accent (the prototype's `#b-toggle`). The classic
  skin of the Rust mockup keeps two buttons.
- **Seek bar**: *Own row* (the default), *In toolbar*, or *Row + now playing* (cover, title,
  artist before the times). The strip's text is one `format_playing` per refresh, only in that
  mode; its cover is the playlist's cached thumbnail, never a fetch of its own.
- **A toolbar that does not fit drops pieces** rather than drawing them under ≡: the volume's
  text, then the volume, then the order field. This also covers L2's menu bar in the toolbar,
  which at the window's 660 px minimum ran past ≡ before.

Would overturn it: the owner wanting the order field kept before the seek bar in a narrow window,
or the strip to take its text from foobar2000's status script.

## D-030. The toolbar's choices after their review: the prototype's spacing, buttons dropped too

**2026-11-25.** Adds to D-029 after its Opus review against the prototype; D-029 stands.

- **The seek bar in the toolbar shares the free space with the room before ≡**, as the
  prototype's `.seekblk` and `.spacer` (both `flex: 1`) do, and sits 28 px before the order field
  (two 14 px margins). The first build gave the bar all of it and closed the fields up to ≡.
- **The transport's last buttons are dropped too** when the menu bar's titles in the toolbar push
  them past ≡, so D-029's "never drawn under ≡" holds for every part.
- **The strip's text is read on events and on a change of the seek bar's place**, never on the
  200 ms tick (a new track, its dynamic info and a stop are all events); its cover's place is kept
  while the cover loads, so the title does not jump.

Would overturn it: the owner preferring the fields at the right edge.

## D-031. Motion: the shared animator driven by the whole-frame paint, a frame timer only while something moves

**2026-11-25.** Roadmap L4. Replaces D-020's submenu delay (the system's `SPI_GETMENUSHOWDELAY`):
the delay is now the look's. D-011 stands and is how this is built.

- **One animator, asked by each paint.** `App::paint` asks the shared `anim::Animator` for every
  value that moves (a hover's shade, a menu's entrance, the tab underline's place) and the animator
  says when the next frame is due. win.rs then arms a one-shot timer (id 3) for that moment, or
  kills it when nothing moves. At rest there is no timer and no frame: D-011's "no CPU at idle"
  is kept by construction, and a hidden or minimized window, which is not painted, asks for none.
- **The prototype's timings, scaled by the look's speed.** Fluent's 83, 167 and 250 ms with its
  curves (`ui/motion.rs`, `Motions`); Speed is Off, Snappy (0.66), Fluent (1, the default) or
  Soft (1.5). Off moves nothing, and neither does any speed while Windows' "Animation effects"
  is turned off (`platform::motion_reduced`, read at start and on `WM_SETTINGCHANGE`).
- **Menus enter as the prototype's do.** Menus enter (Look..., Motion): Unfold (the default) or
  Drop. A menu hanging from its control or title unfolds from that edge, or fades and drops 6 px
  with Drop; one opened above its control rises; the playlist's menu, opened at the pointer,
  drops; a submenu slides 6 px in from beside its row. Moving along the menu bar from one menu to
  the next is instant, as in Windows.
- **A closed menu fades out from its last pixels.** The frame before a menu closes is kept (its
  bounds, its joined control included) and faded over the new frame for 167 ms, accelerating.
  Only the top level fades: while a submenu is open, each paint keeps the top level as it looked
  before its submenus were drawn, and that is what fades, the submenus going at once as the
  prototype's do. A menu opened during the fade replaces it. No close path had to change, and
  nothing is kept once it has gone.
- **Glides end.** A press on the seek bar glides there for one `travel` from the press, as the
  prototype drops `.glide` after 167 ms, whatever playback does meanwhile; a wheel notch glides
  the volume until it arrives. After that playback's steps, drags and foobar2000's own volume
  changes move them directly, so a playing track asks for no frames at any speed. The tab
  underline and the hover's shade move by tab index, mapped onto the tabs as they are in each
  frame, so a resize or a dragged divider carries them and only a change of tab slides them.
- **The submenu delay is the look's**: 0 to 600 ms in steps of 50, 200 by default, as in the
  prototype; the timer's floor stays 10 ms.
- **Tests draw at rest.** In a test the animator's policy is Never unless the test asks for
  motion, so every existing test and shot draws each value at its target; the motion tests and seven
  shots move a hand-driven clock in 10 ms frames.
- **Where it differs from the prototype**: the painter does not rotate or scale, so the order
  field's arrow cross-fades from down to up rather than turning 180°, and the toggle's two icons
  cross-fade (167 ms, linear) without the prototype's scale and turn.
- **Left for later:** the menu rows' own hover fade (inside the shared `Menu`), the menu bar row
  growing as it appears, the old pane fading out under the new one (the new pane fades in over
  the page), the playlist scrollbar's widening at the prototype's 167 ms decelerating and at the
  look's speed (shared's `draw_scrollbar_animated` uses a fixed 83 ms linear fade), and an
  entrance for the Look dialog.

Would overturn it: a frame timer measured at rest, or the owner finding a motion wrong against the
prototype.

## D-032. The Cards depth: panes as cards on the bars' tone, the gap owned by the layout

**2026-11-25.** Roadmap L5. Adds a third depth to D-024's two; D-024 and D-025 stand.

- **What it draws, as the prototype's `data-depth="cards"`:** the bars' tone runs on behind the
  panes; every pane (a slot, or a tab stack as a whole) is a card with the look's corners + 2 px,
  a hairline border in the scheme's line colour and the prototype's `0 1px 3px` shadow at 30% of
  the look's strength (under half on a light page). The panes stand 6 px in from the window's
  sides and foot (none at the top, as `.main`'s `padding: 0 6px 6px`) and 6 px apart; there are
  no divider lines, no hairline under the bars or over the status bar, and a tab stack's strip
  is its card's own page. A placeholder pane is the card's page too.
- **The gap belongs to the layout tree** (`Layout::set_gap`), not to the text it is saved as:
  every solve (painting, hit tests, a divider's drag, Layout Editing Mode's handles and docking)
  then agrees on it. The look sets it (`Depth::split_gap`), and a tree read, edited or restored
  keeps the gap of the one it replaces.
- **Rounded content without a rounded clip:** a pane draws square, then the shared painter's new
  `round_off` paints the bars' tone over what lies outside the corners and `outline` draws the
  border, both opt-in (shared `wk/menulook`). The shadow is cast after the rounding, so it
  shades the corners' wedges as `box-shadow` does; a tab pane rising into place is clipped to its
  content (`.pane{overflow:hidden}`), as nothing else paints the gap under it. The divider's
  highlight under the pointer is the same 3 px accent bar, centred in the 6 px gap, its ends
  rounded 2 px at every depth (`.div::after`). Layout Editing Mode's frames follow the cards'
  corners.

Would overturn it: the owner wanting a top margin, or a pane's content inset inside its border
(it is drawn to the card's edge, the border over its outermost pixel).

## D-033. The title bar drawn by mdplay: Windows' frame kept, its caption taken into the client area

**2026-11-25.** Roadmap L6. Replaces, for the default look, D-024's title bar coloured through DWM
(still used when the look chooses Windows' own).

- **What it draws, as the prototype's `.tb`:** a 32 px row of the bars' tone at the window's top,
  the app's mark (a note on the accent, 16 px, corners 4) at 12 px, the window title muted at
  12 px centred between the mark (or the menu bar's titles) and the buttons, and three 46 px
  caption buttons: minimize, maximize (restore while maximized), close. Hover fills the look's
  `cap_hover` (the bar mixed toward the scheme's ink) and fades as the toolbar's buttons do; close
  turns `#c42b1c` with a white glyph. With the menu bar on its own row its titles move into the
  title bar (`#tbtitles`), so that row is not added; hidden until Alt, the bar's row comes under it.
- **The look chooses** (Look..., Layout, "Title bar"): "Drawn by mdplay" (the default, the owner's)
  or "Windows". The change is applied at once (`SWP_FRAMECHANGED`); the saved choice is read before
  the window is created, so its first frame is already the right one.
- **How, as Windows Terminal does:** the window stays `WS_OVERLAPPEDWINDOW`. `WM_NCCALCSIZE`
  lets Windows compute the frame, then puts the client's top back where the window's is, so the
  sides and foot (resize borders, the shadow, Aero snap) remain Windows'. Maximized, the top is
  moved down by the frame's depth so the row stays on the monitor. `WM_NCHITTEST` gives Windows'
  answer first, then a top resize band of the frame's depth on a restored window, then the app's
  answer: the row itself is `HTCAPTION` (dragging, a double click, the system menu, snapping), the
  maximize button is `HTMAXBUTTON` so Windows 11 opens its snap layouts over it, and everything
  else (minimize, close, a title, an open popup) is the client's. Minimize and close are ordinary
  mdplay buttons; maximize's press and release arrive as non-client messages and are routed to
  the same button code. Shared `snap` (which D-024 named) is not used: it subclasses a winit
  window and translates its non-client messages back for winit, and mdplay's window is its own
  Win32 procedure that answers `WM_NCHITTEST` directly, so nothing of it would be shared code.
  Its two lessons are kept: Windows' own handling of `WM_NCMOUSEMOVE` still runs over the
  maximize button (it is what opens the flyout), and a leave that Windows sends while the pointer
  only crossed between the client area and the row is read as a move there, not a leave.
- **The rest of Windows' caption:** the buttons send `SC_MINIMIZE`, `SC_MAXIMIZE`, `SC_RESTORE`
  and `SC_CLOSE`, as Windows' own do; a right click on the row is the system menu; maximized, a
  2 px strip is left on an edge with an auto-hide taskbar (as Windows Terminal does), which
  could not otherwise be shown. The smallest window counts no caption above the client. The Look
  dialog is modal and dims the title bar too: while it is open, nothing in the row is the caption.
- **One new system import:** `SHAppBarMessage` (the windows-sys feature `Win32_UI_Shell`, the same
  crate, `Cargo.lock` unchanged) adds `shell32.dll` to the DLL's imports. foobar2000 has it loaded
  already, and Wine ships it; the call asks Explorer about the taskbar only on a maximized
  window's `WM_NCCALCSIZE` (a size or frame change), never at rest.
- **Nothing runs at rest:** no timer, no extra host call; a new title repaints only when the title
  bar shows it.

Would overturn it: Wine drawing the frame badly without its caption (D-019's check), or the owner
wanting Windows' own buttons kept.

## D-034. The backdrop behind the bars: shared `frost`, the chrome marked before the popups

**2026-11-25.** Roadmap L7. Carries out D-024's "Material" line; D-024 stands.

- **What shows it, as the prototype's `.chrome` and `data-reach`:** the title bar, the menu bar's
  row, the toolbar, the seek row and the status bar; with "Bars and art pane" (the default) the
  album art pane too, a card or not; with the Cards depth the gaps between the cards and their
  rounded-off corners. The playlist and every other pane, the menus and the Look dialog stay opaque (menus
  solid, as D-024 chose). Look..., Material: Off, Mica or Acrylic (the default, the owner's),
  and how far it reaches.
- **How, shared `frost` as mdedit, mdview and Hub use it:** the frame is drawn exactly as
  without a backdrop. Once the chrome is drawn and before any popup goes over it, its pixels'
  alpha is marked (`frost::mark`; a card is given its full alpha back except pixels of the
  bars' tone within its corner radius, so a chip of that tone inside a card stays opaque; the
  bars and the art pane are marked after the cards). When the frame goes to the window, win.rs blits it as before, then
  sends each frosted area again from a copy with the key colour taken out (`frost::key_out`); the
  frame itself is never changed, so the menu's fade and every partial redraw still blend against
  flat colours. The compositor is asked through shared `platform::set_backdrop` (blur-behind with
  an empty region, so DWM honours each pixel's alpha, and `DWMWA_SYSTEMBACKDROP_TYPE`).
- **When:** shared `Frost::sync` decides. The compositor is asked while the look names a backdrop
  and the system shows one (Windows 11 22H2 and later, transparency on, no high contrast, no
  battery saver). The chrome is keyed only while the window has the keyboard, so an inactive
  window's bars are flat, as Windows' own backdrop goes; the focus at creation is read from
  `GetForegroundWindow`, since the first `WM_ACTIVATE` comes before the app exists (not the
  thread's active window: behind a foreground lock Windows draws it inactive). Windows 10, Wine
  or a refusal: the bars stay solid and nothing else changes. With Off, a sync is one comparison.
- **Cost:** no timer and nothing at rest; keying the frosted areas of a 1100x700 frame takes
  0.28 ms at paint time, in a buffer as large as the largest frosted area (about 0.6 MB at
  1100x700, about 2.5 MB with Cards, whose area is most of the window), kept while frosted and
  freed when not. `mdshared-app` (the
  `Backdrop` type) becomes a direct dependency of `ui-rs` and `mockup/` at the same pin: it was
  already in the lock as `mdshared-ui`'s, so no crate is added. The DLL gains no import of a new
  library (its new calls are in dwmapi, gdi32 and kernel32).

Blur-behind makes every pixel's alpha count: a child window drawn by GDI without alpha (Phase
4's hosted panels) would show the backdrop through; such a pane is to be kept off the frosted
areas or drawn opaque, decided with that step.

Would overturn it: the owner finding the keyed text's edges wrong over a busy desktop (the veil is
shared's), or Wine drawing the blur-behind window badly (D-019's check).

## D-035. Inline search is type-to-find in the playlist view

**2026-11-25.** Phase 3's "Inline search". The prototype has no design for it; this is the
type-to-find of Windows lists (Default UI's playlist has one; which columns it matches and its
pause were not checked), the smallest thing the name can mean.

- **What:** while the list keys go to the playlist (it was clicked or scrolled), letters typed move
  the focus to the next item whose artist/album or title column starts with them, round past the
  end. Both sides are folded a character at a time (`playlist::fold`): lower case, the Turkish İ,
  I, ı and i all `i`, a final sigma a sigma, a combining dot above dropped; leading spaces skipped.
  The item is selected alone and scrolled into view, through foobar2000's own selection as a click
  is. A new search, or the same letter typed again, steps past the focused item; more letters keep
  it while it still matches. A pause of a second starts a new search; a search keeps at most 64
  characters. Nothing found: the focus stays. Nothing is drawn for the search.
- **What it is not:** a filter or a search field. foobar2000's own search (Edit > Search, its
  Library > Search) stays foobar2000's, reached through the menu bar.
- **Whose key:** a character is the search's only when nothing else took it (a popup, the menu
  bar's keyboard, the Look dialog, Layout Editing Mode) and its key was not used by mdplay or by
  foobar2000's keyboard shortcuts (`KEY_TAKEN` in win.rs, set at `WM_KEYDOWN`): a letter bound to
  a shortcut runs the shortcut only. A space does not start a search. The menu bar's keyboard
  mode now keeps OEM and numpad keys too (a Turkish ö or ı), as the right-click menu does, so
  their characters stay the bar's and do not fall through to the search.
- **Cost:** no timer (the pause is the time between two keys). Rows on screen match from their
  cells; the others are formatted by foobar2000 as they are reached, the two columns only, and
  not kept. In the testbed, 20 000 items: a match near the focus 0.1 ms; nothing found (all of
  them formatted) 17.7 to 23.8 ms, on that key only: a needle that found nothing is kept for
  the search, and its extensions and repeats (a key held down) answer at once without looking.

Would overturn it: the owner wanting a visible search field or a filter, or a match on other
columns.

## D-036. Drag and drop in the playlist: rows moved within it, files dropped from Explorer

**2026-11-25.** Phase 3's "Drag and drop (files, reorder, between lists)". The prototype draws no
drag; this is what Default UI's list does, drawn with the look's accent.

- **Reorder:** a press on an item and a move of 4 px (the system's drag rectangle at 96 dpi; a
  constant, not the user's `SM_CXDRAG`) drags the selection; a press on an item already selected
  waits for the release to select it alone, so a selection made otherwise (foobar2000's Select
  all, a right press) can be dragged whole. A 2 px accent line with rounded ends, under the
  selection band, shows where it would land: before an item in its upper half, after it in its
  lower; on an album's header, before its first item; on the blank rows after an album, after its
  last; below the rows, at the end. Outside the view there is no line and a release drops
  nothing, as in Default UI's list; the band above and below it, over its columns and inside the
  window, still scrolls it. The release asks the shim to move the selection there, in
  its order, as one undo step (`mdp_host_pl_move_selection`, the order from `move_order` in
  `pure.h`); the selection and focus stay with the items. A locked playlist is left alone, with
  no empty undo step.
- **What ends it:** Escape, a lost capture, Layout Editing Mode, and a change under it: the
  playlist's items (an add from Explorer finishing, a playlist switch) or its selection, after
  which the release would move other items. A change of tags alone, or of the focus alone (the
  cursor following playback; `MDP_EV_SELECTION` now carries 1 for it), does not. While it moves,
  the keyboard is the drag's, as in Default UI's drag loop: other keys (media keys included),
  Alt, the menu bar's letters, the context-menu key and type-to-find do nothing. The wheel still scrolls, and the line follows the rows that come
  under the pointer.
- **Scrolling while dragging:** within a row of the view's top or bottom edge the view scrolls,
  6 rows a second at the band's inner side up to 40 well past the edge, stepped by the window's
  one-shot frame timer (`ANIM_ID`, L4) only while a drag is held there, with something left to
  scroll (to within 0.01 px), over the view's columns and with no menu open; a late frame scrolls as far as 0.1 s
  would. No new timer.
- **Files from Explorer:** `DragAcceptFiles` and `WM_DROPFILES` (shell32, no OLE): the files and
  folders go to foobar2000's `process_locations_async`, so its sorting, masks, playlist files and
  progress dialog apply; when it is done they are inserted where they were dropped (the end
  anywhere off the playlist), selected, the first focused, as one undo step, into the playlist
  that was active at the drop if it still exists and takes adds (found by its GUID; the x64
  component loads only in foobar2000 2.0 and later, where every playlist has one). A name that is
  not valid UTF-16 is left out. A drop while the Look dialog is open or the layout is being
  edited adds nothing. No marker while files are dragged over: `WM_DROPFILES` reports nothing
  until the drop, and an OLE drop target was not worth its weight here (and Wine's OLE drag is
  weaker).
- **Not in it:** dragging rows out of mdplay (to Explorer or another program), and dragging
  between playlists, which waits for the playlist tabs.
- **Cost:** nothing at rest; the drag's state is one small struct. The shim's move reads the
  selection and builds one order of the playlist's length, on the release only. The DLL imports
  four more functions from shell32, which it already loads (`SHAppBarMessage`): `DragAcceptFiles`,
  `DragQueryFileW`, `DragQueryPoint`, `DragFinish`. A test-only use of `GlobalAlloc` turns on
  windows-sys's `Win32_System_Memory` in `ui-rs`, already on through mdshared-ui: nothing new in
  `Cargo.lock`.

Would overturn it: the owner wanting a marker while files are dragged over, or rows dragged out.

## D-037. Playlist tabs over the view, and the playlist manager element

**2026-11-25.** Phase 3's "Playlist tabs and playlist manager", and the "between lists" part of
D-036's drag. The prototype draws one playlist and no tabs; the tabs take the look's tab style
(the layout's tab stacks, D-022), the manager the playlist view's rows.

- **What is shown:** foobar2000's playlists, read whole (name, item count, locks; the active and
  the playing one) after `MDP_EV_PLAYLISTS` (a new `playlist_callback`: activate, created,
  reorder, removed, renamed, locked, items added and removed; and once when the component's
  callbacks are registered) or a track starting or stopping, at once on the event; the
  playlists' own event reads them alone, not the rest of the state. Nothing polls. The strip over the playlist view shows only with two
  playlists or more: with one there is nothing to choose and the view looks as the prototype
  draws it; a first new playlist comes from foobar2000's File menu, Ctrl+N or the manager.
  Tabs share the strip evenly between 72 and 160 px; past that the strip scrolls with the wheel
  (one tab a notch; the wheel over the strip never scrolls the rows) and to the active tab when
  it changes. The playing playlist has a triangle. The manager is a layout element of its own,
  `playlists` (in the catalog, "Playlists"): one row per playlist with its count, the active one
  selected.
- **What it does:** a press activates (the tab or the row). A double click renames in place, in
  the shared `TextField` (all selected; Enter, a press elsewhere, the wheel, Alt or focus loss
  commits a trimmed, non-empty, changed name, as does another playlist made active from
  elsewhere; Escape cancels). The field holds the keyboard:
  foobar2000's shortcuts wait, except F10 and Alt chords, which keep the name and then do what
  they do anywhere (the menu bar, a shortcut). A tab or row cut by the edge is scrolled in
  first, and the field never leaves the strip or the manager. A double click on the empty strip or below
  the manager's rows creates a playlist at the end. The middle button pressed and released on
  one playlist removes it (foobar2000's `remove_playlist_user`, so the active one moves as its
  own Default UI does). A drag of 4 px (D-036's constant) moves it, with an accent line where it
  would land, only inside the strip or the manager; Escape, a lost capture and Layout Editing
  Mode end it, and while it moves the keyboard, letters, Alt, the right and the middle button
  do nothing. A right or middle press waits for its release through the pointer's jitter, and
  is forgotten when the pointer leaves the window or the window loses the focus (its release
  would not be seen).
  The right button opens mdplay's menu (the `ctxmenu` cascade): New playlist (after the one
  pressed, or at the end), Rename, Remove, each greyed as the locks say; the only playlist is
  never removed.
- **Between playlists:** rows dragged from the view (D-036) onto another playlist's tab or row
  light it and are copied to its end on the release (`mdp_host_pls_send`: one undo step on the
  target, the copies selected, the first focused); the active playlist and one locked against
  adds are no target. A copy, as Default UI's tabs do without Ctrl; hovering does not switch
  playlists, which would change the rows under the drag, and the view does not scroll at its
  edge while the pointer is over the strip or the manager.
- **What ends what:** a change of the playlists' names or order closes the tabs' menu, ends a
  press (left, right or middle), a move and a rename, since their index now names another
  playlist; a count changing does not.
- **Cost:** nothing at rest. One read (a name and two numbers per playlist) per change of the
  list (an item added to any playlist is one; during a library scan, many; not measured), on
  the main thread at once; the shim calls are `playlist_manager`'s own. A
  rename's field exists only while editing. The DLL grows by 36 KB (3876 to 3912 KB), most of it
  the shared `TextField` now linked in. No new dependency.

Would overturn it: the owner wanting tabs with one playlist, tabs elsewhere (a separate element
or under the view), hover-to-switch while dragging rows, or a move (Shift) between playlists.

## D-038. The command palette over foobar2000's main menu

**2026-11-25.** Phase 2's "command palette over the same" (the menu bar is D-028). The palette is
the shared `mdshared_ui::palette::Palette` that mdedit uses (the card, the query box, the
ranking with the matched letters lit, the selection, the scroll, the footer), drawn with the
menus' palette; mdplay gives it the entries and runs what is chosen. No mockup draws it.

- **What it lists:** every command of foobar2000's main menu, all top-level menus at once, as
  the menu bar would show them without Shift (the reduced view; Ctrl+Shift+P holds Shift, which
  must not ask for the full one). Each is named by its path, "Playback › Order › Shuffle
  (tracks)", with its shortcut (the text after a tab in foobar2000's name) at the right; one
  foobar2000 has disabled is greyed and cannot be chosen; a checked one (an option on, the
  playback order in use) shows a ✓ before its shortcut; separators and empty names are left
  out; a popup is only a step of the path, and one with no name is no step. Other components' commands are there as they are in
  the menu bar.
- **How it is built:** `mdp_host_mm_build_all(view, &gen)` builds each top-level menu through its
  own `mainmenu_manager_v2` (an instance holds one menu), writes its title as a popup row at
  depth 0 and its rows under it, and keeps the managers and items in the one kept slot under one
  generation, as `mdp_host_mm_build` keeps one menu. A chosen command runs through
  `mdp_host_ctx_run` as a menu bar's does (the managers live while it runs); closing releases
  them. Built when it opens, never at start, so a component's commands are as current as the
  menu bar's.
- **How it opens:** the ☰ menu's "Command palette...", or Ctrl+Shift+P when foobar2000's own
  keyboard shortcuts left that key alone (they are asked first, as for every key; a user who
  binds Ctrl+Shift+P in Preferences gets their command). A menu open when it is pressed closes
  on that key, as on any key it has no use for, and the palette opens. Not while the layout is
  edited, the Look dialog is open, or a row or a tab is being dragged. While a playlist's name is
  being edited the key is the field's and does nothing; the ☰ item commits the name and opens it.
- **While it is open** it has the input, as the Look dialog does: keys go to its query (no
  playlist key, type-to-find, menu bar or foobar2000 shortcut), Alt chords it has no use for
  (Alt+F4) go to the system, never to foobar2000's shortcuts, the wheel scrolls its list, a press
  of any button outside its card closes it and does nothing else (the rest of that click, a
  double click included, is eaten, as is the rest of the click that ran a command), files dropped
  from Explorer are not added, and Escape, Ctrl+Shift+P again or focus loss close it. Enter or a
  click runs the selected command and closes it. The card sits under the title bar. It is the
  shared widget's card (corners, shadow, 34 px rows) whatever Look... says, as the Look dialog is;
  menus follow Look....
- **Cost:** nothing at rest and nothing at start (a `None` field). Opening it builds every menu
  once: 75 rows in 0.78 to 4.41 ms in the testbed's foobar2000 2.26. A frame with it open is
  3.5 ms at 1100x700 and 7.8 to 10.2 ms at 1650x1050 (150%), over the 8 ms budget: the shared
  widget blends its card's shadow under the whole card. Drawing it through
  `shadow_under_frame` (as the dialog card does) gives the same bytes at 1.8 and 3.9 ms: one
  line in the shared `palette.rs`'s `draw`, tried and measured but committed to no shared branch;
  whether it goes onto `wk/menulook` is the owner's call. The DLL grows by 70 KB (3912 to
  3982 KB). No new dependency.

Would overturn it: the owner wanting the full menus (Shift) listed too, the playlist's own
commands (the right-click menu) in the list, recently run commands first, or another key.

## D-039. foobar2000's own UI elements are hosted in the layout as child windows

**2026-11-25.** Phase 4's first slice (`docs/PLAN.md`): any Default UI element (a `ui_element`
service that is not a container and is user-addable) can take a layout slot, its window a child of
mdplay's. Replaces nothing.

- **The slot** is named `dui.<guid>`: the element's GUID as lowercase 8-4-4-4-12 text, so the
  layout's text format and its id rules are unchanged and a saved layout reads back. One element
  is in a layout once, as every element is. Its tab and chip carry the name foobar2000 gives it.
  One foobar2000 no longer has says "This element is not installed"; one whose own code failed
  "<name> could not be shown". Neither is tried again until its slot leaves the layout and comes
  back.
- **The layout menu** lists them after mdplay's own free elements, a submenu per group as Default
  UI groups them (Playback Visualization, Utility, ...). The catalog is read from the shim once:
  the first time Layout Editing Mode opens, the layout menu opens, or a hosted slot is in the
  layout. A layout without one never reads it.
- **The shim** (`component/src/dui.cpp`) keeps every instance, the host callback it talks to and
  its configuration. mdplay names each instance by a handle and says where it goes
  (`mdp_host_dui_create`, `_place`, `_destroy`). The configurations are kept one per element GUID
  in a `cfg_blob` (`pure.h`'s `dui_cfgs_*`, bounded at 256 elements of 4 MiB). An element's
  configuration is saved when its slot leaves the layout and when the window closes. A saved
  configuration the element no longer reads is dropped for its default.
- **After each frame** (`App::dui_sync`, called by `WM_PAINT` after `EndPaint`; the app is
  borrowed while it calls the shim, so a message an element sends to mdplay's window from inside
  one of those calls is passed over as any re-entrant one is, and a paint pumped then is asked for
  again):
  - slots gone from the layout are destroyed and new ones made;
  - each live element is put inside its pane's hairline (inside its rounded corners with Cards);
  - a stack's other tabs are kept, hidden;
  - the host is called only for what changed.
- **mdplay's own popups** (menus, the palette, a menu fading out) are drawn in its bitmap, which a
  child window would cover. So each element overlapping one has the popup's rectangle cut out of
  it (`SetWindowRgn`), and its child windows are drawn again when the cut changes. A press in an
  element (`WM_PARENTNOTIFY`) closes mdplay's popups, as a press outside them does.
- **Hidden:** in Layout Editing Mode (its pane names it) and while the Look dialog is open.
- **The theme** is answered through the element callback:
  - colours: text, background (the page), highlight (the accent) and selection;
  - dark mode, from mdplay's scheme;
  - one font: Segoe UI, or Consolas for the console font, at 13 px times the scale.

  A change is passed on as foobar2000's colours, font and edit mode notifications. An element that
  asks for activation brings its tab to the front, posted to the main loop (refused in Layout
  Editing Mode).
- **The keyboard and the pointer:** a press on mdplay's own client area takes the focus back from
  an element that has it, and an element hidden or destroyed with the focus gives it to mdplay's
  window. Over an element its own cursor shows (mdplay answers `WM_SETCURSOR` only for itself).
- **Cost:** nothing for a layout without a hosted slot (no call, no catalog, no solve). With one: the
  element's own window and work, the catalog once, and one call per change of place.

Known: an element reads mdplay's colours as it chooses. foobar2000's Console lightens the
background it is given for its log box (a grey box on mdplay's dark page). An element with focus
takes the keys, mdplay's own (Ctrl+Shift+P) among them, until a press on mdplay. An element named
as one of mdplay's own placeholders (Console, Properties, Spectrum) shows under the same name;
the layout menu lists both. Elements that draw with Direct2D stay as
they are under Wine (`docs/PLAN.md`).

Would overturn it: an element that cannot live with its region cut or its window hidden (then
mdplay's popups would become windows of their own), Wine failing to host child windows, or the
owner wanting the stock Console and Properties in place of mdplay's placeholders of those names.

## D-040. mdplay's own spectrum and peak meter, drawn with the Painter

**2026-11-25.** Phase 4's second slice (`docs/PLAN.md`): the `spectrum` slot, until now a
placeholder named Spectrum, draws the prototype's Spectrum pane (`mockup/html/app.js`, `drawSpec`)
with the Painter, so it shows under Wine where foobar2000's Direct2D visualisations do not.
Replaces nothing.

- **One pane, both:** the bars and, in a column at its right, the left and right peak meters, as
  the prototype has them. There is no separate peak meter element.
- **The data** is foobar2000's visualisation stream (`visualisation_manager::create_stream`, the
  new FFT), read through `mdp_host_vis_read`: a 2048-point spectrum at the playing moment, 1024
  bins, each the loudest channel's magnitude; and each channel's peak over the last 1/30 s of
  samples. Nothing is copied or kept on the C++ side beyond the stream itself.
- **The bars:** 48, log-spaced from 30 Hz to 16 kHz, each the loudest bin of its range (at least
  the one bin it starts in, so the low bars, narrower than a bin, share theirs); a bin at -72 dB or
  less is no bar, -12 dB or more a full one. **The meters:** -48 dB empty, 0 dB full.
- **The motion is the prototype's:** a bar rises 60% of the way each frame and falls 1.6 of the
  pane's height a second; a cap holds half a second, then falls 0.7 a second; a meter jumps up,
  falls 1.2 a second, its cap 0.4. 30 frames a second on the shared frame timer, a step never
  longer than a twentieth of a second (the prototype's bound).
- **The pane is the page**, as the prototype's `.pane`, so it joins its active tab; bars and meters
  have their top corners rounded and stand square on the baseline. The frequencies under the bars
  are written where they fall on the log scale (100 Hz at 19%, 1 kHz at 56%, 10 kHz at 93%), not
  at the prototype's fixed quarters, which do not match its own scale.
- **When it runs:** only while its pane shows (a split's slot or the active tab), never in Layout
  Editing Mode. Playing, it reads each frame; paused or stopped it reads nothing and falls to rest,
  and once nothing moves the frames stop and the stream is let go (`mdp_host_vis_close`), as when
  the pane is hidden. A minimized window is not painted, so its frames stop at once; the stream is
  held until it shows again.
- **A frame of the spectrum alone** (nothing else moving, no popup, no drag, not editing) paints
  only its pane into the bitmap, with what a whole paint lays over it (the card's corners and
  border, the bars' cast shadow, the backdrop's marks), and sends only that rectangle to the
  window, keying only the frosted part inside it; the picture is the same as a whole paint's. Otherwise the window is painted whole as before.

Known: the stream's resolution makes the lowest bars pairs of equal height (a bin is 21.5 Hz at
44.1 kHz). foobar2000's own Spectrum keeps its name too, so the layout menu can list two.

Would overturn it: the owner wanting a finer bass (a larger FFT, a few more microseconds a frame),
a separate peak meter element, different ranges, or the cost while playing growing past the budget.
Replaced by D-141, D-144 and D-145 (its data, its read and its bands and column; its motion and look stand).


## D-041. No WebView element of mdplay's own; foobar2000's WebView2 panel is hosted instead

**2026-11-25.** Replaces the plan's Phase 5 (`docs/PLAN.md`), which would have built mdplay's
own WebView2 element with a sample-exact visualiser feed. The owner dropped it: the panels they
use run in foo_webview2, which mdplay hosts as any Default UI element (D-039), and a check that
it loads there is enough.

- **Checked** in the testbed with foo_webview2 0.3.29 (x64, from foobar2000.org) and the owner's
  `visualizer_pro.html`: offered under Utility in the layout menu, placed in a pane, the page
  loaded and read foobar2000 through its API (the track's name), kept across restarts, cut
  around the open palette.
- **No new dependency**: mdplay links nothing of WebView2.

Known: with foo_webview2 in the layout, the off-screen testbed window is minimized between 0.1
and 7 s after start. foobar2000 does not ask mdplay to hide (the shim logs every `hide` and
`activate`); the window's position and the page loaded are not the cause; without the component
it stays as it was, and a start without the hidden window style is minimized all the same.
Whether a window on screen does the same is not known.

Wine: whether foo_webview2's WebView2 runs under Wine is not checked here; it waits for the
one Wine check before the first release (Phase 8, D-019), and mdplay has no fallback for it.

Would overturn it: the owner wanting the visualiser fed by mdplay after all, or foo_webview2
failing to run under mdplay.

## D-042. The look file: the look's own text in a file, with colours over the scheme

**2026-11-25.** Phase 7's first item (`docs/PLAN.md`). Builds on D-024 and D-025; both stand.

- **The file is the saved look's text** (`mdplay-look 1`, then `key value` lines), written by
  Look... > Look file > Save... and read by Open..., under any name (`.mdlook` offered). One
  format for the setting and the file, so nothing is converted and a file is the setting a
  person can read and edit.
- **Colours**: `colour.<name> #rrggbb` sets one of the shared palette's colours (`page`, `bar`,
  `text`, ... 23 of them, `look::COLOURS`) over the scheme's, title bar included; the accent keeps
  its own key, and the file's colours are put over what the accent rewrites as well (`on`,
  `on_accent`, `selection`), the accent itself derived from the file's page and panes. Each line's
  indent and Windows line end are taken off, so a file edited by hand reads as written. The dialog has no
  colour rows. Choosing another scheme there drops the file's
  colours, made for the scheme they came with; the same scheme keeps them.
- **Metrics** are the look's numbers already in the text: corners, shadow, menu row.
- **Fonts are not in it.** The face is shared `gfx`'s one family list, a constant; a `font` key
  needs shared to take a family from its caller, opted in (rule 5). That is the owner's call, as
  for the palette's shadow.
- **Opening replaces the whole look**: what the file leaves out is the default, not what was
  there, so a file shows the same everywhere. It is saved at once and has no undo; the review
  asked that the owner confirm this knowingly (the other way: lay the file over the look). A file that is not one (no `mdplay-look` header,
  over 4 KiB, not UTF-8) changes nothing and says so in foobar2000's console; a byte-order mark
  is dropped.
- **The dialogs are foobar2000's** (`uGetOpenFileName` of the SDK's `shared.dll`, already
  linked; `mdp_host_look_file_dialog`), shown from `run_actions` with no borrow of the app, as
  they run a message loop. The file is read and written by Rust's `std::fs`. No new dependency.

Not verified: the two dialogs in foobar2000 (modal windows on the owner's screen would break
rule 7). Unit-tested: the dialog's wrapper over a fake that cuts a long path as the shim does,
`Look::read_file` on temporary files, `from_file`, `open_look_file`. `win::look_file` itself (the
capture, the write, the console lines) is not.

Would overturn it: the owner wanting fonts in the file (then a shared opt-in first), or colour
rows in the dialog.

## D-043. At least 60 frames a second, a frame clock, and a seek bar that runs between reads

**2026-11-25.** The owner asked for 60 frames a second at least and a seek bar that moves smoothly
instead of ticking. Replaces D-040's "30 frames a second on the shared frame timer" and its 5 ms
early step, and the 200 ms tick as what moves the seek bar (D-011's timer stays, as the reading of
foobar2000's state). D-011's "no CPU at idle" and D-031's one-shot frames stand.

- **A frame clock** (`frameclock.rs`). `SetTimer` wakes on the system's 15.6 ms tick, so the
  16 ms frame asked for came after 31 ms: about 32 frames a second whatever was asked. A thread of
  mdplay's own sleeps to the frame's time with `thread::sleep` (a high-resolution wait on Windows)
  and posts `WM_FRAME`; the window's thread does all the work. It is one-shot: the window gives it
  the next frame's time after each paint, and it wakes for that alone, not on each period of a
  fast display (at 144 Hz the periodic first version woke 144 times a second to find 90 frames).
  One frame is posted at a time; one never taken for 250 ms counts as lost (a message loop
  dropped it) and posted again, without waiting for another paint to ask (a timed wait on the
  condition variable, not a sleep, so a frame asked for meanwhile is not held up). A frame that
  comes while the app is busy (a hosted element pumping messages inside a call) is not dropped:
  the window is painted once the app is free, which asks again. With nothing due the thread waits on a condition variable. Only a frame
  due within 25 ms is the clock's; a later one (a long track's next half pixel) is the one-shot
  `ANIM_ID` timer's, as the clock's sleep cannot be cut short. Without a clock thread the timer
  takes every frame.
- **The display's rate**, from `DwmGetCompositionTimingInfo`, read at start and on
  `WM_DISPLAYCHANGE`, held to 60 to 240 Hz (60 where it cannot be read, as on Wine). The animator
  asks for its frames at that period. A frame may come up to half a period early and still be the
  one due (`Moving::slack`), the same rule in the window, the seek bar and the spectrum, so a frame
  the window runs is never one that each part passes over.
- **The seek bar runs between reads** (`ui/seek.rs`). foobar2000 is still read on the 200 ms tick;
  between reads the bar and the time show the last read run on by the clock. A read within
  0.35 s of the running position keeps it, so at normal speed the bar never steps back; a farther
  one (a seek, a new track) starts it again. A stalled stream or a tempo other than 1x (a
  playback-speed DSP) does pull the bar back or forward by up to 0.35 s at a time: the run
  assumes a second of track a second. A frame is asked for only when the fill reaches its next
  half device pixel (its end is anti-aliased) or the time's second turns over, and never sooner
  than a display period on, so a four-minute track over 1000 px is about 8 frames a second and a
  10 s one the display's rate. A step taken early is drawn for the time it was due, so the next
  is a whole step on. With no seek row shown (a toolbar too narrow for it) there are no steps.
  With something open that makes each step a paint of the whole window (a popup, the Look dialog,
  Layout Editing Mode, a drag, a divider under the pointer, a rename), the steps come 50 ms apart at least (`WHOLE_STEP`).
- **A step paints its row alone**: the bars' tone, the times and the bar in a band 9 px either
  side of the row's middle (clear of the cards' shadows and the bars' hairline), then the
  backdrop's marks, as `paint_vis` does for the spectrum; the picture is the same as a whole
  paint's (tested over the depths, schemes, frost and scale). Anything else changed, moving or
  open makes the frame the whole window's.
- **The spectrum** steps every 16 ms, its rise by time (`1 - 0.4^(dt·60)`), so it moves as far in
  a second at any frame rate. A frame that leaves every bar where it was drawn (silence, a held
  sound) reads the stream and paints nothing, and asks for the next itself.
- **The blit sends the paint's rows only**, not the whole frame clipped: a step of the bar or the
  spectrum converts and sends its band.

Measured (testbed, 1100x700 logical px at the system scale, a 60 s silent track, the Spectrum
shown, a 144 Hz display, 20 s per state, foo_webview2 set aside): stopped 0–31 ms, paused
0–16 ms, stopped minimized 0 ms, playing 281–406 ms (1.4–2.0%), playing minimized 47–63 ms.
The look file's build gave 126 ms playing (0.63%). Of the rest, measured inside the window: the spectrum's read about 0.09 ms a
frame at 62 frames a second, a step of the bar 0.035 ms to paint, the status line's whole paint
once a second (it shows the time) about 2 ms. A step costs 20–30 µs in the unit tests. Not
measured: real audio, where the spectrum paints every frame (its pane alone, about 0.25 ms).
These figures are from before the second and third reviews' fixes, not measured again: those
add one wake of the clock thread 250 ms after its last frame (none after that) and make fewer
whole paints while something is open, so they cannot raise them.

Known: the clock's sleep cannot be cut short, so a frame asked for while it sleeps toward a
later one comes when that sleep ends (25 ms at most); the rate is the primary display's, so a
window on a slower second display runs at the primary's; frames are not locked to the vertical
blank, so at exactly 60 Hz they may beat against it; a playback-speed DSP makes the bar jump by
up to 0.35 s every so often (a rate taken from successive reads would fix it). The Opus review's
first pass found the short track's steps above the display's rate, a lost frame stopping the
clock and a busy app dropping a frame; its second, two of those fixes without a test, a lost
frame waiting for the next paint, and whole-window steps at the display's rate while something
is open. All are fixed, each with a test that fails with it reverted.

Would overturn it: the owner finding 60 frames a second not worth its CPU while playing (then a
frame rate in Look... or the spectrum at 30), or a display where the clock's frames fall out of
step with its refresh visibly (then a wait on DWM's vertical blank).
Replaced in part by D-148 (the visualizer's 16 ms step; the rate of the window's own monitor; frames aimed at the blank).


## D-044. The backdrop through the whole window, the panes and the playlist letting through less

**2026-11-25.** The owner asked for the whole window in Acrylic, "just less so than other parts",
the playlist free to stand out; it was tried first as a build of its own, which the owner
approved, asking for the playlist's amount to be adjustable apart, down to solid. Extends D-034,
whose reach was the bars, or the bars and the art pane; its opaque menus and dialog stand.

- **A third reach, Whole window** (`Reach::Window`, saved `reach window`): the bars and the art
  pane as with Side, keyed as they are, and every other pane marked too.
- **The panes let through less.** They are keyed against the page colour (the bars key their
  own), with a veil that lets through a percent of what the bars do: Look... > Through the panes,
  0 to 100 in steps of 5, 35 by default (`pane-frost`).
- **The playlist has its own amount**: Through the playlist (`playlist-frost`), 35 by default as
  the other panes; at 0 it is the page colour, solid, at 100 as clear as the bars. Its pane is
  the one showing the playlist, a slot or the tab stack it is the showing tab of; in a hidden tab
  its stack is a pane like the others.
- With Cards each card stays marked and is keyed as its pane, but for the bars' tone the
  rounding leaves in its corners, which is the bars' as the gaps are. The art pane's leaf (its
  slot, or the tab stack it shows in, tabs and all) is the bars'. The 1 px dividers between panes
  stay opaque, as drawn lines. In Layout Editing Mode the panes are opaque (its banner and chips
  are drawn over them).
- **Each pixel is keyed once, with its layer's key, and sent once.** The window sends the bars'
  areas and the panes outside them (with Cards the cards lie in the bars' area of the cards, and
  are keyed inside it); an area inside another goes with it. Sent twice, a frame DWM composed
  between the two showed the first (D-034's flicker). A step of the seek bar or the spectrum
  keys only its band.

Measured, keying a whole frame as the window does (each area copied out and keyed; release, LTO,
best of 30) and its paint (best of 10): Side 0.24 + 1.02 ms; the whole window 1.43 + 1.09 ms,
with Cards 1.55 + 1.67; at 150% (1650x1050) 3.21 + 2.37 ms, with Cards 3.49 + 3.99, so 7.5 ms,
under the 8 ms budget but close to it (Side with Cards at 150%: 2.93 + 3.89). The buffer kept for keying grows to the largest area, about 2.5 MB at 1100x700. CPU and
memory in the testbed: the testbed's window is never focused (rule 7), so the backdrop there is
flat and costs what Side does; a step keys its band alone, so the playing figures of D-043 hold.
Not seen by me: the backdrop by eye over a real desktop; the owner looked at the test build.

Would overturn it: the whole window found hard to read over a busy desktop (then a heavier
default), or the keying at 150% and above found to drop frames (then the panes keyed at half
resolution, or the reach held to Side above 125%).

## D-045. The toolbar's items, by right click; the order field drawn from the bar

**2026-11-25.** The owner asked for "item options" on the toolbar, "replace, remove etc.", and
said the order dropdown was "out of place in many colors and variations, especially with
transparencies active". Replaces D-029's fixed order of the toolbar (its choices of transport and
seek bar stand) and, for the order field only, D-027's prototype `--field` and `--fieldline`.

- **The toolbar is a list the look holds** (`Look::toolbar`, saved `toolbar stop play pause previous
  next random order volume`, the default and the old order; `none` for an empty one). Each item at
  most once; names it does not know are passed over, and a value with none it knows gives the
  default. The layout places the list's items in its order: buttons 2 px apart, 16 between a button
  and a field, 18 between two fields; ≡ stays at the right edge, outside the list.
- **A right click on an item** opens an in-window menu (the `ctxmenu` cascade): Replace with ▸
  (the items the toolbar does not hold), Remove <item>, Move left, Move right, Add after it ▸, Reset
  toolbar. On the toolbar's empty part: Add ▸ (at the end) and Reset toolbar. ≡, the seek block
  in the toolbar (its times, its bar and the gaps between them) and the menu bar's titles keep
  their own uses. Each change is saved and applied at once, as the Look dialog's.
- **Beside one Play/Pause, Pause stays in the list, hidden, after Play**, for when Play and Pause
  are apart again. It is not offered, Play is named "Play/Pause", and the menu judges by what shows.
  An item and the hidden items right after it are one unit: a move swaps the unit with its visible
  neighbour's, Add after it goes after the unit, and Replace and Remove act on the whole unit
  (Play/Pause replaced or removed takes its Pause with it; a look file that puts Pause after
  another item makes that item carry it). Move left and right are disabled at the visible ends,
  and Reset when what shows is the default. A menu cannot go stale: the transport changes only in
  the Look dialog, which closes it first.
- **With the seek bar in the toolbar** its block follows the first run of buttons (none: it comes
  first), and what follows it is dropped as D-029 says when it does not fit. With the seek bar on
  its own row, what does not fit is dropped from the right, whatever it is: D-029's order (the
  volume's text, then the volume, then the order field) holds for the default list.
- **The order field's fill is the bar halfway to the page, its line the bar a sixth of the way to
  the text** (`look::field_fill`, `field_line`), in every theme, accent and look file; a look
  file's `colour.field` is used as set. The prototype's fixed `#ffffff` or `#101010` field stood
  out on Warm and Cool and, keyed as an opaque white block, did not frost under the backdrop.
  Drawn from the bar it is part glass: on a light scheme the key is the lightest chrome colour,
  so the field keys as a light veil (alpha about 200 under Acrylic against the bar's 150, 128
  under Mica against 0), far less than the old white field's solid 255.
- **A look file carries the toolbar**, as it carries the transport and the seek bar (D-042): one
  with no `toolbar` line opens with the default toolbar.

Measured: `geom()` (run on every pointer move) 34 ns with the seek bar on its row, 51 ns in the
toolbar (fast build, 100 000 calls; the lists are fixed arrays, nothing allocated). Paint of the new
states (fast build): `toolbar-menu` 1.67 ms, `-menu-empty` 1.30, `toolbar-custom` 1.15,
`backdrop-order-light` 1.59, `toolbar-menu-default` 1.35, `toolbar-empty` 1.06. Nothing runs at
start but the look's parse of one more line, so startup, memory and idle CPU cannot move.

Would overturn it: the owner wanting items dragged along the toolbar (a later step, as the
layout's chips are), ≡ movable too, the prototype's white field back on Light, or a look file
without a toolbar to keep the current one.

## D-046. Phase 7's measure: startup, memory and large playlists against Default UI

**2026-11-25.** Phase 7 asked for the startup cost, the memory and large playlists to be measured
against foobar2000 on Default UI, and fixed where over budget. Memory and CPU are under budget;
the start at 100 000 items was over, by the first text's font lookup, which now runs on a worker
(below).

- **`scripts/vs-dui.ps1`** compares a testbed with mdplay against a copy of it without mdplay
  (Default UI, the same profile and playlist): the time until the main window shows (polled about
  every 16 ms), the shim's `ui_init` and `groups` lines, CPU time and private bytes stopped,
  playing and paused. Every foobar2000 it starts, and its `/add`, `/play`, `/pause`, `/stop` and
  `/exit`, runs on a desktop of its own that is never shown (`CreateDesktop`,
  `STARTUPINFO.lpDesktop`), so no window reaches the screen and nothing takes focus (rule 7). It
  takes only a testbed inside the repository, deletes only its own copy (it carries a `.vs-dui-copy`
  marker, written when the copy is made), and closes everything it started whatever fails. The playlist is made fresh: the
  testbed's own `playlists-v2.0` is removed, an m3u of `-Items` entries added, and the instance
  closed once mdplay's log has grouped all of them. `-Runs` alternates the two sides.
- **`scripts/test-wavs.ps1 -Seconds`** (1 to 3600): four-minute tracks for the playing figures.
  With the 2 s tracks of before, the seek bar crosses its width every 2 s (D-043's half-pixel steps
  come at the display's rate) and a track starts every 2 s, which made playing cost 578–672 ms over
  20 s against Default UI's 31–141 at 20 000 items: a test artefact, not a playlist cost.

Measured (`testbed-p7`, a fresh testbed, 24 silent tracks of 240 s in six albums, the default
layout, a hidden desktop, 20 s samples, two alternating runs of two starts at 40 000 items and of
three at 100 000; the machine was running two VMs, a fuzzer and other builds):

| Items | window up, mdplay / DUI | `ui_init` | groups (worker) | private stopped, mdplay / DUI | playing | CPU playing over 20 s |
|---|---|---|---|---|---|---|
| 40 000 | 33–71 / 74–182 ms | 16.5–20.7 ms | 35–43 ms | 16.3 / 11.0–11.3 MiB | 22.8 / 15.0–15.8 | 16–63 / 63–125 ms |
| 100 000 | 28–132 / 77–147 ms | 23.8–42.7 ms | 41–58 ms | 16.9–17.1 / 11.6 MiB | 23.4–23.7 / 15.6–15.7 | 31–109 / 78–188 ms |

- **Startup.** The budget runs from `mdp_ui_init`'s entry to the first frame. A probe build
  (timers since removed) at 100 000 items: `ui_init` 25–29 ms; between `init`'s return and the
  first `WM_PAINT` 32–46 ms not attributed (untimed; it may hold foobar2000's own work and
  messages mdplay handles before its first paint); the first paint 21–30 ms; entry to first blit 78–104 ms.
  Inside `ui_init`: the window 4.5–5.5 ms; the first `pl_count` 11.2 ms, every later call
  0.02 ms, probably foobar2000 loading the playlist on its first access (not confirmed, and not
  timed on Default UI's side); the handle snapshot for the worker 1.0–1.1 ms, which grows with
  the items; the rows on screen formatted 1.9–3.1 ms; 3–10 ms of `App::new` not attributed. The
  first paint is nearly all the first text: in a test process the first `measure` costs 18–21 ms
  and every later one 0.01–0.02 ms. mdplay's main-thread part (`ui_init` plus the first paint)
  is so 46–58 ms at 100 000 items, over the 50 ms; with a few items it is about 8 ms plus the
  same first text. The start is judged on that main-thread part, which is what mdplay adds, and
  on PLAN's second measure, the time until the window shows against Default UI's; the span to
  the first blit holds the unattributed gap too.
- **The fix: the first font lookup on a worker** (`warm.rs`). Nearly all of the first text's
  cost is DirectWrite building its system font collection, which the process shares (fontique's
  own context stays per thread), so a short-lived thread started first thing in window creation
  measures a few samples with a throwaway `Gfx` (the faces mdplay draws, and ☰ for the symbol
  fallback) and ends, keeping nothing; `win::destroy` joins it. Whether Wine shares the
  collection the same way is for Phase 8. In a test process the main thread's first measure
  after it is 2.7–3.6 ms (18–19 without), `Gfx::new` 0.3 ms (about 2); the worker takes about
  24 ms. In the probe build at 100 000 items the first paint is 5.8–9.1 ms (21–30 before), the
  gap before it 31–50 ms, entry to first blit 64–94 ms, and the main-thread part `ui_init`
  26–35 plus the first paint, 32–44 ms: under the 50 ms. At most one warm-up a process; a thread
  that cannot be made, or one that panics (caught there), leaves the first paint to look the
  fonts up itself, as before.
- **A departure from PLAN's launch-path row** ("`init` creates a window and paints once"):
  nothing new is loaded, scanned or fetched, but the first paint's own lookup is begun on a
  thread, whose start is inside `ui_init`'s figures.
- Tests: it starts once and is joined, it measures every sample, and widths after a warm-up equal
  widths without one. The call in `win::create` and the join in `win::destroy` are checked by the
  probe build and the vs-dui runs only (unit tests open no window). The released build at 100 000 items (two runs of three starts): `ui_init`
  26.1–29.1 ms on a warm start, so 32–38 ms with the first paint; 37.1 and 48.2 ms on each run's
  first start, the 48.2 the first after installing the DLL, which is read from disk then (once
  121.8 ms at 40 000 before the fix): with the first paint that start passes 50 ms, as it could
  before. Memory added +5.5 MiB stopped in both runs, +8.0 and +8.3 playing (17.0–17.3 and
  23.7–23.8 against 11.5–11.8 and 15.4–15.8); CPU playing 63 and 78 ms against 141 and 78; the
  window up 33–119 ms against 85–209. The DLL 4206 KB, as before. That build dropped the
  thread's handle; the build that joins it, one run of two starts: `ui_init` 41.28 ms the first
  after its install, 29.26 warm, the window up 147 and 44 ms against 159 and 97, every instance
  closed by `/exit`.
- **Memory added**: +5.0–5.5 MiB stopped, +7.0–8.0 MiB playing (8.3 with the warm-up), under the
  15 MiB budget. It
  grows slowly with the playlist: about +0.2–0.5 MiB from 40 000 to 100 000 items (the groups'
  starts, 25 000 at 100 000, and the snapshot the worker holds while it runs).
- **CPU**: stopped and paused 0–31 ms over 20 s on both sides; playing, no more than Default UI in
  each paired run (each sample is a few 15.6 ms clock ticks on a loaded machine, so "less" is
  noise). Per event and per frame the cost did not grow from 12 items to 20 001 (about 1 ms, a
  probe of D-045's build); 100 000 was not timed that way. Idle was sampled 20 s, not the
  budget's 60 s, and minimized was not sampled here (D-043 to D-045 did, at 2 items).
- **Type-to-find over items with no match** formats every item it passes through foobar2000
  (D-035), once per needle: 17.7–23.8 ms over 20 000 items, so about 100 ms at 100 000, scaled and
  not measured, on the first key that matches nothing. Caching every item's two cells would cost
  several MiB at 100 000 items; it is left as it is.

Would overturn it: the memory added growing towards the budget with the playlist, a first load
in `ui_init` that costs mdplay itself more than the 50 ms (then moved to the first paint, as the
titles' measure was), or type-to-find found slow in use on a large playlist.

## D-047. The Look dialog's numbers dragged left and right; shared moved to 11fbb93

**2026-11-25.** The owner asked whether the dialog's numbers could be dragged with the mouse; the
toolkit's session made it a shared opt-in (`settings::Form::make_draggable`, shared PR #23).
D-025 stands: the rows are still the toolkit's form.

- **What:** every number row of Look... (Corners, Shadows, Menu rows, Through the panes, Through
  the playlist, Submenu delay) takes a press on its value and a drag left or right, a step every
  4 px, every 16 px with Shift; each step is applied and saved as the drag goes, as a click on
  − or + is. Escape during the drag puts back the value it began with. Over the value, and all
  through the drag, the cursor is the left-right arrow. The steppers and the keys work as before.
  The press now carries Shift and Ctrl as well (before, none): a Shift+click in the Custom
  accent's field extends its selection, as in any text field; the form reads Ctrl nowhere.
- **How:** `look::form` opts in each id of `look::DRAGGABLE`, one list a test holds to every
  number row. The dialog's pointer goes to `Form::pointer_with` with the modifiers of the mouse
  message (`MK_SHIFT`, `MK_CONTROL` from `WM_MOUSEMOVE`, `WM_LBUTTONDOWN` and
  `WM_LBUTTONDBLCLK`), whose `Changed` takes the usual path (`Look::set`, saved, applied). `App::cursor`
  asks `Form::cursor_at` at the pointer's last place in the dialog (`last_pointer`), since
  `WM_SETCURSOR` comes before the move.
- **Found in the testbed, fixed:** the pointer leaving the window (`WM_MOUSELEAVE`, which an
  off-screen window gets at once; a real window when the pointer leaves the client area during
  the drag, which was not seen) was given to the form as a point far to the left, so a value in
  hand fell to its minimum (Corners dragged right went from 6 to 0). While a value is in hand the leave now
  leaves the form alone (`look_dragging`: `cursor_at` answers anywhere during a drag). A lost
  capture was already safe: the form's release does not read the place it is given. Left as it
  is: a leave reported over mdplay's own title row (`after_leave`) reads as a move without the
  button and ends the drag where it is, the value kept, as it ends a seek or divider drag (read
  in the code, not seen).
- **The pin:** `ui-rs` and `mockup/` move from shared 80fa8b4 to 11fbb93 (the settings form's
  motion, `anim::Stack`, tooltips at rest, the disclosure turned by motion, the menu's 117 ms
  entrance, the Barbican roadmap, the draggable numbers). `Cargo.lock` changes only the three
  revs. Every one of the 135 shots is byte-identical before and after the move; `mockup/` builds
  (`cargo check --release`).
- **Measured** (`vs-dui.ps1`, 20 000 items, three starts, one run): `ui_init` 13.4–18.6 ms, the
  window up 36–41 ms against Default UI's 65–168; private memory 15.8 MiB stopped against 10.8
  (+5.0), 22.4 playing against 15.0 (+7.4); CPU over 20 s stopped 0 ms against 0, playing 94
  against 500, paused 31 against 438. Nothing of it runs at start or at rest: the opt-in is made
  when the dialog opens. The `look-drag` shot paints in 2.58 ms. The DLL 4233 KB (4206).
- **Seen in the testbed** (posted messages, off-screen): Corners dragged right 16 px went 0 to 4,
  left 8 px 4 to 2, and back to 6. Not seen there: Shift (posted moves carry no `MK_SHIFT`),
  Escape, the cursor (an off-screen window has none), 150%: unit tests only.
- **The roadmap's order:** Phase 8, the Wine check, was stopped by the owner before its review
  and is deferred; its draft (code, tests, a decision numbered D-047 there) is on the local
  branch `defer/wine-phase8`, unpushed. Its decision takes the next free number when it comes back.
- Tests: every number row is in `DRAGGABLE`; a drag changes and saves the value during the move
  and the release keeps it; Shift's finer pace; the cursor over a value and off it; Escape puts it
  back; a leave during a drag keeps the value; a lost capture keeps it and ends the drag; a leave
  with no drag clears the hover; every row in `DRAGGABLE` takes the drag cursor over its value;
  at 150% a step is 4 logical px (6 physical); a Shift+click in the Custom accent's field
  extends its selection; the mouse message's Shift and Ctrl are read from `wParam`, and a
  double click passes them too. Ten reversions probed.

Would overturn it: the owner wanting another pace, a slider instead, or the drag on the whole
row rather than its value.

## D-048. The custom accent picked with a colour picker; shared moved to 6017fcd

**2026-11-26.** The owner asked whether a colour wheel existed for the custom accent; the
toolkit's session made a colour row a shared opt-in (`settings::Form::show_as_colour`, shared
PR #25). D-025 stands: the row is still the form's text row.

- **What:** Look..., Custom accent shows a swatch of its colour before the hex field. A click on
  the swatch, or Enter or F4 on the row, opens the picker under it: a saturation and value
  square, a hue strip and a hex field. Every pick is applied and saved as it is made, as typing
  the hex is; Enter keeps it, Escape or a press outside the picker puts back the colour it opened
  on. With the accent on Custom the window follows each pick. Typing in the field works as before.
  Alt+Down, which the shared form also takes, never reaches it: mdplay gives Alt chords to Windows
  (D-028).
- **How:** `look::form` marks `ID_CUSTOM` with `show_as_colour`; the picks come as the text
  row's `Changed` and take `Look::set`'s path unchanged. The look file's `colour.<name>` lines
  stay out of the dialog (D-042), so they get no picker.
- **The leave, again:** a drag in the picker's square or strip given the far-off point of a
  `WM_MOUSELEAVE` would pull the pick to an edge (white, in the test), as D-047 found for the
  numbers. While the picker is open the leave is not passed to the form (`look_colour_open`).
- **Found in review, fixed:** the shared `cursor_at` does not know of the picker, so over its card,
  which covers three draggable values, the cursor became the resize arrow; `App::cursor` asks it
  only with no picker open (and shared was asked to). And a picker opened on a text that is not
  a colour (`#12`, typed) put that text back on Escape, which `Look::set` ignores, so the pick
  stayed: mdplay keeps the colour the picker opened on and puts it back, saved, when the picker
  closes over such a text (`look_colour_restore`).
- **The pin:** `ui-rs` and `mockup/` move from 11fbb93 to 6017fcd (the colour row only). The 136
  shots are byte-identical before and after the move; `mockup/` builds.
- **Measured:** the shots with the picker open paint in 3.21–3.88 ms (`look-colour`), 3.14–3.32
  (`-light`), 3.32 (`-keys`) and 6.76–7.17 at 150% (`-150`), under the 8 ms; nothing runs at
  start or at rest (the mark is made when the dialog opens; the picker draws only while open, and has no timer). The
  DLL 4271 KB (4233). Against Default UI (`vs-dui.ps1`, the 20 000 items kept, two runs of three
  and four starts): `ui_init` 12.5–34.0 ms, once 158.9 while the machine was busy (that start's
  group pass took 243 ms against 36–76, and the window was up at 42 ms); the window up 39–124 ms
  against 68–184; private memory 15.5–15.6 MiB stopped against 10.7–10.8 (+4.8), 22.4 playing
  against 14.9 (+7.5); CPU stopped 16–31 ms against 0, playing below Default UI's.
- **Seen in the testbed** (posted messages, off-screen): a click on the swatch opened the picker
  over #4fa3a5, a press in the square picked #99c6c7, Enter kept it and closed the picker. Not
  seen there: a drag in the square or strip, Escape, F4, the window following on Custom: unit
  tests and shots only.
- Tests: the row is a colour (it has a swatch); a press in the square is saved and Enter keeps
  it; Escape puts the colour back; on Custom the accent follows; a leave during a drag in the
  square keeps the colour (probed); F4 and Enter open the picker; Escape leaves the dialog open;
  the cursor over the open picker is the arrow (probed); Escape from a picker opened on `#12`
  keeps the colour (probed); a lost button during a drag in the square keeps the colour and ends
  the drag; closed with no pick on `#12`, nothing is written (probed). Shots `look-colour`, `-light`, `-150`, `-not-a-colour` (the swatch's slash) and
  `-keys` (opened by F4, the hex field focused). A test's press in the field moved right of the
  swatch. Not done here: the row's own field keeps its caret while the picker has the keys
  (shared, asked).

Would overturn it: the owner wanting the picker for the look file's colours too (it would need
them in the dialog), or a picker of another shape.

## D-049. The cursor over the open colour picker answered by shared; shared moved to 95bbf87

**2026-11-26.** D-048 asked shared for the picker and left `App::cursor` deciding for itself that
the picker covers the rows; shared PR #30 answers it there, and the pin moves to its merge,
95bbf87. The rest of D-048 stands as it wrote it.

- **What:** the shared `Form::cursor_at` answers nothing (`None`) while the form's colour picker is
  open, so over the picker's card the cursor is the arrow wherever the card covers a draggable
  number. mdplay's guard goes with it: `App::cursor` no longer asks `f.colour_open().is_none()`.
  And the row's field no longer draws its caret while the picker has the keys, which is what
  changed the shots.
- **How:** `App::cursor` is the same question at `last_pointer` with one condition fewer (D-047).
  The leave keeps its own guard (`mouse_leave`: `!look_dragging() && !look_colour_open()`), because
  shared's `cursor_at` still knows nothing of a leave (D-048). Nothing else of 6017fcd..95bbf87 is
  reached by mdplay's draws: the Frost veil, `Cx::set_backdrop_veil`, `anim::Stack`, `menu_rect`,
  `menu_bounds`, `CARD_RADIUS` and `Tooltip::waiting` are the toolkit's own or for other callers.
- **The pin:** `ui-rs` and `mockup/` move from 6017fcd to 95bbf875456cf62ebf1a6ea7e45cce9465f4a0eb
  (PR #30); `Cargo.lock` changes only the three revs. 137 of the 141 shots are byte-identical and
  the four that changed are `look-colour*`, and only because that field's caret is hidden now;
  `mockup/` builds. The DLL 4271 KB, as it was.
- **Measured** (`vs-dui.ps1`, the 20 000 items kept, three starts, 20 s a state; the first start
  cold): `ui_init` 53.8, 14.8, 15.3 ms; the window up 75, 43, 43 ms against Default UI's 138, 56,
  62; private memory 15.9 MiB stopped against 10.6 (+5.3), 22.6 playing against 15.3 (+7.3), 22.5
  paused against 15.3; CPU over 20 s stopped 16 ms against 63, playing 156 against 563, paused 0
  against 281. The picker's shots paint in 4.16 ms (`look-colour`), 3.43 (`-light`), 7.59
  (`-150`), 2.76 (`-not-a-colour`) and 3.34 (`-keys`), under the 8 ms.
- Tests: `the_cursor_over_the_open_picker_is_the_arrow_not_a_values_resize` finds a point that is
  the resize arrow with the picker closed, opens the picker again by a click on the Custom row's
  `swatch_rect`, checks `picker_rect` holds that point, the Arrow over it and the resize arrow
  once it closes. The rest of D-048's tests stand; 816 tests, fmt and clippy clean.
- **Still open in shared:** an IME's composition while the picker is open, and the hover it keeps
  as it was when the picker opened.

Would overturn it: shared answering the picker's cursor differently (a handle, a text caret), or a
row that keeps its caret under the picker on purpose.

## D-050. A page is a page of rows; the playing row is followed and shown

**2026-11-26.** STATE.md's Phase 1 gaps held two the playlist view still owed: Page Up/Down moved a
page of *items* (the headers and the pads between albums take rows too), and the playing row was
never scrolled into view while `show_now_playing` did nothing.

- **What:** a page key moves the focus a page of view rows — its row moved by `page` rows, held
  inside the playlist, a header or pad row stepped over, down first — lands on an item, and the view
  scrolls the same page, so the focused row keeps its place and the list moves under it. A new track
  brings its row into view — the least that brings it whole — only when the item itself is new
  (`last_followed`, cleared by a stop and by a structural `EV_PLAYLIST`: a removal above it, an
  insert, a sort, a switch), when the row that played before it was whole on screen or foobar2000's
  own "cursor follows playback" is on, and when the user is not holding the view (a row or tab drag,
  the scrollbar's thumb, a drop marker, a name being typed, Layout Editing Mode). A tag write is its
  own event and no new track; Repeat (track) announces the same item and moves nothing.
  `show_now_playing` makes the playing playlist active — nothing at all while the view is held —
  then centres the playing row when it was not whole in view; on a playlist whose groups are still
  building on a worker it keeps the request and answers it again, centred, when they land, and a
  scroll, a press on a row, a drag or a held view in between drops it.
- **How:** `RowMap::nearest_item`/`page_item` are pure row arithmetic; `Playlist::page_item,
  was_playing_visible, reveal_playing, show_playing, centre_playing` sit on them; `App` decides,
  with `last_followed`, `prev_playing` (the item that last played, kept across a stop) and
  `show_playing_pending`/`groups_pending`. The shim reports a track's info and stream-title changes
  as their own event, `MDP_EV_TRACK_INFO` (14), so a tag or statistics write is no new track, and
  answers the preference through one new entry, `mdp_host_cfg_cursor_follows` (a `config_object`
  read under `MDP_TRY`, asked once per new track). `mdp_ui_show_now_playing` keeps its
  `catch_unwind` guard, latches a request that arrives while the app is borrowed (`apply_show_now`)
  and queues an action, so the host calls run with the app unborrowed. Nothing on the launch path,
  no timer.
- **Measured** (`vs-dui.ps1 -Items 20000 -Seconds 20 -Starts 3 -Runs 2`, testbed-p7, at fd043d7,
  20 000 items cycling 24 silent 240 s tracks): `ui_init` 19.87/18.48/20.43 and 20.24/17.20/16.48 ms
  warm, 1.2–5.6 above D-049's 14.8/15.3 and within run-to-run noise — nothing this decision adds is
  on the launch path; the window up 26–58 ms against Default UI's 56–688; private memory +5.3/+5.0
  MiB stopped, +8.0/+7.7 playing, +7.6/+7.3 paused (D-049 +5.3/+7.3/+7.2); CPU over 20 s stopped
  16/0 ms, playing 156/125, paused 16/16 against 31, 563/547 and 172/125. No cold first start was
  captured. The new shots paint in 1.01 ms (`playlist-page-down`) and 1.11 (`playlist-now-playing`),
  under the 8 ms.
- Tests: twenty-two new or changed, each probed by reverting its fix — row arithmetic over headers and
  pads, pages by rows with albums, a short page inside one album, both ends, an empty list, Shift
  moving nothing, a read that already saw the item, Repeat (track), a tag write, a removal above the
  playing row, Stop then Play, the preference's own branch, a held view (thumb, row drag, rename,
  Layout Editing Mode), the groups landing, the file drag's marker, and `show_now_playing`
  activating, centring, leaving a visible row alone, switching no playlist while held and
  cancelling on a scroll; and the latch across a borrowed turn. 851 tests; shots
  `playlist-page-down` and `playlist-now-playing`; the DLL 4288 KB.
- **Not done:** Shift with the arrows or the pages extends no selection (mdplay's list keys take a
  bare key only and foobar2000 binds none); the shim's `MDP_EV_TRACK_INFO` has no test of its own
  (`pure_test` reaches no `play_callback`). Not seen: foobar2000 itself — the preference's effect
  and Default UI's own rule were not watched.

Would overturn it: Default UI proving to page differently at an edge, the owner wanting the follow
always or never, or a report that the follow moves a view the user was reading.

## D-051. A file drag over the playlist shows where it would land

**2026-11-26.** This decision **replaces** the part of D-036 that decided against OLE there — "no
marker while files are dragged over ... and an OLE drop target was not worth its weight here (and
Wine's OLE drag is weaker)". The rest of D-036 stands: `DragAcceptFiles`/`WM_DROPFILES` and the add
it makes to foobar2000's own `process_locations_async` are untouched. The weight is worth it now
because the marker must know of the drag *before* the drop, which `WM_DROPFILES` cannot say: the
object is about 10 KB of `win.rs` and two calls at create (`OleInitialize`, `RegisterDragDrop`),
measured inside the run-to-run noise (below). Wine: `WM_DROPFILES` stays the fallback — a failed
`OleInitialize` or `RegisterDragDrop` leaves the old behaviour, with a console line — and Wine's OLE
drag is to be checked in the deferred Wine phase (D-019).

- **What:** the window is OLE's drop target — a hand-written `IDropTarget` in `win.rs` (no new
  dependency; `windows-sys` gains two features), registered at create and revoked at destroy. The
  target decides only the effect: `DragEnter`/`DragOver` answer Copy only when the data object
  offers `CF_HDROP`, the source offers a copy and the app would take the drop (the Look dialog, the
  palette and Layout Editing Mode refuse it), and send the point as `WM_DROP_OVER`; a refusal
  answers NONE and sends `WM_DROP_LEAVE` too, so a marker an earlier move showed does not outlive
  it. `DragLeave` sends `WM_DROP_LEAVE`; `Drop` reads the names from a `TYMED_HGLOBAL` medium only
  and sends `WM_DROP_FILES`, and answers NONE when it read none, whatever Enter promised.
  `files_insert_at` is the one position — `files_drag_over` shows it, `files_dropped` drops at it —
  and the marker is the row drag's `Insert`, drawn by `paint_insert`, on an empty playlist too.
  While it is there the view is held: a new track does not scroll the rows out from under the
  pointer and a Show now playing is dropped (D-050).
- **How:** `OleInitialize` raises this thread's count for S_OK and S_FALSE alike, so `OLE_OWNED` is
  set for any answer that is not a failure and destroy undoes one count; `RegisterDragDrop` takes a
  reference of its own and mdplay gives its own back, so `RevokeDragDrop`'s release is the last and
  frees the object. All of it on the thread that owns the window, inside the loop the drag runs,
  each call under `catch_unwind` (D-007). Fallback: OLE not initializable means no marker, a
  console line, and `WM_DROPFILES` still adds the drop.
- **Measured** (the same runs): `ui_init` 19.87/18.48/20.43 and 20.24/17.20/16.48 ms, 1.2–5.6 above
  D-049's 14.8/15.3 — the two calls `create` gained (`OleInitialize`, `RegisterDragDrop`) inside the
  run-to-run noise; the window up 26–58 ms against Default UI's 56–688; private memory +5.3/+5.0 MiB
  stopped, +8.0/+7.7 playing, +7.6/+7.3 paused; CPU over 20 s 16/0 ms stopped, 156/125 playing,
  16/16 paused against 31, 563/547 and 172/125; minimized not sampled. The marker's shots paint in
  0.87–2.20 ms. The budgets hold: start under 50 ms, under 15 MiB added, no idle CPU growth.
- Tests: five file-drag tests through the app (`ui/rowdrag_tests.rs`: the marker over a row, a
  header and below the rows, over an empty playlist, taken away on a leave or a drop, and a drop
  landing where it showed) and eight of the target alone in `win.rs` over a fake `IDataObject`: what
  it answers `QueryInterface`, a drag taken only when it carries files the source offers and the app
  takes, the marker a drag over the rows sets and the drop that uses it, a medium that is not a
  shared handle carrying no names, a refusal leaving no marker, the reference count freeing it once,
  `RegisterDragDrop`'s own reference given back, and an `OleInitialize` that answered S_FALSE undone
  at destroy. Plus D-050's hold over a marker. Shots
  `playlist-drop-marker`, `-end`, `-empty`, `-150`, `-light`, 0.87–2.20 ms; 851 tests, 148 shots,
  the DLL 4288 KB.
- **Seen in the testbed:** OLE's own properties `OleDropTargetInterface` and `OleEndPointID` on
  mdplay's window, so the registration succeeded there. Not seen: a real drag from Explorer over
  it, by eye, and the marker under one.

Would overturn it: OLE failing to initialize on foobar2000's thread in real use, Wine's OLE drag
proving too weak for the marker in the deferred Wine phase (D-019) — its `WM_DROPFILES` fallback
would then be all a Wine user gets — or rows dragged out of mdplay making this a wider drag
interface.

## D-053. The shared fields' whole pointer route; shared moved to 01d2213

**2026-11-28.** This **replaces D-049's pin** (95bbf87; origin's PR #4 had moved it to 48eedb8
with no entry here). Shared `main` is now 01d2213, 217 commits on. Shared deprecated the
click-only field routes mdplay used (`TextField::press` and `select_word_at` for the rename,
`Palette::press` and `pointer_move` for the palette, roadmap L20), so with `-D warnings` the
move could not be made without taking their replacement. (D-052 is taken by the Shift range in
the code on `main`, whose entry is still to be written.)

- **What:** the palette's query box, a playlist name being renamed and the Look dialog's text
  (the Custom accent's row and the open colour picker's hex field) get the shared field's whole
  mouse: a click places the caret by the shaped text, Shift+click extends, a double click a word
  and a triple click everything (the field counts its own clicks), a press in the box's padding
  goes to the nearer end, a drag selects wherever the pointer goes and scrolls the text when held
  past an end. A right press on the palette's query box opens its edit menu (Cut, Copy, Paste,
  Select all, drawn by the palette over its card); Escape closes the menu, not the palette; a
  middle press on the card closes it. A press the window lost lets go of each of them by the
  widget's own `cancel` instead of a far-off release (mdplay's workaround that shared named).
- **Not taken:** the rename's edit menu (a right or middle press inside still only places the
  caret: the input's menu is the toolkit's `Cascade` in the toolkit's look, and mdplay's menus
  are `ctxmenu`'s; the owner's call), the settings form's edit menu (the host would draw it),
  the I-beam (mdplay has no text cursor), the colour picker's Apply and Cancel (opt-in; D-048's
  pick-as-you-go stays), `host::Event::PressLost` (mdplay has its own loop: `WM_CAPTURECHANGED`
  and a move without the button stand for it, as before).
- **How:** `PaletteOpen::held` marks a left press of the palette's, so `cancel_drag` (run on
  every move without the button) calls `Palette::cancel` only then: `cancel` also closes the
  edit menu, which a plain move must not. The rename keeps a `FieldInput` and the `FieldArea` it
  was last drawn in; its right or middle press is the input's press between two `cancel`s, so it
  is no click of a run and leaves nothing held. The Look dialog is on `Form::pointer_press`,
  `pointer_motion`, `pointer_release` and `cancel`. Every event's time is the frames' clock's
  (a hand-moved clock in the tests). The edge scroll's deadlines join `moving.next` and step in
  `frame_due`, as a row drag's do (D-036, D-043): no timer is added, and a field asks for a frame
  only while a press is held past its end.
- **Drawn differently:** none of mdplay's 149 shots changed between 48eedb8 and 01d2213; all 149
  differ from 95bbf87's, by the shared vertical fitting of hinted outlines (shared PR #49, inside
  PR #4's move): horizontal strokes, the hyphen and the baseline sit on whole pixels, nothing
  moves sideways. Looked at in `playlist-grouped` magnified; the rest by their pixel counts only.
  New shot `palette-edit-menu`.
- **The pin:** `ui-rs` and `mockup/` move to 01d2213d0196c9c8d3259cbc73e92789db4a535a. `Cargo.lock`
  adds and removes no package (332 both before and after): the three revs, and `mdshared-app`
  and `mdshared-text` now list `libc` and `skrifa`, already in it. `mockup/` builds. The DLL
  4644 KB: 4291 at 95bbf87 and 4577 at 48eedb8 (same code, the release build).
- **Measured** (`vs-dui.ps1 -Items 20000 -Seconds 20 -Starts 3 -Runs 2`, a testbed-p7 of the
  worktree's own, the final build): `ui_init` 12.15/12.50/12.97 and 13.51/13.09/25.36 ms against
  D-049's 14.8/15.3 warm (nothing here is on the launch path; the 25.36 is one start); the window
  up 19–42 ms against Default UI's 46–201; private memory +5.2/+4.9 MiB stopped, +7.1/+7.6
  playing, +6.9/+7.2 paused (D-049 +5.3/+7.3/+7.2); CPU over 20 s stopped 16/16 ms, playing
  188/156, paused 16/0 (Default UI 0/0, 1969/2516, 1594/2016). No cold first start captured. The
  new shot paints in 2.23 ms (`palette-edit-menu`, a build without LTO).
- Tests: ten new, each probed by reverting its fix: the palette's triple click, its lost press,
  its edit menu (opened by a right press, kept by a plain move, closed by Escape and by a middle
  press, not opened elsewhere on the card), its edge scroll on frames; the rename's drag and lost
  press, its triple click and padding press, its right press (caret only, no drag, no double),
  its edge scroll; the Look dialog's triple click and edge scroll. One test changed: the rename's
  double click now presses first at the same place, as Windows sends it. 880 tests, 150 shots.

Would overturn it: the owner wanting the edit menu on the rename or the Look dialog (drawn as
mdplay's menus are, or the toolkit's), an I-beam, or the picker's Apply and Cancel.

## D-054. A colour picked for the custom accent is the accent

**2026-11-28.** This **replaces** D-048's "With the accent on Custom the window follows each
pick". The owner, on 7ba4db6 in their foobar2000: "I can select a color but it only shows me the
hex, it does not input." The pick did reach mdplay: each one was put into `Look::custom` and
saved. But the accent was Album art (the default since D-025), and a custom colour is used only
while the accent is Custom, so nothing on screen changed. Not a regression: a test of the
owner's steps (a plain move onto the swatch, a click, a press and drag in the square, Enter)
gives the same on 16bad82's code (pin 95bbf87) as on 7ba4db6.

- **What:** a colour given to the Custom accent row, picked in its picker or typed as a whole
  `#rrggbb`, makes the accent Custom, saved, and the dialog's Accent row shows Custom. A text that
  is not a colour changes nothing. Escape (or a picker closed with no pick) puts back the colour
  and the accent the picker opened on. Picks still apply as they are made, as D-048 has it.
- **How:** in the dialog, not the model: `look_outcome` calls `set_accent(Custom)` after
  `Look::set` for `ID_CUSTOM` when the text parses; `set_accent` also sets the form's Accent row
  (`Form::set_value`). `look_colour_kept` holds the accent with the colour, and
  `look_colour_restore` puts it back when the colour comes back to the one it opened on.
  `Look::set` keeps its rule (`the_custom_accent_is_kept_while_another_is_chosen` stands).
- **Not taken:** shared's Apply and Cancel for the picker (`show_as_colour_with_confirmation`,
  a1fd5c6), which would apply only on Apply or an outside click. The owner's call; this keeps
  pick-as-you-go.
- Tests: a pick with the accent on Album art makes it Custom, saved, the window's skin changed and
  the row on Custom, kept by Enter; Escape after a pick puts back the colour and Album art; a
  colour typed in the row makes it Custom, part of one does not. Each probed by reverting its
  part of the fix. 883 tests; no shot changed (no shot picks a colour); nothing runs at start
  or at rest, so the budgets cannot move and were not measured.

Would overturn it: the owner wanting the custom colour kept without choosing it (D-048's rule),
or shared's Apply and Cancel.

## D-055. Edit chips are solid labels in a band of their own, and the hover follows the panes

**2026-11-28.** Replaces D-023's faint chip, and the part of D-023 that accepted a stale hover after
an undo, a reset, a resize or a divider drag. A chip is one opaque rounded label inside the pane's
frame, as wide as its grip and its name: the `press` tone with muted ink at rest, its fill tinted
with the accent under the pointer, the accent with its own ink while pressed or dragged. Only the
colours change. No outline and no plate behind the name. While editing, every plain pane puts its
body below a 32 px band that holds its chip: D-023's own named fallback ("the content moves down
while editing"), taken here; the owner kept it (2026-11-28). The playlist's tabs sit in that band
beside the chip, their middle on the chip's, and the active tab is scrolled back into the narrower
strip on entering the mode and on a resize while editing. A pane in a tab stack keeps its tab as
its handle and gets no band. Leaving the mode takes the band away and keeps the scroll offset.

The hover is found again from the pointer's last place on entering the mode, after an edit, an undo
or redo, a resize or a new scale, and after a release (which carries its own point), a lost capture
or Esc ending a drag. While the Look dialog or the command palette is open no chip lights, and
closing either looks again. As in D-023, a pane, divider, seek, volume or scrollbar drag lights no
chip while it is held. While the layout menu is open the hover is held as it was; every close of
the menu (Esc, a click outside, deactivation, a command run, refused or changing nothing) finds it
again where the pointer now is. A pointer that has left the window lights nothing. The playlist
still takes no presses while editing (D-022).

Why: the pane's text ran through the faint label; a plate behind the name was tried next and still
read as a broken field cutting across the tabs. A solid label in its own band leaves the whole first
album header and the rest of each pane visible. A fresh hover says what can be dragged now, without
another move.

Would change it: the owner, looking at it, finding the labels or the band too costly in small panes,
or the three states hard to tell apart on one of the looks.

## D-056. Confirm the colour, and wire all the text fields

**2026-11-28.** This **replaces D-048 and D-054's picker transaction** and takes the opt-ins
left out of D-053. The shared pin stays at 01d2213.

- **Confirmation:** the picker previews the draft in its own swatch and hex field. Apply or
  Enter keeps it and makes the accent Custom. Cancel or Escape discards it without rewriting
   the previous colour or accent. A primary press outside is consumed and applies a changed
   draft only if the opening text was a colour. With incomplete text, it preserves the row
   and requires explicit confirmation of any replacement. Explicitly applying the same hex
   still chooses Custom; an unchanged outside press does nothing. Direct hex edits still take
   D-054's path.
- **Text editing:** rename uses the whole `FieldInput`; the Look form supplies the text actions
  for the Custom accent row and the picker hex, and mdplay hosts their toolkit `Cascade`.
  Cut, Copy, Paste and Select all go to the field, with Escape and an outside press closing just
   its menu. Shift+F10 or the Menu key also opens the palette query's menu. All four fields
   request the system I-beam over text; the frame and hosted children keep their own cursors.
- **Blink:** the system half-period drives a separate shared blink cycle on the existing
  one-shot frame scheduler. No deadline while no visible field has keyboard focus, a menu
  has it, the window is hidden/minimized, or system blinking is disabled. The plain form
   exposes the picker's geometry but not its focused part, so the host follows the five
   confirmation focus stops and resets to the square at each open and close.
- **Initial verification:** 897 tests; 155 shots, 145 of the original 150 byte-identical. The four
  existing open-picker shots show the buttons and keep the previous accent during a preview.
  `palette-edit-menu` has an empty clipboard fixture and no caret while the menu has the
  keys. The fixture redirects Win32 clipboard calls in the test executable only; the pinned
  toolkit has no public clipboard injection point. Posted off-screen clicks in foobar2000
  2.26.3 showed the draft, Cancel preserving Album art and Apply choosing Custom.
- **Budgets:** `measure.ps1 -Seconds 20` before/after: stopped 0/0 ms CPU, paused 31/16 ms and
  stopped/minimized 16/0 ms. Private memory stopped 13.2/13.5 MiB. The sampled `ui_init` was
  7.44/10.56 ms (one start each, not a cold-start comparison); no blink settings are read and
  no blink animator is allocated at startup. The changed 150% picker painted in 6.86 ms warm.

Would overturn it: the owner wanting an outside press to discard the draft, or shared exposing
the focus and clipboard hooks so the host no longer needs to supply them.

## D-052. Shift extends the playlist selection from one anchor

**2026-11-28.** Recorded out of number order, after D-053 and D-054. This describes the Shift
ranges already on `main` (`aa08da4`, `660a48c`), plus the review's double-click correction.

- **What:** Shift with Up/Down, Page Up/Down, Home/End or a click selects the inclusive range
  from the anchor to the new focus. Page navigation still counts view rows, including album
  headers. The last ordinary selection/focus move provides the anchor; an absent anchor starts
  at the current focus. Repeated Shift gestures, mouse and keyboard mixed, keep it. A Shift
  double-click extends the same range without playing; a plain double-click still plays.
  Ctrl and Alt list chords stay with foobar2000.
- **How:** `sel_anchor` survives replies to mdplay's own focus requests (tracked by `md_focus`);
  foobar2000 moving the focus itself, including a latched focus callback, or a structural
  playlist change drops it. A bare navigation key can collapse the range even at the same
  focus. `select_span` updates the visible selection and queues one `Action::PlRange` for
  `mdp_host_pl_select_range`, not one call per item. The shim resolves the playlist once,
  clips the range to its end, and uses `first` if `focus` is outside it.
- **Checks:** range growth, keyboard and mouse sharing the anchor, callback ordering, the
  double-click path, invalid bounds and the shim's focus fallback; `playlist-shift-range`
  shows the range. The mockup now follows the same range rules.

Would overturn it: a different selection policy requested by the owner or needed for parity
with Default UI.

## D-057. Hosted elements opaque under a backdrop and in mdplay's scheme, their focus kept; Spotify hosted as is

**2026-11-28.** Phase 6 (`docs/PLAN.md`), the owner's report that hosted elements break under Mica
and Acrylic and "don't feel like 1st party pieces", and an Opus review of the first build
(3680b49). Extends D-039 (hosting) and D-034/D-044 (the backdrop); replaces nothing.

- **Spotify is foo_librespot's own Default UI element, hosted as any other.** Nothing of
  foo_librespot is changed for mdplay. Checked in the testbed (foo_librespot 0.3.1, the DLL built in
  its folder, with its bridge, no account): offered as "Spotify" under Media Library Viewers; placed
  in a tab stack and in a pane of its own; kept across a restart; resized with the window; hidden and
  named in Layout Editing Mode (its tab is its handle in a stack, its chip in the band in a pane,
  D-055); removed; with foo_librespot taken out while the layout names it, "This element is not
  installed" and a "Missing element" tab or chip, no crash. Escape and Enter posted to its search
  box reach it (cleared, and a search run): foobar2000's loop under mdplay runs no
  `IsDialogMessage`, so 0.3.1, from before foo_librespot's `WM_GETDLGCODE` fix, already gets them.
  mdplay answers no `WM_CONTEXTMENU` that is not its own window's, so the panel's Shift+F10 and
  Apps key stay its own (read in the code; with no account the tree has no item to open a menu on).
  foo_librespot keeps its credentials in `%APPDATA%oo_librespot` and talks to one bridge on a
  fixed pipe, so a testbed run checks that no other bridge or pipe exists and points `APPDATA` and
  `LOCALAPPDATA` at empty folders: its bridge then started, answered "not logged in" and opened no
  socket (watched for the whole run); nothing of mdplay's touched the network.
- **Opaque under a backdrop.** A backdrop makes DWM honour every pixel's alpha in mdplay's window
  (shared `set_backdrop`: blur-behind with an empty region), child windows' pixels included, and
  GDI, which nearly every element draws with, leaves alpha 0: the Spotify panel, the Console,
  Spectrum, Album List and Selection Properties showed the backdrop through their background (a
  grey slab in the testbed). So while a backdrop is set on the window (taken by the system, whether
  or not the window has the keyboard, `App::alpha_window`, noted as `Frost::sync` sets it), each
  hosted element's own window is a layered child at full constant opacity (`WS_EX_LAYERED`,
  `SetLayeredWindowAttributes(255, LWA_ALPHA)`), which DWM composes from a surface of its own,
  opaque. mdplay keeps the window it changed, not a flag: it acts only on that window while it is
  the element's, makes it layered again when the element replaced its extended style (one read at
  each place while opaque), never touches a window layered of the element's own accord, and on Off
  removes the style only while the layered attributes are still its 255 and `LWA_ALPHA` (pure.h's
  `opaque_decide`). The setting follows the backdrop in the same sync that changes it, before the
  frame the compositor shows with it, and a shown element is drawn at once (`RDW_UPDATENOW`) on
  either change and at every place while opaque, so neither the backdrop nor an unpainted surface
  shows for a frame. foo_webview2's WebView2 page still renders layered (a page of its own). The cut
  for mdplay's popups works as before. Nothing changes with the backdrop Off, so Wine is untouched.
- **foobar2000's UI configuration is mdplay's.** The shim's user interface is a
  `user_interface_v3`; its config manager answers foobar2000's `ui_config_manager` from the theme
  mdplay gives the elements (colours, dark mode, Segoe UI and Consolas at 13 px times the scale).
  foobar2000 hands that to all who ask: an element's own dark mode hooks (`fb2k::coreDarkMode`),
  hence its scroll bars, edit boxes and buttons, and core dialogs, follow mdplay's scheme rather
  than Windows'. Before, with mdplay on Light and Windows dark, the Spotify panel's Refresh button
  and the Console's scroll bar and buttons stayed dark (before and after captures, both schemes).
  The theme is sent when the app is made (a start minimized or to the tray paints nothing, and a
  core dialog asks all the same) and on every change, whether or not anything is hosted; before it,
  Windows' message font. foobar2000's listeners are told of a change before the elements, or a dark
  mode hook puts a control back to its theme's colour after the element set mdplay's (seen: the
  Spotify tree went to 32,32,32 after a scheme change), and the old fonts are deleted only after
  both (pure.h's `cfg_listeners` and `theme_cycle`, tested in `pure_test`). At shutdown the theme
  and its fonts are left alive (no cycle runs after it to say they went) and mdplay lets go of its
  config manager; the listener list is on the heap and never freed, so nothing is left to static
  destruction.
- **The keyboard kept across activation.** `DefWindowProc` gives the keyboard to mdplay's own
  window on activation, so a hosted element typed in (the Spotify search box) lost it after
  Alt+Tab. The element's window that had it on deactivation now gets it back, as a dialog does,
  while it is still a shown, enabled window of a hosted element; an activation while minimized
  keeps it for the restore; an activation by a click gives it back only when the pointer is on it
  (`GetCursorPos`: inside `WM_ACTIVATE` `GetMessagePos` can be the message before the click, as the
  activation is sent while Windows is still taking the click from the queue).
  foo_webview2 gets `SetFocus` on what had the keyboard; whether WebView2 needs its own
  `MoveFocus` there is not known (it would need WebView2's API, so it is left).
- **The colours stay as D-039 gives them** (the page, the text, the accent), and the pane around an
  element stays mdplay's: with the backdrop Off every element surveyed drew on mdplay's page.

Measured (testbed, 1900x1000 client, the Spotify panel in a pane and the Console tab shown, four
other elements hosted in hidden tabs, stopped, 20 s each): foobar2000's private bytes 20.6 MiB Off,
20.5 Acrylic, 20.5 Off again, 20.6 Acrylic again; CPU 0 ms in each; DWM's private bytes 348, 340,
350, 351 MiB, its own noise (other windows) larger than any surface of these elements (about
1.7 MB for the panel, 1.1 for the Console). Not comparable to D-049's figures, which had no hosted
element; foobar2000's side does not move with the backdrop.

Not verified: by eye on a real desktop (the testbed window is off-screen and never focused; the
captures are `PrintWindow`'s composition); flicker on a resize by hand; a real Alt+Tab, a restore
from the taskbar, a click activation (unit-tested only); foo_webview2 and a D3D or OpenGL element
under Mica and Acrylic on a desktop (left for the owner); core dialogs in mdplay's scheme (opening
one off-screen is not safe for rule 7); foo_librespot 0.4.0 and a signed-in tree; Wine.
Known: what still looks foreign is the elements' own: foo_librespot's square-cornered edit box and
its dark-mode button (a white outline), the Console's buttons, each element's own focus rectangle,
and the stock Console's lighter log box (D-039). mdplay cannot reach those without changing the
plugins. A popup's shadow cut-out shows mdplay's pane tone, not the element's. A D2D element shown
for the first time after the backdrop goes Off may show stale pixels for a moment.

Would change it: an element that cannot live as a layered child (then that element's window gets a
plain opaque host window of mdplay's instead), the owner seeing flicker on a resize, or foobar2000
dialogs found wrong in mdplay's scheme.

## D-058. A column header over the playlist; a click sorts the playlist through foobar2000

**2026-11-28.** Phase 3's column title bar and sorting, which D-017 left for later. The owner asked
for them on their own playlists ("sorting and categories are still missing?").

- **What:** a header row, `HEAD_H` = 24 logical px, across the top of the playlist element under
  the tab strip (or the edit band), whenever the element has room for it and one row. Each
  column's name, 12 px in the muted ink, is laid out by the cells' own `columns::spans` and
  `text_x` (the numbers' names right-aligned), over the cover column's blank place, clear of the
  scrollbar's band; the playing mark's column has no name, as Default UI's has none. Page fill,
  a hairline between columns and one under the header, light and dark from the palette. Track no
  and Duration grow from D-017's 44 and 56 px to 60 and 64, so their names fit whole.
- **Sorting:** a left press and release on the same column queues `Action::PlSort`, which calls
  the new `mdp_host_pl_sort(script, descending)`: the column's sort script (`Column::sort`) run
  through `metadb_handle_list_helper::sort_by_format_get_order` (stable, the direction asked),
  then `playlist_undo_backup` and `playlist_reorder_items`, one undo step, as Default UI's own
  column sort. The first click sorts ascending, a click on the column already sorted ascending
  here sorts descending, and the next ascending again. The sort scripts: Artist/album
  `[%album artist%] | [%album%] | [%discnumber%] | $num(%tracknumber%,4) | [%title%]` (as shown,
  then each album in its own order), Track no `[%discnumber%] | $num(%tracknumber%,4)`, Title its
  display script, Duration `$num(%length_seconds%,8)`; the playing mark does not sort. An order
  that is the one the playlist has (`is_identity`) changes nothing and leaves no undo step
  (foobar2000's `playlist_reorder_items` answers true for it, seen in the testbed). A reorder
  foobar2000 refuses answers -1, as a lock does; the undo step taken before it stays and restores
  the same order. The sort runs on the main thread, as Default UI's does: at 20 000 items 18.8 ms
  (Title) to 73.8 ms (Artist/album's longer script), at 100 000 items 75.7–78.2 ms (Title) and
  195–220 ms (Artist/album); an order already in place still costs its formatting (25–102 ms).
- **Title / track artist** is `%title%[ '//' %track artist%]`, Default UI's own, quoted: D-017's
  unquoted `[ // %track artist%]` was cut off as a comment in foobar2000 2.26 (testbed: `%title%[ //
  %artist%]` gave the title alone, the quoted form `Title // Artist`), so the track artist never
  showed.
- **The arrow:** the sorted column's name in the text colour under a small triangle at the middle
  of its top edge, up for ascending, as Windows' own list headers draw it, so it takes none of the
  name's width. It is kept by the view and cleared by the next structural
  `MDP_EV_PLAYLIST` (items added, removed, moved, another playlist), not by an info-only one. The
  sort's own reorder event comes from inside the call; `ui::run_sort`, which win.rs and the tests
  both run, delivers what was latched before and during the sort, and only then is the arrow set,
  so that event does not take it away.
- **A locked playlist:** the shim checks `playlist_lock::filter_reorder` before anything is
  formatted and answers -1 with no undo step; mdplay draws no arrow and the status bar says "This
  playlist is locked: foobar2000 does not let it be sorted." until the next press or structural
  playlist change. No beep (tests are silent).
- **The header's menu** (right press and release on it): Sort by <column>, Sort by <column>,
  descending, and Group by (D-059). mdplay's own menu on `ctx`, as the tabs' and the toolbar's are;
  it acts on no selection, so a selection or playlist event leaves it open.
- **Not done:** selection-only sort (not asked for); column widths dragged on the header and column
  order. They would take a column model with an id per column and a stored width and order (the
  view text of D-059 is where they would go: `columns <ids>`, `width <id> <px>`), a divider hit and
  drag on the header with the resize cursor, `columns::spans` taking stored widths over the shipped
  ones, and the mockup's fork following; no new ABI.

Why: D-008, foobar2000 sorts its own playlist, with its own undo; D-017's fixed model already has
the names. A header the same height as the tab strip's rhythm, in the chips' size, reads as part of
the list rather than a second toolbar.

Would overturn it: the owner wanting Default UI's descending-first columns, a sort that keeps the
selection only, or the header drawn some other way once they have looked at it.

## D-059. Grouping presets, chosen from the header's menu and the layout menu, stored in their own key

**2026-11-28.** Replaces D-018's one fixed group script with a choice; D-018's build (the shim's
starts, the 2000-item threshold, the worker, the generation counter, `group_fsm`) is unchanged and
takes whichever script the view asks with.

- **What:** `playlist::view::Grouping`, Default UI's presets: None; Artist / album (the default);
  Album `[%album%]`; Artist `[%album artist%]`; Directory
  `$if($strcmp($left(%_path_raw%,4),file),$directory_path(%path%))` (only a local file, whose raw
  path is `file://` or `file-relative://`, has one; a stream has none). No script holds an
  unquoted `//`: foobar2000 2.26 reads it as the start of a comment inside a bracket or a
  function's arguments (not after a space at the top level: `%title% // %artist%` formats whole),
  and a first `$strstr(%path%,://)` was cut there, so every key formatted empty; checked in the
  testbed, where `$strstr(%path%,'://')` (quoted) answers and `%path%` is the plain file path. Date `[%date%]`. Artist /
  album is D-018's `Artist - [date] Album` written so a missing part gives no `?` and no dangling
  dash: `[%album artist%]$if($and(%album artist%,%album%), - )$if(%album%,['['%date%']' ]%album%)`.
  None asks the shim for no groups at all: the flat list, no cover column.
- **Where it is chosen:** the header's menu (Group by, the one in use checked) and the layout
  menu on the playlist's pane in Layout Editing Mode (Group by, after Remove). The layout menu's
  choice is the view's, not the layout's: no undo step is recorded for it.
- **Stored:** in a new `cfg_string` of its own (`guid_cfg_view`), as the shared settings text
  `mdplay-view 1` / `group <key>` (`none`, `artist-album`, `album`, `artist`, `directory`,
  `date`), through the new `mdp_host_view_get` and `mdp_host_view_set`; unknown keys are kept and
  written back, anything unreadable is the default. Read once in `App::new` before the first load,
  so a start builds the groups once, by the chosen key. One per mdplay instance (one profile); not
  per playlist and not in the look, so a look file never carries it.
- **On a change:** the header texts are dropped (the covers stay, cached by key), the groups are
  asked for again; the shim sees another script, invalidates and builds, on the worker above 2000
  items, and the rows are drawn flat until that build's groups arrive (never the old key's headers).
  Measured at 20 000 items on the worker: Artist / album 17.6–20.8 ms, Album 5.1–7.7, Artist 6.5,
  Directory 30.1–32.1, Date 4.5–5.1.
- **The text:** read one byte past its 4096-byte limit, so a longer stored text is refused whole
  (the default) rather than read cut; a `group` value this version does not know is written back as
  it came until a grouping is chosen here.

Why: the owner asked for "categories"; Default UI's are presets of one script each, and the build
D-018 measured already takes a script. A key of its own keeps the view's choices apart from the
look, the layout and the placement, as those are kept apart from each other (D-015, D-024).

Would overturn it: a grouping per playlist, a script typed by the user (then the menu gains an
editor and the text a `script` key), or collapsible groups (D-018's own named overturn).

## D-060. A group whose key is empty has no header; the track number column shows nothing when there is none

**2026-11-28.** The owner's radio playlist of internet streams showed an empty header band (a
header with no text) and `?` in Track no. Of the two ways the brief offered (one header with a
fallback text, or no header for an empty key) this takes the second.

- **What:** the shim keys an empty formatted text as the blank key 0, exactly and only then
  (`group_key_value`; a text whose hash is 0 is moved to 1), and answers with the starts one byte
  per group, 1 where the key is blank (`mdp_host_pl_groups` gained a `uint8_t* blank`). The row map
  (`RowMap::with_blanks`) draws a blank group with no header row and no pad rows, its items right
  after the rows before it; a map whose every group is blank is the flat view, so a playlist of
  streams has no headers and no cover column. A blank group asks for no header text and no cover.
  The presets' scripts (D-059) put every field in brackets or under `$if`, so an untagged item
  formats empty rather than `?` and falls into a blank group.
- **Track no** is `$if(%tracknumber%,[%discnumber%.]%tracknumber%)` (`columns::TRACK`): nothing
  for an item with no track number, where Default UI's stock `[%discnumber%.]%tracknumber%` shows
  `?`.

Why: a fallback text ("?", "(no album)", the folder) would put a band over every run of streams
that says nothing the rows do not; a flat run reads as the radio list it is. Exact emptiness (not
a hash compared with the empty string's) cannot merge a real album into the blank runs.

Would overturn it: the owner wanting a header over untagged runs after all (then a fallback text,
`$if2(<key>,<fallback>)`, and `blank` is ignored), or a stream's own info (its station name) wanted
as its group.

## D-062. The order dropdown and the ☰ menu close when the window loses activation

**2026-11-28.** Closes STATE's "the order dropdown and main menu stay open on focus loss".
`close_popups_on_deactivate` (WM_ACTIVATE with WA_INACTIVE, WM_CANCELMODE, WM_ENTERSIZEMOVE, a
frame press, a press in a hosted element) now closes the toolbar's own menu too, as it already
closed foobar2000's menus (the playlist's, the menu bar's), the palette and the layout menu.
Nothing is chosen. Why: a menu left open over a window that no longer has the keyboard takes the
next click back as a choice, and every other popup already went. Tests: the dropdown and the ☰
menu each closed by a deactivation with nothing queued (each fails with the close taken out).

Would change it: nothing known; Windows' own menus do the same.

## D-063. A radio item shows a dot, not a check

**2026-11-28.** Closes "radio items show a check". foobar2000's rows carry `flag_radiochecked`
(`MDP_CTX_RADIO`), which `ctxmenu::Node` now keeps (`radio`); a checked radio row, and the active
playback order in the toolbar's dropdown, the chosen grouping of D-059's Group by menu and the
saved layout shown in D-070's Layouts menu, show `ctxmenu::RADIO_DOT`, a filled dot about 6 px
across, instead of the check mark, which stays the mark of a toggle. The shared menu has no radio
mark (01d2213: `Item` has `checked` and `icon` only), so the dot is the item's icon
(`ctxmenu::radio`): it is drawn in the icons' colour (muted), not the check's accent, and in a
level that also has a checked toggle it sits in the icons' column after the checks' column. Not
`checked`: a radio item reserves no check column of its own. Why not a change in the toolkit:
the brief forbade editing it; a `radio` flag on `menu::Item`, drawn in the mark's column and
colour, is the toolkit's to add: requested of the toolkit, 2026-11-28. The existing test
`flags_make_disabled_and_checked_items` changed its input: its checked row had `radio` set too,
which now draws the dot; the flag was taken off so it still tests a checked toggle's mark, and
the radio row has its own test (`a_checked_radio_item_shows_the_dot_not_the_check`). D-070's
`the_banner_saves_the_layout_under_a_name_typed` asserted the saved layout's check; it now asserts
the dot and no check. The main menu's Panes (D-071) and Lock dividers (D-072) are toggles and keep
the check (`the_panes_and_lock_dividers_are_toggles_with_a_check_not_a_dot`).

Would change it: the toolkit's menu gaining a radio mark; mdplay then uses it.

## D-064. Tooltips: the toolbar's icon buttons, and names and cells the window cuts off

**2026-11-28.** Closes Phase 1's "no tooltips". Built on the shared `tooltip::Tooltip` (timing)
and `overlay::Bubble::tip` (the bubble), drawn by mdplay last in the frame; no `tooltips_class32`.
What has a tip: each toolbar button (its menu name: Stop, Play/Pause or Play, Pause, Previous,
Next, Random) and ☰ ("Menu"); a playlist tab or manager row whose name is cut, or a tab running
past its strip; a layout tab stack's tab whose title is cut; a column name D-058's header cuts
(`Playlist::cut_head_at`); a playlist cell its column cuts (`Playlist::cut_cell_at`, the column
geometry the header and the rows share); a side of the status bar whose text D-074's segments
cut (`status::cut_at`, the paint's own split). Each check is the measure and `columns::text_x` or
split its paint uses. The bubble is the toolkit's one line, at most the window's width: a status
text longer than the window is elided in it too, so a status tip helps where the right side's
segments cut the left. The order field,
the volume and the banner's buttons (Layouts included) show their text and have none; the Panes
menu (a popup) and the banner's name question (Layout Editing Mode) show no tips. The wait is the system's hover time
(`SPI_GETMOUSEHOVERTIME`, 400 ms where unread), counted from the pointer coming to rest on the
control (`hover_at`); a neighbour's tip shows at once while one shows; a press (any button) hides
it and the pressed control shows none until the pointer has left it; a key, the wheel, leaving the
window, deactivation, a popup or dialog, a held button, a rename, a drag and Layout Editing Mode
hide it. A tip that shows stays while the pointer moves within its control, as Windows' do, and
goes the moment it leaves (the brief's "gone on move" read as leaving the control). Timer: one
one-shot (`TIP_ID`, the window's fourth) armed by `sync_tip` only while a tip waits, moved when
the wait starts again, killed when nothing waits; a tip that shows and a pointer at rest arm
nothing (D-011); `tip_change` decides arm, move or kill. Showing or hiding repaints the window
once. A shown tip is cut out of the hosted elements' windows as a menu is (`popup_cuts`, from the
bubble drawn at the last full paint), and while one shows neither the spectrum's pane nor the seek
bar's row paints alone, which would draw over it. foobar2000 moving or renaming what a tip names
hides it: a new track (the view may follow), a stop, a playlist or the playlists changing, the
groups landing; so do a resize and the view brought to the playing row. The time, the art, the
selection and dynamic info leave it. The hover time is read again on `WM_SETTINGCHANGE`, keeping a
tip that waits or shows. A move over a tab or a manager row
measures its name (a cell uses the width the paint cached); a tip that waits or shows is not
measured again while the pointer stays on its control.

Why the shared pieces: they keep Windows' rules (`docs/CATALOGUE.md`'s `tooltip` row) and the
look of the toolkit's other apps. Would change it: the owner wanting tips on more (the order
field, the seek bar's time, the caption buttons, which Windows hit-tests as non-client) or none
on cells; a fade (`Bubble::draw_presence`), left out to keep a tip one paint.

## D-065. The tab strips by keyboard

**2026-11-28.** Closes "tabs are mouse-only". Tab and Shift+Tab move the keyboard between the
playlist view, the playlists' strip (when it shows) and each tab stack of the layout, in the
tree's order, round at the ends; on a strip Left and Right (no modifier) switch to the previous and
next tab and stop at the ends, Home and End go to the first and last (shared
`segments::selector_key`, as a Windows tab strip), Escape gives the keyboard back to the view, Tab
and every Ctrl or Alt chord are left as they are (the keyboard stays on the strip, the chord goes
to foobar2000's shortcuts), and any other key gives the keyboard back and goes on to the view (Down
moves the list, Shift+Right extends its selection). Ctrl+Tab and Ctrl+Shift+Tab switch the tabs of
the strip the keyboard is on, the playlists' from the view, round at the ends as Ctrl+Tab goes round
a Windows property sheet (the one place mdplay wraps where the toolkit's selector does not). A playlist is
switched through foobar2000 (`PlsActivate`), a stack's tab in the layout, saved as a click saves
it. The shared `focus::Focus` keeps which strip has the keyboard; its ring
(`focus::draw_ring`, the accent) is drawn on the strip's active tab only after a key, and a press
(left, right, middle, double, or in a hosted element) puts the keyboard back on the view and hides
it. A key that moves the keyboard to
the view gives the list its keys (`playlist_keys`), as a click on it does.

foobar2000's own shortcuts come first: Tab and Ctrl+Tab go through `key_unclaimed`, after
`mdp_host_key`, so a user's binding on either is foobar2000's and mdplay does nothing (the Ctrl+Shift+P
rule, D-038). foobar2000 2.x binds neither by default as far as known; not confirmed in the testbed
(a posted modifier is not seen by its `GetKeyState`). Nothing while editing the layout or during a
rename; a Tab or Ctrl+Tab pressed with a popup open (☰, the order dropdown, a context or playlists
menu) only closes it (`popup_at_key`, set by `key_down` for the key `key_unclaimed` then sees). A held Tab does not repeat (the key's repeats are swallowed, as for
every key mdplay takes from `key_unclaimed`).

D-058's column header is part of the playlist view, not a Tab stop of its own: sorting is a click
or its menu, and a stop that only sorted would be one more Tab on the way to the stacks. The status
bar's segments take no keyboard either.

Would change it: the owner wanting the strips out of the Tab order, a keyboard sort, or Ctrl+Tab bound to
foobar2000's own command; a focus ring on the playlist view itself (it has its focus frame).

## D-066. `hide` keeps minimizing: hiding to the notification area needs a tray icon mdplay has not

**2026-11-28.** Phase 1's "`hide` minimizes" looked into. The SDK's `user_interface::hide` and
`ui_control::hide` say "Minimizes/hides main app window"; the core keeps no notification-area
setting of its own: the tray icon and "minimize to notification area" belong to the UI module
(Default UI's; Columns UI has its own). Hiding the window with no icon to bring it back from would
lose it, so `hide` stays `SW_MINIMIZE`, which the SDK allows. A tray icon is a feature of its own
(the toolkit's `tray`: its own hidden window and thread, a cost at start and at rest to measure),
not this fix; the item stops here and stays open in STATE as "no tray icon".

Would change it: the owner asking for a tray icon; `hide` then hides to it when that is on.

## D-070. Saved layouts, and a layout exported to a file and imported from one

**2026-11-28.** Changes D-015's "exporting and importing the text as a file is dropped for now",
and the part of D-014 that says the format has one version. The store does not change: the layout
is still its own `cfg_string`, read at start and written on a finished change (D-015). What is new:

- **Saved layouts** (Columns UI's layout presets): named snapshots of the layout text in a second
  `cfg_string` of their own (GUID `3E9D5A71-2C84-4F1B-B6E0-8A47D19C2F65`, `mdp_host_layout_presets_get`
  / `_set`), `layout/presets.rs`. The text is `mdplay-layouts 1`, then a `preset <name>` line before
  each layout text; names are trimmed, 1 to 64 characters, no control character, unique; at most 32.
  The parser refuses anything else whole, without a path that can panic, and the window starts with
  none. They are reached in Layout Editing Mode from a **Layouts** button in the banner: each saved
  layout (checked when the layout shown is exactly it), Save as..., Rename, Delete, Export...,
  Import..., Panes. Switching to one is one undo step and saves it as the layout; a preset is a
  snapshot and changes only when it is saved again (Save as with its name, the button then saying
  Replace). Save as and Rename ask for the name in the banner with the shared field wired whole
  (`FieldInput`); Delete asks first and cannot be undone. A refusal (a bad name, a name taken, the
  list full) is said in the banner with the field kept.
- **The layout file**: Export writes the layout's own text (D-014's format) to a `.mdlayout` file,
  Import reads one (at most 64 KiB, UTF-8, a byte order mark dropped) and installs it as one undo
  step. A file that does not read is refused plainly in the banner and nothing changes. The file is
  picked in Windows' common item dialog (`IFileOpenDialog` / `IFileSaveDialog`,
  `mdp_host_layout_file_dialog`), modal over foobar2000, shown with no borrow of the app.
- **Version 2 of the text**: version 1 with options before the tree, `(locked)` and
  `(hidden id ...)` (D-071, D-072), at least one, each once. A tree without options is still
  written as version 1, byte for byte as before, so existing texts, undo steps and presets keep
  their bytes; a version 2 text with no option is refused.

Why: the gap analysis's row 9; a layout to carry to another machine or keep aside is the case D-015
named as what would bring the file back. Snapshots rather than live presets, so an undo of a switch
never writes one preset's tree into another. The common item dialog because the brief asked for it;
the look file (D-042) keeps its older dialog.

Not done: the right-click layout menu has no Layouts submenu (its rows are pinned by existing
tests and the banner holds it); no switching outside the mode (there is no undo there); a preset
named after the layout shown is not tracked when the layout then changes (the check goes).

Would change it: the owner wanting presets that follow their edits (Columns UI's way), or switching
from the main menu.

## D-071. A pane hidden from the main menu, the tree kept

**2026-11-28.** The main menu has **Panes** (after Command palette, so the existing rows keep their
places): a menu hung from the menu button with one checked row per element of the tree and Lock
dividers. Unchecking a row hides that pane without editing the tree: the element's id goes in the
layout's `hidden` list, written in the text (D-070's version 2), so it is remembered across a
restart and in saved layouts and files. The tree is drawn without it (`Layout::root` is the pruned
tree, and every solve and walk uses it); a split gives its share to the others and keeps its own
fraction for when it shows again; a stack shows its other tabs (the first shown when the active one
is hidden). Divider drags and tab clicks on the drawn tree map back onto the whole one
(`set_boundary_shown`, `set_active_shown`); edits still work on the whole tree and keep the hidden
ids it still holds. The last pane shown cannot be hidden; an edit that would leave only hidden panes
shows them all. Out of Layout Editing Mode a toggle is saved as it is; in the mode it is an undo
step. Hidden panes stay hidden while editing (shown again from the same menu). A hidden pane
that hosts a Default UI element (D-039) is no longer in the drawn tree, so the element is
destroyed (after its configuration is saved, as for a removed pane) and made again from that
configuration when the pane is shown; an element in a stack's inactive tab that is not hidden is
kept as before. A layout text of version 2 (anything hidden or locked) is refused by a build from
before D-070, which then draws the shipped layout: going back to an older mdplay loses the layout,
not foobar2000's configuration of it.

Why: the gap analysis's row 10, Default UI's show and hide; a list keeps `Slot` unchanged and the
paths of the drawn tree mappable child by child.

Would change it: the owner wanting hidden panes drawn while editing, or a pane collapsed to its edge
rather than hidden.

## D-072. Locked dividers

**2026-11-28.** A per-layout option, `(locked)` in the text, toggled by Lock dividers in the Panes
menu (and in the Layouts menu's Panes). While locked, outside Layout Editing Mode a divider neither
lights, nor shows a resize cursor, nor moves; in the mode it moves as ever. Nothing is drawn for
it, so it has no shot.

Why: the gap analysis's row 10 (Columns UI and Default UI lock their splitters).

Would change it: the owner wanting a mark on a locked divider, or a lock per divider.

## D-074. Status segments come from events, and large duration totals do not run on the UI thread

**2026-11-28.** Extends the fixed playback line, without changing the window title, playlist
view or the grouping index (D-018). The status bar shows the same playback script by default,
and to its right the count and duration of two or more selected items, otherwise the playlist.
Missing or invalid durations do not contribute. A pending calculation displays its new count
without the old duration. A playlist lock and Stop after current get text marks; non-default
playback order gets one only if it is not already in the toolbar. foobar2000's menu hint still
replaces the whole bar while active.

Look saves the playback, summary and indicator switches and a bounded, single-line foobar2000
title-format script. Empty means the default and a script foobar cannot evaluate falls back to
it. Older looks keep all three segments on. The track is updated by playback events, including
foobar2000's time event, never by adding a timer.

The SDK supplies the count and a handle snapshot for the visible scope. The shim remembers only
the whole-playlist and selected totals, versioned separately, so selecting does not discard the
whole total. Up to 256 items are summed on the change event; larger sums go to a single
below-normal worker, with a main-thread completion event. A stale result cannot overwrite a
newer scope or version; the completion asks for the current total if it changed meanwhile. The
status bar's paint and existing seek timer neither scan nor ask the host for lengths.
Lock changes use the existing playlist-list event; Stop after current uses the SDK
configuration notification.

Would overturn it: an owner preference for other defaults or an SDK bulk duration facility
that can answer faster without adding work to the paint path.

## D-075. Save a changed picker draft on an outside click, even from incomplete hex

**2026-11-28.** Changes the outside-click rule in D-056 at the owner's request. When the
Custom row is not a colour, an outside click keeps its text if the draft still matches the
opening grey. A different draft is saved as Custom, just as it is from a valid opening hex.
Apply, Enter, Cancel and Escape keep their D-056 behaviour.

## D-076. The Album art and Now playing panes are mdplay's own; the art column and the pane's track are settings in the look

**2026-11-28.** The default layout's `album-art` and `now-playing` slots were blank cards with a name
(`ui.rs` `element` drew every id but the playlist, the playlists and the spectrum as `panel`). They
are now drawn by mdplay (`ui/panes.rs`), in the prototype's `.art` and `.np` shapes:

- **Album art**: the cover fitted (not cropped) and centred in a square 16 px in at the pane's top,
  its corners the look's plus 2 and the prototype's shadow (`0 4px 16px 60%, 0 1px 3px 40%`), the
  album (14 px semibold) and its artist (12.5 px, muted) under it when there is room. A track with
  no cover: the square is a plain field with a faint note. No track (stopped, nothing focused): the
  note and "No track". The pane keeps the bars' tone, so the backdrop still frosts it (D-034).
- **Which track**: the playing one, else the active playlist's focused one while stopped (Default
  UI's album art default), or the focused one always. The choice is in the pane's right-click menu
  and in the layout menu ("Album art shows"), saved in the look as `art-pane playing|selection`.
- **Now playing**: the playing track's cover (110 px, the look's corners plus 1, `0 3px 12px 60%`),
  then its title (17 px semibold), artist (13), album with date and genre (12, muted), the stream
  (codec, bitrate, rate, channels) and the time with its place on the album (12, muted). Stopped:
  a note, "Nothing playing". A pane too small for the cover drops it; lines that do not fit are
  left out from the bottom.
- **What is read, and when.** Two title-format scripts against the playing track and two against
  the focused item, read on foobar2000's events only (a new track, a stop, a pause, a selection or
  focus change, a tag write), and only for a pane that shows; a hidden one reads when its tab comes
  forward. The moving lines are read again on foobar2000's once-a-second `MDP_EV_TIME`, only while
  the pane shows and a track plays. Nothing has a timer: stopped, paused or hidden costs nothing.
- **The cover** comes from the shim's art worker (D-021's fetch, decode and queue) through
  `mdp_host_art_request_track(which, size)`: `MDP_ART_PLAYING` (`playback_control::get_now_playing`)
  or `MDP_ART_FOCUS` (the active playlist's focus item), answered with `mdp_host_art_take` like any
  job. It is asked at the pane's size, rounded up to 64 device px steps (at most 512), so a pane
  being resized asks a few times, not at every pixel; a smaller pane draws the larger cover scaled
  down. While a new track's cover is on its way the last one stays; an answer for a track no longer
  shown is dropped. One cover at most per track is held (the pane's, up to 1 MiB at 512 px).
- **The cover accent** (D-025) falls back to the playing track's cover when the art column has none
  to give (hidden, a flat view, the playing album off its groups): D-025's "would overturn it" (the
  accent wanted in the flat view) is met. With neither pane showing it, a 64 px cover is asked for
  the accent alone.
- **The art column's setting** (D-021's "would overturn it"): the layout menu on the playlist's pane
  has "Album art column" with Hidden, Small (64 px), Medium (88, the default) and Large (128). It is
  the look's `art-column off|<32..256>`, so a look file may set any size in that range. A new size
  maps the groups again (the pad rows follow the column's height) and asks the covers again.

Why in the look: it is where the toolbar's items already are (D-045), it is saved at once, a look
file carries it, and the layout text belongs to the presets work. The menus are the layout menu's
and the pane's own because the brief asks for the layout menu and Default UI's art element has the
choice in its own menu.

Would change it: the owner, looking at it; scripts the user can set (they are constants today; the
look file would be their place); the pane following foobar2000's selection anywhere
(`ui_selection_manager`) rather than the active playlist's focus.

## D-077. A cover changed on disk shows on the next play of its track or when mdplay is activated again

**2026-11-28.** Replaces D-021's "a cover changed on disk shows after a restart". foobar2000 tells
no one when a picture file beside the music changes (an embedded one comes with a tag write, but the
column is keyed by album and would not ask). Polling or a folder watcher would cost at idle, so
neither is used. Instead:

- a new track (`MDP_EV_NEW_TRACK`, Repeat (track) included) asks for its cover again, even from the
  same file: the panes and the accent show a changed one with the next play;
- the window gaining the keyboard (`WM_ACTIVATE`, a change from inactive only) asks again for the
  panes' covers and marks every cover the art column holds stale: each is drawn as it is and asked
  again when it is next on screen (at most 8 a load, D-021). A cover removed from disk becomes "no
  art", and its bytes go back to the cache's count (they did not before: a `Missing` replacing an
  `Art` kept its bytes counted).

Nothing runs while mdplay stays in the foreground and nothing plays: a cover changed then shows at
the next activation or play. The accent is read again only when the playing album changes (D-025),
so a changed cover's accent waits for that.

Would change it: a foobar2000 notification for art (none in the SDK 2026-10-01 that mdplay could
use without polling), or the owner wanting a "Reload covers" command.

## D-078. A cover smaller than its square is scaled up

**2026-11-28.** `art::fit` never enlarges, and the art column drew a cover under 88 px at its own
size, centred (D-021's text described it; no decision said it was wanted, and Default UI scales a
small cover up). The column and both panes now draw a cover with `art::contain`: the largest size
keeping its aspect, up or down. The thumbnail asked of the worker is still never enlarged (the shim's
answer is at most the picture's own size), so the scale-up happens at paint time with the shared
`Painter::image` / `Bitmap::image`, which mix neighbours when enlarging.

Would change it: the owner preferring a small cover kept sharp at its own size.

## D-079. The panes after their review: one picture per pane, nothing held unseen, fewer re-reads

**2026-11-28.** Corrects D-076 (its memory figure and how a cover is held) and D-077 (when an
activation re-reads); both stand otherwise. From an Opus review of ecc39ce.

- **A pane coming back into view reads its track.** A hidden Album art pane marks its subject,
  key and caption stale, as a hidden Now playing pane marks its text; the load that follows the
  pane showing again (a tab, a paste, a new tree) reads them. It showed "No track" before.
- **A smaller, older answer never replaces a larger cover** of the same track (the worker runs the
  newest job first, so while a pane grows the older, smaller job can answer last), unless it
  answers a re-read.
- **One picture per pane, nothing held unseen.** D-076 said "up to 1 MiB at 512 px"; the build
  held the decoded pixels, a copy of them in the Album art pane's `Picture`, that picture prepared
  at its drawn size, and the same three for the Now playing pane at the art pane's size: about
  4 MiB at 512 px. Now each pane has its own cover asked at its own size (the Now playing pane's
  110 px is 128 device px at 100%), held once, inside the shared `Picture` (its source and one
  prepared size); the accent is read when the answer arrives, so no pixels are kept for it. A
  pane that does not show lets its pixels go (its accent stays); the accent alone asks a 64 px
  cover and keeps none. So: the art pane's cover up to 2 MiB at 512 px (source and prepared), the
  Now playing pane's about 0.1 MiB at 100%, nothing for a hidden pane.
- **The art column's cache is sized to the column**: at least 4 MiB, and room for the albums on
  screen plus three at the column's device size (a 256 px column at 200% is 1 MiB a cover).
- **An activation re-reads only after 5 s away** (`AWAY_REREAD`): an Alt+Tab there and back reads
  nothing; the window's creation is no activation (it has no time away). A re-read asked while
  the track's job is on its way asks nothing more. An answer with the same pixels as the cover
  held (a pane's by a sum of its bytes, the column's by its bytes) installs nothing and repaints
  nothing.
- **Minimized or hidden, the time's event reads nothing for the Now playing pane** and marks it
  stale; it is read when the window shows again.
- **The cover kept while the next one comes is the same album's only**; another album shows the
  empty square until its answer. The panes' track key now starts with the album
  (`[%album artist%]|[%album%]`), and the pane's accent is keyed by it, so the accent is read again
  only when the album changes (D-077's rule, now true of the panes too). No 64 px accent job is
  asked while the column's own cover of the playing album is on its way.
- **No network.** foobar2000's album art lookup for a path that is not local could reach the
  network (a stream's folder is a URL). The shim now answers "no art" at once for any path
  `filesystem::g_is_remote_or_unrecognized` calls remote or does not recognise, for the column
  and the panes alike, so mdplay asks for nothing that leaves the machine.

Would change it: the owner wanting covers re-read on every activation; a cheaper way to know a
file changed (its time stamp read by the shim) if a re-read after 5 s away proves too costly.

## D-100. A tab holds a whole sub-layout; the layout text is version 3 only when it needs to be

**2026-11-29.** Replaces D-014's "only slots go in a stack" (the tab stack of D-022). The owner's
own Default UI layout has a Playlists tab holding Playlist Manager over a WebView2, which mdplay
could not say. A stack's tab now holds any node: `Tab { name, node }`. A path steps into a split by
child and into a stack by tab; a solve carries the active tab's node solved in its content, so
painting, dividers, tab hits, hosted elements, the spectrum and the chips all go on into it.
Layout Editing Mode makes one from the layout menu of a pane that is a tab's whole content ("Split
inside the tab", then a side and an element); after that its panes are edited, moved and removed
like any other, and emptying it back to one pane leaves the tab holding that pane. A tab holding a
sub-layout is not dragged as a whole (its tab has no handle): moving a whole sub-layout is not
offered.

The text is written in the lowest version that says the tree: version 1 or 2 byte for byte as
before, version 3 only for a tab holding a sub-layout, a named tab (D-103) or a file's settings
(D-102). Versions 1 and 2 refuse what only version 3 says. An older mdplay refuses a version 3 text
(as builds before D-070 refuse version 2) and draws its shipped layout; it keeps the stored text
until something there is changed and saved.

Would change it: the owner wanting a whole tab dragged elsewhere, or a tab holding something
other than one node.

## D-101. More than one instance of a hosted element, each with its own settings

**2026-11-29.** Changes D-039's "one slot and one saved configuration per element GUID". A slot id
`dui.<guid>.N` (N from 2 to 99) is instance N of the element; the old `dui.<guid>` is instance 1, so
every saved layout and every saved configuration keeps loading as it was. The layout menu lists
every foobar2000 element, an element already in the layout added as its next free instance; its
tab and chip read "<name> N". mdplay's own elements stay one each.

The shim makes instance 1 with `mdp_host_dui_create` as before and the others with
`mdp_host_dui_create_instance`, each from its own saved configuration. Instance 1's stay in the
first `cfg_blob` as "MDE1", written exactly as before; instances 2 and up go in a second blob
(GUID `9B1D4E27-6C3A-4F85-B2E9-7A0C5D8F1E63`) as "MDE2", whose record also carries the instance
(pure.h, tested in `pure_test`). A build before D-101 reads and writes the first blob unchanged and
never sees the second.

Would change it: an element that cannot live twice in one window (none seen; Default UI allows any
element several times), or a need for more than 99.

## D-102. A layout file carries each hosted element's settings

**2026-11-29.** Extends D-070's layout file. Export writes, before the tree, a `(settings id hex)`
line per hosted element: its `ui_element_config` bytes as it would start from now
(`mdp_host_dui_config_get`: a live instance saved first, else its saved configuration). Import reads
them (`Layout::parse_file`), closes each live instance the file names (saving it), replaces its
saved configuration (`mdp_host_dui_config_set`) and lets the next sync make it again; a file with
the layout already shown still restores the settings, and says so. So an import brings back which
page each foo_webview2 shows, ReFacets' facets, and so on.

Bounded and refused cleanly: an element's settings at most 64 KiB, the file at most 1 MiB (it was
64 KiB; the stored layout text keeps its 64 KiB and never holds settings), hex of even length, each
id once and held by the tree; anything else refuses the whole file with the banner's note, parsed
with no path that can panic. Saved layouts (D-070) and the stored text carry no settings: switching
saved layouts leaves each instance's settings as they are, and an undo of an import brings the tree
back but not the settings.

Would change it: saved layouts that should each keep their own element settings (they would need a
store per preset), or an element whose settings outgrow 64 KiB.

## D-103. Tabs named by the owner

**2026-11-29.** A tab may have a name of the owner's: `(tab "name" node)` in version 3, 1 to 64
characters, no control character, trimmed, in double quotes with `"` and `\` escaped. Without one a
tab shows its element's name, or its sub-layout's first element's (mdplay's default, as before).
Layout Editing Mode's layout menu has "Rename tab..." (the banner's name field, one undo step; an
empty name gives the default back) and "Default tab name" on any pane inside a tab; the innermost
tab holding the pane is the one named. A stack collapsed to one tab by an edit loses the name with
the strip.

Would change it: renaming by a double click on the tab, as Default UI's tab container does not
offer either.

## D-104. An empty element

**2026-11-29.** `empty` is in mdplay's catalog: a pane that shows nothing, its chip and tab reading
"Empty", as Default UI's Empty UI Element. Any number may be in a tree (`empty`, `empty.2`, ... up
to 99), so it is always offered in the layout menu's lists; the menu items that place an element
are therefore no longer disabled when every other element of mdplay's is in use. Version 1 texts
can name it, so an older mdplay draws it as a placeholder named "empty".

Would change it: the owner wanting a placeholder that says what to put there.

## D-105. No equivalent of Default UI's Toolbar Header

**2026-11-29.** The owner's Default UI layout wraps its main column (the playlist, the waveform
minibar, the visualiser page) in a "Toolbar Header" container, a third-party element that puts a
toolbar strip over the element it holds. mdplay has its own toolbar row over the whole layout,
which the owner arranges (D-045), and anything else wanted over a column is a vertical split with
that element on top. So no container is built: an imported Default UI layout puts what the header
held in its place, and the header's own strip is dropped.

Would change it: the owner wanting a foobar2000 toolbar element inside one column only, which a
split with that element hosted on top would then answer.

## D-106. Element settings: kept only once an element took them, a store never wiped, a bound said

**2026-11-29.** Changes D-101 and D-102 after their review.

- **An import stores nothing before the element was made with it.** D-102 replaced an instance's
  saved settings (`mdp_host_dui_config_set`) before the element ever read them, so an element that
  crashes on bad bytes (an access violation is not caught) would crash every later start.
  `_config_set` is gone. An import hands each element's bytes to the window (`Hosted::import`),
  which closes it and gives them to `mdp_host_dui_create_with` at the next sync, for that one
  making: tried first, then the instance's saved settings, then its default (pure.h's
  `dui_create_order`). They become its saved settings only once `instantiate` returned with them
  (`dui_store_made`). Settings for an element foobar2000 does not list are left out, and the
  banner says how many.
- **A store that could not be read is never written.** Both blobs were rewritten on every save, so
  an "MDE2" that failed to parse once was written back empty at the next. `dui_store` keeps a
  read-failed flag per store; a failed one is left in foobar2000's configuration as it is (the
  console says so at the read).
- **No record dropped unseen, none left for good.** A store already holding 256 records refuses a
  new one, and the console says whose settings were not saved. Records of instances past the first
  that neither the layout nor a saved layout names are forgotten where no undo can bring the
  instance back: leaving Layout Editing Mode, an import or a deleted saved layout outside it
  (`mdp_host_dui_config_prune`; a live instance is kept). Instance 1's records stay as they always
  have: an element added back starts as it was left.
- **A new instance starts from its element's default.** `fresh_id` gives a new instance the lowest
  free number, which may be a deleted one's; adding it now forgets that number's saved settings
  first (`mdp_host_dui_config_drop`, after closing a deleted one not yet closed).

The store's rules are pure.h's (`dui_store_*`), checked in `pure_test`; the fake host keeps each
live instance's settings and saves them when it closes or is read, as the shim does.

Would change it: an element that should keep a deleted instance's settings for a later one, or a
need for more than 256 elements' settings.

## D-107. A tab command names the tab clicked; a layout text is tokenized only so far

**2026-11-29.** Changes D-103 and D-102.

- "Rename tab..." and "Default tab name" named the innermost tab holding the pane, so a tab holding
  a sub-layout (D-100), opened from its own strip, renamed its first element's tab and could never
  be named itself. The layout menu now keeps the tab it was opened on (`Layout::tab_full` maps the
  drawn hit to the whole tree), and the commands name that tab
  (`set_tab_name_at`, `Ask::TabName(path, index)`). Opened on a pane's body, they still name the
  pane's innermost tab.
- A 1 MiB import of `(` became a million tokens (some 24 MiB) before the node limit applied. The
  tokenizer stops past `MAX_TOKENS` (32 per node of `MAX_NODES`, far over what the largest layout
  with every option and settings line takes) and the text is refused.

Would change it: a tab renamed by a double click on it, which would name the clicked tab the same
way.

## D-085. The playlist's editing keys: foobar2000's shortcuts first, then Default UI's own

**2026-11-29.** Gap analysis batch A, goals 1 and 3. Checked first in the testbed (foobar2000
2.26, a fresh profile, mdplay at 96e7af9): foobar2000's default keyboard shortcuts bind none of
the playlist's editing keys. The menus mdplay draws show each command's shortcut, and Edit >
Undo, Redo, Select all, Selection > Remove and Crop, and the playlist menu's Add to playback queue,
Copy, Copy name and Collect (the last three in the Shift menu) show none (File's Ctrl+O, Ctrl+U,
Ctrl+N, Ctrl+S, Ctrl+P and Edit's Ctrl+F do). A posted bare Delete removed nothing. The Ctrl chords
could not be posted (the shortcut manager reads `GetKeyState`), so what Ctrl+Z, Y, A, X, C, V and Q
did is read from those menus: nothing. Default UI's own list does these itself (libPPUI's
`CListControlWithSelection::OnKeyDown`: Delete, Ctrl+A), and its playlist menu, read off a Default
UI instance on a hidden desktop, starts Play / Remove, Crop, Sort... / Cut Ctrl+X, Copy Ctrl+C.

- **What:** with the list keys (the playlist pressed), no popup open at the key and nothing held
  (a row or tab drag, a rename, Layout Editing Mode), a bare Delete removes the selection; Ctrl+X
  cuts, Ctrl+C copies, Ctrl+V pastes, Ctrl+A selects all (the focus stays), Ctrl+Z and Ctrl+Y undo
  and redo. Each only after foobar2000's shortcut manager passed on the key, so a shortcut the user
  binds to one of them runs instead. Ctrl+Q is not bound: neither Default UI nor foobar2000 binds it.
- **Through foobar2000:** removal is `playlist_undo_backup` and `playlist_remove_selection` (one
  undo step); undo and redo are the playlist's own; Select all is one selection call. The clipboard
  is foobar2000's own data object (`ole_interaction::create_dataobject` of the selected handles,
  `OleSetClipboard`), what Default UI's and Columns UI's Copy put there, so items go between
  playlists, other UIs and Explorer; it is not flushed (no file is read for it). A cut checks the
  lock first, copies, then removes as one undo step. A paste reads `OleGetClipboard` through
  `ole_interaction::check_dataobject` and `process_dropped_files_async` (foobar2000's own format
  at once, files in the background with its progress dialog) and inserts **after the focused item**
  (at the end with none), selected, the first focused, one undo step, into the playlist that was
  active (by GUID) if it still takes adds: Columns UI's `paste_at_focused_item`; Default UI's own
  paste could not be checked without touching the owner's clipboard.
- **A lock:** a removal, a crop or a cut on a playlist locked against removing items, a paste on one
  locked against adding, is refused before anything changes (no undo step) and the status bar says
  so ("This playlist is locked: foobar2000 does not let items be removed." / "...added.") until the
  next press or structural change, as a refused sort does (D-058). A clipboard foobar2000 could not
  set says "The items could not be put on the clipboard." No beep.
- **The latch:** `MDP_EV_QUEUE` (D-088) is the ninth latched event kind; the latch's bits were a
  `u8`, so it became a `u16`. The existing test caught the overflow only by accident (the ninth
  bit wrapped onto the first); a test now latches every kind and a const assert keeps `LATCHED`
  within the latch's bits.
- **After review:** a tab strip with the keyboard (D-065) keeps every editing chord off the
  playlist (a bare Delete there gives the keyboard back to the view and acts, as every plain key
  does). A held Delete or Ctrl+Z repeats; only a key of mdplay's that opened something (the
  palette) has its repeats held off. An exception inside foobar2000 answers -2, said as "foobar2000
  could not change the playlist.", never as a lock. The lock is asked before the undo step, and a
  cut copies before it (`remove_selected` in `pure.h`, tested). Not covered: a paste whose insert
  foobar2000 refuses for a reason other than the add lock (another component's lock appearing
  while the files are read) leaves an empty undo step, as the file drop's completion it shares
  (`insert_notify`) and Default UI's own sort do; the lock is asked again just before.
- **Measured** (D-085 to D-088 together, `vs-dui.ps1 -Items 20000 -Seconds 20 -Starts 3 -Runs 2`,
  one testbed, the build before then after): `ui_init` 13.50–15.47 ms before, 14.42–21.46 after,
  with Default UI's window slower in the second pair too (46–80 against 52–87 ms); nothing is added
  to the launch path. Private memory stopped 15.5–15.9 / 15.4–15.8 MiB; CPU over 20 s stopped 0/0
  against 16/0 ms, paused 16/16 against 31/0, playing 109/63 against 156/156 (Default UI 359–719).
  Nothing here runs without a key, a press, a queue event or a playlist event.

Why: D-008 (foobar2000 removes, keeps the undo and owns the clipboard format), the owner's
Default UI habits, and rule 1 (nothing runs without a key).

Would overturn it: foobar2000 binding these keys by default (then its shortcuts already win), the
owner wanting mdplay's keys before user shortcuts, or Default UI's paste position proving to be
before the focus.

## D-086. Ctrl and Shift clicks, and an album header's click, as Default UI's list does

**2026-11-29.** Batch A, goals 2 and 4. Replaces the "a press on a header selects nothing" of D-016's
view (DESIGN, "Input") and of STATE's "not built" list.

- **What:** Ctrl+click toggles one item's selection and moves the focus and the anchor (D-052) to
  it; Ctrl+Shift+click adds the range from the anchor to it, the anchor kept; neither starts a row
  drag (libPPUI's `OnButtonDown`: Ctrl starts a selection rectangle, not a drag). A press on an
  album's header makes the album the selection, with Shift adds it, with Ctrl toggles it (selected
  when none of it is, else cleared); its first item is focused and becomes the anchor. A plain
  double click on a header plays its first item (foobar2000's default action); a Ctrl press on a
  header whose album is not wholly on screen draws nothing before foobar2000 answers (the toggle
  depends on items not read); with Shift or Ctrl
  it only selects, as an item's Shift double click (D-052). A header press starts no drag (a drag
  of an album from its header is the queued "rows dragged out" work's, which owns `ui/rowdrag.rs`).
- **How:** one new call, `mdp_host_pl_select_mod(first, count, mode, focus)` (Replace, Add,
  Toggle; a negative focus leaves the focus), `select_playlist_mode` in `pure.h`. The view draws
  the change before the host answers through its overlay, which can now draw a range on or off
  over the selection as read.

Why: the owner's Default UI habits; libPPUI's list is the reference, foobar2000 owns the selection.

Would overturn it: the owner wanting a header press to start a drag, or Ctrl+drag selection
rectangles (libPPUI has them; mdplay has no rubber band).

## D-087. Default UI's own rows at the top of the playlist's menu

**2026-11-29.** Batch A, goal 3's menu. Amends D-020 ("foobar2000's menu, drawn by mdplay"): above
the rows foobar2000's `contextmenu_manager` builds, mdplay puts Default UI's own: Play; Remove,
Crop; Cut Ctrl+X, Copy Ctrl+C, and Paste Ctrl+V while the clipboard holds items foobar2000 can read
(checked once per opening, `mdp_host_pl_can_paste`); rules between. Default UI's Sort... (a dialog
of its own) is left out. Their ids sit above any the shim answers (`0xFFFF_FF00` and up); choosing
one lets the shim's menu go and runs the edit of D-085. When foobar2000 builds no menu, none is
shown, as before; after review, an empty playlist's (no rows of foobar2000's) offers Paste alone
while the clipboard holds items. The clipboard is read before the app is borrowed: reading it can
pump sent messages into the window procedure.

Why: Default UI's menu, read off a Default UI instance in the testbed on a hidden desktop, starts
with exactly these (Paste was absent there because the clipboard held no items).

Would overturn it: the owner not wanting them, or a Default UI version that drops them.

## D-088. Queue marks: the place in foobar2000's playback queue, read on its event

**2026-11-29.** Batch A, goal 5. A queued item of the active playlist shows its place in
foobar2000's playback queue (1 is next) in the Playing column, in the accent, semibold 11 px; an
item queued twice shows its first place; the playing row keeps the playing mark. The shim
registers a `playback_queue_callback` that raises `MDP_EV_QUEUE`; the view reads the queue's
entries in the active playlist (`mdp_host_pl_queue`, `queue_marks` in `pure.h`) on that event and
on a structural playlist change (indexes move, another playlist is active), and once when the app
is made; never on a paint, a load or a timer.

Why: rule 1 (no polling) and D-008 (the queue is foobar2000's). The Playing column is the one
Default UI's `%queue_index%` users put it in, and it is empty on every row but one.

Would overturn it: a column model with custom columns (`%queue_indexes%` there instead), or the
owner wanting all of an item's places.

## D-090. Shared moved to 1fe58d6: the picker's focus and outside press, and the menus' radio mark, are the toolkit's

**2026-11-29.** Moves the pin from 01d2213 (D-053) to 1fe58d6 (shared PR #88, its `main`), the
way D-049 moved it to 95bbf87. **Replaces** the host's mirror of the picker's focus stops and its
grey-fallback restore (D-056's "Blink" paragraph and D-075's "keeps its text" mechanism; the
behaviour of both stands), and **replaces D-063's mechanism** (the dot as the item's icon); D-063's
rule, a radio item shows a dot and not a check, stands.

- **The pin:** `ui-rs` and `mockup/` move to 1fe58d6870485f71e969d47f60e77c8606ebc405; each
  `Cargo.lock` changes only the three `mdshared-*` revs, no new crate. 01d2213..1fe58d6 deprecates
  nothing mdplay calls: clippy at the new pin gave no warning before any change here.
- **The picker's focus:** `Form::picker_focus()` says which stop has the keyboard. The hex caret
  blinks only on `Some(PickerFocus::Hex)` (`text_caret.rs`), and Space counts as an explicit Apply
  only on `Some(PickerFocus::Apply)`, read before the key. mdplay's own `PickerFocus`, its Tab
  order, its press hit-testing and the Hex set on the edit menu are gone. The press held on Apply
  (`look_apply_held`, so that applying the same hex still chooses Custom, D-056) stays mdplay's:
  the toolkit reports no change when the hex is the same, and that rule is mdplay's.
- **The outside press:** the toolkit now applies, on an outside press, only a colour other than
  the one the picker opened on (the grey fallback for text that is no colour). That is D-075's
  rule exactly: a draft changed from incomplete text like `#12` is saved, a draft still grey (or
  brought back to grey) keeps the text, and a row that held a colour behaves as before. So
  `PICKER_FALLBACK` and the restore in `look_press` are gone; nothing of mdplay's sits on top.
- **The radio mark:** `ctxmenu::marked` gives a radio row as the toolkit's `Item::radio(checked)`,
  levels are made with `Menu::new_marked`, and a level rebuilt at the window's edge keeps each
  row's kind (`Menu::is_radio`). The toolbar's order dropdown is `Item::radio` through
  `Menu::new_marked`. The dot is drawn by the toolkit in the accent, in the check column, the
  check's place; `RADIO_DOT` and `ctxmenu::radio` are gone. `mockup/`'s fork of `ctxmenu.rs`
  follows, and its order dropdown too.
- **A group with nothing chosen:** the toolkit keeps the check column for every radio row, chosen
  or not, so a radio group with no chosen row (Layouts after a divider drag, an art size not in
  the list) would gain an empty column. `ctxmenu::radio_rows` makes a row radio only when its
  group (a run of radio rows ended by a rule or a row that is not one) has a chosen row; such a
  group is plain rows and reserves no column, as before. Tests
  `a_radio_group_with_nothing_chosen_keeps_no_mark_column` and `a_rule_ends_a_radio_group` (both
  fail with every radio row marked); shots `menubar-radio` and `menubar-radio-none`.
- **Opt-ins in the range, and which mdplay takes:** `Form::picker_focus` and the radio marks
  (`Item::radio`, `MarkedItem`, `Menu::new_marked`, `Menu::is_radio`, `MarkedNode`,
  `Cascade::new_marked`): taken. The palette's card shadow that skips what the card covers
  (08d9f03): taken with the pin, no call. Not taken: `edit_menu_bounds` (mdplay repaints the
  window, not damage rectangles), `controls` (buttons, framed field, check boxes, radio groups,
  chips, display), `Bubble::tip_wrapped`, `fixed_fonts` / `Gfx::with_fonts`, the parts and runs
  filing, the single-instance and AppImage fixes: nothing mdplay draws or does needs them yet.
- **Tests:** the four that read `RADIO_DOT` now read `Menu::is_radio` with `checked` (the dot) and
  `!is_radio` with `checked` (the check): `a_checked_radio_item_shows_the_dot_not_the_check`,
  `the_order_dropdown_lists_the_orders_dots_the_active_one_and_sends_the_chosen_index`,
  `the_banner_saves_the_layout_under_a_name_typed`,
  `the_panes_and_lock_dividers_are_toggles_with_a_check_not_a_dot`. New:
  `a_radio_row_keeps_its_dot_when_the_level_is_flipped_at_the_window_edge`, and
  `space_on_apply_with_the_same_hex_chooses_custom_and_writes_once` (fails when Space never
  counts as Apply). The picker's tests
  are unchanged and pass through the toolkit. Probed by reverting: Space applying from any stop
  fails `reopening_after_an_outside_press_does_not_turn_cancel_into_apply`; blinking on any stop
  fails two blink tests; a radio row made a check fails the radio and order tests; a rebuild
  that drops the kind fails the new test. The outside-press rule is now the toolkit's, tested
  there (`an_outside_press_on_an_untouched_picker_of_incomplete_text_changes_nothing`) and here
  by `outside_dismissal_preserves_unparsable_custom_text_when_the_fallback_is_unchanged`, which
  failed at 01d2213 without mdplay's restore (D-075). 1097 tests, fmt and clippy clean.
- **Shots:** 207 of 221 byte-identical with `main` at 01d2213. The 14 that changed differ only in
  an 8x8 px box, the dot: `order-open`, `look-order-light`, `backdrop-order-light`,
  `backdrop-menu`, `motion-closing`, `motion-drop`, `motion-unfold`, `look-menus-apart` (the
  order dropdown), `menubar-radio` (foobar2000's Playback > Order), `layouts-menu` (the saved
  layout shown), `layout-edit-menu-group` and `playlist-head-menu` (Group by), `panes-art-menu`
  and `panes-column-menu` (the panes' choices). The picker's shots and `palette-150` are
  byte-identical (the shadow fix changes no pixel).
- **Measured.** `palette-150` warm paint 8.47 and 8.07 ms at 01d2213, 3.68 and 4.24 ms at
  1fe58d6 (two alternating runs each, release, no LTO tests build): inside the 8 ms budget, which
  closes D-038's open item. `look-colour-150` 6.70 to 7.11 ms against 6.71 to 6.81. The testbed
  (`vs-dui.ps1`'s mdplay side only, on its hidden desktop, 20 000 items, three starts, 20 s a
  state; the Default UI side was not run, at the coordinator's instruction): `ui_init` 13.8,
  12.4, 15.1 ms (D-049: 53.8 cold, 14.8, 15.3); the window up after 37, 26, 27 ms (D-049: 75, 43,
  43); private memory 13.2 MiB stopped (D-049: 15.9), 21.0 playing (22.6), 20.9 paused (22.5);
  CPU over 20 s stopped 0 ms (16), playing 63 (156), paused 47 (0). No same-session run at the old
  pin. The DLL 4970 KB.

Would change it: the toolkit's radio mark or picker answering differently; the owner wanting
the dot muted or in the icons' column again.

## D-110. A notification area icon, with mdplay's own minimize, close and icon choices; `hide` hides to it

**2026-11-29.** Replaces D-066 ("`hide` keeps minimizing"), as its "would change it" foresaw.

- **Default UI's choices are its own.** foo_ui_std.dll's preferences page has "Window minimize and
  close" (Default: close exits / Minimize hides, close exits / Close hides) and "System tray icon"
  (Show only when foobar2000 is hidden / Show always), with "Window title" and "System tray icon
  tooltip" scripts. The SDK has no way to read any of them (`ui.h`, `config_object.h`'s
  `standard_config_objects` name none); the core's advanced "title formatting settings
  (deprecated, provided for compatibility with old components only)" are not what Default UI
  uses. Found by reading the SDK headers and the strings of the program files; Default UI was not
  run. So mdplay keeps the same choices itself, with Default UI's defaults: close exits, the icon
  only while hidden.
- **Where:** a Window section of the Look dialog (mdplay's one settings page), saved in the look as
  `window-close` (`exits`, `minimize-hides`, `close-hides`) and `tray-icon` (`hidden`, `always`),
  written only when not the default. A look file opened leaves them (and D-113's scripts) as they
  were: they say how this foobar2000 behaves, not how a look looks.
- **The icon is the toolkit's `tray`** (rule 5): `Shell_NotifyIconW` on a hidden window and thread of
  its own, which puts the icon back on `TaskbarCreated`. It exists only while wanted (always, or
  while the window is hidden to it); it is made after `init` returns (a posted `WM_TRAY`), never
  inside it; dropping it deletes the icon and ends the thread; `shutdown` drops it. Its picture is
  foobar2000's main icon (`ui_control::load_main_icon` at the small icon size, read to RGBA by the
  shim's `mdp_host_main_icon`; a 24-bit icon takes its alpha from the mask), or an accent disc if
  there is none.
- **Hiding:** `SW_HIDE` after the icon is up; if the shell refuses an icon, the window minimizes
  instead, so it is never hidden with nothing to bring it back. Minimize (`SC_MINIMIZE`, from either
  title bar or the taskbar) hides with "Minimize hides"; `WM_CLOSE` hides with "Close hides"
  (Exit in the menus still exits). foobar2000's `hide` always hides to the icon; `activate` shows a
  hidden window again. In a test (`MDPLAY_TEST_OFFSCREEN`) a window shown again is not activated.

Would change it: an SDK way to read Default UI's settings; the owner wanting the choices elsewhere
than the Look dialog.

## D-111. The icon's tooltip is a title format script, read on events

**2026-11-29.** The tooltip is the window title (D-113) unless the look's `tray-format` script is
set; then that script's text while a track plays or is paused, else the title. It is read where the
title is, with the playback events (never on the seek bar's tick), and the icon is told only when it
changed. Windows keeps 127 UTF-16 units; the toolkit cuts at a character.

## D-112. The icon's clicks and its menu

**2026-11-29.** A click (or Enter on the icon) hides a window in sight and brings back any other
(hidden or minimized); a middle click plays or pauses. The right click shows the system's own menu
(`TrackPopupMenuEx`, by the toolkit): Play or Pause (named for what it does now), Stop (greyed while
stopped), Previous, Next; Restore or Hide; Exit. Not mdplay's drawn menu: mdplay's menus live inside
its window (STATE: "the menu stays inside mdplay's window"), which is hidden when the icon matters
most, and a drawn popup would need a window of its own. The menu is given to the icon when the
playback state or the window's visibility changes, never on a timer. What an item does is read with
the state when it is chosen.

## D-113. The window title follows the look's own title format script

**2026-11-29.** Default UI's "Window title" script cannot be read (D-110), so mdplay has its own:
`title-format` in the look, edited in the Window section. Empty (the default) keeps the title as it
was, `[%artist% - ]%title% [mdplay]`; set, the title is the script's text as it comes while a track
plays or is paused, and "mdplay" when stopped or when the text is empty. The title is now read only
on events, no longer on each seek bar tick, so a script with `%playback_time%` does not run. The
look's text keeps `%` in these scripts as it does the status bar's.

## D-114. The icon is made off the main thread, a refusal waits, and Explorer's restart makes it anew

**2026-11-29.** Replaces part of D-110 (how the icon is made and how close and minimize decide).
Review of D-110 to D-113 found: a refused icon (no Explorer, a hung shell) was asked for again on
every `sync_window`, each time a thread, a window, `NIM_ADD` and a console line, with the main
thread waiting in the toolkit's `Tray::new` while `NIM_ADD` hung; after an Explorer restart the
toolkit's re-add could fail unheard, leaving a hidden window with no icon; a double click on the
icon restored then hid; and `WM_CLOSE` read "Close hides" from the app, which a re-entrant close
finds borrowed, and then exited foobar2000.

Now: the icon is made on a thread of mdplay's own and its answer posted back; hiding waits for it
up to a second, then minimizes. A refusal is remembered: asked again after 10 s or on
`TaskbarCreated`, which mdplay's own window registers and lets through the message filter; the
console hears it once until an icon is made. On `TaskbarCreated` the icon is dropped and made anew;
a hidden window whose icon cannot be made is shown. A second click within the double click time
does nothing. Close and minimize decide from the look's choices kept in a `Cell` at each
`sync_window`. A window minimized without `SC_MINIMIZE` (Win+M, Win+Down) hides when minimize hides,
posted after the minimize, and never when the icon was refused (the minimize stands in for it).
The title's and tooltip's scripts have their own cache slots in the shim.

Would change it: the toolkit making its icon without blocking, reporting a lost icon as an event,
and catching panics in its window procedure (asked of it), after which mdplay's own thread and
`TaskbarCreated` handling can go.

## D-130. Tooltips fade in and out, very fast, by the look's motion

**2026-11-29.** Changes D-064's "a fade, left out to keep a tip one paint": the owner asked for
a fade, "very fast and subtle". The bubble is the shared `overlay::Bubble::tip`, drawn through
`Bubble::draw_presence` (opacity only, no rise) from a shared `anim::Transient` that holds it while
it leaves. The motion is the look's `fade` (`fluent::FASTER`, 83 ms, linear; the toolkit's
`anim::document::TIP` is the same 83 ms linear fade), scaled by the look's speed; Off, and the
system's wish for less motion, show and hide it in one paint as before. A neighbour's tip that
shows at once takes the bubble's place with no new entrance. At rest the pixels are D-064's, so
the existing tip shots are unchanged. Cost: the frames are the animator's (`end_frame`), so the
one-shot frame timer runs only for the 83 ms each way and is not armed once it has settled
(tested: `a_tip_fades_in_and_out_quickly_and_no_frame_is_asked_once_it_has`). While a bubble is
drawn or leaving, the hosted elements stay cut under it and neither the spectrum nor the seek bar
paints alone. Would change it: the owner wanting no fade, or a slower one apart from the menus'
speed.

## D-131. The seek bar's time under the pointer; the volume's wheel checked

**2026-11-29.** The roadmap's "a tooltip with the time under the pointer" (D-064 named it as what
would extend tips). While a track plays that foobar2000 calls seekable and has a length, the
pointer on the bar shows the time a click there would seek to (`fmt_time` of `seek_pos_at`, the
press's own map) in the tooltip's bubble, under the bar (above at the window's foot), at once, with
no hover wait (a readout, as players show it), following the pointer along the track. A drag shows
the time it holds, placed over the thumb rather than at the pointer, so a pointer outside the
window (or a leave posted while the button drags) keeps it where the seek will go; it goes with the
release. None while stopped, over a stream with no length, with a popup or dialog open, in Layout
Editing Mode or during a volume drag. It fades as D-130's. Not the shared `seek::SeekBar`:
mdplay's bar is its own (D-043) and the time must be the press's; the placement is
`seek::hover_tip`'s (a 1 px anchor at the pointer). Cost: a whole paint per pointer move over the
bar, input only; while it shows the bar's steps are whole-window paints at least `WHOLE_STEP` apart,
as under any tip (D-064). No timer.

The volume's wheel was checked in the testbed: three notches down took 0 dB to -6.0 dB, 2 dB a
notch as the toolbar's rule says. Nothing to fix. The toolkit's `Slider::wheel` at the pin has no
finer step with Shift, so none is added here.

## D-132. The tab strip over one playlist, a choice in the layout menu

**2026-11-29.** Default UI's playlist tabs can hide when there is one playlist. D-037 always hid
mdplay's strip over one playlist; that stays the default, so nothing anyone sees changes. The
layout menu on the playlist's pane (Layout Editing Mode) has "Hide tabs with one playlist", checked
by default, after Group by; unchecked, the strip shows over a single playlist too (a tab, the
playing triangle, its menu; the only playlist is still never removed). It is the view's choice, as
the grouping is (D-059): no undo step, saved in `mdplay-view` as `single-tab show` only when off,
so an older text reads back the same and anything else is the default. The rows move under the
strip and are read again when it comes or goes. Would change it: the owner wanting the strip shown
over one playlist by default (the brief said "default off"; it would flip `View::default` and
`Playlists::new`, and change every one-playlist shot), or the choice in the tabs' own menu as well.

## D-133. The fade and the seek bar's time, after review: quiet, cheap and under popups

**2026-11-29.** Amends D-130 and D-131 (an Opus review of 03c5b5a); both stand otherwise.

- **The spectrum's frames stay its own beside a bubble.** D-130 made every spectrum frame a
  whole-window paint while any bubble was drawn, so the seek bar's time (D-131) held the window at
  the spectrum's rate. Now only a bubble whose drawn bounds meet the spectrum's pane (or one about
  to be drawn, place not yet known) does (`tip_over_pane`). Measured with the fake host at
  1100x700, scale 1, release: a frame of the pane alone 0.13 ms median (p95 0.22), the whole
  window 0.94 ms (p95 1.33). The seek bar's own steps under a bubble stay whole paints at least
  `WHOLE_STEP` apart (D-064), unchanged.
- **D-064's hide rules hold for the seek time.** What hides a tip (a key, the wheel, a resize,
  foobar2000's structural events such as a new track, the window losing the focus) and a seek drag
  lost (`cancel_drag`) quiet the seek bar's time until the pointer next moves over the bar (or the
  drag); a drag abandoned by a move with the button up is quiet until the move after it.
- **A move along the bar paints only when the time or its place changes** (`seek_tip_moved`), so
  nothing is painted for moves where no time shows (Layout Editing Mode, say). The
  hosted elements' cuts were already sent only when they change (`Hosted::sync` compares what it
  placed); a bubble that moves over an element still recuts it once per move that moves it. Checked
  with the fake host's calls, not in a testbed.
- **A bubble still fading out goes at once when a popup or the Look dialog opens**, rather than
  fade over it (it is drawn last).
- **Known, kept:** while a bubble fades over a hosted element, the element's window is cut at the
  bubble's full bounds from the first frame, so the hole (mdplay's own pixels under it) shows
  before the bubble has faded in, and after it has faded out until its last frame: 83 ms each
  way. The same as the menu ghost (D-039). A cut that grows with the presence would let the
  element's window cover the bubble instead; not worth it at 83 ms.
- `single-tab` (D-132): a value this version does not know is kept and written back as it came,
  read as the default, until the choice is made here, as an unknown `group` value is.

Would change it: the hole seen and disliked by the owner; a frame time where a whole paint under a
bubble beside the pane costs more than D-049 allows.

## D-080. The playlists' right-click menu is Default UI's, its contents menu built by foobar2000

**2026-11-29.** Replaces D-037's menu clause ("New playlist, Rename, Remove, each greyed as the
locks say"); D-037 stands otherwise. The owner: "Can't lock a playlist from native tabs."

- **What Default UI has**, read from foobar2000 2.26.3's own menus in a testbed (`docs/DESIGN.md`,
  Playlist tabs and the manager): a tab's Rename playlist, Remove playlist, Add new playlist;
  Move left, Move right; Save all playlists..., Save playlist..., Load playlist..., Restore ▸;
  Lock reordering; `"<name>" contents` ▸. A manager row's Activate, Rename, Remove, Create new;
  Cut, Copy, Paste; Restore ▸; Contents ▸. The contents menu is foobar2000's context menu over all
  the playlist's items with `caller_playlist_manager`: the core's commands and every other
  component's that answers that caller (foo_librespot's Detach from Spotify is one).
- **There is no playlist lock to toggle in foobar2000 or Default UI.** A lock is a component's
  `playlist_lock` (an autoplaylist's, foo_librespot's sync); its component offers and removes it
  through its own commands, which reach a playlist's menu through the contents menu, mdplay's now
  as Default UI's. Default UI's one "lock" row is Lock reordering, which stops tabs being dragged.
  So the owner's report is answered by both: whichever lock was meant, it is now in mdplay's menu.
- **mdplay's menu** has those rows in that order, built by mdplay and drawn by its cascade (as
  D-020 does for the track menu); the contents menu is built by the shim into the menu slot D-020
  keeps, when the menu opens, never before. Rename, Remove and New keep their behaviour; their
  order and names are now Default UI's. Access keys follow foobar2000's automatic rule (as the
  cascade marks every menu it draws; Default UI's own keys were not compared), except Lock
  reordering's, fixed to K so it is one key in the tab's, the empty strip's and the manager's
  menus.
- **A menu is for the playlist that was clicked.** The click records the playlist's index, its
  name and the list's count of edits; the menu is not opened when foobar2000's playlist at that
  index has another name (nothing is built for it), or when mdplay has read an edit of the list
  (a playlist made, removed, renamed or moved) in between.
- **A locked playlist shows it twice:** a padlock at the end of its tab and before its manager
  row's count (whatever the lock refuses), and, in its menu, a checked row `Locked: <the lock's
  name>` (`Locked` when the name cannot be read) that opens the lock's own interface. Chosen over
  a check alone because the tab shows it without opening anything; the check row is where the
  lock can be reached.
- **Lock reordering** is a setting of its own, kept with the playlist view's choices (D-059's
  text, the key `playlists-order`, written only when on), one setting for the tabs and the
  manager rows, offered in both menus (Default UI has it on the tabs only). A press still
  activates; nothing is dragged; Move left and Move right are greyed while it is on (whether
  Default UI greys them was not checked: Default UI is not run in a testbed without the
  coordinator). Not in the layout, as this branch first had it (`(order-locked)`): a saved
  layout, a layout file or a reset would have turned it on or off, and turning it on made the
  layout stop matching its saved layout.
- **A layout option this version does not know** is passed over from now on, not refused
  (`Layout::parse`: `(name ...)` before the tree whose name is no node's, nested forms included;
  not written back). Builds from D-070 up to this one refuse such a layout; their
  `Presets::parse` then reads the whole list of saved layouts as unreadable, shows none, and the
  next save writes the list without them. Only this branch's first build wrote one
  (`(order-locked)`, never released); a layout or a saved-layout list it saved and an older build
  opens is lost in that way.
- **Left out:** the manager's Cut, Copy and Paste of whole playlists (foobar2000 has no SDK call
  for its playlist clipboard; mdplay would need a format of its own).
- **Cost:** nothing at rest or at start. Opening the menu builds the contents menu once, on the
  main thread (copying the playlist's handles and asking every context menu item about them):
  46 rows in 11.5 ms the first time in a testbed's foobar2000 (12 items), 7.4 ms the second, then
  0.32 to 0.41 ms; 10 000 items 6.1 ms the first time, then 1.1 to 1.2 ms; 100 000 items 4.9 to
  5.7 ms (three opens each, testbed, `MDPLAY_LOG_TIMING`). Those playlists hold one file over and
  over; 100 000 distinct files were not measured, and an item that inspects each track (a tag
  read, a path check) could cost more there. Within a menu's open, so it is built when the menu
  opens rather than when its submenu does. One string read per removed playlist (64 at most) and
  the lock's name. The DLL is about 34 KB larger than the main checkout's (not a clean baseline).
  No new dependency.

Would change it: the owner wanting mdplay to lock playlists itself (a `playlist_lock` of its own,
kept across restarts), the playlists' Cut/Copy/Paste, Lock reordering per view, or a playlist
of many distinct files whose contents menu is slow to build (then it is built when its submenu
first opens).

## D-081. foobar2000's Console and Properties are not hosted by default

**2026-11-29.** The owner: "don't duplicate console and properties for now." Narrows D-039's
"Would overturn it" (the stock Console and Properties in place of mdplay's placeholders); D-039
stands. The default layout keeps its `console` slot as mdplay's placeholder, and no Properties
pane; foobar2000's Console and Properties elements are put in a layout only by the user, through
the layout menu as any hosted element (D-039). mdplay does not build its own Console or
Properties for now either.

Would change it: the owner asking for either, stock or mdplay's own.
## D-120. The Album art pane shows a track's front, back, disc or artist picture, and a double click opens foobar2000's viewer

**2026-11-29.** Default UI's album art element cycles its picture types by a click, chooses one
from its menu, and opens foobar2000's own picture viewer on a double click. mdplay's pane now does
the same; the art column's cover opens the viewer too.

- **Kinds.** Front cover, back cover, disc and artist (`album_art_ids::cover_front`, `cover_back`,
  `disc`, `artist`; the SDK's icon type is left out). The pane's right-click menu lists the four
  first, radio dots (D-063), then the track it follows (D-076). The choice is the look's
  `art-kind front|back|disc|artist`, written only when it is not the front, so a look saved before
  this reads and writes the same. There is one Album art pane in a layout, so "per pane" is the look.
- **A track without the chosen kind shows its front cover** and the choice stays: the next track
  that has it shows it. The shim's job tries the kinds in order (`art_kind_order`: the kind, then
  the front) and answers the first it finds with its kind (`mdp_host_art_request_track_kind`,
  `mdp_host_art_take_kind`); one job, one open of `album_art_manager_v2` for both.
- **A click cycles** to the next kind the track has after the one shown, the wheel down forwards
  and up backwards, wrapping; a missing kind is skipped in the same job (all four tried), so a click
  never lands on nothing. The kind it lands on becomes the choice and is saved. A track with only a
  front cover stays on it (an answer with the same pixels installs nothing, D-079). The wheel over
  the pane is the pane's: it does not scroll the playlist.
- **Off the main thread as before.** The kinds add no work to the main thread: the worker, the
  queue, the sizes and D-079's remote-path refusal are D-021's and D-076's. Only the front cover is
  ever read for the accent (D-025): while the pane shows another kind of the playing track and no
  other cover gives the accent, a 64 px front is asked for it, its pixels not kept.
- **The viewer is foobar2000's** (`fb2k::imageViewer::load_and_show`, since 1.6.2, what Default UI
  opens), parented to the main window, for the kind the pane showed, or the front cover of the album
  whose cover was double-clicked in the art column (its first item). It loads the picture itself;
  mdplay draws no viewer of its own. A path that is not on this machine opens nothing (D-079). A
  double click on the art column's cover no longer plays the row beside it; anywhere else on the
  row it still does.
- **A double click takes its first click back.** Windows sends the first press of a double click
  as a click, which cycles. The second press does not cycle again; it puts the choice back to what
  it was before the first press, drops that cycle's answer if it has not come (a job marked unwanted
  is still taken from the shim, so nothing is left there), and opens the viewer on the kind that
  was shown. A cycle that had already answered shows its picture for the moment between the two
  presses. No timer waits out the double-click time: that would cost a timer per click and delay
  every single click by it.

Not checked against Default UI itself: that a click cycles and a double click opens the viewer is
Default UI's behaviour as remembered, not seen in a testbed (Default UI is not run there). The
viewer was seen to open (its "foobar2000 picture viewer" window, on a desktop never shown).

Would change it: Default UI found to do otherwise; the owner preferring the click to do nothing
(the menu and the wheel would remain), or a delayed single click without the moment's flash,
which needs the timer this avoids; the viewer placed or sized by mdplay (the SDK takes only a
parent).

## D-121. The Album art pane's kinds after review: what is shown decides, a choice is not overridden, a notch is a notch

**2026-11-29.** Corrects D-120 where review found it wrong; D-120 otherwise stands.

- **What the pane shows decides, not what was chosen.** The viewer opens on the kind of the
  picture held for this track, and on the front when none is in yet or the track lacks the kind
  chosen (D-120 passed the chosen kind, so a track with only a front opened the viewer on its
  back cover). A cycle starts from that kind too. The accent's 64 px front (D-120) is asked only
  once the pane holds another kind for the playing track: a front shown in place of a missing
  kind gives the accent itself, and no second front is fetched for it at each track change.
- **A kind chosen from the menu wins** over a cycle still on its way: the cycle's answer is
  dropped, as a double click drops one (`cancel_cycle`), instead of landing and being saved over
  the choice.
- **The wheel cycles once per notch** (120 units, `WHEEL_DELTA`): its turns add up over the pane
  and a turn the other way starts again, so a precision touchpad's swipe of small turns no longer
  cycles at every one of them (and saves the look at each).
- **A cycle is not lost.** One the shim refused or lost (its queue full) stays asked, and the next
  ask (every foobar2000 event's refresh) sends it.
- **The double click is only a double click.** The flag that keeps the second press from cycling
  is set only around the press that reaches the pane, so a double click taken by the Look dialog,
  the palette or a rename field leaves the next click on the pane cycling; and the pane's last
  click is forgotten by any other press, so a later double click does not take an old click back.
- **A picture found that does not decode is passed over** (`art_first_shown` in `pure.h`): a
  broken back cover shows the front, as a missing one does, instead of "no art".

Seen on a testbed (on a desktop of its own, never shown): a broken `back.jpg` beside a good
`cover.jpg` answered with the front; foobar2000's viewer (`load_and_show`) opened its window for a
track with no picture at all, of any kind (what it draws inside was not looked at); and a double
click's second press, the viewer opening on a 2000 x 2000 back cover, left the main thread answering
a message within about 2 ms, so the viewer does not load the picture on the main thread in a way
that blocks it.

Would change it: the owner wanting the viewer on the kind chosen even when the track lacks it;
a
touchpad user finding a whole notch's swipe too long for one picture.

## D-140. Where foobar2000's audio can be read: the facts the visualizer is built on

**2026-11-29.** Phase 0 of the visualizer (`docs/PLAN.md`, Phase 4's Visualizer item). The SDK
does not say where `visualisation_stream` reads the audio, nor where ReplayGain is applied, so
they were measured in a testbed (foobar2000 2.26, x64) with a probe build of the shim that was
never committed: two DSPs of its own put in the testbed's chain, A first (it passed the audio
on and logged its input) and B last (it multiplied by 1e-7 and doubled the sample rate by
repeating each sample, so the output was -140 dBFS, silent), ReplayGain set to track mode with
"apply gain" and a -6 dB preamp for files without ReplayGain info, the volume at -100 dB, and a
44.1 kHz stereo sine at 0.00998 (-40 dBFS) with no ReplayGain tags.

- **The visualisation stream is after the whole DSP chain and before the volume.** It read peak
  4.986e-10 at 88 200 Hz: A's input times B's 1e-7 at B's doubled rate, and the -100 dB volume
  not in it. So foobar2000's stream shows the audio a DSP has changed (an equalizer, a
  resampler, a limiter), and never the volume.
- **ReplayGain is applied before the DSP chain.** A's input peaked at 0.004986, the file's
  0.009979 times 0.4996 (-6.0 dB), the preamp. A DSP first in the chain sees the audio after
  ReplayGain. The scale is `t_replaygain_config::query_scale` of the track and the core's
  settings (`replaygain_manager`), a plain gain, so it can be divided out exactly.
- **The stream's clock is the playing position.** `get_absolute_time` read within 10 ms of
  `playback_get_position` throughout; it starts at 0 on a playback start and on a seek (a seek to
  12 s read 0.198 at position 12.0), so after a seek it is the position less the seek target.
- **Its range.** Audio is there from at least 3 s before "now" (5 s is refused; asking
  `request_backlog(10)` changed nothing) to at least 1 s after it (2 s refused): what the output
  has buffered. A read of a length gives the nearest whole number of samples, and two reads of
  consecutive times are the samples of one read of both, sample for sample (2316 of 2316 equal),
  so reading by sample-exact times from the last read's end loses and repeats nothing.
- **A read is cheap:** 0.64 µs for 16.7 ms of audio (1000 reads in 0.64 ms), `get_absolute_time`
  0.03 µs, `playback_get_position` 0.05 µs.
- **`audio_sample` is a double** on x64 (`audio_math.h`, `sizeof` 8 in the probe).
- **A DSP runs ahead of what is heard** by the output's buffer: A had processed 0.9 to 3.3 s more
  than the position (the testbed's buffer). `flush()` is called on a seek, and the samples after
  it start at the seek target. A playback start or a new track does not flush; a new track is
  seen as a change of `get_cur_file`.

Not checked: a gapless change between two tracks (the probe's two-track run played another
item); a stream (radio); output buffers longer than the testbed's; foobar2000 versions other
than 2.26.

What follows from it (D-141): the after-DSP source is the stream, read by timestamp; the
before-DSP source is a DSP of mdplay's own the owner puts first in the chain, which sees the
audio after ReplayGain, so it divides the track's ReplayGain scale out (the owner wants loudness
before ReplayGain), and which must hold what it copies until the position reaches it, up to the
output's buffer.

Would change it: a foobar2000 version that applies ReplayGain elsewhere, or a stream whose range
is shorter than a frame of the display (then a read timer while the main thread is busy).

## D-141. The visualizer: mdplay's own analysis of the audio heard, in place of the Spectrum's

**2026-11-29.** The owner's plan (`visualizer_pro`, the page they ran in foo_webview2, made
native) and their answers to it. Replaces D-040's data (foobar2000's own 2048-point spectrum and
its peaks) and, once the pane draws from it (D-145), D-040's bands; D-040's motion, the pane's
look and its rules for when it runs stand.

- **One analysis, many views.** `ui-rs/src/vispro/` is pure: an engine fed the samples heard, in
  order, that keeps the spectrum's bands, the spectrogram's columns, the channels' peaks and a
  loudness meter. The views (bars, spectrogram, the loudness column) draw from what it keeps,
  behind one trait, so another view is a new drawing, not a new analysis.
- **Two sources, chosen in the pane's settings** (the owner's answer 1): after the DSP chain,
  foobar2000's visualisation stream read by timestamp (D-140), the default, which needs nothing of
  the owner; before the DSP chain, a pass-through DSP of mdplay's own ("mdplay tap") that the owner
  adds first in their chain themselves. mdplay never edits the chain. Without the tap in the
  chain the pane reads after DSP and says so.
- **Loudness before ReplayGain** (answer 2): the track's ReplayGain scale (D-140: applied before
  the chain, a plain gain) is divided out of what either source gives. After the DSP chain that
  is exact only for a chain that is linear (none, an equalizer at a fixed gain); a limiter or a
  compressor in the chain makes it approximate. Before the chain it is exact.
- **It replaces the Spectrum pane** (answer 3): the `spectrum` element stays, so saved layouts
  keep working, today's look is its default style, and the loudness column takes the place of
  the L and R peak meters (which stay as a setting).
- **The display's own rate** (answer 4), with a cap as a setting.
- **Dropped** (answer 5): radial, centered, waveform, the page's "hiresTI DR", its bass cut, its
  themes and presets, its HUD and track text, its popup window and the page's workarounds for the
  WebView host (activity hash, seam matching, overlap guessing).
- **Its own FFT, no new dependency.** A real radix-2 FFT in f32 (`vispro/fft.rs`, about 150
  lines, tested against a direct transform from 16 to 8192 points and by Parseval). `realfft`
  with `rustfft` would add about eight crates to `Cargo.lock` and 200 to 400 KB to the DLL for two
  to four times the speed; not asked for unless the measured cost says so.

Would change it: the owner wanting the after-DSP view only (then the tap is dropped), or the
cost while playing measured past what they accept.

## D-142. A band's level is its power: a tone reads its dBFS in any band, noise per octave flat

**2026-11-29.** The page took the mean power of a band's bins, which read a tone up to 19 dB low
in a wide band, and took 5.5 dB off the bass to make it look right; foobar2000's spectrum (D-040)
was each band's loudest bin.

- **Band power**: a band's bins' powers summed (the band's first and last bin by the share of
  them inside it) and divided by the Hann window's noise bandwidth (1.5 bins). Each bin's power
  is (2|X|/Σw)², so a sine reads its peak in dBFS wherever it falls, on a bin or between two (to
  0.1 dB at 0, -20 and -60 dBFS, 50 Hz to 19 kHz, at 44.1 to 192 kHz: tested), and pink noise
  reads flat across bands of equal width in octaves (±1 dB, tested), white noise rising 3 dB an
  octave (a tilt of -3 dB an octave makes it flat; the tilt is a setting, 0 by default). No bass
  cut.
- **A band narrower than the window's main lobe is widened** to four bins about its middle, so a
  tone in it still reads whole. The price: broadband noise in such a band reads high by
  10·log10(4 / its width in bins), up to about 7.6 dB in the lowest of 48 bars from 30 Hz at 8192
  points (tested), and neighbours that narrow share their bins (pairs or more of equal height),
  as D-040's did. A finer bass needs a longer transform: a setting (up to 16384 points at 48 kHz,
  doubled with the rate), at its cost.
- **The transform follows the rate**: the size at 48 kHz (8192 by default) is doubled at 88.2 and
  96 kHz and again at 176.4 and 192, so a bin stays 5.4 to 5.9 Hz wide; 32768 at most.
- **Every channel's own transform**, their powers averaged (Stereo), so content in antiphase
  stays (the page's "sum" was the middle and lost it); Left, Right, Mid ((L+R)/2) and Side
  ((L−R)/2) are settings, the last two from the same two transforms.
- **Analyses come at a rate of their own**, by the samples (60 a second by default, a setting),
  not by the display: an 8192-point window sees 170 ms, so analysing at 240 Hz would compute
  nearly the same spectrum four times. The bars move every frame by time (D-040's motion).
- **Measured** (`engine::tests::an_analysis_is_timed`, release, this machine, pink noise at
  48 kHz stereo): 252 µs an analysis with the meter at 4096 points, 319 at 8192, 297 with 600
  spectrogram rows, 453 at 16384; the meter alone 10.9 ms for a second of audio. At 100 analyses
  a second and 8192 points that is 3.2% of a core on the worker; at 60, about 2.4%.

Would change it: the owner preferring the loudest bin's look (a setting could bring it back), or
a cost the owner does not accept (a faster FFT, D-141).

## D-143. Loudness after BS.1770-4 and EBU R 128, with what is and is not checked

**2026-11-29.** The page's meter was close; the native one fixes what the audit found.

- **K weighting** from the analytic form at any rate, stage 2's numerator 1, −2, 1 as the
  standard's table (the page divided it by a0: 0.043 dB low); at 48 kHz the coefficients are the
  table's to 1e-9 (tested). At 997 Hz the filter gains 0.691 dB within 0.005 at 44.1 and 48 kHz
  and within 0.03 at 96 and 192 (the constant was made for the 48 kHz filter).
- **Channel weights from the channel mask**: 1.41 for the surrounds, the LFE left out, 1 for the
  rest (the page weighed every channel 1).
- **Windows by 10 ms sub-blocks**, gating blocks every 100 ms with 75% overlap; integrated and LRA
  from fixed histograms (0.1 and 0.05 LU), not lists that grow for as long as the stream plays.
- **True peak** by a polyphase interpolator of the standard's kind, 4x up to 88.2 kHz, 2x to
  176.4, none above; its taps are designed here (a windowed sinc, 24 a phase, Kaiser β = 7), not
  the standard's example table, which this was written without. Each phase passes up to 0.4 of
  the rate within 0.5 dB and never gains (tested); the page's Catmull-Rom read an fs/4 sine 1.07
  dB low.
- **Readouts are the measured values**; only the bars are eased. M max, S max, the track's true
  peak, PSR (the last 3 s' true peak less S) and DR14 (TT's definition: a sine reads 0, not the
  plan's 3.0, which took the usual RMS) are kept. The page's "hiresTI DR" is dropped (D-141).
- **What is checked, and how**: signals synthesised as EBU Tech 3341 and 3342 describe theirs,
  the expected values worked out from each signal with BS.1770's arithmetic; they agree with the
  documents' figures as far as this author remembers them, and the documents were not at hand.
  Tech 3341 cases 1 and 2 (a stereo sine at -23 and -33 dBFS: M, S and I within 0.1), 3, 4 and 5
  (the gates: -23.0 within 0.1), 9 (S held at -23 through alternating levels), 12 (M likewise);
  true peak by sines whose peaks fall between samples at fs/4, fs/6, fs/8 and 997 Hz, at 44.1,
  48, 96 and 192 kHz, within +0.2/−0.4 dB (each fades in over 20 ms: a sine that starts at full
  height is a step, which rings over it); Tech 3342 cases 1 to 4 (LRA 10, 5, 20 and 15 within 1
  LU). **Not covered**: Tech 3341 cases 7 and 8 and Tech 3342 cases 5 and 6 (real programme,
  which cannot be synthesised), Tech 3341 case 6 (its 5.0 levels were not established; a 5.0
  and a 5.1 signal of levels chosen here are checked against the weights instead), and cases
  10, 11, 13 and 14 (maximum S and M of varying signals).
- **What a figure covers**: everything from the start of a track, every sample once (D-144). A
  seek, a gap in what was read or a track picked up after its first half second marks the
  track's figures partial; a new track starts them again.

Would change it: the documents' own values differing from these (then the test is corrected to
them), or the owner wanting the page's hiresTI DR back.

## D-144. The visualizer reads every sample heard once, by timestamp, and analyses off the main thread

**2026-11-29.** Phase 2 of the visualizer, on D-140's facts. Replaces D-040's read
(`mdp_host_vis_read`: foobar2000's own 2048-point spectrum and the peaks of the last 1/30 s).

- **The read** (`mdp_host_vis_pcm`, `vis.cpp`): each frame while the pane shows and it plays, the
  audio from where the last read ended to the stream's "now", in frames of its rate
  (`pure.h` `vis_plan`): a first read, or one after the clock went back (a seek, a start),
  starts 0.2 s before now (the analysis's window), not before 0; a last read more than 2.5 s back
  (the stream keeps about 3) or more than the buffer holds keeps the newest and says a gap. The
  frames come as floats, the playing track's ReplayGain scale divided out (D-141), with the rate,
  channels, channel mask, a track counter (each new track) and an epoch (each seek, stop or
  restart, from the play callbacks), and the track's position at the first frame. A read costs
  under a microsecond of foobar2000's (D-140).
- **The worker** (`vispro/worker.rs`): one thread of mdplay's own, started at the first read
  (never at start: nothing is added to `ui_init`), parked on a condition variable while nothing
  comes, its body under `catch_unwind`. The main thread copies each read into the worker's inbox
  and takes the latest output; nothing is allocated per frame once the buffers have their size.
  Tests and shots run the engine inline.
- **The stream is still let go at rest** (D-040's rule): a resume reads on from where the last
  read ended when the audio is still there, and says a gap otherwise.
- **What a figure covers**: a new track starts the meter again; a seek, a gap, or a track picked
  up after its first half second marks it partial (D-143).

Measured (testbed, the Spectrum shown, `measure.ps1 -Seconds 20`, the silent file; before is
`main` 9aa36ee): stopped 0 ms against 0, playing 2.66% against 1.41% (the 60 analyses a second
on the worker: D-142's 1.2%), paused 31 ms against 16, playing minimized 109 ms against 62,
stopped minimized 0 against 0; private memory 23.9 MiB playing against 22.4. Latency (a 24-bit
file of digital silence with a one-sample click of 16 LSB, -114 dBFS, a second): the click was
shown 15.4 to 29.1 ms after the stream's clock passed it, under two of the pane's 16 ms frames;
one frame of it is the worker's (the frame takes the output of the read before).

Would change it: a worker that falls behind on a slow machine (then fewer analyses a second), or
the owner wanting the stream held while paused.

## D-145. The pane's views: bars and a loudness column, each frame painting only what changed

**2026-11-29.** Phase 3. Replaces D-040's bands and its right column; D-040's motion and look
stand as the default style.

- **Views over one analysis** (`spectrum/view.rs`): the main view (Bars, Spectrogram) and the
  column (Loudness, Peaks, none) are each a `View` (`paint`, `changed`) in a static list, drawn
  from one `Scene` (the levels, the output, the figures shown, the settings, the spectrogram's
  picture, a note). Another view is another entry.
- **The bars** are D-040's: 48 from 30 Hz to 16 kHz, -72 to -12 dB, now of band power in dBFS
  (D-142), the same motion; the labels where they fall on the scale.
- **The loudness column** takes the L and R meters' place (the owner's answer 3; Peaks stays a
  setting): two bars, M and S on -46 to -6 LUFS (the page's scale) with D-040's meter motion,
  an optional target line, and the figures M, S, I, LRA and a badge (DR14, or PSR and the track's
  true peak). The figures are the measured values, refreshed ten times a second (faster cannot be
  read, and each is text to draw); what was not heard whole is muted with a tilde.
- **A frame paints what changed**: the bars that moved, from the lowest of their old and new
  tops and caps to the highest; the column when its bars moved or its figures were refreshed;
  the whole pane when the note changed. That rectangle, out to whole device pixels, is painted
  (clipped) and sent; the picture is the same as a whole paint's (the test of D-040 holds).
- **The source's note**: with Before DSP chosen and no tap live, "After DSP: add mdplay tap first
  in the DSP chain to see before it" over the plot (D-141).

Frame time (shot runner, warm paint of the whole window, release): `spectrum` 1.01 ms,
`-light` 1.01, `-cards` 1.52, `-150` 2.24, `-still` 0.93, `-peaks` 1.04, `-partial` 1.00,
`-psr-grid` 1.02, `-note` 0.99.

Would change it: the owner wanting the figures faster, or the L and R meters back by default.

## D-146. The spectrogram: a column a device pixel, a row a device pixel, colours from a table

**2026-11-29.** Phase 4.

- The analysis makes a column every `rate / px_per_s` samples exactly (60 a second by default), so
  the time axis is true and is labelled (seconds back from now); each row is a log-spaced band of
  the frequency range, one device pixel high, top high, as band power (D-142) in half-dB bytes.
- The picture (`spectrum/spectrogram.rs`) keeps the bytes and their pixels at the plot's device
  size, the newest column at the right; new columns move each row left (a `copy_within`) and
  are coloured through a 256-entry table made from the palette (Accent: the page to the accent to
  white; Spek, Fire, Ice, Mono), the range (-120 to -20 dBFS by default) and the gamma (1.2);
  a new table recolours the picture from its bytes without analysing again. A new plot size
  starts it empty and asks the analysis for as many rows. Pause freezes it, stop leaves it.
- A frame with new columns paints the plot; one without, nothing.

Frame time: `spectrogram` 1.02 ms, the palettes 0.97 to 0.98, `-light` 0.98, `-150` 2.06.

Would change it: the owner wanting a frequency range of its own for the spectrogram, or columns
kept across a resize.

## D-148. The visualizer at the display's own rate, its frames aimed at the vertical blank

**2026-11-29.** Phase 5; the owner's answer 4. Amends D-043: its "The spectrum steps every
16 ms" is replaced, and its "the rate is the primary display's" and "frames are not locked to the
vertical blank" (Known) are answered. The frame clock, its one-shot frames and D-011 stand.

- **The monitor the window is on**: its display mode's rate (`MonitorFromWindow`,
  `EnumDisplaySettingsExW`, whole Hz), read at start, on `WM_DISPLAYCHANGE` and at the end of a
  move or resize (`WM_EXITSIZEMOVE`); DWM's exact rate when it is that one. Every motion's period
  follows it (60 to 240 Hz, D-043's bounds), not only the visualizer's.
- **The visualizer steps at that period**, or a cap's (a setting: the display's, half of it, 60
  a second), instead of every 16 ms.
- **Aimed at the blank**: where DWM gives its last vertical blank and its period
  (`DwmGetCompositionTimingInfo`'s `qpcVBlank`, placed in time with `QueryPerformanceCounter`)
  and the window's monitor runs at DWM's rate, each visualizer frame is aimed 1.5 ms before the
  blank nearest its time (`on_grid`: never earlier than half a period before it), so frames do
  not beat against the refresh. The blanks are read again every 5 s while frames run. Where DWM
  cannot say (Wine) or the window is on a monitor of another rate, frames run by time as before.
  No `DwmFlush`, no DXGI.
- **The timing log** (MDPLAY_LOG_TIMING) writes, every 2 s of frames, their intervals' 10th, 50th
  and 90th percentile and the longest against the period asked for.
- `windows-sys` gains the `Win32_System_Performance` feature (QueryPerformanceCounter): the same
  crate, nothing new in `Cargo.lock`.

Would change it: frames that still beat visibly (then `DwmFlush` on the clock thread while the
visualizer moves), or the cost at a high rate past what the owner accepts (then the cap's
default becomes 60).

## D-147. The visualizer's settings: `vis-*` keys in the look and the pane's own menu

**2026-11-29.** Phase 6.

- **Kept in the look's text** (D-042), so a look file carries them: `vis-mode` (bars,
  spectrogram), `vis-column` (loudness, peaks, none), `vis-source` (after-dsp, before-dsp),
  `vis-bars`, `vis-hz` (`30..16000`), `vis-db` (`-72..-12`), `vis-fft`, `vis-channel` (stereo,
  left, right, mid, side), `vis-tilt`, `vis-rise`, `vis-fall`, `vis-hold`, `vis-cap-fall`,
  `vis-caps`, `vis-grid`, `vis-labels`, `vis-hover` (on, off), `vis-palette` (accent, spek, fire,
  ice, mono), `vis-spec-db`, `vis-gamma`, `vis-speed` (px a second), `vis-badge` (dr, psr),
  `vis-target` (none or LUFS), `vis-rate` (display, half, 60), `vis-analyses`. Only what differs
  from the default is written (the look's text is 4 KiB at most); a value out of reason keeps the
  default; an unknown `vis-` key is kept for a later version, as the look's other keys are.
- **The pane's menu** (a right click on the pane, the window's cascade as the Album art pane's,
  D-076): View, Column, Read (after or before DSP), Bars, Frequencies, Level range, Channels,
  Resolution, Tilt, Motion, Loudness (badge, target line), Spectrogram (palette, speed), Frame
  rate, and Caps, Grid, Frequencies and Hover readout as checks. Each choice is saved and applied
  at once; the menu offers a few values of each, the look file any in range.
- **The hover readout**: over the bars, the band's middle frequency, its nearest note with the
  cents off and the band's level in dBFS (untilted); over the spectrogram, the row's frequency,
  note and level and how long ago; a hairline at the pointer. A move over the pane or out of it
  paints the window whole (as other hovers do).
- **Dropped from the page** (D-141): themes and their colours (the scheme and accent colour the
  pane; "spek", "fire", "ice" and "mono" stay as spectrogram palettes), presets, the bass cut,
  visual compression, the bin average mode, analysis averages, the resolution scale, scroll
  pixels an update, the HUD, track text and debug figures, the popup window, radial and centered.

Would change it: the owner wanting a value the menu does not offer (the look file takes it now),
or the settings in the Look dialog instead.

## D-149. "mdplay tap": the audio before the DSP chain, by a pass-through DSP the owner adds

**2026-11-29.** Phase 7; the owner's answer 1 (D-141).

- **The DSP** (`component/src/tap.cpp`): "mdplay tap" in Preferences > Playback > DSP Manager,
  no settings. It returns every chunk as it came (it only reads it; `get_latency` 0,
  `need_track_change_mark` false), so it changes nothing that is heard. The owner puts it first
  in the chain; mdplay never edits the chain. It sees the audio after ReplayGain (D-140), whose
  scale it reads once per track and the reader divides out.
- **It copies only while asked**: while the visualizer reads before DSP (each read moves a 2 s
  deadline on), into a ring of 2^20 floats (4 MiB: about 10 s of 48 kHz stereo, made at the first
  such read, never otherwise) and 1024 chunk heads, one writer and one reader with atomic
  indices (`pure.h` `tap_ring`): on the playback thread, a copy and nothing else. A chunk with no
  room is dropped and the next marked a gap.
- **Heard by the position** (`tap_clock`): the tap runs ahead of what is heard by the output's
  buffer (D-140: up to 3.3 s in the testbed), so each chunk is held until the playing position
  reaches it. A run of chunks begins with the chain (a playback start), a new track without a
  flush (gapless), or a flush (a seek); a flush's run is heard from the seek the main thread was
  told of, a start's or a track's from 0 once the main thread was told of the new track; a run
  whose event does not come within 3 s is taken up anyway.
- **Live or not**: the reader reads the chain at most once a second; the tap is live when it is
  first and has seen a chunk in the last 2 s. Otherwise the visualizer reads the stream and the
  pane says so (D-141): "not first in the DSP chain", or "add mdplay tap first".
- **Checked**: `pure_test` (the input is the same bit for bit after a write, NaN, infinities and
  -0 included; the ring's order across its end, its drop and gap; the clock's runs). In the
  testbed with the tap put first in its chain by an uncommitted probe (as the owner would by
  hand) and a -6 dB ReplayGain preamp: the visualizer read the tap (the clicks' times exact,
  0.5000 s), the -114 dBFS clicks shown 0.1 to 25.5 ms after the position passed them, at the
  display's 144 Hz (D-148).

Not checked: a seek or a gapless change with the tap live in foobar2000 (the probe did not seek;
the clock's rules are unit-tested); the tap's sync after a seek is only as exact as the decoder's
seek (an MP3 frame); with an output buffer longer than the ring holds, the oldest audio is
dropped and the track's figures marked partial.

Would change it: the owner preferring mdplay to put the tap in the chain itself, or a reason to
read before ReplayGain without dividing it out.

## D-150. The visualizer's cost, measured: what playing at the display's rate costs

**2026-11-29.** Phase 8. `measure.ps1 -Seconds 20` in a testbed of its own, the Spectrum tab
shown, the silent test file (rule 7: so the bars do not move and the pane paints nothing; what
it measures is the reads, the analysis on the worker and the frames), a 144 Hz display; `main`
9aa36ee as before.

| State | Before (D-043's spectrum) | After, at the display's 144 Hz | After, capped at 60 |
|---|---|---|---|
| Stopped | 0 ms | 0 ms | 0 ms |
| Playing | 281 ms (1.41%) | 734 ms (3.67%) | 766 ms (3.83%) |
| Paused | 16 ms | 16 ms | 0 ms |
| Playing, minimized | 62 ms | 31 ms | 62 ms |
| Stopped, minimized | 0 ms | 0 ms | 0 ms |
| Private memory playing | 22.4 MiB | 23.1 MiB | 23.7 MiB |
| Private memory stopped, minimized | 15.8 MiB | 17.7 MiB | 17.4 MiB |

- **No CPU at rest** (D-011): stopped, paused and minimized are as before.
- **Playing costs about 2.3% of a core more**, the same at 60 frames a second as at 144: it is
  the analysis (60 transforms of 8192 points a second on two channels and the meter, D-142's
  timing says about 2.4%), not the frames. On real audio the pane also paints what moved, which
  these runs cannot show (the shot runner: 0.93 to 2.24 ms for the whole window, a frame of the
  pane alone less). Not measured: real audio's paint cost at 144 Hz (rule 7).
- **Memory**: +0.7 to 1.3 MiB playing; +1.6 to 1.9 MiB stopped after playing (the worker's
  engine and buffers are kept once made); +4 MiB more while the tap's ring is in use (before DSP
  chosen).
- **Startup**: nothing at start (the worker and the stream are made at the first read): `ui_init`
  12.0 ms in the testbed's log against 11.5 to 12.1 before; not measured with `vs-dui.ps1`.
- **Frames** (the timing log, 144 Hz, the grid on): 284 to 289 frames in 2 s, intervals p10
  5.1 to 5.6 ms, p50 7.0, p90 8.2 to 10.4, the longest 10.2 to 21.9 ms.
- **The DLL**: 5172 KB against 4958.

Would change it: the owner finding 2.3% of a core while playing too much (then 30 analyses a
second, or 4096 points, each about half; or a faster FFT, D-141).

## D-151. Move the toolkit pin and keep Swash glyph rasterization

**2026-12-05.** Updates the pin in D-005 and D-090. Keeps the software painting choice in
D-019. `ui-rs/` and `mockup/` move from `1fe58d6` to `487c9bf8`, 868 commits.
The Windows build of the toolkit defaults to DirectWrite glyph coverage since `a6101d71`.
The component and mockup each select Swash on their own painter with `Gfx::set_directwrite`.
Fontique still uses DirectWrite for font discovery. The interface is composed into a bitmap
and presented with GDI. The import check found GDI, DWM and DirectWrite among its graphics APIs.

With the new pin held constant, switching on DirectWrite changed pixels in all 256 shots.
With Swash selected, 254 shots match main pixel for pixel. `look-colour-keys` and
`look-picker-edit-menu` show the toolkit's new hex-field focus outline and inner glow
(`01046bb3`, `26494fae`). The two changes are confined to the hex field and were viewed.
The downstream pin adopts that focus style. The existing Look field and general interface
typography remain on Swash. Wine and owner visual approval are pending.

No deprecation warning was emitted by either workspace under release Clippy with warnings
denied. The pin upgrades transitive `notify` from 8.2.1 to 9.0.0 and adds the toolkit's
`unicode-normalization`, `tinyvec` and `xxhash-rust` packages to each lockfile.
Existing locked Windows crates supply the DirectWrite API used by the toolkit.
The optional access, host, widget undo and shadow controls were reviewed and left at
their existing settings.

## D-152. Use the toolkit's native tray icon, timeout and recovery report

**2026-12-05.** Replaces the RGBA bridge in D-110 and the unconditional drop and re-add
on `TaskbarCreated` in D-114. The tray's revised popup loop also supersedes the backend
described in D-112. `mdp_host_main_icon` now returns an owned `HICON`, copied by
`Tray::from_hicon` and released by mdplay. The fallback accent icon uses
`Tray::new_within`. Both wait one second on mdplay's existing maker worker, which is
still needed to keep regular window events unblocked. Hiding can wait up to a second.
A shell that never answers can keep its timed-out toolkit worker alive until process exit.

The toolkit attempts to recover the icon on Explorer restart. On its wake, mdplay reads
`is_shown`, drops a lost tray and restores a window that depended on it. Refused creation
and a reported loss both start the 10 s retry delay. A later `TaskbarCreated` can retry
immediately when the tray is missing. The double-click gate still acts once.

An off-screen foobar2000 fixture on a private desktop accepted the icon and opened its
native context menu. Posted Play and Stop changed the tooltip while the menu stayed open.
The private taskbar recorded the update from `NIM_MODIFY`. Posted `TaskbarCreated` and
a simulated shell refusal exercised re-add, the retry delay and restoration. Two icon
clicks dispatched one hide. Escape dismissed the menu and the testbed shut down cleanly.
A separate probe exited cleanly from the stopped testbed with its menu still open.
An earlier run needed forced cleanup. Live Explorer restart and a hung Explorer remain
unverified.

## D-153. Let the Look form supply edit labels and explicit Apply

**2026-12-05.** Replaces the local Apply-press tracker left by D-090 and the edit-menu label
rewrite described in D-056. The Look form receives English labels through `set_edit_labels`
and returns them for its rows and the picker's hex field. The form reports Apply, Enter
and Space on Apply through `take_colour_applied`, including a choice of the existing hex.
The ordinary outcome still saves a changed draft on an outside press (D-075). Cancel
and Escape discard the draft.

The Rust suite covers both edit menus, unchanged Apply by mouse and keyboard, changed
draft dismissal, and Cancel and Escape. The two changed shots are the toolkit's focus
treatment documented in D-151.

## D-154. Move the component's direct Windows bindings to 0.61.2

**2026-12-05.** Updates the version used by the Windows bindings in D-148 and the
OLE file-drop bridge in D-051. [Dependabot PR #1](https://github.com/Kaan88/mdplay/pull/1) proposed the version bump.
`Win32_System_Com_StructuredStorage` supplies the bindings for the existing
`STGMEDIUM` and `ReleaseStgMedium` uses. One lockfile edge switches from 0.59.0
to 0.61.2. Both packages were already present.

With the toolkit and Look and tray changes held constant, the x64 release DLL was
6,158,336 bytes before and after. The import table now names `combase.dll`
for `CoCreateFreeThreadedMarshaler` and `CoTaskMemFree` instead of sourcing those
symbols from `ole32.dll`. The latter is still imported for the other OLE calls.
The component passes the static-CRT import check and starts in Windows foobar2000.

## D-155. Remember an Explorer restart during tray creation

**2026-12-05.** Refines D-152's `TaskbarCreated` handling. The window records the
broadcast on the pending attempt when the toolkit has yet to hand mdplay a tray.
A successful attempt consumes that record. A refusal or timeout consumes it and clears
the backoff, so the normal tray sync can retry once immediately if the icon is still
wanted. A second failure follows the 10 s rule. Several broadcasts during the same
attempt share a single retry.

Both regression tests fail with the former Making policy restored. In the private
off-screen taskbar fixture, a posted `TaskbarCreated` during a held first `NIM_ADD`
led to a successful replacement within 41 ms of refusing the first add. The preceding
DLL sent only the initial add. Live Explorer logon and restart are unverified.

## D-156. Price the D-151 pin increase and repeat the idle measurements

**2026-12-05.** Adds the package price for D-151 and repeats the idle comparison in
the pin's state report. Main (`f784805`) and the original pin branch (`137151d`)
were rebuilt in Release x64 with Rust 1.100.0, fat LTO and MSVC linker maps. The DLLs
matched the original sizes of 5,624,832 and 6,158,336 bytes. The D-155 review build is
also 6,158,336 bytes.

| On-disk section | Increase in bytes |
|---|---:|
| `.text` | 371,712 |
| `.rdata` | 155,648 |
| `.pdata` | 6,144 |
| Total | 533,504 |

The next table estimates linked text by the interval between adjacent function
addresses in the linker maps, with the owning package inferred from the symbol name.
It includes alignment and code inlined into those functions. Read-only data and
unwind metadata do not have a reliable package attribution from these maps.

| Package or group | Estimated text increase in bytes |
|---|---:|
| `mdshared-ui` | 257,056 |
| `parley` | 33,536 |
| `mdshared-text` | 31,584 |
| Rust `core` | 30,176 |
| Rust `alloc` | 7,483 |
| `hashbrown` | 6,816 |
| `swash` | 1,552 |
| `zeno` | 1,296 |
| `windows-core` | 976 |
| `windows` | 832 |
| `unicode-normalization` | 640 |
| `tinyvec` | 528 |
| `mdshared-app` | 0 |
| `notify`, `xxhash-rust` | No separately named retained text |
| Remaining named and unassigned text, net | -763 |

Within `mdshared-ui`, the largest estimated increases are `menu` (93,216 bytes),
`settings` (47,408), `submenu` (43,856) and `textfield` (40,816). The tray added
11,968 bytes of named text. DirectWrite-related code is present in the linked image.
The map attributes an estimated 12,176 additional bytes to function names containing
DirectWrite or `DWriteCreateFactory` across packages.

Both DLLs were run in identically seeded testbeds without playback, off-screen.
The process CPU times below are in ms over 45 s per state. The minimized state was
checked with `IsIconic`.

| Run | Main stopped | Main minimized | Reviewed branch stopped | Reviewed branch minimized |
|---|---:|---:|---:|---:|
| 1 | 0 | 0 | 0 | 0 |
| 2 | 0 | 0 | 15.625 | 0 |
| 3 | 15.625 | 0 | 0 | 0 |

Each build had one stopped sample at one processor-accounting tick and three minimized
samples at zero. These runs show no repeatable idle increase from the branch.


## D-157. Name fields keep their own undo history

**2026-12-05.** The saved-layout, layout-tab and playlist rename fields opt in to the toolkit's field undo after the initial text and selection. Ctrl+Z and Ctrl+Y edit the name without creating an initial undo step. Would change it: an owner preference for a different editing convention.

## D-158. Mark the playlist Remove command as dangerous

**2026-12-05.** mdplay's own Remove row uses the toolkit's danger ink. Host-provided rows remain unchanged, including rows with the same label. The flag survives menu placement. Would change it: a different owner preference for destructive actions.

## D-159. Preserve the backdrop through rounded card edges

**2026-12-05.** Refines the card-corner marking in D-034 and D-044: pixels partly or wholly outside the rounded card retain the bar backdrop key even when a shadow changed their RGB value. The same geometry is used when a whole-window pane key would otherwise cover the corner. This avoids opaque square points around the curve. Would change it: a shared toolkit primitive that carries coverage through backdrop composition.


## D-160. Blend the rounded edge and preserve the editing banner

**2026-12-05.** Refines D-159: the card coverage controls the blend between its own premultiplied pixel and the bars' keyed backdrop at partial edge pixels. A square layout-editing banner stays opaque and is not a rounded card. The playlist card, rather than the art card, verifies whole-window key selection. The fix applies at 100% and 150%. Would change it: a shared painter primitive that carries rounded coverage into backdrop composition.

## D-161. Keep unchanged automatic tab titles automatic

**2026-12-05.** Refines D-103: accepting an unmodified automatic title, including after field undo, leaves the title automatic and records no layout edit. An explicitly named tab keeps its existing behavior. Would change it: an owner preference to turn a displayed automatic title into an override explicitly.


## D-162. Warm backdrop card paint after the small changes

**2026-12-05.** Ten separate release shot-runner executions on the same Windows machine,
main `f904c6a` versus the reviewed branch: `backdrop-cards-bars` median 1.855 versus 2.06 ms,
maximum 2.69 versus 2.12 ms. The timing is a warm whole-window paint, before the keyed blit;
it does not measure composition or live frame scheduling. Would change this measurement: a
representative live testbed comparison of the paint and keyed presentation together.


## D-163. Keep a frosted art child keyed through its tab card

**2026-12-05.** Refines D-160: with Cards and Reach::Side, the art pane below a tab strip is a bars-keyed child of the larger rounded card. Its lower-corner pixels keep that key instead of being blended toward an opaque card. A tab-stack art shot covers the result. Would change it: a different backdrop policy for hosted card contents.

## D-164. Clear the error when an automatic title is accepted unchanged

**2026-12-05.** Refines D-161: check an unchanged automatic title before validating override length, because a hosted title can exceed the 64-character override limit. Accepting it clears any earlier name-validation note, including after undo. Would change it: a change in the accepted-name policy for automatic titles.


## D-165. Repeat warm backdrop-card paint at the follow-up tip

**2026-12-05.** Adds to D-162. Ten independent Windows release shot-runner executions at
the follow-up tip gave a `backdrop-cards-bars` median of 2.06 ms and maximum of 3.54 ms.
D-162 recorded ten main runs at 1.855 ms median and 2.69 ms maximum. This times warm
whole-window paint and excludes the subsequent keyed blit. Would change it: a representative
live measurement of painting and keyed presentation together.

## D-166. Retire obsolete tap runs, keep the first samples, and use the window's monitor

**2026-12-05.** Amends the read and capture policy in D-144 and D-149. The visible pane tells
the shim its requested source before playback starts. The playback-start hook opens the
visualisation stream and arms the tap if it is first. The after-DSP reader uses the track or
seek boundary when the backlog holds it, then continues by sample index. It returns the
earliest portion first when the boundary is available and a single read cannot hold it.

The main thread publishes a 2^23-float, 4096-head ring after initialization. The first active
tap claims the writer until destruction. The reader matches chunks by track and flush
generation and retires obsolete heads before checking how much of a chunk has played. A
DSP rebuilt during a track has no sample-zero timestamp. Its origin is estimated once from
the playing position, the output stream's buffered frontier and the tap's queued duration.
This assumes that the rest of the chain preserves duration. The after-DSP stream covers
capture while the tap clock cannot yet be established. The ring holds over five seconds at
8 channels and 192 kHz. Its private-memory cost is recorded in STATE and is incurred once
before-DSP capture is armed.

ReplayGain follows the settings applied by the decoder. In the muted testbed, changing the
preamp from 0 to -6 dB through the SDK left a 0.045776 raw peak in place through a seek.
`playback_control_v3::restart` reset the stream clock without a seek callback and changed the
raw peak to 0.022943. The reader keeps the active scale through the settings edit and the
seek, then refreshes it on the decoder restart or the next track. The SDK exposes no
per-chunk gain metadata.

Amends D-143's channel weights. A 7.1 mask with rear and side pairs weighs the rear pair
at 1.0 and the sides at 1.41. A 5.1 rear pair used as surrounds keeps 1.41 and LFE is excluded.
Amends D-146 so pending columns at the old spectrogram height are discarded. Amends
D-148 so the selected monitor is checked on window moves, including programmatic moves.
DWM's blank phase is used on the primary display when its refresh matches. Other displays'
mode rates set their periods. D-142's noise response is reflected in the Tilt menu.

The testbed reproduced the original timing loss after seeks and mid-track re-add. With
the fix, the first and gapless bursts were read at 0.125 s and the rebuilt clock was within
3.3 ms on the same WAV fixture. See STATE for playback and stopped CPU, private memory
and frame samples. Physical multi-monitor, high-rate multichannel output and Wine remain
to be checked.

## D-167. Size tap storage from the audio format and the device queue

**2026-12-05.** Replaces the fixed tap ring in D-166. Each capture starts with the output's
configured buffer duration plus 750 ms of headroom, converted to frames at the rate of the
first decoded chunk and multiplied by its channel count. The main thread arms capture without allocating
PCM storage. A higher-throughput format publishes a new FIFO section. If more PCM is queued
than the current section can hold during the same run, the next section is larger and its
capacity is kept for later chunks. A seek can open a section of the learned size while the
reader discards the previous run. The reader drains old sections before freeing them.
Four sections bound memory if the UI stops reading, after which one dropped chunk marks a gap.

Stopping capture closes its generation, waits for any sample copy already in progress and
releases the pending sections. No foobar2000 calls run inside that copy. The generation check
rejects work prepared before removal or stop when a new capture has already started. The tap
uses contiguous conversions on either side of a wrap. One tap still owns the writer end.

The native visualizer allocates its UI scratch PCM at first read. The monitor's DWM phase is
queried once visualizer frames run and the pane reuses layout bounds during a frame. Startup
timing can report separate window, app construction, clock, drop target and window sync costs.

## D-168. Compare startup timings in the same Windows launch context

**2026-12-05.** The visualizer merge keeps the toolkit pin, Swash, Look and tray
changes from D-151 to D-156 and the visualizer changes from D-166 and D-167. The
shim suite keeps the tap regressions. The removed icon pixel test covered the
RGBA conversion retired by the tray change.

Both historical `ui_init` readings use the shim line described in CODE. The
pin migration logged 10.27–12.36 ms on `f784805` with an empty playlist, and the
visualizer review logged 72.22–127.95 ms with two saved items. Repeating both
original DLLs under both Windows launch contexts with the same two-item
playlist reproduced the timing split. Each DLL was fast under the normal
account and slow in the managed sandbox. The split follows the launch context.

A disposable `f904c6a` probe timed `Gfx::new` separately. Its 0.32–0.79 ms
normal-account range and 66.99–122.88 ms sandbox range account for most of the
split. The probe did not time the constructor's system calls individually. Its
normal-account `ui_init` plus first paint exceeded 50 ms once in three runs.
The full span to the first blit exceeded 50 ms twice. D-046 distinguishes the
component's main-thread work from this wall span, which includes the interval
between the shim returning and foobar2000 running the first paint. No startup
code changed in the merge.

## D-169. Use the core stream while the tap cannot deliver

**2026-12-05.** Amends D-149, D-166 and D-167. The tap requests the SDK's track
end marker so a gapless repeat of the same handle begins a new run. It remains a
pass-through DSP and belongs first in the chain. The SDK's track mark can flush
DSPs placed ahead of it.

Every empty tap read falls back to the core stream. Both readers use one playback
position per call and skip samples covered by the other source. The pause path
keeps queued tap samples. When the pane is hidden the tap queue is released and
the core stream stays open through playback to cover a later return.

An output clock regression invalidates the tap clock independently of refreshing
ReplayGain. A fresh run after a core restart can use the stream's new origin.
A retained run or a mid-track DSP rebuild samples a stable published tail around
the output frontier query. The origin is bounded by one potentially in-flight
chunk and the probe's resolution. An older unadopted run can be discarded when
its replacement is queued behind it. The reader observes the latest flush after
each head. Consecutive seeks close together wait for the output clock to confirm
the requested position because the SDK provides no shared seek identifier for
the two threads.

The reader checks for sustained clock divergence when DSPs follow the tap. A
divergent run uses the core stream. PCM storage is allocated without clearing
unused samples and is bounded at 64 MiB across sections. A run whose storage
request exceeds that limit also uses the core stream. The 5 s buffer at eight
channels and 192 kHz still fits. The pure tests cover the retained-run clock
reset separately from the fresh DSP paths seen in the testbed.

## D-170. Keep analysis continuous through short tap fallbacks

**2026-12-05.** Amends D-169. The off-screen probe showed the fallback note for
roughly 180 ms on a seek and 400 ms on an unpause. The source changes also
changed the analysis epoch. The note now waits 450 ms on the running frame clock,
and the delay clears on tap recovery or when the pane stops reading. The
wrong-position note immediately explains the risk of flushing earlier DSPs.

Both sources report the transport's analysis epoch. A tap gap covered by the
stream no longer clears analysis again at the handoff. Capture resumption
allows 25 ms of clock skew and marked drops require sample-accurate coverage.
A backwards output clock step within 100 ms of the read cursor waits for new samples. Seeks,
track or format changes, larger clock resets and uncovered gaps still reset
analysis as before.

The hidden and minimized CPU samples for main and D-169 overlap. A release
trial left the visualizer without PCM after returning to the pane until the tap
caught up through the output queue. The core backlog therefore remains held
while a before-DSP pane is hidden. STATE records the paired private-memory
measurement and the accepted exception for the tap's 64 MiB PCM cap and pause
retention.

## D-171. Let Shadows reach the toolkit overlays

**2026-12-05.** Extends D-026. The saved look and edits to the Shadows row set the scale
for toolkit overlays. mdplay scopes the toolkit's process-wide setting to the part of the
paint that uses it, so existing cover, card, menu and cast-shadow strengths apply once.
The Look card shares the toolkit scale with the edit menus and retains the extended range
of saved looks. A value of 100% restores the toolkit overlays' original shadow pixels.
The default 60% also applies to overlays that previously drew at full toolkit strength.

Would change it if the toolkit exposes a setting on each painter.

## D-172. Use Windows-style paging on the playlist scrollbar

**2026-12-05.** Updates the playlist scrolling described in D-016. The owner chose
the track paging in the toolkit's `scroll::BarPointer`. A track press pages toward the
pointer at once, waits 200 ms and repeats every 50 ms while the thumb is short of the
pointer. A thumb press keeps the grab point, and the playlist keeps the offset in f64.

The Win32 loop follows the next repeat deadline with a one-shot timer. A lost press,
lost capture, deactivation, or hiding cancels the hold and the repeat. Track paging
and thumb drag keep the view under the user's control while their press is held.

Would change it if the owner asks for a different track gesture.

## D-173. Invalidate a stale scrollbar target without moving the playlist

**2026-12-05.** Refines D-172. Switching playlists or changing the rows cancels the hold,
and mockup deactivation cancels its hold. Popup drawing drops hover on the underlying
scrollbar. Opening the command palette drops it immediately.

A wheel scroll or playlist navigation key supersedes a held track's automatic target.
The track stays visibly held and the pending repeat is disarmed. Release ends the hold
and a fresh track press can page again. During an uninterrupted hold, the toolkit checks
the current thumb and pointer before each repeat. A viewport move initiated by the user
therefore keeps its offset when a stale timer message arrives.

Would change it if the owner wants a held track to resume paging after explicit navigation.

## D-174. Keep idle hover and retain deferred metadata-only events

**2026-12-05.** Refines D-173. A playlist update cancels a held scrollbar press when
it changes the playlist or row count. The updated bar is hit-tested against the last
idle pointer position, so appending an item under a stationary pointer keeps the wide
thumb where it still belongs. Leaving the viewport or transferring the pointer to a
popup discards the position.

The Win32 latches in the component and mockup distinguish structural from metadata-only
playlist events. A structural event subsumes any pending metadata-only event. A metadata
event delivered alone keeps the current grab, as it does on immediate delivery, as long
as reloading the playlist leaves the row count unchanged.

Would change it if the host reports a geometry change through a new event kind.

## D-175. Skip shadow blending under the opaque colour picker

**2026-12-05.** Refines D-171. The toolkit's stock flyout paints its shadow with
`Painter::shadow_with`. At a scale of 1 it uses ten fast translucent fills. At a
fractional scale `shadow_toward` evaluates and replays the ten blends for each
pixel so the resulting darkening scales correctly. The flyout covers most of
those pixels with its opaque frame. The picker uses the same blur and one
shadow call at every strength.

Until the toolkit can skip that covered area itself, mdplay splits the form's
paint around the picker's opaque interior. The border, rounded ends and halo
keep the ordinary toolkit drawing. The interior uses no shadows while its pixel
coverage is known. The one-pass reference and clipped draws match after resize
and at 100%, 125% and 150% DPI. The benchmark times full warm paints, excluding
window presentation.

Three runs of 41 warm frames per case gave these medians in milliseconds. The
picker sweep isolates the toolkit multiplier. The reverted run restores the
original Look card style and toolkit scale, which matches main at 150%.

| Picker shadow scale | Before at 100% DPI | Fixed at 100% DPI | Before at 150% DPI | Fixed at 150% DPI |
| --- | ---: | ---: | ---: | ---: |
| 0% | 2.03 | 1.99 | 4.40 | 4.41 |
| 60% | 5.29 | 3.34 | 11.76 | 7.13 |
| 100% | 3.00 | 2.98 | 6.65 | 6.48 |
| Original rendering | | 2.96 | | 6.61 |

At default Shadows, the fixed picker stayed below 8 ms in all 123 measured
150% frames. The other overlays still use the toolkit's fractional path.

| Overlay | Main at 100% DPI | Branch at 100% DPI | Main at 150% DPI | Branch at 150% DPI |
| --- | ---: | ---: | ---: | ---: |
| Tooltip | 0.99 | 1.06 | 2.14 | 2.35 |
| Field edit menu | 2.64 | 3.57 | 5.78 | 7.92 |
| Command palette | 1.59 | 2.75 | 3.44 | 6.13 |

Remove the workaround when the toolkit's `flyout::draw_card` calls its existing
`Painter::shadow_under_frame(r, RADIUS, pal.dark, 1.0)` before `frame`. That
operation preserves the visible pixels while avoiding the same work inside the
toolkit, with a single form pass.

## D-176. Blend the stock shadow once around edit menus and the command palette

**2026-12-05.** Extends D-175. The palette already skips the covered interior,
but the fractional shadow still evaluates the ten rounded boxes at every visible
pixel. mdplay draws the toolkit's unscaled shadow in strips around the opaque
interior, then interpolates the RGB result with the saved backing pixels using
the same rounding as the fractional toolkit path. The toolkit draws the content
above it with its shadow disabled. The palette's own edit menu is private to the
widget, so its bounds use the normal toolkit draw on the original backing pixels.
No buffers are retained across paints. The tooltip stays on the stock path.

The off-screen test compares the two draws with mixed RGB and alpha, an offset,
clipping and fractional DPI. The 121-frame overlay benchmark gates the 150% p95.
On the merge with `885bb13`, the edit menu went from 7.91 to 5.68 ms median
and 8.92 to 5.99 ms p95. The palette went from 6.05 to 4.04 ms median and
6.36 to 4.51 ms p95. Main's medians were 5.82 and 3.43 ms, respectively.
Both cases pass with the fix and fail the comparison when reverted, which
requires a median within 1 ms of main and p95 below 8 ms. The optimization
preserves all 273 shared shot pixels.
Remove the app compositing when the toolkit's covered shadow draw has a fast
fractional blend and the stock menu card uses it before the frame.

## D-177. Verify the palette and edit menu use covered shadows in a frame

**2026-12-05.** Extends D-176. The pixel test alone cannot distinguish two
draw paths intended to produce the same image. Separate tests open the command
palette and the Look field's edit menu and paint through `App::paint`. Each
checks for work on the visible shadow strips at 60% and checks that the 0% and
100% draws take their original paths. The test-only count is local to the
painting thread. The checks run without the optional timing benchmark.

## D-178. Skip the backdrop under the opaque Look card during edit-menu paints

**2026-12-05.** Refines D-176. While the Look field's edit menu is open, place
the form first and clip the existing toolkit backdrop draw around the opaque
band. Draw the form with its backdrop step already done, then draw the menu
above it. Leave the rounded ends in the dimmed area. This adds no retained
pixels. The pixel tests cover fractional DPI and an overlapping colour picker.

Full warm edit-menu paints on `c5a989f` reached 10.11, 10.07 and 12.37 ms p95
while Rust builds were active. A comparison with active compilers also reached
14.07 ms p95 on main `885bb13` and 16.82 ms on `c5a989f`. Without active
compilers at launch, the same executables measured 5.96 and 6.85 ms p95. Build
contention reproduces the slowdown even in a single-test process. The review
run's process load and binary were unavailable for comparison.

The benchmark times the same whole-frame drawing after acquiring the test-only
toolkit shadow lock. It still reports wall time and uses the original 8 ms p95
gate for the edit menu. Four separate test processes each timed 121 warm frames
at 150% DPI and 60% Shadows. The p95 results were 5.63, 6.05, 5.79 and 5.69 ms.
The slowest frame across the four runs was 7.20 ms. No Rust compiler or linker
was running at the start or end of the samples. All 275 shots match `c5a989f`
pixel for pixel.

## D-200. Exchange dragged playlist rows through foobar2000's OLE data object

**2026-12-06.** Extends D-036 and D-051. A started row drag that crosses mdplay's
client surface becomes a `DoDragDrop` source. The shim builds its data object
with `ole_interaction::create_dataobject`, the SDK path used for copied tracks.
The source offers Copy and offers Move when the playlist permits removal and
the object can advertise Copy as the preferred shell effect. mdplay's OLE
target recognizes native foobar2000 data through `ole_interaction` and routes
it through `process_dropped_files_async`; it accepts Copy. Ordinary file and
folder drops keep the `CF_HDROP` route. Both use the playlist's insertion point.

Removal requires `DRAGDROP_S_DROP` and an unambiguous offered Move. The shim
looks up the source playlist's GUID, checks that its content has not changed,
checks every dragged handle at its captured index, and rechecks the lock.
It backs up and removes the whole set in one operation. Structural callbacks
invalidate the snapshot even when an identical duplicate takes an old index.

## D-201. Own the outgoing modal drag and release the held press

**2026-12-06.** Applies D-007 to the OLE source and driver. The driver keeps the
Rust app unborrowed while OLE pumps the main thread. The scope releases mdplay's
capture before entering OLE and owns the data object and drop-source references
through the result. Source-window pointer and keyboard messages cannot start a
second press during the loop. Escape cancels, and a refused drop, error, or panic
clears the held press and its marker without an edit. Returning over the source
window hands back to its own drag at the current point when it is still valid.
Only a held handback reacquires capture. The window checks the corresponding
physical button both before and after it requests capture. Off-screen tests bypass the native
source loop and simulate OLE results and re-entrant messages without a pointer.

## D-202. Use the release point when a playlist tab is dropped

**2026-12-06.** Refines D-037 and D-080. A started tab or manager-row drag
recomputes its insertion gap at button-up, including when the pointer left the
strip after its last move message. The release honours the reordering lock at
that moment. Middle-button release on the pressed tab removes its playlist.
A double click on the empty strip creates and activates a playlist at the end.

## D-203. Defer the source window's close until the OLE drag has cleaned up

**2026-12-06.** Refines D-201. `WM_CLOSE` requests cancellation and is reposted
once after the modal drag and its data object have finished. The normal handler
then chooses exit or hide-to-tray. `WM_CANCELMODE` and `WM_NCDESTROY` still go
through their regular handlers and request cancellation. Destruction discards
a deferred close. The drag's OLE apartment reference survives window teardown
until the source and data object have been released.

## D-204. Cancel a modal drag on a structural change to its source playlist

**2026-12-06.** Refines D-201. The shim signals OLE cancellation when the
captured origin's structure changes or its GUID disappears. It resolves the
origin independently of which playlist is active. The Windows handler latches
the cancellation even if the Rust app is borrowed. Selection changes keep the
outgoing payload and invalidate a local handback that would use the wrong
selection. Deactivation leaves OLE running so the taskbar can bring up Explorer.

## D-205. Offer OLE Move only during an explicit Shift-drag

**2026-12-06.** Replaces D-200's outgoing effect policy. OLE takes a fixed
effect mask at the start of its loop. The SDK does not identify a target as
a playlist drop handler. mdplay offers Copy by default, adding Move when Shift
is held at the handoff and the source allows removal. A Move-capable drag cancels
if Shift is released, and removal requires a Shift-held release reported by the
drop source followed by a successful unambiguous Move. The result is independent
of whether the foobar2000 object can store the shell's preferred drop effect.

## D-230. Drop direct import of Default UI theme files

**2026-12-06.** The owner dropped the Phase 7 import of `profile\theme.fth`
because rebuilding a layout in mdplay's editor is quick. The FTH format is
unpublished, and there is no supported read-only decoder. The foobar2000 SDK
(2026-10-01)
defines how to read a serialized `ui_element_config` and enumerate a
container's ordered children once its configuration is available. It does
not specify how to locate the layout root in an FTH file. The child
enumerator has no accessors for splitter sizes, tab names or the selected
tab. The theme import in Default UI preferences is a user-facing operation.

What would change this: a format reference or supported decoder that identifies
the root and describes stock container settings with defined bounds and version
handling, together with a reason to import rather than rebuild layouts.

## D-180. Persist playlist column geometry by stable ID

Completes the stored geometry described in D-058. The five shipped columns keep their existing
scripts, widths and order on a fresh profile. Foobar2000's configuration stores column IDs and
overrides in a dedicated text key. Grouping keeps its own configuration. The playlist uses the
same spans for drawing, tips and header hit tests. Moving columns moves the cached cells and
the sort indicator with them.

## D-181. A divider sizes the column and a title drag moves it

Completes the header gestures described in D-058. The resize grip takes precedence over sorting.
Resize and reorder show guides while held, and save only on a changed release. A title drag
starts after five logical pixels and drops at a gap chosen by the visible columns' midpoints.
A release outside the header discards a reorder. Escape or a lost press abandons either gesture.
The header and rows retain their shared layout model, including the art column and scrollbar.

## D-182. Edit raw tags through foobar2000's metadata updater

The focused row determines the target. If it is selected, the edit covers the selection.
The clicked editable column determines the field, with Title as the keyboard default. Track no
edits the raw track number. A direct tag expression can name its own field. Computed columns
have no writable field. Use `metadb_io_v2::update_info_async` with a field-only filter and retain
the original track handles through submission. The filter compares existing values first.
Separate values with semicolon-space, as in Properties. An empty changed value removes the field.

## D-183. Submit a tag draft only on Enter

Keep the draft in the toolkit's `FieldInput` with the ordinary caret, selection, clipboard and
edit menu behavior. An untouched value, including a mixed-value placeholder, schedules no write.
Escape and loss of focus discard the draft, as do an outside press or a changed selection or
playlist. The bridge refuses a selection containing a stream or read-only file and checks again
on Enter. Foobar2000 handles errors that occur during its asynchronous write.

## D-184. Follow foobar2000's multi-value preference

Refines D-182. Resolve the core's Properties Dialog preference through the SDK's
`advconfig_entry_string` service and read its current semicolon-delimited field list at
submission. Split a draft only for a field in that list. A missing setting leaves punctuation
literal. An empty draft still removes the field.

## D-185. Check writability from the metadata cache

Refines D-183. F2 and Enter check absolute and portable-relative file handles and foobar2000's
cached read-only attribute. Skip a filesystem query on both paths. The asynchronous updater handles unknown
attributes and changes that have not yet reached the cache. With timing enabled, log the time
to read the draft and the time to enqueue the update.

## D-186. Exercise the shim's tag rules directly

The SDK-free shim tests use the same selection, cached writability, commit recheck, mixed
value, input validation and same-value rules as the foobar2000 bridge. The Rust tests
exercise the editor's dismissal routes and the stored column model.

## D-187. Show the captured track count beside the tag draft

When F2 takes more than one track, put the count at the trailing edge of the editor.
Reserve room so text selection and scrolling operate in the input portion. A narrow column
can borrow space from the same row to fit the label. Enter still submits directly.

## D-188. Preserve multiple values that require Properties

Refines D-184. Check the Properties setting when opening and submitting a draft.
A field outside the list is editable only when every target has at most one value.
Read failures are logged and use the same single-value policy for all fields.
Recheck the freshly read values in the updater before replacing them. A draft
also expires if the setting changes its interpretation. Configured fields split
at bare semicolons and skip following spaces, as seen in native Properties.

## D-189. Capture distinct local tag targets and let the updater check permissions

Refines D-183 and supersedes D-185's cached attribute check. F2 and Enter
check for local handles. The async updater checks current file permissions
and reports failures. A cached read-only value can outlive a change on disk.
Capture each distinct handle once, keeping the first occurrence, so the
editor count and the updater see the same targets.

## D-235. Start partial paints at the neutral shadow multiplier

**2026-12-06.** Extends D-171. Set the toolkit shadow multiplier to 1 before
choosing a full or partial paint. The borrowed multiplier is still restored on
exit. A partial visualizer paint must not inherit another caller's multiplier.
Would change if the toolkit makes the multiplier local to each painter.

## D-236. Preserve an unchanged host playlist name

**2026-12-06.** Extends D-157. Compare the field with the host's exact name
before trimming a proposed rename. Undo can restore host-supplied surrounding
whitespace, and accepting that value must not queue a different name. New names
still use the trimmed value. Would change if host names were normalized on input.

## D-237. Use the same text backend for the warm-up worker

**2026-12-06.** Extends D-046. The short-lived worker selects Swash explicitly,
as the main painter does, so its graphics object remains consistent if it ever
draws glyphs. The worker owns its own graphics object and is joined at window
destruction. Would change if mdplay deliberately changes its text backend.

## D-238. Retain a scrollbar cancellation through re-entry

**2026-12-06.** Extends D-174. If focus or capture is lost while a host call
holds the app borrow, latch the cancellation until the next successful app
borrow, before applying that operation. This prevents a queued repeat from
paging after the press was lost. The latch is window-thread local and cleared
on destruction. Would change if host calls could no longer re-enter the window.

## D-239. Record only successfully armed deadline timers

**2026-12-06.** Extends D-172. A deadline is recorded after `SetTimer` succeeds;
on failure, clear the record and kill any previously armed timer. A later sync
can retry instead of treating the failed deadline as already installed. Would
change if timer registration became infallible.

## D-240. Distinguish a tap spill from an unsupported buffer

**2026-12-06.** Refines D-167. A format whose requested buffer exceeds the
64 MiB PCM cap remains limited until a suitable run or format can be tried.
A spill that temporarily fills the cap drops a chunk and retries after the
reader drains it, without waiting for a new run. The original cap test keeps
its limit, refusal and recovery assertions on an intrinsically oversized
format; a separate spill test checks same-run recovery. Would change if a
bounded queue could reserve spill space without dropping audio.

## D-241. Keep tap instances passive without a playback context

**2026-12-06.** Extends D-166. Only the SDK's explicit playback context may
claim the shared tap writer. Converter instances and legacy instances with no
context pass audio through without capturing it. This avoids allowing a
Converter to seize the single writer, but means an unflagged host cannot use
the tap. Would change if the SDK exposed an equally reliable playback identity
for legacy instantiation.

## D-242. Release a retained stream when a paused reader switches source

**2026-12-06.** Refines D-170. A visible Before-DSP pane can close its reader
after settling while paused and retain the core backlog. Selecting After DSP
then releases that retained stream; an actively reading pane keeps it. Track
the reader's open state on the main thread, independently of pane visibility.
Would change if retaining the stopped reader's backlog were needed for an
After-DSP resume.

## D-243. Restore the spill-cap regression fixture

**2026-12-06.** Refines D-240. Keep the original 5-second, 108-write spill
fixture and its drain and new-run recovery. Its old expectations latched the
limit after the refused 109th write and refused another write after draining;
D-240 deliberately reverses those two expectations so a transient spill can
recover in the same run. The intrinsic oversize check remains unchanged.
Would change if spill pressure became a persistent format limit again.

## D-244. Retry the tray fallback and wait on a hide attempt

**2026-12-06.** Refines D-152 and D-155. A native icon failure falls back to
the accent image unless the shell timed out. A hide waits up to one second for
its current creation attempt, including an immediate retry after Explorer
restarts; polling a completed attempt first uses no wait budget. The combined
native failure and fallback can still exceed one second on the maker thread.
Would change if the toolkit exposed one deadline across both attempts.

## D-245. Reject an already-published flush during a seek burst

**2026-12-06.** Extends D-169. At each seek notification the main thread
snapshots the tap's published flush generation. Burst confirmation requires a
later flush as well as a matching output clock, so an earlier flush cannot be
mistaken for the latest seek. If the matching flush was published before the
notification, the ambiguous run stays on the core stream until a later boundary.
Thirty testbed seeks, including twenty intervals under 250 ms, all notified
before their flush, but do not establish an SDK ordering guarantee. Would change
if the SDK exposed a seek-to-flush correlation or a guaranteed ordering.

## D-190. Group playlists at two levels

**2026-12-06.** Group by offers Artist, then album and Album, then disc alongside
the existing choices. The first puts covers at the album level. The second
keeps one cover across the album and suppresses the disc header for a single
disc run. The shim formats both keys from one metadata read and marks run
starts and blank keys. D-018's worker threshold and D-060's blank headers
still apply.

## D-191. Give the grouping keys and header labels separate title-format scripts

**2026-12-06.** Custom grouping opens an editor seeded from the current preset
or the saved custom scripts. Apply writes the draft to the existing view
configuration. Cancel discards it. Each level can fall back to displaying
its key, and the subgroup key is optional. Header text and cover identity
have separate caches when the display script differs from the key or when
a subgroup's cover depends on both levels.

## D-192. Put a disclosure on each visible group header

**2026-12-06.** A disclosure click toggles a group or subgroup. The header text
keeps its selection and playback commands. Left and Right act around the
focused track. Explicit track reveals open enclosing groups. Child folds
survive closing and opening a parent. Folds last for the current playlist
structure and grouping keys.

## D-193. Keep folding and title formatting outside playlist paint

**2026-12-06.** Row offsets and art padding change on a fold or a map rebuild.
The painter uses visible row lookups to skip folded runs. The playlist reads
selection and formats only visible item ranges and visible headers, with the
existing cached cover lookup for the playing track. Header-only script edits
reuse the current grouping map.

## D-194. Discard group ranges on structural playlist events

**2026-12-06.** A playlist switch, reorder, insertion, removal or replacement
can change what an item index identifies. Discard the old map and its folds
when the event arrives. A pending rebuild shows flat rows. Metadata-only
events can keep their ranges while the worker runs.

## D-198. Reject oversized custom scripts as a whole

**2026-12-06.** A script field can hold a draft beyond 400 UTF-8 bytes. The
editor marks the field and blocks Apply until every script fits. Applying a
valid draft keeps the existing view format and its current reader limit.

## D-199. Give each collapsed header one keyboard stop and show its selection

**2026-12-06.** Revises D-192. Up, Down, PageUp, PageDown, Home and End follow
visible tracks and collapsed headers. A collapsed stop represents its first
track for foobar2000's focus and selection. Page movement still counts display
rows. Only Show Now Playing auto-expands a fold. Left and Right keep the
toggled header in view. Any selection in a folded range tints its header, and
a hidden focused track places its focus ring there. Read the range selection
when loading visible rows and draw the cached answer.

## D-195. Show flat tracks while an asynchronous metadata regroup runs

**2026-12-06.** Revises D-194. The playlist callback identifies changed
items but gives no field-specific guarantee for arbitrary key scripts.
Pending groups show flat tracks so newly formatted text cannot act on old
header ranges. Restore folds only if the returned map has the same runs.

## D-196. Finish a form’s mouse gesture inside the form

**2026-12-06.** When a left release closes a form, a following Windows
double-click message belongs to that gesture. Middle and side buttons use
the same form and edit-menu route. A consumed side press also takes its
release, keeping Windows from issuing a navigation command for it.

## D-197. Cache folded selection and follow visible playback headers

**2026-12-06.** Refines D-199. Read one packed host selection snapshot when
a folded header needs it. Reuse it until the selection or playlist structure
changes, and cache ranges against the current row map. The snapshot also
identifies a sole selection when every visible row is folded. A visible
folded header counts as visible for playback follow, without opening the fold.

## D-246. Keep tag edits on visible playlist rows

**2026-12-06.** Extends D-182. F2 captures tags only for a visible focused
track. If the editor loses its row during a reload, release the captured
handles and discard the draft before any write.

## D-247. Preserve the viewport and recheck external drops on rebuild

**2026-12-06.** Extends D-195 and D-200. Structural and metadata rebuilds
save the top track's pixel offset through the flat view. An automatic scroll
clamp keeps that anchor. A reload also re-evaluates an external drag's marker
at its last reported position, using the same lookup as the drop itself.

## D-248. Retry a failed folded selection read

**2026-12-06.** Extends D-197. A failed bulk read installs neither a snapshot
nor answers for folded ranges. The next load that needs the mask asks again.

## D-249. Reveal the focused track before opening its tag editor

**2026-12-06.** Refines D-246. F2 can reveal an existing display row that
is clipped or off-screen before opening its editor. A track hidden by a fold
has no display row for the editor. A later reload that hides the editor still
discards the draft.

## D-210. Style the surround of hosted Default UI elements

**2026-12-06.** The pane's exposed inset uses the same Look page colour that mdplay offers as
`ui_color_background`. A square pane reserves its existing hairline and an additional
device pixel of page around the child. Cards use their rounded outer edge and existing
corner clearance. The Look setting defaults on and reads the WIP's saved
`hosted-controls off` as an opt-out of the surround. mdplay paints the surround in
its own window with Win32 child clipping. Elements own their window procedures,
background, native controls, focus cues and drawing. A component that uses its
own palette can keep it.

## D-211. Match hosted fonts to the text roles in mdplay

**2026-12-06.** The element callback and foobar2000's UI configuration manager share the Look's
text, page, accent, selection and dark-mode answers. GDI supplies Segoe UI at
13 logical px by default, Segoe UI at 12 px for tabs and the status bar, and
Consolas at 13 px for the console. A change to either device size uses D-057's
font-change notification cycle. The previous handles stay valid until it completes.

## D-212. Keep a hosted surround opaque under the whole-window backdrop

**2026-12-06.** Refines D-210. The page around a visible, styled hosted element
is exempt from the Mica and Acrylic key pass so it matches the opaque SDK
background. Tab strips, the gaps between cards and the antialiased outside
corners retain their backdrop. Square surrounds snap both edges to device
pixels, and card clearance follows the inside of the rounded outline.

## D-213. Publish hosted themes on change and keep re-entrant window updates

**2026-12-06.** Look and accent changes publish immediately, as do DPI changes.
The System accent also follows the DWM colour broadcast. If a host call holds
the app borrow, the window keeps the latest geometry and colour and coalesces
system settings refreshes. The next free window sync applies them.

## D-214. Allocate the compact hosted font on first query

**2026-12-06.** Refines D-211. Startup creates the body and console handles.
The tabs and status bar share one compact handle created on demand. A new DPI
invalidates the cached font. Queried roles fall back to the available body or
system font when needed.

## D-215. Carry the startup maximize state into the first caption

**2026-12-06.** Refines D-213. Creating the app takes the current client size
and DPI from Win32, and takes the maximize state from the most recent `WM_SIZE`
that arrived before the app existed. The first caption then offers the same
action as the native window. Revisit if window placement is applied after app
creation.

## D-216. Hold a snapshot across hosted element notifications

**2026-12-06.** Refines D-211. Take strong references to the target instances
before calling into components. A notification can pump a shutdown, so check
that each handle still belongs to the snapshotted instance before notifying it.
New instances receive the current theme through their creation and query routes.
Revisit if the SDK makes those notifications non-reentrant.

## D-217. Prepare theme notifications before replacing fonts

**2026-12-06.** Refines D-211. Allocate the notification sequence and the
snapshots of SDK listeners and hosted elements before installing the new theme.
An allocation failure leaves the published colours and handles available. Skip
listeners that unregister during delivery. After delivery, release the previous
handles. Revisit if the SDK changes how long clients can retain borrowed handles.

## D-218. Finish re-entrant shutdown after releasing the app

**2026-12-06.** Refines D-216. If a hosted callback requests shutdown during
an app borrow, leave a pending request. A Rust entry point finishes it once
its handler has returned and the borrow is free. Detach the app before
destroying children and the window, then release the shim's cached services.
Revisit if foobar2000 gives the host a separate guaranteed shutdown phase.

## D-219. Acknowledge hosted theme and edit-mode publication

**2026-12-06.** Refines D-213 and D-217. The shim reports whether it committed
the requested state. It prepares the edit-mode snapshot before changing the
flag. Rust caches acknowledged values and retries failures on a subsequent
host sync. Revisit if the shim no longer needs to allocate notification state.

### D-218 follow-up on repeat shutdown and window creation

The completed state lasts until the next initialization. When the host's
creation hook shuts down before Win32 returns a window handle, initialization
destroys the returned window and reports cancellation before installing the app.

### D-212 follow-up on modal forms

The whole-window backdrop keys a hidden hosted pane as an ordinary pane. Use
the same modal-form check for the backdrop and hosted child visibility so that
opening Custom grouping or Look restores the material through the card.

## D-220. Typed visualizer range endpoints in the Look form

**2026-12-06.** The Look form exposes the frequency, bars and spectrogram range endpoints as text, beside the visualizer menu's presets. Finite values are clamped to the existing saved-setting limits and accepted only when the resulting pair is strictly ordered; the form reports errors and clamping while the last valid settings stay active. The shared form owns text input and undo.

Why: exact ranges are useful without losing the quick presets, and the existing limits keep analysis and drawing within their supported bounds. Would overturn it: a dedicated visualizer settings surface that offers the same input and validation more clearly.

## D-221. Validate range drafts as pairs

**2026-12-06.** Revalidate both displayed endpoints after either changes and save them together; clear their statuses on loading a Look. Why: the displayed values must agree with saved settings. Would overturn it: a form with explicit transactional Apply.

## D-222. Keep spectrogram history aligned with its frequency axis

**2026-12-06.** Frequency changes discard the picture and queued columns, while retaining the loudness meter; level changes recolour the retained picture even at rest. Why: history must not be labelled or coloured using unrelated settings. Would overturn it: retaining enough source data to rebuild old columns accurately.

## D-223. Honour narrow ranges and the spectrogram encoding

**2026-12-06.** Render valid narrow ranges without widening them. Spectrogram settings use -127 to 0 dBFS, and byte zero remains silence; older lower floors are bounded on reading. Bars keep their full floating-point range. Why: scales and hover readouts should describe the signal actually rendered. Would overturn it: a higher-precision spectrogram encoding.

## D-224. Explain unavailable frequencies and draw dense bars

**2026-12-06.** Warn when the whole selected range is above the source's Nyquist frequency and retain at least one device pixel per visible bar. Why: an empty or invisible spectrum needs an explanation or a visible mark. Would overturn it: a display that adapts its range or bar count with explicit user consent.

## D-225. Measure entry through the first nonempty client paint

**2026-12-06.** Extends D-046 and D-168. With timing enabled, the UI thread records
entry to window creation and consumes that timestamp at the end of the first
nonempty paint with a device context, after both ordinary and frosted GDI calls.
The phase log includes the graphics constructor inside app setup. The shim still
times the Rust init call. Keep wall time, including the wait to enter WM_PAINT,
as the startup budget. An empty update region at the off-screen test coordinates
gave no first-blit sample. Use the never-shown desktop from CODE for this check.

The timing-only build `c10f2ee` has the startup behavior of `84e67b1`. Each build
used foobar2000 x64 2.26.3, a stopped profile with two saved four-minute silent tracks in one
album, and two independently copied profiles per Windows launch context. Each copy's
first process was profile-cold. Three restarts of one and two of the other supplied
the warm samples. Windows file and font caches stayed enabled. The two files live in a sibling marked
testbed within the same worktree, so the saved relative paths resolve in every copy,
including the Default UI comparison. Preliminary timings used copied profiles whose
paths no longer resolved. Those traces are excluded from the matched tables.

## D-226. Present the pending first frame before registering file drops

**2026-12-06.** The largest normal-account phase on main was waiting for the host's
message loop to dispatch WM_PAINT. Once the shim sets the parent HWND for hosted
elements, `mdp_ui_ready` services the invalid region of a visible, non-minimized
window with `UpdateWindow`. The hooked window procedure still does the actual drawing
and presentation. The frame and app use the same saved Look. The existing font worker
overlaps window creation. Earlier presentation gives it less time before the draw.

A trial that still registered drops before painting reached 50.78 and 53.62 ms in
two of seven starts. File acceptance and OLE registration now run on the UI thread
after the paint and before returning the HWND to foobar2000. The ordinary fallback
and teardown remain in effect when OLE registration fails. The first-frame regression
compares actual trace order on a private desktop. It failed on main's queued first
paint and on a DLL with drop registration restored ahead of the synchronous paint.

Normal-account phase medians in milliseconds follow. Each column summarizes phases
independently. The two cold observations are averaged. The measured full span is
computed separately in each process.

| Wall-time phase | Main warm | Branch warm | Main cold | Branch cold |
|---|---:|---:|---:|---:|
| Window creation and show | 9.42 | 8.44 | 12.85 | 9.35 |
| Graphics constructor | 0.24 | 0.33 | 0.36 | 0.33 |
| Remaining app setup, including playlist | 15.02 | 10.12 | 25.98 | 12.03 |
| Clock setup | 0.06 | 0.07 | 0.06 | 0.22 |
| File-drop setup before paint | 11.15 | 0 | 11.68 | 0 |
| Window sync | 2.49 | 0.28 | 0.33 | 1.10 |
| Remaining init, including timing log | 0.73 | 0.42 | 1.27 | 0.45 |
| Init return to paint dispatch | 47.96 | ≈0 | 65.88 | ≈0 |
| BeginPaint and software draw | 21.83 | 17.51 | 28.92 | 20.02 |
| GDI presentation | 0.19 | 0.32 | 0.35 | 0.31 |
| **Entry to first blit** | **109.62** | **36.16** | **147.63** | **43.78** |
| File-drop setup after paint | 0 | 5.19 | 0 | 5.98 |

| Launch context and fixture | Main full spans (ms) | Branch full spans (ms) |
|---|---|---|
| Normal, five warm | 119.63, 107.68, 113.90, 109.62, 105.07 | 40.98, 44.21, 35.29, 36.16, 33.31 |
| Normal, two cold | 172.96, 122.30 | 49.17, 38.39 |
| Sandbox, five warm | 133.35, 126.46, 264.88, 138.96, 132.80 | 84.60, 94.54, 105.76, 93.40, 96.83 |
| Sandbox, two cold | 223.48, 124.48 | 93.48, 96.57 |

Each DLL ran under both accounts. Main graphics construction took 0.21–0.44 ms
normally and 75.59–205.68 ms in the sandbox. The branch took 0.29–0.42 ms normally
and 64.16–81.13 ms in the sandbox. The normal-account results are direct measurements.
No estimated sandbox penalty was subtracted.

## D-227. Keep synchronous small-playlist grouping for the first frame

**2026-12-06.** Retains D-018. A preliminary normal-account private-memory run
with unresolved media paths took 117.12 ms through the first blit, including
103.08 ms inside the two-track host
group build. The timer covers the item snapshot, metadata access, key formatting
and installation. It does not distinguish which SDK call waited. The same build's
five two-track follow-ups took 30.37–45.50 ms through first blit, with 4.14–8.19 ms
in the group build. In five alternating runs a probe using the existing per-handle
read took 5.79–9.18 ms for grouping. Both produced one album. Keep the batch path
and the current first-frame headers. A verified metadata version or an SDK trace
that isolates the occasional stall would justify revisiting the read.

Five further launches using that preliminary profile passed the order test
at 35.84, 41.30, 30.89, 40.42 and 40.51 ms. All 275 shot files match the baseline.
The stopped and 150% scale shots took 0.83 and 1.89 ms before, 0.88 and 1.94 ms
after. The largest branch shot time was 8.46 ms for the 150% colour picker (7.58 ms
before). In the five-state 60 s probe, stopped / paused / stopped-minimized CPU
growth was 0 / 0 / 0 ms before and 16 / 0 / 0 ms after. With both tracks
accessible, paired 15 s samples gave private memory above Default UI of
5.0 / 3.6 / 3.6 MiB stopped / playing / paused before and
4.7 / 3.0 / 3.0 MiB after. The optional picker benchmark at 150% and default shadow
measured 8.04 ms median in one run and 7.65 ms on repeat (12.53 ms p95).

## D-228. Count the host's playlist load in the large-playlist budget

**2026-12-06.** The 100,000-item cross-check repeated the testbed's 24 saved silent
track entries in its closed portable playlist after the M3U import exceeded five
minutes. Both DLLs read 100,000 entries and reported 25,000 groups on the worker.
Two ordinary private-desktop starts measured 99.44 and 98.16 ms on main and 61.84
and 59.49 ms on the branch. Five later starts of the delivery DLL measured 37.85,
31.12, 29.01, 30.52 and 30.49 ms. All five passed the order regression.

A separate shim probe accumulated time in each host read during initialization.
Five starts spent 10.84–11.53 ms in playlist count, 2.50–4.93 ms in visible row
formatting, 1.17–1.29 ms in group setup and 1.63–1.98 ms in the status total.
The count and visible rows are inputs to this frame. Keep those calls inside the
reported wall span. The worker still finishes the full group map after the first
frame. None of these measurements establish a hard upper bound on host latency.

## D-229. Compare both builds back to back on the same playable fixture

**2026-12-06.** The absolute times varied while other jobs used the machine.
After the other worktree benchmarks, run the normal-account two-track series again,
baseline first and delivery build immediately afterwards. COM setup remains after
presentation. The main thread enters the paint almost immediately on the branch.
Values are independent medians in ms.

| Phase | Main warm (5) | Branch warm (5) | Main cold (2) | Branch cold (2) |
|---|---:|---:|---:|---:|
| Window creation and show | 5.92 | 4.89 | 6.48 | 5.48 |
| Graphics constructor | 0.28 | 0.21 | 0.27 | 0.20 |
| Other app setup, including playlist | 5.04 | 3.68 | 7.40 | 4.50 |
| Clock setup | 0.03 | 0.03 | 0.04 | 0.04 |
| File-drop setup before paint | 5.13 | 0 | 6.50 | 0 |
| Window sync | 0.54 | 0.24 | 0.41 | 0.19 |
| Remaining init, including timing log | 0.27 | 0.28 | 0.33 | 0.22 |
| Init return to paint dispatch | 27.90 | ≈0 | 37.93 | ≈0 |
| BeginPaint and software draw | 8.18 | 10.28 | 15.19 | 9.91 |
| GDI presentation | 0.19 | 0.19 | 0.31 | 0.20 |
| **Entry to first blit** | **52.42** | **19.73** | **74.83** | **20.73** |
| File-drop setup after paint | 0 | 4.27 | 0 | 4.57 |

The main warm spans were 59.24, 49.42, 52.42, 62.52 and 48.97 ms. The cold spans
were 90.02 and 59.64 ms. The branch measured 25.53, 19.73, 22.30, 19.33 and
17.87 ms warm, and 22.01 and 19.44 ms cold. Across this repeat and D-226, all 14
matched normal-account branch starts with playable tracks met the 50 ms budget.

## D-229.1. Measure startup with and without native hosted elements

The baseline is the runtime from main at `84e67b1` with the timing probe from `c10f2ee`.
The middle column in each layout is the branch submitted for review at `1da6239`.
Each build used the same foobar2000 2.26.3 x64 program files, two playable silent tracks,
Spotify component and unopened Windows desktop. For each layout, two newly seeded profiles
provided two cold starts and five further processes provided the warm starts. Windows file
and font caches stayed enabled. The hosted layout contained a playlist and two visible
native children. The installed catalog identified Console as
`5b652d25-ce44-4737-99bb-a3cf2aeb35cc` and Spotify as `c8a54f61-2b7d-4e93-910c-5a6e24f83bd7`.
Both native child HWNDs were confirmed on every measured hosted start. The first-frame
timer ends at the parent's first nonempty GDI presentation. The reviewed build created
both children after UI init returned on all seven starts. The earlier branch created both
inside init on all seven.

**Warm medians in milliseconds**

Each phase is aggregated independently.

| Phase | Plain main | Plain pre-review | Plain fixed | Hosted main | Hosted pre-review | Hosted fixed |
|---|---:|---:|---:|---:|---:|---:|
| Window creation and show | 6.47 | 5.16 | 4.74 | 4.52 | 4.80 | 4.50 |
| Graphics construction | 0.26 | 0.22 | 0.20 | 0.21 | 0.21 | 0.21 |
| Remaining app state and playlist load | 3.89 | 3.65 | 3.42 | 2.84 | 3.16 | 3.32 |
| Frame clock | 0.03 | 0.03 | 0.03 | 0.02 | 0.03 | 0.03 |
| Drop setup before paint | 5.02 | 0 | 0 | 4.08 | 0 | 0 |
| Window sync | 0.23 | 0.20 | 0.19 | 0.16 | 0.15 | 0.15 |
| Remaining init | 0.24 | 0.22 | 0.19 | 0.22 | 0.23 | 0.18 |
| Init return to paint dispatch | 24.59 | ≈0 | ≈0 | 21.59 | ≈0 | ≈0 |
| Software draw including BeginPaint | 5.83 | 9.19 | 9.47 | 4.81 | 8.21 | 8.90 |
| GDI presentation | 0.19 | 0.19 | 0.18 | 0.16 | 0.55 | 0.18 |
| **Entry to first blit** | **53.48** | **18.41** | **18.69** | **40.47** | **17.70** | **18.16** |
| Drop setup after paint | 0 | 4.93 | 7.75 | 0 | 2.38 | 4.96 |

**Profile-cold medians in milliseconds**

| Phase | Plain main | Plain pre-review | Plain fixed | Hosted main | Hosted pre-review | Hosted fixed |
|---|---:|---:|---:|---:|---:|---:|
| Window creation and show | 7.19 | 5.54 | 4.27 | 4.80 | 4.47 | 4.65 |
| Graphics construction | 0.33 | 0.20 | 0.21 | 0.21 | 0.21 | 0.24 |
| Remaining app state and playlist load | 9.39 | 4.55 | 3.19 | 3.13 | 3.31 | 3.80 |
| Frame clock | 0.04 | 0.03 | 0.03 | 0.04 | 0.04 | 0.04 |
| Drop setup before paint | 5.83 | 0 | 0 | 4.06 | 0 | 0 |
| Window sync | 2.29 | 0.17 | 0.20 | 0.16 | 0.14 | 0.23 |
| Remaining init | 0.68 | 0.19 | 0.20 | 0.18 | 0.19 | 0.23 |
| Init return to paint dispatch | 31.93 | ≈0 | ≈0 | 23.03 | ≈0 | ≈0 |
| Software draw including BeginPaint | 10.04 | 11.62 | 9.31 | 5.00 | 9.15 | 10.67 |
| GDI presentation | 0.26 | 0.20 | 0.18 | 0.17 | 0.17 | 0.29 |
| **Entry to first blit** | **67.97** | **22.48** | **17.57** | **40.77** | **17.67** | **20.16** |
| Drop setup after paint | 0 | 8.27 | 4.35 | 0 | 2.26 | 5.56 |

A temporary counter at the full raster pass, after the partial-paint return, recorded full
draws through the stopped startup and exit. A second probe recorded each successful native
child creation. The launcher sampled kernel plus user CPU time for the host process two
seconds after launch, before sending /exit. This includes deferred setup and host work.
The Windows CPU accounting increment was 15.625 ms.

| Layout and measure | Main | Pre-review | Fixed |
|---|---:|---:|---:|
| Plain full paints across seven starts | 2 each | 3 on six, 2 on one | 2 each |
| Hosted full paints across seven starts | 2 each | 2 each | 1 each |
| Plain startup CPU, warm / cold median (ms) | 140.63 / 187.50 | 125.00 / 164.06 | 125.00 / 148.44 |
| Hosted startup CPU, warm / cold median (ms) | 140.63 / 203.13 | 125.00 / 179.69 | 125.00 / 171.88 |

The second plain paint draws the missing-art glyph after the art worker replies. The hosted
layout has no album-art pane. An unchanged status override previously invalidated both
layouts at startup. The fixed traces show successful OLE registration on every run.
Across five further starts with 100,000 items and 25,000 groups, main took 49.74–62.29 ms
and the fixed build took 27.65–35.08 ms. The grouping worker finished after the first blit.

The normal-account budgets above are raw wall times. To isolate the managed account's
graphics cost, seven new processes per account ran the same test executable and timed
only the first `Gfx::new` without a window or warm-up worker. The medians were 1.57 ms
normally (1.47–1.84) and 77.87 ms managed (75.74–156.37). The in-host graphics phase
above includes the benefit of the normal worker head start. D-226 contains the separate
managed whole-window runs. No fixed overhead was subtracted from a first-frame span.

The actual main and fixed shot executables rendered all 275 PNGs byte for byte identically.
The slowest warm shot took 7.32 and 7.36 ms respectively. The two-track Default UI comparison
measured added private memory of 4.5 / 4.4 MiB stopped, 2.6 / 3.1 MiB playing and 2.6 / 2.4 MiB
paused (main / fixed). Fault-injection builds made the early hosted gate, raster reuse,
unchanged status and presentation/drop ordering checks fail. The previous PowerShell
checker also failed the new trace suite when presented with an outcome-free drop line.

In the separate 60 s state sweep, both builds used 0 ms stopped, paused and stopped-minimized.
Main / fixed playback CPU was 578 / 906 ms visible and 281 / 156 ms minimized.
The measured worktree release package also passed the first-frame checker on both layouts
with the probes removed (17.32 ms plain and 18.18 ms hosted).

The 150% edit-menu p95 crossed 8 ms in two full-overlay runs of the fixed executable
(8.30 ms in a preliminary run and 8.02 ms in the first matched pair). Reversing the
order gave 7.73 ms on main and 6.68 ms fixed. Four further paired 121-frame edit-menu
processes gave 6.51, 5.74, 5.55, 5.54 ms on main and 6.00, 6.15, 5.51, 6.27 ms fixed.
The reverse-order picker medians were 7.44 / 7.42 ms and palette p95s were 6.57 / 6.05 ms.

The first three paired 60 s stopped samples used a fresh process per sample, a two-second
startup window and five more seconds to settle. Main used 0, 15.625 and 15.625 ms of process
CPU at 22.03%, 15.87% and 11.91% whole-machine utilization. The fixed release used 31.25,
0 and 0 ms at 16.08%, 12.63% and 12.81%. The builds, frame tests and playback measurements
in this worktree had finished. Other worktrees were still compiling.

During a further 20-minute check, fresh trials began after a five-second interval at or below
10% total utilization with no observed compiler processes. One main trial sustained that level
over 60 s (9.82% machine use, 15.625 ms process CPU). The four fixed trials averaged 22.73%,
12.26%, 11.09% and 13.54% machine use. They consumed 0, 0, 15.625 and 31.25 ms of process CPU.

For a final matched check, both stopped processes ran on separate private desktops for 12 minutes.
Counters were sampled about once a second. Starting with the lowest system load and excluding
overlapping intervals gave the following three windows. Process CPU did not enter the selection.

| Interval (s) | Machine busy | Main CPU (ms) | Fixed CPU (ms) |
|---:|---:|---:|---:|
| 60.68 | 19.84% | 0 | 31.25 |
| 60.65 | 17.44% | 15.625 | 0 |
| 60.57 | 14.1% | 31.25 | 62.5 |

Shared-machine activity prevented three qualifying quiet windows per build. The repeated
whole-process samples establish the observed variation. A quiet-machine zero-CPU result remains open.

## D-229.2. Open the hosted-element gate after core initialization

The early WM_PAINT presents mdplay's parent bitmap. An element may ask foobar2000 for
its main window while being instantiated, so initquit::on_init posts WM_HOST_INITIALIZED
after UI init has returned the HWND. Receipt enables hosted creation. A refused post
opens the gate and invalidates the client. If the readiness handler finds App borrowed,
it requests a paint that can perform the sync once App is free. A hidden window syncs on
its next paint. Tests dispatch both window messages and count children in the fake host.

**The hosted first-frame figures in D-229.1 end before either native panel exists.**
Fable observed panel creation 18–38 ms after on_init. That interval starts at a different
event and cannot be added to the recorded first-frame medians to obtain a panel-ready median.

## D-229.3. Reuse the rasterized bitmap on exposure

WM_PAINT still presents the exposed rectangle. App::paint_if_needed composes new pixels
only for a dirty full frame or a pending seek or spectrum band. The retained bitmap serves
unchanged exposures and repeated clears of an already-empty status override. A changed
caption, a failed hosted slot or completed visible artwork still invalidates its pixels.

## D-229.4. Subscribe before reading the first playlist snapshot

This replaces D-018's on_init clause. Install the playlist, active-playlist and order
listeners before App reads its initial state. Real notifications then cover the interval
through on_init, including same-count changes. Successful subscription avoids a synthetic
startup reload. If early registration fails, on_init retries and reconciles the playlist
strip, rows and groups. The listener group unwinds together on a partial registration failure.

## D-229.5. Compare first paint and stopped CPU with main at 8a22521

The UI thread presents the retained parent bitmap before returning control to the host.
The hosted timer ends before Console and Spotify exist. The testbed checked for their
visible child windows after startup. Panel-ready time was outside this probe.

The normal-account comparison used the two-track fixture, identical program files and a
private desktop. Main had the timing-only patch from c10f2ee. The merged build used the
shipping DLL. For each build and layout, two freshly seeded profiles supplied two cold
starts and five subsequent processes supplied the warm starts. OS caches stayed enabled.
The cells give warm / profile-cold medians in milliseconds. Medians are taken per phase.

| Phase | Plain main | Plain merged | Hosted main | Hosted merged |
|---|---:|---:|---:|---:|
| Window creation and show | 4.03 / 3.71 | 3.96 / 3.65 | 3.66 / 3.91 | 3.78 / 4.88 |
| Graphics construction | 0.23 / 0.22 | 0.23 / 0.21 | 0.21 / 0.21 | 0.21 / 0.30 |
| Remaining app and playlist | 2.35 / 2.43 | 2.30 / 2.28 | 2.19 / 2.38 | 2.19 / 3.41 |
| Frame clock | 0.03 / 0.03 | 0.03 / 0.03 | 0.03 / 0.05 | 0.03 / 0.04 |
| Drop setup before paint | 3.50 / 3.66 | 0 / 0 | 3.68 / 3.72 | 0 / 0 |
| Window sync | 0.15 / 0.17 | 0.16 / 0.18 | 0.14 / 0.16 | 0.17 / 0.26 |
| Remaining time before dispatch, excluding wait | 0.13 / 0.14 | 0.12 / 0.13 | 0.13 / 0.15 | 0.12 / 0.15 |
| Wait from init return to paint dispatch | 18.96 / 20.93 | 0 / 0 | 19.56 / 20.64 | 0 / 0 |
| Software draw including BeginPaint | 4.82 / 5.04 | 8.64 / 10.06 | 4.27 / 4.56 | 7.63 / 12.72 |
| GDI presentation | 0.21 / 0.21 | 0.19 / 0.17 | 0.17 / 0.21 | 0.17 / 0.28 |
| **Entry to first parent blit** | **34.46 / 36.55** | **15.75 / 16.71** | **34.33 / 36.01** | **14.16 / 22.02** |
| Drop setup after paint | 0 / 0 | 4.14 / 4.18 | 0 / 0 | 3.89 / 5.80 |
| Host process CPU through two seconds | 109.38 / 101.56 | 109.38 / 85.94 | 125.00 / 148.44 | 109.38 / 179.69 |

All 14 first paints on the merge took 14.11–27.83 ms, compared with 32.67–44.82 ms on
main. All 14 merged traces passed the ordering and successful registration assertions.
With 100,000 playlist items, the five first paints took 47.45–57.14 ms on main and
25.23–36.87 ms on the merge. These are raw elapsed times. The separate same-binary
graphics calibration under the two accounts is recorded in D-229.1.

Before merging, three pairs compared production main at 8a22521 and the startup branch at
b4eec5d in the same stopped, visible testbed. Each process settled for seven seconds.
Get-Process checked cargo, rustc and foobar2000 before launch and approximately once per
second during measurement. Thirteen interrupted attempts were discarded. Accepted
intervals lasted 60.56–60.70 seconds with only the measured host among those processes.

| Pair | Main CPU ms | Branch CPU ms | Machine busy, main / branch | Private MiB, main / branch |
|---|---:|---:|---:|---:|
| 1 | 15.625 | 31.250 | 3.50% / 3.42% | 14.73 / 14.81 |
| 2 | 15.625 | 46.875 | 4.40% / 5.94% | 14.55 / 14.69 |
| 3 | 15.625 | 15.625 | 4.04% / 5.08% | 15.08 / 14.86 |

The host used one to three 15.625 ms accounting ticks in each interval. Both builds
missed the zero-growth stopped CPU budget. These process totals include foobar2000
and its other loaded components.

Five single reversions failed their intended assertions. Calling dui_sync on the early
paint produced one child where the test expected zero. Omitting the readiness flag
produced zero where it expected one. Ignoring a refused native post and skipping the
retry while App was borrowed each failed the pending-paint assertion. Forcing registered
on an OLE failure produced the wrong trace text. Restoring the code passed all five
startup tests. The outcome test also checks the RegisterDragDrop HRESULT.

Against a matched Default UI copy, added private memory stopped / playing / paused was
4.7 / 3.6 / 3.5 MiB on main and 4.4 / 3.6 / 3.6 MiB on the merge. All 288 shot files
matched main by name and SHA-256. The slowest warm shot was look-colour-150 on both
builds, at 10.09 ms on main and 7.09 ms on the merge.

## D-229.6. Deliver queued window changes before deferred hosted creation

A first WM_PAINT can call the host hook while the shim is still in init. If that hook
shuts down the window, mdp_ui_ready reports failure and skips drop registration. The
shim propagates cancellation. During App construction the borrow covers early playlist
subscription and the initial snapshot, so a nested shutdown waits for that borrow.

The first paint still draws the parent before hosted readiness. A refused readiness post
or a busy App requests a later paint. Both the paint and the readiness handler apply
latched DPI and theme changes before they can instantiate a child. The startup hook
test failed on an unconditional successful return after shutdown. The fallback test
failed when paint skipped delivery of window changes: the fake host saw child creation
and placement before the 150% theme. Both assertions passed with the changes restored.

On the same two-track testbed and normal account, five warm starts per layout and
build followed an excluded priming start. Main at 4f3ceb5 had only a first-blit timing
probe. The merge ran its production DLL. Each start checked for competing cargo, rustc
and foobar2000 processes. The merged trace had to pass first-frame.ps1, and the hosted
fixture had to expose the native child windows after startup.

| Layout | Main median (range), ms | Merge median (range), ms |
|---|---:|---:|
| Plain | 34.56 (33.22–36.12) | 16.09 (15.40–16.21) |
| Console and Spotify | 35.08 (32.77–53.59) | 14.89 (14.50–15.21) |

The span ends at the first parent blit. Native hosted creation follows that endpoint on
the merged build.

Three alternating 60-second stopped pairs used the unmodified release DLLs, the same
visible plain profile and a seven-second settling period. A one-second process check
discarded intervals with competing builds or hosts. No competing cargo, rustc or
foobar2000 process appeared in the accepted intervals.

| Pair | CPU ms, main / merge | Million cycles, main / merge | Thread context switches, main / merge | Machine busy %, main / merge |
|---|---:|---:|---:|---:|
| 1 | 31.250 / 62.500 | 57.5 / 132.8 | 352 / 481 | 6.83 / 3.07 |
| 2 | 78.125 / 31.250 | 169.5 / 100.7 | 975 / 416 | 2.95 / 3.92 |
| 3 | 31.250 / 46.875 | 58.4 / 77.5 | 384 / 401 | 5.65 / 6.44 |

Both processes accumulated 140.625 ms across their three samples. Context switches
are deltas for threads present at both endpoints, and cycles cover the whole process.
CPU is accounted in 15.625 ms increments. The previous branch-only excess did not
reproduce consistently. Both builds still have measurable stopped host CPU.

On matched Default UI copies, added private memory was 5.0 MiB stopped, 3.7 MiB
playing and 3.7 MiB paused on both builds.
The slowest warm shot in the image comparison took 7.35 ms on main and 8.00 ms on
the merge. Three repeats on the merge peaked at 7.87, 7.63 and 8.41 ms. The last
peak was the 150% hosted-panel and visualizer Look form. The strict 8 ms shot budget
was missed on that run. The shot timings were collected separately from quiet startup.

For attribution, temporary builds counted messages at entry to the mdplay window procedure
during seconds 7 through 67. Both message maps were empty, including WM_PAINT, WM_TIMER,
the frame clock and hosted readiness. Thread start addresses and context-switch deltas
identified the busiest thread on both builds in msctfmonitor.dll at the same relative
address (335 / 342 switches, main / merge). A foo_librespot.dll thread accounted for
66 / 83 switches. The window-owning thread had 4 / 7. A competing process appeared after
launch in each diagnostic run, so these runs are used only for attribution. The quiet
production pairs above supply the CPU comparison. The observations support ordinary
host-process variation as the explanation for the earlier gap.

## D-031.1. Composite menu opacity with the underlying frost and finish dismissal before Preferences

Revises D-031's menu curves. The menu painter takes the toolkit frost key. For a
whole-window backdrop, mdplay resolves the menu footprint with its own pane veils
and card-corner coverage before blending. The toolkit already handles keyed
premultiplied blending. Leaving the key unset on main mixed two alpha tags, 254
and 255, which turned a continuous opacity change into an abrupt compositor switch.

Menu entry uses 167 ms linear progress for both the fade and the drop. Exit uses
the 100 ms Fluent web token with linear opacity. The existing speed ratios and
display-frame schedule apply to both. Toolbar Preferences and Switch to Default UI
dispatch after the closing menu has been painted out, so synchronous native setup
can occupy the UI thread without holding a half-drawn menu on screen.

At 1100 by 700 with the real frame-clock thread at 60 Hz and simulated acrylic,
Fluent and Soft frame intervals were 16.7 to 17.3 ms on both versions.
The Soft opening pixel on main went from alpha 150 to 152 to 255 in 34 ms.
With the key supplied, its first five frames were 150, 157, 164, 171 and 179.
Soft dismissal finished on the 153 ms frame instead of the 254 ms frame.
The largest paint in the Snappy, Fluent and Soft traces across Side and Window
reach was 3.90 ms on main and 3.28 ms here. The slowest warm shot took 7.83 and
7.33 ms respectively. Three 10-second samples of stopped testbed CPU each
measured zero on both builds.

## D-250. Keep the tap on the playing clock through batched DSP output

**2026-12-06.** Amends D-169 and D-240. With ARDFTSRC after the tap on
foobar2000 2.26.3, the 44.1 kHz tap queued 14 seconds while the 96 kHz output
probe saturated at three seconds. A wider probe measured the output arriving
in blocks and several seconds behind the tap's buffered end. The guard from
2fd6b87 treated the queue difference as sustained drift and retired the run.

For anchored runs, compare changes in the offset between the playing position
and the audible stream clock. Continue reading queued PCM during long intervals
between writer calls. Allow up to eight queue sections for same-run,
same-format PCM pressure under the existing 64 MiB sample cap. A contiguous
tap head waiting for the playhead returns no frames and stays live, so the
analysers do not jump to the downstream rate on an empty poll. The explicit
gap, seek, and unanchored-run fallback paths still apply.

The off-screen testbed delivered 44.1 kHz tap PCM throughout the observed
silent playback and to the end of a 25-second, 440 Hz tone with 96 kHz
ARDFTSRC output. Neither run logged a fallback or a gap. The largest sampled
PCM allocation was 9.81 MiB. Warm paint and blit p95 stayed below 1 ms in
the matched playback spans. The shim checks cover deep batching, real clock
drift, draining between writer calls, and keeping the tap live on an empty
poll. The new assertions failed against their respective reverted code.

## D-031.2. Preserve Fluent and Snappy menu motion and reserve the linear fade for Soft

The owner revised D-031.1 after reviewing the motion shots. Fluent retains D-031's
167 ms decelerating entry and 167 ms accelerating exit. Snappy uses the same curves
over 110.22 ms. Each menu's displacement and opacity use the same entry progress.
Soft opens linearly over 250.5 ms and closes linearly over 150 ms. Off remains immediate.
Every speed uses D-031.1's frost compositing and native Preferences handoff.

Five Fluent shots return to the corresponding frames on main at `cdfde59`:

- `motion-unfold` shows the order dropdown unfolding below its field at 60 ms.
- `motion-drop` shows the full-height order dropdown fading and dropping into place at 60 ms.
- `motion-closing` shows the dismissed order dropdown fading over the seek bar at 130 ms.
- `motion-bar-unfold` shows Edit unfolding beneath its menu-bar title at 60 ms.
- `motion-submenu` shows the playlist's Sort submenu sliding in beside its parent at 60 ms.

Two shots show the Soft states on acrylic with Cards and 35% pane frost:

- `backdrop-soft-drop` shows the order dropdown halfway through entry at 125 ms.
- `backdrop-soft-closing` shows the same dropdown halfway through dismissal at 75 ms.

The Windows dispatch tests count Preferences calls at the fake host. The completed
paint releases the command through `sync_window`. Hiding during the fade releases it
through `WM_SHOWWINDOW`. Repeating either notification dispatches the command only once.

The reviewed build reproduced all 317 existing PNGs byte-for-byte against cdfde59.
The 1100 by 700, 60 Hz Side-reach acrylic trace measured Fluent entry/exit at
169.3/169.6 ms on main and 168.9/169.2 ms here. Soft measured 253.7/253.5 ms
on main and 254.5/152.7 ms here. The first four Soft entering pixel alphas
were 150, 152, 255, 255 on main and 150, 157, 164, 171 here. The largest
paint across both reaches and all three speeds was 3.87 ms on main and
4.34 ms here, under the 8 ms budget. Three 10-second stopped CPU samples
on the merged DLL were all zero.

## D-021.1. Release the art queue independently of extractor completion

**2026-12-06.** Amends D-021's one-worker rule. On main an extractor could throw
`exception_aborted` without mdplay having cancelled anything. The only completion
path then returned early. On a fresh testbed start the group worker published four
albums, but the first abort prevented the grouped column from receiving any covers.

Each dispatched attempt owns a three-second SDK timer on the main thread. Expiry
signals its abort and releases the slot. The generation check discards a late
delivery even if another request is already running. Retries keep the original
request id, handle, size and picture order. A missing reply or an extractor error
can retry once after one second. A miss within the first 30 seconds of component
loading gets the same allowance. Completed misses then follow D-077. Remote
and unrecognized paths still follow D-079.

Third-party code can ignore abort. The shim permits three live workers, at most
two for one path, so both attempts for a single blocked track leave room for other
covers. Multiple permanently blocked paths can exhaust the limit. SDK split tasks
retain the host shutdown reference until they actually exit. All deadline and retry
timers are released at completion or cancellation.

## D-251. Put the Look controls on six category pages

**2026-12-06.** The owner approved Theme, Window, Bars, Playlist, Visualizer and Advanced.
The left list selects one page at a time. Below 700 logical px the same rows appear in a
headed scroll. The form uses Colours, Accent colour, Panels, Animation, Glass, Glass covers,
Panes see-through, Playlist see-through, Play and pause, and Menus open with. The colour row
appears for Custom. Glass controls explain when a choice is unavailable. Toolbar, playlist
and visualizer menus retain their commands, with directions from their Look pages.

## D-252. Apply built-in and profile-folder Look presets from one row

**2026-12-06.** This replaces the Open and Save section in D-042. Preset offers Default, Light,
Warm, Cool and Solid, then names from the foobar2000 profile's `mdplay/looks` folder, Browse
for a file… and Open presets folder. Solid disables glass and animation. Opening the dialog or
the dropdown refreshes the capped list. The chosen file is read with the D-042 4 KiB limit.
Save as… starts in that folder and makes the saved file current. The stored `preset` name,
source and signature let the dialog show modifications and handle a missing file. An invalid
file leaves the look in place and reports the filename below Preset and in the console.

## D-253. Keep omitted behaviour keys and let the dialog undo a preset

**2026-12-06.** This replaces D-042's whole-look replacement and lack of preset undo. It
also replaces D-110 and D-113's exclusion of behaviour settings from look files. A preset
uses defaults for missing appearance keys and keeps current values for missing behaviour
keys. Save as… writes a full look, including Minimize and close, Tray icon, Status text
format, Window title format, Tray tooltip format and Match hosted panels. It includes
their default values. The modified label
compares known appearance keys. A successful preset choice or reset gives the footer one
Undo to restore the prior look and preset identity. The next edit, a successful Save as…,
or closing the dialog discards that snapshot.

## D-254. Reset the preset's appearance in place

**2026-12-06.** The left footer applies Default immediately. It restores every appearance row,
toolbar buttons, the album art column and visualizer choices and ranges. The behaviour
settings and pane layout stay as set.

## D-255. Add category pages and a footer action to the shared settings form

**2026-12-06.** Look keeps the toolkit's themed settings form, draggable numbers, colour picker,
text undo and labelled edit menu. The form opts into laying out, drawing and routing input only
to the selected category. The footer reports a secondary action. The action row's reported
menu can be labelled like a dropdown, populated at opening and placed beside a secondary
button. Existing callers retain their current layout and input.

## D-256. Compare palette shots under the same Windows account

**2026-12-06.** The three unfiltered palette shots differed only over the checkmark text
hint. Running the same main and merge executables under each Windows account reproduced
both versions of the glyph. Main and the merge match byte for byte within each account.
The desktop account reproduces the original main and pre-merge shots, and the sandbox
account reproduces the original merge shots. The toolkit shapes the hint with the Windows
account's font fallback. Compare `palette.png`, `palette-light.png` and `palette-150.png`
from both builds under the same account.

## D-021.2. Keep slow cover requests alive after releasing the queue

**2026-12-06.** Replaces D-021.1's three-second abort and automatic error retry.
An uncached bridge and track-info request can take about 45 seconds. The three-second
timer now releases the foreground slot. The original attempt can still publish art.
A 60-second watchdog checks whether the worker or its queued delivery still owns
the reply. Only an abandoned reply expires. Successful delivery and explicit cancellation
release the timers. Every SDK art timer uses the same C++ exception boundary (D-007).

Three worker leases bound concurrency, with up to two for one path and up to two for
Spotify tracks together. A refused ID stays queued. Dispatch skips it to find eligible
work, so a local track can use the third lease. Cancellation signals detached workers too.
Errors, unusable data and abandoned replies leave the cover eligible on a later view load.
A retryable art event drains results without the full refresh that would immediately ask
the failing source again. Only an explicit not-found for all requested kinds can become
Missing. During startup the first such answer still gets one delayed reread. D-079 continues to restrict remote paths.
An opaque Spotify track can use its registered extractor directly.

Each dispatch has an attempt token. The art pane also retires its older outstanding reads
of a track when accepting a newer answer, including a newer confirmed miss.

## D-021.3. Retry failed covers when the view changes

This revises D-021.2. Playback ticks reload the visible playlist and ask both art panes
for pictures. A failed or abandoned lookup now returns a distinct result. The column
and panes remember it for the current key and size until a scroll, resize, track or
playlist change, or return to the window gives them a reason to ask again. A held
thumbnail remains visible. Unsupported remote paths immediately answer no art under
D-079 and use the ordinary missing-cover cache and music-note placeholders.

Each attempt gets one watchdog firing. A live worker or posted reply can still deliver
afterwards. A later result read detects a reply abandoned after the watchdog fired.
Neither waiting nor remembering failures needs another timer.

Exit from mdplay signals active and detached workers before passing Exit to the host.
During extraction each worker also forwards the SDK's shutdown signal to its own abort
callback. This covers shutdown initiated elsewhere, before the core waits for its
`splitTask` references. The core must keep component code and SDK objects alive until
workers return. An extractor that ignores abort can still delay exit indefinitely.

## D-021.4. Let registered art sources claim non-local paths

The owner approved mdplay triggering lookups in hosted art sources for remote or
unrecognized paths. Any network access belongs to the hosted source. This amends
D-021.2's scheme restriction and extends its two-worker limit to all non-local sources
combined. mdplay names no component or scheme when choosing an art source.

The shim asks the SDK for the first registered album art extractor whose `is_our_path`
claims the path. That extractor opens it on a worker. Only local paths use the album
art manager and its folder fallbacks. An unclaimed path immediately yields cacheable
no art. A failed claim check remains retryable under D-021.3. Local art can use the
third worker even when two unrelated non-local sources are blocked.

## D-021.5. Classify the filesystem before asking an art extractor

This narrows D-021.4 to paths no registered filesystem recognizes. The SDK passes the
filename extension to every extractor it tests. In the portable host, the same extractor
claimed both HTTP and HTTPS URLs ending in `/stream.mp3`. Handing either URL to its
`open` method could initiate network I/O on mdplay's behalf.

When a filesystem recognizes a path, its `is_remote` answer decides the route. Remote
items get immediate, cacheable no art. Local items use the album art manager. Only a path
without a filesystem owner can go directly to a registered extractor that claims it.
That hosted source owns any network use. This rule applies to every registered filesystem.

## D-021.6. Distinguish network transports from hosted cover sources

This replaces D-021.5. A filesystem can report a private track as remote and its
component can still provide the picture. In the owner's capture, the same track
sometimes matched a filesystem reporting local. The album art manager then returned
a picture in one launch and no picture in two others. Both routes occurred before
mdplay's init callback. The SDK remembers matching filesystem services by protocol,
and the first match need not be the only owner of a path.

Standard network transports, including HTTP(S), FTP, MMS, RTSP and RTMP, receive
immediate no art after startup, before any extractor can claim the extension.
Local files keep the SDK art manager. For other schemes a remote filesystem claim
takes precedence over a local claim. A remote or unrecognized path goes directly
to its first claiming art extractor, with a cacheable miss if none claims it.
Any network access inside that hosted source belongs to the source.

Requests arriving during startup keep their IDs in the bounded queue. Routing starts
after mdplay's init callback and the core's initialization have finished. The
playlist and panes can therefore receive the picture on the original request while
playback is stopped. Completed startup leaves no polling timer.

## D-257. Phase 8 is pending access to the Wine testbed

**2026-12-06.** The D-019 release check targeted main at `2ccecee`.
The supplied x64 component package contained the same DLL as the Release
build output (SHA-256
`9525bc4275f660c8c6ada2c11907471dfe7dca0bff0e55509cffff8747b976ec`).
The component was not rebuilt.

SSH timed out before authentication on repeated attempts from Windows.
The on-link neighbor lookup ended in Unreachable. The VM testbed was
not reached. There was no window-manager installation or audio-module
change, and no program launched. No screenshots were captured.

| Area | Result |
| --- | --- |
| Painting and fonts, including fallback | Blocked before launch |
| Clicks, keys, wheel, F2 and in-window dragging | Blocked before launch |
| Resize, move, placement on restart, maximise and restore | Blocked before launch |
| DPI | Blocked before launch |
| Silent playback, pause, seek and visualizer motion | Blocked before launch |
| Playlist tabs and grouping | Blocked before launch |
| Look dialog | Blocked before launch |
| Hosted Default UI Console | Blocked before launch |
| Tray, where supported | Blocked before launch |
| Shutdown with `/exit` | Blocked before launch |
| Mica and OLE drag to other programs | Expected Wine limitations |

There is no mdplay defect reproduction from this attempt. The earlier
no-window-manager resize and placement observation in D-019 remains open.
WebView2, font fallback, actual tray availability, DPI support and runtime
budgets were not verified. This attempt changed documentation only and cannot
affect startup, memory, frame time or idle CPU. Phase 8 stays open until the
supplied build can be run with a window manager on the Wine testbed.

## D-258. Phase 8 runs under Openbox and exposes a Wine high-DPI resize limit

**2026-12-07.** This supersedes D-257's access blocker and resolves D-019's resize and placement
question at 96 DPI. The x64 Release DLL was built with `scripts/build.ps1` from
the `b7f96a1` merge of main at `c569db8`. Its SHA-256 matched the DLL installed
in the portable Wine testbed:
`989ad747d5836a4f6d6fe7a997a760d119c6f7c7eb4ca167bd77a86a4ec12ff9`.
The host was foobar2000 2.26.3 x64 on Debian Wine 10.0. Openbox was already
installed and managed the private 1600×1000 Xvfb display. ALSA's dummy card was
available to the run through the audio group.

| Check | Result | Evidence |
| --- | --- | --- |
| UI module, first paint and visible text | Pass. Preferences showed mdplay as the selected module. The first blit logged 46.82 ms. Four 96 DPI launches logged 37.78–48.70 ms and registered file drops. | `01-first-paint.png`, `02-preferences.png`, `timing-96.log` and restart traces |
| Playlist, columns, groups and input | Pass. Four tagged tracks made two groups. Header sort, column resize, group folding, keyboard selection, cancelled F2 and playlist tab switching worked. | `09-playlist-grouped.png` to `11-column-sort.png`, `29-f2.png`, `30-column-resize.png`, `40-playlist-tab-return.png` |
| Local album art and hosted Console | Pass. Distinct covers appeared in the album art pane, Now playing and group thumbnails. The hosted Default UI Console showed live log output. | `06-local-art.png`, `39-default-ui-console-hosted.png` |
| Look pages and presets | Pass. All six pages opened. The Light preset applied, Save as wrote a profile preset and selecting it again restored its appearance. | `12-look.png`, `13-look-*.png`, `15-light-preset.png`, `17-preset-saved.png`, `21-preset-reloaded.png` |
| Menus, dropdowns and animation | Pass. Main, playback-order and context menus opened. Soft motion showed intermediate frames on open and close with Fade + drop selected. | `04-menu.png`, `05-dropdown.png`, `23-context-menu.png`, `62-look-fade-drop-setting.png` to `64-dropdown-fade-frames.png`, `fade-drop-frames.tsv` |
| Preferences | Pass for opening by Ctrl+P and the toolbar menu. The Dark Look produces mixed light and dark native controls in Wine. Light renders normally. The stock UI reports native Dark Mode as unsupported on this system. | `02-preferences.png`, `55-default-ui-colours.png`, `59-preferences-via-menu.png` |
| Move, resize, maximize, restore and saved placement | Pass at 96 DPI. From 1092×666, the client moved and resized to 1240×745, maximized to 1600×981, restored and returned to the saved geometry after restart. | `25-moved-resized.png` to `28-placement-restart.png`, `geometry.tsv` |
| 144 DPI (150%) | First paint and Look interaction pass. Resize/maximize fails with a clipped client area. The same foobar2000 executable without mdplay shows clipping on resize and maximize at the same DPI. | `45-dpi-150-actual.png`, `48-look-144.png`, `49-maximized-144.png`, `56-default-ui-resized-144.png`, `57-default-ui-maximized-144.png`, `dpi-api-144.txt` |
| Playback, seek and visualizer | Pass. Silent playback sought from the start to 0:31 of 0:45. Wine supplied 44.1 kHz stereo PCM. A generated signal showed separate 440 Hz and 3 kHz peaks at the corresponding positions. Audio went to the dummy device. | `06-local-art.png` to `08-visualizer.png`, `35-spectrum-440hz.png`, `33-spectrum-3000hz.png` |
| Clean exit and crash log | Pass. `/exit` to process disappearance took 0.16–2.65 s across the mdplay runs. The Default UI control took 2.13 s at 96 DPI and 0.80 s at 144 DPI. No crash signatures or crash files were found. | `exit-times.txt`, `wine-*.log` |

At 144 DPI Wine's Win32 API reported 144 for both mdplay and a system-aware
control window, but reported 96 for a per-monitor-aware control. The matching
Default UI clipping makes the high-DPI failure a Wine testbed compatibility
limit. The identical `RtlReleaseSRWLockExclusive` diagnostic occurred in both
interfaces at a lock address in the foobar2000 executable's data section. Wine
also logged unavailable NTLM and Windows media activation. None caused an
observed crash. The prefix's effective DPI was restored to 96, foobar2000 was
closed with `/exit` and `snd-dummy` was unloaded. The prior DLL and all test
artifacts were retained.

Screenshots and logs are in `testbed-phase8/` in the Windows worktree and
`~/mdplay-wine/phase8-9181e06/` on the VM. Windows verification on the merge
passed the release build, DLL import check, both formatting and release Clippy
checks, 1,555 UI tests, 395 mockup tests, four shim suites, first-frame trace
assertions and the 329-shot run. No mdplay source change was needed.

Phase 8 remains open for a working high-DPI resize/maximize run. Live
per-monitor DPI changes, font fallback across additional scripts, tray,
WebView2, cross-application OLE drag and Wine memory and idle CPU budgets
remain unverified.

## D-259. 1.0.0 is released with Wine's 150% limit, and the repository goes public without the old analysis

**2026-12-23.** Closes the item D-258 left open and follows D-019. The owner accepted the clipped window
at 150% scaling under Wine, since Default UI clips the same way, and 1.0.0 was released on 2026-12-07.

The owner then made the repository public under the MIT licence, the same as markdown-shared-rs.
The static analysis of `foobar2000.exe` that D-001 mentions (`docs/MECHANICS.md`,
`docs/mechanics.json`, `docs/reverse-engineering/`, `research/`) and the old standalone player's
screenshots were removed from every commit first. They held decompiled code and pictures
of the owner's own library, and the component uses none of it.

Removing them changed every commit ID. IDs quoted in entries up to here are the old ones;
`docs/COMMITS.md` gives the new ones. Pull request numbers up to here belong to the private
repository this one was made from.

Would overturn it: for Wine, a Wine version where Default UI resizes correctly at 150% and mdplay does not.

## D-260. Move the component's direct Windows bindings to 0.101.0

**2026-12-23.** Replaces D-154's version. Dependabot proposed `windows-sys` 0.101.0, and it needed no
source change. `windows-sys` 0.101.0 and `windows-link` 0.101.0 are new in the lock file. Some indirect
dependencies moved from 0.61.2 to the 0.59.0 that was already there.

CI passed on the merge with `main`: the tests, the shots, the component build, the import check and
the album art testbed. The DLL's size, startup time and memory were not compared.

Would overturn it: a startup or memory cost found when the next release is measured.

## D-261. A minimized window keeps the visualizer's stream

**2026-12-23.** Refines D-167 and D-242. A minimized window told the shim that no pane wanted audio, so
the core's visualisation stream was released. A stream made anew is given only what is decoded
from then on, which is the whole output buffer behind what is heard: the pane stood still that
long after a restore.

Minimizing now closes only the reader. The stream stays, unread, while a pane is in the layout,
and goes when the pane does or playback stops. Tap capture is not started while the window is
minimized, and stops when playback resumes there after a pause. Whether it is minimized is asked of
Windows each time, since a pane that came to rest in a visible window closes its reader too.

Measured off-screen on a muted testbed at 144 Hz, minimized for 8 s: the spectrogram moved again
0.17 to 0.23 s after the restore, against 1.6 to 2.3 s with 1.0.0 (eight restores each). The
first capture came 0.15 s after the restore, so the real figure can be lower.

Would overturn it: a cost for an unread stream, in CPU or memory, over a long minimized session.

## D-262. The spectrogram moves by time, between columns

**2026-12-23.** Refines D-146 and D-148. The picture moved when columns arrived, 60 a second by
default, so on a 144 Hz display it moved on some frames and stood on others. Columns now wait in a
queue 50 ms long, never under two columns, and each frame moves the picture by the part of a column its time is worth,
drawn between neighbouring columns. The speed is trimmed by at most 25% to hold the queue at its
length, and a queue 0.35 s too long is laid in at once.

The cost is 50 ms more delay in the spectrogram, more below 40 px/s where the queue is two columns
(133 ms at 15 px/s, 400 ms at 5), and a slightly softer picture. Drawing at the
nearest whole column was refused, because it is what looked uneven. The frame is aimed 2.5 ms before
the blank instead of 1.5, since the pane's keying and copy did not always fit.

Would overturn it: an analysis rate equal to the display's, which would need no in-between columns.

## D-263. The window sends what a frame changed, and a motion repaints its own parts

**2026-12-23.** Refines D-040, D-043 and D-044. Every hover, press and step of a menu's motion painted
the window whole, keyed all of it for the backdrop and copied it. On a 2479x1271 window with
Acrylic over all of it, keying alone took longer than a 144 Hz frame, so each action made the
spectrogram stutter.

- After a paint the frame is compared with the last one sent, by a 64-bit sum per tile of 128x32
  pixels, and only the tiles that differ are keyed and copied. No second frame is kept. A changed
  key or marked area sends the window whole. Parts painted in one frame can share a tile, so each is
  compared with the sums from before that frame.
- The animator's motions are grouped by part of the window (bars, panes, menus, the tooltip). A
  frame of motion alone paints those parts, clipped. The spectrum goes on by itself while a menu
  is open elsewhere. Layout editing, a dialog, the palette, a drag and a name field still paint the
  window whole.
- Keyed colours are remembered per key, 4096 at a time.
- `sync_window` marks one pixel (`ASK`) to ask for the paint, and what the frame changed is marked
  once it is drawn. `RDW_INTERNALPAINT` was tried first: under foobar2000 it brought no `WM_PAINT`,
  and a menu stopped at its first frame.
- The test that adds the partial frames up and compares them with a whole paint found that a meter's
  cap at full level stood 2 px outside what its column repainted. It is inside now, and so is the
  1 px a loudness figure's smoothed edge falls beside the column.

`frame_costs_at_a_large_frosted_window`, medians: sending after a whole paint fell from 7 to 11 ms
to 0.6 ms of comparing and 0.2 ms (bars) or 1.3 ms (spectrogram) of keying. The testbed used 3.3%
of a core while playing with the spectrogram at 1100x700, against 14.2% with 1.0.0 (one run each).

A tile whose content changes to one with the same sum would stay stale until it next changes. With
64 bits that is not expected to be seen.

Would overturn it: such a tile, or a present path that keeps its own copy of the window.

## D-264. mdplay adds the taskbar preview's buttons itself

**2026-12-23.** foobar2000's core leaves these buttons to the user interface module. The SDK has no
call for them: `ui.h` says only that the hook comes first, and `progress_meter` is the taskbar's
progress bar. On foobar2000 2.26.4 in the testbed the hook answered FALSE to
`TaskbarButtonCreated` and to a `THBN_CLICKED` command, and under mdplay 1.0.0, which passes the
hook every message, the preview has no buttons. Columns UI's source adds its own. The 1.4 change
log's "Playback controls in taskbar" is therefore taken to be Default UI's.

Three buttons, Previous, Play or Pause, and Next, with the ids and commands of the notification
area icon's menu (D-112). There is no Look key: a preview with buttons costs nothing while it is
not open.

- The buttons are added on each `TaskbarButtonCreated` and changed only with the play state, the
  taskbar's colour mode or the DPI. There is no timer.
- An add is followed by an update. In the testbed a second `ThumbBarAddButtons` on the same
  taskbar button answered `S_OK`, so its result does not say whether it was taken.
- The message filter is not opened for `TaskbarButtonCreated`. Only an elevated foobar2000 would
  need it, and the clicks' `WM_COMMAND` would have to be let through too, which would let any
  program send mdplay commands.
- `windows-sys` gains the `Win32_System_Registry` feature, for `SystemUsesLightTheme`. The toolkit
  reads only the applications' mode. No crate is added.
- The generic half is `thumbbar.rs`. It belongs in the toolkit beside `taskbar::Overlay` and moves
  there when a toolkit change is next made.

Off-screen in the testbed, hiding the window to the notification area and showing it sent
`TaskbarButtonCreated` again. A hundred posted repeats left the GDI, USER and handle counts where
they were. Fifteen stopped seconds used 0 ms of CPU with and without the buttons, and private
memory was 13.5 against 13.4 MiB (one start each). An add took 0.9 to 5.3 ms in the shell, after
startup has returned to foobar2000.

Would overturn it: an SDK call for the buttons, or a core that adds them to a module's window.

## D-265. The whole-window backdrop shows through the waveform minibar, by its window's alpha

**2026-12-23.** The owner's report: the hosted waveform minibar (foo_wave_minibar_mod) looks opaque
when the backdrop covers the whole window. For the elements listed in `ui/dui.rs`'s `GLASS`, today
the minibar alone, this replaces two rules: D-057's constant alpha of 255 and D-212's opaque
surround. Every other hosted element keeps both, and nothing changes with the backdrop on the bars
or the side, Off, or while the window does not have the keyboard.

- **How.** The element's layered window gets the pane's own veil as its constant alpha (219 with
  Acrylic and 166 with Mica at the default 35%), its surround is keyed as any pane, and mdplay sends
  its frame clear under that window. Page colour at the veil over the backdrop is what a pane is,
  so the element's background matches its pane.
- **Why not a colour key.** The minibar does fill its background with exactly the colour it is given,
  and does not antialias, so a key would look right. But Windows sends the mouse to the window below
  wherever a pixel has the key colour: in the testbed `WindowFromPoint` answered mdplay's window for
  the minibar's background, so a click there would not seek. Passing the messages on by hand would
  not give the element its hover, leave, cursor and wheel as Windows does. With a constant alpha
  above 0 every point of the element still answers as the element.
- **The cost of it.** The waveform fades with its background: it keeps 86% of its contrast with
  Acrylic and 65% with Mica at the defaults. The alpha is never under 128, so a pane made
  clearer than that in the Look leaves the element more solid than the pane around it.
- **Why a list.** Text would lose the same contrast, and an element cannot be asked whether it is a
  picture. A GUID in a list is the smallest rule that changes nothing else.
- **Frames.** The frame reaches the window before the element's window follows it, so it is cleared
  only where that window already stands; an element just made, shown by its tab or moved is drawn for
  once more. Without that, a tab brought back showed the bare backdrop for a frame.

Measured in the testbed (1100x700, dark, Acrylic, the minibar over the playlist and the Console,
30 s each, three runs before and after): stopped 0 ms of CPU in all; playing 719, 891 and 844 ms
before, 750, 750 and 609 ms after (the first two before the extra frame was added).

Not verified: by eye on a real desktop, a real pointer, the minibar's right-click menu (it would open
on the owner's screen), 150% scaling with the element live, Wine.

Would overturn it: a wish for the same in other elements (an opt-in in the element's menu instead of
the list), or a way to key a colour that keeps the mouse.

Replaced by D-268 (the fixed list alone; how it is drawn stands).

## D-266. A popup over a hosted element redraws only what it uncovers

**2026-12-23.** Refines D-039, D-057 and D-064. mdplay's popups are cut out of the hosted elements they
cover. Each change of the cut erased and redrew the whole element, so a recording at 143 frames a
second shows a tree half drawn for a frame at each menu, submenu and tooltip.

While an element stays shown at its place, a change of the cuts alone now redraws the element only
where it shows again, and mdplay's window only where it shows anew (`dui_cuts_only`,
`rects_minus`). A move, a new size, showing and hiding redraw all of it, as before.

The probe that captures the off-screen window cannot see an element half drawn, with 1.0.0 either.
The rule and its rectangles are unit-tested, and the element's pixels are the same after a menu
closes as before it opened.

Would overturn it: an element that draws wrongly when only a part of it is asked for.

## D-267. A popup's shadow lies on the hosted element, in a small window above it

**2026-12-23.** Replaces the limit D-057 recorded (a popup's cut showed mdplay's pane tone round it)
and, for tooltips, D-064's cut. The owner's report: a menu over a hosted panel has a blank rectangle
round it, on which its shadow lies.

- **What is cut.** Only the card of an open popup that takes the mouse, with its rounded corners.
- **What goes over.** The shadow, the soft pixels of the corners, tooltips and the ghost of a closed
  menu go into one child window of mdplay's above the elements, layered with an alpha per pixel and
  transparent to the mouse. The element goes on drawing under it, and a press beside the card reaches
  the element, which closes the popup as before.
- **Its picture comes from the frame**, taken off a single tone set under each element, so it is what
  mdplay draws over its own panes at any look, scale and step of a motion.
- **At rest it costs nothing.** The window exists only while a popup lies over an element, and its
  picture is sent only when it changed.
- **Refused, or under Wine**, a popup is cut out with its shadow as before.
- Copying the element's pixels into the frame was not chosen: the copy goes stale under a playing
  waveform or a scrolling list.
- The menu of a playlist name or tag being typed was not cut out of an element at all. It is now.

Measured in the testbed (1100x700, light, Acrylic, a menu over the minibar): 0 ms of CPU in 15 s at
rest and in 10 s with the menu open. Opening and closing one took 118 to 159 ms of CPU against 64 to
105 ms without this (two runs of 80 menus each). No GDI or USER object was left after 40 menus.

The element's cut and the window above it are two updates, so one frame of a menu's entrance can show
them a step apart. Not verified: by eye on a real desktop, a real pointer, 150% with a live element,
Wine.

Would overturn it: a visible step between the two, or an element that keeps itself on top.

## D-268. "Show backdrop" in the layout menu, for each hosted element

**2026-12-23.** Replaces D-265's fixed list. The owner asked whether every native panel could show the
whole-window backdrop as the waveform minibar does, and chose a choice per panel over all of them at
once.

- **Where.** The layout menu of a hosted element's pane (Layout Editing Mode, right click) has "Show
  backdrop", checked while it is on. It is greyed, keeping its check, where no backdrop reaches the
  panes (Backdrop Off, or on the bars or the side). mdplay's own panes do not have it: the Look sets
  them.
- **The default is as before**: on for the waveform minibar, off for everything else. Text fades with
  its background, so an element made of text is the owner's to choose.
- **Saved in the layout**, as `(backdrop id on|off ...)`, only where the choice is not the default. So
  it is undone by Undo, goes with a saved layout or a layout file, and goes when its pane is removed.
  1.0.0 passes over an option it does not know (D-080) and draws the element opaque; when it writes
  the layout again the choice is lost, nothing else.
- **Not in the Look**: a preset is an appearance for any layout, and would name elements the layout does
  not hold.

Not verified: elements other than the minibar with a real backdrop, by eye.

Would overturn it: an element that draws wrongly at a constant alpha under 255, or a wish to set it
without entering Layout Editing Mode.

Replaced by D-269 (the default alone).

## D-269. Every hosted element shows the whole-window backdrop unless turned off

**2026-12-23.** Replaces D-268's default (on for the waveform minibar alone). The owner tried "Show
backdrop" on panels of text, a tree and lyrics among them, found the text fine, and asked for it as the
default.

- **All of them**, those already in a layout too: a layout holds only what was chosen, so there is no
  telling an old panel from a new one, and one rule is easier to know. "Show backdrop" turns one off,
  which is saved as `off`. An `on`, which only
  development builds wrote, is still read.
- **An element whose window takes no alpha stays opaque.** One that is layered in its own way is left
  alone (D-057), but its pane was sent clear all the same, so the bare backdrop could show with no
  veil. Now the shim answers whether the window took the alpha; when it did not, the pane is drawn
  opaque from the next frame, as D-212 has it, and the menu item is greyed.

Not verified: an element that is layered in its own way, live; Wine; 150% scaling with one live.

Would overturn it: panels that are hard to read on common backdrops, or a component that draws wrongly
in a window with a constant alpha.

## D-270. mdplay may go online, one switch per service, off by default

**2026-12-24.** Replaces the "no network use of its own" part of the first decisions and of
`docs/PLAN.md`. The owner wants lyrics, artwork and Last.fm in mdplay in place of the pages they ran
in foo_webview2, and those need lookups.

- **Off by default, a switch for each service.** With all of them off, nothing leaves the machine.
- **What is sent** is the artist, album, title and length being looked up, and for Last.fm the user name.
- **Never on the launch path, never on the main thread.** A lookup is cancelled when its track is gone.
- **Local first**: the lyrics folder, tags and the track's own art are read before anything is asked.
- **Downloads live under Windows' temp folder**, with a size cap (the owner's choice). Windows may
  clear it, and then they are fetched again. Music folders are written only by an explicit command.
- **Keys and tokens** are entered in the settings and never reach the repository, a log or a test.
  Tests talk to a local server.
- **New dependency: `serde_json`**, at the toolkit's version, for the replies. It adds `itoa` and
  `zmij` to the lock. Its cost in the DLL is to be measured before it is kept.

Would overturn it: a cost at idle or at startup that the switches do not remove.

## D-271. Scrobbling is a separate component

**2026-12-24.** The owner finds foo_scrobble (last released in September 2022) unreliable and wants
Last.fm, Libre.fm and ListenBrainz. It is a component of its own rather than part of mdplay, so that
it works under any user interface and mdplay stays a user interface. mdplay shows its status and a love
button when it is installed.

Would overturn it: the two needing so much of each other that a separate build only gets in the way.

## D-271.1. No scrobbler of our own; foo_scrobbler is used instead

**2026-12-24.** Replaces D-271. foo_scrobbler 2.1.8 (2026-12-07, in foobar2000's component repository)
lists what was planned: Last.fm and ListenBrainz with a queue each, now playing, love, mappings and
filters, on x64. It has no Libre.fm, which the owner does without. mdplay's Last.fm pane can use its love
commands and `%lfm_love%`. Its page says Last.fm takes love and unlove only with a Pro account's API
key since 2026-12-01.

Would overturn it: foo_scrobbler failing in use, or no longer being maintained.

## D-271.2. The listening pane uses ListenBrainz, not Last.fm

**2026-12-24.** Changes D-270's Last.fm lookups and D-271.1's Last.fm pane. Since 2026-12-01 Last.fm
gives new API keys, and full access to its API, only to Pro accounts. Its documentation lists the error
"Non Pro API Key" for recent tracks too. The owner keeps both accounts in step and chose ListenBrainz,
whose API has recent listens, top artists, releases and recordings, statistics and love or hate feedback.

- **Last.fm is no artwork source either.** Deezer, iTunes, MusicBrainz and TheAudioDB remain.
- **Scrobbling to both** stays foo_scrobbler's work (D-271.1).
- **Biographies are open**: none were found in the parts of ListenBrainz's API that were read.

Would overturn it: Last.fm opening its API again, or the owner taking a Pro account.

## D-271.3. Artist biographies come from Wikipedia

**2026-12-24.** Settles what D-271.2 left open: the owner wants biographies kept. They come from
Wikipedia, with a switch of its own, off by default (D-270). The article is to be found through the
artist's MusicBrainz entry rather than by a name search, so that a band is not mistaken for something
else of the same name; with no such link, no biography is shown. The text names its source and links to it.

Not verified: how many artists have that link. To be checked before it is built.

Would overturn it: too few artists having one.

## D-272. Core-managed workers and a bounded HTTP GET

**2026-12-24.** Implements D-270 for Lyrics. At `0c39faaa` the toolkit's image
fetcher expects images. Its updater's `fetch_file` accepts bytes, a User-Agent,
size and time limits, but requires HTTPS and has no cancellation handle. Use
foobar2000's `http_client` with `abort_callback_impl` instead. The worker-only
ABI takes a URL, User-Agent and caller-owned byte buffer. It knows nothing about
JSON, lyrics or image formats. One GET may run at once. A one-shot timer aborts
it after ten seconds. Errors stay out of the console because they may include
track data. A future artwork client can use the same transport and must share
admission and cancellation with Lyrics.

The lock adds `serde_json 1.0.157`, `itoa 1.0.19` and `zmij 1.0.23`. A release
probe parsing and serializing a JSON value changed the baseline DLL from
7,263,744 to 7,321,088 bytes (+56 KiB, including the probe). The resolver also
reselected six existing windows-sys edges during that probe. The committed lock
retains their original versions. No JSON work runs at launch.

Revisit when the toolkit offers cancellable byte requests with local HTTP test support.

## D-273. Lyrics timing and identity

**2026-12-24.** Positive LRC offsets advance lyrics. Subtract milliseconds from the
stamp, including for click-to-seek. This follows the [reported foobar2000 behaviour](https://forum.powerampapp.com/topic/26289-offset-value-in-lrc-files-and-embedded-synced-lyrics-is-not-respected/)
and the [timedtext convention](https://pkg.go.dev/samuelks.com/timedtext/lrc).
The pane adds the user's half-second adjustments to that offset and stores them
per track. Blank timed lines mark pauses. Manual scrolling suspends following
for five seconds. Use the existing playback position and motion scheduler.

Match complete artist and title after NFKC, Unicode case folding and whitespace
normalization. Keep punctuation, accents and non-Latin letters. Reject ambiguous
local matches. Consult the flat directory on a worker, then tags. For
[LRCLIB v1](https://lrclib.net/docs.txt) require a duration within three seconds,
including for alternatives. Reject unknown lengths. Revisit with evidence of
false matches or a service change.

## D-274. Consent and storage belong to the profile

**2026-12-24.** Narrows D-252's complete preset rule. Only the Advanced toggle
enables LRCLIB. Look files cannot move that choice between profiles. Keep the
cache in Windows temp, limited to 16 MiB. A manual choice replaces the automatic
entry but local files and tags still win on the next lookup. A successful search without
an acceptable result lasts one day. Look up again bypasses the cache. Save is
explicit and asks before replacing a named file. Reuse a matched local name
to avoid creating a second spelling of the same track. Revisit the limits if
measured eviction or retry rates justify it.

## D-275. Artwork and lyrics share the existing slot (owner's approval open)

Amends D-021, D-270, D-271.2 and D-272 to D-274. Keep the layout id and the default
layout. The overlay defaults on. Missing lyrics leave a bright picture with a note.
Use the existing art scheduler for original bytes, the existing decoders with a
separate 1024 px limit and the frame clock for ten-second changes. Keep only two
display pictures. Compare original bytes first, then the small RGBA samples with
mean squared channel error at most 16. Prefer more source pixels. The profile's
overlay choice and consent survive imports and resets. Save only on explicit
request with a second named choice for replacement.

A borrowed live flag identifies each GET until it returns. Check it under the same
lock as cancellation. Two requests can run together. Other workers wait. Keep the
ten-second abort and identify the crate version and project URL. The pinned SDK's
`http_client.h` exposes status and headers on replies but specifies no redirect policy,
switch to disable following or final URL inspection. Validate every URL supplied to the
SDK. Redirects followed inside the host remain outside this check.

- [MusicBrainz](https://musicbrainz.org/doc/MusicBrainz_API) permits free non-commercial
  use with a meaningful User-Agent. Space requests at least one second apart. For a
  validated release id try [Cover Art Archive](https://musicbrainz.org/doc/Cover_Art_Archive/API)
  front original and smaller thumbnails. CAA documents 307s and no current throttle.
- [TheAudioDB v1](https://www.theaudiodb.com/free_music_api) publishes shared free
  developer access, original image URLs and 30 requests per minute. Wait at least
  2.1 seconds. Its [terms](https://www.theaudiodb.com/docs_terms_of_use.php) exclude
  free app-store distribution. Credit the source in the menu and README. The pricing
  page places metadata search under paid access despite the free v1 examples. Verify
  availability before distribution.
- Deezer documentation returned HTTP 403. Album and artist URLs, sizes, rate, attribution
  and permission remain unverified. Use returned XL first and space requests by at
  least one second. Confirm terms before release.
- Omit iTunes. Apple's [Search API terms](https://performance-partners.apple.com/search-api)
  limit album art to promoting store content with a linked store badge. Independent
  playback display and saving do not serve that purpose. Reconsider if licensed.

Use FNV-1a over length-prefixed bytes for stable profile and cache keys. There is no
released offset format to migrate. Revisit the cache and memory bounds after measurements.

## D-276. Make destructive edits explicit and preserve settings at their limits

Extends D-180 to D-183, D-191 and D-252. Keep the two explicit stock raw tag
targets. Refuse mapped names in custom scripts. Delete on an empty mixed field arms
removal until Enter. Quit discards the edit. Use the drawn column order for a header
drop, retaining the overflow behind the last drawn text. Keep the 64 KiB column
format. Raise view text to 64 KiB, protect longer stored values, and warn. Allow 16 KiB
preset files and 64 KiB stored looks. Keep the small initial reads. A current worker
failure wakes the view. Early playlist registration already latches events.

Extends D-021.6, D-169 and D-240. Inspect the underlying archive transport, preserving
opaque private schemes. Keep the 64 MiB PCM ceiling and try the current ring when
growth cannot allocate a packet. The SDK identifies neither a seek-specific flush
nor its order relative to the main-thread notification. Keep D-245 unchanged.
Compare typed ranges before narrowing, and give both tray creation paths one second
between them.

## D-277. Hold the drag payload through a handback and respect an accepted drop

Amends D-200, D-201 and D-203 to D-205. A held handback owns the original data object.
Release, cancellation or teardown frees it. A successful Drop after the release vote
stands even if Escape or close arrives during the call. For a Shift move, permit one
synchronous insertion of precisely the captured items into the original playlist
during Drop. Shift the original indices across the insertion and verify all handles,
GUID and locks again before removal. Invalidate on any other structural edit.
If a callback cannot borrow the app, remember capture loss and marker removal separately.

## D-278. Read public listening data and only linked biographies

Implements D-270 and D-271.1 to D-271.3. Leave both switches off and the pane
out of the default layout. Keep consent and user name in the profile. Use the
[public API](https://listenbrainz.readthedocs.io/en/latest/users/api/index.html)
for listen count, recent listens, rankings and artist popularity. Omit authorized
metadata lookup, private data and writes. Leave scrobbling to foo_scrobbler.
Pace requests at least one second apart and honour server windows. Share the
MusicBrainz rate limit across panes. Cap temporary replies at 8 MiB.

Prefer the tagged artist ID. Otherwise require a single exact name in a complete
MusicBrainz result. Follow a Wikidata sitelink or direct English Wikipedia link.
Never search Wikipedia by name. Show a plain excerpt, identify Wikipedia
contributors, state and give the address of [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
and open the source only on click. Link sample counts were 19 checked, 14 full
chains confirmed and 5 unresolved. All 19 had reverse links and English sitelinks.

## D-279. Delegate ratings and Love, edit columns as a draft

Extends D-017, D-058 and D-180 to D-189. Require the installed component and one
enabled English path in its context menu. Use Scrobbler/Love or Scrobbler/Unlove
on the playing handle, and Playback Statistics/Rating with 1 through 5 or
`<not set>` on the clicked handle. Missing, translated, disabled or ambiguous
commands do nothing. Read `%lfm_love%` and `%rating%` from foobar2000. Store
neither. Rating uses the existing per-row script batch.

Keep the five visible defaults. Write hidden Rating with explicit v1 fields so
an older reader treats it as a text column. Existing lists load as stored. Offer
Rating in a draft if its ID and a slot are free. Reuse the Look form input path,
whole text fields and the SDK compiler. Validate the 32-column, 16-visible-text
and 64 KiB bounds before changing the playlist. Cancel discards the entire draft.

## D-280. Preserve the displayed lyrics and save only the selected front cover

Amends D-272 through D-275. Match the saved Windows spelling after exact lookup.
Keep unchanged lyrics through information events. Workers publish failures on
unwind. Remove partial writes and cap temporary directories at 512 managed files.
Probe the original byte count before allocation. Retry an evicted or failed
original once. Only the front image captured when opening the menu can be saved.
Ask for the 1200 px front first. A full set of completed 404s is a one-day miss.
A busy MusicBrainz response permits one cancellable retry after the server delay
and rate floor. Hold a repeated failure for five minutes in memory.

## D-281. Keep Playing local unless online details are requested

Amends D-278 and D-279. ListenBrainz may require authorization for artist
popularity. Omit both lists without a token. Use a masked, clearable field.
Keep the value in memory until changed or the window session ends. Accept a
complete edit on closing Look. A 401 stops both lists for that credential.
Public history, rankings and linked biographies remain independent of the token.

The SDK's http_client.h documents add_header and run_ex but leaves forwarding
on redirects unspecified. For the two list reads only, load Windows WinHTTP
from System32 on the worker. Require HTTPS to api.listenbrainz.org, one of
two fixed paths and no redirects. Fail closed if these options cannot be set.
A reply can exceed 1 MiB, so cap each at 4 MiB and retain at most three valid
names and counts per list for one day. Remember failures for ten minutes in
memory by artist and list. Limit server delays to ten minutes.

Prefer the first valid artist tag, including Picard's spelling. A search count
includes partial names. Use exact release or recording credits to narrow ties
to one ID. Keep local information even if resolution or a service fails.
Match component names as supplied by the SDK, without extensions. Ask before
closing a changed column draft and keep unknown settings through Reset.

## D-282. Keep the ListenBrainz token encrypted, and never wait long for a service

Amends D-280 and D-281. The owner chose to enter the token once. The shim stores it in the
profile with DPAPI for the current Windows user, and reads it when Look opens or Playing first
needs it. Plain text is never stored: if encryption fails, the token lasts until foobar2000
closes. Another user or computer cannot read it and enters it again. DPAPI does not protect it
from other programs of the same user.

A deadline over five seconds ends a MusicBrainz lookup at once, as for the other services, and
the deadline stays in place. An abort closes the WinHTTP request, so quitting, a track change
and the ten-second limit end a blocked call.

foobar2000 returns the whole status line from `http_reply::get_status` ("HTTP/1.1 200 OK"), not
the "200 OK" its SDK header documents. Both forms are read. Found in a live run; the loopback
tests bypass the shim's HTTP path.

## D-283. Ship Deezer, MusicBrainz and TheAudioDB artwork in 1.2.0

Approves D-275, whose owner approval was open. The owner chose on 2026-12-24 to ship all three
sources, each off by default, after a summary of the current terms. Deezer's terms of 27 October
2026 reserve its API for developers it has approved and restrict local copies; mdplay has no such
approval. TheAudioDB's free key excludes apps published to an app store. Review both before a
foobar2000 component listing, and if a service objects or blocks mdplay.

A downloaded reply is copied to its own size. Keeping the receive buffer held 16 MiB for each new
picture until the track changed or the window was minimized.
