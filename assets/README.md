# Aster Desktop artwork and styles

[Project overview](../README.md) · [Build and test guide](../docs/development.md) · [Packaging](../docs/packaging.md)

To try a wallpaper, open **Aster Settings → Wallpaper → Choose SVG…**. Aster saves a copy for the current workspace. Reimport it after editing the original. To change the **bundled** artwork or GTK styles, run [`scripts/build`](../scripts/build) from the project root and reopen Aster. [`./run`](../run) reuses an existing executable.

## Wallpapers

**Daybreak** and **Breakwater** are drawn by the [dynamic scene renderer](../src/landscape/daylight/paint.rs) at the requested size. Their gallery previews use the same drawing code. The SVG and still collections below have separate artwork.

The gallery uses a 688 × 288 PNG for each tile. Its column adapts to display scale so maximizing Settings keeps the previews sharp. The desktop draws the selected SVG at the display size. Select a scene name below to open its editable SVG.

| Gallery tile | Scene | SVG canvas | Motion |
| --- | --- | --- | --- |
| ![Blue aurora above mountain peaks](wallpapers/aurora-preview.png) | [Northlight](wallpapers/aurora.svg) | 1600 × 940 | Curtains of light sweep over snowy ridges as moonlight ripples on the inlet. |
| ![Sunlit granite ridge above a lake](wallpapers/emberfall-preview.png) | [Emberfall](wallpapers/emberfall.svg) | 3440 × 1440 | Swifts cross the clouds above copper reflections on a glacial lake. |
| ![Lighthouse on a rocky coast](wallpapers/tidelight-preview.png) | [Tidelight](wallpapers/tidelight.svg) | 3440 × 1440 | Gulls pass the lighthouse as waves break below. |
| ![Milky Way over a winding river](wallpapers/starveil-preview.png) | [Starveil](wallpapers/starveil.svg) | 3440 × 1440 | A meteor crosses the constellations and starlight flickers on the river. |
| ![Cyan and peach jellyfish](wallpapers/jellylight-preview.png) | [Jellylight](wallpapers/jellylight.svg) · [Still](wallpapers/jellylight-still.svg) | 3440 × 1440 | A translucent bell and trailing ribbons drift in the deep ocean. |
| ![Cat beside a lantern](wallpapers/cindergrove-preview.png) | [Cindergrove](wallpapers/cindergrove.svg) · [Still](wallpapers/cindergrove-still.svg) | 3440 × 1440 | A lantern and fireflies move over tiled roofs at dusk. |
| ![Iridescent ribbons](wallpapers/prismflow-preview.png) | [Prismflow](wallpapers/prismflow.svg) · [Still](wallpapers/prismflow-still.svg) | 3440 × 1440 | Threads of glass flow across an inky background. |
| ![Red alpine gondola](wallpapers/sunspoke-preview.png) | [Sunspoke](wallpapers/sunspoke.svg) | 3440 × 1440 | Still. A summer cable car above a mountain lake. |
| ![Golden graphite ridges](wallpapers/overtone-preview.png) | [Overtone](wallpapers/overtone.svg) | 3440 × 1440 | Still. Warm light skims the edges of layered metal. |
| ![Eclipse and spacecraft](wallpapers/umbra-preview.png) | [Umbra](wallpapers/umbra.svg) | 3440 × 1440 | Still. A research ship approaches an eclipse. |

[The landscape renderer](../src/landscape.rs) draws the three still options **Dusk**, **Night** and **Plain**.

### Add a bundled scene

1. Follow the [SVG animation](../docs/svg-animation.md) and [CSS keyframe](../docs/svg-css.md) guides. Save a self-contained SVG and matching `-preview.png` under [wallpapers](wallpapers/).
2. Embed the SVG in [src/svg.rs](../src/svg.rs), then update `Source`, `SCENES` and `PRESET_HELP` in [the wallpaper editor](../src/widgets/wallpaper.rs). Preserve existing saved names. For example, `northlight` selects `aurora.svg`.
3. Run `./dev cargo test --locked preset_names_profiles_and_small_previews` to check saved names and thumbnails. Rebuild and [check playback](../docs/wallpapers.md) at several window sizes.

## Icons

<img src="aster.svg" width="80" alt="Layered violet aster with peach tips and a golden center">

The [Aster flower](aster.svg) is an editable 128 × 128 vector. It represents the desktop, Start and Aster’s own tools. Retain the gaps between the two rings of petals at 16 and 24 pixels. Check it against both light and dark backgrounds. For toolbar actions use the smaller two-tone symbols such as [Desktop Effects](system-icons/effects.svg), [Aster User Guide](system-icons/user-guide.svg), [AI Tools](system-icons/ai-tools.svg), [Troubleshoot](system-icons/troubleshoot.svg), [Handoff](system-icons/handoff.svg) and [Model Monitor](system-icons/model-monitor.svg).

| Family | Where it appears | How to extend it |
| --- | --- | --- |
| [159 Lumen icons](lumen-icons/README.md) | Files, folders, places and devices. Lumen scales the 48 × 48 artwork to the user’s [selected layout and icon size](../docs/lumen.md#choose-a-file-view) and substitutes a thumbnail when available. | Use paths for lettering. Register the drawing in [the Lumen catalog](../src/lumen/icons.rs) and add a [type mapping](../src/lumen/icons/classify.rs). Check both a matching file and a similarly named folder. |
| [95 system icons](system-icons/) | Shell, tray and Settings controls, including Wi-Fi strength, battery charge and audio states. | Use a 24 × 24 view box with paths, circles and rectangles. Register a name and a theme fallback in [the system catalog](../src/ui/system_icons.rs). Call it with the `aster-` prefix. Add a `lookup` alias only for an exact external status name. |
| [Four window controls](icons/Aster/16x16/actions/) | Close, minimize, maximize and restore on frames drawn by `aster-comp`. | Keep the 16 × 16 view box. The [private theme](icons/Aster/index.theme) scales symbols from 8 to 128 px and inherits Adwaita and hicolor. Update [the staging list](../scripts/stage-session) for any new file. |
| [Aster](aster.svg) and [Lumen](lumen.svg) | The desktop and file manager launchers. Lumen also embeds its folder icon in [the application](../src/lumen.rs). | Packaging installs both SVGs under `/usr/share/icons/hicolor/scalable/apps` using their application IDs. |

Check the two embedded icon collections from the repository root. The final command renders both families on a [private Wayland display](../scripts/test-wayland).

```sh
./dev cargo test --locked lumen::icons
./dev cargo test --locked system_icons
scripts/test-wayland icon_
```

## GTK styles

[The shell](../src/main.rs) embeds 25 stylesheets. [The accessibility provider](../src/accessibility/style.rs) adds the two Lumen sheets for the file manager and loads high contrast on request. Keep feature selectors scoped to their own surface. Check keyboard focus, increased text size and high contrast after changing a control.

| Area | Stylesheets |
| --- | --- |
| Shared colors, overlays, title bars and contrast | [base](base.css) · [shell](shell.css) · [window](window.css) · [contrast](contrast.css) |
| Taskbar, Dock, running apps and status icons | [panel](panel.css) · [tasks](tasks.css) · [indicators](indicators.css) |
| Clipboard, Recycle Bin, calendar and notifications | [tray](tray.css) · [calendar](calendar.css) · [notifications](notifications.css) |
| Start, Quick Launch, command palette and window overview | [launcher](launcher.css) · [palette](palette.css) · [overview](overview.css) |
| Desktop widgets, terminal and project workspaces | [widgets](widgets.css) · [calculator](calculator.css) · [terminal](terminal.css) · [workspaces](workspaces.css) |
| Assistant replies and Agent Center | [assistant](assistant.css) · [agents](agents.css) |
| File browser, preview pane and file chooser | [lumen](lumen.css) · [lumen-preview](lumen-preview.css) · [picker](picker.css) |
| Theme Studio sample, swatches and controls | [Theme Studio](theme-studio.css) · [generated styles](../src/appearance/style.rs) |
| Settings, hardware, displays and keyboard layouts | [settings](settings.css) · [devices](devices.css) · [displays](displays.css) · [layouts](layouts.css) |
| Tasks, monitor history and gaming | [tasks and processes](task-manager.css) · [graphs](history.css) · [gaming](gaming.css) |
| Aster Studio | [recording and screenshot controls](capture.css) · [clip editor and export](clip-editor.css) |
| Bug reports and local troubleshooting | [evidence review, privacy controls and focus](support.css) |
| System monitor, screen sharing and backups | [system](system.css) · [portals](portals.css) · [backups](backups.css) |

## Compositor and login defaults

The windowed preview runs under the host compositor. [Nested Aster](../scripts/nested-session) and [the installed Aster session](../scripts/start-aster) put their own assets first in the data search path for [`aster-comp`](../docs/compositor.md). Both use [compositor-settings](../scripts/compositor-settings) to select Aster's dark window frames and copy [shortcuts.ron](shortcuts.ron) into a private profile.

| Mode | How to test a change |
| --- | --- |
| Nested | Restart `./run --nested` to load the checkout’s shortcuts and window controls. Try **Super+A** for the default Command Palette or **F12** for the terminal. |
| Installed login | [Stage and rebuild the package](../docs/packaging.md), install it and start a new Aster session. The login adds **Super+L** to lock and **Ctrl+Alt+Delete** to open the session menu. |

The [fallback shortcuts](cosmic/com.system76.CosmicSettings.Shortcuts/v1/defaults), [system actions](cosmic/com.system76.CosmicSettings.Shortcuts/v1/system_actions) and [tiling exceptions](cosmic/com.system76.CosmicSettings.WindowRules/v1/tiling_exception_defaults) are compositor data. Both startup paths write empty overrides for these three files so Aster's own bindings and window rules take precedence.

[Last light](lock-screen.svg) is the editable lock screen. Keep the center clear for the password indicator and export [lock-screen.png](lock-screen.png) at 2560 × 1440 after editing. The [session locker](../scripts/session-lock) uses the installed PNG in `/usr/libexec/aster-desktop/assets` and falls back to a solid color if the image is missing.
