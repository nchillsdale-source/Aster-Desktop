//! Draw Aster's built-in backgrounds in a 1600 × 940 design space. Scaling
//! each axis to the drawing area keeps the sun between the default cards.
//!
//! Keep landscape generation off GTK's drawing path. Each area owns an
//! opaque image in physical pixels and at most one pending render. Resizing
//! scales the last image until the new allocation settles.

pub(crate) mod daylight;
pub(crate) mod workers;

use cairo::{Context, Format, ImageSurface, LinearGradient, RadialGradient};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    f64::consts::TAU,
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wallpaper {
    #[default]
    Dusk,
    Night,
    Plain,
}

/// A still or an inherited SVG snapshot. The workspace transition can
/// wait for the first raster without a readback from the display server.
pub(crate) struct Backdrop {
    pub(crate) view: gtk::DrawingArea,
    cache: Option<Rc<Landscape>>,
}

impl Backdrop {
    pub(crate) fn pending(&self) -> bool {
        self.cache
            .as_ref()
            .is_some_and(|cache| cache.image.borrow().is_none())
    }
}

pub(crate) fn wallpaper(style: Wallpaper) -> Backdrop {
    let view = gtk::DrawingArea::new();
    view.set_hexpand(true);
    view.set_vexpand(true);
    // Plain is just one gradient. It doubles as the short-lived backdrop
    // while an existing SVG is prepared, so it needs no full-size bitmap.
    if style == Wallpaper::Plain {
        view.connect_draw(|area, cr| {
            let _ = plain(cr, area.allocated_height().into());
            glib::Propagation::Stop
        });
        return Backdrop { view, cache: None };
    }
    let cache = Landscape::new(style);
    cache.clone().bind(&view);
    Backdrop {
        view,
        cache: Some(cache),
    }
}

/// Other displays share the parsed SVG scene but do not need another
/// animation clock or GL texture set. Render just one frame per resolution,
/// using the same device-pixel limit and resize debounce as a built-in still.
type Renderer =
    std::sync::Arc<dyn Fn((i32, i32)) -> Option<cairo::ImageSurfaceDataOwned> + Send + Sync>;

pub(crate) fn snapshot(
    render: impl Fn((i32, i32)) -> Option<cairo::ImageSurfaceDataOwned> + Send + Sync + 'static,
) -> Backdrop {
    let view = gtk::DrawingArea::new();
    view.set_hexpand(true);
    view.set_vexpand(true);
    let cache = Landscape::with_renderer(std::sync::Arc::new(render));
    cache.clone().bind(&view);
    Backdrop {
        view,
        cache: Some(cache),
    }
}

struct Landscape {
    renderer: RefCell<Renderer>,
    revision: Cell<u64>,
    displayed: Cell<u64>,
    image: RefCell<Option<ImageSurface>>,
    target: Cell<Option<(i32, i32)>>,
    delay: RefCell<Option<glib::SourceId>>,
    busy: Cell<bool>,
}

impl Landscape {
    fn new(style: Wallpaper) -> Rc<Self> {
        Self::with_renderer(std::sync::Arc::new(move |(w, h)| {
            render(w, h, style).ok()?.take_data().ok()
        }))
    }

    fn with_renderer(renderer: Renderer) -> Rc<Self> {
        Rc::new(Self {
            renderer: RefCell::new(renderer),
            revision: Cell::default(),
            displayed: Cell::default(),
            image: RefCell::default(),
            target: Cell::default(),
            delay: RefCell::default(),
            busy: Cell::new(false),
        })
    }

    fn bind(self: Rc<Self>, view: &gtk::DrawingArea) {
        self.attach(view, false);
    }

    fn attach(self: Rc<Self>, view: &gtk::DrawingArea, preview: bool) {
        view.connect_unmap(glib::clone!(@weak self as cache => move |_| cache.cancel()));
        view.connect_draw(move |area, cr| {
            if area.is_mapped() {
                let (w, h) = crate::svg::canvas_size(area);
                // The gallery finalizes row height after measuring each
                // column. Avoid rasterizing a short first allocation.
                let height = if preview {
                    (f64::from(w) * daylight::PREVIEW_ASPECT).round().max(1.) as i32
                } else {
                    h
                };
                self.request(area, (w, height));
            }
            if preview {
                crate::ui::preferences::rounded(
                    cr,
                    0.,
                    0.,
                    f64::from(area.allocated_width()),
                    f64::from(area.allocated_height()),
                    5.,
                );
                cr.clip();
            }
            let _ = self.paint(cr, area.allocated_width(), area.allocated_height());
            glib::Propagation::Stop
        });
    }

    /// A time-of-day change invalidates the image at the same dimensions.
    /// Keep painting the last completed picture during the background render.
    fn update(&self, view: &gtk::DrawingArea, renderer: Renderer) {
        self.cancel();
        self.renderer.replace(renderer);
        self.revision.set(self.revision.get().wrapping_add(1));
        view.queue_draw();
    }

    fn size(&self) -> Option<(i32, i32)> {
        if self.revision.get() != self.displayed.get() {
            return None;
        }
        self.image
            .borrow()
            .as_ref()
            .map(|s| (s.width(), s.height()))
    }

    fn cancel(&self) {
        self.target.set(None);
        if let Some(source) = self.delay.take() {
            source.remove();
        }
    }

    /// GTK can redraw unrelated widgets over the wallpaper on every frame.
    /// Only a distinct physical size resets the timer. Returning to the
    /// current bitmap size during a drag requires no new work at all.
    fn request(self: &Rc<Self>, area: &gtk::DrawingArea, size: (i32, i32)) {
        if self.target.get() == Some(size) {
            return;
        }
        self.cancel();
        self.target.set(Some(size));
        let current = self.size();
        if current == Some(size) {
            return;
        }
        if current.is_none() && !self.busy.get() {
            self.start(area);
            return;
        }
        let delay = glib::timeout_add_local_once(
            Duration::from_millis(120),
            glib::clone!(@weak self as cache, @weak area => move || {
                cache.delay.take();
                cache.start(&area);
            }),
        );
        self.delay.replace(Some(delay));
    }

    /// Only owned Cairo pixels cross the worker boundary. A different
    /// wallpaper has its own view and cache. Closing this one immediately
    /// releases the displayed image, even if a worker is finishing a render.
    fn start(self: &Rc<Self>, area: &gtk::DrawingArea) {
        if self.busy.replace(true) {
            return;
        }
        let owner = Rc::downgrade(self);
        let area = area.downgrade();
        glib::spawn_future_local(async move {
            let (size, renderer, revision) = {
                let Some(cache) = owner.upgrade() else { return };
                let Some(size) = cache.target.get().filter(|target| {
                    cache.delay.borrow().is_none() && cache.size() != Some(*target)
                }) else {
                    cache.busy.set(false);
                    return;
                };
                let renderer = cache.renderer.borrow().clone();
                (size, renderer, cache.revision.get())
            };
            let jobs = workers::current();
            let result = gio::spawn_blocking(move || {
                let _drawing = jobs.begin()?;
                renderer(size)
            })
            .await;
            let (Some(cache), Some(area)) = (owner.upgrade(), area.upgrade()) else {
                return;
            };
            cache.busy.set(false);
            let Some(target) = cache.target.get() else {
                return;
            };
            if revision != cache.revision.get() {
                if cache.delay.borrow().is_none() {
                    cache.start(&area);
                }
                return;
            }
            if let Ok(Some(pixels)) = result {
                if size == target || cache.image.borrow().is_none() {
                    cache.displayed.set(revision);
                    cache.image.replace(Some(pixels.into_inner()));
                    area.queue_draw();
                }
            }
            // A long render can outlast the debounce timer. Start exactly
            // the last requested size if that timer has already fired.
            if target != size && cache.delay.borrow().is_none() && cache.size() != Some(target) {
                cache.start(&area);
            }
        });
    }

    fn paint(&self, cr: &Context, width: i32, height: i32) -> Result<(), cairo::Error> {
        let current = self.image.borrow();
        let Some(image) = current.as_ref() else {
            return plain(cr, height.into());
        };
        cr.save()?;
        cr.scale(
            f64::from(width) / f64::from(image.width()),
            f64::from(height) / f64::from(image.height()),
        );
        cr.set_source_surface(image, 0., 0.)?;
        cr.source().set_extend(cairo::Extend::Pad);
        cr.source().set_filter(cairo::Filter::Bilinear);
        cr.paint()?;
        cr.restore()
    }
}

fn plain(cr: &Context, height: f64) -> Result<(), cairo::Error> {
    gradient(cr, 0., height, &[(0., 0x252b3d), (1., 0x151822)])?;
    cr.paint()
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
        plain(&cr, 940.)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_still_preserves_hidpi_pixels_and_opaque_scaled_edges() {
        let cache = Landscape::new(Wallpaper::Dusk);
        cache
            .image
            .replace(Some(render(320, 188, Wallpaper::Dusk).unwrap()));
        let paint = |width, height| {
            let target = ImageSurface::create(Format::ARgb32, width, height).unwrap();
            target.set_device_scale(2., 2.);
            let cr = Context::new(&target).unwrap();
            cache.paint(&cr, width / 2, height / 2).unwrap();
            drop(cr);
            target.take_data().unwrap()
        };
        let native = paint(320, 188);
        let scaled = paint(486, 310);
        let color = |pixel: &[u8; 4]| u32::from_ne_bytes(*pixel);
        cache
            .image
            .borrow()
            .as_ref()
            .unwrap()
            .with_data(|bytes| {
                assert!(bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(native.as_chunks::<4>().0)
                    .all(|(a, b)| color(a) | 0xff000000 == color(b)));
            })
            .unwrap();
        assert!(scaled
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| color(p) >> 24 == 255));
    }

    #[test]
    #[ignore = "run scripts/test-wayland still_resize in a private Wayland session"]
    fn still_resize_reuses_pixels_and_cancels_when_hidden() {
        assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        gtk::init().unwrap();
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_default_size(600, 420);
        let canvas = gtk::Fixed::new();
        window.add(&canvas);
        let area = gtk::DrawingArea::new();
        area.set_size_request(240, 160);
        let cache = Landscape::new(Wallpaper::Night);
        cache.clone().bind(&area);
        canvas.put(&area, 0, 0);
        window.show_all();
        let wait = |ready: &dyn Fn() -> bool| {
            let start = std::time::Instant::now();
            while !ready() {
                assert!(start.elapsed() < Duration::from_secs(5));
                glib::MainContext::default().iteration(false);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        wait(&|| cache.size() == Some(crate::svg::canvas_size(&area)));
        let size = cache.size().unwrap();
        // Simulate a rapid drag without depending on the outer compositor's
        // resize policy or the precise frame cadence of the test machine.
        for delta in 1..80 {
            cache.request(&area, (size.0 + delta, size.1));
            assert!(cache.delay.borrow().is_some());
            assert!(!cache.busy.get());
            assert_eq!(cache.size(), Some(size));
        }
        cache.request(&area, size);
        assert!(cache.delay.borrow().is_none());
        assert!(!cache.busy.get());

        // A settled allocation eventually gets its own sharp bitmap.
        area.set_size_request(420, 280);
        wait(&|| {
            cache.size() != Some(size) && cache.size() == Some(crate::svg::canvas_size(&area))
        });
        let settled = cache.size();
        cache.request(&area, size);
        assert!(cache.delay.borrow().is_some());
        canvas.remove(&area);
        assert!(cache.delay.borrow().is_none());
        assert!(cache.target.get().is_none());
        assert_eq!(cache.size(), settled);

        // A workspace change can also occur between requesting the first
        // frame and GTK dispatching the worker. Never revive a retired area.
        cache.image.take();
        canvas.put(&area, 0, 0);
        area.show();
        cache.request(&area, size);
        assert!(cache.busy.get());
        canvas.remove(&area);
        wait(&|| !cache.busy.get());
        assert!(cache.size().is_none());
        assert!(cache.target.get().is_none());
        window.close();
    }
}
