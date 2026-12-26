# Wallpaper and motion

Press **Ctrl+Alt+S → Wallpaper**, or right-click empty desktop space and choose **Change Wallpaper**. Select a tile to apply it, then **Done** to close. The check mark follows the current choice, including a change made while the gallery was minimized. Each [workspace](workspaces.md) remembers its own background, fit and playback settings.

![Aster’s wallpaper gallery and playback controls](media/wallpaper-gallery.png)

## Choose a scene

[Watch the four animated wallpapers](media/aster-wallpapers.mp4). The shipped scenes are editable SVGs.

| Wallpaper | What moves |
| --- | --- |
| [Northlight](../assets/wallpapers/aurora.svg) | Curtains of light above snow-covered ridges and a moonlit inlet |
| [Emberfall](../assets/wallpapers/emberfall.svg) | High clouds, swifts and copper reflections on a glacier lake |
| [Tidelight](../assets/wallpapers/tidelight.svg) | Gulls and breaking waves below a lighthouse |
| [Starveil](../assets/wallpapers/starveil.svg) | A meteor, constellations and starlight on a winding river |

For a still background choose **Dusk**, **Night** or **Plain**. Dusk and Night render off the UI thread. While you resize the desktop, Aster scales the last image and draws a sharp replacement when the size settles. Plain draws a single gradient. A saved SVG can briefly show that gradient while loading.

## Tune playback

| Control | Effect |
| --- | --- |
| **Cover** | Fills the screen, cropping the edges if necessary. The default. |
| **Contain** | Shows the entire composition with navy margins where needed. |
| **Stretch** | Fills both axes independently. This can distort shapes. |
| **Sync** | Follows the window’s Wayland frame clock. The default for new profiles. |
| **60, 30, 20 or 12 fps** | Limits new vector samples. Smoothing can still present intermediate positions. |
| **Smooth Motion Between Frames** | Enabled by default. Cached layers move at display cadence. Other animations blend successive frames. |
| **Pause Animation** | Holds the visible frame. **Resume Animation** continues from that position. The pause setting persists, but returning to a workspace or restarting begins its timeline at zero. |

Start with **Sync** and smoothing. To conserve power, try **20 fps** or **12 fps** and switch smoothing off. If fast shapes look blurred, raise the sampling rate or disable blending. For detailed artwork on a narrow screen, try **Contain**.

The counter beside **Animated SVG** measures distinct frames drawn by Aster over roughly a second. It runs while visible. Actual frame delivery depends on the window, compositor and driver. Compare `./run` with `./run --nested` to separate the cost of the nested session.

## Bring your own SVG

1. Select **Choose SVG…** and pick a self-contained UTF-8 SVG up to 2 MiB. Try [Drift](../examples/drift.svg). Check the path and select **Use Wallpaper**. **Cancel** or **Escape** returns to the gallery.
2. Aster validates and prepares the artwork before replacing the current picture. A failed import keeps that picture. Switching workspaces cancels a pending import.
3. Aster saves a private copy as `wallpaper.svg` beside `wallpaper.json` in the [workspace configuration directory](widgets.md#reuse-and-share). Reimport after editing the original. **Use Saved SVG** recalls the last successful import, even after choosing a preset. The next successful import replaces that copy.

An unreadable saved SVG falls back to the workspace’s still background without overwriting the saved choice. See the [SVG animation reference](svg-animation.md) and [CSS keyframes](svg-css.md) for supported features and limits.

## Check rendering and performance

Open **Aster Settings → Devices → Graphics**. **Current Wallpaper** reports what the player actually uses. **Check Graphics Support** probes the driver separately. A successful probe can coexist with a still background or CPU rendering. **Use Hardware Acceleration When Available** applies across this profile’s workspaces. It controls Aster wallpaper playback only. To see what draws app windows, search Settings for [Window Renderer](windows.md#which-renderer-is-drawing-my-windows).

Aster tries OpenGL for animated playback and can fall back to Cairo. For troubleshooting, close the current desktop and start `ASTER_WALLPAPER_RENDERER=cairo ./run` or add `--nested`. This override disables the acceleration switch for that run. `ASTER_DEBUG_WALLPAPER=1` prints renderer and cache diagnostics.

The four bundled scenes use reusable image layers. At high resolutions Aster prioritizes the static background and small details within a 64 MiB layer pixel budget. Broad translucent overlays can use fewer pixels. More complex imported animations may need new CPU-rendered SVG frames even when the GPU blends them. The [authoring guide](svg-animation.md#keeping-motion-lightweight) explains how to make reusable layers.
