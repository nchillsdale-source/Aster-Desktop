//! Build the settings UI only while it is open. Choices apply immediately.
//! No Apply/Cancel split, so pressing Escape and clicking Done agree.
use super::{Panel, Settings, Visibility};
use crate::ui;
use gtk::prelude::*;
use std::rc::Rc;

impl Panel {
    pub fn preferences(self: &Rc<Self>, close: Rc<dyn Fn()>) -> gtk::Widget {
        let root = ui::vbox(12);
        root.style_context().add_class("panel-preferences");
        root.set_width_request(488);
        let head = ui::hbox(8);
        head.pack_start(&ui::label("Taskbar & Dock", "title"), true, true, 0);
        let done = ui::button("Done", "primary");
        done.connect_clicked(move |_| close());
        head.add(&done);
        root.add(&head);
        let slot = ui::vbox(0);
        self.mount(&slot);
        root.add(&slot);
        let foot = ui::hbox(10);
        foot.pack_start(
            &ui::label("Right-click the bar or press Ctrl+Alt+P", "footnote"),
            true,
            true,
            0,
        );
        let reset = ui::button("Reset defaults", "secondary");
        reset.set_tooltip_text(Some(
            "Keep your pinned apps and restore the taskbar and Dock defaults",
        ));
        reset.connect_clicked(glib::clone!(@weak self as panel, @weak slot => move |_| {
            panel.edit(|settings| *settings=Settings::default());
            panel.mount(&slot);
        }));
        foot.add(&reset);
        root.add(&foot);
        root.upcast()
    }

    fn mount(self: &Rc<Self>, slot: &gtk::Box) {
        for old in slot.children() {
            slot.remove(&old);
        }
        let pages = gtk::Stack::new();
        pages.set_transition_type(gtk::StackTransitionType::Crossfade);
        pages.set_transition_duration(100);
        let names = ["Appearance", "Behavior", "Items"];
        pages.add_named(&self.appearance(slot), names[0]);
        pages.add_named(&self.behavior(), names[1]);
        pages.add_named(&self.items(), names[2]);
        let tabs = choices(
            "",
            &names,
            0,
            glib::clone!(@weak pages => move |i| pages.set_visible_child_name(names[i])),
        );
        slot.pack_start(&tabs, false, false, 6);
        slot.add(&pages);
        slot.show_all();
    }

    fn appearance(self: &Rc<Self>, slot: &gtk::Box) -> gtk::Box {
        let body = ui::vbox(7);
        let prefs = self.settings.get();
        let style = prefs.style();
        body.add(&choices("Layout", &["Taskbar","Dock"], usize::from(prefs.dock),
            glib::clone!(@weak self as panel, @weak slot => move |index| {
                panel.edit(|p| p.dock = index == 1);
                // Rebind appearance controls to the newly selected profile.
                // Defer until GTK has finished notifying both radio buttons.
                glib::idle_add_local_once(glib::clone!(@weak panel, @weak slot => move || panel.mount(&slot)));
            })));
        body.add(&choices(
            "Screen edge",
            &["Bottom", "Top"],
            usize::from(prefs.top),
            glib::clone!(@weak self as panel => move |i| panel.edit(|p| p.top = i == 1)),
        ));
        use super::model::Align;
        let alignment = [Align::Left, Align::Center, Align::Right];
        let selected = alignment
            .iter()
            .position(|&x| x == style.align)
            .unwrap_or_default();
        body.add(&choices("Alignment", &["Left","Center","Right"], selected,
            glib::clone!(@weak self as panel => move |i| panel.edit(|p| p.look().align = alignment[i]))));
        body.add(&self.slider("Icon size", "px", 16, 40, 1, |p| &mut p.look().size));
        body.add(&self.slider("Icon spacing", "px", 0, 12, 1, |p| &mut p.look().spacing));
        body.add(&self.slider("Opacity", "%", 35, 100, 1, |p| &mut p.look().opacity));
        if prefs.dock {
            body.add(&self.slider("Screen gap", "px", 0, 30, 1, |p| &mut p.look().gap));
        }
        let toggles = ui::hbox(8);
        toggles.set_homogeneous(true);
        toggles.add(&self.toggle("Show labels", |p| &mut p.look().labels));
        toggles.add(&self.toggle("Magnify on hover", |p| &mut p.look().zoom));
        body.add(&toggles);
        body
    }

    fn behavior(self: &Rc<Self>) -> gtk::Box {
        let body = ui::vbox(10);
        let line = ui::hbox(8);
        line.pack_start(&ui::label("Visibility", "choice-row"), true, true, 0);
        let policy = gtk::ComboBoxText::new();
        policy.set_width_request(300);
        policy.set_widget_name("Taskbar visibility");
        let options = [
            (
                Visibility::Always,
                "Always visible",
                "Reserve space for the panel when apps are maximized.",
            ),
            (
                Visibility::Auto,
                "Auto-hide",
                "Hide after the pointer leaves. Touch the screen edge to reveal.",
            ),
            (
                Visibility::Dodge,
                "Hide when covered",
                "Hide only when a window overlaps the panel or Dock.",
            ),
            (
                Visibility::DodgeActive,
                "Hide for the active window",
                "Only the focused window can hide the panel by overlapping it.",
            ),
            (
                Visibility::Maximized,
                "Hide when maximized",
                "Hide for maximized and fullscreen apps on this workspace.",
            ),
        ];
        for (_, text, _) in options {
            policy.append_text(text);
        }
        let index = options
            .iter()
            .position(|(mode, _, _)| *mode == self.settings.get().visibility)
            .unwrap_or(0);
        policy.set_active(Some(index as u32));
        let help = note(options[index].2);
        policy.connect_changed(
            glib::clone!(@weak self as panel, @weak help => move |combo| {
                if let Some(i) = combo.active() {
                    let (mode,_,description) = options[i as usize];
                    panel.edit(|p| p.visibility = mode);
                    help.set_text(description);
                }
            }),
        );
        line.add(&policy);
        body.add(&line);
        body.add(&help);
        body.add(&self.slider("Hide delay", "ms", 0, 2000, 50, |p| &mut p.hide_ms));
        body.add(&self.slider("Reveal delay", "ms", 0, 600, 10, |p| &mut p.reveal_ms));
        body.add(&self.slider("Reveal edge", "px", 2, 14, 1, |p| &mut p.hit_area));
        let toggles = ui::hbox(8);
        toggles.set_homogeneous(true);
        toggles.add(&self.toggle("Slide animation", |p| &mut p.animate));
        toggles.add(&self.toggle("Group app windows", |p| &mut p.group));
        body.add(&toggles);
        let context = if self.windows.supported() {
            "Window detection uses apps in this COSMIC workspace. Open menus keep the panel visible."
        } else {
            "In this preview, window detection follows the built-in terminal. Run ./run --cosmic to track apps in a nested desktop."
        };
        body.add(&note(context));
        body
    }

    fn items(self: &Rc<Self>) -> gtk::Box {
        let body = ui::vbox(11);
        let grid = gtk::Grid::new();
        grid.set_column_homogeneous(true);
        grid.set_row_spacing(8);
        grid.set_column_spacing(8);
        type Toggle = (&'static str, fn(&mut Settings) -> &mut bool);
        let fields: [Toggle; 12] = [
            ("Search apps", |p| &mut p.search),
            ("Projects", |p| &mut p.projects),
            ("Agents", |p| &mut p.agents),
            ("Terminal", |p| &mut p.terminal),
            ("Assistant", |p| &mut p.assistant),
            ("Widgets", |p| &mut p.widgets),
            ("Clipboard", |p| &mut p.clipboard),
            ("Recycle bin", |p| &mut p.trash),
            ("Keyboard shortcuts", |p| &mut p.keyboard),
            ("Clock", |p| &mut p.clock),
            ("Show date", |p| &mut p.date),
            ("24-hour clock", |p| &mut p.hours24),
        ];
        for (i, (title, field)) in fields.into_iter().enumerate() {
            let button = self.toggle(title, field);
            button.set_hexpand(true);
            grid.attach(&button, (i % 2) as i32, (i / 2) as i32, 1, 1);
        }
        body.add(&grid);
        body.add(&note("Pin applications in Start. Drag pinned icons to reorder them or right-click one for more actions."));
        body
    }

    fn toggle(
        self: &Rc<Self>,
        text: &'static str,
        field: fn(&mut Settings) -> &mut bool,
    ) -> gtk::ToggleButton {
        let button = gtk::ToggleButton::new();
        button.style_context().add_class("item");
        button.set_widget_name(text);
        let content = ui::hbox(8);
        let check = ui::icon("object-select-symbolic", 15);
        let enabled = *field(&mut self.settings.get());
        check.set_opacity(if enabled { 1. } else { 0. });
        content.pack_start(&ui::label(text, "choice-row"), true, true, 0);
        content.add(&check);
        button.add(&content);
        if let Some(accessible) = button.accessible() {
            accessible.set_name(text);
        }
        button.set_active(enabled);
        button.connect_toggled(
            glib::clone!(@weak self as panel,@weak check => move |toggle| {
                check.set_opacity(if toggle.is_active() {1.} else {0.});
                panel.edit(|p| *field(p)=toggle.is_active());
            }),
        );
        button
    }

    fn slider(
        self: &Rc<Self>,
        text: &str,
        unit: &'static str,
        min: i32,
        max: i32,
        step: i32,
        field: fn(&mut Settings) -> &mut i32,
    ) -> gtk::Box {
        let row = ui::hbox(10);
        let name = ui::label(text, "choice-row");
        name.set_width_request(168);
        let control = gtk::Scale::with_range(
            gtk::Orientation::Horizontal,
            min as f64,
            max as f64,
            step as f64,
        );
        name.set_mnemonic_widget(Some(&control));
        control.set_draw_value(false);
        control.set_widget_name(text);
        let current = *field(&mut self.settings.get());
        control.set_value(current as f64);
        let value = ui::label(&format!("{current} {unit}"), "value");
        value.set_width_chars(8);
        value.set_xalign(1.);
        row.add(&name);
        row.pack_start(&control, true, true, 0);
        row.add(&value);
        control.connect_value_changed(
            glib::clone!(@weak self as panel,@weak value => move |scale| {
                let v = scale.value().round() as i32;
                value.set_text(&format!("{v} {unit}"));
                panel.edit(|p| *field(p)=v);
            }),
        );
        row
    }
}

fn note(text: &str) -> gtk::Label {
    let label = ui::label(text, "footnote");
    label.set_line_wrap(true);
    label.set_max_width_chars(62);
    label
}

fn choices(
    name: &str,
    labels: &[&str],
    selected: usize,
    changed: impl Fn(usize) + 'static,
) -> gtk::Box {
    let row = ui::hbox(8);
    row.style_context().add_class("choice-row");
    let group = ui::hbox(2);
    group.style_context().add_class("choices");
    group.set_homogeneous(true);
    if name.is_empty() {
        row.pack_start(&group, true, true, 0);
    } else {
        group.set_width_request(300);
        row.pack_start(&ui::label(name, "choice-row"), true, true, 0);
        row.add(&group);
    }
    let changed = Rc::new(changed);
    let mut first: Option<gtk::RadioButton> = None;
    for (i, label) in labels.iter().enumerate() {
        let item = gtk::RadioButton::with_label(label);
        if let Some(leader) = &first {
            item.join_group(Some(leader));
        } else {
            first = Some(item.clone());
        }
        item.set_mode(false);
        item.set_active(i == selected);
        let callback = changed.clone();
        item.connect_toggled(move |button| {
            if button.is_active() {
                callback(i);
            }
        });
        group.add(&item);
    }
    row
}
