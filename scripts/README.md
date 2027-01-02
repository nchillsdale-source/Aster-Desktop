# Build and session scripts

Run commands from the checkout root. Use a normal account for building, testing and both previews. For a dedicated login follow the [Fedora installation guide](../docs/packaging.md). The display manager owns the installed login scripts.

## Build and launch

| File | Purpose |
| --- | --- |
| [doctor](doctor) | Check launch requirements or use `--dev`, `--nested` and `--session` for a particular environment. |
| [build](build) | Compile the locked shell and Lumen executable, validate its version and replace `dist/aster-desktop` atomically. |
| [build-locker](build-locker) | Verify, test and build the private [swaylock helper](../locker/README.md). Supports an offline source supplement. |
| [build-compositor](build-compositor) | Check Fedora RPM signatures, pinned RPM and Rust archive digests, then build `dist/aster-comp` in isolation. See the [source and offline options](../docs/compositor.md). |
| [fetch-layer-shell](fetch-layer-shell) | Extract the signed Fedora GTK Layer Shell runtime locally for systems missing the system library. |
| [fetch-cosmic](fetch-cosmic) | Run the two compositor setup helpers for older installation instructions. |
| [launchers](launchers) | Write three machine-local shortcuts to the project directory. Rerun after moving the checkout. |
| [test-wayland](test-wayland) | Start an isolated KWin display and optionally test Aster as a nested compositor. See [graphical tests](../tests/README.md). |

## Runtime helpers

| File | Purpose |
| --- | --- |
| [nested-session](nested-session) | Start Aster’s private compositor, then the shell, under the bus created by [run](../run). Keep the host Qt scheme and stop both when either exits. |
| [compositor-settings](compositor-settings) | Stage title bar controls, focus colors and shortcuts in a private compositor profile. Reject unsafe destinations. |
| [session-environment](session-environment) | Validate Wayland and optional X11 readiness, check graphical session ownership and preserve explicit Qt colors when [providing a dark palette](../docs/appearance.md#how-the-controls-interact). |
| [start-aster](start-aster) | Verify a local logind seat, check the profile and idle timeout, supervise the login and clean up on sign-out. |
| [session-idle](session-idle) | Start the standalone idle watcher with the selected timeout and pre-sleep lock. |
| [session-lock](session-lock) | Run the Wayland locker in the independent session and report readiness to systemd. |

## Packaging and maintenance

| File | Purpose |
| --- | --- |
| [stage-session](stage-session) | Assemble the explicit install tree in a new directory and exclude local profiles and unrelated files. |
| [package-session](package-session) | Build one unsigned Fedora 45 x86-64 RPM. Validate the identity and compare the extracted payload to staging. |
| [sign-session](sign-session) | Sign a separate copy with the maintainer’s existing key, export the public certificate and verify the release pair. |
| [update-session](update-session) | Check a fingerprint and signature, preview the selected transaction and require confirmation for installation or rollback. See [updates](../docs/updates.md). |

[Desktop overview](../README.md) · [Development guide](../docs/development.md) · [Verification](../docs/verification.md)
