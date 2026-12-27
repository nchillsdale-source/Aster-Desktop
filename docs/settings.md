# Aster Settings

Press **Ctrl+Alt+S**, choose the sliders on the panel or right-click empty wallpaper and select **Aster Settings**. Aster organizes 32 pages into seven groups. Alpha 2 adds **Help & Setup**, **AI Tools** and expanded Lumen controls.

[![Aster Settings home with grouped links and search](media/aster-settings.png)](media/aster-settings.png)

## Find and change a setting

1. Press **Ctrl+F** and type a few letters in English or Spanish. **Enter** opens the first match. Use **↓** to move into the results and **↑** to return to the search field.
2. Check the scope beside the page title or at the individual control. **This Workspace** affects the active project or Home. **All Workspaces** and **This Profile** cover the current Aster profile. **Your Account** and **This Computer** can affect other apps even in a preview.
3. Use the preview where available. Appearance changes apply as you edit. A **Draft** stays local until you choose **Set**, **Apply** or **Save Changes**. Check the target before confirming a device change.
4. Use **Alt+Left** and **Alt+Right** for history or **Alt+Home** for **All Settings**. **Escape** first cancels an open picker or clears a search. With neither open it closes Settings.

On a narrow screen the sidebar makes room for the controls. Use Home or search to change sections. On a larger screen, select a group in the sidebar to reveal its pages. Drag the title bar to move Settings, resize at its edges or minimize to keep a draft open.

| Search for a setting | Preview a change |
| --- | --- |
| [![Aster Settings search results](media/settings-search.png)](media/settings-search.png) | [![Terminal font, opacity and position with live previews](media/settings-terminal.png)](media/settings-terminal.png) |

## Where things live

| Group | Open this page to… |
| --- | --- |
| **Desktop** | Configure [Taskbar & Dock](taskbar.md), customize the [Start Menu](launcher.md), change [Wallpaper](wallpapers.md), arrange [Widgets](widgets.md), configure [Window Management](windows.md) or adjust [Desktop Effects](windows.md#desktop-effects). |
| **Devices** | Set up [Displays](displays.md), change [Sound](devices.md#sound), adjust [Power & Battery](devices.md#power--battery) or inspect [Graphics](wallpapers.md). |
| **Connections** | Join a network in [Network & Wi-Fi](devices.md#network--wi-fi), pair [Bluetooth](devices.md#bluetooth) devices or review [Screen Sharing](portals.md). |
| **Input & Access** | Adjust the [Mouse](devices.md#mouse), add [Keyboard Layouts](layouts.md), look up [Keyboard Shortcuts](usage.md#shortcuts), adjust Accessibility or change [Language & Time](language.md). |
| **Apps & Tools** | Set [Default Apps](default-apps.md), choose file views and thumbnails in [Lumen](lumen.md#choose-a-file-view), configure the [Terminal](terminal.md), manage [Clipboard & Trash](tray.md) or enable XWayland in [App Compatibility](windows.md#older-x11-applications). |
| **Projects & AI** | Choose [Project Apps](workspaces.md#project-apps), review [Workspace & AI](workspaces.md#access-and-history) permissions and [Ollama Context](usage.md#local-model-context), open [AI Tools](#find-ai-tools), enable [Local MCP](mcp-clients.md) or manage [Agent Activity](agents.md#activity-and-undo). |
| **System** | Open [Help & Setup](#help-and-quick-setup), read the System Monitor, adjust [Lock & Sleep](packaging.md#first-login-and-recovery), use [Backup & Restore](backups.md) or verify packages in [Updates & Recovery](updates.md). |

## Everyday changes

### Reopen a window where you left it

Select **Desktop → Windows** to open **Window Management**. **Remember Window Positions and Sizes** starts on. Move and resize a window, close it and open the app again. See [automatic placement and App Rules](windows.md#remember-window-positions-and-sizes).

### Adjust your mouse

Open **Input & Access → Mouse**. Change speed, acceleration or smoothing, swap the primary button or adjust the wheel. **Use Defaults** resets all six [mouse controls](devices.md#mouse). The windowed and nested previews leave the host desktop’s input settings alone.

### Find the window renderer

Search for **Window Renderer** and choose **Desktop Effects**. The line beneath **Enable Desktop Effects** identifies the renderer or primary graphics device. [Read what each result means](windows.md#desktop-effects). For animated wallpaper, go to **Devices → Graphics**. The wallpaper can use a different rendering path.

### Help and Quick Setup

Open **System → Help & Setup** or search for “welcome”. **Open Quick Setup** brings back the first-launch choices. Pick **Taskbar** or **Dock**, **Bottom** or **Top** and a **12-Hour** or **24-Hour** clock. The panel, clock and optional **Reduce Motion** choice apply across the profile. **Wallpaper** changes just the current workspace. Choose **Dusk**, **Night** or **Plain**, or leave **Keep Current** selected if you already use another background.

Use **Tab** to move between controls and the arrow keys to change a selection. Check **Open Aster User Guide after setup** for a tour of the controls. **Finish** saves your edits. **Skip**, **Esc** or closing the window discards them. If saving fails, read the message, check that your Aster profile is writable and retry.

**Open Aster User Guide** works offline with AI disabled. Press **F1** from the shell to open the same guide. Use **Ctrl+F** to search by task or shortcut. **AI Instructions** shows the [instructions and permissions](usage.md#suggested-desktop-buttons) supplied to local models.

### Center the Dock and keep the tray separate

Open **Desktop → Taskbar & Dock**. Under **Appearance**, choose **Dock** and **Center**. Check the miniature panel and the actual edge. Use **Behavior** to choose when it hides. In **Items** choose visible controls. Drag shortcuts along the panel to reorder them. Tray items have their own shaded group and move within it. Returning to Taskbar restores that layout’s last appearance.

In the windowed preview, go to **Desktop → Taskbar & Dock → Items → Show Launched Apps** or search for “running apps”. This switch is on by default. Turn it off to clear [temporary app shortcuts](taskbar.md#apps-in-the-plasma-preview) and stop following launches. Your pins stay in place. In nested Aster and an Aster login, the panel always follows real windows.

[![Panel layout and alignment preview](media/settings-taskbar.png)](media/settings-taskbar.png)

### Adjust the terminal before starting a shell

Search for “terminal opacity” and open **Terminal**. Check the text sample while changing font and opacity. In **Size and Position**, adjust width and height first, then place the rectangle in the preview. **Attach to Top** places tabs below the shell. For a floating drawer with tabs above, turn it off and adjust the vertical position. Press **F12** to check the result. In the drawer, **Ctrl+Shift+D** switches attachment and **Ctrl+Shift+,** opens [Terminal Settings](terminal.md#position-and-appearance).

### Choose whether Lumen shows thumbnails

Open **Apps & Tools → Lumen → File Views** to choose a layout, icon size and spacing. [Each layout](lumen.md#choose-a-file-view) remembers its own settings. **Reset View** restores size and spacing for the current layout.

On the same page, use **Show File Thumbnails** under **File Icons**. This is on by default for visible local images, video frames, first PDF pages and embedded album covers. The same switch appears in Lumen’s **F10** menu. Turning it off restores file-type icons across the current profile and leaves the **F4** preview pane available. See [supported files and limits](lumen.md#show-file-thumbnails).

### Find the Recycle Bin while the tray icon is hidden

Search for “empty recycle bin” or go to **Apps & Tools → Clipboard & Trash**. In **Manage Items**, choose **Manage Bin** to review recent items, restore a file or open the full list in Lumen. **Empty Recycle Bin…** asks you to [confirm the entire home bin](tray.md#empty-the-home-bin) before permanently deleting anything.

### Give one project access to a file

Open a project with **Ctrl+Alt+W**. Go to **Projects & AI → Workspace & AI** and verify the workspace name. Allow **Project Overview** and **File Previews**, then choose **Save Changes**. In **Agent Center → New Task → Add Context**, inspect the text before attaching it. For [local search with line numbers](agent-context.md#search-project-files), also enable **Search Project Files** and open **Agent Center → Project Overview → Search Files**. File edits, commands, external clients and saved AI history each have separate controls. Save permission edits before closing Settings.

### Find AI Tools

Open **Projects & AI → AI Tools** or search Settings for “debug”, “model monitor” or “handoff”.

- **Troubleshoot an Error** prepares an editable [Debugger draft](agents.md#troubleshoot-an-error). Finish or clear any existing draft first. Press **Ctrl+Alt+J** and paste an error from any app. In the drawer, **Ctrl+Shift+J** uses selected output. The option to include the last 24 rows when nothing is selected starts off. Check for secrets before sending.
- **Open Model Monitor** shows [Ollama models and memory](usage.md#model-monitor). Use manual refresh or turn on the 10-second refresh while active. Troubleshooting and Model Monitor require **Local AI**.
- **Open Handoff** lets you save [next steps](workspaces.md#session-handoff) for the current project. **Show When I Return to This Project** is optional. Handoff works with AI disabled.
- **Project Search → Workspace & AI** opens the current project's permission controls.

## When a control is unavailable

- **Displays, lock and capture** depend on the [type of session](usage.md). The Plasma preview leaves these to Plasma. A nested session has a virtual output.
- **Network, Bluetooth and audio** depend on Linux services and devices. A page reads current state on opening. Select **Scan** for nearby devices, or **Refresh** for an updated reading. Agent prompts belong to the system. Verify their identity before entering credentials.
- **Accessibility** changes text scale and contrast for Aster and Lumen. **Reduce Motion** pauses animated wallpapers, Dock magnification, wobble and transitions while preserving their settings. To keep dragged windows solid, choose **Desktop → Desktop Effects → Drag Opacity → 100%**.
- **System Monitor** shows a snapshot. Use **Refresh** before comparing readings. Resident memory includes shared pages, so adding all rows can overestimate overall use.
- **Direct launch** from the source folder opens Settings with `./run --settings`, Quick Setup with `./run --setup` or the [offline guide](aster-guide.md) with `./run --guide`.
