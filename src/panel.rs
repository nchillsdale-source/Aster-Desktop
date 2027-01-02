//! A single taskbar shared by the windowed and nested modes. Its appearance,
//! input target and reserved screen area are independent. A hidden bar keeps
//! a narrow edge target, and a floating dock only owns its actual width.
mod icons;
mod model;
mod motion;
mod order;
mod preferences;
mod transfers;
pub(crate) use transfers::TransferStatus;
mod visibility;
pub(crate) mod wave;

use crate::{
    launcher::Launcher,
    locale::tr,
    shell::{Page, Shell},
    tasks::Tasks,
    ui,
    windows::Windows,
};
use gtk::prelude::*;
use icons::{flag, Glyph, Tool};
use model::{Align, Settings, Visibility};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

/// A closed set of reversible settings, shared by normal GTK controls
/// and user-clicked suggestions. No model-provided values reach config.
#[derive(Clone, Copy)]
pub enum Adjustment {
    Dock,
    CenteredDock,
    Taskbar,
    AutoHide,
    Covered,
    Visible,
    Top,
    Bottom,
}

pub struct Panel {
    shell: Weak<Shell>,
    pub root: gtk::EventBox,
    revealer: gtk::Revealer,
    row: gtk::Box,
    tray: gtk::Box,
    indicators: gtk::Widget,
    end_presentation: gtk::Button,
    restore: gtk::Button,
    transfers: transfers::Indicator,
    before: gtk::Box,
    after: gtk::Box,
    tools: Vec<Tool>,
    clock: gtk::Button,
    hour: gtk::Label,
    date: gtk::Label,
    tint: gtk::CssProvider,
    windows: Rc<Windows>,
    tasks: Rc<Tasks>,
    wave: wave::Wave,
    settings: RefCell<Settings>,
    preference_observers: ui::preferences::Observers,
    width: Cell<i32>,
    hovering: Cell<bool>,
    navigating: Cell<bool>,
    pending: RefCell<Option<(bool, glib::SourceId)>>,
    write: RefCell<Option<glib::SourceId>>,
    dirty: Cell<bool>,
}

fn divider() -> gtk::Separator {
    let sep = gtk::Separator::new(gtk::Orientation::Vertical);
    sep.set_margin_top(10);
    sep.set_margin_bottom(10);
    sep.set_margin_start(4);
    sep.set_margin_end(4);
    sep
}

/// The panel handles right-clicks on unclaimed space. Consume the press on
/// controls with their own menu, including GTK's extra double-click event,
/// so one gesture cannot also open Taskbar settings. GTK emits popup-menu
/// for both Menu and Shift+F10 when the button has keyboard focus.
fn context_page(button: &gtk::Button, shell: &Rc<Shell>, page: Page) {
    button.connect_button_press_event(
        glib::clone!(@weak shell => @default-return glib::Propagation::Proceed, move |button, event| {
            if event.button() != 3 {
                return glib::Propagation::Proceed;
            }
            // The new popup can receive the release instead of this
            // button. End GTK's press feedback when handing it the click.
            button.unset_state_flags(gtk::StateFlags::ACTIVE);
            if event.event_type() == gdk::EventType::ButtonPress {
                shell.toggle(page);
            }
            glib::Propagation::Stop
        }),
    );
    button.connect_popup_menu(
        glib::clone!(@weak shell => @default-return false, move |_| {
            shell.toggle(page);
            true
        }),
    );
}

/// A layer-shell panel's own window may be only one row tall. The desktop
/// allocation gives us the full logical height on the same output, including
/// when the Dock has been moved or the desktop is in a preview window.
pub(crate) fn menu_frame(
    menu: &gtk::Popover,
    body: &gtk::Box,
    shell: Option<&Shell>,
) -> gtk::ScrolledWindow {
    let panel = shell.and_then(|s| s.panel.get());
    let height = shell
        .map(|s| s.window.allocated_height())
        .filter(|&h| h > 1)
        .unwrap_or_else(|| ui::menu_room(body));
    menu.set_constrain_to(gtk::PopoverConstraint::None);
    // A standalone task strip can show a context menu before the
    // owning Shell has been bound. Use its actual panel edge then.
    let top = panel.map(|p| p.top()).unwrap_or_else(|| {
        std::iter::successors(menu.relative_to(), |parent| parent.parent())
            .find(|widget| widget.style_context().has_class("desktop-panel"))
            .is_some_and(|row| row.style_context().has_class("at-top"))
    });
    menu.set_position(if top {
        gtk::PositionType::Bottom
    } else {
        gtk::PositionType::Top
    });
    ui::menu_scroll(body, height - panel.map_or(0, |p| p.height()))
}

impl Panel {
    pub fn new(shell: &Rc<Shell>, launcher: &Launcher) -> Rc<Self> {
        let settings = Settings::load();
        let windows = Windows::for_panel(shell.nested);
        let tasks = Tasks::new(launcher, windows.clone());
        tasks.set_shell(Rc::downgrade(shell));
        tasks.set_presenting(shell.presenting());
        let root = gtk::EventBox::new();
        root.style_context().add_class("panel-hit");
        let revealer = gtk::Revealer::new();
        let row = ui::hbox(0);
        row.style_context().add_class("desktop-panel");
        let tint = gtk::CssProvider::new();
        row.style_context()
            .add_provider(&tint, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        let tray = ui::hbox(0);
        tray.set_widget_name("panel-system-tray");
        tray.style_context().add_class("panel-tray");
        // In Dock mode the tray has its own tint and a small fixed gap.
        // Keep it outside the scrolling list. Its preferred width includes
        // that gap even when user-configured icon spacing is zero.
        tasks.widget().set_widget_name("panel-app-tools");
        let before = ui::hbox(0);
        let after = ui::hbox(0);
        for filler in [&before, &after] {
            filler.set_no_show_all(true);
        }
        row.pack_start(&before, true, true, 0);
        row.add(&tasks.widget());
        // A single button gives minimized tools a home even when their
        // normal shortcuts were hidden. It takes no space while empty.
        let restore = ui::icon_button("window-restore-symbolic", tr("Restore Aster Windows"));
        restore.set_widget_name("panel-restore-windows");
        restore.set_focus_on_click(false);
        restore.set_no_show_all(true);
        restore.connect_clicked(
            glib::clone!(@weak shell => move |button|shell.minimized_menu(button)),
        );
        row.add(&restore);
        let transfers = transfers::Indicator::new(shell);
        row.add(&transfers.button);
        row.pack_start(&after, true, true, 0);
        let end_presentation = ui::button(tr("End presentation"), "presentation-end");
        end_presentation.set_widget_name("panel-presentation");
        end_presentation.set_no_show_all(true);
        end_presentation.set_focus_on_click(false);
        end_presentation.set_height_request(44);
        end_presentation.set_tooltip_text(Some(tr("End Presentation Mode · Ctrl+Alt+H")));
        ui::accessible_name(&end_presentation, tr("End Presentation Mode · Ctrl+Alt+H"));
        end_presentation.connect_clicked(glib::clone!(@weak shell => move |button| {
            if button.is_mapped() && shell.presenting() {
                shell.toggle_presentation_mode();
            }
        }));
        row.add(&end_presentation);
        row.add(&tray);
        revealer.add(&row);
        crate::appearance::blur::watch(&row, Some(revealer.upcast_ref()));
        revealer.connect_child_revealed_notify(|_| crate::appearance::blur::refresh());
        revealer.connect_reveal_child_notify(|_| crate::appearance::blur::refresh());
        root.add(&revealer);

        let mut tools = Vec::new();
        let open = |page| glib::clone!(@weak shell => move || shell.toggle(page));
        let menu = Tool::new(
            Glyph::Logo,
            "Aster",
            "Start · Right-click for settings",
            open(Page::Menu),
        );
        menu.button.style_context().add_class("start");
        context_page(&menu.button, shell, Page::MenuSettings);
        let search = Tool::new(
            Glyph::Search,
            "Search Apps",
            "Quick Launcher · Ctrl+Space",
            open(Page::Quick),
        );
        search.button.style_context().add_class("app-search");
        tools.extend([menu, search]);
        for tool in [
            Tool::new(
                Glyph::Projects,
                "Projects",
                "Project Workspaces · Ctrl+Alt+W",
                open(Page::Workspaces),
            ),
            Tool::new(
                Glyph::Terminal,
                "Terminal",
                "Drop-Down Terminal · F12 or Ctrl+`",
                glib::clone!(@weak shell => move || shell.terminal()),
            ),
            Tool::new(
                Glyph::Assistant,
                "Assistant",
                "Local Assistant · Ctrl+Shift+I",
                open(Page::Assistant),
            ),
            Tool::new(
                Glyph::Agents,
                "Agents",
                "Agent Center · Ctrl+Alt+A",
                open(Page::Agents),
            ),
            Tool::new(
                Glyph::Widgets,
                "Widgets",
                "Add or Edit Widgets · Ctrl+Shift+W",
                open(Page::Widgets(None)),
            ),
            Tool::new(
                Glyph::Files,
                "Files",
                "Lumen File Browser · Super+E or Ctrl+Alt+E",
                glib::clone!(@weak shell => move || shell.files()),
            ),
        ] {
            tools.push(tool);
        }
        tasks.tools(
            tools
                .iter()
                .map(|tool| (tool.mark.key(), tool.button.clone()))
                .collect(),
            divider(),
        );
        // An active recorder keeps a Stop control even when ordinary
        // notification icons have been hidden in panel preferences.
        tray.pack_start(&crate::portals::indicator(), false, false, 0);
        let indicators = crate::indicators::panel(shell);
        tray.pack_start(&indicators, false, false, 0);
        for tool in [
            Tool::new(
                Glyph::Settings,
                "",
                "Aster Settings · Ctrl+Alt+S",
                open(Page::Settings),
            ),
            Tool::new(
                Glyph::Keyboard,
                "",
                "Keyboard Shortcuts · Capture with Ctrl+Alt+K",
                open(Page::Keys),
            ),
            Tool::new(
                Glyph::Clipboard,
                "",
                "Clipboard History · Ctrl+Shift+V",
                open(Page::Clipboard),
            ),
            Tool::new(Glyph::Bin, "", "Recycle Bin", open(Page::Trash)),
            Tool::new(
                Glyph::System,
                "",
                "System Monitor",
                glib::clone!(@weak shell => move || shell.toggle(Page::Status(false))),
            ),
            Tool::new(
                Glyph::Status,
                "",
                "Notifications · Ctrl+Alt+N",
                glib::clone!(@weak shell => move || shell.toggle_status()),
            ),
        ] {
            if tool.mark == Glyph::System {
                tool.button.set_widget_name("tray-system");
            } else if tool.mark == Glyph::Status {
                tool.button.set_widget_name("tray-notifications");
            }
            if tool.mark == Glyph::Bin {
                context_page(&tool.button, shell, Page::Trash);
                shell.tray.connect_trash_changed(
                    glib::clone!(@weak tool.image as image => move |full| {
                        flag(&image, "full", full);
                        image.queue_draw();
                    }),
                );
            }
            if tool.mark == Glyph::Keyboard {
                shell.capture_button.set(Some(&tool.button));
            }
            tray.add(&tool.button);
            tools.push(tool);
        }
        tray.add(&divider());
        let clock = gtk::Button::new();
        clock.set_focus_on_click(false);
        clock.set_widget_name("panel-clock");
        clock.set_tooltip_text(Some(tr("Calendar")));
        if let Some(accessible) = clock.accessible() {
            accessible.set_name(tr("Calendar"));
        }
        clock.set_no_show_all(true);
        clock.style_context().add_class("panel-clock");
        let stamp = ui::vbox(1);
        // Center the visible lines as a unit in the extra space reserved
        // for Dock magnification. The full button stays clickable.
        stamp.set_valign(gtk::Align::Center);
        let hour = ui::label("", "panel-hours");
        let date = ui::label("", "panel-date");
        date.set_widget_name("panel-date");
        hour.set_widget_name("panel-time");
        date.set_no_show_all(true);
        for field in [&hour, &date] {
            field.set_xalign(0.5);
            stamp.add(field);
        }
        clock.add(&stamp);
        stamp.show_all();
        clock.connect_clicked(glib::clone!(@weak shell => move |_| shell.toggle(Page::Calendar)));
        tray.add(&clock);

        let end = if crate::session::standalone() {
            Tool::new(
                Glyph::Power,
                "",
                "Session & Power · Ctrl+Alt+Delete",
                glib::clone!(@weak shell => move || shell.toggle(Page::Power)),
            )
        } else if shell.nested {
            Tool::new(
                Glyph::Power,
                "",
                "Close Nested Aster Desktop",
                glib::clone!(@weak shell => move || shell.window.close()),
            )
        } else {
            Tool::new(
                Glyph::Expand,
                "",
                "Toggle Fullscreen · F11",
                glib::clone!(@weak shell => move || shell.fullscreen()),
            )
        };
        tray.add(&end.button);
        tools.push(end);

        let panel = Rc::new(Self {
            shell: Rc::downgrade(shell),
            root,
            revealer,
            row,
            tray,
            indicators,
            end_presentation,
            restore,
            transfers,
            before,
            after,
            tools,
            clock,
            hour,
            date,
            tint,
            windows,
            tasks,
            wave: wave::Wave::new(),
            settings: RefCell::new(settings),
            preference_observers: Default::default(),
            width: Cell::new(1280),
            hovering: Cell::new(false),
            navigating: Cell::new(false),
            pending: RefCell::new(None),
            write: RefCell::new(None),
            dirty: Cell::new(false),
        });
        crate::indicators::connect_changed(
            &panel.indicators,
            glib::clone!(@weak panel=>move ||{
                panel.style();
                panel.refresh();
            }),
        );
        panel.setup_tray_order();
        panel.root.show_all();
        panel.revealer.set_reveal_child(true);
        panel.bind_motion(&panel.revealer);
        panel.connect(shell);
        crate::locale::bind_clock(&panel);
        panel.tick();
        panel.style();
        panel
    }

    fn tick(self: &Rc<Self>) {
        // Share one wake-up with the calendar, including snoozes that
        // expire between minute boundaries. Never poll the clock per frame.
        let delay = glib::DateTime::now_local()
            .map(|now| {
                self.update_clock(&now);
                let seconds = self.shell.upgrade().map_or_else(
                    || i64::from((60 - now.second()).max(1)),
                    |shell| shell.calendar_tick(&now),
                );
                Duration::from_millis(
                    (seconds * 1000 - i64::from(now.microsecond() / 1000) + 2) as u64,
                )
            })
            .unwrap_or(Duration::from_secs(60));
        glib::timeout_add_local_once(
            delay,
            glib::clone!(@weak self as panel => move || panel.tick()),
        );
    }

    /// The English widget names are stable IDs for Aster's built-in tools.
    /// Never translate a project's chosen name, even if it matches a tool.
    pub(crate) fn refresh_language(&self, changed: bool) {
        if !changed {
            if let Ok(now) = glib::DateTime::now_local() {
                self.update_clock(&now);
            }
            return;
        }
        self.clock.set_tooltip_text(Some(tr("Calendar")));
        self.presentation_label();
        if let Some(accessible) = self.clock.accessible() {
            accessible.set_name(tr("Calendar"));
        }
        for tool in &self.tools {
            if !tool.label.text().is_empty()
                && !tool.button.style_context().has_class("current-project")
            {
                tool.label.set_text(tr(&tool.button.widget_name()));
            }
        }
        self.tasks.refresh_language();
        self.style();
    }

    fn update_clock(&self, now: &glib::DateTime) {
        let format = if self.hours24() { "%H:%M" } else { "%-I:%M %p" };
        for (label, shape) in [(&self.hour, format), (&self.date, "%a, %b %-d")] {
            let text = crate::locale::date(now, shape);
            if label.text() != text {
                label.set_text(&text);
            }
        }
    }

    /// Recompute label fit and motion without changing either saved layout.
    pub(crate) fn refresh_accessibility(&self) {
        self.style();
        self.preference_observers.notify();
    }

    // Drop the borrow before applying a snapshot. GTK signals can update
    // the other open settings editor synchronously.
    fn settings(&self) -> Settings {
        self.settings.borrow().clone()
    }

    fn style(&self) {
        let settings = self.settings();
        let presenting = self.shell.upgrade().is_some_and(|s| s.presenting());
        self.end_presentation.set_visible(presenting);
        if presenting {
            if let Some(child) = self.end_presentation.child() {
                child.show_all();
            }
        }
        if self.shell.upgrade().is_some_and(|shell| !shell.nested) {
            self.tasks.preview_apps(settings.preview_apps);
        }
        let look = settings.style();
        let width = self.width.get();
        // Collapse labels and padding first. Reserve room for at least one
        // running app even at the minimum supported window width.
        let narrow = width < 1000;
        self.transfers.style(presenting, narrow);
        let motion = motion::enabled(&self.root);
        let size = look.size.min(if narrow { 25 } else { 40 });
        let wave = settings.wave() && motion && !presenting;
        let zoom = !wave && look.zoom && width >= 840 && motion;
        let required = 1230
            + (size - 19).max(0) * 10
            + (look.spacing - 3).max(0) * 13
            + if zoom { 100 } else { 0 };
        let labels =
            look.labels && !narrow && crate::accessibility::reading_width(width) >= required;
        self.configure_wave(wave, &settings, size, labels);
        let spacing = look.spacing.min(if narrow { 4 } else { 12 });
        // The revealer must still collapse down to the separate edge
        // target. Give only the visible panel a requested minimum height.
        self.row.set_height_request(look.height);
        self.root.set_height_request(settings.hit_area);
        self.root.set_valign(if settings.top {
            gtk::Align::Start
        } else {
            gtk::Align::End
        });
        self.root.set_halign(if !settings.dock {
            gtk::Align::Fill
        } else {
            match look.align {
                Align::Left => gtk::Align::Start,
                Align::Center => gtk::Align::Center,
                Align::Right => gtk::Align::End,
            }
        });
        self.before
            .set_visible(!settings.dock && look.align != Align::Left);
        self.after
            .set_visible(!settings.dock && look.align != Align::Right);
        let gap = if settings.dock { look.gap } else { 0 };
        self.row.set_margin_top(if settings.top { gap } else { 0 });
        self.row
            .set_margin_bottom(if settings.top { 0 } else { gap });
        self.root.set_margin_start(gap);
        self.root.set_margin_end(gap);
        if !motion {
            motion::finish(&self.revealer);
        }
        flag(&self.row, "at-top", settings.top);
        let changed = self.row.style_context().has_class("dock") != settings.dock
            || self.row.style_context().has_class("opaque-panel") != (look.opacity == 100);
        flag(&self.row, "dock", settings.dock);
        flag(&self.row, "opaque-panel", look.opacity == 100);
        if changed {
            crate::appearance::blur::refresh();
        }
        flag(
            &self.row,
            "compact-height",
            look.height < if settings.dock { 65 } else { 57 },
        );
        flag(&self.row, "custom-size", look.font_size != 13);
        flag(
            &self.row,
            "custom-weight",
            look.font_weight != model::Weight::Default,
        );
        self.tray.set_margin_start(match (settings.dock, narrow) {
            (false, _) => 0,
            (true, true) => 7,
            (true, false) => 12,
        });
        flag(&self.row, "icon-only", !labels);
        flag(&self.row, "narrow", narrow);
        // Apply translucency to the backing color only. Text and glyphs
        // retain full contrast regardless of the wallpaper under the bar.
        let (color, opacity) = crate::appearance::panel_fill(
            settings.dock,
            look.opacity,
            crate::accessibility::high_contrast(),
        );
        let family = if model::family_name(&look.font_family) {
            format!(
                "font-family: \"{}\", Inter, \"Noto Sans\", sans-serif;",
                look.font_family
            )
        } else {
            String::new()
        };
        let weight = match look.font_weight {
            model::Weight::Default => "",
            model::Weight::Regular => "font-weight: 400;",
            model::Weight::Bold => "font-weight: 700;",
        };
        let css = format!(
            ".desktop-panel {{background-color: rgba({color},{:.2}); {family} {weight} font-size: {}px;}}",
            opacity,
            crate::accessibility::font_pixels(look.font_size)
        );
        let _ = self.tint.load_from_data(css.as_bytes());
        for area in [&self.row, &self.tray] {
            area.set_spacing(spacing);
        }
        for tool in &self.tools {
            let show = match tool.mark {
                Glyph::Search => settings.search,
                Glyph::Projects => settings.projects,
                Glyph::Agents => settings.agents,
                Glyph::Terminal => settings.terminal,
                Glyph::Widgets => settings.widgets,
                Glyph::Files => settings.files,
                Glyph::Assistant => settings.assistant,
                Glyph::Clipboard => settings.clipboard,
                Glyph::Keyboard => settings.keyboard,
                Glyph::Bin => settings.trash,
                Glyph::Settings => settings.tray_settings,
                Glyph::System => settings.system,
                Glyph::Status => settings.status,
                Glyph::Power if crate::session::standalone() => settings.session,
                _ => true,
            };
            let icon = match tool.mark {
                Glyph::Logo if !settings.dock => size + 6,
                Glyph::Bin
                | Glyph::System
                | Glyph::Status
                | Glyph::Settings
                | Glyph::Keyboard
                | Glyph::Clipboard
                | Glyph::Power
                | Glyph::Expand => size.min(23),
                _ => size,
            };
            let private = matches!(
                tool.mark,
                Glyph::Projects
                    | Glyph::Agents
                    | Glyph::Terminal
                    | Glyph::Widgets
                    | Glyph::Files
                    | Glyph::Assistant
                    | Glyph::Clipboard
                    | Glyph::Bin
                    | Glyph::System
                    | Glyph::Status
            );
            tool.style(show && !(private && presenting), icon, zoom, labels);
        }
        self.clock.set_visible(settings.clock);
        self.date.set_visible(settings.date);
        crate::indicators::set_enabled(&self.indicators, settings.indicators, presenting);
        self.refresh_tray_visibility();
        if let Ok(now) = glib::DateTime::now_local() {
            self.update_clock(&now);
        }
        let minimized = if self.restore.get_visible() {
            self.restore.preferred_width().1 + spacing
        } else {
            0
        };
        let extra = if presenting {
            self.end_presentation.preferred_width().1 + spacing
        } else {
            0
        };
        let transfers = if self.transfers.button.get_visible() {
            self.transfers.button.preferred_width().1 + spacing
        } else {
            0
        };
        let room = width
            - minimized
            - transfers
            - extra
            - self.tray.preferred_width().1
            - 2 * gap
            - 4 * spacing
            - 36;
        if labels {
            // Leave room for two labeled tasks on a laptop. Measure the
            // user's visible shortcuts at their real font size. Prefer to
            // shorten the built-in row before scrolling the first app off
            // screen. Start, Search, project and app names take priority.
            let strip = self.tasks.widget();
            let tools = self
                .tools
                .iter()
                .filter(|tool| tool.button.get_visible() && tool.button.is_ancestor(&strip));
            let used: i32 = tools
                .map(|tool| tool.button.preferred_width().1 + spacing)
                .sum();
            let two_apps = 2 * (size + spacing + 100);
            if room < used + two_apps {
                for tool in &self.tools {
                    if matches!(
                        tool.mark,
                        Glyph::Terminal
                            | Glyph::Assistant
                            | Glyph::Agents
                            | Glyph::Widgets
                            | Glyph::Files
                    ) {
                        tool.label.hide();
                    }
                }
            }
        }
        self.tasks.spacing(spacing);
        self.tasks
            .style(size, labels, settings.group, zoom, room.max(54));
        self.sync_geometry();
    }

    /// Apply continuously for interactive sliders. Coalesce disk writes and
    /// always flush the final value when leaving Settings or the application.
    fn edit(self: &Rc<Self>, update: impl FnOnce(&mut Settings)) {
        let mut value = self.settings();
        update(&mut value);
        let value = value.normalized();
        if *self.settings.borrow() == value {
            return;
        }
        let hours24 = value.hours24;
        let previous = self.settings.replace(value);
        if previous.live_previews && !self.live_previews() {
            crate::portals::previews::stop_hover();
        }
        if previous.hours24 != hours24 {
            crate::locale::clock_changed(hours24);
        }
        self.style();
        self.preference_observers.notify();
        self.dirty.set(true);
        if let Some(id) = self.write.take() {
            id.remove();
        }
        let id = glib::timeout_add_local_once(
            Duration::from_millis(280),
            glib::clone!(@weak self as panel => move || {
                panel.write.take();
                panel.flush();
            }),
        );
        self.write.replace(Some(id));
    }

    pub fn flush(&self) {
        if let Err(error) = self.try_flush() {
            eprintln!("Could not save the taskbar settings: {error}");
            if let Some(shell) = self.shell.upgrade() {
                shell.message("Couldn’t save taskbar settings. Check the configuration directory.");
            }
        }
    }

    pub(crate) fn try_flush(&self) -> std::io::Result<()> {
        if self.dirty.get() {
            crate::config::save("taskbar", &*self.settings.borrow())?;
            self.dirty.set(false);
        }
        Ok(())
    }

    pub fn adjust(self: &Rc<Self>, action: Adjustment) {
        self.edit(move |settings| match action {
            Adjustment::Dock => settings.dock = true,
            Adjustment::CenteredDock => {
                // Center only the Dock. The taskbar has its own saved
                // alignment and switching back must still restore it.
                settings.dock = true;
                settings.dock_style.align = Align::Center;
            }
            Adjustment::Taskbar => settings.dock = false,
            Adjustment::AutoHide => settings.visibility = Visibility::Auto,
            Adjustment::Covered => settings.visibility = Visibility::Dodge,
            Adjustment::Visible => settings.visibility = Visibility::Always,
            Adjustment::Top => settings.top = true,
            Adjustment::Bottom => settings.top = false,
        });
    }

    /// Narrow, explicit MCP projection. Never serialize preferences,
    /// pin identifiers or window titles for local client status requests.
    pub fn public_layout(&self) -> serde_json::Value {
        let settings = self.settings.borrow();
        serde_json::json!({
            "layout":if settings.dock {"dock"} else {"taskbar"},
            "edge":if settings.top {"top"} else {"bottom"},
            "visibility":settings.visibility
        })
    }

    pub fn dismiss_tasks(&self) {
        self.tasks.dismiss_menu();
    }

    fn presentation_label(&self) {
        self.end_presentation.set_label(tr("End presentation"));
        let hint = tr("End Presentation Mode · Ctrl+Alt+H");
        self.end_presentation.set_tooltip_text(Some(hint));
        ui::accessible_name(&self.end_presentation, hint);
    }

    pub(crate) fn set_presenting(&self, enabled: bool) {
        if enabled {
            self.presentation_label();
        }
        self.wave.stop();
        self.tasks.set_presenting(enabled);
        self.style();
    }

    pub(crate) fn restore_count(&self, count: usize) {
        self.restore.set_tooltip_text(Some(&format!(
            "{} · {count}",
            tr("Restore Minimized Windows")
        )));
        if self.restore.get_visible() != (count > 0) {
            self.restore.set_visible(count > 0);
            if let Some(child) = self.restore.child() {
                child.show_all();
            }
            self.style();
        }
    }

    /// The animation follows the actual restore button on either panel.
    pub(crate) fn restore_anchor(&self) -> Option<i32> {
        if !self.restore.is_mapped() || self.restore.allocated_width() < 2 {
            return None;
        }
        self.restore
            .translate_coordinates(&self.root.parent()?, self.restore.allocated_width() / 2, 0)
            .map(|(x, _)| x)
    }

    pub(crate) fn tasks(&self) -> &Rc<Tasks> {
        &self.tasks
    }

    /// Task buttons and the overview share one connection. Their window
    /// IDs are local to that connection, never globally meaningful.
    pub(crate) fn windows(&self) -> &Rc<Windows> {
        &self.windows
    }

    pub fn workspace(&self, id: u64, name: &str) {
        if let Some(tool) = self.tools.iter().find(|t| t.mark == Glyph::Projects) {
            let title = if id == 0 { tr("Projects") } else { name };
            tool.label.set_ellipsize(pango::EllipsizeMode::End);
            tool.label.set_width_chars(7);
            tool.label.set_max_width_chars(12);
            tool.label.set_text(title);
            tool.button.set_tooltip_text(Some(&format!(
                "{} · {name} · Ctrl+Alt+W",
                tr("Project Workspaces")
            )));
            flag(&tool.button, "current-project", id != 0);
            flag(&tool.image, "project-active", id != 0);
            tool.image.queue_draw();
            self.style();
        }
    }

    pub fn agent_progress(&self, count: usize, waiting: bool) {
        if let Some(tool) = self.tools.iter().find(|t| t.mark == Glyph::Agents) {
            let hint = if waiting {
                tr("Local MCP Request · Ctrl+Alt+M").into()
            } else if count > 0 {
                format!(
                    "{} · {count} {} · Ctrl+Alt+A",
                    tr("Agent Center"),
                    tr("active")
                )
            } else {
                tr("Agent Center · Ctrl+Alt+A").into()
            };
            tool.button.set_tooltip_text(Some(&hint));
            flag(&tool.image, "working", count > 0 || waiting);
            tool.image.queue_draw();
        }
    }

    pub fn unread(&self, count: usize) {
        if let Some(tool) = self.tools.iter().find(|tool| tool.mark == Glyph::Status) {
            let label = if count == 0 {
                tr("Notifications · Ctrl+Alt+N").into()
            } else {
                format!(
                    "{} · {count} {} · Ctrl+Alt+N",
                    tr("Notifications"),
                    tr("unread")
                )
            };
            tool.button.set_tooltip_text(Some(&label));
            if let Some(accessible) = tool.button.accessible() {
                accessible.set_name(&label);
            }
            flag(&tool.image, "unread", count > 0);
            tool.image.queue_draw();
        }
    }

    /// Language & time and Taskbar & Dock both edit this same preference.
    pub(crate) fn set_hours24(self: &Rc<Self>, enabled: bool) {
        self.edit(|settings| settings.hours24 = enabled);
        self.flush();
    }

    pub(crate) fn hours24(&self) -> bool {
        self.settings.borrow().hours24
    }

    pub fn top(&self) -> bool {
        self.settings.borrow().top
    }

    pub(crate) fn live_previews(&self) -> bool {
        self.settings.borrow().live_previews
            && !self.shell.upgrade().is_some_and(|s| s.presenting())
    }

    /// Return the actual center of a panel button in output coordinates.
    /// In a Plasma window the parent is the root overlay. On COSMIC it is
    /// the full-width holder on the panel layer. Translating into that parent
    /// accounts for Dock alignment, pins, tray toggles and monitor scaling.
    pub fn anchor_x(&self, page: Page) -> Option<i32> {
        let button = match page {
            Page::Calendar => &self.clock,
            _ => {
                let icon = match page {
                    Page::Clipboard => Glyph::Clipboard,
                    Page::Trash => Glyph::Bin,
                    Page::Keys => Glyph::Keyboard,
                    Page::Status(true) => Glyph::Status,
                    Page::Status(false) => Glyph::System,
                    Page::Menu | Page::MenuSettings => Glyph::Logo,
                    _ => return None,
                };
                &self.tools.iter().find(|tool| tool.mark == icon)?.button
            }
        };
        if !button.get_visible() {
            return None;
        }
        let holder = self.root.parent()?;
        button
            .translate_coordinates(&holder, button.allocated_width() / 2, 0)
            .map(|(x, _)| x)
    }

    pub(crate) fn is_dock(&self) -> bool {
        self.settings.borrow().dock
    }

    pub fn height(&self) -> i32 {
        self.row.preferred_height().1.max(1)
    }

    pub fn reserve(&self) -> i32 {
        if self.settings.borrow().visibility == Visibility::Always {
            self.height()
        } else {
            0
        }
    }
}
