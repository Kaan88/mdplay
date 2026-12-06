# CI

What `.github/workflows/ci.yml` and `.github/workflows/release.yml` run, step by step, as the files
are. Everything is on `windows-latest` except the release's changelog job, which needs only
PowerShell: there is no Wine job.

**State of the files:** both are committed and pushed to GitHub, and neither has ever run: GitHub refuses to
start the jobs because the account's Actions budget is used up. The action versions below match the sister
repositories (`../hub`, `../markdown-editor-ai`, the two most recently updated) and the releases they
name exist: `actions/checkout` v7.0.1 and `actions/upload-artifact` v7.0.2 are published; `../mv` and
`../markdown-shared-rs` are still on `@v4` and are the ones behind. `docs/STATE.md` records that
neither workflow has run.

## When it runs

| Trigger | |
|---|---|
| `push` | branches: `main` only |
| `pull_request` | any |
| `workflow_dispatch` | by hand |

The two jobs are independent and run in parallel; neither needs the other.

- **Concurrency:** group `ci-${{ github.workflow }}-${{ github.ref }}`, `cancel-in-progress: true` —
  a new push to the same ref cancels the run before it.
- **Permissions:** `contents: read`.
- **Environment:** `CARGO_TERM_COLOR=always`, `CARGO_INCREMENTAL=0`, `RUST_TOOLCHAIN=1.99.1`.

## Job `ui-rs`

`runs-on: windows-latest`, `timeout-minutes: 60`, every `run` step in `ui-rs/` unless it says
otherwise.

1. `actions/checkout@v7`.
2. `dtolnay/rust-toolchain@master` with `toolchain: ${{ env.RUST_TOOLCHAIN }}` (1.99.1),
   `targets: x86_64-pc-windows-msvc`, `components: rustfmt, clippy`.
3. `Swatinem/rust-cache@v2`, `workspaces: ui-rs` and `mockup` (one cache for both), `key: ui-rs`.
4. `cargo fmt --all --check`.
5. `cargo clippy --release --workspace --all-targets -- -D warnings`.
6. `cargo test --release --workspace --no-fail-fast` - the unit tests, and the shot-runner test,
   which here writes no PNG (no `MDPLAY_SHOTS_DIR`). The target and rustflags come from
   `ui-rs/.cargo/config.toml`: `x86_64-pc-windows-msvc`, `+crt-static`, `windows_raw_dylib`.
7. **Mockup fmt, clippy, tests** — three steps in `mockup/`: `cargo fmt --check`,
   `cargo clippy --release --all-targets -- -D warnings`, `cargo test --release`. The mockup is its
   own workspace and compiles `ui-rs/src` files directly, so a change there can break it. It has no
   `.cargo/config.toml`: the runner's own MSVC target, without `ui-rs`'s rustflags.
8. **Shot runner (smoke test)** — `if: ${{ !cancelled() }}`, `working-directory: .` (the repository
   root, overriding the job default), `shell: pwsh`, `./tests/shots.ps1`. It renders the twenty-eight
   states into `ui-rs/target/shots`, checks every named PNG exists and is a PNG, and prints each
   state's warm paint time. Because of the `!cancelled()` condition it runs even after fmt, clippy
   or the tests failed, so a broken check still produces pictures to look at.
9. `actions/upload-artifact@v7`, `if: ${{ !cancelled() }}`, artifact `shots-windows`, path
   `ui-rs/target/shots/*.png`, `if-no-files-found: warn`, `retention-days: 14`.

## Job `component`

`runs-on: windows-latest`, `timeout-minutes: 60`, no `working-directory` default.

1. `actions/checkout@v7`.
2. `dtolnay/rust-toolchain@master` with 1.99.1 and the MSVC target. No `rustfmt`/`clippy`: this job
   does not lint.
3. `Swatinem/rust-cache@v2`, `workspaces: ui-rs`, `key: component` (a separate cache from the
   `ui-rs` job).
4. **Build the component (Rust staticlib, then MSBuild, static CRT)** — `shell: pwsh`,
   `./scripts/build.ps1`. There is no local SDK copy on the runner, so `fetch_sdk.ps1` takes its
   download path: the official `SDK-2026-10-01.7z` from foobar2000.org, checked against the pinned
   SHA-256 and unpacked with Windows' own `tar.exe`. The script then runs `cargo build --release` in
   `ui-rs/`, finds Visual Studio through `vswhere`, runs MSBuild `Release|x64`, and writes
   `component/build/Release/x64/foo_ui_mdplay.dll` and `dist/foo_ui_mdplay.fb2k-component`.
5. **No C++ runtime dependency** — `shell: pwsh`, `./scripts/check_dll.ps1`. It runs
   `dumpbin /dependents` on the DLL, fails if anything imports `msvcp*`, `vcruntime*`, `concrt*`,
   `vccorlib*`, `ucrtbase` or `api-ms-win-crt*`, and fails if `shared.dll` is not imported (D-007).
6. **First-frame trace assertions** — `./tests/first-frame-traces.ps1` exercises the startup
   log checker with successful registration, both failing APIs, a missing outcome, and duplicated or
   out-of-order events. The UI unit tests exercise the message handlers with a fake host.
7. **Shim tests** — `shell: pwsh`,
   `./scripts/test-shim.ps1`. It finds Visual Studio through `vswhere`, builds
   `component/src/pure_test.cpp` with `cl /std:c++20 /EHsc /W4 /WX` into
   `component/build/pure_test/` and runs it: the UTF-8 cut, row packing, the group starts and the
   group-build state machine of `component/src/pure.h`. A warning, a compile error or a failed check
   fails the job. It also builds `tap_callsite_test.cpp` against the production
   `tap.cpp` and `vis_callsite_test.cpp` against functions extracted from
   `vis.cpp`, using SDK-free stand-ins to test the real call sites.
   The native dui_appearance_test.cpp uses SDK GUIDs and GDI handles.
8. **Off-screen album art testbed** downloads the official x64 foobar2000 2.26.3 installer,
   verifies its pinned SHA-256, and extracts the program files with 7-Zip. The runner builds
   the fixture DLL and starts two fresh portable sessions with `MDPLAY_TEST_OFFSCREEN=1`.
   Synthetic sources exercise slow covers, a saturated queue, cancellation and lost delivery.
   The fixture probes real SDK claims for HTTP and HTTPS MP3 URLs and requires immediate
   no art for both. Dispatch is disabled during these probes so a regression cannot open a URL.
   The second launch checks slow covers taken by the grouped playlist and verifies that a
   persistently failing source settles at idle and throughout advancing playback. It also checks
   that the Album art pane receives a private-scheme extractor's thumbnail when focused. The exit
   probe checks abort delivery to a live worker. Each session has a five-minute trace deadline.
9. `actions/upload-artifact@v7`, artifact `foo_ui_mdplay`, path
   `dist/foo_ui_mdplay.fb2k-component`, `if-no-files-found: error`, `retention-days: 14`.

## What `ci.yml` does not do

- **No Wine check.** D-004 requires every phase to be checked under Wine before it is merged; that
  is done by hand on a Linux machine or WSL2 with a Wine prefix, not here.
- **No x86 and no Debug.** The component is x64 Release only.
- **No measurements.** `scripts/measure.ps1`, startup time and private memory are not part of any
  job; the budgets are checked by hand.
- **No pixel comparison.** The shot job checks presence, format and paint time only, so a visual
  change that still renders passes.
- **No install, no publish, no release.** This workflow's artifact is its only output. A release is
  `release.yml` below.

## Release (`.github/workflows/release.yml`)

A release is a version heading in `CHANGELOG.md`, not a tag typed by hand (D-013). This workflow has
never run.

**Making a release.**

1. In `CHANGELOG.md`, rename `## Unreleased` to `## 0.1.0 - 2026-11-23` — `X.Y.Z`, optionally with a
   suffix such as `-beta.1`, and a date. Start a new empty `## Unreleased` above it.
2. Commit and push to `main`. A push to `main` that touches `CHANGELOG.md` is what releases; nothing
   else in the repository triggers one.
3. **Job `changelog`** (`ubuntu-latest`, `pwsh`) runs `tools/test-changelog-notes.ps1`, reads the
   remote's tags with `git ls-remote`, and runs `tools/changelog-notes.ps1`. The first `## <x.y.z>`
   heading in the file is the version and the text under it is the notes. No such heading, or the tag
   `v<version>` already on the remote: it prints `nothing to release` and the run ends successfully,
   having built nothing.
4. **Job `release`** (`windows-latest`, `needs: changelog`, and only when a release is due) does what
   `ci.yml` does: `actions/checkout@v7`, `dtolnay/rust-toolchain@master` (1.99.1, MSVC target),
   `Swatinem/rust-cache@v2` with key `release`, `cargo test --release --workspace --no-fail-fast` in
   `ui-rs`, `./scripts/build.ps1`, `./scripts/check_dll.ps1`. Then it renames
   `dist/foo_ui_mdplay.fb2k-component` to `dist/foo_ui_mdplay-<version>.fb2k-component`, writes
   `dist/SHA256SUMS` (`<sha256>  foo_ui_mdplay-<version>.fb2k-component`, the format `sha256sum -c`
   reads), and writes the entry to `dist/release-notes.md`.
5. It tags the commit it built — `v<version>`, annotated, pushed to `origin` — and then runs
   `gh release create <tag>` with `--verify-tag`, title `mdplay <version>`, `--notes-file
   dist/release-notes.md`, and the component and `SHA256SUMS` attached. A version with a suffix is
   marked a pre-release; a plain one is a normal release, which is what `releases/latest` finds. It
   is never a draft.

**Its rules and limits.**

- **Triggers:** `push` to `main` with `paths: CHANGELOG.md`, and `workflow_dispatch`. Nothing else.
- **Concurrency:** group `release`, `cancel-in-progress: false` — a second release waits for the first
  and no run is cancelled half way through pushing a tag.
- **Permissions:** `contents: read` for the workflow; `contents: write` only on the `release` job,
  which needs it for the tag push and the release.
- **The tag is made after the build**, so a failed build or a failed check leaves no tag. If the tag
  push succeeds and `gh release create` fails, the tag exists with no release and the next push says
  `nothing to release`: delete the tag (`git push origin :refs/tags/v<version>`) and run
  `workflow_dispatch` on `main`, or publish that tag's release by hand.
- **`workflow_dispatch` runs on the branch it is started on** and tags that commit: run it on `main`.
- **Nothing is signed, and there is no updater.** The assets are the component and `SHA256SUMS`; no
  installer, no manifest, no signature.
- **It does not check the DLL's version** (it has none: `component/` has no version resource) and it
  does not touch `ui-rs/Cargo.toml`. The version exists in `CHANGELOG.md` and in the tag.
- **It must run on Windows for the build**: the changelog job takes seconds and fails before the
  build, which is the point of splitting them.

## Running the same things locally

```powershell
cd ui-rs
cargo fmt --all --check
cargo clippy --release --workspace --all-targets -- -D warnings
cargo test --release --workspace --no-fail-fast
cd ..\mockup
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
cd ..
.\tests\shots.ps1
.\scripts\build.ps1
.\scripts\check_dll.ps1
.\scripts\test-shim.ps1
```

The release has no local equivalent beyond those, except the changelog half, which runs on its own:

```powershell
pwsh tools\test-changelog-notes.ps1      # the parser's self-test, no git, no network
pwsh tools\changelog-notes.ps1           # the newest entry, or "nothing to release"
pwsh tools\changelog-notes.ps1 -ExistingTags v0.1.0
```

`docs/CODE.md` has the full set, including the testbed and the measurements. CI is the confirmation
of what was already run here, not the first run.
