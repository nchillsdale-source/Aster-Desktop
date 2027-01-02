//! File edits opt in to the original image. Screenshots are already in memory.
//! Both use the same tools and keep the file untouched until confirmation.
use super::{
    file,
    plan::{Image, Mark, Plan, Point, Rect, Stroke, Tool, FAILED},
    *,
};
use crate::lumen::{operations::Stamp, settings};
mod color;
mod export;
mod selection;
mod toolbar;
use gtk::ResponseType as Response;
use std::path::PathBuf;
use toolbar::action;

const SELECT_KEYS: &str = "Arrows move. Shift resizes. Ctrl+A selects all. Enter confirms.";

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Pan,
    Draw,
    Crop,
    Highlight,
    Redact,
    Text,
}

impl Mode {
    fn selecting(self) -> bool {
        !matches!(self, Self::Pan | Self::Draw)
    }
}

/// Only an ordinary file carries a replacement stamp. A still extracted
/// from a phone photo and a screen capture always need a new file.
pub(super) enum Origin {
    File(Option<Stamp>),
    Capture(Rc<Cell<Option<PathBuf>>>),
    Attachment(Rc<Cell<Option<Pixbuf>>>),
}

pub(super) struct Editor {
    window: glib::WeakRef<gtk::Window>,
    canvas: Rc<Canvas>,
    path: PathBuf,
    origin: Origin,
    source: Image,
    plan: RefCell<Plan>,
    mode: Cell<Mode>,
    tool: Cell<Tool>,
    pointer: Cell<Option<Point>>,
    pending: RefCell<Option<Stroke>>,
    selection: Cell<Option<Rect>>,
    highlight: Cell<studio::Highlight>,
    language: Cell<studio::Language>,
    return_to: glib::WeakRef<gtk::Button>,
    hint: gtk::Label,
    controls: gtk::Stack,
    resolution: gtk::Label,
    color: Cell<color::Rgb>,
    width: gtk::SpinButton,
    undo: gtk::Button,
    reset: gtk::Button,
    save: gtk::Button,
    copy: gtk::Button,
    busy: Cell<bool>,
    token: Cancel,
}

pub(super) fn offer(
    window: &gtk::Window,
    tools: &gtk::Box,
    body: &gtk::Box,
    canvas: &Rc<Canvas>,
    resolution: &gtk::Label,
    source: &Still,
    preview: &Cancel,
) {
    if source.pdf || !settings::options().edit_images {
        return;
    }
    let Some((path, stamp)) = source.editable.clone() else {
        let label = ui::label(tr("Read-only"), "caption");
        label.set_tooltip_text(Some(tr("Editing supports still PNG and JPEG images.")));
        tools.add(&label);
        return;
    };
    let edit = action("edit", "Edit", None);
    edit.set_tooltip_text(Some(tr("Rotate, flip, crop or draw on this image")));
    tools.add(&edit);
    let file = source.file.clone();
    let token = Cancel::default();
    window.connect_destroy(glib::clone!(@strong token => move |_| token.stop()));
    edit.connect_clicked(glib::clone!(@weak window, @weak tools, @weak body, @weak canvas, @weak resolution,
        @strong preview => move |edit| {
            if !edit.is_sensitive() || !edit.is_visible() {return;}
            preview.stop();
            edit.set_sensitive(false);
            resolution.set_text(tr("Loading original…"));
            let previous_hint = resolution.tooltip_text();
            resolution.set_tooltip_text(None);
            let original = file.clone();
            let worker = token.clone();
            glib::spawn_future_local(glib::clone!(@weak edit, @weak window, @weak tools, @weak body, @weak canvas,
                @weak resolution, @strong token, @strong path => async move {
                let result = gio::spawn_blocking(move || file::load(&original, stamp, &worker))
                    .await.unwrap_or(Err(FAILED)).and_then(|loaded| {
                        let frame = Raster::new(&loaded.display.pixbuf()).ok_or(FAILED)?;
                        Ok((loaded.source, frame, Origin::File(loaded.replace)))
                    });
                if token.stopped() { return; }
                match result {
                    Ok((source, frame, origin)) => {
                        canvas.frame.replace(Some(frame));
                        let editor = Editor::new(&window, &canvas, &resolution, path, origin, source, token);
                        edit.hide();
                        editor.install(&window, &tools, &body);
                    }
                    Err(error) => {
                        edit.set_sensitive(true);
                        resolution.set_tooltip_text(previous_hint.as_deref());
                        if let Some(frame) = canvas.frame.borrow().as_ref() {
                            resolution.set_text(&format!("{} × {} px", frame.width, frame.height));
                        } else {
                            resolution.set_text(tr("Thumbnail only"));
                        }
                        alert(&window, error);
                    }
                }
            }));
        }));
}

fn alert(window: &gtk::Window, error: &str) {
    let dialog = view::dialog(
        window,
        tr("Image Editor"),
        "dialog-warning-symbolic",
        (410, 140),
        &[(tr("Close"), Response::Close)],
    );
    dialog.set_widget_name("lumen-image-error");
    dialog
        .content_area()
        .add(&ui::paragraph(tr(error), "warning"));
    dialog.connect_response(|dialog, _| dialog.close());
    dialog.show_all();
}

impl Editor {
    pub(super) fn install(self: Rc<Self>, window: &gtk::Window, tools: &gtk::Box, body: &gtk::Box) {
        if !self.attachment() {
            tools.add(&self.copy);
            self.copy.show();
        }
        if !self.still_copy() {
            tools.add(&self.save);
            self.save.show();
        }
        if self.capture() {
            screenshot::arrange(window, body, tools, &self.controls, &self.resolution);
            body.add(&self.hint);
            body.reorder_child(&self.hint, 1);
        } else {
            body.add(&self.controls);
            body.reorder_child(&self.controls, 1);
        }
        self.controls.show_all();
        self.canvas.editor.replace(Rc::downgrade(&self));
        self.canvas
            .area
            .connect_has_focus_notify(|area| area.queue_draw());
        self.update(true);
        self.controls.child_focus(gtk::DirectionType::TabForward);
        if !self.capture() {
            self.guard_parent(window);
        }
        window.connect_delete_event(move |_, _| self.on_close());
    }

    fn update(&self, fit: bool) {
        let plan = self.plan.borrow();
        let region = plan.region;
        let selecting = self.mode.get().selecting();
        let (w, h) = self
            .selection
            .get()
            .map(|r| (r.width, r.height))
            .unwrap_or((region.width, region.height));
        let changed = plan.changed();
        let mut size = format!("{}{} × {} px", if changed { "• " } else { "" }, w, h);
        if self.still_copy() {
            size.push_str(" · ");
            size.push_str(tr("Still photo"));
        }
        if plan.redacted() {
            size.push_str(" · ");
            size.push_str(tr("Redacted"));
        }
        self.resolution.set_text(&size);
        self.resolution.set_tooltip_text(Some(&size));
        if let Some(rect) = self.selection.get() {
            if let Some(info) = self.canvas.area.accessible() {
                info.set_description(&format!(
                    "{} {} px, {} {} px, {}. {}",
                    tr("Left"),
                    rect.x,
                    tr("Top"),
                    rect.y,
                    size,
                    tr(SELECT_KEYS),
                ));
            }
        }
        self.save
            .set_sensitive((changed || self.capture()) && !selecting);
        self.copy.set_sensitive(!selecting);
        self.undo.set_sensitive(plan.can_undo());
        self.reset.set_sensitive(changed);
        if fit {
            self.canvas.zoom(1.);
        }
        self.canvas.area.queue_draw();
    }

    fn mode(&self, mode: Mode) {
        self.pending.take();
        self.pointer.set(None);
        self.mode.set(mode);
        let (page, hint) = match mode {
            Mode::Draw => (
                "draw",
                "Drag on the image to draw. Choose Done to pan again.",
            ),
            Mode::Pan => ("pan", "Scroll to zoom. Drag to pan. Press Esc to return."),
            Mode::Crop => (
                "crop",
                "Drag to select a crop or use Set Bounds for exact pixels.",
            ),
            Mode::Highlight => ("highlight", "Drag to highlight. Text stays readable. Use Redact to hide it."),
            Mode::Redact => ("redact", "Drag over private details. Apply Redaction replaces these pixels with solid black in copies."),
            Mode::Text => ("text", "Drag to select a text block or read the whole image. Recognition runs on this device."),
        };
        self.controls.set_visible_child_name(page);
        let selecting = mode.selecting();
        if self.capture() {
            self.hint.set_visible(selecting);
            if selecting {
                self.hint
                    .set_text(&format!("{} {}", tr(hint), tr(SELECT_KEYS)));
            }
        }
        // A tooltip over the photo can hide the exact spot being marked.
        self.canvas
            .area
            .set_tooltip_text((mode == Mode::Pan).then(|| tr(hint)));
        if let Some(window) = self.canvas.area.window() {
            let cursor = match mode {
                Mode::Pan => None,
                _ => gdk::Cursor::from_name(&window.display(), "crosshair"),
            };
            window.set_cursor(cursor.as_ref());
        }
        ui::accessible_name(&self.canvas.area, tr(hint));
        if !selecting {
            if let Some(info) = self.canvas.area.accessible() {
                info.set_description("");
            }
        }
        self.selection.set(selecting.then(|| {
            let r = self.plan.borrow().region;
            let (mx, my) = match mode {
                Mode::Text => (0, 0),
                Mode::Highlight | Mode::Redact => (r.width / 4, r.height * 2 / 5),
                _ => (r.width / 10, r.height / 10),
            };
            Rect {
                x: mx,
                y: my,
                width: r.width - 2 * mx,
                height: r.height - 2 * my,
            }
        }));
        self.canvas.area.set_can_focus(selecting);
        if selecting {
            self.canvas.area.grab_focus();
        } else if let Some(button) = self.return_to.upgrade().filter(|_| mode == Mode::Pan) {
            button.grab_focus();
            self.return_to.set(None);
        } else {
            self.controls.child_focus(gtk::DirectionType::TabForward);
        }
        self.update(selecting);
    }

    fn undo(&self) {
        if self.mode.get().selecting() {
            self.mode(Mode::Pan);
            return;
        }
        let mut plan = self.plan.borrow_mut();
        let before = plan.region;
        if self.pending.take().is_none() {
            plan.undo();
        }
        let fit = plan.region != before;
        drop(plan);
        self.update(fit);
    }

    pub fn key(self: &Rc<Self>, event: &gdk::EventKey) -> Option<glib::Propagation> {
        use gdk::ModifierType as M;
        if self.busy.get() {
            return Some(glib::Propagation::Stop);
        }
        let modifiers = event.state() & (gtk::accelerator_get_default_mod_mask() | M::MOD4_MASK);
        let controls = modifiers == M::CONTROL_MASK;
        let focus = self
            .window
            .upgrade()
            .and_then(|window| window.focused_widget());
        let entry = focus.is_some_and(|w| w.is::<gtk::Entry>());
        if self.mode.get().selecting()
            && self.canvas.area.has_focus()
            && self.selection_key(event.keyval(), modifiers)
        {
            return Some(glib::Propagation::Stop);
        }
        match event.keyval().to_lower() {
            key::Escape if self.mode.get() != Mode::Pan => self.mode(Mode::Pan),
            key::s if controls => self.save(false),
            key::s if modifiers == M::CONTROL_MASK | M::SHIFT_MASK => self.save(true),
            // Copying a selected value in the width field must never send
            // the entire screenshot to the clipboard.
            key::c if controls && self.capture() && !entry => self.copy_to_clipboard(),
            // The brush width can retain focus during a canvas gesture.
            // Ctrl+Z still belongs to the image, as it does on the Undo button.
            key::z if controls => self.undo(),
            _ if entry && event.keyval() != key::Escape => return Some(glib::Propagation::Proceed),
            _ => return None,
        }
        Some(glib::Propagation::Stop)
    }

    fn bounds(self: &Rc<Self>) {
        let Some(parent) = self.window.upgrade() else {
            return;
        };
        let Some(rect) = self.selection.get() else {
            return;
        };
        let region = self.plan.borrow().region;
        let dialog = view::dialog(
            &parent,
            tr(if self.mode.get() == Mode::Crop {
                "Crop Bounds"
            } else {
                "Selection Bounds"
            }),
            "image-x-generic-symbolic",
            (380, 290),
            &[
                (tr("Cancel"), Response::Cancel),
                (tr("Set Bounds"), Response::Accept),
            ],
        );
        dialog.set_widget_name("lumen-image-crop-bounds");
        dialog.content_area().set_spacing(8);
        let field = |id: &str, title: &str, min: i32, max: i32, value: i32| {
            let row = ui::hbox(10);
            let input = gtk::SpinButton::with_range(min as f64, max as f64, 1.);
            input.set_numeric(true);
            input.set_alignment(0.5);
            input.set_value(value as f64);
            input.set_widget_name(&format!("lumen-image-{id}"));
            input.set_height_request(40);
            ui::accessible_name(&input, tr(title));
            row.pack_start(&ui::label(tr(title), "caption"), true, true, 0);
            row.add(&input);
            row.add(&ui::label("px", "caption"));
            dialog.content_area().add(&row);
            input
        };
        let x = field("x", "Left", 0, region.width - 1, rect.x);
        let y = field("y", "Top", 0, region.height - 1, rect.y);
        let w = field("w", "Width", 1, region.width - rect.x, rect.width);
        let h = field("h", "Height", 1, region.height - rect.y, rect.height);
        for (start, size, total) in [(&x, &w, region.width), (&y, &h, region.height)] {
            start.connect_value_changed(
                glib::clone!(@weak size => move |s| size.set_range(1., total as f64 - s.value())),
            );
        }
        dialog.connect_response(
            glib::clone!(@weak self as editor => move |dialog,response| {
                if response == Response::Accept {
                    for field in [&x,&y,&w,&h] { field.update(); }
                    editor.selection.set(Some(Rect { x:x.value_as_int(), y:y.value_as_int(),
                        width:w.value_as_int(), height:h.value_as_int() }));
                    editor.update(false);
                }
                dialog.close();
                editor.canvas.area.grab_focus();
            }),
        );
        dialog.show_all();
    }

    // The window manager can request that the browser close even with a
    // modal editor on top. A destroy-with-parent close bypasses the child's
    // own delete-event, so protect the parent for this editor's lifetime.
    fn guard_parent(self: &Rc<Self>, window: &gtk::Window) {
        let Some(parent) = window.transient_for() else {
            return;
        };
        let guard = parent.connect_delete_event(glib::clone!(@weak self as editor =>
            @default-return glib::Propagation::Proceed, move |_, _| editor.on_close()));
        let handler = Cell::new(Some(guard));
        window.connect_destroy(glib::clone!(@weak parent => move |_| {
            if let Some(id) = handler.take() { parent.disconnect(id); }
        }));
    }

    fn on_close(self: &Rc<Self>) -> glib::Propagation {
        if self.busy.get() {
            return glib::Propagation::Stop;
        }
        self.finish();
        if !self.plan.borrow().changed() {
            return glib::Propagation::Proceed;
        }
        let Some(parent) = self.window.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let dialog = view::dialog(
            &parent,
            tr("Discard Changes?"),
            "dialog-warning-symbolic",
            (400, 135),
            &[
                (tr("Keep Editing"), Response::Cancel),
                (tr("Discard"), Response::Accept),
            ],
        );
        dialog.set_widget_name("lumen-image-discard");
        dialog.content_area().add(&ui::paragraph(
            tr("Closing this preview will discard your unsaved edits."),
            "caption",
        ));
        dialog.set_default_response(Response::Cancel);
        self.busy.set(true);
        dialog.connect_response(
            glib::clone!(@weak self as editor => move |dialog,response| {
                dialog.close();
                editor.busy.set(false);
                if response == Response::Accept {
                    editor.plan.replace(Plan::new(&editor.source));
                    if let Some(parent) = editor.window.upgrade() { parent.close(); }
                }
            }),
        );
        dialog.show_all();
        glib::Propagation::Stop
    }

    fn capture(&self) -> bool {
        !matches!(self.origin, Origin::File(_))
    }

    fn attachment(&self) -> bool {
        matches!(self.origin, Origin::Attachment(_))
    }

    fn still_copy(&self) -> bool {
        matches!(self.origin, Origin::File(None))
    }

    /// The inverse of the exact paint transform, including letterboxing
    /// and any pan offset. A stroke started in the gutter is ignored.
    fn point(&self, p: Point, clamp: bool) -> Option<Point> {
        let r = self.plan.borrow().region;
        let (x, y, scale) = self.canvas.viewport(r.width as f64, r.height as f64);
        let (px, py) = ((p.0 - x) / scale, (p.1 - y) / scale);
        if !clamp && (px < 0. || py < 0. || px >= r.width as f64 || py >= r.height as f64) {
            return None;
        }
        Some((px.clamp(0., r.width as f64), py.clamp(0., r.height as f64)))
    }

    // Invalidate just the old and new brush outlines as the pointer moves.
    // The outline is a canvas aid, never part of the undo history or export.
    fn hover(&self, point: Option<Point>) {
        if self.mode.get() != Mode::Draw || self.busy.get() || self.pending.borrow().is_some() {
            return;
        }
        let previous = self.pointer.replace(point);
        if previous == point {
            return;
        }
        let region = self.plan.borrow().region;
        let (_, _, scale) = self
            .canvas
            .viewport(region.width.into(), region.height.into());
        let radius = self.width.value() * scale / 2.;
        if radius < 4. {
            return;
        }
        let pad = radius.ceil() as i32 + 3;
        for (x, y) in [previous, point].into_iter().flatten() {
            self.canvas
                .area
                .queue_draw_area(x as i32 - pad, y as i32 - pad, 2 * pad, 2 * pad);
        }
    }

    pub fn begin(&self, start: Point) {
        if self.busy.get() || self.mode.get() != Mode::Draw {
            return;
        }
        self.hover(None);
        let Some(point) = self.point(start, false) else {
            return;
        };
        self.width.update();
        self.pending.replace(Some(Stroke {
            tool: self.tool.get(),
            points: vec![self.plan.borrow().region.source(point)],
            width: self.width.value(),
            color: self.color.get().channels(),
        }));
        self.canvas.area.queue_draw();
    }

    pub fn drag(&self, start: Point, end: Point) -> bool {
        if self.busy.get() {
            return true;
        }
        if self.mode.get() == Mode::Pan {
            return false;
        }
        let Some(start) = self.point(start, false) else {
            return true;
        };
        let Some(end) = self.point(end, true) else {
            return true;
        };
        if self.mode.get().selecting() {
            self.selection.set(Some(Rect::between(start, end)));
            self.canvas.area.grab_focus();
            self.update(false);
        } else if let Some(stroke) = self.pending.borrow_mut().as_mut() {
            let point = self.plan.borrow().region.source(end);
            stroke.extend(point);
            self.canvas.area.queue_draw();
        }
        true
    }

    pub fn finish(&self) {
        if let Some(stroke) = self.pending.take() {
            self.plan.borrow_mut().ink(stroke);
            self.update(false);
        }
    }

    pub fn draw(&self, cr: &cairo::Context, frame: &Raster) {
        let plan = self.plan.borrow();
        let region = plan.region;
        let (w, h) = (region.width as f64, region.height as f64);
        let (x, y, scale) = self.canvas.viewport(w, h);
        cr.translate(x, y);
        cr.scale(scale, scale);
        cr.rectangle(0., 0., w, h);
        cr.clip();
        let _ = cr.save();
        region.transform(cr);
        let _ = cr.save();
        cr.scale(
            self.source.width as f64 / frame.width,
            self.source.height as f64 / frame.height,
        );
        if cr.set_source_surface(&frame.surface, 0., 0.).is_ok() {
            cr.source().set_extend(cairo::Extend::Pad);
            let _ = cr.paint();
        }
        let _ = cr.restore();
        let _ = plan.draw(cr);
        if let Some(stroke) = self.pending.borrow().as_ref() {
            let _ = stroke.draw(cr);
        }
        let _ = cr.restore();
        if let Some((px, py)) = self.pointer.get().and_then(|p| self.point(p, false)) {
            let radius = self.width.value() / 2.;
            if radius * scale >= 4. {
                cr.arc(px, py, radius, 0., std::f64::consts::TAU);
                cr.set_source_rgba(0., 0., 0., 0.85);
                cr.set_line_width(3. / scale);
                let _ = cr.stroke_preserve();
                cr.set_source_rgb(1., 1., 1.);
                cr.set_line_width(1. / scale);
                let _ = cr.stroke();
            }
        }
        if let Some(rect) = self.selection.get() {
            let bounds = || {
                cr.rectangle(
                    rect.x as f64,
                    rect.y as f64,
                    rect.width as f64,
                    rect.height as f64,
                )
            };
            if let Some(mark) = self.mark() {
                let _ = mark.paint(cr, rect);
            } else {
                cr.rectangle(0., 0., w, h);
                bounds();
                cr.set_fill_rule(cairo::FillRule::EvenOdd);
                cr.set_source_rgba(0., 0., 0., 0.64);
                let _ = cr.fill();
            }
            bounds();
            cr.set_source_rgb(0., 0., 0.);
            cr.set_line_width(4. / scale);
            let _ = cr.stroke_preserve();
            if self.canvas.area.has_focus() {
                cr.set_source_rgb(1., 0.75, 0.57);
            } else {
                cr.set_source_rgb(1., 1., 1.);
            }
            cr.set_line_width(2. / scale);
            let _ = cr.stroke();
        }
    }
}
