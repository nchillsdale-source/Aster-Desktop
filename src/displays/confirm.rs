//! Keep Settings in place behind a compact confirmation dialog.
//! The guard owns the trial. A response belongs to one dialog and serial.
use super::{guard, ui, Page, Request};
use crate::locale::tr;
use glib::clone;
use gtk::prelude::*;
use std::{rc::Rc, time::Duration};

impl Page {
    pub(super) fn dismiss_prompt(&self) {
        if let Some(prompt) = self.prompt.take() {
            // Drop ownership before GTK's asynchronous delete event. Its
            // handler must not send Revert after a Keep or a timeout.
            prompt.set_sensitive(false);
            // End the modal grab and unmap the calibration surface before
            // another prompt can take over this window group.
            prompt.hide();
            prompt.close();
        }
    }

    pub(super) fn confirm(self: &Rc<Self>, deadline: i64, previous: Option<&super::Layout>) {
        // If GTK was blocked throughout the trial, the helper is already
        // restoring the layout. Do not briefly show an expired prompt.
        if deadline <= glib::monotonic_time() {
            return;
        }
        let Some(parent) = self
            .root
            .upgrade()
            .filter(|root| root.is_mapped())
            .and_then(|root| root.toplevel()?.downcast::<gtk::Window>().ok())
        else {
            self.disconnect();
            return;
        };
        let draft = self.draft.borrow();
        let Some(d) = draft.as_ref() else {
            return;
        };
        let serial = d.layout.serial;
        let active = d
            .layout
            .outputs
            .get(d.selected)
            .filter(|o| o.current.on)
            .or_else(|| d.layout.outputs.iter().find(|o| o.current.on));
        let reference = active.and_then(|o| {
            o.current
                .picture
                .filter(|p| p.hdr)
                .map(|p| (o.name.clone(), p))
        });
        let detail = active
            .map(|o| {
                let mut text = format!(
                    "{}  ·  {}  ·  {}  ·  {}%",
                    o.name,
                    o.current.mode.resolution(),
                    o.current.mode.rate(),
                    f64::from(o.current.scale) / 10.
                );
                if let Some(policy) = o.current.sync.filter(|_| !o.sync_options().is_empty()) {
                    text.push_str(&format!("  ·  VRR {}", policy.label()));
                }
                if let Some(p) = o.current.picture.filter(|_| o.picture_caps != 0) {
                    let old = previous
                        .and_then(|l| l.outputs.iter().find(|before| before.id == o.id))
                        .and_then(|before| before.current.picture);
                    if p.hdr {
                        text.push_str(&format!(
                            "\nHDR {} nits  ·  {} {} nits",
                            p.peak,
                            tr("SDR white"),
                            p.paper_white
                        ));
                    } else if p.profile != 0 {
                        text.push_str(&format!("\n{}", super::color::profile_label(p)));
                    }
                    if p.brightness != 100 || old.is_some_and(|before| before.brightness != 100) {
                        text.push_str(&format!("  ·  {} {}%", tr("Brightness"), p.brightness));
                    }
                    if let Some(old) = old {
                        let mut edits = Vec::new();
                        if old.x11_system != p.x11_system {
                            edits.push(format!(
                                "{}  ·  {}",
                                tr("X11 scaling"),
                                super::color::x11_label(p.x11_system)
                            ));
                        }
                        for (key, before, now) in [
                            ("Prefer color accuracy", old.accurate, p.accurate),
                            ("Fullscreen tearing", old.tearing, p.tearing),
                        ] {
                            if before != now {
                                edits.push(format!(
                                    "{}  {}",
                                    tr(key),
                                    tr(if now { "On" } else { "Off" })
                                ));
                            }
                        }
                        if old.intensity != p.intensity {
                            edits.push(format!("{} {}%", tr("sRGB color intensity"), p.intensity));
                        }
                        if old.hdr && !p.hdr {
                            edits.push(format!("HDR {}", tr("Off")));
                        }
                        if !edits.is_empty() {
                            text.push('\n');
                            text.push_str(&edits.join("  ·  "));
                        }
                    }
                }
                text
            })
            .unwrap_or_default();
        drop(draft);

        // GTK's default group also owns the taskbar and unrelated tools.
        // Restrict the modal grab to this Settings window and its children.
        if !parent.has_group() {
            gtk::WindowGroup::new().add_window(&parent);
        }
        let title = tr("Keep display changes?");
        let dialog = gtk::Window::builder()
            .title(title)
            .transient_for(&parent)
            .destroy_with_parent(true)
            .type_hint(gdk::WindowTypeHint::Dialog)
            .window_position(gtk::WindowPosition::CenterOnParent)
            .modal(true)
            .resizable(false)
            .skip_taskbar_hint(true)
            .default_width(if reference.is_some() { 554 } else { 416 })
            .build();
        dialog.set_widget_name("display-confirm");
        dialog.style_context().add_class("display-confirm");
        let chrome = ui::hbox(0);
        chrome.set_no_show_all(true);
        dialog.set_titlebar(Some(&chrome));
        if let Some(a) = dialog.accessible() {
            a.set_role(gtk::atk::Role::Dialog);
            a.set_name(title);
            a.set_description(&detail);
        }
        let body = ui::vbox(if reference.is_some() { 10 } else { 18 });
        body.style_context().add_class("display-confirm-body");
        if reference.is_some() {
            body.style_context().add_class("display-hdr");
        }
        let heading = ui::hbox(14);
        heading.add(&ui::icon("aster-displays", 38));
        let summary = ui::vbox(5);
        summary.add(&ui::paragraph(title, "display-confirm-title"));
        let mode = ui::paragraph(&detail, "pref-value");
        mode.set_widget_name("display-preview-mode");
        mode.set_max_width_chars(if reference.is_some() { 46 } else { 34 });
        summary.add(&mode);
        heading.pack_start(&summary, true, true, 0);
        body.add(&heading);
        if let Some((name, picture)) = reference {
            body.add(&super::calibration::strip(&dialog, &name, picture));
        }
        let countdown = ui::vbox(8);
        let label = ui::paragraph("", "pref-help");
        label.set_widget_name("display-timer");
        countdown.add(&label);
        let bar = gtk::ProgressBar::new();
        ui::accessible_name(&bar, tr("Time left to confirm"));
        countdown.add(&bar);
        body.add(&countdown);

        let actions = ui::hbox(12);
        actions.set_homogeneous(true);
        let revert = ui::button(tr("Revert"), "secondary");
        revert.set_widget_name("display-revert");
        let keep = ui::button(tr("Keep Changes"), "primary");
        keep.set_widget_name("display-keep");
        for (button, save) in [(&revert, false), (&keep, true)] {
            button.connect_clicked(clone!(@weak self as page, @weak dialog => move |b| {
                if b.is_mapped() && b.is_sensitive() && page.prompt.borrow().as_ref() == Some(&dialog) {
                    page.request(if save { Request::Keep(serial) } else { Request::Revert });
                }
            }));
            actions.add(button);
        }
        body.add(&actions);
        dialog.add(&body);
        dialog.connect_key_press_event(|window, key| {
            if key.keyval() == gdk::keys::constants::Escape {
                window.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.connect_delete_event(clone!(@weak self as page => @default-return glib::Propagation::Proceed, move |window, _| {
            if page.prompt.borrow().as_ref() == Some(window) {
                page.prompt.take();
                page.request(Request::Revert);
            }
            glib::Propagation::Proceed
        }));

        // Only a visual countdown. Never restart the helper's deadline.
        let tick = move |label: &gtk::Label, bar: &gtk::ProgressBar, keep: &gtk::Button| {
            let remaining_us = deadline.saturating_sub(glib::monotonic_time()).max(0) as u64;
            let left = remaining_us.div_ceil(1_000_000);
            let text = match left {
                0 => tr("Reverting…").to_owned(),
                1 => tr("Reverting in 1 second").to_owned(),
                _ => tr("Reverting in {seconds} seconds").replace("{seconds}", &left.to_string()),
            };
            label.set_text(&text);
            bar.set_fraction(left as f64 / guard::SECONDS as f64);
            if left == 0 {
                keep.set_sensitive(false);
            }
        };
        tick(&label, &bar, &keep);
        self.prompt.replace(Some(dialog.clone()));
        dialog.show_all();
        revert.grab_focus();
        glib::timeout_add_local(
            Duration::from_secs(1),
            clone!(@weak label, @weak bar, @weak keep => @default-return glib::ControlFlow::Break, move || {
                if !label.is_mapped() {return glib::ControlFlow::Break;}
                tick(&label, &bar, &keep);
                glib::ControlFlow::Continue
            }),
        );
    }
}
