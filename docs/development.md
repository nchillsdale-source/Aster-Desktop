# Building and extending Aster

## Run and rebuild

Build from the directory containing `Cargo.toml`. The source tree includes the lockfile. Build scripts keep the shell executable in `dist/` and optional compositor dependencies in `build/`. Neither directory is part of the repository.

For a single Wayland window, run the following commands from a Plasma session. Rebuild after changing Rust code, CSS, a bundled wallpaper or the embedded [Aster guide](aster-guide.md).

```bash
scripts/build
./run
```

For app management inside Plasma, follow [Local compositor packages](#local-compositor-packages). For a standalone login, use the [Fedora RPM instructions](packaging.md). The [usage guide](usage.md) explains the profiles and shortcuts.

Try `./run --project .` to open this checkout, then `./run --agents` to use Agent Center in the running preview. To start in a separate compositor, put `--nested` first. The build scripts replace each executable only after checking its identity. Restart a running preview to pick up an update.

### Requirements

The release target is **Fedora 45 x86-64**, with GTK 3.24, VTE 0.72 or newer (GTK 3, ABI 2.91), Wayland, GLib, Cairo, Pango 1.50 or newer and a current Rust toolchain. The [quick start](../README.md#try-it-on-plasma) lists the Fedora packages. Run `scripts/doctor --dev` for a read-only prerequisite check. Cargo downloads the locked dependencies on first use. With them cached, set `CARGO_NET_OFFLINE=true` to refuse network fetches.

- `./dev` prefers system development files. On Fedora it can also derive local pkg-config metadata for the installed GTK libraries. The generated files under `build/` stay local.
- Animated playback loads librsvg on demand and tries GTK’s OpenGL context through libepoxy. Cairo covers software fallback. See [wallpaper playback](wallpapers.md) for GPU and timing controls.
- Assistant and Agent Center use curl and optionally Ollama. The file checks use Linux `openat2` and `/proc/self/fd`. [Project actions](agents.md#project-actions) and [client integrations](client-integrations.md) have separate dependencies. [Local MCP](mcp-clients.md) needs no running model.

### Local compositor packages

The shell, Aster compositor and GTK Layer Shell are separate components. `./run --nested` starts `dist/aster-comp` or a system installation of `aster-comp`. Build the [pinned compositor source](compositor.md) with an ordinary account. It uses a private, networkless compilation environment after downloading verified Fedora inputs. Use the system GTK Layer Shell library or run the local helper.

```bash
scripts/build-compositor
scripts/fetch-layer-shell
scripts/doctor --nested
./run --nested
```

The library helper needs DNF5 with download support, RPM, CPIO and binutils. It writes to `build/cosmic/usr/lib64/` for compatibility with older checkouts. `scripts/fetch-cosmic` is a compatibility wrapper for the two setup steps. `./run --cosmic` remains an alias for `./run --nested`. Neither command starts the stock COSMIC desktop. The [compositor build guide](compositor.md#offline-and-repeat-builds) explains rebuilding offline from exact source inputs.

## Where changes belong

| Area | Relevant code |
| --- | --- |
| Application startup, mode selection and clean shutdown | [Entry point](../src/main.rs), [startup modes](../src/session.rs), [nested](../scripts/nested-session) and [login](../scripts/start-aster) supervisors |
| Shell, shortcuts, frames, navigation and preferences | [Shell](../src/shell.rs), [settings catalog](../src/shell/settings/catalog.rs), [shared controls](../src/ui.rs) and [settings map](settings.md) |
| Compositor, output and window placement | [Aster fork](compositor.md), [placement protocol](../compositor/src/protocol.rs), [displays](displays.md), [window controls](windows.md) |
| Taskbar, tray and launchers | [Panel](../src/panel.rs), [tasks](../src/tasks.rs), [tray](../src/tray.rs), [launcher](../src/launcher.rs) |
| Lumen, terminal, calendar, wallpaper and widgets | [Lumen](../src/lumen.rs), [terminal](../src/terminal.rs), [calendar](../src/calendar.rs), [SVG player](../src/svg/player.rs), [widget authoring](widgets.md) |
| Project and AI state | [Workspace registry](../src/workspaces.rs), [Agent Center](../src/agents.rs), [Assistant](../src/assistant.rs), [client integrations](client-integrations.md) |
| Agent guidance, consent and local tools | [Offline guide](aster-guide.md), [guidance](../src/guidance.rs), [context policy](agent-context.md), [MCP](mcp-clients.md) |
| Package verification and recovery | [RPM specification](../packaging/aster-desktop.spec), [verification](../scripts/update-session), [backups](backups.md) |

For individual files, see the [source guide](../src/README.md). Each new user-facing feature should have a discoverable home in Settings and an entry in the offline guide. Review the interaction at narrow widths, keyboard-only focus and screen-reader names. Check contrast, 125% text, high contrast, reduced motion and whether the change applies to one workspace, one profile or the whole session.

The ordinary Plasma preview shares one GTK window between desktop tools. [Aster’s compositor](../compositor/README.md) gives each persistent tool a native Wayland toplevel. Menus, hover hints and the drawer stay on layer surfaces. The nested shell uses a wallpaper layer, a separate panel and a transparent overlay. Ordinary applications sit between the wallpaper and panel. Input regions let users reach apps around the Dock and drawer. Hover labels are drawn last on the overlay and pass pointer input through. Close or unmap a control to cancel any pending label.

The nested session supervises the compositor and shell separately. The compositor reads a temporary shortcut configuration. Aster's profile survives restart. The private session bus dispatches launcher, terminal, workspace switching, Agent Center and Local MCP actions from other nested apps. Aster registers no host bindings. The outer desktop decides which keys reach the nested window. [COSMIC shortcut configuration](https://github.com/pop-os/cosmic-comp/blob/epoch-1.12.0/src/config/mod.rs#L238-L246) · [Wayland shortcut inhibition](https://raw.githubusercontent.com/wayland-mirror/wayland-protocols/main/unstable/keyboard-shortcuts-inhibit/keyboard-shortcuts-inhibit-unstable-v1.xml)

### Before adding a feature

1. **Give it a home.** Add a searchable destination or link in a relevant [Settings group](../src/shell/settings/catalog.rs). Reuse the same action and preference model for shortcuts, menus and the page. Open both editors to verify that changes appear immediately, while keeping uncommitted choices and keyboard focus intact.
2. **Teach users and agents.** Update the [Aster User Guide](aster-guide.md), task-specific documentation, English and Spanish labels, and the instructions for any relevant AI action. Keep menu names and section headings in title case in English. The offline guide must work with AI disabled. Keep MCP access local, explicit and limited to reviewed capabilities.
3. **Review the design and accessibility.** Check grouping, button states and consequences at narrow widths, with large text and high contrast. Use only the keyboard to reach, change, cancel and reopen the feature. Verify accessible names, visible focus, color-independent feedback, reduced motion and a sensible focus destination on close.
4. **Measure work and lifetime.** Build the page on demand, bound any background work, and retire signals, timers and stale results on hide, close or workspace change. Avoid saving on every frame. Exercise delayed results and covered windows, particularly before any edit, process launch or model request.
5. **Verify both modes.** Add focused regressions and run the [private Wayland tests](#verification) in a single window and under Aster’s compositor. Use a synthetic profile for screenshots and check that the guide, settings search and labels agree with the implementation.

### Workspace and AI state

- `workspaces.json` tracks project IDs, paths, permissions and selection. ID 0 uses the [profile root](usage.md#files-and-limitations) for Home. Use `config::load_for` and `save_for` for project data under `projects/<id>/`. Panel and terminal appearance remain shared. Switching flushes desktop and launcher edits, saves the next registry, then mounts the selected state. It leaves the process working directory unchanged.
- Inside the current session, [project windows](../src/tasks/projects.rs) use a private [Wayland extension](../compositor/src/aster-project-windows-v1.xml). The Settings pages keep Home’s existing layouts and save project overrides in `projects/<id>/window-layouts.json` and `projects/<id>/snap-zones.json`. Launch approval is separate from live assignments.
- [Startup Insights](startup.md#startup-insights) uses the same once-per-session check as Startup Manager. Inspect processes and test automatic sign-in sampling only on a disposable login with fixture launchers.
- Both file search surfaces use the [same filter rules](../src/file_search/filters.rs). Lumen keeps the [saved search library](../src/lumen/search/store.rs) under its own lock so that it works while the shell holds the profile lock.
- Agent Center keeps one queue across projects and keys jobs by project and task ID. Workers scan metadata or preview a selected file on request. Review freezes the task and attachments. A permission change discards pending review and context. The shared Ollama client sends the guide with each chat or reviewed task. History is opt-in per workspace. [Limits and retention](usage.md#local-ai)
- `./run --local-mcp` opens settings. The client launches `./aster-mcp` or `./aster-mcp --nested`, which enters the same executable's stdio path before GTK initialization. The guide resource works offline. Desktop access requires opt-in for this session. Both ends verify the peer UID on `$XDG_RUNTIME_DIR/aster-desktop/desktop.sock` or `nested.sock` in the host runtime. A workspace switch cancels a pending approval.

### Rendering and widgets

The wallpaper player samples animation time from the GTK frame clock. The accelerator uses cached layers for independent transforms and fades. A bounded queue of render-ahead images covers more complex shapes. Each player has at most one asynchronous vector job. Closing the view drops the last player reference and stale jobs cannot update a replacement. [GTK frame timing](https://docs.gtk.org/gdk3/method.FrameClock.get_frame_time.html)

Nested Aster keeps transient controls on a transparent layer above applications. GTK can leave an old CSS shadow outside a resized widget's allocation. `Layers::track_shadow` maps the paint clip into layer coordinates and subtracts the widget body. A move, resize or unmap invalidates only the previous shadow region in addition to GTK's normal updates. The wallpaper can keep its own animation clock.

For simple custom widgets, start with [examples/templates.json](../examples/templates.json). New native widgets can add a model kind, a view and an editor entry. Keep untrusted template text declarative. Clipboard content, notes, PTYs and model replies are never executable configuration.

## Verification

```bash
./dev cargo fmt --all -- --check
./dev cargo clippy --locked --all-targets -- -D warnings
./dev cargo test --locked --all-targets
scripts/build-locker --offline
tests/lock-screen.sh
scripts/test-wayland
scripts/test-wayland --nested
scripts/test-wayland release
scripts/test-wayland --nested release
python3 tests/wayland/mcp.py
```

The [lock helper](lock-screen.md) builds from the pinned source in `locker/`. See [packaging](packaging.md) for dependencies. Its display tests use synthetic prompts. Run login and unlock checks in a disposable guest.

On Fedora with enforcing SELinux, a runner that already has `NoNewPrivs` may be unable to start a private D-Bus daemon. The graphical and distribution harnesses check before launching and return 77 in that case. Use a disposable VM with its own test user and bus. Leave the host session, authentication and SELinux settings alone.

The normal Cargo run skips tests that need a private compositor or installed model. The Wayland harness runs each graphical test in a fresh process on a private KWin display, optionally with aster-comp inside it. Bubblewrap isolates the display, clipboard, home, D-Bus, input and network. Rendering uses Mesa software. The AI workflow uses `/usr/bin/curl` against a Python fixture on the sandbox's own loopback interface. No host Ollama service or model is needed. See [test dependencies](tray.md#wayland-test-harness).

For a focused check use `scripts/test-wayland project_workspaces` or `scripts/test-wayland --nested project_workspaces`. Replace the filter as needed.

| Filter | Coverage |
| --- | --- |
| `tasks::tests::launches`, `task_overflow`, `task_strip` | Process and service lifetimes, handoffs, pins, grouping, popup dismissal and scrolling |
| `shortcut_drag`, `taskbar_and_dock` | Pointer and keyboard feedback, saved positions, tray actions and preview settings |
| `--nested overlay_input_after_rebind` | Recreate the menu layer on the same display, click through to a maximized app, dismiss Start and click the app again |
| `private_thumbnails`, `thumbnail_lifecycle`, `lumen_thumbnail_preferences` | Isolated media decoding, preview cancellation and the shared Settings switch |
| `lumen::tests::workbench` | Dual panes, color tags, server confirmation, disconnected drives, File Tools settings and larger Spanish labels |
| `lumen_file_shelf`, `lumen_shelf_dismissal`, `lumen_batch_preview` | Shelf lifetime, clipboard isolation, transfer validation and batch previews |
| `lumen_file_inspection`, `archive_window` | File verification, disk usage, duplicate comparison and isolated ZIP extraction |
| `empty_recycle_bin`, `private_wayland_roundtrip`, `file_roundtrip` | Home bin review, conflict checks and restores in disposable folders |
| `tool_no_op_activation`, `desktop_menu_stack`, `window_overview_clients` | Keyboard input after no-op activation, layers and independent native windows |
| `welcome::`, `synchronized_wallpaper_editors` | First launch, compact and accessible layouts, updates and focus across open editors |
| `lumen_keyboard_cursor`, `thumbnail_cache_reuse` | File targets after layout changes and reuse of a full preview cache |
| `developer_tools::workflow`, `project_search::workflow`, `model_monitor::workflow`, `session_handoff` | Reviewed troubleshooting, permitted excerpts, paused polling and per-project notes |
| `project_workspaces` | Folder picker, permissions, clearing saved history, live terminals, switching and archiving |
| `project_window_overview`, `project_windows_compact`, `project_app_windows` | Moving a window between projects, sharing, reviewing a launch list and keyboard focus in compact Settings |
| `project_window_visibility`, `project_window_families`, `project_layouts_and_zones` | Project visibility, window families, focus, saved layouts and Snap Zones |
| `startup_insights` | Process origin labels, comparison coverage, opt-in and deletion |
| `palette_advanced`, `lumen_advanced` | Advanced filtering, saved searches, unavailable locations and large Spanish text |
| `workspace_round_trip`, `launcher_on_wayland`, `live_tabs` | Project widgets and wallpaper, launcher state and terminal sessions |
| `agent_center::workflow` | Offline inventory, reviewed file snapshots, queued tasks, cancellation, guide, suggested buttons and saved history |
| `mouse_preferences`, `startup_and_window_preferences` | Keyboard access, high contrast, profile changes, failure recovery and window placement preferences |
| `shell::tests::reopen` with `--nested` | Window sizes and positions, multiple instances, explicit rules, maximized and snapped windows, and a missing output |
| `local_mcp::approvals` | Real stdio process, private socket, consent, disconnect, workspace switching and draft-only tasks |
| `assistant_resize`, `calendar_follows_clock`, `panel_hints_above_calendar` | Sidebar size and panel popup placement |
| `svg_wallpaper`, `wallpaper_pacing`, `vector_interpolation` | SVG rendering, timing, smoothing and finite animation |

### Transfer Manager, Canvas and the window switcher

See [Alpha 8 workflows](../tests/README.md#alpha-8-workflows) for keyboard, file safety, browser and compositor checks. Use a matching Aster shell and compositor when testing the panel over Alt+Tab. A nested session should stay on Classic. Only the isolated test binary supplies a software fixture for checking the 3D layout. The desktop verifies a real graphics device independently.

### File and folder browsers

The [shared picker](../src/ui/picker.rs) embeds GTK's file list in the current popup. A separate Wayland window can fall behind the controls layer in nested Aster. Its [scoped styles](../assets/picker.css) also keep the file list readable with a light host theme.

The workspace test checks that the picker and the form share a window, cancellation preserves edits, and a discarded chooser cannot change a newer form. The packaged checks click a folder through the compositor, then copy the selected path from the restored form on the isolated clipboard. The nested check leaves a separate application open underneath.

### Keyboard and accessibility

Start with the two regression tests on a private display. Repeat with `--nested` before the test name to check the Aster compositor.

```bash
scripts/test-wayland preferences_keyboard
scripts/test-wayland browser_navigation
```

For a separate check of the optimized executable, run `./run --settings` and `./lumen` in a disposable desktop session with example files. Inspect the applications through [AT-SPI](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/) or use a screen reader there. The ordinary test harness disables the accessibility bridge to keep its private display separate from your desktop.

1. In Settings, search for **Accessibility**. Move to a result with **Down** and back to the search box with **Up**. Press **Enter**. Confirm the active text size, then toggle high contrast with **Space**. Its checked state should change while focus stays on the control.
2. Try **Alt+Home**, **Alt+Left** and **Alt+Right**. After changing pages, press **Tab** and **Shift+Tab** through the whole window. Check that focus remains visible in Settings. Try **Alt+Home** again from a focused result on the home page.
3. In Lumen, use **Ctrl+L** and **Ctrl+Shift+N**. Check the names of the address, dialog and name field. Press **Escape** to cancel. Try **Ctrl+F** with a matching query and a second query that finds nothing. In both views, **Escape** should return arrow-key navigation to the files.
4. Enter an empty folder, return with **Alt+Up**, then open and switch tabs. Check the active folder title and each tab’s close button. Move to the address field while a large folder loads. The result must leave the caret there.

Record spoken output and navigation problems separately. A correctly named object in the accessibility tree does not establish the quality of speech or braille feedback.

### Resize and shadow checks

These optional checks need Spectacle and Python Pillow (`sudo dnf install spectacle python3-pillow` on Fedora). They capture the final pixels of the isolated display. Redrawing widgets into a new image would miss trails left behind in an older Wayland buffer.

```bash
scripts/test-wayland repaint
scripts/test-wayland repaint-motion
scripts/test-wayland --nested repaint
scripts/test-wayland --nested repaint-motion
```

Both checks drag the Assistant's left and bottom edges with the Dock visible. The paused check compares the newly exposed wallpaper with a clean frame during and after the drag. In nested Aster it also drags a separate Wayland client's bottom-right grip. The motion check enables smoothing at 12 fps, confirms that the sky changes and compares the stationary mountain ridges. Screenshots go to `results/wayland/`.

### Window effects and renderer checks

With a render device available, compare the Settings readout with the driver in the compositor’s log. The Konsole check samples the window edge and opacity during a real drag. Overview and project switching also exercise buffer uploads by hidden apps. A lost draw surface fails the test even if the GTK assertions pass. See [how the compositor renders effects](compositor.md#how-window-effects-are-rendered).

```bash
scripts/test-wayland --gpu --nested desktop_effect_preferences
scripts/test-wayland --gpu --nested windows
scripts/test-wayland --nested window_overview_clients
scripts/test-wayland --nested project_app_windows
```

### Wallpaper frame pacing

Use compositor frame callbacks to measure displayed changes. Separate the refresh cadence, scene update rate and rendering throughput. An offscreen throughput number cannot predict the monitor’s refresh rate. For a reproducible comparison record display size, driver, renderer, scene, requested speed and whether the desktop was covered.

```bash
scripts/test-wayland --probe-gl wallpaper_pacing
scripts/test-wayland --gpu wallpaper_pacing
scripts/test-wayland --gpu --gles wallpaper_pacing
scripts/test-wayland --gpu wallpaper-throughput
scripts/test-wayland --gpu --nested performance
ASTER_TEST_SIZE=3440x1440 ASTER_TEST_WALLPAPER=northlight scripts/test-wayland --gpu --nested performance-motion
```

The GPU options deliberately expose render devices to the isolated process. Run only on a trusted checkout and supported driver. The default software tests require no GPU. See [verification notes](verification.md) for the tested software, measurements and limits.

### Packaged app and optional checks

The release tests rebuild the app, launch it from a path containing spaces and use a virtual seat. The Plasma preview checks `--project` reuse, keyboard cycling, terminal working directory and resume, and an offline Agent Center draft. The nested test exercises shortcuts from an independent client. Screenshots and memory samples go to `results/wayland/`. Spectacle is optional for compositor captures.

For the standalone MCP check, run `scripts/build` then `python3 tests/wayland/mcp.py`. It exercises the packaged stdio launcher, protocol discovery, guide access, invalid input and a temporary status socket. It needs no desktop, client configuration or model.

#### Record a walkthrough

The optional recorder sends frames from the disposable GTK window to FFmpeg with libopenh264. It uses fixed model replies and captures no host windows or audio.

```bash
scripts/test-wayland project-tour
scripts/test-wayland tour
```

- **Project tour** writes `results/wayland/kwin-project-tour.mp4` at 30 fps. The [project walkthrough](../src/shell/tests/project_tour.rs) opens a sample folder, reviews one file and approves a real request from a local test MCP client. Cairo draws the chapter titles and pointer. Add `--nested` before `project-tour` to capture the nested session.
- **Terminal tour** needs a working system Rust compiler in the private environment. The terminal compiles a [separate Rust fixture](../src/shell/tests/iterator.rs) and checks that its tests pass. The assistant never supplies shell input.

Review the videos and screenshots in `results/wayland/` before copying any into `docs/media/`. The [gallery](preview.md) always uses the reviewed copies.

The optional model check is separate. Set `ASTER_TEST_MODEL` to an installed local model and run `./dev cargo test --locked --test ollama local_chat -- --ignored`. It sends the bundled guide and a question about the Agent Center shortcut to loopback Ollama. It requests immediate model unload, so use an idle model. [Ollama chat](https://docs.ollama.com/api/chat) · [Model listing](https://docs.ollama.com/api/tags)

