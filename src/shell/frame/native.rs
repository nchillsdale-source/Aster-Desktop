//! Real Wayland desktops must let the compositor interleave Aster tools
//! with normal applications. A full-screen layer can never provide that
//! ordering, even when most of its pixels are transparent. Each tool gets
//! one ordinary, non-modal toplevel with the same header and keyboard
//! actions as the single-window preview. Menus stay on the layer surface.

use super::*;
use crate::locale::tr;
use glib::translate::ToGlibPtr;

// GTK 3 normally takes its Wayland app ID from argv[0]. Source builds,
// packaged builds and helper paths should all resolve the same icon.
#[link(name = "libgdk-3.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn gdk_wayland_window_set_application_id(
        window: *mut gdk::ffi::GdkWindow,
        id: *const libc::c_char,
    );
}

impl Shell {
    pub(in crate::shell) fn native_tool(
        self: &Rc<Self>,
        layer: &gtk::Overlay,
        surface: &gtk::Box,
        spec: Spec,
    ) -> gtk::Window {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title(tr(spec.title));
        if let Some(screen) = gtk::prelude::WidgetExt::screen(&window) {
            window.set_visual(screen.rgba_visual().as_ref());
        }
        // In GTK 3 the xdg_toplevel is created on map. Setting the ID
        // earlier is ignored, leaving every window under the process name.
        // Keep tools distinct for placement, even in a translated session.
        // Aster groups these under the shell's public ID everywhere else.
        let tool_id = std::ffi::CString::new(format!("{}.{}", crate::SHELL_ID, spec.key))
            .expect("Aster tool keys are static identifiers");
        window.connect_map(move |window| {
            if let Some(native) = window.window() {
                // SAFETY: native_tool is only constructed on a working
                // Wayland layer-shell backend. The mapped GdkWindow
                // and the captured NUL-terminated ID live through this call.
                unsafe {
                    gdk_wayland_window_set_application_id(
                        native.to_glib_none().0,
                        tool_id.as_ptr(),
                    );
                }
            }
        });
        window.style_context().add_class("aster-native-tool");
        // GTK supplies the input-only resize margins. An empty custom
        // titlebar enables client decoration without drawing a second bar
        // above the actual title and actions inside the tool.
        let chrome = ui::hbox(0);
        chrome.set_no_show_all(true);
        window.set_titlebar(Some(&chrome));
        window.add(layer);
        surface.style_context().add_class("aster-window");
        let placement = load_placement(spec);
        // The desktop layer is assigned to Aster's selected output.
        // Before the first configure, GTK may still report a placeholder
        // monitor. Once mapped, the real layer's logical allocation wins.
        let desktop_size = (
            self.window.allocated_width(),
            self.window.allocated_height(),
        );
        let (screen_w, screen_h) = if desktop_size.0 > 1 && desktop_size.1 > 1 {
            desktop_size
        } else {
            let display = self.window.display();
            self.window
                .window()
                .and_then(|w| display.monitor_at_window(&w))
                .or_else(|| display.primary_monitor())
                .map_or((1280, 800), |m| {
                    let area = m.geometry();
                    (area.width(), area.height())
                })
        };
        let room = Rect {
            x: 0,
            y: 0,
            w: (screen_w - 24).max(1),
            h: (screen_h - self.taskbar().height() - 24).max(1),
        };
        let preferred = Placement {
            expanded: false,
            snapped: None,
            ..placement
        }
        .fit(spec, room, spec.minimum.0, |_| spec.minimum.1);
        window.set_default_size(preferred.w, preferred.h);
        surface.set_size_request(spec.minimum.0.min(room.w), spec.minimum.1.min(room.h));
        if placement.expanded {
            window.maximize();
        }

        let actions = gio::SimpleActionGroup::new();
        let maximize =
            gio::SimpleAction::new_stateful("maximize", None, &placement.expanded.to_variant());
        maximize.connect_activate(glib::clone!(@weak window => move |_,_| {
            if window.is_maximized() { window.unmaximize() } else { window.maximize() }
        }));
        actions.add_action(&maximize);
        window.connect_is_maximized_notify(glib::clone!(@weak maximize => move |w| {
            maximize.set_state(&w.is_maximized().to_variant());
        }));
        for name in [
            "move-start",
            "move",
            "move-end",
            "minimize",
            "close",
            "restore",
        ] {
            let tuple = <(f64, f64)>::static_variant_type();
            let ty = matches!(name, "move" | "move-start").then_some(tuple.as_ref());
            let action = gio::SimpleAction::new(name, ty);
            action.connect_activate(glib::clone!(@weak window, @weak self as shell, @weak layer => move |_,arg| {
                if !window.is_mapped() {return;}
                match name {
                    "minimize" => {
                        // GTK keeps iconified Wayland windows mapped.
                        // Retire keyboard ownership synchronously, before
                        // any queued key can activate a hidden control.
                        if shell.popup.borrow().as_ref().is_some_and(|p| p.layer == layer) {
                            shell.minimize();
                        } else {
                            window.iconify();
                        }
                    },
                    "close" => window.close(),
                    "restore" => window.unmaximize(),
                    "move-start" => if let Some((x,y)) = arg.and_then(glib::Variant::get::<(f64,f64)>) {
                        // Must run synchronously on the actual button press.
                        // Wayland validates the serial and owns the drag.
                        window.begin_move_drag(1, x.round() as i32, y.round() as i32, gtk::current_event_time());
                    },
                    // Motion, snap, release and effects belong to aster-comp.
                    _ => {}
                }
            }));
            actions.add_action(&action);
        }
        surface.insert_action_group("aster-frame", Some(&actions));

        // Focus can come from the title, the taskbar or Alt+Tab. Never
        // present a window on receiving focus; doing so would steal it back
        // while switching between applications.
        window.connect_is_active_notify(
            glib::clone!(@weak self as shell, @weak layer => move |host| {
                if host.is_active() && host.is_visible() { shell.activate_layer(&layer); }
            }),
        );
        window.connect_key_press_event(glib::clone!(@weak self as shell, @weak layer =>
            @default-return glib::Propagation::Proceed, move |host,event| {
                // Only focus notifications can promote a native tool.
                // Discard a queued key after the host has been iconified,
                // even before the compositor acknowledges the minimize.
                let active = shell.popup.borrow().as_ref().is_some_and(|p| p.layer == layer);
                if !host.is_active() || !active || shell.key(host, event) { return glib::Propagation::Stop; }
                glib::Propagation::Proceed
        }));
        window.connect_delete_event(glib::clone!(@weak self as shell, @weak layer =>
            @default-return glib::Propagation::Proceed, move |host, _| {
                if host.is_visible() {
                    shell.close_native(&layer);
                }
                glib::Propagation::Proceed
        }));

        // Remember the last normal size, never the maximized allocation or
        // a continuously sampled set of coordinates. Wayland chooses the
        // position. Keep the preview's saved position for later preview use.
        let size = Rc::new(Cell::new((preferred.w, preferred.h)));
        let measured = size.clone();
        surface.connect_size_allocate(glib::clone!(@weak window => move |_, area| {
            if window.is_maximized() || !window.is_mapped() { return; }
            if area.width() > 1 && area.height() > 1 {
                measured.set((area.width(), area.height()));
            }
        }));
        window.connect_unmap(move |win| {
            let (width, height) = size.get();
            let next = Placement {
                width,
                height,
                expanded: win.is_maximized(),
                ..placement
            };
            if next != placement && crate::shell::settings::windows::remember_enabled() {
                if let Err(err) = config::save(spec.key, &next) {
                    eprintln!("Unable to save Aster window size ({err})");
                }
            }
        });
        window
    }
}
