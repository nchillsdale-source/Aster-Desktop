//! This page changes retention only for the active workspace. A toggle
//! never grants file access, approves work or changes saved AI results.
use super::*;
use crate::{agents::activity::Retention, locale::tr, ui::preferences};

impl Center {
    pub(crate) fn activity_settings(self: &Rc<Self>, project: &Project) -> gtk::Widget {
        let page = ui::vbox(12);
        page.style_context().add_class("activity-preferences");
        let id = project.id;
        let head = ui::hbox(10);
        let title = ui::vbox(4);
        title.add(&ui::short(&project.name, "pref-title", 24));
        title.add(&ui::paragraph(tr("Only the two preferences below are saved. Activity and undo copies expire when Aster closes."), "pref-help"));
        head.pack_start(&title, true, true, 0);
        let open = ui::button(tr("View Activity"), "secondary");
        open.set_widget_name("activity-open");
        open.set_valign(gtk::Align::Center);
        open.connect_clicked(glib::clone!(@weak self as center => move |button| {
            if let Some(shell) = center.shell.upgrade().filter(|s| active_button(s, id, button)) {
                shell.show_agent_activity();
            }
        }));
        head.add(&open);
        page.add(&head);
        page.add(&self.retention_card(id, Retention::Approvals));
        page.add(&self.retention_card(id, Retention::Copies));
        page.upcast()
    }

    fn retention_card(self: &Rc<Self>, id: u64, kind: Retention) -> gtk::Box {
        let (name, title, help, erase, done) = match kind {
            Retention::Approvals => (
                "history",
                "Remember Approvals",
                "Keep the last 32 action names, sources, times and outcomes. Turning this off clears this list. Saved conversations and running work are separate.",
                "Clear History",
                "Activity history cleared.",
            ),
            Retention::Copies => (
                "undo",
                "Keep Undo Copies",
                "Keep previous and edited text for up to four files. Turning this off clears the copies. Only unchanged files can be restored after review.",
                "Clear Copies",
                "Undo copies cleared. Project files are unchanged.",
            ),
        };

        let (title, help, erase, done) = (tr(title), tr(help), tr(erase), tr(done));
        let card = preferences::group("");
        let toggle = gtk::CheckButton::with_label(title);
        toggle.set_widget_name(&format!("activity-{name}"));
        toggle.style_context().add_class("pref-check");
        toggle.set_active(self.journal(id).borrow().prefs.enabled(kind));
        if let Some(a) = toggle.accessible() {
            a.set_name(title);
            a.set_description(help);
        }
        card.add(&toggle);
        card.add(&ui::paragraph(help, "pref-help"));

        // An inline second step makes erasure explicit without creating a
        // modal window behind the shell or taking focus across workspaces.
        let controls = gtk::Stack::new();
        controls.set_halign(gtk::Align::Start);
        let ask = ui::button(&format!("{erase}…"), "secondary");
        ask.set_widget_name(&format!("activity-clear-{name}"));
        ask.set_halign(gtk::Align::Start);
        controls.add_named(&ask, "idle");
        let buttons = ui::hbox(8);
        let cancel = ui::button(tr("Cancel"), "secondary");
        let confirm = ui::button(erase, "danger");
        confirm.set_widget_name(&format!("activity-confirm-{name}"));
        buttons.add(&cancel);
        buttons.add(&confirm);
        controls.add_named(&buttons, "confirm");
        controls.set_sensitive(toggle.is_active());
        card.add(&controls);
        let notice = ui::paragraph("", "pref-value");
        notice.set_widget_name(&format!("activity-{name}-notice"));
        notice.set_no_show_all(true);
        if let Some(a) = notice.accessible() {
            a.set_role(gtk::atk::Role::Statusbar);
        }
        card.add(&notice);

        toggle.connect_toggled(glib::clone!(@weak self as center, @weak controls, @weak notice => move |button| {
            if !button.is_mapped() || !center.shell.upgrade().is_some_and(|s| s.project().id == id) {
                return;
            }
            let enabled = button.is_active();
            if center.journal(id).borrow().prefs.enabled(kind) == enabled {
                return;
            }
            if !center.shell.upgrade().is_some_and(|s| active_button(&s, id, button)) {
                // A check button toggles before delivering the signal.
                // Restore the real preference without clearing any copies.
                button.set_active(!enabled);
                return;
            }
            if center.retain_activity(id, kind, enabled).is_err() {
                button.set_active(!enabled);
                notice.set_text(tr("Could not save the change. Your previous choice still applies."));
            } else {
                controls.set_visible_child_name("idle");
                controls.set_sensitive(enabled);
                notice.set_text(if enabled { tr("Enabled for new actions.") } else { done });
            }
            notice.show();
        }));
        ask.connect_clicked(
            glib::clone!(@weak self as center, @weak controls, @weak cancel, @weak notice => move |button| {
                if center.shell.upgrade().is_some_and(|s| active_button(&s, id, button)) {
                    notice.hide();
                    controls.set_visible_child_name("confirm");
                    cancel.grab_focus();
                }
            }),
        );
        cancel.connect_clicked(
            glib::clone!(@weak self as center, @weak controls, @weak ask => move |button| {
                if !center.shell.upgrade().is_some_and(|s| active_button(&s, id, button)) {
                    return;
                }
                controls.set_visible_child_name("idle");
                ask.grab_focus();
            }),
        );
        confirm.connect_clicked(glib::clone!(@weak self as center, @weak controls, @weak ask, @weak notice => move |button| {
            if !center.shell.upgrade().is_some_and(|s| active_button(&s, id, button)) {
                return;
            }
            center.erase_activity(id, kind);
            controls.set_visible_child_name("idle");
            notice.set_text(done);
            notice.show();
            ask.grab_focus();
        }));
        card
    }
}
