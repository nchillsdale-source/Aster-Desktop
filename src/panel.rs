//! A single taskbar shared by the windowed and nested modes. Its appearance,
//! input target and reserved screen area are independent. A hidden bar keeps
//! a narrow edge target, and a floating dock only owns its actual width.
mod icons;
mod model;
mod preferences;
mod visibility;

use crate::{
    launcher::Launcher,
    shell::{Page, Shell},
    tasks::Tasks,
    ui, widgets,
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
    start: gtk::Box,
    tray: gtk::Box,
    before: gtk::Box,
    after: gtk::Box,
    tools: Vec<Tool>,
    clock: gtk::Button,
    hour: gtk::Label,
    date: gtk::Label,
    tint: gtk::CssProvider,
    windows: Rc<Windows>,
    tasks: Rc<Tasks>,
    settings: Cell<Settings>,
    width: Cell<i32>,
    hovering: Cell<bool>,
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

impl Panel {
    pub fn new(shell: &Rc<Shell>, launcher: &Launcher) -> Rc<Self> {
        let settings = crate::config::load::<Settings>("taskbar").normalized();
        let windows = Windows::new(shell.nested);
        let tasks = Tasks::new(launcher, windows.clone());
        let root = gtk::EventBox::new();
        root.style_context().add_class("panel-hit");
        let revealer = gtk::Revealer::new();
        let row = ui::hbox(0);
        row.style_context().add_class("desktop-panel");
        let tint = gtk::CssProvider::new();
        row.style_context()
            .add_provider(&tint, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        let start = ui::hbox(0);
        let tray = ui::hbox(0);
        let before = ui::hbox(0);
        let after = ui::hbox(0);
        for filler in [&before, &after] {
            filler.set_no_show_all(true);
        }
        row.pack_start(&before, true, true, 0);
        row.add(&start);
        row.add(&tasks.widget());
        row.pack_start(&after, true, true, 0);
        row.add(&tray);
        revealer.add(&row);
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
        menu.button.connect_button_press_event(
            glib::clone!(@weak shell => @default-return glib::Propagation::Proceed, move |_,event| {
                if event.button() == 3 {
                    shell.toggle(Page::MenuSettings);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }),
        );
        menu.button.connect_popup_menu(
            glib::clone!(@weak shell => @default-return false, move |_| {
                shell.toggle(Page::MenuSettings);
                true
            }),
        );
        let search = Tool::new(
            Glyph::Search,
            "Search apps",
            "Quick launcher · Super+A or Ctrl+Space",
            open(Page::Quick),
        );
        search.button.style_context().add_class("app-search");
        start.add(&menu.button);
        start.add(&search.button);
        start.add(&divider());
        tools.extend([menu, search]);
        for tool in [
            Tool::new(
                Glyph::Projects,
                "Projects",
                "Project workspaces · Ctrl+Alt+W",
                open(Page::Workspaces),
            ),
            Tool::new(
                Glyph::Terminal,
                "Terminal",
                "Drop-down terminal · F12 or Ctrl+`",
                glib::clone!(@weak shell => move || shell.terminal()),
            ),
            Tool::new(
                Glyph::Assistant,
                "Assistant",
                "Local assistant · Ctrl+Shift+I",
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
                "Add or edit widgets · Ctrl+Shift+W",
                open(Page::Widgets(None)),
            ),
        ] {
            start.add(&tool.button);
            tools.push(tool);
        }
        for tool in [
            Tool::new(
                Glyph::Settings,
                "",
                "Taskbar settings · Ctrl+Alt+P",
                open(Page::Taskbar),
            ),
            Tool::new(
                Glyph::Keyboard,
                "",
                "Keyboard shortcuts · Ctrl+Alt+K",
                open(Page::Keys),
            ),
            Tool::new(
                Glyph::Clipboard,
                "",
                "Clipboard history · Ctrl+Shift+V",
                open(Page::Clipboard),
            ),
            Tool::new(Glyph::Bin, "", "Recycle bin", open(Page::Trash)),
        ] {
            if tool.mark == Glyph::Bin {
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
        clock.set_tooltip_text(Some("Calendar"));
        clock.set_no_show_all(true);
        clock.style_context().add_class("panel-clock");
        let stamp = ui::vbox(1);
        let hour = ui::label("", "panel-hours");
        let date = ui::label("", "panel-date");
        date.set_no_show_all(true);
        for field in [&hour, &date] {
            field.set_xalign(0.5);
            stamp.add(field);
        }
        clock.add(&stamp);
        stamp.show_all();
        clock.connect_clicked(glib::clone!(@weak shell => move |_| shell.toggle(Page::Calendar)));
        tray.add(&clock);

        let end = if shell.nested {
            Tool::new(
                Glyph::Power,
                "",
                "Close nested Aster desktop",
                glib::clone!(@weak shell => move || shell.window.close()),
            )
        } else {
            Tool::new(
                Glyph::Expand,
                "",
                "Toggle fullscreen · F11",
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
            start,
            tray,
            before,
            after,
            tools,
            clock,
            hour,
            date,
            tint,
            windows,
            tasks,
            settings: Cell::new(settings),
            width: Cell::new(1280),
            hovering: Cell::new(false),
            pending: RefCell::new(None),
            write: RefCell::new(None),
            dirty: Cell::new(false),
        });
        panel.root.show_all();
        panel.revealer.set_reveal_child(true);
        panel.connect(shell);
        panel.tick();
        panel.style();
        panel
    }

    fn tick(self: &Rc<Self>) {
        self.update_clock();
        // Align to local minute boundaries. One timer per minute is enough
        // for the clock, even with hover and running-window updates enabled.
        let second = glib::DateTime::now_local()
            .map(|now| now.second())
            .unwrap_or_default();
        let delay = Duration::from_secs((60 - second).max(1) as u64);
        glib::timeout_add_local_once(
            delay,
            glib::clone!(@weak self as panel => move || panel.tick()),
        );
    }

    fn update_clock(&self) {
        let (mut time, day) = widgets::clock_text();
        if self.settings.get().hours24 {
            if let Ok(formatted) = glib::DateTime::now_local().and_then(|now| now.format("%H:%M")) {
                time = formatted.to_string();
            }
        }
        self.hour.set_text(&time);
        self.date.set_text(&day);
    }

    fn style(&self) {
        let settings = self.settings.get();
        let look = settings.style();
        let width = self.width.get();
        // Collapse labels and padding first. Reserve room for at least one
        // running app even at the minimum supported window width.
        let narrow = width < 1000;
        let zoom = look.zoom && width >= 840;
        let size = look.size.min(if narrow { 25 } else { 40 });
        let required = 1170
            + (size - 19).max(0) * 10
            + (look.spacing - 3).max(0) * 13
            + if zoom { 100 } else { 0 };
        let labels = look.labels && !narrow && width >= required;
        let spacing = look.spacing.min(if narrow { 4 } else { 12 });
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
        self.revealer.set_transition_type(if settings.top {
            gtk::RevealerTransitionType::SlideDown
        } else {
            gtk::RevealerTransitionType::SlideUp
        });
        self.revealer
            .set_transition_duration(if settings.animate { 135 } else { 0 });
        flag(&self.row, "at-top", settings.top);
        flag(&self.row, "dock", settings.dock);
        flag(&self.row, "icon-only", !labels);
        flag(&self.row, "narrow", narrow);
        // Apply translucency to the backing color only. Text and glyphs
        // retain full contrast regardless of the wallpaper under the bar.
        let color = if settings.dock {
            "29,32,45"
        } else {
            "20,23,34"
        };
        let css = format!(
            ".desktop-panel {{background-color: rgba({color},{:.2});}}",
            look.opacity as f64 / 100.
        );
        let _ = self.tint.load_from_data(css.as_bytes());
        for area in [&self.row, &self.start, &self.tray] {
            area.set_spacing(spacing);
        }
        for tool in &self.tools {
            let show = match tool.mark {
                Glyph::Search => settings.search,
                Glyph::Projects => settings.projects,
                Glyph::Agents => settings.agents,
                Glyph::Terminal => settings.terminal,
                Glyph::Widgets => settings.widgets,
                Glyph::Assistant => settings.assistant,
                Glyph::Clipboard => settings.clipboard,
                Glyph::Keyboard => settings.keyboard,
                Glyph::Bin => settings.trash,
                _ => true,
            };
            let icon = match tool.mark {
                Glyph::Logo if !settings.dock => size + 6,
                Glyph::Bin
                | Glyph::Settings
                | Glyph::Keyboard
                | Glyph::Clipboard
                | Glyph::Power
                | Glyph::Expand => size.min(23),
                _ => size,
            };
            tool.style(show, icon, zoom, labels);
        }
        self.clock.set_visible(settings.clock);
        self.date.set_visible(settings.date);
        self.update_clock();
        let room = width
            - self.start.preferred_width().1
            - self.tray.preferred_width().1
            - 2 * gap
            - 4 * spacing
            - 36;
        self.tasks.spacing(spacing);
        self.tasks
            .style(size, labels, settings.group, zoom, room.max(54));
        self.sync_geometry();
    }

    /// Apply continuously for interactive sliders. Coalesce disk writes and
    /// always flush the final value when leaving Settings or the application.
    fn edit(self: &Rc<Self>, update: impl FnOnce(&mut Settings)) {
        let mut value = self.settings.get();
        update(&mut value);
        let value = value.normalized();
        if self.settings.replace(value) == value {
            return;
        }
        self.style();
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
        if !self.dirty.replace(false) {
            return;
        }
        if let Err(error) = crate::config::save("taskbar", &self.settings.get()) {
            eprintln!("Could not save the taskbar settings: {error}");
            self.dirty.set(true);
            if let Some(shell) = self.shell.upgrade() {
                shell.message("Couldn’t save taskbar settings. Check the configuration directory.");
            }
        }
    }

    pub fn adjust(self: &Rc<Self>, action: Adjustment) {
        self.edit(move |settings| match action {
            Adjustment::Dock => settings.dock = true,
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
        let settings = self.settings.get();
        serde_json::json!({
            "layout":if settings.dock {"dock"} else {"taskbar"},
            "edge":if settings.top {"top"} else {"bottom"},
            "visibility":settings.visibility
        })
    }

    pub fn dismiss_tasks(&self) {
        self.tasks.dismiss_menu();
    }

    pub fn workspace(&self, id: u64, name: &str) {
        if let Some(tool) = self.tools.iter().find(|t| t.mark == Glyph::Projects) {
            let title = if id == 0 { "Projects" } else { name };
            tool.label.set_ellipsize(pango::EllipsizeMode::End);
            tool.label.set_max_width_chars(12);
            tool.label.set_text(title);
            tool.button
                .set_tooltip_text(Some(&format!("Project workspaces · {name} · Ctrl+Alt+W")));
            flag(&tool.button, "current-project", id != 0);
            flag(&tool.image, "project-active", id != 0);
            tool.image.queue_draw();
            self.style();
        }
    }

    pub fn agent_progress(&self, count: usize, waiting: bool) {
        if let Some(tool) = self.tools.iter().find(|t| t.mark == Glyph::Agents) {
            let hint = if waiting {
                "Local MCP request · Ctrl+Alt+M".into()
            } else if count > 0 {
                format!("Agent Center · {count} active · Ctrl+Alt+A")
            } else {
                "Agent Center · Ctrl+Alt+A".into()
            };
            tool.button.set_tooltip_text(Some(&hint));
            flag(&tool.image, "working", count > 0 || waiting);
            tool.image.queue_draw();
        }
    }

    pub fn top(&self) -> bool {
        self.settings.get().top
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

    #[cfg(test)]
    pub fn is_dock(&self) -> bool {
        self.settings.get().dock
    }

    pub fn height(&self) -> i32 {
        self.row.preferred_height().1.max(1)
    }

    pub fn reserve(&self) -> i32 {
        if self.settings.get().visibility == Visibility::Always {
            self.height()
        } else {
            0
        }
    }
}
