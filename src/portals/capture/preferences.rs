//! Defaults for each new Print dialog. One-off choices in the dialog
//! never change the saved preferences or store window titles.
use super::*;
use crate::{config, ui::preferences::group};
use recording::{Options, Quality};
use serde::{Deserialize, Serialize};

pub(super) const DELAYS: [u32; 4] = [0, 3, 5, 10];
const QUALITIES: [(Quality, &str); 3] = [
    (Quality::SmallerFile, "Smaller file"),
    (Quality::Balanced, "Balanced"),
    (Quality::HighDetail, "High detail"),
];

#[derive(Clone, Copy, PartialEq, Debug, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub delay: u32,
    // Keep the existing top-level fps key when loading older profiles.
    #[serde(flatten)]
    pub video: Options,
    pub studio: recording::Studio,
    pub snapshot_cursor: bool,
    pub video_cursor: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            delay: 0,
            video: Options::default(),
            studio: recording::Studio::default(),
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
        self.video = self.video.normalized();
        self.studio = self.studio.normalized();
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
    ui::preferences::scroll_page_first(&combo);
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

/// Both entry points use exactly the same labels, choices and value mapping.
/// Only the Settings form connects these controls to a persistent save.
pub(super) struct VideoControls {
    pub quality: gtk::ComboBoxText,
    pub scale: gtk::ComboBoxText,
    pub rate: gtk::ComboBoxText,
}

impl VideoControls {
    pub fn new(options: Options) -> Self {
        let combo = |id: &str, name: &str, help: &str| {
            let combo = gtk::ComboBoxText::new();
            combo.set_widget_name(id);
            ui::accessible_name(&combo, tr(name));
            ui::preferences::scroll_page_first(&combo);
            combo.set_tooltip_text(Some(tr(help)));
            combo
        };
        let quality = combo(
            "capture-quality",
            "Recording Quality",
            "Higher detail keeps text sharper and uses more space.",
        );
        for (_, label) in QUALITIES {
            quality.append_text(tr(label));
        }
        let scale = combo(
            "capture-scale",
            "Recording Scale",
            "100% keeps the original size. Lower values reduce both width and height.",
        );
        for percent in Options::SCALES {
            scale.append_text(&format!("{percent}%"));
        }
        let rate = combo(
            "capture-fps",
            "Recording Frame Rate",
            "Maximum frames per second. Higher rates can make motion smoother but use more CPU.",
        );
        for fps in Options::RATES {
            rate.append_text(&format!("{fps} fps"));
        }
        let controls = Self {
            quality,
            scale,
            rate,
        };
        controls.set(options);
        controls
    }

    fn set(&self, options: Options) {
        self.quality.set_active(
            QUALITIES
                .iter()
                .position(|(q, _)| *q == options.quality)
                .map(|i| i as u32),
        );
        self.scale.set_active(
            Options::SCALES
                .iter()
                .position(|s| *s == options.scale)
                .map(|i| i as u32),
        );
        self.rate.set_active(
            Options::RATES
                .iter()
                .position(|n| *n == options.fps)
                .map(|i| i as u32),
        );
    }

    pub fn selected(&self) -> Option<Options> {
        Some(Options {
            quality: QUALITIES.get(self.quality.active()? as usize)?.0,
            scale: *Options::SCALES.get(self.scale.active()? as usize)?,
            fps: *Options::RATES.get(self.rate.active()? as usize)?,
        })
    }
}

struct Form {
    saved: Cell<Preferences>,
    sync: Cell<bool>,
    delay: gtk::ComboBoxText,
    recording: VideoControls,
    studio: studio::Controls,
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
        let Some(video) = self.recording.selected() else {
            return;
        };
        let Some(studio) = self.studio.selected() else {
            return;
        };
        let next = Preferences {
            studio,
            delay: DELAYS[delay as usize],
            video,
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
            self.recording.set(old.video);
            self.studio.set(old.studio);
            self.mouse.set_active(old.snapshot_cursor);
            self.video.set_active(old.video_cursor);
            self.sync.set(false);
            self.error.show();
        }
    }
}

/// Return the live capture actions separately. A user who disables capture
/// can still edit a saved recording or change the defaults for next time.
pub(in crate::portals) fn settings(
    launch: Option<Box<dyn Fn(Mode)>>,
) -> (gtk::Box, Vec<gtk::Button>) {
    let body = ui::vbox(14);
    let mut live = Vec::new();
    let card = group(tr("Aster Studio"));
    card.set_widget_name("capture-preferences");
    card.add(&ui::paragraph(tr("Press Print to take a screenshot, record video or float a live view. Highlight, redact or extract text in screenshot review."),"pref-help"));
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
            live.push(action);
        }
    }
    card.add(&ui::paragraph(tr("Picture-in-Picture keeps a window or area in view without saving it. Move it by dragging or with the arrow keys. Press Print again to close it."),"pref-help"));

    card.add(&studio::editor());
    let prefs = Preferences::load();
    let recording = VideoControls::new(prefs.video);
    let delay = delay_combo(prefs.delay);
    let widths = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    for (label, combo) in [
        ("Capture Delay", &delay),
        ("Recording Quality", &recording.quality),
        ("Recording Scale", &recording.scale),
        ("Recording Frame Rate", &recording.rate),
    ] {
        let row = ui::hbox(12);
        let label = ui::paragraph(tr(label), "pref-value");
        label.set_mnemonic_widget(Some(combo));
        widths.add_widget(combo);
        row.pack_start(&label, true, true, 0);
        row.add(combo);
        card.add(&row);
    }
    card.add(&ui::paragraph(tr("These defaults apply the next time you open Screen Capture. Choose High detail for small text or Smaller file to save space. At 100%, recordings keep their original dimensions."),"pref-help"));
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
    card.add(&ui::paragraph(tr("Audio and replay are off by default. Press Print or use the panel to stop. Recordings go to Videos → Screencasts."),"pref-help"));
    body.add(&card);
    let studio = studio::Controls::new(prefs.studio);
    studio.body.add(&ui::paragraph(tr("These options apply the next time you open Studio. Review audio and replay before starting."),"pref-help"));
    body.add(&studio.body);
    let error = ui::paragraph(
        tr("Could not save capture settings. Previous values restored."),
        "pref-help",
    );
    error.set_no_show_all(true);
    body.add(&error);
    body.add(&crate::lumen::screenshot_preferences());
    let form = Rc::new(Form {
        saved: Cell::new(prefs),
        sync: Cell::default(),
        delay,
        recording,
        studio,
        mouse,
        video,
        error,
    });
    for combo in [
        &form.delay,
        &form.recording.quality,
        &form.recording.scale,
        &form.recording.rate,
        &form.studio.replay,
    ] {
        combo.connect_changed(glib::clone!(@weak form => move |_|form.save()));
    }
    for toggle in [
        &form.mouse,
        &form.video,
        &form.studio.mic,
        &form.studio.desktop,
        &form.studio.hardware,
    ] {
        toggle.connect_toggled(glib::clone!(@weak form => move |_|form.save()));
    }
    body.connect_destroy(move |_| {
        let _ = &form;
    });
    (body, live)
}

#[test]
fn invalid_capture_settings_use_known_values() {
    let invalid: Preferences =
        serde_json::from_str(r#"{"delay":300,"fps":0,"quality":"unknown","scale":150}"#).unwrap();
    assert_eq!(invalid.normalized(), Preferences::default());
    let valid = Preferences {
        video: Options {
            fps: 24,
            ..Default::default()
        },
        delay: 5,
        ..Preferences::default()
    };
    assert_eq!(valid.normalized(), valid);
    let future: Preferences =
        serde_json::from_str(r#"{"delay":5,"fps":24,"quality":"future","scale":101}"#).unwrap();
    assert_eq!(future.normalized(), valid);
}

#[test]
fn capture_profiles_keep_legacy_rate_and_pointer_defaults() {
    let legacy: Preferences =
        serde_json::from_str(r#"{"delay":3,"fps":24,"snapshot_cursor":true,"video_cursor":false}"#)
            .unwrap();
    assert_eq!(
        legacy.video,
        Options {
            fps: 24,
            ..Default::default()
        }
    );
    assert_eq!(legacy.delay, 3);
    assert_eq!(legacy.studio, recording::Studio::default());
    assert!(legacy.snapshot_cursor && !legacy.video_cursor);
    for (quality, _) in QUALITIES {
        let video = Options {
            fps: 60,
            scale: 75,
            quality,
        };
        let prefs = Preferences { video, ..legacy };
        let json = serde_json::to_value(prefs).unwrap();
        assert_eq!(json["fps"], 60);
        assert_eq!(json["scale"], 75);
        assert_eq!(
            serde_json::from_value::<Preferences>(json)
                .unwrap()
                .normalized(),
            prefs
        );
    }
}

#[test]
fn studio_defaults_are_silent_and_replay_is_bounded() {
    let mut prefs = Preferences::default();
    assert!(!prefs.studio.audio() && !prefs.studio.hardware && !prefs.studio.replay());
    for duration in recording::Studio::LENGTHS {
        prefs.studio = recording::Studio {
            microphone: true,
            desktop_audio: true,
            hardware: true,
            replay_seconds: duration,
        };
        let json = serde_json::to_value(prefs).unwrap();
        assert_eq!(json["studio"]["replay_seconds"], duration);
        let stored: Preferences = serde_json::from_value(json).unwrap();
        assert_eq!(stored.normalized(), prefs);
    }
    let invalid: Preferences =
        serde_json::from_str(r#"{"studio":{"replay_seconds":1000}}"#).unwrap();
    assert_eq!(invalid.normalized().studio, recording::Studio::default());
    assert!(serde_json::from_str::<Preferences>(r#"{"studio":{"microphone":"true"}}"#).is_err());
}
