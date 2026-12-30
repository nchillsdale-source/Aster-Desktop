# Integration tests

[Project overview](../README.md) · [Source guide](../src/README.md) · [Verification commands](../docs/development.md#verification) · [Results and limitations](../docs/verification.md)

Aster Desktop keeps most Rust assertions beside the code they exercise. This directory holds the release checks, private Wayland fixtures and one optional live model test. Run commands from the repository root as an ordinary user.

| What to check | Command |
| --- | --- |
| Rust tests that run without a display | `./dev cargo test --locked --all-targets` |
| Graphical tests in a private Wayland window | `scripts/test-wayland` |
| Graphical tests with the Aster compositor | `scripts/test-wayland --nested` |
| Window position and size on reopen, multiple windows, rules and a missing monitor | `scripts/test-wayland --nested shell::tests::reopen` |
| Mouse controls, keyboard access, compact layout and save failures | `scripts/test-wayland mouse_preferences` and `scripts/test-wayland --nested mouse_preferences` |
| Window renderer readout and EGL surface stability | `scripts/test-wayland --gpu --nested desktop_effect_preferences` |
| Konsole wobble and opacity with an accelerated renderer | `scripts/test-wayland --gpu --nested windows` |
| Keyboard ownership after switching to the same tool or launching a service | `scripts/test-wayland --nested tool_no_op_activation` |
| Lumen keyboard targets and bounded cache | Run `scripts/test-wayland lumen_keyboard_cursor` and `scripts/test-wayland thumbnail_cache_reuse`, then repeat with `--nested`. |
| Lumen File Tools, split view, settings, tags and network handling | `scripts/test-wayland lumen::tests::workbench` on a disposable bus and Wayland seat |
| Archive browsing, inspection, batch rename and shelf | Use `scripts/test-wayland` with each of `archive_window`, `lumen_file_inspection`, `lumen_batch_preview`, `lumen_file_shelf` and `lumen_shelf_dismissal`. |
| Lock screen wallpaper, layout and fallback | `tests/lock-screen.sh`, `scripts/test-wayland wallpaper_and_unlock_preferences` and the [disposable login checks](../docs/lock-screen.md#verify-in-a-disposable-login) |
| Calculator, checklist, focus timer and unit converter | Run `scripts/test-wayland calculator_widget` and `scripts/test-wayland widget_utilities`. Both filters include Spanish at larger text sizes. |
| Start folders, initials and the panel font picker | Run `scripts/test-wayland launcher_on_wayland` and `scripts/test-wayland panel_appearance_and_tray`. |
| Packaged shell and launchers | `scripts/test-wayland release` or `scripts/test-wayland --nested release` |
| Packaged MCP adapter without a display | `scripts/build && python3 tests/wayland/mcp.py` |

## Build, packaging and recovery

| File | What it checks |
| --- | --- |
| [`lock-screen.sh`](lock-screen.sh) | Uses only local stand-ins to verify runtime path restrictions, readiness and the system locker fallback. [The helper build](../locker/README.md) exercises fingerprint presentation independently. |
| [`build.sh`](build.sh) | Substitutes a small Cargo fixture to check build paths and preservation of the last working binary after a failed build. |
| [`compositor-build.sh`](compositor-build.sh) | Checks digest and RPM failures. With `--full`, also tests an incompatible patch and rebuilds offline from the [signed input cache](../docs/compositor.md#offline-and-repeat-builds). |
| [`fetch-cosmic.sh`](fetch-cosmic.sh) | Exercises GTK Layer Shell extraction and recovery with real ELF libraries, simulated package tools and no downloads. |
| [`doctor.sh`](doctor.sh) | Simulates missing dependencies, devices and session files in a temporary filesystem. |
| [`distribution.sh`](distribution.sh) | Tests launcher quoting, safe startup, shortcut rollback, staged login files and session checks for closing, active, background and disappearing logins. |
| [`updates.sh`](updates.sh) | Builds and signs disposable RPMs to check signer identity, update direction and transaction approval. |
| [`session/transactions.py`](session/transactions.py) | Drives the interactive updater and checks the RPM database and installed files after approval, cancellation and rollback. Run only through `tests/updates.sh`. |

## Graphical checks

Use [`scripts/test-wayland`](../scripts/test-wayland) to run these cases. It builds on the host and starts KWin inside Bubblewrap with a temporary home, isolated network, private bus and virtual input devices. The default renderer uses software. The optional `--gpu` flag exposes a render device. For `--nested`, first [build the Aster compositor](../docs/compositor.md) and install GTK Layer Shell. See the [harness dependencies](../docs/tray.md#wayland-test-harness).

For one Rust test, append a filter such as `scripts/test-wayland --nested project_workspaces`. For a packaged case, append the matching arguments below. The Python and shell helpers in this table expect the harness environment.

| File | Arguments | What it checks |
| --- | --- | --- |
| [`wayland/release.sh`](wayland/release.sh) | `release` | Starts the optimized shell from a path with spaces and exercises keyboard shortcuts, project routing and app launch. |
| [`wayland/startup.py`](wayland/startup.py) | `--nested startup` | Checks first-run Quick Setup and Skip across restarts, local approval of an MCP request to open Lumen, XWayland opt-in, X11 geometry on reopen, Safe Mode and profile recovery. |
| [`wayland/lumen.py`](wayland/lumen.py) | `lumen-release` | Exercises the packaged file manager and verifies that Open Bin routes to Lumen. |
| [`wayland/notifications.py`](wayland/notifications.py) | `--nested notifications` | Sends alerts to the verified inner service and uses the Gaming Mode shortcut. Checks inbox delivery, dismissal, unread badges, banner suppression and recovery, and preservation of Do Not Disturb. |
| [`wayland/windows.py`](wayland/windows.py) | `--nested windows` | Checks Konsole’s title bar, contrast, focus, maximize, minimize, restore and close. Samples rendered edges during a drag and compares pixels while held and after release. |
| [`wayland/repaint.py`](wayland/repaint.py) | `repaint` or `repaint-motion` | Compares pixels captured from the private display after resize drags over still and animated wallpapers. |
| [`wayland/performance.py`](wayland/performance.py) | `performance` or `performance-motion` | Samples resource use in an idle release build or with wallpaper animation running. |

See [resize and shadow checks](../docs/development.md#resize-and-shadow-checks) for the capture tools and [wallpaper frame pacing](../docs/development.md#wallpaper-frame-pacing) for the distinction between rendering throughput and displayed frames.

### Window and gaming checks

Run the keyboard and sizing cases on an isolated Wayland display with their private profiles. The window tools tests use a disposable compositor response socket. Verify the actual frame behavior in a nested session as well.

- `custom_zones_keyboard`, `window_tools_roster` and `window_tools_compact_spanish` check keyboard edits, profile switching, current window identities, grouping, tabs, pinning, undo, larger text and visible focus.
- `gaming_controls`, `gaming_fullscreen`, `gaming_spanish` and `gaming_capture_lifecycle` check automatic entry, manual override, exit, independent overlay preference, privacy and compact controls.
- `app_mixer_live_controls`, `app_mixer_compact_spanish` and `device_controls_app_mixer` use isolated playback fixtures. Include duplicate app names, mixed levels and a program that exits just before a requested change.
- `lumen_folder_sizes` and `lumen_folder_size_pages` check recursive counts, asynchronous updates, numeric sorting and pagination.

- `lumen_folder_size_relaunch` counts folder opens across windows and processes. It checks reuse, forced refresh, interruption during a second scan, enabling totals while open and selective invalidation after a nested edit.
- `lumen_view_folder_memory` checks per-folder choices, independent panes, resets and persistence. Use `lumen_slow_drive_startup` to check that browsing remains available during drive detection. Set `ASTER_TEST_LONG_DRIVE=1` to stretch the simulated delay to 31 seconds.
- Use the offline Aster guest for `live_task_previews`, `capture_picture_in_picture`, `capture_native_sources` and `capture_native_rotation`. Verify lock revokes active output, window and cursor sessions, rejects new requests and allows fresh connections after unlocking.
- Run `scripts/test-wayland --gpu --nested shell::tests::reopen` for the 3440 × 1440 virtual display or drop `--gpu` for 1600 × 1000. This exercises real tab, group, pin, fullscreen, undo, custom snap and window close lifetimes. A narrow side snap must return at the exact same size after minimize, maximize or reopen.
- The startup case checks the KDE bridge condition with the packaged fallback and with `xdpyinfo` when present. It verifies visible and transparent windows of the same X11 class, including a previously visible window that remaps as a transparent bridge proxy.

## Clients and model replies

| File | Purpose |
| --- | --- |
| [`wayland/mcp.py`](wayland/mcp.py) | Exercises the public stdio launcher, tool discovery, guide access, invalid requests, cancellation and private socket routing. |
| [`wayland/model.py`](wayland/model.py) | Serves predictable Ollama replies and captures reviewed requests on the test network’s loopback interface. |
| [`wayland/client.sh`](wayland/client.sh) | Stands in for Claude Code to check the reviewed input and cancellation path offline. |
| [`ollama.rs`](ollama.rs) | Asks an installed model for the Agent Center shortcut using the bundled guide. Cargo skips this check by default. |

The graphical suite uses fixtures. The optional live check needs a running Ollama service and requests immediate unload after the reply. Choose an idle, installed model, replace `MODEL_NAME` below and run the check separately.

```bash
ASTER_TEST_MODEL='MODEL_NAME' ./dev cargo test --locked --test ollama local_chat -- --ignored
```

## Wayland harness and protocol

| File | Purpose |
| --- | --- |
| [`wayland/session.sh`](wayland/session.sh) | Starts the virtual display, prepares the test session and dispatches each graphical case in a fresh process. |
| [`wayland/other.py`](wayland/other.py) | Opens an independent GTK client for focus, shortcut, stacking and resize checks. |
| [`wayland/pulse.c`](wayland/pulse.c) | Sends scripted keyboard and pointer input to the private KWin seat. |
| [`wayland/vendor/README.md`](wayland/vendor/README.md) | Records the KDE protocol’s origin and explains how the harness generates temporary bindings. |
| [`wayland/vendor/kde/fake-input.xml`](wayland/vendor/kde/fake-input.xml) | Supplies the unmodified Wayland request definitions used by the input fixture. |
| [`wayland/vendor/kde/LGPL-2.1-or-later.txt`](wayland/vendor/kde/LGPL-2.1-or-later.txt) | Retains the upstream license for the test protocol. |
