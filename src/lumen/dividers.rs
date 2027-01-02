//! Both side panes remember their width in logical pixels. The file view
//! takes the remaining space. Never persist a clamp imposed by the window.
use super::{model, thumbnail_settings, Browser, Preferences};
use crate::{config, locale::tr, ui};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

// Settings runs in a different process. A dedicated preference keeps a
// width edit there from overwriting bookmarks or geometry in lumen.json.
const KEY: &str = "lumen-sidebar";
pub(super) const MIN: i32 = 144;
const DEFAULT: i32 = 188;
const MAX: i32 = 8192;

fn load() -> i32 {
    config::load::<Option<i32>>(KEY)
        .unwrap_or(DEFAULT)
        .clamp(MIN, MAX)
}

#[derive(Default)]
pub(super) struct State {
    places: Cell<i32>,
    places_save: RefCell<Option<glib::SourceId>>,
    preview_save: RefCell<Option<glib::SourceId>>,
    watch: RefCell<Option<gio::FileMonitor>>,
}

#[derive(Clone, Copy)]
enum Pane {
    Places,
    Preview,
}

impl Pane {
    fn timer(self, state: &State) -> &RefCell<Option<glib::SourceId>> {
        match self {
            Self::Places => &state.places_save,
            Self::Preview => &state.preview_save,
        }
    }

    fn save(self, browser: &Browser) {
        let result = match self {
            Self::Places => config::save(KEY, &browser.dividers.places.get()),
            Self::Preview => {
                let mut prefs = Preferences::load();
                prefs.preview_width = browser.prefs.borrow().preview_width;
                config::save("lumen", &prefs)
            }
        };
        if let Err(error) = result {
            let message = format!("{} {error}", tr("Could not save Lumen settings."));
            if browser.closed.get() {
                eprintln!("{message}");
            } else {
                browser.notice(&message);
            }
        }
    }

    fn connect(self, browser: &Rc<Browser>, split: &gtk::Paned, side: &gtk::Box) {
        // GtkPaned reports the first child's width. The right pane needs
        // the remaining width, excluding the theme's actual handle size.
        let restoring = Rc::new(Cell::new(false));
        split.connect_size_allocate(glib::clone!(@weak browser, @weak side, @strong restoring => move |split, _| {
            if !side.is_visible() || split.min_position() > split.max_position() {
                return;
            }
            let target = match self {
                Self::Places => browser.dividers.places.get(),
                Self::Preview => split.position() + side.allocated_width() - browser.prefs.borrow().preview_width,
            }.clamp(split.min_position(), split.max_position());
            if target != split.position() {
                restoring.set(true);
                split.set_position(target);
                restoring.set(false);
            }
        }));
        split.connect_position_notify(glib::clone!(@weak browser, @weak side => move |split| {
            use gdk::EventType::*;
            if restoring.get() || browser.closed.get() || !side.is_mapped() {
                return;
            }
            let Some(event) = gtk::current_event() else { return };
            let editing = match event.event_type() {
                MotionNotify => event.state().is_some_and(|s| s.contains(gdk::ModifierType::BUTTON1_MASK)),
                TouchUpdate => true,
                KeyPress => split.has_focus(),
                _ => false,
            };
            if !editing {
                return;
            }
            match self {
                Self::Places => browser.dividers.places.set(split.position().clamp(MIN, MAX)),
                Self::Preview => {
                    let Some(left) = split.child1() else { return };
                    let available = left.allocated_width() + side.allocated_width();
                    browser.prefs.borrow_mut().preview_width =
                        (available - split.position()).clamp(model::PREVIEW_MIN, MAX);
                }
            }
            // Each divider owns its debounce so moving one never discards
            // a pending change to the other. Flush both on close.
            if let Some(previous) = self.timer(&browser.dividers).take() {
                previous.remove();
            }
            let timer = glib::timeout_add_local_once(Duration::from_millis(160),
                glib::clone!(@weak browser => move || {
                    self.timer(&browser.dividers).take();
                    self.save(&browser);
                }));
            self.timer(&browser.dividers).replace(Some(timer));
        }));
    }
}

impl Browser {
    pub(super) fn connect_dividers(self: &Rc<Self>) {
        let v = &self.view;
        let changed = glib::clone!(@weak self as browser => move || {
            if browser.dividers.places_save.borrow().is_none() {
                let width = load();
                if browser.dividers.places.replace(width) != width {
                    // The preferred sizes did not change, so queue_resize()
                    // alone can leave an already allocated window unchanged.
                    browser.view.places_split.set_position(width);
                }
            }
        });
        self.dividers
            .watch
            .replace(thumbnail_settings::observe(KEY, changed.clone()));
        changed();
        Pane::Places.connect(self, &v.places_split, &v.sidebar);
        Pane::Preview.connect(self, &v.split, &self.preview.root);
    }

    pub(super) fn flush_dividers(&self) {
        if let Some(watch) = self.dividers.watch.take() {
            watch.cancel();
        }
        for pane in [Pane::Places, Pane::Preview] {
            if let Some(timer) = pane.timer(&self.dividers).take() {
                timer.remove();
                pane.save(self);
            }
        }
    }
}

/// A numeric alternative to dragging, also usable when Lumen is closed.
pub(super) fn panel() -> gtk::Box {
    let title = tr("Places Sidebar Width");
    let help = tr("Drag the divider beside Places and Devices, or press Shift+F9 in Lumen and use the arrow keys. Narrow windows temporarily limit the width.");
    let group = ui::preferences::group(title);
    let row = ui::hbox(8);
    let width = gtk::SpinButton::with_range(MIN as f64, MAX as f64, 1.);
    width.set_widget_name("lumen-sidebar-width");
    width.set_numeric(true);
    width.set_width_chars(5);
    width.set_alignment(0.5);
    width.set_height_request(44);
    ui::accessible_name(&width, tr("Places Sidebar Width in Pixels"));
    if let Some(info) = width.accessible() {
        info.set_description(help);
    }
    let reset = ui::button(tr("Reset Width"), "secondary");
    reset.set_widget_name("lumen-sidebar-reset");
    reset.set_height_request(44);
    row.add(&width);
    row.add(&ui::label("px", "pref-help"));
    row.pack_end(&reset, false, false, 0);
    group.add(&row);
    group.add(&ui::paragraph(help, "pref-help"));
    let error = ui::paragraph(tr("Could not save Lumen settings."), "warning");
    error.set_widget_name("lumen-sidebar-error");
    error.set_no_show_all(true);
    if let Some(info) = error.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    group.add(&error);

    let syncing = Rc::new(Cell::new(false));
    let reflect = glib::clone!(@weak width, @strong syncing => move || {
        syncing.set(true);
        width.set_value(load() as f64);
        syncing.set(false);
    });
    width.connect_value_changed(glib::clone!(@strong reflect, @weak error => move |field| {
        if syncing.get() || !field.is_mapped() { return; }
        if config::save(KEY, &field.value_as_int()).is_err() {
            reflect();
            error.show();
        } else {
            error.hide();
        }
    }));
    reset.connect_clicked(glib::clone!(@weak width => move |_| width.set_value(DEFAULT as f64)));
    let watch = Rc::new(RefCell::new(None));
    group.connect_map(glib::clone!(@strong watch => move |_| {
        watch.replace(thumbnail_settings::observe(KEY, reflect.clone()));
        reflect();
    }));
    group.connect_unmap(move |_| {
        if let Some(monitor) = watch.take() {
            monitor.cancel();
        }
    });
    group
}
