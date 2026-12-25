# Wallpaper and motion

Right-click empty space or open **Widgets**. Choose **Change wallpaper**, then **Northlight**. Select **Done** to see the full scene. This is an original [animated SVG](../assets/wallpapers/aurora.svg) bundled into Aster. Choose **Dusk**, **Night** or **Plain** for a still background.

![Northlight on the private Wayland desktop](media/phase-1/canvas.png)

## Tuning motion

Open the wallpaper panel while the animation plays. After about a second, the number beside **Animated SVG** shows how many distinct frames Aster drew per second. **GPU** indicates accelerated drawing and **CPU** indicates software drawing. The counter runs only while this panel is visible. It measures the app's output, which can differ from the physical monitor's refresh rate.

![Wallpaper controls and frame rate](media/phase-1/motion.png)

| Control | Effect |
| --- | --- |
| **Sync** | Follows the current window's Wayland frame clock. This is the default for new profiles. |
| **60, 30, 20 or 12 fps** | Caps new vector frames. Existing profiles keep their saved rate. |
| **Smooth motion between frames** | Enabled by default. Cached artwork can still move at display speed. Other animations blend consecutive rendered frames. Turn this off to enforce a lower presentation rate and reduce power use. |
| **Pause animation** | Freezes the current picture and stops playback work. Resume continues from that position. The pause setting survives restart. The timeline starts at zero on the next launch. |
| **Cover** | Fill the canvas and crop excess at the edges. |
| **Contain** | Keep the entire image visible with dark bars as needed. |
| **Stretch** | Fit both axes exactly. The original proportions can change. |

Start with **Sync** and smoothing enabled. For a quick comparison, choose **12 fps**, then toggle smoothing. On the 60 Hz test display, Northlight moved through 60 positions per second with smoothing and 12 without it. The selected rate limits the expensive work of rendering new vector pictures. Cached layers can move between those pictures at very little extra cost. Blending detailed shape changes can soften fast edges, so try a higher rate if those edges look blurry.

Aster follows the frame callbacks delivered to its window. To compare against your host display, try the lighter `./run` window directly in Plasma. The nested display in this COSMIC build advertises 60 Hz. [COSMIC winit output mode](https://github.com/pop-os/cosmic-comp/blob/epoch-1.12.0/src/backend/winit.rs#L137-L158)

## Bring your own SVG

1. Select **Choose SVG…** to open the browser inside Aster. Pick a local UTF-8 SVG up to 2 MiB. Try [Drift](../examples/drift.svg) for a small CSS example. **Cancel** or **Escape** returns to wallpaper settings.
2. Select **Use wallpaper**. Aster checks the file and renders a first frame before replacing the current background. An unsuccessful import keeps the previous picture.
3. Adjust fit and motion. Colors and placement update immediately. The widgets stay above the wallpaper.

![The wallpaper browser with Drift.svg selected and its path visible](media/svg-picker.png)

Aster saves one private copy named `wallpaper.svg` beside `wallpaper.json` in the [active profile](usage.md#files-and-limitations). Moving or editing the original has no effect. Reimport to pick up edits. **Use saved SVG** restores the last import after switching backgrounds. A subsequent successful import replaces that copy.

## Make a lightweight animated wallpaper

Use a `viewBox` and collect objects that move together in a top-level `<g>`. Keep shared gradients and symbols in `<defs>`. Animate that group's transform or opacity. Consecutive still objects share one cached layer. Northlight uses several slow, independent, eased cycles.

The player supports a subset of declarative [SVG animation](svg-animation.md) and [CSS keyframes](svg-css.md). Matching path commands can change shape. Scripts, external resources, event handlers, embedded images, filters and motion paths are outside the supported subset. Aster opens no browser or network connection to play a wallpaper.

When possible Aster uploads the cached layers to the graphics driver once. If OpenGL is unavailable the same scene can be drawn with Cairo. To diagnose a driver problem, start a fresh instance from a terminal with `ASTER_WALLPAPER_RENDERER=cairo ./run --cosmic`. Use `ASTER_DEBUG_WALLPAPER=1` to log a graphics fallback. These variables affect only the process you launch.
