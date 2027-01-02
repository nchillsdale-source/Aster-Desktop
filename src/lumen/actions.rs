//! Keyboard, toolbar and context menus share this dispatch path. An open
//! menu retains the exact paths it was opened for, even after a monitor
//! event reorders the file list. All mutations go through Operations.
use super::*;
use crate::launcher::actions as menus;
use std::{ffi::OsStr, fs, os::unix::fs::MetadataExt};

#[derive(Clone, Copy)]
pub(super) enum Action {
    Open,
    OpenWith,
    RunAppImage,
    InTab,
    InWindow,
    Project,
    Terminal,
    Parent,
    CopyPath,
    Copy,
    Cut,
    Paste,
    PasteInto,
    Rename,
    NewFile,
    NewFolder,
    Trash,
    Restore,
    EmptyBin,
    Properties,
    Hidden,
    Preview,
    Sidebar,
    Layout(views::Mode),
    ViewOptions,
    Find,
    EditLocation,
    Bookmark,
    Order(Order),
    Refresh,
    Help,
    FileTools,
    Extra(tools::Tool),
}

/// Follow a link only on an explicit Open. A shortcut outside the bin
/// can point at a deleted item, including through a relocated XDG folder.
/// Allow navigation into the bin itself, but never send it or its contents
/// to an external handler. Run both lookups away from the GTK thread.
pub(super) fn open_target(path: &Path, choose: bool) -> std::io::Result<Option<fs::Metadata>> {
    Ok(inspect_open(path, choose)?.map(|(meta, _)| meta))
}

fn inspect_open(path: &Path, choose: bool) -> std::io::Result<Option<(fs::Metadata, bool)>> {
    let resolved = path.canonicalize()?;
    let bins = operations::TrashPaths::load();
    if bins.contains(&resolved)
        && (choose || (resolved != bins.configured && resolved != bins.physical))
    {
        return Ok(None);
    }
    let meta = fs::metadata(&resolved)?;
    // A shortcut may hide the program suffix. Apply the explicit chooser
    // policy to both names before considering the normal document handler.
    let program = |name: &Path| {
        appimage::candidate(name)
            || name
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("desktop"))
    };
    let review = choose || meta.mode() & 0o111 != 0 || program(path) || program(&resolved);
    Ok(Some((meta, review)))
}

impl Browser {
    pub(super) fn act(self: &Rc<Self>, action: Action) {
        self.perform(action, self.folder(), self.selected());
    }

    pub(super) fn activate(self: &Rc<Self>, path: PathBuf) {
        self.open_checked(path, false);
    }

    fn open_checked(self: &Rc<Self>, path: PathBuf, choose: bool) {
        let bin = operations::trash_root();
        let item = self.physical(&path);
        if self.trash() || (item.starts_with(&bin) && (choose || item != bin)) {
            self.notice(tr("Restore this item before opening it."));
            return;
        }
        // Intercept AppImages before resolving links or consulting a MIME
        // handler. Regular folders with this suffix still open as folders.
        let image = appimage::candidate(&path);
        if image
            && !choose
            && settings::options().appimages
            && self.visible_entry(&path).is_some_and(|entry| !entry.folder)
        {
            self.review_appimage(path);
            return;
        }
        // Both Open and Open With resolve links on the worker, after the
        // user's explicit request. Never send a FIFO, socket or device to
        // an application chooser that might inspect its contents.
        let owner = Rc::downgrade(self);
        // An index and directory can be reused after closing a tab or
        // switching away and back while an external drive is responding.
        let epoch = self.navigation.get();
        glib::MainContext::default().spawn_local(async move {
            let copy = path.clone();
            let meta = gio::spawn_blocking(move || inspect_open(&copy, choose)).await;
            let Some(browser) = owner
                .upgrade()
                .filter(|b| b.navigation.get() == epoch && !b.closed.get())
            else {
                return;
            };
            match meta {
                Ok(Ok(None)) => browser.notice(tr("Restore this item before opening it.")),
                Ok(Ok(Some((info, _)))) if info.is_dir() && !choose => browser.change(path),
                Ok(Ok(Some((info, _)))) if info.is_dir() => browser.choose(path, &info).await,
                Ok(Ok(Some((info, review)))) if info.is_file() => {
                    if review {
                        browser.choose(path, &info).await;
                        return;
                    }
                    if browser.browsable_archive(&path) && settings::options().archives {
                        archive::show(&browser, path);
                        return;
                    }
                    let file = gio::File::for_path(&path);
                    let context = super::handler_context(&browser.view.root.display());
                    gio::AppInfo::launch_default_for_uri_async(
                        &file.uri(), context.as_ref(), gio::Cancellable::NONE,
                        glib::clone!(@weak browser => move |result| {
                            if let Err(error) = result {
                                browser.notice(&format!("{} {error}", tr("No default app opened this file. Try Open With.")));
                            }
                        }),
                    );
                }
                Ok(Ok(_)) => browser.notice(tr("Only regular files and folders can be opened.")),
                Ok(Err(error)) => browser.notice(&format!("{} {error}", tr("Could not open file."))),
                Err(_) => browser.notice(tr("Could not inspect file.")),
            }
        });
    }

    fn open_tool(&self, folder: &Path, project: bool) {
        let attempt = if project {
            if let Err(error) = crate::workspaces::folder(folder) {
                self.notice(&error);
                return;
            }
            crate::launch_view("--project", folder)
        } else {
            // Set cwd through the process API. No path or filename is ever
            // embedded in a shell command or a desktop Exec field.
            let Some(program) = [
                "konsole",
                "foot",
                "kgx",
                "gnome-terminal",
                "xfce4-terminal",
                "alacritty",
            ]
            .iter()
            .find_map(glib::find_program_in_path) else {
                self.notice(tr(
                    "No terminal application found. Install Konsole or foot.",
                ));
                return;
            };
            let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
            launcher.set_cwd(folder);
            let mut args = vec![program.as_os_str()];
            if program.file_name() == Some(OsStr::new("konsole")) {
                args.extend([OsStr::new("--workdir"), folder.as_os_str()]);
            }
            launcher.spawn(&args)
        };
        if let Err(error) = attempt {
            self.notice(&format!("{} {error}", tr("Could not start application.")));
        }
    }

    fn perform(self: &Rc<Self>, action: Action, dir: PathBuf, paths: Vec<PathBuf>) {
        use Action::*;
        if self.closed.get() || self.folder() != dir {
            return;
        }
        let one = if paths.len() == 1 {
            paths.first()
        } else {
            None
        };
        let op = &self.operations;
        let inside = self.trash();
        if matches!(action, Trash) && self.bin_root() {
            // Delete always targets a selection. It must never become a
            // shortcut to the separate, whole-bin destructive operation.
            self.notice(tr(
                "To remove everything, choose Empty Recycle Bin… and confirm.",
            ));
            return;
        }
        if (inside
            && matches!(
                action,
                Open | OpenWith
                    | RunAppImage
                    | InTab
                    | InWindow
                    | Project
                    | Terminal
                    | Cut
                    | Copy
                    | Paste
                    | PasteInto
                    | Rename
                    | NewFile
                    | NewFolder
                    | Trash
            ))
            || (!inside && matches!(action, Restore))
        {
            self.notice(tr(
                "Restore items before using them outside the Recycle Bin.",
            ));
            return;
        }
        match action {
            Extra(tool) => self.tool_selection(tool, paths),
            FileTools => self.file_tools(),
            Open => {
                if let Some(p) = one {
                    self.activate(p.clone());
                }
            }
            OpenWith => {
                if let Some(p) = one {
                    self.open_checked(p.clone(), true);
                }
            }
            RunAppImage => {
                if let Some(p) = one {
                    self.review_appimage(p.clone());
                }
            }
            InTab => self.new_tab(one.unwrap_or(&dir).clone()),
            InWindow => self.new_window(one.unwrap_or(&dir).clone()),
            Project | Terminal => self.open_tool(one.unwrap_or(&dir), matches!(action, Project)),
            Parent => {
                if let Some(p) = one {
                    if let Some(parent) = p.parent() {
                        let mut place = Place::at(parent.to_owned());
                        place.selected.push(p.clone());
                        self.go(place);
                    }
                }
            }
            CopyPath => {
                let selected = if paths.is_empty() {
                    std::slice::from_ref(&dir)
                } else {
                    paths.as_slice()
                };
                let text = selected
                    .iter()
                    .map(|p| {
                        p.to_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| gio::File::for_path(p).uri().to_string())
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&text);
            }
            Copy if !paths.is_empty() => op.copy(paths.iter().map(|p| self.physical(p)).collect()),
            Cut if !paths.is_empty() => self.cut(paths),
            Paste | NewFile | NewFolder => {
                let Some(stamp) = self.listing.borrow().folder_stamp else {
                    self.notice(tr("The destination changed. Choose the folder again."));
                    return;
                };
                let folder = self.physical(&dir);
                match action {
                    Paste => op.paste(folder, stamp),
                    NewFile => op.new_file(folder, stamp),
                    _ => op.new_folder(folder, stamp),
                }
            }
            PasteInto => {
                if let Some(entry) = one
                    .and_then(|path| self.visible_entry(path))
                    .filter(|entry| entry.folder)
                {
                    op.paste(self.physical(&entry.path), entry.stamp);
                }
            }
            Rename | Trash if !paths.is_empty() => {
                let Some(mut items) = self.captured_items(&paths) else {
                    self.notice(tr("Selection changed. Refresh the folder and try again."));
                    return;
                };
                if matches!(action, Trash) {
                    op.trash(items);
                } else if items.len() == 1 {
                    op.rename(items.remove(0));
                }
            }
            Restore if !paths.is_empty() && self.physical(&dir) == operations::trash_root() => {
                op.restore(paths.iter().map(|p| self.physical(p)).collect())
            }
            EmptyBin if self.bin_root() && self.view.empty_bin.is_sensitive() => {
                self.notice("");
                self.focus_files();
                // Ignore the menu selection and any search filter. Reject
                // a stale request even after leaving and returning to this
                // folder while the worker was taking its snapshot.
                let navigation = self.navigation.get();
                op.empty_bin(glib::clone!(@weak self as browser => @default-return false, move || {
                    !browser.closed.get() && browser.navigation.get() == navigation && browser.bin_root()
                }));
            }
            Properties => self.properties(one.unwrap_or(&dir)),
            Hidden => {
                self.tabs.borrow_mut()[self.active.get()]
                    .place
                    .revealed
                    .clear();
                self.prefs.borrow_mut().hidden ^= true;
                self.save(|prefs, current| prefs.hidden = current.hidden);
                self.refresh();
            }
            Preview | Sidebar if self.is_split() => {
                self.show_side(if matches!(action, Preview) {
                    split::Side::Preview
                } else {
                    split::Side::Places
                });
            }
            Preview | Sidebar => {
                let mut prefs = self.prefs.borrow_mut();
                let compact = self.compact.get();
                if matches!(action, Preview) {
                    prefs.preview = !self.preview.root.is_visible();
                    if prefs.preview && compact {
                        prefs.sidebar = false;
                    }
                } else {
                    prefs.sidebar = !prefs.sidebar;
                    if prefs.sidebar && compact {
                        prefs.preview = false;
                    }
                }
                drop(prefs);
                self.layout(self.view.root.allocated_width());
                self.save(|prefs, current| {
                    prefs.sidebar = current.sidebar;
                    prefs.preview = current.preview;
                });
            }
            Layout(mode) => {
                self.change_view(views::Change::Layout(mode));
                self.focus_files();
            }
            ViewOptions => self.view_options(),
            Find => {
                if self.view.search_row.is_visible() {
                    self.end_search();
                } else {
                    self.find();
                }
            }
            EditLocation => self.edit_location(),
            Bookmark => self.toggle_bookmark(),
            Order(key) => {
                let mut prefs = self.prefs.borrow_mut();
                prefs.descending = if prefs.order == key {
                    !prefs.descending
                } else {
                    matches!(key, model::Order::Modified | model::Order::Size)
                };
                prefs.order = key;
                drop(prefs);
                self.save(|prefs, current| {
                    prefs.order = current.order;
                    prefs.descending = current.descending;
                });
                self.remember_for_reflow();
                self.scan();
            }
            Refresh => {
                self.notice("");
                self.preview.stop();
                self.thumbnails.retry_misses();
                self.recount_folder_sizes();
                self.drive_space.invalidate();
                self.watch();
                self.refresh();
            }
            Help => self.instructions(),
            _ => (),
        }
    }

    pub(super) fn menu(
        self: &Rc<Self>,
        anchor: &impl IsA<gtk::Widget>,
        point: Option<(i32, i32)>,
        global: bool,
    ) {
        use Action::*;
        let popover = if global {
            menus::popup(anchor, anchor)
        } else {
            menu::context(anchor.as_ref(), point)
        };
        ui::accessible_name(
            &popover,
            tr(if global { "Lumen Menu" } else { "File actions" }),
        );
        let body = ui::vbox(1);
        body.set_widget_name("lumen-context");
        body.style_context().add_class("lumen-menu");
        let dir = self.folder();
        let paths = Rc::new(if global { vec![] } else { self.selected() });
        let guard = tools::Guard::new(self, &paths);
        let folder = self.target_folder(&paths).is_some();
        let item = |text: &str, symbol: &str, action| {
            let choose = menus::action(
                &popover,
                symbol,
                tr(text),
                glib::clone!(@weak self as browser, @strong dir, @strong paths, @strong guard => move || {
                    let across = matches!(action, Extra(Tool::CopyAcross | Tool::MoveAcross));
                    if guard.valid(&browser, &paths, across) {
                        browser.perform(action, dir.clone(), (*paths).clone());
                    }
                }),
            );
            if let Extra(tool) = action {
                choose.set_widget_name(&format!("lumen-menu-{}", tool.widget()));
                choose.set_sensitive(self.allowed(tool, &paths, folder));
            }
            if matches!(action, EmptyBin) {
                choose.set_widget_name("lumen-menu-empty-bin");
                choose.set_sensitive(self.view.empty_bin.is_sensitive());
            }
            if matches!(action, RunAppImage) {
                choose.set_widget_name("lumen-menu-run-appimage");
            }
            if matches!(action, ViewOptions) {
                choose.set_widget_name("lumen-menu-view-options");
            }
            menu::style(&choose, action);
            body.add(&choose);
        };
        let line = || body.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let inside = self.trash();
        let extra = |tool: tools::Tool| item(tool.label(self.is_split()), tool.icon(), Extra(tool));
        use tools::Tool;
        if global {
            item("New Tab", "tab-new-symbolic", InTab);
            item("New Window", "window-new-symbolic", InWindow);
            if !inside {
                item("New Folder", "folder-new-symbolic", NewFolder);
                item("New File", "document-new-symbolic", NewFile);
            } else if self.bin_root() {
                item("Empty Recycle Bin…", "user-trash-symbolic", EmptyBin);
            }
            line();
            item("Edit Location", "document-edit-symbolic", EditLocation);
            item("Add or Remove Bookmark", "non-starred-symbolic", Bookmark);
            item("File Tools…", "aster-tools", FileTools);
            line();
            item("View Options…", "aster-settings", ViewOptions);
            extra(Tool::Split);
            item(
                if self.prefs.borrow().hidden {
                    "Hide Hidden Files"
                } else {
                    "Show Hidden Files"
                },
                "view-conceal-symbolic",
                Hidden,
            );
            let thumbnails = gtk::CheckButton::with_label(tr("Show File Thumbnails"));
            thumbnails.set_widget_name("lumen-show-thumbnails");
            thumbnails.set_active(self.thumbnails.enabled());
            thumbnails.connect_toggled(
                glib::clone!(@weak self as browser, @weak popover => move |toggle| {
                    if toggle.is_mapped() {
                        popover.popdown();
                        browser.save_thumbnails(toggle.is_active());
                    }
                }),
            );
            body.add(&thumbnails);
            body.add(&self.folder_size_menu(&popover));
            item("Toggle Preview", ui::symbolic::PREVIEW_PANE, Preview);
            item("Toggle Places", "sidebar-show-symbolic", Sidebar);
            line();
            for (key, title) in model::Order::ALL {
                let prefs = self.prefs.borrow();
                let direction = if key != prefs.order {
                    ""
                } else if prefs.descending {
                    " ↓"
                } else {
                    " ↑"
                };
                item(
                    &format!("{} {}{direction}", tr("Sort by"), tr(title)),
                    "view-sort-ascending-symbolic",
                    Order(key),
                );
            }
            line();
            item("Keyboard Shortcuts", "input-keyboard-symbolic", Help);
        } else if inside {
            if !paths.is_empty() && self.physical(&dir) == operations::trash_root() {
                item("Restore", "edit-undo-symbolic", Restore);
            }
            item("Refresh", "view-refresh-symbolic", Refresh);
            if paths.len() <= 1 {
                item("Properties", "document-properties-symbolic", Properties);
            }
            // Keep whole-bin actions separate from restoring just the
            // selected items, even when only one result is visible.
            if self.bin_root() {
                line();
                item("Empty Recycle Bin…", "user-trash-symbolic", EmptyBin);
            }
        } else {
            let entry = match paths.as_slice() {
                [path] => self.visible_entry(path),
                _ => None,
            };
            let directory = paths.is_empty() || entry.as_ref().is_some_and(|e| e.folder);
            if paths.len() == 1 {
                item("Open", "document-open-symbolic", Open);
                if appimage::candidate(&paths[0])
                    && entry
                        .as_ref()
                        .is_some_and(|e| !e.folder && !e.link && e.kind != "Special")
                {
                    item(
                        "Run AppImage…",
                        "media-playback-start-symbolic",
                        RunAppImage,
                    );
                }
                item("Open With…", "application-x-executable-symbolic", OpenWith);
                if !directory && self.browsable_archive(&paths[0]) {
                    extra(Tool::Archive);
                    if let Some(extract) = archive::extract_action(self, &popover, &paths, &guard) {
                        body.add(&extract);
                    }
                }
                if directory {
                    extra(Tool::OpenAcross);
                }
            }
            // Blank space belongs to this folder. Put creation and paste
            // first, keeping launch actions and metadata in separate groups.
            if paths.is_empty() {
                item("New Folder", "folder-new-symbolic", NewFolder);
                item("New File", "document-new-symbolic", NewFile);
                item("Paste Here", "edit-paste-symbolic", Paste);
                line();
            }
            if directory {
                item("Open in New Tab", "tab-new-symbolic", InTab);
                item("Open in New Window", "window-new-symbolic", InWindow);
                item("Open in Terminal", "utilities-terminal-symbolic", Terminal);
                item("Open as Aster Project", "aster-projects", Project);
            } else if paths.len() == 1 && paths[0].parent() != Some(dir.as_path()) {
                item("Show in Folder", "folder-open-symbolic", Parent);
            }
            if paths.len() <= 1 {
                line();
            }
            if !paths.is_empty() {
                item("Cut", "edit-cut-symbolic", Cut);
                item("Copy", "edit-copy-symbolic", Copy);
                if directory {
                    item("Paste into Folder", "edit-paste-symbolic", PasteInto);
                } else {
                    item("Paste Here", "edit-paste-symbolic", Paste);
                }
            }
            item("Copy Path", "edit-copy-symbolic", CopyPath);
            if !paths.is_empty() {
                if paths.len() == 1 {
                    item("Rename…", "document-edit-symbolic", Rename);
                } else {
                    extra(Tool::Batch);
                }
                if self.is_split() {
                    extra(Tool::CopyAcross);
                    extra(Tool::MoveAcross);
                }
                line();
                extra(Tool::Add);
                extra(Tool::Tags);
            } else {
                extra(Tool::Shelf);
            }
            item("File Tools…", "aster-tools", FileTools);
            line();
            if paths.len() <= 1 {
                item("Properties", "document-properties-symbolic", Properties);
            }
            if !paths.is_empty() {
                item("Move to Recycle Bin…", "user-trash-symbolic", Trash);
            }
        }
        self.present_menu(
            &popover,
            &body,
            if global {
                menu::Kind::Commands
            } else {
                menu::Kind::Context
            },
        );
    }

    fn sheet(&self, title: &str, icon: &str, height: i32, content: &impl IsA<gtk::Widget>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        // Reserve the normal content height before asynchronous metadata
        // arrives. Otherwise the dialog fits only the one-line placeholder.
        let dialog = view::dialog(&window, title, icon, (470, height), &[]);
        let scroll = ui::scroll(content);
        dialog.content_area().pack_start(&scroll, true, true, 0);
        // The previous Close footer was the default response. Preserve its
        // Return shortcut even though the header now owns the only button.
        dialog.connect_key_press_event(|dialog, event| {
            use gdk::keys::constants as key;
            if matches!(event.keyval(), key::Return | key::KP_Enter) {
                dialog.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.connect_response(|dialog, response| {
            if response != gtk::ResponseType::DeleteEvent {
                dialog.close();
            }
        });
        dialog.show_all();
    }

    pub(super) fn properties(&self, path: &Path) {
        let body = ui::vbox(11);
        body.set_margin(12);
        let title = ui::paragraph(&basename(path), "title");
        title.set_selectable(true);
        body.add(&title);
        let full = ui::paragraph(&display(path), "muted");
        full.set_selectable(true);
        body.add(&full);
        body.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let details = ui::paragraph(tr("Reading metadata…"), "lumen-properties");
        details.set_widget_name("lumen-metadata");
        details.set_selectable(true);
        body.add(&details);
        self.sheet(tr("Properties"), "document-properties-symbolic", 340, &body);
        let weak = details.downgrade();
        let file = path.to_owned();
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || metadata(&file)).await;
            if let Some(label) = weak.upgrade() {
                label.set_text(&match result {
                    Ok(Ok(text)) => text,
                    Ok(Err(e)) => format!("{} {e}", tr("Could not read file properties.")),
                    _ => tr("Property lookup stopped.").into(),
                });
            }
        });
    }

    fn instructions(&self) {
        let body = ui::vbox(6);
        body.set_margin(10);
        for (label, key) in [
            ("New Tab / Window", "Ctrl+T / Ctrl+N"),
            ("Switch Tabs", "Ctrl+Tab / Ctrl+Shift+Tab"),
            ("Close Tab", "Ctrl+W"),
            ("Back / Forward / Up", "Alt+Left / Right / Up"),
            ("Find by Name / Location", "Ctrl+F / Ctrl+L"),
            ("Bookmark / Hidden Files", "Ctrl+D / Ctrl+H"),
            ("Split View / Switch Pane", "F3 / F6"),
            ("File Tools", "F8"),
            ("Add to Shelf", "Ctrl+Shift+A"),
            ("File Shelf", "Ctrl+Shift+S"),
            ("Transfer Manager", "Ctrl+J"),
            ("Color Tag", "Ctrl+Shift+T"),
            ("Batch Rename", "F2"),
            ("Connect to Server", "Ctrl+K"),
            ("Show Preview / Places", "F4 / F9"),
            ("Resize Places", "Shift+F9"),
            ("Details / Icons", "Ctrl+1 / Ctrl+2"),
            ("Compact / Tiles / Gallery", "Ctrl+3 / 4 / 5"),
            ("Larger / Smaller Icons", "Ctrl++ / Ctrl+−"),
            ("Reset Icon Size", "Ctrl+0"),
            ("New Folder / File", "Ctrl+Shift+N / Ctrl+Shift+F"),
            ("Select All on This Page", "Ctrl+A"),
            ("Copy / Cut / Paste", "Ctrl+C / X / V"),
            ("Copy Path", "Ctrl+Shift+C"),
            ("Rename / Properties", "F2 / Alt+Enter"),
            ("Move to Recycle Bin", "Del"),
            ("Refresh / Lumen Menu", "F5 / F10"),
        ] {
            let row = ui::hbox(12);
            row.pack_start(&ui::paragraph(tr(label), "muted"), true, true, 0);
            row.add(&ui::label(tr(key), "accent"));
            body.add(&row);
        }
        self.sheet(tr("Lumen Shortcuts"), "input-keyboard-symbolic", 426, &body);
    }
}

fn metadata(path: &Path) -> std::io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    let mut lines = Vec::new();
    if meta.is_symlink() {
        lines.push(format!("Link to    {}", display(&fs::read_link(path)?)));
    } else if meta.is_dir() {
        lines.push("Folder".into());
    } else if meta.is_file() {
        let mime = model::file_type(path);
        lines.push(gio::content_type_get_description(&mime).to_string());
        lines.push(format!(
            "Size    {}  ({} bytes)",
            glib::format_size(meta.len()),
            meta.len()
        ));
        lines.push(format!(
            "On disk    {}",
            glib::format_size(meta.blocks().saturating_mul(512))
        ));
    } else {
        lines.push("Special file".into());
    }
    if let Ok(time) = glib::DateTime::from_unix_local(meta.mtime())
        .and_then(|t| t.format("%B %e, %Y at %H:%M:%S"))
    {
        lines.push(format!("Modified    {time}"));
    }
    lines.push(format!(
        "Owner UID    {}     Group GID    {}",
        meta.uid(),
        meta.gid()
    ));
    lines.push(format!("Unix permissions    {:04o}", meta.mode() & 0o7777));
    if let Some((_, Some(original))) = operations::trash_name(path) {
        lines.push(format!("Original    {}", display(&original)));
    }
    Ok(lines.join("\n\n"))
}

#[test]
fn opening_a_shortcut_retains_the_target_review_policy() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    let shortcut = dir.path().join("Reference.txt");
    for (name, review) in [
        ("Note.txt", false),
        ("Example.DeSkToP", true),
        ("Example.AppImage", true),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, b"example").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&path, &shortcut).unwrap();
        assert_eq!(inspect_open(&shortcut, false).unwrap().unwrap().1, review);
        assert!(inspect_open(&shortcut, true).unwrap().unwrap().1);
        fs::remove_file(&shortcut).unwrap();
    }
}

/// Exercise the app chooser without launching any applications. Only the
/// disposable Wayland fixture supplies its MIME database and HOME.
#[test]
#[ignore = "scripts/test-wayland browser_dialogs"]
fn browser_dialogs() {
    use gdk::prelude::MonitorExt;
    use std::time::Instant;

    fn settle() {
        let deadline = Instant::now() + Duration::from_millis(160);
        while Instant::now() < deadline {
            if !glib::MainContext::default().iteration(false) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    // Simulate reopening on a smaller output than the previous one.
    std::env::set_var("XDG_CONFIG_HOME", "/case/fixture/lumen-dialogs");
    gtk::init().unwrap();
    styles();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("Notes.txt");
    fs::write(&file, "Test document").unwrap();
    let restore = |width, height| {
        config::save(
            "lumen",
            &Preferences {
                width,
                height,
                ..Preferences::default()
            },
        )
        .unwrap();
        let browser = Browser::open(None, folder.path().to_owned());
        let window = browser.window.upgrade().unwrap();
        settle();
        (browser, window)
    };
    let (oversized, large) = restore(8192, 4320);
    let output = large.display().monitor(0).unwrap().workarea();
    let (width, height) = large.default_size();
    assert!(width < output.width() && height < output.height());
    view::check_header(&large, None).emit_clicked();
    settle();
    assert!(oversized.closed.get());

    // Wayland compositors can decline programmatic resizes. Exercise the
    // real compact startup path by restoring a saved size on the next open.
    let (browser, window) = restore(560, 390);
    let close = view::check_header(&window, None);
    assert!(browser.view.new_tab.is_mapped() && browser.view.more.is_mapped());
    assert!(
        window.size().0 <= 600,
        "browser too wide: {:?}",
        window.size()
    );
    assert!(browser.compact.get());
    assert!(!browser.view.reload.is_visible() && !browser.view.add.is_visible());
    for button in [
        &browser.view.back,
        &browser.view.up,
        &browser.view.find,
        &browser.view.preview,
    ] {
        assert!(button.is_mapped() && button.allocated_width() >= 16);
    }
    tests::capture_window(&window, "narrow");

    let check = |name: &str| {
        settle();
        let dialog = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Dialog>().ok())
            .find(|w| w.is_mapped() && w.transient_for().as_ref() == Some(&window))
            .expect("missing Lumen dialog");
        assert!(dialog
            .widget_for_response(gtk::ResponseType::Close)
            .is_none());
        let close = view::check_header(dialog.upcast_ref(), Some(&window));
        assert!(
            dialog.size().0 <= 520,
            "dialog too wide: {:?}",
            dialog.size()
        );
        tests::capture_window(dialog.upcast_ref(), name);
        (dialog, close)
    };

    browser.instructions();
    let (help, dismiss) = check("shortcuts");
    assert!(help.size().1 >= 360);
    dismiss.emit_clicked();
    settle();
    assert!(!help.is_mapped());
    browser.properties(&file);
    let (properties, dismiss) = check("properties");
    assert!(properties.size().1 >= 300, "only the placeholder fits");
    dismiss.emit_clicked();
    settle();
    assert!(!properties.is_mapped());
    // Special files must never reach the app chooser. In particular,
    // reading this FIFO would block forever with no writer.
    let fifo = folder.path().join("pipe.txt");
    use std::os::unix::ffi::OsStrExt;
    let raw = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
    // SAFETY: raw is the NUL-terminated path in this disposable directory.
    assert_eq!(unsafe { libc::mkfifo(raw.as_ptr(), 0o600) }, 0);
    browser.open_checked(fifo, true);
    settle();
    assert!(browser.view.message.text().contains("regular files"));
    browser.open_checked(file, true);
    let (chooser, _) = check("chooser");
    assert_eq!(chooser.widget_name(), "lumen-chooser");
    for response in [gtk::ResponseType::Ok, gtk::ResponseType::Cancel] {
        assert!(chooser.widget_for_response(response).unwrap().is_mapped());
    }
    chooser.response(gtk::ResponseType::Cancel);
    settle();
    assert!(!chooser.is_mapped());
    close.emit_clicked();
    settle();
    assert!(browser.closed.get());
}
