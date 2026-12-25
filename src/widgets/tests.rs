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
            .push(Card { recipe, spot });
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

fn note_buffer(board: &Board) -> gtk::TextBuffer {
    descendants(board.layout.upcast_ref())
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::TextView>().ok())
        .and_then(|text| text.buffer())
        .expect("the default desktop includes a note")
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
