# Aster Desktop release history

[User guides](README.md) · [Compare test results](verification.md) · [Installation](packaging.md) · [Updates and rollback](updates.md)

These are Fedora 45 x86-64 prereleases. Use the source, shell, compositor and lock helper from one release. Keep a working alternative desktop and a backup before changing a login session.

## Beta 1 RC 1

[Download Beta 1 RC 1](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-beta.1.rc.1) · [Verify both signatures](updates.md#verify-the-beta-1-candidate) · [Screenshots](preview.md#beta-1-rc-1) · [Release checks](verification.md#beta-1-rc-1) · [Changes since Alpha 5](https://github.com/nchillsdale-source/Aster-Desktop/compare/v1.0.0-alpha.5...v1.0.0-beta.1.rc.1)

This first signed candidate brings together [Aster Studio](#alpha-6-development-notes), [desktop profiles and recovery](#alpha-7-development-notes), [Lumen transfers, Aster Canvas and the live window carousel](#alpha-8-development-notes).

- **Signed updates.** [Verify the RPM and checksum list](updates.md#verify-the-beta-1-candidate) before installing. In an already trusted beta, **Settings → System → Updates → Use Aster Beta Key** supplies the public key and full primary fingerprint. Installation remains a separate, confirmed step.
- **Setup and keyboard access.** Quick Setup and Accessibility keep explanations with the controls they describe. Settings shows the search count and navigation keys. A language change preserves your place in the desktop.
- **Browser and file transfers.** Search Settings for **Brave downloads** or **Firefox downloads**. Choose your browser, enable sharing and select **Prepare extension**. Follow the browser instructions using the extension folder or the Firefox manifest. Lumen can reuse an unchanged Alpha 8 extension. File jobs keep keyboard focus when their order changes. For a saved partial copy, reconnect the original drives and choose [Files → Interrupted Copies → Review Interrupted Copy → Resume Copy](transfers.md). Aster checks the saved bytes first.
- **Rendering and memory.** The 3D switcher prepares its fallback cards in smaller steps while live previews arrive. Software wallpaper rendering can reuse an unchanged scaled frame. The compositor releases closed windows that a preview service could previously keep in memory.
- **Local Assistant.** Smaller local contexts use a shorter desktop reference so the instructions leave room for a reply. Open the instruction viewer to check the active reference and permissions. It updates when you save changes.
- **Sign-out.** Aster checks which login owns the desktop portal and shared display settings before cleaning them up. Finish signing out before opening another graphical session on the same account.

The candidate RPM reports `1.0.0~beta.1~rc.1-5.fc45`. Revision 5 keeps the layout name and application ID in view when focus moves into a tab before its fields finish loading. It includes the fixes for closed overlays, graphics buffers, sign-out, large-text package verification and the warning when a transfer fills its destination. When disconnecting the last display also retires the last renderer, the compositor asks the system to reclaim unused memory.

### Moving from an alpha

1. Finish transfers, save your work and [export preferences](backups.md). Back up files and your [full profile](usage.md#files-and-limitations) separately, including your normal profile if you are using Safe Mode. Keep a copy of the previous RPM and any test-machine snapshot.
2. [Check both signatures](updates.md#verify-the-beta-1-candidate). [Upgrade from another desktop](updates.md#upgrading-an-unsigned-alpha). You can choose **Aster (Safe Mode)** for an initial check without modifying your regular settings.
3. Check your display profiles, shortcuts, window switcher and project settings on the first normal login. On older builds, a missing carousel preference uses automatic hardware detection. Select **Classic** in [Desktop Effects](carousel.md) if you prefer.
4. If you use [Browser Downloads](downloads.md), confirm each browser is connected. Keep sharing off if you do not use it. Browser installation and permission prompts still belong to the browser.
5. [Roll back](updates.md#return-to-the-previous-release) from another desktop if necessary. An earlier unsigned alpha needs a separately trusted recovery path. Downgrading the package leaves your profile in its current state.

## Alpha 8 development notes

- [Lumen Transfer Manager](transfers.md) adds a shared file queue, progress graphs, concurrency and speed controls, comparison and replacement options, optional byte verification, private history and review of interrupted copies. **Super+Shift+J** opens it from the desktop.
- [Browser Downloads](downloads.md) lets you manage browser-owned downloads from Lumen. Prepare the connector for your browser in **Settings → Apps & Tools → Transfer Manager**. Loading and granting access to the extension is a separate step.
- [Aster Canvas](canvas.md) puts project desktops on one live map. Zoom in, focus a window or move it to another project using the pointer or keyboard.
- [3D Carousel](carousel.md) shows live window contents across the active display behind the taskbar or Dock. Choose **Classic** or **3D Carousel** in **Desktop → Effects**. Turn off **Live window previews** to use app icons on the ring. Classic remains available on every system, including software-rendered sessions.

Upgrade the shell and compositor together. An older compositor cannot confirm acceleration for 3D. Before rolling back, finish file transfers, review interruptions and remove any [browser connections](downloads.md#privacy-and-removal) that the older shell cannot serve. See [backup compatibility](backups.md) before importing settings on a previous release.

## Alpha 7 development notes

The [development build](README.md#profiles-presentation-and-recovery) adds four searchable pages. [Desktop Time Machine](time-machine.md) starts with automatic history off. [Presentation Mode](presentation-mode.md) lasts for the current sign-in. [Audio Profiles](audio-profiles.md) affects only apps you save. [Display Profiles](display-profiles.md) requires a confirmed preview to switch setups.

**Before returning to an earlier build**, finish or cancel pending restores in **System → Backup & Restore**. If you want to undo an Alpha 7 selective restore, complete the undo in Alpha 7 first. Earlier builds cannot read plans with individual setting selections. Export a portable backup before switching versions.

### Private settings after an upgrade

Aster creates private settings files automatically. If you copied a profile from a backup, check the affected file before changing permissions. The default directory is `~/.config/aster-desktop/`. New profile directories use mode `0700`. Existing directories must belong to your account and deny writes by other users and groups.

Keep the following files private to your account. Use ordinary files with a single name, owned by you, with read and write access for you alone (mode `0600`). Avoid symbolic links and hard links. Leave missing files alone. Aster creates them as needed.

| If this stops working | Check |
| --- | --- |
| Project access or reopening apps | `workspaces.json` and the affected profile’s `project-apps.json` |
| Calendar reminders or Clipboard History | `calendar.json` and `tray.json` |
| Login apps or startup records | `startup-apps.json`, `startup-insights.json` and `startup-insights-history.json` |
| Lumen tags or saved searches | `lumen-tags.json` and `lumen-searches.json` |
| Saved device choices | `audio-profiles.json` and `display-profiles.json` |
| Checkpoints or a scheduled restore | `desktop-checkpoints.json` and `restore-plan.json` |

If Aster cannot read the saved clipboard preference, collection starts paused. An unreadable workspace index leaves Home available and project editing blocked. Keep a copy before repairing a file. Verify where it came from and who owns it. If you are unsure, restore a known good private copy. Sign back in after repairs so Aster can reread the choices.

## Alpha 6 development notes

- [Aster Studio](studio-images.md) lets you highlight or redact a screenshot and recognize text offline. Choose [audio and instant replay](studio-recording.md) when recording, then [trim the result or export a GIF](studio-clips.md).
- Press **Ctrl+Alt+B** to [prepare a bug report](bug-report.md), choose evidence and review a draft before sharing. You can also [ask Assistant to explain selected evidence](troubleshooting.md).

See the [Alpha 6 test results](verification.md#alpha-6-development-checks) for the tested capture, export and privacy workflows.

## 1.0 Alpha 5

[Download Alpha 5](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.5) · [Screenshots](preview.md#alpha-5) · [Release checks](verification.md#alpha-5) · [Source changes](https://github.com/nchillsdale-source/Aster-Desktop/compare/v1.0.0-alpha.4...v1.0.0-alpha.5)

### Coming from Alpha 4

[Back up your preferences](backups.md), save your work and sign out of Aster. [Upgrade from another desktop](https://github.com/nchillsdale-source/Aster-Desktop/blob/v1.0.0-alpha.5/docs/packaging.md#try-the-package-in-a-test-machine) with the unsigned Alpha 5 Fedora 45 RPM. Keep a trusted copy of the [previous release](updates.md#returning-from-alpha-5-to-alpha-4). A package downgrade leaves your files and preferences in place.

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

Sign out of Aster and [upgrade from another desktop](https://github.com/nchillsdale-source/Aster-Desktop/blob/v1.0.0-alpha.4/docs/packaging.md#try-the-package-in-a-test-machine). The Alpha 4 trial RPM is unsigned. A [preferences backup](backups.md) can transfer your applied design and switching choices separately. Export other saved designs individually. Keep a separate backup of personal files and projects. A [package rollback](updates.md#returning-from-alpha-4-to-alpha-3) leaves user data in place.

## 1.0 Alpha 3

[Download Alpha 3](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.3) · [Lumen recording](preview.md#alpha-3) · [Alpha 3 guide](https://github.com/nchillsdale-source/Aster-Desktop/blob/v1.0.0-alpha.3/docs/aster-guide.md) · [Test results](verification.md#alpha-3)

Custom Snap Zones, window groups and tabs, live taskbar previews, Gaming Mode, performance diagnostics and per-app sound controls arrived alongside new Start views, lock screen options and desktop widgets. Lumen gained per-folder views, background folder totals, archive extraction and an image editor. Print Screen added markup, silent video and Picture-in-Picture.

## 1.0 Alpha 2

[Download Alpha 2](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2) · [9-minute desktop tour](preview.md#desktop-walkthrough) · [Alpha 2 guide](https://github.com/nchillsdale-source/Aster-Desktop/blob/v1.0.0-alpha.2/docs/aster-guide.md) · [Test results](verification.md#published-10-alpha-2)

The walkthrough follows a project from login to sign-out, including Lumen, widgets, terminal tabs, reviewed changes and local model tools. The recording uses example data and simulated responses.

## 1.0 Alpha

[Download the first alpha](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.1) · [First release notes](verification.md#published-10-alpha)

The first release bundled the Rust and Wayland desktop, project workspaces, terminal and optional AI tools. A windowed preview and a separate Fedora login offered two ways to try it.
