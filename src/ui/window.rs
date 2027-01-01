//! Aster's native GTK windows and in-desktop tools share their title, glyph,
//! colors and control sizes. Native title bars keep GTK's drag, snap, resize
//! and accessibility behavior. The shell handles those actions for overlays.
use super::*;
use crate::appearance::decorations::{Decorations, Side};
use crate::locale::tr;
use std::cell::Cell;

thread_local! {
    static DECORATIONS: Cell<Decorations> = Cell::new(Decorations::default());
    static PLACEMENT: preferences::Observers = preferences::Observers::default();
}

/// CSS controls the metrics and button appearance. Repack only when the
/// side changes so the active button and a live title drag keep their state.
pub(crate) fn apply_decorations(value: Decorations) {
    if DECORATIONS.replace(value).side != value.side {
        PLACEMENT.with(preferences::Observers::notify);
    }
}

/// Baseline for a full application on a desktop-sized display. Smaller
/// outputs constrain this size to their work area before showing a window.
pub(crate) const DEFAULT_WIDTH: i32 = 1160;
pub(crate) const DEFAULT_HEIGHT: i32 = 738;

pub(crate) fn brand(title: &str, symbol: &str) -> gtk::Box {
    let brand = hbox(8);
    brand.style_context().add_class("window-brand");
    brand.add(&icon(symbol, 18));
    let label = label(title, "window-name");
    label.set_single_line_mode(true);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(32);
    brand.add(&label);
    brand
}

/// Set up the whole GTK surface before it is realized. GTK paints the
/// native title separately from the body, but both share one wl_surface.
/// A detached desktop preview only needs the header, never a host blur.
pub(crate) fn native(
    window: &gtk::Window,
    title: &str,
    symbol: &str,
    modal: bool,
) -> gtk::HeaderBar {
    if !window.is_realized() {
        if let Some(screen) = gtk::prelude::WidgetExt::screen(window) {
            window.set_visual(screen.rgba_visual().as_ref());
        }
    }
    window.style_context().add_class("aster-glass");
    crate::appearance::blur::watch(window, None);
    titlebar(window, title, symbol, modal)
}

pub(crate) fn preview_titlebar(window: &gtk::Window) {
    titlebar(window, "Aster Desktop", "aster-logo", false);
}

fn titlebar(window: &gtk::Window, title: &str, symbol: &str, modal: bool) -> gtk::HeaderBar {
    let bar = gtk::HeaderBar::new();
    bar.style_context().add_class("window-header");
    bar.set_show_close_button(true);
    bar.set_decoration_layout(Some(DECORATIONS.get().side.layout(modal)));
    window.style_context().add_class("aster-decorated");
    PLACEMENT.with(|changes| {
        changes.observe(
            &bar,
            glib::clone!(@weak bar => move || {
                let layout = DECORATIONS.get().side.layout(modal);
                if bar.decoration_layout().as_deref() != Some(layout) {
                    bar.set_decoration_layout(Some(layout));
                }
            }),
        );
    });
    bar.set_has_subtitle(false);
    // Leave the center free for dragging. GTK would otherwise repeat the
    // application name beside the brand and Lumen's tab controls.
    bar.set_custom_title(Some(&hbox(0)));
    bar.pack_start(&brand(title, symbol));
    window.set_titlebar(Some(&bar));
    bar
}

/// A header used inside the desktop's overlay. The surface owns the actions,
/// so a tool can rebuild its content (e.g. after a model response) without
/// restarting the window or losing its geometry. Buttons added to the row
/// sit between the flexible drag area and the standard controls.
pub(crate) fn header(title: &str, symbol: &str, close_hint: &str) -> gtk::Box {
    let row = hbox(6);
    row.style_context().add_class("window-header");
    row.set_widget_name("aster-titlebar");

    let handle = gtk::EventBox::new();
    handle.set_widget_name("aster-title-drag");
    handle.set_visible_window(false);
    handle.add(&brand(title, symbol));
    handle.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::BUTTON1_MOTION_MASK,
    );
    handle.connect_button_press_event(|handle, event| {
        if event.button() != 1 {
            return glib::Propagation::Proceed;
        }
        if let Some(group) = handle.action_group("aster-frame") {
            if event.event_type() == gdk::EventType::DoubleButtonPress {
                group.activate_action("maximize", None);
            } else {
                group.activate_action("move-start", Some(&event.root().to_variant()));
            }
        }
        glib::Propagation::Stop
    });
    handle.connect_motion_notify_event(|handle, event| {
        if event.state().contains(gdk::ModifierType::BUTTON1_MASK) {
            if let Some(group) = handle.action_group("aster-frame") {
                group.activate_action("move", Some(&event.root().to_variant()));
            }
        }
        glib::Propagation::Stop
    });
    handle.connect_button_release_event(|handle, event| {
        if event.button() == 1 {
            if let Some(group) = handle.action_group("aster-frame") {
                // GDK can coalesce the last motion event when a fast drag
                // leaves the title bar between frames. The release still
                // carries the final pointer coordinates.
                group.activate_action("move", Some(&event.root().to_variant()));
                group.activate_action("move-end", None);
            }
        }
        glib::Propagation::Stop
    });
    handle.connect_grab_broken_event(|handle, _| {
        // A system popup or device removal can consume the button release.
        // End the visual drag too, so the window never stays transparent.
        if let Some(group) = handle.action_group("aster-frame") {
            group.activate_action("move-end", None);
        }
        glib::Propagation::Proceed
    });
    row.pack_start(&handle, true, true, 0);
    let controls = hbox(6);
    controls.style_context().add_class("window-controls");
    let minimize = icon_button(
        "window-minimize-symbolic",
        &tr("Minimize {title}").replace("{title}", title),
    );
    minimize.style_context().add_class("titlebutton");
    minimize.style_context().add_class("minimize");
    minimize.set_widget_name("frame-minimize");
    minimize.set_action_name(Some("aster-frame.minimize"));
    controls.add(&minimize);
    let maximize = gtk::ToggleButton::new();
    maximize.style_context().add_class("titlebutton");
    maximize.style_context().add_class("maximize");
    maximize.set_widget_name("frame-maximize");
    let glyph = icon("window-maximize-symbolic", 16);
    maximize.add(&glyph);
    let assistant = title == "Assistant";
    let name = if assistant { "assistant" } else { title };
    let restore = tr("Restore {name} size").replace("{name}", name);
    let expand = tr("Expand {name}").replace("{name}", name);
    maximize.set_tooltip_text(Some(&expand));
    accessible_name(&maximize, &expand);
    maximize.connect_toggled(move |button| {
        let full = button.is_active();
        glyph.set_icon_name(Some(if full {
            "window-restore-symbolic"
        } else {
            "window-maximize-symbolic"
        }));
        let hint = if full { &restore } else { &expand };
        button.set_tooltip_text(Some(hint));
        accessible_name(button, hint);
    });
    maximize.set_action_name(Some("aster-frame.maximize"));
    controls.add(&maximize);
    let close = icon_button("window-close-symbolic", close_hint);
    close.style_context().add_class("titlebutton");
    close.style_context().add_class("close");
    close.set_widget_name(if symbol == "aster-settings" {
        "settings-close"
    } else {
        "frame-close"
    });
    close.set_action_name(Some("aster-frame.close"));
    controls.add(&close);
    row.pack_end(&controls, false, false, 0);
    let place = glib::clone!(@weak row, @weak controls, @weak close => move || {
        let left = DECORATIONS.get().side == Side::Left;
        let pack = if left { gtk::PackType::Start } else { gtk::PackType::End };
        if row.child_pack_type(&controls) != pack {
            // Keep the existing objects, their action bindings and keyboard
            // focus. Pack Close against the outside edge on either side.
            row.set_child_pack_type(&controls, pack);
            row.reorder_child(&controls, 0);
            controls.reorder_child(&close, if left { 0 } else { 2 });
        }
    });
    place();
    PLACEMENT.with(|changes| changes.observe(&row, place));
    row
}

/// Keep content insets separate from the full-width title bar.
pub(crate) fn wrap(head: &gtk::Box, content: &gtk::Box) -> gtk::Box {
    let root = vbox(0);
    mount(&root, head, content);
    root
}

fn mount(root: &gtk::Box, head: &gtk::Box, content: &gtk::Box) {
    root.set_spacing(0);
    for item in head.children() {
        // Preserve the full-height title drag target. Let app-specific
        // actions and the window buttons use their natural height.
        if item.widget_name() != "aster-title-drag" {
            item.set_valign(gtk::Align::Center);
        }
    }
    root.add(head);
    content.style_context().add_class("window-body");
    root.pack_start(content, true, true, 0);
    head.show_all();
    content.show();
}

pub(crate) fn body(root: &gtk::Box, head: &gtk::Box, spacing: i32) -> gtk::Box {
    let content = vbox(spacing);
    mount(root, head, &content);
    content
}

/// Apply a saved or preferred *client* size before mapping. Transient windows
/// should open on the same output as their parent. Wayland does not specify
/// an output for a new top-level, so use the primary or first monitor as
/// a hint and leave the final size and placement to the compositor.
pub(crate) fn native_size(window: &gtk::Window, requested: (i32, i32), minimum: (i32, i32)) {
    use gdk::prelude::MonitorExt;

    let display = window.display();
    let monitor = window
        .transient_for()
        .and_then(|parent| parent.window())
        .or_else(|| window.window())
        .and_then(|surface| display.monitor_at_window(&surface))
        .or_else(|| display.primary_monitor())
        .or_else(|| {
            if display.n_monitors() > 0 {
                display.monitor(0)
            } else {
                None
            }
        });
    let area = monitor.map(|output| output.workarea());

    // Both APIs use logical pixels. GTK adds the decoration outside its
    // requested client size. Reserve room for the resize shadow on each
    // edge, including extra room for taller custom title bars.
    let fit = |size: i32, min: i32, space: Option<i32>, extra: i32| {
        if size == -1 {
            return -1; // natural height for prompts with wrapping text
        }
        let limit = space.filter(|&n| n > 0).map_or(size, |n| n - extra);
        size.min(limit).max(min).max(1)
    };
    let width = fit(requested.0, minimum.0, area.as_ref().map(|a| a.width()), 64);
    let height = fit(
        requested.1,
        minimum.1,
        area.as_ref().map(|a| a.height()),
        112 + i32::from(
            DECORATIONS
                .get()
                .height
                .saturating_sub(Decorations::default().height),
        ),
    );
    window.set_size_request(minimum.0, minimum.1);
    window.set_default_size(width, height);
}
