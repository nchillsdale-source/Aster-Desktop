//! The shell tests run in a fresh, unprivileged compositor namespace. Create
//! our own native client windows. Never enumerate a host session's toplevels.
use super::*;
use std::fs;

fn search(shell: &Shell) -> gtk::Entry {
    named(shell, "overview-search").unwrap().downcast().unwrap()
}

fn input(entry: &gtk::Entry, key: gdk::keys::Key) {
    let mut event = gdk::Event::new(gdk::EventType::KeyPress);
    event
        .downcast_mut::<gdk::EventKey>()
        .unwrap()
        .as_mut()
        .keyval = *key;
    assert!(entry.emit_by_name::<bool>("key-press-event", &[&event]));
}

fn title(shell: &Shell, index: usize) -> String {
    button(shell, &format!("overview-open-{index}"))
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .to_string()
}

#[test]
#[ignore = "scripts/test-wayland --cosmic taskbar_application_focus"]
fn taskbar_application_focus() {
    if env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic") {
        return;
    }
    assert_eq!(
        env::var("XDG_DATA_HOME").as_deref(),
        Ok("/case/fixture/data")
    );
    glib::set_prgname(Some("org.aster.TaskFixture"));
    let data = tempfile::tempdir_in("/case/fixture").unwrap();
    env::set_var("XDG_DATA_HOME", data.path());
    let apps = data.path().join("applications");
    fs::create_dir_all(&apps).unwrap();
    let desktop = "org.aster.TaskFixture.desktop";
    fs::write(
        apps.join(desktop),
        "[Desktop Entry]\nType=Application\nName=Task Fixture\nExec=/usr/bin/false\n",
    )
    .unwrap();
    let shell = private_shell("taskbar-application-focus");
    assert!(shell.launcher.set_pin(desktop, true));
    let client = gtk::Window::new(gtk::WindowType::Toplevel);
    client.set_title("Pinned editor document");
    client.set_default_size(340, 210);
    client.show_all();
    let windows = shell.taskbar().windows();
    until("fixture to be active", || {
        windows.active_id().is_some() && client.is_active()
    });
    let id = windows.active_id().unwrap();
    let select = || {
        click(&shell, "Pinned editor document");
        until("selected window and its keyboard focus", || {
            !shell.has_popup()
                && !shell.terminal.is_visible()
                && windows.active_id() == Some(id)
                && client.is_active()
        });
    };
    shell.terminal();
    let book = shell.terminal.widget().downcast::<gtk::Notebook>().unwrap();
    until("terminal tab", || book.n_pages() == 1);
    let tab = book.nth_page(Some(0)).unwrap();
    shell.show(Page::Settings);
    pump(120);
    let search = shell.settings_search.upgrade().unwrap();
    search.set_text("wallpaper");
    select();
    assert_eq!(shell.minimized.borrow().len(), 1);
    shell.show(Page::Settings);
    pump(120);
    assert!(search.is_mapped());
    assert_eq!(search.text(), "wallpaper");
    shell.close();
    shell.terminal();
    assert_eq!(book.nth_page(Some(0)).unwrap(), tab);
    shell.terminal.hide();
    shell.show(Page::Menu);
    pump(120);
    select();
    assert!(shell.minimized.borrow().is_empty());
    for (page, name) in [
        (Page::Palette, "palette-input"),
        (Page::Overview, "overview-search"),
    ] {
        shell.show(page);
        until("switcher has keyboard", || shell.controls().is_active());
        let entry = named(&shell, name)
            .unwrap()
            .downcast::<gtk::Entry>()
            .unwrap();
        entry.set_text("Pinned editor document");
        entry.emit_activate();
        until("switcher transferred keyboard to original client", || {
            client.is_active() && !shell.has_popup() && windows.active_id() == Some(id)
        });
    }
    // With no Aster controls in front, the same button toggles as usual.
    click(&shell, "Pinned editor document");
    until("active task minimized", || {
        windows.unminimized_ids().is_empty()
    });
    select();
    client.close();
    shell.quitting.set(true);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] window_overview"]
fn window_overview_tools() {
    let shell = private_shell("overview-tools");
    press(&shell, Mod::SUPER_MASK, key::Tab);
    assert_eq!(opened(&shell), Some(Page::Overview));
    assert!(search(&shell).is_focus());
    assert!(named(&shell, "overview-open-0").is_none());
    press(&shell, Mod::empty(), key::Escape);
    assert!(!shell.has_popup());
    for page in [Page::Settings, Page::Guide(false), Page::Workspaces] {
        shell.show(page);
        pump(135);
        click(&shell, "frame-minimize");
    }
    assert_eq!(shell.minimized.borrow().len(), 3);
    if !shell.nested {
        shell.window.resize(690, 490);
        pump(180);
    }
    shell.present("overview");
    pump(145);
    let entry = search(&shell);
    assert!(entry.is_focus());
    assert!(title(&shell, 0).contains("Project Workspaces"));
    let access = entry.accessible().unwrap();
    assert!(access.description().unwrap().contains("Project Workspaces"));
    input(&entry, key::Right);
    assert!(access.description().unwrap().contains("2 of 3"));
    let second = button(&shell, "overview-open-1");
    assert!(second
        .parent()
        .unwrap()
        .style_context()
        .has_class("selected"));
    screenshot(&shell, "overview-tools");
    entry.set_text("nothing matches this");
    assert_eq!(access.description().as_deref(), Some("No results"));
    entry.emit_activate();
    assert_eq!(opened(&shell), Some(Page::Overview));
    entry.set_text("aster SETTINGS");
    assert!(title(&shell, 0).contains("Aster Settings"));
    entry.emit_activate();
    pump(125);
    assert_eq!(opened(&shell), Some(Page::Settings));
    assert_eq!(shell.minimized.borrow().len(), 2);
    // A retained widget from an old visit must not replace the current tool.
    entry.set_text("Guide");
    entry.emit_activate();
    assert_eq!(opened(&shell), Some(Page::Settings));
    // Opening Overview directly from an in-progress form must preserve it
    // just like an explicit minimize, including its populated controls.
    let settings = shell.popup.borrow().as_ref().unwrap().surface.clone();
    press(&shell, Mod::SUPER_MASK, key::Tab);
    assert_eq!(shell.minimized.borrow().len(), 3);
    search(&shell).set_text("Settings");
    search(&shell).emit_activate();
    assert_eq!(shell.popup.borrow().as_ref().unwrap().surface, settings);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --cosmic window_overview"]
fn window_overview_clients() {
    assert_eq!(
        env::var("XDG_DATA_HOME").as_deref(),
        Ok("/case/fixture/data")
    );
    if env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic") {
        return;
    }
    glib::set_prgname(Some("org.aster.OverviewFixture"));
    let data = tempfile::tempdir_in("/case/fixture").unwrap();
    env::set_var("XDG_DATA_HOME", data.path());
    let apps = data.path().join("applications");
    fs::create_dir_all(&apps).unwrap();
    fs::write(apps.join("org.aster.OverviewFixture.desktop"),
        "[Desktop Entry]\nType=Application\nName=Studio Editor\nIcon=accessories-text-editor\nExec=/usr/bin/false\n").unwrap();
    let shell = private_shell("overview-clients");
    let windows = shell.taskbar().windows();
    assert!(windows.supported());
    let project = glib::home_dir().join("Field Notes");
    fs::create_dir_all(&project).unwrap();
    shell.open_project(&project, "Field Notes").unwrap();
    let project_id = shell.project().id;
    shell.switch_workspace(0).unwrap();
    let tasks = shell.taskbar().tasks();
    let mut clients = Vec::new();
    for name in [
        "Research",
        "Meeting notes",
        "Design sketches",
        "Reference",
        "General",
        "Budget",
        "Archive",
        "Testing",
        "Milestone",
        "Annual report",
        "Personal notes",
    ] {
        let client = gtk::Window::new(gtk::WindowType::Toplevel);
        client.set_title(name);
        client.set_default_size(320, 220);
        client.show_all();
        until("new client to receive focus", || {
            windows
                .active_id()
                .and_then(|id| windows.title(id))
                .as_deref()
                == Some(name)
        });
        clients.push((client, windows.active_id().unwrap()));
    }
    let id = |n: usize| clients[n].1;
    assert!(tasks.assign(id(8), Some(project_id)));
    let cycle = |reverse: bool, index: usize| {
        shell.cycle_window(reverse);
        until("focus the requested client", || {
            windows.active_id() == Some(id(index))
        });
        assert_eq!(shell.project().id, 0, "cycling stays inside the project");
    };
    // Supersede an already visible panel tooltip without changing focus.
    let clipboard = button(&shell, "Clipboard history · Ctrl+Shift+V");
    let enter = gdk::Event::new(gdk::EventType::EnterNotify);
    let _ = clipboard.emit_by_name::<bool>("enter-notify-event", &[&enter]);
    until("hover hint", || shell.hints.bubble.upgrade().is_some());
    // Newest first, skipping an intervening client assigned to another project.
    cycle(false, 9);
    assert!(shell.hints.bubble.upgrade().is_none());
    let chip = named(&shell, "overview-step").unwrap();
    assert!(shell.stage.is_overlay_pass_through(&chip));
    until("keyboard focus passed through switcher", || {
        clients[9].0.is_active()
    });
    cycle(false, 7);
    cycle(true, 9);
    assert_eq!(named(&shell, "overview-step").unwrap(), chip);
    until("dismiss switcher feedback", || {
        named(&shell, "overview-step").is_none()
    });
    cycle(false, 7);
    shell.show(Page::Settings);
    pump(145);
    shell.cycle_window(false);
    until("keep the open tool", || shell.minimized.borrow().len() == 1);
    shell.show(Page::Overview);
    pump(170);
    assert!(named(&shell, "overview-step").is_none());
    let entry = search(&shell);
    assert!(title(&shell, 0).contains("Studio Editor"));
    screenshot(&shell, "overview-windows");
    input(&entry, key::Page_Down);
    pump(65);
    assert!(named(&shell, "overview-open-0").is_none());
    assert!(named(&shell, "overview-open-9").is_some());
    input(&entry, key::Page_Up);
    entry.set_text("Studio");
    input(&entry, key::Down);
    assert!(button(&shell, "overview-open-1")
        .parent()
        .unwrap()
        .style_context()
        .has_class("selected"));
    entry.set_text("research");
    assert!(title(&shell, 0).contains("Research"));
    click(&shell, "overview-minimize-0");
    until("minimize an unfocused client", || {
        windows.list().iter().any(|w| w.id == id(0) && w.minimized)
    });
    assert_eq!(opened(&shell), Some(Page::Overview));
    entry.emit_activate();
    until("restore a minimized client", || {
        windows.active_id() == Some(id(0))
    });
    shell.show(Page::Overview);
    pump(140);
    let entry = search(&shell);
    entry.set_text("reference");
    let stale = button(&shell, "overview-open-0");
    clients[3].0.close();
    until("remove a closed client", || {
        named(&shell, "overview-open-0").is_none()
    });
    stale.clicked();
    assert_eq!(opened(&shell), Some(Page::Overview));
    clients[4].0.set_title("Reference copy");
    until("match a renamed client", || {
        named(&shell, "overview-open-0").is_some()
    });
    assert!(title(&shell, 0).contains("Reference copy"));
    click(&shell, "overview-close-0");
    until("normal close request", || !windows.tracks(id(4)));
    shell.show(Page::Overview);
    pump(120);
    let entry = search(&shell);
    entry.set_text("field notes");
    assert!(title(&shell, 0).contains("Milestone"));
    entry.emit_activate();
    until("switch to assigned project", || {
        shell.project().id == project_id && windows.active_id() == Some(id(8))
    });
    for (window, _) in &clients {
        if window.is_mapped() {
            window.close();
        }
    }
    shell.window.close();
}
