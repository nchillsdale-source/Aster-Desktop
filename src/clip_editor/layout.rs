use crate::{locale::tr, ui};
use gdk::prelude::GdkContextExt;
use gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use std::{cell::RefCell, rc::Rc};

pub(super) struct Controls {
    pub pages: gtk::Stack,
    pub name: gtk::Label,
    pub details: gtk::Label,
    pub open: gtk::Button,
    pub scale: gtk::Scale,
    pub time: gtk::Label,
    pub start: gtk::SpinButton,
    pub end: gtk::SpinButton,
    pub mark_start: gtk::Button,
    pub mark_end: gtk::Button,
    pub reset: gtk::Button,
    pub format: gtk::ComboBoxText,
    pub audio: gtk::CheckButton,
    pub limit: gtk::Label,
    pub save: gtk::Button,
    pub cancel: gtk::Button,
    panel: gtk::Box,
    edits: gtk::Box,
    preview: gtk::DrawingArea,
    selection: gtk::DrawingArea,
    bounds: Rc<std::cell::Cell<(f64, f64)>>,
    image: Rc<RefCell<Option<Pixbuf>>>,
    placeholder: gtk::Label,
    notice: gtk::Label,
}

fn button(id: &str, label: &str) -> gtk::Button {
    let b = ui::button(tr(label), "secondary");
    b.set_widget_name(id);
    b
}

fn boundary(
    parent: &gtk::Box,
    id: &str,
    title: &str,
    mark: &str,
) -> (gtk::SpinButton, gtk::Button) {
    let col = ui::vbox(5);
    let label = ui::paragraph(tr(title), "clip-caption");
    let input = gtk::SpinButton::with_range(0., 1., 0.1);
    input.set_digits(3);
    input.set_numeric(true);
    input.set_width_chars(7);
    input.set_increments(0.1, 1.);
    input.set_widget_name(id);
    label.set_mnemonic_widget(Some(&input));
    ui::accessible_name(&input, tr(title));
    ui::preferences::scroll_page_first(&input);
    let set = button(&format!("{id}-mark"), mark);
    col.add(&label);
    col.add(&input);
    col.add(&set);
    parent.pack_start(&col, true, true, 0);
    (input, set)
}

impl Controls {
    #[cfg(test)]
    pub(super) fn has_frame(&self) -> bool {
        self.image.borrow().is_some() && self.placeholder.text().is_empty()
    }
    pub fn new(window: &gtk::Window) -> Self {
        let pages = gtk::Stack::new();
        pages.set_homogeneous(false);
        window.add(&pages);
        let main = ui::vbox(0);
        pages.add_named(&main, "edit");
        let panel = ui::vbox(10);
        panel.set_border_width(14);
        let scroll = ui::scroll(&panel);
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        main.pack_start(&scroll, true, true, 0);

        let head = ui::hbox(10);
        let file = ui::vbox(2);
        let name = ui::short(tr("Choose a Recording"), "clip-title", 40);
        name.set_ellipsize(pango::EllipsizeMode::Middle);
        name.set_widget_name("clip-source");
        let details = ui::short("WebM, MKV, MP4, MOV", "clip-caption", 44);
        details.set_has_tooltip(false);
        file.add(&name);
        file.add(&details);
        head.pack_start(&file, true, true, 0);
        let open = button("clip-open", "Open…");
        open.set_valign(gtk::Align::Center);
        open.set_tooltip_text(Some(tr("Choose a Recording (Ctrl+O)")));
        head.add(&open);
        panel.add(&head);

        let stage = gtk::Overlay::new();
        let preview = gtk::DrawingArea::new();
        preview.set_widget_name("clip-frame");
        preview.set_height_request(188);
        ui::accessible_name(&preview, tr("Recording preview"));
        let image = Rc::new(RefCell::new(None::<Pixbuf>));
        let frame = image.clone();
        preview.connect_draw(move |area, cr| {
            cr.set_source_rgb(0.042, 0.046, 0.065);
            let _ = cr.paint();
            if let Some(pix) = frame.borrow().as_ref() {
                let (w, h) = (
                    f64::from(area.allocated_width()),
                    f64::from(area.allocated_height()),
                );
                let (pw, ph) = (f64::from(pix.width()), f64::from(pix.height()));
                let s = (w / pw).min(h / ph);
                cr.translate((w - pw * s) * 0.5, (h - ph * s) * 0.5);
                cr.scale(s, s);
                cr.set_source_pixbuf(pix, 0., 0.);
                let _ = cr.paint();
            }
            glib::Propagation::Proceed
        });
        stage.add(&preview);
        let placeholder =
            ui::paragraph(tr("Open a recording to select your clip."), "clip-caption");
        placeholder.set_halign(gtk::Align::Center);
        placeholder.set_valign(gtk::Align::Center);
        placeholder.set_justify(gtk::Justification::Center);
        placeholder.set_margin_start(12);
        placeholder.set_margin_end(12);
        stage.add_overlay(&placeholder);
        panel.pack_start(&stage, true, true, 0);

        let edits = ui::vbox(9);
        let row = ui::hbox(10);
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0., 1., 0.01);
        scale.set_digits(3);
        scale.set_increments(0.01, 1.);
        scale.set_draw_value(false);
        scale.set_has_origin(false);
        scale.set_widget_name("clip-position");
        scale.set_tooltip_text(Some(tr("Move the preview, then set Start and End.")));
        ui::accessible_name(&scale, tr("Preview position in seconds"));
        ui::preferences::scroll_page_first(&scale);
        let time = ui::label("00:00.000", "clip-time");
        row.add(&time);
        // The slider is the preview position. The strip marks the exact
        // exported range independently of the playhead, even with no focus.
        let timeline = ui::vbox(0);
        timeline.add(&scale);
        let selection = gtk::DrawingArea::new();
        selection.set_height_request(5);
        selection.set_margin_start(12);
        selection.set_margin_end(12);
        let bounds = Rc::new(std::cell::Cell::new((0_f64, 1_f64)));
        let span = bounds.clone();
        selection.connect_draw(move |bar, cr| {
            let (a, b) = span.get();
            let w = f64::from(bar.allocated_width());
            cr.set_source_rgb(0.29, 0.33, 0.42);
            let _ = cr.paint();
            if b > a {
                cr.set_source_rgb(1., 0.67, 0.48);
                cr.rectangle(w * a, 0., w * (b - a), f64::from(bar.allocated_height()));
                let _ = cr.fill();
            }
            glib::Propagation::Proceed
        });
        timeline.add(&selection);
        row.pack_start(&timeline, true, true, 0);
        let reset = ui::icon_button("edit-undo-symbolic", tr("Full range"));
        reset.set_widget_name("clip-reset");
        row.add(&reset);
        edits.add(&row);
        let fields = ui::hbox(12);
        fields.set_homogeneous(true);
        let (start, mark_start) = boundary(&fields, "clip-start", "Start (seconds)", "Start here");
        let (end, mark_end) = boundary(&fields, "clip-end", "End (seconds)", "End here");
        edits.add(&fields);
        let options = ui::hbox(12);
        let format = gtk::ComboBoxText::new();
        format.set_widget_name("clip-format");
        ui::accessible_name(&format, tr("Export format"));
        ui::preferences::scroll_page_first(&format);
        for label in ["WebM", "GIF"] {
            format.append_text(label);
        }
        format.set_active(Some(0));
        options.add(&format);
        let audio = gtk::CheckButton::with_label(tr("Keep original audio"));
        audio.set_widget_name("clip-audio");
        audio.set_no_show_all(true);
        options.add(&audio);
        edits.add(&options);
        let limit = ui::paragraph(tr("WebM · up to 15 minutes"), "clip-caption");
        edits.add(&limit);
        panel.add(&edits);

        let foot = ui::hbox(12);
        foot.set_border_width(13);
        let notice = ui::paragraph(tr("Saves a copy to Videos → Clips."), "clip-notice");
        notice.set_widget_name("clip-notice");
        notice.set_selectable(true);
        notice.set_ellipsize(pango::EllipsizeMode::Middle);
        notice.set_lines(3);
        notice.set_width_chars(6);
        foot.pack_start(&notice, true, true, 0);
        let save = ui::button(tr("Export Copy"), "primary");
        save.set_widget_name("clip-export");
        save.set_valign(gtk::Align::Center);
        let cancel = button("clip-cancel", "Cancel");
        cancel.set_valign(gtk::Align::Center);
        cancel.set_no_show_all(true);
        foot.add(&save);
        foot.add(&cancel);
        main.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        main.add(&foot);

        let controls = Self {
            pages,
            panel,
            edits,
            name,
            details,
            open,
            image,
            preview,
            placeholder,
            selection,
            bounds,
            scale,
            time,
            start,
            end,
            mark_start,
            mark_end,
            reset,
            format,
            audio,
            limit,
            notice,
            save,
            cancel,
        };
        controls.set_loaded(false);
        controls
    }
    pub fn status(&self, msg: &str, error: bool) {
        self.notice.set_text(msg);
        self.notice.set_tooltip_text(Some(msg));
        if error {
            self.notice.style_context().add_class("clip-error");
        } else {
            self.notice.style_context().remove_class("clip-error");
        }
    }
    pub fn set_loaded(&self, yes: bool) {
        self.edits.set_sensitive(yes);
        self.save.set_sensitive(yes);
    }
    pub fn busy(&self, yes: bool) {
        self.panel.set_sensitive(!yes);
        self.save.set_visible(!yes);
        self.cancel.set_sensitive(yes);
        self.cancel.set_visible(yes);
        if yes {
            self.cancel.grab_focus();
        }
    }
    pub fn range(&self, start: u64, end: u64, total: u64) {
        self.bounds
            .set((start as f64 / total as f64, end as f64 / total as f64));
        self.selection.queue_draw();
    }
    pub fn loading(&self) {
        self.preview.set_opacity(if self.image.borrow().is_some() {
            0.32
        } else {
            1.
        });
        self.placeholder.set_text(tr("Loading frame…"));
    }
    pub fn frame(&self, pixels: Option<Pixbuf>, caption: &str) {
        self.preview.set_opacity(1.);
        self.image.replace(pixels);
        self.placeholder.set_text(caption);
        self.preview.queue_draw();
    }
    pub fn clear(&self) {
        self.frame(None, "");
        self.status("", false);
        self.name.set_text("");
        self.name.set_has_tooltip(false);
        self.details.set_text("");
    }
}
