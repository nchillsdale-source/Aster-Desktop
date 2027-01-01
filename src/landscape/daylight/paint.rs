//! Two original panoramic illustrations. Render into the target resolution
//! with a fixed horizon, seeded silhouettes and changing atmospheric colors.
use super::{Frame, Scene, Weather};
use crate::landscape::{glow, gradient, ink, pine, rgb, ridge, Seed};
use cairo::{Context, Format, ImageSurface, LinearGradient};
use std::f64::consts::{PI, TAU};

type Painted = Result<(), cairo::Error>;
const HORIZON: f64 = 555.;

fn mix(a: u32, b: u32, t: f64) -> u32 {
    let ratio = t.clamp(0., 1.);
    let channel = |shift| {
        let component = |color: u32| f64::from((color >> shift) & 255_u32);
        (component(a) * (1. - ratio) + component(b) * ratio).round() as u32
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

struct Color {
    night: f64,
    noon: f64,
    evening: bool,
    weather: Weather,
}

impl Color {
    fn sample(&self, night: u32, morning: u32, evening: u32, noon: u32) -> u32 {
        let twilight = if self.evening { evening } else { morning };
        let base = mix(mix(twilight, noon, self.noon), night, self.night);
        let tint = match self.weather {
            Weather::Fog => 0.23,
            Weather::Snow => 0.38,
            Weather::Rain => 0.64,
            _ => 0.,
        };
        // Storms turn cooler without sacrificing the values of the
        // distant ridges against the sky or the foreground silhouettes.
        let (r, g, b) = rgb(base);
        let value = 0.21 * r + 0.72 * g + 0.07 * b;
        mix(base, mix(0x081831, 0xb6cfe1, value), tint)
    }
}

fn poly(cr: &Context, color: u32, opacity: f64, points: &[(f64, f64)]) -> Painted {
    ink(cr, color, opacity);
    for &(x, y) in points {
        cr.line_to(x, y);
    }
    cr.close_path();
    cr.fill()
}

fn sky(cr: &Context, color: &Color, x: f64, y: f64, aspect: f64) -> Painted {
    let sample = |a, b, c, d| color.sample(a, b, c, d);
    gradient(
        cr,
        0.,
        HORIZON,
        &[
            (0., sample(0x081231, 0x3e4e90, 0x292658, 0x076ebc)),
            (0.42, sample(0x153969, 0xbc95cc, 0xaa5893, 0x53bcee)),
            (0.78, sample(0x3f7495, 0xffb39e, 0xff9066, 0xb5e3ec)),
            (1., sample(0x89b6be, 0xffeca8, 0xffce84, 0xfff2cf)),
        ],
    )?;
    cr.paint()?;
    let mut rng = Seed(8070);
    if color.night > 0. {
        for _ in 0..340 {
            let (a, b) = (rng.unit() * 1600., rng.unit() * 478.);
            let radius = 0.48 + rng.unit().powi(5) * 1.4;
            ink(
                cr,
                0xf7faff,
                color.night * (1. - b / 508.) * (0.36 + rng.unit() * 0.64),
            );
            cr.arc(a, b, radius, 0., TAU);
            cr.fill()?;
        }
    }
    let disc = sample(0xbdeeff, 0xffdb82, 0xffb044, 0xfff4cc);
    glow(cr, x, y, 486., disc, 0.39)?;
    cr.save()?;
    cr.translate(x, y);
    cr.scale(aspect, 1.);
    let radius = 54. - color.noon * 18.;
    glow(cr, 0., 0., radius * 3.8, disc, 0.52)?;
    gradient(
        cr,
        -radius,
        radius,
        &[(0., 0xfffef9), (1., mix(disc, 0xffffff, 0.42))],
    )?;
    cr.arc(0., 0., radius, 0., TAU);
    cr.fill()?;
    cr.restore()?;
    // A few lit banks of high, wind-sheared clouds.
    let mut rng = Seed(64578);
    let bright = sample(0x669fc6, 0xffebd1, 0xffd395, 0xf1fffd);
    let shadow = sample(0x123357, 0xb778a3, 0x8e4676, 0x97ceed);
    let heavy = matches!(color.weather, Weather::Rain | Weather::Snow);
    for i in 0..if heavy { 14 } else { 7 } {
        let (a, b) = (
            (f64::from(i % 7) + rng.unit()) * 254. - 115.,
            if i >= 7 {
                48. + rng.unit() * 110.
            } else {
                112. + rng.unit() * 292.
            },
        );
        let width = 136. + rng.unit() * 208.;
        let height = if heavy { 57. } else { 30. };
        let mut crest = Vec::new();
        for j in 0..=32 {
            let t = f64::from(j) / 32.;
            let px = a + width * (t - 0.5);
            let py =
                b - (PI * t).sin() * height * (1. + (17. * t).cos() * 0.24 + rng.unit() * 0.27);
            crest.push((px, py));
        }
        poly(cr, bright, 0.48, &crest)?;
        let tail = [
            (a + width * 0.49, b - 2.),
            (a + width * 0.12, b + 4.),
            (a + width * 0.23, b + 7.),
            (a - width * 0.51, b),
        ];
        let mut cloud = crest
            .iter()
            .map(|(x, y)| (*x - 4., *y + 4.))
            .collect::<Vec<_>>();
        cloud.extend(tail);
        poly(cr, shadow, if heavy { 0.86 } else { 0.42 }, &cloud)?;
        for _ in 0..7 {
            let u = a + (rng.unit() - 0.5) * width * 1.23;
            let v = b + rng.unit() * 14.;
            let w = width * (0.09 + rng.unit() * 0.41);
            poly(
                cr,
                bright,
                0.22,
                &[
                    (u - w * 0.5, v + 1.),
                    (u + w * 0.5, v - 2.),
                    (u + 14., v + 2.),
                ],
            )?;
        }
    }
    Ok(())
}

fn water(cr: &Context, color: &Color, x: f64) -> Painted {
    let sample = |a, b, c, d| color.sample(a, b, c, d);
    let glint = sample(0xc2f3f8, 0xfff0c5, 0xffdfa0, 0xffffff);
    let deep = sample(0x061b34, 0x243967, 0x312853, 0x064063);
    cr.save()?;
    cr.rectangle(0., HORIZON, 1600., 941. - HORIZON);
    cr.clip();
    gradient(
        cr,
        HORIZON,
        940.,
        &[
            (0., sample(0x5083a1, 0xffcdb1, 0xffab71, 0x83d3d4)),
            (0.16, sample(0x2d6186, 0xad95c2, 0xbf7295, 0x40b7ca)),
            (0.55, sample(0x134567, 0x5375a9, 0x824986, 0x077b9c)),
            (1., deep),
        ],
    )?;
    cr.paint()?;
    glow(cr, x, HORIZON, 260., glint, 0.44)?;
    let mut rng = Seed(12136);
    for _ in 0..1560 {
        let p = rng.unit().powi(2);
        let a = rng.unit() * 1600.;
        let b = HORIZON + p * 385.;
        let w = (0.4 + p) * (4. + rng.unit() * 89.);
        let h = (0.25 + p) * (0.6 + rng.unit() * 2.);
        let bright = (a - x).abs() < rng.unit() * (66. + p * 124.);
        ink(
            cr,
            if bright { glint } else { deep },
            if bright { 0.56 } else { 0.09 },
        );
        cr.rectangle(a - w * 0.5, b, w, h);
        cr.fill()?;
    }
    cr.restore()
}

fn lake(cr: &Context, color: &Color, x: f64, aspect: f64) -> Painted {
    let sample = |a, b, c, d| color.sample(a, b, c, d);
    let snow = sample(0x85bade, 0xffdedb, 0xffc9ac, 0xe7f8ff);
    let mut rng = Seed(7321);
    let peaks = [
        (0., 338.),
        (80., 365.),
        (166., 311.),
        (234., 350.),
        (358., 245.),
        (478., 393.),
        (556., 353.),
        (671., 456.),
        (738., 421.),
        (858., 473.),
        (935., 423.),
        (1062., 357.),
        (1110., 376.),
        (1231., 263.),
        (1288., 310.),
        (1323., 278.),
        (1481., 393.),
        (1600., 293.),
    ];
    ridge(
        cr,
        &mut rng,
        &peaks,
        sample(0x214d7f, 0x806d9d, 0x684477, 0x579cc1),
        sample(0x67a0b6, 0xffceac, 0xf79d85, 0xd3e6e7),
        HORIZON + 1.,
    )?;
    for &(x, y, span) in &[
        (358., 245., 124.),
        (1231., 263., 88.),
        (1323., 278., 67.),
        (166., 311., 50.),
    ] {
        let scale = if color.weather == Weather::Snow {
            1.14
        } else {
            0.8
        };
        let width = span * scale;
        let sign = if x > 800. { -1. } else { 1. };
        cr.save()?;
        cr.translate(x, y + 4.);
        cr.scale(width * sign, width);
        poly(
            cr,
            snow,
            0.88,
            &[
                (-0.79, 0.78),
                (-0.18, 0.19),
                (0., 0.),
                (0.44, 0.52),
                (0.22, 0.4),
                (0.14, 0.44),
                (0.03, 0.27),
                (-0.18, 0.52),
                (-0.19, 0.4),
                (-0.44, 0.68),
                (-0.38, 0.53),
            ],
        )?;
        poly(
            cr,
            0x202f5d,
            0.17,
            &[
                (0., 0.04),
                (0.58, 0.71),
                (0.21, 0.53),
                (-0.06, 0.81),
                (0.12, 0.27),
            ],
        )?;
        cr.restore()?;
    }
    ridge(
        cr,
        &mut rng,
        &[
            (0., 274.),
            (126., 330.),
            (166., 326.),
            (264., 417.),
            (375., 394.),
            (600., 510.),
            (730., 494.),
            (790., 535.),
            (940., 509.),
            (1040., 427.),
            (1108., 435.),
            (1170., 383.),
            (1388., 444.),
            (1504., 352.),
            (1600., 347.),
        ],
        sample(0x102c55, 0x594f86, 0x4d375f, 0x2d6991),
        sample(0x336387, 0xc392ac, 0xcf7785, 0x8cc2ca),
        HORIZON + 1.,
    )?;
    ridge(
        cr,
        &mut rng,
        &[
            (0., 395.),
            (234., 477.),
            (282., 461.),
            (484., 528.),
            (765., 554.),
            (880., 535.),
            (1047., 520.),
            (1221., 439.),
            (1283., 456.),
            (1448., 389.),
            (1600., 338.),
        ],
        sample(0x0e2446, 0x454379, 0x462f61, 0x1c5077),
        sample(0x275076, 0x8079a0, 0x754779, 0x5397a7),
        HORIZON + 1.,
    )?;
    water(cr, color, x)?;
    // Forested banks and the small warm refuge on the left spit.
    let trees = sample(0x0e2341, 0x323463, 0x312853, 0x123f55);
    for (a, b, height, n) in [(0., 606., 73., 101), (1084., 585., 57., 95)] {
        let direction = if a == 0. { -1. } else { 1. };
        let bank = |f: f64| {
            b - 20. - (f - 0.5) * direction * 42. + (f * 17.).sin() * 4. - (f * 31.).cos() * 2.
        };
        let mut shore = Vec::new();
        let mut grove = Vec::new();
        for i in 0..=n {
            let f = f64::from(i) / f64::from(n);
            let x = a + f * 516.;
            let y = bank(f);
            shore.push((x, y));
            let h = height * rng.unit() * (1. + (f - 0.5) * direction * 1.83);
            grove.push((x, y, h));
        }
        shore.extend([(a + 556., b + 6.), (a, b + 8.)]);
        poly(cr, trees, 1., &shore)?;
        ink(cr, trees, 1.);
        for (x, y, h) in grove {
            pine(cr, x, y + 1., h, &mut rng);
        }
        cr.fill()?;
        // A broken reflection, with a little breathing room at the jetty.
        for _ in 0..186 {
            let f = rng.unit();
            let py = b + 8. + rng.unit().powi(2) * 53. * (1. + (f - 0.5) * direction);
            ink(cr, trees, 0.065 + (1. - (py - b) / 87.) * 0.19);
            cr.rectangle(a + f * 509., py, 1. + rng.unit() * 15., rng.unit() * 2.);
            cr.fill()?;
        }
    }
    // A short jetty joins the cabin to the shore.
    ink(cr, trees, 1.);
    cr.rectangle(371., 601., 158., 6.);
    for a in [376., 399., 465., 491., 523.] {
        cr.rectangle(a, 598., 2.6, 17.);
    }
    cr.fill()?;
    ink(cr, mix(snow, trees, 0.60), 0.72);
    cr.rectangle(373., 600., 158., 1.5);
    cr.fill()?;
    cr.save()?;
    cr.translate(436., 604.);
    cr.scale(aspect, 1.);
    poly(
        cr,
        0x1d2846,
        1.,
        &[
            (-45., 0.),
            (-45., -34.),
            (-11., -58.),
            (45., -34.),
            (45., 0.),
        ],
    )?;
    poly(
        cr,
        0x473451,
        1.,
        &[(-48., 0.), (-48., -31.), (-22., -55.), (5., -30.), (5., 0.)],
    )?;
    poly(
        cr,
        trees,
        1.,
        &[(-22., -61.), (26., -61.), (55., -28.), (3., -28.)],
    )?;
    poly(
        cr,
        mix(snow, 0x4d426b, 0.5),
        1.,
        &[
            (-56., -29.),
            (-22., -64.),
            (28., -64.),
            (34., -58.),
            (-22., -58.),
            (-48., -29.),
        ],
    )?;
    poly(
        cr,
        trees,
        1.,
        &[(15., -58.), (15., -74.), (24., -74.), (24., -58.)],
    )?;
    poly(
        cr,
        trees,
        1.,
        &[(-29., -1.), (-29., -21.), (-19., -21.), (-19., -1.)],
    )?;
    for a in [-41., -15., 12., 30.] {
        ink(cr, mix(0x7bb4cc, 0xffc663, 1. - color.noon), 1.);
        cr.rectangle(a, -24., 9., 14.);
        cr.fill()?;
        if color.noon < 0.98 {
            glow(cr, a + 4., -17., 25., 0xff8a37, (1. - color.noon) * 0.54)?;
        }
    }
    cr.restore()?;
    for i in 0..62 {
        let d = rng.unit();
        ink(cr, 0xffbd73, (1. - color.noon) * 0.37 * (1. - d));
        cr.rectangle(
            395. + rng.unit() * 75.,
            613. + d * 88.,
            (1. + f64::from(i % 10)) * aspect,
            0.8 + d,
        );
        cr.fill()?;
    }
    let foreground = sample(0x06122a, 0x111a3c, 0x170e2c, 0x092536);
    for (x, w, h, phase) in [(0., 914., 213., 2.), (1600., -750., 224., -0.4)] {
        let mut rim = Vec::new();
        for i in 0..=165 {
            let t = f64::from(i) / 165.;
            let py = 744.
                + t * h
                + (t * 12. + phase).sin() * 20.
                + (t * 37.).cos() * 6.
                + rng.unit() * 4.;
            rim.push((x + w * t, py));
        }
        let mut edge = rim.clone();
        edge.extend([(x + w, 984.), (x, 984.)]);
        poly(cr, foreground, 1., &edge)?;
        ink(cr, foreground, 1.);
        for (px, py) in rim {
            let scale = ((px - x) / w).sqrt();
            let size = (1. - scale) * (18. + rng.unit().powi(3) * 224.);
            pine(cr, px, py + 1., size, &mut rng);
        }
        cr.fill()?;
    }
    Ok(())
}

fn ocean(cr: &Context, color: &Color, x: f64, aspect: f64) -> Painted {
    let sample = |a, b, c, d| color.sample(a, b, c, d);
    let mut rng = Seed(6151);
    let rock = sample(0x092540, 0x584067, 0x5b3056, 0x285877);
    let edge = sample(0x0c1e3e, 0x253158, 0x312045, 0x103954);
    for points in [
        &[
            (0., 442.),
            (112., 469.),
            (274., 515.),
            (327., 501.),
            (482., 545.),
            (680., 558.),
        ][..],
        &[
            (978., 557.),
            (1128., 518.),
            (1215., 516.),
            (1340., 444.),
            (1423., 471.),
            (1600., 391.),
        ][..],
    ] {
        ridge(
            cr,
            &mut rng,
            points,
            rock,
            sample(0x407592, 0xeeadba, 0xd37481, 0x86bfcf),
            HORIZON + 2.,
        )?;
    }
    water(cr, color, x)?;
    // Three eroded stacks. Their faces have different angles and
    // waterlines to break up the rhythm of the distant shore.
    let stacks: &[&[(f64, f64)]] = &[
        &[
            (0., 650.),
            (0., 563.),
            (34., 548.),
            (56., 565.),
            (89., 518.),
            (130., 503.),
            (152., 532.),
            (191., 615.),
            (238., 650.),
        ],
        &[
            (337., 610.),
            (360., 596.),
            (375., 565.),
            (398., 554.),
            (425., 571.),
            (440., 588.),
            (466., 594.),
            (481., 610.),
        ],
        &[
            (1342., 634.),
            (1357., 616.),
            (1361., 587.),
            (1398., 527.),
            (1425., 526.),
            (1462., 616.),
            (1486., 634.),
        ],
    ];
    for points in stacks {
        let (left, v) = points[0];
        let width = points.last().unwrap().0 - left;
        ridge(cr, &mut rng, points, rock, mix(edge, rock, 0.56), v)?;
        let (top, peak) = points
            .iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .copied()
            .unwrap();
        poly(
            cr,
            edge,
            1.,
            &[
                (left, v),
                (left + width * 0.27, v - 8.),
                (top - 34., peak + (v - peak) * 0.42),
                (top, peak),
                (top - 8., v - (v - peak) * 0.59),
                (top + width * 0.09, v - 13.),
                (top + width * 0.19, v),
            ],
        )?;
        for _ in 0..69 {
            let y = v + rng.unit().powi(2) * 34.;
            let a = left - 8. + rng.unit() * width;
            ink(cr, edge, 0.17 * (1. - (y - v) / 38.));
            cr.rectangle(a, y, 1. + rng.unit() * 18., 1. + rng.unit() * 4.);
            cr.fill()?;
            poly(
                cr,
                0xf7f9f2,
                0.36,
                &[(a, y), (a + 14., y + 0.3), (a + 4., y + 1.8)],
            )?;
        }
    }
    if color.night < 0.7 && color.weather == Weather::Clear {
        for (x, y, r) in [
            (503., 370., 0.8),
            (537., 354., 1.1),
            (564., 376., 0.6),
            (596., 357., 0.75),
            (622., 372., 0.42),
        ] {
            cr.save()?;
            cr.translate(x, y);
            cr.scale(aspect * r, r);
            ink(cr, edge, 0.84);
            cr.move_to(-18., -5.);
            cr.curve_to(-12., -8., -6., -6., 0., 0.);
            cr.curve_to(6., -9., 12., -9., 19., -8.);
            cr.curve_to(12., -8., 6., -6., 1., 4.);
            cr.curve_to(-6., -4., -11., -6., -18., -5.);
            cr.fill()?;
            cr.restore()?;
        }
    }
    // A sail appears when the sun is up and the water is calm.
    if color.night < 0.2 && color.weather == Weather::Clear {
        cr.save()?;
        cr.translate(656. + color.noon * 130., 609.);
        cr.scale(aspect, 1.);
        poly(cr, 0xfff3dd, 0.94, &[(-19., -6.), (0., -41.), (0., -7.)])?;
        poly(cr, 0xffd69d, 0.94, &[(2., -5.), (2., -34.), (22., -6.)])?;
        poly(
            cr,
            edge,
            1.,
            &[(-26., -4.), (25., -4.), (21., 1.), (-17., 1.)],
        )?;
        cr.restore()?;
    }
    // Breakwater with a beacon and light beam at dusk.
    let light = sample(0x8baaca, 0xffd7c2, 0xffcca6, 0xfff5e2);
    let stripe = sample(0x802e55, 0xb53c51, 0xbb3654, 0xda4246);
    let glow_strength = (1. - color.noon) + 0.34 * f64::from(color.weather == Weather::Fog);
    cr.save()?;
    cr.translate(1138., 520.);
    cr.scale(aspect, 1.);
    if glow_strength > 0. {
        let beam = LinearGradient::new(0., -175., -650., -160.);
        beam.add_color_stop_rgba(0., 1., 0.93, 0.63, 0.56 * glow_strength);
        beam.add_color_stop_rgba(1., 1., 0.93, 0.78, 0.);
        cr.set_source(&beam)?;
        cr.move_to(-12., -166.);
        cr.line_to(-673., -185.);
        cr.line_to(-658., -58.);
        cr.line_to(-12., -152.);
        cr.fill()?;
    }
    poly(
        cr,
        light,
        1.,
        &[(-34., 12.), (-18., -142.), (18., -142.), (34., 12.)],
    )?;
    for y in [-124., -62.] {
        let w = 32. + y * 0.10;
        poly(
            cr,
            stripe,
            1.,
            &[(-w, y), (w, y), (w + 3., y + 28.), (-w - 3., y + 28.)],
        )?;
    }
    poly(
        cr,
        edge,
        0.38,
        &[(5., -142.), (19., -142.), (34., 12.), (9., 12.)],
    )?;
    for b in [-114., -81., -48., -11.] {
        ink(cr, edge, 1.);
        cr.rectangle(-6., b, 7., 13.);
        cr.fill()?;
    }
    ink(cr, edge, 1.);
    cr.rectangle(-17., -175., 34., 32.);
    cr.rectangle(-27., -146., 54., 9.);
    cr.fill()?;
    cr.set_line_width(2.);
    for a in [-26., -19., 19., 26.] {
        cr.move_to(a, -146.);
        cr.line_to(a, -158.);
    }
    cr.move_to(-27., -158.);
    cr.line_to(27., -158.);
    cr.move_to(0., -194.);
    cr.line_to(0., -207.);
    cr.stroke()?;
    poly(cr, stripe, 1., &[(-24., -174.), (0., -196.), (24., -174.)])?;
    for u in [-12., -3., 6.] {
        ink(cr, mix(0xbad6ef, 0xffef93, glow_strength), 1.);
        cr.rectangle(u, -171., 6., 21.);
        cr.fill()?;
    }
    if glow_strength > 0. {
        glow(cr, -4., -160., 87., 0xffb831, glow_strength * 0.59)?;
        glow(cr, -4., -160., 29., 0xffffc1, glow_strength)?;
    }
    cr.restore()?;
    poly(
        cr,
        edge,
        1.,
        &[
            (733., 802.),
            (879., 749.),
            (963., 655.),
            (1009., 639.),
            (1053., 534.),
            (1136., 509.),
            (1223., 546.),
            (1326., 689.),
            (1442., 680.),
            (1600., 568.),
            (1600., 941.),
            (0., 941.),
            (0., 813.),
            (271., 751.),
            (464., 826.),
            (619., 823.),
        ],
    )?;
    poly(
        cr,
        rock,
        0.86,
        &[
            (848., 777.),
            (958., 652.),
            (1009., 637.),
            (1053., 534.),
            (1136., 509.),
            (1087., 555.),
            (1077., 625.),
            (1031., 697.),
            (973., 703.),
        ],
    )?;
    let grass = sample(0x174859, 0x714d77, 0x993d5e, 0x207675);
    poly(
        cr,
        grass,
        1.,
        &[
            (1032., 560.),
            (1053., 531.),
            (1139., 509.),
            (1234., 539.),
            (1283., 616.),
            (1207., 576.),
            (1112., 547.),
        ],
    )?;
    for _ in 0..209 {
        let t = rng.unit();
        let w = 2. + rng.unit() * 5.;
        let a = 1048. + t * 195.;
        let y = 514. + (t - 0.46).abs() * 58.;
        poly(
            cr,
            grass,
            1.,
            &[
                (a - w, y + 2.),
                (a + w, y - 4. - rng.unit() * 8.),
                (a + 2., y + 7.),
            ],
        )?;
    }
    let front = sample(0x050e20, 0x192441, 0x1a1435, 0x072e3f);
    ridge(
        cr,
        &mut rng,
        &[
            (0., 697.),
            (156., 778.),
            (367., 827.),
            (593., 915.),
            (852., 948.),
            (1023., 862.),
            (1157., 791.),
            (1351., 723.),
            (1600., 693.),
        ],
        front,
        front,
        954.,
    )?;
    Ok(())
}

fn weather(cr: &Context, color: &Color) -> Painted {
    if color.weather == Weather::Clear {
        return Ok(());
    }
    let fog = LinearGradient::new(0., 0., 0., 940.);
    let (r, g, b) = rgb(mix(0xd6effa, 0x50829a, color.night));
    let strength = match color.weather {
        Weather::Fog => 0.83,
        Weather::Snow => 0.42,
        _ => 0.26,
    };
    for (a, p) in [(0., 0.23), (0.41, 0.56), (0.58, 1.), (0.74, 0.38), (1., 0.)] {
        fog.add_color_stop_rgba(a, r, g, b, p * strength);
    }
    cr.set_source(&fog)?;
    cr.paint()?;
    let mut rng = Seed(18378);
    match color.weather {
        Weather::Snow => {
            for _ in 0..1040 {
                let d = rng.unit().powi(3);
                cr.arc(
                    rng.unit() * 1600.,
                    rng.unit() * 940.,
                    0.6 + d * 2.6,
                    0.,
                    TAU,
                );
                ink(cr, 0xffffff, 0.44 + d * 0.5);
                cr.fill()?;
            }
        }
        Weather::Rain => {
            cr.set_line_width(0.7);
            ink(cr, 0xbde6ff, 0.35);
            for _ in 0..1300 {
                let d = 7. + rng.unit() * 22.;
                cr.move_to(rng.unit() * (1600. + d), rng.unit() * (940. + d) - d);
                cr.rel_line_to(-d * 0.4, d);
            }
            cr.stroke()?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn render(w: i32, h: i32, frame: Frame) -> Result<ImageSurface, cairo::Error> {
    let image = ImageSurface::create(Format::Rgb24, w, h)?;
    let cr = Context::new(&image)?;
    cr.scale(f64::from(w) / 1600., f64::from(h) / 940.);
    let aspect = (f64::from(h) * 1600. / (f64::from(w) * 940.)).clamp(0.5, 2.);
    let hour = f64::from(frame.minute) / 60.;
    let elevation = ((hour - 6.) * PI / 12.).sin();
    let color = Color {
        night: (-elevation * 2.6).clamp(0., 1.),
        noon: ((elevation - 0.15) * 1.55).clamp(0., 1.),
        evening: hour >= 12.,
        weather: frame.weather,
    };
    let phase = (hour - 6.) * PI / 12.;
    // Let the sun and moon trade places below the horizon. A shared
    // reflection passes smoothly through twilight at 06:00 and 18:00.
    let arc = if frame.scene == Scene::Daybreak {
        67.
    } else {
        230.
    };
    let x = 800. - phase.cos() * arc * (elevation * 10.).clamp(-1., 1.);
    let y = 622. - elevation.abs().sqrt() * 439.;
    sky(&cr, &color, x, y, aspect)?;
    match frame.scene {
        Scene::Daybreak => lake(&cr, &color, x, aspect)?,
        Scene::Breakwater => ocean(&cr, &color, x, aspect)?,
    }
    weather(&cr, &color)?;
    Ok(image)
}
