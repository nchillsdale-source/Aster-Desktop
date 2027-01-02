//! Observe the actual compositor, including user minimization and its
//! authenticated layout inventory, rather than relying on button visibility.
use super::*;

fn project(shell: &Shell, name: &str) -> u64 {
    let root = glib::home_dir().join(name);
    fs::create_dir_all(&root).unwrap();
    shell.open_project(&root, name).unwrap();
    shell.project().id
}

fn document(shell: &Shell, title: &str) -> (gtk::Window, u32) {
    let client = client();
    client.set_title(title);
    let windows = shell.taskbar().windows();
    until(title, || {
        windows
            .active_id()
            .and_then(|id| windows.title(id))
            .as_deref()
            == Some(title)
    });
    (client, windows.active_id().unwrap())
}

fn status(shell: &Shell, id: u32, minimized: bool, hidden: bool) -> bool {
    shell
        .taskbar()
        .windows()
        .list()
        .iter()
        .any(|w| w.id == id && w.minimized == minimized && w.project_hidden == hidden)
}

#[test]
#[ignore = "scripts/test-wayland --nested project_window_visibility"]
fn project_window_visibility() {
    let shell = private_shell("project-window-visibility");
    if !shell.nested {
        return;
    }
    let panel = shell.taskbar();
    let tasks = panel.tasks();
    let live = panel.windows();
    assert!(live.manages_projects());
    let a = project(&shell, "Studio");
    let b = project(&shell, "Field");
    shell.switch_workspace(a).unwrap();
    let (alpha, first) = document(&shell, "First project");
    let (beta, second) = document(&shell, "Second project");
    let (notes, shared) = document(&shell, "Shared notes");
    let (small, user) = document(&shell, "Minimized by the user");
    let initial = arrange(&[
        [500, 800, 4200, 5000],
        [4700, 2200, 4800, 6200],
        [2900, 3300, 3100, 4400],
        [1700, 1300, 3300, 4700],
    ]);
    let clients = roster();
    assert_eq!(clients.len(), 4);
    live.minimize(user);
    until("user minimize", || status(&shell, user, true, false));
    assert!(tasks.assign(user, Some(a)));
    assert!(tasks.assign(first, Some(a)));
    assert!(tasks.assign(second, Some(b)));
    until("only the other project is hidden", || {
        status(&shell, second, true, true) && status(&shell, first, false, false)
    });
    assert!(status(&shell, user, true, false));
    assert!(status(&shell, shared, false, false));
    assert_eq!(windows().len(), 2);
    assert_eq!(roster().len(), 2);
    let active = |id| {
        live.activate(id);
        until("explicit selection", || live.active_id() == Some(id));
    };
    active(first);
    shell.switch_workspace(b).unwrap();
    until("Studio parked and Field returned", || {
        status(&shell, second, false, false) && status(&shell, first, true, true)
    });
    active(second);
    // A delayed activation request from a separate client must not bring
    // a hidden app forward or turn a user-minimized one into a parked one.
    let observer = crate::windows::Windows::new(true);
    assert!(observer.supported() && !observer.manages_projects());
    until("independent observer", || observer.list().len() == 4);
    for title in ["Minimized by the user", "First project"] {
        let target = observer
            .list()
            .into_iter()
            .find(|w| w.title == title)
            .unwrap();
        observer.activate(target.id);
        pump(140);
        assert!(
            status(&shell, user, true, false),
            "user minimize survives a stale request"
        );
        assert!(status(&shell, first, true, true));
        assert_eq!(live.active_id(), Some(second));
    }
    shell.switch_workspace(a).unwrap();
    until("previous Studio focus returned", || {
        live.active_id() == Some(first)
    });
    assert!(status(&shell, user, true, false));
    assert!(status(&shell, shared, false, false));
    similar(initial[0], windows()[0].slot.rect);
    shell.switch_workspace(b).unwrap();
    until("previous Field focus returned", || {
        live.active_id() == Some(second)
    });
    similar(initial[1], windows()[0].slot.rect);
    assert!(!tasks.cycle_ids().contains(&first));
    for _ in 0..3 {
        shell.switch_workspace(a).unwrap();
        shell.switch_workspace(b).unwrap();
    }
    until("rapid switches settle", || {
        status(&shell, second, false, false) && status(&shell, first, true, true)
    });
    assert!(tasks.set_project_options(false, false));
    until("hiding disabled", || status(&shell, first, false, false));
    assert_eq!(windows().len(), 2, "keep inactive frames out of layouts");
    assert_eq!(
        roster().len(),
        2,
        "keep inactive frames out of Window Tools"
    );
    assert!(tasks.set_project_options(true, true));
    until("hiding enabled", || status(&shell, first, true, true));
    assert!(tasks.assign(first, None));
    until("shared immediately", || status(&shell, first, false, false));
    assert!(tasks.assign(first, Some(a)));
    until("assigned away again", || status(&shell, first, true, true));
    shell.archive_workspace(a).unwrap();
    until("archived windows released", || {
        status(&shell, first, false, false) && tasks.matches_window(first, None)
    });
    assert!(status(&shell, user, true, false));
    assert!(tasks.assign(first, Some(0)));
    until("ready for shell restart", || {
        status(&shell, first, true, true)
    });
    live.disconnect_for_test();
    until("compositor releases abandoned assignment", || {
        let ids = observer.unminimized_ids();
        ids.len() == 3
            && observer
                .list()
                .iter()
                .any(|task| task.title == "Minimized by the user" && task.minimized)
    });
    assert_eq!(roster().len(), 3);
    for window in [alpha, beta, notes, small] {
        window.close();
    }
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested project_window_families"]
fn project_window_families() {
    let shell = private_shell("project-window-families");
    if !shell.nested {
        return;
    }
    let tasks = shell.taskbar().tasks();
    let live = shell.taskbar().windows();
    assert!(live.manages_projects());
    let away = project(&shell, "Away");
    shell.switch_workspace(0).unwrap();
    let (editor, first) = document(&shell, "Editor");
    let (browser, second) = document(&shell, "Browser");
    let list = roster();
    let (a, b) = (list[0].instance, list[1].instance);
    let hidden = || status(&shell, first, true, true) && status(&shell, second, true, true);
    let visible = || status(&shell, first, false, false) && status(&shell, second, false, false);
    change(Tool::Link(a, b));
    assert!(tasks.assign(first, Some(away)));
    until("link follows its assigned peer", || {
        hidden() && tasks.matches_window(second, Some(away))
    });
    assert!(roster().is_empty());
    shell.switch_workspace(away).unwrap();
    until("linked frames return", visible);
    assert_ne!(roster()[0].group, 0);
    change(Tool::Unlink(a));
    change(Tool::AddTab(a, b));
    assert!(tasks.assign(second, Some(0)));
    until("every tab follows the assigned frame", || {
        hidden() && tasks.matches_window(first, Some(0))
    });
    shell.switch_workspace(0).unwrap();
    until("stack returns", visible);
    let stack = roster();
    assert_eq!(stack.len(), 1);
    assert_eq!(stack[0].tabs, 2);
    change(Tool::Separate(stack[0].instance));
    assert!(tasks.assign(second, None));
    editor.maximize();
    until("maximized", || {
        live.list().iter().any(|w| w.id == first && w.maximized)
    });
    shell.switch_workspace(away).unwrap();
    until("maximized window hidden", || {
        status(&shell, first, true, true)
    });
    shell.switch_workspace(0).unwrap();
    until("maximized window restored", || {
        live.list()
            .iter()
            .any(|w| w.id == first && w.maximized && !w.minimized)
    });
    editor.unmaximize();
    pump(320);
    editor.fullscreen();
    let full = || {
        live.list()
            .iter()
            .any(|w| w.id == first && w.fullscreen && !w.minimized)
    };
    until("fullscreen", full);
    shell.switch_workspace(away).unwrap();
    until("fullscreen hidden", || status(&shell, first, true, true));
    shell.switch_workspace(0).unwrap();
    until("fullscreen restored", full);
    editor.unfullscreen();
    pump(320);
    shell.switch_workspace(away).unwrap();
    until("parent already hidden", || {
        status(&shell, first, true, true)
    });
    let dialog = gtk::Window::new(gtk::WindowType::Toplevel);
    dialog.set_title("Save changes?");
    dialog.set_modal(true);
    dialog.set_transient_for(Some(&editor));
    dialog.show_all();
    until("modal child assigned with parent", || {
        live.list()
            .iter()
            .any(|w| w.title == "Save changes?" && w.project == Some(0) && w.project_hidden)
    });
    let child = live
        .list()
        .iter()
        .find(|w| w.title == "Save changes?")
        .unwrap()
        .id;
    shell.switch_workspace(0).unwrap();
    until("both parent and dialog return", || {
        status(&shell, child, false, false) && visible()
    });
    assert!(tasks.assign(child, Some(away)));
    until("moving a child moves the parent", || {
        status(&shell, child, true, true) && status(&shell, first, true, true)
    });
    assert!(status(&shell, second, false, false));
    tasks.release_projects();
    until("emergency recovery returns the dialog and parent", || {
        visible() && status(&shell, child, false, false) && tasks.matches_window(first, None)
    });
    dialog.close();
    editor.close();
    browser.close();
    shell.window.close();
}
