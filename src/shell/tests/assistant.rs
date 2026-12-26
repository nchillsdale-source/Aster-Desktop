//! Real pointer resizing and long, formatted replies.
//! This checks the Assistant's layout and saved geometry. The separate
//! Wayland repaint fixture samples the wallpaper exposed by each drag.
use super::*;

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn assistant_resize() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/chat-config");
    let pulse = env::var("ASTER_TEST_PULSE").unwrap();
    gtk::init().unwrap();
    crate::install_styles();
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    let shell = Shell::build(&window, nested);
    if !nested {
        window.fullscreen();
    }
    window.show_all();
    pump(390);
    let reply = SAMPLE;
    shell
        .assistant
        .sample("How do I sum only the even numbers in a Rust slice?", reply);
    shell.show(Page::Assistant);
    pump(310);
    let surface = shell.popup.borrow().as_ref().unwrap().surface.clone();
    let initial = (surface.allocated_width(), surface.allocated_height());
    let corner = all_widgets(&shell)
        .into_iter()
        .find(|w| w.widget_name() == "assistant-corner")
        .unwrap();
    let (x, y) = corner
        .translate_coordinates(shell.controls(), 0, 0)
        .unwrap();
    eprintln!("Assistant at {initial:?}, grip at {x} {y}");
    screenshot(&shell, "assistant");
    assert!((x..x + corner.allocated_width()).contains(&1079));
    assert!((y..y + corner.allocated_height()).contains(&920));
    for action in "AbBCu".bytes() {
        std::fs::write(&pulse, [action]).unwrap();
        pump(110);
    }
    let resized = (surface.allocated_width(), surface.allocated_height());
    eprintln!("resized assistant: {resized:?}");
    assert_eq!(resized, (initial.0 + 289, initial.1 - 138));
    screenshot(&shell, "assistant-wide");
    let saved: serde_json::Value = crate::config::load("assistant-window");
    assert_eq!(saved["width"], resized.0);
    assert_eq!(saved["height"], resized.1);
    click(&shell, "frame-maximize");
    assert_eq!(surface.allocated_width(), 1576);
    assert_eq!(surface.allocated_height(), initial.1);
    click(&shell, "frame-maximize");
    assert_eq!(
        (surface.allocated_width(), surface.allocated_height()),
        resized
    );
    click(&shell, "Copy reply as Markdown");
    assert_eq!(
        window
            .clipboard(&gdk::SELECTION_CLIPBOARD)
            .wait_for_text()
            .unwrap(),
        reply
    );
    shell.close();
    shell.show(Page::Assistant);
    pump(125);
    let reopened = shell.popup.borrow().as_ref().unwrap().surface.clone();
    assert_eq!(
        (reopened.allocated_width(), reopened.allocated_height()),
        resized
    );
    shell.close();
    // A long answer should open at its heading rather than on the last
    // screen of text or the beginning of the preceding prompt.
    shell
        .assistant
        .sample(&"A long question. ".repeat(140), &reply.repeat(4));
    shell.show(Page::Assistant);
    pump(285);
    let lookup = |name: &str| {
        all_widgets(&shell)
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap()
    };
    assert_eq!(
        shell.controls().focused_widget(),
        Some(lookup("assistant-prompt"))
    );
    let scroll = lookup("assistant-history")
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    // Test the actual viewport edge, since an overlay can look fine until
    // the first scroll places its thumb across code and copy controls.
    assert!(!scroll.is_overlay_scrolling());
    let text = scroll.child().unwrap();
    let bar = scroll.vscrollbar().unwrap();
    assert!(bar.is_mapped());
    let (right, _) = text
        .translate_coordinates(&scroll, text.allocated_width(), 0)
        .unwrap();
    let (left, _) = bar.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(
        right <= left,
        "reply ends at {right}, scrollbar starts at {left}"
    );
    let heading = lookup("assistant-reply-heading");
    let (_, y) = heading.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(y.abs() < 4, "newest answer starts at y={y}");
    assert!(scroll.vadjustment().value() > 100.);
    assert!(scroll.vadjustment().upper() > scroll.vadjustment().page_size() * 3.);
    window.close();
}
