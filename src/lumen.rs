//! Lumen is an on-demand file browser, shipped in the Aster executable.
//! A separate application ID gives it a genuine Wayland toplevel, independent
//! focus and window controls, and no file monitors while it is closed.
mod actions;
mod associations;
mod devices;
mod icons;
mod input;
mod listing;
mod model;
mod mount;
mod navigation;
mod operations;
mod places;
mod preview;
pub(crate) mod thumbnail_settings;
mod thumbnails;
mod transfer;
mod view;
mod views;

use crate::{config, locale::tr, ui};
use gtk::prelude::*;
use model::{basename, display, Listing, Order, Place, Preferences, Scan, Tab};
use operations::Operations;
use preview::Preview;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use view::View;

pub(crate) const APP_ID: &str = "io.asterdesktop.Lumen";
pub(crate) const APP_PATH: &str = "/io/asterdesktop/Lumen";
pub(crate) const HANDLER_LAUNCHED: &str = "HandlerLaunched";

/// Lumen runs separately. Its viewer launches still belong on the preview
/// taskbar. Address the running shell directly without starting it or
/// broadcasting file names, URIs or arguments. The full desktop already
/// receives real window information from its own compositor.
pub(crate) fn handler_context(display: &gdk::Display) -> Option<gdk::AppLaunchContext> {
    let context = display.app_launch_context()?;
    if std::env::var_os("ASTER_NESTED").is_none() {
        context.connect_launched(|_, info, data| {
            let Some(id) = info.id() else { return };
            let Some(bus) = gio::Application::default().and_then(|app| app.dbus_connection())
            else {
                return;
            };
            let _ = bus.emit_signal(
                Some(crate::SHELL_ID),
                APP_PATH,
                APP_ID,
                HANDLER_LAUNCHED,
                Some(&(id.as_str(), crate::launcher::launch_pid(data)).to_variant()),
            );
        });
    }
    Some(context)
}

fn styles() {
    crate::accessibility::install(true);
}

/// Use the same location as Places → Recycle bin, even before the user
/// has deleted their first file. Lumen renders a missing Trash as empty.
/// Dispatching a trash: URI through the host would open its file manager.
pub(crate) fn open_bin() -> Result<gio::Subprocess, glib::Error> {
    crate::launch_view("--files", &operations::trash_root())
}

pub(crate) fn run() -> glib::ExitCode {
    // The file manager and the programs it opens have no use for AI keys.
    for name in ["CODEX_API_KEY", "ANTHROPIC_API_KEY", "GEMINI_API_KEY"] {
        std::env::remove_var(name);
    }
    let mut args = std::env::args_os().skip(2);
    let path = args.next().map_or_else(glib::home_dir, PathBuf::from);
    if path.as_os_str().is_empty() || args.next().is_some() {
        eprintln!("Usage: ./lumen [FOLDER]");
        return glib::ExitCode::FAILURE;
    }
    // Percent-encoded file URIs preserve non-UTF-8 bytes and the caller's
    // working directory over GApplication's cross-process activation.
    let uri = gio::File::for_path(path).uri();
    glib::set_application_name("Lumen");
    let app = gtk::Application::new(Some(APP_ID), gio::ApplicationFlags::HANDLES_OPEN);
    app.connect_startup(|_| {
        // Lumen has its own GTK process and does not run shell startup.
        crate::locale::initialize();
        styles();
    });
    app.connect_activate(|app| {
        Browser::open(Some(app), glib::home_dir());
    });
    app.connect_open(|app, files, _| {
        for file in files {
            if let Some(path) = file.path() {
                Browser::open(Some(app), path);
            }
        }
    });
    // GTK 3 derives its Wayland app_id from the program name. Match
    // the desktop file so Overview and the taskbar resolve the same icon.
    app.run_with_args(&[APP_ID, uri.as_str()])
}

/// Drive every selection and operation from the active tab's model. Handler
/// closures use weak references. The destroy signal owns the one strong
/// reference and releases it before any delayed callback can resume.
struct Browser {
    window: glib::WeakRef<gtk::Window>,
    view: View,
    preview: Rc<Preview>,
    thumbnails: thumbnails::Thumbnails,
    operations: Rc<Operations>,
    prefs: RefCell<Preferences>,
    views: Cell<views::Options>,
    views_watch: RefCell<Option<gio::FileMonitor>>,
    tabs: RefCell<Vec<Tab>>,
    active: Cell<usize>,
    listing: RefCell<Listing>,
    page: Cell<usize>,
    rendering: Cell<bool>,
    current: RefCell<Option<Arc<AtomicBool>>>,
    reload: RefCell<Option<glib::SourceId>>,
    changed_during_scan: Cell<bool>,
    scan_departures: RefCell<Vec<PathBuf>>,
    monitor: RefCell<Option<gio::FileMonitor>>,
    icons: Rc<RefCell<icons::Cache>>,
    volumes: gio::VolumeMonitor,
    device_refresh: Cell<bool>,
    /// An eject requested in this window already has an operation status.
    /// Distinguish its removal signal from an unexpected unplug.
    releasing: RefCell<Option<PathBuf>>,
    navigation: Cell<u64>,
    links: RefCell<Vec<places::Link>>,
    link_generation: Cell<u64>,
    connections: RefCell<Vec<(glib::Object, glib::SignalHandlerId)>>,
    compact: Cell<bool>,
    layout_state: Cell<Option<(u8, bool, bool, views::Mode)>>,
    divider_save: Cell<Option<glib::SourceId>>,
    closed: Cell<bool>,
}

impl Browser {
    fn open(application: Option<&gtk::Application>, folder: PathBuf) -> Rc<Self> {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_application(application);
        let prefs = Preferences::load();
        let view = View::new(&window, &prefs);
        let operations = Operations::new(&window);
        view.root.pack_start(&operations.widget(), false, true, 0);
        let icons = Rc::new(RefCell::new(icons::Cache::default()));
        let preview = Preview::new(icons.clone());
        // Preview hides at compact widths. Let the compositor offer that
        // size while all three panes are still visible, including on the
        // first configure and when leaving a maximized window. The divider
        // continues to honor the saved width whenever Preview is visible.
        view.split.pack2(&preview.root, false, true);
        preview.root.show_all();
        let this = Rc::new(Self {
            window: window.downgrade(),
            view,
            operations,
            preview,
            thumbnails: thumbnails::Thumbnails::default(),
            prefs: RefCell::new(prefs),
            views: Cell::default(),
            views_watch: RefCell::default(),
            active: Cell::new(0),
            tabs: RefCell::new(vec![Tab::new(folder)]),
            listing: RefCell::default(),
            page: Cell::new(0),
            rendering: Cell::new(false),
            current: RefCell::default(),
            reload: RefCell::default(),
            changed_during_scan: Cell::new(false),
            scan_departures: RefCell::default(),
            monitor: RefCell::default(),
            icons,
            volumes: gio::VolumeMonitor::get(),
            device_refresh: Cell::new(false),
            releasing: RefCell::default(),
            navigation: Cell::new(0),
            links: RefCell::default(),
            link_generation: Cell::new(0),
            connections: RefCell::default(),
            compact: Cell::new(false),
            layout_state: Cell::new(None),
            divider_save: Cell::default(),
            closed: Cell::new(false),
        });
        this.connect(&window);
        this.connect_views();
        this.connect_thumbnails();
        this.connect_places();
        window.connect_delete_event(glib::clone!(@weak this => @default-return glib::Propagation::Proceed, move |window, _| {
            if !this.operations.can_close() {
                return glib::Propagation::Stop;
            }
            this.save_geometry(window);
            glib::Propagation::Proceed
        }));
        let owner = RefCell::new(Some(this.clone()));
        window.connect_destroy(move |_| {
            if let Some(browser) = owner.take() {
                browser.closed.set(true);
                if let Some(timer) = browser.divider_save.take() {
                    timer.remove();
                    browser.save_divider();
                }
                browser.cancel_scan();
                browser.stop_monitor();
                if let Some(watch) = browser.views_watch.take() {
                    watch.cancel();
                }
                browser.thumbnails.close();
                browser.preview.stop();
                for (source, handler) in browser.connections.take() {
                    source.disconnect(handler);
                }
            }
        });
        this.restore();
        this.layout(window.default_size().0);
        window.show();
        window.present();
        this
    }

    fn folder(&self) -> PathBuf {
        self.tabs.borrow()[self.active.get()].place.folder.clone()
    }

    fn trash(&self) -> bool {
        self.within(&operations::trash_root())
    }

    /// A folder *inside* the bin is read-only too, but only its root can
    /// offer a command that acts on the entire bin. A scan may have resolved
    /// a bookmark to the root even when its displayed address is different.
    fn bin_root(&self) -> bool {
        let tabs = self.tabs.borrow();
        let place = &tabs[self.active.get()].place;
        place.resolved.as_ref().unwrap_or(&place.folder) == &operations::trash_root()
    }

    fn update_bin_action(&self) {
        let root = self.bin_root();
        let action = &self.view.empty_bin;
        let enabled = root && self.listing.borrow().bin_has_items && !self.operations.busy();
        if !enabled && action.is_focus() {
            self.focus_files();
        }
        action.set_sensitive(enabled);
        action.set_visible(root);
        self.view
            .space
            .set_visible(!root && self.view.root.allocated_width() >= 730);
    }

    fn within(&self, root: &Path) -> bool {
        self.tabs.borrow()[self.active.get()].place.within(root)
    }

    fn physical(&self, path: &Path) -> PathBuf {
        self.tabs.borrow()[self.active.get()].place.physical(path)
    }

    fn notice(&self, text: &str) {
        self.view.message.set_text(text);
        self.view.notice.set_visible(!text.is_empty());
    }

    fn save(&self) {
        // Another open window may have changed the bookmarks or been
        // resized since this one opened. Only write our view preferences.
        let persisted = Preferences::load();
        let mut view = self.prefs.borrow().clone();
        view.favorites = persisted.favorites;
        view.width = persisted.width;
        view.height = persisted.height;
        // An older window changing its sort order must not undo a divider
        // drag that was saved from a different Lumen window.
        view.preview_width = persisted.preview_width;
        if let Err(e) = config::save("lumen", &view) {
            self.notice(&format!("Could not save Lumen preferences. {e}"));
        }
    }

    fn save_divider(&self) {
        let mut prefs = Preferences::load();
        prefs.preview_width = self.prefs.borrow().preview_width;
        if let Err(error) = config::save("lumen", &prefs) {
            eprintln!("Lumen could not save the preview width. {error}");
        }
    }

    fn save_geometry(&self, window: &gtk::Window) {
        if !crate::shell::remember_app_windows() {
            return;
        }
        // A maximized or tiled window should never become the default size
        // for a normal window. Save on close instead of on every resize.
        if window.window().is_some_and(|w| {
            w.state().intersects(
                gdk::WindowState::MAXIMIZED
                    | gdk::WindowState::FULLSCREEN
                    | gdk::WindowState::TILED,
            )
        }) {
            return;
        }
        let (width, height) = window.size();
        let original = self.prefs.borrow();
        if width < 530 || height < 380 || (width, height) == (original.width, original.height) {
            return;
        }
        let mut latest = Preferences::load();
        latest.width = width;
        latest.height = height;
        if let Err(error) = config::save("lumen", &latest) {
            eprintln!("Lumen could not save the window size. {error}");
        }
    }

    fn layout(&self, width: i32) {
        let prefs = self.prefs.borrow();
        let v = &self.view;
        // A size allocation can fire many times during a split-pane drag.
        // Visibility and styling change only across a width threshold or
        // when the user changes one of the three view switches.
        let band = [590, 635, 695, 730, 790].partition_point(|&edge| width >= edge) as u8;
        let mode = self.views.get().mode;
        let state = Some((band, prefs.preview, prefs.sidebar, mode));
        if self.layout_state.replace(state) == state {
            return;
        }
        let compact = width < 790;
        self.compact.set(compact);
        // On a small window users can switch the side pane using F9 or F4
        // without allowing either one to squeeze out the file list.
        let preview = prefs.preview && (!compact || !prefs.sidebar);
        let places = prefs.sidebar;
        v.sidebar.set_visible(places);
        self.preview.root.set_visible(preview);
        view::state(&v.toggle, places);
        view::state(&v.preview, preview);
        // The options button always exposes every layout. At narrow widths
        // trade only the redundant shortcuts for a usable location field.
        for button in [&v.list, &v.grid] {
            button.set_visible(width >= 635);
        }
        view::state(&v.list, mode == views::Mode::Details);
        view::state(&v.grid, mode == views::Mode::Icons);
        view::state(
            &v.options,
            !matches!(mode, views::Mode::Details | views::Mode::Icons),
        );
        v.reload.set_visible(width >= 695);
        v.add.set_visible(width >= 635);
        v.bookmark.set_visible(width >= 590);
        v.space
            .set_visible(width >= 730 && !v.empty_bin.is_visible());
        let style = v.bar.style_context();
        if compact {
            style.add_class("compact");
        } else {
            style.remove_class("compact");
        }
    }
}

#[cfg(test)]
mod tests;
