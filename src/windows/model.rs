//! Combine standard Wayland window names with COSMIC geometry, workspace
//! membership and state. Protocol handles stay on this connection. The
//! desktop sees stable local IDs.
//!
//! Use workspace membership to decide which tasks to show. A minimized
//! window can lose its output, and a window being dragged can temporarily
//! lose both its rectangle and its workspace.

use super::{
    protocols::{
        aster_project_manager_v1::{self as project, AsterProjectManagerV1 as ProjectManager},
        zcosmic_toplevel_handle_v1::{self as detail, ZcosmicToplevelHandleV1 as Detail},
        zcosmic_toplevel_info_v1::{self as info, ZcosmicToplevelInfoV1 as Info},
        zcosmic_toplevel_manager_v1::{
            self as manager, ZcosmicToplelevelManagementCapabilitiesV1 as Capability,
            ZcosmicToplevelManagerV1 as Manager,
        },
    },
    Placement, Task,
};
use std::rc::Rc;
use wayland_client::{
    delegate_noop, event_created_child,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{
        wl_output::{self, WlOutput},
        wl_registry,
        wl_seat::WlSeat,
    },
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self as handle, ExtForeignToplevelHandleV1 as Handle},
        ext_foreign_toplevel_list_v1::{self as list, ExtForeignToplevelListV1 as List},
    },
    workspace::v1::client::{
        ext_workspace_group_handle_v1::{self as group, ExtWorkspaceGroupHandleV1 as Group},
        ext_workspace_handle_v1::{self as workspace, ExtWorkspaceHandleV1 as Workspace},
        ext_workspace_manager_v1::{self as spaces, ExtWorkspaceManagerV1 as Spaces},
    },
};

struct Window {
    handle: Handle,
    // The compositor identifier, unlike the per-connection protocol ID,
    // can safely identify this exact window on the capture connection.
    identifier: Option<String>,
    detail: Detail,
    task: Task,
    workspaces: Vec<Workspace>,
    previous_space: Option<Workspace>,
    sticky: bool,
    refreshing: bool,
}

struct Output {
    global: u32,
    object: WlOutput,
    connector: Option<Rc<str>>,
}

impl Output {
    fn bind(
        registry: &wl_registry::WlRegistry,
        global: u32,
        version: u32,
        qh: &QueueHandle<Model>,
    ) -> Self {
        Self {
            global,
            object: registry.bind(global, version.min(4), qh, global),
            connector: None,
        }
    }
}

pub(super) struct Model {
    info: Info,
    manager: Manager,
    pub(super) projects: Option<ProjectManager>,
    switcher_serial: u32,
    switcher_armed: bool,
    pub(super) dismiss_switcher: bool,
    seat: WlSeat,
    active: Vec<Workspace>,
    windows: Vec<Window>,
    outputs: Vec<Output>,
    last_id: u32,
    changed: bool,
    pub(super) available: bool,
    // The isolated integration test can request a workspace switch. The
    // normal desktop only observes workspaces, so it needs no such handles.
    #[cfg(test)]
    pub(super) test_spaces: Vec<(Spaces, Workspace)>,
}

impl Model {
    pub(super) fn connect(manage_projects: bool) -> Option<(EventQueue<Self>, Self)> {
        let conn = Connection::connect_to_env().ok()?;
        let (globals, mut queue) = registry_queue_init::<Self>(&conn).ok()?;
        let qh = queue.handle();

        // Bind every output before requesting window details. COSMIC can
        // only mention wl_output objects already owned by this connection.
        let info = globals.bind(&qh, 3..=3, ()).ok()?;
        let manager = globals.bind(&qh, 1..=4, ()).ok()?;
        let projects = if manage_projects {
            globals.bind(&qh, 1..=2, ()).ok()
        } else {
            None
        };
        let seat = globals.bind(&qh, 1..=7, ()).ok()?;
        let outputs = globals.contents().with_list(|available| {
            available
                .iter()
                .filter(|g| g.interface == WlOutput::interface().name)
                .map(|g| Output::bind(globals.registry(), g.name, g.version, &qh))
                .collect()
        });
        let _: Spaces = globals.bind(&qh, 1..=1, ()).ok()?;
        let _: List = globals.bind(&qh, 1..=1, ()).ok()?;

        let mut model = Self {
            info,
            manager,
            projects,
            switcher_serial: 0,
            switcher_armed: false,
            dismiss_switcher: false,
            seat,
            windows: Vec::new(),
            outputs,
            active: Vec::new(),
            last_id: 0,
            changed: false,
            available: false,
            #[cfg(test)]
            test_spaces: Vec::new(),
        };
        // Only setup blocks. All subsequent events are dispatched by GLib.
        // Existing windows need another exchange for get_cosmic_toplevel.
        queue.roundtrip(&mut model).ok()?;
        if !model.windows.is_empty() {
            queue.roundtrip(&mut model).ok()?;
        }
        model.available.then_some((queue, model))
    }

    pub(super) fn switcher_visible(&mut self, visible: bool) {
        if let Some(manager) = self.projects.as_ref().filter(|m| m.version() >= 2) {
            if visible {
                self.switcher_serial = self.switcher_serial.wrapping_add(1).max(1);
                manager.switcher(self.switcher_serial);
            } else if self.switcher_armed {
                manager.switcher(0);
            }
            self.switcher_armed = visible;
        }
    }

    pub(super) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    pub(super) fn assign_project(&mut self, id: u32, target: Option<u64>) {
        if let Some(manager) = &self.projects {
            if let Some(window) = self.windows.iter_mut().find(|w| w.task.id == id) {
                manager.assign(
                    &window.handle,
                    target.map(|v| v.to_string()).unwrap_or_default(),
                );
                // Keep the issuing menu and the panel in sync immediately.
                // The server also reports every affected dialog or peer.
                window.task.project = target;
                self.changed = true;
            }
        }
    }

    fn is_visible(&self, window: &Window) -> bool {
        // A minimized window may have left its output. Its workspace still
        // owns the task, and the user needs its button to restore it.
        if window.sticky
            || window
                .workspaces
                .iter()
                .any(|space| self.active.contains(space))
        {
            return true;
        }
        // During a titlebar drag COSMIC detaches the focused window from
        // both its output and workspace. Keep its button in place only on
        // the workspace it just left. Its new rectangle arrives on drop.
        window.task.active
            && window.task.rect.is_none()
            && window.workspaces.is_empty()
            && window
                .previous_space
                .as_ref()
                .is_some_and(|space| self.active.contains(space))
    }

    pub(super) fn visible(&self) -> impl Iterator<Item = &Task> {
        self.windows
            .iter()
            .filter(|window| self.is_visible(window))
            .map(|window| &window.task)
    }

    pub(super) fn tracks(&self, id: u32) -> bool {
        self.windows.iter().any(|window| window.task.id == id)
    }

    pub(super) fn preview_source(&self, id: u32) -> Option<String> {
        let window = self.find(id)?;
        if window.task.minimized
            || window.task.project_hidden
            || window.task.app_id == crate::SHELL_ID
        {
            return None;
        }
        let identifier = window
            .identifier
            .as_deref()
            .filter(|value| !value.is_empty())?;
        Some(format!("window:{identifier}"))
    }

    fn find(&self, id: u32) -> Option<&Window> {
        self.windows
            .iter()
            .find(|window| window.task.id == id && self.is_visible(window))
    }

    pub(super) fn toggle(&self, id: u32) {
        let Some(window) = self.find(id) else { return };
        if window.task.active && !window.task.minimized {
            self.manager.set_minimized(&window.detail);
        } else {
            self.focus(window);
        }
    }

    fn focus(&self, window: &Window) {
        if window.task.minimized {
            self.manager.unset_minimized(&window.detail);
        }
        self.manager.activate(&window.detail, &self.seat);
    }

    pub(super) fn activate(&self, id: u32) {
        if let Some(window) = self.find(id) {
            self.focus(window);
        }
    }

    pub(super) fn minimize(&self, id: u32) {
        if let Some(window) = self.find(id) {
            self.manager.set_minimized(&window.detail);
        }
    }

    pub(super) fn close(&self, id: u32) {
        if let Some(window) = self.find(id) {
            self.manager.close(&window.detail);
        }
    }
}

// Both COSMIC arrays contain native-endian 32-bit enum values, not bitsets.
// Ignore unknown extensions and any incomplete trailing word.
fn contains(bytes: &[u8], value: u32) -> bool {
    bytes.as_chunks::<4>().0.contains(&value.to_ne_bytes())
}

impl Dispatch<Manager, ()> for Model {
    fn event(
        state: &mut Self,
        _: &Manager,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let manager::Event::Capabilities { capabilities } = event;
        state.available = [
            Capability::Activate,
            Capability::Minimize,
            Capability::Close,
        ]
        .iter()
        .all(|cap| contains(&capabilities, *cap as u32));
    }
}

impl Dispatch<ProjectManager, ()> for Model {
    fn event(
        state: &mut Self,
        manager: &ProjectManager,
        event: project::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            project::Event::Available { trusted: 0 } => {
                state.projects = None;
                manager.destroy();
            }
            project::Event::DismissSwitcher { serial }
                if state.switcher_armed && serial == state.switcher_serial =>
            {
                state.switcher_armed = false;
                state.dismiss_switcher = true;
            }
            project::Event::Changed {
                cookie,
                project,
                hidden,
            } => {
                if let Some(window) = state.windows.iter_mut().find(|w| w.task.id == cookie) {
                    window.task.project = project.parse().ok();
                    window.task.project_hidden = hidden == 1;
                    state.changed = true;
                }
            }
            _ => {}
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
        qh: &QueueHandle<Self>,
    ) {
        match event {
            list::Event::Toplevel { toplevel } => {
                // Wayland may reuse an object ID immediately after close.
                // Never let a stale context menu target a replacement window.
                state.last_id = state.last_id.wrapping_add(1);
                if let Some(projects) = &state.projects {
                    projects.watch(&toplevel, state.last_id);
                }
                state.windows.push(Window {
                    detail: state.info.get_cosmic_toplevel(&toplevel, qh, ()),
                    handle: toplevel,
                    identifier: None,
                    task: Task {
                        id: state.last_id,
                        ..Task::default()
                    },
                    workspaces: Vec::new(),
                    previous_space: None,
                    sticky: false,
                    refreshing: false,
                });
            }
            list::Event::Finished => {
                list.destroy();
                state.available = false;
            }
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
        let Some(i) = state.windows.iter().position(|w| &w.handle == handle) else {
            return;
        };
        match event {
            handle::Event::Identifier { identifier } => {
                state.windows[i].identifier = Some(identifier)
            }
            handle::Event::Title { title } => state.windows[i].task.title = super::caption(&title),
            handle::Event::AppId { app_id } => state.windows[i].task.app_id = app_id,
            handle::Event::Done => state.changed = true,
            handle::Event::Closed => {
                state.windows.remove(i).detail.destroy();
                handle.destroy();
                state.changed = true;
            }
            _ => (),
        }
    }
}

impl Dispatch<Info, ()> for Model {
    fn event(
        state: &mut Self,
        _: &Info,
        event: info::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, info::Event::Done) {
            state.changed = true;
        }
    }
}

impl Dispatch<Detail, ()> for Model {
    fn event(
        state: &mut Self,
        handle: &Detail,
        event: detail::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use detail::State;
        let Some(window) = state.windows.iter_mut().find(|w| &w.detail == handle) else {
            return;
        };
        if std::mem::take(&mut window.refreshing) {
            // New detail handles report a complete membership snapshot.
            // Keep the old one visible until that first event arrives.
            window.workspaces.clear();
            window.task.outputs.clear();
            window.task.rect = None;
        }
        match event {
            detail::Event::State { state } => {
                window.task.active = contains(&state, State::Activated as u32);
                window.task.maximized = contains(&state, State::Maximized as u32);
                window.task.minimized = contains(&state, State::Minimized as u32);
                window.task.fullscreen = contains(&state, State::Fullscreen as u32);
                window.sticky = contains(&state, State::Sticky as u32);
            }
            detail::Event::OutputEnter { output } => {
                let Some(bound) = state.outputs.iter().find(|o| o.object == output) else {
                    return;
                };
                if !window.task.outputs.iter().any(|p| p.global == bound.global) {
                    window.task.outputs.push(Placement {
                        global: bound.global,
                        connector: bound.connector.clone(),
                        rect: None,
                    });
                }
            }
            detail::Event::Geometry {
                output,
                x,
                y,
                width,
                height,
            } => {
                // Preserve negative origins for partially off-screen windows.
                let Some(bound) = state.outputs.iter().find(|o| o.object == output) else {
                    return;
                };
                if let Some(place) = window
                    .task
                    .outputs
                    .iter_mut()
                    .find(|p| p.global == bound.global)
                {
                    place.rect = (width > 0 && height > 0).then_some((x, y, width, height));
                    window.task.rect = window.task.outputs.iter().find_map(|p| p.rect);
                }
            }
            detail::Event::OutputLeave { output } => {
                if let Some(bound) = state.outputs.iter().find(|o| o.object == output) {
                    window.task.leave(bound.global);
                }
            }
            detail::Event::ExtWorkspaceEnter { workspace } => {
                window.previous_space = None;
                window.workspaces.push(workspace);
            }
            detail::Event::ExtWorkspaceLeave { workspace } => {
                window.workspaces.retain(|w| w != &workspace);
                window.previous_space = Some(workspace);
            }
            _ => (),
        }
    }
}

impl Dispatch<Spaces, ()> for Model {
    fn event(
        state: &mut Self,
        _spaces: &Spaces,
        event: spaces::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            #[cfg(test)]
            spaces::Event::Workspace { workspace } => {
                state.test_spaces.push((_spaces.clone(), workspace))
            }
            spaces::Event::Done => state.changed = true,
            spaces::Event::Finished => state.available = false,
            _ => (),
        }
    }

    event_created_child!(Model, Spaces, [
        spaces::EVT_WORKSPACE_OPCODE => (Workspace, ()),
        spaces::EVT_WORKSPACE_GROUP_OPCODE => (Group, ())
    ]);
}

impl Dispatch<Workspace, ()> for Model {
    fn event(
        state: &mut Self,
        space: &Workspace,
        event: workspace::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            workspace::Event::State { state: flags } => {
                state.active.retain(|w| w != space);
                if u32::from(flags) & workspace::State::Active.bits() != 0 {
                    state.active.push(space.clone());
                }
            }
            workspace::Event::Removed => {
                state.active.retain(|w| w != space);
                #[cfg(test)]
                state.test_spaces.retain(|(_, w)| w != space);
                space.destroy();
            }
            _ => (),
        }
    }
}

impl Dispatch<Group, ()> for Model {
    fn event(
        _: &mut Self,
        group: &Group,
        event: group::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, group::Event::Removed) {
            group.destroy();
        }
    }
}

delegate_noop!(Model: ignore WlSeat);

impl Task {
    fn leave(&mut self, global: u32) {
        self.outputs.retain(|p| p.global != global);
        self.rect = self.outputs.iter().find_map(|p| p.rect);
    }
}

impl Dispatch<WlOutput, u32> for Model {
    fn event(
        s: &mut Self,
        proxy: &WlOutput,
        event: wl_output::Event,
        global: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            let Some(bound) = s.outputs.iter_mut().find(|o| o.object == *proxy) else {
                return;
            };
            let connector = Rc::<str>::from(name);
            bound.connector = Some(connector.clone());
            // wl_output.name (v4) may arrive after the first output_enter.
            for window in &mut s.windows {
                if let Some(place) = window.task.outputs.iter_mut().find(|p| p.global == *global) {
                    place.connector = Some(connector.clone());
                    s.changed = true;
                }
            }
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Model {
    fn event(
        s: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlOutput::interface().name => {
                if s.outputs.iter().any(|o| o.global == name) {
                    return;
                }
                s.outputs.push(Output::bind(registry, name, version, qh));
                // If COSMIC moved a window before this bind arrived, its
                // original geometry event could not name the new monitor.
                // Re-request only the extension. Stable IDs, foreign
                // handles, task assignments and focus history stay intact.
                for window in &mut s.windows {
                    window.detail.destroy();
                    window.detail = s.info.get_cosmic_toplevel(&window.handle, qh, ());
                    window.refreshing = true;
                }
            }
            wl_registry::Event::GlobalRemove { name } => {
                let Some(i) = s.outputs.iter().position(|o| o.global == name) else {
                    return;
                };
                let output = s.outputs.remove(i);
                for window in &mut s.windows {
                    window.task.leave(name);
                }
                if output.object.version() >= 3 {
                    output.object.release();
                }
                s.changed = true;
            }
            _ => (),
        }
    }
}

#[test]
fn coverage_follows_the_live_panel_output() {
    let full = |task: &Task, _: Option<super::Rect>| task.fullscreen;
    let mut task = Task {
        fullscreen: true,
        outputs: vec![Placement {
            global: 8,
            connector: Some("HDMI-A-1".into()),
            rect: None,
        }],
        ..Task::default()
    };
    // Fullscreen can arrive before the geometry event. A window on the
    // second screen still must not hide the panel on the first.
    assert!(!task.covers(Some("DP-1"), &full));
    assert!(task.covers(Some("HDMI-A-1"), &full));
    assert!(task.covers(None, &full));
    task.fullscreen = false;
    task.outputs[0].rect = Some((-100, 80, 400, 550));
    task.outputs.push(Placement {
        global: 11,
        connector: Some("DP-1".into()),
        rect: Some((1820, 80, 400, 550)),
    });
    // Spanning geometry is output-local. The same window can touch a
    // dock on just one display, even when both displays have equal size.
    let at_left = |_: &Task, rect: Option<super::Rect>| rect.is_some_and(|r| r.0 < 0);
    assert!(!task.covers(Some("DP-1"), &at_left));
    assert!(task.covers(Some("HDMI-A-1"), &at_left));
    task.leave(8);
    assert!(!task.covers(Some("HDMI-A-1"), &|_, _| true));
    assert_eq!(task.rect, Some((1820, 80, 400, 550)));
    task.leave(11);
    assert!(task.rect.is_none());
    assert!(!task.covers(Some("DP-1"), &|_, _| true));
}

#[test]
fn protocol_arrays_are_native_endian_enum_values() {
    let mut bytes = [0_u32, 17, 30]
        .into_iter()
        .flat_map(u32::to_ne_bytes)
        .collect::<Vec<_>>();
    // Neither an unknown extension nor an incomplete tail can set a
    // known state merely because some bits happen to overlap.
    bytes.extend_from_slice(&2_u32.to_ne_bytes()[..3]);
    assert!(contains(&bytes, 0));
    assert!(contains(&bytes, 17));
    assert!(!contains(&bytes, 1));
    assert!(!contains(&bytes, 2));
    assert!(!contains(&[], 0));
}
