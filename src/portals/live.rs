//! A single frame in flight for each visible view. The GTK thread sees
//! only a bounded, cropped thumbnail. Captures never touch the clipboard,
//! encoder, thumbnail cache or filesystem.
use super::frames;
use gdk::prelude::GdkContextExt;
use gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
pub(super) use super::frames::Region;

#[derive(Clone, Copy)]
pub(super) enum View {
    Thumbnail,
    Picture(Option<Region>),
}

impl View {
    fn size(self) -> (i32, i32) {
        match self {
            View::Thumbnail => (400, 256),
            View::Picture(_) => (1280, 850),
        }
    }

    fn interval(self) -> Duration {
        Duration::from_millis(match self {
            View::Thumbnail => 200,
            View::Picture(_) => 66,
        })
    }
}

const LOST: &str = "The live view stopped. Select the source again.";
const RESIZED: &str = "The selected area changed size. Select it again.";

#[derive(Clone, Eq, PartialEq)]
struct Pixels {
    size: (i32, i32),
    bytes: glib::Bytes,
}

impl Pixels {
    fn sample(frame: frames::Frame, view: View) -> Result<Self> {
        let (w, h) = (frame.width, frame.height);
        let (x, y, width, height) = match view {
            View::Picture(Some((bounds, original))) => {
                if original != (w, h) {
                    return Err(RESIZED);
                }
                bounds
            }
            _ => (0, 0, w, h),
        };
        if width == 0 || height == 0 || width > w || height > h || x > w - width || y > h - height {
            return Err(RESIZED);
        }
        let (max_w, max_h) = view.size();
        // A normal crop has already been packed by the worker. When it
        // fits at 1:1, hand off its bytes without a second copy or scale.
        if matches!(view, View::Picture(None)) && w <= max_w as u32 && h <= max_h as u32 {
            if frame.rgba.len() != (w * h * 4) as usize {
                return Err(LOST);
            }
            return Ok(Self {
                size: (w as i32, h as i32),
                bytes: glib::Bytes::from_owned(frame.rgba),
            });
        }
        let full = Pixbuf::from_mut_slice(
            frame.rgba,
            Colorspace::Rgb,
            true,
            8,
            w as i32,
            h as i32,
            4 * w as i32,
        );
        let roi = full.new_subpixbuf(x as i32, y as i32, width as i32, height as i32);
        let factor = (max_w as f64 / width as f64)
            .min(max_h as f64 / height as f64)
            .min(1.);
        let size = (
            ((width as f64 * factor).round() as i32).max(1),
            ((height as f64 * factor).round() as i32).max(1),
        );
        // scale_simple() may preserve the *source* stride at a 1:1 scale,
        // including adjacent, unselected pixels. Always allocate the target.
        let small = Pixbuf::new(Colorspace::Rgb, true, 8, size.0, size.1).ok_or(LOST)?;
        roi.scale(
            &small,
            0,
            0,
            size.0,
            size.1,
            0.,
            0.,
            size.0 as f64 / width as f64,
            size.1 as f64 / height as f64,
            InterpType::Bilinear,
        );
        if small.rowstride() != 4 * size.0 {
            return Err(LOST);
        }
        Ok(Self {
            size,
            bytes: small.read_pixel_bytes(),
        })
    }

    fn pixbuf(self) -> Pixbuf {
        Pixbuf::from_bytes(
            &self.bytes,
            Colorspace::Rgb,
            true,
            8,
            self.size.0,
            self.size.1,
            4 * self.size.0,
        )
    }
}

struct Worker {
    id: String,
    view: View,
    stop: Arc<AtomicBool>,
    stream: Option<frames::Stream>,
    previous: Option<Pixels>,
}

impl Worker {
    /// Moving or repainting the floating surface damages its output even
    /// when every selected pixel is unchanged. Break that feedback loop
    /// before waking GTK. Bytes clones share the same immutable storage.
    fn changed(&mut self, pixels: Pixels) -> Option<Pixels> {
        if self.previous.as_ref() == Some(&pixels) {
            return None;
        }
        self.previous = Some(pixels.clone());
        Some(pixels)
    }

    fn step(mut self) -> Result<(Self, Option<Pixels>)> {
        if self.stream.is_none() {
            self.previous = None;
            self.stream = Some(match self.view {
                View::Thumbnail => frames::thumbnail(&self.id, &self.stop)?,
                View::Picture(_) => frames::open(&self.id, false, &self.stop)?,
            });
        }
        let stream = self.stream.as_mut().ok_or(LOST)?;
        let read = match self.view {
            View::Picture(Some(region)) => stream
                .next_region(&self.stop, region)
                .map(|(frame, crop)| (frame, View::Picture(crop))),
            other => stream
                .next_reuse(&self.stop, Vec::new())
                .map(|frame| (frame, other)),
        };
        let (frame, sample_view) = match read {
            Ok(ready) => ready,
            // An uncropped window may be resized while the user watches it.
            // Reopen the exact same compositor ID. A crop is tied to the
            // original pixel grid and must never silently move to new data.
            Err(frames::CHANGED)
                if self.id.starts_with("window:")
                    && !matches!(self.view, View::Picture(Some(_))) =>
            {
                self.stream = None;
                return Ok((self, None));
            }
            Err(frames::CHANGED) => return Err(RESIZED),
            Err(e) => return Err(e),
        };
        let pixels = if stream.unchanged() || self.stop.load(Ordering::Acquire) {
            None
        } else {
            self.changed(Pixels::sample(frame, sample_view)?)
        };
        Ok((self, pixels))
    }
}

pub(super) struct Feed {
    pub canvas: gtk::DrawingArea,
    stopped: Arc<AtomicBool>,
    pub paused: Cell<bool>,
    frame: RefCell<Option<Pixbuf>>,
}

impl Feed {
    pub fn new() -> Rc<Self> {
        let feed = Rc::new(Self {
            canvas: gtk::DrawingArea::new(),
            stopped: Arc::default(),
            paused: Cell::default(),
            frame: RefCell::default(),
        });
        feed.canvas.connect_draw(
            glib::clone!(@weak feed => @default-return glib::Propagation::Proceed, move |_, cr| {
                feed.draw(cr);
                glib::Propagation::Proceed
            }),
        );
        feed
    }

    fn draw(&self, cr: &cairo::Context) {
        let frame = self.frame.borrow();
        let Some(image) = frame.as_ref() else { return };
        let w = f64::from(self.canvas.allocated_width());
        let h = f64::from(self.canvas.allocated_height());
        let (fw, fh) = (f64::from(image.width()), f64::from(image.height()));
        let scale = (w / fw).min(h / fh);
        if scale > 0. && cr.save().is_ok() {
            cr.translate((w - scale * fw) / 2., (h - scale * fh) / 2.);
            cr.scale(scale, scale);
            cr.set_source_pixbuf(image, 0., 0.);
            let _ = cr.paint();
            let _ = cr.restore();
        }
    }

    /// A weak owner is checked again after every asynchronous read. An
    /// earlier hover can never paint into a newly opened view.
    pub fn run(
        self: &Rc<Self>,
        id: String,
        view: View,
        event: impl Fn(Result<(i32, i32)>) + 'static,
    ) {
        let owner = Rc::downgrade(self);
        let mut worker = Worker {
            id,
            view,
            stop: self.stopped.clone(),
            stream: None,
            previous: None,
        };
        glib::spawn_future_local(async move {
            loop {
                let Some(feed) = owner.upgrade() else {
                    return;
                };
                let paused = feed.paused.get();
                drop(feed);
                if paused {
                    // Only the visible, cropped image is needed while paused.
                    // Release the source and its full-size compositor buffer.
                    worker.stream = None;
                    worker.previous = None;
                    glib::timeout_future(Duration::from_millis(150)).await;
                    continue;
                }
                let start = Instant::now();
                let result = gio::spawn_blocking(move || worker.step())
                    .await
                    .unwrap_or(Err(LOST));
                let Some(feed) = owner.upgrade() else {
                    return;
                };
                match result {
                    Err(error) => {
                        feed.frame.take();
                        feed.canvas.queue_draw();
                        event(Err(error));
                        return;
                    }
                    Ok((next, pixels)) => {
                        worker = next;
                        if feed.paused.get() {
                            // An in-flight frame may have arrived while paused.
                            // Force the next read to produce a complete image.
                            worker.stream = None;
                            worker.previous = None;
                        }
                        if let Some(pixels) = pixels.filter(|_| !feed.paused.get()) {
                            let size = pixels.size;
                            let previous = feed.frame.replace(Some(pixels.pixbuf()));
                            feed.canvas.queue_draw();
                            if previous.is_none_or(|image| (image.width(), image.height()) != size)
                            {
                                event(Ok(size));
                            }
                            if matches!(view, View::Thumbnail)
                                && crate::accessibility::reduce_motion()
                            {
                                return;
                            }
                        }
                    }
                }
                drop(feed);
                let wait = view.interval().saturating_sub(start.elapsed());
                glib::timeout_future(wait.max(Duration::from_millis(8))).await;
            }
        });
    }
}

#[test]
fn picture_ignores_damage_outside_selected_pixels() {
    let view = View::Picture(Some(((1, 1, 2, 2), (4, 4))));
    let mut worker = Worker {
        id: String::new(),
        view,
        stop: Arc::default(),
        stream: None,
        previous: None,
    };
    let sample = |outside: u8, inside: u8| {
        let mut rgba = vec![255; 64];
        rgba[0] = outside;
        rgba[20] = inside;
        Pixels::sample(
            frames::Frame {
                width: 4,
                height: 4,
                rgba,
            },
            view,
        )
        .unwrap()
    };
    assert!(worker.changed(sample(0, 42)).is_some());
    assert!(worker.changed(sample(88, 42)).is_none());
    assert!(worker.changed(sample(88, 63)).is_some());
    assert!(worker.changed(sample(88, 63)).is_none());
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
    }
}

#[cfg(test)]
impl Feed {
    pub(in crate::portals) fn center(&self) -> Option<[u8; 3]> {
        let frame = self.frame.borrow();
        let image = frame.as_ref()?;
        let i = (image.height() / 2 * image.rowstride() + image.width() / 2 * 4) as usize;
        Some(image.read_pixel_bytes()[i..i + 3].try_into().unwrap())
    }
}

#[test]
fn picture_crops_before_scaling_and_rejects_changed_source() {
    let frame = || frames::Frame {
        width: 6,
        height: 4,
        rgba: (0..24).flat_map(|p| [p, 42, 7, 255]).collect(),
    };
    let cropped = Pixels::sample(frame(), View::Picture(Some(((2, 1, 2, 2), (6, 4))))).unwrap();
    assert_eq!(cropped.size, (2, 2));
    assert_eq!(
        cropped.bytes.iter().step_by(4).copied().collect::<Vec<_>>(),
        [8, 9, 14, 15]
    );
    let packed = || frames::Frame {
        width: 2,
        height: 2,
        rgba: [8, 9, 14, 15]
            .into_iter()
            .flat_map(|p| [p, 42, 7, 255])
            .collect(),
    };
    let image = packed();
    let ptr = image.rgba.as_ptr();
    let direct = Pixels::sample(image, View::Picture(None)).unwrap();
    assert_eq!(direct.bytes.as_ref().as_ptr(), ptr);
    assert!(direct == cropped);
    let mut extra = packed();
    extra.rgba.push(42);
    assert!(matches!(
        Pixels::sample(extra, View::Picture(None)),
        Err(LOST)
    ));
    for (crop, size) in [
        ((2, 1, 2, 2), (7, 4)),
        ((2, 1, 0, 1), (6, 4)),
        ((5, 0, 2, 1), (6, 4)),
    ] {
        assert!(matches!(
            Pixels::sample(frame(), View::Picture(Some((crop, size)))),
            Err(RESIZED)
        ));
    }
}
