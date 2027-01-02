//! Device-local defaults only. Log access, process names, screenshot
//! choices, report contents and consent are never profile settings.
use super::*;
use crate::config;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    pub displays: bool,
    pub hardware: bool,
    pub minutes: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            displays: true,
            hardware: false,
            minutes: 15,
        }
    }
}

impl Settings {
    pub fn current() -> Self {
        let mut value: Settings = config::load("support");
        value.minutes = logs::range(value.minutes);
        value
    }
}

pub(super) fn range(id: &str, minutes: u8) -> gtk::ComboBoxText {
    let combo = gtk::ComboBoxText::new();
    combo.set_widget_name(id);
    ui::accessible_name(&combo, tr("Recent messages"));
    for value in logs::RANGES {
        let label = tr("Last {n} min").replace("{n}", &value.to_string());
        combo.append(Some(&value.to_string()), &label);
    }
    combo.set_active_id(Some(&logs::range(minutes).to_string()));
    combo.set_height_request(44);
    ui::preferences::scroll_page_first(&combo);
    combo
}

pub(super) fn chosen_range(combo: &gtk::ComboBoxText) -> u8 {
    combo
        .active_id()
        .and_then(|id| id.parse().ok())
        .map_or(15, logs::range)
}

pub(crate) fn preferences(open: impl Fn(Mode) + 'static) -> gtk::Widget {
    let page = ui::vbox(12);
    page.set_widget_name("support-preferences");
    let open = Rc::new(open);
    for (mode, id, caption) in [
        (Mode::Bug, "support-open-bug", "Ctrl+Alt+B opens a private report. Choose what to include, then review and redact before sharing."),
        (Mode::Explain, "support-open-explain", "Start with a question or selected evidence. You decide whether to ask a local model."),
    ] {
        let card = ui::preferences::group("");
        let launch = action(id, mode.title(), false);
        launch.connect_clicked(glib::clone!(@strong open => move |button| {
            if button.is_mapped() && button.is_sensitive() { open(mode); }
        }));
        card.add(&launch);
        card.add(&ui::paragraph(tr(caption), "pref-help"));
        page.add(&card);
    }
    let defaults = ui::preferences::group("");
    defaults.add(&ui::paragraph(tr("New drafts"), "pref-title"));
    defaults.add(&note("These choices only preselect sources. Aster reads them when you prepare a draft. Logs and screenshots always start off."));
    let settings = Settings::current();
    let displays = check(
        "support-default-displays",
        "Displays and graphics",
        settings.displays,
    );
    let hardware = check(
        "support-default-hardware",
        "Hardware readings",
        settings.hardware,
    );
    defaults.add(&displays);
    defaults.add(&hardware);
    let minutes = range("support-default-range", settings.minutes);
    let controls = row();
    let caption = ui::paragraph(tr("Recent messages"), "pref-caption");
    caption.set_mnemonic_widget(Some(&minutes));
    controls.pack_start(&caption, true, true, 0);
    controls.add(&minutes);
    defaults.add(&controls);
    let status = field::status("support-default-status");
    defaults.add(&status);
    let busy = Rc::new(Cell::new(false));
    let save = Rc::new(
        glib::clone!(@weak displays, @weak hardware, @weak minutes, @weak status, @strong busy => move || {
            if !displays.is_mapped() || busy.replace(true) { return; }
            let value = Settings {
                displays: displays.is_active(),
                hardware: hardware.is_active(),
                minutes: chosen_range(&minutes),
            };
            if config::save("support", &value).is_err() {
                status.set_text(tr("Could not save these defaults. Check the profile folder."));
                status.show();
                let prior = Settings::current();
                displays.set_active(prior.displays);
                hardware.set_active(prior.hardware);
                minutes.set_active_id(Some(&prior.minutes.to_string()));
            } else {
                status.hide();
            }
            busy.set(false);
        }),
    );
    for button in [displays, hardware] {
        button.connect_toggled(glib::clone!(@strong save => move |_| save()));
    }
    minutes.connect_changed(move |_| save());
    page.add(&defaults);
    ui::scroll(&page).upcast()
}

#[cfg(test)]
#[test]
fn preferences_cannot_silently_add_logs_images_or_history() {
    let value = serde_json::to_value(Settings::default()).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"displays":true,"hardware":false,"minutes":15})
    );
    assert!(serde_json::from_str::<Settings>(r#"{"logs":true}"#).is_err());
    assert!(serde_json::from_str::<Settings>(r#"{"process":"sample"}"#).is_err());
}
