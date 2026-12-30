//! The Displays page exists only while visible. A regular Plasma window
//! never opens the configuration protocol, even on a supporting compositor.
mod adaptive_sync;
mod confirm;
mod diagram;
mod guard;
mod layout;
mod protocols;
mod resume;
pub(crate) use resume::watch_resume;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{announce_virtual_layout, sample_panel};
mod wire;

use crate::{locale::tr, ui};
use glib::clone;
use gtk::prelude::*;
use guard::{Client, Request, Update};
use layout::{Choice, Layout, Mode, Scope};
use std::{cell::RefCell, rc::Rc};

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
        .filter(|s| !s.is_empty() && !s.contains(char::is_control))
        .map(Into::into)
}

struct Draft {
    layout: Layout,
    choices: Vec<Choice>,
    selected: usize,
}

impl Draft {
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
            lines.push(format!("{}   ·   {}", o.name, edits.join("   ·   ")));
        }
        lines
    }
}

fn rotation(value: u32) -> &'static str {
    tr(["Normal", "90° Left", "180°", "90° Right"][(value % 4) as usize])
}

struct Page {
    root: glib::WeakRef<gtk::Box>,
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
fn view(nested: bool, scope: Option<Scope>) -> (gtk::Box, Rc<Page>) {
    let frame = ui::vbox(10);
    frame.style_context().add_class("display-panel");
    let root = ui::vbox(12);
    root.set_margin_end(10);
    let scroll = ui::scroll(&root);
    scroll.set_widget_name("display-content");
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    frame.pack_start(&scroll, true, true, 0);
    let footer = ui::vbox(0);
    footer.set_no_show_all(true);
    frame.add(&footer);
    let page = Rc::new(Page {
        root: root.downgrade(),
        footer: footer.downgrade(),
        scope,
        nested,
        client: RefCell::default(),
        prompt: RefCell::default(),
        draft: RefCell::default(),
        monitors: RefCell::default(),
    });
    (frame, page)
}

pub(crate) fn panel(nested: bool) -> gtk::Widget {
    let (root, page) = view(nested, guard::endpoint(nested).map(|v| v.0));
    // A minimize or switch to another settings page ends a trial, even if
    // the frame survives. Reopen against a fresh serial when mapped again.
    root.connect_unmap(clone!(@weak page=>move |_|page.disconnect()));
    root.connect_map(move |_| page.connect());
    root.upcast()
}

impl Page {
    fn disconnect(&self) {
        self.dismiss_prompt();
        self.pending(false);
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
                    root.add(&ui::label("Reading displays…", "muted"));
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
        footer.hide();
        for child in footer.children() {
            footer.remove(&child);
        }
        for child in root.children() {
            root.remove(&child);
        }
        let header = ui::hbox(10);
        header.add(&ui::icon("aster-displays", 19));
        let tag = if self.client.borrow().is_none() && self.draft.borrow().is_none() {
            "Read Only"
        } else if self.scope == Some(Scope::Virtual) {
            "Nested Aster"
        } else {
            "Aster Login"
        };
        header.pack_start(&ui::label(tr(tag), "pref-title"), true, true, 0);
        if refresh {
            if let Some(d) = self.draft.borrow().as_ref() {
                let changed = !d.layout.matches(&d.choices);
                let text = if changed {
                    "Unsaved Changes"
                } else {
                    "Current Layout"
                };
                let state = ui::label(tr(text), if changed { "pref-value" } else { "pref-help" });
                state.set_widget_name("display-state");
                header.add(&state);
            }
        }
        if refresh {
            let button = ui::button(tr("Refresh"), "secondary");
            button.set_tooltip_text(Some(tr("Refresh displays and discard unsaved changes")));
            button.set_widget_name("display-refresh");
            button.connect_clicked(clone!(@weak self as page=>move |b|{
                if !b.is_mapped(){return}
                if page.client.borrow().is_some(){page.request(Request::Refresh);}else{page.connect();}
            }));
            header.add(&button);
        }
        root.add(&header);
        Some(root)
    }

    fn read_only(self: &Rc<Self>) {
        let Some(root) = self.header(true) else {
            return;
        };
        let hint = if !self.nested {
            "The Plasma preview reports the displays visible to Aster. Use KDE System Settings to change the host layout."
        } else if self.scope == Some(Scope::Login) {
            "Aster display controls are unavailable. Check the session and refresh to reconnect."
        } else {
            "This session cannot configure displays. Resize the outer window to change the virtual display."
        };
        let info = ui::paragraph(tr(hint), "pref-help");
        info.set_widget_name("display-readonly");
        root.add(&info);
        let sync_info = ui::paragraph(
            tr("Variable refresh rate is available on supported displays in an Aster login."),
            "pref-help",
        );
        sync_info.set_widget_name("display-adaptive-sync-info");
        root.add(&sync_info);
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
                .map_or_else(|| format!("{} {}", tr("Display"), i + 1), |s| s.to_string());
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
        self.draft.replace(Some(Draft {
            layout,
            choices,
            selected,
        }));
        if let Some(deadline) = update.confirm_by_us {
            self.confirm(deadline)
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
    fn desktop_picker(self: &Rc<Self>, layout: &Layout, dirty: bool) -> gtk::Box {
        let row = ui::hbox(12);
        row.style_context().add_class("pref-group");
        let labels = ui::vbox(3);
        labels.add(&ui::label(tr("Primary Desktop"), "pref-title"));
        labels.add(&ui::paragraph(
            tr(if dirty {
                "Apply or reset your layout first."
            } else {
                "Move the Aster desktop and panel immediately."
            }),
            "pref-help",
        ));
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
                &format!("{} · Offline", current.chars().take(22).collect::<String>()),
            );
            combo.set_active_id(Some(&current));
        }
        combo.set_sensitive(!dirty);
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
        row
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
        field.add(&ui::label(tr(label), "pref-title"));
        let combo = gtk::ComboBoxText::new();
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
                        d.layout.adapt(&mut d.choices,index,previous);
                    });
                }
            }),
        );
        field.add(&combo);
        field
    }

    fn draw(self: &Rc<Self>, message: &str) {
        let restore = self.focused_field();
        let (Some(scope), Some(root)) = (self.scope, self.header(true)) else {
            return;
        };
        let draft = self.draft.borrow();
        let Some(d) = draft.as_ref() else { return };
        if let Err(reason) = d.layout.editable(scope) {
            root.add(&ui::paragraph(tr(reason), "warning"));
            for o in &d.layout.outputs {
                root.add(&ui::short(
                    &format!(
                        "{}  ·  {}",
                        o.name,
                        if o.current.on {
                            o.current.mode.resolution()
                        } else {
                            "Disabled".into()
                        }
                    ),
                    "pref-help",
                    43,
                ));
            }
            root.show_all();
            return;
        }
        if !message.is_empty() {
            let notice = ui::paragraph(tr(message), "accent");
            notice.set_widget_name("display-status");
            root.add(&notice);
        }
        let current = d.choices[d.selected];
        let o = &d.layout.outputs[d.selected];
        let multiple = d.layout.outputs.len() > 1;
        root.add(&self.diagram(d));
        if multiple {
            let tools = ui::hbox(10);
            tools.pack_start(
                &ui::paragraph(tr("Drag screens to join their edges."), "pref-help"),
                true,
                true,
                0,
            );
            for (name, vertical) in [("Row", false), ("Column", true)] {
                let align = ui::button(tr(name), "secondary");
                align.connect_clicked(clone!(@weak self as page=>move |b|{
                    if b.is_mapped(){page.change(|d|d.layout.arrange(&mut d.choices,vertical));}
                }));
                tools.add(&align);
            }
            root.add(&tools);
        }
        let card = ui::preferences::group("");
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
                if b.is_mapped(){page.change(|d|{
                    d.layout.toggle(&mut d.choices,d.selected,b.is_active());
                });}
            }));
            line.add(&enable);
        } else {
            line.add(&ui::icon("aster-displays", 18));
            let title = if scope == Scope::Virtual {
                tr("Virtual Display")
            } else if o.model.is_empty() {
                &o.name
            } else {
                &o.model
            };
            line.pack_start(&ui::short(title, "pref-title", 30), true, true, 0);
            line.add(&ui::short(&o.name, "pref-help", 18));
        }
        card.add(&line);
        if current.on {
            if scope == Scope::Login {
                let mut resolutions = o.modes.clone();
                resolutions.dedup_by_key(|m| (m.w, m.h));
                let rates = o
                    .modes
                    .iter()
                    .copied()
                    .filter(|m| (m.w, m.h) == (current.mode.w, current.mode.h))
                    .collect::<Vec<_>>();
                let a = resolutions
                    .iter()
                    .position(|m| (m.w, m.h) == (current.mode.w, current.mode.h))
                    .unwrap_or(0);
                let b = rates.iter().position(|m| *m == current.mode).unwrap_or(0);
                let row = ui::hbox(12);
                let preferred = o.preferred;
                let labels = resolutions
                    .iter()
                    .map(|m| m.resolution())
                    .collect::<Vec<_>>();
                let resolution = self.picker(
                    "display-resolution",
                    "Resolution",
                    &labels,
                    a,
                    move |d, i| {
                        let r = resolutions[i];
                        let value = &mut d.choices[d.selected];
                        let same = Mode {
                            mhz: value.mode.mhz,
                            ..r
                        };
                        value.mode = if d.layout.outputs[d.selected].modes.contains(&same) {
                            same
                        } else {
                            preferred.filter(|m| (m.w, m.h) == (r.w, r.h)).unwrap_or(r)
                        };
                    },
                );
                let rate = self.picker(
                    "display-refresh-rate",
                    "Refresh Rate",
                    &rates.iter().map(|m| m.rate()).collect::<Vec<_>>(),
                    b,
                    move |d, i| d.choices[d.selected].mode = rates[i],
                );
                row.pack_start(&resolution, true, true, 0);
                row.pack_start(&rate, true, true, 0);
                card.add(&row);
            } else {
                card.add(&ui::paragraph(
                    &format!(
                        "{}   ·   {} {}",
                        current.mode.resolution(),
                        current.mode.rate(),
                        tr("virtual refresh. Resize the outer window to change resolution.")
                    ),
                    "pref-help",
                ));
            }
            let mut scales = vec![
                1000, 1100, 1200, 1250, 1333, 1400, 1500, 1600, 1750, 2000, 2250, 2500, 2750, 3000,
                3500, 4000,
            ];
            scales.extend([current.scale, o.current.scale]);
            scales.sort_unstable();
            scales.dedup();
            let at = scales.iter().position(|s| *s == current.scale).unwrap();
            let labels = scales
                .iter()
                .map(|n| format!("{}%", f64::from(*n) / 10.))
                .collect::<Vec<_>>();
            let scale = self.picker("display-scale", "Scale", &labels, at, move |d, i| {
                d.choices[d.selected].scale = scales[i]
            });
            let row = ui::hbox(14);
            row.pack_start(&scale, true, true, 0);
            if scope == Scope::Login {
                let names = (0..4).map(|i| rotation(i).to_owned()).collect::<Vec<_>>();
                let rotate = self.picker(
                    "display-rotation",
                    "Rotation",
                    &names,
                    (current.transform % 4) as usize,
                    |d, i| {
                        let value = &mut d.choices[d.selected];
                        value.transform = (value.transform & 4) | (i as u32);
                    },
                );
                row.pack_start(&rotate, true, true, 0);
            }
            let (w, h) = o.logical(current);
            let dimensions = ui::vbox(3);
            dimensions.set_valign(gtk::Align::End);
            dimensions.add(&ui::paragraph(
                &format!("{w} × {h} {}", tr("logical pixels")),
                "pref-title",
            ));
            dimensions.add(&ui::label(
                &format!("{}   {}, {}", tr("Position"), current.x, current.y),
                "pref-help",
            ));
            row.pack_start(&dimensions, true, true, 0);
            card.add(&row);
            card.add(&self.sync_row(o, current));
        } else {
            card.add(&ui::label(
                tr("Enable this display to choose a mode."),
                "pref-help",
            ));
        }
        root.add(&card);

        let result = d.layout.validate(scope, &d.choices);
        let changes = d.changes();
        let changed = !changes.is_empty();
        if changed {
            let summary = ui::paragraph(&changes.join("\n"), "pref-value");
            summary.set_widget_name("display-changes");
            root.add(&summary);
        }
        let buttons = ui::hbox(8);
        let hint = result.err().unwrap_or(if scope == Scope::Virtual {
            "Only this window scales. Confirm within 15 seconds to keep it."
        } else {
            "Changes revert after 15 seconds unless confirmed."
        });
        buttons.pack_start(
            &ui::paragraph(
                tr(hint),
                if result.is_ok() {
                    "pref-help"
                } else {
                    "warning"
                },
            ),
            true,
            true,
            0,
        );
        let reset = ui::button(tr("Reset"), "secondary");
        reset.set_widget_name("display-reset");
        reset.set_sensitive(changed);
        reset.connect_clicked(clone!(@weak self as page=>move |b|if b.is_mapped(){page.change(|d|d.choices=d.layout.choices());}));
        buttons.add(&reset);
        let apply = ui::button(tr("Apply"), "primary");
        apply.set_widget_name("display-apply");
        apply.set_sensitive(changed && result.is_ok());
        apply.connect_clicked(clone!(@weak self as page=>move |b|{
            if !b.is_mapped()||!b.is_sensitive(){return}
            let data=page.draft.borrow();
            if let Some(d)=data.as_ref(){
                let request=Request::Preview(d.layout.serial,d.choices.clone());
                drop(data);
                page.request(request);
            }
        }));
        buttons.add(&apply);
        if let Some(footer) = self.footer.upgrade() {
            footer.add(&buttons);
            buttons.show_all();
            footer.show();
        }
        if scope == Scope::Login {
            root.add(&self.desktop_picker(&d.layout, changed));
        }
        root.show_all();
        if let Some(name) = restore {
            restore_field(&root.upcast(), &name);
        }
    }
}

fn restore_field(widget: &gtk::Widget, name: &str) -> bool {
    if widget.widget_name().as_str() == name && widget.is_mapped() && widget.is_sensitive() {
        widget.grab_focus();
        return true;
    }
    widget
        .downcast_ref::<gtk::Container>()
        .is_some_and(|parent| {
            parent
                .children()
                .iter()
                .any(|child| restore_field(child, name))
        })
}
