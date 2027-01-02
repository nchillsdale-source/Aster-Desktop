//! The native Wayland tests operate only on the synthetic Rig. No device,
//! desktop, home directory or PulseAudio session is shared with the host.
use super::*;
use gtk::prelude::*;
use std::time::Instant;

#[track_caller]
fn until(ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "profile editor did not settle"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn settle() {
    let start = Instant::now();
    until(|| start.elapsed() > Duration::from_millis(170));
}

fn find(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    root.downcast_ref::<gtk::Container>()?
        .children()
        .iter()
        .find_map(|child| find(child, name))
}

struct Page {
    window: gtk::Window,
    service: Rc<AudioProfiles>,
    scroll: gtk::ScrolledWindow,
}

impl Page {
    fn new(job: Job, compact: bool, allowed: bool) -> Self {
        assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        gtk::init().unwrap();
        if compact {
            crate::config::save("language", &json!({"language":"spanish"})).unwrap();
            crate::locale::initialize();
            crate::config::save(
                "accessibility",
                &json!({"size":"larger","contrast":true,"reduce_motion":true}),
            )
            .unwrap();
        }
        crate::install_styles();
        let service = AudioProfiles::open(
            config::directory().join("audio-profiles.json"),
            allowed,
            job.session,
        );
        let widget = service.panel();
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.style_context().add_class("aster-settings");
        window.set_decorated(false);
        if compact {
            window.set_default_size(356, 442);
        } else {
            window.set_default_size(608, 678);
        }
        let scroll = crate::ui::scroll(&widget);
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        window.add(&scroll);
        window.show_all();
        let page = Self {
            window,
            service,
            scroll,
        };
        page.idle();
        page
    }

    fn idle(&self) {
        until(|| self.service.running.borrow().is_none());
        settle();
    }

    fn widget(&self, name: &str) -> gtk::Widget {
        find(self.window.upcast_ref(), &format!("audio-profiles-{name}")).unwrap()
    }

    fn button(&self, name: &str) -> gtk::Button {
        self.widget(name).downcast().unwrap()
    }

    fn click(&self, name: &str) {
        let button = self.button(name);
        assert!(button.is_mapped() && button.is_sensitive(), "{name}");
        button.grab_focus();
        button.clicked();
        self.idle();
    }

    fn level(&self) -> gtk::Scale {
        self.widget("level").downcast().unwrap()
    }
    fn combo(&self, name: &str) -> gtk::ComboBoxText {
        self.widget(name).downcast().unwrap()
    }
    fn check(&self) -> gtk::CheckButton {
        self.widget("automatic").downcast().unwrap()
    }
    fn text(&self, name: &str) -> String {
        self.widget(name)
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .to_string()
    }
    fn capture(&self, name: &str) {
        settle();
        crate::ui::capture_widget(&self.window, name);
    }

    fn reveal(&self, query: &str) {
        find(self.window.upcast_ref(), "audio-profiles")
            .unwrap()
            .action_group("settings-search")
            .unwrap()
            .activate_action("reveal", Some(&query.to_variant()));
        settle();
    }
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn audio_profiles_edit_save_and_restore() {
    let page = Page::new(fixture(), false, true);
    let rig = &page.service.session.fixture;
    assert_eq!(page.level().value(), 75.);
    assert_eq!(page.combo("app").active_text().as_deref(), Some("Music"));
    assert!(page.check().is_active());
    assert!(page
        .level()
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Music"));
    assert!(page
        .combo("output")
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Preferred output"));
    page.check().grab_focus();
    // Opening a search result can precede the first device snapshot.
    page.window.hide();
    page.window.show_all();
    assert!(page.service.data.borrow().is_none());
    page.reveal("app volume");
    page.idle();
    assert!(page.level().is_focus());
    page.check().grab_focus();
    assert!(page.window.child_focus(gtk::DirectionType::TabForward));
    assert!(page.button("refresh").is_focus());
    assert!(page.window.child_focus(gtk::DirectionType::TabForward));
    page.reveal("app volume");
    assert!(page.level().is_focus());
    page.reveal("headphones");
    let output = page.combo("output");
    assert!(output.is_focus() || output.focus_child().is_some());
    page.combo("output").set_active(Some(2));
    page.level().grab_focus();
    page.level().set_value(38.);
    rig.lock().unwrap().streams.push(stream(72, "Browser", 20));
    page.service.request(None);
    page.idle();
    assert!(page.level().is_focus());
    assert_eq!(page.level().value(), 38.);
    assert_eq!(
        page.combo("output").active_text().as_deref(),
        Some("Headphones")
    );
    assert!(!page.service.path.exists());
    assert!(rig.lock().unwrap().writes.is_empty());
    page.capture("audio-profiles-draft");
    page.click("save");
    assert!(page.text("live").contains("38%"));
    assert!(page.text("live").contains("Headphones"));
    assert!(page.button("apply").is_sensitive());
    assert!(page.button("forget").is_mapped());
    assert_eq!(
        Settings::load(&page.service.path).unwrap().profiles[0].level,
        38
    );
    assert_eq!(rig.lock().unwrap().writes.len(), 2);
    page.capture("audio-profiles-saved");

    // No profile is applied to the fallback speaker. A new output ID
    // that identifies the same device is restored outside Settings.
    page.window.hide();
    assert!(page.service.active());
    assert!(page.service.data.borrow().is_none());
    {
        let mut r = rig.lock().unwrap();
        r.sinks.as_mut().unwrap().pop();
        r.streams[0] = stream(41, "Music", 55);
        r.writes.clear();
    }
    page.service.request(None);
    page.idle();
    assert!(rig.lock().unwrap().writes.is_empty());
    rig.lock()
        .unwrap()
        .sinks
        .as_mut()
        .unwrap()
        .push(sink(72, "usb", "Headphones"));
    page.service.request(None);
    page.idle();
    assert_eq!(rig.lock().unwrap().streams[0]["sink"], 72);
    page.window.show_all();
    page.idle();
    let index = page
        .service
        .data
        .borrow()
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .apps
        .iter()
        .position(|a| a.name == "Music")
        .unwrap();
    page.combo("app").set_active(Some(index as u32));
    page.check().set_active(false);
    page.idle();
    rig.lock().unwrap().streams[0] = stream(88, "Music", 17);
    page.click("refresh");
    assert!(page.text("live").contains("17%"));
    page.click("apply");
    assert!(page.text("live").contains("38%"));
    let writes = rig.lock().unwrap().writes.len();
    page.click("forget");
    assert!(page.button("cancel").is_focus());
    page.capture("audio-profiles-confirm");
    page.click("cancel");
    assert!(page.button("forget").is_focus());
    page.click("forget");
    page.click("confirm");
    assert!(Settings::load(&page.service.path)
        .unwrap()
        .profiles
        .is_empty());
    assert_eq!(writes, rig.lock().unwrap().writes.len());
    page.window.hide();
    assert!(!page.service.active());
    let reads = rig.lock().unwrap().mixer_reads;
    page.button("refresh").clicked();
    settle();
    assert_eq!(reads, rig.lock().unwrap().mixer_reads);
    page.window.close();
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn audio_profiles_escape_and_presentation_preserve_the_draft() {
    let page = Page::new(fixture(), false, true);
    page.check().set_active(false);
    page.click("save");
    page.level().set_value(31.);
    page.combo("output").set_active(Some(2));
    assert!(crate::ui::picker::actions(&page.window).is_none());
    page.click("forget");
    let picker = crate::ui::picker::actions(&page.window).expect("shell Escape action");
    picker.activate_action("cancel", None);
    settle();
    assert!(page.window.is_mapped() && page.button("forget").is_focus());
    assert!(crate::ui::picker::actions(&page.window).is_none());
    // Presentation Mode cancels an inline confirmation, then hides the
    // detail area without destroying the existing editor.
    page.click("forget");
    crate::ui::picker::actions(&page.scroll)
        .unwrap()
        .activate_action("cancel", None);
    page.scroll.hide();
    page.idle();
    assert!(!page.service.active());
    assert!(crate::ui::picker::actions(&page.window).is_none());
    page.scroll.show();
    page.idle();
    assert!(!page.button("confirm").is_mapped());
    assert!(page.button("save").is_sensitive());
    assert_eq!(page.level().value(), 31.);
    assert_eq!(
        page.combo("output").active_text().as_deref(),
        Some("Headphones")
    );
    assert_eq!(
        Settings::load(&page.service.path).unwrap().profiles[0].level,
        75
    );
    assert!(page
        .service
        .session
        .fixture
        .lock()
        .unwrap()
        .writes
        .is_empty());
    page.window.close();
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn audio_profiles_compact_spanish() {
    let job = fixture();
    {
        let mut r = job.session.fixture.lock().unwrap();
        r.streams = vec![stream(41, &"Reproductor".repeat(17), 48)];
        r.sinks.as_mut().unwrap()[1]["description"] =
            "Auriculares Bluetooth de estudio".repeat(5).into();
    }
    let page = Page::new(job, true, true);
    assert!(page
        .check()
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .starts_with("Restaurar"));
    assert!(page
        .level()
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Volumen"));
    page.check().grab_focus();
    page.capture("audio-profiles-compact");
    page.combo("output").set_active(Some(2));
    page.level().set_value(65.);
    page.click("save");
    page.service
        .session
        .fixture
        .lock()
        .unwrap()
        .sinks
        .as_mut()
        .unwrap()
        .pop();
    page.click("refresh");
    assert!(page.text("hint").contains("Esperando"));
    page.combo("output").grab_focus();
    page.capture("audio-profiles-disconnected");
    let x = page.scroll.hadjustment();
    assert!(
        x.upper() <= x.page_size() + 1.,
        "Horizontal overflow {}",
        x.upper()
    );
    assert!(page.window.size().0 <= 356);
    assert!(page.button("forget").is_sensitive());
    page.click("forget");
    page.capture("audio-profiles-compact-forget");
    for id in ["cancel", "confirm"] {
        let button = page.button(id);
        let (_, top) = button.translate_coordinates(&page.scroll, 0, 0).unwrap();
        assert!(
            top >= 0 && top + button.allocated_height() <= page.scroll.allocated_height(),
            "{id} off screen at {top}"
        );
    }
    let x = page.scroll.hadjustment();
    assert!(x.upper() <= x.page_size() + 1.);
    page.click("confirm");
    page.window.close();
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn audio_profiles_failures_leave_drafts_and_playback_intact() {
    let page = Page::new(fixture(), false, true);
    let rig = &page.service.session.fixture;
    page.level().set_value(48.);
    fs::create_dir_all(&page.service.path).unwrap();
    page.click("save");
    assert_eq!(page.text("feedback"), store::FAILED);
    assert_eq!(page.level().value(), 48.);
    assert!(page.service.prefs.borrow().profiles.is_empty());
    assert!(rig.lock().unwrap().writes.is_empty());
    fs::remove_dir(&page.service.path).unwrap();
    page.click("save");
    rig.lock().unwrap().no_pulse = true;
    page.click("refresh");
    assert!(page.text("status").contains("pactl"));
    assert!(!page.button("apply").is_sensitive());
    assert!(page.button("forget").is_sensitive());
    rig.lock().unwrap().no_pulse = false;
    page.click("refresh");
    assert!(page.button("apply").is_sensitive());
    assert!(page.text("status").is_empty());
    // A file replacement while the service is running must not let
    // new playback inherit a profile removed outside Settings.
    let before = rig.lock().unwrap().writes.clone();
    fs::remove_file(&page.service.path).unwrap();
    rig.lock().unwrap().streams[0] = stream(78, "Music", 85);
    page.service.request(None);
    page.idle();
    assert_eq!(page.text("status"), store::CHANGED);
    assert!(!page.check().is_active());
    assert!(!page.service.active());
    assert!(!page.service.path.exists());
    assert_eq!(rig.lock().unwrap().writes, before);
    page.window.close();
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn audio_profiles_focus_and_manual_apply_survive_playback_refresh() {
    let page = Page::new(fixture(), false, true);
    let rig = &page.service.session.fixture;
    page.level().grab_focus();
    let player = rig.lock().unwrap().streams.remove(0);
    page.service.request(None);
    page.idle();
    assert!(page.level().is_focus());
    assert_eq!(page.combo("app").active_text().as_deref(), Some("Music"));
    assert!(page.text("live").contains("No active playback"));
    page.level().set_value(26.);
    page.check().set_active(false);
    page.click("save");
    rig.lock().unwrap().streams.push(player);
    page.click("refresh");
    assert!(rig.lock().unwrap().writes.is_empty());
    // Queue a manual Apply during a refresh, then immediately close the
    // page. Only that action should finish before the service goes idle.
    page.service.request(None);
    page.button("apply").clicked();
    assert!(!page.button("apply").is_sensitive());
    page.window.hide();
    assert!(page.service.active());
    page.idle();
    assert!(!page.service.active());
    let rig = rig.lock().unwrap();
    assert_eq!(rig.writes, ["set-sink-input-volume"]);
    assert_eq!(rig.streams[0]["volume"]["left"]["value_percent"], "35%");
    assert_eq!(rig.streams[1]["volume"]["left"]["value_percent"], "26%");
    drop(rig);
    page.window.close();
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn audio_profiles_double_text_works_in_a_narrow_window() {
    let page = Page::new(fixture(), true, true);
    let provider = gtk::CssProvider::new();
    provider
        .load_from_data(b"#audio-profiles, #audio-profiles * {font-size:28px;}")
        .unwrap();
    let screen = gdk::Screen::default().unwrap();
    gtk::StyleContext::add_provider_for_screen(&screen, &provider, 1000);
    page.level().set_value(100.);
    page.click("save");
    page.reveal("volumen");
    assert!(page.level().is_focus());
    page.capture("audio-profiles-double-text");
    for control in [
        "automatic",
        "refresh",
        "app",
        "output",
        "level",
        "apply",
        "forget",
    ] {
        let widget = page.widget(control);
        assert!(
            widget.is_mapped() && widget.allocated_height() >= 44,
            "{control}"
        );
    }
    let x = page.scroll.hadjustment();
    assert!(
        x.upper() <= x.page_size() + 1.,
        "Horizontal overflow {}",
        x.upper()
    );
    assert!(page.window.size().0 <= 356);
    page.click("forget");
    page.capture("audio-profiles-double-confirm");
    assert!(
        x.upper() <= x.page_size() + 1.,
        "Horizontal overflow {}",
        x.upper()
    );
    page.click("cancel");
    gtk::StyleContext::remove_provider_for_screen(&screen, &provider);
    page.window.close();
}
