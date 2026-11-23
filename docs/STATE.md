# State

Where mdplay stands: what `main` has, what this branch adds, what is built, what is next, what is
known to be wrong. Rewritten in place, never appended to; under 150 lines. The plan is
`docs/PLAN.md`, the choices are `docs/DECISIONS.md`, the code map is `docs/CODE.md`.

Written 2026-11-23, on `main`.

## Branches

The repository is private on GitHub (`Kaan88/mdplay`); `main` and `integ-phase2-3` are pushed. The
pushed history was scrubbed of personal data (all commits are by the `Kaan88` noreply identity); any
older local clone has different hashes and must not be pushed.

| Branch | What it is |
|---|---|
| `main` | Phase 1, the docs, CI and automatic releases: the component, its scripts, `CLAUDE.md`, `docs/`, 43 unit tests, the shot runner, `ci.yml`, `release.yml`, `CHANGELOG.md`, `tools/`. The superseded standalone player is in `archive/standalone/`. |
| `integ-phase2-3` | Not merged, not finally reviewed. `main` as of before the release work plus Phase 2 slices (layout tree, splitters, tab stacks, saved layout, tab clicks) and a basic virtualised playlist view over the active playlist. It has its own `docs/STATE.md`, with 142 tests and 21 shots, and a build of it was installed by the owner. |

Merging `integ-phase2-3` into `main` will conflict in `docs/DECISIONS.md` (both sides use D-013: the
release decision on `main`, the layout tree on the branch; renumber the release entry to D-016 and
update its references), `docs/STATE.md` (rewrite, do not merge text), `docs/CI.md` and
`docs/CODE.md`. The owner decided to review that branch properly before it is merged.

## What is built

Phase 1, the skeleton. `docs/PHASE1.md` is the account of how it was built:

- **The component**: `foo_ui_mdplay.dll`, x64 Release, static CRT, registering a
  `user_interface_v2`. All foobar2000 access goes through the C ABI in
  `component/src/mdplay_abi.h`.
- **The window**: a plain Win32 `WS_OVERLAPPEDWINDOW` (class `mdplay_main_window`), native caption
  in Windows 11 dark mode, DPI aware, minimum 660x260 logical px. The whole frame is composed into
  a software bitmap and blitted with one `SetDIBitsToDevice`.
- **The toolbar**: stop, play, pause, previous, next, random; the playback-order dropdown; the
  volume slider (-100 dB "mute" to 0 dB, wheel 2 dB a notch); the menu button (Preferences, Switch
  to Default UI, Exit). Below it the seekbar row, a placeholder main area and the status bar.
- **Status bar and title**: foobar2000's title format for the track line, "Playback stopped."
  otherwise, and foobar2000's menu-hint override while it lasts. The window title is
  `[%artist% - ]%title% [mdplay]` while a track plays or is paused.
- **Input and state**: transport and order go to `playback_control`; a seek is sent on release;
  keys go to foobar2000's shortcut manager except Esc/Up/Down/Enter inside an open popup. State is
  re-read on foobar2000's callbacks, and a 200 ms timer runs only while playing, unpaused and
  visible.
- **Window placement**: written to a `cfg_string` as `left,top,right,bottom,maximized` on
  `WM_EXITSIZEMOVE` and in `destroy()`; neither write happens in off-screen test mode. On restore a
  saved rectangle of at least 200x150 takes the work area of the nearest monitor
  (`MONITOR_DEFAULTTONEAREST`) and is shifted and shrunk into it, so a changed monitor layout moves
  the window rather than losing it; the placement is never dropped for being off every monitor. Only
  a string that does not parse to five numbers, or a rectangle under 200x150, is ignored.
- **Tests**: 43 unit tests over a fake host (volume curve, seek math, time formatting, order
  mapping, popup keys, drags, status and title, layout, timer rules, painting) and one shot-runner
  test that renders eleven states, asserts that no two frames of the same size are identical (`narrow`
  and `scale-150` have sizes of their own, so they are compared with nothing) and that each paints
  in under 100 ms.

## Releases

On `main`, never run (D-013):

- **`CHANGELOG.md`** in Keep a Changelog form, newest first, with `## Unreleased` and no version
  heading: nothing is released while the first version heading is absent. It describes what Phase 1
  does in plain words.
- **`.github/workflows/release.yml`**: a push to `main` that touches `CHANGELOG.md`, or
  `workflow_dispatch`. Job `changelog` (ubuntu, `pwsh`) tests and runs `tools/changelog-notes.ps1`
  against the remote's tags and reports `nothing to release` when there is no version heading or the
  tag already exists. Job `release` (windows, only when a release is due) runs the same toolchain,
  cache, tests, `scripts/build.ps1` and `scripts/check_dll.ps1` as `ci.yml`, names the package
  `foo_ui_mdplay-<version>.fb2k-component`, writes `SHA256SUMS`, tags the built commit
  `v<version>` and publishes a GitHub release with the changelog entry as its notes. `docs/CI.md`
  has the steps and how to recover a half-finished release.
- **The version lives in `CHANGELOG.md` only**: the DLL has no version resource and neither file
  has a version that the other must match.

## What was verified, and what was not

Verified in the testbed (foobar2000 2.26.3 x64, off-screen, silent) when Phase 1 was made; the
detail is in `docs/PHASE1.md`, "Verification". In short: a clean build; the DLL loads with mdplay
selected; play, pause, stop, seek, next/prev/random, the order dropdown, volume and the menu work;
closing exits cleanly; the DLL is 2.6 MB and imports only system DLLs plus `shared.dll`.

Verified for the releases on 2026-11-23, without running a workflow: both workflow files parse as
YAML; the two `tools/` scripts parse and `tools/test-changelog-notes.ps1` passes locally (39 checks,
including no heading, a version, a suffix, an existing tag and CRLF line endings); and every
PowerShell step of both jobs was taken out of the file and run the way a runner runs it, against a
scratch git repository with a bare remote, with a dummy package and `gh` stubbed (29 checks): the
version and notes it reads, the rename, `SHA256SUMS`, the tag on the built commit, and the argument
list given to `gh release create`.

Not verified:

- **Wine.** The Phase 1 check under Wine has not been done, although D-004 asks for it before a
  phase is merged.
- **Neither workflow has run on GitHub**: the repository was only just pushed, so the job graph, the action versions, the
  runners and `gh release create` are unproven.
- **No release has been made**: `CHANGELOG.md` still says `## Unreleased`, which is the intended
  state until the owner renames it.
- **DPI and monitors.** Only 100% on one monitor has been seen; `WM_DPICHANGED` is unexercised.
- **`override_statusbar_text`**: implemented, never provoked by the core in the testbed.
- **Placement restore**: checked in an on-screen run before test mode existed, not since.
- **Pixels.** The shot runner checks that every state renders, differs and is quick; there is no
  pixel baseline, so a state that changes how it looks is not caught.

## Budgets (`docs/PLAN.md`)

| Budget | Target | Measured |
|---|---|---|
| Startup time | under 50 ms | not measured |
| Private memory added | under 15 MiB | not measured |
| Frame time | under 8 ms at 1100x700, at 100% and 150% | 0.1–0.9 ms warm paint per shot state, painting into the bitmap only, not the blit (`d603969`) |
| CPU at idle | nothing while stopped, paused or minimized | stopped 0.66% → 0.08%, paused 0.43% → 0.04% of one core, by `scripts/measure.ps1` on the testbed (`86f087e`); the minimized states are not recorded |
| Launch path | nothing scanned, loaded or fetched in `init` | no change since Phase 1: `win::create` makes the window and paints once |

## Known problems and open items

- **`foo_ui_std.dll` cannot be removed** from a 2.26.3 install: without it foobar2000 stops with
  "one or more of the installed components have been damaged", even with mdplay selected (tried).
  Default UI also stays installed as the way back.
- **No main area yet**: a placeholder. No menu bar, no tooltips; `show_now_playing` does nothing;
  `hide` minimizes.
- **Core dialogs** (Preferences, error popups) are real windows the component cannot move off-screen,
  so automated runs avoid opening them.
- **CI has never been looked at.** `.github/workflows/ci.yml`, `scripts/check_dll.ps1` and the
  pinned-SHA-256 `scripts/fetch_sdk.ps1` are on `main` and pushed; a run may have started on the
  push, and its result has not been read.
- **The release has never run**, and its second half cannot be undone in one step: the tag is pushed
  before `gh release create`, so a failure between them leaves a tag without a release and the next
  push reports `nothing to release` (the tag exists). `docs/CI.md` has the recovery.
- **`docs/PLAN.md` ticks "CI" as done in Phase 1**; the workflow is on `main` now, but it has never
  run (see above).
- **`docs/PHASE1.md` describes the always-on 200 ms poll**; D-011 and `86f087e` replaced it with a
  timer that runs only while playing and visible. That document is the record of Phase 1, not of
  what the code does now.

## Next

Phase 2, layout engine and editing (`docs/PLAN.md`; slices 1 and 2 exist on `integ-phase2-3`):

1. Splitters (h/v), tab stacks, element slots, drag-resize; the layout saved in foobar2000's config
   (`cfg_var`) and to an export file.
2. Layout Editing Mode: replace, split, add tab, remove, move, copy-paste elements.
3. A menu bar built from `mainmenu_commands`, so every installed component's items appear, and a
   command palette over the same.

First, whoever picks this up: read the first CI run on GitHub (`gh run list`), then review
`integ-phase2-3` (`git diff main...integ-phase2-3`; its last max-effort review was cut off) and merge it
as described under Branches. The Phase 1 Wine check is still owed. The first release is the owner
renaming `## Unreleased` in `CHANGELOG.md`, and only after the code has been checked.
