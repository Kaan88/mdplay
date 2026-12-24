# TASK: finish what is open in mdplay

You work alone. Nobody answers questions: decide, and note each decision in the pull request.

**Goal:** three DRAFT pull requests, each with CI green on its newest commit.

| Pull request | Content | Base |
|---|---|---|
| 1 | Part A (check Lyrics) and Part B (artwork): version 1.2.0 | `main` |
| 2 | Part C: known faults and edge cases | the branch of pull request 1 |
| 3 | Part D: ListenBrainz, ratings, column editor: version 1.3.0 | the branch of pull request 2 |

Do them in this order and finish one before starting the next. If you run out of room, stop after a finished one and
say what is left. When an earlier branch changes, merge it into the later ones and wait for their CI again. CI runs
for a pull request with any base.

Repository: `https://github.com/Kaan88/mdplay` (public). Branch: `cloud/1.2.0-artwork`. If your service makes
you push to a branch of its own, start it from this one. If you cannot clone or push, stop and say so.

## 1. Read first

`CLAUDE.md` (the rules, all of them hold), `docs/STATE.md`, `docs/PLAN.md` phase 10, then in
`docs/DECISIONS.md` (for Parts A and B) D-007, D-021 to D-021.6, D-252, D-270 to D-274, and in `docs/DESIGN.md` the sections
"The Album art and Now playing panes" and "Lyrics". `docs/CODE.md` says how to build and test, `docs/CI.md`
what CI runs. **Copy this file outside the repository now**: pull request 1 deletes it.

Already on this branch and not on `main`:

- `1f1373d`: Show backdrop fix. The owner uses it. No independent review.
- `0dd777d`, `b0138e8`, `ed89873`, `961b0fb`: the Lyrics pane. **Nobody has reviewed it.** Its author reported
  all checks passing on Windows. The merged branch itself has not been built or tested since the merge, which
  touched documents only.
- `docs/` commits: plans and decisions.

## 2. Build and test

Everything targets Windows. `ui-rs` is built for `x86_64-pc-windows-msvc` (`ui-rs/.cargo/config.toml`), so on a
Linux machine its tests do not run. **CI is your test machine.** One run takes about 9 minutes.

What may work on Linux (nobody has tried it): `rustup toolchain install 1.99.1 --component rustfmt,clippy
--target x86_64-pc-windows-msvc`, then in `ui-rs` `cargo fmt --all --check` and `cargo clippy --release
--workspace --all-targets -- -D warnings`. Clippy does not link, so it may pass without MSVC. `mockup/` has no
target set; add `--target x86_64-pc-windows-msvc` on the command line there. Do not commit any change to a
`.cargo/config.toml` to make Linux work. If it does not work or the machine is too small, use CI.

On Windows the full list is at the end of `docs/CI.md`. One test: `cargo test --release <name>` in `ui-rs`.

CI (`.github/workflows/ci.yml`) starts on every push to a pull request, drafts too. It only reads, posts
nothing, and a new push cancels the older run. CodeQL runs too. So:

1. Open each draft pull request early.
2. Push in batches, check formatting first, and wait for each result you need.
3. Artifact `shots-windows` holds the pictures of every state. Download it and look at each new one.

To show that a test fails without its fix, push the test alone first, or push a commit that reverts the fix,
note the failing run, and go on. Do that for a batch at once, not test by test. Say in the report which
tests were proved this way and which were not.

`release.yml` publishes. It starts on a push to `main` that touches `CHANGELOG.md`, or by hand. **Never start
it, never push to `main`, never push a tag.**

## 3. Part A: check the Lyrics pane

Review everything in `git diff origin/main...961b0fb`. The points below came from reading the code. Nobody
has reproduced them. Check each one first. If one is wrong, say so with the proof and change nothing for it.

| # | Place | What happens | What should happen |
|---|---|---|---|
| A1 | `component/src/host.cpp`, `mdp_host_http_get` and `mdp_host_http_cancel`; `ui-rs/src/ui/lyrics.rs` `cancel` | Cancel aborts only a GET that is registered at that moment. A worker that passed its `live()` check but has not registered yet starts its GET after the cancel. It then runs for up to 10 s and holds the `Sources` mutex, so the next track's lookup waits. | A cancelled job starts no GET, whatever the order. |
| A2 | same | Cancel aborts whichever GET is active, and a second GET at the same time is refused (`start()` returns false), which the caller reads as a failed lookup. Harmless with Lyrics alone, wrong once Artwork uses it. | Each job cancels only itself. Lyrics and Artwork requests wait their turn or run side by side within a fixed limit. A refusal is never shown as "No lyrics" or cached as a miss. |
| A3 | `ui-rs/src/ui/lyrics.rs` `lyrics_sync(true)`, called by `focus_changed_at` in `ui/panes.rs` | Coming back to the window after 5 s away clears the shown song, shows "Searching…" and looks up again, though the track did not change. Scroll position is lost, and a version the user picked by hand can be replaced by the local one. | The shown lyrics stay while the recheck runs, and change only if the answer differs. A version picked by hand stays for as long as the track plays. |
| A4 | `ui/lyrics.rs` `offset_key`, `lyrics/online.rs` `file` | Keys stored on disk and in the profile come from `DefaultHasher`. Rust does not promise the same result in later releases, so a toolchain change could lose the users' timing offsets. | A hash that is fixed in our own code, with a test holding a known value. The pane was never released, so no migration is needed. |
| A5 | `ui-rs/src/host.rs` `http_get` | The User-Agent says `mdplay/1.2.0` by hand while the crate is 1.1.0. | Taken from `CARGO_PKG_VERSION`. Do not change the version itself. |
| A6 | `ui/lyrics.rs` `answer` | A network failure and a real miss both show "No lyrics". | Tell them apart in the note, without logging the URL or track. |

**CPU (open question, not a known fault).** One minute of playback used 469 ms of process time before Lyrics and
672 ms after (`docs/CODE.md`, "Lyrics against eda0f62"). That layout had **no Lyrics slot**. It may be noise.
You cannot measure it. Instead read every path that runs while playing, and add a test that a layout without
the pane sets no deadline, asks the host for nothing and starts no work. The owner's PC measures it later.

## 4. Part B: artwork, in one pane with the lyrics

The owner's old page was one panel: bright artwork, with lyrics that could be switched on over it. The design
below follows that. The owner has not seen it and approves it by looking later, so record it as a new decision
(next free number, D-275 if still free) marked "owner's approval open".

**The pane.** Extend the existing `lyrics` element. Keep its id `lyrics`, because layouts already hold it. Show it
as "Artwork and lyrics" (`ui-rs/src/layout.rs`). The Album art and Now playing panes do not change.

- Lyrics off: the artwork at full brightness. Lyrics on: the same artwork dimmed, text over it, as now.
- A small button on the pane and a row in its right-click menu switch it. The choice is remembered in the
  profile. Default on, so the pane does what it does today.
- Lyrics on but none found: bright artwork, with a quiet note instead of an empty lyrics view.
- No artwork at all: today's plain background.

**Order of pictures.** The track's own first (front, then back, disc and artist through the existing art
requests), then the online services, then artist pictures. The network is asked only by a visible pane, after
startup (`MDP_EV_READY`), and only for services switched on.

**Services.** Deezer, iTunes, MusicBrainz with the Cover Art Archive, TheAudioDB. Not Last.fm (D-271.2).

- One switch each in Look > Advanced beside "Look up lyrics online (LRCLIB)", **all off by default**. A look
  file or preset must never turn one on or off. Follow every place `lrclib` appears in `look.rs`.
- With all switches off, nothing leaves the machine, and a test proves it.
- Read each service's current documentation for its rules: limits, required User-Agent, image sizes, attribution,
  whether an app may use it. From memory, so check: MusicBrainz wants an identifying User-Agent and at most one
  request a second. iTunes allows about 20 a minute.
- TheAudioDB needs a key. Use one only if its documentation offers a shared public key for this. Otherwise leave
  that service out, with the reason in the decision. Register no accounts and put no private key anywhere.
- If a documentation site is unreachable, say which facts are unverified in the pull request.

**Matching.** Artist and album must both match, with the same normalization as Lyrics (`key` in
`ui-rs/src/lyrics.rs`: any script, accents and punctuation kept). Share that code, do not copy it. Use the album
artist when there is one. No loose matching: a missing cover is better than a wrong one. Artist pictures come
from the artist of the matched album; with no matched album, only when exactly one artist has that name.

**Pictures.**

- Ask for the largest size the service offers that fits the existing limits in `ui-rs/src/art.rs`
  (`MAX_BYTES` 16 MiB, `MAX_PIXELS` 4096 x 4096). JPEG and PNG only, by their first bytes. No new decoder.
- `MAX_SIZE` and `MDP_ART_SIZE_MAX` are 512, which is soft in a large pane. Allow more for this pane only, up to
  1024. The other panes' requests and cache budgets stay as they are.
- Keep at most two decoded full-size pictures at once: the one shown and the next.
- Drop duplicates: the same bytes, then pictures that look the same at a small size. Keep the larger one. Test
  that two different covers are not merged.

**Slideshow.** With two or more pictures, change every 10 s with the existing motion system (no fade when the
Look's animations are off). It runs only while the track plays, the pane is visible and the window is not
minimized. Otherwise there is **no timer at all**. Menu: pause slideshow, next, previous. A track change
cancels lookups and never shows the last track's pictures under the new one, except for the same album.

**Storage (D-270).** `%TEMP%\mdplay\artwork`, at most 200 MiB, oldest out first, written to a temporary name and
then renamed. A real miss is remembered for one day, a failure is not. A damaged file is an ordinary miss. Do
file and network work on the worker, never on the main thread.

**"Save to album folder"** in the menu, for the picture shown:

- Only for a real local file's folder. Disabled for streams, archives and other path schemes.
- `cover.jpg` or `cover.png` by the picture's real format, with the original bytes, not a resized copy.
- An existing file is replaced only after a second choice that names it, as Lyrics does. Creation is exclusive.
- Nothing else ever writes to a music folder.

**Network safety.** Replies are untrusted.

- HTTPS only, except the tests' loopback server.
- Image addresses come from replies, so accept only a fixed list of host names per service. Compare the parsed
  host exactly or by a dot-bounded suffix. Refuse user names, ports and other schemes in an address.
- The Cover Art Archive answers with redirects. foobar2000's `http_client` (SDK `http_client.h`) does not document
  what it does with them. Find out what can be controlled and record what cannot.
- Limit the size of every reply before parsing. No path that can panic.
- Never log addresses, artist, album or title.

**Tests** use invented names and a loopback server: every service's good, wrong, empty, damaged and oversized
reply; Cyrillic and Japanese names; switches off; cancel on track change; Lyrics and Artwork at the same time;
cache limit; slideshow deadlines in each state (playing, paused, stopped, hidden, minimized); saving and
replacing. Add a parser test over random bytes with a fixed seed and a fixed count that takes under 10 s, as an
ordinary test so CI runs it.

**Shots** (`ui-rs/src/ui/shots.rs`, listed in `NAMES`): artwork bright, dimmed with lyrics, no lyrics found, the
button hovered, the menu, the save question, the Look switches, each important one also light at 150%. Use generated
pictures, never real covers.

## 5. Part C: known faults and edge cases (pull request 2)

These come from `docs/STATE.md`, "Open items", mostly as one line each. Causes are not given because nobody wrote them
down. Places marked (likely) come from a search and are a guess. Check every point against the code first. If it is
already right, say so with the proof and correct the document.

| # | Place | Point |
|---|---|---|
| C1 | `ui-rs/src/ui/tag_edit.rs`, `playlist/columns.rs` `single_field`, `NOT_TAGS` | F2 accepts field names that foobar2000 remaps, so the edit would go to another tag than the one shown. Refuse them. |
| C2 | `ui/tag_edit.rs` and the shim | Captured tracks are not released when foobar2000 quits with an F2 edit open. |
| C3 | `ui/tag_edit.rs` | A selection with mixed values cannot be cleared to empty. It should be possible, but only on purpose: an untouched field must still change nothing. |
| C4 | `playlist/columns.rs` `MAX_TEXT`, `ui-rs/src/host.rs` about line 1704 | Stored columns of exactly 64 KiB, or just below, are lost on reading. |
| C5 | `playlist/columns.rs` `MAX_SHOWN_TEXT`, `move_shown` | With more than 16 text columns set up, a header dragged to a new place can land at the wrong index. |
| C6 | `component/src/host.cpp` `groups_fail` (likely) | When the grouping worker fails, the view is not always told. |
| C7 | `playlist/view.rs` `MAX_TEXT`, `host.rs` about line 1692 | The stored view text is limited to 8 KiB. Text near or over it must not be lost in silence. |
| C8 | `component/src/host.cpp`, startup | Playlist listeners are registered before the first snapshot. Show whether an event in between can do harm. Fix it only if it can, and add no work to the launch path. |
| C9 | Look form, visualizer ranges | Rounding to `f32` hides the clamp warning for an entry like `24000.0001`. |
| C10 | `ui-rs/src/look.rs` `MAX_TEXT`, `host.rs` about line 1677 | A preset over 4 KiB cannot be saved. Allow a larger fixed limit that older stored looks still pass, and explain a refusal. |
| C11 | `component/src/tap.cpp`, `pure.h` (D-169, D-245) | A seek during the flush of a DSP chain edit is handled wrongly. If the SDK's order of events makes a proof impossible, leave it and say why. Do not weaken D-245. |
| C12 | `component/src/pure.h` about lines 1650 to 1670 | The limit for spilled audio can be reached while the format grows. Keep the 64 MiB limit. |
| C13 | `ui-rs/src/win/notify_icon.rs` | A failing native tray icon and its fallback must together take at most 1 s. |
| C14 | `ui-rs/src/win.rs`, `ui.rs` `cancel_drag` | If mouse capture is lost during a host call that re-enters, some held presses stay held. |
| C15 | `component/src/pure.h` about line 628 (D-021.6) | Remote schemes such as `webdav://`, and an archive inside a web address, can still reach an art source by file extension. Block them like HTTP. Private schemes of streaming components must keep working, and no component is named in the code. |
| C16 | `ui-rs/src/win/drag_out.rs`, `win.rs` `dt_drop`, `ui/rowdrag.rs` (D-200 to D-205) | Four drag cases: duplicate or stale rows when a foreign view targets the origin; Escape or closing during the target's `Drop` reported as cancelled; the drop marker left behind when `dt_drop` finds the app borrowed; the data object rebuilt each time the pointer crosses the window's edge. |

**Probably already done:** `docs/STATE.md` lists nested splits in tabs, repeated hosted elements and empty elements as
open, while `docs/PLAN.md` phase 2 ticks them (D-100 to D-105). Check the code and correct the wrong document. Build
nothing for them unless a real gap shows; describe it then.

A fault in pure logic gets a unit test or a check in `component/src/pure_test.cpp`. Where only a real window or a real
drag could show it, separate the decision from the Windows call and test the decision.

## 6. Part D: version 1.3.0 (pull request 3)

Read D-270, D-271.1 to D-271.3, D-017, D-058 and D-180 to D-189 first. Everything in Part B under "Network safety",
and its rules for switches, storage and cancelling, holds here too. Reuse that code.

**D1. ListenBrainz pane**, a new optional element with the id `listenbrainz`. The shipped layout stays as it is.

- Two views: **Profile** (recent listens, top artists, albums and tracks with a time range, listen counts) and
  **Playing** (the playing artist, album or track with what ListenBrainz offers about it, and the biography).
- Its own switch in Look > Advanced, off by default, and a user name kept in the profile. A look file carries neither.
- Read only. Ask for **no token**: read the documentation for what works without one, leave out what does not, and
  say so. mdplay submits no listens; foo_scrobbler does (D-271.1).
- Fetch when the pane shows, on a track change for the Playing view, and by a Refresh command. No timer that keeps
  asking. Keep replies in `%TEMP%\mdplay\listenbrainz` with a small fixed limit. Obey the service's rate limits.
- Clear notes for: switched off, no user name, unknown user, offline, no data yet.

**D2. Biography** from Wikipedia (D-271.3), with its own switch, off by default. Find the article through the artist's
MusicBrainz entry, never by a name search. From memory, so check: MusicBrainz mostly links to Wikidata, which then
names the article. No link, no biography. Show it as plain text with the source named, its licence as Wikipedia asks,
and a link that opens the browser only on a click and only for a Wikipedia address. D-271.3 asks how many artists have
such a link: look up about 20 varied ones by hand if you have internet access, and put only the count in the decision.

**D3. Love button** in the Playing view, only when foo_scrobbler is installed. It runs that component's own command
through foobar2000's menus, and `%lfm_love%` shows the state. The command's exact name is **not known here**. If you
cannot confirm it from public documentation, leave the button out and say so. Do not guess at run time.

**D4. Rating column.** A click sets 1 to 5, a click on the current rating clears it, through the commands of
foobar2000's Playback Statistics component (`foo_playcount`), and `%rating%` shows it. mdplay stores no rating itself.

- The commands are believed to be under "Playback Statistics/Rating" in the context menu. That is from memory: check
  its documentation. Find them by their full path, and do nothing if they are missing.
- A stock column that is hidden by default. Without the component the column editor explains what is missing.
- A click on a rating changes that row only, never plays it, and does not change the selection. Playlist reading stays
  one host call per row (D-017). No main menu or context menu is built while painting or scrolling.

**D5. Column editor**, a form like the Look form, opened from the header's menu and the layout menu: show, hide and
reorder columns; add, change and delete custom ones (title, title-format script, sort script, alignment, width or
flexible); reset to stock. It edits the existing model in `playlist/columns.rs` with its limits, and its text format
must stay readable both ways: today's stored columns load unchanged. A bad script gives a message, never a lost
column. Cancel changes nothing. Use the toolkit's form and whole text fields (`CLAUDE.md`).

**Tests and shots:** as in Part B. Loopback servers and invented names, every pane state, the editor's pages and error
states, a rating row in each state, important ones also light at 150%. New elements also need the catalogue tests in
`ui-rs/src/layout/edit/tests.rs`.

## 7. Things that catch people out

- `mockup/` compiles files from `ui-rs/src` directly. A change there can break it while `ui-rs` is green: the last
  red pull request was exactly that ("Mockup clippy").
- `ui-rs/src/host.rs` holds a fake of the shim. A new ABI function needs the C++ side, the Rust declaration and the
  fake. Tests compare event numbers and limits with `component/src/mdplay_abi.h`.
- `ui-rs/src/frameclock/tests.rs` sleeps and depends on timing. No failure there is known. If one fails, find
  out why; do not rerun it to get green.
- Use the toolkit's widgets (`CLAUDE.md`, "Using the shared toolkit"). Its catalogue is `docs/CATALOGUE.md` in
  `Kaan88/markdown-shared-rs` at the pinned commit `0c39faaa`. Read only: do not change that repository or the pin.
- A press on the new button can be lost when the window loses focus. Cancel it as the other widgets do.

## 8. Must not change

- No merge, no "ready for review", no release, tag, version change or dated changelog heading. Add your entries
  under `## Unreleased`.
- No new dependency, no change to the toolkit pin, the workflows or the pinned SDK checksum.
- No test weakened, skipped, ignored or deleted. If a test must change because the behaviour was meant to
  change, say which and why.
- Panics never cross into foobar2000 (D-007). No C++ runtime dependency.
- The foobar2000 SDK is downloaded by a script and is not committed. No foobar2000 files, decompiled code, real
  covers, real lyrics, secrets or personal data in commits. The project is MIT; copy no code under another licence.
- Out of scope, because they need the owner's PC, real hardware or another repository: Wine; real 150% screens and
  monitor moves; measurements; anything only a real drag, Explorer or Default UI can show; the shadow and card corner
  items that belong in the toolkit; moving the ReplayGain read (the SDK offers no way). Leave them in `docs/STATE.md`.

## 9. Finish, for each pull request

1. Review your own complete diff once, strictly, as if someone else wrote it. List every finding, fix them, then
   check only those fixes once. No further rounds. What is left goes into the report.
2. Update `CHANGELOG.md`, `README.md`, `docs/DESIGN.md`, `docs/CODE.md`, `docs/PLAN.md` (tick only what is done), add
   decisions, and rewrite `docs/STATE.md` (under 150 lines, without the "In the cloud" line).
3. Merge the newest base branch. In the last commit of pull request 1 delete `TASK.md`, so that none of the three holds it. End commit messages with a `Co-Authored-By` line
   naming your model.
4. Wait for CI on that newest commit. If it is red, find the cause and fix it.

If you cannot finish everything, fewer finished parts are better than all of them half done.
Leave nothing visible that does not work, and list what is missing.

**Final report**, in each pull request's text, and for all three as your last message:

- what changed and why, and your decisions;
- for A1 to A6 and C1 to C16: confirmed or wrong, with the proof;
- which tests failed before their fix, with the run;
- the result of each CI job and the commit it ran on;
- what is open or was not checked. Always include: nobody ran this in foobar2000 on Windows, no real service was
  asked from foobar2000, and CPU, memory and startup were not measured.
