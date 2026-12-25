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
fn plasma_preview_has_no_window_connection() {
    let windows = Windows::new(false);
    assert!(!windows.supported());
    assert!(windows.list().is_empty());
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
    windows.toggle(first_id);
    until(&windows, |tasks| tasks[0].active && !tasks[0].minimized);

    first.maximize();
    until(&windows, |tasks| {
        tasks[0].maximized
            && tasks[0].rect.is_some_and(|(x, y, width, height)| {
                x == 0 && y == 0 && width > 420 && height > 347
            })
    });
    first.fullscreen();
    until(&windows, |tasks| tasks[0].fullscreen);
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
