//! Work with the compositor's current identities, not the saved layouts'
//! ordinal slots. The same app can have several independent windows.
use super::{action, pref, protocol::*, service::Endpoint, tr, ui, zones, Scope};
use crate::shell::Shell;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn select(name: &str, label: &str) -> gtk::ComboBoxText {
    let c = gtk::ComboBoxText::new();
    c.set_widget_name(name);
    c.set_hexpand(true);
    if let Some(a) = c.accessible() {
        a.set_name(tr(label));
    }
    for cell in c.cells() {
        if let Ok(text) = cell.downcast::<gtk::CellRendererText>() {
            text.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            text.set_max_width_chars(30);
        }
    }
    c
}

fn caption(list: &[WindowInfo], item: &WindowInfo) -> String {
    let same = |other: &&WindowInfo| other.app == item.app && other.output == item.output;
    fn short(app: &str) -> &str {
        app.rsplit('.')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(app)
    }
    // Different reverse-DNS IDs may share their final component.
    let ambiguous = list
        .iter()
        .any(|w| w.app != item.app && short(&w.app) == short(&item.app));
    let mut name = crate::windows::caption(if ambiguous {
        &item.app
    } else {
        short(&item.app)
    });
    if list.iter().filter(same).count() > 1 {
        let number = list
            .iter()
            .filter(same)
            .take_while(|w| w.instance != item.instance)
            .count()
            + 1;
        name.push_str(&format!("  ·  {number}"));
    }
    if item.tabs > 0 {
        name.push_str(&format!("  ·  {} {}", item.tabs, tr("Tabs")));
    }
    if item.group != 0 {
        let number = list
            .iter()
            .filter(|w| w.group == item.group)
            .map(|w| w.instance)
            .min()
            .unwrap_or(item.instance);
        let index = list
            .iter()
            .position(|w| w.instance == number)
            .unwrap_or_default()
            + 1;
        name.push_str(&format!("  ·  {} {index}", tr("Group")));
    }
    if item.pin > 0 {
        name.push_str(&format!("  ·  {} {}%", tr("Pinned"), item.pin));
    }
    if list.iter().any(|w| w.output != item.output) {
        name.push_str(&format!("  ·  {}", crate::windows::caption(&item.output)));
    }
    name
}

struct Controls {
    scope: Scope,
    windows: RefCell<Vec<WindowInfo>>,
    syncing: Cell<bool>,
    pending: Cell<bool>,
    focus: RefCell<Option<gtk::Widget>>,
    added: Cell<Option<u64>>,
    has_history: Cell<bool>,
    first: gtk::ComboBoxText,
    other: gtk::ComboBoxText,
    zone: gtk::ComboBoxText,
    snap: gtk::Button,
    pin: gtk::CheckButton,
    opacity: gtk::SpinButton,
    apply: gtk::Button,
    group: gtk::Button,
    ungroup: gtk::Button,
    tabs: gtk::Button,
    separate: gtk::Button,
    undo: gtk::Button,
    refresh: gtk::Button,
    status: gtk::Label,
}

impl Controls {
    fn chosen(&self, c: &gtk::ComboBoxText) -> Option<WindowInfo> {
        let id = c.active_id()?.parse::<u64>().ok()?;
        self.windows
            .borrow()
            .iter()
            .find(|w| w.instance == id)
            .cloned()
    }

    fn begin(&self) {
        if !self.pending.replace(true) {
            let target = self
                .first
                .toplevel()
                .and_then(|w| w.downcast::<gtk::Window>().ok())
                .and_then(|window| window.focused_widget())
                .filter(|w| w.widget_name().starts_with("tool-"));
            self.focus.replace(target);
        }
        self.sensitive();
    }

    fn restore_focus(&self) {
        let Some(previous) = self.focus.take() else {
            return;
        };
        if !self.refresh.is_mapped() {
            return;
        }
        let Some(host) = self
            .first
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
        else {
            return;
        };
        // A keyboard user may have already moved to another section
        // before the compositor replied. Never pull them back.
        if host
            .focused_widget()
            .is_some_and(|w| w.is_mapped() && w.is_sensitive())
        {
            return;
        }
        if previous.is_mapped() && previous.is_sensitive() {
            previous.grab_focus();
            return;
        }
        let counterpart = match previous.widget_name().as_str() {
            "tool-tab" => &self.separate,
            "tool-separate" => &self.tabs,
            "tool-group" => &self.ungroup,
            "tool-ungroup" => &self.group,
            _ => &self.refresh,
        };
        if counterpart.is_sensitive() {
            counterpart.grab_focus();
        } else if self.first.is_sensitive() {
            self.first.grab_focus();
        } else {
            self.refresh.grab_focus();
        }
    }

    fn update_zones(&self) {
        if !self.scope.current() {
            return;
        }
        let profiles = zones::Profiles::load_for(self.scope.project);
        let active = self.zone.active().unwrap_or_default() as usize;
        let count = profiles.current().len();
        let name = crate::windows::caption(profiles.active_name());
        self.zone.remove_all();
        for i in 0..count {
            self.zone
                .append_text(&format!("{name}  ·  {} {}", tr("Zone"), i + 1));
        }
        self.zone
            .set_active(Some(if active < count { active as u32 } else { 0 }));
        self.sensitive();
    }

    fn sensitive(&self) {
        let idle = !self.pending.get();
        let selected = self.chosen(&self.first);
        let any = idle && selected.is_some();
        self.first.set_sensitive(any);
        self.zone.set_sensitive(any && self.zone.active().is_some());
        for combo in [&self.first, &self.other, &self.zone] {
            combo.set_tooltip_text(combo.active_text().as_deref());
        }
        self.refresh.set_sensitive(idle);
        self.undo.set_sensitive(idle && self.has_history.get());
        self.pin.set_sensitive(any);
        self.opacity.set_sensitive(any && self.pin.is_active());
        self.apply.set_sensitive(any && self.pin.is_active());
        self.snap.set_sensitive(any && self.zone.active().is_some());
        let second = self.chosen(&self.other);
        self.other.set_sensitive(any && second.is_some());
        let pair = selected
            .as_ref()
            .zip(second.as_ref())
            .filter(|(a, b)| idle && a.instance != b.instance && a.output == b.output);
        self.group.set_sensitive(pair.is_some_and(|(a, b)| {
            a.tabs == 0 && b.tabs == 0 && (a.group == 0 || a.group != b.group)
        }));
        self.tabs.set_sensitive(
            pair.is_some_and(|(a, b)| a.group == 0 && b.group == 0 && b.tabs == 0 && b.pin == 0),
        );
        self.ungroup
            .set_sensitive(any && selected.as_ref().is_some_and(|w| w.group != 0));
        self.separate
            .set_sensitive(any && selected.as_ref().is_some_and(|w| w.tabs > 0));
    }

    fn choose(&self) {
        self.syncing.set(true);
        let prev = self.other.active_id();
        self.other.remove_all();
        let selected = self.chosen(&self.first);
        let opacity = selected.as_ref().map_or(0, |w| w.pin);
        self.pin.set_active(opacity != 0);
        self.opacity.set_value(if opacity == 0 {
            100.
        } else {
            f64::from(opacity)
        });
        if let Some(selected) = selected {
            let windows = self.windows.borrow();
            for w in windows.iter().filter(|w| {
                w.output == selected.output && w.instance != selected.instance && w.tabs == 0
            }) {
                self.other
                    .append(Some(&w.instance.to_string()), &caption(&windows, w));
            }
        }
        if self
            .other
            .model()
            .is_none_or(|model| model.iter_n_children(None) == 0)
        {
            // A caption without an ID keeps chosen() and all actions disabled.
            self.other.append_text(tr("No other window available"));
        }
        if prev
            .as_deref()
            .is_none_or(|p| !self.other.set_active_id(Some(p)))
        {
            self.other.set_active(Some(0));
        }
        self.syncing.set(false);
        self.sensitive();
    }

    fn render(&self, list: Vec<WindowInfo>, history: bool) {
        self.syncing.set(true);
        let previous = self.first.active_id();
        self.first.remove_all();
        self.has_history.set(history);
        for w in &list {
            self.first
                .append(Some(&w.instance.to_string()), &caption(&list, w));
        }
        if list.is_empty() {
            self.first.append_text(tr("No windows available"));
        }
        // A new stack is identified by its active surface, which can
        // be the tab we just added. Keep the selection on that frame.
        let fallback = self.added.take().map(|id| id.to_string());
        if ![previous.as_deref(), fallback.as_deref()]
            .into_iter()
            .flatten()
            .any(|p| self.first.set_active_id(Some(p)))
        {
            self.first.set_active(Some(0));
        }
        self.windows.replace(list);
        self.choose();
        self.restore_focus();
    }

    fn reload(self: &Rc<Self>, message: &'static str) {
        if !self.scope.current() {
            return;
        }
        self.update_zones();
        let Some(endpoint) = Endpoint::current() else {
            self.status
                .set_text(tr("Open an Aster session to manage live windows."));
            self.pending.set(false);
            self.render(Vec::new(), false);
            return;
        };
        self.begin();
        endpoint.request(Request::Manage(Tool::List),glib::clone!(@weak self as c => move |reply| {
            c.pending.set(false);
            if let Reply::Roster{windows,undo}=reply {
                let text=if windows.is_empty() {"Restore a regular window, then select Refresh."} else {message};
                c.status.set_text(tr(text));
                c.render(windows,undo);
            } else {
                c.status.set_text(tr("Window controls are unavailable. Refresh to try again."));
                c.render(Vec::new(),false);
            }
        }));
    }

    fn apply(self: &Rc<Self>, action: Tool, success: &'static str) {
        if !self.scope.current() || self.pending.get() {
            return;
        }
        let Some(endpoint) = Endpoint::current() else {
            self.reload("");
            return;
        };
        self.begin();
        let added = if let Tool::AddTab(_, other) = &action {
            Some(*other)
        } else {
            None
        };
        endpoint.request(
            Request::Manage(action),
            glib::clone!(@weak self as c => move |reply| {
                let msg=match reply {
                    Reply::Moved(0)=>"No earlier window position is available.",
                    Reply::Moved(_)=> {
                        c.added.set(added);
                        success
                    },
                    _=>"The windows changed or are unavailable. Check the selection and try again.",
                };
                c.reload(msg);
            }),
        );
    }

    fn bind(self: &Rc<Self>) {
        self.first.connect_changed(
            glib::clone!(@weak self as c => move |_| if !c.syncing.get() { c.choose(); }),
        );
        self.other.connect_changed(
            glib::clone!(@weak self as c => move |_| if !c.syncing.get() { c.sensitive(); }),
        );
        self.zone
            .connect_changed(glib::clone!(@weak self as c => move |_| c.sensitive()));
        self.refresh.connect_clicked(
            glib::clone!(@weak self as c => move |_| c.reload("Window list refreshed.")),
        );
        self.undo.connect_clicked(glib::clone!(@weak self as c => move |_| c.apply(Tool::Undo,"Window arrangement restored.")));
        self.snap
            .connect_clicked(glib::clone!(@weak self as c => move |_| {
                if let (Some(w),Some(i))=(c.chosen(&c.first),c.zone.active()) {
                    if let Some(region)=zones::Profiles::load_for(c.scope.project).current().get(i as usize) {
                        c.apply(Tool::Snap(w.instance,*region),"Window moved.");
                    } else {
                        c.update_zones();
                        c.status.set_text(tr("Choose a restored window and an available zone."));
                    }
                }
            }));
        self.pin.connect_toggled(glib::clone!(@weak self as c => move |button| {
            if c.syncing.get() || !button.is_mapped(){return}
            if let Some(w)=c.chosen(&c.first) {
                let opacity=if button.is_active(){c.opacity.value_as_int() as u8}else{0};
                c.apply(Tool::Pin(w.instance,opacity),if opacity==0 {"Pin removed."}else{"Window pinned."});
            }
        }));
        self.apply.connect_clicked(glib::clone!(@weak self as c => move |_| {
            if let Some(w)=c.chosen(&c.first){
                c.apply(Tool::Pin(w.instance,c.opacity.value_as_int() as u8),"Opacity applied.");
            }
        }));
        for (button, command, message) in [
            (
                &self.group,
                Tool::Link as fn(u64, u64) -> Tool,
                "Windows linked.",
            ),
            (&self.tabs, Tool::AddTab, "Window added as a tab."),
        ] {
            button.connect_clicked(glib::clone!(@weak self as c => move |_| {
                if let (Some(a),Some(b))=(c.chosen(&c.first),c.chosen(&c.other)){
                    c.apply(command(a.instance,b.instance),message);
                }
            }));
        }
        for (button, command, message) in [
            (
                &self.ungroup,
                Tool::Unlink as fn(u64) -> Tool,
                "Windows ungrouped.",
            ),
            (&self.separate, Tool::Separate, "Tabs separated."),
        ] {
            button.connect_clicked(glib::clone!(@weak self as c => move |_| {
                if let Some(w)=c.chosen(&c.first){c.apply(command(w.instance),message);}
            }));
        }
    }
}

pub(in crate::shell::settings) fn panel(shell: &Rc<Shell>) -> gtk::Widget {
    let page = ui::vbox(12);
    let (pin, _) = crate::shell::settings::toggle(
        "tool-top",
        "Always on Top",
        "Super+Ctrl+T toggles the pin on the focused window.",
    );
    let c = Rc::new(Controls {
        scope: Scope::new(shell),
        windows: RefCell::default(),
        syncing: Cell::new(false),
        pending: Cell::new(false),
        focus: RefCell::default(),
        added: Cell::new(None),
        has_history: Cell::new(false),
        first: select("tool-first", "Window"),
        other: select("tool-second", "Second window"),
        zone: select("tool-zone", "Snap zone"),
        pin,
        opacity: gtk::SpinButton::with_range(30., 100., 5.),
        apply: action("Set Opacity", "tool-opacity-apply", "secondary"),
        snap: action("Move Window", "tool-snap", "primary"),
        group: action("Group Windows", "tool-group", "secondary"),
        ungroup: action("Ungroup", "tool-ungroup", "secondary"),
        tabs: action("Add as Tab", "tool-tab", "secondary"),
        separate: action("Separate Tabs", "tool-separate", "secondary"),
        undo: action("Desktop Undo", "tool-undo", "secondary"),
        refresh: action("Refresh", "tool-refresh", "secondary"),
        status: ui::paragraph("", "pref-help"),
    });
    c.status.set_widget_name("tool-status");
    if let Some(a) = c.status.accessible() {
        a.set_role(gtk::atk::Role::Statusbar);
    }
    let card = pref::group(tr("Window"));
    let bar = ui::hbox(8);
    bar.pack_start(&c.first, true, true, 0);
    bar.add(&c.refresh);
    card.add(&bar);
    card.add(&c.status);
    let row = ui::hbox(8);
    row.pack_start(&c.zone, true, true, 0);
    row.add(&c.snap);
    card.add(&row);
    let tools = ui::hbox(8);
    let edit = action("Edit Snap Zones", "tool-edit-zones", "secondary");
    edit.connect_clicked(glib::clone!(@weak shell => move |_| shell.show_setting("snap-zones")));
    tools.pack_start(&edit, true, true, 0);
    tools.pack_start(&c.undo, true, true, 0);
    card.add(&tools);
    card.add(&ui::paragraph(
        tr("Super+Ctrl+Z undoes the last move, resize or layout change."),
        "pref-help",
    ));
    page.add(&card);
    let pair = pref::group(tr("Window Groups and Tabs"));
    pair.add(&ui::paragraph(tr("Choose another window on this display. Group them to drag, minimize and restore together, or combine them as tabs in one frame."),"pref-help"));
    pair.add(&c.other);
    for buttons in [[&c.group, &c.ungroup], [&c.tabs, &c.separate]] {
        let row = ui::hbox(8);
        for b in buttons {
            row.pack_start(b, true, true, 0);
        }
        pair.add(&row);
    }
    pair.add(&ui::paragraph(
        tr("Ungroup windows and unpin the second window before adding it as a tab."),
        "pref-help",
    ));
    pair.add(&ui::paragraph(
        tr("Super+Alt+Left and Super+Alt+Right switch window tabs."),
        "pref-help",
    ));
    page.add(&pair);
    let card = pref::group("");
    card.add(&c.pin);
    let row = ui::hbox(6);
    c.opacity.set_widget_name("tool-opacity");
    c.opacity.set_numeric(true);
    c.opacity.set_width_chars(4);
    let label = ui::label(tr("Opacity (%)"), "pref-caption");
    label.set_mnemonic_widget(Some(&c.opacity));
    if let Some(a) = c.opacity.accessible() {
        a.set_name(tr("Opacity (%)"));
    }
    row.add(&label);
    row.pack_start(&c.opacity, true, true, 0);
    row.add(&c.apply);
    card.add(&row);
    page.add(&card);
    c.bind();
    zones::CHANGES.with(|observed| {
        observed.observe(&page, glib::clone!(@weak c => move || c.update_zones()));
    });
    page.connect_map(move |_| {
        c.reload("Select a restored window. Refresh after opening or closing apps.")
    });
    page.upcast()
}

impl Shell {
    pub(crate) fn window_action(self: &Rc<Self>, name: &str) {
        let Some(endpoint) = Endpoint::current() else {
            return;
        };
        let (tool, msg) = match name {
            "window-pin" => (Tool::TogglePin, "Always on Top toggled."),
            "tab-next" => (Tool::NextTab, ""),
            "tab-previous" => (Tool::PreviousTab, ""),
            "desktop-undo" => (Tool::Undo, "Window arrangement restored."),
            "zone-next" => {
                match zones::cycle(self) {
                    Ok(name) => self.shortcut_message(&format!(
                        "{}  ·  {}",
                        tr("Snap Zones"),
                        crate::windows::caption(&name)
                    )),
                    Err(error) => self.shortcut_message(tr(error)),
                }
                return;
            }
            _ => {
                let Some(index) = name
                    .strip_prefix("zone-")
                    .and_then(|s| s.parse::<u8>().ok())
                    .filter(|&n| (1..=9).contains(&n))
                else {
                    return;
                };
                (Tool::SnapFocused(index - 1), "Window moved.")
            }
        };
        endpoint.request(
            Request::Manage(tool),
            glib::clone!(@weak self as shell => move |reply| {
                let text = match reply {
                    Reply::Pinned(true) => "Window pinned.",
                    Reply::Pinned(false) => "Pin removed.",
                    Reply::Moved(0) => "No earlier window position is available.",
                    Reply::Moved(_) if msg.is_empty() => return,
                    Reply::Moved(_) => msg,
                    _ if msg.is_empty() => "Select a frame with two or more window tabs.",
                    _ => "Choose a restored window and an available zone.",
                };
                shell.shortcut_message(tr(text));
            }),
        );
    }
}
