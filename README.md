# Aster Desktop · 1.0 Alpha

**A Rust-based Wayland desktop for AI-assisted development.** Open a project folder and give it a workspace of its own. Switch projects and your widgets, terminal tabs, pinned apps and agent permissions follow you. The desktop surface is for widgets. Files live in [Lumen](docs/lumen.md).

[Try it on Plasma](#try-it-on-plasma) · [Release files](https://github.com/nchillsdale-source/Aster-Desktop/releases) · [See the demo](#watch-the-walkthrough) · [Browse the guides](docs/README.md) · [Read the test report](docs/verification.md)

[![Aster Desktop with the animated Starveil wallpaper, a clock, system monitor, project note and centered Dock](docs/media/dock.png)](docs/media/dock.png)

**Release status** · This is a development alpha for **Fedora 45 x86-64**. Start in a window on Plasma Wayland. You can also try Aster’s own compositor inside Plasma. The [Fedora session RPM](docs/packaging.md#release-files) is **unsigned**. Use a disposable VM for that installation and keep a working fallback desktop. Hardware, screen sharing, suspend and assistive technology still need wider testing. The shell and file manager run without an AI model.

## Watch the walkthrough

https://github.com/user-attachments/assets/87564fe5-d33b-4df3-a003-f0b1291335a5

[Download the MP4](docs/media/aster-desktop.mp4) · [Text track](docs/media/aster-desktop.vtt) · [Follow the chapters and screenshots](docs/preview.md) · [Open the offline gallery after downloading the project](Preview.html)

Recorded in a Fedora Wayland guest using the 1.0 Alpha package. The project files are examples. The AI reply is simulated so you can see the review flow without sharing code or contacting a provider.

## From a folder to a reviewed change

1. **Choose a project.** Press **Ctrl+Alt+W** and select **Open folder**. Add a development widget or pin the tools you want on that project’s panel.
2. **Inspect the files.** **Super+E** opens Lumen at the project root. Preview source, images, PDFs and media. Drag the pane divider once to choose its width.
3. **Work in context.** **F12** opens the terminal. **Ctrl+Shift+T** adds a tab. Use the title bar controls for position, size, font and opacity.
4. **Review a task.** Press **Ctrl+Alt+A** and choose Planner, Reviewer or Debugger. Check the destination and exact request before sending. File access, edits and checks have separate [project permissions](docs/agent-context.md).
5. **Inspect what happened.** Open [Agent activity](docs/agents.md#activity-and-undo) to review approved actions, stop active work or undo an eligible edit. Aster checks that the file still matches the result before restoring it.

| [Lumen file preview](docs/lumen.md) | [Agent Center with a simulated reply](docs/agents.md) |
| --- | --- |
| [![Lumen shows a landscape image and its dimensions beside the file list](docs/media/lumen-image.png)](docs/media/lumen-image.png) | [![Reviewer response with Rust assertions alongside the project files](docs/media/agent-split.png)](docs/media/agent-split.png) |

## Choose a way to run Aster

| Mode | Start | What it controls |
| --- | --- | --- |
| Plasma preview | `./run` | A regular Wayland window. Your existing desktop still manages applications. |
| Nested Aster | `./run --nested` | A separate desktop and compositor in a host window, with its own profile and window controls. |
| Aster login | [Download or build a session RPM](docs/packaging.md) | A separate Wayland login that manages displays, windows, lock and idle behavior. |
| Lumen only | `./lumen "$HOME/Downloads"` | A stand-alone file browser on the current Wayland desktop. |

**The preview runs as your account.** Terminal commands, files and controls such as sound or networking can affect the host. Use a disposable VM for installation and device experiments.

## Try it on Plasma

### 1. Install the shell dependencies

In Fedora 45 KDE, start a terminal under **Plasma (Wayland)**. Install the build tools and GTK 3 libraries. By default, the first build downloads the Rust crates in [Cargo.lock](Cargo.lock). For an offline build, use the [source supplements](docs/packaging.md#release-files) and their included instructions.

```bash
sudo dnf install git-core rust cargo gcc pkgconf-pkg-config gtk3-devel \
  vte291 wayland-devel librsvg2 libepoxy
```

### 2. Build and open the desktop

Run the following as your regular user. If you downloaded a ZIP, extract it, open the folder containing [Cargo.toml](Cargo.toml) and start at `scripts/doctor --dev`. If file permissions were lost, run `chmod +x dev run lumen aster-mcp scripts/{build,build-compositor,compositor-settings,doctor,fetch-layer-shell,launchers,nested-session,session-environment}` in Bash.

```bash
git clone https://github.com/nchillsdale-source/Aster-Desktop.git
cd Aster-Desktop
scripts/doctor --dev
scripts/build
./run --version
./run --project .
```

The version check prints `Aster Desktop 1.0.0-alpha.1`. The last command opens this checkout as your first project. Use `./run` to resume the previous workspace or `./run --safe` for a temporary profile. Press **F1** for the built-in guide and **F11** for a fullscreen preview. Run `scripts/launchers` to create local desktop shortcuts.

### 3. Try the Aster compositor

For snapping, saved layouts, app rules and window switching, install the [compositor prerequisites](docs/compositor.md#build-for-fedora-45) and the following session helpers. The build verifies a pinned Fedora source package and applies Aster’s changes. `aster-comp` is derived from COSMIC’s compositor. A full COSMIC installation is unnecessary.

```bash
sudo dnf install glib2 dbus-daemon dbus-tools gtk-layer-shell
scripts/build-compositor
scripts/doctor --nested
./run --nested
```

Save work in the nested session before closing its outer window. For a login from the display manager, follow the [separate Fedora packaging and recovery guide](docs/packaging.md). The Alpha download and local builds are unsigned. The [updates guide](docs/updates.md) explains signature verification, preview and rollback.

## Make the desktop yours

**Ctrl+Alt+S** opens [Aster Settings](docs/settings.md). Type a setting name to find its page. Use **Super+Shift+P** to search applications, windows, projects, settings and actions together.

| [Aster Settings](docs/settings.md) | [Window management](docs/windows.md) |
| --- | --- |
| [![Settings home with seven groups and a search field](docs/media/aster-settings.png)](docs/media/aster-settings.png) | [![Position controls for a Lumen window with saved layouts and app rules](docs/media/window-management.png)](docs/media/window-management.png) |

- **Desktop and panel** · [Create a widget](docs/widgets.md), right-click [Start](docs/launcher.md) to change its layout or switch between a [Taskbar and a Dock](docs/taskbar.md). Drag shortcuts to reorder them. Choose always visible, auto-hide or hide when covered.
- **Apps and windows** · **Super+A** filters installed apps as you type. Use **Ctrl+Space** with Aster focused if Plasma captures the shortcut. **Super+Tab** opens the [window overview](docs/overview.md). [XWayland](docs/windows.md#older-x11-applications) is optional and off by default.
- **Tray and calendar** · Open [clipboard history, notifications and the Recycle Bin](docs/tray.md) from the panel. Select the clock for [events, tasks and alarms](docs/calendar.md), including multi-day times, colored dots and 12- or 24-hour display.
- **Graphics and access** · Pick an [animated SVG](docs/wallpapers.md) or a still. Aster tries hardware acceleration with a compatible graphics stack and has a software rendering path. Check **Devices → Graphics**. In **Input & access**, adjust text size, contrast, motion, keyboard layouts and language.

## Use AI on your terms

[Assistant](docs/usage.md#local-ai) and [Agent Center](docs/agents.md) can use an optional Ollama service at `127.0.0.1:11434`. Install `curl` and choose a local model. Desktop commands work without a model. The [built-in guide](docs/aster-guide.md) accompanies model requests. The [context size](docs/usage.md#local-model-context) starts at 8K tokens. New projects leave file previews, edits, commands, external AI and saved AI history off.

**Local MCP** lets a compatible local client ask Aster for an action. Open **Ctrl+Alt+M** to choose permissions and review requests. The [MCP bridge](docs/mcp-clients.md) uses stdio and a private Unix socket. A connected client can still send information to its own provider.

**Direct handoffs** let Aster send a reviewed text task to a supported Codex CLI, Claude Code or Gemini CLI installation. Other clients can use a reviewed copy of the prompt. See [client versions, limitations and data sharing](docs/client-integrations.md) before enabling them.

## Update or remove

With a clean checkout, run `git pull --ff-only` and rebuild with `scripts/build`. Rebuild `aster-comp` when the compositor changes. Rebuild and review a new package separately for an installed login. See [backups](docs/backups.md) before replacing a profile.

A windowed or nested build lives in its checkout. Closing it and removing its files leaves settings and project data in place. See [profile locations](docs/usage.md#files-and-limitations) and [installed session recovery](docs/packaging.md#recover-a-session) for the other cases.

## Repository guide

| Path | Purpose |
| --- | --- |
| [`src/`](src/README.md) | Rust implementation of the shell, Lumen, project tools and local bridge. |
| [`compositor/`](docs/compositor.md) | Aster compositor code, downstream patch, pinned inputs and notices. |
| [`assets/`](assets/README.md) | GTK styles, SVG icons, wallpapers and shortcut defaults. |
| [`examples/`](examples/README.md) | Starter widget templates and an animated SVG. |
| [`packaging/`](packaging/) | Fedora RPM specification and system session registrations. |
| [`scripts/`](scripts/README.md) | Build, diagnostics, session management, packaging and verification. |
| [`tests/`](tests/README.md) | Integration tests and disposable Wayland clients. |
| [`docs/`](docs/README.md) | User guides, screenshots, video, [technical references](docs/research.md) and [development notes](docs/development.md). |
| [`run`](run) · [`lumen`](lumen) · [`aster-mcp`](aster-mcp) | Desktop, file browser and MCP entry points. |
| [`dev`](dev) · [`Cargo.toml`](Cargo.toml) · [`Cargo.lock`](Cargo.lock) | Development wrapper, crate metadata and exact dependency versions. |
| [`.gitignore`](.gitignore) | Keeps generated files and local state out of source control. |
| [`Preview.html`](Preview.html) | Local gallery and video player. |

## License

Aster Desktop uses the [GNU General Public License v3.0](LICENSE.txt). The [compositor](compositor/licenses/), [COSMIC protocol definitions](src/windows/protocols/README.md) and [KWin test protocol](tests/wayland/vendor/README.md) retain their upstream notices.
