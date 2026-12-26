# Aster Desktop guides

[Project home](../README.md) · [Demo and screenshots](preview.md) · [Verified configurations](verification.md)

Start with [Using Aster](usage.md) for keyboard shortcuts and everyday tasks. Press **F1** in the shell to search the [Aster User Guide](aster-guide.md) offline. Reopen [Quick Setup](settings.md#help-and-quick-setup) in **Aster Settings → System → Help & Setup**.

These guides cover **Aster Desktop 1.0 Alpha 2**. Explore the [new features and screenshots](preview.md#current-source), then check [what was tested](verification.md#current-source) before choosing a session.

## Try the Alpha

Choose a download from the [1.0 Alpha 2 release](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2). The [file list](packaging.md#release-files) explains the checksums and offline build inputs.

| Goal | First step |
| --- | --- |
| Explore without installing | Extract `Aster-Desktop-1.0-Alpha-2.zip` and open [Preview.html](../Preview.html) locally. |
| Run inside Plasma | On Fedora 45 x86-64, [build a windowed preview](../README.md#try-it-on-plasma). Your current desktop keeps managing applications. |
| Test a separate login | Read the [installation](packaging.md#try-the-package-in-a-test-machine) and [recovery](packaging.md#recover-a-session) steps first. The Fedora RPM is unsigned. Use a disposable VM and keep a working fallback desktop. |

## Work on a project

| Guide | What you can do |
| --- | --- |
| [Project Workspaces](workspaces.md) | Open a folder, switch projects, choose startup apps and manage per-project access. |
| [Troubleshooting](agents.md#troubleshoot-an-error) | Start an editable error report from any app or review output from the built-in terminal. |
| [AI Tools](settings.md#find-ai-tools) | Check loaded local models, keep a project handoff note and find the troubleshooting shortcuts. |
| [Agent Center](agents.md) | Review the task and destination, run it, inspect activity, cancel work and undo eligible edits. |
| [Files and commands](agent-context.md) | [Search eligible files](agent-context.md#search-project-files), choose excerpts, review a proposed change and understand which checks can run. |
| [Local MCP](mcp-clients.md) | Connect a compatible local client, select the information it can read and disconnect it. |
| [External clients](client-integrations.md) | Identify the programs Aster can call directly, what leaves the computer and which integrations remain limited. |
| [Terminal](terminal.md) | Use the drop-down terminal, keep tabs by workspace and adjust placement, opacity and font. |
| [Lumen](lumen.md) | Choose a view, adjust spacing, preview files, manage tabs and work with removable storage and the Recycle Bin. |

## Personalize the desktop

| Guide | What you can do |
| --- | --- |
| [Aster Settings](settings.md) | Search all seven groups and distinguish session, profile, workspace and computer settings. |
| [Taskbar and Dock](taskbar.md) | Change layout, visibility and tray placement, and reorder pinned shortcuts. |
| [Start and Quick Launcher](launcher.md) | Choose a Start layout, organize favorites and search installed apps. |
| [Widgets](widgets.md) | Add project information or build a custom widget from a template. |
| [Desktop Effects](windows.md#desktop-effects) | Set wobble, drag opacity and transition styles, or use Reduce Motion. |
| [Window management](windows.md) | Snap, move and restore windows, set app rules and opt into XWayland. |
| [Window overview](overview.md) | Find an existing window and switch with the keyboard. |
| [Calendar](calendar.md) | Plan a multi-day event, choose its marker color and manage tasks, alarms and reminders. |
| [Tray](tray.md) | Inspect notifications, pause interruptions, manage clipboard history and open the bin in Lumen. |
| [App indicators](indicators.md) | Find supported background applications and use the actions they provide. |
| [Wallpapers](wallpapers.md) | Choose a scene, adjust playback, check graphics support or import an SVG. |
| [SVG animation](svg-animation.md) and [CSS keyframes](svg-css.md) | Author animations using the supported elements, attributes and timing rules. |

## Configure a session

| Guide | What you can do |
| --- | --- |
| [Devices](devices.md) | Check sound, networking, Wi-Fi, Bluetooth and power controls before applying real changes. |
| [Displays](displays.md) | Arrange outputs, choose a primary display and confirm or revert proposed changes. |
| [Portals](portals.md) | Check screenshot and screen-sharing support and diagnose missing portal backends. |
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
| [Upstream references](research.md) | Primary protocol, platform and accessibility documentation behind the implementation. |
| [Rust modules](../src/README.md) | A file-by-file map of the implementation. |
| [Tests](../tests/README.md) | Coverage, dependencies and isolation of the integration fixtures. |
| [Scripts](../scripts/README.md) | Launch, build, verification and packaging helpers. |
| [Artwork and themes](../assets/README.md) | Icon families, wallpaper sources, styles and compositor defaults. |
| [Examples](../examples/README.md) | A small animated SVG and user widget templates. |

The [preview gallery](preview.md) describes the recordings and screenshots in [`media/`](media/). Download the repository and open [`Preview.html`](../Preview.html) for the offline gallery.
