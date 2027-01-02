//! The Displays page exists only while visible. A regular Plasma window
//! never opens the configuration protocol, even on a supporting compositor.
mod adaptive_sync;
mod calibration;
mod color;
mod confirm;
mod diagram;
mod form;
mod guard;
mod layout;
mod modes;
#[path = "../compositor/src/picture.rs"]
mod picture;
mod profiles;
mod protocols;
pub(crate) mod report;
mod resume;
pub(crate) use resume::watch_resume;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{announce_virtual_layout, sample_panel};
mod wire;

use crate::{locale::tr, ui};
use form::{Destination, Review, Section};
use glib::clone;
use gtk::prelude::*;
use guard::{Client, Request, Update};
use layout::{Choice, Layout, Mode, Scope};
use picture::Icc;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) fn preview_worker() -> glib::ExitCode {
    guard::worker()
}
pub(crate) fn shutdown() {
    guard::shutdown()
}

/// GTK 3.24 exposes the xdg-output connector name through GdkScreen.
/// GdkMonitor::model() instead names the product and cannot distinguish
/// two identical screens. Use only a fresh index on GTK's main thread.
pub(crate) fn connector(index: i32) -> Option<String> {
    use glib::translate::{from_glib_full, ToGlibPtr};
    let screen = gdk::Screen::default()?;
    if !(0..screen.display().n_monitors()).contains(&index) {
        return None;
    }
    // SAFETY: the screen stays live, and this function returns a nullable
    // newly allocated string. GString takes ownership including the free.
    let result: Option<glib::GString> = unsafe {
        from_glib_full(gdk::ffi::gdk_screen_get_monitor_plug_name(
            screen.to_glib_none().0,
            index,
        ))
    };
    result
        .filter(|s| layout::valid_connector(s))
        .map(Into::into)
}

struct Draft {
    layout: Layout,
    choices: Vec<Choice>,
    selected: usize,
    // Keep a loaded SDR calibration selectable while comparing profiles
    // and restore that selection if HDR is turned off again in this draft.
    profiles: Vec<(u32, Option<Icc>)>,
    // A provisional HDR peak and SDR white are editable only in HDR.
    // Toggling back to SDR leaves no hidden calibration change to Apply.
    calibrations: Vec<Option<(u32, u32)>>,
}

impl Draft {
    fn new(layout: Layout, selected: usize) -> Self {
        let choices = layout.choices();
        let profiles = choices
            .iter()
            .map(|v| v.picture.map(|p| (p.profile, p.icc)).unwrap_or_default())
            .collect();
        Self {
            layout,
            calibrations: vec![None; choices.len()],
            choices,
            selected,
            profiles,
        }
    }

    fn reset(&mut self) {
        self.choices = self.layout.choices();
        self.calibrations.fill(None);
        for (profile, value) in self.profiles.iter_mut().zip(&self.choices) {
            *profile = value
                .picture
                .map(|p| (p.profile, p.icc))
                .unwrap_or_default();
        }
    }

    /// A user can edit one monitor, then inspect another before Apply.
    /// Show an affected active monitor in the compact confirmation.
    fn confirmation_head(&self) -> Option<u64> {
        let changed = |i: usize| {
            let value = self.choices[i];
            value.on && !self.layout.outputs[i].current.matches(value)
        };
        std::iter::once(self.selected)
            .chain(0..self.layout.outputs.len())
            .find(|&i| i < self.choices.len() && changed(i))
            .map(|i| self.layout.outputs[i].id)
    }

    /// Summarize the entire draft, including neighbours moved automatically
    /// when the changed resolution or scale altered an adjoining edge.
    /// Derive this from the original snapshot so Reset is exact.
    fn changes(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for (o, &next) in self.layout.outputs.iter().zip(&self.choices) {
            let old = o.current;
            if old.matches(next) {
                continue;
            }
            let mut edits = Vec::new();
            if !next.on {
                edits.push(tr("Disable Display").into());
            } else {
                if !old.on {
                    edits.push(tr("Enable Display").into());
                }
                if !old.on || old.mode != next.mode {
                    edits.push(format!(
                        "{}  ·  {}",
                        next.mode.resolution(),
                        next.mode.rate()
                    ));
                }
                if let Some((before, after)) = old.sync.zip(next.sync).filter(|(a, b)| a != b) {
                    edits.push(format!(
                        "{}   {} → {}",
                        tr("Adaptive Sync (VRR)"),
                        before.label(),
                        after.label()
                    ));
                }
                if let Some((old, next)) = old.picture.zip(next.picture) {
                    color::describe_changes(&mut edits, old, next);
                }
                if !old.on || old.scale != next.scale {
                    let new_scale = f64::from(next.scale) / 10.;
                    if old.on {
                        edits.push(format!(
                            "{} {}% → {new_scale}%",
                            tr("Scale"),
                            f64::from(old.scale) / 10.
                        ));
                    } else {
                        edits.push(format!("{} {new_scale}%", tr("Scale")));
                    }
                }
                if old.transform != next.transform {
                    edits.push(rotation(next.transform).into());
                }
                if !old.on || (old.x, old.y) != (next.x, next.y) {
                    edits.push(format!("{} {}, {}", tr("Position"), next.x, next.y));
                }
            }
            if !edits.is_empty() {
                lines.push(format!("{}   ·   {}", o.name, edits.join("   ·   ")));
            }
        }
        if let Some((before, after)) = self.layout.x11_policy().zip(
            self.choices
                .first()
                .and_then(|v| v.picture)
                .map(|p| p.x11_system),
        ) {
            if before != after {
                lines.push(format!(
                    "{}   ·   {}",
                    tr("X11 scaling"),
                    color::x11_label(after)
                ));
            }
        }
        lines
    }
}

fn rotation(value: u32) -> &'static str {
    tr(["Normal", "90° Left", "180°", "90° Right"][(value % 4) as usize])
}

struct Page {
    profiles_only: bool,
    profile_name: RefCell<Option<String>>,
    profile_input: RefCell<Option<profiles::NameDraft>>,
    open_related: Box<dyn Fn()>,
    root: glib::WeakRef<gtk::Box>,
    stack: glib::WeakRef<gtk::Stack>,
    destination: Cell<Option<Destination>>,
    review: RefCell<Option<Review>>,
    footer: glib::WeakRef<gtk::Box>,
    scope: Option<Scope>,
    nested: bool,
    client: RefCell<Option<Client>>,
    prompt: RefCell<Option<gtk::Window>>,
    draft: RefCell<Option<Draft>>,
    monitors: RefCell<Option<(gdk::Screen, glib::SignalHandlerId)>>,
}

/// GTK's combo continues to notify its menu and action after emitting
/// "changed". Rebuilding the controls from inside that signal can destroy
/// the menu while GTK is still using it. Wait for the main loop instead.
/// A weak reference also drops a selection if the page was replaced by a
/// newer compositor snapshot in the meantime.
fn on_selection(combo: &gtk::ComboBoxText, run: impl Fn(&gtk::ComboBoxText) + 'static) {
    ui::preferences::scroll_page_first(combo);
    combo.set_height_request(44);
    let run = Rc::new(run);
    combo.connect_changed(move |c| {
        let run = run.clone();
        let weak = c.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(c) = weak.upgrade().filter(|c| c.is_mapped() && c.is_sensitive()) {
                run(&c);
            }
        });
    });
}

/// Keep Apply and Reset anchored in the same location. A draft may add
/// several change descriptions and a rotation can narrow the viewport.
/// Neither should move the commit controls below the visible area.
fn page_view(
    nested: bool,
    scope: Option<Scope>,
    profiles_only: bool,
    open_related: impl Fn() + 'static,
) -> (gtk::Box, Rc<Page>) {
    let frame = ui::vbox(0);
    let stack = gtk::Stack::new();
    stack.set_homogeneous(false);
    frame.pack_start(&stack, true, true, 0);
    let form = ui::vbox(10);
    form.style_context().add_class("display-panel");
    if profiles_only {
        form.style_context().add_class("display-profiles");
    }
    stack.add_named(&form, "form");
    let root = ui::vbox(12);
    root.set_margin_end(10);
    let scroll = ui::scroll(&root);
    scroll.set_widget_name("display-content");
    if profiles_only {
        Page::profile_scroller(&scroll, "Display Profiles");
    }
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    form.pack_start(&scroll, true, true, 0);
    let footer = ui::vbox(0);
    footer.set_no_show_all(true);
    form.add(&footer);
    let page = Rc::new(Page {
        profiles_only,
        profile_name: RefCell::default(),
        profile_input: RefCell::default(),
        open_related: Box::new(open_related),
        root: root.downgrade(),
        stack: stack.downgrade(),
        destination: Cell::default(),
        review: RefCell::default(),
        footer: footer.downgrade(),
        scope,
        nested,
        client: RefCell::default(),
        prompt: RefCell::default(),
        draft: RefCell::default(),
        monitors: RefCell::default(),
    });
    // Settings search can arrive before the page is mapped, or before
    // the first atomic compositor snapshot. Reveal after allocation.
    ui::preferences::on_search(
        &frame,
        clone!(@weak page => move |query| {
            if page.profiles_only {
                page.focus_profiles();
                return;
            }
            page.destination.set(Destination::search(query));
            if let Some(root) = page.root.upgrade() {
                root.queue_resize();
            }
        }),
    );
    root.connect_size_allocate(clone!(@weak page => move |body, _| {
        if page.destination.get().is_some() && (page.review.borrow().is_some()
            || body.children().iter().any(|w| w.widget_name() == "display-readonly")) {
            if let Some(section) = page.destination.take() {
                glib::idle_add_local_once(clone!(@weak page => move || page.jump(section)));
            }
        }
    }));
    (frame, page)
}

#[cfg(test)]
fn view(nested: bool, scope: Option<Scope>) -> (gtk::Box, Rc<Page>) {
    page_view(nested, scope, false, || {})
}

pub(crate) fn panel(nested: bool, open_profiles: impl Fn() + 'static) -> gtk::Widget {
    settings_page(nested, false, open_profiles)
}

pub(crate) fn profiles_panel(nested: bool, open_displays: impl Fn() + 'static) -> gtk::Widget {
    settings_page(nested, true, open_displays)
}

fn settings_page(nested: bool, profiles_only: bool, related: impl Fn() + 'static) -> gtk::Widget {
    let scope = guard::endpoint(nested)
        .map(|v| v.0)
        .filter(|s| !profiles_only || *s == Scope::Login);
    let (root, page) = page_view(nested, scope, profiles_only, related);
    // A minimize or switch to another settings page ends a trial, even if
    // the frame survives. Reopen against a fresh serial when mapped again.
    root.connect_unmap(clone!(@weak page=>move |_|page.disconnect()));
    root.connect_map(move |_| page.connect());
    root.upcast()
}

impl Page {
    fn related_button(self: &Rc<Self>) -> gtk::Button {
        let (label, id) = if self.profiles_only {
            ("Edit Displays", "display-edit-layout")
        } else {
            ("Display Profiles", "display-open-profiles")
        };
        let button = ui::button(tr(label), "secondary");
        button.set_widget_name(id);
        button.set_height_request(44);
        if !self.profiles_only {
            button.set_tooltip_text(Some(tr("Open Display Profiles · Ctrl+Alt+D")));
        }
        button.connect_clicked(clone!(@weak self as page => move |b| {
            if b.is_mapped() && b.is_sensitive() { (page.open_related)(); }
        }));
        button
    }

    fn disconnect(&self) {
        self.dismiss_prompt();
        self.pending(false);
        self.review.take();
        self.close_picker();
        self.client.take();
        self.draft.take();
        if let Some((screen, id)) = self.monitors.take() {
            screen.disconnect(id);
        }
    }

    fn connect(self: &Rc<Self>) {
        self.disconnect();
        if self.scope.is_some() {
            if let Some(client) = Client::start(clone!(@weak self as page=>move |result|{
                match result {
                    Ok(update)=>page.updated(update),
                    Err(_)=>page.fallback(),
                }
            })) {
                self.client.replace(Some(client));
                if let Some(root) = self.header(false) {
                    root.add(&ui::label(tr("Reading displays…"), "muted"));
                    root.show_all();
                }
                return;
            }
        }
        self.fallback();
    }

    fn fallback(self: &Rc<Self>) {
        self.disconnect();
        if let Some(screen) = gdk::Screen::default() {
            let id = screen
                .connect_monitors_changed(clone!(@weak self as page=>move |_|page.read_only()));
            self.monitors.replace(Some((screen, id)));
        }
        self.read_only();
    }

    fn header(self: &Rc<Self>, refresh: bool) -> Option<gtk::Box> {
        let root = self.root.upgrade()?;
        let footer = self.footer.upgrade()?;
        self.review.take();
        self.close_picker();
        footer.hide();
        for child in footer.children() {
            footer.remove(&child);
        }
        for child in root.children() {
            root.remove(&child);
        }
        let header = ui::hbox(10);
        let login = self.scope == Some(Scope::Login);
        let draft = self.draft.borrow();
        if self.profiles_only {
            if refresh {
                header.add(&self.related_button());
            }
        } else if let Some(d) = draft
            .as_ref()
            .filter(|d| login && d.layout.editable(Scope::Login).is_ok())
        {
            let output = &d.layout.outputs[d.selected];
            header.add(&ui::icon("aster-displays", 25));
            let title = if output.model.trim().is_empty() || output.model == output.name {
                output.name.clone()
            } else {
                format!(
                    "{}  ·  {}",
                    output.name,
                    crate::text::external_label(&output.model, 96)
                )
            };
            header.pack_start(&ui::short(&title, "pref-title", 35), true, true, 0);
            if d.choices[d.selected].on {
                header.add(&Section::Color.shortcut(self));
                header.add(&Section::Motion.shortcut(self));
            }
            header.add(&Section::Desktop.shortcut(self));
        } else {
            header.add(&ui::icon("aster-displays", 19));
            let tag = if self.client.borrow().is_none() && draft.is_none() {
                "Read Only"
            } else if self.scope == Some(Scope::Virtual) {
                "Nested Aster"
            } else {
                "Aster Login"
            };
            header.pack_start(&ui::label(tr(tag), "pref-title"), true, true, 0);
        }
        if refresh {
            let button = ui::button(tr("Refresh"), "secondary");
            button.set_tooltip_text(Some(tr(if self.profiles_only {
                "Refresh displays and saved profiles"
            } else {
                "Refresh displays and discard unsaved changes"
            })));
            button.set_widget_name("display-refresh");
            if self.profiles_only {
                button.set_height_request(44);
            }
            button.connect_clicked(clone!(@weak self as page=>move |b|{
                if !b.is_mapped(){return}
                if page.client.borrow().is_some(){page.request(Request::Refresh);}else{page.connect();}
            }));
            header.add(&button);
        }
        if self.profiles_only {
            root.add(&Self::profiles_header(&header));
        } else {
            root.add(&header);
        }
        Some(root)
    }

    fn read_only(self: &Rc<Self>) {
        let Some(root) = self.header(true) else {
            return;
        };
        let hint = if self.profiles_only && self.scope != Some(Scope::Login) {
            "Save and try display profiles in an Aster login. This preview leaves your displays unchanged."
        } else if !self.nested {
            "The Plasma preview reports the displays visible to Aster. Use KDE System Settings to change the host layout."
        } else if self.scope == Some(Scope::Login) {
            "Aster display controls are unavailable. Check the session and refresh to reconnect."
        } else {
            "This session cannot configure displays. Resize the outer window to change the virtual display."
        };
        let info = ui::paragraph(tr(hint), "pref-help");
        info.set_widget_name("display-readonly");
        root.add(&info);
        if self.profiles_only {
            root.show_all();
            return;
        }
        let sync_info = ui::paragraph(
            tr("Variable refresh rate is available on supported displays in an Aster login."),
            "pref-help",
        );
        sync_info.set_widget_name("display-adaptive-sync-info");
        root.add(&sync_info);
        root.add(&color::login_hint());
        let display = root.display();
        for i in 0..display.n_monitors() {
            let Some(m) = display.monitor(i) else {
                continue;
            };
            let area = m.geometry();
            let row = ui::hbox(14);
            row.style_context().add_class("pref-group");
            row.add(&ui::icon("aster-displays", 28));
            let labels = ui::vbox(5);
            let name = m
                .model()
                // Several virtual connectors expose "none" instead of a
                // missing value. Keep the live connector beside the fallback.
                .filter(|s| {
                    !s.trim().is_empty()
                        && !["none", "unknown", "(null)"]
                            .iter()
                            .any(|key| s.trim().eq_ignore_ascii_case(key))
                })
                .map_or_else(
                    || format!("{} {}", tr("Display"), i + 1),
                    |s| crate::text::external_label(&s, 96),
                );
            let title = if let Some(port) = connector(i).filter(|p| p != &name) {
                format!("{name}  ·  {port}")
            } else {
                name
            };
            labels.add(&ui::short(&title, "pref-title", 30));
            let rate = Mode {
                mhz: m.refresh_rate(),
                ..Default::default()
            };
            let refresh = if rate.mhz > 0 {
                rate.rate()
            } else {
                tr("Refresh unavailable").into()
            };
            let geometry = ui::paragraph(
                &format!(
                    "{} × {} {}   ·   {refresh}   ·   {} {}×",
                    area.width(),
                    area.height(),
                    tr("logical pixels"),
                    tr("GTK scale"),
                    m.scale_factor()
                ),
                "pref-help",
            );
            geometry.set_widget_name("display-geometry");
            labels.add(&geometry);
            labels.add(&ui::label(
                &format!("{}   {}, {}", tr("Position"), area.x(), area.y()),
                "pref-help",
            ));
            row.pack_start(&labels, true, true, 0);
            root.add(&row);
        }
        if display.n_monitors() == 0 {
            root.add(&ui::label(tr("Waiting for a display…"), "pref-help"));
        }
        root.show_all();
    }

    fn request(self: &Rc<Self>, cmd: Request) {
        let sent = self
            .client
            .borrow()
            .as_ref()
            .is_some_and(|c| c.send(cmd).is_ok());
        if !sent {
            self.fallback();
            return;
        }
        // Leave the layout in place under the confirmation dialog. Prevent
        // edits during a request, including while the monitor is resyncing.
        self.pending(true);
        self.dismiss_prompt();
    }

    fn pending(&self, busy: bool) {
        for part in [&self.root, &self.footer] {
            if let Some(part) = part.upgrade() {
                part.set_sensitive(!busy);
            }
        }
    }

    fn updated(self: &Rc<Self>, update: Update) {
        // An unchanged output announcement advances the serial without
        // invalidating a draft. Leave its controls and keyboard focus alone.
        // Explicit Refresh and commit responses must still reset the page.
        if self.root.upgrade().is_some_and(|root| root.is_sensitive()) {
            if let Some(d) = self
                .draft
                .borrow_mut()
                .as_mut()
                .filter(|d| update.repeats(&d.layout))
            {
                d.layout.serial = update.layout.serial;
                return;
            }
        }
        self.dismiss_prompt();
        self.pending(update.confirm_by_us.is_some());
        let selected = self.draft.borrow().as_ref().and_then(|d| {
            update
                .confirm_by_us
                .and_then(|_| d.confirmation_head())
                .or_else(|| d.layout.outputs.get(d.selected).map(|o| o.id))
        });
        let layout = update.layout;
        let choices = layout.choices();
        let selected = layout
            .outputs
            .iter()
            .position(|o| Some(o.id) == selected)
            .or_else(|| choices.iter().position(|v| v.on))
            .unwrap_or(0);
        let previous = self.draft.replace(Some(Draft::new(layout, selected)));
        if let Some(deadline) = update.confirm_by_us {
            self.confirm(deadline, previous.as_ref().map(|d| &d.layout))
        } else {
            self.draw(&update.message)
        }
    }

    /// Replacing dependent drop-downs can otherwise send the next Tab
    /// right back to the title bar. Store only a control name, and only
    /// when focus belonged to this page before the edit.
    fn focused_field(&self) -> Option<glib::GString> {
        let root = self.root.upgrade()?;
        let window = root.toplevel()?.downcast::<gtk::Window>().ok()?;
        let mut focus = window.focused_widget().filter(|w| w.is_ancestor(&root))?;
        while focus != *root.upcast_ref::<gtk::Widget>() {
            let name = focus.widget_name();
            if name.starts_with("display-") {
                return Some(name);
            }
            focus = focus.parent()?;
        }
        None
    }

    fn change(self: &Rc<Self>, edit: impl FnOnce(&mut Draft)) {
        if let Some(d) = self.draft.borrow_mut().as_mut() {
            edit(d);
        }
        self.draw("");
    }

    /// Aster stores the connector for its own shell separately. This is
    /// immediate and never changes hardware or Xwayland's primary output.
    /// Offer only active connectors. Keep an unplugged preference visible
    /// until the user explicitly chooses a replacement or Automatic.
    fn desktop_picker(
        self: &Rc<Self>,
        body: &gtk::Box,
        layout: &Layout,
    ) -> (gtk::ComboBoxText, gtk::Label) {
        let row = ui::hbox(12);
        let labels = ui::vbox(3);
        labels.add(&ui::paragraph(tr("Primary Desktop"), "pref-title"));
        let help = ui::paragraph("", "pref-help");
        labels.add(&help);
        row.pack_start(&labels, true, true, 0);
        let combo = gtk::ComboBoxText::new();
        combo.set_widget_name("display-primary");
        if let Some(a) = combo.accessible() {
            a.set_name(tr("Primary Desktop"));
        }
        combo.append(Some(""), tr("Automatic"));
        let current = crate::nested::primary().unwrap_or_default();
        for o in layout
            .outputs
            .iter()
            .filter(|o| o.current.on && !o.name.is_empty())
        {
            combo.append(Some(&o.name), &o.name);
        }
        if !combo.set_active_id(Some(&current)) {
            combo.append(
                Some(&current),
                &format!(
                    "{} · {}",
                    current.chars().take(22).collect::<String>(),
                    tr("Offline")
                ),
            );
            combo.set_active_id(Some(&current));
        }
        combo.set_valign(gtk::Align::Center);
        on_selection(
            &combo,
            clone!(@weak self as page=>move |c|{
                let Some(value)=c.active_id() else {return};
                let name=(!value.is_empty()).then(||value.to_string());
                match crate::nested::set_primary(name){
                    Ok(())=>page.draw("Desktop preference saved."),
                    Err(reason)=>page.draw(&reason),
                }
            }),
        );
        row.add(&combo);
        body.add(&row);
        (combo, help)
    }

    fn picker(
        self: &Rc<Self>,
        name: &str,
        label: &str,
        items: &[String],
        selected: usize,
        change: impl Fn(&mut Draft, usize) + 'static,
    ) -> gtk::Box {
        let field = ui::vbox(5);
        let caption = ui::paragraph(tr(label), "pref-title");
        field.add(&caption);
        let combo = gtk::ComboBoxText::new();
        caption.set_mnemonic_widget(Some(&combo));
        combo.set_widget_name(name);
        if let Some(a) = combo.accessible() {
            a.set_name(tr(label));
        }
        for item in items {
            combo.append_text(item);
        }
        combo.set_active(Some(selected as u32));
        combo.set_sensitive(items.len() > 1);
        on_selection(
            &combo,
            clone!(@weak self as page => move |c|{
                if let Some(i)=c.active(){
                    page.change(|d|{
                        let index=d.selected;
                        let previous=d.choices[index];
                        change(d,i as usize);
                        // Resizing the left screen should also move those on
                        // its right. Reset replaces the whole draft, so it
                        // deliberately bypasses this per-screen adjustment.
                        Layout::adapt(&mut d.choices,index,previous);
                    });
                }
            }),
        );
        field.add(&combo);
        field
    }

    fn draw(self: &Rc<Self>, message: &str) {
        let restore = self.focused_field();
        let previous_scroll = self
            .root
            .upgrade()
            .and_then(|root| root.ancestor(gtk::ScrolledWindow::static_type()))
            .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .map(|scroll| (scroll.vadjustment(), scroll.vadjustment().value()));
        let (Some(scope), Some(root)) = (self.scope, self.header(true)) else {
            return;
        };
        let draft = self.draft.borrow();
        let Some(d) = draft.as_ref() else { return };
        if self.profiles_only {
            self.show_profiles(&root, d, message);
            return;
        }
        if let Err(reason) = d.layout.editable(scope) {
            root.add(&ui::paragraph(tr(reason), "warning"));
            for o in &d.layout.outputs {
                root.add(&ui::short(
                    &format!(
                        "{}  ·  {}",
                        crate::text::external_label(&o.name, 96),
                        if o.current.on {
                            o.current.mode.resolution()
                        } else {
                            tr("Disabled").into()
                        }
                    ),
                    "pref-help",
                    43,
                ));
            }
            root.show_all();
            return;
        }
        let current = d.choices[d.selected];
        let o = &d.layout.outputs[d.selected];
        let multiple = d.layout.outputs.len() > 1;
        if multiple {
            let layout = ui::hbox(12);
            let diagram = ui::vbox(0);
            diagram.set_widget_name("display-map");
            diagram.add(&self.diagram(d));
            layout.pack_start(&diagram, true, true, 0);
            let tools = ui::vbox(8);
            tools.set_valign(gtk::Align::Center);
            for (name, vertical) in [("Row", false), ("Column", true)] {
                let align = ui::button(tr(name), "secondary");
                align.set_sensitive(d.choices.iter().filter(|c| c.on).count() > 1);
                align.set_widget_name(if vertical {
                    "display-column"
                } else {
                    "display-row"
                });
                align.connect_clicked(clone!(@weak self as page=>move |b|{
                    if b.is_mapped(){page.change(|d|Layout::arrange(&mut d.choices,vertical));}
                }));
                tools.add(&align);
            }
            layout.add(&tools);
            root.add(&layout);
            root.add(&ui::paragraph(
                tr("Drag screens, or focus the diagram and use the arrow keys."),
                "pref-help",
            ));
        }
        let card = ui::preferences::group("");
        card.set_widget_name("display-modes");
        card.set_spacing(12);
        let line = ui::hbox(12);
        if multiple {
            let items = d
                .layout
                .outputs
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    format!(
                        "{}   {}{}",
                        i + 1,
                        o.name,
                        if d.choices[i].on { "" } else { tr(" · Off") }
                    )
                })
                .collect::<Vec<_>>();
            let list = self.picker("display-select", "Display", &items, d.selected, |d, i| {
                d.selected = i
            });
            line.pack_start(&list, true, true, 0);
            let enable = gtk::CheckButton::with_label(tr("Enabled"));
            enable.set_widget_name("display-enabled");
            enable.set_active(current.on);
            enable.set_sensitive(
                !o.modes.is_empty()
                    && (!current.on || d.choices.iter().filter(|v| v.on).count() > 1),
            );
            enable.connect_toggled(clone!(@weak self as page=>move |b|{
                if b.is_mapped() && b.is_sensitive(){page.change(|d|{
                    d.layout.toggle(&mut d.choices,d.selected,b.is_active());
                    if !b.is_active() {
                        d.profiles[d.selected] = d.choices[d.selected].picture.map(|p| (p.profile, p.icc)).unwrap_or_default();
                        d.calibrations[d.selected] = None;
                    }
                });}
            }));
            line.add(&enable);
            card.add(&line);
        } else if scope == Scope::Virtual {
            line.add(&ui::icon("aster-displays", 18));
            line.pack_start(
                &ui::label(tr("Virtual Display"), "pref-title"),
                true,
                true,
                0,
            );
            line.add(&ui::short(&o.name, "pref-help", 18));
            card.add(&line);
        }
        if current.on {
            self.modes(&card, scope, o, current);
        } else {
            card.add(&ui::label(
                tr("Enable this display to choose a mode."),
                "pref-help",
            ));
        }
        root.add(&card);

        if current.on && scope == Scope::Login {
            root.add(&self.color(d));
            root.add(&self.motion(o, current));
        }
        self.actions(scope, &root, d, message);
        root.show_all();
        if let Some(name) = restore {
            if let Some(field) = find_field(root.upcast_ref(), &name) {
                field.grab_focus();
                if let Some((adjustment, value)) = previous_scroll {
                    // GTK may reset a newly reconstructed form to the top
                    // before it allocates the focused child. Apply the
                    // saved scroll once, after the new child is measured.
                    let pending = Cell::new(true);
                    field.connect_size_allocate(clone!(@weak root => move |field, _| {
                        if pending.replace(false) {
                            glib::idle_add_local_once(clone!(@weak field, @weak root, @weak adjustment => move || {
                                if field.is_mapped() {
                                    adjustment.set_value(value);
                                    if let Some((_, y)) = field.translate_coordinates(&root, 0, 0) {
                                        adjustment.clamp_page(f64::from(y - 4), f64::from(y + field.allocated_height() + 4));
                                    }
                                }
                            }));
                        }
                    }));
                }
            }
        }
    }
}

fn find_field(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name().as_str() == name && widget.is_mapped() && widget.is_sensitive() {
        return Some(widget.clone());
    }
    widget.downcast_ref::<gtk::Container>().and_then(|parent| {
        parent
            .children()
            .iter()
            .find_map(|child| find_field(child, name))
    })
}
