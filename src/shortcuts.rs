//! Ask Wayland to deliver compositor shortcuts to Aster while its surface
//! has keyboard focus. This can free Meta+A or F12 without changing Plasma's
//! saved bindings. The keyboard button and Ctrl+Alt+K release the request.
//!
//! Keep the capture tied to the realized GTK surface. GDK owns the display
//! connection and the compositor reports whether inhibition is active.

use glib::translate::ToGlibPtr;
use gtk::prelude::*;
use std::ffi::c_void;
use wayland_client::{
    backend::{Backend, ObjectId},
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_registry, wl_seat::WlSeat, wl_surface::WlSurface},
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{
    zwp_keyboard_shortcuts_inhibit_manager_v1::ZwpKeyboardShortcutsInhibitManagerV1 as Manager,
    zwp_keyboard_shortcuts_inhibitor_v1::{
        self as protocol, ZwpKeyboardShortcutsInhibitorV1 as Inhibitor,
    },
};

// GDK's Wayland-specific accessors return borrowed pointers, unavailable in
// the portable gtk-rs API. No other module ever sees these pointers.
unsafe extern "C" {
    fn gdk_wayland_display_get_wl_display(display: *mut gdk::ffi::GdkDisplay) -> *mut c_void;
    fn gdk_wayland_window_get_wl_surface(window: *mut gdk::ffi::GdkWindow) -> *mut c_void;
    fn gdk_wayland_seat_get_wl_seat(seat: *mut gdk::ffi::GdkSeat) -> *mut c_void;
}

#[derive(Default)]
struct Status {
    active: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Status {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Status: ignore Manager);

impl Dispatch<Inhibitor, ()> for Status {
    fn event(
        state: &mut Self,
        _: &Inhibitor,
        event: protocol::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.active = matches!(event, protocol::Event::Active);
    }
}

pub struct Capture {
    inhibitor: Inhibitor,
    queue: EventQueue<Status>,
    status: Status,
    connection: Connection,
    // Keep the underlying display alive until all guest objects are dropped.
    _display: gdk::Display,
}

impl Capture {
    /// Call once per realized surface and release before it is unrealized.
    /// Attaching a second inhibitor for a seat/surface pair is a protocol error.
    pub fn new(window: &gtk::Window) -> Option<Self> {
        let gdk_window = window.window()?;
        let display = gdk_window.display();
        if display.type_().name() != "GdkWaylandDisplay" {
            return None;
        }
        let seat = display.default_seat()?;
        // SAFETY: Checked this is GDK's Wayland backend. The realized GTK
        // window and its display/seat remain live on this UI thread. The
        // foreign seat and surface wrappers are used only within this call.
        let (connection, surface, seat) = unsafe {
            let raw_display = gdk_wayland_display_get_wl_display(display.to_glib_none().0);
            let raw_surface = gdk_wayland_window_get_wl_surface(gdk_window.to_glib_none().0);
            let raw_seat = gdk_wayland_seat_get_wl_seat(seat.to_glib_none().0);
            if raw_display.is_null() || raw_surface.is_null() || raw_seat.is_null() {
                return None;
            }
            let connection =
                Connection::from_backend(Backend::from_foreign_display(raw_display.cast()));
            let surface = ObjectId::from_ptr(WlSurface::interface(), raw_surface.cast()).ok()?;
            let seat = ObjectId::from_ptr(WlSeat::interface(), raw_seat.cast()).ok()?;
            let surface = WlSurface::from_id(&connection, surface).ok()?;
            let seat = WlSeat::from_id(&connection, seat).ok()?;
            (connection, surface, seat)
        };
        let (globals, queue) = registry_queue_init::<Status>(&connection).ok()?;
        let manager: Manager = globals.bind(&queue.handle(), 1..=1, ()).ok()?;
        let inhibitor = manager.inhibit_shortcuts(&surface, &seat, &queue.handle(), ());
        manager.destroy();
        let mut capture = Self {
            inhibitor,
            queue,
            status: Status::default(),
            connection,
            _display: display,
        };
        capture.queue.roundtrip(&mut capture.status).ok()?;
        Some(capture)
    }

    pub fn active(&mut self) -> bool {
        // GTK reads the connection for us. Only dispatch events already queued
        // for the guest objects. Never block the UI waiting for a compositor.
        let _ = self.queue.dispatch_pending(&mut self.status);
        self.status.active
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.inhibitor.destroy();
        let _ = self.connection.flush();
    }
}
