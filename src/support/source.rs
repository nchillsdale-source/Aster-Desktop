//! Evidence selection is intentionally inert. No process list, display
//! snapshot, system check or journal request happens while the form opens.
use super::*;
use evidence::Choices;

const NOTE_LIMIT: i32 = 16384;

struct Form {
    notes: Field,
    mask: gtk::CheckButton,
    build: gtk::CheckButton,
    displays: gtk::CheckButton,
    hardware: gtk::CheckButton,
    performance: gtk::CheckButton,
    application: gtk::CheckButton,
    process: gtk::Entry,
    compositor: gtk::CheckButton,
    range: gtk::ComboBoxText,
    status: gtk::Label,
    prepare: gtk::Button,
    stop: gtk::Button,
    fields: gtk::Box,
}

impl Desk {
    pub(super) fn choose(self: &Rc<Self>) {
        let options = prefs::Settings::current();
        let status = field::status("support-source-status");
        let fields = ui::vbox(9);
        let heading = match self.mode {
            Mode::Bug => "Describe the problem",
            Mode::Explain => "What would you like to understand?",
        };
        let prompt = ui::paragraph(tr(heading), "title");
        fields.add(&prompt);
        let hint = match self.mode {
            Mode::Bug => "Describe what happened, how to repeat it and what you expected. You can paste an error here.",
            Mode::Explain => "Type a question, paste log lines or choose a reading below. Nothing goes to a model until you decide.",
        };
        fields.add(&note(hint));
        let notes = Field::new(
            self,
            "support-description",
            heading,
            82,
            NOTE_LIMIT,
            &status,
        );
        prompt.set_mnemonic_widget(Some(&notes.view));
        fields.pack_start(&notes.scroll, true, true, 0);
        let mask = check(
            "support-filter",
            "Hide likely private lines in my text",
            true,
        );
        mask.set_tooltip_text(Some(tr(
            "Replace lines containing common secrets, addresses and personal paths with […].",
        )));
        fields.add(&mask);

        let sources = ui::preferences::group("");
        sources.add(&ui::paragraph(tr("Include in this draft"), "pref-title"));
        let build = check(
            "support-build",
            "Aster build and session",
            self.mode == Mode::Bug,
        );
        let displays = check(
            "support-displays",
            "Displays and graphics",
            options.displays,
        );
        let hardware = check("support-hardware", "Hardware readings", options.hardware);
        let performance = check("support-performance", "Latest performance check", false);
        let application = check(
            "support-application",
            "Application warnings and errors",
            false,
        );
        let compositor = check("support-compositor", "Compositor events", false);
        for (first, second) in [
            (&build, &displays),
            (&hardware, &performance),
            (&application, &compositor),
        ] {
            let pair = row();
            pair.set_homogeneous(true);
            pair.pack_start(first, true, true, 0);
            pair.pack_start(second, true, true, 0);
            sources.add(&pair);
        }
        for (choice, hint) in [
            (&build, "Aster, GTK, Linux, architecture and session type"),
            (
                &displays,
                "Logical sizes, refresh rates and graphics drivers",
            ),
            (&hardware, "Load, memory and available CPU and GPU readings"),
            (
                &performance,
                "The latest completed System Monitor check can include process names.",
            ),
            (
                &application,
                "Recent warnings and errors from one process under your account",
            ),
            (
                &compositor,
                "Recent Aster compositor events and login messages under your account",
            ),
        ] {
            choice.set_tooltip_text(Some(tr(hint)));
            if let Some(info) = choice.accessible() {
                info.set_description(tr(hint));
            }
        }
        let performance_hint = note("This uses the last completed System Monitor check, including process names. It does not run a new test.");
        performance_hint.set_no_show_all(true);
        sources.add(&performance_hint);
        performance.connect_toggled(glib::clone!(@weak performance_hint => move |button| {
            performance_hint.set_visible(button.is_active());
        }));

        let options = Form::log_controls(&sources, &application, &compositor, options.minutes);
        fields.add(&sources);
        fields.add(&note(
            "Only the selected sources are read. Check for private details in the next step.",
        ));
        let prepare = action("support-prepare", "Review Draft", true);
        let stop = action("support-cancel", "Cancel", false);
        stop.set_no_show_all(true);
        let form = Rc::new(Form {
            notes,
            mask,
            build,
            displays,
            hardware,
            performance,
            application,
            process: options.0,
            compositor,
            range: options.1,
            status,
            prepare,
            stop,
            fields,
        });
        for choice in [
            &form.application,
            &form.compositor,
            &form.build,
            &form.displays,
            &form.hardware,
            &form.performance,
        ] {
            choice.connect_toggled(glib::clone!(@weak form => move |_| form.status.hide()));
        }
        form.process
            .connect_changed(glib::clone!(@weak form => move |_| form.status.hide()));
        let page = ui::scroll(&form.fields);
        page.set_widget_name("support-source-scroll");
        // Validation adds a status row below the viewport. Keep the field
        // being corrected visible after GTK recomputes the smaller page.
        page.vadjustment().connect_changed(glib::clone!(@weak form => move |scroll| {
            if !form.process.is_focus() || !form.process.is_mapped() { return; }
            if let Some((_, y)) = form.process.translate_coordinates(&form.fields, 0, 0) {
                scroll.clamp_page(f64::from(y - 4), f64::from(y + form.process.allocated_height() + 4));
            }
        }));
        self.body.pack_start(&page, true, true, 0);
        self.body.add(&form.status);
        let line = ui::hbox(8);
        line.add(&ui::icon("aster-privacy", 18));
        line.pack_start(&note("On this device"), true, true, 0);
        line.add(&form.stop);
        line.add(&form.prepare);
        self.body.add(&line);
        form.prepare.connect_clicked(
            glib::clone!(@weak self as desk, @weak form => move |button| {
                if desk.ready(button) { form.start(&desk); }
            }),
        );
        form.stop.connect_clicked(
            glib::clone!(@weak self as desk, @weak form => move |button| {
                if !desk.ready(button) { return; }
                if let Some(job) = desk.pending.take() {
                    job.store(true, Ordering::Release);
                }
                form.busy(false);
                form.prepare.grab_focus();
            }),
        );
        // This page alone owns the controls. A long-running worker holds
        // only weak references so closing or switching cannot keep text.
        page.connect_map(move |_| {
            if form.notes.view.is_mapped() {
                form.notes.view.grab_focus();
            }
        });
    }
}

impl Form {
    fn log_controls(
        parent: &gtk::Box,
        app: &gtk::CheckButton,
        compositor: &gtk::CheckButton,
        window: u8,
    ) -> (gtk::Entry, gtk::ComboBoxText) {
        let log_fields = ui::vbox(8);
        let app_fields = row();
        let label = ui::paragraph(tr("Process name in System Monitor"), "pref-caption");
        let process = gtk::Entry::new();
        process.set_widget_name("support-process");
        process.set_input_hints(gtk::InputHints::NO_SPELLCHECK);
        process.set_max_length(128);
        process.set_width_chars(18);
        process.set_text("aster-desktop");
        ui::accessible_name(&process, tr("Process name in System Monitor"));
        label.set_mnemonic_widget(Some(&process));
        app_fields.pack_start(&label, true, true, 0);
        app_fields.add(&process);
        log_fields.add(&app_fields);
        let range = prefs::range("support-range", window);
        let label = ui::paragraph(tr("Recent messages"), "pref-caption");
        label.set_mnemonic_widget(Some(&range));
        let duration = row();
        duration.pack_start(&label, true, true, 0);
        duration.add(&range);
        log_fields.add(&duration);
        log_fields.add(&note("Up to 12 messages per source from your account on this boot. Logs can contain names, paths or secrets."));
        log_fields.show_all();
        app_fields.set_no_show_all(true);
        app_fields.hide();
        log_fields.set_no_show_all(true);
        log_fields.hide();
        parent.add(&log_fields);
        for choice in [app, compositor] {
            choice.connect_toggled(glib::clone!(@weak log_fields, @weak app_fields, @weak app, @weak compositor => move |_| {
                app_fields.set_visible(app.is_active());
                log_fields.set_visible(app.is_active() || compositor.is_active());
            }));
        }
        (process, range)
    }

    fn busy(&self, active: bool) {
        self.fields.set_sensitive(!active);
        self.prepare.set_no_show_all(active);
        self.prepare.set_visible(!active);
        self.stop.set_visible(active);
        if active {
            self.status.set_text(tr("Reading the selected sources…"));
            self.stop.grab_focus();
        }
        self.status.set_visible(active);
    }

    fn start(self: &Rc<Self>, desk: &Rc<Desk>) {
        let app = if self.application.is_active() {
            let Some(source) = logs::app(&self.process.text()) else {
                self.status.set_text(tr("Use the exact process name, up to 15 letters, digits or . _ + - characters. For example, aster-desktop."));
                self.status.show();
                self.process.grab_focus();
                return;
            };
            Some(source)
        } else {
            None
        };
        let selected = Choices {
            app,
            build: self.build.is_active(),
            displays: self.displays.is_active(),
            hardware: self.hardware.is_active(),
            performance: self.performance.is_active(),
            compositor: self.compositor.is_active(),
            minutes: prefs::chosen_range(&self.range),
        };
        if desk.mode == Mode::Explain
            && self.notes.text().trim().is_empty()
            && !selected.build
            && !selected.displays
            && !selected.hardware
            && !selected.performance
            && selected.app.is_none()
            && !selected.compositor
        {
            self.status
                .set_text(tr("Type a question, paste text or select a source first."));
            self.status.show();
            self.notes.view.grab_focus();
            return;
        }
        self.busy(true);
        let base = selected.desktop(desk);
        let job = desk.pending();
        let stop = job.clone();
        let form = Rc::downgrade(self);
        let owner = Rc::downgrade(desk);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || selected.complete(base, &stop)).await;
            let (Some(desk), Some(form)) = (owner.upgrade(), form.upgrade()) else {
                return;
            };
            if !desk.finish(&job) {
                return;
            }
            if let Ok(Some(snapshot)) = result {
                let notes = form.notes.text();
                let notes = if form.mask.is_active() {
                    scrub::mask(&notes, "[…]")
                } else {
                    notes
                };
                let text = snapshot.draft(desk.mode, &notes);
                desk.review(text);
            } else {
                form.busy(false);
                form.status
                    .set_text(tr("The draft could not be prepared. Try fewer sources."));
                form.status.show();
            }
        });
    }
}
