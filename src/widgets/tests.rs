//! Native input and allocation checks on the project's isolated compositor.
//! All anchors are changed in memory. Real user profiles are never sampled.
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
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    board.desktop.replace(Desktop::default());
    board.rebuild();
    board.set_insets(28, 56);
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
    board.set_insets(0, 0);
    board.rebuild();
    settle();
    assert_eq!(board.canvas.allocated_height(), board.space().1);
    board.refresh_for_test();
    window.hide();
}
