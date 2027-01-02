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
    press(&shell, Mod::SUPER_MASK, key::a);
    assert_eq!(opened(&shell), Some(Page::Palette));
    assert!(input(&shell).has_focus() || input(&shell).is_focus());
    press(&shell, Mod::SUPER_MASK, key::a);
    assert_eq!(opened(&shell), None);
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
    field.set_text("lumen downloads");
    assert_eq!(first(&shell), "Browser Downloads");
    field.set_text("lumen queue");
    assert_eq!(first(&shell), "Open Transfer Manager");
    field.set_text("volumen");
    assert_eq!(first(&shell), "Sound");
    field.set_text("lumen glass");
    assert_eq!(first(&shell), "Theme Studio");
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
        ("audio profiles", "Audio Profiles"),
        ("display profiles", "Display Profiles"),
        ("presentation mode", "Presentation Mode"),
        ("desktop time machine", "Desktop Time Machine"),
        ("folder", "Open Lumen"),
        ("clock", "Calendar"),
        ("report a bug", "Report a Bug"),
        ("troubleshoot with assistant", "Troubleshoot with Assistant"),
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

fn palette_key(entry: &gtk::Entry, key: gdk::keys::Key, mods: Mod) {
    let mut event = gdk::Event::new(gdk::EventType::KeyPress);
    let data = event.downcast_mut::<gdk::EventKey>().unwrap().as_mut();
    data.keyval = *key;
    data.state = mods.bits();
    assert!(entry.emit_by_name::<bool>("key-press-event", &[&event]));
}

fn palette_matches(shell: &Shell, first: &str) -> bool {
    named(shell, "palette-result-0")
        .and_then(|w| w.accessible())
        .and_then(|a| a.name())
        .is_some_and(|s| s.starts_with(first))
}

fn file_fixture() {
    assert_eq!(glib::home_dir(), Path::new("/case/fixture/home"));
    for name in [
        "Projects/Harbor/Harbor light.jpg",
        "Projects/Harbor/Harbor light notes.md",
        "Projects/Harbor/Field notes.pdf",
        "Pictures/Harbor light.jpg",
        "Music/Harbor wind.flac",
        "Work/Notes/Harbor trip.ods",
        "Work/Notes/Harbor map.svg",
        "Work/Notes/Harbor itinerary.txt",
        ".test-hidden/Harbor keys.txt",
        "Downloads/Harbor app.desktop",
    ] {
        let file = glib::home_dir().join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file,"[Desktop Entry]\nName=Untrusted\nType=Application\nExec=/usr/bin/touch /case/fixture/home/executed\n").unwrap();
    }
}

#[test]
#[ignore = "scripts/test-wayland [--nested] palette_file_search"]
fn palette_file_search() {
    use crate::file_search::Phase;
    let shell = private_shell("palette-file-tests");
    file_fixture();
    let search = &shell.file_search;
    let open = || {
        shell.show(Page::Palette);
        pump(110);
        input(&shell)
    };
    let field = open();
    field.set_text("ha");
    pump(200);
    assert_eq!(search.status().phase, Phase::Idle, "short mixed query");
    field.set_text("harbor light");
    field.set_text("field notes.pdf");
    until("mixed file match", || {
        palette_matches(&shell, "Field notes.pdf")
    });
    assert!(first(&shell).contains("~/Projects/Harbor"));
    assert!(field.has_focus() || field.is_focus());
    until("index ready", || search.status().phase == Phase::Ready);
    let revision = search.status().revision;
    pump(1100);
    assert_eq!(
        revision,
        search.status().revision,
        "idle query cannot reindex"
    );
    field.set_text("folder");
    pump(300);
    assert_eq!(first(&shell), "Open Lumen");
    palette_key(&field, key::f, Mod::CONTROL_MASK);
    assert!(button(&shell, "palette-files")
        .style_context()
        .has_class("selected"));
    field.set_text("harbor");
    until("dedicated file results", || {
        palette_matches(&shell, "Harbor ·")
    });
    assert!(named(&shell, "palette-file-status").is_some());
    assert!(named(&shell, "palette-file-reveal").is_some());
    let viewport = named(&shell, "palette-results")
        .unwrap()
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    assert!(
        viewport.allocated_height() >= 3 * button(&shell, "palette-result-0").allocated_height(),
        "not enough of the results list is visible"
    );
    screenshot(&shell, "palette-files");
    let row = button(&shell, "palette-result-0");
    palette_key(&field, key::Down, Mod::empty());
    assert_eq!(row, button(&shell, "palette-result-0"));
    assert!(field
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains("2 of"));
    palette_key(&field, key::Page_Down, Mod::empty());
    assert_ne!(row, button(&shell, "palette-result-0"));
    palette_key(&field, key::Page_Up, Mod::empty());
    let focused = button(&shell, "palette-result-1");
    focused.grab_focus();
    let expected = focused.accessible().unwrap().name().unwrap();
    std::fs::write(glib::home_dir().join("Harbor.pdf"), "").unwrap();
    search.start(true);
    until("focused match survives a new higher-ranked file", || {
        let current = button(&shell, "palette-result-2");
        current.is_focus() && current.accessible().unwrap().name().as_ref() == Some(&expected)
    });
    field.grab_focus();
    field.set_text("Harbor keys");
    pump(400);
    assert!(named(&shell, "palette-result-0").is_none());
    field.set_text("Harbor app.desktop");
    until("launcher shown only", || {
        palette_matches(&shell, "Harbor app.desktop")
    });
    assert!(first(&shell).contains("Show in Folder"));
    std::fs::remove_file(glib::home_dir().join("Downloads/Harbor app.desktop")).unwrap();
    field.emit_activate();
    pump(300);
    assert_eq!(opened(&shell), Some(Page::Palette));
    assert!(named(&shell, "palette-result-0").is_none());
    assert!(!glib::home_dir().join("executed").exists());
    let file = glib::home_dir().join("Work/Notes/Expedition.txt");
    std::fs::write(&file, "local").unwrap();
    field.set_text("expedition.txt");
    palette_key(&field, key::F5, Mod::empty());
    until("new file after refresh", || {
        palette_matches(&shell, "Expedition.txt")
    });
    click(&shell, "palette-file-settings");
    until("file search preferences", || {
        named(&shell, "file-search-enabled").is_some()
    });
    screenshot(&shell, "file-search-settings");
    click(&shell, "file-search-all");
    assert!(!search.preferences().in_all);
    click(&shell, "file-search-hidden");
    until("stale scope purged", || {
        search.status().phase == Phase::Idle
    });
    let field = open();
    field.set_text("harbor keys");
    pump(250);
    assert!(named(&shell, "palette-result-0").is_none());
    click(&shell, "palette-files");
    until("hidden names explicitly enabled", || {
        palette_matches(&shell, "Harbor keys.txt")
    });
    click(&shell, "palette-file-settings");
    click(&shell, "file-search-enabled");
    until("disabled index cleared", || {
        search.status().phase == Phase::Idle
    });
    assert!(!search.preferences().enabled);
    let saved = crate::file_search::Search::new();
    assert_eq!(saved.preferences(), search.preferences());
    assert!(!button(&shell, "file-search-refresh").is_sensitive());
    assert_eq!(
        std::fs::read_dir(glib::user_cache_dir().join("aster-desktop/file-search"))
            .unwrap()
            .count(),
        0
    );
    let field = open();
    click(&shell, "palette-files");
    field.set_text("Expedition");
    pump(300);
    assert!(named(&shell, "palette-result-0").is_none());
    assert!(file.exists());
    assert!(!button(&shell, "palette-file-refresh").is_sensitive());
    shell.close();
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] palette_files_scaled"]
fn palette_files_scaled() {
    let shell = private_shell_at("palette-files-es", 760, 560);
    file_fixture();
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    shell.show_setting("accessibility");
    pump(135);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.close();
    shell.show(Page::Palette);
    pump(110);
    let field = input(&shell);
    palette_key(&field, key::f, Mod::CONTROL_MASK);
    field.set_text("harbor");
    until("scaled file match", || palette_matches(&shell, "Harbor ·"));
    pump(170);
    let page = named(&shell, "aster-palette").unwrap();
    for id in [
        "palette-files",
        "palette-projects",
        "palette-result-0",
        "palette-file-settings",
        "palette-draft",
        "palette-count",
    ] {
        let w = named(&shell, id).unwrap();
        let (x, y) = w.translate_coordinates(&page, 0, 0).unwrap();
        assert!(
            x >= 0
                && y >= 0
                && x + w.allocated_width() <= page.allocated_width()
                && y + w.allocated_height() <= page.allocated_height(),
            "{id} {x} {y} {}x{} in {}x{}",
            w.allocated_width(),
            w.allocated_height(),
            page.allocated_width(),
            page.allocated_height()
        );
    }
    assert_eq!(
        button(&shell, "palette-files").label().as_deref(),
        Some("Archivos")
    );
    assert!(field.has_focus() || field.is_focus());
    let viewport = named(&shell, "palette-results")
        .unwrap()
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    assert!(
        viewport.allocated_height() >= 3 * button(&shell, "palette-result-0").allocated_height(),
        "not enough of the results list is visible"
    );
    screenshot(&shell, "palette-files-scaled-es");
    click(&shell, "palette-file-settings");
    until("settings in Spanish", || {
        named(&shell, "file-search-drives").is_some()
    });
    screenshot(&shell, "file-search-settings-es");
    shell.window.close();
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn palette_advanced_search() {
    advanced(false);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn palette_advanced_scaled() {
    advanced(true);
}

fn advanced(scaled: bool) {
    use crate::file_search::{
        filters::{Category, Period},
        Phase,
    };
    let shell = if scaled {
        private_shell_at("file-filters-es", 760, 560)
    } else {
        private_shell("file-filters")
    };
    file_fixture();
    let mut book = crate::workspaces::Registry::default();
    book.open(&glib::home_dir().join("Projects/Harbor"), "Harbor")
        .unwrap();
    book.save(&crate::workspaces::Registry::default()).unwrap();
    let before = std::fs::read(crate::config::directory().join("workspaces.json")).unwrap();
    if scaled {
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        crate::locale::initialize();
        shell.show_setting("accessibility");
        pump(150);
        click(&shell, "access-size-125");
        click(&shell, "access-contrast");
        shell.close();
    }
    let entry = |id: &str| named(&shell, id).unwrap().downcast::<gtk::Entry>().unwrap();
    let combo = |id: &str| {
        named(&shell, id)
            .unwrap()
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
    };
    let capture = |name: &str| {
        screenshot(
            &shell,
            &format!("palette-advanced-{name}{}", if scaled { "-es" } else { "" }),
        )
    };
    shell.show(Page::Palette);
    pump(150);
    let field = input(&shell);
    palette_key(&field, key::g, Mod::CONTROL_MASK);
    until("filter form", || {
        named(&shell, "palette-file-editor").is_some()
    });
    assert!(entry("search-filter-name").is_focus());
    let scope = combo("search-filter-location");
    until("project choice", || {
        scope.model().unwrap().iter_n_children(None) >= 3
    });
    assert_eq!(shell.file_search.status().phase, Phase::Idle);
    scope.set_active(Some(2));
    assert!(scope.active_text().unwrap().contains("Harbor"));
    combo("search-filter-type").set_active(Some(Category::Images as u32));
    combo("search-filter-modified").set_active(Some(Period::Today as u32));
    entry("search-filter-min").set_text("1 B");
    entry("search-filter-max").set_text("2 MB");
    capture("filters");
    if scaled {
        assert_eq!(
            button(&shell, "search-filter-reset").label().as_deref(),
            Some("Quitar filtros")
        );
    }
    for id in [
        "search-filter-apply",
        "search-filter-cancel",
        "search-filter-reset",
        "search-filter-min",
        "search-filter-type",
    ] {
        let page = named(&shell, "palette-file-editor").unwrap();
        let w = named(&shell, id).unwrap();
        let (x, y) = w.translate_coordinates(&page, 0, 0).unwrap();
        assert!(
            x >= 0 && x + w.allocated_width() <= page.allocated_width(),
            "{id} outside width"
        );
        if id.contains("apply") || id.contains("cancel") || id.contains("reset") {
            assert!(
                y >= 0 && y + w.allocated_height() <= page.allocated_height(),
                "{id} outside height"
            );
        }
        assert!(w.accessible().unwrap().name().is_some());
    }
    entry("search-filter-max").set_text("0");
    click(&shell, "search-filter-apply");
    assert!(named(&shell, "search-filter-warning").is_some());
    entry("search-filter-max").set_text("2 MB");
    assert!(named(&shell, "search-filter-warning").is_none());
    combo("search-filter-modified").set_active(Some(Period::Custom as u32));
    entry("search-filter-from").set_text("2024-01-01");
    entry("search-filter-to").set_text("2024-00-01");
    click(&shell, "search-filter-apply");
    assert!(entry("search-filter-to").is_focus());
    capture("date-warning");
    let date = entry("search-filter-to");
    let viewport = date.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let (_, top) = date.translate_coordinates(&viewport, 0, 0).unwrap();
    assert!(
        top >= 0 && top + date.allocated_height() <= viewport.allocated_height(),
        "focused date clipped {top} + {} in {}",
        date.allocated_height(),
        viewport.allocated_height()
    );
    combo("search-filter-modified").set_active(Some(Period::Today as u32));
    entry("search-filter-max").emit_activate();
    until("combined project, type, date and size filter", || {
        palette_matches(&shell, "Harbor light.jpg")
    });
    until("index ready", || {
        shell.file_search.status().phase == Phase::Ready
    });
    assert!(field.text().is_empty() && field.is_focus());
    assert!(first(&shell).contains("Projects/Harbor"));
    assert!(named(&shell, "palette-result-1").is_none());
    capture("results");
    click(&shell, "palette-file-filters");
    click(&shell, "search-filter-reset");
    press(&shell, Mod::empty(), key::Escape);
    until("cancel restores previous query", || {
        palette_matches(&shell, "Harbor light.jpg")
    });
    assert!(field.is_focus());
    let project = glib::home_dir().join("Projects/Harbor");
    let moved = project.with_file_name("Moved");
    std::fs::rename(&project, &moved).unwrap();
    field.set_text("harbor");
    until("stale project offers recovery", || {
        named(&shell, "palette-file-status")
            .and_downcast::<gtk::Label>()
            .is_some_and(|label| label.text().contains("Ctrl+G"))
    });
    assert!(named(&shell, "palette-result-0").is_none());
    capture("unavailable");
    click(&shell, "palette-file-filters");
    let scope = combo("search-filter-location");
    until("stale selection still shown and marked", || {
        scope.active_text().is_some_and(|title| {
            title.starts_with(if scaled {
                "No disponible"
            } else {
                "Unavailable"
            }) && title.contains("Harbor")
        })
    });
    assert_eq!(scope.active(), Some(1));
    capture("stale");
    std::fs::rename(&moved, &project).unwrap();
    click(&shell, "search-filter-reset");
    entry("search-filter-name").set_text("");
    click(&shell, "search-filter-apply");
    assert!(named(&shell, "palette-result-0").is_none());
    field.set_text("harbor light");
    until("reset includes both folders", || {
        named(&shell, "palette-result-2").is_some()
    });
    assert_eq!(
        before,
        std::fs::read(crate::config::directory().join("workspaces.json")).unwrap()
    );
    click(&shell, "palette-file-settings");
    until("saved searches in settings", || {
        named(&shell, "file-search-saved").is_some()
    });
    click(&shell, "settings-lumen-saved-searches");
    let saved: serde_json::Value = crate::config::load("lumen-tools");
    assert_eq!(saved["saved_searches"], false);
    button(&shell, "file-search-saved").grab_focus();
    capture("settings");
    shell.window.close();
}
