//! Run the real Settings browser and task popovers in private nested
//! compositors. The test desktop files can only write fixture markers.

use super::*;
use crate::shell::{Page, Shell};
use std::os::unix::fs::PermissionsExt;

fn find(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name && root.is_mapped() {
        return Some(root.clone());
    }
    root.downcast_ref::<gtk::Container>()?
        .children()
        .iter()
        .find_map(|c| find(c, name))
}

fn control(name: &str) -> Option<gtk::Widget> {
    gtk::Window::list_toplevels()
        .iter()
        .find_map(|w| find(w, name))
}

#[track_caller]
fn click(name: &str) {
    let button = control(name)
        .unwrap_or_else(|| panic!("missing control {name}"))
        .downcast::<gtk::Button>()
        .unwrap();
    assert!(button.is_sensitive());
    button.clicked();
    pump(110);
}

fn open(shell: &Rc<Shell>) {
    shell.show(Page::Settings);
    pump(170);
    // Launching an app keeps Settings and the current page open.
    if control("settings-page-project-apps").is_none() {
        click("settings-nav-project-apps");
    }
    assert!(control("settings-page-project-apps").is_some());
}

fn add(id: &str) {
    let entry = control("project-app-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    entry.set_text(id);
    pump(60);
    click(&format!("project-app-add-{id}.desktop"));
    assert_eq!(entry.text(), "");
}

fn capture(suffix: &str) {
    pump(130);
    let mut page = control("settings-page-project-apps").unwrap();
    let outer = page.toplevel().unwrap().downcast::<gtk::Window>().unwrap();
    outer.check_resize();
    let detail = page.downcast_ref::<gtk::Box>().unwrap().children();
    let scroll = detail[0].downcast_ref::<gtk::ScrolledWindow>().unwrap();
    let horizontal = scroll.hadjustment();
    assert!(
        horizontal.upper() <= horizontal.page_size() + 1.0,
        "Settings would scroll sideways at {}px (content width {})",
        horizontal.page_size(),
        horizontal.upper()
    );
    while !page.style_context().has_class("surface") {
        page = page.parent().expect("Settings surface");
    }
    let image = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        page.allocated_width(),
        page.allocated_height(),
    )
    .unwrap();
    page.draw(&cairo::Context::new(&image).unwrap());
    let mode = env::var("ASTER_TEST_COMPOSITOR").unwrap();
    let file = format!("/case/results/{mode}-project-apps{suffix}.png");
    image
        .write_to_png(&mut fs::File::create(file).unwrap())
        .unwrap();
}

fn menu_click(popup: &gtk::Popover, name: &str) {
    let button = find(popup.upcast_ref(), name)
        .unwrap_or_else(|| panic!("missing menu action {name}"))
        .downcast::<gtk::Button>()
        .unwrap();
    button.clicked();
    pump(180);
}

fn menu(tasks: &Tasks) -> gtk::Popover {
    let first = buttons(&tasks.tiles.borrow()[0].cell).remove(0);
    context(tasks, &first)
}

fn change(tasks: &Tasks, window: u32, destination: &str) {
    let popup = menu(tasks);
    menu_click(&popup, &format!("task-assign-{window}"));
    menu_click(&popup, &format!("task-project-{destination}"));
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] project_app_windows"]
fn project_app_windows() {
    for (key, expected) in [
        ("HOME", "/case/fixture/home"),
        ("XDG_RUNTIME_DIR", "/case/fixture/runtime"),
        ("ASTER_TEST_OUTPUT", "/case/results"),
        ("GDK_BACKEND", "wayland"),
    ] {
        assert_eq!(env::var(key).as_deref(), Ok(expected));
    }
    assert!(env::var_os("ASTER_TEST_MODE").is_none());
    let cosmic = env::var("ASTER_TEST_COMPOSITOR").unwrap() == "cosmic";
    let root = Path::new("/case/fixture/home/links");
    let data = Path::new("/case/fixture/links-data");
    let apps = data.join("applications");
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/links-config");
    env::set_var("XDG_DATA_HOME", data);
    let project = root.join("Arbor & notes");
    let second = root.join("Chart");
    let received = root.join("received");
    let touched = root.join("opened");
    for folder in [&project, &second, &apps] {
        fs::create_dir_all(folder).unwrap();
    }
    let script = root.join("receive");
    fs::write(
        &script,
        "#!/bin/sh\nprintf '%s' \"$1\" > /case/fixture/home/links/received\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    for (id, name, glyph, command) in [
        (
            "fixture-studio",
            "Studio",
            "text-editor",
            "/case/fixture/home/links/receive %f",
        ),
        (
            "fixture-lens",
            "Lens",
            "applications-graphics",
            "/usr/bin/touch /case/fixture/home/links/opened",
        ),
    ] {
        fs::write(
            apps.join(format!("{id}.desktop")),
            format!(
                "[Desktop Entry]\nType=Application\nName={name}\nIcon={glyph}\nExec={command}\n"
            ),
        )
        .unwrap();
    }
    if cosmic {
        let executable = env::current_exe().unwrap();
        fs::write(
            apps.join("fixture-view.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName=Test Viewer\nIcon=accessories-text-editor\nExec=/usr/bin/env ASTER_PROJECT_WINDOW_TEST=1 \"{}\" --exact tasks::tests::projects::project_window_child --ignored --test-threads=1\n",
                executable.display()
            ),
        )
        .unwrap();
    }
    gtk::init().unwrap();
    crate::install_styles();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(1210, 760);
    window.set_decorated(false);
    let shell = Shell::build(&window, cosmic);
    window.show_all();
    pump(285);
    shell.open_project(&project, "Arbor").unwrap();
    let arbor = shell.project().id;
    open(&shell);
    add("fixture-studio");
    add("fixture-lens");
    let folder = control("project-app-folder-fixture-studio.desktop")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(!folder.is_active());
    assert!(control("project-app-folder-fixture-lens.desktop").is_none());
    folder.set_active(true);
    pump(115);
    let stale = control("project-app-launch-all")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    shell.open_project(&second, "Chart").unwrap();
    let chart = shell.project().id;
    stale.clicked();
    pump(130);
    assert!(!received.exists() && !touched.exists());
    open(&shell);
    assert!(!control("project-app-launch-all").unwrap().is_sensitive());
    shell.switch_workspace(arbor).unwrap();
    open(&shell);
    assert!(control("project-app-folder-fixture-studio.desktop")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    assert!(
        !received.exists() && !touched.exists(),
        "switching must never launch"
    );
    if !cosmic {
        capture("");
    }
    // A folder-sharing recipient can disappear or return while the
    // current page is visible. Neither click may launch a partial batch.
    let editor = apps.join("fixture-studio.desktop");
    let desktop = fs::read_to_string(&editor).unwrap();
    // Changing the working directory leaves the command and caption
    // identical. Both manual launches need a fresh review of the row.
    fs::write(&editor, format!("{desktop}Path=/case/fixture/home\n")).unwrap();
    click("project-app-launch-all");
    assert!(control("project-apps-status").is_some());
    fs::write(&editor, &desktop).unwrap();
    click("project-app-launch-fixture-studio.desktop");
    pump(110);
    assert!(!received.exists() && !touched.exists());
    shell.test_project_login(&Default::default());
    pump(80);
    assert!(!received.exists() && !touched.exists(), "off by default");
    click("project-reopen-action");
    let summary = control("project-reopen-list")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap()
        .text();
    assert!(summary.contains("fixture-studio.desktop") && summary.contains("Receives this folder"));
    assert!(control("project-reopen-cancel").unwrap().is_focus());
    click("project-reopen-cancel");
    click("project-reopen-action");
    // Replacing the desktop file between review and confirmation cannot
    // silently authorize even a launcher with the same display name.
    fs::write(
        &editor,
        desktop.replace("receive %f", "receive --changed %f"),
    )
    .unwrap();
    click("project-reopen-enable");
    shell.test_project_login(&Default::default());
    pump(80);
    assert!(!received.exists() && !touched.exists());
    fs::write(&editor, &desktop).unwrap();
    click("project-reopen-action");
    capture("-review");
    click("project-reopen-enable");
    assert!(!received.exists() && !touched.exists());
    // A list that becomes shared after review cannot authorize either
    // the idle launcher or a previously visible Send Folder action.
    let grant = crate::config::directory_for(arbor).join("project-apps.json");
    let reviewed = fs::read(&grant).unwrap();
    fs::set_permissions(&grant, fs::Permissions::from_mode(0o640)).unwrap();
    shell.test_project_login(&Default::default());
    click("project-app-launch-all");
    pump(100);
    assert!(!received.exists() && !touched.exists());
    assert!(!control("project-app-launch-all").unwrap().is_sensitive());
    assert!(control("project-apps-status").is_some());
    assert_eq!(fs::read(&grant).unwrap(), reviewed);
    fs::set_permissions(&grant, fs::Permissions::from_mode(0o600)).unwrap();
    shell.test_project_login(&Default::default());
    shell.switch_workspace(chart).unwrap();
    pump(100);
    shell.switch_workspace(arbor).unwrap();
    open(&shell);
    assert!(
        !received.exists() && !touched.exists(),
        "a pending request expires on switch"
    );
    fs::write(
        &editor,
        desktop.replace("receive %f", "receive --changed %f"),
    )
    .unwrap();
    shell.test_project_login(&Default::default());
    pump(110);
    assert!(
        !received.exists() && !touched.exists(),
        "stale grant pauses the batch"
    );
    fs::write(&editor, &desktop).unwrap();
    // A new checkout at the same canonical path was never reviewed.
    let original = root.join("original");
    fs::rename(&project, &original).unwrap();
    fs::create_dir(&project).unwrap();
    shell.test_project_login(&Default::default());
    pump(110);
    assert!(
        !received.exists() && !touched.exists(),
        "replacing a shared folder pauses the whole batch"
    );
    fs::remove_dir(&project).unwrap();
    fs::rename(&original, &project).unwrap();
    fs::write(project.join("ordinary edit"), "ok").unwrap();
    shell.test_project_login(&["fixture-lens.desktop".into()].into_iter().collect());
    until(|| received.is_file());
    pump(80);
    assert_eq!(
        fs::read_to_string(&received).unwrap(),
        project.to_str().unwrap()
    );
    assert!(
        !touched.exists(),
        "Startup Manager already owns this request"
    );
    fs::remove_file(&received).unwrap();
    click("project-app-folder-fixture-studio.desktop");
    shell.test_project_login(&Default::default());
    pump(80);
    assert!(
        !received.exists() && !touched.exists(),
        "folder edits disarm reopening"
    );
    click("project-app-folder-fixture-studio.desktop");
    if cosmic {
        add("fixture-view");
        click("project-app-launch-fixture-view.desktop");
        let tasks = shell.panel.get().unwrap().tasks();
        until(|| {
            tasks
                .live
                .borrow()
                .iter()
                .any(|w| w.title == "Project launch evidence")
        });
        let id = tasks
            .live
            .borrow()
            .iter()
            .find(|w| w.title == "Project launch evidence")
            .unwrap()
            .id;
        until(|| tasks.matches_window(id, Some(arbor)));
        click("project-reopen-action");
        click("project-reopen-enable");
        shell.test_project_login(
            &[
                "fixture-lens.desktop".into(),
                "fixture-studio.desktop".into(),
            ]
            .into_iter()
            .collect(),
        );
        pump(450);
        assert_eq!(
            tasks
                .live
                .borrow()
                .iter()
                .filter(|w| w.title == "Project launch evidence")
                .count(),
            1,
            "an already open app is not requested twice"
        );
        tasks.windows.close(id);
        until(|| !tasks.windows.tracks(id));
        click("project-reopen-action");
        click("project-app-remove-fixture-view.desktop");
    }
    fs::write(&editor, format!("{desktop}NoDisplay=true\n")).unwrap();
    click("project-app-launch-all");
    assert!(control("project-apps-status").is_some());
    assert!(control("project-app-folder-fixture-studio.desktop").is_none());
    assert!(!received.exists() && !touched.exists());
    fs::write(&editor, &desktop).unwrap();
    click("project-app-launch-all");
    assert!(control("project-app-folder-fixture-studio.desktop").is_some());
    assert!(!received.exists() && !touched.exists());
    fs::write(
        &editor,
        desktop.replace("receive %f", "receive --changed %f"),
    )
    .unwrap();
    click("project-app-launch-fixture-studio.desktop");
    assert!(!received.exists());
    fs::write(&editor, &desktop).unwrap();
    click("project-app-launch-all");
    assert!(!received.exists() && !touched.exists());
    click("project-app-launch-all");
    until(|| received.is_file() && touched.is_file());
    assert_eq!(
        fs::read_to_string(&received).unwrap(),
        project.to_str().unwrap()
    );
    let tasks = shell.panel.get().unwrap().tasks();
    if cosmic {
        // Launching applications keeps native Settings visible. Verify it
        // is still there, then close it for the two-document grouping case.
        until(|| {
            tasks
                .live
                .borrow()
                .iter()
                .any(|w| w.app_id == crate::SHELL_ID && !w.minimized)
        });
        shell.show(crate::shell::Page::Settings);
        shell.close();
        until(|| tasks.live.borrow().is_empty());
        let first = fixture("Source editor");
        let other = fixture("Review notes");
        until(|| {
            let live = tasks.live.borrow();
            live.len() == 2 && live.iter().all(|w| !w.title.is_empty())
        });
        pump(180);
        let live = tasks.live.borrow().clone();
        let one = live[0].id;
        let two = live[1].id;
        assert_eq!(live[0].app_id, live[1].app_id);
        assert_eq!(tasks.tiles.borrow().len(), 1, "grouped application");
        change(tasks, one, &arbor.to_string());
        change(tasks, two, &chart.to_string());
        assert!(tasks.matches_window(one, Some(arbor)));
        assert!(!tasks.matches_window(one, Some(chart)));
        assert!(!tasks.matches_window(two, None));
        assert!(tasks.tiles.borrow()[0].contains(one));
        assert!(!tasks.tiles.borrow()[0].contains(two));
        assert!(first.is_mapped() && other.is_mapped());
        click("task-show-all");
        assert!(tasks.tiles.borrow()[0].contains(two));
        let group = menu(tasks);
        menu_click(&group, &format!("task-switch-{two}"));
        assert_eq!(shell.project().id, chart);
        assert!(tasks.tiles.borrow()[0].contains(two));
        assert!(!tasks.tiles.borrow()[0].contains(one));
        change(tasks, two, "all");
        assert!(tasks.matches_window(two, None));
        shell.switch_workspace(arbor).unwrap();
        pump(120);
        assert!(tasks.tiles.borrow()[0].contains(two));
        open(&shell);
        capture("");
        // A title update must neither rebuild the button a keyboard user
        // is operating nor leave its screen-reader name out of date.
        let assign = format!("project-window-assign-{two}");
        let button = control(&assign).unwrap();
        button.grab_focus();
        assert!(button.is_focus());
        let editor = if live[1].title == "Source editor" {
            &first
        } else {
            &other
        };
        editor.set_title("Updated project notes");
        until(|| {
            control(&assign)
                .and_then(|b| b.accessible())
                .and_then(|a| a.name())
                .is_some_and(|name| name.contains("Updated project notes"))
        });
        assert_eq!(control(&assign).as_ref(), Some(&button));
        assert!(button.is_focus());
        click(&assign);
        assert!(control(&assign).unwrap().is_focus());
        assert_eq!(tasks.project_hint(&[two]).as_deref(), Some("Arbor"));
        shell.close();
        shell.archive_workspace(arbor).unwrap();
        assert!(tasks.project_hint(&[one]).is_none());
        assert!(first.is_mapped() && other.is_mapped());
        first.close();
        other.close();
        until(|| tasks.live.borrow().is_empty());
        assert!(!tasks.matches_window(one, None));
        assert!(
            !tasks.assign(one, Some(chart)),
            "closed IDs cannot be reassigned"
        );
        shell.open_project(&project, "Arbor").unwrap();
        shell.terminal();
        until(|| shell.application_obscured());
    } else {
        assert!(tasks.project_windows().is_none());
        window.resize(760, 560);
        pump(180);
    }
    open(&shell);
    if !cosmic {
        capture("-compact");
    }
    // A saved folder option should fail closed if the project disappears.
    // Explicitly clearing it then launches this app with no folder argument.
    let old = root.join("moved");
    fs::rename(&project, &old).unwrap();
    fs::remove_file(&received).unwrap();
    click("project-app-launch-fixture-studio.desktop");
    assert!(control("project-apps-status").is_some());
    assert!(!received.exists());
    fs::rename(&old, &project).unwrap();
    click("project-app-folder-fixture-studio.desktop");
    click("project-app-launch-fixture-studio.desktop");
    until(|| received.is_file());
    assert!(fs::read(&received).unwrap().is_empty());
    if cosmic {
        assert!(
            !shell.application_obscured(),
            "A project app must be visible above the drawer"
        );
    }
    open(&shell);
    click("project-app-remove-fixture-studio.desktop");
    click("project-app-remove-fixture-lens.desktop");
    assert!(!control("project-app-launch-all").unwrap().is_sensitive());
    shell.close();
    window.close();
}

#[test]
#[ignore = "launched only by the private project_app_windows fixture"]
fn project_window_child() {
    if env::var_os("ASTER_PROJECT_WINDOW_TEST").is_none() {
        return;
    }
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    glib::set_prgname(Some("fixture-view"));
    gtk::init().unwrap();
    let window = fixture("Project launch evidence");
    until(|| !window.is_mapped());
}
