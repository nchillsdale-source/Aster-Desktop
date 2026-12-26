//! Render validated SVG frames and transparent layers into Cairo buffers.
//! Cache the librsvg library and its entry points. Each render owns its
//! document handle and drawing context, so GTK objects stay on the UI thread.
//!
//! The worker returns owned pixel data. The receiver can recover the original
//! surface through `ImageSurfaceDataOwned::into_inner` without copying pixels.

use super::Fit;
use cairo::{Content, Context, Format, ImageSurface, ImageSurfaceDataOwned, RecordingSurface};
use glib::translate::{from_glib_full, ToGlibPtr};
use libloading::Library;
use std::{ptr, sync::OnceLock};

type Handle = *mut glib::gobject_ffi::GObject;
type ErrorOut = *mut *mut glib::ffi::GError;
type Load = unsafe extern "C" fn(*const u8, usize, ErrorOut) -> Handle;
type Draw = unsafe extern "C" fn(
    Handle,
    *mut cairo::ffi::cairo_t,
    *const Viewport,
    ErrorOut,
) -> glib::ffi::gboolean;

/// Layout of RsvgRectangle in librsvg's public C API, in Cairo user units.
#[repr(C)]
struct Viewport {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

struct Api {
    _library: Library,
    load: Load,
    draw: Draw,
}

impl Api {
    fn get() -> Result<&'static Self, String> {
        // Cache only the ABI. Each frame has its own RsvgHandle and context.
        // Holding the library also keeps its registered GObject types valid.
        static API: OnceLock<Result<Api, String>> = OnceLock::new();
        API.get_or_init(Self::open).as_ref().map_err(Clone::clone)
    }

    fn open() -> Result<Self, String> {
        // SAFETY: Both symbols use librsvg-2's documented C signatures.
        // Resolve them together before parsing user content. The shell can
        // still display its built-in wallpaper when this library is absent.
        unsafe {
            let library = Library::new("librsvg-2.so.2")
                .map_err(|_| "SVG wallpapers require librsvg 2.46 or newer")?;
            let load = *library
                .get::<Load>(b"rsvg_handle_new_from_data\0")
                .map_err(|e| e.to_string())?;
            let draw = *library
                .get::<Draw>(b"rsvg_handle_render_document\0")
                .map_err(|_| "SVG wallpapers require librsvg 2.46 or newer")?;
            Ok(Self {
                _library: library,
                load,
                draw,
            })
        }
    }

    fn paint(&self, xml: &str, cr: &Context, viewport: &Viewport) -> Result<(), String> {
        let mut error = ptr::null_mut();
        // SAFETY: The constructor consumes the borrowed UTF-8 bytes during
        // this call. It supplies no base URI or unlimited parser flags. The
        // outer SVG scanner has already excluded scripts and external data.
        let raw = unsafe { (self.load)(xml.as_ptr(), xml.len(), &mut error) };
        if raw.is_null() {
            return Err(message(error, "Could not read SVG"));
        }
        // SAFETY: On success librsvg transfers one RsvgHandle reference.
        // This GObject wrapper drops it on every return path.
        let handle: glib::Object = unsafe { from_glib_full(raw) };
        // SAFETY: These objects and the viewport remain live throughout the
        // synchronous draw. Both APIs use the same system Cairo library.
        let drawn = unsafe {
            (self.draw)(
                handle.to_glib_none().0,
                cr.to_raw_none(),
                viewport,
                &mut error,
            )
        };
        if drawn == glib::ffi::GFALSE {
            return Err(message(error, "Could not render SVG"));
        }
        cr.status().map_err(|e| e.to_string())
    }
}

fn message(error: *mut glib::ffi::GError, fallback: &str) -> String {
    if error.is_null() {
        return fallback.to_owned();
    }
    // SAFETY: A failed librsvg call transfers its GError to the caller.
    let error: glib::Error = unsafe { from_glib_full(error) };
    format!(
        "{fallback}. {}",
        error.message().chars().take(200).collect::<String>()
    )
}

/// Rasterize a small, trusted, compile-time SVG on a transparent square.
/// Lumen supplies only bundled artwork. User-selected documents must keep
/// going through their separate validation and isolated preview pipeline.
pub(crate) fn icon(xml: &'static str, size: i32) -> Option<ImageSurface> {
    let api = Api::get().ok()?;
    check_canvas(xml, size, size).ok()?;
    let surface = ImageSurface::create(Format::ARgb32, size, size).ok()?;
    let cr = Context::new(&surface).ok()?;
    let viewport = Viewport {
        x: 0.,
        y: 0.,
        width: f64::from(size),
        height: f64::from(size),
    };
    api.paint(xml, &cr, &viewport).ok()?;
    Some(surface)
}

fn check_canvas(xml: &str, width: i32, height: i32) -> Result<(), String> {
    // An 8K frame fits in 128 MiB. Reject impossible allocations before
    // multiplying dimensions or passing an invalid canvas to Cairo.
    if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 32 * 1024 * 1024 {
        return Err("SVG wallpaper canvas is out of range".into());
    }
    if xml.trim().is_empty() {
        return Err("The SVG document is empty".into());
    }
    Ok(())
}

pub(super) fn render(
    xml: &str,
    width: i32,
    height: i32,
    aspect: f64,
    fit: Fit,
) -> Result<ImageSurfaceDataOwned, String> {
    let api = Api::get()?;
    check_canvas(xml, width, height)?;
    let surface = ImageSurface::create(Format::ARgb32, width, height).map_err(|e| e.to_string())?;
    {
        let cr = Context::new(&surface).map_err(|e| e.to_string())?;
        cr.set_source_rgb(12.0 / 255.0, 20.0 / 255.0, 37.0 / 255.0);
        cr.paint().map_err(|e| e.to_string())?;

        // librsvg preserves proportions when given a viewport. Give it a
        // rectangle with the artwork's aspect ratio in all three modes.
        // For Stretch only, scale Cairo's user space to fill the canvas.
        let (w, h) = (f64::from(width), f64::from(height));
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect
        } else {
            16.0 / 9.0
        };
        let vh = match fit {
            Fit::Cover => h.max(w / aspect),
            Fit::Contain | Fit::Stretch => h.min(w / aspect),
        };
        let vw = vh * aspect;
        if !vw.is_finite() || !vh.is_finite() || vw <= 0.0 || vh <= 0.0 {
            return Err("Invalid SVG aspect ratio".into());
        }
        let (x, y) = match fit {
            Fit::Stretch => {
                cr.scale(w / vw, h / vh);
                (0.0, 0.0)
            }
            _ => ((w - vw) / 2.0, (h - vh) / 2.0),
        };
        // Clip overhanging strokes too, keeping Contain's bars opaque.
        cr.rectangle(x, y, vw, vh);
        cr.clip();
        api.paint(
            xml,
            &cr,
            &Viewport {
                x,
                y,
                width: vw,
                height: vh,
            },
        )?;
    }
    // The context borrows a reference to the surface. Drop it before Cairo
    // checks that the buffer is exclusively owned and safe to transfer.
    surface.take_data().map_err(|e| e.to_string())
}

/// Pixels and their top-left origin in the original, untrimmed canvas.
/// Cairo stores premultiplied ARGB32, including partially covered edges.
pub(super) struct Layer {
    pub pixels: ImageSurfaceDataOwned,
    pub x: f64,
    pub y: f64,
    pub step: (f64, f64),
    // A moving object touching our enlarged offscreen canvas might have
    // artwork outside it. The full vector renderer can still draw it safely.
    pub clipped: bool,
}

const ALPHA: usize = if cfg!(target_endian = "little") { 3 } else { 0 };

impl Layer {
    /// Check once on the worker, before CPU playback. A single translucent
    /// pixel or a cropped edge still requires the normal backdrop.
    pub fn opaque_canvas(&self, width: i32, height: i32) -> bool {
        let pixels = self.pixels.as_ref().as_chunks::<4>().0;
        pixels.len() == width as usize * height as usize
            && pixels.iter().all(|pixel| pixel[ALPHA] == 255)
    }
}

/// A fixed bottom layer gets its full allocation before dividing the
/// remaining space. Render it directly to avoid retaining a display list
/// for what is usually the most complex artwork in the scene.
pub(super) fn background(xml: &str, width: i32, height: i32) -> Result<Option<Layer>, String> {
    check_canvas(xml, width, height)?;
    let surface = ImageSurface::create(Format::ARgb32, width, height).map_err(|e| e.to_string())?;
    {
        let cr = Context::new(&surface).map_err(|e| e.to_string())?;
        Api::get()?.paint(
            xml,
            &cr,
            &Viewport {
                x: 0.,
                y: 0.,
                width: f64::from(width),
                height: f64::from(height),
            },
        )?;
    }
    trim(surface)
}

/// Record vector commands on the worker before allocating pixels. A small
/// moving light should cost the size of its ink, even on a 4K display.
/// Keeping these recordings only until rasterization also lets us divide
/// the texture budget using actual drawing bounds, without parsing twice.
pub(super) struct Picture {
    drawing: RecordingSurface,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Picture {
    pub fn record(xml: &str, width: i32, height: i32, moving: bool) -> Result<Self, String> {
        check_canvas(xml, width, height)?;
        let (w, h) = (f64::from(width), f64::from(height));
        // Capture every command in a moving group before deciding if its
        // ink fits. Clipping here could discard an isolated offscreen shape
        // without leaving a single edge pixel to warn us. Recording commands
        // allocates no canvas bitmap. Fixed groups can be clipped immediately.
        let bounds = (!moving).then(|| cairo::Rectangle::new(0., 0., w, h));
        let drawing =
            RecordingSurface::create(Content::ColorAlpha, bounds).map_err(|e| e.to_string())?;
        {
            let cr = Context::new(&drawing).map_err(|e| e.to_string())?;
            Api::get()?.paint(
                xml,
                &cr,
                &Viewport {
                    x: 0.,
                    y: 0.,
                    width: w,
                    height: h,
                },
            )?;
        }
        // Allow for subpixel coverage and keep a transparent gutter even
        // after the largest overlays are reduced to a fraction of their
        // nominal density. trim() removes excess space after rasterizing.
        const MARGIN: f64 = 16.;
        let (x, y, iw, ih) = drawing.ink_extents();
        // Keep the same 15% offscreen allowance on each edge. A wider
        // motion needs whole-document rendering so a later pan or rotation
        // can bring every shape into view. Bound before converting to i32
        // or allocating a pixel buffer, even for extreme SVG coordinates.
        let apron = if moving { 0.15 } else { 0. };
        let (mx, my) = ((apron * w).ceil(), (apron * h).ceil());
        if ![x, y, iw, ih].into_iter().all(f64::is_finite)
            || (moving && (x < -mx || y < -my || x + iw > w + mx || y + ih > h + my))
        {
            return Err("Moving artwork extends beyond the layer cache".into());
        }
        let left = (x.floor() - MARGIN).clamp(-mx, w + mx);
        let top = (y.floor() - MARGIN).clamp(-my, h + my);
        let right = ((x + iw).ceil() + MARGIN).clamp(left, w + mx);
        let bottom = ((y + ih).ceil() + MARGIN).clamp(top, h + my);
        Ok(Self {
            drawing,
            x: left as i32,
            y: top as i32,
            w: ((right - left) as i32).max(1),
            h: ((bottom - top) as i32).max(1),
        })
    }

    pub fn pixels(&self) -> usize {
        self.w as usize * self.h as usize
    }

    /// Render just the ink rectangle. Return its coordinates and the
    /// distance per texel in the original full-density picture so resizing
    /// a large overlay never changes its location or the path of its motion.
    pub fn rasterize(self, budget: usize) -> Result<Option<Layer>, String> {
        let shrink = (budget as f64 / self.pixels() as f64)
            .sqrt()
            .min(8192. / f64::from(self.w.max(self.h)))
            .min(1.);
        let w = (f64::from(self.w) * shrink).floor().max(1.) as i32;
        let h = (f64::from(self.h) * shrink).floor().max(1.) as i32;
        let dx = f64::from(self.w) / f64::from(w);
        let dy = f64::from(self.h) / f64::from(h);
        let surface = ImageSurface::create(Format::ARgb32, w, h).map_err(|e| e.to_string())?;
        {
            let cr = Context::new(&surface).map_err(|e| e.to_string())?;
            cr.scale(1. / dx, 1. / dy);
            cr.set_source_surface(&self.drawing, -f64::from(self.x), -f64::from(self.y))
                .map_err(|e| e.to_string())?;
            cr.paint().map_err(|e| e.to_string())?;
        }
        let mut layer = trim(surface)?;
        if let Some(layer) = &mut layer {
            layer.x = f64::from(self.x) + layer.x * dx;
            layer.y = f64::from(self.y) + layer.y * dy;
            layer.step = (dx, dy);
        }
        Ok(layer)
    }
}

fn trim(surface: ImageSurface) -> Result<Option<Layer>, String> {
    let (width, height) = (surface.width(), surface.height());

    // A small moving shape can occupy a tiny fraction of the display.
    // Find nontransparent bounds from the actual raster, so gradients,
    // strokes and antialiasing are all included. Bounds are half-open.
    let stride = surface.stride() as usize;
    let pixels = surface.take_data().map_err(|e| e.to_string())?;
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    let visible = |pixel: &[u8; 4]| pixel[ALPHA] != 0;
    for (y, row) in pixels.chunks_exact(stride).enumerate() {
        let row = row[..width as usize * 4].as_chunks::<4>().0;
        if let Some(first) = row.iter().position(visible) {
            let last = row.iter().rposition(visible).unwrap_or(first);
            left = left.min(first as i32);
            top = top.min(y as i32);
            right = right.max(last as i32 + 1);
            bottom = y as i32 + 1;
        }
    }
    if bottom == 0 {
        return Ok(None);
    }

    // Keep one transparent texel where possible, so bilinear interpolation
    // into the margin will not smear a colored edge across the background.
    let x = (left - 1).max(0);
    let y = (top - 1).max(0);
    let w = (right + 1).min(width) - x;
    let h = (bottom + 1).min(height) - y;
    let clipped = left == 0 || top == 0 || right == width || bottom == height;
    if (w, h) == (width, height) {
        return Ok(Some(Layer {
            pixels,
            x: 0.,
            y: 0.,
            step: (1., 1.),
            clipped,
        }));
    }

    let mut cropped = ImageSurface::create(Format::ARgb32, w, h).map_err(|e| e.to_string())?;
    let dest_stride = cropped.stride() as usize;
    {
        // A direct row copy preserves every premultiplied channel exactly.
        // The scoped data guard marks the surface dirty when dropped.
        let mut dest = cropped.data().map_err(|e| e.to_string())?;
        for (row, dest) in dest.chunks_exact_mut(dest_stride).enumerate() {
            let start = (y as usize + row) * stride + x as usize * 4;
            let len = w as usize * 4;
            dest[..len].copy_from_slice(&pixels[start..start + len]);
        }
    }
    Ok(Some(Layer {
        pixels: cropped.take_data().map_err(|e| e.to_string())?,
        x: f64::from(x),
        y: f64::from(y),
        step: (1., 1.),
        clipped,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(xml: &str, width: i32, height: i32) -> Result<Option<Layer>, String> {
        let picture = Picture::record(xml, width, height, false)?;
        let budget = picture.pixels();
        picture.rasterize(budget)
    }

    const STRIPES: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10">
        <rect width="20" height="10" fill="lime"/>
        <rect width="5" height="10" fill="red"/>
        <rect x="15" width="5" height="10" fill="blue"/>
    </svg>"#;

    fn pixel(data: &ImageSurfaceDataOwned, x: usize, y: usize) -> u32 {
        // Native-endian ARGB32 is a packed u32 regardless of CPU byte order.
        let byte = (y * 12 + x) * 4;
        u32::from_ne_bytes(data[byte..byte + 4].try_into().unwrap())
    }

    #[test]
    fn real_pixels_distinguish_crop_letterbox_and_stretch() {
        const NAVY: u32 = 0xff0c1425;
        const RED: u32 = 0xffff0000;
        const GREEN: u32 = 0xff00ff00;
        const BLUE: u32 = 0xff0000ff;
        let contain = render(STRIPES, 12, 12, 2.0, Fit::Contain).unwrap();
        assert_eq!(pixel(&contain, 1, 1), NAVY);
        assert_eq!(pixel(&contain, 1, 5), RED);
        assert_eq!(pixel(&contain, 10, 5), BLUE);
        assert_eq!(pixel(&contain, 10, 10), NAVY);
        let cover = render(STRIPES, 12, 12, 2.0, Fit::Cover).unwrap();
        assert_eq!(pixel(&cover, 1, 1), GREEN);
        assert_eq!(pixel(&cover, 10, 10), GREEN);
        let stretch = render(STRIPES, 12, 12, 2.0, Fit::Stretch).unwrap();
        assert_eq!(pixel(&stretch, 1, 1), RED);
        assert_eq!(pixel(&stretch, 6, 10), GREEN);
        assert_eq!(pixel(&stretch, 10, 10), BLUE);
    }

    #[test]
    fn worker_transfers_the_original_opaque_pixel_buffer() {
        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1">
            <rect width="1" height="1" fill="red" opacity=".5"/></svg>"#;
        let mut data = std::thread::spawn(move || render(xml, 12, 12, 1.0, Fit::Cover))
            .join()
            .unwrap()
            .unwrap();
        let before = data.as_mut().as_mut_ptr();
        let red = (pixel(&data, 5, 5) >> 16) & 255;
        assert!((133..=134).contains(&red));
        assert_eq!(pixel(&data, 5, 5) >> 24, 255);
        let surface = data.into_inner();
        assert_eq!(surface.format(), Format::ARgb32);
        let after = surface.take_data().unwrap();
        assert_eq!(before.cast_const(), after.as_ptr());
    }

    #[test]
    fn invalid_frames_and_overlarge_surfaces_return_errors() {
        assert!(render("<svg>", 12, 12, 1.0, Fit::Cover).is_err());
        assert!(render(STRIPES, 0, 12, 2.0, Fit::Cover).is_err());
        assert!(render(STRIPES, 30000, 30000, 1.0, Fit::Cover).is_err());
    }

    #[test]
    fn layer_preserves_premultiplied_alpha_and_one_pixel_of_padding() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 6">
            <rect x="4" y="2" width="1" height="2" fill="red" opacity=".5"/>
        </svg>"#;
        // Double-size viewport. The original visible box covers [8,10) ×
        // [4,8) pixels, with a transparent gutter on all four sides.
        let Layer {
            pixels: data, x, y, ..
        } = layer(svg, 20, 12).unwrap().unwrap();
        let surface = data.into_inner();
        assert_eq!((x, y, surface.width(), surface.height()), (7., 3., 4, 6));
        let pixels = surface.take_data().unwrap();
        for (i, bytes) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let pixel = u32::from_ne_bytes(*bytes);
            if i % 4 == 0 || i % 4 == 3 || i / 4 == 0 || i / 4 == 5 {
                assert_eq!(pixel, 0);
            } else {
                let alpha = pixel >> 24;
                assert!((127..=128).contains(&alpha));
                assert_eq!(pixel, alpha << 24 | alpha << 16);
            }
        }
    }

    #[test]
    fn layer_clamps_at_canvas_edges_and_keeps_opaque_black() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 5">
            <rect x="9" width="1" height="1" fill="black"/>
        </svg>"#;
        let Layer { pixels, x, y, .. } = layer(svg, 10, 5).unwrap().unwrap();
        let surface = pixels.into_inner();
        assert_eq!((x, y, surface.width(), surface.height()), (8., 0., 2, 2));
        let pixels = surface.take_data().unwrap();
        assert_eq!(
            u32::from_ne_bytes(pixels[4..8].try_into().unwrap()),
            0xff000000
        );

        let Layer { pixels, x, y, .. } = layer(STRIPES, 20, 10).unwrap().unwrap();
        let surface = pixels.into_inner();
        assert_eq!((x, y, surface.width(), surface.height()), (0., 0., 20, 10));
    }

    #[test]
    fn fully_transparent_layer_uses_no_texture() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1">
            <rect width="1" height="1" fill="white" opacity="0"/>
        </svg>"#;
        assert!(layer(svg, 64, 64).unwrap().is_none());
        assert!(layer("<svg>", 64, 64).is_err());
        assert!(layer(svg, 64, -1).is_err());
    }
}
