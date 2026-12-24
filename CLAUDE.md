# mdplay

A user interface component for foobar2000 (x64): `foo_ui_mdplay.dll`, chosen in Preferences >
Display > User interface module, with the owner's own look drawn by hand. A small C++ shim holds
the foobar2000 SDK; a Rust staticlib holds the window and everything drawn in it, built on the
shared crates the owner's other apps use. Windows first; Linux through Wine is in scope.

Its sisters are `Kaan88/markdown-shared-rs` (the shared crates, pinned here by commit), mdedit, mdview
and Hub, whose conventions this repository follows. foo_librespot is another foobar2000 component
of the owner's; its SDK copy and its scripts are where mdplay's came from.

**This repository is public.** Nothing private goes into a commit, an issue or a pull request: no
screenshots of the owner's library, no personal paths, no logs from their profile, and no
decompiled code (D-259).

## Read in this order

1. This file. It is short on purpose and it is kept true.
2. `docs/STATE.md`: what is on `main`, what is being built, what is next, what is known to be
   wrong. Trust it over anything older.
3. `docs/DECISIONS.md`: what has been decided, when, why, what would change it. Look there before
   you decide anything. A decision is never re-made silently: add an entry that names the one it
   replaces.
4. Then what the task needs:
   - `docs/PLAN.md`: what mdplay is, what it is not, the budgets, the phases.
   - `docs/CODE.md`: where the code is, the pins, how to build, test, install, use the testbed,
     take shots and measure.
   - `docs/DESIGN.md`: how each part is built, one section per part.
   - `docs/CI.md`: what the workflow runs.

`archive/` and `docs/PHASE1.md` are history. Nothing in them is current. Do not start there, and do
not act on them. `archive/standalone/` is the first mdplay, a player
with its own audio engine, replaced by the component.

## What it is, and what it refuses to be

- A user interface and nothing else. foobar2000 does playback, output, DSP, the library,
  playlists, title formatting, Preferences, keyboard shortcuts and every other component.
  mdplay asks it through the shim's C ABI and draws the answer.
- **No audio engine of its own**, no decoder, no library database, no playlist storage.
- **Online only where the owner turns it on** (D-270). Lyrics, artwork and ListenBrainz lookups each have a
  switch, off by default; with them off nothing leaves the machine from mdplay. No key, token or
  account name goes into the repository, a log or a test. (Hosted components bring their own.)
- Light, before anything else. It lives inside foobar2000's process and its main thread, so what
  it costs at rest is paid by every foobar2000 start and every minute it is open: no CPU at idle.
- Wine-friendly: plain Win32 and GDI blits of a software-painted bitmap. No Direct2D,
  DirectComposition or anything Wine renders badly.

## The rules

1. **The budgets are measured, before and after.** Added foobar2000 startup time, private memory
   added, frame time, and no CPU at idle (the figures and how to measure are in `docs/PLAN.md` and
   `docs/CODE.md`). If you did not measure, say so, and say why the change cannot move them.
2. **A test per behaviour, and it fails with its fix reverted.** Never weaken, skip or ignore an
   existing test.
3. **fmt and clippy are clean before a push**, in `ui-rs`: `cargo fmt --all --check` and
   `cargo clippy --release --workspace --all-targets -- -D warnings`.
   In `mockup/` too: `cargo fmt --check`, `cargo clippy --release --all-targets -- -D warnings`, `cargo test --release`.
4. **There is CI** (`.github/workflows/ci.yml`, `docs/CI.md`): fmt, clippy, tests and shots for
   `ui-rs`, fmt, clippy and tests for `mockup/`, and the C++ component built with MSBuild. Run everything yourself first, then let it
   confirm. Start a run once and do not poll it.
5. **Shared first.** Code another app could use is written in `markdown-shared-rs`; what only
   mdplay needs (the toolbar, the foobar2000 bridge, its layout) stays here. A change there must
   not change what an existing caller draws or does unless that caller opts in. Move the `rev` in
   `ui-rs/Cargo.toml` on purpose, after both sides pass.
6. **Never test on the owner's real foobar2000.** It holds the owner's library and playlists. Only
   the testbed (`scripts/testbed.ps1`, the folder `testbed/`, a copy of the program files with a
   fresh profile). Install a build into the owner's copy only when the owner asks, and only while it
   is closed. Never start it, and do not touch its profile unless the owner asks for that change.
7. **Tests run off-screen, silent, and never take focus.** `MDPLAY_TEST_OFFSCREEN=1` puts the
   window at -32000,-32000 without activation; the test file is digital silence; input is
   *posted* window messages (`scripts/post.ps1`), never synthetic input, never the real cursor.
   **Every testbed instance is closed** (`scripts/stop-testbed.ps1`) before you report. Unit
   tests and shots open no window at all.
8. **Other agents may be working in this checkout.** `git status` before you edit; stage your own
   files by path (never `git add -A` or `commit -a`); changes you did not make are someone's work.
9. **No new dependency without asking**, saying so plainly, and pricing it: what it adds to
   `Cargo.lock`, to the DLL, to the load path.
10. **The component never unwinds into foobar2000.** The staticlib keeps `panic = "unwind"` and
    every `extern "C"` entry and the window procedure run under `catch_unwind` (D-007). Anything
    read from outside is parsed with no path that can panic anyway.
11. **The owner approves the interface by looking at it.** A shot shows it, it does not prove it
    right. Every new visible state goes into the shot runner (`ui-rs/tests`, `tests/shots.ps1`);
    look at each and say which shot shows what.
12. **Commit as phases complete.** Subjects read `mdplay: …` or `docs: …` and say what changed in
    plain words. The message ends with a `Co-Authored-By` line naming the model. Never push, tag
    or publish without the owner.
13. **Report plainly**: what was run, what was not, what was not verified. Nothing counts as
    working until it has run on Windows. Wine was checked for 1.0.0 (D-258); say so when a change
    could behave differently there.

## Using the shared toolkit (`Kaan88/markdown-shared-rs`)

This app is built on the owner's toolkit, pinned by commit in `ui-rs/Cargo.toml` and `mockup/Cargo.toml`. Its widgets are pieces
that have to be wired together, and an audit of every app on it (2026-11-27) found each one had
wired some of them halfway: a text field with a caret but no drag, no triple click or no
right-click menu; a menu in English in a Turkish app; drags that stayed held after Alt+Tab.

1. **Look before writing.** Before writing input, menu, caret blink, timer, drag, scroll or
   dialog code, read the toolkit's `docs/CATALOGUE.md` at the pinned commit (its "I want to ..."
   index first). Use what is there. If it almost fits, change it in the toolkit, additively as
   its `AGENTS.md` says, rather than copy it here.
2. **Wire a text field whole.** Use `textfield::FieldInput`, or at a pin older than it
   `textfield::Pointer` with `TextField::context_menu`: every press, move and release, the right
   press, the keys, its deadline, and its menu drawn last. Never `TextField::press` alone: it
   places a caret and nothing else (the toolkit deprecates it from `FieldInput` on). The
   toolkit's settings forms, and at a pin that has them its palette and plan screen, have
   `pointer_press` routes that give their fields the same; use those.
3. **Every held press can be lost.** On Windows winit sends no button release when the window
   loses the mouse in the middle of a drag. On `Focus(false)` (or the host's `Event::PressLost`,
   at a pin that has it) call `cancel` (or `let_go`) on every widget that can hold a press. Do
   not fake it with a release far off screen: a release acts on what is under the pointer.
4. **The edit menu speaks the app's language.** Give it the app's words (`EditLabels`,
   `TextField::context_menu_labelled`, `set_edit_labels`).
5. **Move the pin on purpose.** When it moves, read the toolkit's commits since the old pin for
   deprecations and new opt-ins, act on each warning (do not allow them wholesale), run this
   repository's checks, and send the toolkit a pull request for the sibling revision table in its
   `docs/CATALOGUE.md`.
6. **A widget that is hard to wire right is the toolkit's bug.** Fix it there, or add a roadmap
   row there (`docs/ROADMAP.md`), and say so in this app's pull request.

## Keeping these documents true

- `docs/STATE.md` is **rewritten**, never appended to; under 150 lines.
- `docs/DECISIONS.md` is **appended to**, never edited: a decision that changes gets a new entry
  that names the old one.
- When a piece of work is done: update STATE.md, add its decisions, correct its `docs/DESIGN.md`
  section.
- Do not write a dated story of a session anywhere. `git log` is the story.
- This file changes only when a rule or a pointer changes.
