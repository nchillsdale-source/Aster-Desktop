//! Native input and allocation checks on the project's isolated compositor.
//! Profile writes use a temporary config home inside the isolated display.
use super::*;
use std::time::{Duration, Instant};

pub(super) fn settle() {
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
    assert!(board.sampling.borrow().is_none(), "unmapped");
    surface.set_insets(28, 56);
    window.add(&board.canvas);
    window.show_all();
    settle();

    let sampler = || Rc::downgrade(board.sampling.borrow().as_ref().expect("visible monitor"));
    let first = sampler();
    board.set_coverage(true, false);
    assert!(first.upgrade().is_none(), "covered monitor");
    board.set_coverage(false, false);
    let second = sampler();
    board.set_coverage(false, true);
    assert!(second.upgrade().is_none(), "gaming");
    board.set_coverage(false, false);
    let private = sampler();
    surface.set_presenting(true);
    board.refresh();
    assert!(private.upgrade().is_none() && board.sampling.borrow().is_none());
    surface.set_presenting(false);
    let active = sampler();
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
    assert!(
        active.ptr_eq(&sampler()),
        "keep one sample stream on resize"
    );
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
    // Clock and notes have no kernel counters and no polling timer.
    board
        .desktop
        .borrow_mut()
        .widgets
        .retain(|card| matches!(card.recipe.kind, Kind::Clock | Kind::Note));
    board.rebuild();
    assert!(board.sampling.borrow().is_none());
    let ticks = Rc::new(Cell::new(0));
    board.views.borrow_mut()[0].refresh =
        Box::new(glib::clone!(@strong ticks => move |_| ticks.set(ticks.get() + 1)));
    surface.tick_clock();
    board.set_coverage(false, true);
    surface.tick_clock();
    assert_eq!(ticks.get(), 1, "only the visible, active clock should tick");
    board.set_coverage(false, false);
    board.desktop.replace(Desktop::default());
    board.rebuild();
    let last = sampler();
    window.hide();
    assert!(last.upgrade().is_none());
}

pub(super) fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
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
    let warning = Rc::new(RefCell::new(String::new()));
    let report = warning.clone();
    let board = Board::new(
        |_| {},
        move |message| *report.borrow_mut() = message.to_owned(),
    );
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
            "Create Widget",
            "Back to Widgets",
            "Remove Template",
            "Keep",
            "Change Wallpaper",
            "Choose SVG…",
            "picker-cancel",
            "wallpaper-back",
        ] {
            inspect(action).clicked();
        }
        assert!(inspect("Create Widget").is_sensitive());
        assert!(window.action_group("aster-picker").is_none());
        assert!(warning.borrow().is_empty());
        // An externally replaced library invalidates even a still-mapped
        // row. Keep the rest of the editor accessible and preserve the file.
        let stale = descendants(&page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.is_mapped()
                    && b.accessible().and_then(|a| a.name()).as_deref() == Some("Add · My Widget")
            })
            .expect("accessible saved template");
        let before = board.active.borrow().desktop.borrow().widgets.len();
        config::save("templates", &false).unwrap();
        stale.clicked();
        assert!(warning.take().contains("template library changed"));
        assert_eq!(board.active.borrow().desktop.borrow().widgets.len(), before);
        assert!(inspect("Create Widget").is_sensitive());
        assert!(!config::read::<bool>(&config::directory().join("templates.json")).unwrap());
        config::save("templates", &[Recipe::default()]).unwrap();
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
        .any(|button| button.is_mapped() && button.label().as_deref() == Some("Pause Animation")));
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
                labels.iter().any(|l| l == "Quick Note") && labels.iter().any(|l| l == "Edit")
            })
            .unwrap()
            .clicked();
    };
    edit_note();
    button(&settings, "Lilac").clicked();
    let save = button(&settings, "Save Changes");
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
        assert!(button(&settings, "Create Widget").is_mapped());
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
    old_button("Save Changes").emit_clicked();
    old_button("Cancel").emit_clicked();
    assert!(desktop().widgets[2].recipe.text.is_empty());
    let library = board.panel(None, Rc::new(|| {}));
    assert!(descendants(&library)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .any(|label| label.text() == "Saved Templates"));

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
    old_button("Save Changes").emit_clicked();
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
    development_widgets(false);
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn development_cards_large() {
    development_widgets(true);
}

fn development_widgets(large_text: bool) {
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
    if large_text {
        config::save(
            "accessibility",
            &serde_json::json!({
                "size":"larger","contrast":true,"reduce_motion":true
            }),
        )
        .unwrap();
    }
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
        let suffix = if large_text { "-125" } else { "" };
        let target = format!(
            "/case/results/{}-{name}{suffix}.png",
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
    // A queued one-time read and counters arriving under the presentation
    // cover must not refill retained accessibility labels or tooltips.
    click("git-overview-refresh");
    board.set_presenting(true);
    board.agent_progress(project.id, 3, 4);
    click("agent-queue-open");
    settle();
    assert_eq!(opens.get(), 1);
    assert!(texts(FILES).is_empty());
    assert!(texts(GIT).contains("Refresh"));
    assert!(by_name(GIT).tooltip_text().is_none());
    for id in [
        "agent-queue-running",
        "agent-queue-waiting",
        "agent-queue-project",
    ] {
        assert!(texts(id).is_empty() && by_name(id).tooltip_text().is_none());
    }
    board.set_presenting(false);
    wait(FILES, "Watching");
    assert_eq!(texts("agent-queue-project"), "Beacon");
    assert_eq!(texts("agent-queue-running"), "3");
    assert!(texts(GIT).contains("Refresh"));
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

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn widget_utilities() {
    utility_board(false);
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn widget_utilities_spanish_large() {
    utility_board(true);
}

// Build every tool through the real, embedded Settings gallery. Use a
// separate, process-isolated case for Spanish + high contrast at 125%.
// Assertions run after captures so allocation failures can be inspected.
fn utility_board(spanish: bool) {
    use crate::locale::tr;
    use std::{env, fs};
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let home = tempfile::tempdir().unwrap();
    env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    if spanish {
        config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        config::save(
            "accessibility",
            &serde_json::json!({
                "size":"larger","contrast":true,"reduce_motion":true
            }),
        )
        .unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
    assert_eq!(
        tr("Checklist"),
        if spanish {
            "Lista de tareas"
        } else {
            "Checklist"
        }
    );

    let empty = Desktop {
        widgets: Vec::new(),
        ..Default::default()
    };
    config::save("desktop", &empty).unwrap();
    config::save_for(42, "desktop", &empty).unwrap();
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(1080, 630);
    window.add(&board.canvas);
    window.show_all();
    settle();

    let snapshot = |win: &gtk::Window, name: &str| {
        settle();
        win.check_resize();
        let image = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            win.allocated_width(),
            win.allocated_height(),
        )
        .unwrap();
        win.draw(&cairo::Context::new(&image).unwrap());
        let suffix = if spanish { "-es" } else { "" };
        let path = format!("/case/results/widgets-{name}{suffix}.png");
        image
            .write_to_png(&mut fs::File::create(path).unwrap())
            .unwrap();
    };
    let by_name = |root: &gtk::Widget, id: &str| {
        descendants(root)
            .into_iter()
            .find(|widget| widget.widget_name() == id && widget.is_mapped())
            .unwrap_or_else(|| panic!("missing {id}"))
    };
    let gallery = board.widget_preferences();
    let settings = gtk::Window::new(gtk::WindowType::Toplevel);
    settings.set_decorated(false);
    settings.set_default_size(472, 520);
    settings.add(&crate::ui::scroll(&gallery));
    settings.show_all();
    snapshot(&settings, "gallery");
    assert!(
        settings.allocated_width() <= 500,
        "Widgets gallery too wide at {} px",
        settings.allocated_width()
    );
    for (id, label) in [
        ("add-checklist", "Checklist"),
        ("add-focus-timer", "Focus Timer"),
        ("add-unit-converter", "Unit Converter"),
        ("add-calculator", "Calculator"),
    ] {
        let add = by_name(&gallery, id).downcast::<gtk::Button>().unwrap();
        assert!(add.can_focus() && add.is_sensitive());
        assert_eq!(
            add.accessible().unwrap().name().as_deref(),
            Some(tr("Add {widget}").replace("{widget}", tr(label)).as_str())
        );
        add.emit_clicked();
        settle();
    }
    settings.close();
    settle();
    let active = board.active.borrow().clone();
    assert_eq!(active.desktop.borrow().widgets.len(), 4);
    let space = active.space();
    let mut example = Recipe::new(Kind::Checklist);
    if spanish {
        example.size = model::Size::Small;
    }
    let (width, height) = (example.width(), example.height());
    for (card, pos) in active.desktop.borrow_mut().widgets.iter_mut().zip([
        (30, 30),
        (30, height + 48),
        (width + 48, 30),
        (2 * width + 66, 30),
    ]) {
        if spanish {
            card.recipe.size = model::Size::Small;
        }
        card.spot = model::Spot::at(
            pos,
            space,
            (card.recipe.width(), card.recipe.height()),
            Default::default(),
        );
    }
    active.rebuild();
    snapshot(&window, "empty");
    let control = |id: &str| by_name(board.canvas.upcast_ref(), id);
    let click = |id: &str| {
        control(id)
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked()
    };
    let entry = |id: &str| control(id).downcast::<gtk::Entry>().unwrap();
    let label = |id: &str| {
        control(id)
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .to_string()
    };
    let combo = |id: &str| control(id).downcast::<gtk::ComboBoxText>().unwrap();

    // Keyboard entry and mouse addition, removal, undo and completion.
    let new_task = entry("widget-new-task");
    new_task.grab_focus();
    new_task.set_text("  ");
    assert!(!control("widget-add-task").is_sensitive());
    new_task.set_text(if spanish {
        "Preparar la lista"
    } else {
        "Prepare the checklist"
    });
    new_task.emit_activate();
    new_task.set_text(if spanish {
        "Revisar el diseño"
    } else {
        "Review the design"
    });
    click("widget-add-task");
    let tick = control("widget-task")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    tick.set_active(true);
    click("widget-remove-task");
    assert!(control("widget-undo-task").is_sensitive());
    click("widget-undo-task");
    assert!(control("widget-task")
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    assert_eq!(
        label("widget-checklist-status"),
        if spanish {
            "1 de 2 hechas"
        } else {
            "1 of 2 done"
        }
    );

    // A live conversion and its inverse. Invalid text never becomes a
    // copyable number or replaces the last valid quantity on disk.
    let category = combo("widget-conversion-type");
    category.set_active_id(Some("temperature"));
    let quantity = entry("widget-quantity");
    quantity.set_text("32");
    assert_eq!(label("widget-converted"), "0");
    click("widget-swap-units");
    quantity.set_text("21,5");
    assert_eq!(label("widget-converted"), "70.7");
    for value in ["-1.23456789012e285", "123456789.12345"] {
        quantity.set_text(value);
        settle();
        let result = control("widget-converted")
            .downcast::<gtk::Label>()
            .unwrap();
        assert!(
            !result.layout().unwrap().is_ellipsized(),
            "clipped converter result {}",
            result.text()
        );
        assert!(control("widget-copy-result").is_sensitive());
    }
    quantity.set_text("bad input");
    assert!(!control("widget-copy-result").is_sensitive());
    quantity.set_text("25");
    assert_eq!(label("widget-converted"), "77");
    assert!(control("widget-copy-result").is_sensitive());
    // Windowed gaming pauses wallpaper and metrics, but the timer is
    // visible. Start, Reset, Next and the running clock must all repaint.
    board.set_gaming(true);
    assert!(active.wall.background_paused.get());
    assert_eq!(label("widget-focus-time"), "25:00");
    click("widget-focus-next");
    assert_eq!(label("widget-focus-time"), "05:00");
    click("widget-focus-toggle");
    assert!(control("widget-focus-reset").is_sensitive());
    click("widget-focus-reset");
    assert!(!control("widget-focus-reset").is_sensitive());
    assert!(active.countdown.take().is_none());
    click("widget-focus-next");
    click("widget-focus-toggle");
    let source = active.countdown.take().expect("running timer has a wakeup");
    active.countdown.set(Some(source));
    active.set_coverage(true, true);
    assert!(active.countdown.take().is_none());
    active.set_coverage(false, true);
    assert!(active.wall.background_paused.get());
    let start = Instant::now();
    while label("widget-focus-time") == "25:00" {
        assert!(start.elapsed() < Duration::from_secs(4));
        settle();
    }
    click("widget-focus-toggle");
    assert!(active.countdown.take().is_none());
    let paused = label("widget-focus-time");
    board.set_gaming(false);
    let calculation = entry("calc-input");
    calculation.set_text("200+10%");
    calculation.emit_activate();
    assert_eq!(label("calc-result"), "220");
    new_task.grab_focus();
    snapshot(&window, "desktop");
    let tasks = control("widget-task-list")
        .downcast::<gtk::ScrolledWindow>()
        .unwrap()
        .vadjustment();
    assert!(
        tasks.upper() <= tasks.page_size(),
        "Two short tasks need scrolling: {} / {}",
        tasks.upper(),
        tasks.page_size()
    );
    for title in descendants(board.canvas.upcast_ref())
        .into_iter()
        .filter(|w| w.is_mapped() && w.style_context().has_class("widget-title"))
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
    {
        assert!(
            !title.layout().unwrap().is_ellipsized(),
            "Clipped built-in title {}",
            title.text()
        );
    }
    active.refresh_for_test();
    for (view, card) in active
        .views
        .borrow()
        .iter()
        .zip(&active.desktop.borrow().widgets)
    {
        assert_eq!(
            (
                view.widget.allocated_width(),
                view.widget.allocated_height()
            ),
            (card.recipe.width(), card.recipe.height()),
            "{:?} outgrew its recipe",
            card.recipe.kind
        );
    }

    // Change interval preferences in an open editor. A pending task and
    // paused timer must survive the rebuild, even if an old entry fires.
    let editor = board.panel(Some(1), Rc::new(|| {}));
    let form = gtk::Window::new(gtk::WindowType::Toplevel);
    form.set_default_size(510, 440);
    form.add(&editor);
    form.show_all();
    settle();
    for (id, value) in [("widget-focus-minutes", 35.), ("widget-break-minutes", 7.)] {
        by_name(&editor, id)
            .downcast::<gtk::SpinButton>()
            .unwrap()
            .set_value(value);
    }
    snapshot(&form, "timer-settings");
    new_task.set_text("Project A draft");
    descendants(&editor)
        .into_iter()
        .filter_map(|c| c.downcast::<gtk::Button>().ok())
        .find(|button| button.label().as_deref() == Some(tr("Save Changes")))
        .unwrap()
        .emit_clicked();
    form.close();
    settle();
    new_task.set_text("obsolete event");
    assert_eq!(entry("widget-new-task").text(), "Project A draft");
    assert_eq!(label("widget-focus-time"), paused);
    click("widget-focus-reset");
    assert_eq!(label("widget-focus-time"), "35:00");
    click("widget-focus-next");
    assert_eq!(label("widget-focus-time"), "07:00");
    assert_eq!(label("widget-converted"), "77");
    assert_eq!(
        active.desktop.borrow().widgets[1].recipe.title,
        "Focus Timer"
    );
    let stale = entry("widget-new-task");
    let weak = Rc::downgrade(&active);
    drop(active);
    board.switch_workspace(42);
    settle();
    assert!(weak.upgrade().is_none());
    assert!(board.active.borrow().desktop.borrow().widgets.is_empty());
    stale.set_text("late paste");
    board.switch_workspace(0);
    settle();
    assert_eq!(entry("widget-new-task").text(), "Project A draft");
    assert_eq!(label("widget-converted"), "77");
    assert_eq!(label("widget-focus-time"), "07:00");
    assert!(control("widget-task")
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    window.close();
}
