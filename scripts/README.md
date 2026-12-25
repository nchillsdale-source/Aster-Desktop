# Build and session scripts

[Project overview](../README.md) · [Development guide](../docs/development.md)

Run these from the directory containing `Cargo.toml`. For everyday use, [`../run`](../run) builds Aster if necessary and opens it in your current Wayland session.

| Script | Purpose |
| --- | --- |
| [`build`](build) | Compile the pinned Rust package in release mode and replace `dist/aster-desktop` without interrupting an existing session. |
| [`fetch-cosmic`](fetch-cosmic) | Download, check and extract the optional Fedora compositor and GTK Layer Shell packages into `build/cosmic`. |
| [`launchers`](launchers) | Create two clickable Dolphin shortcuts with paths to this checkout. Run again after moving the folder. |
| [`nested-session`](nested-session) | Start COSMIC and the shell on a private Wayland socket. The `--cosmic` launcher supplies its runtime directory and environment. |
| [`test-wayland`](test-wayland) | Run graphical tests in private KWin or COSMIC sessions. Includes the packaged app and [resize checks](../docs/development.md#resize-and-shadow-checks). Use `project-tour` to record Phase 2 or `tour` for Phase 1. |

[See how the test fixtures work](../tests/README.md)
