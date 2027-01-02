//! Turn one taskbar item into a button with launch, window and pin actions.
//! Menus remember stable window and desktop IDs so a title change or a
//! reordered strip cannot redirect an action to another application.
//!
//! Pins and built-in tools share the draggable prefix. Defer rebuilding
//! buttons until GTK finishes dispatching the gesture that requested it.

use super::{
    model::{Item, Window},
    preview::{self, Status},
    Tasks,
};
use crate::{
    launcher::{actions, App},
    locale::tr,
    ui,
};
use glib::{clone, Propagation};
use gtk::prelude::*;
use std::rc::{Rc, Weak};

impl Tasks {
    fn application_obscured(&self) -> bool {
        self.shell
            .get()
            .and_then(Weak::upgrade)
            .is_some_and(|s| s.application_obscured())
    }

    fn yield_to_application(&self) {
        if let Some(shell) = self.shell.get().and_then(Weak::upgrade) {
            shell.yield_to_application();
        }
    }

    fn activate_window(&self, id: u32) {
        // Ignore an expired menu without dismissing an unrelated tool.
        if self.live.borrow().iter().any(|w| w.id == id) && self.reveal_window(id) {
            self.yield_to_application();
            self.windows.activate(id);
        }
    }
}

struct Target {
    strip: Weak<Tasks>,
    desktop_id: Option<String>,
    pinned_slot: bool,
    windows: Vec<u32>,
    name: String,
    installed: bool,
    preview: Option<Status>,
}

/// A live tile keeps its GTK button across focus and title events. Replacing it
/// between a pointer press and release would silently swallow that click.
pub(super) struct Tile {
    pub cell: gtk::Overlay,
    pub(super) button: gtk::Button,
    pub(super) wave: crate::panel::wave::Icon,
    label: Option<gtk::Label>,
    indicator: Option<gtk::Box>,
    target: Rc<Target>,
}

/// A position is not an identity. An ungrouped window can move into its
/// app's pinned slot when another window closes, and pins can be reordered.
pub(super) enum Focus {
    Window(u32),
    App(String),
}

impl Tile {
    pub(super) fn focus(&self) -> Option<Focus> {
        if !self.button.is_mapped() || !self.button.is_focus() {
            return None;
        }
        match self.target.windows.first() {
            Some(id) => Some(Focus::Window(*id)),
            None => self.target.desktop_id.clone().map(Focus::App),
        }
    }

    pub(super) fn matching_button(&self, focus: &Focus) -> Option<gtk::Button> {
        self.matches(focus).then(|| self.button.clone())
    }

    pub(super) fn matches(&self, focus: &Focus) -> bool {
        match focus {
            Focus::Window(id) => self.contains(*id),
            Focus::App(id) => self.target.desktop_id.as_ref() == Some(id),
        }
    }

    pub fn new(strip: &Tasks, item: Item, app: Option<&App>) -> Self {
        let style = strip.style.get();
        let cell = gtk::Overlay::new();
        let button = gtk::Button::new();
        button.style_context().add_class("task-item");
        button.set_focus_on_click(false);
        let content = ui::hbox(7);

        let lumen = item.preview.is_some() && item.desktop_id.as_deref() == Some(preview::LUMEN);
        let name = app
            .map(|app| app.name.clone())
            .or_else(|| lumen.then(|| "Lumen".into()))
            .or_else(|| strip.presenting.get().then(|| tr("Application").into()))
            .or_else(|| item.desktop_id.clone())
            .or_else(|| {
                item.windows
                    .first()
                    .map(|w| {
                        if w.app_id == crate::SHELL_ID {
                            "Aster Desktop".into()
                        } else if w.app_id == crate::lumen::APP_ID {
                            "Lumen".into()
                        } else {
                            crate::windows::caption(&w.app_id)
                        }
                    })
                    .filter(|id| !id.is_empty())
            })
            .unwrap_or_else(|| tr("Window").to_owned());
        let app_icon = app.and_then(|app| app.info.icon()).or_else(|| {
            if lumen {
                return crate::ui::system_icons::application_icon(crate::lumen::APP_ID);
            }
            item.windows
                .first()
                .and_then(|w| crate::ui::system_icons::application_icon(&w.app_id))
        });
        let icon = if let Some(icon) = app_icon {
            gtk::Image::from_gicon(&icon, gtk::IconSize::Button)
        } else {
            ui::icon("application-x-executable-symbolic", style.icon_size)
        };
        icon.set_pixel_size(style.icon_size);
        icon.set_size_request(style.slot(), style.slot());
        let wave = crate::panel::wave::Icon::new(&icon);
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
            // A scrolling viewport asks for the minimum, which without
            // this floor is just a single ellipsis beside every icon.
            label.set_width_chars(8);
            label.set_max_width_chars(18);
            content.add(&label);
            label
        });
        button.add(&content);
        cell.add(&button);

        let indicator =
            (!item.windows.is_empty() || item.preview == Some(Status::Running)).then(|| {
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
        if indicator.is_none() && app.is_none() && !lumen {
            button.style_context().add_class("missing");
        }

        if item.pinned_slot {
            if let Some(id) = &item.desktop_id {
                strip.draggable(&button, crate::launcher::Shortcut::App(id.clone()));
            }
        }
        let target = Rc::new(Target {
            strip: strip.owner.clone(),
            desktop_id: item.desktop_id,
            pinned_slot: item.pinned_slot,
            windows: item.windows.iter().map(|w| w.id).collect(),
            name,
            installed: app.is_some(),
            preview: item.preview,
        });
        button.connect_clicked(clone!(@strong target => move |button| target.activate(button)));
        button.connect_button_press_event(clone!(@strong target => move |button, event| {
            if matches!(event.button(), 2 | 3) {
                // These gestures transfer the release to another surface.
                button.unset_state_flags(gtk::StateFlags::ACTIVE);
                if event.event_type() != gdk::EventType::ButtonPress {
                    return Propagation::Stop;
                }
            }
            match event.button() {
                3 => target.context(button),
                2 if target.installed || target.is_lumen() => target.launch(button),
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
            wave,
            label,
            indicator,
            target,
        };
        tile.refresh(&item.windows);
        tile
    }

    pub(super) fn pin(&self) -> Option<&str> {
        if !self.target.pinned_slot {
            return None;
        }
        self.target.desktop_id.as_deref()
    }

    pub fn contains(&self, id: u32) -> bool {
        self.target.windows.contains(&id)
    }

    pub(super) fn members(&self) -> &[u32] {
        &self.target.windows
    }

    /// Read only this tile's current windows. A group shows the application's
    /// name and is active whenever any of its member windows has focus.
    pub fn refresh(&self, live: &[Window]) {
        let name = &self.target.name;
        let private = self
            .target
            .strip
            .upgrade()
            .is_some_and(|strip| strip.presenting.get());
        let title = match self.target.windows.as_slice() {
            [id] if !private => live
                .iter()
                .find(|w| w.id == *id && !w.title.is_empty())
                .map_or(name, |w| &w.title),
            _ => name,
        };
        let hint = match self.target.windows.len() {
            0 if self.target.preview == Some(Status::Running) => {
                format!("{name} · {}", tr("Running on the host desktop"))
            }
            0 if self.target.preview == Some(Status::Recent) => {
                format!("{name} · {}", tr("Recently opened on the host desktop"))
            }
            0 if !self.target.installed => {
                format!("{name} · {}", tr("Unavailable · Right-click to unpin"))
            }
            0 | 1 => title.clone(),
            count => format!("{name} · {count} {}", tr("windows")),
        };
        let hint = match self
            .target
            .strip
            .upgrade()
            .filter(|_| !private)
            .and_then(|tasks| tasks.project_hint(&self.target.windows))
        {
            Some(project) => format!("{hint} · {project}"),
            None => hint,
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
            let minimized = !self.target.windows.is_empty() && members.all(|w| w.minimized);
            // The underline describes the window. The button itself uses
            // GTK's short-lived :active state for a physical press.
            let style = indicator.style_context();
            for (class, enabled) in [("active", active), ("minimized", minimized)] {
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
        if !button.is_mapped() || !button.is_sensitive() {
            return;
        }
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        match self.windows.as_slice() {
            [] if self.installed || self.is_lumen() => self.launch(button),
            [id] if strip.application_obscured() || strip.other_project(*id).is_some() => {
                strip.activate_window(*id)
            }
            [id] => strip.windows.toggle(*id),
            _ => self.context(button),
        }
    }

    fn is_lumen(&self) -> bool {
        self.preview.is_some() && self.desktop_id.as_deref() == Some(preview::LUMEN)
    }

    fn launch(&self, button: &gtk::Button) {
        if !button.is_mapped() || !button.is_sensitive() {
            return;
        }
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        let Some(id) = &self.desktop_id else {
            return;
        };
        if self.is_lumen() {
            if let Some(shell) = strip.shell.get().and_then(Weak::upgrade) {
                shell.files();
            }
            return;
        }
        if let Err(error) = strip.launcher.launch_id(id, &button.display()) {
            let menu = actions::popup(&strip.root, button);
            let body = ui::vbox(6);
            let message = ui::label(
                &format!("{} {}\n{error}", tr("Couldn’t open"), self.name),
                "warning",
            );
            message.set_line_wrap(true);
            message.set_max_width_chars(36);
            body.add(&message);
            strip.present_menu(&menu, &body);
        } else if let Some(shell) = strip.shell.get().and_then(Weak::upgrade) {
            shell.application_launched();
        }
    }

    fn context(self: &Rc<Self>, button: &gtk::Button) {
        if !button.is_mapped() || !button.is_sensitive() {
            return;
        }
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        if strip.presenting.get() {
            return;
        }
        let menu = actions::popup(&strip.root, button);
        let stack = gtk::Stack::new();
        stack.set_homogeneous(false);
        let body = ui::vbox(2);
        let title = ui::label(&self.name, "task-name");
        title.set_single_line_mode(true);
        title.set_ellipsize(pango::EllipsizeMode::End);
        title.set_max_width_chars(30);
        body.add(&title);

        if !self.windows.is_empty() {
            self.add_windows(&strip, &menu, &body, &stack);
        }
        if self.installed || self.is_lumen() {
            let caption = if self.windows.is_empty() && self.preview != Some(Status::Running) {
                "Open"
            } else {
                "Launch Again"
            };
            body.add(&actions::action(
                &menu,
                "window-new-symbolic",
                tr(caption),
                clone!(@weak button, @strong self as target => move || target.launch(&button)),
            ));
        }
        if let Some(id) = &self.desktop_id {
            if self.preview.is_some() && !self.pinned_slot && !self.is_lumen() {
                body.add(&actions::action(
                    &menu,
                    "window-close-symbolic",
                    tr("Dismiss Shortcut"),
                    clone!(@weak strip, @strong id => move || {
                        if let Some(state) = strip.preview.borrow().as_ref() {
                            state.dismiss(&id);
                        };
                    }),
                ));
            }
            if self.installed || self.pinned_slot {
                let pinned = strip.launcher.pinned(id);
                let caption = if pinned {
                    "Unpin from Taskbar"
                } else {
                    "Pin to Taskbar"
                };
                body.add(&actions::action(
                    &menu,
                    "view-pin-symbolic",
                    tr(caption),
                    clone!(@weak strip, @strong id => move || {
                        let saved = strip.launcher.set_pin(&id, !pinned);
                        strip.save_status(saved);
                    }),
                ));
                if self.pinned_slot {
                    let pins = strip.launcher.pins();
                    if let Some(pos) = pins.iter().position(|pin| pin == id) {
                        for (step, icon, label) in [
                            (-1, "go-previous-symbolic", "Move Left"),
                            (1, "go-next-symbolic", "Move Right"),
                        ] {
                            let Some(to) = pos.checked_add_signed(step).and_then(|i| pins.get(i))
                            else {
                                continue;
                            };
                            body.add(&actions::action(
                                &menu,
                                icon,
                                tr(label),
                                clone!(@weak strip, @strong id, @strong to => move || {
                                    let saved = strip.launcher.move_pin(&id, &to);
                                    strip.save_status(saved);
                                }),
                            ));
                        }
                    }
                }
            }
        }
        let panel = ui::vbox(0);
        stack.add_named(&body, "tasks");
        panel.add(&stack);
        strip.present_menu(&menu, &panel);
    }

    fn add_windows(
        &self,
        strip: &Rc<Tasks>,
        menu: &gtk::Popover,
        body: &gtk::Box,
        stack: &gtk::Stack,
    ) {
        let list = ui::vbox(2);
        let grouped = self.windows.len() > 1;
        let obscured = strip.application_obscured();
        for window in strip
            .live
            .borrow()
            .iter()
            .filter(|w| self.windows.contains(&w.id))
        {
            let id = window.id;
            // A popup can stay open across focus changes. Only the main
            // task button toggles. A menu command follows its original verb.
            let minimize = window.active && !obscured;
            let (symbol, verb) = if minimize {
                ("window-minimize-symbolic", "Minimize Window")
            } else if window.minimized {
                ("view-restore-symbolic", "Restore Window")
            } else {
                ("go-next-symbolic", "Activate Window")
            };
            let verb = tr(verb);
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
                clone!(@weak strip => move || {
                    if minimize {
                        strip.windows.minimize(id);
                    } else {
                        strip.activate_window(id);
                    }
                }),
            );
            let hint = format!("{verb} · {title}");
            toggle.set_tooltip_text(Some(&hint));
            ui::accessible_name(&toggle, &hint);
            row.pack_start(&toggle, true, true, 0);
            let close = ui::icon_button(
                "window-close-symbolic",
                &format!("{} · {title}", tr("Close Window")),
            );
            close.style_context().add_class("task-close");
            close.connect_clicked(clone!(@weak strip, @weak menu => move |button| {
                if actions::dismiss(&menu, button) && strip.reveal_window(id) {
                    strip.windows.close(id);
                }
            }));
            row.add(&close);
            list.add(&row);
            if let Some(choose) = strip.assignment_row(menu, stack, id, title) {
                list.add(&choose);
            }
        }
        body.add(&list);
        if self.installed {
            body.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
    }
}
