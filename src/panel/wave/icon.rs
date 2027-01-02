//! Keep the original button and accessibility tree in place. Only the
//! glyph is painted elsewhere for the duration of its lift.
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub(crate) struct Icon {
    pub(super) widget: gtk::Widget,
    lifted: Rc<Cell<bool>>,
}

impl Icon {
    /// Register before the glyph's draw handler. Task indicators, counts,
    /// labels and keyboard rings are separate widgets and stay in place.
    pub(crate) fn new(widget: &impl IsA<gtk::Widget>) -> Self {
        let widget = widget.as_ref().clone();
        let lifted = Rc::new(Cell::new(false));
        widget.connect_draw(glib::clone!(@strong lifted => move |_, _| {
            if lifted.get() { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        }));
        Self { widget, lifted }
    }

    pub(super) fn lift(&self, size: i32, scale: f64) -> Option<Lift> {
        let pixels = (f64::from(size * self.widget.scale_factor()) * scale).ceil() as i32;
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, pixels, pixels).ok()?;
        let cr = cairo::Context::new(&surface).ok()?;
        if let Some(pixbuf) = self.app_art(pixels) {
            let w = f64::from(pixbuf.width());
            let h = f64::from(pixbuf.height());
            let side = f64::from(pixels);
            let factor = side / w.max(h);
            cr.scale(factor, factor);
            cr.set_source_pixbuf(
                &pixbuf,
                (side / factor - w) * 0.5,
                (side / factor - h) * 0.5,
            );
            cr.paint().ok()?;
        } else {
            // The built-in tools already have vector painters and fallbacks.
            // Reuse them at the backing scale of the largest animation frame.
            let factor = f64::from(pixels) / f64::from(size);
            surface.set_device_scale(factor, factor);
            cr.translate(
                f64::from(size - self.widget.allocated_width()) * 0.5,
                f64::from(size - self.widget.allocated_height()) * 0.5,
            );
            self.widget.draw(&cr);
            surface.set_device_scale(1., 1.);
        }
        self.lifted.set(true);
        self.widget.queue_draw();
        Some(Lift {
            icon: self.clone(),
            surface,
            origin: (0, 0),
            x: 0.,
            y: 0.,
            size: 0.,
        })
    }

    fn app_art(&self, pixels: i32) -> Option<gdk_pixbuf::Pixbuf> {
        let image = self.widget.downcast_ref::<gtk::Image>()?;
        let icon = match image.storage_type() {
            gtk::ImageType::Gicon => image.gicon().0,
            gtk::ImageType::IconName => gio::ThemedIcon::new(&image.icon_name()?).upcast(),
            _ => return None,
        };
        gtk::IconTheme::default()?
            .lookup_by_gicon(&icon, pixels, gtk::IconLookupFlags::FORCE_SIZE)?
            .load_symbolic_for_context(&image.style_context())
            .ok()
            .map(|(pixbuf, _)| pixbuf)
    }
}

pub(super) struct Lift {
    pub icon: Icon,
    surface: cairo::ImageSurface,
    pub origin: (i32, i32),
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

impl Lift {
    pub fn damage(&self, canvas: &gtk::DrawingArea) {
        let side = self.size.ceil() as i32 + 6;
        canvas.queue_draw_area(
            self.x.floor() as i32 - 2,
            self.y.floor() as i32 - 2,
            side,
            side,
        );
    }

    pub fn draw(&self, cr: &cairo::Context) -> Result<(), cairo::Error> {
        cr.save()?;
        cr.translate(self.x, self.y);
        let contrast = crate::accessibility::high_contrast();
        if contrast {
            // Keep the same solid dark backing over pale wallpaper and
            // maximized documents as the high-contrast Dock itself.
            crate::ui::preferences::rounded(
                cr,
                -2.,
                -2.,
                self.size + 4.,
                self.size + 4.,
                self.size * 0.24,
            );
            cr.set_source_rgb(0.067, 0.086, 0.129);
            cr.fill()?;
        }
        let ratio = self.size / f64::from(self.surface.width());
        cr.scale(ratio, ratio);
        if !contrast {
            // A narrow contact shadow keeps white glyphs legible as they
            // cross the inner edge without tinting the application artwork.
            cr.set_source_rgba(0.02, 0.03, 0.06, 0.58);
            cr.mask_surface(&self.surface, 0., 1.35 / ratio)?;
        }
        cr.set_source_surface(&self.surface, 0., 0.)?;
        cr.source().set_filter(cairo::Filter::Bilinear);
        cr.paint()?;
        cr.restore()
    }
}

impl Drop for Lift {
    fn drop(&mut self) {
        self.icon.lifted.set(false);
        self.icon.widget.queue_draw();
    }
}
