//! scripts/test-wayland tray::system runs the real GTK page on disposable
//! KWin or nested COSMIC. The test binary always uses simulated counters
//! and a local, in-memory sound output, including when shell tests open it.
use super::*;
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    time::{Duration, Instant},
};

#[test]
fn nested_audio_needs_a_private_runtime_belonging_to_the_launcher() {
    let dir = tempfile::tempdir().unwrap();
    let host = dir.path();
    let runtime = host.join("aster.Abcd1234");
    fs::create_dir(&runtime).unwrap();
    for path in [host, runtime.as_path()] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert_eq!(
        choose_runtime(&runtime, Some(host), true).as_deref(),
        Some(host)
    );
    assert_eq!(
        choose_runtime(&runtime, Some(host), false),
        Some(runtime.clone())
    );
    assert!(choose_runtime(&runtime, None, true).is_none());
    assert!(choose_runtime(&runtime, Some(&runtime), true).is_none());
    symlink(&runtime, host.join("aster.Abcd5678")).unwrap();
    assert!(choose_runtime(&host.join("aster.Abcd5678"), Some(host), true).is_none());
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(choose_runtime(&runtime, Some(host), true).is_none());
}

pub(super) fn find(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    root.downcast_ref::<gtk::Container>()?
        .children()
        .iter()
        .find_map(|child| find(child, name))
}

#[track_caller]
pub(super) fn wait(ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "waiting for system controls"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "scripts/test-wayland tray::system"]
fn device_and_output() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    gtk::init().unwrap();
    crate::install_styles();
    let style = gtk::CssProvider::new();
    style
        .load_from_data(include_bytes!("../../../assets/system.css"))
        .unwrap();
    gtk::StyleContext::add_provider_for_screen(
        &gdk::Screen::default().unwrap(),
        &style,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let (root, mixer) = panel();
    assert_eq!(mixer.label().as_deref(), Some("App Mixer"));
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(460, 570);
    let box_ = ui::vbox(0);
    box_.set_border_width(20);
    box_.pack_start(&ui::scroll(&root), true, true, 0);
    window.add(&box_);
    assert!(find(&root, "system-ollama").is_none(), "no preloading");
    window.show_all();
    let control = |name: &str| find(&root, name).unwrap_or_else(|| panic!("missing {name}"));
    let click = |name: &str| {
        control(name)
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked()
    };
    let state = || {
        find(&root, "system-audio-state")
            .map(|w| w.downcast::<gtk::Label>().unwrap().text().to_string())
    };
    let snapshot = |name: &str| {
        let start = Instant::now();
        wait(|| start.elapsed() > Duration::from_millis(180));
        window.check_resize();
        assert!(
            root.preferred_width().0 <= 420,
            "minimum width {:?}",
            root.preferred_width()
        );
        let image = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            window.allocated_width(),
            window.allocated_height(),
        )
        .unwrap();
        window.draw(&cairo::Context::new(&image).unwrap());
        let target = format!(
            "/case/results/{}-system-{name}.png",
            env::var("ASTER_TEST_COMPOSITOR").unwrap()
        );
        image
            .write_to_png(&mut fs::File::create(target).unwrap())
            .unwrap();
    };
    wait(|| find(&root, "system-ollama").is_some());
    assert!(state().is_none());
    snapshot("device");
    click("system-more");
    assert_eq!(
        control("system-more")
            .downcast::<gtk::Button>()
            .unwrap()
            .label()
            .as_deref(),
        Some("Show Less")
    );
    click("system-more");
    click("system-audio-load");
    wait(|| state().is_some());
    assert_eq!(state().as_deref(), Some("Volume · 48%"));
    assert!(!control("system-audio-set").is_sensitive());
    let scale = control("system-audio-scale")
        .downcast::<gtk::Scale>()
        .unwrap();
    scale.set_value(29.);
    assert_eq!(state().as_deref(), Some("Volume · 48%"));
    snapshot("audio");
    click("system-audio-set");
    wait(|| state().as_deref() == Some("Volume · 29%"));
    click("system-audio-mute");
    wait(|| state().as_deref() == Some("Muted · 29%"));
    click("system-refresh");
    wait(|| control("system-refresh").is_sensitive());
    assert_eq!(state().as_deref(), Some("Muted · 29%"));
    window.close();
}
