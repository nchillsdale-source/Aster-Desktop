//! Compact GTK helpers shared by the desktop, panels and feature popups.
pub mod picker;
pub(crate) mod preferences;
pub(crate) mod reorder;
pub(crate) mod symbolic;
pub(crate) mod system_icons;
pub(crate) mod window;
use gtk::prelude::*;

pub fn icon(name: &str, size: i32) -> gtk::Image {
    if let Some(image) = symbolic::image(name, size) {
        return image;
    }
    if let Some(artwork) = system_icons::lookup(name) {
        return artwork.image(size);
    }
    let image = gtk::Image::from_icon_name(Some(name), gtk::IconSize::Button);
    image.set_pixel_size(size);
    image
}

/// GTK's widget name is a CSS selector. Placeholder text also disappears
/// as soon as someone types. Give controls without a permanent, associated
/// label a separate name that AT-SPI can still read when they have a value.
pub(crate) fn accessible_name(widget: &impl IsA<gtk::Widget>, name: &str) {
    if let Some(accessible) = widget.accessible() {
        accessible.set_name(name);
    }
}

pub fn icon_button(name: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_tooltip_text(Some(tooltip));
    accessible_name(&button, tooltip);
    button.style_context().add_class("icon-button");
    button.add(&icon(name, 16));
    button
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.style_context().add_class(class);
    label
}

pub fn button(text: &str, class: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.style_context().add_class(class);
    button
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

/// Keep long paths, model names and untrusted snippets from widening a
/// popup. The full value is available on hover without interpreting markup.
pub fn short(text: &str, class: &str, chars: i32) -> gtk::Label {
    let label = label(text, class);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(chars);
    label.set_tooltip_text(Some(text));
    label
}

pub fn paragraph(text: &str, class: &str) -> gtk::Label {
    let label = label(text, class);
    label.set_line_wrap(true);
    label.set_line_wrap_mode(pango::WrapMode::WordChar);
    label.set_max_width_chars(50);
    label
}

/// A slim scrollbar still needs its own column. With GTK's overlay default,
/// showing the thumb covers the last characters of right-aligned values
/// (especially RAM usage), list icons and code. Reserve the full draggable
/// area only on overflow. Keep kinetic scrolling and wheel handling intact.
///
/// Apply this on Aster views only. A global GTK setting would also leak
/// policy into unrelated components or apps launched by the desktop.
pub(crate) fn scroller() -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.set_overlay_scrolling(false);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_shadow_type(gtk::ShadowType::None);
    scroll
}

/// Use a real scroller for dynamic panes so the action row stays reachable
/// on the minimum-height desktop, even when a model returns pages of code.
pub fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroll = scroller();
    scroll.set_can_focus(false);
    scroll.add(child);
    scroll
}

/// Size menus to their actual GTK rows, including separators and scaled
/// fonts. Leave room for the popover border, arrow and an outer gap. The
/// automatic scrollbar only takes a column if the contents really overflow.
pub(crate) fn menu_scroll(child: &impl IsA<gtk::Widget>, room: i32) -> gtk::ScrolledWindow {
    let frame = scroll(child);
    frame.set_propagate_natural_height(true);
    frame.set_propagate_natural_width(true);
    frame.set_max_content_height((room - 32).max(1));
    frame
}

pub(crate) fn menu_room(anchor: &impl IsA<gtk::Widget>) -> i32 {
    let display = anchor.display();
    anchor
        .window()
        .and_then(|surface| display.monitor_at_window(&surface))
        .or_else(|| display.primary_monitor())
        .or_else(|| {
            (display.n_monitors() > 0)
                .then(|| display.monitor(0))
                .flatten()
        })
        .map(|monitor| monitor.workarea().height())
        .filter(|&height| height > 1)
        .or_else(|| {
            anchor
                .toplevel()
                .map(|w| w.allocated_height())
                .filter(|&h| h > 1)
        })
        .unwrap_or(600)
}

/// A wrapped text view may report the width of its previous layout as
/// its minimum. External horizontal policy lets WordChar reflow the text
/// after a compositor resize without pushing adjacent actions offscreen.
pub(crate) fn wrapped_scroll(view: &gtk::TextView) -> gtk::ScrolledWindow {
    let scroll = scroll(view);
    scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Automatic);
    scroll
}

/// Selecting text for removal in a private review must not expose it
/// through middle-click paste. Attach once, before realizing the view.
/// Explicit Copy and Cut still use the regular clipboard.
pub(crate) fn private_selection(view: &gtk::TextView) {
    view.connect_realize(|view| {
        if let Some(buffer) = view.buffer() {
            buffer.remove_selection_clipboard(&view.clipboard(&gdk::SELECTION_PRIMARY));
        }
    });
    // Balance GTK's registration before the default unrealize handler,
    // clearing any selection first so reattaching cannot publish it.
    view.connect_unrealize(|view| {
        if let Some(buffer) = view.buffer() {
            if buffer.has_selection() {
                buffer.place_cursor(&buffer.iter_at_offset(buffer.cursor_position()));
            }
            buffer.add_selection_clipboard(&view.clipboard(&gdk::SELECTION_PRIMARY));
        }
    });
}

/// Capture only the requested widget on the disposable Wayland seat.
#[cfg(test)]
pub(crate) fn capture_widget(widget: &impl IsA<gtk::Widget>, name: &str) {
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let mode = std::env::var("ASTER_TEST_COMPOSITOR").unwrap();
    let path = format!("/case/results/{mode}-{name}.png");
    // Popovers may use a paused frame clock when Wayland has already
    // drawn their last frame. Their tests wait for the menu to open and
    // check its allocation before capture. A new tick isn't guaranteed.
    if widget.is::<gtk::Popover>() {
        assert!(widget.is_mapped(), "unmapped popover {name}");
    } else {
        // A mapped dialog can still have a queued allocation. Wait for
        // GTK to lay it out and paint it before drawing the surface.
        let clock = widget.frame_clock().expect("a realized test widget");
        let painted = std::rc::Rc::new(std::cell::Cell::new(false));
        let done = painted.clone();
        let signal = clock.connect_after_paint(move |_| done.set(true));
        widget.queue_draw();
        let timeout = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !painted.get() && std::time::Instant::now() < timeout {
            gtk::main_iteration_do(false);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        clock.disconnect(signal);
        assert!(painted.get(), "{name} did not reach the paint phase");
    }

    let (w, h) = (widget.allocated_width(), widget.allocated_height());
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
    widget.draw(&cairo::Context::new(&image).unwrap());
    image
        .with_data(|data| assert!(data.iter().any(|b| *b != 0), "empty capture of {name}"))
        .unwrap();
    image
        .write_to_png(&mut std::fs::File::create(&path).unwrap())
        .unwrap();
    eprintln!("Captured {path:?}, {w} x {h}");
}
