//! Exercise the real selectors, shortcuts and calendar grid in a disposable
//! profile. No system locales, clock adjustments or running alarms required.
use super::*;

fn label(shell: &Shell, id: &str) -> String {
    named(shell, id)
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .into()
}

fn entry(shell: &Shell) -> gtk::Entry {
    tree(&named(shell, "application-browser").unwrap())
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Entry>().ok())
        .unwrap()
}

fn contains(shell: &Shell, text: &str) -> bool {
    all_widgets(shell)
        .into_iter()
        .filter(WidgetExt::is_mapped)
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .any(|w| w.text() == text)
}

#[test]
#[ignore = "scripts/test-wayland language_and_time in a private display"]
fn language_and_time() {
    let environment = || ["LANG", "LC_ALL", "LC_TIME", "TZ"].map(env::var_os);
    let before = environment();
    let shell = private_shell("language-time");
    assert_eq!(crate::locale::tr("Displays"), "Displays");
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("language");
    pump(210);
    // Changing language must relabel the live desktop without replacing a
    // note's text buffer or changing the user's selection.
    let note = all_widgets(&shell)
        .into_iter()
        .filter(|w| w.is_mapped() && w.style_context().has_class("note-text"))
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    let buffer = note.buffer().unwrap();
    buffer.set_text("Project notes");
    buffer.select_range(&buffer.start_iter(), &buffer.iter_at_offset(7));
    // Hide before the translated form's idle callback, then restore it.
    button(&shell, "Español").clicked();
    shell.minimize();
    pump(130);
    assert!(!shell.has_popup());
    shell.show(Page::Settings);
    pump(95);
    assert_eq!(crate::locale::tr("Displays"), "Pantallas");
    assert!(tree(&shell.taskbar().root).iter().any(|widget| {
        widget.tooltip_text().as_deref() == Some("Desplazar las tareas a la izquierda")
    }));
    assert_eq!(
        button(&shell, "panel-clock").tooltip_text().as_deref(),
        Some("Calendario")
    );
    assert!(note.is_mapped());
    assert_eq!(
        note.accessible().unwrap().name().as_deref(),
        Some("Nota rápida")
    );
    let (a, b) = buffer.selection_bounds().unwrap();
    assert_eq!(buffer.text(&a, &b, false).unwrap(), "Project");
    assert!(contains(&shell, "Nota rápida") && contains(&shell, "Monitor del sistema"));
    assert!(contains(&shell, "Disco"));
    buffer.set_text("");
    pump(70);
    assert!(contains(&shell, "Escribe una nota…"));
    let now = glib::DateTime::now_local().unwrap();
    assert!(contains(&shell, &crate::locale::date(&now, "%A, %B %-d")));
    assert_eq!(crate::locale::week_offset(), 1);
    assert!(label(&shell, "regional-example").contains("Lunes"));
    click(&shell, "Domingo");
    assert_eq!(crate::locale::week_offset(), 0);
    click(&shell, "Lunes");
    click(&shell, "24 horas");
    assert!(shell.taskbar().hours24());
    assert_eq!(label(&shell, "panel-time").len(), 5);
    // The separate panel editor can change the same preference while hidden.
    click(&shell, "frame-minimize");
    shell.show(Page::Taskbar);
    pump(110);
    click(&shell, "Items");
    click(&shell, "24-Hour Clock");
    click(&shell, "Done");
    shell.show(Page::Settings);
    pump(110);
    assert!(!shell.taskbar().hours24());
    assert!(button(&shell, "12 horas")
        .downcast::<gtk::RadioButton>()
        .unwrap()
        .is_active());
    click(&shell, "24 horas");
    click(&shell, "ISO");
    let sample = label(&shell, "regional-example");
    assert!(sample.contains(
        &glib::DateTime::now_local()
            .unwrap()
            .format("%Y-%m-%d")
            .unwrap()
            .to_string()
    ));
    shell.close();
    crate::locale::initialize();
    assert_eq!(crate::locale::week_offset(), 1);
    assert_eq!(crate::locale::tr("Calendar"), "Calendario");
    shell.show_setting("language");
    pump(195);
    screenshot(&shell, "language-compact");
    assert!(contains(&shell, "Idioma y hora"));
    assert!(label(&shell, "regional-example").contains("Lunes"));
    press(&shell, Mod::CONTROL_MASK, key::f);
    for query in ["Pantallas", "displays", "rotación"] {
        let search = named(&shell, "settings-search")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap();
        search.set_text(query);
        pump(90);
        assert!(named(&shell, "settings-nav-displays").is_some(), "{query}");
        assert!(named(&shell, "settings-nav-terminal").is_none());
    }
    shell.close();
    shell.show_setting("session");
    pump(170);
    assert!(label(&shell, "session-preview").starts_with("Tu escritorio actual"));
    assert!(named(&shell, "session-lock-now").is_none());
    shell.close();
    shell.show(Page::Calendar);
    pump(180);
    assert_eq!(
        button(&shell, "calendar-today").label().as_deref(),
        Some("Hoy")
    );
    let grid = named(&shell, "calendar-grid")
        .unwrap()
        .downcast::<gtk::Grid>()
        .unwrap();
    let first = grid
        .child_at(0, 0)
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(first.text(), "lun");
    let cell = grid.child_at(0, 1).unwrap();
    let iso = cell.widget_name();
    let date = iso.strip_prefix("calendar-day-").unwrap();
    let monday = glib::DateTime::from_iso8601(&format!("{date}T12:00:00Z"), None).unwrap();
    assert_eq!(monday.day_of_week(), 1);
    screenshot(&shell, "spanish-calendar");
    click(&shell, "calendar-add-event");
    assert!(contains(&shell, "Nuevo evento"));
    assert_eq!(
        button(&shell, "calendar-save").label().as_deref(),
        Some("Añadir")
    );
    screenshot(&shell, "spanish-event");
    shell.close();
    shell.taskbar().set_hours24(false);
    shell.show(Page::Calendar);
    pump(120);
    click(&shell, "calendar-add-event");
    let digits = named(&shell, "calendar-time")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    let periods = named(&shell, "calendar-time-period")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    digits.set_text("");
    let mut cursor = 0;
    digits.insert_text("1:25 p. m.", &mut cursor);
    assert_eq!(periods.active_text().unwrap(), "p. m.");
    assert_eq!(digits.text(), "1:25");
    assert!(periods.allocated_width() >= periods.preferred_width().0);
    screenshot(&shell, "spanish-event-12h");
    shell.close();
    shell.taskbar().set_hours24(true);
    shell.show(Page::Menu);
    pump(160);
    assert_eq!(
        entry(&shell).placeholder_text().as_deref(),
        Some("Buscar apps")
    );
    assert_eq!(
        button(&shell, "start-aster-settings").label().as_deref(),
        Some("Ajustes de Aster")
    );
    assert!(entry(&shell).allocated_width() > 135);
    screenshot(&shell, "spanish-start");
    shell.show(Page::Quick);
    pump(160);
    for query in ["Ajustes de Aster", "Aster Settings"] {
        entry(&shell).set_text(query);
        pump(100);
        assert!(contains(&shell, "Ajustes de Aster"));
    }
    shell.close();
    shell.show_setting("language");
    pump(190);
    // A stale temp entry simulates a write conflict in this private
    // fixture. Keep the previous selection, then allow an explicit retry.
    let profile = crate::config::directory();
    assert!(profile.starts_with("/case/fixture/"));
    let path = profile.join("language.json");
    let blocker = path.with_added_extension(format!("{}.tmp", std::process::id()));
    let saved = std::fs::read(&path).unwrap();
    std::fs::create_dir(&blocker).unwrap();
    click(&shell, "English");
    assert!(named(&shell, "regional-save-error").is_some());
    assert!(contains(&shell, "Nota rápida") && contains(&shell, "Disco"));
    assert_eq!(crate::locale::tr("Calendar"), "Calendario");
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    std::fs::remove_dir(&blocker).unwrap();
    click(&shell, "English");
    assert!(named(&shell, "regional-save-error").is_none());
    assert!(contains(&shell, "Quick Note") && contains(&shell, "Disk"));
    assert_eq!(crate::locale::tr("Calendar"), "Calendar");
    assert_eq!(crate::locale::week_offset(), 1, "explicit preference");
    assert!(shell.taskbar().hours24());
    assert_eq!(environment(), before);
}
