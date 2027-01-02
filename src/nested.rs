//! The ordinary Plasma preview never changes the host's desktop layers.
//! Inside our private COSMIC compositor the wallpaper, taskbar and open
//! overlays have different stacking and input requirements. Keep them on
//! separate native Wayland surfaces so real windows fit between them.
mod outputs;
pub(crate) use outputs::{
    current_connector, for_each_background, panel_monitor, primary, refresh_backgrounds,
    set_primary, wallpaper_canvases,
};

use glib::translate::ToGlibPtr;
use gtk::prelude::*;
use libloading::Library;
use std::{
    cell::Cell,
    ffi::{c_char, c_int},
    sync::OnceLock,
};

type Window = *mut gtk::ffi::GtkWindow;
type Set = unsafe extern "C" fn(Window, c_int);
type Anchor = unsafe extern "C" fn(Window, c_int, c_int);

const TOP: i32 = 2;
const BOTTOM: i32 = 3;
const ON_DEMAND: i32 = 2;
const EXCLUSIVE: i32 = 1;

/// GTK 3's layer shell adapter installs callbacks on the display. Its library
/// must outlive all GTK windows. Resolve the whole ABI before assigning any
/// Wayland role, so a missing symbol can safely fall back to windowed mode.
struct Api {
    _library: Library,
    init: unsafe extern "C" fn(Window),
    name: unsafe extern "C" fn(Window, *const c_char),
    layer: Set,
    anchor: Anchor,
    margin: Anchor,
    keyboard: Set,
    monitor: unsafe extern "C" fn(Window, *mut gdk::ffi::GdkMonitor),
    zone: Set,
}

impl Api {
    fn load() -> Result<Self, String> {
        // SAFETY: These declarations are from gtk-layer-shell.h, ABI 0.
        // Each pointer remains valid through the retained library handle.
        unsafe {
            let lib = Library::new("libgtk-layer-shell.so.0").map_err(|e| e.to_string())?;
            macro_rules! symbol {
                ($name:literal) => {
                    *lib.get(concat!("gtk_layer_", $name, "\0").as_bytes())
                        .map_err(|e| e.to_string())?
                };
            }
            let supported: unsafe extern "C" fn() -> c_int = symbol!("is_supported");
            if supported() == 0 {
                return Err("This compositor does not offer layer shell".into());
            }
            Ok(Self {
                init: symbol!("init_for_window"),
                name: symbol!("set_namespace"),
                layer: symbol!("set_layer"),
                anchor: symbol!("set_anchor"),
                margin: symbol!("set_margin"),
                keyboard: symbol!("set_keyboard_mode"),
                monitor: symbol!("set_monitor"),
                zone: symbol!("set_exclusive_zone"),
                _library: lib,
            })
        }
    }

    fn init_window(&self, window: &gtk::Window, name: &std::ffi::CStr, layer: i32) {
        window.set_decorated(false);
        let raw = window.to_glib_none().0;
        // SAFETY: All three windows are unrealized, owned by the GTK main
        // thread, and remain alive throughout these synchronous setters.
        unsafe {
            (self.init)(raw);
            (self.name)(raw, name.as_ptr());
            (self.layer)(raw, layer);
            for edge in 0..4 {
                (self.anchor)(raw, edge, i32::from(layer != 2 || edge != TOP));
            }
            // -1 allows the background and menus to extend behind the bar.
            // The reserved region on the bar itself is set as soon as GTK
            // has measured its content, not inferred from an icon size.
            (self.zone)(raw, -1);
            (self.keyboard)(raw, ON_DEMAND);
        }
    }
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

/// Create a content-sized overlay only within a shell that already owns the
/// layer surfaces. A passive readout must never steal keyboard focus.
pub(crate) fn floating(window: &gtk::Window, name: &std::ffi::CStr, interactive: bool) -> bool {
    let Some(Ok(api)) = API.get() else {
        return false;
    };
    if window.is_realized() {
        return false;
    }
    api.init_window(window, name, 3);
    // SAFETY: Initialized, unrealized window on the GTK main thread.
    unsafe {
        (api.keyboard)(
            window.to_glib_none().0,
            if interactive { EXCLUSIVE } else { 0 },
        );
    }
    if interactive {
        // Request focus for the newly opened view, then allow ordinary
        // keyboard focus transfers. A delayed or missing compositor event
        // must never leave a permanent exclusive keyboard grab.
        let pending = std::rc::Rc::new(Cell::new(true));
        let release = move |window: &gtk::Window| {
            if pending.replace(false) {
                // SAFETY: Live layer window in a GTK main-thread callback.
                unsafe { (api.keyboard)(window.to_glib_none().0, ON_DEMAND) };
                window.queue_draw();
            }
        };
        let on_focus = release.clone();
        window.connect_is_active_notify(move |window| {
            if window.is_active() {
                on_focus(window);
            }
        });
        glib::timeout_add_local_once(
            std::time::Duration::from_millis(700),
            glib::clone!(@weak window => move || release(&window)),
        );
    }
    true
}

/// Keep all four anchors of a full-output overlay and its negative exclusive
/// zone. A monitor change must never move the panel or another desktop layer.
pub(crate) fn overlay_monitor(window: &gtk::Window, monitor: &gdk::Monitor) -> bool {
    let Some(Ok(api)) = API.get() else {
        return false;
    };
    if window.is_mapped() || monitor.display() != Some(window.display()) {
        return false;
    }
    // SAFETY: The caller initialized an unmapped layer on this GTK display.
    unsafe { (api.monitor)(window.to_glib_none().0, monitor.to_glib_none().0) };
    true
}

/// Place an overlay at a logical-pixel offset inside the specified corner.
/// The negative exclusive zone keeps it from changing the desktop work area.
pub(crate) fn position_float(
    window: &gtk::Window,
    monitor: &gdk::Monitor,
    right: bool,
    bottom: bool,
    x: i32,
    y: i32,
) {
    let Some(Ok(api)) = API.get() else { return };
    let raw = window.to_glib_none().0;
    // SAFETY: Both objects belong to GTK's main thread. Edge values in
    // gtk-layer-shell are left, right, top and bottom in that order.
    unsafe {
        (api.monitor)(raw, monitor.to_glib_none().0);
        for (edge, enabled, offset) in [
            (0, !right, x),
            (1, right, x),
            (TOP, !bottom, y),
            (BOTTOM, bottom, y),
        ] {
            (api.anchor)(raw, edge, enabled.into());
            (api.margin)(raw, edge, if enabled { offset.max(0) } else { 0 });
        }
    }
}

pub struct Layers {
    api: &'static Api,
    pub panel: gtk::Window,
    pub controls: gtk::Window,
    reservation: Cell<Option<(bool, i32)>>,
    outputs: std::cell::OnceCell<std::rc::Rc<outputs::Outputs>>,
}

impl Layers {
    pub fn new(background: &gtk::Window) -> Result<Self, String> {
        if background.is_realized() {
            return Err("The background window is already realized".into());
        }
        let api = API.get_or_init(Api::load).as_ref().map_err(Clone::clone)?;
        let make_window = || {
            let surface = gtk::Window::new(gtk::WindowType::Toplevel);
            if let Some(screen) = gtk::prelude::WidgetExt::screen(&surface) {
                surface.set_visual(screen.rgba_visual().as_ref());
            }
            surface.style_context().add_class("layer-window");
            surface.set_default_size(1, 1);
            surface
        };
        let panel = make_window();
        let controls = make_window();
        api.init_window(background, c"aster-desktop", 0); // background
        api.init_window(&panel, c"aster-panel", 2); // top
        api.init_window(&controls, c"aster-overlays", 3); // overlay
        Ok(Self {
            api,
            panel,
            controls,
            reservation: Cell::new(None),
            outputs: std::cell::OnceCell::new(),
        })
    }

    pub fn watch_outputs(
        &self,
        background: &gtk::Window,
        board: &std::rc::Rc<crate::widgets::Board>,
    ) {
        self.outputs
            .get_or_init(|| outputs::Outputs::new(self, background, board));
    }

    pub fn reserve(&self, top: bool, pixels: i32) {
        if self.reservation.replace(Some((top, pixels))) == Some((top, pixels)) {
            return;
        }
        let raw = self.panel.to_glib_none().0;
        // SAFETY: This is the layer window initialized in new(). Always
        // anchor one vertical edge and both horizontal edges. A zero-height
        // reservation lets maximized apps extend through a hiding panel.
        unsafe {
            (self.api.anchor)(raw, TOP, top.into());
            (self.api.anchor)(raw, BOTTOM, (!top).into());
            (self.api.zone)(raw, if pixels > 0 { pixels } else { -1 });
        }
    }

    /// GtkOverlay moves each child in its own GDK window. When a child
    /// shrinks, GTK damages its old allocation, but its CSS shadow can
    /// extend past that rectangle. On a retained transparent layer this
    /// leaves a strip of the previous shadow after every drag event.
    ///
    /// Observe the parent after layout so that position-only moves count
    /// too. Use GTK's actual paint clip, including theme and scale changes,
    /// and ask the layer to repaint just the old overflow. The compositor
    /// can reuse the wallpaper and all other unaffected parts of the frame.
    pub fn track_shadow(&self, host: &gtk::Overlay, widget: &impl IsA<gtk::Widget>) {
        let previous = std::rc::Rc::new(Cell::new(None::<cairo::Region>));
        let controls = &self.controls;
        let child = widget.as_ref();
        host.connect_size_allocate(
            glib::clone!(@weak controls, @weak child, @strong previous => move |_, _| {
                if !child.get_visible() { return; }
                let Some((x, y)) = child.translate_coordinates(&controls, 0, 0) else { return; };
                let bounds = child.allocation();
                let clip = child.clip();
                // The allocation and clip share a local coordinate space. The
                // layer needs window coordinates, even for margins and insets.
                let shadow = cairo::Region::create_rectangle(&cairo::RectangleInt::new(
                    x + clip.x() - bounds.x(), y + clip.y() - bounds.y(),
                    clip.width(), clip.height(),
                ));
                let _ = shadow.subtract_rectangle(&cairo::RectangleInt::new(
                    x, y, bounds.width(), bounds.height(),
                ));
                if let Some(old) = previous.replace(Some(shadow.clone())) {
                    if old != shadow && !old.is_empty() { controls.queue_draw_region(&old); }
                }
            }),
        );
        child.connect_unmap(glib::clone!(@weak controls => move |_| {
            if let Some(old) = previous.take() { controls.queue_draw_region(&old); }
        }));
    }

    /// The bar's transparent shoulders and the space beside an open terminal
    /// must not absorb pointer events destined for the user's applications.
    pub fn input(window: &gtk::Window, rect: Option<(i32, i32, i32, i32)>) {
        if !window.is_realized() {
            return;
        }
        // GTK's null shape means the entire window accepts input. Always
        // send an explicit empty region when there is no interactive area.
        let region = match rect {
            Some((x, y, w, h)) if w > 0 && h > 0 => {
                cairo::Region::create_rectangle(&cairo::RectangleInt::new(x, y, w, h))
            }
            _ => cairo::Region::create(),
        };
        window.input_shape_combine_region(Some(&region));
    }

    /// Hovers never claim the keyboard. Shell::input_regions applies the
    /// pointer region on every map, including this first passive one.
    pub fn show_hint(&self) {
        if self.controls.is_mapped() {
            return;
        }
        // SAFETY: same GTK thread and live layer window as in reserve().
        unsafe {
            (self.api.keyboard)(self.controls.to_glib_none().0, 0);
        }
        self.controls.show();
    }

    /// Keep the overlay unmapped until its first use. Some compositors
    /// leave the keyboard with no destination when a focused layer unmaps.
    /// On close, release exclusive focus and keep the surface mapped.
    /// Shell::update_overlays then clears its pointer region so a click
    /// can transfer focus to an app, desktop widget or the panel.
    pub fn overlay(&self, open: bool, menu: bool) {
        if !open && !self.controls.is_mapped() {
            return;
        }
        let raw = self.controls.to_glib_none().0;
        // SAFETY: Same GTK thread and live layer window as in reserve().
        unsafe {
            let focus = menu || (open && !self.controls.is_active());
            (self.api.keyboard)(raw, if focus { EXCLUSIVE } else { ON_DEMAND });
        }
        if !open {
            self.controls.queue_draw();
            return;
        }
        if !self.controls.is_visible() {
            self.controls.show();
        }
    }

    /// Once the drawer has focus, let the user click a different application
    /// immediately. A focus event is more reliable than an arbitrary timeout.
    pub fn release_keyboard(&self) {
        // SAFETY: same window, still live in its GTK focus notification.
        unsafe {
            (self.api.keyboard)(self.controls.to_glib_none().0, ON_DEMAND);
        }
        self.controls.queue_draw();
    }

    pub fn shutdown(&self) {
        if let Some(outputs) = self.outputs.get() {
            outputs.shutdown();
        }
        self.controls.hide();
        self.panel.hide();
    }
}
