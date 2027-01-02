# Integration tests

[Project overview](../README.md) · [Source guide](../src/README.md) · [Verification commands](../docs/development.md#verification) · [Results and limitations](../docs/verification.md)

Aster Desktop keeps most Rust assertions beside the code they exercise. This directory holds the release checks, private Wayland fixtures and one optional live model test. Run commands from the repository root as an ordinary user.

| What to check | Command |
| --- | --- |
| Rust tests that run without a display | `./dev cargo test --locked --all-targets` |
| Graphical tests in a private Wayland window | `scripts/test-wayland` |
| Graphical tests with the Aster compositor | `scripts/test-wayland --nested` |
| Settings order, responsive layout and keyboard focus | `scripts/test-wayland central_preferences`, `scripts/test-wayland preferences_keyboard` and `scripts/test-wayland scaled_preferences` |
| Local and mounted-drive file search | `./dev cargo test --locked --bin aster-desktop file_search::`, `scripts/test-wayland --nested palette_file_search` and `scripts/test-wayland palette_files_scaled` |
| [Advanced File Search](../docs/launcher.md#advanced-file-search) and [saved searches](../docs/lumen.md#advanced-and-saved-searches) | Run `scripts/test-wayland --nested palette_advanced_search` and `scripts/test-wayland --nested lumen_advanced_search`. Use `scripts/test-wayland palette_advanced_scaled` and `scripts/test-wayland lumen_advanced_scaled` for compact layouts. |
| [Project windows](../docs/workspaces.md#assign-open-windows-in-aster) and reopening | Use `scripts/test-wayland --nested` with each filter in turn, `project_window_overview`, `project_windows_compact`, `project_app_windows`, `project_window_visibility` and `project_window_families`. |
| Project layouts, Snap Zones and keyboard controls | `scripts/test-wayland --nested project_layouts_and_zones` and `scripts/test-wayland --nested window_tools_compact_spanish` |
| [Startup Insights](../docs/startup.md#startup-insights) | `scripts/test-wayland startup_insights`, `scripts/test-wayland --nested startup_insights` and the [sign-in tests](../docs/startup.md#verification) |
| Independent Aster startup apps and session helpers | `scripts/test-wayland startup_manager`, `tests/distribution.sh` and the [disposable login checks](../docs/startup.md#verification) |
| Wave magnification and panel transitions | `scripts/test-wayland --nested dock_wave`, `scripts/test-wayland dock_wave_compact`, `scripts/test-wayland --nested panel_hide_animations` and `scripts/test-wayland panel_motion_settings` |
| Widget grid spacing, dragging and keyboard movement | `scripts/test-wayland widget_grid` covers default text and 125% Spanish with high contrast. |
| Theme Studio, drafts, compact layouts and file handling | `scripts/test-wayland theme_studio` and `scripts/test-wayland --nested theme_studio` |
| Native dialog and window opacity, rounded corners and blur bounds | `scripts/test-wayland --nested native_glass_titlebars` |
| Lumen glass across layouts, live updates and High Contrast | `scripts/test-wayland --nested lumen_glass_effects` |
| Folder size controls in Settings and the F10 menu | `scripts/test-wayland --nested lumen_folder_size_controls` and `scripts/test-wayland --nested lumen_thumbnail_preferences` |
| Display layout, picture controls and timed recovery | `scripts/test-wayland --nested display_controls_` and the [display checks](../docs/displays.md#implementation-and-tests) |
| Wallpaper profiles, per-display SVGs and recovery | `scripts/test-wayland widgets::wallpaper::tests` and `scripts/test-wayland gallery_scenes` |
| Workspace transitions and Alt+Tab | `scripts/test-wayland --nested workspace_transitions`, `scripts/test-wayland --nested workspace_shortcut_bursts` and `scripts/test-wayland --nested window_overview_motion` |
| Client focus with automatic Session Handoff | `scripts/test-wayland --nested window_overview_clients` |
| Window position and size on reopen, multiple windows, rules and a missing monitor | `scripts/test-wayland --nested shell::tests::reopen` |
| Mouse controls, keyboard access, compact layout and save failures | `scripts/test-wayland mouse_preferences` and `scripts/test-wayland --nested mouse_preferences` |
| Window renderer readout and EGL surface stability | `scripts/test-wayland --gpu --nested desktop_effect_preferences` |
| Konsole wobble and opacity with an accelerated renderer | `scripts/test-wayland --gpu --nested windows` |
| Keyboard ownership after switching to the same tool or launching a service | `scripts/test-wayland --nested tool_no_op_activation` |
| Lumen download selection | Run `scripts/test-wayland lumen_show_in_folder` and repeat with `--nested`. In a disposable Aster login, use Brave’s **Show in folder** with Lumen closed and open. Confirm the correct item is visible, selected and focused. Verify that changing the File Manager default releases the service. |
| Lumen keyboard targets and bounded cache | Run `scripts/test-wayland lumen_keyboard_cursor` and `scripts/test-wayland thumbnail_cache_reuse`, then repeat with `--nested`. |
| Lumen File Tools, split view, settings, tags and network handling | `scripts/test-wayland lumen::tests::workbench` on a disposable bus and Wayland seat |
| Archive browsing, inspection, batch rename and shelf | Use `scripts/test-wayland` with each of `archive_window`, `lumen_file_inspection`, `lumen_batch_preview`, `lumen_file_shelf` and `lumen_shelf_dismissal`. |
| Lock screen wallpaper, layout and fallback | `tests/lock-screen.sh`, `scripts/test-wayland wallpaper_and_unlock_preferences` and the [disposable login checks](../docs/lock-screen.md#verify-in-a-disposable-login) |
| Calculator, checklist, focus timer and unit converter | Run `scripts/test-wayland calculator_widget` and `scripts/test-wayland widget_utilities`. Both filters include Spanish at larger text sizes. |
| Start folders, initials and the panel font picker | Run `scripts/test-wayland launcher_on_wayland` and `scripts/test-wayland panel_appearance_and_tray`. |
| Packaged shell and launchers | `scripts/test-wayland release` or `scripts/test-wayland --nested release` |
| Packaged MCP adapter without a display | `scripts/build && python3 tests/wayland/mcp.py` |

## Alpha 8 workflows

Build the paired shell and compositor first. For each filter below, run `scripts/test-wayland --nested FILTER` on a disposable seat. The test harness supplies its own home, private bus and sample windows.

| Area | Filters |
| --- | --- |
| [Transfer Manager](../docs/transfers.md) | `managed_transfers`, `transfer_controls`, `transfer_panel` |
| [Browser tab](../docs/downloads.md) | `browser_download_controls` |
| [Aster Canvas](../docs/canvas.md) | `canvas_project_navigation`, `canvas_live_window_moves`, `canvas_settings_and_privacy`, `canvas_scaled_spanish` |
| [Alt+Tab](../docs/carousel.md) | `carousel_settings`, `carousel_focus_and_rendering`, `carousel_cold_two_and_many`, `carousel_output_shapes`, `carousel_panel_and_dock`, `carousel_desktop_input` |

Run `carousel_live_content` only on the isolated Aster capture seat used for `live_task_previews`. It creates two windows with identical titles, changes their contents and checks the selected card’s pixels in the GL framebuffer. It also exercises reverse cycling, resizing, minimization, panel hover, the preview preference, capture revocation and cleanup. Keep this test off your personal desktop.

Run `node --test tests/downloads.js` for the browser extension logic. It uses Node’s built-in test runner. The regular Rust suite covers the native host, peer checks, recovery records, conflict handling and device selection.

For an end-to-end browser check, use a separate test login and a fresh profile. Connect one browser using the [setup guide](../docs/downloads.md). Download a known file slowly from a local server. Check taskbar progress, pause and resume, verify the completed bytes, then try **Show in Folder**. Confirm that dismissing a result preserves the file. Cancel a second download. Verify that a private download never appears and revoking access disconnects the profile. Repeat for each browser you want to ship.

On an accelerated Aster login, try forward and reverse cycling with several applications, a fullscreen window, duplicate apps, auto-hide and a second display. Check Start and the Dock while the visualization is visible. Verify that **Esc** closes it, the next **Esc** reaches the app and typing reaches the new window. Repeat on software rendering, in Safe Mode, with Reduce Motion and with the Classic preference. Each should use the compact switcher. The test-only 3D scene exercises layout and input without changing the production device check.

## Alpha 7 workflows

Use an isolated Wayland seat. Each command runs a matching set of tests. These checks supply a disposable home and simulated devices. They leave physical monitors and audio hardware unchanged.

| Area | Command |
| --- | --- |
| Central Settings, keyboard routes and search | `scripts/test-wayland --nested alpha_seven_routes` |
| Checkpoints, selective restore, window positions, storage failures and Spanish | `scripts/test-wayland --nested time_machine` |
| Privacy, live tool covers, window titles, focus, alerts and previews | `scripts/test-wayland --nested presenting::` |
| Playback, reconnects, profile changes, paused restore and compact layouts | `scripts/test-wayland --nested audio_profiles_` |
| Named monitor setups, changes, trial cancellation and large text | `scripts/test-wayland --nested display_controls_profiles` |

For ordinary Rust checks, run `./dev cargo test --locked --all-targets` once normally and once with `-- --test-threads=1`. The graphical tests are separate. Check the [feature limits](../docs/verification.md#alpha-7-development-checks) before testing physical hardware.

In an isolated Aster login, save a monitor profile, change the scale, review the difference and try it. **Revert** should have focus. Test Escape and let the timer expire on a second attempt. Verify **Keep Changes** separately. Check that Presentation Mode covers Settings on entry, cancels an unconfirmed trial, survives a shell restart in that login and ends on sign-out. Check audio restore with a virtual output and silent playback.

## Alpha 6 workflows

Run the graphical checks in a disposable seat with the optional dependencies listed in the [Studio guides](../docs/README.md#aster-studio-and-troubleshooting). Use a single filter per invocation. The examples below use synthetic data and a private test home.

| What to check | Command |
| --- | --- |
| Highlight, redaction, offline OCR, private selection and attachments | `scripts/test-wayland lumen_studio_` |
| Recording controls, replay recovery and lock handling | `scripts/test-wayland --nested portals::capture::tests::studio_` |
| Trim limits, sparse video and audio boundaries | `./dev cargo test --locked --bin aster-desktop clip_editor::media::` |
| File selection, export, cancellation and compact layout | `scripts/test-wayland studio_clip_` |
| Local report preparation, privacy and screenshot review | `scripts/test-wayland support::tests::` |
| Settings, report shortcut, Assistant and unsent Codex drafts | `scripts/test-wayland --nested shell::tests::reports::` |

The Assistant workflow uses a loopback responder in the isolated test session. The tests never need an account, a real issue submission or a running model. The software fixtures do not replace checks with physical microphones, speakers or specific graphics drivers.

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

The [private bus check](check-private-bus.sh) exits with status 77 on a Fedora runner with enforcing SELinux and `NoNewPrivs` set. Run the graphical suite inside a disposable VM in this case. Keep SELinux enabled and use a fresh session bus for the tests.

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
- `lumen_folder_size_controls` checks the F10 checkbox with keyboard focus, live Settings sync, write failure, file sizes and persistence. `lumen_thumbnail_preferences` covers direct search in English and Spanish, larger text and High Contrast.
- `lumen_folder_sizes` and `lumen_folder_size_pages` check recursive counts, asynchronous updates, numeric sorting and pagination.

- `lumen_folder_size_relaunch` counts folder opens across windows and processes. It checks reuse, forced refresh, interruption during a second scan, enabling totals while open and selective invalidation after a nested edit.
- `lumen_view_folder_memory` checks per-folder choices, independent panes, resets and persistence. Use `lumen_slow_drive_startup` to check that browsing remains available during drive detection. Set `ASTER_TEST_LONG_DRIVE=1` to stretch the simulated delay to 31 seconds.
- Use the offline Aster guest for `live_task_previews`, `capture_picture_in_picture`, `capture_native_sources` and `capture_native_rotation`. Verify lock revokes active output, window and cursor sessions, rejects new requests and allows fresh connections after unlocking.
- Run `scripts/test-wayland --gpu --nested shell::tests::reopen` for the 3440 × 1440 virtual display or drop `--gpu` for 1600 × 1000. This exercises real tab, group, pin, fullscreen, undo, custom snap and window close lifetimes. A narrow side snap must return at the exact same size after minimize, maximize or reopen.
- The startup case checks the KDE bridge condition with the packaged fallback and with `xdpyinfo` when present. It verifies visible and transparent windows of the same X11 class, including a previously visible window that remaps as a transparent bridge proxy.

## Appearance and switching

Use a disposable Aster session to check the compositor and shell together. The single-window preview cannot verify the native blur region or a second physical output.

1. Open Settings, maximize and restore, then Tab through Apps & Tools into Connections. Check the order in English and Spanish at 100% and 125% text size. The visible captions should match the accessible button names.
2. Open Lumen and Settings together. Apply a glass preset, change the button side, then switch windows. Check shadows, borders and blurred edges at fractional scale. High Contrast should keep the controls readable. A rejected theme file must leave the active design intact.
3. Assign different scenes to two displays. Switch workspaces during an animation, then unplug and reconnect a display. Check that each display returns to its own scene. Try an invalid replacement for a saved SVG during a reconnect and verify that the previous image returns.
4. Try Alt+Tab, Alt+Shift+Tab and the workspace shortcuts with each switching style. Check immediate focus, rapid reversals, Reduce Motion and Gaming Mode. A paused effect should resume with the same saved choices. Set Slide to 500 ms, choose different scenes in two workspaces and alternate Ctrl+Alt+Right and Ctrl+Alt+Left rapidly. Look for repeated strips on either display. After an even number of steps, both displays should return to the original artwork. Try Alt+Tab immediately after a switch with automatic Session Handoff enabled and check that the chosen client keeps focus.

### Repeated overlay and display changes

In a disposable Wayland session, run `scripts/test-wayland --nested performance`. The final line of memory samples covers eight rounds of opening and dismissing Settings and Canvas. Look for a sustained increase per pair after the first few rounds. Compare at the same output size and render mode. A software copy of one 3440 × 1440 four-byte image takes about 19 MiB. Allocator and driver caching can affect individual samples.

For a full login check, use an isolated test machine with a way to restore its last display independently. Record the compositor process ID, its `Pss` and `Private_Dirty` from `/proc/PID/smaps_rollup` and the number of open DMA buffers. Disconnect and reconnect the last display repeatedly. Check that the same desktop accepts input again and the buffer count settles after each reconnect. Repeat with a locked session and confirm it stays locked until you authenticate. Also disconnect just one of two displays and check that the other stays usable.

### Disconnect a display with project windows

Use two outputs in a disposable Aster login. Keep an app open on each display. An empty destination takes a different compositor path.

1. Keep one window shared on the first display. Assign a window on the second display to a project in Overview. Open a modal dialog in that window.
2. Switch away from the project. Check that only the shared window remains visible. Disconnect the second display, switch back and press Enter to accept the dialog. The assigned window should remain accessible on the first display, in Overview and on the taskbar.
3. Reconnect the second display and move the assigned window back. Repeat with the dialog focused when the display disappears. Press Enter to close the dialog. Use the keyboard to open the dialog again and verify that the parent still has focus.
4. Minimize the assigned window yourself before disconnecting. Switch away and back. It should stay minimized until you activate its task. Repeat in fullscreen, both visible and hidden by a project switch. Check the new screen bounds and exit fullscreen.
5. Try a native Wayland window and, with Xwayland enabled, an X11 window. Check that the apps keep their process IDs and project assignments. Also try a disconnect with the first screen empty.

### Glass while dragging

1. Play **Jellylight** with glass and a visible blur. Turn on **Wobbly Windows**, set Strength to 100% and Damping to 1%, and drag Lumen over a bright part of the scene. Hold still, then release. Repeat with a quick flick. Watch the title bar and the empty part of the folder while the window settles. The scene should keep moving without alternating between sharp and blurred.
2. Repeat at 35%, 70%, 92% and 100% Drag Opacity. The title bar and body should use the same drag setting and return to their usual appearance once on release. At 100%, dragging should leave their opacity unchanged. Pause Jellylight and release the window partly offscreen. A bright line behind the glass should stay in place while the window flexes.
3. Try overlapping Settings and Lumen, snapping to an edge, dragging back out and switching windows during a rebound. Minimize and restore from the panel, then maximize and restore. Check each animation style, including Off. On two displays, drag repeatedly across the seam at equal and different scales.
4. Switch between a still workspace and Jellylight, then reverse mid-transition. Check for black frames, including on software rendering. Reduce Motion should keep drag opacity. Gaming Mode should pause the background and blur. Leaving either mode should restore the saved effects.
5. Try a Lumen confirmation dialog and the Print Screen chooser over both bright and dark areas. Check both upper corners and the line under the title while dragging and after release. The title should keep the same tint as the body, without square corner patches or a solid black band.

## Qt apps in a disposable Aster login

With Dolphin, the KDE Qt plugin and Breeze colors installed, launch Dolphin from Aster Search. Check its toolbar, labels and file area in a fresh profile and one with saved dark colors. A saved Breeze Light choice should still open light. Check that Aster leaves the original `kdeglobals` intact. Repeat with a lingering user manager and verify after exit that the temporary palette and Aster's Qt defaults are gone. Explicit Qt overrides should survive login and logout.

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
