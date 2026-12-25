//! Turn one taskbar item into a button with launch, window and pin actions.
//! Menus remember stable window and desktop IDs so a title change or a
//! reordered strip cannot redirect an action to another application.
//!
//! Only the pinned prefix participates in drag reordering. Defer rebuilding
//! buttons until GTK finishes dispatching the gesture that requested it.

use super::{
    model::{Item, Window},
    Tasks,
};
use crate::{
    launcher::{actions, App},
    ui,
};
use glib::{clone, Propagation};
use gtk::prelude::*;
use std::rc::{Rc, Weak};

struct Target {
    strip: Weak<Tasks>,
    desktop_id: Option<String>,
    pinned_slot: bool,
    windows: Vec<u32>,
    name: String,
    installed: bool,
}

/// A live tile keeps its GTK button across focus and title events. Replacing it
/// between a pointer press and release would silently swallow that click.
pub(super) struct Tile {
    pub cell: gtk::Overlay,
    button: gtk::Button,
    label: Option<gtk::Label>,
    indicator: Option<gtk::Box>,
    target: Rc<Target>,
}

impl Tile {
    pub fn new(strip: &Tasks, item: Item, app: Option<&App>) -> Self {
        let style = strip.style.get();
        let cell = gtk::Overlay::new();
        let button = gtk::Button::new();
        button.style_context().add_class("task-item");
        button.set_focus_on_click(false);
        let content = ui::hbox(7);

        let name = app
            .map(|app| app.name.clone())
            .or_else(|| item.desktop_id.clone())
            .or_else(|| {
                item.windows
                    .first()
                    .map(|w| w.app_id.clone())
                    .filter(|id| !id.is_empty())
            })
            .unwrap_or_else(|| "Window".to_owned());
        let icon = if let Some(icon) = app.and_then(|app| app.info.icon()) {
            gtk::Image::from_gicon(&icon, gtk::IconSize::Button)
        } else {
            ui::icon("application-x-executable-symbolic", style.icon_size)
        };
        icon.set_pixel_size(style.icon_size);
        icon.set_size_request(style.slot(), style.slot());
        content.add(&icon);
        if style.zoom {
            button.connect_enter_notify_event(
                clone!(@weak icon => @default-return Propagation::Proceed, move |_, _| {
                    icon.set_pixel_size(style.slot());
                    Propagation::Proceed
                }),
            );
            button.connect_leave_notify_event(
                clone!(@weak icon => @default-return Propagation::Proceed, move |_, _| {
                    icon.set_pixel_size(style.icon_size);
                    Propagation::Proceed
                }),
            );
        }
        let label = style.labels.then(|| {
            let label = ui::label("", "task-title");
            label.set_single_line_mode(true);
            label.set_ellipsize(pango::EllipsizeMode::End);
            label.set_max_width_chars(13);
            content.add(&label);
            label
        });
        button.add(&content);
        cell.add(&button);

        let indicator = (!item.windows.is_empty()).then(|| {
            let indicator = ui::hbox(0);
            indicator.style_context().add_class("task-indicator");
            indicator.set_halign(gtk::Align::Center);
            indicator.set_valign(gtk::Align::End);
            cell.add_overlay(&indicator);
            cell.set_overlay_pass_through(&indicator, true);
            if item.windows.len() > 1 {
                let count = ui::label(&item.windows.len().to_string(), "task-count");
                count.set_xalign(0.5);
                count.set_halign(gtk::Align::End);
                count.set_valign(gtk::Align::Start);
                cell.add_overlay(&count);
                cell.set_overlay_pass_through(&count, true);
            }
            indicator
        });
        if indicator.is_none() && app.is_none() {
            button.style_context().add_class("missing");
        }

        if item.pinned_slot {
            if let Some(id) = &item.desktop_id {
                draggable(&button, strip, id.clone());
            }
        }
        let target = Rc::new(Target {
            strip: strip.owner.clone(),
            desktop_id: item.desktop_id,
            pinned_slot: item.pinned_slot,
            windows: item.windows.iter().map(|w| w.id).collect(),
            name,
            installed: app.is_some(),
        });
        button.connect_clicked(clone!(@strong target => move |button| target.activate(button)));
        button.connect_button_press_event(clone!(@strong target => move |button, event| {
            match event.button() {
                3 => target.context(button),
                2 if target.installed => target.launch(button),
                _ => return Propagation::Proceed,
            }
            Propagation::Stop
        }));
        button.connect_popup_menu(clone!(@strong target => move |button| {
            target.context(button);
            true
        }));
        let tile = Self {
            cell,
            button,
            label,
            indicator,
            target,
        };
        tile.refresh(&item.windows);
        tile
    }

    pub fn contains(&self, id: u32) -> bool {
        self.target.windows.contains(&id)
    }

    /// Read only this tile's current windows. A group shows the application's
    /// name and is active whenever any of its member windows has focus.
    pub fn refresh(&self, live: &[Window]) {
        let name = &self.target.name;
        let title = match self.target.windows.as_slice() {
            [id] => live
                .iter()
                .find(|w| w.id == *id && !w.title.is_empty())
                .map_or(name, |w| &w.title),
            _ => name,
        };
        let hint = match self.target.windows.len() {
            0 if !self.target.installed => format!("{name} · Unavailable · Right-click to unpin"),
            0 | 1 => title.clone(),
            count => format!("{name} · {count} windows"),
        };
        self.button.set_tooltip_text(Some(&hint));
        if let Some(accessible) = self.button.accessible() {
            accessible.set_name(&hint);
        }
        if let Some(label) = &self.label {
            label.set_text(title);
        }
        if let Some(indicator) = &self.indicator {
            let mut members = live.iter().filter(|w| self.contains(w.id));
            let active = members.clone().any(|w| w.active);
            let minimized = members.all(|w| w.minimized);
            for (style, class, enabled) in [
                (self.button.style_context(), "active", active),
                (indicator.style_context(), "active", active),
                (indicator.style_context(), "minimized", minimized),
            ] {
                if enabled {
                    style.add_class(class);
                } else {
                    style.remove_class(class);
                }
            }
        }
    }
}

impl Target {
    fn activate(self: &Rc<Self>, button: &gtk::Button) {
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        match self.windows.as_slice() {
            [] if self.installed => self.launch(button),
            [id] => strip.windows.toggle(*id),
            _ => self.context(button),
        }
    }

    fn launch(&self, button: &gtk::Button) {
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        let Some(id) = &self.desktop_id else {
            return;
        };
        let apps = strip.launcher.apps();
        let Some(app) = apps.iter().find(|app| app.id == *id) else {
            return;
        };
        if let Err(error) = app.launch(&button.display()) {
            let menu = actions::popup(&strip.root, button);
            let body = ui::vbox(6);
            let message = ui::label(&format!("Couldn’t open {}\n{error}", self.name), "warning");
            message.set_line_wrap(true);
            message.set_max_width_chars(36);
            body.add(&message);
            strip.present_menu(&menu, &body);
        }
    }

    fn context(self: &Rc<Self>, button: &gtk::Button) {
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        let menu = actions::popup(&strip.root, button);
        let body = ui::vbox(2);
        let title = ui::label(&self.name, "task-name");
        title.set_single_line_mode(true);
        title.set_ellipsize(pango::EllipsizeMode::End);
        title.set_max_width_chars(30);
        body.add(&title);

        if !self.windows.is_empty() {
            self.add_windows(&strip, &menu, &body);
        }
        if self.installed {
            let caption = if self.windows.is_empty() {
                "Open"
            } else {
                "Launch again"
            };
            body.add(&actions::action(
                &menu,
                "window-new-symbolic",
                caption,
                clone!(@weak button, @strong self as target => move || target.launch(&button)),
            ));
        }
        if let Some(id) = &self.desktop_id {
            let pinned = strip.launcher.pinned(id);
            let caption = if pinned {
                "Unpin from taskbar"
            } else {
                "Pin to taskbar"
            };
            body.add(&actions::action(
                &menu,
                "view-pin-symbolic",
                caption,
                clone!(@weak strip, @strong id => move || {
                    let saved = strip.launcher.set_pin(&id, !pinned);
                    strip.save_status(saved);
                }),
            ));
            if self.pinned_slot {
                let pins = strip.launcher.pins();
                if let Some(pos) = pins.iter().position(|pin| pin == id) {
                    for (step, icon, label) in [
                        (-1, "go-previous-symbolic", "Move left"),
                        (1, "go-next-symbolic", "Move right"),
                    ] {
                        let Some(to) = pos.checked_add_signed(step).and_then(|i| pins.get(i))
                        else {
                            continue;
                        };
                        body.add(&actions::action(
                            &menu,
                            icon,
                            label,
                            clone!(@weak strip, @strong id, @strong to => move || {
                                let saved = strip.launcher.move_pin(&id, &to);
                                strip.save_status(saved);
                            }),
                        ));
                    }
                }
            }
        }
        strip.present_menu(&menu, &body);
    }

    fn add_windows(&self, strip: &Rc<Tasks>, menu: &gtk::Popover, body: &gtk::Box) {
        let list = ui::vbox(2);
        let grouped = self.windows.len() > 1;
        for window in strip
            .live
            .borrow()
            .iter()
            .filter(|w| self.windows.contains(&w.id))
        {
            let id = window.id;
            let (symbol, verb) = if window.active {
                ("window-minimize-symbolic", "Minimize window")
            } else if window.minimized {
                ("view-restore-symbolic", "Restore window")
            } else {
                ("go-next-symbolic", "Activate window")
            };
            let title = if window.title.is_empty() {
                &self.name
            } else {
                &window.title
            };
            let row = ui::hbox(2);
            let toggle = actions::action(
                menu,
                symbol,
                if grouped { title } else { verb },
                clone!(@weak strip => move || strip.windows.toggle(id)),
            );
            toggle.set_tooltip_text(Some(&format!("{verb} · {title}")));
            row.pack_start(&toggle, true, true, 0);
            let close =
                ui::icon_button("window-close-symbolic", &format!("Close window · {title}"));
            close.style_context().add_class("task-close");
            close.connect_clicked(clone!(@weak strip, @weak menu => move |_| {
                menu.popdown();
                strip.windows.close(id);
            }));
            row.add(&close);
            list.add(&row);
        }
        if self.windows.len() > 5 {
            let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
            scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
            scroll.set_min_content_height(185);
            scroll.add(&list);
            body.add(&scroll);
        } else {
            body.add(&list);
        }
        if self.installed {
            body.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
    }
}

/// Reordering stays local to this bar, even when nested. GTK's cross-client
/// drag-and-drop can lose a drop across the two compositor seats. A capture
/// gesture lets ordinary clicks pass until the pointer crosses the user's
/// GTK drag threshold, then claims the sequence to prevent launching on drop.
fn draggable(button: &gtk::Button, strip: &Tasks, id: String) {
    let drag = gtk::GestureDrag::new(button);
    drag.set_propagation_phase(gtk::PropagationPhase::Capture);
    drag.set_button(1);
    drag.connect_drag_update(clone!(@weak button, @strong strip.owner as weak => move |gesture, dx, dy| {
        let Some(strip) = weak.upgrade() else { return };
        if !button.style_context().has_class("task-moving") {
            if !button.drag_check_threshold(0, 0, dx.round() as i32, dy.round() as i32) {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            button.style_context().add_class("task-moving");
        }
        let Some((x, y)) = gesture.start_point() else { return };
        let (x, y) = ((x + dx).round() as i32, (y + dy).round() as i32);
        // Pins precede the live, unpinned windows. Hit-test just that prefix
        // without copying the saved list of desktop IDs on every movement.
        let tiles = strip.tiles.borrow();
        for tile in tiles.iter().take_while(|tile| tile.target.pinned_slot) {
            let target = &tile.cell;
            let over = button.translate_coordinates(target, x, y).is_some_and(|(x, y)| {
                (0..target.allocated_width()).contains(&x) && (0..target.allocated_height()).contains(&y)
            });
            if over {
                target.style_context().add_class("task-drop");
            } else {
                target.style_context().remove_class("task-drop");
            }
        }
    }));
    drag.connect_drag_end(
        clone!(@weak button, @strong strip.owner as weak => move |_, _, _| {
            let Some(strip) = weak.upgrade() else { return };
            button.style_context().remove_class("task-moving");
            let tiles = strip.tiles.borrow();
            for tile in tiles.iter().take_while(|tile| tile.target.pinned_slot) {
                if tile.cell.style_context().has_class("task-drop") {
                    tile.cell.style_context().remove_class("task-drop");
                    if let Some(to) = tile.target.desktop_id.as_ref().filter(|to| **to != id) {
                        // Finish dispatching this pointer event before replacing
                        // the source button and its gesture controller.
                        glib::idle_add_local_once(clone!(@weak strip, @strong id, @strong to => move || {
                            let saved = strip.launcher.move_pin(&id, &to);
                            strip.save_status(saved);
                        }));
                    }
                    break;
                }
            }
        }),
    );
    drag.connect_cancel(
        clone!(@weak button, @strong strip.owner as weak => move |_, _| {
            button.style_context().remove_class("task-moving");
            if let Some(strip) = weak.upgrade() {
                for tile in strip.tiles.borrow().iter() {
                    tile.cell.style_context().remove_class("task-drop");
                }
            }
        }),
    );
    // GtkEventController holds the widget weakly, so keep one owner for
    // precisely the button lifetime.
    button.connect_destroy(move |_| drag.reset());
}
