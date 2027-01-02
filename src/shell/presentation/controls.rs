use super::super::{settings::toggle, Shell};
use crate::{locale::tr, ui, ui::preferences::group};
use gtk::prelude::*;
use std::rc::Rc;

impl Shell {
    pub(in crate::shell) fn presentation_panel(self: &Rc<Self>) -> gtk::Widget {
        let page = ui::vbox(12);
        let controls = group(tr("While presenting"));
        let (mode, _) = toggle(
            "presentation-mode",
            "Presentation Mode",
            "Ctrl+Alt+H · Hide private details until you end the presentation or sign out.",
        );
        controls.add(&mode);
        let status = ui::paragraph("", "pref-value");
        status.set_widget_name("presentation-status");
        if let Some(info) = status.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        controls.add(&status);
        page.add(&controls);

        let note = group(tr("Before you share"));
        note.add(&ui::paragraph(
            tr("Your wallpaper, apps and their pop-ups stay visible. Check every display. Stop sharing before turning this off."),
            "pref-help",
        ));
        page.add(&note);

        let privacy = group(tr("What Aster hides"));
        for line in [
            "Desktop widgets, clipboard previews, calendar entries and notification banners. New notifications still reach the inbox silently.",
            "Project names and taskbar previews. The taskbar and Overview hide window titles. Aster covers private tools and Settings pages.",
            "Your clipboard history, Do Not Disturb and Gaming Mode preferences stay as you set them.",
        ] {
            privacy.add(&ui::paragraph(tr(line), "pref-help"));
        }
        page.add(&privacy);

        mode.connect_toggled(glib::clone!(@weak self as shell => move |button| {
            if button.is_mapped() && button.is_sensitive() && button.is_active() != shell.presenting() {
                shell.set_presentation_mode(button.is_active());
            }
        }));
        // On compact layouts there are paragraphs beyond the only form
        // control. Give the overflow a keyboard target for paging through them.
        page.set_margin_end(10);
        let scroll = ui::scroll(&page);
        scroll.set_widget_name("presentation-info");
        ui::accessible_name(&scroll, tr("Presentation Mode"));
        scroll
            .vadjustment()
            .connect_changed(glib::clone!(@weak scroll => move |adjustment| {
                scroll.set_can_focus(adjustment.upper() > adjustment.page_size() + 1.);
            }));
        ui::preferences::on_search(
            &scroll,
            glib::clone!(@weak mode => move |_| {
                if mode.is_mapped() { mode.grab_focus(); }
            }),
        );
        self.presentation.editors.observe(
            &page,
            glib::clone!(@weak self as shell => move || {
                mode.set_active(shell.presenting());
                status.set_text(tr(match (shell.presenting(), shell.presentation.warning.get()) {
                    (true, true) => "Presenting now. Check the mode again if Aster restarts.",
                    (false, true) => "Presentation Mode off. Check again if Aster restarts.",
                    (true, false) => "On · End the presentation here or on the taskbar or Dock.",
                    (false, false) => "Off · Your usual desktop is visible.",
                }));
            }),
        );
        scroll.upcast()
    }

    pub(in crate::shell) fn presentation_guard(self: &Rc<Self>) -> gtk::Box {
        let page = ui::vbox(8);
        page.set_widget_name("presentation-cover");
        let card = group(tr("Hidden during presentation"));
        card.set_valign(gtk::Align::Center);
        card.add(&ui::paragraph(
            tr("Stop sharing first. Ending Presentation Mode shows private details again."),
            "pref-help",
        ));
        let end = ui::button(tr("End Presentation Mode"), "secondary");
        end.set_height_request(44);
        end.set_widget_name("presentation-uncover");
        end.set_halign(gtk::Align::Start);
        end.connect_clicked(glib::clone!(@weak self as shell => move |button| {
            if button.is_mapped() && button.is_sensitive() { shell.set_presentation_mode(false); }
        }));
        card.add(&end);
        page.pack_start(&ui::scroll(&card), true, true, 0);
        page
    }
}
