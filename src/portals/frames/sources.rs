//! Sources are discovered twice: before showing the picker and after
//! confirmation. Match by compositor identity, never by index or title.
use super::{Manager, Model, Result, Source, WlShm, MISSING, UNAVAILABLE};
use crate::windows::caption;
use wayland_client::{
    delegate_noop, event_created_child,
    protocol::{
        wl_output::{self, WlOutput},
        wl_registry::{self, WlRegistry},
    },
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self as handle, ExtForeignToplevelHandleV1 as Handle},
        ext_foreign_toplevel_list_v1::{self as list, ExtForeignToplevelListV1 as List},
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1 as Windows,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1 as ImageSource,
        ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1 as Displays,
    },
};

struct Output {
    global: u32,
    object: WlOutput,
    name: String,
    size: Option<(u32, u32)>,
    transform: wl_output::Transform,
}

impl Output {
    fn id(&self) -> String {
        format!("display:{}:{}", self.global, self.name)
    }

    fn source(&self) -> Option<Source> {
        let (w, h) = self.size?;
        let (w, h) = super::buffer::dimensions(self.transform, w, h).ok()?;
        if self.name.is_empty() {
            return None;
        }
        Some(Source {
            id: self.id(),
            title: format!("{} · {w} × {h}", caption(&self.name)),
            window: false,
            size: Some((w, h)),
        })
    }
}

struct Window {
    handle: Handle,
    identifier: String,
    title: String,
    app: String,
    ready: bool,
}

// Keep a human-readable name in the compact chooser. A window's identity
// for subsequent selection is always the compositor identifier below.
fn window_label(title: &str, app: &str) -> Option<String> {
    let app = match app.trim() {
        crate::lumen::APP_ID => "Lumen",
        name => name,
    };
    let title = title.trim();
    Some(match (title, app) {
        ("", "") => return None,
        ("", app) => app.to_owned(),
        (title, "") => title.to_owned(),
        (title, app)
            if title == app
                || title
                    .rsplit_once(" — ")
                    .is_some_and(|(_, name)| name == app) =>
        {
            title.to_owned()
        }
        (title, app) => format!("{title} · {app}"),
    })
}

impl Window {
    fn id(&self) -> String {
        format!("window:{}", self.identifier)
    }

    fn source(&self) -> Option<Source> {
        if !self.ready || self.identifier.is_empty() || self.app == crate::SHELL_ID {
            return None;
        }
        Some(Source {
            id: self.id(),
            title: window_label(&self.title, &self.app)?,
            window: true,
            size: None,
        })
    }
}

#[test]
fn source_labels_avoid_repeating_the_application_name() {
    assert_eq!(window_label("", " "), None);
    assert_eq!(
        window_label("Art — Lumen", crate::lumen::APP_ID).as_deref(),
        Some("Art — Lumen")
    );
    assert_eq!(
        window_label("Edit", crate::lumen::APP_ID).as_deref(),
        Some("Edit · Lumen")
    );
    assert_eq!(
        window_label(" Title ", " Editor ").as_deref(),
        Some("Title · Editor")
    );
}

#[derive(Default)]
pub(super) struct Targets {
    pub list_windows: bool,
    pub manager: Option<Manager>,
    pub shm: Option<WlShm>,
    displays: Option<Displays>,
    windows: Option<Windows>,
    outputs: Vec<Output>,
    handles: Vec<Window>,
    active_output: Option<u32>,
    active_window: Option<Handle>,
}

impl Targets {
    pub fn list(&self) -> Result<Vec<Source>> {
        if self.manager.is_none() || self.shm.is_none() {
            return Err(UNAVAILABLE);
        }
        let mut list = Vec::new();
        if self.displays.is_some() {
            list.extend(self.outputs.iter().filter_map(Output::source));
        }
        if self.windows.is_some() {
            list.extend(self.handles.iter().filter_map(Window::source));
        }
        if list.is_empty() {
            return Err(MISSING);
        }
        Ok(list)
    }

    pub fn select(&mut self, id: &str, qh: &QueueHandle<Model>) -> Result<ImageSource> {
        if let Some(output) = self
            .outputs
            .iter()
            .find(|o| o.id() == id && o.source().is_some())
        {
            self.active_output = Some(output.global);
            return Ok(self.displays.as_ref().ok_or(UNAVAILABLE)?.create_source(
                &output.object,
                qh,
                (),
            ));
        }
        if let Some(window) = self
            .handles
            .iter()
            .find(|w| w.id() == id && w.source().is_some())
        {
            self.active_window = Some(window.handle.clone());
            let source =
                self.windows
                    .as_ref()
                    .ok_or(UNAVAILABLE)?
                    .create_source(&window.handle, qh, ());
            // Keep just the one handle that tells us if the selected
            // window closes. Ignore the rest of the desktop during capture.
            self.handles.retain(|item| {
                let active = Some(&item.handle) == self.active_window.as_ref();
                if !active {
                    item.handle.destroy();
                }
                active
            });
            return Ok(source);
        }
        Err(MISSING)
    }
}

impl Dispatch<WlRegistry, ()> for Model {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let targets = &mut state.targets;
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => {
                if interface == WlOutput::interface().name {
                    targets.outputs.push(Output {
                        global: name,
                        object: registry.bind(name, version.min(4), qh, ()),
                        name: String::new(),
                        size: None,
                        transform: wl_output::Transform::Normal,
                    });
                } else if interface == WlShm::interface().name {
                    targets.shm = Some(registry.bind(name, 1, qh, ()));
                } else if interface == Manager::interface().name {
                    targets.manager = Some(registry.bind(name, 1, qh, ()));
                } else if interface == Displays::interface().name {
                    targets.displays = Some(registry.bind(name, 1, qh, ()));
                } else if interface == Windows::interface().name {
                    targets.windows = Some(registry.bind(name, 1, qh, ()));
                } else if targets.list_windows && interface == List::interface().name {
                    let _: List = registry.bind(name, 1, qh, ());
                }
            }
            wl_registry::Event::GlobalRemove { name } => {
                if targets.active_output == Some(name) {
                    state.error = Some(MISSING);
                }
                if let Some(index) = targets
                    .outputs
                    .iter()
                    .position(|output| output.global == name)
                {
                    let output = targets.outputs.remove(index);
                    if output.object.version() >= 3 {
                        output.object.release();
                    }
                }
            }
            _ => (),
        }
    }
}

impl Dispatch<WlOutput, ()> for Model {
    fn event(
        state: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(entry) = state
            .targets
            .outputs
            .iter_mut()
            .find(|o| &o.object == output)
        else {
            return;
        };
        match event {
            wl_output::Event::Name { name } => entry.name = name,
            wl_output::Event::Geometry {
                transform: WEnum::Value(t),
                ..
            } => entry.transform = t,
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) && width > 0 && height > 0 => {
                entry.size = Some((width as u32, height as u32));
            }
            _ => (),
        }
    }
}

impl Dispatch<List, ()> for Model {
    fn event(
        state: &mut Self,
        list: &List,
        event: list::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            list::Event::Toplevel { toplevel } if state.targets.active_window.is_some() => {
                toplevel.destroy()
            }
            list::Event::Toplevel { toplevel } => state.targets.handles.push(Window {
                handle: toplevel,
                identifier: String::new(),
                title: String::new(),
                app: String::new(),
                ready: false,
            }),
            list::Event::Finished => list.destroy(),
            _ => (),
        }
    }
    event_created_child!(Model, List, [list::EVT_TOPLEVEL_OPCODE => (Handle, ())]);
}

impl Dispatch<Handle, ()> for Model {
    fn event(
        state: &mut Self,
        handle: &Handle,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let targets = &mut state.targets;
        let Some(i) = targets.handles.iter().position(|w| &w.handle == handle) else {
            return;
        };
        match event {
            handle::Event::Identifier { identifier } => targets.handles[i].identifier = identifier,
            handle::Event::Title { title } => targets.handles[i].title = caption(&title),
            handle::Event::AppId { app_id } => targets.handles[i].app = caption(&app_id),
            handle::Event::Done => targets.handles[i].ready = true,
            handle::Event::Closed => {
                if targets.active_window.as_ref() == Some(handle) {
                    state.error = Some(MISSING);
                }
                targets.handles.swap_remove(i).handle.destroy();
            }
            _ => (),
        }
    }
}

delegate_noop!(Model: ignore Windows);
delegate_noop!(Model: ignore Displays);
delegate_noop!(Model: ignore ImageSource);
