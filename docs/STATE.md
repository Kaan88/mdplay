# State

Where mdplay stands: what `main` has, what this branch adds, what is built, what is next, what is
known to be wrong. Rewritten in place, never appended to; under 150 lines. The plan is
`docs/PLAN.md`, the choices are `docs/DECISIONS.md`, the code map is `docs/CODE.md`.

Written 2026-11-23, on branch `conventions`.

## Branches

| Branch | Head | What it is |
|---|---|---|
| `main` | `ca42cb8` | Phase 1 merged (`2988969`): the component, its scripts, `docs/PHASE1.md`, `docs/ROADMAP.md`. The first mdplay, a standalone player, is still at the repository root (`Cargo.toml`, `src/`, `ui/`). No `CLAUDE.md`, no `docs/DECISIONS.md`, no `docs/PLAN.md`, no unit tests, no shot runner, and the 200 ms poll still runs always. |
| `conventions` | this branch | `main` plus what `git log main..conventions` lists: five commits when this was written, six with the corrections, one more per commit afterwards. The first four by subject are below. |
| `phase1` | `0a25771` | The Phase 1 line, merged into `main`; history. |

No remote and no tag: nothing has been pushed, and the CI workflow has never run (see open items).

### The first four commits `conventions` adds over `main`

1. `0a7ffa2` *mdplay: move the superseded standalone player to archive/standalone* — the repository
   root no longer builds a program.
2. `f60b6f0` *docs: CLAUDE.md, DECISIONS.md and PLAN.md in the owner's conventions* — `ROADMAP.md` is
   folded into `PLAN.md` and removed; the README describes the component.
3. `86f087e` *mdplay: unit tests, fmt and clippy clean, no CPU at idle* — 43 unit tests against a
   fake of the shim; the always-on 200 ms poll replaced by a timer that runs only while a track
   plays, is not paused and the window is visible (D-011); `scripts/measure.ps1`.
4. `d603969` *mdplay: a headless shot runner for the interface states* — eleven states rendered to
   PNG with no window and no foobar2000, with the warm paint time of each.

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

## What was verified, and what was not

Verified in the testbed (foobar2000 2.26.3 x64, off-screen, silent) when Phase 1 was made; the
detail is in `docs/PHASE1.md`, "Verification". In short: a clean build; the DLL loads with mdplay
selected; play, pause, stop, seek, next/prev/random, the order dropdown, volume and the menu work;
closing exits cleanly; the DLL is 2.6 MB and imports only system DLLs plus `shared.dll`.

Not verified:

- **Wine.** The Phase 1 check under Wine has not been done, although D-004 asks for it before a
  phase is merged.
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
- **The documentation set is one step behind the worktree.** `docs/DESIGN.md`,
  `.github/workflows/ci.yml` and `scripts/check_dll.ps1` are new and uncommitted, and
  `scripts/fetch_sdk.ps1` has uncommitted changes (a pinned SHA-256 for the SDK download). That is
  work in progress, not part of the four commits; it is not pushed either, and no CI run exists.
- **`docs/PLAN.md` ticks "CI" as done in Phase 1** although `.github/workflows/ci.yml` is not in any
  commit, and the repository has no remote for it to run on.
- **`docs/PHASE1.md` describes the always-on 200 ms poll**; D-011 and `86f087e` replaced it with a
  timer that runs only while playing and visible. That document is the record of Phase 1, not of
  what the code does now.
- **`docs/DESIGN.md` says the minimum is 520x260 logical px**; `ui-rs/src/ui.rs` says `MIN_W` 660,
  `MIN_H` 260.

## Next

Phase 2, layout engine and editing (`docs/PLAN.md`):

1. Splitters (h/v), tab stacks, element slots, drag-resize; the layout saved in foobar2000's config
   (`cfg_var`) and to an export file.
2. Layout Editing Mode: replace, split, add tab, remove, move, copy-paste elements.
3. A menu bar built from `mainmenu_commands`, so every installed component's items appear, and a
   command palette over the same.

Before Phase 2 is called done: the Phase 1 Wine check, and the CI workflow, `check_dll.ps1` and
`DESIGN.md` committed.
