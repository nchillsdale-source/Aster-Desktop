//! Check the boundary between the Plasma preview and nested window control.
//! A regular preview must leave window tracking disconnected. In the private
//! COSMIC session, use fixture windows to check discovery, workspace changes
//! and actions while a wallpaper surface stays mapped.

use super::Windows;
use gtk::prelude::*;
use std::{
    cell::Cell,
    env,
    rc::Rc,
    time::{Duration, Instant},
};

#[test]
fn captions_keep_window_names_on_one_line_without_direction_overrides() {
    use super::caption;
    assert_eq!(caption("A\nB\u{202e}C"), "A B C");
    assert_eq!(
        caption("RTL\u{2066}title\u{2069}\u{2028}end"),
        "RTL title  end"
    );
    assert_eq!(caption("تقرير اليوم"), "تقرير اليوم");
    assert_eq!(caption(&"海".repeat(450)).chars().count(), 300);
}

#[test]
fn ordinary_placement_only_notifies_panel_while_fullscreen_reaches_wallpaper() {
    use super::Change;
    let windows = Windows::new(false);
    let coverage = Rc::new(Cell::new(0));
    let tasks = Rc::new(Cell::new(0));
    let fullscreen = Rc::new(Cell::new(0));
    let added = Rc::new(Cell::new(0));
    windows.connect_changed(glib::clone!(@weak windows, @strong coverage, @strong added => move || {
        if coverage.get() == 0 {
            windows.connect_changed(glib::clone!(@strong added => move || added.set(added.get() + 1)));
        }
        coverage.set(coverage.get() + 1);
    }));
    windows
        .connect_tasks_changed(glib::clone!(@strong tasks => move || tasks.set(tasks.get() + 1)));
    windows.connect_fullscreen_changed(
        glib::clone!(@strong fullscreen => move || fullscreen.set(fullscreen.get() + 1)),
    );
    for _ in 0..240 {
        windows.notify(Change::Coverage);
    }
    assert_eq!((coverage.get(), tasks.get(), added.get()), (240, 0, 239));
    assert_eq!(fullscreen.get(), 0);
    windows.notify(Change::Fullscreen);
    assert_eq!((coverage.get(), tasks.get(), fullscreen.get()), (241, 0, 1));
    windows.notify(Change::Tasks);
    assert_eq!((coverage.get(), tasks.get(), fullscreen.get()), (242, 1, 2));
}

#[test]
fn placement_updates_keep_task_storage_and_notify_coverage() {
    use super::{sync_snapshot, Change, Placement, Task};
    let mut live = vec![Task {
        id: 1,
        title: "Notes".into(),
        app_id: "org.test.Editor".into(),
        outputs: vec![Placement {
            global: 1,
            connector: Some("DP-1".into()),
            rect: None,
        }],
        ..Task::default()
    }];
    let mut snapshot = Vec::new();
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Tasks);
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Unchanged);
    let title = snapshot[0].title.as_ptr();
    let outputs = snapshot[0].outputs.as_ptr();
    for x in 0..60 {
        let rect = Some((x, 20, 800, 400));
        live[0].rect = rect;
        live[0].outputs[0].rect = rect;
        assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Coverage);
        assert_eq!(snapshot, live);
        assert_eq!(snapshot[0].title.as_ptr(), title);
        assert_eq!(snapshot[0].outputs.as_ptr(), outputs);
    }
    // A normal window moving between screens cannot pause playback.
    live[0].outputs[0].connector = Some("HDMI-1".into());
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Coverage);
    live[0].maximized = true;
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Coverage);
    for fullscreen in [true, false] {
        live[0].fullscreen = fullscreen;
        assert_eq!(
            sync_snapshot(&mut snapshot, live.iter()),
            Change::Fullscreen
        );
        if fullscreen {
            live[0].outputs[0].connector = Some("DP-1".into());
            assert_eq!(
                sync_snapshot(&mut snapshot, live.iter()),
                Change::Fullscreen
            );
        }
        assert_eq!(snapshot, live);
    }
    live[0].minimized = true;
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Tasks);
    live[0].title.push_str(" revised");
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Tasks);
    live.push(Task {
        id: 2,
        ..Task::default()
    });
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Tasks);
    live[0].active = true;
    live[1].rect = Some((10, 20, 640, 480));
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Tasks);
    live.remove(0);
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Tasks);
    assert_eq!(snapshot, live);
    live.clear();
    assert_eq!(sync_snapshot(&mut snapshot, live.iter()), Change::Tasks);
    assert!(snapshot.is_empty());
}

#[test]
fn plasma_preview_has_no_window_connection() {
    let windows = Windows::new(false);
    assert!(!windows.supported());
    assert!(windows.list().is_empty());
    assert!(windows.unminimized_ids().is_empty());
    windows.connect_changed(|| panic!("preview should never receive events"));
    windows.close(7);
    windows.toggle(7);
}

#[track_caller]
fn until(windows: &Windows, predicate: impl Fn(&[super::Task]) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !predicate(&windows.list()) {
        assert!(
            Instant::now() < deadline,
            "Timed out, current tasks {:?}",
            windows.list()
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn fixture(name: &str) -> gtk::Window {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(name);
    window.set_default_size(420, 310);
    window.show_all();
    window
}

#[test]
#[ignore = "requires scripts/test-wayland --cosmic nested_window_actions"]
fn nested_window_actions() {
    assert_eq!(
        env::var("XDG_RUNTIME_DIR").unwrap(),
        "/case/fixture/runtime"
    );
    let mode = env::var("ASTER_TEST_COMPOSITOR").unwrap();
    if mode == "kwin" {
        // The private KWin lacks COSMIC management. Even an accidental
        // nested flag cannot cause subscription to its foreign window list.
        assert!(!Windows::new(true).supported());
        return;
    }
    assert_eq!(mode, "cosmic");
    gtk::init().unwrap();
    // Reproduce a real nested session. The wallpaper layer remains mapped
    // during workspace transitions and must never appear in the task list.
    let background = gtk::Window::new(gtk::WindowType::Toplevel);
    let _layers = crate::nested::Layers::new(&background).unwrap();
    background.add(&gtk::DrawingArea::new());
    background.show_all();
    let windows = Windows::new(true);
    assert!(windows.supported());
    assert!(windows.list().is_empty());
    let weak = Rc::downgrade(&windows);
    let count = Rc::new(Cell::new(0));
    let changes = count.clone();
    windows.connect_changed(move || {
        // Callers must be able to inspect the window list during notification.
        let _ = weak.upgrade().unwrap().list();
        changes.set(changes.get() + 1);
    });

    let first = fixture("Aster editor");
    until(&windows, |tasks| {
        tasks.len() == 1 && tasks[0].active && tasks[0].rect.is_some()
    });
    let first_task = windows.list().remove(0);
    assert_eq!(first_task.title, "Aster editor");
    assert!(!first_task.app_id.is_empty());
    // A newly started taskbar discovers already-mapped windows too.
    let observer = Windows::new(true);
    until(&observer, |tasks| {
        tasks.len() == 1 && tasks[0].rect == first_task.rect
    });
    drop(observer);
    first.set_title("Aster editor · working");
    until(&windows, |tasks| tasks[0].title == "Aster editor · working");

    // Creating a window adds an empty workspace in the private COSMIC
    // compositor. Switch to it and back, retaining the original task ID.
    until(&windows, |_| {
        windows
            .client
            .borrow()
            .as_ref()
            .unwrap()
            .model
            .test_spaces
            .len()
            >= 2
    });
    let activate_space = |index: usize| {
        windows.update(|client| {
            let (manager, space) = &client.model.test_spaces[index];
            space.activate();
            manager.commit();
            true
        })
    };
    activate_space(1);
    until(&windows, |tasks| tasks.is_empty());
    windows.close(first_task.id); // stale menu from an invisible workspace
    activate_space(0);
    until(&windows, |tasks| {
        tasks.len() == 1 && tasks[0].id == first_task.id
    });

    let _second = fixture("Aster browser");
    until(&windows, |tasks| tasks.len() == 2 && tasks[1].active);
    let second_id = windows.list()[1].id;
    let first_id = first_task.id;
    assert_ne!(first_id, second_id);
    windows.toggle(first_id);
    until(&windows, |tasks| tasks[0].active && !tasks[1].active);
    windows.toggle(first_id);
    until(&windows, |tasks| tasks[0].minimized);
    assert_eq!(windows.unminimized_ids(), [second_id]);
    windows.toggle(first_id);
    until(&windows, |tasks| tasks[0].active && !tasks[0].minimized);
    assert_eq!(windows.unminimized_ids(), [first_id, second_id]);

    first.maximize();
    until(&windows, |tasks| {
        tasks[0].maximized
            && tasks[0].rect.is_some_and(|(x, y, width, height)| {
                x == 0 && y == 0 && width > 420 && height > 347
            })
    });
    first.fullscreen();
    until(&windows, |tasks| tasks[0].fullscreen);
    // Resolve the real wl_output.name, including an output that was
    // already bound before these two windows were created.
    assert!(windows.covers(Some("WINIT-0"), |task, rect| task.fullscreen
        && rect.is_some()));
    assert!(!windows.covers(Some("absent-display"), |_, _| true));
    first.unfullscreen();
    until(&windows, |tasks| !tasks[0].fullscreen);

    // Closing requests a normal application shutdown. Simulate an editor
    // declining the first request because a document has unsaved changes.
    let declined = Rc::new(Cell::new(false));
    let flag = declined.clone();
    first.connect_delete_event(move |_, _| {
        if flag.replace(true) {
            glib::Propagation::Proceed
        } else {
            glib::Propagation::Stop
        }
    });
    windows.close(first_id);
    until(&windows, |_| declined.get());
    assert_eq!(windows.list().len(), 2);
    windows.close(first_id);
    until(&windows, |tasks| {
        tasks.len() == 1 && tasks[0].id == second_id
    });
    windows.close(first_id);
    windows.toggle(first_id);
    windows.close(second_id);
    until(&windows, |tasks| tasks.is_empty());
    assert!(count.get() >= 9);
}
