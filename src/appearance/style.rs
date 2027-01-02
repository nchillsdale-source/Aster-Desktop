//! Recolor only bundled stylesheets. Theme files contain colors and
//! quantities, never GTK directives, selectors, paths or resource URIs.
use super::{model::*, ACTIVE};
use std::borrow::Cow;

impl Design {
    // A white backdrop is the brightest possible case for alpha blending.
    // Use a small allowance for edge sheen and final channel rounding.
    fn brightest_surface(self) -> Rgb {
        let white = Rgb([255; 3]);
        self.tone
            .base()
            .mix(white, self.glass.transparency)
            .mix(white, self.glass.reflection.div_ceil(10) + 1)
    }

    // Retain differences between dark layers, especially the focused
    // control and its edge. Leave text and semantic status colors alone.
    fn surface(self, original: Rgb) -> Rgb {
        if self.tone == Tone::Midnight {
            return original;
        }
        let [r, g, b] = original.0;
        if r.max(g).max(b) > 94 || b < r || b - r > 32 || !(r..=b).contains(&g) {
            return original;
        }
        let value = (i16::from(r) + i16::from(g) * 2 + i16::from(b)) / 4;
        Rgb(self
            .tone
            .base()
            .0
            .map(|base| (i16::from(base) + value - 26).clamp(5, 104) as u8))
    }
}

pub(crate) fn palette(css: &str, contrast: bool) -> Cow<'_, str> {
    let design = ACTIVE.get();
    if contrast || (design.accent == ACCENTS[0].0 && design.tone == Tone::Midnight) {
        return Cow::Borrowed(css);
    }
    let accent = design.accent.readable();
    let highlight = accent.mix(Rgb([255; 3]), 15);
    let accent_rgb = accent.rgb();
    let mut buf = String::with_capacity(css.len());
    let mut tail = css;
    while let Some((prefix, after)) = tail.split_once('#') {
        buf.push_str(prefix);
        tail = after;
        let Some(raw) = after.get(..6) else {
            buf.push('#');
            continue;
        };
        let Some(color) = Rgb::parse(raw) else {
            buf.push('#');
            continue;
        };
        if after
            .as_bytes()
            .get(6)
            .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            buf.push('#');
            continue;
        }
        let next = match raw {
            "ffb38b" | "f0a581" if design.accent != ACCENTS[0].0 => accent,
            "ffbe97" | "ffbd96" | "ffbf9e" | "ffc39e" | "ffbd99" | "ffbd98" | "ffc3a1"
            | "ffc49f" | "ffc19f" | "ffc09d" | "ffbe9b" | "ffbb97" | "ffcdad"
                if design.accent != ACCENTS[0].0 =>
            {
                highlight
            }
            "ffcaac" if design.accent != ACCENTS[0].0 => accent.mix(Rgb([255; 3]), 30),
            "775543" | "624535" | "3f302d" | "342d2d" | "493934"
                if design.accent != ACCENTS[0].0 =>
            {
                design.tone.base().mix(accent, 29)
            }
            _ => design.surface(color),
        };
        buf.push_str(&next.hex());
        tail = &after[6..];
    }
    buf.push_str(tail);
    if design.accent != ACCENTS[0].0 {
        buf = buf
            .replace("rgba(255,179,139,", &format!("rgba({accent_rgb},"))
            .replace("rgba(255, 179, 139,", &format!("rgba({accent_rgb},"));
    }
    Cow::Owned(buf)
}

pub(crate) fn chrome(contrast: bool) -> String {
    let d = ACTIVE.get();
    let mut css = d.decorations.css();
    if !d.glass.enabled || contrast {
        return css;
    }
    let base = d.tone.base().rgb();
    let glass = d.glass;
    let accent = d.accent.readable().rgb();
    let opacity = 1. - f64::from(glass.transparency) / 100.;
    let shine = f64::from(glass.reflection) / 100.;
    let shadow = f64::from(glass.shadow) / 100.;
    // Only backplates are translucent. GDK text, icons and input widgets
    // remain at full alpha, including on a nearly white background.
    let wall = d.brightest_surface();
    let muted = Rgb([165, 172, 185]).readable_on(wall).hex();
    let caption = Rgb([185, 194, 213]).readable_on(wall).hex();
    let colored = d.accent.readable().readable_on(wall).hex();
    // Keep the usual 13% accent and 8.5% hover tint at half opacity.
    // The base in each mix keeps drive captions readable over white.
    let selected = d.tone.base().mix(d.accent.readable(), 26).rgb();
    let hovered = d.tone.base().mix(Rgb([255; 3]), 17).rgb();
    let overlay = format!("linear-gradient(147deg, rgba(255,255,255,{:.3}), rgba({accent},{:.3}) 24%, rgba(255,255,255,0) 58%)",shine*0.10,shine*0.055);
    let edge = format!("inset 0 1px rgba(255,255,255,{shine:.3})");
    let drop = format!("0 10px 28px rgba(1,3,11,{shadow:.3})");
    css.push_str(&format!(
        "
        window.aster-native-tool {{
            background: transparent;
        }}
        /* GTK uses the window color's alpha for the entire opaque
           region, including the separately painted native title bar.
           Keep those two fills in sync, even at zero transparency. */
        .surface, .surface.aster-window, .aster-glass,
        .aster-glass headerbar.window-header {{
            background-color: rgba({base},{opacity:.3});
            background-image: {overlay};
        }}
        .surface {{ box-shadow: {edge}, {drop}; }}
        .surface .muted, .surface .caption, .aster-glass .muted,
        .aster-glass .caption {{ color: {muted}; }}
        .surface .pref-help, .surface .settings-scope,
        .aster-glass .lumen-place-heading, .aster-glass .lumen-drive-space,
        .aster-glass .lumen-sidebar .icon-button {{ color: {caption}; }}
        .surface .accent, .aster-glass .window-brand {{ color: {colored}; }}
        .surface .pref-group .pref-help {{ color: #b9c2d5; }}
        .aster-native-tool .surface.aster-window {{ box-shadow: {edge}; }}
        window.aster-native-tool decoration, window.aster-glass decoration {{
            box-shadow: {drop};
        }}
        .aster-glass headerbar.window-header {{ box-shadow: {edge}; }}
        /* In-content headers already have a glass surface behind them. */
        .aster-window .window-header {{
            background-color: rgba({base},0.54);
            background-image: {overlay};
            box-shadow: {edge};
        }}
        /* The Lumen window already paints the glass and reflection once.
           Let that layer show through the file views and use a light tint
           to distinguish the side panes and controls. */
        @define-color lumen_canvas transparent;
        @define-color lumen_gutter rgba({base},0.20);
        @define-color lumen_grip alpha({caption},0.75);
        @define-color lumen_header rgba({base},0.35);
        @define-color lumen_tile rgba({base},0.30);
        @define-color lumen_gallery rgba(0,0,0,0.22);
        .aster-glass .lumen-sidebar, .aster-glass .lumen-bar,
        .aster-glass .lumen-preview, .aster-glass .lumen-search,
        .aster-glass .lumen-footer {{
            background-color: rgba({base},0.20);
        }}
        .aster-glass .lumen-file-view, .aster-glass.lumen treeview.view header button,
        .aster-glass .lumen-tab:not(.selected):not(.pointed),
        .aster-glass .lumen-place:not(.selected),
        .aster-glass .lumen-preview-idle, .aster-glass .lumen-preview-key {{
            color: {caption};
        }}
        .aster-glass .lumen-place:not(.selected):hover {{
            background-color: rgba({hovered},0.50);
        }}
        .aster-glass .lumen-place.selected, .aster-glass .lumen-bar button.current,
        .aster-glass #lumen-empty-bin:not(:disabled) {{
            color: {colored};
            background-color: rgba({selected},0.50);
        }}
        .aster-glass #lumen-empty-bin:hover:not(:disabled) {{
            background-color: rgba({selected},0.80);
        }}
        .aster-glass .lumen-place:focus, .aster-glass .lumen-bar button:focus {{
            box-shadow: inset 0 0 0 1px {colored};
        }}
        .aster-glass.lumen iconview.tiles.cell:not(:selected):not(:hover) {{
            box-shadow: inset 0 0 0 1px rgba(255,255,255,0.10);
        }}
        .aster-glass.lumen scrollbar:not(.dragging) slider:not(:active):not(:disabled) {{
            background-color: @lumen_grip;
        }}
        .aster-glass.lumen scrollbar:hover:not(.dragging) slider:not(:active):not(:disabled) {{
            background-color: {caption};
        }}
        .desktop-panel, .desktop-panel.dock {{
            background-image: {overlay};
            box-shadow: {edge};
        }}
        .desktop-panel.dock {{ box-shadow: {edge}, {drop}; }}
    "
    ));
    css
}

pub(crate) fn panel_fill(dock: bool, opacity: i32, contrast: bool) -> (String, f64) {
    let design = ACTIVE.get();
    let original = if dock {
        Rgb([29, 32, 45])
    } else {
        Rgb([20, 23, 34])
    };
    let color = if contrast {
        original
    } else {
        design.surface(original)
    };
    // The existing taskbar/dock opacity slider remains the panel's owner.
    (color.rgb(), f64::from(opacity) / 100.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_preserve_explicit_start_and_widget_accents() {
        let before = ACTIVE.replace(presets()[3].1);
        let themed = palette(crate::STYLE, false);
        assert!(themed.contains("background-color: @aster_apricot;"));
        assert!(themed.contains("alpha(@aster_apricot, .15)"));
        assert!(themed.contains(".peach.tint { color: rgb(255,179,139); }"));
        assert!(themed.contains("#6be0b5"));
        assert_eq!(
            palette("#161922-test #16192280", false),
            "#161922-test #16192280"
        );
        assert!(matches!(palette(crate::STYLE, true), Cow::Borrowed(_)));
        assert!(!chrome(true).contains("linear-gradient"));
        ACTIVE.set(before);
    }

    #[test]
    fn bright_wallpaper_keeps_captions_readable_at_maximum_glass() {
        for (tone, _) in TONES {
            let mut d = Design {
                tone,
                ..Default::default()
            };
            d.glass.transparency = 30;
            d.glass.reflection = 40;
            let wall = d.brightest_surface();
            for text in [
                Rgb([165, 172, 185]),
                Rgb([185, 194, 213]),
                Rgb([0, 0, 0]),
                ACCENTS[0].0,
            ] {
                let contrast =
                    (text.readable_on(wall).luminance() + 0.05) / (wall.luminance() + 0.05);
                assert!(contrast >= 4.5, "{tone:?}, {text:?} at {contrast}");
            }
        }
    }
}
