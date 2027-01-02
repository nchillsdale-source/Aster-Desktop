//! A transient image viewer belongs to one preview selection. Opening the
//! thumbnail is the only way to request a larger decode. Closing the viewer
//! releases the detail surface and never leaves a thumbnail cache behind.
use super::{decode, inspect::Still, stage, Cancel};
mod editor;
mod file;
mod plan;
mod screenshot;
mod studio;
use crate::{locale::tr, lumen::view, ui};
use gdk::{keys::constants as key, prelude::GdkPixbufExt};
use gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
pub(crate) use screenshot::{review_attachment, review_screenshot};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
pub(crate) use studio::screenshot_preferences;

pub(super) struct Detail {
    pub root: gtk::Overlay,
    source: Still,
    thumbnail: Pixbuf,
    title: String,
    window: glib::WeakRef<gtk::Window>,
    load: Cell<Cancel>,
}

impl Detail {
    pub fn new(poster: stage::Poster, source: Still, title: &str) -> Rc<Self> {
        let root = gtk::Overlay::new();
        root.add(&poster.area);
        let button = gtk::Button::new();
        button.set_widget_name("lumen-preview-expand");
        button.set_tooltip_text(Some(tr("Open Larger Preview")));
        let glyph = ui::icon("view-fullscreen-symbolic", 16);
        glyph.set_halign(gtk::Align::End);
        glyph.set_valign(gtk::Align::End);
        button.add(&glyph);
        root.add_overlay(&button);
        let viewer = Rc::new(Self {
            root,
            thumbnail: poster.thumbnail(),
            source,
            title: title.to_owned(),
            window: glib::WeakRef::new(),
            load: Cell::default(),
        });
        button.connect_clicked(glib::clone!(@weak viewer => move |button| {
            if button.is_mapped() { viewer.open(); }
        }));
        viewer
    }

    fn open(&self) {
        if let Some(window) = self.window.upgrade().filter(|w| w.is_visible()) {
            window.present();
            return;
        }
        let Some(parent) = self
            .root
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
        else {
            return;
        };
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        // size() excludes shadows and the title bar. Reusing allocated
        // dimensions here adds an extra decoration on every larger preview.
        let (width, height) = parent.size();
        view::modal(
            &window,
            &parent,
            &self.title,
            if self.source.pdf {
                "x-office-document-symbolic"
            } else {
                "image-x-generic-symbolic"
            },
            (width.clamp(530, 1520), height.clamp(380, 1040)),
        );
        window.set_title(&format!("{} — Lumen", self.title));
        let Viewer {
            body,
            tools,
            resolution,
            view,
        } = Viewer::new(&window, &self.thumbnail);
        let token = Cancel::default();
        editor::offer(
            &window,
            &tools,
            &body,
            &view,
            &resolution,
            &self.source,
            &token,
        );
        self.window.set(Some(&window));
        self.load.replace(token.clone()).stop();
        window.connect_destroy(glib::clone!(@strong token => move |_| token.stop()));
        window.show_all();
        window.present();

        // The embedded thumbnail already contains all available pixels
        // when a raster is smaller than the sidebar decode limit.
        if !self.source.pdf && self.thumbnail.width().max(self.thumbnail.height()) < 640 {
            resolution.set_text(&dimensions(&self.thumbnail));
            return;
        }
        let source = self.source.clone();
        let view = Rc::downgrade(&view);
        let resolution = resolution.downgrade();
        glib::MainContext::default().spawn_local(async move {
            let check = token.clone();
            let result =
                gio::spawn_blocking(move || decode::detail(&source.file, source.pdf, &check)).await;
            if token.stopped() {
                return;
            }
            let (Some(view), Some(resolution)) = (view.upgrade(), resolution.upgrade()) else {
                return;
            };
            if let Ok(Ok(pixels)) = result {
                let frame = stage::pixbuf(pixels);
                if let Some(raster) = Raster::new(&frame) {
                    resolution.set_text(&dimensions(&frame));
                    view.frame.replace(Some(raster));
                    view.area.queue_draw();
                    return;
                }
            }
            resolution.set_text(tr("Thumbnail only"));
        });
    }
}

/// Both an opened picture and a fresh screenshot share the same zoom,
/// pan, keyboard and editing paths. Only the picture uses a file decoder.
struct Viewer {
    body: gtk::Box,
    tools: gtk::Box,
    resolution: gtk::Label,
    view: Rc<Canvas>,
}

impl Viewer {
    fn new(window: &gtk::Window, initial: &Pixbuf) -> Self {
        window.set_widget_name("lumen-detail");
        let body = ui::vbox(0);
        let tools = ui::hbox(6);
        tools.style_context().add_class("lumen-detail-tools");
        let resolution = ui::short(tr("Loading detail…"), "caption", 30);
        resolution.set_widget_name("lumen-detail-size");
        resolution.set_tooltip_text(Some(tr(
            "Preview pixels, limited to 2048 on the longest side",
        )));
        tools.pack_start(&resolution, true, true, 0);
        let view = Canvas::new(initial);
        // Keep the image dimensions readable even with large text and
        // longer translations. The percentage itself is a Fit target.
        let fit = gtk::Button::new();
        fit.style_context().add_class("secondary");
        let fit_contents = ui::hbox(5);
        let caption = ui::label(tr("Fit"), "caption");
        let symbol = ui::icon("zoom-fit-best-symbolic", 16);
        for widget in [caption.upcast_ref::<gtk::Widget>(), symbol.upcast_ref()] {
            widget.set_no_show_all(true);
            fit_contents.add(widget);
        }
        tools.connect_size_allocate(glib::clone!(@weak caption, @weak symbol => move |_, size| {
            caption.set_visible(size.width() >= 660);
            symbol.set_visible(size.width() < 660);
        }));
        fit_contents.add(&view.zoom_label);
        fit.add(&fit_contents);
        fit.set_widget_name("lumen-detail-fit");
        ui::accessible_name(&fit, tr("Fit to Window (0)"));
        fit.set_tooltip_text(Some(tr("Fit to Window (0)")));
        fit.connect_clicked(glib::clone!(@weak view => move |_| view.zoom(1.)));
        tools.add(&view.out);
        tools.add(&fit);
        tools.add(&view.into);
        body.add(&tools);
        body.pack_start(&view.area, true, true, 0);
        window.add(&body);
        window.connect_key_press_event(glib::clone!(@strong view => move |window, event| {
            if let Some(result) = view.editor.borrow().upgrade().and_then(|editor| editor.key(event)) {
                return result;
            }
            match event.keyval() {
                key::Escape => window.close(),
                key::plus | key::equal | key::KP_Add => view.zoom(view.factor.get() * 1.5),
                key::minus | key::KP_Subtract => view.zoom(view.factor.get() / 1.5),
                key::_0 | key::KP_0 => view.zoom(1.),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }));
        Self {
            body,
            tools,
            resolution,
            view,
        }
    }
}

impl Drop for Detail {
    fn drop(&mut self) {
        self.load.take().stop();
        if let Some(window) = self.window.upgrade().filter(|w| w.is_visible()) {
            window.close();
        }
    }
}

fn dimensions(frame: &Pixbuf) -> String {
    format!("{} × {} px", frame.width(), frame.height())
}

struct Raster {
    surface: cairo::Surface,
    width: f64,
    height: f64,
}

impl Raster {
    fn new(frame: &Pixbuf) -> Option<Self> {
        Some(Self {
            surface: frame.create_surface(1, None::<&gdk::Window>)?,
            width: frame.width().into(),
            height: frame.height().into(),
        })
    }
}

/// Keep the drawing area the size of the viewport. Moving a magnified
/// image changes a Cairo transform, never the size of its backing bitmap.
struct Canvas {
    area: gtk::DrawingArea,
    frame: RefCell<Option<Raster>>,
    factor: Cell<f64>,
    offset: Cell<(f64, f64)>,
    zoom_label: gtk::Label,
    out: gtk::Button,
    into: gtk::Button,
    editor: RefCell<std::rc::Weak<editor::Editor>>,
}

impl Canvas {
    fn new(thumbnail: &Pixbuf) -> Rc<Self> {
        let view = Rc::new(Self {
            area: gtk::DrawingArea::new(),
            frame: RefCell::new(Raster::new(thumbnail)),
            factor: Cell::new(1.),
            offset: Cell::new((0., 0.)),
            zoom_label: ui::label("", "caption"),
            out: ui::icon_button("zoom-out-symbolic", tr("Zoom Out (−)")),
            into: ui::icon_button("zoom-in-symbolic", tr("Zoom In (+)")),
            editor: RefCell::default(),
        });
        view.area.set_widget_name("lumen-detail-image");
        view.area.set_tooltip_text(Some(tr(
            "Scroll to zoom. Drag to pan. Press Esc to return.",
        )));
        view.zoom_label.set_widget_name("lumen-detail-zoom");
        view.zoom_label
            .set_tooltip_text(Some(tr("Magnification relative to Fit")));
        view.zoom_label.set_width_chars(4);
        view.zoom_label.set_xalign(0.5);
        view.out.set_widget_name("lumen-detail-minus");
        view.into.set_widget_name("lumen-detail-plus");
        view.out.connect_clicked(
            glib::clone!(@weak view => move |_| view.zoom(view.factor.get() / 1.5)),
        );
        view.into.connect_clicked(
            glib::clone!(@weak view => move |_| view.zoom(view.factor.get() * 1.5)),
        );
        view.area
            .add_events(gdk::EventMask::SCROLL_MASK | gdk::EventMask::SMOOTH_SCROLL_MASK);
        view.area.connect_scroll_event(
            glib::clone!(@weak view => @default-return glib::Propagation::Proceed, move |_, event| {
                let steps = match event.direction() {
                    gdk::ScrollDirection::Up => 1.,
                    gdk::ScrollDirection::Down => -1.,
                    _ => -event.delta().1.clamp(-1., 1.),
                };
                view.zoom(view.factor.get() * 1.25f64.powf(steps));
                glib::Propagation::Stop
            }),
        );
        let drag = gtk::GestureDrag::new(&view.area);
        let origin = Rc::new(Cell::new((0., 0.)));
        drag.connect_drag_begin(glib::clone!(@weak view, @strong origin => move |_, x, y| {
            origin.set(view.offset.get());
            if let Some(editor) = view.editor.borrow().upgrade() { editor.begin((x,y)); };
        }));
        drag.connect_drag_update(glib::clone!(@weak view => move |gesture, dx, dy| {
            if let (Some(editor), Some((x,y))) = (view.editor.borrow().upgrade(), gesture.start_point()) {
                if editor.drag((x,y), (x+dx, y+dy)) {return;}
            }
            let (x,y) = origin.get();
            view.offset.set((x+dx,y+dy));
            view.area.queue_draw();
        }));
        drag.connect_drag_end(glib::clone!(@weak view => move |_,_,_| {
            if let Some(editor) = view.editor.borrow().upgrade() { editor.finish(); };
        }));
        // GTK 3 removes an event controller's handlers when the final
        // gesture reference is dropped. Do this *during* destroy, before
        // GLib starts tearing down the same widget's signal handler list.
        let gesture = Cell::new(Some(drag));
        view.area.connect_destroy(move |_| drop(gesture.take()));
        view.area.connect_draw(
            glib::clone!(@weak view => @default-return glib::Propagation::Proceed, move |_, cr| {
                view.draw(cr);
                glib::Propagation::Proceed
            }),
        );
        view.zoom(1.);
        view
    }

    fn zoom(&self, factor: f64) {
        let factor = factor.clamp(1., 8.);
        let ratio = factor / self.factor.replace(factor);
        let (x, y) = self.offset.get();
        self.offset.set((x * ratio, y * ratio));
        self.zoom_label.set_text(&format!("{:.0}%", factor * 100.));
        self.out.set_sensitive(factor > 1.);
        self.into.set_sensitive(factor < 8.);
        self.area.queue_draw();
    }

    fn viewport(&self, width: f64, height: f64) -> (f64, f64, f64) {
        let w = f64::from(self.area.allocated_width());
        let h = f64::from(self.area.allocated_height());
        let scale = (w / width).min(h / height) * self.factor.get();
        let (x, y) = self.offset.get();
        let dx = (width * scale - w) * 0.5;
        let dy = (height * scale - h) * 0.5;
        let x = x.clamp(-dx.max(0.), dx.max(0.));
        let y = y.clamp(-dy.max(0.), dy.max(0.));
        self.offset.set((x, y));
        (x - dx, y - dy, scale)
    }

    fn draw(&self, cr: &cairo::Context) {
        cr.set_source_rgb(0.05, 0.06, 0.09);
        let _ = cr.paint();
        let borrow = self.frame.borrow();
        let Some(frame) = borrow.as_ref() else { return };
        if let Some(editor) = self.editor.borrow().upgrade() {
            let _ = cr.save();
            editor.draw(cr, frame);
            let _ = cr.restore();
            // Keep keyboard focus visible even if a zoomed selection extends
            // beyond the viewport. A dark edge works over very light photos.
            if self.area.has_focus() {
                let width = f64::from(self.area.allocated_width());
                let height = f64::from(self.area.allocated_height());
                cr.rectangle(1., 1., width - 2., height - 2.);
                cr.set_line_width(4.);
                cr.set_source_rgb(0., 0., 0.);
                let _ = cr.stroke_preserve();
                cr.set_line_width(2.);
                cr.set_source_rgb(1., 0.75, 0.57);
                let _ = cr.stroke();
            }
            return;
        }
        let (x, y, scale) = self.viewport(frame.width, frame.height);
        cr.translate(x, y);
        cr.scale(scale, scale);
        if cr.set_source_surface(&frame.surface, 0., 0.).is_ok() {
            let _ = cr.paint();
        }
    }
}
