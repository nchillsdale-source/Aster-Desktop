//! Native input and allocation checks on the project's isolated compositor.
//! Profile writes use a temporary config home inside the isolated display.
use super::*;
use std::time::{Duration, Instant};

fn settle() {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(150) {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        std::thread::sleep(Duration::from_millis(3));
    }
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn widget_drag_and_layout() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    gtk::init().unwrap();
    crate::install_styles();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(960, 670);
    let surface = Board::new(|_| {}, |message| panic!("{message}"));
    let board = surface.active.borrow().clone();
    board.desktop.replace(Desktop::default());
    board.rebuild();
    surface.set_insets(28, 56);
    window.add(&board.canvas);
    window.show_all();
    settle();

    let space = board.space();
    assert_eq!(board.canvas.allocated_height() - space.1, 84);
    board.refresh_for_test();
    let origin = |index: usize| {
        let views = board.views.borrow();
        let widget = &views[index].widget;
        (board.layout.child_x(widget), board.layout.child_y(widget))
    };
    let clock = origin(0);
    let other = origin(1);
    let pointer = |(x, y)| (f64::from(x) + 18., f64::from(y) + 8.);
    let saved = serde_json::to_vec(&*board.desktop.borrow()).unwrap();
    board.start_drag(0, pointer(clock));
    board.move_drag(0, pointer(other));
    board.reposition();
    settle();
    assert_eq!(origin(0), other, "grab point stays under pointer");
    assert_eq!(origin(1), other, "other cards stay fixed");
    assert_eq!(serde_json::to_vec(&*board.desktop.borrow()).unwrap(), saved);
    board.finish_drag(0, false);
    assert_eq!(origin(0), clock, "interrupted drags revert");
    board.desktop.borrow_mut().locked = true;
    board.start_drag(0, pointer(clock));
    board.move_drag(0, pointer(other));
    assert_eq!(origin(0), clock);

    // A resized monitor can collide with the note's default anchor.
    board.desktop.borrow_mut().widgets[1].recipe.size = model::Size::Large;
    board.rebuild();
    settle();
    board.refresh_for_test();
    let recipes: Vec<Recipe> =
        serde_json::from_str(include_str!("../../examples/templates.json")).unwrap();
    for recipe in recipes {
        let spot = board.desktop.borrow().place(&recipe, space);
        board
            .desktop
            .borrow_mut()
            .widgets
            .push(Card::new(recipe, spot));
    }
    surface.set_insets(0, 0);
    board.rebuild();
    settle();
    assert_eq!(board.canvas.allocated_height(), board.space().1);
    board.refresh_for_test();
    window.hide();
}

fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut all = vec![root.clone()];
    if let Some(container) = root.downcast_ref::<gtk::Container>() {
        for child in container.children() {
            all.extend(descendants(&child));
        }
    }
    all
}

/// Navigating into a subpage may rebuild all its contents. The current
/// framing and return route must survive the trip, including a file chooser.
#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn gallery_frames() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    crate::install_styles();
    config::save("templates", &[Recipe::default()]).unwrap();
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(540, 420);
    let done = Rc::new(|| panic!("Back must return to the gallery"));
    for (page, count) in [
        (board.panel(None, done.clone()), 1),
        (board.widget_preferences(), 0),
    ] {
        window.add(&page);
        window.show_all();
        let inspect = |name: &str| {
            let controls = descendants(&page);
            let heads = controls
                .iter()
                .filter(|w| w.widget_name() == "aster-titlebar")
                .count();
            assert_eq!(heads, count, "wrong frame before {name}");
            controls
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|w| {
                    w.is_mapped()
                        && (w.widget_name() == name
                            || w.label().as_deref() == Some(name)
                            || w.tooltip_text().as_deref() == Some(name))
                })
                .unwrap_or_else(|| panic!("missing gallery control {name}"))
        };
        settle();
        for action in [
            "Create widget",
            "Back to widgets",
            "Remove template",
            "Keep",
            "Change wallpaper",
            "Choose SVG…",
            "picker-cancel",
            "wallpaper-back",
        ] {
            inspect(action).clicked();
        }
        assert!(inspect("Create widget").is_sensitive());
        assert!(window.action_group("aster-picker").is_none());
        window.remove(&page);
    }
    window.close();
}

/// A page can disappear before the owning window, and a workspace can
/// change while an older chooser is still mapped. Hold the actual GTK
/// controls past both transitions to exercise queued accessibility events.
#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_page_lifetime() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    crate::install_styles();
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let page = board.wallpaper_preferences();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(550, 540);
    window.add(&page);
    window.show_all();
    settle();
    let button = |name: &str| {
        descendants(&page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|w| {
                w.is_mapped() && (w.widget_name() == name || w.label().as_deref() == Some(name))
            })
            .unwrap_or_else(|| panic!("missing wallpaper control {name}"))
    };
    let former = button("Night");
    let former_svg = button("Emberfall");
    button("Choose SVG…").clicked();
    settle();
    former.emit_clicked();
    former_svg.emit_clicked();
    settle();
    assert!(board.animation_state().is_none());
    assert!(!config::directory().join("wallpaper.json").exists());
    assert!(!config::directory().join("desktop.json").exists());
    window
        .action_group("aster-picker")
        .unwrap()
        .activate_action("cancel", None);
    assert!(window.action_group("aster-picker").is_none());
    button("Night").clicked();
    // Embedded pages rely on the global Home and Back navigation.
    assert!(!descendants(&page)
        .iter()
        .any(|w| w.widget_name() == "wallpaper-done"));
    assert_eq!(
        board.active.borrow().desktop.borrow().wallpaper,
        landscape::Wallpaper::Night
    );

    let file = glib::home_dir().join("old-choice.svg");
    std::fs::write(&file, include_str!("../../examples/drift.svg")).unwrap();
    button("Choose SVG…").clicked();
    settle();
    let chooser = descendants(&page)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::FileChooserWidget>().ok())
        .unwrap();
    assert!(chooser.set_filename(&file));
    settle();
    let accept = button("picker-accept");
    assert!(accept.is_sensitive());
    let old = Rc::downgrade(&board.active.borrow());
    board.switch_workspace(9);
    assert!(old.upgrade().is_none(), "the picker must release the model");
    accept.emit_clicked();
    settle();
    assert!(!config::directory_for(9).join("wallpaper.svg").exists());
    assert!(board.animation_state().is_none());
    board.switch_workspace(0);
    accept.emit_clicked();
    settle();
    assert!(!config::directory().join("wallpaper.svg").exists());

    // A second visit can begin before the SVG worker finishes. Its own
    // controls must replace the waiting label, even with the old page alive.
    window.remove(&page);
    assert!(window.action_group("aster-picker").is_none());
    board.use_preset("Northlight").unwrap();
    let minimized = board.wallpaper_preferences();
    window.add(&minimized);
    window.show_all();
    window.remove(&minimized);
    let reopened = board.wallpaper_preferences();
    window.add(&reopened);
    window.show_all();
    let deadline = Instant::now() + Duration::from_secs(5);
    while board.animation_state().is_none() {
        assert!(Instant::now() < deadline, "wallpaper not ready");
        settle();
    }
    assert!(descendants(&reopened)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .any(|button| button.is_mapped() && button.label().as_deref() == Some("Pause animation")));
    // Reopening must not steal the pending completion from a previously
    // minimized view. It also needs the latest selection when remapped.
    assert!(descendants(&minimized)
        .iter()
        .any(|w| w.widget_name() == "Northlight"
            && w.style_context().has_class("wallpaper-selected")));
    board.use_preset("Plain").unwrap();
    window.remove(&reopened);
    window.add(&minimized);
    window.show_all();
    settle();
    assert!(descendants(&minimized)
        .iter()
        .any(|w| w.widget_name() == "Plain" && w.style_context().has_class("wallpaper-selected")));
    window.remove(&minimized);

    // Graphics can open before the SVG is ready, then return after a
    // separate wallpaper picker has replaced the observed player.
    let graphics = board.graphics_preferences();
    let rate = || {
        descendants(&graphics)
            .into_iter()
            .find(|w| w.widget_name() == "wallpaper-rate")
    };
    window.add(&graphics);
    window.show_all();
    assert!(rate().is_none());
    board.use_preset("Northlight").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while rate().is_none() {
        assert!(
            Instant::now() < deadline,
            "Graphics did not attach the FPS observer"
        );
        settle();
    }
    let previous = rate().unwrap().downgrade();
    window.remove(&graphics);
    board.use_preset("Plain").unwrap();
    window.add(&graphics);
    window.show_all();
    settle();
    assert!(rate().is_none());
    assert!(previous.upgrade().is_none(), "obsolete FPS label retained");
    window.close();
}

fn note_buffer(board: &Board) -> gtk::TextBuffer {
    descendants(board.layout.upcast_ref())
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::TextView>().ok())
        .and_then(|text| text.buffer())
        .expect("the default desktop includes a note")
}

/// A second tool can edit the same workspace while Settings is minimized.
/// Drive the real controls and keep a removed button for a late activation.
#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn widget_editor_concurrent_changes() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    crate::install_styles();
    let reports = Rc::new(Cell::new(0));
    let board = Board::new(
        |_| {},
        glib::clone!(@strong reports => move |_| reports.set(reports.get() + 1)),
    );
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(700, 600);
    let show = |page: &gtk::Widget| {
        window.add(page);
        window.show_all();
        settle();
    };
    let button = |page: &gtk::Widget, label: &str| {
        descendants(page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|button| {
                button.is_mapped()
                    && (button.label().as_deref() == Some(label)
                        || descendants(button.upcast_ref()).iter().any(|w| {
                            w.downcast_ref::<gtk::Label>()
                                .is_some_and(|l| l.text() == label)
                        }))
            })
            .unwrap_or_else(|| panic!("missing button {label}"))
    };
    let remove = |index| {
        let editor = board.panel(Some(index), Rc::new(|| {}));
        show(&editor);
        button(&editor, "Remove").clicked();
        button(&editor, "Remove").clicked();
        window.remove(&editor);
    };
    let settings = board.widget_preferences();
    show(&settings);
    // The preset also says Quick note. Choose the row with an Edit label.
    let edit_note = || {
        descendants(&settings)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|button| {
                let labels = descendants(button.upcast_ref())
                    .into_iter()
                    .filter_map(|w| w.downcast::<gtk::Label>().ok())
                    .map(|l| l.text())
                    .collect::<Vec<_>>();
                labels.iter().any(|l| l == "Quick note") && labels.iter().any(|l| l == "Edit")
            })
            .unwrap()
            .clicked();
    };
    edit_note();
    button(&settings, "Lilac").clicked();
    let save = button(&settings, "Save changes");
    window.remove(&settings);
    note_buffer(&board).set_text("Typed after minimizing Settings");
    remove(0);
    show(&settings);
    save.clicked();
    assert_eq!(reports.get(), 0);
    let saved: Desktop = config::load("desktop");
    assert_eq!(saved.widgets.len(), 2);
    assert_eq!(saved.widgets[1].recipe.tint, model::Tint::Lilac);
    assert_eq!(
        saved.widgets[1].recipe.text,
        "Typed after minimizing Settings"
    );
    save.emit_clicked();
    assert_eq!(reports.get(), 0);

    // A confirmation for the old card cannot remove a new identical one
    // occupying the same index, nor can Keep reopen the wrong editor.
    for action in ["Remove", "Keep"] {
        edit_note();
        button(&settings, "Remove").clicked();
        window.remove(&settings);
        remove(1);
        board
            .active
            .borrow()
            .apply(None, Recipe::new(model::Kind::Note));
        note_buffer(&board).set_text("Replacement");
        show(&settings);
        button(&settings, action).clicked();
        assert_eq!(
            board.active.borrow().desktop.borrow().widgets[1]
                .recipe
                .text,
            "Replacement"
        );
        assert!(button(&settings, "Create widget").is_mapped());
    }
    assert_eq!(reports.get(), 2);
    window.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn widget_workspace_round_trip() {
    use std::fs;
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    crate::install_styles();

    let mut original = Desktop::default();
    original.widgets[2].recipe.text = "Phase 1".into();
    original.wallpaper = landscape::Wallpaper::Night;
    config::save("desktop", &original).unwrap();
    config::save("templates", &[Recipe::default()]).unwrap();

    let reports = Rc::new(Cell::new(0));
    let board = Board::new(
        |_| {},
        glib::clone!(@strong reports => move |_| reports.set(reports.get() + 1)),
    );
    let desktop = || board.active.borrow().desktop.borrow().clone();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(1000, 680);
    window.add(&board.canvas);
    board.set_insets(12, 54);
    window.show_all();
    settle();
    let old = Rc::downgrade(&board.active.borrow());
    let home_buffer = note_buffer(&board);
    let old_editor = board.panel(
        Some(2),
        Rc::new(|| panic!("stale editor dismissed a popup")),
    );
    let old_button = |label| {
        descendants(&old_editor)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|button| button.label().as_deref() == Some(label))
            .unwrap()
    };
    assert_eq!(desktop().widgets[2].recipe.text, "Phase 1");
    home_buffer.set_text("Home draft");
    board.active.borrow().start_drag(0, (11., 11.));
    assert!(board.active.borrow().drag.get().is_some());
    assert!(board.active.borrow().pending_write.borrow().is_some());
    board.flush_for_switch().unwrap();
    assert_eq!(
        config::load::<Desktop>("desktop").widgets[2].recipe.text,
        "Home draft"
    );
    board.switch_workspace(42);
    assert!(old.upgrade().is_none(), "old views must release the model");
    assert!(board.active.borrow().drag.get().is_none());
    assert_eq!(board.canvas.parent(), Some(window.clone().upcast()));
    assert_eq!(board.layout.margin_bottom(), 54);
    assert!(desktop().widgets[2].recipe.text.is_empty());
    assert_eq!(desktop().wallpaper, landscape::Wallpaper::Dusk);
    assert!(!config::directory_for(42).join("desktop.json").exists());

    // Exercise real GTK signals on controls held past dismissal. A stale
    // editor could otherwise use the same card index on a different desk.
    home_buffer.set_text("Late paste");
    old_button("Save changes").emit_clicked();
    old_button("Cancel").emit_clicked();
    assert!(desktop().widgets[2].recipe.text.is_empty());
    let library = board.panel(None, Rc::new(|| {}));
    assert!(descendants(&library)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .any(|label| label.text() == "Saved templates"));

    // Force an atomic rename to fail. The pending timer is canceled but the
    // unsaved text must survive, and direct callers must stay on this desk.
    let blocked = config::directory_for(42).join("desktop.json");
    fs::create_dir_all(&blocked).unwrap();
    note_buffer(&board).set_text("Project draft");
    assert!(board.flush_for_switch().is_err());
    assert!(board.active.borrow().pending_write.borrow().is_none());
    board.switch_workspace(0);
    assert_eq!(board.active.borrow().id, 42);
    assert_eq!(reports.get(), 1);
    fs::remove_dir(&blocked).unwrap();
    board.flush_for_switch().unwrap();
    {
        let project = board.active.borrow();
        project.start_drag(0, (10., 10.));
        project.move_drag(0, (180., 200.));
        project.finish_drag(0, true);
        project.desktop.borrow_mut().locked = true;
    }
    let moved = desktop().widgets[0].spot;
    assert!(matches!(moved, model::Spot::Free { .. }));
    let retired = note_buffer(&board);
    board.active.borrow().apply(None, Recipe::default());
    retired.set_text("Late paste after a card edit");
    assert_eq!(desktop().widgets[2].recipe.text, "Project draft");
    note_buffer(&board).set_text("Project final");
    board.switch_workspace(0);
    home_buffer.set_text("Late paste on a second visit");
    old_button("Save changes").emit_clicked();
    board.flush_for_switch().unwrap();
    assert_eq!(desktop().widgets.len(), 3);
    assert_eq!(desktop().widgets[2].recipe.text, "Home draft");
    assert_eq!(desktop().wallpaper, landscape::Wallpaper::Night);
    assert!(!desktop().locked);
    assert_eq!(desktop().widgets[0].spot, model::Spot::Clock);
    board.switch_workspace(42);
    settle();
    assert_eq!(desktop().widgets.len(), 4);
    assert_eq!(desktop().widgets[2].recipe.text, "Project final");
    assert!(desktop().locked);
    let space = board.active.borrow().space();
    assert_eq!(
        desktop().widgets[0].spot.pixels(space, (288, 130)),
        moved.pixels(space, (288, 130))
    );
    assert!(!config::directory_for(42).join("templates.json").exists());
    board.refresh_for_test();
    window.close();
}

/// Run with scripts/test-wayland live_development and optionally --cosmic.
/// Only the harness's temporary project and synthetic counts are displayed.
#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn live_development() {
    use crate::workspaces::{Access, Project};
    use std::{env, fs};
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let config = tempfile::tempdir().unwrap();
    env::set_var("XDG_CONFIG_HOME", config.path());
    gtk::init().unwrap();
    crate::install_styles();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let git = path.join(".git");
    fs::create_dir_all(git.join("refs/heads")).unwrap();
    fs::create_dir(path.join("src")).unwrap();
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(git.join("refs/heads/main"), "a".repeat(40)).unwrap();
    let mut project = Project {
        name: "Beacon".into(),
        id: 91,
        archived: false,
        root: Some(path.to_owned()),
        access: Access::default(),
    };
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let opens = Rc::new(Cell::new(0));
    board.on_agents(glib::clone!(@strong opens => move || opens.set(opens.get()+1)));
    board.switch_workspace(project.id);
    board.configure_git(&project);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(1100, 740);
    window.set_decorated(false);
    window.add(&board.canvas);
    window.show_all();
    settle();

    let by_name = |id: &str| {
        descendants(board.canvas.upcast_ref())
            .into_iter()
            .find(|w| w.widget_name() == id)
            .unwrap_or_else(|| panic!("missing {id}"))
    };
    let click = |id: &str| {
        by_name(id)
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked()
    };
    let texts = |id: &str| {
        descendants(&by_name(id))
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .map(|l| l.text().to_string())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let snapshot = |name: &str| {
        settle();
        board.refresh_for_test();
        // Metric text can queue a fresh allocation. Complete that layout
        // before drawing, otherwise GTK deliberately skips the snapshot.
        settle();
        window.check_resize();
        let image = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            board.canvas.allocated_width(),
            board.canvas.allocated_height(),
        )
        .unwrap();
        board.canvas.draw(&cairo::Context::new(&image).unwrap());
        let target = format!(
            "/case/results/{}-{name}.png",
            env::var("ASTER_TEST_COMPOSITOR").unwrap()
        );
        image
            .write_to_png(&mut fs::File::create(target).unwrap())
            .unwrap();
    };
    let wait = |id: &str, expected: &str| {
        let now = Instant::now();
        while !texts(id).contains(expected) {
            assert!(
                now.elapsed() < Duration::from_secs(4),
                "expected {expected} in {id}, got {}",
                texts(id)
            );
            settle();
        }
    };
    for id in ["add-agent-queue", "add-file-changes", "add-git-overview"] {
        let gallery = board.panel(None, Rc::new(|| {}));
        gallery.set_halign(gtk::Align::Center);
        gallery.set_valign(gtk::Align::Center);
        gallery.style_context().add_class("surface");
        board.canvas.add_overlay(&gallery);
        gallery.show_all();
        settle();
        if id == "add-agent-queue" {
            snapshot("development-gallery");
        }
        click(id);
        board.canvas.remove(&gallery);
    }
    const FILES: &str = "file-changes-events";
    const GIT: &str = "git-overview-status";
    wait(FILES, "Watching 2");
    wait(GIT, "aaaaaaaaaa");
    snapshot("development-idle");
    board.agent_progress(project.id, 1, 2);
    board.agent_progress(project.id + 1, 0, 0);
    assert_eq!(texts("agent-queue-running"), "1");
    assert_eq!(texts("agent-queue-waiting"), "2");
    assert_eq!(texts("agent-queue-project"), "Beacon");
    click("agent-queue-open");
    assert_eq!(opens.get(), 1);

    fs::write(path.join("README.md"), "private text").unwrap();
    fs::write(path.join("src/main.rs"), "private code").unwrap();
    fs::write(path.join(".hidden.py"), "").unwrap();
    fs::write(path.join("secret.rs"), "").unwrap();
    fs::write(git.join("refs/heads/main"), "5a1c49c81e".repeat(4)).unwrap();
    wait(FILES, "src/main.rs");
    wait(GIT, "5a1c49c81e");
    fs::rename(path.join("README.md"), path.join("guide.md")).unwrap();
    fs::write(path.join("src/main.rs"), "updated code").unwrap();
    fs::write(path.join("Cargo.toml"), "").unwrap();
    wait(FILES, "Cargo.toml");
    let events = texts(FILES);
    assert!(
        events.contains("Renamed guide.md") && events.contains("Saved src/main.rs"),
        "{events}"
    );
    assert!(!events.contains("secret") && !events.contains("hidden"));
    snapshot("development-live");
    let saved =
        fs::read_to_string(crate::config::directory_for(project.id).join("desktop.json")).unwrap();
    assert!(saved.contains("live_git"));
    assert!(!saved.contains("main.rs") && !saved.contains("5a1c49c81e"));

    click("file-changes-clear");
    wait(FILES, "Watching");
    assert!(!texts(FILES).contains("main.rs"));
    click("git-overview-live");
    fs::write(git.join("HEAD"), "c".repeat(40)).unwrap();
    settle();
    settle();
    assert!(
        texts(GIT).contains("Refresh"),
        "manual card should remain idle"
    );
    click("git-overview-live");
    wait(GIT, "cccccccccc");

    fs::write(path.join("queued.txt"), "do not retain").unwrap();
    fs::write(git.join("HEAD"), "d".repeat(40)).unwrap();
    project.access.overview = false;
    board.configure_git(&project);
    settle();
    settle();
    assert_eq!(texts(GIT), "Project overview is off");
    assert_eq!(texts(FILES), "Project overview is off");
    snapshot("development-revoked");
    project.access.overview = true;
    board.configure_git(&project);
    wait(FILES, "Watching");
    wait(GIT, "dddddddddd");
    let old = by_name("agent-queue-open")
        .downcast::<gtk::Button>()
        .unwrap();
    let old_status = by_name(GIT).downcast::<gtk::Label>().unwrap();
    board.switch_workspace(0);
    settle();
    old.emit_clicked();
    assert_eq!(opens.get(), 1);
    assert!(old_status.text().is_empty() && old_status.tooltip_text().is_none());
    snapshot("development-switched");
    board.switch_workspace(project.id);
    board.configure_git(&project);
    wait(FILES, "Watching");
    wait(GIT, "dddddddddd");
    assert_eq!(texts("agent-queue-running"), "0");
    assert!(!texts(FILES).contains("queued.txt"));
    // The three card types must fit the user's smallest preset without
    // forcing GTK to grow a card over its neighbours.
    let active = board.active.borrow().clone();
    for card in &mut active.desktop.borrow_mut().widgets {
        if card.recipe.kind.unique() {
            card.recipe.size = model::Size::Small;
        }
    }
    active.rebuild();
    wait(FILES, "Watching");
    wait(GIT, "dddddddddd");
    for name in [
        "src/one.rs",
        "src/two.rs",
        "src/a_long_name_for_an_important_module.rs",
    ] {
        fs::write(path.join(name), "").unwrap();
    }
    wait(FILES, "a_long_name");
    snapshot("development-small");
    for (view, card) in active
        .views
        .borrow()
        .iter()
        .zip(&active.desktop.borrow().widgets)
    {
        if card.recipe.kind.unique() {
            assert_eq!(
                view.widget.allocated_width(),
                card.recipe.width(),
                "{:?}",
                card.recipe.kind
            );
            assert_eq!(
                view.widget.allocated_height(),
                card.recipe.height(),
                "{:?}",
                card.recipe.kind
            );
        }
    }
    window.hide();
}
