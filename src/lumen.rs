//! Lumen is an on-demand file browser, shipped in the Aster executable.
//! A separate application ID gives it a genuine Wayland toplevel, independent
//! focus and window controls. No Lumen process runs while it is closed.
mod actions;
mod appimage;
mod archive;
mod associations;
mod batch;
mod devices;
mod dividers;
pub(crate) mod file_manager;
mod folder_sizes;
mod icons;
mod input;
mod inspect;
mod listing;
mod menu;
mod model;
pub(crate) mod mount;
mod navigation;
mod network;
mod operations;
pub(crate) use operations::transfers;
mod places;
mod preview;
mod search;
mod settings;
pub(crate) use settings::search_controls;
mod shelf;
mod split;
mod tags;
pub(crate) mod thumbnail_settings;
mod thumbnails;
mod tools;
mod transfer;
mod view;
pub(crate) use views::{default_view_profiles, view_icon_pixels};
mod views;

use crate::{config, locale::tr, ui};
pub(crate) use folder_sizes::session::keep as keep_folder_cache;
use gtk::prelude::*;
pub(crate) use icons::Cache as SearchIcons;
use model::{basename, display, Listing, Order, Place, Preferences, Scan, Tab};
use operations::Operations;
pub(crate) use operations::TrashPaths;
use preview::Preview;
pub(crate) use preview::{
    process as decoder, review_attachment, review_screenshot, screenshot_preferences,
};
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

fn launch_uris(mode: &str) -> Option<Vec<String>> {
    if mode == "--lumen-request" {
        return file_manager::read_request();
    }
    let mut args = std::env::args_os().skip(2);
    let path = args.next().map_or_else(glib::home_dir, PathBuf::from);
    if path.as_os_str().is_empty() || args.next().is_some() {
        eprintln!("Usage: ./lumen [FOLDER]");
        return None;
    }
    // Percent-encoded file URIs preserve non-UTF-8 bytes and the caller's
    // working directory over GApplication's cross-process activation.
    let uri = if mode == "--lumen-tool" {
        settings::shortcut(path.to_str()?)?
    } else {
        gio::File::for_path(path).uri().into()
    };
    Some(vec![uri])
}

pub(crate) fn run(mode: &str) -> glib::ExitCode {
    // The file manager and the programs it opens have no use for AI keys.
    for name in ["CODEX_API_KEY", "ANTHROPIC_API_KEY", "GEMINI_API_KEY"] {
        std::env::remove_var(name);
    }
    let Some(mut args) = launch_uris(mode) else {
        return glib::ExitCode::FAILURE;
    };
    glib::set_application_name("Lumen");
    let app = gtk::Application::new(Some(APP_ID), gio::ApplicationFlags::HANDLES_OPEN);
    app.connect_startup(|app| {
        // Lumen has its own GTK process and does not run shell startup.
        crate::locale::initialize();
        styles();
        folder_sizes::session::connect(app);
    });
    app.connect_activate(|app| {
        Browser::open(Some(app), glib::home_dir());
    });
    app.connect_open(|app, files, _| {
        if file_manager::open(app, files) {
            return;
        }
        for file in files {
            if let Some(path) = file.path() {
                Browser::open(Some(app), path);
            } else {
                settings::launch(app, &file.uri());
            }
        }
    });
    // GTK 3 derives its Wayland app_id from the program name. Match
    // the desktop file so Overview and the taskbar resolve the same icon.
    args.insert(0, APP_ID.into());
    app.run_with_args(&args)
}

/// Drive every selection and operation from the active tab's model. Handler
/// closures use weak references. The destroy signal owns the one strong
/// reference and releases it before any delayed callback can resume.
struct Browser {
    window: glib::WeakRef<gtk::Window>,
    view: View,
    frame: Rc<view::Frame>,
    pane: split::Pane,
    preview: Rc<Preview>,
    thumbnails: thumbnails::Thumbnails,
    folder_sizes: folder_sizes::State,
    operations: Rc<Operations>,
    prefs: RefCell<Preferences>,
    views: Cell<views::Options>,
    remember_views: Cell<bool>,
    show_searches: Cell<bool>,
    search_dialog: Cell<bool>,
    views_watch: RefCell<Option<gio::FileMonitor>>,
    tools_watch: RefCell<Option<gio::FileMonitor>>,
    tabs: RefCell<Vec<Tab>>,
    active: Cell<usize>,
    listing: RefCell<Listing>,
    loaded: Cell<bool>,
    tags: tags::State,
    page: Cell<usize>,
    rendering: Cell<bool>,
    current: RefCell<Option<Arc<AtomicBool>>>,
    pending_tool: Cell<Option<(u64, &'static str)>>,
    reviewing_appimage: Cell<bool>,
    reload: RefCell<Option<glib::SourceId>>,
    changed_during_scan: Cell<bool>,
    scan_departures: RefCell<Vec<PathBuf>>,
    monitor: RefCell<Option<gio::FileMonitor>>,
    icons: Rc<RefCell<icons::Cache>>,
    volumes: std::cell::OnceCell<gio::VolumeMonitor>,
    finding_devices: Cell<bool>,
    device_refresh: Cell<bool>,
    drive_space: devices::Space,
    /// An eject requested in this window already has an operation status.
    /// Distinguish its removal signal from an unexpected unplug.
    releasing: RefCell<Option<PathBuf>>,
    navigation: Cell<u64>,
    links: RefCell<Vec<places::Link>>,
    link_generation: Cell<u64>,
    connections: RefCell<Vec<(glib::Object, glib::SignalHandlerId)>>,
    compact: Cell<bool>,
    layout_state: Cell<Option<(u8, bool, bool, views::Mode)>>,
    dividers: dividers::State,
    layout_pending: Cell<bool>,
    closed: Cell<bool>,
}

impl Browser {
    fn open(application: Option<&gtk::Application>, folder: PathBuf) -> Rc<Self> {
        Self::open_at(application, Place::at(folder))
    }

    fn open_at(application: Option<&gtk::Application>, place: Place) -> Rc<Self> {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_application(application);
        let prefs = Preferences::load();
        let frame = Rc::new(view::Frame::new(&window, &prefs));
        let operations = Operations::new(&window);
        frame.root.pack_start(&operations.widget(), false, true, 0);
        let this = Self::make_pane(&window, place, prefs, frame, operations, false);
        this.connect_frame(&window);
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
                browser.close_pane();
                if let Some(other) = browser.peer() {
                    other.close_pane();
                }
            }
        });
        this.restore();
        this.layout(window.default_size().0);
        if settings::options().split {
            this.toggle_split();
        }
        window.show();
        window.present();
        this
    }

    fn make_pane(
        window: &gtk::Window,
        place: Place,
        prefs: Preferences,
        frame: Rc<view::Frame>,
        operations: Rc<Operations>,
        right: bool,
    ) -> Rc<Self> {
        let view = View::new(&frame, right);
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
            frame,
            pane: split::Pane::new(right),
            operations,
            preview,
            thumbnails: thumbnails::Thumbnails::default(),
            folder_sizes: folder_sizes::State::default(),
            prefs: RefCell::new(prefs),
            views: Cell::default(),
            remember_views: Cell::new(settings::options().remember_views),
            show_searches: Cell::new(true),
            search_dialog: Cell::new(false),
            views_watch: RefCell::default(),
            tools_watch: RefCell::default(),
            active: Cell::new(0),
            tabs: RefCell::new(vec![Tab::from_place(place)]),
            listing: RefCell::default(),
            loaded: Cell::new(false),
            tags: tags::State::default(),
            page: Cell::new(0),
            rendering: Cell::new(false),
            current: RefCell::default(),
            pending_tool: Cell::new(None),
            reviewing_appimage: Cell::new(false),
            reload: RefCell::default(),
            changed_during_scan: Cell::new(false),
            scan_departures: RefCell::default(),
            monitor: RefCell::default(),
            icons,
            volumes: std::cell::OnceCell::new(),
            finding_devices: Cell::new(false),
            device_refresh: Cell::new(false),
            drive_space: devices::Space::default(),
            releasing: RefCell::default(),
            navigation: Cell::new(0),
            links: RefCell::default(),
            link_generation: Cell::new(0),
            connections: RefCell::default(),
            compact: Cell::new(false),
            layout_state: Cell::new(None),
            dividers: dividers::State::default(),
            layout_pending: Cell::new(false),
            closed: Cell::new(false),
        });
        this.connect(window);
        this.connect_views();
        this.connect_tool_settings();
        this.connect_tags();
        this.connect_thumbnails();
        this.connect_places();
        this
    }

    fn close_pane(&self) {
        self.closed.set(true);
        self.flush_dividers();
        self.drive_space.close();
        self.cancel_scan();
        self.stop_monitor();
        if let Some(watch) = self.views_watch.take() {
            watch.cancel();
        }
        if let Some(watch) = self.tools_watch.take() {
            watch.cancel();
        }
        self.tags.close();
        self.thumbnails.close();
        self.preview.stop();
        for (source, handler) in self.connections.take() {
            source.disconnect(handler);
        }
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

    fn save(&self, edit: impl FnOnce(&mut Preferences, &Preferences)) {
        // Panes have independent live options. Persist only the group the
        // user changed, retaining newer preferences in other tabs/windows.
        let mut saved = Preferences::load();
        edit(&mut saved, &self.prefs.borrow());
        if let Err(e) = config::save("lumen", &saved) {
            self.notice(&format!("{} {e}", tr("Could not save Lumen settings.")));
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

    // Mapping a previously hidden child while its parent is allocating
    // can leave GtkPaned with its old bounds and an unmapped sidebar.
    // Coalesce pane and window resize signals and use the final allocation.
    fn queue_layout(self: &Rc<Self>) {
        if self.layout_pending.replace(true) {
            return;
        }
        glib::idle_add_local_once(glib::clone!(@weak self as browser => move || {
            browser.layout_pending.set(false);
            if !browser.closed.get() && browser.view.root.get_visible() {
                browser.layout(browser.view.root.allocated_width());
            }
        }));
    }

    fn layout(&self, width: i32) {
        let width = self.visible_width(width);
        let prefs = self.prefs.borrow();
        let v = &self.view;
        // A size allocation can fire many times during a split-pane drag.
        // Visibility and styling change only across a width threshold or
        // when the user changes one of the three view switches.
        let band =
            [340, 430, 520, 590, 635, 695, 730, 790].partition_point(|&edge| width >= edge) as u8;
        let mode = self.views.get().mode;
        let state = Some((band, prefs.preview, prefs.sidebar, mode));
        if self.layout_state.replace(state) == state {
            return;
        }
        let compact = width < 790;
        self.compact.set(compact);
        // On a small window users can switch the side pane using F9 or F4
        // without allowing either one to squeeze out the file list.
        let (places, preview) = if self.is_split() {
            (
                self.pane.side.get() == split::Side::Places && width >= 430,
                self.pane.side.get() == split::Side::Preview && width >= 520,
            )
        } else {
            (prefs.sidebar, prefs.preview && (!compact || !prefs.sidebar))
        };
        drop(prefs);
        // The paned container still wraps Files when its first child is
        // hidden. Never leave keyboard focus on a divider that disappeared.
        if !places && v.places_split.is_focus() {
            self.focus_files();
        }
        v.range.set_visible(width >= 340);
        v.empty_bin.set_label(if width >= 430 {
            tr("Empty Recycle Bin…")
        } else {
            ""
        });
        v.toggle.set_visible(width >= 430);
        v.preview.set_visible(width >= 520);
        v.forward.set_visible(width >= 340);
        v.find.set_visible(width >= 340);

        v.sidebar.set_visible(places);
        self.preview.root.set_visible(preview);
        view::state(&v.toggle, places);
        view::state(&v.preview, preview);
        // F10 → View Options exposes every layout even when a narrow
        // toolbar has no room for the Details and Icons shortcuts.
        for button in [&v.list, &v.grid] {
            button.set_visible(width >= 635);
        }
        view::state(&v.list, mode == views::Mode::Details);
        view::state(&v.grid, mode == views::Mode::Icons);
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
