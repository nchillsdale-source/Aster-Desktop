//! Commands and app filtering exercise the same dispatch as keyboard input.
//! Use a fixture executable so a stray launch would leave a visible marker.
use super::*;

fn input(shell: &Shell) -> gtk::Entry {
    named(shell, "palette-input").unwrap().downcast().unwrap()
}

fn first(shell: &Shell) -> String {
    button(shell, "palette-result-0")
        .accessible()
        .and_then(|a| a.name())
        .unwrap()
        .to_string()
}

#[test]
#[ignore = "requires scripts/test-wayland with an isolated home"]
fn command_palette() {
    use std::fs;
    assert_eq!(
        env::var("XDG_DATA_HOME").as_deref(),
        Ok("/case/fixture/data")
    );
    let apps = Path::new("/case/fixture/data/applications");
    fs::create_dir_all(apps).unwrap();
    let marker = Path::new("/case/fixture/home/palette-test");
    fs::write(apps.join("palette-example.desktop"),
        "[Desktop Entry]\nType=Application\nName=Palette laboratory\nExec=/usr/bin/touch /case/fixture/home/palette-test\n").unwrap();
    // The session package installs Lumen for file associations and other
    // desktops. Aster also offers its own project-aware Lumen action.
    fs::write(
        apps.join("io.asterdesktop.Lumen.desktop"),
        "[Desktop Entry]\nType=Application\nName=Lumen\nExec=/usr/bin/true\n",
    )
    .unwrap();
    let shell = private_shell("palette-tests");
    let open = || {
        press(&shell, Mod::CONTROL_MASK | Mod::SHIFT_MASK, key::p);
        assert_eq!(opened(&shell), Some(Page::Palette));
        assert!(input(&shell).has_focus() || input(&shell).is_focus());
    };
    open();
    assert_eq!(first(&shell), "Open Lumen");
    screenshot(&shell, "command-palette");
    let field = input(&shell);
    let access = field.accessible().unwrap();
    assert_eq!(access.name().as_deref(), Some("Command Palette"));
    assert!(access
        .description()
        .unwrap()
        .starts_with("Open Lumen, 1 of "));
    let move_cursor = |key: gdk::keys::Key| {
        let mut event = gdk::Event::new(gdk::EventType::KeyPress);
        event
            .downcast_mut::<gdk::EventKey>()
            .unwrap()
            .as_mut()
            .keyval = *key;
        assert!(field.emit_by_name::<bool>("key-press-event", &[&event]));
    };
    let first_row = button(&shell, "palette-result-0");
    let second_row = button(&shell, "palette-result-1");
    move_cursor(key::Down);
    assert_eq!(first_row, button(&shell, "palette-result-0"));
    assert_eq!(second_row, button(&shell, "palette-result-1"));
    assert!(!first_row.style_context().has_class("selected"));
    assert!(second_row.style_context().has_class("selected"));
    assert!(access
        .description()
        .unwrap()
        .starts_with("Drop-Down Terminal, 2 of "));
    move_cursor(key::Page_Down);
    assert_ne!(first_row, button(&shell, "palette-result-0"));
    move_cursor(key::Page_Up);
    move_cursor(key::Up);
    assert_eq!(first(&shell), "Open Lumen");
    assert!(button(&shell, "palette-result-0")
        .style_context()
        .has_class("selected"));
    field.set_text("lumen");
    assert_eq!(first(&shell), "Open Lumen");
    assert!(named(&shell, "palette-result-1").is_none());
    field.set_text("volumen");
    assert_eq!(first(&shell), "Sound");
    for query in ["A–Z", "A-Z", "by app type", "All Apps", "Todas"] {
        field.set_text(query);
        assert_eq!(first(&shell), "Start Menu", "{query}");
    }
    field.set_text("scientific calculator");
    assert_eq!(first(&shell), "Widgets");
    field.set_text("fingerprint");
    assert_eq!(first(&shell), "Lock Screen");
    field.set_text("lumen thumbnails");
    assert_eq!(first(&shell), "Lumen");
    assert!(access.description().unwrap().starts_with("Lumen, 1 of "));
    field.set_text("miniaturas de archivos");
    assert_eq!(first(&shell), "Lumen");
    field.set_text("wobbly windows");
    assert_eq!(first(&shell), "Desktop Effects");
    field.set_text("opacidad al arrastrar");
    assert_eq!(first(&shell), "Desktop Effects");
    field.set_text("plain text that cannot match");
    assert!(named(&shell, "palette-result-0").is_none());
    assert_eq!(access.description().as_deref(), Some("No results"));
    field.emit_activate();
    assert_eq!(opened(&shell), Some(Page::Palette));
    field.set_text("palette laboratory");
    assert_eq!(first(&shell), "Palette laboratory");
    assert!(!marker.exists());
    for (query, target) in [
        ("files", "Open Lumen"),
        ("folder", "Open Lumen"),
        ("clock", "Calendar"),
    ] {
        field.set_text(query);
        assert_eq!(first(&shell), target, "{query}");
    }
    for query in [
        "renderer",
        "window renderer",
        "window gpu",
        "renderizador de ventanas",
        "GPU de ventanas",
    ] {
        field.set_text(query);
        assert_eq!(first(&shell), "Desktop Effects", "{query}");
    }
    for query in ["wallpaper GPU", "gpu"] {
        field.set_text(query);
        assert_eq!(first(&shell), "Graphics", "{query}");
    }
    field.emit_activate();
    pump(130);
    assert!(named(&shell, "settings-page-graphics").is_some());
    field.set_text("Palette laboratory");
    field.emit_activate();
    assert!(!marker.exists(), "a detached entry cannot launch an app");
    // Passing through the palette must keep the Settings instance and
    // its permission drafts alive, just like switching via Overview.
    let surface = shell.popup.borrow().as_ref().unwrap().surface.clone();
    open();
    assert!(surface.is_mapped() && shell.minimized.borrow().is_empty());
    input(&shell).set_text("gpu");
    input(&shell).emit_activate();
    pump(120);
    assert_eq!(shell.popup.borrow().as_ref().unwrap().surface, surface);
    assert!(shell.minimized.borrow().is_empty());
    shell.close();
    open();
    input(&shell).set_text("project actions");
    input(&shell).emit_activate();
    pump(120);
    assert_eq!(opened(&shell), Some(Page::Agents));
    assert!(!shell.project().access.edits && !shell.project().access.commands);
    assert_eq!(shell.job_count(0), 0);
    shell.close();
    let drawer = shell.terminal.widget().downcast::<gtk::Notebook>().unwrap();
    if shell.nested {
        shell.terminal();
        until("terminal in front of apps", || {
            drawer.n_pages() == 1 && shell.terminal.is_visible()
        });
    }
    open();
    click(&shell, "palette-apps");
    input(&shell).set_text("lumen");
    assert_eq!(first(&shell), "Lumen");
    input(&shell).set_text("palette lab");
    input(&shell).emit_activate();
    until("launch from palette", || marker.exists());
    assert_eq!(opened(&shell), None);
    if shell.nested {
        assert!(!shell.terminal.is_visible());
        assert_eq!(drawer.n_pages(), 1, "yielding focus keeps terminal tabs");
    }
    let folder = glib::home_dir().join("Bright studio");
    fs::create_dir_all(&folder).unwrap();
    shell.open_project(&folder, "Bright studio").unwrap();
    let id = shell.project().id;
    shell.switch_workspace(0).unwrap();
    open();
    click(&shell, "palette-projects");
    input(&shell).set_text("bright");
    assert_eq!(first(&shell), "Bright studio");
    screenshot(&shell, "palette-projects");
    input(&shell).emit_activate();
    pump(130);
    assert_eq!(shell.project().id, id);
    assert_eq!(opened(&shell), None);
    shell.show(Page::Menu);
    pump(130);
    click(&shell, "open-command-palette");
    input(&shell).set_text("Describe what changed in the application");
    click(&shell, "palette-draft");
    assert_eq!(opened(&shell), Some(Page::Agents));
    assert_eq!(shell.job_count(id), 0);
    shell.close();
    shell.show(Page::Quick);
    pump(160);
    let browser = named(&shell, "application-browser").unwrap();
    let search = tree(&browser)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Entry>().ok())
        .unwrap();
    search.set_text("lumen");
    assert_eq!(
        tree(&browser)
            .iter()
            .filter(|w| w.style_context().has_class("launch-app")
                && w.tooltip_text().as_deref() == Some("Lumen"))
            .count(),
        1
    );
    click(&shell, "open-command-palette");
    click(&shell, "palette-settings");
    input(&shell).set_text("lumen");
    assert_eq!(first(&shell), "Lumen");
    input(&shell).emit_activate();
    pump(120);
    assert!(named(&shell, "settings-lumen-thumbnails").is_some());
    shell.close();
    open();
    click(&shell, "palette-settings");
    input(&shell).set_text("project apps");
    assert_eq!(first(&shell), "Project Apps");
    input(&shell).emit_activate();
    pump(120);
    assert!(named(&shell, "settings-page-project-apps").is_some());
    shell.close();
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(210);
        shell.present("palette");
        pump(125);
        assert_eq!(opened(&shell), Some(Page::Palette));
        screenshot(&shell, "palette-compact");
    }
    shell.window.close();
}
