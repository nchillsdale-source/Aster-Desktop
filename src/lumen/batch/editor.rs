//! GTK owns the draft. Filesystem lookups happen on at most one worker
//! per open editor. Editing a field immediately revokes the old approval.
use super::*;
use plan::{Change, Rules};

pub(super) struct Editor {
    pub dialog: gtk::Dialog,
    pub changes: RefCell<Option<Vec<Change>>>,
    items: Arc<Vec<(PathBuf, Stamp)>>,
    pattern: gtk::Entry,
    find: gtk::Entry,
    replacement: gtk::Entry,
    keep: gtk::CheckButton,
    first: gtk::Entry,
    number: gtk::Button,
    accept: gtk::Widget,
    store: gtk::ListStore,
    summary: gtk::Label,
    pending: RefCell<Option<Rules>>,
    timer: RefCell<Option<glib::SourceId>>,
    job: RefCell<Option<gio::Cancellable>>,
}

impl Drop for Editor {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(job) = self.job.take() {
            job.cancel();
        }
    }
}

fn field(id: &str, title: &str) -> (gtk::Box, gtk::Entry) {
    let box_ = ui::vbox(4);
    let label = ui::label(title, "caption");
    let entry = gtk::Entry::new();
    entry.set_widget_name(id);
    entry.set_width_chars(5);
    entry.set_max_length(255);
    label.set_mnemonic_widget(Some(&entry));
    ui::accessible_name(&entry, title);
    box_.add(&label);
    box_.add(&entry);
    (box_, entry)
}

impl Editor {
    pub fn new(parent: &gtk::Window, items: Vec<(PathBuf, Stamp)>) -> Rc<Self> {
        let dialog = view::dialog(
            parent,
            tr("Batch Rename"),
            "document-edit-symbolic",
            (724, 564),
            &[
                (tr("Cancel"), ResponseType::Cancel),
                (tr("Rename"), ResponseType::Accept),
            ],
        );
        dialog.set_widget_name("lumen-batch");
        dialog.set_default_response(ResponseType::Cancel);
        let accept = dialog
            .widget_for_response(ResponseType::Accept)
            .expect("rename button");
        accept.set_widget_name("lumen-batch-apply");
        accept.style_context().add_class("primary");
        let area = dialog.content_area();
        area.set_border_width(6);
        let body = ui::vbox(10);
        let first_row = ui::hbox(10);
        let (pattern_box, pattern) = field("lumen-batch-pattern", tr("Name Pattern"));
        pattern.set_text("{name}");
        pattern.set_placeholder_text(Some(tr("Photo-{n}")));
        first_row.pack_start(&pattern_box, true, true, 0);
        let number = ui::button(tr("Add Number"), "secondary");
        number.set_widget_name("lumen-batch-number");
        number.set_valign(gtk::Align::End);
        first_row.add(&number);
        body.add(&first_row);
        body.add(&ui::paragraph(
            tr("Use {name} for the original name and {n} for a number. Add text on either side."),
            "muted",
        ));

        let fields = ui::hbox(10);
        let (find_box, find) = field("lumen-batch-find", tr("Find"));
        let (replace_box, replacement) = field("lumen-batch-replace", tr("Replace With"));
        fields.pack_start(&find_box, true, true, 0);
        fields.pack_start(&replace_box, true, true, 0);
        body.add(&fields);

        let options = ui::hbox(10);
        let keep = gtk::CheckButton::with_label(tr("Keep Extensions"));
        keep.set_widget_name("lumen-batch-extensions");
        keep.set_active(true);
        options.pack_start(&keep, true, true, 0);
        let first = gtk::Entry::new();
        first.set_widget_name("lumen-batch-first");
        first.set_input_purpose(gtk::InputPurpose::Digits);
        first.set_max_length(6);
        first.set_width_chars(6);
        first.set_text("001");
        first.set_tooltip_text(Some(tr("Keep leading zeros to pad numbers.")));
        ui::accessible_name(&first, tr("Start at"));
        let start = ui::label(tr("Start at"), "caption");
        start.set_mnemonic_widget(Some(&first));
        options.add(&start);
        options.add(&first);
        body.add(&options);

        let (table, store) = file_table(
            "lumen-batch-preview",
            tr("Rename Preview"),
            &[("Current Name", 164), ("New Name", 164), ("Status", 132)],
        );
        let scroller = ui::scroll(&table);
        scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        scroller.set_min_content_height(130);
        body.pack_start(&scroller, true, true, 0);
        let summary = ui::paragraph("", "muted");
        summary.set_widget_name("lumen-batch-summary");
        area.pack_start(&ui::scroll(&body), true, true, 0);
        area.pack_start(&summary, false, true, 8);
        let editor = Rc::new(Self {
            dialog,
            changes: RefCell::default(),
            items: Arc::new(items),
            pattern,
            find,
            replacement,
            keep,
            first,
            number,
            accept,
            store,
            summary,
            pending: RefCell::default(),
            timer: RefCell::default(),
            job: RefCell::default(),
        });
        for entry in [
            &editor.pattern,
            &editor.find,
            &editor.replacement,
            &editor.first,
        ] {
            entry.connect_changed(glib::clone!(@weak editor => move |_| editor.schedule()));
        }
        editor
            .keep
            .connect_toggled(glib::clone!(@weak editor => move |_| editor.schedule()));
        editor.number.connect_clicked(glib::clone!(@weak editor => move |_| {
            let name = editor.pattern.text();
            editor.pattern.set_text(&format!("{name}{}{{n}}", if name.is_empty() { "" } else { "-" }));
            editor.first.grab_focus();
            editor.first.select_region(0, -1);
        }));
        editor.pattern.grab_focus();
        editor.pattern.select_region(0, -1);
        editor.schedule();
        editor
    }

    fn status(&self, text: &str, warning: bool) {
        self.summary.set_text(text);
        if let Some(accessible) = self.accept.accessible() {
            accessible.set_description(text);
        }
        let style = self.summary.style_context();
        if warning {
            style.add_class("lumen-notice-text");
        } else {
            style.remove_class("lumen-notice-text");
        }
    }

    fn schedule(self: &Rc<Self>) {
        self.changes.take();
        self.accept.set_sensitive(false);
        self.store.clear();
        self.pending.take();
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(job) = self.job.borrow().as_ref() {
            job.cancel();
        }
        let pattern = self.pattern.text().to_string();
        let numbered = pattern.contains("{n}");
        let uses_name = pattern.contains("{name}");
        self.find.set_sensitive(uses_name);
        self.replacement.set_sensitive(uses_name);
        self.number
            .set_sensitive(!numbered && pattern.chars().count() <= 251);
        self.first.set_sensitive(numbered);
        let start = self.first.text();
        if numbered && (start.is_empty() || !start.bytes().all(|c| c.is_ascii_digit())) {
            self.status(tr("Enter a starting number with up to six digits."), true);
            return;
        }
        let (find, replacement) = if uses_name {
            (
                self.find.text().to_string(),
                self.replacement.text().to_string(),
            )
        } else {
            (String::new(), String::new())
        };
        if find.is_empty() && !replacement.is_empty() {
            self.status(tr("Enter the text to find before replacing it."), true);
            return;
        }
        self.pending.replace(Some(Rules {
            pattern,
            find,
            replacement,
            first: start.parse().unwrap_or(1),
            digits: start.len(),
            keep_extension: self.keep.is_active(),
        }));
        self.status(tr("Checking names…"), false);
        self.timer.replace(Some(glib::timeout_add_local_once(
            Duration::from_millis(135),
            glib::clone!(@weak self as editor => move || {
                editor.timer.take();
                editor.start();
            }),
        )));
    }

    fn start(self: &Rc<Self>) {
        if self.timer.borrow().is_some() || self.job.borrow().is_some() {
            return;
        }
        let Some(rules) = self.pending.take() else {
            return;
        };
        let token = gio::Cancellable::new();
        self.job.replace(Some(token.clone()));
        let items = self.items.clone();
        let owner = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let task = token.clone();
            let result = gio::spawn_blocking(move || plan::preview(&items, &rules, &task)).await;
            let Some(editor) = owner.upgrade() else {
                return;
            };
            editor.job.take();
            if !token.is_cancelled() {
                if let Ok(Some(preview)) = result {
                    editor.render(preview);
                } else {
                    editor.status(tr("Could not check the selected names."), true);
                }
            }
            editor.start();
        });
    }

    fn render(&self, preview: plan::Preview) {
        let mut error = None;
        let mut problems = 0;
        for row in &preview.0 {
            let state = match row.action {
                Ok(Some(_)) => tr("Ready"),
                Ok(None) => tr("Unchanged"),
                Err(reason) => {
                    problems += 1;
                    error.get_or_insert(tr(reason));
                    tr(reason)
                }
            };
            let before = basename(&row.path);
            let next = display(Path::new(&row.name));
            let full = format!("{}\n→ {}\n{}", display(&row.path), next, state);
            let tooltip = glib::markup_escape_text(&full);
            self.store.insert_with_values(
                None,
                &[(0, &before), (1, &next), (2, &state), (3, &tooltip)],
            );
        }
        if let Some(error) = error {
            let count = if problems == 1 {
                tr("1 name needs attention").to_owned()
            } else {
                tr("{count} names need attention").replace("{count}", &problems.to_string())
            };
            self.status(&format!("{count}  ·  {error}"), true);
        } else if let Some(changes) = preview.changes() {
            let summary = if changes.len() == 1 {
                tr("1 name will change").to_owned()
            } else {
                tr("{count} names will change").replace("{count}", &changes.len().to_string())
            };
            self.changes.replace(Some(changes));
            self.status(&summary, false);
            self.accept.set_sensitive(true);
        } else {
            self.status(
                tr("Edit the pattern or find text to preview changes."),
                false,
            );
        }
    }
}
