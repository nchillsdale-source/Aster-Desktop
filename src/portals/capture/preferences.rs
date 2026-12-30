//! Defaults for each new Print dialog. One-off choices in the dialog
//! never change the saved preferences or store window titles.
use super::*;
use crate::{config, ui::preferences::group};
use serde::{Deserialize, Serialize};

pub(super) const DELAYS: [u32; 4] = [0, 3, 5, 10];
const RATES: [u32; 3] = [15, 24, 30];

#[derive(Clone, Copy, PartialEq, Debug, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub delay: u32,
    pub fps: u32,
    pub snapshot_cursor: bool,
    pub video_cursor: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            delay: 0,
            fps: 30,
            snapshot_cursor: false,
            video_cursor: true,
        }
    }
}

impl Preferences {
    fn normalized(mut self) -> Self {
        if !DELAYS.contains(&self.delay) {
            self.delay = 0;
        }
        if !RATES.contains(&self.fps) {
            self.fps = 30;
        }
        self
    }

    pub fn load() -> Self {
        config::load::<Self>("capture").normalized()
    }
}

pub(super) fn delay_combo(current: u32) -> gtk::ComboBoxText {
    let combo = gtk::ComboBoxText::new();
    combo.set_widget_name("capture-delay");
    ui::accessible_name(&combo, tr("Capture Delay"));
    for n in DELAYS {
        if n == 0 {
            combo.append_text(tr("None"));
        } else {
            combo.append_text(&format!("{n} s"));
        }
    }
    combo.set_active(DELAYS.iter().position(|n| *n == current).map(|i| i as u32));
    combo
}

struct Form {
    saved: Cell<Preferences>,
    sync: Cell<bool>,
    delay: gtk::ComboBoxText,
    rate: gtk::ComboBoxText,
    mouse: gtk::CheckButton,
    video: gtk::CheckButton,
    error: gtk::Label,
}

impl Form {
    fn save(&self) {
        if self.sync.get() {
            return;
        }
        let Some(delay) = self.delay.active() else {
            return;
        };
        let Some(rate) = self.rate.active() else {
            return;
        };
        let next = Preferences {
            delay: DELAYS[delay as usize],
            fps: RATES[rate as usize],
            snapshot_cursor: self.mouse.is_active(),
            video_cursor: self.video.is_active(),
        };
        if self.saved.get() == next {
            return;
        }
        if config::save("capture", &next).is_ok() {
            self.saved.set(next);
            self.error.hide();
        } else {
            self.sync.set(true);
            let old = self.saved.get();
            self.delay.set_active(
                DELAYS
                    .iter()
                    .position(|v| *v == old.delay)
                    .map(|i| i as u32),
            );
            self.rate
                .set_active(RATES.iter().position(|v| *v == old.fps).map(|i| i as u32));
            self.mouse.set_active(old.snapshot_cursor);
            self.video.set_active(old.video_cursor);
            self.sync.set(false);
            self.error.show();
        }
    }
}

pub(in crate::portals) fn settings(launch: Option<Box<dyn Fn(Mode)>>) -> gtk::Box {
    let card = group(tr("Screen Capture"));
    card.set_widget_name("capture-preferences");
    card.add(&ui::paragraph(tr("Press Print to take a screenshot, record a video or float a live view. You can mark up screenshots before saving."),"pref-help"));
    if let Some(launch) = launch {
        let launch = Rc::new(launch);
        let controls = ui::hbox(6);
        for (name, title, mode) in [
            ("capture-open-photo", "Screenshot", Mode::Photo),
            ("capture-open-video", "Record Video", Mode::Video),
            ("capture-open-picture", "Picture-in-Picture", Mode::Picture),
        ] {
            let action = ui::button(tr(title), "portal-action");
            action.set_widget_name(name);
            action.connect_clicked(glib::clone!(@strong launch => move |button| {
                if button.is_mapped() && button.is_sensitive() {launch(mode);}
            }));
            if mode == Mode::Picture {
                card.add(&controls);
                card.add(&action);
            } else {
                controls.add(&action);
            }
        }
    }
    card.add(&ui::paragraph(tr("Picture-in-Picture keeps a window or area in view without saving it. Move it by dragging or with the arrow keys. Press Print again to close it."),"pref-help"));

    let prefs = Preferences::load();
    let rate = gtk::ComboBoxText::new();
    rate.set_widget_name("capture-fps");
    ui::accessible_name(&rate, tr("Recording Frame Rate"));
    for n in RATES {
        rate.append_text(&format!("{n} fps"));
    }
    rate.set_active(RATES.iter().position(|n| *n == prefs.fps).map(|i| i as u32));
    let delay = delay_combo(prefs.delay);
    for (label, combo) in [("Capture Delay", &delay), ("Recording Frame Rate", &rate)] {
        let row = ui::hbox(12);
        row.pack_start(&ui::paragraph(tr(label), "pref-value"), true, true, 0);
        row.add(combo);
        card.add(&row);
    }
    let toggle = |name: &str, text: &str, active: bool| {
        let check = gtk::CheckButton::new();
        check.set_widget_name(name);
        ui::accessible_name(&check, tr(text));
        check.add(&ui::paragraph(tr(text), "pref-value"));
        check.set_active(active);
        card.add(&check);
        check
    };
    let mouse = toggle(
        "capture-screenshot-pointer",
        "Include pointer in screenshots",
        prefs.snapshot_cursor,
    );
    let video = toggle(
        "capture-record-pointer",
        "Include pointer in recordings",
        prefs.video_cursor,
    );
    card.add(&ui::paragraph(tr("Recordings are silent WebM files in Videos → Screencasts. Press Print again or use Stop in the panel to save the video."),"pref-help"));
    let error = ui::paragraph(
        tr("Could not save capture settings. Previous values restored."),
        "pref-help",
    );
    error.set_no_show_all(true);
    card.add(&error);
    let form = Rc::new(Form {
        saved: Cell::new(prefs),
        sync: Cell::default(),
        delay,
        rate,
        mouse,
        video,
        error,
    });
    for combo in [&form.delay, &form.rate] {
        combo.connect_changed(glib::clone!(@weak form => move |_|form.save()));
    }
    for toggle in [&form.mouse, &form.video] {
        toggle.connect_toggled(glib::clone!(@weak form => move |_|form.save()));
    }
    card.connect_destroy(move |_| {
        let _ = &form;
    });
    card
}

#[test]
fn invalid_capture_settings_use_known_values() {
    let invalid: Preferences = serde_json::from_str(r#"{"delay":300,"fps":0}"#).unwrap();
    assert_eq!(invalid.normalized(), Preferences::default());
    let valid = Preferences {
        fps: 24,
        delay: 5,
        ..Preferences::default()
    };
    assert_eq!(valid.normalized(), valid);
}
