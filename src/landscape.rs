//! Draw Aster's built-in backgrounds in a 1600 × 940 design space. Scaling
//! each axis to the drawing area keeps the sun between the default cards.
//!
//! Each area owns one Cairo surface sized in physical pixels. A widget repaint
//! can reuse it, while a resize or a change in display scale can require a new
//! surface even when the wallpaper choice stays the same.

use cairo::{Context, Format, ImageSurface, LinearGradient, RadialGradient};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, f64::consts::TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wallpaper {
    #[default]
    Dusk,
    Night,
    Plain,
}

pub fn wallpaper(style: Wallpaper) -> gtk::DrawingArea {
    let view = gtk::DrawingArea::new();
    view.set_hexpand(true);
    view.set_vexpand(true);
    let cache: RefCell<Option<ImageSurface>> = RefCell::new(None);
    view.connect_draw(move |area, cr| {
        let scale = area.scale_factor().max(1);
        let (w, h) = (
            area.allocated_width() * scale,
            area.allocated_height() * scale,
        );
        let mut cached = cache.borrow_mut();
        if cached.as_ref().map(|s| (s.width(), s.height())) != Some((w, h)) {
            // Reuse this surface for partial redraws of the transparent widgets.
            // Throw away the previous allocation before making a larger one.
            cached.take();
            *cached = render(w, h, style).ok();
        }
        if let Some(image) = cached.as_ref() {
            image.set_device_scale(scale.into(), scale.into());
            let _ = cr.set_source_surface(image, 0., 0.);
            let _ = cr.paint();
        }
        glib::Propagation::Stop
    });
    view
}

/// Use a seeded generator so stars, ridges and pines stay in precisely the
/// same place on every redraw. No external data or randomness is required.
struct Seed(u32);
impl Seed {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX)
    }
}

fn rgb(color: u32) -> (f64, f64, f64) {
    let ch = |n| f64::from((color >> n) & 255u32) / 255.;
    (ch(16), ch(8), ch(0))
}

fn ink(cr: &Context, color: u32, opacity: f64) {
    let (r, g, b) = rgb(color);
    cr.set_source_rgba(r, g, b, opacity);
}

fn gradient(cr: &Context, y0: f64, y1: f64, stops: &[(f64, u32)]) -> Result<(), cairo::Error> {
    let fill = LinearGradient::new(0., y0, 0., y1);
    for &(at, color) in stops {
        let (r, g, b) = rgb(color);
        fill.add_color_stop_rgb(at, r, g, b);
    }
    cr.set_source(&fill)
}

fn glow(
    cr: &Context,
    x: f64,
    y: f64,
    radius: f64,
    color: u32,
    strength: f64,
) -> Result<(), cairo::Error> {
    let (r, g, b) = rgb(color);
    let fill = RadialGradient::new(x, y, 0., x, y, radius);
    for (at, opacity) in [(0., 1.), (0.24, 0.72), (0.55, 0.32), (1., 0.)] {
        fill.add_color_stop_rgba(at, r, g, b, opacity * strength);
    }
    cr.set_source(&fill)?;
    cr.paint()
}

/// Subdivide each segment at a progressively smaller amplitude. Unlike a
/// sine wave, the jagged skyline has both broad slopes and fine rock edges.
fn ridge_line(points: &mut Vec<(f64, f64)>, a: (f64, f64), b: (f64, f64), rng: &mut Seed) {
    if b.0 - a.0 < 2. {
        points.push(b);
        return;
    }
    let mid = (
        (a.0 + b.0) * 0.5,
        (a.1 + b.1) * 0.5 + (rng.unit() - 0.5) * (b.0 - a.0).powf(0.78) * 0.57,
    );
    ridge_line(points, a, mid, rng);
    ridge_line(points, mid, b, rng);
}

fn ridge(
    cr: &Context,
    rng: &mut Seed,
    peaks: &[(f64, f64)],
    top: u32,
    foot: u32,
    floor: f64,
) -> Result<(), cairo::Error> {
    let mut points = vec![peaks[0]];
    for pair in peaks.windows(2) {
        ridge_line(&mut points, pair[0], pair[1], rng);
    }
    let high = points.iter().map(|p| p.1).fold(floor, f64::min);
    gradient(cr, high, floor, &[(0., top), (1., foot)])?;
    cr.move_to(points[0].0, floor);
    for &(x, y) in &points {
        cr.line_to(x, y);
    }
    cr.line_to(points.last().unwrap().0, floor);
    cr.close_path();
    cr.fill()
}

fn pine(cr: &Context, x: f64, y: f64, size: f64, rng: &mut Seed) {
    // Draw one continuous outline. Oppositely wound half-trees would cut
    // holes out of neighboring trees when Cairo fills the combined path.
    cr.move_to(x, y - size);
    let mut right = [(0., 0.); 18];
    for sign in [-1., 1.] {
        for level in 1..=9 {
            let p = f64::from(level) / 10.;
            let side = size * sign * (0.026 + p * 0.125) * (0.80 + rng.unit() * 0.34);
            let pair = [
                (x + side, y - size * (1. - p)),
                (x + side * 0.34, y - size * (1.07 - p)),
            ];
            if sign < 0. {
                for (a, b) in pair {
                    cr.line_to(a, b);
                }
            } else {
                let start = 2 * (level as usize - 1);
                right[start..start + 2].copy_from_slice(&pair);
            }
        }
        cr.line_to(x + sign * size * 0.017, y + size * 0.1);
    }
    for &(a, b) in right.iter().rev() {
        cr.line_to(a, b);
    }
    cr.close_path();
}

fn forest(
    cr: &Context,
    rng: &mut Seed,
    rim: &[(f64, f64)],
    size: f64,
    color: u32,
) -> Result<(), cairo::Error> {
    let mut points = vec![rim[0]];
    for pair in rim.windows(2) {
        ridge_line(&mut points, pair[0], pair[1], rng);
    }
    ink(cr, color, 1.);
    let shore = size < 30.;
    let left = rim[0].0 == 0.;
    let bottom = if shore { 704. } else { 944. };
    if shore && !left {
        cr.move_to(1600., bottom);
    } else {
        cr.move_to(rim[0].0, bottom);
    }
    for &(x, y) in &points {
        cr.line_to(x, y);
    }
    if shore {
        let (x, y) = if left { *rim.last().unwrap() } else { rim[0] };
        let delta = if left { -1. } else { 1. };
        if !left {
            cr.line_to(1600., bottom);
        }
        cr.line_to(x + delta * 216., y + 15.);
        cr.line_to(x + delta * 164., y + 7.);
        cr.line_to(x, y + 3.);
        if left {
            cr.line_to(x - 175., y + 7.);
            cr.line_to(x - 188., y + 17.);
        }
    } else {
        cr.line_to(rim.last().unwrap().0, 944.);
    }
    cr.close_path();
    cr.fill()?;
    for &(x, y) in &points {
        if rng.unit() > 0.54 {
            continue;
        }
        let height = size * (0.15 + rng.unit().powi(3) * 0.95);
        pine(cr, x, y + height * 0.24, height, rng);
    }
    cr.fill()
}

pub fn render(width: i32, height: i32, style: Wallpaper) -> Result<ImageSurface, cairo::Error> {
    let image = ImageSurface::create(Format::Rgb24, width, height)?;
    let cr = Context::new(&image)?;
    let mut rng = Seed(1847);
    cr.scale(width as f64 / 1600., height as f64 / 940.);
    if style == Wallpaper::Plain {
        gradient(&cr, 0., 940., &[(0., 0x252b3d), (1., 0x151822)])?;
        cr.paint()?;
        return Ok(image);
    }

    let night = style == Wallpaper::Night;
    let shade = |day, dark| if night { dark } else { day };
    gradient(
        &cr,
        0.,
        644.,
        &[
            (0., shade(0x192847, 0x101730)),
            (0.34, shade(0x485d92, 0x173357)),
            (0.61, shade(0x9e82a7, 0x2f5476)),
            (0.80, shade(0xeb9d9c, 0x417797)),
            (1., shade(0xffce9e, 0x77a1ad)),
        ],
    )?;
    cr.paint()?;
    let sun = shade(0xffd5a5, 0x8bdaed);
    glow(&cr, 860., 537., 582., sun, 0.58)?;
    for _ in 0..220 {
        let (x, y) = (rng.unit() * 1600., rng.unit() * 392.);
        let radius = 0.33 + rng.unit().powi(3) * 1.1;
        ink(&cr, 0xfff7e9, (1. - y / 409.) * (rng.unit() * 0.76 + 0.23));
        cr.arc(x, y, radius, 0., TAU);
        cr.fill()?;
    }

    // Low strata catch the sun. Broken, thin bands give a sense of scale.
    for (x, y, w) in [
        (350., 339., 380.),
        (624., 392., 191.),
        (1075., 365., 307.),
        (935., 447., 175.),
        (124., 450., 415.),
    ] {
        for _ in 0..15 {
            let a = x + (rng.unit() - 0.5) * w;
            let b = y + rng.unit() * 11.;
            let r = w * rng.unit() * 0.62;
            ink(&cr, sun, 0.075);
            cr.move_to(a - r, b + 2.);
            cr.line_to(a + r, b - 2.);
            cr.line_to(a + 0.13 * r, b + 3.);
            cr.close_path();
            cr.fill()?;
        }
    }
    glow(&cr, 853., 468., 222., sun, 0.46)?;
    cr.save()?;
    // Keep a round sun when a window has a different aspect ratio.
    cr.translate(853., 468.);
    cr.scale(
        (height as f64 * 1600. / (width as f64 * 940.)).clamp(0.64, 1.55),
        1.,
    );
    cr.arc(0., 0., 77., 0., TAU);
    gradient(
        &cr,
        -77.,
        77.,
        &[
            (0., shade(0xfffbe3, 0xf1ffff)),
            (1., shade(0xffda9a, 0xa6dbee)),
        ],
    )?;
    cr.fill()?;
    cr.restore()?;

    ridge(
        &cr,
        &mut rng,
        &[
            (0., 412.),
            (252., 381.),
            (462., 495.),
            (538., 468.),
            (664., 535.),
            (787., 512.),
            (847., 541.),
            (987., 482.),
            (1092., 445.),
            (1170., 469.),
            (1344., 388.),
            (1600., 415.),
        ],
        shade(0x9b7797, 0x265473),
        shade(0xf7b3a8, 0x719fb2),
        646.,
    )?;
    ridge(
        &cr,
        &mut rng,
        &[
            (0., 346.),
            (176., 404.),
            (213., 386.),
            (396., 494.),
            (440., 479.),
            (506., 523.),
            (602., 511.),
            (805., 595.),
            (991., 531.),
            (1128., 470.),
            (1217., 428.),
            (1271., 451.),
            (1486., 345.),
            (1600., 357.),
        ],
        shade(0x574e81, 0x1f3e62),
        shade(0xc78fa8, 0x477593),
        646.,
    )?;
    ridge(
        &cr,
        &mut rng,
        &[
            (0., 424.),
            (234., 475.),
            (396., 548.),
            (483., 540.),
            (673., 602.),
            (791., 616.),
            (931., 595.),
            (1118., 524.),
            (1213., 550.),
            (1343., 482.),
            (1600., 433.),
        ],
        shade(0x393f70, 0x142e4c),
        shade(0x7778a1, 0x365a78),
        646.,
    )?;
    ridge(
        &cr,
        &mut rng,
        &[
            (0., 502.),
            (118., 514.),
            (326., 552.),
            (460., 613.),
            (635., 631.),
            (736., 640.),
            (924., 637.),
            (1100., 609.),
            (1328., 521.),
            (1511., 511.),
            (1600., 491.),
        ],
        0x253258,
        0x495c83,
        646.,
    )?;

    cr.save()?;
    cr.rectangle(0., 645., 1600., 296.);
    cr.clip();
    gradient(
        &cr,
        645.,
        940.,
        &[
            (0., shade(0xeeabba, 0x6390a9)),
            (0.20, shade(0x9f88a7, 0x47718f)),
            (0.57, 0x43547a),
            (1., 0x202d4d),
        ],
    )?;
    cr.paint()?;
    glow(&cr, 853., 644., 275., sun, 0.51)?;
    for _ in 0..1200 {
        let t = rng.unit();
        let (x, y) = (rng.unit() * 1600., 646. + t * t * 294.);
        let light = (x - 853.).abs() < rng.unit() * (55. + 130. * t);
        let len = (4. + rng.unit() * 89.) * (t + 0.2);
        ink(
            &cr,
            if light { 0xffecd5 } else { 0x242e50 },
            if light { 0.42 } else { 0.07 },
        );
        cr.rectangle(x, y, len, 0.3 + rng.unit() * 1.4);
        cr.fill()?;
    }
    cr.restore()?;

    // Offset the near shorelines to leave the reflected light unobstructed.
    forest(
        &cr,
        &mut rng,
        &[
            (0., 516.),
            (262., 608.),
            (396., 634.),
            (631., 659.),
            (690., 668.),
        ],
        19.,
        0x233557,
    )?;
    forest(
        &cr,
        &mut rng,
        &[(1040., 670.), (1269., 638.), (1428., 573.), (1600., 541.)],
        22.,
        0x233557,
    )?;
    forest(
        &cr,
        &mut rng,
        &[
            (0., 576.),
            (261., 665.),
            (469., 710.),
            (690., 793.),
            (895., 913.),
            (1123., 967.),
        ],
        64.,
        0x172541,
    )?;
    forest(
        &cr,
        &mut rng,
        &[
            (536., 954.),
            (766., 882.),
            (1015., 806.),
            (1157., 733.),
            (1290., 705.),
            (1497., 658.),
            (1600., 588.),
        ],
        84.,
        0x132239,
    )?;
    forest(
        &cr,
        &mut rng,
        &[
            (0., 695.),
            (182., 782.),
            (384., 824.),
            (745., 938.),
            (946., 980.),
        ],
        155.,
        0x0e192e,
    )?;
    forest(
        &cr,
        &mut rng,
        &[(984., 972.), (1260., 857.), (1380., 838.), (1600., 737.)],
        145.,
        0x0b1629,
    )?;
    Ok(image)
}
