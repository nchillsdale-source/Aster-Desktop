//! Request real background blur for the visible part of a GTK surface.
//! The compositor does the sampling. The shell never reads desktop pixels.
//! Keep at most one protocol object on a wl_surface, even when multiple
//! menus share a fullscreen layer. Let GDK own every surface commit.
use glib::translate::ToGlibPtr;
use gtk::prelude::*;
use std::{
    cell::{Cell, OnceCell, RefCell},
    ffi::c_void,
    rc::{Rc, Weak},
};
use wayland_client::{
    backend::{Backend, ObjectId},
    delegate_noop,
    protocol::{
        wl_callback::WlCallback, wl_compositor::WlCompositor, wl_region::WlRegion, wl_registry,
        wl_surface::WlSurface,
    },
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{self as manager, ExtBackgroundEffectManagerV1 as Manager},
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1 as Effect,
};

unsafe extern "C" {
    fn gdk_wayland_display_get_wl_display(display: *mut gdk::ffi::GdkDisplay) -> *mut c_void;
    fn gdk_wayland_window_get_wl_surface(window: *mut gdk::ffi::GdkWindow) -> *mut c_void;
}

#[derive(Default)]
struct State {
    manager: Option<(u32, Manager)>,
    compositor: Option<WlCompositor>,
    discovered: bool,
    blur: Option<bool>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if version > 0 => {
                if interface == Manager::interface().name && state.manager.is_none() {
                    state.manager = Some((name, registry.bind(name, 1, qh, ())));
                } else if interface == WlCompositor::interface().name && state.compositor.is_none()
                {
                    state.compositor = Some(registry.bind(name, 1, qh, ()));
                }
            }
            wl_registry::Event::GlobalRemove { name }
                if state.manager.as_ref().is_some_and(|(id, _)| *id == name) =>
            {
                if let Some((_, manager)) = state.manager.take() {
                    manager.destroy();
                }
                state.blur = None;
                glib::idle_add_local_once(refresh);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        _: wayland_client::protocol::wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.discovered = true;
    }
}

impl Dispatch<Manager, ()> for State {
    fn event(
        state: &mut Self,
        sender: &Manager,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Capabilities { flags } = event {
            if state
                .manager
                .as_ref()
                .is_none_or(|(_, current)| current != sender)
            {
                return;
            }
            let available =
                matches!(flags, WEnum::Value(f) if f.contains(manager::Capability::Blur));
            if state.blur.replace(available) != Some(available) {
                // Avoid re-entering the client queue from a dispatch callback.
                glib::idle_add_local_once(refresh);
            }
        }
    }
}
delegate_noop!(State: ignore WlRegion);
delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore Effect);

struct Client {
    queue: EventQueue<State>,
    state: State,
    connection: Connection,
    display: gdk::Display,
}

impl Client {
    fn new(display: gdk::Display) -> Option<Self> {
        if display.type_().name() != "GdkWaylandDisplay" {
            return None;
        }
        // SAFETY: GDK owns this Wayland display. Keep it referenced until
        // our foreign queue and connection have both been released.
        let connection = unsafe {
            let raw = gdk_wayland_display_get_wl_display(display.to_glib_none().0);
            if raw.is_null() {
                return None;
            }
            Connection::from_backend(Backend::from_foreign_display(raw.cast()))
        };
        // The GDK thread owns the display and reads its socket. Never
        // block it on a Wayland round trip or start a second reader.
        let queue = connection.new_event_queue::<State>();
        let qh = queue.handle();
        connection.display().get_registry(&qh, ());
        connection.display().sync(&qh, ());
        let _ = connection.flush();
        // Drain pending discovery messages for a bounded time only.
        // Ordinary allocations also drain the queue, so a slow, resumed
        // compositor can report its capabilities after this timer stops.
        let mut remaining = 100;
        glib::timeout_add_local(std::time::Duration::from_millis(12), move || {
            remaining -= 1;
            let waiting = CLIENT.with(|slot| {
                let Some(Some(client)) = slot.get() else {
                    return false;
                };
                let mut client = client.borrow_mut();
                let Client { queue, state, .. } = &mut *client;
                if queue.dispatch_pending(state).is_err() {
                    return false;
                }
                let _ = queue.flush();
                !state.discovered || (state.manager.is_some() && state.blur.is_none())
            });
            if waiting && remaining > 0 {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        Some(Self {
            queue,
            state: State::default(),
            connection,
            display,
        })
    }

    fn create(&self, native: &gdk::Window) -> Option<Effect> {
        if self.display != native.display() || native.is_destroyed() {
            return None;
        }
        // SAFETY: The checked Wayland GdkWindow is mapped on this thread.
        // Convert the borrowed wl_surface only for the duration of the call.
        let surface = unsafe {
            let raw = gdk_wayland_window_get_wl_surface(native.to_glib_none().0);
            if raw.is_null() {
                return None;
            }
            let id = ObjectId::from_ptr(WlSurface::interface(), raw.cast()).ok()?;
            WlSurface::from_id(&self.connection, id).ok()?
        };
        Some(self.state.manager.as_ref()?.1.get_background_effect(
            &surface,
            &self.queue.handle(),
            (),
        ))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radius: i32,
}

impl Rect {
    fn for_widget(window: &gtk::Window, widget: &gtk::Widget, radius: i32) -> Option<Self> {
        // The GDK allocation includes transparent client-side shadows.
        // GTK's client size includes dialog borders and content margins,
        // unlike the child allocation. It excludes the native title bar.
        let (x, y, w, h) = if widget == window.upcast_ref::<gtk::Widget>() {
            let top = window.titlebar().filter(|b| b.is_mapped())?;
            let (x, y) = top.translate_coordinates(window, 0, 0)?;
            let (w, h) = window.size();
            (x, y, w, h + top.allocated_height())
        } else {
            let (x, y) = widget.translate_coordinates(window, 0, 0)?;
            (x, y, widget.allocated_width(), widget.allocated_height())
        };
        (w > 1 && h > 1).then_some(Self { x, y, w, h, radius })
    }

    // Combine consecutive rows with the same inset. Each Wayland region
    // rectangle also has to be clipped against every bent glass band.
    fn strips(self, mut add: impl FnMut(i32, i32, i32, i32)) {
        let Self { x, y, w, h, radius } = self;
        let r = radius.min(w / 2).min(h / 2);
        let (mut start, mut inset) = (0, r);
        for row in 0..=r {
            let dy = f64::from(r - row) - 0.5;
            let next = if row == r {
                0
            } else {
                r - (f64::from(r * r) - dy * dy).sqrt().round() as i32
            };
            if inset != next {
                if row > start && w > inset * 2 {
                    add(x + inset, y + start, w - inset * 2, row - start);
                    add(x + inset, y + h - row, w - inset * 2, row - start);
                }
                (start, inset) = (row, next);
            }
            if inset == 0 {
                break;
            }
        }
        if h > start * 2 {
            add(x, y + start, w, h - start * 2);
        }
    }
}

#[cfg(test)]
#[test]
fn rounded_blur_strips_cover_each_original_row_once() {
    for (w, h) in [(3, 3), (8, 10), (21, 4), (41, 41), (680, 420)] {
        for radius in 0..=21 {
            let rect = Rect {
                x: -7,
                y: 13,
                w,
                h,
                radius,
            };
            let mut rows = vec![None; h as usize];
            let mut count = 0;
            rect.strips(|x, y, width, height| {
                assert!(width > 0 && height > 0);
                count += 1;
                for row in y - rect.y..y - rect.y + height {
                    assert!(rows[row as usize].replace((x, width)).is_none());
                }
            });
            let r = radius.min(w / 2).min(h / 2);
            for row in 0..h {
                let edge = row.min(h - 1 - row);
                let dy = f64::from(r - edge) - 0.5;
                let inset = if edge >= r {
                    0
                } else {
                    r - (f64::from(r * r) - dy * dy).sqrt().round() as i32
                };
                assert_eq!(rows[row as usize], Some((rect.x + inset, w - 2 * inset)));
            }
            if r == 12 {
                assert_eq!(count, 15);
            }
        }
    }
}

struct Binding {
    effect: Effect,
    regions: Vec<Rect>,
}

impl Drop for Binding {
    fn drop(&mut self) {
        self.effect.destroy();
    }
}

#[derive(Default)]
struct Host {
    window: glib::WeakRef<gtk::Window>,
    parts: RefCell<Vec<glib::WeakRef<gtk::Widget>>>,
    binding: RefCell<Option<Binding>>,
    pending: Cell<bool>,
}

thread_local! {
    static HOSTS: RefCell<Vec<Weak<Host>>> = const { RefCell::new(Vec::new()) };
    static CLIENT: OnceCell<Option<RefCell<Client>>> = const { OnceCell::new() };
}

impl Host {
    fn get(window: &gtk::Window) -> Rc<Self> {
        HOSTS.with_borrow_mut(|all| {
            all.retain(|w| w.strong_count() > 0);
            if let Some(host) = all
                .iter()
                .filter_map(Weak::upgrade)
                .find(|h| h.window.upgrade().as_ref() == Some(window))
            {
                return host;
            }
            let host = Rc::new(Self {
                window: window.downgrade(),
                ..Default::default()
            });
            all.push(Rc::downgrade(&host));
            // GDK can replace wl_surface between unmap and remap, even if
            // the GdkWindow itself survives. Never reuse its old effect.
            window.connect_unmap(glib::clone!(@strong host => move |_| {host.binding.take();}));
            window.connect_unrealize(glib::clone!(@strong host => move |_| {host.binding.take();}));
            host
        })
    }

    fn schedule(self: &Rc<Self>) {
        if (!super::wants_blur() && self.binding.borrow().is_none()) || self.pending.replace(true) {
            return;
        }
        glib::idle_add_local_once(glib::clone!(@weak self as host => move || {
            host.pending.set(false);
            host.update();
        }));
    }

    fn update(&self) {
        let Some(window) = self.window.upgrade().filter(|w| w.is_mapped()) else {
            self.binding.take();
            return;
        };
        let mut regions = Vec::new();
        if super::wants_blur() {
            let radius = i32::from(super::ACTIVE.get().decorations.radius);
            for widget in self
                .parts
                .borrow()
                .iter()
                .filter_map(glib::WeakRef::upgrade)
            {
                if !widget.is_mapped() || !widget.is_visible() {
                    continue;
                }
                let style = widget.style_context();
                let r = if style.has_class("desktop-panel") {
                    if style.has_class("opaque-panel") {
                        continue;
                    }
                    if widget
                        .parent()
                        .and_then(|p| p.downcast::<gtk::Revealer>().ok())
                        .is_some_and(|v| !v.reveals_child())
                    {
                        continue;
                    }
                    if style.has_class("dock") {
                        21
                    } else {
                        0
                    }
                } else if super::ACTIVE.get().glass.transparency == 0 {
                    continue;
                } else if window.is_maximized() {
                    0
                } else if style.has_class("aster-window") || style.has_class("aster-glass") {
                    radius
                } else if style.has_class("desktop-menu") {
                    12
                } else {
                    18
                };
                if let Some(rect) = Rect::for_widget(&window, &widget, r) {
                    regions.push(rect);
                }
            }
        }
        if regions.is_empty() {
            if self.binding.take().is_some() {
                window.queue_draw();
            }
            return;
        }
        let Some(native) = window.window() else {
            return;
        };
        CLIENT.with(|slot| {
            let Some(client) = slot.get_or_init(|| Client::new(native.display()).map(RefCell::new))
            else {
                return;
            };
            let mut client = client.borrow_mut();
            let Client { queue, state, .. } = &mut *client;
            if queue.dispatch_pending(state).is_err() || state.blur != Some(true) {
                if self.binding.take().is_some() {
                    window.queue_draw();
                }
                return;
            }
            let Some(compositor) = client.state.compositor.as_ref() else {
                return;
            };
            let mut binding = self.binding.borrow_mut();
            if binding.is_none() {
                let Some(effect) = client.create(&native) else {
                    return;
                };
                *binding = Some(Binding {
                    effect,
                    regions: vec![],
                });
            }
            let Some(binding) = binding.as_mut() else {
                return;
            };
            if binding.regions == regions {
                return;
            }
            let region = compositor.create_region(&client.queue.handle(), ());
            for rect in &regions {
                rect.strips(|x, y, w, h| region.add(x, y, w, h));
            }
            binding.effect.set_blur_region(Some(&region));
            region.destroy();
            binding.regions = regions;
            window.queue_draw();
        });
    }
}

/// Aster's one-window preview can use tint, light and shadow. Do not
/// request blur on the host desktop beneath the entire preview window.
pub(crate) fn watch(widget: &impl IsA<gtk::Widget>, layout: Option<&gtk::Widget>) {
    let widget = widget.as_ref();
    let parent = Rc::new(RefCell::new(Weak::<Host>::new()));
    widget.connect_map(glib::clone!(@strong parent => move |w|{
        let Some(window)=w.toplevel().and_then(|t|t.downcast::<gtk::Window>().ok()) else{return;};
        let style=window.style_context();
        if !["aster-native-tool","layer-window","aster-glass"].iter().any(|s|style.has_class(s)) {return;}
        let host=Host::get(&window);
        host.parts.borrow_mut().retain(|item|item.upgrade().is_some_and(|v|v!=*w));
        host.parts.borrow_mut().push(w.downgrade());
        parent.replace(Rc::downgrade(&host));
        host.schedule();
    }));
    widget.connect_unmap(glib::clone!(@strong parent => move |_| {
        if let Some(host)=parent.take().upgrade(){host.schedule();}
    }));
    // Overlay and Revealer may move the GDK child without resizing the
    // widget. Observe their allocation too, once per watched part.
    for target in std::iter::once(widget).chain(layout) {
        target.connect_size_allocate(glib::clone!(@strong parent => move |_,_|{
            if let Some(host)=parent.borrow().upgrade() {host.schedule();}
        }));
    }
}

pub(crate) fn refresh() {
    let active = HOSTS.with_borrow_mut(|all| {
        all.retain(|item| item.strong_count() > 0);
        all.iter().filter_map(Weak::upgrade).collect::<Vec<_>>()
    });
    for host in active {
        if super::wants_blur() {
            host.schedule();
        } else {
            // Clear immediately so a CSS change to high contrast and the
            // removal of blur can share the same next surface commit.
            host.update();
        }
    }
}

#[cfg(test)]
pub(crate) fn active_regions() -> usize {
    HOSTS.with_borrow(|all| {
        all.iter()
            .filter_map(Weak::upgrade)
            .map(|h| h.binding.borrow().as_ref().map_or(0, |b| b.regions.len()))
            .sum()
    })
}

#[cfg(test)]
pub(crate) fn frame(window: &gtk::Window) -> Option<(i32, i32, i32, i32)> {
    HOSTS.with_borrow(|all| {
        let host = all
            .iter()
            .filter_map(Weak::upgrade)
            .find(|h| h.window.upgrade().as_ref() == Some(window))?;
        let guard = host.binding.borrow();
        let rect = guard.as_ref()?.regions.first()?;
        Some((rect.x, rect.y, rect.w, rect.h))
    })
}
