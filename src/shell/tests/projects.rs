//! Use a real shell and GTK controls with private folders and a virtual
//! compositor. The fixture never needs a model, network or host clipboard.
use super::*;
use crate::{config, workspaces::Registry};
use std::fs;

fn control(shell: &Shell, name: &str) -> gtk::Widget {
    all_widgets(shell)
        .into_iter()
        .find(|widget| widget.widget_name() == name)
        .unwrap_or_else(|| panic!("missing workspace control {name}"))
}

fn entry(shell: &Shell, name: &str) -> gtk::Entry {
    control(shell, name).downcast().unwrap()
}

fn checked(shell: &Shell, name: &str) -> bool {
    control(shell, name)
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active()
}

fn open_folder(shell: &Shell, path: &str, name: &str) {
    click(shell, "workspace-open-folder");
    assert!(!control(shell, "workspace-open").is_sensitive());
    // Insert the entire path as one paste, including spaces. Do not route
    // text through a compositor-wide clipboard or simulate hardware typing.
    entry(shell, "workspace-path").insert_text(path, &mut 0);
    entry(shell, "workspace-name").set_text(name);
    click(shell, "workspace-open");
    assert_eq!(opened(shell), None);
}

fn saved_project(shell: &Shell) {
    let (saved, warning) = Registry::load();
    assert!(warning.is_none(), "{warning:?}");
    assert_eq!(saved, shell.workspace_registry());
    assert_eq!(saved.active(), &shell.project());
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn project_workspaces() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/projects-config");
    // The browser must stay dark even if the host uses a light GTK theme.
    env::set_var("GTK_THEME", "Breeze");
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let shortcut = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    let root = Path::new("/case/fixture/home/Projects");
    for dir in ["embedding lab", "evals", "dataset-tools", "inference"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    gtk::init().unwrap();
    crate::install_styles();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(1280, 800);
    let shell = Shell::build(&window, nested);
    assert_eq!(shell.nested, nested);
    window.show_all();
    pump(300);

    // The first project opens on an empty folder. Aster keeps its settings
    // outside the project, and Home cannot implicitly inspect the home dir.
    assert_eq!(shell.project().id, 0);
    click(&shell, "Projects");
    assert_eq!(opened(&shell), Some(Page::Workspaces));
    assert!(entry(&shell, "workspace-filter").has_focus());
    click(&shell, "workspace-settings-0");
    for key in ["workspace-name", "workspace-overview", "workspace-files"] {
        assert!(!control(&shell, key).is_sensitive());
    }
    click(&shell, "Back");
    click(&shell, "workspace-open-folder");
    let draft = entry(&shell, "workspace-path");
    let name = entry(&shell, "workspace-name");
    draft.set_text("~/Projects");
    name.set_text("Unfinished name");
    let browse = || {
        let form = entry(&shell, "workspace-path");
        click(&shell, "workspace-browse");
        let chooser = all_widgets(&shell)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::FileChooserWidget>().ok())
            .expect("embedded folder browser");
        assert!(chooser.is_mapped() && !form.is_mapped());
        assert_eq!(chooser.toplevel(), Some(shell.controls().clone().upcast()));
        assert_eq!(chooser.action(), gtk::FileChooserAction::SelectFolder);
        assert!(chooser.is_local_only() && !chooser.creates_folders());
        assert!(!gtk::Window::list_toplevels()
            .iter()
            .any(|w| w.is::<gtk::FileChooserDialog>() && w.is_mapped()));
        until("initial folder", || {
            chooser.current_folder().as_deref() == Some(root)
        });
        chooser
    };
    let picker = browse();
    assert!(shell.controls().action_group("aster-picker").is_some());
    screenshot(&shell, "project-folders");
    press(&shell, Mod::empty(), key::Escape);
    assert!(draft.is_mapped() && !picker.is_mapped());
    assert!(shell.controls().action_group("aster-picker").is_none());
    assert_eq!(draft.text(), "~/Projects");
    assert_eq!(name.text(), "Unfinished name");
    assert!(control(&shell, "workspace-browse").has_focus());

    // The visible Cancel button follows the same path as Escape.
    browse();
    click(&shell, "picker-cancel");
    assert!(draft.is_mapped());
    assert_eq!(name.text(), "Unfinished name");

    // A close or shortcut while browsing must discard the old callback.
    let abandoned = browse();
    let stale = control(&shell, "picker-accept")
        .downcast::<gtk::Button>()
        .unwrap();
    shell.close();
    pump(70);
    assert!(!abandoned.is_mapped());
    assert!(shell.controls().action_group("aster-picker").is_none());
    click(&shell, "Projects");
    click(&shell, "workspace-open-folder");
    let path = entry(&shell, "workspace-path");
    path.set_text("~/Projects");
    let project = root.join("embedding lab");
    let chooser = browse();
    assert!(chooser.set_filename(&project));
    until("selected folder", || {
        chooser.filename().as_deref() == Some(&project)
            && control(&shell, "picker-accept").is_sensitive()
    });
    screenshot(&shell, "project-selected");
    if !nested {
        // The action and location must fit after resizing the outer window.
        window.resize(760, 560);
        pump(220);
        for button in ["picker-cancel", "picker-accept"] {
            let button = control(&shell, button);
            let (x, y) = button.translate_coordinates(&window, 0, 0).unwrap();
            assert!(x >= 0 && x + button.allocated_width() <= window.allocated_width());
            assert!(
                y >= 0
                    && y + button.allocated_height()
                        <= window.allocated_height() - shell.taskbar().height()
            );
        }
        assert_eq!(chooser.filename().as_deref(), Some(project.as_path()));
        screenshot(&shell, "project-folders-compact");
        window.resize(1280, 800);
        pump(220);
    }
    stale.clicked();
    assert!(chooser.is_mapped());
    click(&shell, "picker-accept");
    assert_eq!(shell.project().id, 0);
    assert!(path.is_mapped() && path.has_focus());
    assert_eq!(path.text().as_str(), project.to_str().unwrap());
    click(&shell, "workspace-open");
    let first = shell.project().id;
    assert_eq!(shell.project().name, "embedding lab");
    assert_eq!(
        shell.project().root.as_deref(),
        Some(root.join("embedding lab").as_path())
    );
    assert!(!shell.terminal.has_running_sessions());
    assert_eq!(fs::read_dir(root.join("embedding lab")).unwrap().count(), 0);

    press(&shell, shortcut, key::w);
    click(&shell, &format!("workspace-settings-{first}"));
    assert!(checked(&shell, "workspace-overview"));
    assert!(checked(&shell, "workspace-local-ai"));
    assert!(!checked(&shell, "workspace-files"));
    assert!(!checked(&shell, "workspace-history"));
    entry(&shell, "workspace-name").set_text("Embedding Lab");
    click(&shell, "workspace-files");
    click(&shell, "workspace-overview");
    assert!(!control(&shell, "workspace-files").is_sensitive());
    assert!(!checked(&shell, "workspace-files"));
    click(&shell, "workspace-overview");
    click(&shell, "workspace-files");
    click(&shell, "workspace-history");
    click(&shell, "workspace-save");
    assert_eq!(opened(&shell), Some(Page::Workspaces));
    assert_eq!(shell.project().name, "Embedding Lab");
    assert!(shell.project().access.files && shell.project().access.keep_results);
    saved_project(&shell);
    // Disabling retention clears both saved histories without changing
    // the in-memory project identity. No request is sent by this test.
    for key in ["assistant-history", "agent-history"] {
        config::save_for(first, key, &["private fixture"]).unwrap();
    }
    click(&shell, &format!("workspace-settings-{first}"));
    click(&shell, "workspace-history");
    click(&shell, "workspace-save");
    for key in ["assistant-history", "agent-history"] {
        assert_eq!(
            fs::read_to_string(config::directory_for(first).join(format!("{key}.json"))).unwrap(),
            "[]\n"
        );
    }
    press(&shell, Mod::empty(), key::Escape);

    // Park a real terminal, then verify both the UI and the commit boundary
    // refuse to archive it while another workspace is selected.
    press(&shell, Mod::empty(), key::F12);
    pump(220);
    assert!(shell.workspace_busy(first));
    press(&shell, shortcut, key::Left);
    assert_eq!(shell.project().id, 0);
    assert!(!shell.terminal.is_visible());
    click(&shell, "Projects");
    assert!(!control(&shell, &format!("workspace-archive-{first}")).is_sensitive());
    assert!(shell.archive_workspace(first).is_err());
    assert!(shell.workspace_busy(first));
    open_folder(
        &shell,
        root.join("evals").to_str().unwrap(),
        "Model evaluations",
    );
    let second = shell.project().id;
    click(&shell, "Projects");
    open_folder(&shell, "~/Projects/dataset-tools", "Dataset tools");
    let third = shell.project().id;
    click(&shell, "Projects");
    open_folder(&shell, "~/Projects/inference", "Inference server");
    let fourth = shell.project().id;
    click(&shell, "Projects");
    click(&shell, &format!("workspace-archive-{fourth}"));
    click(&shell, "workspace-confirm-archive");
    assert_eq!(shell.project().id, 0);
    assert!(shell.workspace_registry().find(fourth).unwrap().archived);
    assert!(root.join("inference").is_dir());

    press(&shell, shortcut, key::Left);
    assert_eq!(shell.project().id, third, "cycle skips archived workspaces");
    press(&shell, shortcut, key::Right);
    assert_eq!(shell.project().id, 0);
    press(&shell, shortcut, key::Left);
    click(&shell, "Projects");
    assert!(!control(&shell, &format!("workspace-switch-{fourth}")).is_mapped());
    click(&shell, "workspace-archived");
    // Capture both surfaces after the transient switch notification fades.
    let deadline = Instant::now() + Duration::from_secs(5);
    while shell.toast.upgrade().is_some_and(|toast| toast.is_mapped()) {
        assert!(
            Instant::now() < deadline,
            "switch notification did not clear"
        );
        pump(50);
    }
    screenshot(&shell, "workspaces");
    click(&shell, &format!("workspace-settings-{third}"));
    control(&shell, "workspace-overview").grab_focus();
    screenshot(&shell, "workspace-settings");
    click(&shell, "Back");
    click(&shell, "workspace-archived");
    let search = entry(&shell, "workspace-filter");
    search.set_text("INFER server");
    search.emit_activate();
    pump(110);
    assert_eq!(shell.project().id, fourth);
    assert!(!shell.project().archived);
    saved_project(&shell);

    // The same canonical folder also restores a workspace by path.
    click(&shell, "Projects");
    click(&shell, &format!("workspace-archive-{fourth}"));
    click(&shell, "workspace-confirm-archive");
    click(&shell, "Projects");
    open_folder(&shell, "~/Projects/inference", "Another name");
    assert_eq!(shell.project().id, fourth);
    assert_eq!(shell.project().name, "Inference server");

    fs::remove_dir(root.join("evals")).unwrap();
    click(&shell, "Projects");
    click(&shell, &format!("workspace-switch-{second}"));
    assert!(control(&shell, "workspace-error").is_mapped());
    assert_eq!(shell.project().id, fourth);
    fs::create_dir(root.join("evals")).unwrap();
    click(&shell, &format!("workspace-switch-{second}"));
    assert_eq!(shell.project().id, second);
    press(&shell, shortcut, key::Left);
    assert_eq!(shell.project().id, first);
    assert!(shell.project().access.files);
    assert!(!shell.project().access.keep_results);
    press(&shell, Mod::empty(), key::F12);
    pump(200);
    press(&shell, Mod::CONTROL_MASK | Mod::SHIFT_MASK, key::w);
    assert!(!shell.workspace_busy(first));
    saved_project(&shell);
    if !nested {
        window.resize(800, 560);
        pump(180);
        click(&shell, "Projects");
        click(&shell, &format!("workspace-settings-{first}"));
        let save = control(&shell, "workspace-save");
        let (x, y) = save.translate_coordinates(&window, 0, 0).unwrap();
        assert!(x >= 0 && x + save.allocated_width() <= window.allocated_width());
        assert!(
            y >= 0
                && y + save.allocated_height()
                    <= window.allocated_height() - shell.taskbar().height()
        );
        press(&shell, Mod::empty(), key::Escape);
    }
    window.close();
    pump(90);
    assert!(!window.is_mapped());
}
