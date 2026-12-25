# Building and extending Aster

## Run and rebuild

Build from the directory containing `Cargo.toml`. The source tree includes the lockfile. Build scripts keep the shell executable in `dist/` and optional compositor dependencies in `build/`. Neither directory is part of the repository.

For a single Wayland window, run the following commands from a Plasma session. Rebuild after changing Rust code, CSS or a bundled wallpaper.

```bash
scripts/build
./run
```

For nested app management, first install COSMIC and GTK Layer Shell or fetch the Fedora packages locally with `scripts/fetch-cosmic`. Then start `./run --cosmic`. The [usage guide](usage.md) explains the two profiles, keyboard shortcuts and shutdown behavior.

The build script compiles the locked dependency set and replaces the executable by rename. This leaves the current process alone. Save work and close the old process to see the new version. Use `scripts/launchers` after moving the directory to regenerate the absolute paths in both Dolphin shortcuts.

### Requirements

- The development system used Fedora 45, Rust 1.100.1, GTK 3.24, the GTK 3 VTE 2.91 ABI, Cairo, Pango and Wayland. The Rust GTK 3 bindings match the installed terminal and layer-shell libraries.
- A development system normally needs Cargo, a linker, pkg-config and GTK 3 development files. On this Fedora installation `./dev` can derive local pkg-config metadata and link aliases from the installed runtime libraries when the development files are absent. The aliases stay under `build/pkgconfig`. The compiled program needs no build tools.
- SVG playback loads `librsvg-2.so.2` on demand. The optional hardware compositor uses GTK's GL context and libepoxy. The CPU path uses Cairo. The built-in still wallpapers need neither an SVG renderer nor a GL context.
- Nested mode uses `cosmic-comp`, `libgtk-layer-shell.so.0`, `dbus-run-session`, `dbus-update-activation-environment` and `gapplication`. It prefers the locally extracted files in `build/cosmic/usr`. On Fedora, `scripts/fetch-cosmic` downloads and checks the signed compositor and layer shell packages with dnf5, rpmkeys, rpm2cpio and cpio. It extracts them inside this directory. Other runtime libraries must already be present. System-installed copies also work when available.
- The optional local chat uses `/usr/bin/curl` and a running Ollama service. The KDE trash and clipboard conveniences use the tools described in [Tray and privacy](tray.md).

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
| Local AI, rendering and sizing | `src/assistant.rs`, `src/assistant/ollama.rs`, `src/assistant/markdown.rs`, `src/assistant/resize.rs` |
| Profile I/O and process-local themes | `src/config.rs`, `assets/*.css` |

The ordinary Plasma preview keeps all controls in a single GTK window. The nested shell uses a wallpaper layer, a separate panel and a transparent overlay. Ordinary applications sit between the wallpaper and panel. Input regions let users reach apps around the Dock and drawer. Hover labels are drawn last on the overlay and pass pointer input through. Close or unmap a control to cancel any pending label.

The nested session runs the compositor and shell as separate supervised processes. The compositor reads a temporary shortcut configuration. Aster's actual profile survives restart. No shortcut is registered on the host. The inner compositor can dispatch Super+A and F12 from other nested apps. The outer desktop still decides which keys reach the nested window. [COSMIC shortcut configuration](https://github.com/pop-os/cosmic-comp/blob/epoch-1.12.0/src/config/mod.rs#L238-L246) · [Wayland shortcut inhibition](https://raw.githubusercontent.com/wayland-mirror/wayland-protocols/main/unstable/keyboard-shortcuts-inhibit/keyboard-shortcuts-inhibit-unstable-v1.xml)

The wallpaper player samples animation time from the GTK frame clock. The accelerator uses cached layers for independent transforms and fades. A bounded queue of render-ahead images covers more complex shapes. Each player has at most one asynchronous vector job. Closing the view drops the last player reference and stale jobs cannot update a replacement. [GTK frame timing](https://docs.gtk.org/gdk3/method.FrameClock.get_frame_time.html)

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
```

The normal Cargo run skips tests that need an actual private compositor or an installed model. The two Wayland runs invoke each graphical test in a fresh process on a private KWin display. The COSMIC variant nests the compositor inside that display. These use Bubblewrap, a temporary home, private D-Bus, Mesa software rendering and a fixed test input device. No host display, clipboard, home directory, physical input or network connection is available to the fixtures. See [test dependencies](tray.md#wayland-test-harness).

To reproduce one problem, append a test name such as `assistant_resize`, `calendar_follows_clock`, `panel_hints_above_calendar`, `svg_wallpaper`, `wallpaper_pacing`, `vector_interpolation` or `live_tabs`. The pacing probe records distinct app draws, elapsed animation steps and frame-clock intervals. It cannot measure the final monitor scanout.

### Wallpaper frame pacing

The [local measurements](media/wallpaper-pacing.txt) used Northlight on a 60 Hz KWin virtual output. The initial timer-based version produced 11.7 new frames per second. Each updated measurement covered 2.35 seconds after warm-up. The hardware run used a separate private display with access to the NVIDIA render device. The standard tests use Mesa software rendering.

| Wayland session | Renderer | Sync | 12 fps with smoothing | 12 fps strict |
| --- | --- | ---: | ---: | ---: |
| KWin | CPU · 1600 × 1000 | 60.0 | 60.0 | 12.0 |
| COSMIC in KWin | CPU · 1600 × 1000 | 59.9 | 60.0 | 12.0 |
| KWin | GPU · 3440 × 1440 | 60.0 | 60.0 | 12.0 |
| COSMIC in KWin | GPU · 3440 × 1440 | 59.9 | 60.0 | 12.0 |

All four runs measured a median step of 16.67 ms along the animation timeline with smoothing, and 83.33 ms at the strict cap. The separate wall-clock intervals between draws vary with scheduling. To see your own result, open **Widgets → Change wallpaper** for a second with an animated background active. The readout observes changes in the wallpaper timestamp and disconnects on close. Checking the rate never starts a playback loop.

For artwork that changes shape, the general renderer blends two complete images. A third buffer lets the worker prepare the next image. The final render request uses the exact end time compiled from the SVG, including delayed tracks and fractional repeats. A still or finished scene has no active frame callback.

### Packaged app and optional checks

The release tests launch the packaged app from a path containing spaces and use a virtual seat. They check the desktop, terminal appearance, search, lifecycle and, in nested mode, switching in from an independent client. Screenshots and memory samples are saved under `results/wayland/`. Spectacle is optional for compositor captures.

`scripts/test-wayland tour` records a silent, local MP4 from the disposable GTK window. It requires FFmpeg with libopenh264 and a working system Rust compiler in the private environment. The conversation uses fixed test data. The terminal compiles a [separate Rust fixture](../src/shell/tests/iterator.rs) and checks that its three tests pass. No model runs and the assistant never supplies shell input. The exported movie and screenshots land in `results/wayland/`. The [gallery](preview.md) uses a separate set of reviewed files in `docs/media/`.

The optional model check is separate. Set `ASTER_TEST_MODEL` to an installed local model and run `./dev cargo test --locked --test ollama local_chat -- --ignored`. Its prompt is fixed. It requests immediate model unload after the test, so use a model that is idle. The normal client sends only the user's conversation to the loopback service. [Ollama chat](https://docs.ollama.com/api/chat) · [Model listing](https://docs.ollama.com/api/tags)

## Scope

This is one Wayland output inside a running session. It provides a shell, nested app management and AI development tools. A login session, display management, hardware configuration, a lock screen, XWayland and a general third-party widget code runtime are outside this prototype. No change to Plasma's login or session configuration is needed.
