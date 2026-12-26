# Animated SVG wallpapers

Open **Aster Settings → Wallpaper → Choose SVG…** or **Widgets → Change wallpaper → Choose SVG…**. Check the path and choose **Use wallpaper**. Each [workspace](workspaces.md) keeps its own copy. See [Wallpaper and motion](wallpapers.md) for playback controls and renderer diagnostics.

Aster samples declarative SVG animations by elapsed time. The same sampler handles [CSS keyframes](svg-css.md). It uses librsvg to rasterize reusable layers or whole frames, without a browser or JavaScript.

## Try a small example

Save the following as `orbit.svg` and select it as a wallpaper. The blue disc stays centered while the small dot orbits it. The dot changes color twice per orbit. The group’s original translation supplies the center of rotation.

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 360">
  <rect width="640" height="360" fill="#0c1425"/>
  <circle cx="320" cy="180" r="56" fill="#304f79"/>
  <circle cx="320" cy="180" r="106" fill="none" stroke="#456181"/>
  <g transform="translate(320 180)">
    <animateTransform attributeName="transform" type="rotate"
        additive="sum" from="0" to="360" dur="24s" repeatCount="indefinite"/>
    <circle cx="106" cy="0" r="11" fill="#ffb38b">
      <animate attributeName="fill" values="#ffb38b;#fff3cd;#ffb38b"
          dur="12s" repeatCount="indefinite"/>
    </circle>
  </g>
</svg>
```

The changing fill inside the rotating group requires whole-frame rendering. Remove the inner `<animate>` and keep the dot a solid color to try the layer cache.

## Keeping motion lightweight

- Start with a positive-size `viewBox`. Put static artwork together and wrap each moving object in its own top-level `<g>`. Place the transform or opacity animation directly inside that group. Shared gradients belong in a top-level `<defs>`. See [Northlight](../assets/wallpapers/aurora.svg).
- Each independently animated group needs a layer. Consecutive static siblings can share one. Aster caches up to ten layers and crops transparent margins. The 64 MiB budget covers cached pixel data. Driver resources, working buffers and copies during resizing require additional memory.
- Keep each moving group’s original artwork within roughly 15% beyond each edge. Aster checks the entire group, including disconnected shapes, without changing percentage coordinates. Apply opacity to the moving group itself. For a single shape with no stroke, `fill-opacity` can avoid an extra blending surface.
- Paths that change shape, nested animations, inner blending, complex styling or objects farther offscreen can require full frames. Aster keeps the original vector scene available. The fallback renders one job at a time and can blend buffered frames.
- The output canvas uses device pixels up to the area of 3840 × 2160. A layer’s source artwork can span roughly 12 megapixels to keep a cropped view sharp. Animated full-frame samples use up to the area of 1920 × 1080. Resolution limits preserve the aspect ratio and cap each axis at 8192 pixels.

## What can change

Use `<animate>` for a sequence, `<animateTransform>` for one transform operation, and `<set>` for an immediate change. A child animation targets its parent by default. An internal `href="#id"` or `xlink:href="#id"` can point at another element in the same document.

| Kind | Supported target attributes |
| --- | --- |
| Colors and opacity | `fill`, `stroke`, `color`, `stop-color`, `opacity`, `fill-opacity`, `stroke-opacity`, `stop-opacity` |
| Lines and text sizing | `stroke-width`, `stroke-dasharray`, `stroke-dashoffset`, `font-size`, `letter-spacing` |
| Position and size | `x`, `y`, `x1`, `y1`, `x2`, `y2`, `cx`, `cy`, `r`, `rx`, `ry`, `fx`, `fy`, `fr`, `width`, `height`, `offset` |
| Paths and transforms | `d`, `points`, `viewBox`, `transform`, `gradientTransform` |
| Discrete changes | `visibility`, `display` |

- **Values.** Separate keyframes with semicolons. A `values` list takes precedence over `from`, `to` and `by`. Use `from` and `to` for two endpoints, or `from` and `by` for a relative change. A lone `to` or `by` uses the original attribute or a basic default. For inherited styles, specify both endpoints explicitly. A `set` uses only `to`.
- **Lengths.** Use unitless numbers or matching units across frames. Supported suffixes are `%`, `px`, `em`, `ex`, `rem`, `pt`, `pc`, `in`, `cm` and `mm`. Opacity and gradient offsets accept fractions or percentages. Coordinates in transforms, paths, points and view boxes are unitless.
- **Colors.** Use CSS named colors, `transparent`, hexadecimal colors with 3, 4, 6 or 8 digits, or `rgb()`, `rgba()`, `hsl()` and `hsla()`. Interpolation uses sRGB channels and alpha. Paint keywords such as `none` switch discretely. To animate a gradient, animate its stops or its `gradientTransform`. The sampler rejects animated paint-server URLs.
- **Path morphing.** Keep the same command sequence and coordinate count in every frame. Uppercase and lowercase commands have different meanings. Spaces and commas can differ. Aster expands repeated coordinate groups and preserves the binary flags in elliptical arcs. Use `calcMode="discrete"` to switch between unrelated valid paths.
- **Transforms.** Supported types are `translate`, `scale`, `rotate`, `skewX` and `skewY`. Use degrees without a suffix. Give every rotation the same number of arguments, such as `0 320 180` and `360 320 180` for a fixed pivot. For compound transforms, use `<animate attributeName="transform">` with a matching list of functions at every stop. Explicit six-number matrices work in these lists.
- **Composition.** An animation replaces the target value by default. For transforms, `additive="sum"` appends the animated operation to the original transform list. Compatible numeric values also support addition. If several animations target the same attribute at the same time, the last active one wins.

## Time and easing

| Attribute | Behavior |
| --- | --- |
| `begin`, `end`, `dur` | Use seconds by default, a suffix such as `250ms`, `4s`, `2min` or `1h`, or a clock such as `00:03.5` or `01:00:00`. A negative `begin` starts partway through the animation. `end` refers to the document clock. |
| `repeatCount`, `repeatDur` | Use a positive count, including a fraction, or `indefinite`. A repeat duration limits total running time. The earliest applicable end wins. |
| `fill` on the animation | The default `remove` restores the underlying value. `freeze` holds the final sample, even partway through a repeat. |
| `calcMode` | `linear` is the numeric default. `discrete` holds each value. `paced` apportions time by component distance and ignores explicit key times. `spline` eases each interval independently. |
| `keyTimes` | Use one nondecreasing fraction per value, beginning at 0. End at 1 for continuous interpolation. Repeated times make an immediate jump. |
| `keySplines` | In spline mode supply one cubic Bézier curve per interval. Each curve has four numbers in the range 0 through 1. Separate curves with semicolons. |

For example, this pulse takes four seconds, brightens over the first quarter, then fades back down. The two curves change the rate of motion within those intervals.

```xml
<animate attributeName="opacity" values="0.35;1;0.35" dur="4s"
    repeatCount="indefinite" calcMode="spline" keyTimes="0;0.25;1"
    keySplines="0.42 0 1 1;0 0 0.58 1"/>
```

Specify a finite, positive `dur` to interpolate. An omitted or indefinite simple duration holds the first value. This is useful for a delayed `set`. Repeating indefinitely uses `repeatCount="indefinite"` with a finite duration.

## Limits and troubleshooting

- Choose a regular UTF-8 SVG file up to 2 MiB. The expanded document can use up to 3 MiB, 12,000 XML nodes and 96 tracks. Styles are limited to 256 KiB. Deeply nested, cyclic or excessively repeated references are rejected.
- A track can have up to 256 keyframes. Each animated value is limited to 8,192 bytes and 4,096 numeric components. Numeric components must be finite, with absolute value at most one billion.
- Use local fragments with unique IDs. Scripts, event handlers, external resources, embedded images, filters, masks, patterns, foreign objects and DTDs are unsupported. Aster checks the document before and after CSS expansion and renders a full frame before saving an import.
- Use ordinary clock offsets. Scripted events, interaction triggers, synchronized starts based on another animation, `animateMotion`, and `accumulate="sum"` are outside the supported subset. Keep all resources in the document.
- If an import reports incompatible values, compare units, path commands and argument counts between adjacent frames. Use the same units at both ends, even when one value is zero.
- Rendering needs librsvg 2.46 or newer. Cover crops centrally, Contain leaves navy margins, and Stretch fills the available space independently along each axis. Transparent areas show the same navy background.

For the underlying standards, see [SVG 1.1 animation](https://www.w3.org/TR/SVG11/animate.html) and the [librsvg rendering API](https://gnome.pages.gitlab.gnome.org/librsvg/Rsvg-2.0/method.Handle.render_document.html).
