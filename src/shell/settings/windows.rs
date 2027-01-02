//! Arrange normal applications, set a default position for new windows,
//! or save a named snapshot. The Settings page owns only a small model
//! and its controls. The compositor remains the source of live geometry.
// Test the compositor’s exact integer layout math without a GPU or a second build.
#[cfg(test)]
#[path = "../../../compositor/src/geometry.rs"]
mod geometry;
#[path = "../../../compositor/src/mouse.rs"]
mod mouse;
pub(in crate::shell::settings) mod organize;
pub(super) use mouse::Mouse;
#[path = "../../../compositor/src/protocol.rs"]
mod protocol;
pub(in crate::shell) use protocol::DisplayTiming;
pub(crate) use protocol::{valid_layout, FrameStats, Slot};
#[cfg(test)]
#[path = "../../../compositor/src/performance.rs"]
mod performance;
#[cfg(test)]
#[path = "../../../compositor/src/reopen.rs"]
mod reopen;
mod service;
#[cfg(test)]
#[path = "../../../compositor/src/smoothing.rs"]
mod smoothing;
mod tiles;
pub(in crate::shell::settings) mod zones;

pub(crate) fn frame_probe(id: u64, finish: bool) -> Option<FrameStats> {
    Endpoint::current()?.frame_probe(id, finish)
}

/// These requests share the existing compositor lease. No titles or
/// live surface identifiers are retained by Desktop Time Machine.
pub(in crate::shell) fn can_arrange() -> bool {
    Endpoint::current().is_some()
}

pub(in crate::shell) fn positions(done: impl FnOnce(Option<Vec<Slot>>) + 'static) {
    let Some(endpoint) = Endpoint::current() else {
        return done(None);
    };
    endpoint.request(Request::Inventory, move |reply| {
        done(match reply {
            Reply::Windows(windows) => Some(windows.into_iter().map(|w| w.slot).collect()),
            _ => None,
        })
    });
}

pub(in crate::shell) fn arrange(slots: Vec<Slot>, done: impl FnOnce(Option<usize>) + 'static) {
    let Some(endpoint) = Endpoint::current().filter(|_| valid_layout(&slots)) else {
        return done(None);
    };
    let count = slots.len();
    endpoint.request(Request::Restore(slots), move |reply| {
        done(match reply {
            Reply::Moved(moved) if moved <= count => Some(moved),
            _ => None,
        });
    });
}

pub(in crate::shell) struct DisplayLocked;

/// A separate lease keeps the HUD independent of the Diagnostics worker.
/// The compositor validates the connector and refuses samples while locked.
pub(in crate::shell) fn display_probe(
    output: Option<String>,
    done: impl FnOnce(Result<Option<DisplayTiming>, DisplayLocked>) + 'static,
) {
    let Some(endpoint) = Endpoint::current() else {
        return done(Ok(None));
    };
    endpoint.request(Request::DisplayProbe(output), move |reply| {
        done(match reply {
            Reply::DisplayTiming(timing) => Ok(Some(timing)),
            Reply::DisplayLocked => Err(DisplayLocked),
            _ => Ok(None),
        });
    });
}

#[cfg(test)]
pub(in crate::shell) mod test_peer {
    pub(in crate::shell) use super::protocol::{
        LiveSlot, Options, Reply, Request, Rule, Tool, WindowInfo, Zone,
    };

    pub(in crate::shell) fn request(request: Request, done: impl FnOnce(Reply) + 'static) {
        super::Endpoint::current().unwrap().request(request, done);
    }
}

use self::{
    protocol::*,
    service::{Endpoint, Preferences},
};
use crate::{
    effects,
    locale::tr,
    shell::Shell,
    ui::{self, preferences as pref},
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

thread_local! {
    // GTK gesture handlers share this value. Never reload settings during
    // pointer motion or hold a duplicate model for each internal frame.
    static SNAP: Cell<bool> = const { Cell::new(true) };
    static REMEMBER: Cell<bool> = const { Cell::new(true) };
}

pub(in crate::shell) fn snap_enabled() -> bool {
    SNAP.get()
}

pub(in crate::shell) fn remember_enabled() -> bool {
    REMEMBER.get()
}

/// Lumen runs outside the shell process. Keep its usual size preference
/// on other desktops without reading Aster settings on every allocation.
pub(crate) fn remember_app_windows() -> bool {
    (std::env::var("ASTER_NESTED").as_deref() != Ok("1")
        && !std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .split(':')
            .any(|id| id.eq_ignore_ascii_case("Aster")))
        || Preferences::load().options.remember
}

/// Install the initial snap policy before launching project applications.
/// No monitor, shell process or retained connection is required afterwards.
pub(in crate::shell) fn configure() {
    let prefs = Preferences::load();
    SNAP.set(prefs.options.snap);
    REMEMBER.set(prefs.options.remember);
    if let Some(endpoint) = Endpoint::current() {
        endpoint.configure(&prefs.options);
        if crate::session::standalone() {
            endpoint.configure_mouse(super::mouse::load());
        }
    }
}

/// Called on initial mount and only after a workspace switch commits.
/// Replace the compositor's zones even when the incoming layout is off.
pub(in crate::shell) fn mount_project(id: u64) {
    if let Some(endpoint) = Endpoint::current() {
        zones::Profiles::load_for(id).publish(&endpoint);
    }
}

/// GTK can keep an old page alive while the shell switches away and back.
/// Never apply its editor state or an in-flight inventory to a later visit.
struct Scope {
    project: u64,
    session: u64,
    shell: Weak<Shell>,
}

impl Scope {
    fn new(shell: &Rc<Shell>) -> Self {
        Self {
            project: shell.workspaces.borrow().active().id,
            session: shell.workspace_session.get(),
            shell: Rc::downgrade(shell),
        }
    }

    fn current(&self) -> bool {
        self.shell.upgrade().is_some_and(|s| {
            s.workspace_session.get() == self.session
                && s.workspaces.borrow().active().id == self.project
        })
    }
}

fn workspace_label(shell: &Shell) -> gtk::Label {
    let name = crate::windows::caption(&shell.workspaces.borrow().active().name);
    let label = ui::short(&format!("{} · {name}", tr("Workspace")), "pref-title", 44);
    label.set_widget_name("window-workspace");
    label
}

/// The compositor checks the backend again. A nested preview has no
/// physical devices of its own and never forwards preferences to its host.
pub(super) fn apply_mouse(value: Mouse, done: impl FnOnce(&'static str) + 'static) {
    if !crate::session::standalone() {
        done(super::mouse::PREVIEW);
    } else if let Some(endpoint) = Endpoint::current() {
        endpoint.request(Request::Mouse(value), move |reply| {
            done(match reply {
                Reply::Mouse {
                    connected: false, ..
                } => "Saved. Settings will apply when you connect a mouse.",
                Reply::Mouse {
                    complete: false, ..
                } => "Saved. Some options are unavailable on this mouse.",
                Reply::Mouse { .. } => "Mouse settings applied.",
                _ => "Saved for the next Aster session.",
            })
        });
    } else {
        done("Saved for the next Aster session.");
    }
}

/// Reuse the authenticated window endpoint. A Plasma preview has no
/// compositor endpoint and must never change the host's window behavior.
pub(crate) fn send_effects(value: effects::Effects) -> bool {
    match Endpoint::current() {
        Some(endpoint) => endpoint.effects(value),
        None => {
            std::env::var_os("ASTER_SESSION_DIR").is_none()
                || std::env::var("ASTER_NESTED").as_deref() != Ok("1")
        }
    }
}

pub(crate) fn send_appearance(blur: Option<u8>, radius: u8, shadow: Option<u8>) {
    // Coalesce retries. The nonblocking endpoint can be temporarily
    // busy during login. An older retry must never undo a newer edit.
    thread_local! {
        static REVISION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    fn send(value: Appearance, revision: u64, retries: u8) {
        if REVISION.get() != revision {
            return;
        }
        let Some(endpoint) = Endpoint::current() else {
            return;
        };
        if !endpoint.appearance(value) && retries > 0 {
            glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || {
                send(value, revision, retries - 1);
            });
        }
    }
    let revision = REVISION.get().wrapping_add(1);
    REVISION.set(revision);
    send(
        Appearance {
            blur,
            radius,
            shadow,
        },
        revision,
        3,
    );
}

/// Ask the compositor that owns these windows. The wallpaper can run on
/// another context or be a still image, so its status is not useful here.
/// A missing or older compositor leaves the rest of Settings functional.
pub(super) fn window_renderer(done: impl FnOnce(String) + 'static) {
    if let Some(endpoint) = Endpoint::current() {
        endpoint.request(Request::WindowRenderer, move |reply| {
            done(renderer_name(reply))
        });
    } else {
        done(tr("Unavailable").to_owned());
    }
}

/// A reported GL name can be a translated or software implementation.
/// Only the KMS backend identifies the renderer driving the actual desktop.
/// The switcher also verifies the EGL device on its own context.
#[derive(Debug, PartialEq)]
pub(in crate::shell) enum Device {
    Drm(String),
    Software,
    Unknown,
}

fn device(reply: Reply) -> Device {
    match reply {
        Reply::DesktopAcceleration(DesktopAcceleration::HardwareDrmNode(node))
            if crate::svg::carousel_gpu::valid_node(&node) =>
        {
            Device::Drm(node)
        }
        Reply::DesktopAcceleration(DesktopAcceleration::Software) => Device::Software,
        _ => Device::Unknown,
    }
}

pub(in crate::shell) fn carousel_device(done: impl FnOnce(Device) + 'static) {
    let Some(endpoint) = Endpoint::current() else {
        return done(Device::Unknown);
    };
    endpoint.request(Request::DesktopAcceleration, move |reply| {
        done(device(reply));
    });
}

fn renderer_name(reply: Reply) -> String {
    match reply {
        Reply::WindowRenderer(WindowRenderer::OpenGlEs(name)) if valid_id(&name) => {
            let path = if crate::svg::software_renderer(&name) {
                tr("Software Rendering")
            } else {
                "OpenGL ES"
            };
            format!("{path} · {name}")
        }
        Reply::WindowRenderer(WindowRenderer::PrimaryDrmNode(node)) if valid_id(&node) => {
            format!("{} · {node}", tr("Primary Graphics Device"))
        }
        Reply::WindowRenderer(WindowRenderer::Software) => tr("Software Rendering").to_owned(),
        _ => tr("Unavailable").to_owned(),
    }
}

struct Controls {
    scope: Scope,
    endpoint: Option<Endpoint>,
    prefs: RefCell<Preferences>,
    // A short-lived inventory. Never written unless Save is requested.
    windows: RefCell<Vec<LiveSlot>>,
    pick: gtk::ComboBoxText,
    apply: gtk::Button,
    remember: gtk::Button,
    position: gtk::Label,
    zone: Cell<Zone>,
    rules: gtk::Box,
    layouts: gtk::Box,
    // Removal rebuilds the row list. Move focus back to a stable control
    // instead of leaving the keyboard on a button that no longer exists.
    rule_app: gtk::Entry,
    layout_name: gtk::Entry,
    status: gtk::Label,
    busy: Cell<bool>,
}

fn action(title: &str, name: &str, class: &str) -> gtk::Button {
    let button = ui::button(tr(title), class);
    button.set_widget_name(name);
    button.set_height_request(36);
    button
}

fn entry(title: &str, name: &str, length: i32) -> gtk::Entry {
    let input = gtk::Entry::new();
    input.set_widget_name(name);
    input.set_max_length(length);
    input.set_width_chars(12);
    input.set_placeholder_text(Some(tr(title)));
    // A newly selected tab can receive focus before its entries have a
    // useful allocation. GTK then scrolls to the old 1×1 rectangle. Use
    // the updated viewport range and leave any subsequent focus alone.
    input.connect_size_allocate(|entry, rect| {
        if !entry.is_focus() || rect.height() <= 1 || rect.width() <= 1 {
            return;
        }
        glib::idle_add_local_once(glib::clone!(@weak entry => move || {
            if !entry.is_mapped() || !entry.is_focus() { return; }
            let Some(scroll) = entry.ancestor(gtk::ScrolledWindow::static_type())
                .and_downcast::<gtk::ScrolledWindow>() else { return; };
            let Some((_, y)) = entry.translate_coordinates(&scroll, 0, 0) else { return; };
            let adjustment = scroll.vadjustment();
            let top = adjustment.value() + f64::from(y);
            adjustment.clamp_page(top, top + f64::from(entry.allocated_height()).min(adjustment.page_size()));
        }));
    });
    if let Some(a) = input.accessible() {
        a.set_name(tr(title));
    }
    input
}

pub(super) fn panel(shell: &Rc<Shell>) -> gtk::Widget {
    let page = ui::vbox(12);
    let scope = Scope::new(shell);
    let controls = Rc::new(Controls {
        endpoint: Endpoint::current(),
        prefs: RefCell::new(Preferences::load_for(scope.project)),
        scope,
        windows: RefCell::default(),
        pick: gtk::ComboBoxText::new(),
        apply: action("Move Window", "window-move", "primary"),
        remember: action("Save App Rule", "window-remember", "secondary"),
        position: ui::label(tiles::title(Zone::Left), "pref-value"),
        zone: Cell::new(Zone::Left),
        rules: ui::vbox(7),
        layouts: ui::vbox(7),
        rule_app: entry("Application ID", "window-rule-app", 160),
        layout_name: entry("Layout name", "window-layout-name", 40),
        status: ui::paragraph("", "pref-help"),
        busy: Cell::new(false),
    });

    let behavior = pref::group("");
    behavior.style_context().add_class("window-preferences");
    let options = controls.prefs.borrow().options.clone();
    for (id, title, hint, active, field, message) in [
        (
            "windows-remember",
            "Remember Window Positions and Sizes",
            "Reopen windows where you closed them. App Rules take priority.",
            options.remember,
            (|o: &mut Options, value| o.remember = value) as fn(&mut Options, bool),
            "Window preference saved.",
        ),
        (
            "windows-snap",
            "Snap Windows at Screen Edges",
            "Drag to an edge for half the screen, a corner for a quarter or the top to maximize. Release when the preview appears.",
            options.snap,
            |o: &mut Options, value| o.snap = value,
            "Snap preference saved.",
        ),
    ] {
        let (toggle, _) = super::toggle(id, title, hint);
        toggle.set_active(active);
        toggle.connect_toggled(glib::clone!(@weak controls => move |button| {
            if !button.is_sensitive() || !button.is_mapped() { return; }
            let value = button.is_active();
            if !controls.change(|prefs| { field(&mut prefs.options, value); Ok(()) }, message) {
                button.set_sensitive(false);
                button.set_active(!value);
                button.set_sensitive(true);
            }
        }));
        behavior.add(&toggle);
    }
    page.add(&behavior);

    let views = gtk::Stack::new();
    views.set_homogeneous(false);
    let pages = ["arrange", "layouts", "rules"];
    let (switch, tabs) = pref::choice_buttons(
        "",
        &[tr("Arrange"), tr("Saved Layouts"), tr("App Rules")],
        0,
        glib::clone!(@weak views => move |index| views.set_visible_child_name(pages[index])),
    );
    switch.set_widget_name("window-tabs");
    // A Settings search for project layouts should land on the workspace
    // editor, even when the user already has another window tab open.
    let saved = &tabs[1];
    pref::on_search(
        &page,
        glib::clone!(@weak saved => move |query| {
            let query = crate::launcher::fold(query);
            if ["layout", "distribuci", "diseño", "posiciones actuales"]
                .iter().any(|term| query.contains(term))
            {
                saved.set_active(true);
                saved.grab_focus();
            }
        }),
    );
    page.add(&switch);
    controls.status.set_widget_name("windows-status");
    if let Some(a) = controls.status.accessible() {
        a.set_role(gtk::atk::Role::Statusbar);
    }
    page.add(&controls.status);
    views.add_named(&controls.arrange(), pages[0]);
    views.add_named(&controls.saved(shell), pages[1]);
    views.add_named(&controls.app_rules(), pages[2]);
    page.add(&views);
    // Everything else closing over the view is weak. Navigating away
    // removes the page and drops any in-flight reply with it.
    page.connect_map(move |_| controls.refresh());
    page.upcast()
}

impl Controls {
    fn change(
        self: &Rc<Self>,
        edit: impl FnOnce(&mut Preferences) -> Result<(), &'static str>,
        message: &str,
    ) -> bool {
        if !self.scope.current() {
            return false;
        }
        let mut prefs = self.prefs.borrow().clone();
        if let Err(error) = edit(&mut prefs) {
            self.status.set_text(tr(error));
            return false;
        }
        if prefs
            .save_changes(self.scope.project, &self.prefs.borrow())
            .is_err()
        {
            self.status.set_text(tr(
                "Could not save this choice. Check that your profile is writable.",
            ));
            return false;
        }
        let options_changed = self.prefs.borrow().options != prefs.options;
        let live = !options_changed
            || self
                .endpoint
                .as_ref()
                .is_some_and(|e| e.configure(&prefs.options));
        SNAP.set(prefs.options.snap);
        REMEMBER.set(prefs.options.remember);
        let previous = self.prefs.replace(prefs);
        let refresh = {
            let current = self.prefs.borrow();
            previous.options.rules != current.options.rules || previous.layouts != current.layouts
        };
        self.status.set_text(tr(if live || self.endpoint.is_none() {
            message
        } else {
            "Saved for the next Aster session."
        }));
        if refresh {
            self.fill_lists();
        }
        true
    }

    fn selected(&self) -> Option<(u64, Key)> {
        let i = self.pick.active()? as usize;
        self.windows
            .borrow()
            .get(i)
            .map(|w| (w.instance, w.slot.key.clone()))
    }

    fn sensitive(&self) {
        let can_place = self.selected().is_some() && !self.busy.get();
        self.apply.set_sensitive(can_place);
        self.remember.set_sensitive(can_place);
    }

    fn send(self: &Rc<Self>, request: Request, done: impl FnOnce(&Rc<Self>, Reply) + 'static) {
        if !self.scope.current() {
            return;
        }
        let Some(endpoint) = &self.endpoint else {
            return;
        };
        if self.busy.replace(true) {
            self.status.set_text(tr("Waiting for the window manager…"));
            return;
        }
        self.sensitive();
        let weak = Rc::downgrade(self);
        endpoint.request(request, move |reply| {
            let Some(this) = weak.upgrade().filter(|c| c.scope.current()) else {
                return;
            };
            this.busy.set(false);
            this.sensitive();
            if matches!(reply, Reply::Unavailable) {
                this.status
                    .set_text(tr("Window management is unavailable. Try Refresh."));
                return;
            }
            done(&this, reply);
        });
    }

    fn refresh(self: &Rc<Self>) {
        self.sensitive();
        if self.endpoint.is_none() {
            self.status.set_text(tr("Use ./run --nested or an Aster login to arrange live windows. You can set app rules here."));
            return;
        }
        self.send(Request::Inventory, |this, reply| {
            let Reply::Windows(windows) = reply else {
                return;
            };
            if windows.len() > MAX_WINDOWS || windows.iter().any(|w| !w.slot.valid()) {
                return;
            }
            let previous = this.selected();
            this.pick.remove_all();
            let count = windows.len();
            let mut index = 0;
            for (i, slot) in windows.iter().enumerate() {
                if previous
                    .as_ref()
                    .is_some_and(|(id, _)| *id == slot.instance)
                {
                    index = i;
                }
                let key = &slot.slot.key;
                let app = key.app.chars().take(32).collect::<String>();
                let output = key.output.chars().take(15).collect::<String>();
                this.pick
                    .append_text(&format!("{app}  ·  {output}  ·  {}", key.ordinal + 1));
            }
            this.windows.replace(windows);
            if count == 0 {
                this.pick.append_text(tr("No floating windows"));
                this.status
                    .set_text(tr("Open or unmaximize an app, then choose Refresh."));
            } else {
                this.status
                    .set_text(tr("Only floating windows on visible desktops are listed."));
            }
            this.pick.set_active(Some(index as u32));
            this.pick.set_sensitive(count > 0);
            this.sensitive();
        });
    }

    fn arrange(self: &Rc<Self>) -> gtk::Box {
        let body = pref::group(tr("Choose a Window"));
        let row = ui::hbox(8);
        self.pick.set_widget_name("windows-list");
        self.pick.append_text(tr("No floating windows"));
        self.pick.set_active(Some(0));
        self.pick.set_sensitive(false);
        if let Some(a) = self.pick.accessible() {
            a.set_name(tr("Choose a Window"));
        }
        self.pick
            .connect_changed(glib::clone!(@weak self as this => move |_| this.sensitive()));
        row.pack_start(&self.pick, true, true, 0);
        let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh"));
        refresh.set_widget_name("windows-refresh");
        refresh.set_sensitive(self.endpoint.is_some());
        refresh.connect_clicked(glib::clone!(@weak self as this => move |_| this.refresh()));
        row.add(&refresh);
        body.add(&row);
        let line = ui::hbox(16);
        line.set_margin_top(4);
        let weak = Rc::downgrade(self);
        line.add(&tiles::grid(move |zone| {
            if let Some(this) = weak.upgrade() {
                this.zone.set(zone);
                this.position.set_text(tiles::title(zone));
            }
        }));
        let choices = ui::vbox(8);
        choices.set_valign(gtk::Align::Center);
        choices.add(&self.position);
        self.apply
            .connect_clicked(glib::clone!(@weak self as this => move |_| {
                let Some((id, key)) = this.selected() else { return };
                this.send(Request::Place(id, key,this.zone.get()), |this, reply| {
                    this.status.set_text(tr(if matches!(reply,Reply::Moved(1)) {
                        "Window moved."
                    } else { "That window is no longer available. Try Refresh." }));
                });
            }));
        self.remember.connect_clicked(glib::clone!(@weak self as this => move |_| {
            let Some((_, key)) = this.selected() else { return };
            this.change(|p| p.set_rule(&key.app, this.zone.get()), "Rule saved for new app windows.");
        }));
        self.sensitive();
        choices.add(&self.apply);
        choices.add(&self.remember);
        choices.add(&ui::paragraph(
            tr("A rule applies each time this app opens a new window."),
            "pref-help",
        ));
        line.pack_start(&choices, true, true, 0);
        body.add(&line);
        body.add(&ui::paragraph(
            tr("Use Super + Shift + Arrow to move app windows."),
            "pref-help",
        ));
        body
    }

    fn saved(self: &Rc<Self>, shell: &Shell) -> gtk::Box {
        let page = ui::vbox(12);
        let form = pref::group(tr("Save Current Positions"));
        form.add(&workspace_label(shell));
        form.add(&ui::paragraph(tr("Save up to 32 floating windows for this workspace. Restore moves matching open apps on the same display. It never launches apps."), "pref-help"));
        let row = ui::hbox(9);
        let name = self.layout_name.clone();
        let save = action("Save Layout", "window-save", "primary");
        row.pack_start(&name, true, true, 0);
        row.add(&save);
        save.set_sensitive(self.endpoint.is_some());
        save.connect_clicked(glib::clone!(@weak self as this, @weak name => move |_| {
            let title = name.text();
            if title.trim().is_empty() {
                this.status.set_text(tr("Enter a short name for this layout."));
                name.grab_focus();
                return;
            }
            let field = name.downgrade();
            this.send(Request::Inventory, move |this, reply| {
                let Reply::Windows(slots) = reply else { return };
                // The next session needs placement hints, never live surface IDs.
                let slots = slots.into_iter().map(|item| item.slot).collect();
                if this.change(|p| p.add_layout(&title,slots), "Layout saved.") {
                    if let Some(field) = field.upgrade().filter(|f| f.text() == title) { field.set_text(""); }
                }
            });
        }));
        name.connect_activate(glib::clone!(@weak save => move |_| {
            if save.is_sensitive() { save.emit_clicked(); }
        }));
        form.add(&row);
        page.add(&form);
        page.add(&self.layouts);
        page
    }

    fn app_rules(self: &Rc<Self>) -> gtk::Box {
        let page = ui::vbox(12);
        let form = pref::group(tr("Position New Windows"));
        form.add(&ui::paragraph(tr("Rules apply in every workspace. Enter the exact application ID or choose a window under Arrange. Dialogs and full-screen apps keep their own position."), "pref-help"));
        let app = self.rule_app.clone();
        app.set_placeholder_text(Some("io.asterdesktop.Lumen"));
        app.set_tooltip_text(Some(tr("Application ID")));
        form.add(&ui::label(tr("Application ID"), "pref-title"));
        form.add(&app);
        let row = ui::hbox(9);
        let zone = gtk::ComboBoxText::new();
        zone.set_widget_name("window-rule-position");
        if let Some(a) = zone.accessible() {
            a.set_name(tr("Window Position"));
        }
        for (_, label) in tiles::TILES {
            zone.append_text(tr(label));
        }
        zone.set_active(Some(3));
        let save = action("Save App Rule", "window-save-rule", "primary");
        save.connect_clicked(glib::clone!(@weak self as this, @weak app, @weak zone => move |_| {
            let Some(i) = zone.active() else { return };
            let Some((pos,_)) = tiles::TILES.get(i as usize) else { return };
            if this.change(|p| p.set_rule(app.text().trim(), *pos), "Rule saved for new app windows.") {
                app.set_text("");
            }
            app.grab_focus();
        }));
        row.pack_start(&zone, true, true, 0);
        row.add(&save);
        form.add(&row);
        page.add(&form);
        page.add(&self.rules);
        self.fill_lists();
        page
    }

    fn fill_lists(self: &Rc<Self>) {
        super::clear(&self.rules);
        super::clear(&self.layouts);
        let prefs = self.prefs.borrow();
        if prefs.options.rules.is_empty() {
            self.rules
                .add(&ui::paragraph(tr("No app rules yet."), "pref-help"));
        }
        if prefs.layouts.is_empty() {
            self.layouts
                .add(&ui::paragraph(tr("No saved layouts yet."), "pref-help"));
        }
        for rule in &prefs.options.rules {
            let row = ui::hbox(9);
            row.pack_start(&ui::short(&rule.app, "pref-title", 32), true, true, 0);
            row.add(&ui::label(tiles::title(rule.zone), "pref-help"));
            let app = rule.app.clone();
            let remove = ui::icon_button(
                "user-trash-symbolic",
                &format!("{} · {}", tr("Remove Rule"), app),
            );
            remove.set_widget_name("window-remove-rule");
            remove.connect_clicked(glib::clone!(@weak self as this => move |b| {
                if !b.is_mapped() { return; }
                if this.change(|p| { p.options.rules.retain(|r| r.app != app); Ok(()) }, "Rule removed.") {
                    this.rule_app.grab_focus();
                }
            }));
            row.add(&remove);
            self.rules.add(&row);
        }
        for layout in &prefs.layouts {
            let row = ui::hbox(9);
            let label = ui::vbox(3);
            label.add(&ui::short(&layout.name, "pref-title", 23));
            label.add(&ui::label(
                &format!("{}  {}", tr("Windows"), layout.slots.len()),
                "pref-help",
            ));
            row.pack_start(&label, true, true, 0);
            let restore = action("Restore", "window-restore", "secondary");
            restore.set_sensitive(self.endpoint.is_some());
            if let Some(a) = restore.accessible() {
                a.set_name(&format!("{} · {}", tr("Restore"), layout.name));
            }
            let name = layout.name.clone();
            restore.connect_clicked(glib::clone!(@weak self as this => move |b| {
                if !b.is_mapped() { return; }
                let Some(slots) = this.prefs.borrow().layouts.iter().find(|l| l.name == name).map(|l| l.slots.clone()) else { return };
                let total = slots.len();
                this.send(Request::Restore(slots), move |this, reply| {
                    if let Reply::Moved(n) = reply {
                        this.status.set_text(&format!("{}  {n} / {total}",tr("Windows restored")));
                    }
                });
            }));
            row.add(&restore);
            let remove = ui::icon_button(
                "user-trash-symbolic",
                &format!("{} · {}", tr("Remove Layout"), layout.name),
            );
            remove.set_widget_name("window-remove-layout");
            let confirm = action("Remove", "window-confirm-remove", "danger");
            let cancel = action("Cancel", "window-cancel-remove", "secondary");
            let pair = ui::hbox(5);
            pair.add(&cancel);
            pair.add(&confirm);
            let stack = gtk::Stack::new();
            stack.set_homogeneous(false);
            stack.add_named(&remove, "remove");
            stack.add_named(&pair, "confirm");
            remove.connect_clicked(glib::clone!(@weak stack,@weak cancel => move |_| {
                stack.set_visible_child_name("confirm"); cancel.grab_focus();
            }));
            cancel.connect_clicked(glib::clone!(@weak stack,@weak remove => move |_| {
                stack.set_visible_child_name("remove"); remove.grab_focus();
            }));
            let name = layout.name.clone();
            confirm.connect_clicked(glib::clone!(@weak self as this => move |b| {
                if !b.is_mapped() { return; }
                if this.change(|p| { p.layouts.retain(|l| l.name != name); Ok(()) }, "Layout removed.") {
                    this.layout_name.grab_focus();
                }
            }));
            row.add(&stack);
            self.layouts.add(&row);
        }
        self.rules.show_all();
        self.layouts.show_all();
    }
}

#[cfg(test)]
mod renderer_tests {
    use super::*;

    #[test]
    fn carousel_requires_a_typed_kms_reply_with_a_valid_node() {
        assert_eq!(
            serde_json::to_string(&Request::DesktopAcceleration).unwrap(),
            r#""desktop_acceleration""#
        );
        let classify = |value| {
            let packet = serde_json::to_vec(&Reply::DesktopAcceleration(value)).unwrap();
            device(serde_json::from_slice(&packet).unwrap())
        };
        assert_eq!(
            classify(DesktopAcceleration::HardwareDrmNode("renderD129".into())),
            Device::Drm("renderD129".into())
        );
        assert_eq!(classify(DesktopAcceleration::Software), Device::Software);
        for name in ["../card0", "NVIDIA", "llvmpipe", "/dev/dri/renderD128"] {
            assert_eq!(
                classify(DesktopAcceleration::HardwareDrmNode(name.into())),
                Device::Unknown
            );
        }
        assert_eq!(device(Reply::Unavailable), Device::Unknown);
        assert_eq!(device(Reply::DisplayLocked), Device::Unknown);
    }

    #[test]
    fn descriptive_renderer_replies_from_legacy_peers_never_authorize_3d() {
        // Older compositors report the boot DRM node even if one of the
        // actual outputs uses software. Preserve the label for diagnostics.
        let legacy = r#"{"window_renderer":{"primary_drm_node":"renderD128"}}"#;
        assert_eq!(
            device(serde_json::from_str(legacy).unwrap()),
            Device::Unknown
        );
        assert_eq!(
            renderer_name(serde_json::from_str(legacy).unwrap()),
            "Primary Graphics Device · renderD128"
        );
        for name in ["Mesa Intel", "NVIDIA", "llvmpipe", "renderD128"] {
            assert_eq!(
                device(Reply::WindowRenderer(WindowRenderer::OpenGlEs(name.into()))),
                Device::Unknown
            );
        }
        assert_eq!(
            device(Reply::WindowRenderer(WindowRenderer::Software)),
            Device::Unknown
        );
    }

    #[test]
    fn renderer_reply_preserves_the_driver_without_guessing_hardware() {
        let report = |driver: &str| {
            let reply = Reply::WindowRenderer(WindowRenderer::OpenGlEs(driver.to_owned()));
            let packet = serde_json::to_vec(&reply).unwrap();
            renderer_name(serde_json::from_slice(&packet).unwrap())
        };
        assert_eq!(
            report("Mesa Intel(R) Graphics"),
            "OpenGL ES · Mesa Intel(R) Graphics"
        );
        assert_eq!(report("llvmpipe"), "Software Rendering · llvmpipe");
        assert_eq!(report(""), "Unavailable");
        assert_eq!(report("GPU\nother text"), "Unavailable");
        assert_eq!(report(&"x".repeat(161)), "Unavailable");
        assert_eq!(renderer_name(Reply::Configured), "Unavailable");
    }

    #[test]
    fn login_reports_the_primary_device_or_explicit_software_fallback() {
        let hardware = WindowRenderer::PrimaryDrmNode("renderD128".to_owned());
        assert_eq!(
            renderer_name(Reply::WindowRenderer(hardware)),
            "Primary Graphics Device · renderD128"
        );
        assert_eq!(
            renderer_name(Reply::WindowRenderer(WindowRenderer::Software)),
            "Software Rendering"
        );
    }
}
