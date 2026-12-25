//! Combine standard Wayland window names with COSMIC geometry, workspace
//! membership and state. Protocol handles stay on this connection. The
//! desktop sees stable local IDs.
//!
//! Use workspace membership to decide which tasks to show. A minimized
//! window can lose its output, and a window being dragged can temporarily
//! lose both its rectangle and its workspace.

use super::{
    protocols::{
        zcosmic_toplevel_handle_v1::{self as detail, ZcosmicToplevelHandleV1 as Detail},
        zcosmic_toplevel_info_v1::{self as info, ZcosmicToplevelInfoV1 as Info},
        zcosmic_toplevel_manager_v1::{
            self as manager, ZcosmicToplelevelManagementCapabilitiesV1 as Capability,
            ZcosmicToplevelManagerV1 as Manager,
        },
    },
    Task,
};
use wayland_client::{
    delegate_noop, event_created_child,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_output::WlOutput, wl_registry, wl_seat::WlSeat},
    Connection, Dispatch, EventQueue, QueueHandle,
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
    detail: Detail,
    task: Task,
    workspaces: Vec<Workspace>,
    previous_space: Option<Workspace>,
    sticky: bool,
}

pub(super) struct Model {
    info: Info,
    manager: Manager,
    seat: WlSeat,
    active: Vec<Workspace>,
    windows: Vec<Window>,
    last_id: u32,
    changed: bool,
    pub(super) available: bool,
    // The isolated integration test can request a workspace switch. The
    // normal desktop only observes workspaces, so it needs no such handles.
    #[cfg(test)]
    pub(super) test_spaces: Vec<(Spaces, Workspace)>,
}

impl Model {
    pub(super) fn connect() -> Option<(EventQueue<Self>, Self)> {
        let conn = Connection::connect_to_env().ok()?;
        let (globals, mut queue) = registry_queue_init::<Self>(&conn).ok()?;
        let qh = queue.handle();

        // The nested winit backend exposes a single, permanent seat and
        // output. Bind the output before requesting window details or the
        // compositor has no wl_output object to reference in geometry events.
        let info = globals.bind(&qh, 3..=3, ()).ok()?;
        let manager = globals.bind(&qh, 1..=4, ()).ok()?;
        let seat = globals.bind(&qh, 1..=7, ()).ok()?;
        let _: WlOutput = globals.bind(&qh, 1..=4, ()).ok()?;
        let _: Spaces = globals.bind(&qh, 1..=1, ()).ok()?;
        let _: List = globals.bind(&qh, 1..=1, ()).ok()?;

        let mut model = Self {
            info,
            manager,
            seat,
            windows: Vec::new(),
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

    pub(super) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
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

    pub(super) fn visible(&self) -> Vec<Task> {
        self.windows
            .iter()
            .filter(|window| self.is_visible(window))
            .map(|window| window.task.clone())
            .collect()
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
            if window.task.minimized {
                self.manager.unset_minimized(&window.detail);
            }
            self.manager.activate(&window.detail, &self.seat);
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
                state.windows.push(Window {
                    detail: state.info.get_cosmic_toplevel(&toplevel, qh, ()),
                    handle: toplevel,
                    task: Task {
                        id: state.last_id,
                        ..Task::default()
                    },
                    workspaces: Vec::new(),
                    previous_space: None,
                    sticky: false,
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
            handle::Event::Title { title } => state.windows[i].task.title = title,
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
        match event {
            detail::Event::State { state } => {
                window.task.active = contains(&state, State::Activated as u32);
                window.task.maximized = contains(&state, State::Maximized as u32);
                window.task.minimized = contains(&state, State::Minimized as u32);
                window.task.fullscreen = contains(&state, State::Fullscreen as u32);
                window.sticky = contains(&state, State::Sticky as u32);
            }
            detail::Event::Geometry {
                x,
                y,
                width,
                height,
                ..
            } => {
                // Preserve negative origins for partially off-screen windows.
                window.task.rect = (width > 0 && height > 0).then_some((x, y, width, height));
            }
            detail::Event::OutputLeave { .. } => window.task.rect = None,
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

delegate_noop!(Model: ignore WlOutput);
delegate_noop!(Model: ignore WlSeat);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Model {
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
