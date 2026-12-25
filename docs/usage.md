# Using Aster Desktop

[Back to the overview](../README.md) · [Build from source](development.md#run-and-rebuild) · [Screenshot gallery](preview.md)

After building Aster and setting up COSMIC, run this command from the project root to start the nested desktop.

```bash
./run --cosmic
```

For a clickable launcher, run `scripts/launchers` from the project root. Open **Aster Desktop (COSMIC)** in Dolphin and choose **Execute** if asked. Both shortcuts stay in the project folder.

| Mode | What you get |
| --- | --- |
| **Aster Desktop (COSMIC)** · `./run --cosmic` | A Wayland compositor in a window, with its own taskbar, running apps, window switching, minimize/restore, overlap detection and private shortcuts. |
| **Aster Desktop** · `./run` | A lighter Wayland window on Plasma. Applications open in KDE. Pins work here, and the panel responds to the embedded terminal. Aster does not inspect the host's other windows. Press **F11** to go fullscreen. |

Maximize the outer COSMIC window for more room. **Save work before quitting.** Closing Aster ends its terminals and active AI requests in every workspace. In COSMIC the power icon also stops the private compositor. Closing the outer window directly can end nested apps without a prompt. The two modes have separate profiles.

![Aster desktop with the full-width bar](media/phase-1/taskbar.png)

## Make it yours

- **Taskbar** — Right-click an empty part of the bar, click the sliders or press **Ctrl+Alt+P**. Choose **Taskbar** or **Dock**. In **Behavior**, select **Auto-hide** or **Hide when covered**, then move to the configured edge to bring it back. Each layout remembers its own look. [All settings](taskbar.md)
- **Start** — Click the Aster symbol. Pin apps to the bar, drag to reorder them, or click a star for Favorites. Right-click the Aster symbol to change the grid, density, accent, search position and launch behavior. [Start and Quick Launch](launcher.md)
- **Widgets** — Right-click blank wallpaper to open the library. Try **Create widget**, give it a name, and insert `{cpu}`, `{ram}` or `{time}`. Check **Save a reusable template**. Drag a widget by its header or clock face. The canvas contains no desktop icons. [Widget guide](widgets.md) · [Examples](../examples/templates.json)
- **Wallpaper** — Choose **Widgets → Change wallpaper → Northlight** or import an animated SVG with **Choose SVG…**. Try **Sync** and **Smooth motion between frames**. The live fps counter appears next to **Animated SVG**. [Playback and authoring](wallpapers.md)
- **Terminal** — Press **F12** or click Terminal. Use the gear for position, dimensions, background opacity, font and point size. Use **Ctrl+Shift+T** for a tab. Hiding the terminal keeps shells running. [Terminal controls](terminal.md)
- **Tray** — Calendar opens next to the clock. Hover labels stay above the calendar and other Aster popups. The clipboard offers searchable session history for text, file lists and small PNGs. Use Pause before copying secrets. The recycle bin previews the home volume, with **Open bin** for the full view and a confirmation before restoring an item. [Tray and privacy](tray.md)

![The same desktop with a floating Dock](media/phase-1/dock.png)

## Project workspaces

Choose **Projects → Open folder**, paste a local path or select **Browse…**, then **Open workspace**. To return, filter by name or path and press **Enter**. **Home** keeps your original desktop and has no project folder.

Each project has its own widgets, notes, wallpaper, Start settings, pins, favorites, terminal tabs, Assistant and agent tasks. **F12** opens a shell in the project folder on demand. Switching hides the drawer and keeps shells and AI work alive. Return and press **F12** to resume. Application windows stay visible across projects. A restart restores the workspace selection without restarting shells or jobs.

Use the gear beside a workspace to rename it or change access, then choose **Save changes**. Finish or stop AI work before changing permissions. To archive a project, also close its terminal tabs. Archiving discards unsaved conversations and results but leaves the project folder intact. Use **Show archived → Restore** to bring it back. [Workspace details](workspaces.md)

## Shortcuts

| Action | Keys |
| --- | --- |
| Search installed applications | **Super+A** or **Ctrl+Space**, then type, use the arrows and press **Enter** |
| Toggle the terminal | **F12** or **Ctrl + backtick** |
| Open project workspaces | **Ctrl+Alt+W** |
| Cycle through open workspaces and Home | **Ctrl+Alt+Left** or **Ctrl+Alt+Right** |
| Open Agent Center | **Ctrl+Alt+A** |
| Open Local MCP or review a request | **Ctrl+Alt+M** |
| Read the built-in Aster guide | **F1** |
| Toggle fullscreen in the Plasma preview | **F11** |
| Open taskbar settings | **Ctrl+Alt+P** |
| Toggle widgets | **Ctrl+Shift+W** |
| Open clipboard history | **Ctrl+Shift+V** |
| Open the assistant | **Ctrl+Shift+I** |
| Close the active popup | **Escape** |
| Toggle focused shortcut capture | **Ctrl+Alt+K** |

In COSMIC, **Super+A**, **F12** and **Ctrl+Alt** with **W**, **Left**, **Right**, **A** or **M** work even when a nested app has focus. The other shortcuts above need Aster focus. In a focused terminal, **Ctrl+Shift+W** closes a tab and **Ctrl+Shift+V** pastes.

Plasma or Yakuake can intercept **Super+A** or **F12** before the preview receives them. The alternate keys work when Aster has focus. In the normal KDE window, the keyboard icon also offers focused shortcut capture if the compositor permits it. Capture affects all compositor shortcuts while focused. The inner compositor cannot overrule bindings on the outer KDE window.

Use `./run --project "$HOME/Projects/My App"` to open a folder in the Plasma preview. It reuses a running window. Other options include `--workspaces`, `--agents`, `--local-mcp`, `--guide`, `--launcher`, `--terminal`, `--widgets`, `--assistant`, `--taskbar` and `--fullscreen`. You can bind these commands in KDE yourself. To launch a new nested session with a particular view, put `--cosmic` first, as in `./run --cosmic --agents`.

## Local AI

Chat and agent tasks use an optional Ollama service at `127.0.0.1:11434`. On Fedora install curl with `sudo dnf install curl` if `/usr/bin/curl` is missing, then follow the [Ollama Linux guide](https://docs.ollama.com/linux). Start `ollama serve` if needed. Run `ollama list` to see installed models. If empty, run `ollama pull MODEL` with a local model that fits your machine. Downloads can take several gigabytes. [Ollama CLI reference](https://docs.ollama.com/cli)

### Assistant

Press **Ctrl+Shift+I**, choose an installed model and press **Enter** to send a message up to 32 KiB with this workspace's recent chat. **Shift+Enter** adds a line. Use **Stop** to cancel or **Clear this chat** to forget the conversation. Drag the left edge, bottom edge or lower-left corner to resize the sidebar. The square button expands or restores it.

**Copy code** copies one block. The button beside **Assistant** copies the full Markdown reply. HTML, links and images are inert. Large or complex replies fall back to selectable plain text. [Formatted reply](media/phase-1/assistant.png)

### Agent Center

1. If you need source text, enable **File previews** in the project's settings first. It requires **Project overview**. Changing permissions clears pending reviews and attachments.
2. Press **Ctrl+Alt+A**. **Project overview** maps likely languages, entry points and filenames locally without reading file contents or requiring Ollama. Choose **Attach overview** to include it in a task.
3. In **New task**, choose Planner, Reviewer or Debugger and a local model. Enter a prompt up to 8 KiB. To include a file, choose **Add context**, inspect the preview for secrets, then **Attach file**. Each UTF-8 file can be up to 16 KiB. The overview counts toward the limit of three attachments and 32 KiB combined. [Project context limits](agent-context.md)
4. Choose **Review task → Run task**. Aster sends the reviewed snapshot independently of chat and other tasks. Agent Center runs one task at a time with up to six running or queued across workspaces. Replies are limited to 64 KiB. **Stop task** cancels a request. Reusing a task requires attaching files again.

### Access and history

New projects enable **Project overview** and **Local AI**. **File previews** and **Save AI history** start off. Every chat and task request includes the built-in guide, desktop mode and permission flags. Press **F1** to inspect these instructions. Aster never automatically attaches your clipboard, terminal output, notes or screenshots. It filters known remote model aliases. Actual inference and logging depend on the service. A suggested desktop button takes effect only when clicked. Neither AI tool runs commands or edits project files.

Each workspace keeps up to eight chat exchanges and twelve finished tasks in memory. Enabling **Save AI history** stores prompts and replies in local plaintext, including the current history. Raw attachments are excluded, but replies can quote them. Turning the setting off and saving clears stored copies while keeping the live session.

## Local MCP

For an external client, open **Agent Center → Local MCP → Enable local MCP**. Desktop access starts read-only and ends when you turn the switch off or quit Aster. Configure the client to run the absolute path to `aster-mcp` with no arguments for Plasma or `--nested` for COSMIC. Test with `aster_status`. The bridge uses a private Unix socket for your Linux account. The client may send results to a cloud provider.

**Share workspace names** and **Allow desktop requests** are separate permissions. Press **Ctrl+Alt+M** to review each navigation or change, then **Approve once** or **Decline** within 30 seconds. An approved task draft still needs local review and **Run task**. MCP cannot read files, chat, clipboard or terminal output. [Client setup and verification](mcp-clients.md)

## Files and limitations

The Plasma profile lives under `~/.config/aster-desktop/` and COSMIC under `~/.config/aster-desktop/nested/aster-desktop/`. Both respect `XDG_CONFIG_HOME`. Back up these folders before moving machines.

- The profile root holds Home, `workspaces.json` with folder paths and access settings, and shared panel, terminal appearance, drawer geometry, widget templates and Assistant size.
- Each `projects/<id>/` holds its own settings, notes, imported wallpaper copy and any saved `assistant-history.json` and `agent-history.json`. JSON files are unencrypted.

The nested desktop uses one virtual display, a private Wayland socket and its own D-Bus session. Applications still run as your Linux user with access to your normal files. XWayland is off. An X11-only program or one that insists on reusing its existing host process may not open inside COSMIC. Clipboard history is limited to what the compositor offers Aster. This prototype does not install a login session or replace Plasma.

For a fresh checkout, build with `scripts/build`, obtain the optional COSMIC dependencies with `scripts/fetch-cosmic` on Fedora and regenerate local launcher paths with `scripts/launchers`. See the [developer guide](development.md) for requirements, verification commands and architecture.
