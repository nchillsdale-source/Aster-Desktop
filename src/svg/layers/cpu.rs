//! Composite cached SVG layers with Cairo when hardware GL is unavailable.
//! Draw directly for near-native sizes and downsampling. On large displays,
//! blend at the textures' native density and scale one opaque image when
//! that saves work. Both paths consume the same layer poses as OpenGL.

use super::{Cache, Fit};
use cairo::{Context, Error, Extend, Filter, Format, ImageSurface, Matrix, Operator};

// A larger destination may need multiple redraws at the same animation
// timestamp. Keep the sample with the existing bitmap, never a second frame.
pub(super) struct Scratch {
    image: ImageSurface,
    time: f64,
    fit: Fit,
}

fn clear(cr: &Context) -> Result<(), Error> {
    cr.set_source_rgb(12. / 255., 20. / 255., 37. / 255.);
    cr.paint()
}

// A native-size layer can differ by half a pixel because image dimensions
// are integral. Include the rounding introduced by the shared f32 pose.
fn one_to_one(scale: f64, pixels: i32) -> bool {
    (scale - 1.).abs() <= 0.5 / f64::from(pixels) + f64::from(f32::EPSILON)
}

impl Cache {
    /// Hardware playback still needs the source images for a possible
    /// context loss. The scaled Cairo scratch bitmap is independent and
    /// can be rebuilt lazily if a later draw falls back to software.
    pub(crate) fn release_cpu_scratch(&self) {
        self.buffer.take();
    }

    /// Return the intermediate bitmap dimensions and destination rectangle.
    /// Crop Cover's hidden margins and exclude Contain's letterbox bars.
    /// Only allocate a scratch image if the original is smaller than the
    /// target and uses at most the storage of one 4K image.
    fn intermediate(
        &self,
        width: i32,
        height: i32,
        fit: Fit,
        device: (f64, f64),
    ) -> Option<((i32, i32), [f64; 4])> {
        let (w, h) = (f64::from(width), f64::from(height));
        let (nw, nh) = (f64::from(self.native.0), f64::from(self.native.1));
        let (mut dw, mut dh) = (w, h);
        let (sw, sh) = match fit {
            Fit::Cover => {
                let ratio = (nw / w).min(nh / h);
                ((w * ratio).round().max(1.), (h * ratio).round().max(1.))
            }
            Fit::Contain => {
                let [_, _, vw, vh] = self.view;
                let ratio = (w / vw).min(h / vh);
                (dw, dh) = (vw * ratio, vh * ratio);
                (nw, nh)
            }
            Fit::Stretch => (nw, nh),
        };
        // A second pass barely saves work for near-native sizes. Keep
        // downsampling and almost 1:1 copies on the direct path too.
        if sw * sh > 3840. * 2160. || sw * sh >= 0.9 * dw * dh * device.0 * device.1 {
            return None;
        }
        Some((
            (sw as i32, sh as i32),
            [(w - dw) / 2., (h - dh) / 2., dw, dh],
        ))
    }

    /// Paint at display time using the GPU's timeline, keeping one reusable
    /// bitmap only when it reduces the amount of software compositing.
    pub fn paint(
        &self,
        cr: &Context,
        time: f64,
        width: i32,
        height: i32,
        fit: Fit,
    ) -> Result<(), Error> {
        if width <= 0 || height <= 0 {
            return Ok(());
        }
        cr.save()?;
        cr.rectangle(0., 0., width.into(), height.into());
        cr.clip();
        cr.set_operator(Operator::Over);
        let result = self.draw(cr, time, width, height, fit);
        result.and(cr.restore())
    }

    fn draw(
        &self,
        cr: &Context,
        time: f64,
        width: i32,
        height: i32,
        fit: Fit,
    ) -> Result<(), Error> {
        let plan = self.intermediate(width, height, fit, cr.target().device_scale());
        let Some(((sw, sh), [x, y, w, h])) = plan else {
            self.buffer.take();
            return self.composite(cr, time, width, height, fit);
        };

        // Contain has already been fitted into (x,y,w,h). Using Stretch for
        // the native bitmap fills it exactly without a second set of bars.
        let source_fit = if fit == Fit::Cover {
            Fit::Cover
        } else {
            Fit::Stretch
        };
        let previous = self
            .buffer
            .take()
            .filter(|s| (s.image.width(), s.image.height()) == (sw, sh));
        let surface = match previous {
            Some(s) if s.time == time && s.fit == source_fit => s.image,
            other => {
                let image = match other {
                    Some(s) => s.image,
                    None => ImageSurface::create(Format::ARgb32, sw, sh)?,
                };
                self.composite(&Context::new(&image)?, time, sw, sh, source_fit)?;
                image
            }
        };
        if fit == Fit::Contain {
            clear(cr)?;
            cr.rectangle(x, y, w, h);
            cr.clip();
        }
        cr.translate(x, y);
        cr.scale(w / f64::from(sw), h / f64::from(sh));
        cr.set_source_surface(&surface, 0., 0.)?;
        let source = cr.source();
        source.set_filter(Filter::Bilinear);
        // Bilinear samples just outside an edge must stay opaque, especially
        // when the last pixel spans multiple output pixels on HiDPI.
        source.set_extend(Extend::Pad);
        cr.set_operator(Operator::Source);
        cr.paint()?;
        self.buffer.replace(Some(Scratch {
            image: surface,
            time,
            fit: source_fit,
        }));
        Ok(())
    }

    fn composite(
        &self,
        cr: &Context,
        time: f64,
        width: i32,
        height: i32,
        fit: Fit,
    ) -> Result<(), Error> {
        // With a fully opaque fixed background we can copy the first
        // image directly. Avoid clearing and then reading an entire 4K
        // buffer on every frame. Preserve Contain's letterbox bars.
        let copy_base = self.opaque_base && fit != Fit::Contain;
        if !copy_base {
            clear(cr)?;
        }
        let poses = self.poses(time, width, height, fit);
        for (index, ((image, part), pose)) in self
            .images
            .iter()
            .zip(&self.parts)
            .zip(poses.iter())
            .enumerate()
        {
            let [mut a, b, c, mut d, mut e, mut f] = pose.matrix.map(f64::from);
            // A zero scale is a legal SVG frame but poisons a Cairo context.
            if (a * d - b * c).abs() < 1e-10 || pose.opacity <= 0. {
                continue;
            }
            // Rounding the texture dimensions can leave a static layer just
            // shy of a one-to-one pixel mapping. Align that geometry for a
            // sharp, cheap copy. Never round a transform track, even at the
            // midpoint of a tiny scale or a very slow fractional translation.
            if part.motion.matrix.is_none()
                && one_to_one(a, self.native.0)
                && one_to_one(d, self.native.1)
            {
                (a, d, e, f) = (1., 1., e.round(), f.round());
            }
            cr.save()?;
            if let Some([x, y, w, h]) = pose.clip {
                cr.rectangle(x.into(), y.into(), w.into(), h.into());
                cr.clip();
            }
            cr.transform(Matrix::new(a, b, c, d, e, f));
            if index == 0 && copy_base {
                cr.set_operator(Operator::Source);
            } else {
                cr.rectangle(0., 0., image.width().into(), image.height().into());
                cr.clip();
            }
            cr.set_source_surface(image, 0., 0.)?;
            let source = cr.source();
            source.set_filter(Filter::Bilinear);
            source.set_extend(Extend::Pad);
            cr.paint_with_alpha(pose.opacity.into())?;
            cr.restore()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::Batch;
    use super::*;

    // The moving edge advances one source pixel per second, making a
    // half-second sample a useful guard against rounding away motion.
    fn cache() -> Cache {
        let xml = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="1280" height="720" fill="#000"/>
            <rect x="400" y="350" width="8" height="24" fill="#fff">
                <animateTransform type="translate" values="0 0;2 0" dur="2s"/>
            </rect>
        </svg>"##;
        Batch::build(xml, (1280, 720), Fit::Cover)
            .unwrap()
            .into_cache()
    }

    fn paint(
        cache: &Cache,
        seconds: f64,
        w: i32,
        h: i32,
        fit: Fit,
    ) -> impl Fn(usize, usize) -> u32 {
        let image = ImageSurface::create(Format::ARgb32, w, h).unwrap();
        let cr = Context::new(&image).unwrap();
        cr.set_operator(Operator::Add);
        cache.paint(&cr, seconds, w, h, fit).unwrap();
        assert_eq!(cr.operator(), Operator::Add);
        drop(cr);
        let stride = image.stride() as usize;
        let pixels = image.take_data().unwrap();
        move |x, y| {
            let start = stride * y + x * 4;
            u32::from_ne_bytes(pixels[start..start + 4].try_into().unwrap())
        }
    }

    #[test]
    fn hidpi_keeps_single_pixel_rules_and_antialiased_edges() {
        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3440 1440">
            <rect width="3440" height="1440" fill="black"/>
            <rect x="1" width="1" height="4" fill="white"/>
            <rect x="3.5" width="1" height="4" fill="white"/>
            <rect x="6" width="1" height="4" fill="white">
                <animate attributeName="opacity" values="1;0" dur="1s"/>
            </rect>
        </svg>"#;
        let cache = Batch::build(xml, (3440, 1440), Fit::Cover)
            .unwrap()
            .into_cache();
        // A tiny crop from the upper-left corner of a logical 1720×720
        // allocation still has two device pixels per GTK coordinate.
        let image = ImageSurface::create(Format::ARgb32, 8, 2).unwrap();
        image.set_device_scale(2., 2.);
        let cr = Context::new(&image).unwrap();
        cache.paint(&cr, 0., 1720, 720, Fit::Cover).unwrap();
        drop(cr);
        let pixels = image.take_data().unwrap();
        let gray =
            |x: usize| u32::from_ne_bytes(pixels[x * 4..x * 4 + 4].try_into().unwrap()) & 255;
        assert_eq!([gray(0), gray(1), gray(2)], [0, 255, 0]);
        assert!((126..=129).contains(&gray(3)) && (126..=129).contains(&gray(4)));
        assert_eq!([gray(5), gray(6), gray(7)], [0, 255, 0]);
        assert!(cache.buffer.borrow().is_none());
    }

    #[test]
    fn subpixel_motion_survives_direct_composition() {
        let cache = cache();
        let edge = |t| paint(&cache, t, 1280, 720, Fit::Cover)(400, 360) & 255;
        assert_eq!(edge(0.), 255);
        assert!((120..=136).contains(&edge(0.5)));
        assert_eq!(edge(1.), 0);
        assert!(cache.buffer.borrow().is_none());
        // A resize by a single pixel must not uncover a strip at the right.
        let resized = paint(&cache, 0., 1281, 720, Fit::Stretch);
        assert_eq!(resized(1280, 0), 0xff000000);
        assert!(cache.buffer.borrow().is_none());
    }

    #[test]
    fn singular_frames_do_not_invalidate_the_cairo_context() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="40" height="20" fill="#fff">
                <animateTransform type="scale" values="0;1" dur="2s"/>
                <animate attributeName="opacity" values="20%;80%" dur="2s"/>
            </rect>
        </svg>"##;
        let cache = Batch::build(svg, (1280, 720), Fit::Cover)
            .unwrap()
            .into_cache();
        assert_eq!(paint(&cache, 0., 1280, 720, Fit::Cover)(2, 2), 0xff0c1425);
        assert_eq!(cache.poses(1., 1280, 720, Fit::Cover)[0].opacity, 0.5);
        assert!(
            (133..=134).contains(&((paint(&cache, 1., 1280, 720, Fit::Cover)(2, 2) >> 16) & 255))
        );
    }

    #[test]
    fn large_frames_reuse_a_bounded_buffer_and_preserve_edges() {
        let cache = cache();
        for fit in [Fit::Cover, Fit::Contain, Fit::Stretch] {
            for (w, h) in [(8192, 4320), (4320, 8192), (3440, 1440)] {
                let ((sw, sh), _) = cache.intermediate(w, h, fit, (1., 1.)).unwrap();
                assert!(sw * sh * 4 <= 8 * 1024 * 1024);
            }
        }
        assert!(cache
            .intermediate(1280, 720, Fit::Cover, (2., 2.))
            .is_some());
        let frame = paint(&cache, 0., 1920, 1200, Fit::Contain);
        assert_eq!(frame(0, 0), 0xff0c1425);
        assert_eq!(frame(0, 60), 0xff000000);
        assert_eq!(frame(1919, 1139), 0xff000000);
        assert_eq!(frame(1919, 1140), 0xff0c1425);
        assert_eq!(frame(602, 600), 0xffffffff);
        let original = cache.buffer.borrow().as_ref().unwrap().image.clone();
        let frame = paint(&cache, 1., 1920, 1200, Fit::Stretch);
        assert_eq!(frame(1919, 1199), 0xff000000);
        assert_eq!(
            original.to_raw_none(),
            cache.buffer.borrow().as_ref().unwrap().image.to_raw_none()
        );
        // A GPU handover can release the intermediate immediately. Should
        // the context fail later, the same source pixels must still work.
        cache.release_cpu_scratch();
        assert!(cache.buffer.borrow().is_none());
        let restored = paint(&cache, 0., 1920, 1200, Fit::Contain);
        assert_eq!(restored(602, 600), 0xffffffff);
        assert_ne!(
            original.to_raw_none(),
            cache.buffer.borrow().as_ref().unwrap().image.to_raw_none()
        );
        drop(paint(&cache, 1., 960, 540, Fit::Cover));
        assert!(cache.buffer.borrow().is_none());
    }

    #[test]
    fn scaled_frames_reuse_only_the_same_timestamp_and_geometry() {
        let cache = cache();
        let draw = |time, fit| paint(&cache, time, 1920, 1080, fit)(600, 540);
        let first = draw(0., Fit::Cover);
        let poses = cache.poses.borrow().clone();
        assert_eq!(draw(0., Fit::Cover), first);
        // A new composite must sample the motion tracks again, replacing
        // this shared allocation. Repainting a paused frame must not.
        assert!(std::rc::Rc::ptr_eq(&poses, &cache.poses.borrow()));
        assert_ne!(draw(1., Fit::Cover), first);
        assert!(!std::rc::Rc::ptr_eq(&poses, &cache.poses.borrow()));
        let poses = cache.poses.borrow().clone();
        draw(1., Fit::Stretch);
        assert!(!std::rc::Rc::ptr_eq(&poses, &cache.poses.borrow()));
        let poses = cache.poses.borrow().clone();
        drop(paint(&cache, 1., 1920, 1440, Fit::Cover));
        assert!(!std::rc::Rc::ptr_eq(&poses, &cache.poses.borrow()));
    }
}
