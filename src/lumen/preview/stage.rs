//! An image widget with a natural size would force the sidebar wider than
//! the user's divider. Draw into the available width instead. No thumbnail
//! or decoded frame is written to disk.
use super::decode::Pixels;
use crate::{locale::tr, ui};
use gdk::prelude::GdkContextExt;
use gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::prelude::*;
use std::{cell::RefCell, rc::Rc};

pub(super) struct Poster {
    pub area: gtk::DrawingArea,
    frame: Rc<RefCell<Pixbuf>>,
}

pub(crate) fn pixbuf(pixels: Pixels) -> Pixbuf {
    let bytes = glib::Bytes::from_owned(pixels.data);
    Pixbuf::from_bytes(
        &bytes,
        Colorspace::Rgb,
        pixels.channels == 4,
        8,
        pixels.width,
        pixels.height,
        pixels.width * pixels.channels,
    )
}

impl Poster {
    pub fn new(pixels: Pixels) -> Self {
        let ratio = f64::from(pixels.height) / f64::from(pixels.width);
        let frame = Rc::new(RefCell::new(pixbuf(pixels)));
        let area = gtk::DrawingArea::new();
        area.set_widget_name("lumen-preview-image");
        // A brand new DrawingArea has no natural height. Guarantee the
        // first frame is visible, including inside a scrolled preview.
        area.set_height_request(160);
        area.connect_size_allocate(move |area, allocation| {
            let height = (f64::from(allocation.width()) * ratio)
                .round()
                .clamp(120., 380.) as i32;
            if area.height_request() != height {
                // GTK can discard size invalidations during allocation.
                // Ask for the adjusted height after finishing this layout.
                glib::idle_add_local_once(glib::clone!(@weak area => move || {
                    if area.is_mapped() && area.allocated_width() > 1 {
                        let measured = (f64::from(area.allocated_width()) * ratio).round().clamp(120.,380.) as i32;
                        if area.height_request() != measured { area.set_height_request(measured); }
                    }
                }));
            }
        });
        area.connect_draw(glib::clone!(@strong frame => move |area, cr| {
            let (w, h) = backdrop(area, cr);
            let frame = frame.borrow();
            let (iw, ih) = (f64::from(frame.width()), f64::from(frame.height()));
            let scale = (w / iw).min(h / ih);
            cr.translate((w - iw * scale) * 0.5, (h - ih * scale) * 0.5);
            cr.scale(scale, scale);
            cr.set_source_pixbuf(&frame, 0., 0.);
            let _ = cr.paint();
            glib::Propagation::Proceed
        }));
        Self { area, frame }
    }

    pub fn set(&self, pixels: Pixels) {
        self.frame.replace(pixbuf(pixels));
        self.area.queue_draw();
    }

    pub fn thumbnail(&self) -> Pixbuf {
        self.frame.borrow().clone()
    }
}

fn backdrop(area: &gtk::DrawingArea, cr: &cairo::Context) -> (f64, f64) {
    use std::f64::consts::FRAC_PI_2;
    let w = f64::from(area.allocated_width());
    let h = f64::from(area.allocated_height());
    let r = 10f64.min(w / 2.).min(h / 2.);
    for (x, y, angle) in [
        (w - r, r, -1.),
        (w - r, h - r, 0.),
        (r, h - r, 1.),
        (r, r, 2.),
    ] {
        cr.arc(x, y, r, angle * FRAC_PI_2, (angle + 1.) * FRAC_PI_2);
    }
    cr.clip();
    cr.set_source_rgb(0.055, 0.067, 0.097);
    let _ = cr.paint();
    (w, h)
}

pub(super) fn waveform(peaks: Vec<f64>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_widget_name("lumen-preview-wave");
    area.set_height_request(132);
    area.set_tooltip_text(Some(tr("Audio levels in the first 20 seconds")));
    area.connect_draw(move |area, cr| {
        let (w, h) = backdrop(area, cr);
        let step = (w - 24.) / peaks.len().max(1) as f64;
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_width(step * 0.58);
        cr.set_source_rgb(1., 0.7, 0.55);
        for (i, peak) in peaks.iter().enumerate() {
            let x = 12. + (i as f64 + 0.5) * step;
            let level = 1. + peak * (h * 0.4);
            cr.move_to(x, h * 0.5 - level);
            cr.line_to(x, h * 0.5 + level);
        }
        let _ = cr.stroke();
        glib::Propagation::Proceed
    });
    area
}

pub(super) fn text(body: &str) -> gtk::ScrolledWindow {
    let view = gtk::TextView::new();
    ui::accessible_name(&view, tr("File Preview"));
    view.set_widget_name("lumen-preview-text");
    view.set_editable(false);
    view.set_monospace(true);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_left_margin(12);
    view.set_right_margin(12);
    view.set_top_margin(12);
    view.set_bottom_margin(12);
    if let Some(buffer) = view.buffer() {
        buffer.set_text(body);
    }
    let scroll = ui::scroll(&view);
    // A CSV row or a single long token can give GtkTextView a large
    // unwrapped requisition, even in WordChar mode. Constrain it here so
    // wrapping uses the space already allocated to the preview.
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_width(false);
    scroll.set_min_content_height(272);
    scroll.style_context().add_class("lumen-preview-source");
    scroll
}
