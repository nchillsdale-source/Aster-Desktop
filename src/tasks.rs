//! A horizontal strip shared by the taskbar and Dock. Pins work in both
//! previews. Live tasks come exclusively from the nested compositor.

mod button;
mod model;
mod order;
mod projects;
#[cfg(test)]
mod tests;

use crate::{
    launcher::{actions, App, Launcher},
    ui,
    windows::Windows,
};
use glib::{clone, Propagation};
use gtk::prelude::*;
use model::Window;
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::{Rc, Weak},
};

/// Match taskbar and overview icons through the same desktop-file rules.
/// A client-supplied identifier is never used as a file or icon path.
pub(crate) fn resolve_app(apps: &[App], app_id: &str) -> Option<String> {
    model::resolve(
        app_id,
        apps.iter()
            .map(|app| (app.id.as_str(), app.startup_class.as_deref())),
    )
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct Style {
    icon_size: i32,
    labels: bool,
    group: bool,
    zoom: bool,
}

impl Style {
    fn slot(self) -> i32 {
        self.icon_size + if self.zoom { 10 } else { 0 }
    }
}

pub struct Tasks {
    owner: Weak<Self>,
    builtins: OnceCell<order::Builtins>,
    order_revision: Rc<Cell<u64>>,
    shell: OnceCell<Weak<crate::shell::Shell>>,
    projects: RefCell<projects::Projects>,
    project_changed: RefCell<Option<Box<dyn Fn()>>>,
    launcher: Launcher,
    windows: Rc<Windows>,
    _pins: Rc<dyn Fn()>,
    live: RefCell<Vec<Window>>,
    tiles: RefCell<Vec<button::Tile>>,
    root: gtk::Box,
    content: gtk::Box,
    scroll: gtk::ScrolledWindow,
    back: gtk::Button,
    next: gtk::Button,
    max_width: Cell<i32>,
    style: Cell<Style>,
    menu: glib::WeakRef<gtk::Popover>,
    menu_changed: RefCell<Option<Box<dyn Fn()>>>,
}

impl Tasks {
    pub fn new(launcher: &Launcher, windows: Rc<Windows>) -> Rc<Self> {
        let root = ui::hbox(0);
        root.style_context().add_class("task-strip");
        // Host show_all calls should never make an empty strip take up space.
        root.set_no_show_all(true);
        let content = ui::hbox(3);
        let scroll = crate::ui::scroller();
        // The external controls page horizontally without a scrollbar that
        // would increase the panel height when another app starts.
        scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        scroll.set_kinetic_scrolling(false);
        scroll.add(&content);

        let arrow = |name, hint| {
            let button = gtk::Button::new();
            button.style_context().add_class("task-step");
            button.set_tooltip_text(Some(hint));
            button.add(&ui::icon(name, 14));
            button.show_all();
            button
        };
        let back = arrow("go-previous-symbolic", "Scroll tasks left");
        let next = arrow("go-next-symbolic", "Scroll tasks right");
        root.add(&back);
        root.add(&scroll);
        root.add(&next);
        scroll.show_all();

        let tasks = Rc::new_cyclic(|weak: &Weak<Self>| Self {
            owner: weak.clone(),
            builtins: OnceCell::new(),
            order_revision: Rc::default(),
            shell: OnceCell::new(),
            projects: RefCell::default(),
            project_changed: RefCell::default(),
            launcher: launcher.clone(),
            windows: windows.clone(),
            _pins: launcher.watch(clone!(@strong weak => move || {
                if let Some(strip) = weak.upgrade() { strip.render(); }
            })),
            live: RefCell::new(windows.list().into_iter().map(Window::from).collect()),
            tiles: RefCell::new(Vec::new()),
            root,
            content,
            scroll,
            back,
            next,
            max_width: Cell::new(300),
            style: Cell::new(Style {
                icon_size: 19,
                labels: true,
                group: true,
                zoom: false,
            }),
            menu: glib::WeakRef::new(),
            menu_changed: RefCell::new(None),
        });
        windows.connect_tasks_changed(clone!(@weak tasks => move || {
            tasks.refresh_windows();
        }));
        tasks.bind_scrolling();
        tasks.render();
        tasks
    }

    pub fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    pub fn style(&self, icon_size: i32, labels: bool, group: bool, zoom: bool, max_width: i32) {
        let style = Style {
            icon_size,
            labels: labels && max_width >= 120,
            group,
            zoom,
        };
        let previous = self.max_width.replace(max_width.max(0));
        if style != self.style.replace(style) {
            self.render();
        } else if previous != self.max_width.get() || self.builtins.get().is_some() {
            self.fit();
        }
    }

    pub fn spacing(&self, spacing: i32) {
        if self.content.spacing() != spacing {
            self.content.set_spacing(spacing);
            self.fit();
        }
    }

    /// A task popover may outlive its original button. Dismiss it before
    /// replacing pins so no action is accidentally applied to another set.
    pub fn dismiss_menu(&self) {
        if let Some(menu) = self.menu.upgrade() {
            menu.set_sensitive(false);
            menu.popdown();
        }
    }

    pub fn menu_open(&self) -> bool {
        self.menu.upgrade().is_some()
    }

    pub fn connect_menu_changed(&self, callback: impl Fn() + 'static) {
        self.menu_changed.replace(Some(Box::new(callback)));
    }

    fn present_menu(&self, menu: &gtk::Popover, body: &gtk::Box) {
        // A layer-shell panel can be only one button high. Place the native
        // Wayland popup outside it, toward the interior of the desktop.
        menu.set_constrain_to(gtk::PopoverConstraint::None);
        if self
            .root
            .parent()
            .is_some_and(|row| row.style_context().has_class("at-top"))
        {
            menu.set_position(gtk::PositionType::Bottom);
        }
        menu.style_context().add_class("task-popover");
        self.menu.set(Some(menu));
        menu.connect_closed(clone!(@strong self.owner as weak => move |menu| {
            if let Some(tasks) = weak.upgrade() {
                if tasks.menu.upgrade().as_ref() == Some(menu) {
                    tasks.menu.set(None);
                    if let Some(callback) = tasks.menu_changed.borrow().as_ref() {
                        callback();
                    }
                }
            }
        }));
        actions::present(menu, body);
        if let Some(callback) = self.menu_changed.borrow().as_ref() {
            callback();
        }
    }

    fn save_status(&self, saved: bool) {
        self.root
            .set_tooltip_text((!saved).then_some("Couldn’t save taskbar pins"));
        if !saved {
            eprintln!("Aster: couldn’t write taskbar pins to disk");
        }
    }

    /// Geometry changes do not affect task buttons. Rebuild the strip only
    /// when its membership or grouping could change. COSMIC often changes
    /// focus in two separate messages after a minimize request.
    fn refresh_windows(&self) {
        let incoming: Vec<_> = self.windows.list().into_iter().map(Window::from).collect();
        let old = self.live.replace(incoming);
        let live = self.live.borrow();
        if live.len() != old.len()
            || live
                .iter()
                .zip(&old)
                .any(|(now, was)| now.id != was.id || now.app_id != was.app_id)
        {
            self.retain_assignments();
            self.render();
            self.notify_projects();
            return;
        }
        if live
            .iter()
            .zip(&old)
            .any(|(now, was)| now.title != was.title)
        {
            self.notify_projects();
        }
        let changed: Vec<_> = live
            .iter()
            .zip(&old)
            .filter(|(now, was)| now != was)
            .map(|(now, _)| now.id)
            .collect();
        if !changed.is_empty() {
            for tile in self.tiles.borrow().iter() {
                if changed.iter().any(|id| tile.contains(*id)) {
                    tile.refresh(&live);
                }
            }
            if self.style.get().labels {
                self.fit();
            }
        }
    }

    fn render(&self) {
        // End any in-flight drag before building the new buttons. A gesture
        // cancellation callback can inspect the strip while GTK removes it.
        self.order_revision
            .set(self.order_revision.get().wrapping_add(1));
        let mut tiles = self.tiles.take();
        let focus = tiles.iter().find_map(button::Tile::focus);
        for child in self.content.children() {
            if !self.native(&child) {
                self.content.remove(&child);
            }
        }
        tiles.clear();
        let live = self.live.borrow();
        let pins = self.launcher.pins();
        if !pins.is_empty() || !live.is_empty() {
            // Keep GIO discovery lazy on a fresh, empty desktop.
            let apps = self.launcher.apps();
            // Filter before grouping so a pin never activates an unrelated
            // window of the same app from a different Aster project.
            let visible = self.visible_windows(&live);
            let items = model::arrange(pins, visible, self.style.get().group, |app_id| {
                resolve_app(&apps, app_id)
            });
            for item in items {
                let app = apps
                    .iter()
                    .find(|app| item.desktop_id.as_deref() == Some(&app.id));
                let tile = button::Tile::new(self, item, app);
                self.content.add(&tile.cell);
                tiles.push(tile);
            }
        }
        self.other_windows(&live);
        // Refreshing a pin or opening an unrelated app rebuilds these
        // buttons. Keep a keyboard user on the same shortcut or window,
        // never on a different app that happened to take the old slot.
        let restore = focus.and_then(|key| tiles.iter().find_map(|t| t.matching_button(&key)));
        self.tiles.replace(tiles);
        self.apply_order();
        self.content.show_all();
        self.fit();
        if let Some(button) = restore.filter(|button| button.is_mapped()) {
            button.grab_focus();
        }
    }

    fn fit(&self) {
        let width = self.max_width.get();
        let natural = self.content.preferred_width().1;
        if width == 0 || natural == 0 {
            self.root.hide();
            return;
        }
        // If only one slot fits, retain wheel and touchpad scrolling without
        // clipping the icon to make room for the optional arrow controls.
        let controls =
            self.back.preferred_width().1.max(18) + self.next.preferred_width().1.max(18);
        let arrows = natural > width && width >= controls + self.style.get().slot() + 12;
        self.back.set_visible(arrows);
        self.next.set_visible(arrows);
        let available = if arrows { width - controls } else { width };
        self.scroll.set_width_request(natural.min(available));
        self.root.show();
    }

    fn bind_scrolling(self: &Rc<Self>) {
        let adjustment = self.scroll.hadjustment();
        let update = clone!(@weak self as tasks => move |value: &gtk::Adjustment| {
            tasks.back.set_sensitive(value.value() > value.lower() + 0.5);
            tasks.next.set_sensitive(value.value() + value.page_size() < value.upper() - 0.5);
        });
        adjustment.connect_value_changed(update.clone());
        adjustment.connect_changed(update);

        for (button, sign) in [(&self.back, -1.0), (&self.next, 1.0)] {
            button.connect_clicked(clone!(@weak self as tasks => move |_| tasks.shift(sign)));
        }
        self.scroll
            .add_events(gdk::EventMask::SCROLL_MASK | gdk::EventMask::SMOOTH_SCROLL_MASK);
        self.scroll.connect_scroll_event(
            clone!(@weak self as tasks => @default-return Propagation::Proceed, move |_, event| {
                use gdk::ScrollDirection::*;
                let amount = match event.direction() {
                    Down | Right => 1.0,
                    Up | Left => -1.0,
                    Smooth => {
                        let (x, y) = event.delta();
                        if x.abs() > y.abs() { x } else { y }
                    }
                    _ => return Propagation::Proceed,
                };
                tasks.shift(amount);
                Propagation::Stop
            }),
        );
    }

    fn shift(&self, amount: f64) {
        let adjust = self.scroll.hadjustment();
        let slot = self.style.get().slot() + 12 + self.content.spacing();
        let step = if self.style.get().labels {
            slot + 64
        } else {
            slot
        };
        adjust.set_value(adjust.value() + amount * f64::from(step).min(adjust.page_size()));
    }
}
