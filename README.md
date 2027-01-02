# Aster Desktop · 1.0 Beta 1 RC 1

<img src="assets/aster.svg" alt="" width="68" align="right">

**Aster is a Wayland desktop for Linux that organizes your work by project.** Open a folder as a project in [Lumen](docs/lumen.md), then give it a window layout, terminal tabs, widgets and pinned apps. When you switch projects, Aster puts one set of windows away and brings the other back. Aster is written in Rust. [AI tools](#use-ai-on-your-terms) are optional.

**[Download Beta 1 RC 1](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-beta.1.rc.1)** · [Verify the signatures](docs/updates.md#verify-the-beta-1-candidate) · [What’s new](#whats-new-in-beta-1) · [Screenshots](docs/preview.md#beta-1-rc-1) · [User guides](docs/README.md)

[![Aster’s full-screen Alt+Tab carousel turns between Lumen and a weekend itinerary. Six more live windows curve around the desktop behind the Dock.](docs/media/beta1-carousel.png)](docs/media/beta1-carousel.png)

**[Watch the six-second carousel demo](https://github.com/nchillsdale-source/Aster-Desktop/releases/download/v1.0.0-beta.1.rc.1/Aster-Live-Carousel.mp4)** · [Timed descriptions](docs/media/beta1-carousel.vtt) · [How the demo was captured](docs/preview.md#beta-1-rc-1)

## Try Beta 1 RC 1

This **Fedora 45 x86-64 prerelease** is for testing. The RPM and checksum list are signed. [Check the primary key fingerprint independently](docs/updates.md#verify-the-beta-1-candidate) before trusting the files.

| Start here | What to open |
| --- | --- |
| Explore without installing | Add the [Aster tour](https://github.com/nchillsdale-source/Aster-Desktop/releases/download/v1.0.0-beta.1.rc.1/Aster-preview.html) or the [Lumen tour](https://github.com/nchillsdale-source/Aster-Desktop/releases/download/v1.0.0-beta.1.rc.1/Lumen.html) to the [preview files](docs/packaging.md#release-files). [Verify your files](docs/updates.md#verify-the-beta-1-candidate) and open the HTML locally. |
| Run a preview on Plasma | [Build from the verified desktop ZIP](#try-it-on-plasma). Try Aster in a window before choosing it as a login session. |
| Install or upgrade | [Get the signed package and matching files](docs/packaging.md#release-files), back up your profile and [install from another desktop](#install-alongside-plasma). Keep a working recovery option. |

[Release notes](docs/releases.md#beta-1-rc-1) · [Test results and hardware limits](docs/verification.md#beta-1-rc-1) · [First-session checklist](docs/verification.md#first-desktop-session) · [Report a problem](docs/bug-report.md)

## What’s new in Beta 1

### Move between windows and projects

**Alt+Tab** opens a full-screen [3D carousel](docs/carousel.md) on supported hardware. Live previews let you tell two windows apart even when their titles match. The taskbar or Dock stays in front. Aster defaults to **Classic** when it can’t confirm hardware rendering. Choose either view in **Settings → Desktop → Effects → Alt+Tab switcher**.

Press **Super+Shift+Space** for [Aster Canvas](docs/canvas.md). Zoom out to find a project, drag a window to a different desktop or use **Ctrl+M** to move it with the keyboard. Keep a music player or reference window on every workspace.

| [Northlight desktop](docs/wallpapers.md) | [Windows in Canvas](docs/canvas.md) |
| --- | --- |
| [![A clock, System Monitor and Quick Note sit over the Northlight wallpaper above a full-width taskbar.](docs/media/beta1-desktop.png)](docs/media/beta1-desktop.png) | [![Home is selected in Canvas. All Workspaces lists the User Guide, Settings and Lumen.](docs/media/beta1-canvas-windows.png)](docs/media/beta1-canvas-windows.png) |

### Manage file transfers and browser downloads

Open [Lumen File Manager](docs/lumen.md) with **Super+E**. Press **Ctrl+J** in Lumen or **Super+Shift+J** anywhere on the desktop to open [Transfer Manager](docs/transfers.md).

- **Files · Ctrl+1** collects copies and moves from every Lumen window. Pause or reorder work, set a speed limit, compare conflicting files and verify completed copies. If a drive disconnects, reconnect it and review [Interrupted Copies](docs/transfers.md).
- **Browser · Ctrl+2** shows downloads from [browsers you connect](docs/downloads.md). Pause, resume, cancel or show a file in its folder. Sharing starts only after you enable it and load the extension. The browser still manages speed, recovery and safety checks. Private downloads stay out of Lumen.

| [Lumen File Manager](docs/lumen.md) | [Brave downloads](docs/downloads.md) |
| --- | --- |
| [![Lumen lists the Northlight project files and previews Dusk on the lake.png in the right pane.](docs/media/beta1-files.png)](docs/media/beta1-files.png) | [![Trail markers.csv is downloading at 43%. Slope samples.csv is paused at 53%. Lake readings.csv is ready to show in its folder.](docs/media/beta1-brave.png)](docs/media/beta1-brave.png) |

[See the file queue](docs/media/beta1-queue.png) · [Connect a browser](docs/downloads.md) · [Try the Lumen tour](https://github.com/nchillsdale-source/Aster-Desktop/releases/download/v1.0.0-beta.1.rc.1/Lumen.html)

### Profiles, presentation and recovery

Press **Ctrl+Alt+S** to search [Aster Settings](docs/settings.md). Try **Quick Setup**, **Brave downloads**, **3D Alt-Tab** or **beta key**. Press **F1** for the offline guide.

| Shortcut | Page | What you can do |
| --- | --- | --- |
| **Super+Shift+T** | [Desktop Time Machine](docs/time-machine.md) | Compare checkpoints, restore one setting on the next start or move matching windows now. Automatic checkpoints are optional. |
| **Ctrl+Alt+H** | [Presentation Mode](docs/presentation-mode.md) | Hide widgets, notification banners and private Aster details while presenting. Check your open apps before sharing. |
| **Ctrl+Alt+U** | [Audio Profiles](docs/audio-profiles.md) | Remember an app’s volume and preferred output, including when headphones reconnect. |
| **Ctrl+Alt+D** | [Display Profiles](docs/display-profiles.md) | Save monitor layouts, scale, refresh rate, HDR and picture settings. Confirm a change within 15 seconds to keep it. |

| [Display Profiles](docs/display-profiles.md) | [Audio Profiles](docs/audio-profiles.md) |
| --- | --- |
| [![The Gaming profile previews HDR at 137.5% scale on one screen and a rotated second screen with an ICC profile.](docs/media/beta1-display-profiles.png)](docs/media/beta1-display-profiles.png) | [![Music plays through Headphones at 38% volume. Restore saved profiles automatically is checked.](docs/media/beta1-audio-profiles.png)](docs/media/beta1-audio-profiles.png) |

[Choose a layout](docs/media/beta1-setup.png) · [Restore a preference](docs/media/beta1-restore.png) · [Verify a signed update](docs/media/beta1-verify.png)

### Aster Studio and troubleshooting

Press **Print Screen** to open [Aster Studio](docs/studio-images.md). Highlight text, redact private details or [extract text on your device](docs/studio-images.md#extract-text-on-this-device). You can also [record a screen with optional sound or instant replay](docs/studio-recording.md) and [trim clips or export a GIF](docs/studio-clips.md).

[![Aster Studio’s redaction tool covers a sample access code in black. The meeting point below is highlighted in green.](docs/media/beta1-studio-redact.png)](docs/media/beta1-studio-redact.png)

- **Ctrl+Alt+B** opens a [bug report draft](docs/bug-report.md). Choose logs and readings, remove private details and optionally attach a redacted screenshot. You decide what to copy or submit.
- Choose **Explain Results** after a performance check or [ask Assistant about selected evidence](docs/troubleshooting.md). Review the exact text before sending it to a local model. The reply cannot run desktop commands.

### Performance and testing

In a 3440 × 1440 software-rendered test session, the compositor used about **236 MiB** of proportional memory after 128 Settings open-and-close cycles, down from about **1,035 MiB** before the fixes. [See the workload and limits](docs/verification.md#performance-observations). The release checks included 352 graphical tests, five consecutive sign-ins, three virtual suspend and wake cycles, and real downloads in Brave, Brave Origin, Firefox and Chromium using temporary profiles.

## Displays, projects and customization

### HDR10, color profiles and fractional scaling

Sign in to Aster and open **Settings → Devices → Displays**. Select a monitor to tune its picture. Choose **Apply** to try a change, then **Keep Changes** within 15 seconds. If the screen goes blank, wait for Aster to restore the previous settings.

- **[HDR10 output](docs/displays.md#calibrate-hdr)** lets you use HDR content and standard apps side by side. Aster’s compositor reads color information from compatible Wayland apps and sends a 10-bit PQ signal with BT.2020 color to supported displays. Set peak brightness for highlights, then adjust **SDR white** for everyday apps. Move Settings to that screen to compare the calibration patches.
- **[SDR color profiles](docs/displays.md#color-and-brightness)** let you use native colors, choose sRGB where available or import an ICC or ICM monitor profile. Aster supports RGB matrix profiles with tone curves in ICC v2 and v4. You can also dim the picture in software, adjust sRGB intensity and use dithering to smooth gradients.

| [HDR10 and SDR white](docs/displays.md#calibrate-hdr) | [An imported monitor profile](docs/displays.md#color-and-brightness) |
| --- | --- |
| [![Color and HDR controls with an 800 nit peak and SDR white set to 300 nits](docs/media/display-hdr.png)](docs/media/display-hdr.png) | [![An imported Studio Display RGB profile selected for SDR output](docs/media/display-icc.png)](docs/media/display-icc.png) |

The screenshots show simulated displays in standard dynamic range. In a [physical display test](docs/verification.md#physical-display-check), Aster sent HDR10 at **3440 × 1440 and 240 Hz**.

- **[Exact fractional scaling](docs/displays.md#change-the-layout)** accepts 100% to 400% in steps of 0.1%. Try 137.5% if 125% feels too small and 150% too large. Arrange displays with the mouse or arrow keys, choose the primary desktop and set a separate [scaling policy for X11 apps](docs/displays.md#desktop-and-legacy-app-scaling).
- **[Motion](docs/displays.md#variable-refresh-rate-and-adaptive-sync)** brings Adaptive Sync and optional fullscreen tearing together. Availability depends on the monitor, driver and display mode.

[![A 2560 × 1080 virtual display at 125% scale with 2048 × 864 logical pixels](docs/media/display-scale.png)](docs/media/display-scale.png)

### Switch projects without losing your place

Keep a [Reference window](docs/preview.md#alpha-5-screenshots) in **All Workspaces** while you switch between Field Notes and Travel Plans. In an Aster login or nested session, press **Super+Tab** to open [Window Overview](docs/overview.md#move-a-window-between-projects). Drag a card to a project, or press **Ctrl+M**, choose a destination with the arrow keys and press **Enter**.

[![Moving a window to Travel Plans in Window Overview while other windows stay shared](docs/media/project-overview.png)](docs/media/project-overview.png)

- **[Project windows](docs/workspaces.md#assign-open-windows-in-aster)** return with their dialogs and last focused window. Windows you minimized stay minimized. Disconnecting a display brings its windows back to a remaining screen.
- **[Named layouts](docs/windows.md#save-and-restore-a-layout)** belong to each workspace. Projects inherit Home’s [Snap Zones](docs/windows.md#snap-zones) until you customize them with **Super+Z**.
- **[Project Apps](docs/workspaces.md#reopen-apps-at-sign-in)** can reopen selected apps for the active project at sign-in. Review the list and enable reopening to opt in. Each app decides which documents it restores.

### Find files across drives and save a search

**Super+A** (Win+A) opens the [Command Palette](docs/launcher.md#command-palette) by default. Press **Ctrl+F** to search files, folders and mounted local drives. **Enter** opens a document. **Shift+Enter** reveals it in Lumen. The first query builds a local index of names and paths. To limit it to Home, change [Apps & Tools → File Search](docs/launcher.md#find-files-and-drives) before searching.

Press **Ctrl+G** in the palette or Lumen to combine [location, type, date and size](docs/launcher.md#advanced-file-search). To find today’s harbor documents, choose the Field Notes project, type `harbor`, then pick **Documents** and **Today**. Choose **Save Search** in Lumen and give it a name. Open the [saved search](docs/lumen.md#advanced-and-saved-searches) tomorrow and **Today** will mean the new date.

| [Filter documents in Lumen](docs/lumen.md#advanced-and-saved-searches) | [Compare memory at sign-in](docs/startup.md#compare-sign-ins) |
| --- | --- |
| [![Lumen filtering Field Notes for documents named harbor that changed today](docs/media/lumen-advanced-search.png)](docs/media/lumen-advanced-search.png) | [![Startup Insights comparing two sign-ins with memory available for 35 of 37 processes](docs/media/startup-insights.png)](docs/media/startup-insights.png) |

### Choose what runs at sign-in

- **[Startup Manager](docs/startup.md)** separates your app list from Aster’s session helpers. Aster no longer requests the entire shared desktop startup list. If you rely on an app that used to open automatically, check its launcher here after upgrading.
- **[Startup Insights](docs/startup.md#startup-insights)** explains why a process is running when it has evidence. Optional memory measurements keep up to five sign-in summaries on your computer. Search Settings for **why running** or **compare logins**.

### Customize the desktop

[![Lumen’s Gallery and preview panes over Jellylight beside the glass controls in Theme Studio](docs/media/lumen-glass.png)](docs/media/lumen-glass.png)

- **Lumen** uses [Theme Studio glass](docs/appearance.md) across the sidebar, file views and preview. Toggle [folder sizes](docs/lumen.md#folder-sizes) from **F10**. Number fields across Aster now use a single focus ring.
- **[Dock Wave](docs/taskbar.md#dock-magnification)** lifts neighboring icons as the pointer moves. Set magnification from 140% to 220%. Preview **Slide**, **Fade**, **Slide and Fade** or **Instant** separately for the Taskbar and Dock.
- **[Widget placement](docs/widgets.md#align-widgets)** offers six grid sizes from 8 to 64 px per workspace. Existing widgets stay where they are until you move them.
- **[Start → Power](docs/launcher.md)** puts lock, suspend, sign out, restart and shutdown beside search. If you prefer Quick Launcher on **Super+A**, change **Input & Access → Keyboard Shortcuts → Super+A opens**.

[Watch Dock Wave](docs/media/dock-wave.mp4) · [Watch Hide and Reveal](docs/media/hide-and-reveal.mp4) · [Timed descriptions](docs/preview.md#watch-the-dock-and-taskbar) · [Full release history](docs/releases.md)

## Everyday tools

<details>
<summary>Also included from Alpha 4 · Theme Studio, per-display wallpapers, recording and more</summary>

- **Find a setting.** Press **Ctrl+Alt+S** to browse [Settings](docs/settings.md) alphabetically in English or Spanish. **Ctrl+F** searches by relevance. Try “glass” or “recording quality”.
- **Design your windows.** Preview a preset in [Theme Studio](docs/appearance.md), adjust glass and shadows, move the title buttons or share a saved theme. Aster windows and dialogs keep the same glass across the title bar and body while you drag them.
- **Give each screen its own wallpaper.** Set [per-display backgrounds](docs/wallpapers.md#choose-a-display) for each project. [Daybreak and Breakwater](docs/wallpapers.md#follow-the-day) follow local time and simulate weather offline.
- **Choose how you switch.** Under **Desktop Effects → Switching**, set [workspace transitions](docs/workspaces.md) and [Alt+Tab animations](docs/overview.md) independently. Turn either one off or use Reduce Motion for both.
- **Record small text clearly.** Press **Print Screen → Record Video** in an Aster login. Choose [quality, scale and a frame rate limit](docs/portals.md#record-a-video) for one clip or set defaults in Screen Sharing.
- **Open a download in Lumen.** Set Lumen as your [file manager](docs/default-apps.md#show-in-folder) for **Show in folder** in Brave and other apps. [Qt apps such as Dolphin](docs/appearance.md#how-the-controls-interact) can use a temporary dark default while keeping saved palettes.

| [Theme Studio](docs/appearance.md) | [Wallpaper for each display](docs/wallpapers.md#choose-a-display) |
| --- | --- |
| [![Theme Studio preview and color choices](docs/media/theme-studio.png)](docs/media/theme-studio.png) | [![Daybreak selected for the second display with lighting and weather options](docs/media/display-scenes.png)](docs/media/display-scenes.png) |

[Watch the appearance demo](docs/preview.md#alpha-4) · [Timed descriptions](docs/media/aster-appearance.vtt) · [Alpha 4 release notes](docs/releases.md#10-alpha-4)

</details>

### Set up your desktop

- Browse **Start** by [All Apps, Favorites, Categories or A–Z](docs/launcher.md#browse-apps). Press **Ctrl+3** in Start to browse by app type. Set your default under **Settings → Desktop → Start Menu → Open To**.
- Open **Settings → Desktop → Widgets** for a [Calculator](docs/widgets.md#calculator) with standard and scientific keypads, memory and the last 20 calculations. Add a [Checklist, Focus Timer or Unit Converter](docs/widgets.md#desktop-tools) alongside it. Each workspace keeps its own tools.
- Choose a [lock screen wallpaper](docs/lock-screen.md) independently of your desktop. If your system requests a fingerprint after you press **Enter**, look for a **Touch sensor** or **Swipe finger** icon. [See simulated prompts](docs/media/lock-prompts.png).
- **Taskbar and Dock** have separate [height and font controls](docs/taskbar.md). Choose [which tray icons to show](docs/taskbar.md#choosing-tray-icons) or turn on auto-hide.

[![Start groups installed apps into folders including Development, Games and Office](docs/media/start-categories.png)](docs/media/start-categories.png)
[![Scientific calculator with inverse trigonometry keys and the result of π × 2](docs/media/calculator-scientific.png)](docs/media/calculator-scientific.png)

### Browse, edit and record

Open Pictures in **Gallery** and Downloads in **Details**. [Lumen remembers each folder’s view](docs/lumen.md#choose-a-file-view), even in another tab or split pane. Use **F10 → Show Folder Sizes** or **Settings → Apps & Tools → Lumen → File Display** to turn [background folder totals](docs/lumen.md#folder-sizes) on or off. Search Settings for **Lumen glass** to adjust the file area, sidebar and preview together in [Theme Studio](docs/appearance.md).

- [Resize Places and Preview](docs/lumen.md#resize-the-places-sidebar) independently, check free space under **Devices** and [drag to select files](docs/lumen.md#select-multiple-files) in any of the five layouts.
- Right-click an archive to [extract it](docs/lumen.md#browse-an-archive), or review and [run a trusted AppImage](docs/lumen.md#run-an-appimage).
- Open a larger preview to [crop, rotate, flip or draw on a photo](docs/lumen.md#edit-an-image). Save a PNG or JPEG copy. For supported Motion Photos, the editor exports the still and leaves the original intact.
- In an Aster login, press **Print Screen** to [mark up a screenshot before saving](docs/portals.md#take-a-screenshot), [record a silent WebM](docs/portals.md#record-a-video) or keep a window or region visible in [Picture-in-Picture](docs/portals.md#picture-in-picture). Video recording needs FFmpeg with VP8 support. Locking the desktop stops capture.

[![Lumen’s drawing tools with a freehand arrow pointing to the moon above a sleeping cat](docs/media/lumen-drawing.png)](docs/media/lumen-drawing.png)

[Watch Lumen in Aster’s screen recorder (20-second WebM)](docs/media/lumen-screen-capture.webm) · [Timed descriptions](docs/media/lumen-screen-capture.vtt) · [Alpha 3 screenshots](docs/preview.md#alpha-3)

### Arrange your windows

In a nested session or an Aster login, press **Super+Z** to draw [Snap Zones](docs/windows.md#snap-zones). Hold **Shift** as you drag a window into a zone. Aster [remembers window sizes and positions](docs/windows.md#remember-window-positions-and-sizes), including the width you set after snapping a window to one side.

Press **Super+Alt+W** for [Window Tools](docs/windows.md#window-tools). Move a group together, put apps in tabs, keep a window on top or undo a rearrangement with **Super+Ctrl+Z**. In an Aster login, you can also enable [live taskbar previews](docs/taskbar.md#window-controls-in-aster).

### Check performance and tune your system

- **System Monitor** has its own tray icon. Inspect up to an hour of [resource history](docs/system-history.md), including GPU load, video memory and temperatures where available. Run a [10-second check](docs/system-diagnostics.md) while repeating a slow action. In a full login, [End Task](docs/tray.md#tasks) asks an eligible process to exit.
- **Gaming Mode** quiets notifications and pauses animated wallpaper. Toggle the [performance overlay](docs/gaming.md) separately to check display frame timing. Use [App Mixer](docs/devices.md#app-mixer) to send one app’s audio to headphones or change its volume.
- **Startup Manager** lets you [choose apps for sign-in](docs/startup.md). In an Aster login, tune [mouse speed and acceleration](docs/devices.md#mouse).
- **[Displays](docs/displays.md)** lets you arrange screens and try resolution, fractional scale, brightness, ICC profiles, HDR10 calibration and Adaptive Sync on supported displays. Try a change for 15 seconds before keeping it.

## Watch the walkthrough

The **Alpha 2** tour goes from login to sign-out. Watch the 66-second preview below or [download the full 9:29 tour](https://github.com/nchillsdale-source/Aster-Desktop/releases/download/v1.0.0-alpha.2/Aster-Desktop-1.0-Alpha-2.mp4).

https://github.com/user-attachments/assets/0f0ae51a-a349-4d5d-8851-bb17dbe46335

[Tour chapters](docs/preview.md#desktop-walkthrough) · [Compact MP4](docs/media/aster-desktop.mp4) · [Timed descriptions of the full tour](docs/media/aster-desktop.vtt) · [Window effects in motion](docs/media/aster-effects.mp4)

For the **offline gallery**, open [Preview.html](Preview.html) alongside `docs/media`. Search for a feature or browse with the arrow keys. The [verified desktop ZIP](docs/packaging.md#release-files) contains the original test gallery. This repository adds [five more Beta 1 screenshots](docs/preview.md#beta-1-rc-1).

The Alpha 2 tour uses sample projects, simulated model replies and some simulated devices. File edits, checks, Undo and a local MCP request run in a test workspace.

## From a folder to a reviewed change

1. **Choose a project.** Press **Ctrl+Alt+W** and select [Open folder](docs/workspaces.md). Add a development widget or pin the tools you want on that project’s panel.
2. **Inspect the files.** **Super+E** opens Lumen at the project root. Preview source, images, PDFs and media. Use **F3** to open a second pane or **F8** for [File Tools](docs/lumen.md#file-tools), including batch renaming, tags, checksums and duplicate detection.
3. **Work in context.** **F12** opens the [terminal](docs/terminal.md). **Ctrl+Shift+T** adds a tab. Press **Ctrl+Shift+J** to turn a selected error into a [troubleshooting draft](docs/agents.md#troubleshoot-an-error), or **Ctrl+Alt+J** for a blank draft.
4. **Review a task.** Press **Ctrl+Alt+A** and choose Planner, Reviewer or Debugger. Check the destination and exact request before sending. File access, edits and checks have separate [project permissions](docs/agent-context.md).
5. **Inspect what happened.** Open [Agent activity](docs/agents.md#activity-and-undo) to review approved actions, stop active work or undo an eligible edit. Aster checks that the file still matches the result before restoring it.

| [Lumen file preview](docs/lumen.md) | [Agent Center with a simulated reply](docs/agents.md) |
| --- | --- |
| [![Lumen shows a landscape image and its dimensions beside project thumbnails](docs/media/lumen-image.png)](docs/media/lumen-image.png) | [![Agent Center reviewing empty input beside the project files in Lumen](docs/media/agent-split.png)](docs/media/agent-split.png) |

## Choose a way to run Aster

| Mode | What to expect |
| --- | --- |
| Plasma preview · `./run` | A regular Wayland window with your normal Aster preferences. The [Taskbar and Dock](docs/taskbar.md#apps-in-the-plasma-preview) show apps opened through Aster. Plasma manages their windows. |
| Nested Aster · `./run --nested` | A desktop and compositor in a host window, with its own profile and window controls. |
| [Aster login](docs/packaging.md) | A separate Wayland login with control over displays, windows, capture, screen locking and idle behavior. |
| Lumen · `./lumen "$HOME/Downloads"` | A stand-alone file browser on the current Wayland desktop. |

**The preview runs as your account.** Terminal commands, files and controls such as sound or networking can affect the host. A disposable VM or separate account is a good first test.

## Try it on Plasma

### 1. Install the shell dependencies

In Fedora 45 KDE, open a terminal under **Plasma (Wayland)**. Aster needs GTK 3 and VTE 0.72 or later (`vte291`). The first build downloads the Rust crates in [Cargo.lock](Cargo.lock) unless you use the [offline sources](docs/packaging.md#release-files).

```bash
sudo dnf install git-core rust cargo gcc pkgconf-pkg-config gtk3-devel \
  vte291 wayland-devel librsvg2 libepoxy
```

### 2. Build and open the desktop

[Verify the file list](docs/updates.md#verify-the-beta-1-candidate) first. For a source-only preview, use `preview_only=yes`. Open the verified [desktop ZIP](docs/packaging.md#release-files) and locate the folder containing [Cargo.toml](Cargo.toml). Run these two commands only if the extractor dropped executable permissions.

```bash
chmod u+x dev run lumen aster-mcp
find scripts -maxdepth 1 -type f ! -name '*.*' -exec chmod u+x {} +
```

Build and launch from the project directory. **If you already use Aster**, `./run` shares your normal login profile and can use up a pending **Use Safe Mode Once** request. For temporary preferences, replace the last command with `./run --safe`. Your files and device settings are still shared.

```bash
scripts/doctor --dev
scripts/build
./run --version
./run
```

Check that the version reads `Aster Desktop 1.0.0-beta.1.rc.1`. New profiles offer [Quick Setup](docs/settings.md#help-and-quick-setup). Use `./run --project .` to open this folder as a project or `./run --safe` for a temporary profile. Direct launches and Safe Mode skip the automatic setup prompt. Press **F1** for the built-in guide and **F11** for a fullscreen preview. Run `scripts/launchers` to create local desktop shortcuts.

### 3. Try the Aster compositor

Install the [compositor prerequisites](docs/compositor.md#build-for-fedora-45) and these session helpers. The build applies Aster’s changes to a verified Fedora source package for COSMIC’s compositor. It works without a full COSMIC desktop.

```bash
sudo dnf install glib2 dbus-daemon dbus-tools gtk-layer-shell
scripts/build-compositor
scripts/doctor --nested
./run --nested
```

Save work in the nested session before closing its outer window. To build a login session, include the [lock helper](locker/README.md) and follow the [Fedora packaging guide](docs/packaging.md#build-and-inspect-the-package).

## Install alongside Plasma

The [signed Fedora session RPM](docs/packaging.md#release-files) adds **Aster** and **Aster (Safe Mode)** to the Wayland session menu. It leaves Plasma, the existing login manager and its session entries in place.

**Upgrading from an alpha?** Back up your complete Aster profile and files. [Exporting settings](docs/backups.md) covers only part of the profile. Keep a working snapshot or a verified recovery package. [Returning to an unsigned alpha](docs/updates.md#returning-to-an-unsigned-alpha) uses a separate procedure. Finish transfers, save your work and sign out of Aster before installing from Plasma or another desktop.

1. Get the [release files](docs/packaging.md#release-files), including the desktop ZIP for a first install. Confirm the prerelease fingerprint independently. [Check the signed file list](docs/updates.md#verify-the-beta-1-candidate), then [verify the RPM in the same terminal](docs/updates.md#verify-from-a-terminal). Keep this terminal open for the next step. A trusted beta also offers **Use Aster Beta Key** in **Settings → System → Updates**.
2. [Preview the installation or upgrade](docs/updates.md#preview-and-apply) from Plasma. Review any missing dependencies and the proposed version before confirming. Run `/usr/libexec/aster-desktop/scripts/doctor --session` before leaving Plasma.
3. **Choose a session.** Save your work, close any nested preview and sign out completely. Choose **Aster** in the login screen’s session menu before signing in. Safe Mode uses temporary preferences and a still wallpaper.
4. **Return to Plasma.** Press **Ctrl+Alt+Delete → Sign Out**. Choose **Plasma** at login. Some login screens remember your last choice. To remove Aster, review [the removal command](docs/packaging.md#recover-a-session) from Plasma.

Both desktops share your account’s files, Recycle Bin, app defaults and some device settings. Safe Mode still has access to those files. Use a separate account or a VM to isolate experiments.

| [Login choices in a Fedora test VM](docs/packaging.md#first-login-and-recovery) | [Safe Mode](docs/packaging.md#recover-a-session) |
| --- | --- |
| [![Aster and Aster Safe Mode in SDDM’s Wayland session selector](docs/media/login-choices.png)](docs/media/login-choices.png) | [![The temporary recovery desktop with a still background](docs/media/safe-mode.png)](docs/media/safe-mode.png) |

## Make the desktop yours

**Ctrl+Alt+S** opens [Aster Settings](docs/settings.md). Press **Ctrl+F** and try “HDR”, “saved searches” or “project layouts”. In a managed Aster session, **Super+Shift+P** searches applications, windows, files, projects, settings and actions together.

| [Aster Settings](docs/settings.md) | [Window management](docs/windows.md) |
| --- | --- |
| [![Settings home with alphabetized groups and pages](docs/media/settings-alphabetical.png)](docs/media/settings-alphabetical.png) | [![Position controls for a Lumen window with saved layouts and app rules](docs/media/window-management.png)](docs/media/window-management.png) |

- **Desktop and panel** · Right-click the wallpaper for desktop actions. Choose from [six 3440 × 1440 SVG scenes](docs/wallpapers.md#choose-a-scene), including animated editions of Jellylight, Cindergrove and Prismflow. Switch between the [Taskbar and Dock](docs/taskbar.md) and drag shortcuts to reorder them.
- **Apps and windows** · **Super+A** (Win+A) opens the full [Command Palette](docs/launcher.md#command-palette) by default. With Aster focused, **Ctrl+Space** opens Quick Launcher. **Super+Tab** opens the [window overview](docs/overview.md). [XWayland](docs/windows.md#older-x11-applications) is optional and off by default.
- **[Desktop Effects](docs/windows.md#desktop-effects)** · Tune window wobble, drag opacity and minimize or maximize transitions. Search Settings for **Window Renderer** to see what draws your windows. [Check the accelerated path](docs/compositor.md#checking-the-accelerated-path) in a nested session.
- **Tray and calendar** · Open [clipboard history, notifications and the Recycle Bin](docs/tray.md) from the panel. Select the clock for [events, tasks and alarms](docs/calendar.md), with a 12- or 24-hour display.
- **Graphics and access** · Check wallpaper acceleration in **Devices → Graphics**. In **Input & Access**, adjust text size, contrast, motion, keyboard layouts and language.

## Use AI on your terms

[Assistant](docs/usage.md#local-ai) and [Agent Center](docs/agents.md) can use an optional Ollama service at `127.0.0.1:11434`. Install `curl` and choose a local model. The default [8K context](docs/usage.md#local-model-context) uses a [quick reference](docs/assistant-reference.md). Larger contexts and Server Default send the [full guide](docs/aster-guide.md). Press **F1 → AI Instructions** to inspect the instructions for your workspace.

New projects leave file previews, edits, commands, external AI and saved AI history off. [Search Project Files](docs/agent-context.md#search-project-files) needs your permission. Review excerpts before attaching them. Find Session Handoff and Model Monitor under [AI Tools](docs/settings.md#find-ai-tools).

**Local MCP** lets a compatible local client ask Aster for an action. Open **Ctrl+Alt+M** to choose permissions and review requests. The [MCP bridge](docs/mcp-clients.md) uses stdio and a private Unix socket. A connected client can still send information to its own provider.

**Direct handoffs** let Aster send a reviewed text task to a supported Codex CLI, Claude Code or Gemini CLI installation. Other clients can use a reviewed copy of the prompt. See [client versions, limitations and data sharing](docs/client-integrations.md) before enabling them.

## Update or remove

To update a source build, choose a reviewed [release](https://github.com/nchillsdale-source/Aster-Desktop/releases), verify its files and rebuild all components from the same tag or source archive. For an installed login, review [backups](docs/backups.md) and [package updates and rollback](docs/updates.md) first.

A windowed or nested build lives in its checkout. Closing it and removing its files leaves settings and project data in place. See [profile locations](docs/usage.md#files-and-limitations) and [installed session recovery](docs/packaging.md#recover-a-session) for the other cases.

## Repository guide

| Path | Purpose |
| --- | --- |
| [`src/`](src/README.md) | Rust implementation of the shell, Lumen, project tools and local bridge. |
| [`compositor/`](docs/compositor.md) | Aster compositor code, downstream patch, pinned inputs and notices. |
| [`locker/`](locker/README.md) | Lock helper, fingerprint prompts and upstream swaylock sources. |
| [`assets/`](assets/README.md) | GTK styles, SVG icons, wallpapers and shortcut defaults. |
| [`examples/`](examples/README.md) | Starter widget templates and an animated SVG. |
| [`packaging/`](packaging/) | Fedora RPM specification and system session registrations. |
| [`scripts/`](scripts/README.md) | Build, diagnostics, session management, packaging and verification. |
| [`tests/`](tests/README.md) | Integration tests and disposable Wayland clients. |
| [`docs/`](docs/README.md) | User guides, screenshots, video, [technical references](docs/research.md) and [development notes](docs/development.md). |
| [`run`](run) · [`lumen`](lumen) · [`aster-mcp`](aster-mcp) | Desktop, file browser and MCP entry points. |
| [`dev`](dev) · [`Cargo.toml`](Cargo.toml) · [`Cargo.lock`](Cargo.lock) | Development wrapper, crate metadata and exact dependency versions. |
| [`.gitignore`](.gitignore) | Keeps generated files and local state out of source control. |
| [`Preview.html`](Preview.html) | Local gallery and video player. |

## License

Aster Desktop uses the [GNU General Public License v3.0](LICENSE.txt). The [compositor](compositor/licenses/), [swaylock](locker/swaylock-1.8.6/LICENSE), [Wayland lock protocol](locker/LICENSE.wayland), [COSMIC protocol definitions](src/windows/protocols/README.md) and [KWin test protocol](tests/wayland/vendor/README.md) retain their upstream notices.
