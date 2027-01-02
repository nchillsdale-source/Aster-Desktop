# Backup & restore

Press **Ctrl+Alt+S**, open **System → Backup & Restore**. Use a portable JSON file to move preferences between Aster profiles or return to a known layout. A backup covers the current profile's saved settings. The Plasma window and dedicated Aster login use the main profile. Nested Aster uses its own [profile](workspaces.md#profiles).

For a local history, open [Desktop Time Machine](time-machine.md) with **Super+Shift+T**. It uses the same preference groups and supports restoring individual settings. Both pages share one schedule and one undo point. After a selective restore, **Review Undo** reverses only the previously restored settings within the groups you check. Checkpoints, saved window positions, audio profiles and display profiles stay on this computer.

## Export a backup

1. Select **Export** and tick the groups you want to keep. The count shows how many groups will be included. Select at least one.
2. Choose **Browse** to select a destination folder or enter a full filename ending in `.json`. The suggested name includes the local date and time. Paths beginning with `~/` use your home folder.
3. Choose **Save Backup**. Aster creates a new file outside its profile. If a file already exists, choose another name.

| Group | Included settings |
| --- | --- |
| Taskbar & Dock | Layout, alignment, sizes, spacing, opacity, labels, visibility, built-in controls, clock format, [Wave magnification](taskbar.md#dock-magnification) and hide animations |
| Home Start Menu | Accent, list or grid, density, search position and opening view, including Categories and A–Z |
| Terminal | Size and position percentages, font size and opacity |
| Home wallpaper playback | Fit, smoothing, sampling rate and pause state |
| Tool windows | Size, position, snapping and maximized state of Aster tools |
| Mouse | Pointer speed, acceleration, smoothing, primary button, wheel direction and scroll speed |
| Desktop Effects | Wobble, strength, damping, drag opacity, window animation styles and duration |
| Switching | Workspace and Alt+Tab animations, their shared duration and the preferred [Alt+Tab switcher](carousel.md) |
| Theme Studio | The applied colors, glass and window decorations. Saved names and personal theme collections stay local. |
| Accessibility | Interface text size, high contrast and reduced motion |
| Language and dates | English or Spanish, date order and the first day of the week |
| Lumen File Views | Default layout and the icon size and spacing for each of the five views |
| [Aster Canvas](canvas.md) | Starting zoom, whether to show window titles and minimized windows, and the zoom animation |
| [Transfer Manager](transfers.md) | Simultaneous file transfers, shared speed limit and verification of new copies |
| Lock Screen Keyboard | Whether to show the keyboard layout while unlocking |

**Canvas** saves only display choices. Window titles, app icons and project maps stay out of the file. **Switching** excludes [Live window previews](carousel.md#choose-what-the-carousel-shows) and window contents. Restore and undo keep the current profile's preview choice. Aster checks the current desktop's graphics support before using **3D Carousel**. If it cannot confirm hardware acceleration, Alt+Tab uses **Classic**.

**Transfer Manager** saves a speed limit of zero as **Unlimited speed**. Transfer notifications, history and recovery preferences, filenames, queued jobs and interrupted copies stay local. Browser connections and the permission to share downloads also stay on the original computer. Restoring or undoing a backup leaves those choices alone.

Lumen’s per-folder choices, size cache, color tags, File Tools preferences and temporary file shelf entries are excluded. The shelf clears when the last Lumen window closes. Lock screen pictures, widget contents and calculator history stay local.

The backup also excludes [saved searches](lumen.md#advanced-and-saved-searches), [Startup Insights](startup.md#startup-insights) preferences and history, launch lists, reopening approvals, project window assignments, saved layouts and Snap Zones. Restoring a settings backup cannot enroll a sign-in app or enable memory sampling.

Only selected groups change. Backups from before Alpha 8 leave Canvas and Transfer Manager alone. If you restore **Switching** from an older backup, the switcher returns to its automatic default. When exporting for Alpha 7, uncheck **Switching**, **Aster Canvas** and **Transfer Manager** so that the older version can read the file.

Automatic window history, app placement rules, automatic lock, network profiles, account-wide application defaults, Quick Setup status and thumbnail permissions stay on the original machine. [Display configuration](displays.md#recovery-and-limits) also stays local, including scale, monitor calibration and HDR settings. Keep the original ICC or ICM files if you plan to import them again. Project search access, terminal text sharing, session handoffs and model refresh choices also stay local.

The file contains plain text. It excludes projects, private paths, personal notes, calendar entries, clipboard history, app pins and favorites, font names, wallpaper art, credentials, AI history, commands and approvals. Home settings refer to the Home workspace, even if you export while working in a project. Keep separate copies of any personal files you need.

## Review and restore

1. Select **Restore**, choose the backup file and click **Review Backup**. Aster displays the export time in your current time zone.
2. Check the groups you want to restore. The counts compare the file with your saved preferences. Expand **Compare with Saved Settings** to see each difference from saved value to backup value. **Inspect All Values in This Backup** shows the exact JSON. A `null` value returns an option to its default. Unchecked groups stay unchanged.
3. Choose **Restore on Next Start**. Check the listed groups and date. Aster stores the reviewed choices privately, so you can disconnect the drive containing the backup. To withdraw the request, choose **Cancel Restore** before the next start.
4. Close and reopen that Aster profile. For a dedicated login, save your work, sign out and sign back in. Returning to an already running desktop does not apply the restore.

If Aster cannot read a group safely, the review explains the issue and leaves that group unchecked. Correct the problem and reopen the backup to include it. Comparison counts reflect the saved values at review time. A selected group also replaces later changes you save before restarting.

After a successful change, **Review Undo** lets you select groups from the previous settings. Choose **Undo on Next Start** and reopen the profile. Aster keeps one undo point. Each successful restore or undo replaces it.

Restoring a backup from a fresh profile returns the taskbar and Dock to their separate defaults. The Dock starts centered and the taskbar starts left-aligned.

## If a restore is interrupted

Aster checks the profile under its exclusive lock before loading the desktop. It validates all selected files, records the previous values, then replaces each changed file atomically. If a write fails, Aster attempts to roll back immediately. On an interrupted start it retries recovery at the next launch, preserving newer edits to individual settings.

A failed restore still lets you open the desktop. Check the reported file, free disk space and profile permissions. A pending restore can be cancelled until writing begins. If recovery is incomplete, preserve `restore-plan.json` in the [profile directory](usage.md) and reopen Aster after correcting the problem. That private record contains transferable settings for staging, recovery and undo. It is separate from the portable export.

## File checks

Aster accepts regular local files up to 64 KiB in the version 1 `aster-settings` format. It rejects symlinks, duplicate JSON keys, unexpected fields, incomplete groups, out-of-range values and unknown versions. Aster creates the file with owner-only permissions where supported. The destination filesystem must support atomic creation without overwriting existing files.

The source checks use temporary profiles and private displays.

```sh
./dev cargo test --locked --bin aster-desktop backups::
scripts/test-wayland portable_preferences
scripts/test-wayland --nested portable_preferences
```
