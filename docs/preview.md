# Aster Desktop in action

[Project home](../README.md) · [User guides](README.md) · [Test report](verification.md) · [Offline gallery](../Preview.html)

## Alpha 4

[![Theme Studio with a sample window, accent choices and controls to save and share a design](media/theme-studio.png)](media/aster-appearance.mp4)

[Watch the 34-second appearance demo](media/aster-appearance.mp4) · [Timed descriptions](media/aster-appearance.vtt)

This silent recording shows a 3440 × 1440 virtual Aster desktop. It opens [Settings](settings.md), previews Orchid in [Theme Studio](appearance.md), adjusts blur and moves the window buttons to the left. Alt+Tab switches between Lumen and Settings. The last two chapters change the lighting on Breakwater and slide between two [project wallpapers](wallpapers.md). The switching duration is 480 ms for visibility. The default is 200 ms.

| In the demo | What to look for |
| --- | --- |
| 0:00 | Browse Settings, preview Orchid and apply the theme. |
| 0:08 | Adjust glass blur and move the title buttons. |
| 0:14 | Switch windows with Alt+Tab and reverse with Alt+Shift+Tab. |
| 0:21 | Set Breakwater and change the lighting to Sunset. |
| 0:28 | Switch projects with Ctrl+Alt+Right and return with Ctrl+Alt+Left. |

### Alpha 4 screenshots

| Screenshot | What to try |
| --- | --- |
| [Find a setting](media/settings-alphabetical.png) | Browse seven alphabetical groups in [Settings](settings.md) or press **Ctrl+F** to search. |
| [Theme Studio](media/theme-studio.png) | Preview a new accent on a sample window, then [save or share the theme](appearance.md). |
| [Wallpaper for each display](media/display-scenes.png) | Assign Daybreak to the [second display](wallpapers.md#choose-a-display). Choose **Use default** to restore the workspace wallpaper. |
| [Workspace and Alt+Tab transitions](media/switching.png) | Pick separate animations in [Desktop Effects](windows.md#desktop-effects) and adjust their shared duration. |
| [Recording quality](media/recording-quality.png) | Check the expected frame size in [Record Video](portals.md#record-a-video). This example uses Balanced quality, 100% scale and a 30 fps limit. |

### Browse offline

Extract the [Alpha 4 desktop ZIP](packaging.md#release-files) and open [Preview.html](../Preview.html) locally. It includes **106 screenshots and five videos**. Search for **Alpha 4** to see this release’s six entries. Choose a chapter to seek, then press Play. Outside the player and search box, use the left and right arrows to browse.

## Alpha 3

[Explore everyday tools](../README.md#everyday-tools) · [Browse the screenshots](#screenshots) · [Watch the earlier Alpha 2 tour](#desktop-walkthrough)

[![Lumen’s drawing tools above Cindergrove with a white arrow pointing toward the moon](media/lumen-drawing.png)](media/lumen-screen-capture.webm)

[Watch Lumen in Screen Capture](media/lumen-screen-capture.webm) · [Timed descriptions](media/lumen-screen-capture.vtt) · [Record your own clip](portals.md#record-a-video)

Aster recorded this silent 20-second WebM directly from a 1440 × 900 area of a 3440 × 1440 virtual desktop. Watch the Places divider move, a drag select five files and a freehand arrow take shape in the larger preview.

| [Start by app type](launcher.md#browse-apps) | [Choose desktop tools](widgets.md#desktop-tools) |
| --- | --- |
| [![The Categories view of Start, with twelve games in the Games folder](media/start-categories.png)](media/start-categories.png) | [![Add a Widget offers a calculator, checklist, timer and converter alongside existing widgets](media/widgets-gallery.png)](media/widgets-gallery.png) |

- **Desktop tools** · [See the four widgets together](media/widget-tools.png) and compare the [standard](media/calculator-basic.png) and [scientific](media/calculator-scientific.png) keypads. [Start’s A–Z view](media/start-initials.png) lists accented initials separately.
- **Lock screen** · [Choose a background](media/lock-screen-settings.png) independent of the desktop. The [touch and swipe prompts](media/lock-prompts.png) show simulated requests in a virtual machine. [How unlocking works](lock-screen.md#unlocking)
- **Lumen** · [Resize Places](media/lumen-sidebar.png), [select multiple files](media/lumen-multiselect.png), [review an AppImage](media/lumen-appimage-review.png), [extract an archive](media/lumen-menu-extract.png) and [mark up a picture](media/lumen-drawing.png). A [bottom-edge menu](media/lumen-menu-bottom.png) opens above the pointer.
- **Screen Capture** · Press Print Screen to [choose Screenshot, Record Video or PiP](media/screen-capture.png). You can [mark up a screenshot](media/screenshot-markup.png) before saving.
- **Panel and performance** · Search the [font picker](media/panel-font-picker.png), compare [tray icons](media/tray-indicators.png) and inspect [System Monitor history](media/monitor-history.png) or a [performance check](media/monitor-diagnostics.png).

## Setup and window effects

[![Lumen bending and becoming translucent while being dragged across Aster Desktop](media/effects-frame.png)](media/aster-effects.mp4)

[Watch Window Effects in Lumen](media/aster-effects.mp4) · [Chapter descriptions](media/aster-effects.vtt) · [Rendering details](compositor.md#how-window-effects-are-rendered)

This 14-second silent recording from Alpha 2 shows a live nested Wayland session using an NVIDIA GeForce RTX 4090. For visibility, the demo uses **87% Strength**, **37% Damping**, **74% Drag Opacity** and **380 ms Duration**. To try it, open **Aster Settings → Desktop → Desktop Effects**, choose **Zoom** for Minimize and **Spring** for Maximize. Choose [Use Defaults](windows.md#desktop-effects) to restore the gentler settings. The [Window Renderer line](media/desktop-effects.png) below **Enable Desktop Effects** shows which renderer is active.

| [Quick Setup](settings.md#help-and-quick-setup) | [Desktop Menu](widgets.md) |
| --- | --- |
| [![Quick Setup with panel, clock, wallpaper and motion controls](media/quick-setup.png)](media/quick-setup.png) | [![Right-click the wallpaper to open the desktop menu](media/desktop-menu.png)](media/desktop-menu.png) |
| [Desktop Effects](windows.md#desktop-effects) | [Window Overview](overview.md) |
| [![Strength, damping, opacity and transitions in Settings](media/desktop-effects.png)](media/desktop-effects.png) | [![Switch among open windows in Overview](media/window-overview.png)](media/window-overview.png) |
| [Lumen Gallery](lumen.md#choose-a-file-view) | [Terminal drawer](terminal.md) |
| [![Lumen shows a landscape in the preview pane beside image and video thumbnails](media/lumen-gallery.png)](media/lumen-gallery.png) | [![The terminal attached to the top of the screen with its tabs below](media/terminal-attached.png)](media/terminal-attached.png) |
| [Search Project Files](agent-context.md#search-project-files) | [Aster User Guide](aster-guide.md) |
| [![Local matches in a synthetic project before an excerpt is attached](media/project-search.png)](media/project-search.png) | [![The Aster User Guide open above Settings](media/guide.png)](media/guide.png) |

## Desktop walkthrough

These videos show **Alpha 2**. Start with the **66-second highlights** below. [Download the full 9:29 tour](https://github.com/nchillsdale-source/Aster-Desktop/releases/download/v1.0.0-alpha.2/Aster-Desktop-1.0-Alpha-2.mp4) or open [the smaller offline copy](media/aster-desktop.mp4). Both versions use the same [text track](media/aster-desktop.vtt). In the extracted [gallery](../Preview.html#tour), choose any chapter to move the player to that section.

https://github.com/user-attachments/assets/0f0ae51a-a349-4d5d-8851-bb17dbe46335

The full recording follows a Fedora 45 test login and includes separate Wayland captures of nested GPU effects, settings and hardware examples. The 134 scenes use sample files and simulated model responses. The file change, sandboxed check, Undo and local MCP approval run against a disposable workspace. Both videos are silent.

| Start | Chapter | What you’ll see |
| --- | --- | --- |
| 0:00 | **Welcome** | Choose a session and a layout. Find Quick Setup, the desktop menu and the offline user guide. |
| 0:26 | **Launchers** | Browse Start, customize its appearance, search installed apps and find commands across Aster. |
| 0:41 | **Widgets** | Edit a template, move a note, follow project changes and compare four animated SVG scenes. |
| 1:14 | **Taskbar & Dock** | Switch layouts, adjust hiding behavior, choose tray controls and reorder pinned apps. |
| 1:48 | **Calendar** | Schedule a timed event across several days, choose a color, add a task and set an alarm. |
| 2:17 | **Workspaces** | Switch between folders with separate widgets, terminal state, project apps and agent permissions. |
| 2:34 | **Lumen** | Use tabs, compare five file views, resize Preview and play a supported local video. |
| 3:17 | **Windows** | Use the window switcher, arrange applications, save rules and see effects on an accelerated compositor. |
| 4:05 | **Terminal** | Detach and reattach the tabbed drawer. Select an error for an editable troubleshooting draft. |
| 4:36 | **Agent Center** | Search local files, attach an excerpt and review an example request and simulated reply. |
| 5:30 | **File Operations** | Open properties and rename controls, move a sample to the Recycle Bin and restore it with ktrash6. |
| 5:52 | **Approvals** | Inspect a file diff, approve a sandboxed check, review Activity and undo the sample edit. |
| 6:33 | **Local MCP** | Connect through stdio, allow requests in this session and review a real request from the local test client. |
| 6:53 | **Assistant** | Inspect model usage, save a handoff, review client sharing and use a desktop action. |
| 7:40 | **Devices** | Explore Settings, display layouts, wallpaper acceleration, network, sound, power, Bluetooth and sharing. |
| 8:15 | **Preferences** | Adjust keyboard, accessibility, language, app defaults, thumbnails, privacy, compatibility and history. |
| 8:54 | **Session** | Inspect memory, lock the desktop, back up settings, check updates and sign out from Safe Mode. |

## Animated wallpapers

https://github.com/user-attachments/assets/4d8a96c6-3a88-49d5-896c-ec0aa5cc9f35

[Download the wallpaper reel](media/aster-wallpapers.mp4) · [Pick a wallpaper](wallpapers.md) · [Create an animation](svg-animation.md)

This earlier silent reel shows four of the bundled SVG scenes at 3440 × 1440 and 60 frames per second. Each runs for eight seconds. [Live rendering measurements](verification.md#wallpaper-motion) are separate.

| Start | Scene |
| --- | --- |
| 0:00 | **Northlight** · An aurora moves above mountain ridges and a moonlit inlet. |
| 0:08 | **Emberfall** · Clouds drift over a warm sunset reflected in a lake. |
| 0:16 | **Tidelight** · A lighthouse shines across the sea beneath a full moon. |
| 0:24 | **Starveil** · A bright band of stars arches above a violet mountain valley. |

## Screenshots

Choose an image to see it at full size. For keyboard navigation, extract the repository and open [Preview.html](../Preview.html) in your browser. It works offline.

These images come from the virtual login and isolated Wayland tests on KWin and Aster. See [Alpha 4 screenshots](#alpha-4-screenshots), [Alpha 3 additions](#alpha-3) and [Quick Setup and desktop effects](#setup-and-window-effects) above. Some earlier screenshots show older controls. Project names, files, network devices, calendar entries and AI replies are examples.

### On the desktop

| Widget desktop | Development widgets |
| --- | --- |
| [![Starveil behind a project note, clock, system monitor and centered Dock.](media/dock.png)](media/dock.png) | [![Track agent tasks, the Git branch and recent project file changes.](media/development-live.png)](media/development-live.png) |

- [Widget desktop](media/dock.png) · Starveil behind a project note, clock, system monitor and centered Dock.
- [Full-width Taskbar](media/taskbar.png) · Start and apps sit on the left. Tray controls and the clock sit on the right.
- [Panel behavior](media/panel-behavior.png) · Choose when the Dock hides, then adjust the delay and speed.
- [Quick launcher](media/quick.png) · Press Super+A and type part of a name to narrow the list of applications.
- [Customize Start](media/start-editor-grid.png) · Try the compact grid and choose the search position, menu behavior and accent.
- [Command palette](media/palette.png) · Search for an agent action in the command palette with Super+Shift+P.
- [Widget library](media/widgets.png) · Add a clock, a system monitor or a quick note without putting files on the desktop.
- [Development widgets](media/development-live.png) · Track agent tasks, the Git branch and recent project file changes.
- [Create a widget](media/quick-note.png) · Edit the fields of a reusable date widget in the template editor.
- [Restore a workspace](media/desktop-layout.png) · Return to a saved workspace with the note where you placed it.
- [Wallpaper gallery](media/wallpaper-gallery.png) · Choose a scene, set the frame limit or switch to a still background.
- [Notifications](media/inbox-open.png) · Open the tray to see messages from applications and toggle Do Not Disturb.
- [Clipboard history](media/clipboard.png) · Filter clipboard entries and select a saved item from the tray.
- [Recycle Bin](media/trash.png) · See the bin status and open its contents in Lumen.
- [Login choices](media/login-choices.png) · The test VM’s SDDM menu offers Aster and Aster (Safe Mode). The session picker looks different in Plasma Login Manager.
- [Safe Mode](media/safe-mode.png) · Start a recovery session with a still background and temporary settings.
- [Search the guide](media/desktop-guide-search.png) · Look up a topic with Ctrl+F in the built-in Aster User Guide.

### Windows and files

| Drop-down terminal | Image preview |
| --- | --- |
| [![Use the controls below the attached terminal to adjust font, opacity, size and position.](media/terminal.png)](media/terminal.png) | [![Inspect a landscape and its dimensions beside the Gallery grid.](media/lumen-image.png)](media/lumen-image.png) |

- [Konsole on Aster](media/windows-active.png) · A terminal window with title bar controls on the nested desktop.
- [Position a window](media/window-management.png) · Select Lumen and use the position grid to place it in the right half of the display.
- [Saved layouts](media/saved-layouts.png) · Name a group of window positions and restore it later.
- [Application rules](media/settings-app-rules.png) · Choose where windows of an application should appear.
- [Drop-down terminal](media/terminal.png) · Use the controls below the attached terminal to adjust font, opacity, size and position.
- [Floating terminal](media/terminal-detached.png) · Drag the terminal away from the top edge and position it over the desktop.
- [Troubleshoot an error](media/terminal-error.png) · Select output in the terminal, press Ctrl+Shift+J and edit the draft before review.
- [Image preview](media/lumen-image.png) · Inspect a landscape and its dimensions beside the Gallery grid.
- [View options](media/lumen-view-options.png) · Set the icon size and spacing for the current Lumen view.
- [Video preview](media/lumen-video.png) · Play and seek through a local VP9 video within Lumen. Playback depends on installed codecs.
- [Text preview](media/lumen-text.png) · Read an excerpt of the selected text file beside the file list.
- [Lumen icon grid](media/lumen-file-icons.png) · Folders, documents, code, archives and media have distinct SVG icons.
- [Fixed preview width](media/lumen-wide-csv.png) · A wide CSV row wraps inside the preview pane and leaves room for files.
- [Restore a file](media/lumen-restore.png) · Check the original destination before restoring a file from the Recycle Bin.
- [Drag transparency](media/effects-frame.png) · See the wallpaper through Lumen as the window bends during a drag.

### Projects and agents

| Work side by side | Approve an edit |
| --- | --- |
| [![Read a simulated review beside Signal Lab’s sample files.](media/agent-split.png)](media/agent-split.png) | [![Compare the old and new lines before allowing a one-time change.](media/action-edit.png)](media/action-edit.png) |

- [Project Workspaces](media/workspaces.png) · Return to a recent project or show archived workspaces.
- [Project apps](media/project-apps.png) · Choose launchers for a project and inspect the apps assigned to it.
- [Choose a folder](media/project-folder.png) · Select a project directory in Aster’s folder picker.
- [Project permissions](media/workspace-settings.png) · Decide which files and actions a project can offer to agents.
- [Read an excerpt](media/project-excerpt.png) · Review the selected lines of a search result before attaching them to a task.
- [Assistant](media/assistant.png) · A formatted example reply with headings, lists and a copyable code sample.
- [Review a desktop action](media/assistant-review.png) · Review a suggestion to open Network & Wi-Fi before allowing it.
- [Agent Center](media/agents.png) · Choose Reviewer and describe a project task in Agent Center.
- [Review before sending](media/agent-review.png) · Inspect the request and the selected Rust function before contacting a model.
- [Review result](media/agent-result.png) · A simulated reply suggests how to check empty input.
- [Work side by side](media/agent-split.png) · Read a simulated review beside Signal Lab’s sample files.
- [Approve an edit](media/action-edit.png) · Compare the old and new lines before allowing a one-time change.
- [Approve a check](media/action-check.png) · Inspect the command, files and resource limits for a proposed check.
- [Agent activity](media/action-activity.png) · Review completed actions and inspect an eligible undo.
- [Undo an edit](media/agent-undo.png) · Review the reverse diff and confirm which change to undo.
- [External client](media/client-review.png) · Check the destination and prompt before sending a task to a test client.
- [Local MCP](media/local-mcp.png) · Enable local access and choose whether to share workspace names or accept desktop requests.
- [Confirm a request](media/mcp-approval.png) · Decide whether to let a local client switch the Taskbar to a Dock.
- [Approve a local client](media/local-request.png) · A local test client asks Aster to open the AI Tools page. Approve once or reject.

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
- [AI Tools](media/settings-ai-tools.png) · Find the controls for troubleshooting, handoffs, local search and model information.
- [Session Handoff](media/session-handoff.png) · Write a short project note about where to resume work.
- [Model Monitor](media/model-monitor.png) · Check the loaded model, memory use and context window with sample model data.
- [Backup and restore](media/backups.png) · Choose which groups of saved preferences to export.
- [Updates and recovery](media/settings-updates.png) · Choose a package and inspect its signature before installation.
