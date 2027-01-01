use super::*;
use crate::{config, ui};
use gtk::prelude::*;
use std::{cell::RefCell, rc::Rc, time::Duration};

#[test]
fn decoration_limits_and_native_layouts() {
    let initial = Decorations::default();
    assert_eq!(serde_json::from_str::<Decorations>("{}").unwrap(), initial);
    assert_eq!(initial.side.layout(false), ":minimize,maximize,close");
    assert_eq!(initial.side.layout(true), ":close");
    assert_eq!(Side::Left.layout(true), "close:");
    assert_eq!(Side::Left.layout(false), "close,minimize,maximize:");
    let low = Decorations {
        height: 0,
        radius: 0,
        ..initial
    }
    .normalized();
    assert_eq!((low.height, low.radius), (MIN_HEIGHT, 0));
    let high = Decorations {
        height: u8::MAX,
        radius: u8::MAX,
        side: Side::Left,
        style: Style::Color,
    }
    .normalized();
    assert_eq!((high.height, high.radius), (MAX_HEIGHT, MAX_RADIUS));
    assert_eq!(
        serde_json::from_value::<Decorations>(serde_json::to_value(high).unwrap()).unwrap(),
        high
    );
    assert!(serde_json::from_str::<Decorations>(r#"{"side":"close:"}"#).is_err());
    assert!(serde_json::from_str::<Decorations>(r#"{"css":"button { color: red; }"}"#).is_err());
}

fn pump() {
    let until = std::time::Instant::now() + Duration::from_millis(200);
    while std::time::Instant::now() < until {
        if gtk::events_pending() {
            gtk::main_iteration_do(false);
        } else {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

// GTK 3 infers the opaque region of the *whole* surface from the window's
// background color, although it paints that background below the title bar.
// Exercise the two paints separately, including the corners at their join.
fn alpha(widget: &impl IsA<gtk::Widget>, x: i32, y: i32) -> u8 {
    let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, 160, 52).unwrap();
    gtk::render_background(
        &widget.style_context(),
        &cairo::Context::new(&image).unwrap(),
        0.,
        0.,
        160.,
        52.,
    );
    let offset = (image.stride() * y + x * 4) as usize;
    let data = image.data().unwrap();
    (u32::from_ne_bytes(data[offset..offset + 4].try_into().unwrap()) >> 24) as u8
}

#[test]
#[ignore = "requires a disposable Wayland profile"]
fn native_glass_titlebars() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    gtk::init().unwrap();
    crate::install_styles();
    let dialog = gtk::Dialog::builder().use_header_bar(0).build();
    dialog.set_border_width(12);
    dialog.style_context().add_class("lumen");
    check_glass(dialog.upcast_ref(), true);
    // Also cover a native window without any Lumen-specific style classes.
    check_glass(&gtk::Window::new(gtk::WindowType::Toplevel), false);
}

fn check_glass(window: &gtk::Window, modal: bool) {
    use crate::appearance::{self, model::Design};
    let mut design = Design::default();
    design.glass.enabled = true;
    appearance::activate(design);
    let header = ui::window::native(window, "Test", "folder", modal);
    window.set_default_size(458, 300);
    window.show_all();
    pump();
    for transparency in [18, 0, 30] {
        design.glass.transparency = transparency;
        appearance::activate(design);
        pump();
        let tint = alpha(window, 80, 26);
        let title = alpha(&header, 80, 26);
        assert_eq!(tint == 255, title == 255, "window {tint}, header {title}");
        assert_eq!(
            tint == 255,
            transparency == 0,
            "transparency {transparency}, tint {tint}"
        );
        assert_eq!(alpha(&header, 0, 0), 0);
        for x in [0, 159] {
            assert!(alpha(&header, x, 50) >= 175);
            assert!(alpha(window, x, 0) >= 175);
            assert_eq!(alpha(window, x, 51), 0);
        }
        if std::env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic") {
            let region = appearance::blur::frame(window);
            let (x, y) = header.translate_coordinates(window, 0, 0).unwrap();
            let (w, h) = window.size();
            assert_eq!(
                region,
                (transparency != 0).then_some((x, y, w, h + header.allocated_height()))
            );
        }
    }
    window.close();
}

fn find(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    widget
        .downcast_ref::<gtk::Container>()?
        .children()
        .iter()
        .find_map(|child| find(child, name))
}

#[test]
#[ignore = "requires a disposable Wayland profile"]
fn decoration_editor_compact() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    std::env::set_var("XDG_CONFIG_HOME", "/case/fixture/decoration-editor");
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true}),
    )
    .unwrap();
    gtk::init().unwrap();
    crate::locale::initialize();
    crate::accessibility::install(false);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let values = changes.clone();
    let editor = Editor::new(Decorations::default(), move |value| {
        values.borrow_mut().push(value)
    });
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(424, 410);
    let scroll = ui::scroll(&editor.root);
    window.add(&scroll);
    window.show_all();
    pump();
    assert!(scroll.hadjustment().upper() <= scroll.hadjustment().page_size() + 1.);
    let preset = Decorations {
        height: 62,
        radius: 18,
        side: Side::Left,
        style: Style::Color,
    };
    editor.sync(preset);
    assert!(changes.borrow().is_empty());
    let control = |id| find(editor.root.upcast_ref(), id).unwrap();
    let height = control("decoration-height")
        .downcast::<gtk::Scale>()
        .unwrap();
    let radius = control("decoration-radius")
        .downcast::<gtk::Scale>()
        .unwrap();
    let right = control("decoration-right")
        .downcast::<gtk::RadioButton>()
        .unwrap();
    let round = control("decoration-round")
        .downcast::<gtk::RadioButton>()
        .unwrap();
    assert!(!right.is_active() && !round.is_active());
    assert_eq!(height.value(), 62.);
    assert_eq!(radius.value(), 18.);
    assert_eq!(height.allocated_width(), radius.allocated_width());
    assert_eq!(
        height.accessible().unwrap().name().as_deref(),
        Some("Altura de la barra")
    );
    height.grab_focus();
    height.set_value(58.);
    pump();
    assert!(height.is_focus());
    ui::capture_widget(&editor.root, "decorations-compact");
    assert_eq!(
        changes.borrow().as_slice(),
        &[Decorations {
            height: 58,
            ..preset
        }]
    );
    right.emit_clicked();
    radius.set_value(8.);
    window.set_focus_visible(true);
    round.grab_focus();
    round.emit_clicked();
    pump();
    assert!(round.is_focus() && round.is_active() && right.is_active());
    assert!(round.style_context().color(round.state_flags()).red() < 0.2);
    assert_eq!(
        changes.borrow().last(),
        Some(&Decorations {
            height: 58,
            radius: 8,
            side: Side::Right,
            style: Style::Round
        })
    );
    ui::capture_widget(&editor.root, "decorations-focus");
    editor.sync(Decorations::default());
    assert_eq!(changes.borrow().len(), 4);
    window.close();
}
