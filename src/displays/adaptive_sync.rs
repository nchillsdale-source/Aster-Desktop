//! Adaptive Sync is a per-display policy. The live snapshot, not the
//! connector type or nominal refresh rate, determines which choices exist.
use super::{
    layout::{AdaptiveSync, Choice, Output, SyncSupport},
    on_selection, ui, Page, Scope,
};
use crate::locale::tr;
use gtk::prelude::*;
use std::rc::Rc;

impl AdaptiveSync {
    pub(super) fn label(self) -> &'static str {
        tr(match self {
            Self::Off => "Off",
            Self::Automatic => "Automatic",
            Self::On => "On",
        })
    }
}

impl Page {
    pub(super) fn sync_row(self: &Rc<Self>, output: &Output, draft: Choice) -> gtk::Box {
        let row = ui::hbox(12);
        let title = tr("Adaptive Sync (VRR)");
        let labels = ui::vbox(4);
        labels.add(&ui::paragraph(title, "pref-title"));
        let policies = output.sync_options();
        let hint = tr(if self.scope != Some(Scope::Login) {
            "Variable refresh rate is available on supported displays in an Aster login."
        } else if !output.current.on {
            "Apply and confirm this display first to check its variable refresh options."
        } else if output.sync_support == SyncSupport::Unsupported {
            "This display and connection report no variable refresh support."
        } else if policies.is_empty() {
            "Aster could not verify the current Adaptive Sync options."
        } else if draft.sync == Some(AdaptiveSync::On) {
            if policies.contains(&AdaptiveSync::Automatic) {
                "On uses VRR across the desktop. If you see flicker or static, press Esc during the preview and try Automatic or Off."
            } else {
                "This display requires a mode change for VRR. If you see flicker or static, press Esc during the preview and choose Off."
            }
        } else if output.sync_support == SyncSupport::RequiresModeset {
            "On requests a variable refresh rate. This connection requires a mode change, so Automatic is unavailable."
        } else {
            "Automatic uses variable refresh for full-screen apps. On requests it across the desktop."
        });
        let help = ui::paragraph(hint, "pref-help");
        help.set_widget_name("display-adaptive-sync-info");
        labels.add(&help);
        row.pack_start(&labels, true, true, 0);

        if self.scope == Some(Scope::Login) && !policies.is_empty() {
            let combo = gtk::ComboBoxText::new();
            combo.set_widget_name("display-adaptive-sync");
            combo.set_valign(gtk::Align::Center);
            combo.set_height_request(44);
            if let Some(a) = combo.accessible() {
                a.set_name(title);
                a.set_description(hint);
            }
            for policy in policies {
                combo.append_text(policy.label());
            }
            combo.set_active(
                policies
                    .iter()
                    .position(|&p| Some(p) == draft.sync)
                    .map(|i| i as u32),
            );
            on_selection(
                &combo,
                glib::clone!(@weak self as page => move |c| {
                    if let Some(&policy) = c.active().and_then(|i| policies.get(i as usize)) {
                        page.change(|d| d.choices[d.selected].sync = Some(policy));
                    }
                }),
            );
            row.add(&combo);
        }
        row
    }
}
