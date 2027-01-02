//! Places are addresses, not open folders. No per-tab directory watchers or
//! background thumbnailers. Query project metadata and XDG places once on the
//! worker, then refresh the sidebar only when the relevant data changes.
use super::icons::{Icon, Size};
use super::*;

#[derive(Clone)]
pub(super) struct Link {
    name: String,
    icon: Icon,
    path: PathBuf,
    project: bool,
}

fn static_links() -> Vec<Link> {
    use glib::UserDirectory::*;
    let home = glib::home_dir();
    let mut entries = Vec::new();
    for (dir, title, icon) in [
        (Documents, "Documents", Icon::Documents),
        (Downloads, "Downloads", Icon::Downloads),
        (Pictures, "Pictures", Icon::Pictures),
        (Videos, "Videos", Icon::Videos),
        (Music, "Music", Icon::Tracks),
    ] {
        let path = glib::user_special_dir(dir).unwrap_or_else(|| home.join(title));
        if path != home && path.is_dir() {
            entries.push(Link {
                name: title.into(),
                icon,
                path,
                project: false,
            });
        }
    }
    // Load only the local index. Listing a project in the sidebar never
    // enables its AI permissions or enumerates that project's files.
    let book = crate::workspaces::Registry::load().0;
    for project in book.list().iter().filter(|project| !project.archived) {
        if let Some(path) = &project.root {
            entries.push(Link {
                name: project.name.clone(),
                icon: Icon::Project,
                path: path.clone(),
                project: true,
            });
        }
    }
    entries
}

impl Browser {
    pub(super) fn connect_places(self: &Rc<Self>) {
        self.connect_devices();
        self.load_links();
        let dir = gio::File::for_path(config::directory());
        if let Ok(monitor) =
            dir.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        {
            let handler = monitor.connect_changed(glib::clone!(@weak self as browser => move |_, file, destination, _| {
                if [Some(file),destination].into_iter().flatten().any(|f| f.basename().as_deref() == Some(Path::new("workspaces.json"))) {
                    browser.load_links();
                }
            }));
            self.connections
                .borrow_mut()
                .push((monitor.upcast(), handler));
        }
    }

    fn load_links(self: &Rc<Self>) {
        let generation = self.link_generation.get().wrapping_add(1);
        self.link_generation.set(generation);
        let owner = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let Ok(links) = gio::spawn_blocking(static_links).await else {
                return;
            };
            if let Some(browser) = owner
                .upgrade()
                .filter(|b| b.link_generation.get() == generation && !b.closed.get())
            {
                browser.links.replace(links);
                browser.places();
            }
        });
    }

    pub(super) fn place_row(
        &self,
        title: &str,
        symbol: Icon,
        compact: bool,
        detail: Option<&gtk::Label>,
    ) -> (gtk::Box, gtk::Button) {
        let row = ui::hbox(1);
        let b = gtk::Button::new();
        b.style_context().add_class("lumen-place");
        b.set_widget_name(&format!("lumen-place-{title}"));
        let body = ui::hbox(10);
        let pixbuf = self.icons.borrow_mut().get(symbol, Size::Sidebar);
        body.add(&gtk::Image::from_pixbuf(pixbuf.as_ref()));
        let label = ui::short(title, "lumen-place-name", if compact { 10 } else { 14 });
        if symbol == Icon::Bookmarks && !compact {
            label.set_line_wrap(true);
            label.set_lines(2);
        }
        body.pack_start(&label, true, true, 0);
        if let Some(detail) = detail {
            // Use the entire button width for storage, even in a narrow
            // pane. Keep the icon and name aligned with the other places.
            b.style_context().add_class("lumen-drive");
            ui::accessible_name(&b, title);
            label.set_tooltip_text(None);
            let content = ui::vbox(2);
            content.add(&body);
            content.add(detail);
            b.add(&content);
        } else {
            b.add(&body);
        }
        row.pack_start(&b, true, true, 0);
        (row, b)
    }

    pub(super) fn link_folder(self: &Rc<Self>, b: &gtk::Button, path: PathBuf) {
        if path == self.folder() {
            b.style_context().add_class("selected");
        }
        b.set_tooltip_text(Some(&display(&path)));
        b.connect_clicked(glib::clone!(@weak self as browser, @strong path => move |_| browser.change(path.clone())));
        b.connect_button_press_event(glib::clone!(@weak self as browser, @strong path => @default-return glib::Propagation::Proceed, move |_, event| {
            if event.button() == 2 {
                browser.activate_pane();
                browser.new_tab(path.clone());
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }));
        if !path.starts_with(operations::trash_root()) {
            self.accept_drop(b, Some(path));
        }
    }

    fn link(self: &Rc<Self>, title: &str, symbol: Icon, path: PathBuf, removable: bool) {
        let (row, b) = self.place_row(title, symbol, removable, None);
        self.link_folder(&b, path.clone());
        if removable {
            let remove = view::button("forget", "window-close-symbolic", tr("Remove Bookmark"));
            remove.connect_clicked(
                glib::clone!(@weak self as browser => move |_| browser.bookmark(&path,false)),
            );
            row.add(&remove);
        }
        self.view.places.add(&row);
    }

    pub(super) fn places(self: &Rc<Self>) {
        if self.closed.get() {
            return;
        }
        let area = &self.view.places;
        for child in area.children() {
            area.remove(&child);
        }
        let heading = |name| area.add(&ui::label(tr(name), "lumen-place-heading"));
        heading("PLACES");
        self.link(tr("Home"), Icon::Home, glib::home_dir(), false);
        let links = self.links.borrow();
        // Translate standard places on the UI thread only. Project names
        // and bookmarks below come from the user and stay untouched.
        for link in links.iter().filter(|l| !l.project) {
            self.link(tr(&link.name), link.icon, link.path.clone(), false);
        }
        self.link(
            tr("Recycle Bin"),
            Icon::Recycle,
            operations::trash_root(),
            false,
        );
        if self.show_searches.get() {
            let title = tr("Saved Searches");
            let (row, button) = self.place_row(title, Icon::Bookmarks, false, None);
            button.set_widget_name("lumen-saved-searches");
            button.set_tooltip_text(Some(title));
            ui::accessible_name(&button, title);
            button.connect_clicked(
                glib::clone!(@weak self as browser=>move |_|browser.saved_searches()),
            );
            area.add(&row);
        }
        let prefs = self.prefs.borrow();
        if !prefs.favorites.is_empty() {
            heading("BOOKMARKS");
            for path in &prefs.favorites {
                self.link(&basename(path), Icon::Bookmarks, path.clone(), true);
            }
        }
        if links.iter().any(|l| l.project) {
            heading("PROJECTS");
            for link in links.iter().filter(|l| l.project) {
                self.link(&link.name, link.icon, link.path.clone(), false);
            }
        }
        heading("DEVICES");
        area.add(&self.view.drive_list);
        self.device_links();
        let (row, button) = self.place_row(tr("Network…"), Icon::Network, false, None);
        button.set_tooltip_text(Some(tr("Connect to Server · Ctrl+K")));
        ui::accessible_name(&button, tr("Connect to Server"));
        button.connect_clicked(
            glib::clone!(@weak self as browser=>move |_|network::show(&browser,"")),
        );
        area.add(&row);
        area.show_all();
        let star = &self.view.bookmark;
        let saved = prefs.favorites.contains(&self.folder());
        if let Some(image) = star.child().and_then(|c| c.downcast::<gtk::Image>().ok()) {
            image.set_icon_name(Some(if saved {
                "starred-symbolic"
            } else {
                "non-starred-symbolic"
            }));
        }
        star.set_tooltip_text(Some(if saved {
            tr("Remove Bookmark · Ctrl+D")
        } else {
            tr("Bookmark This Folder · Ctrl+D")
        }));
        view::state(star, saved);
    }

    pub(super) fn toggle_bookmark(self: &Rc<Self>) {
        let path = self.folder();
        let add = !self.prefs.borrow().favorites.contains(&path);
        self.bookmark(&path, add);
    }

    fn bookmark(self: &Rc<Self>, path: &Path, add: bool) {
        if add && network::transient(&self.physical(path)) {
            self.notice(tr("This network address lasts only for this login. Use Connect to Server to reconnect."));
            return;
        }
        if path.to_str().is_none() {
            self.notice(tr("The folder name cannot be saved as a UTF-8 bookmark."));
            return;
        }
        // Merge the latest bookmarks from any other Lumen window.
        let mut saved = Preferences::load();
        if add {
            if saved.favorites.len() >= 128 {
                self.notice(tr("Remove a bookmark before adding another."));
                return;
            }
            if !saved.favorites.iter().any(|p| p == path) {
                saved.favorites.push(path.to_owned());
            }
        } else {
            saved.favorites.retain(|p| p != path);
        }
        if let Err(error) = config::save("lumen", &saved) {
            self.notice(&format!("{} {error}", tr("Could not save bookmark.")));
            return;
        }
        if let Some(peer) = self.peer() {
            peer.prefs
                .borrow_mut()
                .favorites
                .clone_from(&saved.favorites);
            peer.places();
        }
        self.prefs.borrow_mut().favorites = saved.favorites;
        self.places();
    }
}
