//! The taskbar and Dock share a scrollable strip. The compositor owns real
//! windows. The standalone preview gets a separate source of launch shortcuts.

mod button;
mod model;
mod order;
mod preview;
mod projects;
#[cfg(test)]
mod tests;

use crate::{
    launcher::{Change, Launcher, Observer},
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
    _pins: Rc<Observer>,
    preview: RefCell<Option<Rc<preview::Launches>>>,
    live: RefCell<Vec<Window>>,
    tiles: RefCell<Vec<button::Tile>>,
    // Keep an ID, never a button. A workspace switch or a late app ID
    // can replace the entire strip before GTK allocates the new tile.
    reveal: RefCell<Option<button::Focus>>,
    reveal_queued: Cell<bool>,
    fit_queued: Cell<bool>,
    root: gtk::Box,
    start: gtk::Box,
    content: gtk::Box,
    scroll: gtk::ScrolledWindow,
    back: gtk::Button,
    next: gtk::Button,
    max_width: Cell<i32>,
    style: Cell<Style>,
    presenting: Cell<bool>,
    menu: glib::WeakRef<gtk::Popover>,
    menu_changed: RefCell<Option<Box<dyn Fn()>>>,
}

impl Tasks {
    pub fn new(launcher: &Launcher, windows: Rc<Windows>) -> Rc<Self> {
        let root = ui::hbox(0);
        root.style_context().add_class("task-strip");
        // Host show_all calls should never make an empty strip take up space.
        root.set_no_show_all(true);
        // A Start button at the leading edge stays reachable when the
        // adjacent shortcuts scroll. Its actual placement follows the
        // user's saved order in apply_order().
        let start = ui::hbox(0);
        start.set_no_show_all(true);
        root.add(&start);
        let content = ui::hbox(3);
        let scroll = crate::ui::scroller();
        // The external controls page horizontally without a scrollbar that
        // would increase the panel height when another app starts.
        scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        scroll.set_kinetic_scrolling(false);
        scroll.set_widget_name("panel-task-scroll");
        scroll.add(&content);

        let arrow = |name| {
            let button = gtk::Button::new();
            button.style_context().add_class("task-step");
            button.set_focus_on_click(false);
            button.add(&ui::icon(name, 14));
            button.show_all();
            button
        };
        let back = arrow("go-previous-symbolic");
        let next = arrow("go-next-symbolic");
        root.add(&back);
        root.add(&scroll);
        root.add(&next);
        scroll.show_all();

        let live: Vec<_> = windows.list().into_iter().map(Window::from).collect();
        let tasks = Rc::new_cyclic(|weak: &Weak<Self>| Self {
            owner: weak.clone(),
            builtins: OnceCell::new(),
            order_revision: Rc::default(),
            shell: OnceCell::new(),
            projects: RefCell::default(),
            project_changed: RefCell::default(),
            launcher: launcher.clone(),
            windows: windows.clone(),
            _pins: launcher.watch(clone!(@strong weak => move |change| {
                if let Some(strip) = weak.upgrade() {
                    strip.launcher_changed(change);
                }
            })),
            preview: RefCell::default(),
            reveal_queued: Cell::new(false),
            fit_queued: Cell::new(false),
            reveal: RefCell::new(
                live.iter()
                    .find(|w| w.active)
                    .map(|w| button::Focus::Window(w.id)),
            ),
            live: RefCell::new(live),
            tiles: RefCell::new(Vec::new()),
            root,
            start,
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
            presenting: Cell::default(),
            menu: glib::WeakRef::new(),
            menu_changed: RefCell::new(None),
        });
        windows.connect_tasks_changed(clone!(@weak tasks => move || {
            tasks.refresh_windows();
        }));
        tasks.refresh_language();
        tasks.bind_scrolling();
        tasks.render();
        tasks
    }

    fn launcher_changed(&self, change: Change<'_>) {
        if let Change::Catalog(old) = change {
            // GIO also invalidates its cache after unrelated XDG writes.
            // Replacing the same buttons can lose a press or dismiss a
            // menu in the middle of a user action.
            if self.tiles.borrow().is_empty() {
                return;
            }
            let apps = self.launcher.apps();
            if old.len() == apps.len() && old.iter().zip(apps.iter()).all(|(a, b)| a.same_task(b)) {
                return;
            }
        }
        self.render();
    }

    pub(crate) fn refresh_language(&self) {
        for (arrow, hint) in [
            (&self.back, "Scroll Tasks Left"),
            (&self.next, "Scroll Tasks Right"),
        ] {
            let hint = crate::locale::tr(hint);
            arrow.set_tooltip_text(Some(hint));
            ui::accessible_name(arrow, hint);
        }
        // Localize our status suffixes without changing the app's own
        // title or rebuilding a live GTK target under the pointer.
        let live = self.live.borrow();
        for tile in self.tiles.borrow().iter() {
            tile.refresh(&live);
        }
    }

    pub fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    pub(crate) fn wave_icons(&self, mut add: impl FnMut(&crate::panel::wave::Icon)) {
        for tile in self.tiles.borrow().iter() {
            add(&tile.wave);
        }
    }

    pub(crate) fn viewport(&self) -> &gtk::ScrolledWindow {
        &self.scroll
    }

    pub(crate) fn preview_members(&self, button: &gtk::Button) -> Vec<u32> {
        self.tiles
            .borrow()
            .iter()
            .find(|tile| &tile.button == button)
            .map(|tile| tile.members().to_vec())
            .unwrap_or_default()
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
            if Self::can_anchor(previous) != Self::can_anchor(self.max_width.get()) {
                self.apply_order();
            }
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

    /// During a fast pointer move after a drag, GTK can target the
    /// panel's own event window before the new button gets the pointer.
    /// Resolve only unclaimed secondary presses, before blank space
    /// opens panel settings. Reuse the clipped hit test from reordering
    /// so a hidden pin cannot take a click meant for an arrow or tray.
    pub(crate) fn bind_panel_context(self: &Rc<Self>, surface: &impl IsA<gtk::Widget>) {
        surface.as_ref().connect_button_press_event(
            clone!(@weak self as tasks => @default-return Propagation::Proceed, move |surface, event| {
                if event.button() != 3 || event.window() != surface.window() || tasks.menu_open() {
                    return Propagation::Proceed;
                }
                let (x, y) = event.position();
                let button = tasks.tiles.borrow().iter().find(|tile| {
                    ui::reorder::hit(surface, tile.cell.upcast_ref(), x.floor() as i32, y.floor() as i32)
                }).map(|tile| tile.button.clone());
                let Some(button) = button else { return Propagation::Proceed };
                if event.event_type() == gdk::EventType::ButtonPress {
                    button.emit_popup_menu();
                }
                Propagation::Stop
            }),
        );
    }

    pub fn connect_menu_changed(&self, callback: impl Fn() + 'static) {
        self.menu_changed.replace(Some(Box::new(callback)));
    }

    fn present_menu(&self, menu: &gtk::Popover, body: &gtk::Box) {
        let shell = self.shell.get().and_then(Weak::upgrade);
        body.set_margin(6);
        let frame = crate::panel::menu_frame(menu, body, shell.as_deref());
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
        menu.add(&frame);
        frame.show_all();
        menu.popup();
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
        let list = self.windows.list();
        let changed = self.sync_assignments(&list);
        self.update_windows(list.into_iter().map(Window::from).collect(), changed);
    }

    #[cfg(test)]
    fn set_windows(&self, incoming: Vec<Window>) {
        self.update_windows(incoming, false);
    }

    fn update_windows(&self, incoming: Vec<Window>, assignments_changed: bool) {
        let old = self.live.replace(incoming);
        let live = self.live.borrow();
        let rebuild = assignments_changed
            || live.len() != old.len()
            || live
                .iter()
                .zip(&old)
                .any(|(now, was)| now.id != was.id || now.app_id != was.app_id);

        // Follow a focus transition first, then a newly opened window.
        // A page title update must not undo a user's manual scroll. Only
        // build the ID set when the strip itself is about to be rebuilt.
        let activated = live.iter().find(|w| w.active).filter(|now| {
            !old.iter()
                .any(|was| was.active && was.id == now.id && was.app_id == now.app_id)
        });
        let target = activated.or_else(|| {
            if !rebuild {
                return None;
            }
            let known: std::collections::HashSet<_> = old.iter().map(|w| w.id).collect();
            live.iter().rev().find(|w| !known.contains(&w.id))
        });
        if let Some(window) = target {
            self.reveal.replace(Some(button::Focus::Window(window.id)));
            // Activation alone may leave the strip's dimensions unchanged.
            self.content.queue_allocate();
        }
        if rebuild {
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

    pub(crate) fn set_presenting(&self, enabled: bool) {
        if self.presenting.replace(enabled) != enabled {
            if let Some(menu) = self.menu.upgrade() {
                menu.hide();
            }
            self.render();
        }
    }

    fn render(&self) {
        // The popover belongs to the surviving strip, but its actions
        // refer to these exact buttons and window IDs. Retire it before
        // any membership or style rebuild. Title and focus updates use
        // Tile::refresh instead and can leave a menu in place.
        self.dismiss_menu();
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
        let private = self.presenting.get();
        let pins = if private {
            Vec::new()
        } else {
            self.launcher.pins()
        };
        let preview = self
            .preview
            .borrow()
            .clone()
            .filter(|p| !private && !p.is_empty());
        if !pins.is_empty() || !live.is_empty() || preview.is_some() {
            // Keep GIO discovery lazy on a fresh, empty desktop.
            let apps = self.launcher.apps();
            // Filter before grouping so a pin never activates an unrelated
            // window of the same app from a different Aster project.
            let visible = self.visible_windows(&live);
            let mut items = model::arrange(
                pins,
                visible,
                self.style.get().group && !private,
                |app_id| apps.for_window(app_id).map(|app| app.id.clone()),
            );
            if let Some(preview) = preview {
                preview.append(&mut items);
            }
            for item in items {
                let app = item.desktop_id.as_deref().and_then(|id| apps.by_id(id));
                let tile = button::Tile::new(self, item, app);
                self.content.add(&tile.cell);
                tiles.push(tile);
            }
        }
        if !private {
            self.other_windows(&live);
        }
        // Refreshing a pin or opening an unrelated app rebuilds these
        // buttons. Keep a keyboard user on the same shortcut or window,
        // never on a different app that happened to take the old slot.
        let restore = focus.and_then(|key| tiles.iter().find_map(|t| t.matching_button(&key)));
        self.tiles.replace(tiles);
        self.apply_order();
        self.content.show_all();
        self.fit();
        if let Some(button) = restore.filter(|button| button.is_mapped()) {
            // GTK also assigns default focus when a new toplevel maps.
            // Restoring that implicit focus must not scroll away from an
            // app we just revealed, or undo the user's manual scrolling.
            let adjustment = self.scroll.hadjustment();
            let previous = adjustment.value();
            button.grab_focus();
            if !button.has_visible_focus() {
                adjustment.set_value(previous);
            }
        }
    }

    fn fit(&self) {
        let (minimum, natural) = self.content.preferred_width();
        self.start.set_margin_end(if natural > 0 {
            self.content.spacing()
        } else {
            0
        });
        let width = self.max_width.get() - self.start.preferred_width().1;
        if width <= 0 || natural == 0 {
            self.scroll.hide();
            self.back.hide();
            self.next.hide();
            self.root
                .set_visible(self.start.get_visible() && self.max_width.get() > 0);
            return;
        }
        self.scroll.show();
        // If only one slot fits, retain wheel and touchpad scrolling without
        // clipping the icon to make room for the optional arrow controls.
        let controls =
            self.back.preferred_width().1.max(24) + self.next.preferred_width().1.max(24);
        let arrows = minimum > width && width >= controls + self.style.get().slot() + 12;
        self.back.set_visible(arrows);
        self.next.set_visible(arrows);
        let available = if arrows { width - controls } else { width };
        let mut requested = natural.min(available);
        if arrows && !self.style.get().labels {
            // A sliver of the next icon looks like part of the arrow.
            // Finish the initial viewport at a whole button. Use the
            // actual requests, including the optional Search separator,
            // because built-ins and pinned apps can use different widths.
            let mut used = 0;
            for item in self
                .content
                .children()
                .into_iter()
                .filter(|c| c.get_visible())
            {
                used += item.preferred_width().1;
                if used > available {
                    break;
                }
                if !item.is::<gtk::Separator>() {
                    requested = used;
                }
                used += self.content.spacing();
            }
        }
        self.scroll.set_width_request(requested);
        self.root.show();
    }

    fn bind_scrolling(self: &Rc<Self>) {
        // A hidden panel can receive window events before its first map.
        // Wait for the viewport's page size and final child coordinates.
        self.content
            .connect_map(clone!(@weak self as tasks => move |row| {
                if tasks.reveal.borrow().is_some() {
                    row.queue_allocate();
                }
            }));
        self.content
            .connect_size_allocate(clone!(@weak self as tasks => move |row, _| {
                // A new font or accessibility provider can take effect one
                // frame after style(). GTK has remeasured the labels, but
                // the viewport may still be using the old, smaller width.
                // Refit outside allocation, without rebuilding any targets.
                if row.is_mapped() && tasks.style.get().labels && !tasks.next.get_visible() {
                    let room = tasks.max_width.get() - tasks.start.preferred_width().1;
                    if room > 0 && row.preferred_width().1.min(room) != tasks.scroll.width_request()
                        && !tasks.fit_queued.replace(true) {
                        glib::idle_add_local_once(clone!(@weak tasks => move || {
                            tasks.fit_queued.set(false);
                            if tasks.content.is_mapped() { tasks.fit(); }
                        }));
                    }
                }
                if row.is_mapped() && tasks.reveal.borrow().is_some() && !tasks.reveal_queued.replace(true) {
                    // GtkViewport finishes adjusting its range and default
                    // focus after allocating the row. Move just once, after
                    // those writes, and allow intervening user input to win.
                    glib::idle_add_local_once(clone!(@weak tasks => move || {
                        tasks.reveal_queued.set(false);
                        if tasks.content.is_mapped() {
                            tasks.reveal_tile();
                        }
                    }));
                }
            }));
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

    fn reveal_tile(&self) {
        let adjustment = self.scroll.hadjustment();
        if adjustment.page_size() <= 1.0 {
            return;
        }
        let Some(target) = self.reveal.take() else {
            return;
        };
        let tiles = self.tiles.borrow();
        // Only the current project's tiles qualify. A grouped window may
        // belong to a pin at the beginning instead of the newest slot.
        let Some(tile) = tiles.iter().find(|tile| tile.matches(&target)) else {
            return;
        };
        if let Some((x, _)) = tile.cell.translate_coordinates(&self.content, 0, 0) {
            // Keep the icon at the leading edge if a long label cannot fit.
            let width = f64::from(tile.cell.allocated_width()).min(adjustment.page_size());
            adjustment.clamp_page(f64::from(x), f64::from(x) + width);
        }
    }

    fn shift(&self, amount: f64) {
        self.reveal.take();
        let adjust = self.scroll.hadjustment();
        // A discrete step should bring the next partially hidden button
        // completely into view. Translations, text scaling and hover slots
        // all change the width, so use the live allocation. Preserve
        // continuous touchpad motion instead of snapping fractional deltas.
        if amount.abs() == 1.0 {
            let left = adjust.value();
            let right = left + adjust.page_size();
            let next_edge = self
                .content
                .children()
                .into_iter()
                .filter(|cell| cell.is_mapped() && !cell.is::<gtk::Separator>())
                .filter_map(|cell| {
                    let (x, _) = cell.translate_coordinates(&self.content, 0, 0)?;
                    let (a, b) = (f64::from(x), f64::from(x + cell.allocated_width()));
                    if amount > 0. && b > right + 0.5 {
                        Some(b - right)
                    } else if amount < 0. && a < left - 0.5 {
                        Some(left - a)
                    } else {
                        None
                    }
                })
                .reduce(f64::min);
            if let Some(distance) = next_edge {
                adjust.set_value(left + amount * distance.min(adjust.page_size()));
                return;
            }
        }
        let slot = self.style.get().slot() + 12 + self.content.spacing();
        let step = if self.style.get().labels {
            slot + 64
        } else {
            slot
        };
        adjust.set_value(adjust.value() + amount * f64::from(step).min(adjust.page_size()));
    }
}
