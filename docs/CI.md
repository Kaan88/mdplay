# CI

What `.github/workflows/ci.yml` runs, step by step, as the file is. Everything is on
`windows-latest`; there is no Linux job and no Wine job.

**State of the file:** it is not in any commit yet (it sits untracked in the worktree), the repository
has no remote, and it has therefore never run. As written it cannot pass yet: the `component` job's
last step runs `scripts/check_dll.ps1`, which is untracked too. The SDK download is not the problem —
the committed `scripts/fetch_sdk.ps1` already fetches `SDK-2026-10-01.7z` with `curl.exe` and unpacks
it with a bare `tar.exe`; the uncommitted change only adds a pinned SHA-256 check to that path.
`docs/STATE.md` records this.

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
3. `Swatinem/rust-cache@v2`, `workspaces: ui-rs`, `key: ui-rs`.
4. `cargo fmt --all --check`.
5. `cargo clippy --release --workspace --all-targets -- -D warnings`.
6. `cargo test --release --workspace --no-fail-fast` — the 43 unit tests, and the shot-runner test,
   which here writes no PNG (no `MDPLAY_SHOTS_DIR`). The target and rustflags come from
   `ui-rs/.cargo/config.toml`: `x86_64-pc-windows-msvc`, `+crt-static`, `windows_raw_dylib`.
7. **Shot runner (smoke test)** — `if: ${{ !cancelled() }}`, `working-directory: .` (the repository
   root, overriding the job default), `shell: pwsh`, `./tests/shots.ps1`. It renders the eleven
   states into `ui-rs/target/shots`, checks every named PNG exists and is a PNG, and prints each
   state's warm paint time. Because of the `!cancelled()` condition it runs even after fmt, clippy
   or the tests failed, so a broken check still produces pictures to look at.
8. `actions/upload-artifact@v7`, `if: ${{ !cancelled() }}`, artifact `shots-windows`, path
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
   download path: the official `SDK-2026-10-01.7z` from foobar2000.org, unpacked with `tar.exe`. The
   committed version does not check the archive's hash; the uncommitted change adds a pinned SHA-256
   check, which a committed workflow would then get. The script then runs `cargo build --release` in
   `ui-rs/`, finds Visual Studio through `vswhere`, runs MSBuild `Release|x64`, and writes
   `component/build/Release/x64/foo_ui_mdplay.dll` and `dist/foo_ui_mdplay.fb2k-component`.
5. **No C++ runtime dependency** — `shell: pwsh`, `./scripts/check_dll.ps1`. It runs
   `dumpbin /dependents` on the DLL, fails if anything imports `msvcp*`, `vcruntime*`, `concrt*`,
   `vccorlib*`, `ucrtbase` or `api-ms-win-crt*`, and fails if `shared.dll` is not imported (D-007).
6. `actions/upload-artifact@v7`, artifact `foo_ui_mdplay`, path
   `dist/foo_ui_mdplay.fb2k-component`, `if-no-files-found: error`, `retention-days: 14`.

## What it does not do

- **No Wine check.** D-004 requires every phase to be checked under Wine before it is merged; that
  is done by hand on a Linux machine or WSL2 with a Wine prefix, not here.
- **No x86 and no Debug.** The component is x64 Release only.
- **It never starts foobar2000.** No testbed, no `start-testbed.ps1`, no posted input, no
  screenshot of a real window: the shots are rendered off-screen, without a window.
- **No measurements.** `scripts/measure.ps1`, startup time and private memory are not part of any
  job; the budgets are checked by hand.
- **No pixel comparison.** The shot job checks presence, format and paint time only, so a visual
  change that still renders passes.
- **No install, no publish, no release.** The artifact is the only output.

## Running the same things locally

```powershell
cd ui-rs
cargo fmt --all --check
cargo clippy --release --workspace --all-targets -- -D warnings
cargo test --release --workspace --no-fail-fast
cd ..
.\tests\shots.ps1
.\scripts\build.ps1
.\scripts\check_dll.ps1
```

`docs/CODE.md` has the full set, including the testbed and the measurements. CI is the confirmation
of what was already run here, not the first run.
