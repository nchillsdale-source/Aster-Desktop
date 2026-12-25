# Building and extending Aster

## Run and rebuild

Build from the directory containing `Cargo.toml`. The source tree includes the lockfile. Build scripts keep the shell executable in `dist/` and optional compositor dependencies in `build/`. Neither directory is part of the repository.

For a single Wayland window, run the following commands from a Plasma session. Rebuild after changing Rust code, CSS, a bundled wallpaper or the embedded [Aster guide](aster-guide.md).

```bash
scripts/build
./run
```

For nested app management, first install COSMIC and GTK Layer Shell or fetch the Fedora packages locally with `scripts/fetch-cosmic`. Then start `./run --cosmic`. The [usage guide](usage.md) explains the two profiles, keyboard shortcuts and shutdown behavior.

Try `./run --project .` to use this checkout as a workspace, then `./run --agents` to open Agent Center in the running Plasma preview. Relative paths resolve in the caller's working directory. Put `--cosmic` first to start a new nested session. Use `./run --help` for entry points.

The build script compiles the locked dependency set and replaces the executable by rename. This leaves the current process alone. Save work and close the old process to see the new version. Use `scripts/launchers` after moving the directory to regenerate the absolute paths in both Dolphin shortcuts.

### Requirements

- The development system used Fedora 45, Rust 1.100.1, GTK 3.24, the GTK 3 VTE 2.91 ABI, Cairo, Pango and Wayland. The Rust GTK 3 bindings match the installed terminal and layer-shell libraries.
- A development system normally needs Cargo, a linker, pkg-config and GTK 3 development files. On this Fedora installation `./dev` can derive local pkg-config metadata and link aliases from the installed runtime libraries when the development files are absent. The aliases stay under `build/pkgconfig`. The compiled program needs no build tools.
- SVG playback loads `librsvg-2.so.2` on demand. The optional hardware compositor uses GTK's GL context and libepoxy. The CPU path uses Cairo. The built-in still wallpapers need neither an SVG renderer nor a GL context.
- Nested mode uses `cosmic-comp`, `libgtk-layer-shell.so.0`, `dbus-run-session`, `dbus-update-activation-environment` and `gapplication`. It prefers the locally extracted files in `build/cosmic/usr`. On Fedora, `scripts/fetch-cosmic` downloads and checks the signed compositor and layer shell packages with dnf5, rpmkeys, rpm2cpio and cpio. It extracts them inside this directory. Other runtime libraries must already be present. System-installed copies also work when available.
- Assistant and Agent Center use `/usr/bin/curl` and Ollama for optional inference. Offline project scans and file previews need Linux `openat2` and `/proc/self/fd`. [Local MCP](mcp-clients.md) works independently of Ollama. See [Tray and privacy](tray.md) for clipboard and trash dependencies.

### Local compositor packages

The [Fedora installation guide](../README.md#try-it-on-plasma) uses DNF to install the compositor with its dependencies. If you already have the runtime libraries and prefer to keep the two COSMIC mode packages in the project, use the following commands from the project root.

```bash
sudo dnf install dnf5-plugins rpm cpio glib2 dbus-daemon dbus-tools
scripts/fetch-cosmic
./run --cosmic
```

The helper verifies the Fedora signatures and extracts `cosmic-comp` and `gtk-layer-shell` into `build/cosmic/usr`. If a shared library is missing, install the provider for that library or use the full DNF command in the installation guide. The launcher prefers the local copies while they exist. You can skip this entire step for the default `./run` mode.

## Where changes belong

| Area | Relevant code |
| --- | --- |
| Launch, window lifetime, shortcuts | `run`, `scripts/nested-session`, `assets/shortcuts.ron`, `src/main.rs`, `src/shell.rs`, `src/shortcuts.rs` |
| Wayland layers, focus, placement and hints | `src/nested.rs`, `src/shell/layout.rs`, `src/shell/hints.rs` |
| Panel choices and hide policies | `src/panel.rs`, `src/panel/model.rs`, `src/panel/preferences.rs`, `src/panel/visibility.rs` |
| Window tracking, task groups and pins | `src/windows/`, `src/tasks/`, `src/launcher/pins.rs` |
| Widget models, recipes, measurements and arrangement | `src/widgets.rs`, `src/widgets/`, [widget authoring](widgets.md) |
| Static and moving wallpapers | `src/landscape.rs`, `src/widgets/wallpaper.rs`, `src/svg/`, [wallpaper guide](wallpapers.md) |
| Application catalog, Start and search | `src/launcher.rs`, `src/launcher/`, [launcher guide](launcher.md) |
| Terminal tabs, PTY, appearance and geometry | `src/terminal.rs`, `src/terminal/`, [terminal guide](terminal.md) |
| Clipboard and trash | `src/tray.rs`, `src/tray/`, [tray guide](tray.md) |
| Project registry, picker and switching | `src/workspaces.rs`, `src/workspaces/picker.rs`, `src/shell/projects.rs`, [workspace guide](workspaces.md) |
| Assistant, chat history, rendering and inference | `src/assistant.rs`, `src/assistant/workspace.rs`, `src/assistant/markdown.rs`, `src/assistant/resize.rs`, `src/assistant/ollama.rs` |
| Agent Center, queue and project files | `src/agents.rs`, `src/agents/model.rs`, `src/agents/view/`, `src/agents/sources.rs`, `src/agents/context.rs`, [context limits](agent-context.md) |
| Embedded instructions and suggested buttons | `docs/aster-guide.md`, `src/guidance.rs` |
| Local MCP, stdio and desktop approvals | `aster-mcp`, `src/mcp.rs`, `src/mcp/{protocol,transport,tools,view}.rs` |
| Profile I/O and process-local themes | `src/config.rs`, `assets/*.css` |

The ordinary Plasma preview keeps all controls in a single GTK window. The nested shell uses a wallpaper layer, a separate panel and a transparent overlay. Ordinary applications sit between the wallpaper and panel. Input regions let users reach apps around the Dock and drawer. Hover labels are drawn last on the overlay and pass pointer input through. Close or unmap a control to cancel any pending label.

The nested session supervises the compositor and shell separately. The compositor reads a temporary shortcut configuration. Aster's profile survives restart. The private session bus dispatches launcher, terminal, workspace switching, Agent Center and Local MCP actions from other nested apps. Aster registers no host bindings. The outer desktop decides which keys reach the nested window. [COSMIC shortcut configuration](https://github.com/pop-os/cosmic-comp/blob/epoch-1.12.0/src/config/mod.rs#L238-L246) · [Wayland shortcut inhibition](https://raw.githubusercontent.com/wayland-mirror/wayland-protocols/main/unstable/keyboard-shortcuts-inhibit/keyboard-shortcuts-inhibit-unstable-v1.xml)

### Workspace and AI state

- `workspaces.json` tracks project IDs, paths, permissions and selection. ID 0 uses the [profile root](usage.md#files-and-limitations) for Home. Use `config::load_for` and `save_for` for project data under `projects/<id>/`. Panel and terminal appearance remain shared. Switching flushes desktop and launcher edits, saves the next registry, then mounts the selected state. It leaves the process working directory unchanged.
- Agent Center keeps one queue across projects and keys jobs by project and task ID. Workers scan metadata or preview a selected file on request. Review freezes the task and attachments. A permission change discards pending review and context. The shared Ollama client sends the guide with each chat or reviewed task. History is opt-in per workspace. [Limits and retention](usage.md#local-ai)
- `./run --local-mcp` opens settings. The client launches `./aster-mcp` or `./aster-mcp --nested`, which enters the same executable's stdio path before GTK initialization. The guide resource works offline. Desktop access requires opt-in for this session. Both ends verify the peer UID on `$XDG_RUNTIME_DIR/aster-desktop/desktop.sock` or `nested.sock` in the host runtime. A workspace switch cancels a pending approval.

### Rendering and widgets

The wallpaper player samples animation time from the GTK frame clock. The accelerator uses cached layers for independent transforms and fades. A bounded queue of render-ahead images covers more complex shapes. Each player has at most one asynchronous vector job. Closing the view drops the last player reference and stale jobs cannot update a replacement. [GTK frame timing](https://docs.gtk.org/gdk3/method.FrameClock.get_frame_time.html)

Nested COSMIC keeps shell controls on a transparent layer above applications. GTK can leave an old CSS shadow outside a resized widget's allocation. `Layers::track_shadow` maps the paint clip into layer coordinates and subtracts the widget body. A move, resize or unmap invalidates only the previous shadow region in addition to GTK's normal updates. The wallpaper can keep its own animation clock.

For simple custom widgets, start with [examples/templates.json](../examples/templates.json). New native widgets can add a model kind, a view and an editor entry. Keep untrusted template text declarative. Clipboard content, notes, PTYs and model replies are never executable configuration.

## Verification

```bash
./dev cargo fmt --all -- --check
./dev cargo clippy --locked --all-targets -- -D warnings
./dev cargo test --locked --all-targets
scripts/test-wayland
scripts/test-wayland --cosmic
scripts/test-wayland release
scripts/test-wayland --cosmic release
python3 tests/wayland/mcp.py
```

The normal Cargo run skips tests that need a private compositor or installed model. The Wayland harness runs each graphical test in a fresh process on a private KWin display, optionally with COSMIC inside it. Bubblewrap isolates the display, clipboard, home, D-Bus, input and network. Rendering uses Mesa software. The AI workflow uses `/usr/bin/curl` against a Python fixture on the sandbox's own loopback interface. No host Ollama service or model is needed. See [test dependencies](tray.md#wayland-test-harness).

For a focused check use `scripts/test-wayland project_workspaces` or `scripts/test-wayland --cosmic project_workspaces`. Replace the filter as needed.

| Filter | Coverage |
| --- | --- |
| `project_workspaces` | Folder picker, permissions, clearing saved history, live terminals, switching and archiving |
| `workspace_round_trip`, `launcher_on_wayland`, `live_tabs` | Project widgets and wallpaper, launcher state and terminal sessions |
| `agent_center::workflow` | Offline inventory, reviewed file snapshots, queued tasks, cancellation, guide, suggested buttons and saved history |
| `local_mcp::approvals` | Real stdio process, private socket, consent, disconnect, workspace switching and draft-only tasks |
| `assistant_resize`, `calendar_follows_clock`, `panel_hints_above_calendar` | Sidebar size and panel popup placement |
| `svg_wallpaper`, `wallpaper_pacing`, `vector_interpolation` | SVG rendering, timing, smoothing and finite animation |

### File and folder browsers

The [shared picker](../src/ui/picker.rs) embeds GTK's file list in the current popup. A separate Wayland window can fall behind the controls layer in nested COSMIC. Its [scoped styles](../assets/picker.css) also keep the file list readable with a light host theme.

The workspace test checks that the picker and the form share a window, cancellation preserves edits, and a discarded chooser cannot change a newer form. The packaged checks click a folder through the compositor, then copy the selected path from the restored form on the isolated clipboard. The nested check leaves a separate application open underneath.

### Resize and shadow checks

These optional checks need Spectacle and Python Pillow (`sudo dnf install spectacle python3-pillow` on Fedora). They capture the final pixels of the isolated display. Redrawing widgets into a new image would miss trails left behind in an older Wayland buffer.

```bash
scripts/test-wayland repaint
scripts/test-wayland repaint-motion
scripts/test-wayland --cosmic repaint
scripts/test-wayland --cosmic repaint-motion
```

Both checks drag the Assistant's left and bottom edges with the Dock visible. The paused check compares the newly exposed wallpaper with a clean frame during and after the drag. In nested COSMIC it also drags a separate Wayland client's bottom-right grip. The motion check enables smoothing at 12 fps, confirms that the sky changes and compares the stationary mountain ridges. Screenshots go to `results/wayland/`.

### Wallpaper frame pacing

The pacing probe records app draws, animation steps and frame-clock intervals. It cannot measure final monitor scanout. The [local measurements](media/wallpaper-pacing.txt) used Northlight on a 60 Hz KWin virtual output. The initial timer-based version produced 11.7 new frames per second. Each updated measurement covered 2.35 seconds after warm-up. The hardware run used a separate private display with access to the NVIDIA render device. The standard tests use Mesa software rendering.

| Wayland session | Renderer | Sync | 12 fps with smoothing | 12 fps strict |
| --- | --- | ---: | ---: | ---: |
| KWin | CPU · 1600 × 1000 | 60.0 | 60.0 | 12.0 |
| COSMIC in KWin | CPU · 1600 × 1000 | 59.9 | 60.0 | 12.0 |
| KWin | GPU · 3440 × 1440 | 60.0 | 60.0 | 12.0 |
| COSMIC in KWin | GPU · 3440 × 1440 | 59.9 | 60.0 | 12.0 |

All four runs measured a median step of 16.67 ms along the animation timeline with smoothing, and 83.33 ms at the strict cap. The separate wall-clock intervals between draws vary with scheduling. To see your own result, open **Widgets → Change wallpaper** for a second with an animated background active. The readout observes changes in the wallpaper timestamp and disconnects on close. Checking the rate never starts a playback loop.

For artwork that changes shape, the general renderer blends two complete images. A third buffer lets the worker prepare the next image. The final render request uses the exact end time compiled from the SVG, including delayed tracks and fractional repeats. A still or finished scene has no active frame callback.

### Packaged app and optional checks

The release tests rebuild the app, launch it from a path containing spaces and use a virtual seat. The Plasma preview checks `--project` reuse, keyboard cycling, terminal working directory and resume, and an offline Agent Center draft. COSMIC tests shortcuts from an independent client. Screenshots and memory samples go to `results/wayland/`. Spectacle is optional for compositor captures.

For the standalone MCP check, run `scripts/build` then `python3 tests/wayland/mcp.py`. It exercises the packaged stdio launcher, protocol discovery, guide access, invalid input and a temporary status socket. It needs no desktop, client configuration or model.

#### Record a walkthrough

The optional recorder sends frames from the disposable GTK window to FFmpeg with libopenh264. It uses fixed model replies and captures no host windows or audio.

```bash
scripts/test-wayland project-tour
scripts/test-wayland tour
```

- **Phase 2** writes `results/wayland/kwin-project-tour.mp4` at 30 fps. The [project walkthrough](../src/shell/tests/project_tour.rs) opens a sample folder, reviews one file and approves a real request from a local test MCP client. Cairo draws the chapter titles and pointer. Add `--cosmic` before `project-tour` to capture the nested session.
- **Phase 1** needs a working system Rust compiler in the private environment. The terminal compiles a [separate Rust fixture](../src/shell/tests/iterator.rs) and checks that its tests pass. The assistant never supplies shell input.

Review the videos and screenshots in `results/wayland/` before copying any into `docs/media/`. The [gallery](preview.md) always uses the reviewed copies.

The optional model check is separate. Set `ASTER_TEST_MODEL` to an installed local model and run `./dev cargo test --locked --test ollama local_chat -- --ignored`. It sends the bundled guide and a question about the Agent Center shortcut to loopback Ollama. It requests immediate model unload, so use an idle model. [Ollama chat](https://docs.ollama.com/api/chat) · [Model listing](https://docs.ollama.com/api/tags)

## Scope

This is one Wayland output inside a running session. It provides a shell, nested app management and AI development tools. A login session, display management, hardware configuration, a lock screen, XWayland and a general third-party widget code runtime are outside this prototype. No change to Plasma's login or session configuration is needed.
