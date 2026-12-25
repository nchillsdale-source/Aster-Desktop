# <img src="assets/aster.svg" width="36" alt=""> Aster Desktop

Aster is a lightweight, Rust-based Wayland desktop built for AI-assisted development and agentic workflows.

**Phase 1 · Working prototype · 0.1.0**

Run Aster inside your existing KDE Plasma Wayland session. It gives you a widget-only workspace, a drop-down terminal and an optional local AI assistant. Plasma stays in charge of login and your main desktop.

[**Install on Fedora**](#try-it-on-plasma) · [Screenshots](docs/preview.md) · [Tour MP4](docs/media/aster-tour.mp4) · [Build a widget](docs/widgets.md)

## Desktop tour

https://github.com/user-attachments/assets/79a04f7a-cc1f-4179-8f11-582f35506cd7

*In this 26-second recording, the assistant shows a sample conversation. The terminal compiles [the Rust example](src/shell/tests/iterator.rs) and runs three tests.*

<details>
<summary>Watch the animated preview if the video player is unavailable</summary>

![Aster switches from a taskbar to a Dock, changes the wallpaper, filters apps, opens the assistant and checks a Rust function in the terminal](docs/media/aster-preview.gif)

[Full-resolution MP4 at 60 fps](docs/media/aster-tour.mp4) · [Text walkthrough](docs/preview.md#tour)

</details>

## From a question to a passing test

Ask the assistant how a Rust iterator handles an empty slice. Press **F12** to open the terminal, then **Ctrl+Shift+I** to bring the answer back alongside it. Run a command-line agent in one tab and your tests in another. Hide the terminal while they work, then bring it back with the same sessions running.

[![Aster with a two-tab terminal running three Rust tests alongside the assistant's explanation and table of expected results](docs/media/workspace.png)](docs/media/workspace.png)

Aster gives the desktop surface to **widgets only**. Put a resource monitor next to an experiment checklist. Save a useful widget as a reusable template. Open apps with **Super+A** and start typing.

The optional assistant connects to your local Ollama service. You choose what to send and which commands to run. Aster never attaches your files, clipboard or terminal output automatically. The desktop also works without a model installed.

| Full-width taskbar | Floating Dock |
| --- | --- |
| [![Dusk wallpaper with a clock, system monitor, note and labeled taskbar](docs/media/taskbar.png)](docs/media/taskbar.png) | [![Northlight wallpaper with an icon-only Dock centered at the bottom](docs/media/canvas.png)](docs/media/canvas.png) |
| Keep labels visible, auto-hide the bar or hide it when a window overlaps. | Choose the alignment, spacing, icon size, opacity and hover magnification. |

## Try it on Plasma

The following steps target **Fedora 45 KDE on x86_64**, tested with Rust 1.100.1. Open a terminal in your Wayland session. Use `sudo` only for installing system packages. Aster builds and runs as your regular user.

### 1. Install dependencies

The shell needs Rust and Cargo, a C linker, pkg-config, GTK 3.24, Wayland and the GTK 3 version of VTE. The command also includes librsvg for animated SVGs and libepoxy for graphics acceleration.

```bash
sudo dnf install git-core rust cargo gcc pkgconf-pkg-config gtk3-devel \
  vte291 wayland-devel librsvg2 libepoxy
```

### 2. Build and launch

```bash
git clone https://github.com/nchillsdale-source/Aster-Desktop.git
cd Aster-Desktop
scripts/build
./run --version
./run
```

If you downloaded a ZIP, extract it and start at `scripts/build` inside the folder containing `Cargo.toml`. If the extractor dropped executable permissions, run `chmod +x dev run scripts/*` first. The first build downloads the Rust crates pinned in `Cargo.lock`. The executable stays in `dist/aster-desktop`.

You should see a desktop in one window. Press **F11** for fullscreen, **F12** for the terminal or **Super+A** to search apps. Applications open in Plasma. This mode leaves other Plasma windows and global shortcuts alone.

### 3. Try window management with COSMIC (optional)

Use the nested session to test app switching, minimize and restore, and **Hide when covered** against real app windows. From the project directory, run the following commands.

```bash
sudo dnf install cosmic-comp gtk-layer-shell glib2 dbus-daemon dbus-tools
./run --cosmic
```

To keep the compositor and GTK Layer Shell in the project folder, see the [Fedora package helper](docs/development.md#local-compositor-packages).

**Save your work before closing the nested window.** Its apps and terminals end with the session. Phase 1 supports one virtual display and native Wayland clients. XWayland is disabled. Apps run as your Linux user with access to your files. There is no standalone login session yet.

### Optional features

- **Local AI** requires `/usr/bin/curl` and a running [Ollama service](https://docs.ollama.com/linux) at `127.0.0.1:11434` with a local model installed. Check the available models with `ollama list`. Press **Ctrl+Shift+I** and choose a model. [Assistant setup and privacy](docs/usage.md#local-ai)
- **KDE recycle bin** uses `kioclient` to open the bin and `ktrash6` to restore files. If missing, install them with `sudo dnf install kde-cli-tools kf6-kio-core`.
- **Clickable launchers** can be generated with `scripts/launchers`. Open either shortcut in Dolphin. Rerun the script if you move the project.

### Update or remove

For a Git checkout, save your work, close Aster, run `git pull --ff-only` and rebuild with `scripts/build`. Launch with the same command as before.

To uninstall, close Aster and remove its project directory. Shared system packages remain installed. Your [settings, widgets and notes](docs/usage.md#files-and-limitations) stay in `~/.config/aster-desktop/` by default. Back up your notes before deleting that folder.

## Make it yours

| Open | Try this |
| --- | --- |
| **Ctrl+Shift+I** · [Assistant](docs/usage.md#local-ai) | Pick a model, resize the sidebar and copy one code block or the whole Markdown reply. |
| **F12** · [Terminal](docs/terminal.md) | Open another tab with **Ctrl+Shift+T**. Adjust the drawer position, opacity, font and size. |
| **Super+A** · [Quick Launch](docs/launcher.md) | Type part of an app name. Right-click the Aster symbol to customize Start. |
| **Ctrl+Alt+P** · [Taskbar and Dock](docs/taskbar.md) | Switch layouts and choose which controls appear in the system tray. |
| **Right-click the canvas** · [Widgets](docs/widgets.md) | Create a widget with live values such as `{cpu}`, `{ram}` and `{time}`. Start from the [example templates](examples/templates.json). |
| **Widgets → Change wallpaper** · [Motion](docs/wallpapers.md) | Try Northlight or import an animated SVG. Compare Sync and 12 fps with smoothing enabled. |
| **System tray** · [Clipboard and recycle bin](docs/tray.md) | Search session history, pause collection, restore a file or open the calendar. |

If Plasma intercepts a shortcut, use **Ctrl+Space** for Quick Launch or **Ctrl + backtick** for the terminal while Aster has focus.

## Working on Aster

The shell uses Rust, GTK, VTE and Wayland. The [developer guide](docs/development.md) maps the source tree and explains how to run the isolated Wayland tests. The [usage guide](docs/usage.md) covers profiles, keyboard shortcuts and the local assistant.

## Repository guide

Each folder opens with a guide to the files inside it. Start with [the Rust source map](src/README.md) to find the code behind a desktop feature.

| Path | What it contains |
| --- | --- |
| [`assets/`](assets/README.md) | Visual styles, desktop artwork, keyboard bindings and bundled wallpapers. |
| [`docs/`](docs/README.md) | Setup and development guides, feature walkthroughs, screenshots and recordings. |
| [`examples/`](examples/README.md) | Editable widget templates and a sample animated SVG. |
| [`scripts/`](scripts/README.md) | Build tools, optional compositor setup, desktop launchers and test commands. |
| [`src/`](src/README.md) | Rust code for the Wayland shell, widgets, taskbar, assistant and terminal. |
| [`tests/`](tests/README.md) | Private Wayland fixtures and an optional local Ollama integration check. |
| [`.gitignore`](.gitignore) | Exclusions for local builds, generated launchers, logs and development notes. |
| [`Cargo.lock`](Cargo.lock) | Exact dependency versions and package checksums used by locked builds. |
| [`Cargo.toml`](Cargo.toml) | Rust package metadata, library dependencies and release build options. |
| [`LICENSE`](LICENSE) | GNU General Public License version 3 for Aster Desktop. |
| [`Preview.html`](Preview.html) | Offline gallery with a video player. Open the downloaded file in a browser. |
| [`README.md`](README.md) | Project goals, current status, installation and first steps. |
| [`dev`](dev) | Developer wrapper that resolves the GTK libraries for Cargo. |
| [`run`](run) | Start Aster in a Plasma window or in the nested COSMIC session. |

## License

Aster Desktop uses the [GNU General Public License v3.0](LICENSE). The [COSMIC protocol definitions](src/windows/protocols/README.md) and [KWin test protocol](tests/wayland/vendor/README.md) retain their upstream notices.
