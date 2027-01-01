# Aster Desktop guides

[Project home](../README.md) · [Demo and screenshots](preview.md) · [Verified configurations](verification.md) · [Release history](releases.md)

Start with [Using Aster](usage.md) for keyboard shortcuts and everyday tasks. Press **F1** in the shell to search the [Aster User Guide](aster-guide.md) offline. Reopen [Quick Setup](settings.md#help-and-quick-setup) in **Aster Settings → System → Help & Setup**.

**Aster Desktop 1.0 Alpha 4** brings [Theme Studio](appearance.md), [per-display wallpapers](wallpapers.md#choose-a-display), [window and workspace transitions](windows.md#desktop-effects) and [recording quality controls](portals.md#record-a-video). Watch the [34-second demo](preview.md#alpha-4) or read the [test results and limitations](verification.md#alpha-4).

## Try the Alpha

Choose a download from the [1.0 Alpha 4 release](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.4). The [file list](packaging.md#release-files) explains the checksums and offline build inputs.

| Goal | First step |
| --- | --- |
| Explore without installing | Extract `Aster-Desktop-1.0-Alpha-4.zip` and open [Preview.html](../Preview.html) locally. |
| Run inside Plasma | On Fedora 45 x86-64, [build a windowed preview](../README.md#try-it-on-plasma). Your current desktop keeps managing applications. |
| Test a separate login | Read the [installation](packaging.md#try-the-package-in-a-test-machine) and [recovery](packaging.md#recover-a-session) steps first. The Fedora RPM is unsigned. Use a disposable VM and keep a working fallback desktop. |
| Upgrade a login | [Save your preferences](backups.md) and sign out of Aster before [upgrading from another desktop](updates.md#upgrading-an-unsigned-alpha). |

## Work on a project

| Guide | What you can do |
| --- | --- |
| [Project Workspaces](workspaces.md) | Open a folder, switch projects, launch [Project Apps](workspaces.md#project-apps) on demand and manage per-project access. |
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
| [Taskbar and Dock](taskbar.md) | Adjust size, fonts and visibility, hide individual tray icons and reorder pinned shortcuts. |
| [Start and Quick Launcher](launcher.md) | Browse app folders or initials, organize favorites and choose which view opens first. |
| [Lock Screen](lock-screen.md) | Pick a separate background and learn when to touch or swipe the fingerprint reader. |
| [Widgets](widgets.md) | Add a [scientific calculator](widgets.md#calculator), checklist, focus timer or unit converter, or build your own widget. |
| [Desktop Effects](windows.md#desktop-effects) | Set wobble, drag opacity and transition styles, or use Reduce Motion. |
| [Window management](windows.md) | Create [Snap Zones](windows.md#snap-zones), group or tab windows, keep one on top and undo a rearrangement with [Window Tools](windows.md#window-tools). |
| [Window overview](overview.md) | Find an existing window and switch with the keyboard. |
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
| [Displays](displays.md) | Arrange outputs, choose a primary display and set [Adaptive Sync (VRR)](displays.md#variable-refresh-rate-and-adaptive-sync) for each supported monitor. |
| [Startup Manager](startup.md) | Choose apps to open at Aster sign-in and check which launch requests succeeded. |
| [System Monitor history](system-history.md) | Inspect up to an hour of CPU, memory, GPU and temperature readings. |
| [Performance diagnostics](system-diagnostics.md) | Run a 10-second check for stutters and compare frame timings, shell delays and resource use by process. |
| [Screen Capture and sharing](portals.md) | Mark up a screenshot, record a video, keep a [picture-in-picture](portals.md#picture-in-picture) view or test screen sharing. |
| [Keyboard layouts](layouts.md) | Select input layouts and learn which session owns keyboard changes. |
| [Language and time](language.md) | Choose a language and set a consistent 12- or 24-hour clock. |
| [Default apps](default-apps.md) | Inspect application associations and choose handlers. |
| [Backups](backups.md) | Export preferences, review the contents and restore a profile. |
| [Updates and recovery](updates.md) | Verify a signed local release, preview a change, roll back or start in safe mode. |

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
