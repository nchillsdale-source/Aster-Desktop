use super::*;
use crate::lumen::{
    listing::PAGE,
    model::{basename, display},
};
use std::collections::HashSet;

fn table(store: &gtk::ListStore) -> gtk::TreeView {
    use gtk::prelude::TreeViewColumnExt as Column;
    let table = gtk::TreeView::with_model(store);
    table.set_widget_name("lumen-archive-list");
    ui::accessible_name(&table, tr("Archive contents"));
    table.set_enable_search(false);
    table.set_rubber_banding(true);
    table.selection().set_mode(gtk::SelectionMode::Multiple);
    for (field, title, width) in [(1, "Name", 185), (2, "Size", 125)] {
        let column = gtk::TreeViewColumn::new();
        column.set_title(tr(title));
        column.set_expand(field == 1);
        column.set_resizable(true);
        column.set_min_width(82);
        column.set_sizing(gtk::TreeViewColumnSizing::Fixed);
        column.set_fixed_width(width);
        if field == 1 {
            let image = gtk::CellRendererPixbuf::new();
            image.set_padding(5, 4);
            Column::pack_start(&column, &image, false);
            Column::add_attribute(&column, &image, "icon-name", 3);
        }
        let text = gtk::CellRendererText::new();
        text.set_ellipsize(pango::EllipsizeMode::Middle);
        text.set_padding(5, 6);
        Column::pack_start(&column, &text, true);
        Column::add_attribute(&column, &text, "text", field);
        table.append_column(&column);
    }
    // Escaped markup only. Raw archive names never become label markup.
    table.set_tooltip_column(4);
    table
}

impl Navigation {
    fn build(body: &gtk::Box, source: &Path) -> Rc<Self> {
        let header = ui::hbox(6);
        let up = view::button("archive-up", "go-up-symbolic", tr("Parent folder"));
        let path = ui::short(&basename(source), "card-title", 50);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        header.add(&up);
        header.pack_start(&path, true, true, 0);
        let prev = view::button("archive-prev", "go-previous-symbolic", tr("Previous Page"));
        let next = view::button("archive-next", "go-next-symbolic", tr("Next Page"));
        header.add(&prev);
        header.add(&next);
        body.add(&header);
        let search = gtk::SearchEntry::new();
        search.set_widget_name("lumen-archive-search");
        search.style_context().add_class("aster-search");
        search.set_placeholder_text(Some(tr("Search the entire archive")));
        search.set_max_length(160);
        ui::accessible_name(&search, tr("Search the entire archive"));
        body.add(&search);
        let store = gtk::ListStore::new(&[
            u32::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
        ]);
        let table = table(&store);
        let scroll = ui::scroll(&table);
        scroll.set_min_content_height(92);
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        body.pack_start(&scroll, true, true, 0);
        let page_label = ui::short("", "muted", 70);
        body.add(&page_label);
        up.set_sensitive(false);
        prev.set_sensitive(false);
        next.set_sensitive(false);
        Rc::new(Self {
            folder: RefCell::default(),
            page: Cell::default(),
            path,
            search,
            up,
            table,
            store,
            page_label,
            prev,
            next,
        })
    }

    fn bind(self: &Rc<Self>, viewer: &Rc<Viewer>, dialog: &gtk::Dialog) {
        view::search_escape(&self.search, dialog);
        self.table
            .selection()
            .connect_changed(glib::clone!(@weak viewer => move |_| viewer.actions()));
        self.prev
            .connect_clicked(glib::clone!(@weak self as this, @weak viewer => move |_| {
                this.render(&viewer, this.page.get().saturating_sub(1));
            }));
        self.next.connect_clicked(
            glib::clone!(@weak self as this, @weak viewer => move |_| this.render(&viewer, this.page.get() + 1)),
        );
        self.up.connect_clicked(
            glib::clone!(@weak self as this, @weak viewer => move |_| this.parent(&viewer)),
        );
        self.search.connect_search_changed(
            glib::clone!(@weak self as this, @weak viewer => move |_| this.render(&viewer, 0)),
        );
        self.search
            .connect_activate(glib::clone!(@weak self as this => move |_| this.table.grab_focus()));
        self.table.connect_row_activated(
            glib::clone!(@weak self as this, @weak viewer => move |_, row, _| {
                let archive = viewer.archive.borrow();
                let Some(dir) = archive.as_ref().and_then(|a| this.node(a, row))
                    .filter(|node| node.size.is_none()) else { return; };
                this.folder.replace(dir.path.clone());
                this.search.set_text("");
                this.render(&viewer, 0);
            }),
        );
        dialog.connect_key_press_event(glib::clone!(@weak self as this, @weak viewer =>
            @default-return glib::Propagation::Proceed, move |_, event| {
                use gdk::keys::constants as k;
                match event.keyval() {
                    k::BackSpace if this.table.is_focus() => this.parent(&viewer),
                    k::f if event.state().contains(gdk::ModifierType::CONTROL_MASK) => this.search.grab_focus(),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            }));
    }

    fn parent(&self, viewer: &Viewer) {
        if self.search.text().is_empty() {
            self.folder.borrow_mut().pop();
        } else {
            self.search.set_text("");
        }
        self.render(viewer, 0);
        self.table.grab_focus();
    }

    fn node<'a>(&self, archive: &'a Archive, row: &gtk::TreePath) -> Option<&'a catalog::Node> {
        let iter = self.store.iter(row)?;
        let index = self.store.value(&iter, 0).get::<u32>().ok()?;
        archive.nodes.get(index as usize)
    }

    pub(super) fn selected(&self, archive: &Archive) -> HashSet<PathBuf> {
        self.table
            .selection()
            .selected_rows()
            .0
            .iter()
            .filter_map(|row| self.node(archive, row).map(|node| node.path.clone()))
            .collect()
    }

    fn render(&self, viewer: &Viewer, page: usize) {
        let data = viewer.archive.borrow();
        let Some(archive) = data.as_ref() else { return };
        let folder = self.folder.borrow();
        let query = self.search.text().trim().to_lowercase();
        let inside = query.is_empty();
        let label = if inside && !folder.as_os_str().is_empty() {
            format!("{} / {}", basename(&archive.source), display(&folder))
        } else {
            basename(&archive.source)
        };
        self.path.set_text(&label);
        self.path.set_tooltip_text(Some(&label));
        self.up
            .set_sensitive(!folder.as_os_str().is_empty() || !inside);
        let mut count = 0;
        let start = page * PAGE;
        self.store.clear();
        for (i, node) in archive.nodes.iter().enumerate() {
            let matches = if inside {
                node.path.parent() == Some(folder.as_path())
            } else {
                node.folded.contains(&query)
            };
            if !matches {
                continue;
            }
            count += 1;
            if count <= start || count > start + PAGE {
                continue;
            }
            let name = if inside {
                basename(&node.path)
            } else {
                display(&node.path)
            };
            let tooltip = glib::markup_escape_text(&display(&node.path));
            let size = node.size.map_or_else(
                || tr("Folder").to_string(),
                |n| glib::format_size(n).to_string(),
            );
            let icon = if node.size.is_some() {
                "text-x-generic-symbolic"
            } else {
                "folder-symbolic"
            };
            self.store.insert_with_values(
                None,
                &[
                    (0, &(i as u32)),
                    (1, &name),
                    (2, &size),
                    (3, &icon),
                    (4, &tooltip),
                ],
            );
        }
        let range = if count == 0 {
            tr("No items").to_string()
        } else {
            format!("{}–{} / {}", start + 1, (start + PAGE).min(count), count)
        };
        let text = format!(
            "{range}   ·   {}  {}",
            tr("Archive total"),
            glib::format_size(archive.bytes)
        );
        self.page_label.set_text(&text);
        self.page_label.set_tooltip_text(Some(&text));
        self.page.set(page);
        self.prev.set_sensitive(page > 0);
        self.next.set_sensitive(start + PAGE < count);
        viewer.actions();
    }
}

impl Viewer {
    pub(super) fn build(
        owner: &Rc<Browser>,
        dialog: &gtk::Dialog,
        source: &Path,
        mode: Mode,
    ) -> Rc<Self> {
        let area = dialog.content_area();
        area.set_spacing(6);
        let body = ui::vbox(6);
        let navigation = match mode {
            Mode::Browse => {
                dialog.set_response_sensitive(ResponseType::Apply, false);
                Some(Navigation::build(&body, source))
            }
            Mode::Extract => {
                area.set_spacing(10);
                area.set_border_width(8);
                let title = ui::short(&basename(source), "card-title", 44);
                title.set_ellipsize(pango::EllipsizeMode::Middle);
                let source_path = display(source);
                title.set_tooltip_text(Some(&source_path));
                ui::accessible_name(&title, &source_path);
                body.add(&title);
                None
            }
        };
        let destination = gtk::Entry::new();
        destination.set_widget_name("lumen-archive-destination");
        destination.set_max_length(4096);
        let label = tr("Extract to a new folder");
        let prompt = ui::paragraph(label, "caption");
        prompt.set_mnemonic_widget(Some(&destination));
        ui::accessible_name(&destination, label);
        body.add(&prompt);
        if let Some(value) = catalog::default_folder(source).to_str() {
            destination.set_text(value);
            destination.set_position(-1);
        }
        body.add(&destination);
        if mode == Mode::Extract {
            destination.set_activates_default(true);
            body.add(&ui::paragraph(
                tr("Existing files and folders stay untouched."),
                "muted",
            ));
            area.add(&body);
        } else {
            area.pack_start(&ui::scroll(&body), true, true, 0);
        }
        let row = ui::hbox(6);
        let spinner = gtk::Spinner::new();
        let status = ui::paragraph(tr("Reading archive…"), "lumen-notice-text");
        status.set_widget_name("lumen-archive-status");
        if let Some(info) = status.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        row.add(&spinner);
        row.pack_start(&status, true, true, 0);
        area.add(&row);
        spinner.start();
        dialog.set_response_sensitive(ResponseType::Accept, false);
        Rc::new(Self {
            owner: Rc::downgrade(owner),
            window: dialog.downgrade(),
            loading: preview::Cancel::default(),
            job: RefCell::default(),
            archive: RefCell::default(),
            body,
            navigation,
            destination,
            status,
            spinner,
        })
    }

    pub(super) fn bind(self: &Rc<Self>, dialog: &gtk::Dialog) {
        if let Some(nav) = &self.navigation {
            nav.bind(self, dialog);
        }
        dialog.connect_response(glib::clone!(@weak self as this => move |window, response| {
            match response {
                ResponseType::Apply => this.start(false),
                ResponseType::Accept => this.start(true),
                ResponseType::None | ResponseType::DeleteEvent => (),
                _ => window.close(),
            }
        }));
        // The toplevel owns the view. Cancellation also covers destroying
        // a parent while the non-modal browser is still reading the file.
        let state = self.clone();
        dialog.connect_destroy(move |_| {
            state.loading.stop();
            if let Some(job) = state.job.take() {
                job.cancel();
            }
        });
    }

    pub(super) fn present_inventory(&self, archive: Arc<Archive>) {
        if archive.nodes.is_empty() {
            self.status.set_text(tr("This archive is empty."));
        } else if self.navigation.is_none() {
            self.status.set_text(&format!(
                "{} · {}",
                tr("Archive total"),
                glib::format_size(archive.bytes)
            ));
        } else {
            self.status.set_text("");
        }
        self.archive.replace(Some(archive));
        if let Some(nav) = &self.navigation {
            nav.render(self, 0);
        } else {
            self.actions();
        }
    }

    fn actions(&self) {
        let Some(dialog) = self.window.upgrade() else {
            return;
        };
        let can_extract = self.job.borrow().is_none()
            && self
                .archive
                .borrow()
                .as_ref()
                .is_some_and(|a| !a.nodes.is_empty());
        dialog.set_response_sensitive(ResponseType::Accept, can_extract);
        let Some(nav) = &self.navigation else { return };
        let selected = nav.table.selection().count_selected_rows() > 0;
        dialog.set_response_sensitive(ResponseType::Apply, can_extract && selected);
        if let Some(button) = dialog.widget_for_response(ResponseType::Apply) {
            let style = button.style_context();
            if can_extract && selected {
                style.add_class("primary");
            } else {
                style.remove_class("primary");
            }
        }
    }

    pub(super) fn busy(&self, running: bool) {
        self.body.set_sensitive(!running);
        self.actions();
        if let Some(button) = self
            .window
            .upgrade()
            .and_then(|window| window.widget_for_response(ResponseType::Close))
            .and_then(|widget| widget.downcast::<gtk::Button>().ok())
        {
            button.set_label(tr(if running { "Cancel" } else { "Close" }));
        }
        self.spinner.set_visible(running);
        if running {
            self.status.set_text(tr("Extracting…"));
            self.spinner.start();
        } else {
            self.spinner.stop();
        }
    }
}
