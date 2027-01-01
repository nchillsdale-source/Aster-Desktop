//! Small, scale-independent preview. No screen capture, live app content or
//! extra desktop is involved. Blur is illustrated using the edge softness
//! of the same ribbons behind the miniature window.
use super::{
    decorations::{Side, Style},
    model::{Design, Rgb},
};
use crate::ui::preferences::rounded;
use cairo::{Context, LinearGradient};
use std::f64::consts::PI;

pub(super) const HEIGHT: i32 = 156;

fn paint(cr: &Context, c: Rgb, a: f64) {
    let [r, g, b] = c.0.map(|v| f64::from(v) / 255.);
    cr.set_source_rgba(r, g, b, a);
}
fn tile(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    rounded(cr, x, y, w, h, r);
    let _ = cr.fill();
}
fn stop(gradient: &LinearGradient, t: f64, c: Rgb, a: f64) {
    let [r, g, b] = c.0.map(|v| f64::from(v) / 255.);
    gradient.add_color_stop_rgba(t, r, g, b, a);
}
fn sky(cr: &Context, w: f64, h: f64, c: Rgb, blur: f64) {
    let bg = LinearGradient::new(0., 0., w, h * 0.4);
    stop(&bg, 0., Rgb([17, 44, 73]), 1.);
    stop(&bg, 0.45, Rgb([76, 97, 160]), 1.);
    stop(&bg, 1., c.mix(Rgb([48, 34, 92]), 33), 1.);
    let _ = cr.set_source(&bg);
    let _ = cr.paint();
    let sun = c.mix(Rgb([250, 252, 255]), 44);
    for (index, color) in [
        sun,
        c,
        Rgb([88, 153, 213]),
        Rgb([42, 86, 154]),
        Rgb([20, 39, 78]),
    ]
    .into_iter()
    .enumerate()
    {
        let i = index as f64;
        let rise = h * (0.15 + i * 0.15);
        let bands = if blur > 0. { 9 } else { 1 };
        cr.push_group();
        cr.set_operator(cairo::Operator::Add);
        for k in 0..bands {
            let y = rise + ((k as f64 + 0.5) / bands as f64 - 0.5) * blur * 2.5;
            cr.move_to(-1., y + h * 0.55);
            cr.curve_to(
                w * 0.22,
                y - h * 0.45,
                w * 0.39,
                y + h * 1.15,
                w * 0.77,
                y - h * 0.05,
            );
            cr.curve_to(
                w * 0.93,
                y - h * 0.42,
                w,
                y + h * 0.17,
                w + 1.,
                y + h * 0.12,
            );
            cr.line_to(w + 1., h);
            cr.line_to(-1., h);
            cr.close_path();
            paint(cr, color, 1. / bands as f64);
            let _ = cr.fill();
        }
        let _ = cr.pop_group_to_source();
        let _ = cr.paint_with_alpha(0.82);
    }
}

pub(super) fn draw(cr: &Context, w: f64, h: f64, d: Design) {
    let accent = d.accent.readable();
    let white = Rgb([248, 250, 255]);
    let base = d.tone.base();
    let glass = d.glass;
    let _ = cr.save();
    // Keep the miniature's title bar, controls and shadows in proportion
    // when a short viewport leaves less room above the first setting.
    let scale = (h / f64::from(HEIGHT)).min(1.);
    cr.scale(scale, scale);
    let (w, h) = (w / scale, h / scale);
    rounded(cr, 0., 0., w, h, 12.);
    cr.clip();
    sky(cr, w, h, accent, 0.);
    let width = (w * 0.60).clamp(245., 412.).min(w - 24.);
    let height = (h - 36.).max(60.);
    let x = ((w - width) / 2.).floor();
    let y = ((h - height) / 2.).floor() - 3.;
    let radius = f64::from(d.decorations.radius) * 0.72;
    let bar = f64::from(d.decorations.height) * 0.52;
    let shadow = if glass.enabled { glass.shadow } else { 32 };
    for i in (1..=9).rev() {
        let p = f64::from(i);
        paint(cr, Rgb([3, 4, 9]), f64::from(shadow) * 0.0015);
        tile(
            cr,
            x - p,
            y + 6. - p,
            width + 2. * p,
            height + 2. * p,
            radius + p,
        );
    }
    let _ = cr.save();
    rounded(cr, x, y, width, height, radius);
    cr.clip();
    if glass.enabled {
        sky(cr, w, h, accent, glass.blur.into());
    }
    let opacity = if glass.enabled {
        1. - f64::from(glass.transparency) / 100.
    } else {
        1.
    };
    paint(cr, base, opacity);
    let _ = cr.paint();
    paint(cr, white, 0.065);
    tile(cr, x, y, width, bar, 0.);
    if glass.enabled {
        let shine = LinearGradient::new(x, y, x + width * 0.55, y + height);
        stop(&shine, 0., white, f64::from(glass.reflection) / 140.);
        stop(&shine, 0.56, accent, 0.);
        let _ = cr.set_source(&shine);
        let _ = cr.paint();
    }
    let side = d.decorations.side;
    let title_x = if side == Side::Left { x + 64. } else { x + 13. };
    paint(cr, accent, 1.);
    tile(cr, title_x, y + bar / 2. - 3., 9., 7., 1.5);
    paint(cr, white, 0.78);
    tile(cr, title_x + 14., y + bar / 2. - 1.7, 46., 3.4, 1.7);
    let (start, order) = if side == Side::Left {
        (x + 14., [2, 0, 1])
    } else {
        (x + width - 48., [0, 1, 2])
    };
    for (index, id) in order.into_iter().enumerate() {
        let cx = start + index as f64 * 17.;
        let cy = y + bar / 2.;
        if d.decorations.style != Style::Classic {
            let color = if d.decorations.style == Style::Color {
                [
                    Rgb([245, 197, 109]),
                    Rgb([113, 215, 179]),
                    Rgb([255, 149, 142]),
                ][id]
            } else {
                base.mix(white, 21)
            };
            paint(cr, color, 1.);
            cr.arc(cx, cy, 5.8, 0., PI * 2.);
            let _ = cr.fill();
        }
        paint(
            cr,
            if d.decorations.style == Style::Color {
                base
            } else {
                white
            },
            1.,
        );
        cr.set_line_width(1.);
        match id {
            0 => {
                cr.move_to(cx - 2.5, cy + 1.);
                cr.line_to(cx + 2.5, cy + 1.);
            }
            1 => cr.rectangle(cx - 2., cy - 2., 4., 4.),
            _ => {
                cr.move_to(cx - 2., cy - 2.);
                cr.line_to(cx + 2., cy + 2.);
                cr.move_to(cx - 2., cy + 2.);
                cr.line_to(cx + 2., cy - 2.);
            }
        }
        let _ = cr.stroke();
    }
    let sidebar = width * 0.27;
    let body = y + bar;
    paint(cr, base, 0.4);
    tile(cr, x, body, sidebar, height - bar, 0.);
    for row in 0..3 {
        let top = body + 9. + 14. * row as f64;
        if row == 0 {
            paint(cr, accent, 0.21);
            tile(cr, x + 5., top - 4., sidebar - 10., 12., 3.);
        }
        paint(
            cr,
            if row == 0 { accent } else { white },
            if row == 0 { 1. } else { 0.55 },
        );
        tile(cr, x + 11., top, 4., 4., 1.5);
        tile(cr, x + 19., top, sidebar * 0.49, 3., 1.5);
    }
    let left = x + sidebar + 13.;
    let rw = width - sidebar - 26.;
    paint(cr, white, 0.85);
    tile(cr, left, body + 9., rw * 0.32, 4., 2.);
    paint(cr, white, 0.09);
    tile(cr, left, body + 20., rw, 23., 5.);
    paint(cr, white, 0.63);
    tile(cr, left + 8., body + 30., rw * 0.48, 3., 1.5);
    paint(cr, accent, 1.);
    tile(cr, left + rw - 31., body + 26., 23., 11., 5.5);
    paint(cr, base, 1.);
    tile(cr, left + rw - 19., body + 28., 7., 7., 3.5);
    paint(cr, accent, 1.);
    tile(cr, left, body + 52., rw * 0.24, 10., 3.);
    paint(cr, white, 0.18);
    tile(cr, left + rw * 0.24 + 6., body + 52., rw * 0.24, 10., 3.);
    let _ = cr.restore();
    paint(cr, white, 0.26);
    rounded(cr, x + 0.5, y + 0.5, width - 1., height - 1., radius);
    let _ = cr.stroke();
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_blur_softens_the_high_contrast_bands() {
        let sharpest = |blur| {
            let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, 320, 160).unwrap();
            {
                let cr = Context::new(&image).unwrap();
                sky(&cr, 320., 160., Rgb([251, 169, 103]), blur);
            }
            let stride = image.stride() as usize;
            let pixels = image.data().unwrap();
            let mut edge = 0;
            for x in 4..316 {
                for y in 1..159 {
                    let i = y * stride + x * 4;
                    let delta: u32 = (0..4)
                        .map(|k| pixels[i + k].abs_diff(pixels[i + k - stride]) as u32)
                        .sum();
                    edge = edge.max(delta);
                }
            }
            edge
        };
        let (sharp, soft) = (sharpest(0.), sharpest(12.));
        assert!(
            sharp > 100 && soft > 0 && soft * 2 < sharp,
            "expected a softer edge than {sharp}, got {soft}"
        );
    }
}
