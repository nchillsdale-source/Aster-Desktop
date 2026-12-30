//! Exercise navigation against the existing private desktop database.
//! None of the extra entries are read by a desktop outside this process.

use super::*;
use crate::launcher::folders::{GroupBy, View};

pub(super) fn tags(i: usize) -> &'static str {
    match i {
        0 => "Categories=Game;Utility;\n",
        2 => "Categories=Development;\n",
        3 => "Categories=Graphics;\n",
        4 => "Categories=HealthFitness;\n",
        5 => "Categories=Network;\n",
        6 => "Categories=Science;\n",
        7 => "Categories=AudioVideo;Audio;\n",
        8 => "Categories=Office;\n",
        9 => "Categories=Settings;\n",
        10 => "Categories=System;\n",
        11 => "Categories=Utility;\n",
        22 => "Categories=X-Test;\n",
        23 => "",
        _ => "Categories=Game;\n",
    }
}

pub(super) fn check(home: &Path) {
    let launcher = Launcher::new();
    let home_pins = launcher.pins();
    let home_view = launcher.prefs.borrow().opening_view();
    launcher.switch_workspace(536);
    let window = gtk::OffscreenWindow::new();
    window.set_decorated(false);
    let prefs = launcher.preferences(None);
    show(&window, &prefs);
    click(&prefs, "Categories");
    window.remove(&prefs);

    let launcher = Launcher::new();
    assert_eq!(launcher.prefs.borrow().opening_view(), home_view);
    launcher.switch_workspace(536);
    assert_eq!(
        launcher.prefs.borrow().opening_view(),
        View::Folders(GroupBy::Category)
    );
    let closed = Rc::new(Cell::new(false));
    let menu = launcher.menu(Rc::new(
        glib::clone!(@strong closed => move || closed.set(true)),
    ));
    menu.style_context().add_class("surface");
    show(&window, &menu);
    assert_eq!(count(&menu), 12, "only populated folders");
    let search = entry(&menu);
    assert!(search
        .accessible()
        .and_then(|a| a.description())
        .is_some_and(|s| s.contains("select a folder")));
    picture(&window, "start-categories");
    // Folder controls cannot pin, favorite, or launch a program.
    press(&menu, key::p, true);
    press(&menu, key::d, true);
    assert!(launcher.pins().is_empty());
    assert!(launcher.prefs.borrow().favorites.is_empty());
    click(&menu, "Games, 12 apps");
    assert_eq!(selected(&menu), "Fixture 00");
    assert_eq!(
        search.placeholder_text().as_deref(),
        Some("Search in Games")
    );
    assert_eq!(count(&menu), 6);
    assert!(!closed.get());
    press(&menu, key::p, true);
    press(&menu, key::d, true);
    assert_eq!(launcher.pins(), ["fixture-0.desktop"]);
    assert!(launcher
        .prefs
        .borrow()
        .favorites
        .contains("fixture-0.desktop"));
    picture(&window, "start-category-apps");
    press(&menu, key::Page_Down, false);
    assert_eq!(selected(&menu), "Fixture 16");
    search.set_text("term-02");
    assert_eq!(
        count(&menu),
        0,
        "do not leak another category into scoped search"
    );
    search.emit_activate();
    assert!(!closed.get());
    search.set_text("");
    press(&menu, key::BackSpace, false);
    assert_eq!(selected(&menu), "Games, 12 apps");
    search.emit_activate();
    assert_eq!(selected(&menu), "Fixture 00");
    search.set_text("term-16");
    assert_eq!(selected(&menu), "Fixture 16");
    let mut event = gdk::Event::new(gdk::EventType::KeyPress);
    let fields = event.downcast_mut::<gdk::EventKey>().unwrap().as_mut();
    fields.keyval = *key::Up;
    fields.state = gdk::ModifierType::MOD1_MASK.bits();
    assert!(search.emit_by_name::<bool>("key-press-event", &[&event]));
    assert_eq!(selected(&menu), "Games, 12 apps");
    assert!(search.text().is_empty());
    let old = widgets(&menu)
        .into_iter()
        .find(|w| w.tooltip_text().as_deref() == Some("Other, 2 apps"))
        .unwrap();
    search.set_text("term-02");
    assert_eq!(selected(&menu), "Fixture 02", "index searches all apps");
    click(&old, "Other, 2 apps");
    assert_eq!(selected(&menu), "Fixture 02", "retired buttons are inert");
    search.set_text("");
    click(&menu, "Other, 2 apps");
    assert_eq!(count(&menu), 2);
    assert_eq!(selected(&menu), "Fixture 22");
    click(&menu, "Back");
    assert_eq!(selected(&menu), "Other, 2 apps");
    click(&menu, "A–Z");
    assert_eq!(selected(&menu), "F, 24 apps");
    search.emit_activate();
    assert_eq!(selected(&menu), "Fixture 00");
    press(&menu, key::_2, true);
    assert_eq!(count(&menu), 1);
    assert_eq!(selected(&menu), "Fixture 00");
    press(&menu, key::_3, true);
    assert_eq!(count(&menu), 12);
    assert_eq!(
        launcher.prefs.borrow().opening_view(),
        View::Folders(GroupBy::Category)
    );
    click(&menu, "Customize Start Menu");
    click(&menu, "A–Z");
    click(&menu, "Grid");
    click(&menu, "Done");
    assert_eq!(selected(&menu), "F, 24 apps");
    entry(&menu).emit_activate();
    assert_eq!(count(&menu), 12, "selected grid applies inside a folder");
    assert!(!closed.get());
    window.remove(&menu);

    let quick = launcher.quick(Rc::new(|| {}));
    show(&window, &quick);
    assert_eq!(count(&quick), 5);
    assert_eq!(selected(&quick), "Fixture 00");
    window.remove(&quick);
    assert_eq!(Launcher::new().pins(), home_pins);

    // More than one page of initial letters, including non-Latin names.
    let letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZÉÑΓΔΘЖЯ東京1!";
    for (i, letter) in letters.chars().enumerate() {
        let path = home.join(format!("data/applications/initial-{i}.desktop"));
        fs::write(
            path,
            format!("[Desktop Entry]\nType=Application\nName={letter} tool\nExec=/usr/bin/false\n"),
        )
        .unwrap();
    }
    // Let GIO deliver the install notification before taking a new menu snapshot.
    let deadline = Instant::now() + Duration::from_secs(3);
    while gio::AppInfo::all()
        .iter()
        .filter(|app| app.should_show())
        .count()
        != 24 + letters.chars().count()
    {
        assert!(
            Instant::now() < deadline,
            "GIO did not refresh the private catalog"
        );
        gtk::main_iteration_do(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    let launcher = Launcher::new();
    launcher.switch_workspace(536);
    let menu = launcher.menu(Rc::new(|| {}));
    menu.style_context().add_class("surface");
    show(&window, &menu);
    assert_eq!(count(&menu), 30);
    picture(&window, "start-initials");
    press(&menu, key::Page_Down, false);
    click(&menu, "#, 2 apps");
    assert_eq!(count(&menu), 2);
    press(&menu, key::_4, true);
    assert_eq!(selected(&menu), "#, 2 apps", "restore the exact index page");
    press(&menu, key::Page_Up, false);
    assert_eq!(count(&menu), 30);
    window.remove(&menu);

    // The fixture child owns this profile and exits after this check.
    assert_eq!(
        env::var_os("XDG_CONFIG_HOME").as_deref(),
        Some(home.join("config").as_os_str())
    );
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true}),
    )
    .unwrap();
    crate::locale::initialize();
    crate::accessibility::install(false);
    let translated = launcher.menu(Rc::new(|| {}));
    translated.style_context().add_class("surface");
    show(&window, &translated);
    click(&translated, "Categorías");
    picture(&window, "start-categories-es");
    click(&translated, "Juegos, 12 apps");
    assert_eq!(
        entry(&translated).placeholder_text().as_deref(),
        Some("Buscar en Juegos")
    );
    click(&translated, "Volver");
    assert_eq!(selected(&translated), "Juegos, 12 apps");
    translated.style_context().add_class("aster-window");
    translated.set_size_request(560, 446);
    click(&translated, "Personalizar el menú de inicio");
    click(&translated, "Categorías");
    picture(&window, "start-preferences-es");
    click(&translated, "Listo");
    assert_eq!(count(&translated), 12);
    window.close();
}

/// Save only disposable test fixtures, and only inside the VM test harness.
fn picture(window: &gtk::OffscreenWindow, name: &str) {
    if env::var("ASTER_TEST_OUTPUT").as_deref() != Ok("/case/results") {
        return;
    }
    let until = Instant::now() + Duration::from_millis(150);
    while Instant::now() < until {
        gtk::main_iteration_do(false);
        std::thread::sleep(Duration::from_millis(3));
    }
    // Capture the live child directly as the shell tests do. GTK's offscreen
    // window decorations otherwise add transparent margins over edge controls.
    let target = window.child().unwrap();
    let image = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        target.allocated_width(),
        target.allocated_height(),
    )
    .unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    target.draw(&cr);
    drop(cr);
    let path = Path::new("/case/results").join(format!("{name}.png"));
    image
        .write_to_png(&mut fs::File::create(path).unwrap())
        .unwrap();
}
