//! Convert named, hex, RGB and HSL colors to sRGB once when a track loads.
//! Keep red, green, blue and alpha on the same 0–255 scale for interpolation.
//! The renderer converts alpha back to a fraction when it writes `rgba()`,
//! so the sampler can mix source formats without consulting GTK.

use super::numeric::decimal;
use std::fmt::Write;

pub(super) fn parse(input: &str) -> Result<[f64; 4], String> {
    let input = input.to_ascii_lowercase();
    if input == "transparent" {
        return Ok([0.0; 4]);
    }
    if let Some(hex) = input.strip_prefix('#') {
        if !matches!(hex.len(), 3 | 4 | 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Invalid hexadecimal SVG color".into());
        }
        let stride = if hex.len() <= 4 { 1 } else { 2 };
        let mut color = [255.0; 4];
        for (i, channel) in color.iter_mut().take(hex.len() / stride).enumerate() {
            let pair = &hex[i * stride..(i + 1) * stride];
            let byte = u8::from_str_radix(pair, 16).map_err(|_| "Invalid color component")?;
            *channel = f64::from(if stride == 1 { byte * 17 } else { byte });
        }
        return Ok(color);
    }
    if let Some((function, rest)) = input.split_once('(') {
        let args = rest
            .strip_suffix(')')
            .ok_or("Unclosed CSS color function")?;
        return function_color(function, args);
    }
    let rgb = named(&input).ok_or("Unknown or unsupported SVG color")?;
    Ok([
        f64::from(rgb >> 16),
        f64::from((rgb >> 8) & 255),
        f64::from(rgb & 255),
        255.0,
    ])
}

fn number(input: &str) -> Result<f64, String> {
    input
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && n.abs() <= super::MAX_NUMBER)
        .ok_or_else(|| "Invalid CSS color component".into())
}

fn percentage(input: &str) -> Result<f64, String> {
    let value = number(
        input
            .strip_suffix('%')
            .ok_or("Expected a color percentage")?,
    )?;
    Ok(value.clamp(0.0, 100.0) / 100.0)
}

fn function_color(function: &str, args: &str) -> Result<[f64; 4], String> {
    // CSS allows comma-separated components and space-separated components
    // with an optional slash before alpha. Bound both forms to four fields.
    let components: Vec<_> = if args.contains(',') {
        args.split(',').take(5).map(str::trim).collect()
    } else {
        let (channels, alpha) = args
            .split_once('/')
            .map_or((args, None), |(rgb, a)| (rgb, Some(a)));
        let mut parts: Vec<_> = channels.split_ascii_whitespace().take(5).collect();
        if let Some(alpha) = alpha {
            parts.push(alpha.trim());
        }
        parts
    };
    let [a, b, c, ..] = components.as_slice() else {
        return Err("Missing CSS color channels".into());
    };
    let alpha = match components.len() {
        3 => 1.0,
        4 if components[3].ends_with('%') => percentage(components[3])?,
        4 => number(components[3])?.clamp(0.0, 1.0),
        _ => return Err("Too many CSS color channels".into()),
    };
    let [red, green, blue] = match function {
        "rgb" | "rgba" => {
            let channel = |s: &str| {
                if s.ends_with('%') {
                    percentage(s).map(|value| 255.0 * value)
                } else {
                    number(s).map(|value| value.clamp(0.0, 255.0))
                }
            };
            [channel(a)?, channel(b)?, channel(c)?]
        }
        "hsl" | "hsla" => {
            let angle = if let Some(turns) = a.strip_suffix("turn") {
                number(turns)? * 360.0
            } else if let Some(rad) = a.strip_suffix("rad") {
                number(rad)?.to_degrees()
            } else {
                number(a.strip_suffix("deg").unwrap_or(a))?
            };
            let hue = angle.rem_euclid(360.0) / 30.0;
            let lightness = percentage(c)?;
            let chroma = percentage(b)? * lightness.min(1.0 - lightness);
            let channel = |phase: f64| {
                let x = (phase + hue) % 12.0;
                255.0 * (lightness - chroma * (x - 3.0).min(9.0 - x).clamp(-1.0, 1.0))
            };
            [channel(0.0), channel(8.0), channel(4.0)]
        }
        _ => return Err("Unsupported CSS color function".into()),
    };
    Ok([red, green, blue, 255.0 * alpha])
}

pub(super) fn render(from: &[f64; 4], to: &[f64; 4], t: f64, output: &mut String) {
    let sample = |index: usize| from[index] + (to[index] - from[index]) * t;
    let [r, g, b] = [0, 1, 2].map(|i| sample(i).round() as u8);
    let alpha = sample(3);
    if alpha == 255.0 {
        let _ = write!(output, "#{r:02x}{g:02x}{b:02x}");
    } else {
        let _ = write!(output, "rgba({r},{g},{b},");
        decimal(alpha / 255.0, output);
        output.push(')');
    }
}

// CSS named colors are fixed sRGB values. The aliases share a single entry.
// Keep these as constants rather than depending on a theme or an X11 file.
#[rustfmt::skip]
fn named(name: &str) -> Option<u32> {
    Some(match name {
        "aliceblue" => 0xf0f8ff, "antiquewhite" => 0xfaebd7, "aqua" | "cyan" => 0x00ffff,
        "aquamarine" => 0x7fffd4, "azure" => 0xf0ffff, "beige" => 0xf5f5dc,
        "bisque" => 0xffe4c4, "black" => 0x000000, "blanchedalmond" => 0xffebcd,
        "blue" => 0x0000ff, "blueviolet" => 0x8a2be2, "brown" => 0xa52a2a,
        "burlywood" => 0xdeb887, "cadetblue" => 0x5f9ea0, "chartreuse" => 0x7fff00,
        "chocolate" => 0xd2691e, "coral" => 0xff7f50, "cornflowerblue" => 0x6495ed,
        "cornsilk" => 0xfff8dc, "crimson" => 0xdc143c, "darkblue" => 0x00008b,
        "darkcyan" => 0x008b8b, "darkgoldenrod" => 0xb8860b, "darkgray" | "darkgrey" => 0xa9a9a9,
        "darkgreen" => 0x006400, "darkkhaki" => 0xbdb76b, "darkmagenta" => 0x8b008b,
        "darkolivegreen" => 0x556b2f, "darkorange" => 0xff8c00, "darkorchid" => 0x9932cc,
        "darkred" => 0x8b0000, "darksalmon" => 0xe9967a, "darkseagreen" => 0x8fbc8f,
        "darkslateblue" => 0x483d8b, "darkslategray" | "darkslategrey" => 0x2f4f4f,
        "darkturquoise" => 0x00ced1, "darkviolet" => 0x9400d3, "deeppink" => 0xff1493,
        "deepskyblue" => 0x00bfff, "dimgray" | "dimgrey" => 0x696969, "dodgerblue" => 0x1e90ff,
        "firebrick" => 0xb22222, "floralwhite" => 0xfffaf0, "forestgreen" => 0x228b22,
        "fuchsia" | "magenta" => 0xff00ff, "gainsboro" => 0xdcdcdc, "ghostwhite" => 0xf8f8ff,
        "gold" => 0xffd700, "goldenrod" => 0xdaa520, "gray" | "grey" => 0x808080,
        "green" => 0x008000, "greenyellow" => 0xadff2f, "honeydew" => 0xf0fff0,
        "hotpink" => 0xff69b4, "indianred" => 0xcd5c5c, "indigo" => 0x4b0082,
        "ivory" => 0xfffff0, "khaki" => 0xf0e68c, "lavender" => 0xe6e6fa,
        "lavenderblush" => 0xfff0f5, "lawngreen" => 0x7cfc00, "lemonchiffon" => 0xfffacd,
        "lightblue" => 0xadd8e6, "lightcoral" => 0xf08080, "lightcyan" => 0xe0ffff,
        "lightgoldenrodyellow" => 0xfafad2, "lightgray" | "lightgrey" => 0xd3d3d3,
        "lightgreen" => 0x90ee90, "lightpink" => 0xffb6c1, "lightsalmon" => 0xffa07a,
        "lightseagreen" => 0x20b2aa, "lightskyblue" => 0x87cefa,
        "lightslategray" | "lightslategrey" => 0x778899, "lightsteelblue" => 0xb0c4de,
        "lightyellow" => 0xffffe0, "lime" => 0x00ff00, "limegreen" => 0x32cd32,
        "linen" => 0xfaf0e6, "maroon" => 0x800000, "mediumaquamarine" => 0x66cdaa,
        "mediumblue" => 0x0000cd, "mediumorchid" => 0xba55d3, "mediumpurple" => 0x9370db,
        "mediumseagreen" => 0x3cb371, "mediumslateblue" => 0x7b68ee, "mediumspringgreen" => 0x00fa9a,
        "mediumturquoise" => 0x48d1cc, "mediumvioletred" => 0xc71585, "midnightblue" => 0x191970,
        "mintcream" => 0xf5fffa, "mistyrose" => 0xffe4e1, "moccasin" => 0xffe4b5,
        "navajowhite" => 0xffdead, "navy" => 0x000080, "oldlace" => 0xfdf5e6,
        "olive" => 0x808000, "olivedrab" => 0x6b8e23, "orange" => 0xffa500,
        "orangered" => 0xff4500, "orchid" => 0xda70d6, "palegoldenrod" => 0xeee8aa,
        "palegreen" => 0x98fb98, "paleturquoise" => 0xafeeee, "palevioletred" => 0xdb7093,
        "papayawhip" => 0xffefd5, "peachpuff" => 0xffdab9, "peru" => 0xcd853f,
        "pink" => 0xffc0cb, "plum" => 0xdda0dd, "powderblue" => 0xb0e0e6,
        "purple" => 0x800080, "rebeccapurple" => 0x663399, "red" => 0xff0000,
        "rosybrown" => 0xbc8f8f, "royalblue" => 0x4169e1, "saddlebrown" => 0x8b4513,
        "salmon" => 0xfa8072, "sandybrown" => 0xf4a460, "seagreen" => 0x2e8b57,
        "seashell" => 0xfff5ee, "sienna" => 0xa0522d, "silver" => 0xc0c0c0,
        "skyblue" => 0x87ceeb, "slateblue" => 0x6a5acd, "slategray" | "slategrey" => 0x708090,
        "snow" => 0xfffafa, "springgreen" => 0x00ff7f, "steelblue" => 0x4682b4,
        "tan" => 0xd2b48c, "teal" => 0x008080, "thistle" => 0xd8bfd8,
        "tomato" => 0xff6347, "turquoise" => 0x40e0d0, "violet" => 0xee82ee,
        "wheat" => 0xf5deb3, "white" => 0xffffff, "whitesmoke" => 0xf5f5f5,
        "yellow" => 0xffff00, "yellowgreen" => 0x9acd32,
        _ => return None,
    })
}
