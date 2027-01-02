# Using Aster Desktop

[Back to the overview](../README.md) · [Build from source](development.md#run-and-rebuild) · [Screenshot gallery](preview.md)

Start with the [Beta 1 RC 1 release files](packaging.md#release-files) and [signature checks](updates.md#verify-the-beta-1-candidate), or jump to [keyboard shortcuts](#shortcuts). If you already use Aster, read the [upgrade notes](releases.md#beta-1-rc-1).

## Choose a session

| Start here | What to expect |
| --- | --- |
| **Aster Desktop** with `./run` | The quickest preview. Aster is a Wayland window in Plasma. Apps open in your current desktop. Press **F11** to fill the screen. |
| **Aster Desktop (Nested)** with `./run --nested` | A private [Aster compositor](compositor.md) in a window. Open multiple apps, drag them to the edges, switch windows, try a layout and test the panel’s hide behavior. Maximize the outer window for more room. |
| **Aster** at the login screen | The [optional Fedora login](packaging.md) owns the display, session lock and system shortcuts. Use an alternative desktop to install or update it. |
| **Lumen** with `./lumen` or `./lumen "$HOME/Downloads"` | Start the [file manager](lumen.md) by itself in your current Wayland session. |

Run `scripts/launchers` to create shortcuts to both previews and Lumen in the project folder. Recreate them after moving the checkout. **Save work before quitting**. Closing a nested compositor ends its apps. Exiting Aster ends all terminal tabs and active requests across projects.

[![Aster Desktop with the full-width taskbar](media/taskbar.png)](media/taskbar.png)

## First launch and help

On the first normal desktop launch with a new profile, **Quick Setup** previews the Taskbar and Dock. Choose a screen edge, clock format, wallpaper and motion preference. **Finish** applies your edits. **Skip** keeps your current settings. To revisit these choices, open **Aster Settings → System → Help & Setup** or run `./run --setup`. Existing profiles, Safe Mode and direct tool launches skip the automatic prompt.

The desktop is for widgets. Right-click empty wallpaper or press **Menu** or **Shift+F10** with the desktop focused. Choose **Lumen**, **Terminal**, **Project Workspaces**, **Widgets**, **Wallpaper**, **Desktop Effects**, **Aster Settings** or **Aster User Guide**. Use **↑** and **↓** to move, **Enter** to open or **Esc** to dismiss. Clicking the desktop leaves movable tools open.

Press **F1** in the Aster shell or run `./run --guide` for the [offline guide](aster-guide.md). **Ctrl+F** searches whole topics by name or shortcut. Try “HDR10”, “fractional scaling”, “Startup Insights”, “recording” or “Super+A”. In Lumen, **F1** opens its own [keyboard reference](lumen.md#keyboard-reference).

## Aster Settings

Open **Aster Settings** from Start, the sliders on the taskbar, **Quick Launcher**, **Ctrl+Alt+S** or `./run --settings`. **Ctrl+F** focuses search. Try “terminal opacity”, “thumbnails”, “auto-hide”, “wallpaper” or “permissions”. Press Enter to open the first match. Escape cancels the current picker or clears a search first, then closes Settings.

[![Settings lists categories and pages in alphabetical order](media/settings-alphabetical.png)](media/settings-alphabetical.png)

The [Settings guide](settings.md#where-things-live) maps the searchable pages to seven groups. Try **Desktop → Desktop Effects** for window motion, **Apps & Tools → Lumen** for file views, **Projects & AI → AI Tools** for troubleshooting and handoff or **System → Updates & Recovery** for safe startup.

Open **Apps & Tools → [Startup Insights](startup.md#startup-insights)** to inspect running processes or opt in to comparing memory at sign-in. [Startup Manager](startup.md) controls apps for all normal Aster logins. **Projects & AI → Project Apps** offers separate, reviewed reopening for the active workspace.

## Set up a display

In a normal Aster login, open **Settings → Devices → Displays**. Select a screen and try one change at a time.

- For [fractional scaling](displays.md#change-the-layout), choose a preset or type a percentage such as `137.5` in **Exact scale (%)**.
- For [SDR color](displays.md#color-and-brightness), choose **Built-in**, **sRGB** where available, or **Choose ICC…** to import a compatible monitor profile.
- For [HDR10](displays.md#calibrate-hdr), move Settings to the selected screen and switch on **High dynamic range (HDR)** under **Color & HDR**. Adjust **HDR peak brightness** for your monitor and **SDR white** for standard apps.

Choose **Apply**. If the picture looks right on every screen, select **Keep Changes** within 15 seconds. Press **Esc** or wait for the timeout to revert.

## Try a new look

1. Open **Settings → Desktop → Theme Studio**. Preview **Orchid** and adjust the accent. Choose **Apply** to use the design across workspaces, or **Revert** to discard the draft. [Glass and window controls](appearance.md) are on the same page.
2. Under **Desktop → Wallpaper**, choose **Workspace default** or a specific display, then select **Breakwater**. Choose **Local time** or try **Sunset**. Use **Use default** to remove a [display override](wallpapers.md#choose-a-display).
3. Open **Desktop Effects → Switching**. Choose separate styles for **Workspace** and **Alt+Tab**. Try **Ctrl+Alt+Left/Right** with two projects and **Alt+Tab** with two windows in an Aster session. Set either style to **Off** for an immediate switch.

## Capture the desktop

In an Aster login, **Print Screen** opens [Screen Capture](portals.md). Choose a screen, area or window. Select **PiP** to keep a [live region](portals.md#picture-in-picture) visible. Use [Highlight, Redact or Extract Text](studio-images.md) in screenshot review.

Select **Record Video**. Sound is off by default. Open [Audio & Replay](studio-recording.md) for a microphone, desktop sound, hardware encoding or instant replay. [Set the quality, scale and frame rate](portals.md#record-a-video) before you start. For fine text, try **High detail** and **100%**. Choose defaults under **Connections → Screen Sharing**. Press **Print Screen** again or use the stop button on the panel to stop. Recordings go to **Videos → Screencasts**. For a replay, choose whether to keep it. [Trim or Export GIF](studio-clips.md) makes a separate copy.

## Browse files with Lumen

Use **Ctrl+J** to see [all transfers](transfers.md) across Lumen windows. Manage file conflicts, inspect speed and progress, and review unfinished copies in **Files**. Switch to **Browser** for [opt-in download management](downloads.md).

Press **Super+E** or **Ctrl+Alt+E** to open the current project folder or Home. **Ctrl+1** through **Ctrl+5** select **Details**, **Icons**, **Compact**, **Tiles** and **Gallery** in order. Lumen remembers your choice for each folder. Choose [View Options…](lumen.md#choose-a-file-view) in the **F10** menu to change size and spacing for each layout.

Use **Ctrl+G** in Lumen or in the palette’s Files category to combine date, type, size, drive and project filters. Save the search in Lumen to rerun it against current files. Find **saved searches** in Settings to manage the list.

Want **Show in folder** in Brave to select a download in Lumen? In your Aster login, open **Settings → Apps & Tools → Default Apps → File Manager** and select Lumen. If another app keeps responding, see [how folder requests work](default-apps.md#show-in-folder).

Use **F9** for [Places](lumen.md#resize-the-places-sidebar) and **F4** for Preview. Drag each divider to set its width. Lumen remembers both widths when you reopen it. Under **Devices**, mounted local drives show free space and capacity.

Drag from empty space to [select multiple files](lumen.md#select-multiple-files). To mark up a picture, select it, click **Open Larger Preview** on the image and choose [Edit → Draw](lumen.md#edit-an-image). Use **Ctrl+Z** to undo a stroke and **Save As…** to make a copy.

Press **F8** for [File Tools](lumen.md#file-tools). Try **F3** to split the window, open a destination and press **F6** to return to the source. Select files, then choose **F8 → Copy to Other Pane**. To gather items from several folders, press **Ctrl+Shift+A** in each and **Ctrl+Shift+S** at the destination to open the File Shelf.

**Show File Thumbnails** is on by default. Lumen uses installed local decoders for visible images, video frames, first PDF pages and embedded audio covers. Files without a supported preview keep their usual icons. Change the setting in **Aster Settings → Apps & Tools → Lumen** or **F10 → Show File Thumbnails** in Lumen. This setting is independent of Agent Center’s **File Previews** permission. [Thumbnail limits and required helpers](lumen.md#show-file-thumbnails)

## Desktop commands

Open Assistant with **Ctrl+Shift+I**. Choose **Actions**, select a phrase and edit it before submitting. Aster presents a confirmation with the concrete effects. Use **Desktop Only** for local commands without a model. Prefix a command with `/aster` to prevent an unrecognized request becoming ordinary Ollama chat.

- “Open my website development workspace” selects a saved project by its display name.
- “Change my taskbar to a centered Dock” affects the panel across projects.
- “Open three terminal tabs in this project” creates new interactive shells. The limit per request is six.
- “Add a Git overview widget” displays [local Git metadata](widgets.md#git-overview) in an eligible project.
- “Switch my wallpaper to Northlight” selects a bundled preset.
- “Show me which agents are currently working” lists active Agent Center tasks across workspaces.

A request is one short line. Each approval applies once and Aster checks the workspace again before making the change. These commands stay out of chat history. **Agent Task** transfers the text you are editing to Agent Center without sending it. See [client handoffs](client-integrations.md).

## Make it yours

- **Taskbar** — Right-click an empty part of the bar, open **Aster Settings → Desktop → Taskbar & Dock** or press **Ctrl+Alt+P**. Choose **Taskbar** or **Dock**. In **Behavior**, select **Auto-Hide** or **Hide When Covered**, then move to the configured edge to bring it back. Try **Dock → Magnify on Hover → Wave**. Each layout remembers its own look and hide animation. In `./run`, [Show Launched Apps](taskbar.md#apps-in-the-plasma-preview) is on by default. Use Plasma to switch host windows, or launch apps inside `./run --nested` for Aster window controls. [Taskbar settings](taskbar.md)
- **Start** — Click the Aster symbol. Browse by app type with **Categories** or by first letter with **A–Z**. Pin apps to the bar, drag to reorder them, or click a star for Favorites. Right-click the Aster symbol to choose the opening view, grid, density, accent, search position and launch behavior. [Start Menu and Quick Launcher](launcher.md)
- **Power** — Open **Start → Power** in an Aster login to lock, suspend, sign out, restart or shut down. **Lock Now** acts immediately. For the other actions, choose **Back** to cancel or confirm to continue. To hide the button in this workspace, uncheck **Show Power Button** in [Start Menu settings](launcher.md#personalize-start).
- **Widgets** — Right-click blank wallpaper and choose **Widgets**. Pick [Calculator](widgets.md#calculator), Checklist, Focus Timer or Unit Converter, or choose **Create Widget** to make a custom card. Give the custom card a name and insert `{cpu}`, `{ram}` or `{time}`. Check **Save a Reusable Template**. Drag a widget by its header or clock face. Use **Widget Placement → Snap to Grid** to [align widgets](widgets.md#align-widgets). [Widget guide](widgets.md) · [Examples](../examples/templates.json)
- **Lock Screen** — Open **Aster Settings → Desktop → Lock Screen** to change the background or keyboard layout indicator for the next lock. [Fingerprint prompts and unlocking](lock-screen.md)
- **Wallpaper** — Right-click blank wallpaper and choose **Wallpaper**. Pick **Northlight** or import an animated SVG with **Choose SVG…**. Try **Sync** and **Smooth Motion Between Frames**. The live fps counter appears next to **Animated SVG**. [Playback and authoring](wallpapers.md)
- **Windows** — Open [Desktop Effects](windows.md#desktop-effects) to adjust wobble, drag opacity and minimize or maximize animations. The windowed preview animates built-in Aster tools. Try `./run --nested` to see the effects on applications too.
- **Terminal** — Press **F12**. An attached drawer has tabs below the shell. Drag empty space in the tab strip down to detach it or back to the top edge to reattach. The sliders open font, size, opacity and position controls. Hiding the drawer keeps shells running. [Terminal controls](terminal.md)
- **Tray** — Calendar opens next to the clock. Hover labels stay above the calendar and other Aster popups. The clipboard offers searchable session history for text, file lists and small PNGs. Use **Pause** before copying secrets. Right-click the Recycle Bin to restore items, choose **Open Bin** to browse in Lumen or choose **Empty Recycle Bin…**. Confirming permanently removes the entire home bin. [Tray and privacy](tray.md)

![The same desktop with a floating Dock](media/dock.png)

## Project Workspaces

Press **Super+Shift+Space** for [Aster Canvas](canvas.md). Open a desktop, drag a window to another project or focus its row and press **Ctrl+M**. [Alt+Tab](carousel.md) switches among recent windows in the current project and shared windows.

Choose **Projects → Open Folder**, paste a local path or select **Browse…**, then **Open Workspace**. To return, filter by name or path and press **Enter**. **Home** keeps your original desktop and has no project folder.

Each project has its own widgets, notes, wallpaper, Start settings, pins, favorites, terminal tabs, Assistant and agent tasks. **F12** opens a shell in the project folder on demand. Switching hides the drawer and keeps shells and AI work alive. Return and press **F12** to resume. [Project Apps](workspaces.md#project-apps) lets you assign or share windows in managed sessions. Press **Super+Tab**, select a window and press **Ctrl+M** to [move or share it](overview.md#move-a-window-between-projects). Each workspace remembers its [Snap Zones](windows.md#snap-zones) and [saved layouts](windows.md#save-and-restore-a-layout). [Session Handoff](workspaces.md#session-handoff) can show a saved next step when you return. Restarting Aster restores the workspace selection without restarting shells or jobs.

Use the gear beside a workspace to rename it or change access, then choose **Save Changes**. Finish or stop AI work before changing permissions. To archive a project, also close its terminal tabs. Archiving discards unsaved conversations and results but leaves the project folder intact. Use **Show Archived → Restore** to bring it back. [Workspace details](workspaces.md)

## Shortcuts

**Super** is the Windows or Meta key. The keyboard button in the tray shows current shortcuts. Press **Ctrl+Alt+S** and search for **Win+A** to choose between **Command Palette** and **Quick Launcher** under **Keyboard Shortcuts**.

| Action | Keys |
| --- | --- |
| Search the [Command Palette](launcher.md#command-palette) | **Super+A** by default, **Super+Shift+P** in a managed session or **Ctrl+Shift+P** in Aster |
| [Find files and drives](launcher.md#find-files-and-drives) in the Command Palette | **Ctrl+F** opens Files. **Shift+Enter** shows a result in Lumen. **F5** refreshes the index. |
| Filter files by date, type, size, drive and project | **Ctrl+G** in Files or Lumen |
| Search installed apps in Quick Launcher | **Ctrl+Space** with Aster focused. Type a name, use the arrows and press **Enter**. |
| Open the desktop menu | **Menu** or **Shift+F10** on the desktop |
| Open Lumen | **Super+E** or **Ctrl+Alt+E** |
| Open [Transfer Manager](transfers.md) | **Super+Shift+J** or **Ctrl+J** in Lumen |
| Switch between Files and [Browser Downloads](downloads.md) in Transfer Manager | **Ctrl+Tab** or **Ctrl+1** and **Ctrl+2** |
| Open [Aster Canvas](canvas.md) | **Super+Shift+Space** |
| Toggle the terminal drawer | **F12** or **Ctrl + backtick** |
| Attach or detach the drawer | **Ctrl+Shift+D** in the drawer |
| New tab or terminal settings | **Ctrl+Shift+T** or **Ctrl+Shift+,** in the drawer |
| Open Project Workspaces | **Ctrl+Alt+W** |
| Cycle through open projects and Home | **Ctrl+Alt+Left** or **Ctrl+Alt+Right** |
| Aster Settings | **Ctrl+Alt+S** |
| Open Agent Center | **Ctrl+Alt+A** |
| [Prepare a report for review](bug-report.md) | **Ctrl+Alt+B** |
| [Paste an error from any app](agents.md#troubleshoot-an-error) into a Debugger draft | **Ctrl+Alt+J**, then paste |
| [Troubleshoot selected terminal output](terminal.md#troubleshoot-terminal) | **Ctrl+Shift+J** in the drawer |
| Open Local MCP or review a request | **Ctrl+Alt+M** |
| Notifications | **Ctrl+Alt+N** or the bell in the tray |
| [System Monitor and Tasks](tray.md#system-monitor) | Monitor icon in the tray, or **Ctrl+Alt+S** and search for **system info** |
| Move or share the selected window in [Overview](overview.md) | **Super+Tab**, then **Ctrl+M** to choose a workspace or share it |
| Window Overview and window switching | **Super+Tab**, **Alt+Tab** or **Alt+Shift+Tab** |
| Move or maximize an app in Aster | **Super+Shift+Arrow** or **Super+M** |
| Edit [Snap Zones](windows.md#snap-zones) or switch layouts | **Super+Z** or **Super+Alt+Z** |
| Move the focused window into a zone | **Super+Alt+1** through **9** or **Shift** while dragging |
| Open [Window Tools](windows.md#window-tools) for grouping, tabs or pins | **Super+Alt+W** |
| Previous or next window tab | **Super+Alt+Left** or **Super+Alt+Right** |
| Toggle Always on Top | **Super+Ctrl+T** |
| Undo a window arrangement | **Super+Ctrl+Z** |
| Compare or restore [Desktop Time Machine](time-machine.md) checkpoints | **Super+Shift+T** |
| Start or end [Presentation Mode](presentation-mode.md) | **Ctrl+Alt+H** |
| Open [Audio Profiles](audio-profiles.md) | **Ctrl+Alt+U** |
| Open [Display Profiles](display-profiles.md) | **Ctrl+Alt+D** |
| Toggle [Gaming Mode](gaming.md) or the performance overlay | **Super+Shift+G** or **Super+Shift+O** |
| Tile an Aster tool left or right, or restore its layout | **Super+Left**, **Super+Right** or **Super+Down** |
| Minimize, maximize or close an Aster tool | **Alt+F9**, **Alt+F10** or **Alt+F4** |
| Open the Aster User Guide or Lumen help | **F1** in the corresponding window |
| Toggle full screen in the Plasma preview | **F11** |
| Open Taskbar Settings | **Ctrl+Alt+P** |
| Toggle Widgets | **Ctrl+Shift+W** |
| Open Clipboard History | **Ctrl+Shift+V** |
| Open Assistant | **Ctrl+Shift+I** |
| Dismiss the active popup | **Escape** |
| Toggle focused shortcut capture in the preview | **Ctrl+Alt+K** |
| Lock or open session controls in the dedicated login | **Super+L** or **Ctrl+Alt+Delete** |
| [Take a screenshot or record video](portals.md) in an Aster login | **Print Screen** opens the chooser or stops an active recording |

In the nested desktop and login, [compositor shortcuts](../assets/shortcuts.ron) such as **Ctrl+Alt+J** work from managed apps. For a host app outside Aster, copy the error, switch to Aster and press **Ctrl+Alt+J**, or run `./run --troubleshoot` and paste. In the drawer, **Ctrl+Shift+W** closes a tab and **Ctrl+Shift+V** pastes. In Plasma, the host desktop or Yakuake can intercept a shortcut. Use the alternate keys or panel buttons. Shortcut capture depends on the host compositor and applies only while focused.

Use `./run --project "$HOME/Projects/My App"` to open a folder in the Plasma preview. A running preview receives the request. Use `./run --help` for entry points. To launch a new nested session at a particular view, put `--nested` first, as in `./run --nested --agents`.

## Local AI

For local chat and agent tasks, Aster connects to an optional Ollama service at `127.0.0.1:11434`. On Fedora install curl with `sudo dnf install curl` if `/usr/bin/curl` is missing, then follow the [Ollama Linux guide](https://docs.ollama.com/linux). Start `ollama serve` if needed. Run `ollama list` to see installed models. If empty, run `ollama pull MODEL` with a local model that fits your machine. Downloads can take several gigabytes. [Ollama CLI reference](https://docs.ollama.com/cli)

Open **Aster Settings → Projects & AI → AI Tools** for [error troubleshooting](agents.md#troubleshoot-an-error), [Model Monitor](#model-monitor), [Session Handoff](workspaces.md#session-handoff) and the link to [project search permissions](agent-context.md#search-project-files). Handoff and project search work without Ollama.

### Model Monitor

With **Local AI** enabled, choose **AI Tools → Open Model Monitor**, find **Model Monitor** in the command palette or run `./run --model-monitor`. The monitor asks Ollama for up to 32 models currently loaded on this computer. Other apps can load models too. An installed model may be absent until you use it.

| Reading | How to interpret it |
| --- | --- |
| Loaded Size and GPU Memory | Total loaded size and the share Ollama reports in video memory. These allocations do not measure GPU activity. |
| Outside VRAM (est.) | Loaded size minus GPU memory when both readings are usable. Use System Monitor to inspect process memory. |
| Context Length | The loaded model’s token window when Ollama reports it. |
| tokens/s | Generation speed from the last completed Aster reply for this model in this workspace. It excludes loading and prompt processing. **No speed sample** means there is no usable timing in memory. |

Choose **Refresh** for a new reading or enable **Refresh Model Monitor every 10 seconds while active** in **AI Tools**. Periodic checks pause when minimized. Refresh sends no prompt and loads no model. If the service is unavailable, check that Ollama is running and retry. For the API details see [Local AI connections](research.md#local-ai-connections).

### Local model context

**Aster Settings → Projects & AI → Workspace & AI → Ollama Context** sets the space available for the guide, your input and the model’s reply. The same choice applies to Assistant and Agent Center in that workspace. Turn on **Local AI** to change it, then choose **Save Changes**.

[![The Ollama context selector in Workspace and AI with 16K tokens selected](media/workspace-context.png)](media/workspace-context.png)

Start at **8K tokens**. This uses the [quick reference](assistant-reference.md) so more space remains for your question. **F1 → AI Instructions** shows which desktop instructions local chat receives. Other sizes include the [full guide](aster-guide.md). For longer conversations or more code, try **16K tokens** or **32K tokens** if your model and machine can handle them. A larger window can use more memory. Choose **Server Default** to use Ollama’s configuration, for example when you already run a model with a larger window. This setting leaves the service configuration and other clients alone.

Aster asks Ollama to reject oversized inputs so the guide or an attachment does not silently disappear. If you see a context error, choose a larger limit or shorten the request. In Assistant, **Agent Task** can start a separate task without the previous chat. If you prefer to clear the chat, copy your draft first. Clearing removes it too. In Agent Center, **Reuse Task** copies the prompt. Reattach the files you need and review them again. Aster never resends a failed request automatically.

The file size limits and token limits measure different things. Even a file within the attachment limit can use too much space for a particular model. [Ollama context length](https://docs.ollama.com/context-length) explains the trade-off.

### Assistant

Press **Ctrl+Shift+I**, choose an installed model and press **Enter** to send a message up to 32 KiB with this workspace's recent chat. **Shift+Enter** adds a line. Use **Stop** to cancel or **Clear This Chat** to forget the conversation. Drag the title bar to move Assistant, or an edge or corner to resize it.

**Copy Code** copies one block. The button beside **Assistant** copies the full Markdown reply. HTML, links and images are inert. Large or complex replies fall back to selectable plain text. [Formatted reply](media/assistant.png)

### Suggested desktop buttons

Press **F1** to open the offline **Aster User Guide**. **Ctrl+F** searches the guide. **AI Instructions** shows what Aster tells local models about the current desktop mode, workspace type and permissions, including **Search Project Files**. It lists the fixed actions a local reply can suggest. Here are the navigation buttons for these tools.

| Exact reply tag | Opens |
| --- | --- |
| `[[aster:guide]]` | Aster User Guide |
| `[[aster:setup]]` | Quick Setup |
| `[[aster:help]]` | System → Help & Setup |
| `[[aster:effects]]` | Desktop → Desktop Effects |
| `[[aster:ai-tools]]` | Projects & AI → AI Tools |
| `[[aster:model-monitor]]` | Model Monitor |
| `[[aster:handoff]]` | Session Handoff |

Ask in ordinary language. A local model can offer one button with an exact tag alone on the final line outside a code example. You decide whether to click it. A tag accepts no file, search query, error text or command. The buttons above only open views. [Local MCP](mcp-clients.md#what-the-client-can-request) uses a separate request and approval process.

### Agent Center

1. If you need source text, enable **File Previews** in the project's settings first. It requires **Project Overview**. For content search, also enable **Search Project Files**. Changing permissions clears pending reviews and attachments.
2. Press **Ctrl+Alt+A**. **Project Overview** maps likely languages, entry points and filenames locally without reading file contents or requiring Ollama. Choose **Attach Overview** to include it in a task.
3. In **New Task**, choose Planner, Reviewer or Debugger and a local model. Enter a prompt up to 8 KiB. For a whole file, choose **Add Context**, inspect the preview for secrets, then **Attach File**. For a few lines, use [Project Overview → Search Files](agent-context.md#search-project-files), select a result and choose **Attach Excerpt**. Each UTF-8 file can be up to 16 KiB. The overview, files and excerpts share a limit of three attachments and 32 KiB combined.
4. Choose **Review Task → Run Task**. Aster sends the reviewed snapshot independently of chat and other tasks. Agent Center runs one task at a time with up to six running or queued across workspaces. Replies are limited to 64 KiB. **Stop Task** cancels a request. Reusing a task requires attaching files again.

### Access and history

New projects enable **Project Overview** and **Local AI**. **File Previews**, **Search Project Files**, **External AI Clients** and **Save AI History** start off. Ollama requests include the built-in guide, desktop mode and permission flags. Aster filters known remote model aliases. Actual inference and logging depend on the service. Model replies cannot run commands or edit files. See [workspace permissions](workspaces.md#access-and-history) for all defaults.

Each workspace keeps up to eight chat exchanges and twelve finished tasks in memory. **Save AI History** stores prompts and replies in local plaintext, including current history and error text in submitted prompts. Raw attachments are excluded, but replies can quote them. **Save Changes → Save and Clear** removes saved history while keeping the live session. A handoff note stays until you delete it separately.

### Approvals and recovery

**Project Actions** lets you review a proposed file change or a supported check before it runs. Review the relative path, changed text or command and the current project. **Activity** records decisions in memory and can stop running work. The last four eligible edits can be undone if the file still matches the approved result. Review the [limits and prerequisites](agents.md#project-actions).

## Local MCP

Press **Ctrl+Alt+M**, enable **Local MCP** and configure a local client to start `./aster-mcp` over stdio. Add `--nested` for the nested profile. The bridge starts read-only. Sharing names and allowing requests are independent choices. Changes need approval in Aster. Task and calendar requests create drafts for you to review. The bridge never gives a client a shell prompt or arbitrary file access.

See [client setup and the 13 tools](mcp-clients.md). Sending a task in the other direction uses Aster’s separate [client integrations](client-integrations.md). A local connection cannot prevent a client from sending data to its own provider.

## Files and limitations

The regular preview and dedicated login share `~/.config/aster-desktop/`. The nested desktop stores its profile under `~/.config/aster-desktop/nested/aster-desktop/`. Both respect `XDG_CONFIG_HOME`. Back up these folders before moving machines.

- The profile root holds Home, `workspaces.json` with folder paths and access settings, and shared panel, terminal appearance, drawer geometry, widget templates and Assistant size.
- Each `projects/<id>/` holds its own settings, notes, imported wallpaper copy and any saved `assistant-history.json` and `agent-history.json`. JSON files are unencrypted.

The nested compositor has a private display and D-Bus session. Programs still run as your Linux user. File operations and supported computer controls can affect your usual files and devices. Enable [XWayland](windows.md#older-x11-applications) only for trusted legacy applications. For a temporary profile, see [safe mode](updates.md#safe-mode).
