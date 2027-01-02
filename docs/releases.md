# Aster Desktop release history

[User guides](README.md) · [Compare test results](verification.md) · [Installation](packaging.md) · [Updates and rollback](updates.md)

These are Fedora 45 x86-64 prereleases. Use the source, shell, compositor and lock helper from one release. Keep a working alternative desktop and a backup before changing a login session.

## 1.0 Alpha 5

[Download Alpha 5](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.5) · [Screenshots](preview.md#alpha-5) · [Release checks](verification.md#alpha-5) · [Source changes](https://github.com/nchillsdale-source/Aster-Desktop/compare/v1.0.0-alpha.4...v1.0.0-alpha.5)

### Coming from Alpha 4

[Back up your preferences](backups.md), save your work and sign out of Aster. [Upgrade from another desktop](updates.md#upgrading-an-unsigned-alpha) with the unsigned Fedora 45 RPM. Keep a trusted copy of the [previous release](updates.md#returning-from-alpha-5-to-alpha-4). A package downgrade leaves your files and preferences in place.

Check these changes on your first sign-in.

- **Startup apps.** Aster starts its session helpers and your chosen apps separately from the shared desktop startup list. If you relied on an app such as a calendar reminder or phone companion, check that it still runs. Use [Startup Manager](startup.md#your-apps-and-session-helpers) to add its launcher where available. Your Plasma startup choices stay intact.
- **Keyboard shortcuts.** **Super+A** (Win+A) now opens the full [Command Palette](launcher.md#command-palette) by default. Prefer Quick Launcher? Use **Ctrl+Space** in Aster or change **Input & Access → Keyboard Shortcuts → Super+A opens**.
- **File search.** The first file query starts a local index of names and paths. By default this includes system folders and mounted local drives. To limit searches to Home, change [Apps & Tools → File Search](launcher.md#find-files-and-drives) before searching.

### Set up each display

Open **Settings → Devices → Displays** in an Aster login. Select a monitor, choose **Apply** after editing and check every screen before selecting **Keep Changes**. The preview reverts after 15 seconds without confirmation.

| Goal | What to try |
| --- | --- |
| Use [HDR10](displays.md#calibrate-hdr) | On a compatible display, open **Color & HDR**. Set the peak brightness for that monitor and **SDR white** for standard apps. Move Settings to the selected screen to compare the calibration patches. |
| Set [SDR colors](displays.md#color-and-brightness) | With HDR off, choose the display’s native colors, sRGB where available or an ICC/ICM RGB monitor profile with a matrix and tone curves. Adjust software brightness or enable dithering. |
| Scale between presets | Enter an [exact percentage](displays.md#change-the-layout) such as 137.5%. Choose a separate [X11 scaling policy](displays.md#desktop-and-legacy-app-scaling) for legacy apps across all displays. |
| Tune motion | The **Motion** section groups [Adaptive Sync](displays.md#variable-refresh-rate-and-adaptive-sync) and the new **Allow fullscreen tearing** option. Availability depends on the driver, connection and display mode. |

### Work across projects

- **Assign windows.** Open [Overview](overview.md#move-a-window-between-projects) with **Super+Tab**. Drag a window to a project or use **Ctrl+M** and the arrow keys. Choose **All Workspaces** to keep a reference visible. Returning to a project restores the last focused window when possible.
- **Keep a layout for each workspace.** Each project has its own [saved layouts](windows.md#save-and-restore-a-layout). Your earlier layouts stay in Home. Projects inherit Home’s [Snap Zones](windows.md#snap-zones) until you customize them. If you disconnect a display, Aster moves windows to a remaining screen and keeps their assignments.
- **Reopen selected apps.** Review [Project Apps → Reopen at Sign-In](workspaces.md#reopen-apps-at-sign-in) to launch a list once for the active workspace. Reopening starts off. Each app decides which documents to restore.
- **Save a file search.** Press **Super+A**, then **Ctrl+F** for Files. Press **Ctrl+G** there or in Lumen to [combine type, date, size and location](launcher.md#advanced-file-search). [Save the search in Lumen](lumen.md#advanced-and-saved-searches) to see current results each time.

### See what starts and customize the desktop

- **[Startup Insights](startup.md#startup-insights)** shows which apps and services started processes when there is enough evidence. Opt in to keep up to five local sign-in summaries and compare proportional memory use.
- **[Lumen](lumen.md#folder-sizes)** follows Theme Studio’s glass settings across Places, file views and Preview. **F10 → Show Folder Sizes** controls background totals in Details and Tiles.
- **[Taskbar and Dock](taskbar.md#dock-magnification)** offer Wave magnification for the Dock and separate hide and reveal animations for each layout. [Snap to Grid](widgets.md#align-widgets) lets you align widgets independently in each workspace.
- **[Start → Power](launcher.md#personalize-start)** opens lock, suspend, sign-out, restart and shutdown controls. You can hide this button per workspace.

## 1.0 Alpha 4

[Download Alpha 4](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.4) · [Appearance demo](preview.md#alpha-4) · [Release checks](verification.md#alpha-4) · [Source changes](https://github.com/nchillsdale-source/Aster-Desktop/compare/v1.0.0-alpha.3...v1.0.0-alpha.4)

### Coming from Alpha 3

| What you want to do | Where to start |
| --- | --- |
| Find a setting that moved | Press **Ctrl+Alt+S** and **Ctrl+F**. Groups and pages now follow their displayed names in English and Spanish. [Search](settings.md#find-and-change-a-setting) still ranks matches by relevance. |
| Customize Aster and Lumen together | Open [Theme Studio](appearance.md). Choose a preset, preview glass and title buttons, then select **Apply**. Use **Export** to share a named design. |
| Change just one screen | In the current project, open [Wallpaper](wallpapers.md#choose-a-display) and choose the display **before** choosing the artwork. **Use default** reconnects it to the workspace. |
| Keep a scene fixed | In [Daybreak or Breakwater](wallpapers.md#follow-the-day), choose fixed lighting and weather. Local time and changing skies work offline. |
| Turn off only the window switch animation | Under **Desktop Effects → Switching**, set **Alt+Tab** to **Off**. [Workspace switching](workspaces.md) keeps its own style. |
| Make a sharper recording | In an Aster login, press **Print Screen → Record Video**. Try **High detail** at **100%**. Set lasting [recording defaults](portals.md#record-a-video) under **Connections → Screen Sharing**. |
| Reveal a download in Lumen | Review [Default Apps → File Manager](default-apps.md#show-in-folder) in Aster. A running file manager can retain the shared service until it exits. |

### Fixes and performance

- Dragging a glass window keeps the title bar and content together over animated wallpaper. The compositor reuses blur buffers within a memory limit.
- During an Aster login, [Qt apps](appearance.md#how-the-controls-interact) can pick up a temporary dark palette. Saved colors and explicit theme settings take precedence.
- Lumen avoids unnecessary work during searches and folder size updates. File operations recheck the selected source and destination. If replacing a picture could change its access permissions, use [Save As](lumen.md#edit-an-image).
- [Project Apps](workspaces.md#project-apps) checks the recipients again before a group launch. If the installed app list changed, review the updated list before trying again.
- [Widgets](widgets.md#make-a-monitor-in-a-few-clicks) share background readings. Screen recording skips unchanged frames and reduces copying for small selections. See the [measured examples](verification.md#performance-samples) for the test conditions.

### Before upgrading

Sign out of Aster and [upgrade from another desktop](updates.md#upgrading-an-unsigned-alpha). The trial RPM is unsigned. A [preferences backup](backups.md) can transfer your applied design and switching choices separately. Export other saved designs individually. Keep a separate backup of personal files and projects. A [package rollback](updates.md#returning-from-alpha-4-to-alpha-3) leaves user data in place.

## 1.0 Alpha 3

[Download Alpha 3](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.3) · [Lumen recording](preview.md#alpha-3) · [Alpha 3 guide](https://github.com/nchillsdale-source/Aster-Desktop/blob/v1.0.0-alpha.3/docs/aster-guide.md) · [Test results](verification.md#alpha-3)

Custom Snap Zones, window groups and tabs, live taskbar previews, Gaming Mode, performance diagnostics and per-app sound controls arrived alongside new Start views, lock screen options and desktop widgets. Lumen gained per-folder views, background folder totals, archive extraction and an image editor. Print Screen added markup, silent video and Picture-in-Picture.

## 1.0 Alpha 2

[Download Alpha 2](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2) · [9-minute desktop tour](preview.md#desktop-walkthrough) · [Alpha 2 guide](https://github.com/nchillsdale-source/Aster-Desktop/blob/v1.0.0-alpha.2/docs/aster-guide.md) · [Test results](verification.md#published-10-alpha-2)

The walkthrough follows a project from login to sign-out, including Lumen, widgets, terminal tabs, reviewed changes and local model tools. The recording uses example data and simulated responses.

## 1.0 Alpha

[Download the first alpha](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.1) · [First release notes](verification.md#published-10-alpha)

The first release bundled the Rust and Wayland desktop, project workspaces, terminal and optional AI tools. A windowed preview and a separate Fedora login offered two ways to try it.
