//! Synthetic, same-name transfers from two independent browser connections.
//! No browser permissions or user files are required.
use super::*;
use crate::downloads::{
    protocol::{fixture, Record, Snapshot, State},
    registration::Browser,
};
use glib::translate::ToGlibPtr;
use std::time::Instant;

fn wait() {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(180) {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn source(owner: &str, row: &Record) -> Source {
    Source {
        owner: owner.to_string(),
        browser: Browser::Brave,
        snapshot: Snapshot {
            items: vec![row.clone()],
            ..Default::default()
        },
    }
}

fn button(root: &gtk::Box, name: &str) -> gtk::Button {
    fn child(w: &gtk::Widget, name: &str) -> Option<gtk::Button> {
        if w.widget_name() == name {
            return w.clone().downcast().ok();
        }
        w.downcast_ref::<gtk::Container>()?
            .children()
            .iter()
            .find_map(|c| child(c, name))
    }
    child(root.upcast_ref(), name).unwrap()
}

#[test]
#[ignore = "scripts/test-wayland browser_download_controls"]
fn browser_download_controls() {
    assert_eq!(std::env::var("ASTER_PRIVATE_TRAY_TEST").as_deref(), Ok("1"));
    assert_eq!(std::env::var("GDK_BACKEND").as_deref(), Ok("wayland"));
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let tmp = tempfile::tempdir_in("/case/fixture/home").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", tmp.path());
    gtk::init().unwrap();
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
    )
    .unwrap();
    crate::locale::initialize();
    crate::accessibility::install(true);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.style_context().add_class("lumen");
    window.set_widget_name("lumen-transfer-manager");
    window.set_title(tr("Browser Downloads"));
    window.set_default_size(388, 496);
    let root = ui::vbox(0);
    root.style_context().add_class("transfers");
    let (scroll, view) = build();
    view.setup.set_expanded(false);
    root.add(&scroll);
    window.add(&root);
    window.show_all();
    let mut file = fixture();
    file.name = "Informe <final> & foto.pdf".into();
    let other = file.clone();
    let both = |row: &Record| vec![source(":1.20", row), source(":1.21", &other)];
    view.render(both(&file), false, true);
    wait();
    assert!(view.items.is_mapped());
    assert!(view.header.text().contains("Brave (1), Brave (2)"));
    let row = |owner: &str| {
        view.rows
            .borrow()
            .iter()
            .find(|(k, _)| k.0 == owner)
            .unwrap()
            .1
            .clone()
    };
    let first = row(":1.20");
    let second = row(":1.21");
    assert_ne!(first.root, second.root);
    let progress = first
        .root
        .children()
        .into_iter()
        .find(|w| w.widget_name() == "download-progress-bar")
        .unwrap();
    assert!(progress
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .ends_with(" · Brave (1)"));
    let cancel = button(&first.root, "download-cancel");
    let name = cancel.accessible().unwrap().name().unwrap();
    assert!(name.contains(&file.name) && name.contains("Brave (1)"));
    assert!(button(&second.root, "download-cancel")
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Brave (2)"));
    assert!(cancel.allocated_height() >= 44);
    assert!(window.child().unwrap().allocated_width() <= 400);
    cancel.grab_focus();
    wait();
    window.check_resize();
    ui::capture_widget(&window, "downloads-compact-es");
    cancel.clicked();
    wait();
    assert!(button(&first.root, "download-keep").is_focus());
    assert!(button(&second.root, "download-cancel").is_mapped());
    file.received += 1;
    view.render(both(&file), false, true);
    assert!(button(&first.root, "download-keep").is_focus());
    wait();
    window.check_resize();
    ui::capture_widget(&window, "downloads-keep-es");
    let mut event = gdk::Event::new(gdk::EventType::KeyPress)
        .downcast::<gdk::EventKey>()
        .unwrap();
    event.as_mut().window = window.window().unwrap().to_glib_full();
    event.set_device(window.display().default_seat().unwrap().keyboard().as_ref());
    event.as_mut().keyval = *gdk::keys::constants::Escape;
    assert!(window.propagate_key_event(&event));
    assert!(cancel.is_focus());
    file.state = State::Paused;
    file.resumable = true;
    view.render(both(&file), false, true);
    let resume = button(&first.root, "download-resume");
    assert!(resume.is_mapped());
    resume.grab_focus();
    file.state = State::Completed;
    view.render(both(&file), false, true);
    assert!(button(&first.root, "download-folder").is_focus());
    view.render(vec![source(":1.21", &other)], false, true);
    assert!(button(&second.root, "download-pause").is_focus());
    assert!(button(&second.root, "download-pause")
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .ends_with(" · Brave"));
    let mut blocked = other.clone();
    blocked.state = State::Review;
    view.render(vec![source(":1.21", &blocked)], false, true);
    assert!(view.setup.is_focus());
    for id in ["pause", "resume", "cancel", "folder", "dismiss"] {
        assert!(!button(&second.root, &format!("download-{id}")).is_mapped());
    }
    view.render(vec![], false, false);
    assert!(view.items.children().is_empty());
    assert_eq!(view.header.text(), tr("Browser sharing is off"));
    view.render(both(&file), false, true);
    view.unmap();
    assert!(view.items.children().is_empty() && view.header.text().is_empty());

    // Expanding a freshly prepared guide can place Copy address well below
    // the viewport. Reproduce the pre-allocation handoff without granting
    // browser access or writing a native registration in a widget test.
    let guide = ui::vbox(8);
    let directions = form::note("Browser setup");
    directions.set_height_request(740);
    guide.add(&directions);
    let copy = form::action("test-copy-address", "Copy address", false);
    guide.add(&copy);
    view.items.add(&guide);
    guide.show_all();
    setup::focus_step(&copy);
    wait();
    let (_, y) = copy.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(copy.is_focus() && y >= 0 && y + copy.allocated_height() <= scroll.allocated_height());
    setup::focus_step(&copy);
    view.setup.grab_focus();
    wait();
    assert!(view.setup.is_focus());
    window.close();
}
