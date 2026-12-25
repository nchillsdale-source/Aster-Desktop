# <img src="assets/aster.svg" width="36" alt=""> Aster Desktop

**Phase 2 alpha · `0.2.0-alpha.1`**

Aster is a lightweight **Rust and Wayland desktop for AI-assisted development and agentic workflows**. Open a project folder inside KDE Plasma. Give it a widget layout, a few terminal tabs and a review task. Switch projects while a build runs, then come back to the same shell.

[**Run the alpha**](#try-it-on-plasma) · [Project workspaces](docs/workspaces.md) · [Agent Center](docs/agents.md) · [Local MCP](#connect-an-ai-client-with-mcp) · [Screenshots](docs/preview.md) · [Build a widget](docs/widgets.md)

## Phase 2 in 39 seconds

https://github.com/user-attachments/assets/998cfcec-e920-4401-8768-179307a56bf2

Open **Iterator Lab**, review a Rust file, approve a local client's request to switch to the Dock and return to **Dataset Tools**. The recording and screenshots use real Aster controls in isolated Wayland sessions. A [test fixture](tests/wayland/model.py) supplies the sample model reply.

[Download the silent MP4](docs/media/phase-2-tour.mp4) · [Read the walkthrough](docs/preview.md#phase-2-tour) · [See the original desktop tour](#desktop-tour)

## What's new

- **Project workspaces** keep widgets, notes, terminal tabs and conversations together. The new folder browser stays inside Aster and uses the shell's theme.
- **Agent Center** maps a project offline. Choose a Planner, Reviewer or Debugger, attach the files you select and review the request before sending it to local Ollama.
- **Local MCP** lets a client ask Aster to open a control, switch projects or prepare a task. You approve each action. The bridge starts off.
- **Built-in help** opens with **F1**. The same [Aster guide](docs/aster-guide.md) accompanies local chat and agent requests.

| Project workspaces · Ctrl+Alt+W | Agent Center · Ctrl+Alt+A |
| --- | --- |
| [![Dataset tools is the current workspace, Embedding Lab is active and Inference server can be restored](docs/media/workspaces.png)](docs/media/workspaces.png) | [![A completed Reviewer task in Iterator Lab suggests two Rust assertions for empty and odd inputs](docs/media/agent-result.png)](docs/media/agent-result.png) |

| Review the prompt and attached code | Approve one local MCP request |
| --- | --- |
| [![Aster shows the Reviewer instructions, prompt and attached Rust source before the task runs](docs/media/agent-review.png)](docs/media/agent-review.png) | [![A time-limited request to change the panel to a Dock with an Approve once button](docs/media/mcp-approval.png)](docs/media/mcp-approval.png) |

## Try it on Plasma

**This is a development alpha.** Start it as a window in your existing Plasma Wayland session. Plasma still handles login and your main desktop. The optional nested session adds window management. You can try the desktop and project overview without installing an AI model.

### 1. Install dependencies

These commands target **Fedora 45 KDE on x86_64**. Development used Rust 1.100.1. The default window needs GTK 3.24, Wayland and the GTK 3 version of VTE. The command also includes librsvg for animated SVGs and libepoxy for graphics acceleration.

```bash
sudo dnf install git-core rust cargo gcc pkgconf-pkg-config gtk3-devel \
  vte291 wayland-devel librsvg2 libepoxy
```

### 2. Build and launch

Open a terminal in Plasma and run these commands as your regular user. If you already have Aster, [update your checkout](#update-or-remove) first.

```bash
git clone https://github.com/nchillsdale-source/Aster-Desktop.git
cd Aster-Desktop
scripts/build
./run --version
./run --project .
```

For a ZIP download, extract it and start at `scripts/build` in the folder containing [Cargo.toml](Cargo.toml). If the extractor dropped executable permissions, first run `chmod +x dev run aster-mcp scripts/{build,fetch-cosmic,launchers,nested-session,test-wayland}` in Bash.

The first build downloads the Rust crates pinned in `Cargo.lock` and writes `dist/aster-desktop`. The version check should print `Aster Desktop 0.2.0-alpha.1`. The final command opens the source folder as a project. Use `./run` on its own to resume your last workspace.

Press **F11** for fullscreen, **F12** for the terminal or **Super+A** to search apps. Applications open in Plasma. Press **F1** to read the [built-in Aster guide](docs/aster-guide.md) offline.

### 3. Try window management with COSMIC (optional)

Use the nested session to test app switching, minimize and restore, and **Hide when covered** against real app windows. From the project directory, run the following commands.

```bash
sudo dnf install cosmic-comp gtk-layer-shell glib2 dbus-daemon dbus-tools
./run --cosmic
```

COSMIC saves settings in its own profile. To open this checkout there, launch with `./run --cosmic --project .`. The [Fedora package helper](docs/development.md#local-compositor-packages) can keep the compositor and GTK Layer Shell in the project folder.

**Save your work before closing the nested window.** Its apps and terminals end with the session. The alpha supports one virtual display and native Wayland clients. XWayland is disabled. Apps run as your Linux user with access to your files. There is no standalone login session yet.

### Optional features

- **Local AI** uses `/usr/bin/curl` and a running [Ollama service](https://docs.ollama.com/linux) at `127.0.0.1:11434` for chat and agent tasks. Check the installed models with `ollama list`. The desktop and project overview work without a model. [Ollama setup and privacy](docs/usage.md#local-ai)
- **KDE recycle bin** uses `kioclient` to open the bin and `ktrash6` to restore files. If missing, install them with `sudo dnf install kde-cli-tools kf6-kio-core`.
- **Clickable launchers** can be generated with `scripts/launchers`. Open either shortcut in Dolphin. Rerun the script if you move the project.

## Explore a project

1. **Switch workspaces.** Press **Ctrl+Alt+W** and choose **Open folder** to add another project. Use **Ctrl+Alt+Left** or **Ctrl+Alt+Right** to cycle back. Press **F12** to open a terminal in the project folder.
2. **Inspect the folder.** Press **Ctrl+Alt+A** for [Agent Center](docs/agents.md) and choose **Project overview**. Aster lists likely languages, build files and entry points using names and metadata alone.
3. **Review code with a local model.** Open the **Workspace permissions** gear, enable **File previews** and save. Choose **New task → Reviewer** and select an Ollama model. For the Aster checkout, try “What happens when `sum_even` receives an empty slice?” Use **Add context**, find [iterator.rs](src/shell/tests/iterator.rs), check the preview for secrets and choose **Attach file**.
4. **Check what goes to the model.** Choose **Review task**, then **Run task**. Aster sends the reviewed text and [built-in guide](docs/aster-guide.md) to Ollama. Tasks run one at a time. You decide which edits to make and commands to run.

Each [workspace](docs/workspaces.md) keeps its own wallpaper, widgets, notes, Start preferences, pins, favorites, terminals, chat and tasks. Applications stay visible across projects and use your normal file permissions.

**File previews** and **Save AI history** start off. Saved prompts and replies are unencrypted and can include quoted source code. Aster never automatically attaches clipboard data, terminal output or notes. [Project context limits](docs/agent-context.md) · [Access and history](docs/workspaces.md#access-and-history)

### Connect an AI client with MCP

Press **Ctrl+Alt+M** and choose **Enable local MCP**. Use **Copy path** or **Copy JSON** to configure a local Model Context Protocol client. It launches `aster-mcp` over standard input and output. Use no arguments for Plasma or add `--nested` for COSMIC. Ask the client to call `aster_status` to check the connection.

Access starts off at each launch. Enabling it shares read-only status with processes under your Linux account. Workspace names and desktop requests have separate switches. Clients can ask to open a control, change the panel, switch projects or prepare a task. Each action needs **Approve once** within 30 seconds. An approved task draft still needs **Run task**.

This connection lets a client call Aster. It cannot read files, chat, clipboard or terminal output. A client may send results to its cloud provider. [Set up and verify a client](docs/mcp-clients.md) or read the [proposal for sending tasks from Aster to clients](docs/client-integrations.md).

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

## Desktop tour

https://github.com/user-attachments/assets/79a04f7a-cc1f-4179-8f11-582f35506cd7

*This 26-second Phase 1 recording uses a fixed example conversation. The terminal compiles [the Rust example](src/shell/tests/iterator.rs) and runs three tests.*

<details>
<summary>Watch the animated preview if the video player is unavailable</summary>

![Aster switches from a taskbar to a Dock, changes the wallpaper, filters apps, opens the assistant and checks a Rust function in the terminal](docs/media/phase-1/aster-preview.gif)

[Full-resolution MP4 at 60 fps](docs/media/phase-1/aster-tour.mp4) · [Text walkthrough](docs/preview.md#tour)

</details>

### From a question to a passing test

Ask the assistant how a Rust iterator handles an empty slice. Press **F12** to open the terminal, then **Ctrl+Shift+I** to bring the answer back alongside it. Run a command-line agent in one tab and your tests in another. Hide the terminal while they work, then bring it back with the same sessions running.

[![Aster with a two-tab terminal running three Rust tests alongside the assistant's explanation and table of expected results](docs/media/phase-1/workspace.png)](docs/media/phase-1/workspace.png)

Aster gives the desktop surface to **widgets only**. Put a resource monitor next to an experiment checklist. Save a useful widget as a reusable template. Open apps with **Super+A** and start typing.

| Full-width taskbar | Floating Dock |
| --- | --- |
| [![Dusk wallpaper with a clock, system monitor, note and labeled taskbar](docs/media/phase-1/taskbar.png)](docs/media/phase-1/taskbar.png) | [![Northlight wallpaper with an icon-only Dock centered at the bottom](docs/media/phase-1/canvas.png)](docs/media/phase-1/canvas.png) |
| Keep labels visible, auto-hide the bar or hide it when a window overlaps. | Choose the alignment, spacing, icon size, opacity and hover magnification. |

## Update or remove

Save your work and close Aster before changing versions. In a Git checkout, run `git pull --ff-only` on `main`. For a ZIP, extract the new version into a fresh directory. Run `scripts/build` again and verify with `./run --version`. Your Phase 1 setup appears under **Home**.

To remove Aster, disconnect any MCP clients and remove their Aster entries. Keep or delete this source folder as needed. Shared system packages remain installed. Your [settings, widgets, notes and saved AI history](docs/usage.md#files-and-limitations) stay in `~/.config/aster-desktop/` by default. Back up that directory before deleting it.

## Working on Aster

The shell uses Rust, GTK, VTE and Wayland. The [developer guide](docs/development.md) maps the source tree and explains how to run the isolated Wayland tests. The [usage guide](docs/usage.md) covers profiles, keyboard shortcuts and the local assistant.

## Repository guide

Each top-level folder has a file guide. Start with [the Rust source map](src/README.md) to find the code behind a desktop feature.

| Path | What it contains |
| --- | --- |
| [`assets/`](assets/README.md) | Visual styles, desktop artwork, keyboard bindings and bundled wallpapers. |
| [`docs/`](docs/README.md) | Setup and development guides, feature walkthroughs, screenshots and recordings. |
| [`examples/`](examples/README.md) | Editable widget templates and a sample animated SVG. |
| [`scripts/`](scripts/README.md) | Build tools, optional compositor setup, desktop launchers and test commands. |
| [`src/`](src/README.md) | Rust code for the Wayland shell, workspace tools, Agent Center and local MCP bridge. |
| [`tests/`](tests/README.md) | Private Wayland and model fixtures plus an optional live Ollama check. |
| [`.gitignore`](.gitignore) | Exclusions for local builds, generated launchers, logs and development notes. |
| [`Cargo.lock`](Cargo.lock) | Exact dependency versions and package checksums used by locked builds. |
| [`Cargo.toml`](Cargo.toml) | Rust package metadata, library dependencies and release build options. |
| [`LICENSE.txt`](LICENSE.txt) | GNU General Public License version 3 for Aster Desktop. |
| [`Preview.html`](Preview.html) | Offline gallery with 30 screenshots and two video tours. Open it in a browser from the extracted project. |
| [`README.md`](README.md) | Project goals, current status, installation and first steps. |
| [`aster-mcp`](aster-mcp) | Launches the local MCP adapter for a client using standard input and output. |
| [`dev`](dev) | Developer wrapper that resolves the GTK libraries for Cargo. |
| [`run`](run) | Start Aster in a Plasma window or in the nested COSMIC session. |

## License

Aster Desktop uses the [GNU General Public License v3.0](LICENSE.txt). The [COSMIC protocol definitions](src/windows/protocols/README.md) and [KWin test protocol](tests/wayland/vendor/README.md) retain their upstream notices.
