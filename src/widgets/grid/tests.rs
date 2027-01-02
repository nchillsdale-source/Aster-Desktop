use super::*;
use crate::widgets::{
    model::{Desktop, Kind, Recipe},
    tests::{descendants, settle},
    Board,
};

#[test]
fn grid_defaults_and_bad_values_leave_workspace_data_intact() {
    let mut legacy = serde_json::to_value(Desktop::default()).unwrap();
    assert!(legacy.get("grid").is_none());
    legacy["widgets"][2]["text"] = "private note".into();
    let desktop: Desktop = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(desktop.grid, Grid::default());
    for bad in [
        serde_json::json!(-1),
        0.into(),
        63.into(),
        1e30.into(),
        "no".into(),
    ] {
        legacy["grid"] = serde_json::json!({"enabled":true,"spacing":bad});
        let desktop: Desktop = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(desktop.widgets[2].recipe.text, "private note");
        assert_eq!(desktop.grid.spacing, 16);
    }
    assert!(serde_json::to_value(Recipe::new(Kind::Note))
        .unwrap()
        .get("grid")
        .is_none());
    for spacing in SPACINGS {
        let grid = Grid {
            enabled: true,
            spacing,
        };
        legacy["grid"] = serde_json::to_value(grid).unwrap();
        let desktop: Desktop = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(desktop.grid, grid);
    }
}

#[test]
fn a_saved_anchor_keeps_its_own_alignment_when_the_grid_or_text_changes() {
    let space = (1200, 680);
    let mut desktop = Desktop::default();
    desktop.grid.enabled = true;
    desktop.grid.spacing = 32;
    desktop.widgets[0].spot = desktop.dropped(0, (237, 148), space);
    desktop.grid.spacing = 48;
    desktop.grid.enabled = false;
    let mut restored: Desktop =
        serde_json::from_value(serde_json::to_value(desktop).unwrap()).unwrap();
    restored.widgets[0].measured.set((300, 155));
    let aligned = restored.layout(space)[0];
    assert_eq!((aligned.x, aligned.y), (224, 160));
    restored.widgets[0].spot = restored.dropped(0, (221, 157), space);
    let free = restored.layout(space)[0];
    assert_eq!((free.x, free.y), (221, 157));
}

#[test]
fn every_grid_size_snaps_to_nearest_point_including_both_edges() {
    let size = (230, 134);
    let space = (1007, 531);
    for spacing in SPACINGS {
        let grid = Grid {
            enabled: true,
            spacing,
        };
        for x in -5i32..800 {
            let (snapped, y) = grid.target((x, 1000), size, space);
            let distance = (0..777)
                .step_by(spacing as usize)
                .chain([777])
                .map(|n| x.abs_diff(n))
                .min()
                .unwrap();
            assert_eq!(snapped.abs_diff(x), distance);
            assert!(snapped % spacing == 0 || snapped == 777);
            assert_eq!(y, 397);
            assert_eq!(grid.target((snapped, y), size, space), (snapped, y));
        }
        assert_eq!(grid.target((189, 189), size, (150, 100)), (0, 0));
        assert_eq!(grid.nudge((1, 0), (1, 0), size, space), (spacing, 0));
        assert_eq!(
            grid.nudge((spacing + 1, 0), (-1, 0), size, space),
            (spacing, 0)
        );
        assert_eq!(
            grid.nudge((777, 397), (-1, 0), size, space),
            (777 / spacing * spacing, 397)
        );
        assert_eq!(grid.nudge((777, 23), (1, 0), size, space), (777, 23));
    }
    assert_eq!(
        Grid::default().nudge((87, 54), (1, 0), size, space),
        (88, 54)
    );
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn widget_grid() {
    exercise(false);
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn widget_grid_spanish_large() {
    exercise(true);
}

fn exercise(spanish: bool) {
    use crate::config;
    use gdk::keys::constants as key;
    use std::{cell::Cell, env, fs};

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
            &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
        )
        .unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
    let capture = |window: &gtk::Window, name: &str| {
        settle();
        window.check_resize();
        let image = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            window.allocated_width(),
            window.allocated_height(),
        )
        .unwrap();
        window.draw(&cairo::Context::new(&image).unwrap());
        let suffix = if spanish { "-es" } else { "" };
        let path = format!("/case/results/widgets-grid-{name}{suffix}.png");
        image
            .write_to_png(&mut fs::File::create(path).unwrap())
            .unwrap();
    };
    let opened = Rc::new(Cell::new(None));
    let surface = Board::new(
        glib::clone!(@strong opened => move |i| opened.set(i)),
        |message| panic!("{message}"),
    );
    let board = surface.active.borrow().clone();
    let desktop = gtk::Window::new(gtk::WindowType::Toplevel);
    desktop.set_decorated(false);
    desktop.set_default_size(1120, 692);
    surface.set_insets(32, 62);
    desktop.add(&surface.canvas);
    desktop.show_all();
    settle();
    let origin = || {
        let views = board.views.borrow();
        let widget = &views[0].widget;
        (board.layout.child_x(widget), board.layout.child_y(widget))
    };
    let initial = origin();
    let page = surface.widget_preferences();
    let settings = gtk::Window::new(gtk::WindowType::Toplevel);
    settings.set_decorated(false);
    settings.set_default_size(472, 510);
    settings.style_context().add_class("aster-settings");
    settings.add(&ui::scroll(&page));
    settings.show_all();
    settle();
    let by_name = |id: &str| {
        descendants(&page)
            .into_iter()
            .find(|w| w.is_mapped() && w.widget_name() == id)
            .unwrap_or_else(|| panic!("missing {id}"))
    };
    let toggle = by_name("widget-snap-to-grid")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    let spacing = by_name("widget-grid-spacing")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert!(!toggle.is_active() && toggle.can_focus() && !spacing.is_sensitive());
    assert_eq!(spacing.active_text().as_deref(), Some("16 px"));
    assert_eq!(
        toggle.accessible().unwrap().name().as_deref(),
        Some(if spanish {
            "Ajustar a la cuadrícula"
        } else {
            "Snap to Grid"
        })
    );
    assert_eq!(
        spacing.accessible().unwrap().name().as_deref(),
        Some(tr("Grid Spacing"))
    );
    let search = page.action_group("settings-search").unwrap();
    search.activate_action("reveal", Some(&tr("Snap to Grid").to_variant()));
    assert!(toggle.is_focus());
    capture(&settings, "off");
    toggle.clicked();
    assert!(spacing.is_sensitive());
    for (i, size) in SPACINGS.into_iter().enumerate() {
        spacing.set_active(Some(i as u32));
        assert_eq!(board.desktop.borrow().grid.spacing, size);
        assert_eq!(origin(), initial);
    }
    spacing.set_active(Some(3));
    search.activate_action("reveal", Some(&tr("Grid Spacing").to_variant()));
    assert!(spacing.is_focus() || spacing.focus_child().is_some());
    capture(&settings, "on");
    assert!(settings.allocated_width() <= 500);
    assert!(spacing.allocated_height() >= 44 && toggle.allocated_height() >= 44);
    toggle.clicked();
    assert_eq!(board.desktop.borrow().grid.spacing, 32);
    assert!(!spacing.is_sensitive());
    toggle.clicked();
    settings.close();
    settle();

    let handle = descendants(board.views.borrow()[0].widget.upcast_ref())
        .into_iter()
        .find(|w| w.widget_name() == "widget-move-handle")
        .unwrap();
    let pointer = |point: Point| (f64::from(point.0 + 18), f64::from(point.1 + 8));
    let saved = || serde_json::to_vec(&*board.desktop.borrow()).unwrap();
    let before = saved();
    board.start_drag(0, pointer(initial));
    board.move_drag(0, pointer((initial.0 + 1, initial.1)));
    assert_eq!(origin(), initial);
    board.move_drag(0, pointer((237, 148)));
    assert_eq!(origin(), (224, 160));
    capture(&desktop, "drag");
    assert_eq!(saved(), before);
    board.finish_drag(0, false);
    assert_eq!(origin(), initial);
    board.start_drag(0, pointer(initial));
    board.move_drag(0, pointer((237, 148)));
    board.finish_drag(0, true);
    settle();
    assert_eq!(origin(), (224, 160));
    assert!(handle.can_focus());
    desktop.set_focus(gtk::Widget::NONE);
    desktop.set_focus_visible(true);
    // GTK traverses the current spatial order. After the move, the clock
    // is below the monitor and may no longer be the first Tab stop.
    for _ in 0..12 {
        if handle.is_focus() || !desktop.child_focus(gtk::DirectionType::TabForward) {
            break;
        }
    }
    assert!(handle.is_focus(), "Tab must reach the clock");
    let keypress = |value: gdk::keys::Key| {
        use glib::translate::ToGlibPtr;
        let mut event = gdk::Event::new(gdk::EventType::KeyPress)
            .downcast::<gdk::EventKey>()
            .unwrap();
        event.as_mut().window = desktop.window().unwrap().to_glib_full();
        event.as_mut().keyval = *value;
        event.set_device(
            desktop
                .display()
                .default_seat()
                .unwrap()
                .keyboard()
                .as_ref(),
        );
        assert!(desktop.propagate_key_event(&event));
    };
    keypress(key::Right);
    keypress(key::Down);
    assert_eq!(origin(), (256, 192));
    keypress(key::Return);
    assert_eq!(opened.get(), Some(0));
    capture(&desktop, "placed");
    board.desktop.borrow_mut().locked = true;
    keypress(key::Left);
    board.start_drag(0, pointer(origin()));
    assert!(board.drag.get().is_none());
    assert_eq!(origin(), (256, 192));
    board.desktop.borrow_mut().locked = false;
    let space = board.space();
    assert_eq!(space.1 + 94, desktop.allocated_height());
    board.start_drag(0, pointer(origin()));
    board.move_drag(0, pointer((-500, 9999)));
    board.finish_drag(0, true);
    let bottom = space.1 - board.desktop.borrow().widgets[0].size().1;
    assert_eq!(origin(), (0, bottom));
    keypress(key::Up);
    let last = origin();
    assert!(last.1 < bottom && last.1 % 32 == 0);
    surface.switch_workspace(42);
    assert_eq!(
        surface.active.borrow().desktop.borrow().grid,
        Grid::default()
    );
    surface.switch_workspace(0);
    settle();
    let restored = surface.active.borrow();
    let model = restored.desktop.borrow();
    assert_eq!(
        model.grid,
        Grid {
            enabled: true,
            spacing: 32
        }
    );
    assert_eq!(
        model.widgets[0]
            .spot
            .pixels(restored.space(), model.widgets[0].size()),
        last
    );
    drop(model);
    restored.apply(None, Recipe::new(Kind::Clock));
    settle();
    let placed = restored.desktop.borrow().layout(restored.space())[3];
    assert_eq!(
        (placed.x % 32, placed.y % 32),
        (0, 0),
        "new card at {placed:?}"
    );
    desktop.hide();
}
