//! An ordinary Aster window with three modes and one source selection.
//! Listing compositor IDs does not request thumbnails or save any pixels.
use super::{
    frames::Source,
    preferences::{self, Preferences, VideoControls, DELAYS},
    *,
};
use glib::Propagation;

pub(super) struct Chooser {
    pub window: gtk::Window,
    pub loading: Cell<bool>,
    body: gtk::Box,
    modes: Vec<gtk::RadioButton>,
    scopes: Vec<gtk::RadioButton>,
    list: RefCell<Vec<Source>>,
    sources: gtk::ComboBoxText,
    reload: gtk::Button,
    video_row: gtk::Box,
    video: VideoControls,
    pub(super) extra: gtk::Button,
    pub(super) studio: Cell<recording::Studio>,
    options: gtk::Stack,
    crop: gtk::CheckButton,
    pointer: gtk::CheckButton,
    delay: gtk::ComboBoxText,
    info: gtk::Label,
    start: gtk::Button,
    prefs: Cell<Preferences>,
    error: Cell<Option<&'static str>>,
}

fn switches<const N: usize>(
    body: &gtk::Box,
    class: &str,
    labels: [(&str, &str, &str); N],
    active: usize,
) -> Vec<gtk::RadioButton> {
    let scope = class == "capture-scopes";
    let row = ui::hbox(if scope { 8 } else { 3 });
    row.set_homogeneous(true);
    row.style_context().add_class(class);
    let mut buttons = Vec::new();
    for (i, (id, title, icon)) in labels.into_iter().enumerate() {
        let item = gtk::RadioButton::new();
        item.set_mode(false);
        item.set_widget_name(id);
        ui::accessible_name(&item, tr(title));
        if let Some(leader) = buttons.first() {
            item.join_group(Some(leader));
        }
        let content = if scope { ui::vbox(5) } else { ui::hbox(7) };
        content.set_halign(gtk::Align::Center);
        if scope {
            content.add(&scope_icon(i));
        } else if id == "capture-picture" {
            let hint = tr("Picture-in-Picture");
            ui::accessible_name(&item, hint);
            item.set_tooltip_text(Some(hint));
            content.add(&picture_icon());
        } else {
            content.add(&ui::icon(icon, 18));
        }
        let caption = ui::label(tr(title), "capture-choice");
        caption.set_xalign(0.5);
        content.add(&caption);
        item.add(&content);
        row.add(&item);
        buttons.push(item);
        if active == i {
            buttons[i].set_active(true);
        }
    }
    body.add(&row);
    buttons
}

impl Chooser {
    pub(super) fn new(mode: Mode) -> Self {
        let mut prefs = Preferences::load();
        if crate::session::recovery() {
            prefs.studio = recording::Studio::default();
        }
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        let title = tr("Aster Studio");
        window.set_widget_name("aster-capture");
        window.set_title(title);
        window.set_type_hint(gdk::WindowTypeHint::Dialog);
        window.set_resizable(false);
        window.set_skip_taskbar_hint(true);
        ui::accessible_name(&window, title);
        let header = ui::window::native(&window, title, "aster-capture", true);
        header.pack_end(&studio::editor());
        header.show_all();
        let body = ui::vbox(13);
        body.set_margin_start(17);
        body.set_margin_end(17);
        let modes = switches(
            &body,
            "capture-modes",
            [
                ("capture-photo", "Screenshot", "camera-photo-symbolic"),
                ("capture-movie", "Record Video", "camera-video-symbolic"),
                ("capture-picture", "PiP", ""),
            ],
            mode as usize,
        );
        let scopes = switches(
            &body,
            "capture-scopes",
            [
                ("capture-display", "Screen", ""),
                ("capture-region", "Area", ""),
                ("capture-window", "Window", ""),
            ],
            usize::from(mode == Mode::Picture),
        );
        let sources = gtk::ComboBoxText::new();
        sources.set_widget_name("capture-source");
        ui::accessible_name(&sources, tr("Capture Source"));
        // A title can be a long path or an unusually long web page title.
        // Do not let one window widen the entire dialog or its popup.
        for cell in sources.cells() {
            if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::End);
                text.set_max_width_chars(32);
            }
        }
        let source_row = ui::hbox(6);
        let reload = ui::icon_button("view-refresh-symbolic", tr("Refresh Sources"));
        reload.set_widget_name("capture-refresh");
        source_row.pack_start(&sources, true, true, 0);
        source_row.add(&reload);
        body.add(&source_row);
        let video = VideoControls::new(prefs.video);
        let video_row = ui::hbox(9);
        for (caption, combo) in [
            ("Quality", &video.quality),
            ("Scale", &video.scale),
            ("Frame rate", &video.rate),
        ] {
            let column = ui::vbox(3);
            let label = ui::label(tr(caption), "capture-video-label");
            label.set_mnemonic_widget(Some(combo));
            column.add(&label);
            column.add(combo);
            video_row.pack_start(&column, true, true, 0);
        }
        video_row.show_all();
        video_row.set_no_show_all(true);
        video_row.set_visible(mode == Mode::Video);
        body.add(&video_row);
        let options = ui::hbox(8);
        let pointer = gtk::CheckButton::with_label(tr("Include pointer"));
        pointer.set_widget_name("capture-pointer");
        pointer.set_active(if mode == Mode::Video {
            prefs.video_cursor
        } else {
            prefs.snapshot_cursor
        });
        let delay = preferences::delay_combo(prefs.delay);
        options.pack_start(&pointer, true, true, 0);
        options.add(&ui::label(tr("Delay"), "capture-delay-label"));
        options.add(&delay);
        // GTK may honor the smaller height after switching back to a
        // taller mode. Reserve one row across modes so the primary action
        // stays in place and never drops below the window's bottom edge.
        let details = gtk::Stack::new();
        details.set_homogeneous(true);
        details.add_named(&options, "controls");
        let crop = gtk::CheckButton::with_label(tr("Select part of this window"));
        crop.set_widget_name("capture-picture-crop");
        details.add_named(&crop, "crop");
        details.add_named(
            &ui::paragraph(
                tr("Local view · Press Print again to close"),
                "capture-choice",
            ),
            "region",
        );
        body.add(&details);
        let info = ui::paragraph("", "capture-info");
        info.set_widget_name("capture-help");
        info.set_xalign(0.5);
        info.set_justify(gtk::Justification::Center);
        info.set_max_width_chars(48);
        body.add(&info);
        let start = ui::button("", "primary");
        start.set_widget_name("capture-start");
        start.set_can_default(true);
        let actions = ui::hbox(8);
        let extra = ui::button(tr("Audio & Replay"), "secondary");
        extra.set_widget_name("studio-options-open");
        extra.set_tooltip_text(Some(tr(
            "Microphone, desktop audio, hardware encoding and Instant Replay",
        )));
        extra.set_no_show_all(true);
        actions.add(&extra);
        actions.pack_start(&start, true, true, 0);
        body.add(&actions);
        window.add(&body);
        ui::window::native_size(&window, (420, -1), (416, -1));
        Self {
            window,
            body,
            loading: Cell::default(),
            modes,
            scopes,
            list: RefCell::default(),
            sources,
            reload,
            video_row,
            video,
            extra,
            studio: Cell::new(prefs.studio),
            options: details,
            crop,
            pointer,
            delay,
            info,
            start,
            prefs: Cell::new(prefs),
            error: Cell::default(),
        }
    }

    pub(super) fn connect(&self, tool: &Rc<Tool>) {
        self.window.connect_delete_event(
            glib::clone!(@weak tool => @default-return Propagation::Proceed, move |_,_|{
                if tool.phase.get()==Phase::Closed {return Propagation::Proceed;}
                tool.stop();
                Propagation::Stop
            }),
        );
        self.window.connect_key_press_event(
            glib::clone!(@weak tool => @default-return Propagation::Proceed, move |_,e|{
                if e.keyval()==gdk::keys::constants::Escape {
                    tool.stop();
                    return Propagation::Stop;
                }
                Propagation::Proceed
            }),
        );
        for radio in &self.modes {
            radio.connect_toggled(glib::clone!(@weak tool => move |button|{
                if !button.is_active(){return;}
                button.grab_focus();
                let chooser=&tool.chooser;
                let prefs=chooser.prefs.get();
                if chooser.mode() == Mode::Picture {
                    if chooser.scopes[0].is_active(){chooser.scopes[1].set_active(true);}
                } else {
                    chooser.pointer.set_active(if chooser.mode()==Mode::Video{prefs.video_cursor}else{prefs.snapshot_cursor});
                }
                chooser.update();
            }));
        }
        for radio in &self.scopes {
            radio.connect_toggled(glib::clone!(@weak tool => move |button|{
                if button.is_active(){tool.chooser.populate();}
            }));
        }
        self.pointer.connect_toggled(glib::clone!(@weak tool => move |button| {
            let chooser=&tool.chooser;
            let mut prefs=chooser.prefs.get();
            if chooser.mode()==Mode::Video{prefs.video_cursor=button.is_active();}else{prefs.snapshot_cursor=button.is_active();}
            chooser.prefs.set(prefs);
        }));
        self.crop
            .connect_toggled(glib::clone!(@weak tool =>move |_|tool.chooser.update()));
        self.video
            .scale
            .connect_changed(glib::clone!(@weak tool => move |_| tool.chooser.update()));
        self.sources
            .connect_changed(glib::clone!(@weak tool => move |combo| {
                combo.set_tooltip_text(combo.active_text().as_deref());
                tool.chooser.update();
            }));
        self.reload
            .connect_clicked(glib::clone!(@weak tool =>move |_|tool.list_sources()));
        self.extra
            .connect_clicked(glib::clone!(@weak tool=>move |button|{
                if button.is_mapped() && button.is_sensitive(){ studio::options(&tool); }
            }));
        self.start
            .connect_clicked(glib::clone!(@weak tool =>move |button|{
                if button.is_sensitive() && button.is_mapped(){tool.confirm();}
            }));
        self.update();
        self.window.show_all();
        self.window.present();
        self.modes[self.mode() as usize].grab_focus();
        self.start.grab_default();
    }

    fn mode(&self) -> Mode {
        if self.modes[2].is_active() {
            Mode::Picture
        } else if self.modes[1].is_active() {
            Mode::Video
        } else {
            Mode::Photo
        }
    }

    fn area(&self) -> bool {
        self.scopes[1].is_active()
            || (self.mode() == Mode::Picture && self.scopes[2].is_active() && self.crop.is_active())
    }

    pub(super) fn loaded(&self, result: Result<Vec<Source>, &'static str>) {
        self.loading.set(false);
        self.error.set(result.as_ref().err().copied());
        self.list.replace(result.unwrap_or_default());
        self.populate();
    }

    fn populate(&self) {
        let window = self.scopes[2].is_active();
        let previous = self.sources.active_id();
        self.sources.remove_all();
        for source in self.list.borrow().iter().filter(|s| s.window == window) {
            self.sources.append(Some(&source.id), &source.title);
        }
        if !previous.is_some_and(|id| self.sources.set_active_id(Some(&id))) {
            self.sources.set_active(Some(0));
        }
        self.update();
    }

    pub(super) fn warning(&self, text: &'static str) {
        self.info.set_text(tr(text));
        self.info.style_context().add_class("capture-error");
        self.reload.grab_focus();
    }

    // Display dimensions come from the output list. Don't open a stream
    // just to estimate a window size or a selection that hasn't been made.
    fn display_size(&self) -> Option<(u32, u32)> {
        if !self.scopes[0].is_active() {
            return None;
        }
        let id = self.sources.active_id()?;
        let (w, h) = self
            .list
            .borrow()
            .iter()
            .find(|s| s.id == id.as_str())?
            .size?;
        Some(self.video.selected()?.dimensions(w, h))
    }

    pub(super) fn update(&self) {
        let video = self.mode() == Mode::Video;
        let picture = self.mode() == Mode::Picture;
        let window = self.scopes[2].is_active();
        self.video_row.set_visible(video);
        self.extra.set_visible(video && !crate::session::recovery());
        let studio = self.studio.get();
        self.body.set_spacing(if video { 7 } else { 13 });
        let margin = if video { 12 } else { 17 };
        self.body.set_margin_top(margin);
        self.body.set_margin_bottom(margin);
        self.info.set_height_request(if video { -1 } else { 44 });
        if video {
            self.body.style_context().add_class("capture-video");
        } else {
            self.body.style_context().remove_class("capture-video");
        }
        self.scopes[0].set_sensitive(!picture);
        self.options
            .set_visible_child_name(match (picture, window) {
                (true, true) => "crop",
                (true, false) => "region",
                _ => "controls",
            });
        let area = self.area();
        let loading = self.loading.get();
        let missing = self.sources.active_id().is_none();
        let no_encoder = video && !recording::available();
        self.reload.set_sensitive(!loading);
        self.sources.set_sensitive(!loading && !missing);
        let start = match (area, self.mode()) {
            (true, _) => "Select Area",
            (_, Mode::Video) => studio::action(studio),
            (_, Mode::Picture) => "Float Window",
            (_, Mode::Photo) => "Take Screenshot",
        };
        self.start.set_label(tr(start));
        self.start
            .set_sensitive(!loading && !missing && !no_encoder && (!picture || window || area));
        let mut output_size = None;
        let message = if loading {
            "Finding screens and windows…"
        } else if let Some(error) = self.error.get() {
            error
        } else if no_encoder {
            "Recording needs FFmpeg with the VP8 encoder."
        } else if missing && window {
            "Open a window, then refresh the list."
        } else if missing {
            "No screen found. Refresh the list."
        } else if picture && window {
            "Picture-in-Picture mirrors this window locally. Nothing is saved."
        } else if picture {
            "Picture-in-Picture shows whatever appears in the selected area. Leave space beside it for the floating view."
        } else if video {
            output_size = self.display_size();
            ""
        } else {
            "Highlight, redact or extract text before saving or copying."
        };
        let style = self.info.style_context();
        if !loading && (missing || no_encoder) {
            style.add_class("capture-error");
        } else {
            style.remove_class("capture-error");
        }
        if message.is_empty() {
            let summary = studio::summary(studio);
            let prefix = output_size
                .map(|(w, h)| format!("{w} × {h} · "))
                .unwrap_or_default();
            self.info.set_text(&format!("{prefix}{summary}"));
        } else {
            self.info.set_text(tr(message));
        }
    }

    pub(super) fn selection(&self) -> Option<Selection> {
        if !self.start.is_sensitive() {
            return None;
        }
        Some(Selection {
            id: self.sources.active_id()?.into(),
            mode: self.mode(),
            area: self.area(),
            cursor: self.pointer.is_active(),
            delay: if self.mode() == Mode::Picture {
                0
            } else {
                *DELAYS.get(self.delay.active()? as usize)?
            },
            studio: self.studio.get(),
            video: if self.mode() == Mode::Video {
                self.video.selected()?
            } else {
                self.prefs.get().video
            },
        })
    }
}

fn picture_icon() -> gtk::DrawingArea {
    let image = gtk::DrawingArea::new();
    image.set_size_request(18, 18);
    image.set_valign(gtk::Align::Center);
    image.connect_draw(|widget, cr| {
        let color = widget.style_context().color(widget.state_flags());
        cr.set_source_rgba(color.red(), color.green(), color.blue(), color.alpha());
        cr.set_line_width(1.5);
        cr.rectangle(1., 3., 16., 12.);
        let _ = cr.stroke();
        cr.rectangle(8., 8., 7., 5.);
        let _ = cr.fill();
        Propagation::Proceed
    });
    image
}

/// Keep the three subjects distinct even on icon themes where the stock
/// region and new-window actions look like a grid and a plus sign.
fn scope_icon(index: usize) -> gtk::DrawingArea {
    let image = gtk::DrawingArea::new();
    image.set_size_request(30, 24);
    image.set_halign(gtk::Align::Center);
    image.connect_draw(move |area, cr| {
        let color = area.style_context().color(area.state_flags());
        cr.set_source_rgba(color.red(), color.green(), color.blue(), color.alpha());
        cr.set_line_width(2.);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        match index {
            0 => {
                ui::preferences::rounded(cr, 3., 2., 24., 16., 2.5);
                cr.move_to(15., 18.);
                cr.line_to(15., 22.);
                cr.move_to(10., 22.);
                cr.line_to(20., 22.);
            }
            1 => {
                for (x, y, s, t) in [
                    (3., 3., 1., 1.),
                    (27., 3., -1., 1.),
                    (27., 21., -1., -1.),
                    (3., 21., 1., -1.),
                ] {
                    cr.move_to(x + s * 6., y);
                    cr.line_to(x, y);
                    cr.line_to(x, y + t * 5.);
                }
                cr.move_to(12., 12.);
                cr.line_to(18., 12.);
                cr.move_to(15., 9.);
                cr.line_to(15., 15.);
            }
            _ => {
                ui::preferences::rounded(cr, 3., 3., 24., 18., 2.5);
                cr.move_to(3., 9.);
                cr.line_to(27., 9.);
                cr.move_to(7., 6.);
                cr.line_to(8., 6.);
            }
        }
        let _ = cr.stroke();
        Propagation::Stop
    });
    image
}
