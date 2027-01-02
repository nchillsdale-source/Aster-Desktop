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
    until("workspace filter received keyboard focus", || {
        entry(&shell, "workspace-filter").has_focus()
    });
    click(&shell, "workspace-settings-0");
    for key in ["workspace-name", "workspace-overview", "workspace-files"] {
        assert!(!control(&shell, key).is_sensitive());
    }
    click(&shell, "Back");
    click(&shell, "workspace-open-folder");
    let draft = entry(&shell, "workspace-path");
    let name = entry(&shell, "workspace-name");
    // An unmounted form must retain its entire frame. Hold only a weak
    // reference so this test cannot keep a detached title bar alive.
    let draft_header = control(&shell, "aster-titlebar").downgrade();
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
        assert_eq!(chooser.toplevel(), Some(shell.focus_host().upcast()));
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
    assert!(shell.picker_actions().is_some());
    shell.show(Page::Settings);
    pump(160);
    assert!(picker.is_mapped() && shell.picker_actions().is_none());
    shell.show(Page::Workspaces);
    until("original picker reactivated", || {
        shell.has_popup() && shell.picker_actions().is_some()
    });
    screenshot(&shell, "project-folders");
    press(&shell, Mod::empty(), key::Escape);
    assert!(draft.is_mapped() && !picker.is_mapped());
    assert_eq!(draft_header.upgrade(), named(&shell, "aster-titlebar"));
    assert!(control(&shell, "frame-close").is_sensitive());
    assert!(shell.picker_actions().is_none());
    assert_eq!(draft.text(), "~/Projects");
    assert_eq!(name.text(), "Unfinished name");
    assert!(control(&shell, "workspace-browse").has_focus());

    // The visible Cancel button follows the same path as Escape.
    browse();
    click(&shell, "picker-cancel");
    assert!(draft.is_mapped());
    assert!(draft_header.upgrade().is_some_and(|bar| bar.is_mapped()));
    assert_eq!(name.text(), "Unfinished name");

    // A close or shortcut while browsing must discard the old callback.
    let abandoned = browse();
    let stale = control(&shell, "picker-accept")
        .downcast::<gtk::Button>()
        .unwrap();
    shell.close();
    pump(70);
    assert!(!abandoned.is_mapped());
    assert!(shell.picker_actions().is_none());
    click(&shell, "Projects");
    click(&shell, "workspace-open-folder");
    let path = entry(&shell, "workspace-path");
    let form_header = control(&shell, "aster-titlebar").downgrade();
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
    assert!(form_header.upgrade().is_some_and(|bar| bar.is_mapped()));
    assert!(control(&shell, "frame-maximize").is_sensitive());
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
    assert!(shell.project().access.keep_results);
    assert!(named(&shell, "workspace-clear-history").is_some());
    // Neither Return from the name entry nor a repeated click on the
    // previous Save action may confirm deletion of stored AI history.
    entry(&shell, "workspace-name").emit_activate();
    assert!(shell.project().access.keep_results);
    click(&shell, "workspace-clear-history");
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
    let abandoned = button(&shell, "workspace-confirm-archive");
    click(&shell, "workspace-cancel-archive");
    assert!(!abandoned.is_mapped());
    assert_eq!(shell.project().id, fourth);
    assert!(!shell.project().archived);
    click(&shell, &format!("workspace-archive-{fourth}"));
    // A retained button from a hidden confirmation should never end a
    // project session or discard its drafts.
    let confirm = button(&shell, "workspace-confirm-archive");
    shell.minimize();
    if shell.nested {
        until("native archive dialog minimized", || {
            shell
                .taskbar()
                .windows()
                .list()
                .iter()
                .any(|w| w.title == "Project Workspaces" && w.minimized)
        });
    } else {
        assert!(!confirm.is_mapped());
    }
    confirm.clicked();
    assert_eq!(shell.project().id, fourth);
    assert!(!shell.project().archived);
    shell.show(Page::Workspaces);
    pump(100);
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
    assert!(
        checked(&shell, "workspace-archived"),
        "returning to the project list retains its active filters"
    );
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

#[test]
#[ignore = "scripts/test-wayland [--cosmic] visible_instructions_follow_saved_settings"]
fn visible_instructions_follow_saved_settings() {
    let shell = private_shell("inspect-ai");
    shell.show(Page::Guide(GuideOrigin::Desktop));
    pump(150);
    click(&shell, "guide-inspect");
    let prompt = control(&shell, "guide-prompt")
        .downcast::<gtk::Label>()
        .unwrap();
    let current = || {
        assert!(prompt.is_mapped());
        assert_eq!(
            prompt.text().as_str(),
            crate::guidance::Guide::new(&shell.project(), shell.nested).system()
        );
    };
    current();
    assert!(!prompt.text().contains(crate::guidance::MANUAL));
    shell.show_setting("workspace");
    pump(160);
    let context = control(&shell, "workspace-local-context")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    context.set_active(Some(1));
    current();
    click(&shell, "workspace-save");
    current();
    assert!(prompt.text().contains(crate::guidance::MANUAL));
    click(&shell, "workspace-local-ai");
    current();
    click(&shell, "workspace-save");
    current();
    assert!(prompt.text().contains("Local AI: off"));
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] workspace_permissions"]
fn workspace_permissions() {
    let shell = private_shell("workspace-permissions");
    let folder = Path::new("/case/fixture/home/Document tools");
    fs::create_dir_all(folder).unwrap();
    shell.open_project(folder, "Document tools").unwrap();
    let before = shell.project();
    shell.show(Page::Workspaces);
    pump(100);
    shell.minimize();
    let revision = shell.workspace_revision.get();
    let minimized = || {
        if shell.nested {
            shell
                .taskbar()
                .windows()
                .list()
                .iter()
                .any(|w| w.title == "Project Workspaces" && w.minimized)
        } else {
            shell.minimized.borrow().len() == 1
        }
    };
    until("Project Workspaces minimized", minimized);
    shell.show_setting("workspace");
    pump(160);
    let state = || {
        control(&shell, "workspace-dirty")
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
    };
    assert_eq!(state(), "Saved");
    assert!(!control(&shell, "workspace-save").is_sensitive());
    assert!(!control(&shell, "workspace-cancel").is_sensitive());
    entry(&shell, "workspace-name").set_text("Text tools");
    click(&shell, "workspace-files");
    click(&shell, "workspace-edits");
    click(&shell, "workspace-commands");
    assert_eq!(state(), "Unsaved Changes");
    assert!(!control(&shell, "workspace-manage").is_sensitive());
    assert_eq!(before, shell.project());
    screenshot(&shell, "workspace-permissions");
    super::settings::visit(&shell, "mcp");
    super::settings::visit(&shell, "workspace");
    assert!(checked(&shell, "workspace-commands"));
    click(&shell, "workspace-cancel");
    assert_eq!(before, shell.project());
    assert!(!checked(&shell, "workspace-files"));
    assert!(!checked(&shell, "workspace-edits"));
    assert!(!checked(&shell, "workspace-commands"));
    assert_eq!(entry(&shell, "workspace-name").text(), before.name);
    assert_eq!(state(), "Saved");
    // Changing only the local limit must be keyboard accessible and
    // reversible. Pausing local AI leaves the draft preference intact.
    let context = control(&shell, "workspace-local-context")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    let pending = control(&shell, "workspace-local-context-pending");
    assert_eq!(context.active_text().as_deref(), Some("8K tokens"));
    assert!(context.is_sensitive());
    context.grab_focus();
    pump(90);
    send_key(&shell, key::Down);
    assert_eq!(context.active_text().as_deref(), Some("16K tokens"));
    assert!(pending.is_mapped());
    assert_eq!(state(), "Unsaved Changes");
    assert!(control(&shell, "workspace-save").is_sensitive());
    assert_eq!(before, shell.project());
    screenshot(&shell, "workspace-context");
    click(&shell, "workspace-local-ai");
    assert!(!context.is_sensitive());
    assert_eq!(context.active(), Some(1));
    click(&shell, "workspace-cancel");
    assert!(context.is_sensitive());
    assert_eq!(context.active(), Some(0));
    assert!(!pending.is_mapped());
    context.set_active(Some(1));
    click(&shell, "workspace-save");
    assert_eq!(shell.project().access.local_context.tokens(), Some(16384));
    assert_eq!(shell.workspace_revision.get(), revision);
    assert!(minimized(), "context-only edit preserves minimized tools");
    saved_project(&shell);
    context.set_active(Some(2));
    click(&shell, "workspace-files");
    click(&shell, "workspace-edits");
    click(&shell, "workspace-history");
    click(&shell, "workspace-save");
    assert!(shell.project().access.keep_results);
    assert_ne!(shell.workspace_revision.get(), revision);
    until("revised grants retired old tools", || !minimized());
    assert_eq!(shell.project().access.local_context.tokens(), Some(32768));
    assert!(!pending.is_mapped());
    assert_eq!(state(), "Saved");

    // A reset now uses the just-saved state. Revoking a prerequisite
    // must clear all dependent grants and warn before deleting history.
    context.set_active(Some(3));
    click(&shell, "workspace-overview");
    assert!(!checked(&shell, "workspace-edits"));
    click(&shell, "workspace-history");
    assert!(state().contains("clears stored AI history"));
    click(&shell, "workspace-cancel");
    assert_eq!(context.active(), Some(2));
    assert!(checked(&shell, "workspace-files"));
    assert!(checked(&shell, "workspace-edits"));
    assert!(checked(&shell, "workspace-history"));
    click(&shell, "workspace-external-ai");
    let stale = control(&shell, "workspace-save")
        .downcast::<gtk::Button>()
        .unwrap();
    shell.close();
    stale.clicked();
    assert!(!shell.project().access.external_ai);
    saved_project(&shell);
}

/// Exercise the same fixed action rows with both the compact header and
/// expanded category navigation. All fixture strings are synthetic.
#[test]
#[ignore = "scripts/test-wayland [--cosmic] project_permissions_spanish"]
fn project_permissions_spanish() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let data = Path::new("/case/fixture/project-privacy-data");
    env::set_var("XDG_DATA_HOME", data);
    fs::create_dir_all(data.join("applications")).unwrap();
    // GIO detects local folder support through this placeholder. The
    // fixture is never launched, even when we focus its play button.
    fs::write(
        data.join("applications/privacy-editor.desktop"),
        "[Desktop Entry]\nType=Application\nName=Sample editor\nIcon=text-editor\nExec=/usr/bin/false %f\n",
    ).unwrap();
    let shell = private_shell("project-privacy-es");
    let path = Path::new("/case/fixture/home/Sample project");
    fs::create_dir_all(path).unwrap();
    shell.open_project(path, "Studio review").unwrap();
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();

    // Use the real size policy, high contrast stylesheet and localized
    // buttons. These settings belong only to the disposable test profile.
    shell.show_setting("accessibility");
    pump(160);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    assert_eq!(crate::accessibility::reading_width(125), 100);
    assert!(checked(&shell, "access-contrast"));
    shell.close();
    pump(100);

    let text = |name: &str| {
        control(&shell, name)
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
    };
    let access = |name: &str| control(&shell, name).accessible().unwrap().name().unwrap();
    for (width, height, kind) in [(700, 450, "compact"), (1120, 690, "wide")] {
        config::save(
            "settings-window",
            &serde_json::json!({"width":width,"height":height}),
        )
        .unwrap();
        shell.show_setting("workspace");
        pump(185);
        let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
        assert_eq!(
            (frame.allocated_width(), frame.allocated_height()),
            (width, height)
        );
        let fits = |id: &str| {
            assert_eq!(
                (frame.allocated_width(), frame.allocated_height()),
                (width, height),
                "unexpected frame resize for {id}"
            );
            let area = control(&shell, id);
            let (x, y) = area.translate_coordinates(&frame, 0, 0).unwrap();
            assert!(
                x >= 0
                    && y >= 0
                    && x + area.allocated_width() <= width - 8
                    && y + area.allocated_height() <= height - 8,
                "{id} at ({x}, {y}) size {} × {} outside {width} x {height}",
                area.allocated_width(),
                area.allocated_height()
            );
        };
        let no_sideways = |id: &str| {
            let scroll = control(&shell, id)
                .ancestor(gtk::ScrolledWindow::static_type())
                .unwrap()
                .downcast::<gtk::ScrolledWindow>()
                .unwrap();
            let h = scroll.hadjustment();
            assert!(
                h.upper() <= h.page_size() + 1.,
                "{id} needs {} for {}",
                h.upper(),
                h.page_size()
            );
        };
        assert_eq!(access("workspace-name"), "Nombre visible");
        assert_eq!(text("workspace-owner"), "Studio review");
        entry(&shell, "workspace-name").set_text("Pending name");
        if shell.nested && kind == "compact" {
            // Resize the native host across the sidebar breakpoint and
            // back without leaving the form or losing an unsaved edit.
            let nav = control(&shell, "settings-group-system");
            click(&shell, "frame-maximize");
            until("expanded Settings navigation", || nav.is_mapped());
            no_sideways("settings-group-system");
            click(&shell, "frame-maximize");
            until("compact Settings navigation", || !nav.is_mapped());
            fits("workspace-save");
            assert_eq!(entry(&shell, "workspace-name").text(), "Pending name");
        }
        click(&shell, "workspace-files");
        click(&shell, "workspace-commands");
        assert_eq!(text("workspace-dirty"), "Cambios sin guardar");
        assert_eq!(text("workspace-files-pending"), "Se activará");
        assert!(access("workspace-commands").contains("Se activará"));
        assert!(!shell.project().access.commands);
        fits("workspace-save");
        fits("workspace-cancel");
        no_sideways("workspace-commands");
        screenshot(&shell, &format!("permissions-es-{kind}"));
        click(&shell, "workspace-cancel");
        assert!(!checked(&shell, "workspace-commands"));
        assert_eq!(entry(&shell, "workspace-name").text(), "Studio review");
        let context = control(&shell, "workspace-local-context")
            .downcast::<gtk::ComboBoxText>()
            .unwrap();
        assert_eq!(access("workspace-local-context"), "Contexto de Ollama");
        context.grab_focus();
        context.set_active(Some(3));
        assert_eq!(context.active_text().as_deref(), Some("Valor del servidor"));
        assert!(access("workspace-local-context").contains("Cambios sin guardar"));
        assert!(context
            .accessible()
            .unwrap()
            .description()
            .unwrap()
            .contains("más memoria"));
        screenshot(&shell, &format!("workspace-context-es-{kind}"));
        fits("workspace-local-context-help");
        fits("workspace-local-context");
        no_sideways("workspace-local-context");
        click(&shell, "workspace-cancel");
        click(&shell, "workspace-history");
        click(&shell, "workspace-save");
        click(&shell, "workspace-history");
        let (save_left, _) = control(&shell, "workspace-save")
            .translate_coordinates(&frame, 0, 0)
            .unwrap();
        click(&shell, "workspace-save");
        assert!(shell.project().access.keep_results);
        // Let GTK recalculate the wrapped warning and both buttons before
        // comparing the new targets against the previous Save position.
        screenshot(&shell, &format!("confirm-history-es-{kind}"));
        fits("workspace-clear-history");
        let clear = control(&shell, "workspace-clear-history");
        let (clear_left, _) = clear.translate_coordinates(&frame, 0, 0).unwrap();
        assert!(
            clear_left + clear.allocated_width() <= save_left,
            "the destructive action overlaps the previous Save target"
        );
        assert!(control(&shell, "workspace-cancel").is_focus());
        assert_eq!(
            button(&shell, "workspace-clear-history").label().as_deref(),
            Some("Guardar y borrar")
        );
        // Changing the draft after a warning withdraws that confirmation.
        click(&shell, "workspace-local-ai");
        assert!(named(&shell, "workspace-clear-history").is_none());
        click(&shell, "workspace-local-ai");
        click(&shell, "workspace-save");
        click(&shell, "workspace-clear-history");
        assert!(!shell.project().access.keep_results);
        super::settings::visit(&shell, "mcp");
        let switch = |id: &str| control(&shell, id).downcast::<gtk::Switch>().unwrap();
        assert_eq!(access("Enable Local MCP"), "Activar MCP local");
        assert!(switch("Allow Desktop Requests")
            .accessible()
            .unwrap()
            .description()
            .unwrap()
            .contains("Ctrl+Alt+M"));
        switch("Enable Local MCP").set_active(true);
        switch("Share Workspace Names").set_active(true);
        switch("Allow Desktop Requests").set_active(true);
        pump(150);
        assert!(text("mcp-disclosure").starts_with("Nombres compartidos"));
        assert_eq!(text("mcp-access"), "Preguntar siempre");
        fits("mcp-disconnect");
        no_sideways("Enable Local MCP");
        screenshot(&shell, &format!("mcp-es-{kind}"));
        click(&shell, "mcp-disconnect");
        assert!(!switch("Share Workspace Names").is_active());
        assert!(!switch("Allow Desktop Requests").is_active());
        super::settings::visit(&shell, "project-apps");
        assert_eq!(access("project-app-search"), "Buscar una app instalada");
        fits("project-app-launch-all");
        no_sideways("project-app-search");
        control(&shell, "project-app-search")
            .downcast::<gtk::SearchEntry>()
            .unwrap()
            .set_text("privacy-editor");
        pump(80);
        let add = "project-app-add-privacy-editor.desktop";
        let send = "project-app-folder-privacy-editor.desktop";
        let play = "project-app-launch-privacy-editor.desktop";
        let remove = "project-app-remove-privacy-editor.desktop";
        assert_eq!(access(add), "Añadir · Sample editor");
        click(&shell, add);
        assert_eq!(access(send), "Pasar carpeta · Sample editor");
        assert_eq!(access(play), "Abrir Sample editor");
        assert_eq!(access(remove), "Quitar de la lista · Sample editor");
        assert!(!checked(&shell, send));
        control(&shell, send).grab_focus();
        click(&shell, send);
        assert!(control(&shell, send).is_focus());
        assert!(text("project-app-folder-note").starts_with("1 app recibirá"));
        assert!(checked(&shell, send));
        no_sideways(send);
        screenshot(&shell, &format!("apps-es-{kind}"));
        click(&shell, remove);
        assert!(!control(&shell, "project-app-launch-all").is_sensitive());
        // Long translated checkbox labels have to wrap at 125%, even
        // after returning from another editor in the same Settings window.
        super::settings::visit(&shell, "ai-tools");
        let recent = "settings-terminal-recent";
        assert!(access(recent).contains("24 líneas"));
        control(&shell, recent).grab_focus();
        pump(165);
        assert!(control(&shell, recent).is_focus());
        fits(recent);
        no_sideways(recent);
        for id in [recent, "settings-model-monitor-refresh"] {
            assert!(control(&shell, id).allocated_height() >= 32, "{id}");
        }
        if kind == "wide" {
            no_sideways("settings-group-system");
        }
        screenshot(&shell, &format!("ai-tools-es-{kind}"));
        shell.close();
        pump(80);
    }
}

/// Block individual atomic writes using directories in this private
/// profile. This simulates two different storage failures without relying
/// on disk exhaustion, file permissions or a particular test UID.
#[test]
#[ignore = "scripts/test-wayland [--cosmic] workspace_history_failure"]
fn workspace_history_failure() {
    let shell = private_shell("workspace-history-fail-safe");
    let folder = Path::new("/case/fixture/home/History fixture");
    fs::create_dir_all(folder).unwrap();
    shell.open_project(folder, "History fixture").unwrap();
    let project = shell.project();
    let id = project.id;
    let mut enabled = project.access;
    enabled.keep_results = true;
    let off = project.access;
    let dir = config::directory_for(id);
    assert!(dir.starts_with("/case/fixture/"));
    let tasks = dir.join("agent-history.json");
    let chats = dir.join("assistant-history.json");
    let blocked = |path: &Path| path.with_added_extension(format!("{}.tmp", std::process::id()));
    let registry_block = blocked(&config::directory().join("workspaces.json"));
    let chat_block = blocked(&chats);
    let retain = || {
        shell.edit_workspace(id, &project.name, enabled).unwrap();
        for key in ["agent-history", "assistant-history"] {
            config::save_for(id, key, &["sample transcript"]).unwrap();
        }
    };
    retain();
    let original = fs::read(&tasks).unwrap();

    // Validation and registry I/O happen before the first history write.
    assert!(shell.edit_workspace(id, "", off).is_err());
    fs::create_dir(&registry_block).unwrap();
    assert!(shell.edit_workspace(id, &project.name, off).is_err());
    fs::remove_dir(&registry_block).unwrap();
    assert!(shell.project().access.keep_results);
    assert!(!shell.workspace_registry().history_pending(id));
    assert_eq!(fs::read(&tasks).unwrap(), original);
    assert_eq!(fs::read(&chats).unwrap(), original);
    saved_project(&shell);

    // Once the decision is saved, failure on the second file leaves an
    // explicit retry, with retention off on disk and in the live shell.
    fs::create_dir(&chat_block).unwrap();
    shell.show_setting("workspace");
    pump(160);
    click(&shell, "workspace-history");
    click(&shell, "workspace-save");
    click(&shell, "workspace-clear-history");
    assert!(named(&shell, "workspace-history-pending").is_some());
    assert!(!control(&shell, "workspace-history").is_sensitive());
    assert!(!shell.project().access.keep_results);
    assert!(shell.workspace_registry().history_pending(id));
    assert_eq!(fs::read(&tasks).unwrap(), b"[]\n");
    assert_eq!(fs::read(&chats).unwrap(), original);
    assert!(shell.edit_workspace(id, &project.name, enabled).is_err());
    saved_project(&shell);
    shell.close();
    shell.show_setting("workspace");
    pump(160);
    assert!(named(&shell, "workspace-history-retry").is_some());
    fs::remove_dir(&chat_block).unwrap();

    // Another read-only caller, e.g. Lumen, must not erase anything.
    assert!(Registry::load().0.history_pending(id));
    assert_eq!(fs::read(&chats).unwrap(), original);
    click(&shell, "workspace-history-retry");
    assert!(!shell.workspace_registry().history_pending(id));
    assert!(control(&shell, "workspace-history").is_sensitive());
    assert!(named(&shell, "workspace-history-pending").is_none());
    assert!(!checked(&shell, "workspace-history"));
    assert_eq!(fs::read(&chats).unwrap(), b"[]\n");
    saved_project(&shell);
    shell.close();

    // A future shell mount can also finish work for an inactive project.
    retain();
    fs::create_dir(&chat_block).unwrap();
    shell.edit_workspace(id, &project.name, off).unwrap();
    fs::remove_dir(&chat_block).unwrap();
    assert!(shell.workspace_registry().history_pending(id));
    shell.switch_workspace(0).unwrap();
    assert!(!shell.workspace_registry().history_pending(id));
    assert_eq!(fs::read(&chats).unwrap(), b"[]\n");
    assert_eq!(fs::read(&tasks).unwrap(), b"[]\n");
    saved_project(&shell);
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn workspace_shortcut_bursts() {
    let shell = private_shell("workspace-shortcut-bursts");
    let add = |name: &str| {
        let path = glib::home_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        shell.open_project(&path, name).unwrap();
        shell.project().id
    };
    let first = add("Design");
    let archived = add("Archive");
    let last = add("Studio");
    shell.archive_workspace(archived).unwrap();
    shell.switch_workspace(0).unwrap();
    let shortcut = |k: gdk::keys::Key| {
        let mut event = gdk::Event::new(gdk::EventType::KeyPress)
            .downcast::<gdk::EventKey>()
            .unwrap();
        event.as_mut().keyval = *k;
        event.as_mut().state = (Mod::CONTROL_MASK | Mod::MOD1_MASK).bits();
        assert!(shell.key(&shell.focus_host(), &event));
    };
    let layers = || {
        shell
            .board
            .canvas
            .children()
            .into_iter()
            .filter(|w| w.widget_name() == "workspace-transition")
            .count()
    };
    // Include reversals before GTK has allocated or drawn a new wallpaper.
    // Every step should be effective immediately with at most one overlay.
    for _ in 0..3 {
        for (key, expected) in [
            (key::Right, first),
            (key::Left, 0),
            (key::Left, last),
            (key::Right, 0),
        ] {
            shortcut(key);
            assert_eq!(shell.project().id, expected);
            assert!(layers() <= 1);
        }
        pump(45);
    }
    shortcut(key::Left);
    assert_eq!(shell.project().id, last);
    assert!(shell.pending_handoff.get().is_some());
    shell.yield_to_application();
    assert!(shell.pending_handoff.get().is_none());
    shortcut(key::Left);
    assert_eq!(shell.project().id, first);
    assert!(shell.pending_handoff.get().is_some());
    shell.end_transitions();
    assert!(shell.pending_handoff.get().is_none());
    assert_eq!(layers(), 0);
    pump(100);
    assert!(shell.workspace_registry().find(archived).unwrap().archived);
    saved_project(&shell);
    shortcut(key::Right);
    until("final shortcut settled", || {
        layers() == 0 && shell.pending_handoff.get().is_none()
    });
    assert_eq!(shell.project().id, last);
    saved_project(&shell);
    shell.window.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn workspace_transitions() {
    use crate::effects::{self, SwitchStyle, Switching};

    let shell = private_shell("workspace-transitions");
    let path = glib::home_dir().join("Design");
    fs::create_dir_all(&path).unwrap();
    let choose = |workspace| {
        assert!(effects::save_choices(
            effects::preferences(),
            Switching {
                workspace,
                duration_ms: 500,
                ..Switching::default()
            }
        ));
    };
    let layers = || {
        shell
            .board
            .canvas
            .children()
            .into_iter()
            .filter(|w| w.widget_name() == "workspace-transition")
            .collect::<Vec<_>>()
    };
    let layer = || {
        let active = layers();
        assert_eq!(active.len(), 1);
        let view = active[0].clone();
        assert!(!view.can_focus() && shell.board.canvas.is_overlay_pass_through(&view));
        assert_ne!(shell.board.canvas.child().unwrap(), view);
        view
    };

    choose(SwitchStyle::Slide);
    shell.open_project(&path, "Design").unwrap();
    let id = shell.project().id;
    assert_ne!(id, 0);
    let first = layer();
    shell.switch_workspace(id).unwrap();
    assert_eq!(
        layer(),
        first,
        "selecting the current project restarted animation"
    );
    screenshot(&shell, "workspace-slide");
    shell.cycle(false);
    assert_eq!(shell.project().id, 0);
    assert!(
        first.parent().is_none(),
        "rapid switching left an old layer above Home"
    );
    let second = layer();
    shell.cycle(true);
    assert_eq!(shell.project().id, id);
    assert!(second.parent().is_none());
    let _ = layer();
    until("slide retired", || layers().is_empty());

    choose(SwitchStyle::Zoom);
    shell.cycle(true);
    let _ = layer();
    screenshot(&shell, "workspace-zoom");
    shell.toggle_gaming_mode();
    assert!(shell.gaming_active());
    until("gaming interrupted motion", || layers().is_empty());
    shell.cycle(false);
    assert!(layers().is_empty());
    assert_eq!(effects::switching().workspace, SwitchStyle::Zoom);
    shell.toggle_gaming_mode();

    // An animated project wallpaper gives its last frame to the switch,
    // but the old player and its animation clock must be released.
    shell.board.use_preset("Northlight").unwrap();
    let playing = || {
        shell
            .board
            .animation_state()
            .is_some_and(|(t, running)| running && t > 0.)
    };
    until("animated workspace", playing);
    let previous = Rc::downgrade(&shell.board.wallpaper_player(&shell.board.canvas).unwrap());
    choose(SwitchStyle::Slide);
    shell.cycle(false);
    assert_eq!(shell.project().id, 0);
    let _ = layer();
    screenshot(&shell, "workspace-animated");
    until("retired player and frame", || {
        previous.upgrade().is_none() && layers().is_empty()
    });

    choose(SwitchStyle::Fade);
    shell.cycle(false);
    let _ = layer();
    until("restored player", playing);
    until("incoming fade completed", || layers().is_empty());
    choose(SwitchStyle::Off);
    shell.cycle(false);
    assert!(layers().is_empty());

    choose(SwitchStyle::Zoom);
    shell.show_setting("accessibility");
    pump(130);
    click(&shell, "access-motion");
    assert!(crate::accessibility::reduce_motion());
    shell.cycle(true);
    assert!(layers().is_empty());
    saved_project(&shell);
    shell.window.close();
}
