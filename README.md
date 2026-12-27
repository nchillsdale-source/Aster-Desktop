# Aster Desktop · 1.0 Alpha 2

<img src="assets/aster.svg" alt="" width="68" align="right">

**A Rust-based Wayland desktop for AI-assisted development.** Open a folder as a project and give it a desktop of its own. When you switch projects, your widgets, terminal tabs, pinned apps and agent permissions follow you. The desktop surface is for widgets. Files live in [Lumen](docs/lumen.md).

[Watch the tour](#watch-the-walkthrough) · [Try it on Plasma](#try-it-on-plasma) · [Install alongside Plasma](#install-alongside-plasma) · [Download Alpha 2](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2) · [User guide](docs/aster-guide.md)

[![Aster Desktop with the Starveil wallpaper, clock, System Monitor, Quick Note and centered Dock](docs/media/dock.png)](docs/media/dock.png)

**Fedora 45 x86-64 · Development preview.** Try Aster in a window, run its compositor inside Plasma or add a separate Aster login. The session RPM is **unsigned**. Keep a working fallback desktop. [See the test report](docs/verification.md#current-source) for the verified configurations and remaining hardware tests. The shell and file browser work without an AI model.

## On main since Alpha 2

The [Alpha 2 downloads](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2) and [test report](docs/verification.md#current-source) cover the December 26 release. To try the changes below, [build from main](#try-it-on-plasma).

Changing mouse settings and using **End Task** require a full Aster login. For that setup, build the shell and compositor from the same checkout and [package them together](docs/packaging.md#build-and-inspect-the-package).

- **Arrange your windows.** Aster [remembers window positions and sizes](docs/windows.md#remember-window-positions-and-sizes), including the width you set after snapping a window to one side.
- **Tune the desktop.** Adjust [mouse speed, acceleration, smoothing and button mapping](docs/devices.md#mouse). Set separate heights and fonts for the [Taskbar and Dock](docs/taskbar.md) and [choose which tray icons to show](docs/taskbar.md#choosing-tray-icons).
- **Check a slow app.** Open [System Monitor](docs/tray.md#system-monitor) from its own tray icon to review tasks, ask an app to quit, or check GPU use, video memory and temperatures where available.
- **Choose a new background.** Explore [six 3440 × 1440 SVG scenes](docs/wallpapers.md#choose-a-scene), including animated editions of Jellylight, Cindergrove and Prismflow.

## Watch the walkthrough

The **66-second preview** shows the desktop in use. [Download the **full 9:29 tour**](https://github.com/nchillsdale-source/Aster-Desktop/releases/download/v1.0.0-alpha.2/Aster-Desktop-1.0-Alpha-2.mp4) for 17 chapters, from choosing a login to signing out.

https://github.com/user-attachments/assets/0f0ae51a-a349-4d5d-8851-bb17dbe46335

[Chapters and 81 screenshots](docs/preview.md#desktop-walkthrough) · [Compact MP4](docs/media/aster-desktop.mp4) · [Timed text](docs/media/aster-desktop.vtt) · [Window effects in motion](docs/media/aster-effects.mp4)

For an offline tour, extract [the desktop ZIP](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2) and open [Preview.html](Preview.html). Choose a chapter or search the gallery. The silent recording combines a Fedora test login, nested GPU effects and isolated Wayland examples. Projects and files are samples. The model replies and some devices are simulated. The file edit, sandboxed command, Undo and local MCP request run in a test workspace.

## What’s new in Alpha 2

Quick Setup lets you choose the panel, clock, wallpaper and motion settings on first launch. Return to it any time from **Aster Settings → System → Help & Setup**.

| [Quick Setup](docs/settings.md#help-and-quick-setup) | [Lumen Gallery](docs/lumen.md#choose-a-file-view) |
| --- | --- |
| [![Quick Setup offers a Taskbar or Dock with clock and wallpaper choices](docs/media/quick-setup.png)](docs/media/quick-setup.png) | [![Lumen Gallery with image thumbnails and adjustable spacing](docs/media/lumen-gallery.png)](docs/media/lumen-gallery.png) |

- **Arrange your workspace.** Right-click the wallpaper for desktop actions. Keep multiple tools open together. Search **Effects** in Settings to adjust window wobble, drag opacity and transitions. In Lumen choose among five layouts, each with its own icon size and spacing.
- **Investigate any terminal error.** Press **Ctrl+Alt+J** to open a blank [troubleshooting draft](docs/agents.md#troubleshoot-an-error). In Aster’s [terminal](docs/terminal.md), **Ctrl+Shift+J** uses selected text. You can also opt in to the last 24 rows when nothing is selected. Other applications’ terminals are never read automatically.
- **Pick the context.** [Search Project Files](docs/agent-context.md#search-project-files) requires permission. Read the excerpts before attaching them. Find **Session Handoff** and **Model Monitor** in [AI Tools](docs/settings.md#find-ai-tools).
- **Get help offline.** Press **F1** in the shell, search for “Guide” in Start or open **System → Help & Setup** in Settings. The [Aster User Guide](docs/aster-guide.md) is bundled with the desktop.

## From a folder to a reviewed change

1. **Choose a project.** Press **Ctrl+Alt+W** and select **Open folder**. Add a development widget or pin the tools you want on that project’s panel.
2. **Inspect the files.** **Super+E** opens Lumen at the project root. Preview source, images, PDFs and media. Drag the pane divider once to choose its width.
3. **Work in context.** **F12** opens the terminal. **Ctrl+Shift+T** adds a tab. Use the title bar controls for position, size, font and opacity.
4. **Review a task.** Press **Ctrl+Alt+A** and choose Planner, Reviewer or Debugger. Check the destination and exact request before sending. File access, edits and checks have separate [project permissions](docs/agent-context.md).
5. **Inspect what happened.** Open [Agent activity](docs/agents.md#activity-and-undo) to review approved actions, stop active work or undo an eligible edit. Aster checks that the file still matches the result before restoring it.

| [Lumen file preview](docs/lumen.md) | [Agent Center with a simulated reply](docs/agents.md) |
| --- | --- |
| [![Lumen shows a landscape image and its dimensions beside project thumbnails](docs/media/lumen-image.png)](docs/media/lumen-image.png) | [![Agent Center reviewing empty input beside the project files in Lumen](docs/media/agent-split.png)](docs/media/agent-split.png) |

## Choose a way to run Aster

| Mode | Start | What it controls |
| --- | --- | --- |
| Plasma preview | `./run` | A regular Wayland window. The [Taskbar and Dock](docs/taskbar.md#apps-in-the-plasma-preview) show apps opened through Aster. Plasma manages their windows. |
| Nested Aster | `./run --nested` | A separate desktop and compositor in a host window, with its own profile and window controls. |
| Aster login | [Download or build a session RPM](docs/packaging.md) | A separate Wayland login that manages displays, windows, lock and idle behavior. |
| Lumen only | `./lumen "$HOME/Downloads"` | A stand-alone file browser on the current Wayland desktop. |

**The preview runs as your account.** Terminal commands, files and controls such as sound or networking can affect the host. A disposable VM or separate account is a good first test.

## Try it on Plasma

### 1. Install the shell dependencies

In Fedora 45 KDE, start a terminal under **Plasma (Wayland)**. Install the build tools and GTK 3 libraries. The current source requires **VTE 0.72 or later** for GTK 3 (the Fedora package is `vte291`). By default, the first build downloads the Rust crates in [Cargo.lock](Cargo.lock). For an offline build, use the [source supplements](docs/packaging.md#release-files) and their included instructions.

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
./run
```

The version check prints `Aster Desktop 1.0.0-alpha.2`. The last command opens the desktop. New profiles offer Quick Setup. Use `./run --project .` to open this folder as a project or `./run --safe` for a temporary profile. Direct launches and Safe Mode skip the automatic setup prompt. Press **F1** for the built-in guide and **F11** for a fullscreen preview. Run `scripts/launchers` to create local desktop shortcuts.

### 3. Try the Aster compositor

For snapping, saved layouts, app rules and window switching, install the [compositor prerequisites](docs/compositor.md#build-for-fedora-45) and the following session helpers. The build verifies a pinned Fedora source package and applies Aster’s changes. `aster-comp` is derived from COSMIC’s compositor. A full COSMIC installation is unnecessary.

```bash
sudo dnf install glib2 dbus-daemon dbus-tools gtk-layer-shell
scripts/build-compositor
scripts/doctor --nested
./run --nested
```

Save work in the nested session before closing its outer window. For a login from the display manager, follow the [separate Fedora packaging and recovery guide](docs/packaging.md). The Alpha 2 RPM and local builds are unsigned. The [updates guide](docs/updates.md) explains signature verification, preview and rollback.

## Install alongside Plasma

The [Fedora session RPM](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2) adds **Aster** and **Aster (Safe Mode)** to the Wayland session menu. It leaves Plasma, the existing login manager and its session entries in place. Aster includes its own compositor. No separate COSMIC desktop is required.

1. **Check the package.** Read the [installation and recovery guide](docs/packaging.md#try-the-package-in-a-test-machine). Build the RPM locally or download `Aster-Desktop-1.0-Alpha-2.fc45.x86_64.rpm` and `SHA256SUMS` from the same release. Verify the source and checksum. Keep any signature requirements enabled.
2. **Review the transaction.** Follow the [DNF preview and install steps](docs/packaging.md#try-the-package-in-a-test-machine). Stop if it proposes removing or replacing your desktop. Run `/usr/libexec/aster-desktop/scripts/doctor --session` before leaving Plasma.
3. **Choose a session.** Save your work, close any nested preview and sign out completely. Choose **Aster** in the login screen’s session menu before signing in. Safe Mode uses temporary preferences and a still wallpaper.
4. **Return to Plasma.** Press **Ctrl+Alt+Delete → Sign Out**. Choose **Plasma** at login. Some login screens remember your last choice. To remove Aster, review [the removal command](docs/packaging.md#recover-a-session) from Plasma.

Both desktops share your account’s files, Recycle Bin, app defaults and some device settings. Safe Mode still has access to those files. Use a separate account or a VM to isolate experiments.

| [Login choices in a Fedora test VM](docs/packaging.md#first-login-and-recovery) | [Safe Mode](docs/packaging.md#recover-a-session) |
| --- | --- |
| [![Aster and Aster Safe Mode in SDDM’s Wayland session selector](docs/media/login-choices.png)](docs/media/login-choices.png) | [![The temporary recovery desktop with a still background](docs/media/safe-mode.png)](docs/media/safe-mode.png) |

## Make the desktop yours

**Ctrl+Alt+S** opens [Aster Settings](docs/settings.md). Type a setting name to find its page. Use **Super+Shift+P** to search applications, windows, projects, settings and actions together.

| [Aster Settings](docs/settings.md) | [Window management](docs/windows.md) |
| --- | --- |
| [![Settings home with seven groups and a search field](docs/media/aster-settings.png)](docs/media/aster-settings.png) | [![Position controls for a Lumen window with saved layouts and app rules](docs/media/window-management.png)](docs/media/window-management.png) |

- **Desktop and panel** · [Create a widget](docs/widgets.md), right-click [Start](docs/launcher.md) to change its layout or switch between a [Taskbar and a Dock](docs/taskbar.md). Drag shortcuts to reorder them. Choose always visible, auto-hide or hide when covered.
- **Apps and windows** · **Super+A** filters installed apps as you type. Use **Ctrl+Space** with Aster focused if Plasma captures the shortcut. **Super+Tab** opens the [window overview](docs/overview.md). [XWayland](docs/windows.md#older-x11-applications) is optional and off by default.
- **[Desktop Effects](docs/windows.md#desktop-effects)** · Tune window wobble, drag opacity and minimize or maximize transitions. Search Settings for **Window Renderer** to see what draws your windows. [Check the accelerated path](docs/compositor.md#checking-the-accelerated-path) in a nested session.
- **Taskbar and Dock** · [Change bar height, font and visible icons](docs/taskbar.md) in Settings. The [System Monitor](docs/tray.md#system-monitor) shows GPU and temperature readings where supported, plus a sortable task list.
- **Tray and calendar** · Open [clipboard history, notifications and the Recycle Bin](docs/tray.md) from the panel. Select the clock for [events, tasks and alarms](docs/calendar.md), including multi-day times, colored dots and 12- or 24-hour display.
- **Graphics and access** · Pick an [animated SVG](docs/wallpapers.md) or a still. Check wallpaper acceleration in **Devices → Graphics**. In **Input & Access**, adjust text size, contrast, motion, keyboard layouts and language.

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
