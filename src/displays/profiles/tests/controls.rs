//! The Settings page sees fixture layouts, and all its outgoing requests
//! terminate in a private socket pair. No display worker is started.
use super::*;
use crate::{
    displays::{guard::Client, page_view, Update},
    locale::tr,
    ui,
};
use gtk::prelude::*;
use std::{cell::Cell, env, rc::Rc, time::Duration};

#[test]
#[ignore = "scripts/test-wayland display_controls_profiles"]
fn display_controls_profiles() {
    panel(false, false);
}

#[test]
#[ignore = "scripts/test-wayland display_controls_profiles_compact"]
fn display_controls_profiles_compact() {
    panel(true, false);
}

#[test]
#[ignore = "scripts/test-wayland display_controls_profiles_double_text"]
fn display_controls_profiles_double_text() {
    panel(true, true);
}

fn pump(ms: u64) {
    let wait = glib::MainLoop::new(None, false);
    let done = wait.clone();
    glib::timeout_add_local_once(Duration::from_millis(ms), move || done.quit());
    wait.run();
}

fn keypress(window: &gtk::Window, key: gdk::keys::Key) {
    use glib::translate::ToGlibPtr;
    let mut event = gdk::Event::new(gdk::EventType::KeyPress)
        .downcast::<gdk::EventKey>()
        .unwrap();
    event.as_mut().window = window.window().unwrap().to_glib_full();
    let display = window.display();
    event.set_device(display.default_seat().unwrap().keyboard().as_ref());
    event.as_mut().keyval = *key;
    event.as_mut().hardware_keycode = gdk::Keymap::for_display(&display)
        .unwrap()
        .entries_for_keyval(*key)[0]
        .keycode() as u16;
    assert!(window.propagate_key_event(&event), "{key:?}");
    pump(150);
}

fn find(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if w.widget_name().as_str() == name && w.is_mapped() {
        return Some(w.clone());
    }
    w.downcast_ref::<gtk::Container>()?
        .children()
        .into_iter()
        .find_map(|c| find(&c, name))
}

fn panel(compact: bool, double: bool) {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let suffix = if double {
        "-double"
    } else if compact {
        "-compact"
    } else {
        ""
    };
    env::set_var(
        "XDG_CONFIG_HOME",
        format!("/case/fixture/display-profiles{suffix}"),
    );
    env::set_var("G_DEBUG", "fatal-criticals");
    gtk::init().unwrap();
    if compact {
        crate::config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true}),
        )
        .unwrap();
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
    if double {
        let provider = gtk::CssProvider::new();
        provider.load_from_data(b".display-panel, .display-panel * { font-size: 28px; } .display-panel .display-section { font-size: 32px; }").unwrap();
        gtk::StyleContext::add_provider_for_screen(
            &gdk::Screen::default().unwrap(),
            &provider,
            1000,
        );
    }
    let nav = Rc::new(Cell::new(false));
    let (frame, page) = page_view(
        true,
        Some(Scope::Login),
        true,
        glib::clone!(@strong nav => move || nav.set(true)),
    );
    let (client, receive) = Client::fixture();
    page.client.replace(Some(client));
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Aster");
    window.style_context().add_class("aster-settings");
    window.set_focus_visible(true);
    frame.style_context().add_class("aster");
    window.set_border_width(12);
    if double {
        window.set_default_size(356, 486);
    } else if compact {
        window.set_default_size(500, 430);
    } else {
        window.set_default_size(865, 760);
    }
    window.add(&frame);
    window.show_all();
    let widget = |id| find(frame.upcast_ref(), id).unwrap_or_else(|| panic!("Missing {id}"));
    let button = |id| widget(id).downcast::<gtk::Button>().unwrap();
    let list = || {
        widget("display-profiles-list")
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
    };
    let entry = || {
        widget("display-profile-name")
            .downcast::<gtk::Entry>()
            .unwrap()
    };
    let confirm = || button("display-profile-confirm");
    let try_now = || button("display-profiles-try");
    let cancel = || {
        ui::picker::actions(&frame)
            .unwrap()
            .activate_action("cancel", None);
        pump(60);
        assert!(ui::picker::actions(&frame).is_none());
        assert!(find(frame.upcast_ref(), "display-profile-editor").is_none());
    };
    let show = |layout: Layout| {
        page.updated(Update {
            layout,
            confirm_by_us: None,
            message: String::new(),
        });
        pump(130);
    };
    let shot = |name: &str| {
        pump(120);
        ui::capture_widget(&frame, &format!("display-profile-{name}{suffix}"));
        if let Some(scroll) = find(frame.upcast_ref(), "display-content")
            .or_else(|| find(frame.upcast_ref(), "display-profile-review"))
        {
            let x = scroll
                .downcast::<gtk::ScrolledWindow>()
                .unwrap()
                .hadjustment();
            assert!(
                x.upper() <= x.page_size() + 1.,
                "{name} overflows at {} / {}",
                x.upper(),
                x.page_size()
            );
        }
        assert!(
            !compact || frame.allocated_width() <= if double { 332 } else { 476 },
            "{name} expanded to {}",
            frame.allocated_width()
        );
    };
    let path = config::directory().join("display-profiles.json");
    let profiles = || Library::read(&path).unwrap().profiles;
    let reveal = |expected: &str| {
        button("display-edit-layout").grab_focus();
        let query = if compact {
            "perfiles de pantalla"
        } else {
            "movie night"
        };
        frame
            .action_group("settings-search")
            .unwrap()
            .activate_action("reveal", Some(&query.to_variant()));
        pump(90);
        assert_eq!(page.focused_field().as_deref(), Some(expected));
    };

    show(gaming());
    assert!(button("display-profiles-save").is_focus());
    reveal("display-profiles-save");
    button("display-edit-layout").clicked();
    assert!(nav.get());
    shot("empty");
    button("display-profiles-save").clicked();
    assert!(entry().is_focus());
    assert!(!confirm().is_sensitive());
    entry().set_text(&"W".repeat(49));
    assert!(!confirm().is_sensitive());
    assert!(widget("display-profile-error").is_visible());
    entry().set_text("Gaming");
    assert!(confirm().is_sensitive());
    shot("save");
    entry().emit_activate();
    pump(110);
    assert_eq!(profiles()[0].name, "Gaming");
    assert_eq!(list().active_text().as_deref(), Some("Gaming"));
    assert!(!try_now().is_sensitive());
    assert!(widget("display-profiles-status").is_visible());
    assert_eq!(
        list().accessible().unwrap().name().as_deref(),
        Some(tr("Saved display profile"))
    );
    assert_eq!(
        page.focused_field().as_deref(),
        Some("display-profiles-list")
    );

    show(workstation());
    reveal("display-profiles-list");
    assert!(try_now().is_sensitive());
    assert!(frame.child_focus(gtk::DirectionType::TabForward));
    assert!(try_now().is_focus());
    assert!(try_now().allocated_height() >= 44);
    shot("comparison");
    if compact {
        let scroll = widget("display-content")
            .downcast::<gtk::ScrolledWindow>()
            .unwrap();
        let y = scroll.vadjustment();
        assert!(scroll.can_focus());
        scroll.grab_focus();
        assert!(scroll.is_focus());
        let before = y.value();
        keypress(&window, gdk::keys::constants::Page_Down);
        assert!(y.value() > before);
        shot("changes");
        y.set_value(y.upper() - y.page_size());
        shot("details");
    }
    assert!(receive().is_err(), "Comparison contacted the guard");
    for save in [false, true] {
        try_now().clicked();
        assert!(!try_now().is_sensitive());
        let Request::Preview(serial, Trial::Saved(setup)) = receive().unwrap() else {
            panic!("Wrong preview request")
        };
        assert_eq!(serial, workstation().serial);
        assert!(setup.matches(&gaming()));
        page.updated(Update {
            layout: gaming(),
            confirm_by_us: Some(glib::monotonic_time() + 15_000_000),
            message: String::new(),
        });
        pump(120);
        let dialog = page.prompt.borrow().clone().unwrap();
        let action = |id| {
            find(dialog.upcast_ref(), id)
                .unwrap()
                .downcast::<gtk::Button>()
                .unwrap()
        };
        assert!(action("display-revert").is_focus());
        if save {
            action("display-keep").clicked();
            assert!(matches!(receive(),Ok(Request::Keep(s)) if s==gaming().serial));
            show(gaming());
            assert!(!try_now().is_sensitive());
        } else {
            dialog.close();
            pump(90);
            assert!(matches!(receive(), Ok(Request::Revert)));
            show(workstation());
            assert!(try_now().is_sensitive());
        }
        assert!(page.prompt.borrow().is_none());
    }
    button("display-profiles-save").clicked();
    entry().set_text("GAMING");
    assert!(!confirm().is_sensitive());
    cancel();
    assert!(button("display-profiles-save").is_focus());
    button("display-profiles-rename").clicked();
    assert_eq!(entry().text(), "Gaming");
    assert!(!confirm().is_sensitive());
    for count in [16, 48] {
        if count == 48 {
            button("display-profiles-rename").clicked();
        }
        let full = "W".repeat(count);
        entry().set_text(&full);
        entry().emit_activate();
        pump(90);
        assert_eq!(profiles()[0].name, full);
        let name = widget("display-profile-selected-name")
            .downcast::<gtk::Label>()
            .unwrap();
        assert!(name.is_mapped() && name.is_line_wrap());
        assert_eq!(name.text(), full.as_str());
    }
    shot("long-name");

    show(workstation());
    button("display-profiles-update").clicked();
    assert!(button("display-profile-cancel").is_focus());
    shot("update");
    if compact {
        let review = widget("display-profile-review")
            .downcast::<gtk::ScrolledWindow>()
            .unwrap();
        assert!(review.can_focus());
        review.grab_focus();
        assert!(review.is_focus());
        keypress(&window, gdk::keys::constants::Page_Down);
        assert!(review.vadjustment().value() > 0.);
        assert!(confirm().is_mapped());
    }
    let mut hotplug = workstation();
    hotplug.outputs.pop();
    show(hotplug);
    assert!(ui::picker::actions(&frame).is_none());
    assert!(!try_now().is_sensitive());
    assert!(profiles()[0].setup.matches(&gaming()));
    let status = widget("display-profile-comparison")
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(status.text().as_str(), tr(DISPLAY_SET));
    show(workstation());
    button("display-profiles-update").clicked();
    confirm().clicked();
    pump(100);
    assert!(profiles()[0].setup.matches(&workstation()));
    assert!(!try_now().is_sensitive());
    button("display-profiles-delete").clicked();
    assert!(button("display-profile-cancel").is_focus());
    cancel();
    assert!(button("display-profiles-delete").is_focus());
    assert_eq!(profiles().len(), 1);
    button("display-profiles-delete").clicked();
    confirm().clicked();
    pump(100);
    assert!(profiles().is_empty());
    assert!(button("display-profiles-save").is_focus());
    assert!(receive().is_err(), "An edit contacted the guard");

    for (layout, name) in [(gaming(), "Gaming"), (workstation(), "Productivity")] {
        show(layout);
        button("display-profiles-save").clicked();
        entry().set_text(name);
        entry().emit_activate();
        pump(85);
    }
    assert_eq!(list().active(), Some(1));
    assert!(!try_now().is_sensitive());
    list().set_active(Some(0));
    assert!(try_now().is_sensitive());
    assert!(find(frame.upcast_ref(), "display-profiles-status").is_none());
    let external = Library::read(&path).unwrap();
    external
        .edit(&path, Edit::Delete(0), "", &workstation())
        .unwrap();
    try_now().clicked();
    pump(80);
    assert_eq!(list().active_text().as_deref(), Some("Productivity"));
    assert!(!try_now().is_sensitive());
    assert_eq!(
        widget("display-profiles-status")
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .as_str(),
        tr(CHANGED)
    );
    assert!(receive().is_err(), "A stale selection contacted the guard");

    // Presentation Mode covers the detail without explicitly canceling
    // this picker. Drop all screen state and edit controls on unmap.
    frame.connect_unmap(glib::clone!(@weak page => move |_| page.disconnect()));
    for id in ["display-profiles-save", "display-profiles-rename"] {
        button(id).clicked();
        entry().set_text("Unfinished");
        frame.hide();
        pump(70);
        assert!(page.draft.borrow().is_none());
        assert!(page.client.borrow().is_none());
        assert!(ui::picker::actions(&frame).is_none());
        frame.show();
        show(gaming());
        assert!(widget("display-profile-resume").is_visible());
        assert!(find(frame.upcast_ref(), "display-profile-editor").is_none());
        assert_eq!(profiles()[0].name, "Productivity");
        button(id).clicked();
        assert_eq!(entry().text(), "Unfinished");
        cancel();
        assert!(find(frame.upcast_ref(), "display-profile-resume").is_none());
        button(id).clicked();
        assert_ne!(entry().text(), "Unfinished");
        cancel();
    }

    // Preview sessions must never expose an apply control or load a
    // profile, even while a real library exists in this fixture.
    window.remove(&frame);
    let (preview, reader) = page_view(false, None, true, || {});
    window.add(&preview);
    window.show_all();
    reader.read_only();
    pump(80);
    assert!(find(preview.upcast_ref(), "display-readonly").is_some());
    preview
        .action_group("settings-search")
        .unwrap()
        .activate_action("reveal", Some(&"display profiles".to_variant()));
    assert_eq!(
        reader.focused_field().as_deref(),
        Some("display-edit-layout")
    );
    for id in [
        "display-profiles-save",
        "display-profiles-try",
        "display-profiles-list",
    ] {
        assert!(find(preview.upcast_ref(), id).is_none());
    }
    window.close();
    pump(50);
}
