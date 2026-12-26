//! Minimal emergency drawings for systems without librsvg. Keep the same
//! category colors and silhouette. This path needs neither a theme nor font.
use super::Icon::{self, *};
use cairo::{Context, Error, Format, ImageSurface};
use std::f64::consts::TAU;

pub(super) fn draw(icon: Icon, size: i32) -> Result<ImageSurface, Error> {
    let surface = ImageSurface::create(Format::ARgb32, size, size)?;
    let c = Context::new(&surface)?;
    c.scale(size as f64 / 24., size as f64 / 24.);
    let xml = icon.svg();
    // Read a color from the static artwork itself. The only callers supply
    // Icon keys, never a string from a user's filesystem.
    let rgb = xml
        .split_once("stop-color=\"#")
        .and_then(|(_, s)| s.get(..6))
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .unwrap_or(0xdee1ec);
    let channel = |shift: u32| f64::from((rgb >> shift) & 255) / 255.;
    c.set_source_rgb(channel(16), channel(8), channel(0));
    if xml.contains("url(#tab)") {
        c.rectangle(1., 5., 22., 16.);
        c.rectangle(1., 3., 10., 4.);
        c.fill()?;
        c.set_source_rgba(0., 0., 0., 0.18);
        c.rectangle(1., 5., 22., 2.);
        c.fill()?;
        return Ok(surface);
    }
    c.move_to(3., 1.);
    c.line_to(15., 1.);
    c.line_to(21., 7.);
    c.line_to(21., 23.);
    c.line_to(3., 23.);
    c.fill()?;
    c.set_source_rgba(0., 0., 0., 0.2);
    c.move_to(15., 1.);
    c.line_to(21., 7.);
    c.line_to(15., 7.);
    c.fill()?;
    c.set_source_rgb(0.04, 0.09, 0.18);
    c.set_line_width(2.);
    match icon {
        Video | Animation | Application => {
            c.move_to(8., 8.);
            c.line_to(18., 14.);
            c.line_to(8., 20.);
            c.fill()?;
        }
        Image | Raw | Vector | Design => {
            c.move_to(5., 19.);
            c.line_to(10., 11.);
            c.line_to(14., 16.);
            c.line_to(16., 14.);
            c.line_to(19., 19.);
            c.fill()?;
            c.arc(16., 10., 2., 0., TAU);
            c.fill()?;
        }
        Music | Audio | Score | Playlist => {
            c.arc(10., 17., 3., 0., TAU);
            c.fill()?;
            c.move_to(12., 17.);
            c.line_to(12., 9.);
            c.line_to(17., 10.);
            c.stroke()?;
        }
        Link | Shortcut | Desktop => {
            c.move_to(7., 19.);
            c.line_to(17., 9.);
            c.move_to(9., 9.);
            c.line_to(17., 9.);
            c.line_to(17., 17.);
            c.stroke()?;
        }
        _ => {
            for y in [10., 14., 18.] {
                c.move_to(6., y);
                c.line_to(18., y);
            }
            c.stroke()?;
        }
    }
    Ok(surface)
}
