# Aster Desktop guides

[Project home](../README.md) · [Demo and screenshots](preview.md) · [Verified configurations](verification.md) · [Release history](releases.md)

Start with [Using Aster](usage.md) for keyboard shortcuts and everyday tasks. Press **F1** in the shell to search the [Aster User Guide](aster-guide.md) offline. Reopen [Quick Setup](settings.md#help-and-quick-setup) in **Aster Settings → System → Help & Setup**.

**[Aster Desktop 1.0 Beta 1 RC 1](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-beta.1.rc.1)** is a signed prerelease for Fedora 45 x86-64. See [what changed](releases.md#beta-1-rc-1), [verify the downloads](updates.md#verify-the-beta-1-candidate) and review the [test results and limitations](verification.md#beta-1-rc-1) before changing your login.

The desktop includes [HDR10 output and calibration](displays.md#calibrate-hdr), [monitor color profiles](displays.md#color-and-brightness) and [precise fractional scaling](displays.md#change-the-layout). You can now [move windows between projects](overview.md#move-a-window-between-projects), [save a search in Lumen](lumen.md#advanced-and-saved-searches) and [compare memory at sign-in](startup.md#compare-sign-ins).

[Explore the screenshots](preview.md#beta-1-rc-1) · [Upgrading from an alpha](updates.md#upgrading-an-unsigned-alpha) · [Recover a session](packaging.md#recover-a-session)

## Transfers, projects and window switching

- **Super+Shift+J** opens [Lumen Transfer Manager](transfers.md). Manage files across windows or [connect Brave and other browsers](downloads.md).
- **Super+Shift+Space** opens [Aster Canvas](canvas.md). Find windows across project desktops and move them with a drag or **Ctrl+M**.
- **Alt+Tab** cycles through recent windows. [Choose Classic or 3D Carousel](carousel.md) under Desktop Effects. The carousel fills the active display with live window previews behind the taskbar or Dock. It requires confirmed hardware rendering. Turn off **Live window previews** to use app icons.

## Profiles, presentation and recovery

| Goal | Where to start |
| --- | --- |
| [Go back to one setting or window layout](time-machine.md) | Press **Super+Shift+T** to open Desktop Time Machine. |
| [Hide personal details before sharing](presentation-mode.md) | Press **Ctrl+Alt+H**. Confirm that the panel says **End presentation**. |
| [Remember an app’s sound](audio-profiles.md) | Press **Ctrl+Alt+U** while the app is playing. |
| [Switch between monitor setups](display-profiles.md) | Press **Ctrl+Alt+D** in an Aster login to save or try a setup. |

## Aster Studio and troubleshooting

| Goal | Where to start |
| --- | --- |
| [Highlight, hide details or read text offline](studio-images.md) | Press **Print Screen** and take a screenshot of an area. Review your edits before saving. |
| [Record with sound or instant replay](studio-recording.md) | Choose **Record Video → Audio & Replay**. Audio and replay start off. |
| [Trim a video or create a GIF](studio-clips.md) | Open **Settings → Connections → Screen Sharing → Trim or Export GIF**. Live capture can stay off. |
| [Report a bug](bug-report.md) | Press **Ctrl+Alt+B** to choose the evidence and edit a local draft. |
| [Troubleshoot with Assistant](troubleshooting.md) | Choose **Explain Results** in System Monitor after a performance check, or open **Reports** under **System** in Settings. |

## Try the candidate

Use the [release file list](packaging.md#release-files) to choose the downloads for your setup. [Check the signed list](updates.md#verify-the-beta-1-candidate) before opening files or building from source.

| Goal | First step |
| --- | --- |
| Explore without installing | Open the standalone `Aster-preview.html` or `Lumen.html` tour. For the full gallery, extract `Aster-Desktop-1.0-Beta-1-RC1.zip` and open [Preview.html](../Preview.html). |
| Run inside Plasma | On Fedora 45 x86-64, [build a windowed preview](../README.md#try-it-on-plasma). Your current desktop keeps managing applications. |
| Test a separate login | [Verify the signed RPM](updates.md#verify-from-a-terminal) and read the [installation](packaging.md#try-the-package-in-a-test-machine) and [recovery](packaging.md#recover-a-session) steps. Use a disposable VM and keep a working fallback desktop. |
| Upgrade a login | [Export preferences](backups.md), back up your full profile and files, then sign out of Aster before [upgrading from another desktop](updates.md#upgrading-an-unsigned-alpha). |

## Work on a project

| Guide | What you can do |
| --- | --- |
| [Project Workspaces](workspaces.md) | Open a folder, manage access and [choose which apps to reopen at sign-in](workspaces.md#reopen-apps-at-sign-in). |
| [Report a Bug](bug-report.md) | Choose logs and readings, redact a draft and review an optional screenshot before sharing |
| [Troubleshoot with Assistant](troubleshooting.md) | Ask about selected evidence with a local model outside regular chat |
| [Troubleshooting](agents.md#troubleshoot-an-error) | Start an editable error report from any app or review output from the built-in terminal. |
| [AI Tools](settings.md#find-ai-tools) | Check loaded local models, keep a project handoff note and find the troubleshooting shortcuts. |
| [Agent Center](agents.md) | Review the task and destination, run it, inspect activity, cancel work and undo eligible edits. |
| [Files and commands](agent-context.md) | [Search eligible files](agent-context.md#search-project-files), choose excerpts, review a proposed change and understand which checks can run. |
| [Local MCP](mcp-clients.md) | Connect a compatible local client, select the information it can read and disconnect it. |
| [External clients](client-integrations.md) | Identify the programs Aster can call directly, what leaves the computer and which integrations remain limited. |
| [Terminal](terminal.md) | Use the drop-down terminal, keep tabs by workspace and adjust placement, opacity and font. |
| [Lumen](lumen.md) | [Reveal downloads](default-apps.md#show-in-folder), browse folders side by side, preview files, [run an AppImage](lumen.md#run-an-appimage) and use [File Tools](lumen.md#file-tools) for the shelf, tags, batch rename, archives, disk scans, checksums and network folders. |

## Personalize the desktop

| Guide | What you can do |
| --- | --- |
| [Aster Settings](settings.md) | Browse seven alphabetical groups or search by a page name, sidebar label or task. |
| [Taskbar and Dock](taskbar.md) | Choose [Wave magnification](taskbar.md#dock-magnification), set hide animations, resize the panel and reorder pins. |
| [Start and Quick Launcher](launcher.md) | Browse apps, organize favorites and choose what **Super+A** opens. |
| [Command Palette](launcher.md#command-palette) | Search apps, settings, windows, projects and [files on mounted drives](launcher.md#find-files-and-drives). |
| [Lock Screen](lock-screen.md) | Pick a separate background and learn when to touch or swipe the fingerprint reader. |
| [Widgets](widgets.md) | Add a [scientific calculator](widgets.md#calculator), checklist, focus timer or unit converter and [align widgets to a grid](widgets.md#align-widgets). |
| [Desktop Effects](windows.md#desktop-effects) | Set wobble, drag opacity and transition styles, or use Reduce Motion. |
| [Window management](windows.md) | Save [Snap Zones](windows.md#snap-zones) and [window layouts](windows.md#save-and-restore-a-layout) per project. Group, tab or rearrange windows with [Window Tools](windows.md#window-tools). |
| [Window Overview](overview.md) | Switch windows, move an app to a project or share it across workspaces. |
| [Calendar](calendar.md) | Plan a multi-day event, choose its marker color and manage tasks, alarms and reminders. |
| [Tray](tray.md) | Inspect notifications, pause interruptions, manage clipboard history and open the bin in Lumen. |
| [App indicators](indicators.md) | Find supported background applications and use the actions they provide. |
| [Theme Studio](appearance.md) | Preview and share colors, glass, shadows and window decorations. |
| [Wallpapers](wallpapers.md) | Set a scene for each display, follow local time, adjust playback or import an SVG. |
| [SVG animation](svg-animation.md) and [CSS keyframes](svg-css.md) | Author animations using the supported elements, attributes and timing rules. |

## Configure a session

| Guide | What you can do |
| --- | --- |
| [Devices](devices.md) | Check sound, networking, Wi-Fi, Bluetooth and power controls before applying real changes. |
| [Gaming Mode and Performance Overlay](gaming.md) | Quiet interruptions and check display timing, CPU and GPU load. Adjust volume by app in the [App Mixer](devices.md#app-mixer). |
| [Displays](displays.md) | Adjust scale, color, HDR10, [Adaptive Sync](displays.md#variable-refresh-rate-and-adaptive-sync) and [X11 scaling](displays.md#desktop-and-legacy-app-scaling). |
| [Startup Manager](startup.md) | Choose apps to open at Aster sign-in and check which launch requests succeeded. |
| [Startup Insights](startup.md#startup-insights) | Check why a process is running and compare memory across sign-ins. |
| [System Monitor history](system-history.md) | Inspect up to an hour of CPU, memory, GPU and temperature readings. |
| [Performance diagnostics](system-diagnostics.md) | Run a 10-second check for stutters and compare frame timings, shell delays and resource use by process. |
| [Aster Studio screenshots](studio-images.md) | Highlight a passage, redact a private detail or read text offline |
| [Aster Studio recording](studio-recording.md) | Add sound, try hardware encoding or save an instant replay |
| [Trim or Export GIF](studio-clips.md) | Save a selected range as a new WebM or silent animation |
| [Screen Capture and sharing](portals.md) | Mark up a screenshot, record a video, keep a [picture-in-picture](portals.md#picture-in-picture) view or test screen sharing. |
| [Keyboard layouts](layouts.md) | Select input layouts and learn which session owns keyboard changes. |
| [Language and time](language.md) | Choose a language and set a consistent 12- or 24-hour clock. |
| [Default apps](default-apps.md) | Inspect application associations and choose handlers. |
| [Backups](backups.md) | Export preferences, review the contents and restore a profile. |
| [Updates and recovery](updates.md) | Verify a downloaded RPM, preview a change, roll back or start in safe mode. |

## Build, test and extend

| Guide | What it covers |
| --- | --- |
| [Development](development.md) | Build dependencies, launcher options, architecture and repeatable test commands. |
| [Aster compositor](compositor.md) | Upstream source, Aster changes, signed build inputs and offline builds. |
| [Fedora login](packaging.md) | Download or build the RPM, inspect it, try a separate login and recover a session. |
| [Verification](verification.md) | Release checks, measured resource use and hardware that still needs testing. |
| [Window and gaming controls](desktop-patterns.md) | Compare an ultrawide layout, window tools and gaming options with other desktops. |
| [Upstream references](research.md) | Primary protocol, platform and accessibility documentation behind the implementation. |
| [Rust modules](../src/README.md) | A file-by-file map of the implementation. |
| [Tests](../tests/README.md) | Coverage, dependencies and isolation of the integration fixtures. |
| [Scripts](../scripts/README.md) | Launch, build, verification and packaging helpers. |
| [Artwork and themes](../assets/README.md) | Icon families, wallpaper sources, styles and compositor defaults. |
| [Examples](../examples/README.md) | A small animated SVG and user widget templates. |

The [preview gallery](preview.md) describes the recordings and screenshots in [`media/`](media/). Download the repository and open [`Preview.html`](../Preview.html) for the offline gallery.
