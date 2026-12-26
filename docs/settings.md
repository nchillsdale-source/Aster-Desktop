# Aster Settings

Press **Ctrl+Alt+S** or choose the sliders on the panel. The first screen groups 28 pages by what you want to change. Each link includes a short description. You can also type the name of a control, such as **opacity**, **microphone** or **auto-hide**.

[![Aster Settings home with grouped links and search](media/aster-settings.png)](media/aster-settings.png)

## Find and change a setting

1. Press **Ctrl+F** and type a few letters in English or Spanish. **Enter** opens the first match. Use **↓** to move into the results and **↑** to return to the search field.
2. Read the line beside the page title. **This workspace** affects the active project or Home. **All workspaces** applies to the current Aster profile. **This computer** can affect other apps even in a preview.
3. Use the preview where available. Appearance changes apply as you edit. A **Draft** stays local until you choose **Set**, **Apply** or **Save changes**. Check the target before confirming a device change.
4. Use **Alt+Left** and **Alt+Right** for history or **Alt+Home** for all settings. **Escape** first cancels an open picker or clears a search. With neither open it closes Settings.

On a narrow screen the sidebar makes room for the controls. Use Home or search to change sections. On a larger screen, select a group in the sidebar to reveal its pages. Drag the title bar to move Settings, resize at its edges or minimize to keep a draft open.

| Search for a setting | Preview a change |
| --- | --- |
| [![Aster Settings search results](media/settings-search.png)](media/settings-search.png) | [![Terminal font, opacity and position with live previews](media/settings-terminal.png)](media/settings-terminal.png) |

## Where things live

| Group | Open this page to… |
| --- | --- |
| **Desktop** | Choose a [Taskbar or Dock](taskbar.md), customize the [Start menu](launcher.md), change [Wallpaper](wallpapers.md), arrange [Widgets](widgets.md) or configure [Window management](windows.md). |
| **Devices** | Set up [Displays](displays.md), change [Sound](devices.md#sound), adjust [Power & battery](devices.md#power--battery) or inspect [Graphics](wallpapers.md). |
| **Connections** | Join [Network & Wi-Fi](devices.md#network--wi-fi), pair [Bluetooth](devices.md#bluetooth) devices or review [Screen sharing](portals.md). |
| **Input & access** | Add [Keyboard layouts](layouts.md), look up [Keyboard shortcuts](usage.md#shortcuts), adjust Accessibility or change [Language & time](language.md). |
| **Apps & tools** | Set [Default apps](default-apps.md), configure the [Terminal](terminal.md), manage [Clipboard & trash](tray.md) or enable [XWayland](windows.md#older-x11-applications). |
| **Projects & AI** | Choose [Project apps](workspaces.md#project-apps), review [Workspace & AI](workspaces.md#access-and-history) permissions, set the [Ollama context](usage.md#local-model-context), enable [Local MCP](mcp-clients.md) or manage [Agent activity](agents.md#activity-and-undo). |
| **System** | Read the System monitor, adjust [Lock & sleep](packaging.md#first-login-and-recovery), use [Backup & restore](backups.md) or verify packages in [Updates & recovery](updates.md). |

## Try three everyday changes

### Center the Dock and keep the tray separate

Open **Desktop → Taskbar & Dock**. Under **Appearance**, choose **Dock** and **Center**. Check the miniature panel and the actual edge. Use **Behavior** to choose when it hides. In **Items** choose visible controls. Drag shortcuts along the panel to reorder them. Tray items have their own shaded group and move within it. Returning to Taskbar restores that layout’s last appearance.

[![Panel layout and alignment preview](media/settings-taskbar.png)](media/settings-taskbar.png)

### Adjust the terminal before starting a shell

Search **opacity** and open **Terminal**. Check the text sample while changing font and opacity. In **Size and position**, adjust width and height first, then place the rectangle in the preview. Press **F12** to check the result. You can reopen the same controls from the terminal’s sliders button.

### Give one project access to a file

Open a project with **Ctrl+Alt+W**. Go to **Projects & AI → Workspace & AI** and verify the workspace name. Allow **Project overview** and **File previews**, then choose **Save changes**. In **Agent Center → New task → Add context**, inspect the text before attaching it. File edits, commands, external clients and saved AI history each have separate controls. The permission draft survives a visit to another settings page. Save it before closing the window.

## When a control is unavailable

- **Displays, lock and capture** depend on the [type of session](usage.md). The Plasma preview leaves these to Plasma. A nested session has a virtual output.
- **Network, Bluetooth and audio** depend on Linux services and devices. A page reads current state on opening. Select **Scan** for nearby devices, or **Refresh** for an updated reading. Agent prompts belong to the system. Verify their identity before entering credentials.
- **Accessibility** changes text scale and contrast for Aster and Lumen. Reduce motion pauses animated wallpapers while preserving their playback preferences. App-specific accessibility settings in third-party software remain separate.
- **System monitor** shows a snapshot. Use **Refresh** before comparing readings. Resident memory includes shared pages, so adding all rows can overestimate overall use.
- **Settings only** can be opened from the source folder with `./run --settings`. Press **F1** for the [offline desktop guide](aster-guide.md).
