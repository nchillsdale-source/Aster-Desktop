# CSS animations in SVG wallpapers

Open **Widgets → Change wallpaper → Choose SVG…** in the workspace you want to customize. The [wallpaper browser](wallpapers.md#bring-your-own-svg) shows the selected file before you import it.

Choose the included [drift.svg](../examples/drift.svg) as a wallpaper. The peach disc moves across the canvas over six seconds, then reverses smoothly. To try a slower animation, change `6s` to `12s`, save a copy, and import that copy.

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 360">
  <title>Drift</title>
  <style>
    @keyframes drift {
      from { transform: translateX(0);     opacity: 0.55 }
      50%  {                               opacity: 1 }
      to   { transform: translateX(320px); opacity: 0.55 }
    }
    .sun { animation: drift 6s ease-in-out infinite alternate }
  </style>
  <rect width="640" height="360" fill="#101c34"/>
  <circle class="sun" cx="160" cy="180" r="56" fill="#ffb38b"/>
</svg>
```

## Authoring guide

Aster converts supported CSS keyframes to [SVG animation tracks](svg-animation.md) once when loading the file. Playback uses the same clock and renderer as native SVG animations.

- Target a tag, `.class`, `#id`, a combination such as `circle.sun`, or a comma-separated list. An inline `style` on the element takes precedence. Use simple ASCII names.
- Give each element one CSS animation. Use multiple properties inside its keyframes or nest groups for separate timelines. Use `from`, `to` and percentage stops. Specify both endpoints for inherited colors or complex initial transforms.
- Use `animation` shorthand or its longhand properties. Times accept `s` or `ms`, including a negative delay. Repeat counts can be positive numbers or `infinite`. Directions include `normal`, `reverse`, `alternate` and `alternate-reverse`. All four fill modes are supported.
- Choose `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out` or `cubic-bezier()` with four coordinates in the range 0–1. The default is `ease`.
- Animate opacity, fill, stroke, color, gradient stops, stroke width or dash offset, basic shape coordinates and dimensions, font size or letter spacing. Use unitless numbers, pixels or matching percentages. Colors accept names, hexadecimal notation, RGB and HSL.
- Use `rotate`, `translate`, `scale`, their supported axis variants, `skewX` or `skewY`. Keep the functions in the same order at every stop. A `none` stop supplies the identity transform. Angles accept `deg`, `rad`, `grad` or `turn`. Translations use pixels or unitless SVG coordinates.
- For a pivot, give `transform-origin` two pixel coordinates or percentages relative to the root viewBox. For a circle, ellipse or rectangle, `transform-box: fill-box` with `transform-origin: center` uses its own starting geometry. Put constant placement on a parent group. Avoid a separate static CSS `transform` on the animated element.

Animated descendant and state selectors, nested animation rules, `!important` on animation declarations, CSS variables, step timing, paused timelines and 3D transforms are outside this subset.

## Import limits

Use self-contained UTF-8 SVG. Ordinary shapes, text, gradients, clip paths, symbols and `<use href="#shape"/>` references work with unique local IDs. Keep scripts, event handlers, foreign content, external files, CSS imports and escapes, embedded images, filters, masks and patterns out of the file. Aster checks the XML and local references before and after conversion. Repeated references count toward rendering limits, and circular references are rejected.

The file limit is 2 MiB. Converted XML may use up to 3 MiB, with 12,000 XML nodes, 256 KiB of styles and 96 animation tracks. Each animated property consumes a track. Backwards fill during a positive delay adds a temporary track. Use at most 256 stops per track, including implied endpoints, or 128 for alternating motion. Each animated value is limited to 8 KiB.
