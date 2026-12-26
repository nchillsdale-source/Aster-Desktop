//! The Displays page exists only while visible. A regular Plasma window
//! never opens the configuration protocol, even on a supporting compositor.
mod diagram;
mod guard;
mod layout;
mod protocols;
mod resume;
pub(crate) use resume::watch_resume;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::sample_panel;
mod wire;

use crate::ui;
use glib::clone;
use gtk::prelude::*;
use guard::{Client, Request, Update};
use layout::{Choice, Layout, Mode, Scope};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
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
        .filter(|s| !s.is_empty() && !s.contains(char::is_control))
        .map(Into::into)
}

struct Draft {
    layout: Layout,
    choices: Vec<Choice>,
    selected: usize,
}

impl Draft {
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
                edits.push("Disable display".into());
            } else {
                if !old.on {
                    edits.push("Enable display".into());
                }
                if !old.on || old.mode != next.mode {
                    edits.push(format!(
                        "{} at {}",
                        next.mode.resolution(),
                        next.mode.rate()
                    ));
                }
                if !old.on || old.scale != next.scale {
                    let new_scale = f64::from(next.scale) / 10.;
                    if old.on {
                        edits.push(format!(
                            "Scale {}% → {new_scale}%",
                            f64::from(old.scale) / 10.
                        ));
                    } else {
                        edits.push(format!("Scale {new_scale}%"));
                    }
                }
                if old.transform != next.transform {
                    edits.push(rotation(next.transform).into());
                }
                if !old.on || (old.x, old.y) != (next.x, next.y) {
                    edits.push(format!("Position {}, {}", next.x, next.y));
                }
            }
            lines.push(format!("{}   ·   {}", o.name, edits.join("   ·   ")));
        }
        lines
    }
}

fn rotation(value: u32) -> &'static str {
    ["Normal", "90° left", "180°", "90° right"][(value % 4) as usize]
}

struct Page {
    root: glib::WeakRef<gtk::Box>,
    footer: glib::WeakRef<gtk::Box>,
    scope: Option<Scope>,
    nested: bool,
    client: RefCell<Option<Client>>,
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
            "Read only"
        } else if self.scope == Some(Scope::Virtual) {
            "Nested Aster"
        } else {
            "Aster login"
        };
        header.pack_start(&ui::label(tag, "pref-title"), true, true, 0);
        if refresh {
            if let Some(d) = self.draft.borrow().as_ref() {
                let changed = !d.layout.matches(&d.choices);
                let text = if changed {
                    "Unsaved changes"
                } else {
                    "Current layout"
                };
                let state = ui::label(text, if changed { "pref-value" } else { "pref-help" });
                state.set_widget_name("display-state");
                header.add(&state);
            }
        }
        if refresh {
            let button = ui::button("Refresh", "secondary");
            button.set_tooltip_text(Some("Refresh displays and discard unsaved changes"));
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
        let info = ui::paragraph(hint, "pref-help");
        info.set_widget_name("display-readonly");
        root.add(&info);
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
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("Display {}", i + 1), |s| s.to_string());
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
                "Refresh unavailable".into()
            };
            let geometry = ui::paragraph(
                &format!(
                    "{} × {} logical pixels   ·   {refresh}   ·   GTK scale {}×",
                    area.width(),
                    area.height(),
                    m.scale_factor()
                ),
                "pref-help",
            );
            geometry.set_widget_name("display-geometry");
            labels.add(&geometry);
            labels.add(&ui::label(
                &format!("Position   {}, {}", area.x(), area.y()),
                "pref-help",
            ));
            row.pack_start(&labels, true, true, 0);
            root.add(&row);
        }
        if display.n_monitors() == 0 {
            root.add(&ui::label("Waiting for a display…", "pref-help"));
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
        if let Some(root) = self.header(false) {
            root.add(&ui::label("Checking display settings…", "muted"));
            root.show_all();
        }
    }

    fn updated(self: &Rc<Self>, update: Update) {
        let selected = self
            .draft
            .borrow()
            .as_ref()
            .and_then(|d| d.layout.outputs.get(d.selected))
            .map(|o| o.id);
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
        if update.confirming {
            self.confirm()
        } else {
            self.draw(&update.message)
        }
    }

    fn confirm(self: &Rc<Self>) {
        let Some(root) = self.header(false) else {
            return;
        };
        let Some(serial) = self.draft.borrow().as_ref().map(|d| d.layout.serial) else {
            return;
        };
        let card = ui::preferences::group("Keep this display layout?");
        let label = ui::paragraph("", "pref-help");
        label.set_widget_name("display-timer");
        card.add(&label);
        let row = ui::hbox(10);
        let revert = ui::button("Revert", "secondary");
        revert.set_widget_name("display-revert");
        revert.connect_clicked(
            clone!(@weak self as page=>move |b|if b.is_mapped(){page.request(Request::Revert)}),
        );
        let keep = ui::button("Keep changes", "primary");
        keep.set_widget_name("display-keep");
        keep.connect_clicked(clone!(@weak self as page=>move |b|if b.is_mapped(){page.request(Request::Keep(serial))}));
        row.add(&revert);
        row.pack_end(&keep, false, false, 0);
        card.add(&row);
        root.add(&card);
        root.show_all();
        revert.grab_focus();
        // The helper enforces the real deadline. This clock is visual only.
        let deadline = Instant::now() + Duration::from_secs(guard::SECONDS);
        let tick = move |l: &gtk::Label| {
            let left = deadline
                .saturating_duration_since(Instant::now())
                .as_secs_f64()
                .ceil();
            l.set_text(&format!("Restoring the previous layout in {left:.0} seconds. Leaving this page also reverts the change."));
        };
        tick(&label);
        glib::timeout_add_local(
            Duration::from_millis(250),
            clone!(@weak label=>@default-return glib::ControlFlow::Break,move ||{
                if !label.is_mapped(){return glib::ControlFlow::Break}
                tick(&label);
                glib::ControlFlow::Continue
            }),
        );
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
        labels.add(&ui::label("Primary desktop", "pref-title"));
        labels.add(&ui::paragraph(
            if dirty {
                "Apply or reset your layout first."
            } else {
                "Move the Aster desktop and panel immediately."
            },
            "pref-help",
        ));
        row.pack_start(&labels, true, true, 0);
        let combo = gtk::ComboBoxText::new();
        combo.set_widget_name("display-primary");
        if let Some(a) = combo.accessible() {
            a.set_name("Primary desktop");
        }
        combo.append(Some(""), "Automatic");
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
        field.add(&ui::label(label, "pref-title"));
        let combo = gtk::ComboBoxText::new();
        combo.set_widget_name(name);
        if let Some(a) = combo.accessible() {
            a.set_name(label);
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
            root.add(&ui::paragraph(reason, "warning"));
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
            let notice = ui::paragraph(message, "accent");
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
                &ui::paragraph("Drag screens to join their edges.", "pref-help"),
                true,
                true,
                0,
            );
            for (name, vertical) in [("Row", false), ("Column", true)] {
                let align = ui::button(name, "secondary");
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
                        if d.choices[i].on { "" } else { " · Off" }
                    )
                })
                .collect::<Vec<_>>();
            let list = self.picker("display-select", "Display", &items, d.selected, |d, i| {
                d.selected = i
            });
            line.pack_start(&list, true, true, 0);
            let enable = gtk::CheckButton::with_label("Enabled");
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
                "Virtual display"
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
                    "Refresh rate",
                    &rates.iter().map(|m| m.rate()).collect::<Vec<_>>(),
                    b,
                    move |d, i| d.choices[d.selected].mode = rates[i],
                );
                row.pack_start(&resolution, true, true, 0);
                row.pack_start(&rate, true, true, 0);
                card.add(&row);
            } else {
                card.add(&ui::paragraph(&format!("{}   ·   {} virtual refresh. Resize the outer window to change resolution.",current.mode.resolution(),current.mode.rate()),"pref-help"));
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
                &format!("{w} × {h} logical pixels"),
                "pref-title",
            ));
            dimensions.add(&ui::label(
                &format!("Position   {}, {}", current.x, current.y),
                "pref-help",
            ));
            row.pack_start(&dimensions, true, true, 0);
            card.add(&row);
        } else {
            card.add(&ui::label(
                "Enable this display to choose a mode.",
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
                hint,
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
        let reset = ui::button("Reset", "secondary");
        reset.set_widget_name("display-reset");
        reset.set_sensitive(changed);
        reset.connect_clicked(clone!(@weak self as page=>move |b|if b.is_mapped(){page.change(|d|d.choices=d.layout.choices());}));
        buttons.add(&reset);
        let apply = ui::button("Apply", "primary");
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
