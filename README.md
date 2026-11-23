# mdplay

A user interface component for [foobar2000](https://www.foobar2000.org/) (x64): the toolbar, seekbar
and status bar so far, drawn by hand with
[markdown-shared-rs](https://github.com/Kaan88/markdown-shared-rs), with a layout engine and
playlist views to come. foobar2000 keeps doing playback, the library and every other component;
mdplay only draws the interface. It is chosen in Preferences > Display > User interface module, and
Default UI stays installed as the way back. Windows first; Linux through Wine is in scope.

- `component/`: the C++ shim (MSVC, foobar2000 SDK), the `user_interface` service and the C ABI.
- `ui-rs/`: the Rust staticlib with the window and everything drawn in it.
- `docs/`: start with [`docs/STATE.md`](docs/STATE.md); the plan is [`docs/PLAN.md`](docs/PLAN.md).
- `archive/standalone/`: the first mdplay, a player with its own audio engine, replaced by this.
  `docs/MECHANICS.md` (how foobar2000 plays) stays as reference.

![stopped](docs/screenshots/phase1.png)

## Build and try it

You need Rust (1.99.1, MSVC), Visual Studio with the C++ tools, and a foobar2000 2.26+ x64 to copy.

```powershell
.\scripts\build.ps1          # ui-rs, then the C++ shim; the foobar2000 SDK is fetched once
.\scripts\testbed.ps1        # testbed\: a copy of a foobar2000 install with a fresh profile
.\scripts\install.ps1        # into the testbed
```

Tests run in `ui-rs/` (`cargo test --release`); `tests\shots.ps1` renders the interface states to
PNG without a window. Never try a build on a foobar2000 you use: use the testbed. How to move a real
install to mdplay, and back, is in [`docs/CODE.md`](docs/CODE.md).

Not affiliated with foobar2000.
