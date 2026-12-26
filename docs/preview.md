# Aster Desktop 1.0 Alpha in action

[Project home](../README.md) · [User guides](README.md) · [Test report](verification.md) · [Offline gallery](../Preview.html)

## Desktop walkthrough

https://github.com/user-attachments/assets/87564fe5-d33b-4df3-a003-f0b1291335a5

[Download the 69-second video](media/aster-desktop.mp4) · [Chapter text and timings](media/aster-desktop.vtt)

This silent tour follows Signal Lab, a sample Rust project. Aster is running as a Fedora 45 Wayland login in a virtual machine. The file previews, terminal, layout and approvals are live. A local fixture supplies the example reply.

| Time | What happens |
| --- | --- |
| 0:00 | The desktop opens with the Starveil wallpaper, widgets and a centered Dock. |
| 0:02 | **Ctrl+Alt+W** opens Project Workspaces. Switching projects changes the desktop, then **Ctrl+Alt+Right** returns to Signal Lab. |
| 0:08 | **Super+E** opens Lumen. Selecting a README, data and an image changes the preview beside the file list. |
| 0:16 | **F12** brings down a shell in the project folder. The top-right menu controls font, size, position and transparency. |
| 0:22 | **Ctrl+Alt+S** opens Aster Settings. The window controls move Lumen to the right and save a layout. |
| 0:35 | **Super+Shift+P** finds Agent Center. The Reviewer gets a question about sample Rust code. |
| 0:44 | The user checks the request, sends it to the fixture and reads the response beside Lumen. |
| 0:52 | Agent activity shows project actions. **Ctrl+Alt+M** opens controls for local MCP clients. |
| 1:00 | The wallpaper gallery changes the scene. The tour ends on the widget desktop. |

## Animated wallpapers

https://github.com/user-attachments/assets/4d8a96c6-3a88-49d5-896c-ec0aa5cc9f35

[Download the wallpaper reel](media/aster-wallpapers.mp4) · [Pick a wallpaper](wallpapers.md) · [Create an animation](svg-animation.md)

Four eight-second scenes run at 3440 × 1440, 60 frames per second. This silent reel was rendered from the bundled SVG layers. [Live rendering measurements](verification.md#wallpaper-motion) are separate.

| Start | Scene |
| --- | --- |
| 0:00 | **Northlight** · An aurora moves above mountain ridges and a moonlit inlet. |
| 0:08 | **Emberfall** · Clouds drift over a warm sunset reflected in a lake. |
| 0:16 | **Tidelight** · A lighthouse shines across the sea beneath a full moon. |
| 0:24 | **Starveil** · A bright band of stars arches above a violet mountain valley. |

## Screenshots

Choose an image to see it at full size. For keyboard navigation, extract the repository and open [Preview.html](../Preview.html) in your browser. It works offline.

These images come from the virtual login and isolated Wayland tests on KWin and Aster. Project names, files, network devices, calendar entries and AI replies are examples.

### On the desktop

| Widget desktop | Development widgets |
| --- | --- |
| [![Starveil behind a project note, clock, system monitor and centered Dock.](media/dock.png)](media/dock.png) | [![Watch a running agent task, the Git branch and recent file changes in a project.](media/development-live.png)](media/development-live.png) |

- [Widget desktop](media/dock.png) · Starveil behind a project note, clock, system monitor and centered Dock.
- [Full-width Taskbar](media/taskbar.png) · Start and apps sit on the left. Tray controls and the clock sit on the right.
- [Quick launcher](media/quick.png) · Press Super+A and type part of a name to narrow the list of applications.
- [Customize Start](media/start-editor-grid.png) · Try the compact grid and choose the search position, menu behavior and accent.
- [Command palette](media/palette.png) · Search for an agent action while a Lumen window is open on the right.
- [Widget library](media/widgets.png) · Add a clock, a system monitor or a quick note without putting files on the desktop.
- [Development widgets](media/development-live.png) · Watch a running agent task, the Git branch and recent file changes in a project.
- [Wallpaper gallery](media/wallpaper-gallery.png) · Choose a scene, set the frame limit or switch to a still background.
- [Notifications](media/inbox-open.png) · Open the tray to see messages from applications and toggle Do Not Disturb.
- [Recycle Bin](media/trash.png) · See the bin status and open its contents in Lumen.

### Windows and files

| Drop-down terminal | Image preview |
| --- | --- |
| [![Adjust the font, opacity, size and position from the top-right terminal controls.](media/terminal.png)](media/terminal.png) | [![Inspect an image and its file properties without leaving the folder.](media/lumen-image.png)](media/lumen-image.png) |

- [Konsole on Aster](media/windows-active.png) · A terminal window with title bar controls on the nested desktop.
- [Position a window](media/window-management.png) · Select Lumen and use the position grid to place it in the right half of the display.
- [Saved layouts](media/saved-layouts.png) · Name a group of window positions and restore it later.
- [Application rules](media/settings-app-rules.png) · Choose where windows of an application should appear.
- [Drop-down terminal](media/terminal.png) · Adjust the font, opacity, size and position from the top-right terminal controls.
- [Image preview](media/lumen-image.png) · Inspect an image and its file properties without leaving the folder.
- [Text preview](media/lumen-text.png) · Read a project README beside the file list.
- [Lumen icon grid](media/lumen-file-icons.png) · Folders, documents, code, archives and media have distinct SVG icons.
- [Fixed preview width](media/lumen-wide-csv.png) · A wide CSV row wraps inside the preview pane and leaves room for files.

### Projects and agents

| Work side by side | Approve an edit |
| --- | --- |
| [![Read a simulated review beside Signal Lab’s sample files.](media/agent-split.png)](media/agent-split.png) | [![Compare the old and new lines before allowing a one-time change.](media/action-edit.png)](media/action-edit.png) |

- [Project Workspaces](media/workspaces.png) · Return to a recent project or show archived workspaces.
- [Choose a folder](media/project-folder.png) · Select the embedding lab directory in Aster’s folder picker.
- [Project permissions](media/workspace-settings.png) · Decide which files and actions a project can offer to agents.
- [Assistant](media/assistant.png) · A formatted example reply with headings, lists and a copyable code sample.
- [Agent Center](media/agents.png) · Choose Reviewer for a task in the sample Iterator Lab workspace.
- [Review before sending](media/agent-review.png) · Inspect the request and the selected Rust function before contacting a model.
- [Review result](media/agent-result.png) · A simulated response suggests two tests for an iterator.
- [Work side by side](media/agent-split.png) · Read a simulated review beside Signal Lab’s sample files.
- [Approve an edit](media/action-edit.png) · Compare the old and new lines before allowing a one-time change.
- [Approve a check](media/action-check.png) · Inspect the command, files and resource limits for a proposed check.
- [Agent activity](media/action-activity.png) · Review completed actions and inspect an eligible undo.
- [External client](media/client-review.png) · Check the destination and prompt before sending a task to a test client.
- [Local MCP](media/local-mcp.png) · Enable local access and choose whether to share workspace names or accept desktop requests.
- [Confirm a request](media/mcp-approval.png) · Decide whether to let a local client switch the Taskbar to a Dock.

### Calendar and reminders

| Agenda for a day | Multi-day event |
| --- | --- |
| [![Colored dots mark a vacation, a snowshoe tour and lunch on the same day.](media/calendar-colors.png)](media/calendar-colors.png) | [![Schedule a vacation from February 1 through February 28.](media/calendar-vacation.png)](media/calendar-vacation.png) |

- [Agenda for a day](media/calendar-colors.png) · Colored dots mark a vacation, a snowshoe tour and lunch on the same day.
- [Multi-day event](media/calendar-vacation.png) · Schedule a vacation from February 1 through February 28.
- [Choose a color](media/calendar-swatches.png) · Pick a preset or enter a custom event color.
- [12-hour clock](media/calendar-12h.png) · An event spans midnight from 11:45 PM to 12:15 AM.
- [24-hour clock](media/calendar-24h.png) · The same event uses 23:45 and 00:15 in the 24-hour format.
- [Snooze an alarm](media/calendar-alarm.png) · Snooze the airport reminder for five minutes or dismiss it from the calendar.
- [Tasks and events](media/calendar-agenda.png) · Check off a task or edit an entry from the day’s agenda.

### Aster Settings

| Settings home | High contrast |
| --- | --- |
| [![Seven groups organize controls for the desktop, apps, devices, access and projects.](media/aster-settings.png)](media/aster-settings.png) | [![Change text size, contrast and motion from one page.](media/accessibility-contrast.png)](media/accessibility-contrast.png) |

- [Settings home](media/aster-settings.png) · Seven groups organize controls for the desktop, apps, devices, access and projects.
- [Find a setting](media/settings-search.png) · Search for power to find battery, brightness and lock settings.
- [Taskbar and Dock](media/settings-taskbar.png) · Preview the layout and adjust the panel size, edge and alignment.
- [Terminal defaults](media/settings-terminal.png) · See how the font and placement will look before returning to a shell.
- [High contrast](media/accessibility-contrast.png) · Change text size, contrast and motion from one page.
- [Language and time](media/language-compact.png) · Set the language and clock format in a compact Spanish interface.
- [Network and Wi-Fi](media/devices-network.png) · Inspect connections in a test environment with simulated devices.
- [App compatibility](media/settings-compatibility.png) · Review the optional XWayland setting and its effect on older applications.
- [Ollama context](media/workspace-context.png) · Choose 8K, 16K, 32K tokens or the server default for the guide, conversation, attachments and model response.
- [Activity controls](media/settings-agent-activity.png) · Manage session records and the option to retain undo copies.
- [Backup and restore](media/backups.png) · Choose which groups of saved preferences to export.
- [Updates and recovery](media/settings-updates.png) · Choose a package and inspect its signature before installation.
