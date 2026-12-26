# Using Aster Desktop

[Back to the overview](../README.md) · [Build from source](development.md#run-and-rebuild) · [Screenshot gallery](preview.md)

## Choose a session

| Start here | What to expect |
| --- | --- |
| **Aster Desktop** with `./run` | The quickest preview. Aster is a Wayland window in Plasma. Apps open in your current desktop. Press **F11** to fill the screen. |
| **Aster Desktop (Nested)** with `./run --nested` | A private [Aster compositor](compositor.md) in a window. Open multiple apps, drag them to the edges, switch windows, try a layout and test the panel’s hide behavior. Maximize the outer window for more room. |
| **Aster** at the login screen | The [optional Fedora login](packaging.md) owns the display, session lock and system shortcuts. Use an alternative desktop to install or update it. |
| **Lumen** with `./lumen` or `./lumen "$HOME/Downloads"` | Start the [file manager](lumen.md) by itself in your current Wayland session. |

Run `scripts/launchers` to create shortcuts to both previews and Lumen in the project folder. Recreate them after moving the checkout. **Save work before quitting**. Closing a nested compositor ends its apps. Exiting Aster ends all terminal tabs and active requests across projects.

[![Aster Desktop with the full-width taskbar](media/taskbar.png)](media/taskbar.png)

## Aster Settings

Open **Aster Settings** from Start, the sliders on the taskbar, Quick Launch, **Ctrl+Alt+S** or `./run --settings`. **Ctrl+F** focuses search. Try “terminal opacity”, “auto-hide”, “wallpaper” or “permissions”. Press Enter to open the first match. Escape cancels the current picker or clears a search first, then closes Settings.

[![Aster Settings on a Plasma preview](media/aster-settings.png)](media/aster-settings.png)

The [Settings guide](settings.md) maps all 28 pages to seven groups. Each page shows where the choice applies and whether you need to save, confirm or restart. Try **Desktop → Window management** for named layouts, **Apps & tools → App compatibility** for XWayland, **Projects & AI → Agent activity** for review history and undo, or **System → Updates & recovery** for safe startup.

## Desktop commands

Open Assistant with **Ctrl+Shift+I**. Choose **Actions**, select a phrase and edit it before submitting. Aster presents a confirmation with the concrete effects. Use **Desktop only** for local commands without a model. Prefix a command with `/aster` to prevent an unrecognized request becoming ordinary Ollama chat.

- “Open my website development workspace” selects a saved project by its display name.
- “Change my taskbar to a centered Dock” affects the panel across projects.
- “Open three terminal tabs in this project” creates new interactive shells. The limit per request is six.
- “Add a Git overview widget” displays [local Git metadata](widgets.md#git-overview) in an eligible project.
- “Switch my wallpaper to Northlight” selects a bundled preset.
- “Show me which agents are currently working” lists active Agent Center tasks across workspaces.

A request is one short line. Each approval applies once and Aster checks the workspace again before making the change. These commands stay out of chat history. **Agent task** transfers the text you are editing to Agent Center without sending it. See [client handoffs](client-integrations.md).

## Make it yours

- **Taskbar** — Right-click an empty part of the bar, open **Aster Settings → Taskbar & Dock** or press **Ctrl+Alt+P**. Choose **Taskbar** or **Dock**. In **Behavior**, select **Auto-hide** or **Hide when covered**, then move to the configured edge to bring it back. Each layout remembers its own look. [All settings](taskbar.md)
- **Start** — Click the Aster symbol. Pin apps to the bar, drag to reorder them, or click a star for Favorites. Right-click the Aster symbol to change the grid, density, accent, search position and launch behavior. [Start and Quick Launch](launcher.md)
- **Widgets** — Right-click blank wallpaper to open the library. Try **Create widget**, give it a name, and insert `{cpu}`, `{ram}` or `{time}`. Check **Save a reusable template**. Drag a widget by its header or clock face. The canvas contains no desktop icons. [Widget guide](widgets.md) · [Examples](../examples/templates.json)
- **Wallpaper** — Choose **Widgets → Change wallpaper → Northlight** or import an animated SVG with **Choose SVG…**. Try **Sync** and **Smooth motion between frames**. The live fps counter appears next to **Animated SVG**. [Playback and authoring](wallpapers.md)
- **Terminal** — Press **F12** or click Terminal. Use the gear for position, dimensions, background opacity, font and point size. Use **Ctrl+Shift+T** for a tab. Hiding the terminal keeps shells running. [Terminal controls](terminal.md)
- **Tray** — Calendar opens next to the clock. Hover labels stay above the calendar and other Aster popups. The clipboard offers searchable session history for text, file lists and small PNGs. Use Pause before copying secrets. The recycle bin previews the home volume, with **Open bin** for the full home-volume list in Lumen and a confirmation before restoring an item. [Tray and privacy](tray.md)

![The same desktop with a floating Dock](media/dock.png)

## Project workspaces

Choose **Projects → Open folder**, paste a local path or select **Browse…**, then **Open workspace**. To return, filter by name or path and press **Enter**. **Home** keeps your original desktop and has no project folder.

Each project has its own widgets, notes, wallpaper, Start settings, pins, favorites, terminal tabs, Assistant and agent tasks. **F12** opens a shell in the project folder on demand. Switching hides the drawer and keeps shells and AI work alive. Return and press **F12** to resume. Application windows stay visible across projects. A restart restores the workspace selection without restarting shells or jobs.

Use the gear beside a workspace to rename it or change access, then choose **Save changes**. Finish or stop AI work before changing permissions. To archive a project, also close its terminal tabs. Archiving discards unsaved conversations and results but leaves the project folder intact. Use **Show archived → Restore** to bring it back. [Workspace details](workspaces.md)

## Shortcuts

**Super** is the Windows or Meta key. The keyboard button in the tray shows current shortcuts. Press **Ctrl+Alt+S** and search for **shortcuts** to look them up by action or chord.

| Action | Keys |
| --- | --- |
| Search installed apps | **Super+A**, or **Ctrl+Space** with Aster focused. Type a name, use the arrows and press **Enter**. |
| Search commands, settings, projects, windows and apps | **Super+Shift+P** or **Ctrl+Shift+P** |
| Open Lumen | **Super+E** or **Ctrl+Alt+E** |
| Toggle the terminal drawer | **F12** or **Ctrl + backtick** |
| Open Project Workspaces | **Ctrl+Alt+W** |
| Cycle through open projects and Home | **Ctrl+Alt+Left** or **Ctrl+Alt+Right** |
| Aster Settings | **Ctrl+Alt+S** |
| Open Agent Center | **Ctrl+Alt+A** |
| Open Local MCP or review a request | **Ctrl+Alt+M** |
| System and notifications | **Ctrl+Alt+N** |
| Window overview and switcher | **Super+Tab**, **Alt+Tab** or **Alt+Shift+Tab** |
| Move or maximize an app in Aster | **Super+Shift+Arrow** or **Super+M** |
| Position an Aster tool window | **Super+Arrow** |
| Open the desktop guide | **F1** |
| Toggle full screen in the Plasma preview | **F11** |
| Open taskbar settings | **Ctrl+Alt+P** |
| Toggle Widgets | **Ctrl+Shift+W** |
| Open clipboard history | **Ctrl+Shift+V** |
| Open Assistant | **Ctrl+Shift+I** |
| Dismiss the active popup | **Escape** |
| Toggle focused shortcut capture in the preview | **Ctrl+Alt+K** |
| Lock or open session controls in the dedicated login | **Super+L** or **Ctrl+Alt+Delete** |
| Request a screenshot in the dedicated login | **Print Screen** |

In the nested desktop and login, [compositor shortcuts](../assets/shortcuts.ron) can work while an app is focused. Others require Aster focus. Inside a terminal, **Ctrl+Shift+W** closes a tab and **Ctrl+Shift+V** pastes. In Plasma, the host desktop or Yakuake can intercept a shortcut. Use the alternate keys or panel buttons. Shortcut capture depends on the host compositor and applies only while focused.

Use `./run --project "$HOME/Projects/My App"` to open a folder in the Plasma preview. A running preview receives the request. Use `./run --help` for entry points. To launch a new nested session at a particular view, put `--nested` first, as in `./run --nested --agents`.

## Local AI

Chat and agent tasks use an optional Ollama service at `127.0.0.1:11434`. On Fedora install curl with `sudo dnf install curl` if `/usr/bin/curl` is missing, then follow the [Ollama Linux guide](https://docs.ollama.com/linux). Start `ollama serve` if needed. Run `ollama list` to see installed models. If empty, run `ollama pull MODEL` with a local model that fits your machine. Downloads can take several gigabytes. [Ollama CLI reference](https://docs.ollama.com/cli)

### Local model context

**Aster Settings → Projects & AI → Workspace & AI → Ollama context** sets the space available for the guide, your input and the model’s reply. The same choice applies to Assistant and Agent Center in that workspace. Turn on **Local AI** to change it, then choose **Save changes**.

[![The Ollama context selector in Workspace and AI with 16K tokens selected](media/workspace-context.png)](media/workspace-context.png)

Start at **8K tokens**. For longer conversations or more code, try **16K tokens** or **32K tokens** if your model and machine can handle them. A larger window can use more memory. Choose **Server default** to use Ollama’s configuration, for example when you already run a model with a larger window. This setting leaves the service configuration and other clients alone.

Aster asks Ollama to reject oversized inputs so the guide or an attachment does not silently disappear. If you see a context error, choose a larger limit or shorten the request. In Assistant, **Agent task** can start a separate task without the previous chat. If you prefer to clear the chat, copy your draft first. Clearing removes it too. In Agent Center, **Reuse task** copies the prompt. Reattach the files you need and review them again. Aster never resends a failed request automatically.

The file size limits and token limits measure different things. Even a file within the attachment limit can use too much space for a particular model. [Ollama context length](https://docs.ollama.com/context-length) explains the trade-off.

### Assistant

Press **Ctrl+Shift+I**, choose an installed model and press **Enter** to send a message up to 32 KiB with this workspace's recent chat. **Shift+Enter** adds a line. Use **Stop** to cancel or **Clear this chat** to forget the conversation. Drag the left edge, bottom edge or lower-left corner to resize the sidebar. The square button expands or restores it.

**Copy code** copies one block. The button beside **Assistant** copies the full Markdown reply. HTML, links and images are inert. Large or complex replies fall back to selectable plain text. [Formatted reply](media/assistant.png)

### Agent Center

1. If you need source text, enable **File previews** in the project's settings first. It requires **Project overview**. Changing permissions clears pending reviews and attachments.
2. Press **Ctrl+Alt+A**. **Project overview** maps likely languages, entry points and filenames locally without reading file contents or requiring Ollama. Choose **Attach overview** to include it in a task.
3. In **New task**, choose Planner, Reviewer or Debugger and a local model. Enter a prompt up to 8 KiB. To include a file, choose **Add context**, inspect the preview for secrets, then **Attach file**. Each UTF-8 file can be up to 16 KiB. The overview counts toward the limit of three attachments and 32 KiB combined. [Project context limits](agent-context.md)
4. Choose **Review task → Run task**. Aster sends the reviewed snapshot independently of chat and other tasks. Agent Center runs one task at a time with up to six running or queued across workspaces. Replies are limited to 64 KiB. **Stop task** cancels a request. Reusing a task requires attaching files again.

### Access and history

New projects enable **Project overview** and **Local AI**. **File previews**, **External AI clients** and **Save AI history** start off. Every chat and task request includes the built-in guide, desktop mode and permission flags. Press **F1** to inspect these instructions. Aster never automatically attaches your clipboard, terminal output, notes or screenshots. It filters known remote model aliases. Actual inference and logging depend on the service. A suggested desktop button takes effect only when clicked. Neither AI tool runs commands or edits project files.

Each workspace keeps up to eight chat exchanges and twelve finished tasks in memory. Enabling **Save AI history** stores prompts and replies in local plaintext, including the current history. Raw attachments are excluded, but replies can quote them. Turning the setting off and saving clears stored copies while keeping the live session.

### Approvals and recovery

**Project actions** lets you review a proposed file change or a supported check before it runs. Review the relative path, changed text or command and the current project. **Activity** records decisions in memory and can stop running work. The last four eligible edits can be undone if the file still matches the approved result. Review the [limits and prerequisites](agents.md#project-actions).

## Local MCP

Press **Ctrl+Alt+M**, enable **Local MCP** and configure a local client to start `./aster-mcp` over stdio. Add `--nested` for the nested profile. The bridge starts read-only. Sharing names and allowing requests are independent choices. Changes need approval in Aster. Task and calendar requests create drafts for you to review. The bridge never gives a client a shell prompt or arbitrary file access.

See [client setup and the 13 tools](mcp-clients.md). Sending a task in the other direction uses Aster’s separate [client integrations](client-integrations.md). A local connection cannot prevent a client from sending data to its own provider.

## Files and limitations

The regular preview and dedicated login share `~/.config/aster-desktop/`. The nested desktop stores its profile under `~/.config/aster-desktop/nested/aster-desktop/`. Both respect `XDG_CONFIG_HOME`. Back up these folders before moving machines.

- The profile root holds Home, `workspaces.json` with folder paths and access settings, and shared panel, terminal appearance, drawer geometry, widget templates and Assistant size.
- Each `projects/<id>/` holds its own settings, notes, imported wallpaper copy and any saved `assistant-history.json` and `agent-history.json`. JSON files are unencrypted.

The nested compositor has a private display and D-Bus session. Programs still run as your Linux user. File operations and supported computer controls can affect your usual files and devices. Enable [XWayland](windows.md#older-x11-applications) only for trusted legacy applications. For a temporary profile, see [safe mode](updates.md#safe-mode).
