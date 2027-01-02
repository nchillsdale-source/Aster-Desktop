//! A nonblocking guest on GTK's existing connection. GDK owns reads and
//! commits its own surface. We only manage a small synchronized child.
use super::Picture;
use glib::translate::ToGlibPtr;
use gtk::prelude::*;
use std::{
    ffi::c_void,
    fs::File,
    io::Write,
    os::fd::{AsFd, FromRawFd},
};
use wayland_client::{
    backend::{Backend, ObjectId},
    delegate_noop,
    protocol::{
        wl_buffer::WlBuffer,
        wl_compositor::WlCompositor,
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    WEnum::Value,
};
use wayland_protocols::wp::color_management::v1::client::{
    wp_color_management_surface_v1::WpColorManagementSurfaceV1 as ManagedSurface,
    wp_color_manager_v1::{self as color, WpColorManagerV1 as Manager},
    wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1 as Params,
    wp_image_description_v1::{self as image, WpImageDescriptionV1 as Description},
};

unsafe extern "C" {
    fn gdk_wayland_display_get_wl_display(display: *mut gdk::ffi::GdkDisplay) -> *mut c_void;
    fn gdk_wayland_window_get_wl_surface(window: *mut gdk::ffi::GdkWindow) -> *mut c_void;
}

#[derive(Default)]
struct State {
    compositor: Option<WlCompositor>,
    sub: Option<WlSubcompositor>,
    shm: Option<WlShm>,
    manager: Option<Manager>,
    ten_bit: bool,
    features: [bool; 4],
    description: Option<Description>,
    ready: Option<bool>,
}

delegate_noop!(State: ignore WlRegion);
delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlSubcompositor);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: ignore WlSubsurface);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore ManagedSurface);
delegate_noop!(State: ignore Params);

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        s: &mut Self,
        reg: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version: 1..,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(reg.bind(name, 1, q, ())),
                "wl_subcompositor" => s.sub = Some(reg.bind(name, 1, q, ())),
                "wl_shm" => s.shm = Some(reg.bind(name, 1, q, ())),
                "wp_color_manager_v1" => s.manager = Some(reg.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<WlShm, ()> for State {
    fn event(
        s: &mut Self,
        _: &WlShm,
        event: wl_shm::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(
            event,
            wl_shm::Event::Format {
                format: Value(wl_shm::Format::Xrgb2101010)
            }
        ) {
            s.ten_bit = true;
        }
    }
}

impl Dispatch<Manager, ()> for State {
    fn event(
        s: &mut Self,
        manager: &Manager,
        event: color::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        use color::{
            Event::*, Feature::Parametric, Primaries::Bt2020, RenderIntent::Perceptual,
            TransferFunction::St2084Pq,
        };
        match event {
            SupportedIntent {
                render_intent: Value(Perceptual),
            } => s.features[0] = true,
            SupportedFeature {
                feature: Value(Parametric),
            } => s.features[1] = true,
            SupportedTfNamed {
                tf: Value(St2084Pq),
            } => s.features[2] = true,
            SupportedPrimariesNamed {
                primaries: Value(Bt2020),
            } => s.features[3] = true,
            Done if s.features == [true; 4] => {
                let params = manager.create_parametric_creator(q, ());
                params.set_tf_named(St2084Pq);
                params.set_primaries_named(Bt2020);
                s.description = Some(params.create(q, ()));
            }
            Done => s.ready = Some(false),
            _ => {}
        }
    }
}
impl Dispatch<Description, ()> for State {
    fn event(
        s: &mut Self,
        _: &Description,
        event: image::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        s.ready = Some(matches!(event, image::Event::Ready { .. }));
    }
}

pub(super) enum Progress {
    Waiting,
    Ready,
    Failed,
}

pub(super) struct Protocol {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
    overlay: Option<Overlay>,
    pub(super) visible: bool,
    // Outlive every proxy that borrows GTK's wl_display.
    _display: gdk::Display,
}

struct Overlay {
    surface: WlSurface,
    color: ManagedSurface,
    child: WlSubsurface,
    buffer: WlBuffer,
    position: (i32, i32),
    size: (i32, i32),
}

impl Protocol {
    pub(super) fn open(dialog: &gtk::Window) -> Option<Self> {
        let display = dialog.display();
        if display.type_().name() != "GdkWaylandDisplay" {
            return None;
        }
        // SAFETY: this is the live Wayland backend. Retain the display and
        // use only GTK's main thread until every borrowed proxy is gone.
        let conn = unsafe {
            let raw = gdk_wayland_display_get_wl_display(display.to_glib_none().0);
            if raw.is_null() {
                return None;
            }
            Connection::from_backend(Backend::from_foreign_display(raw.cast()))
        };
        let queue = conn.new_event_queue::<State>();
        conn.display().get_registry(&queue.handle(), ());
        conn.flush().ok()?;
        Some(Self {
            conn,
            queue,
            state: State::default(),
            overlay: None,
            visible: false,
            _display: display,
        })
    }

    pub(super) fn poll(
        &mut self,
        dialog: &gtk::Window,
        area: &gtk::DrawingArea,
        p: Picture,
    ) -> Progress {
        use Progress::*;
        if self.queue.dispatch_pending(&mut self.state).is_err() || self.conn.flush().is_err() {
            return Failed;
        }
        match self.state.ready {
            None => return Waiting,
            Some(false) => return Failed,
            Some(true) => {}
        }
        let Some((x, y)) = area.translate_coordinates(dialog, 0, 0) else {
            return Waiting;
        };
        let w = area.allocated_width();
        let position = (x + w / 6, y);
        let size = (w - w / 6, area.allocated_height());
        if let Some(overlay) = &mut self.overlay {
            if overlay.size != size {
                // The new chart labels can change GTK's final allocation.
                // Resize the existing synchronized child. The parent and
                // all five PQ steps then move together on the next frame.
                let Some(next) = self.state.buffer(size, p, &self.queue.handle()) else {
                    return Failed;
                };
                overlay.surface.attach(Some(&next), 0, 0);
                overlay.surface.damage(0, 0, size.0, size.1);
                overlay.surface.commit();
                std::mem::replace(&mut overlay.buffer, next).destroy();
                overlay.size = size;
                dialog.queue_draw();
            }
            if overlay.position != position {
                overlay.child.set_position(position.0, position.1);
                overlay.position = position;
                dialog.queue_draw();
            }
            return Ready;
        }
        self.overlay = self.create(dialog, position, size, p);
        if self.overlay.is_some() {
            Ready
        } else {
            Failed
        }
    }

    fn create(
        &self,
        dialog: &gtk::Window,
        position: (i32, i32),
        size: (i32, i32),
        p: Picture,
    ) -> Option<Overlay> {
        let (width, height) = size;
        let state = &self.state;
        let (manager, description) = (state.manager.as_ref()?, state.description.as_ref()?);
        let (compositor, sub) = (state.compositor.as_ref()?, state.sub.as_ref()?);
        let window = dialog.window()?;
        // SAFETY: the parent is realized and belongs to the GDK display
        // above. The borrowed proxy is used only to assign the child role.
        let parent = unsafe {
            let surface = gdk_wayland_window_get_wl_surface(window.to_glib_none().0);
            if surface.is_null() {
                return None;
            }
            let id = ObjectId::from_ptr(WlSurface::interface(), surface.cast()).ok()?;
            WlSurface::from_id(&self.conn, id).ok()?
        };
        let q = &self.queue.handle();
        let buffer = state.buffer(size, p, q)?;
        let surface = compositor.create_surface(q, ());
        let color = manager.get_surface(&surface, q, ());
        color.set_image_description(description, color::RenderIntent::Perceptual);
        let child = sub.get_subsurface(&surface, &parent, q, ());
        child.set_position(position.0, position.1);
        let empty = compositor.create_region(q, ());
        surface.set_input_region(Some(&empty));
        empty.destroy();
        surface.attach(Some(&buffer), 0, 0);
        surface.damage(0, 0, width, height);
        surface.commit();
        dialog.queue_draw();
        Some(Overlay {
            surface,
            color,
            child,
            buffer,
            position,
            size,
        })
    }
}

impl State {
    fn buffer(&self, size: (i32, i32), p: Picture, q: &QueueHandle<Self>) -> Option<WlBuffer> {
        let (width, height) = size;
        if !(30..=2048).contains(&width) || !(1..=64).contains(&height) {
            return None;
        }
        let shm = self.shm.as_ref()?;
        // SAFETY: a successful call returns one new descriptor, transferred
        // exactly once to File. The bounded pixels never touch the filesystem.
        let fd = unsafe { libc::memfd_create(c"aster-hdr-reference".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let mut file = unsafe { File::from_raw_fd(fd) };
        let row = super::reference(p, width, self.ten_bit);
        file.write_all(&row.repeat(height as usize)).ok()?;
        let format = if self.ten_bit {
            wl_shm::Format::Xrgb2101010
        } else {
            wl_shm::Format::Xrgb8888
        };
        let pool = shm.create_pool(file.as_fd(), width * height * 4, q, ());
        let buffer = pool.create_buffer(0, width, height, width * 4, format, q, ());
        pool.destroy();
        Some(buffer)
    }
}

impl Drop for Protocol {
    fn drop(&mut self) {
        if let Some(patch) = self.overlay.take() {
            patch.color.destroy();
            patch.child.destroy();
            patch.surface.destroy();
            patch.buffer.destroy();
        }
        if let Some(d) = self.state.description.take() {
            d.destroy();
        }
        if let Some(m) = self.state.manager.take() {
            m.destroy();
        }
        if let Some(s) = self.state.sub.take() {
            s.destroy();
        }
        let _ = self.conn.flush();
    }
}
