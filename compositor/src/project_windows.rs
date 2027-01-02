// SPDX-License-Identifier: GPL-3.0-only
//! Aster project membership is transient compositor state. The shell never
//! moves a surface off screen or guesses its location. A project switch
//! uses COSMIC's own placement-preserving minimize/restore operations in
//! one dispatch, marking only the frames we actually hid.
use crate::{
    shell::{CosmicMapped, CosmicSurface, FullscreenRestoreState, MinimizedWindow, SeatExt, Shell},
    state::{ClientState, State},
    utils::prelude::OutputExt,
    wayland::protocols::{
        toplevel_info::{
            toplevel_enter_output, toplevel_enter_workspace, toplevel_leave_output,
            toplevel_leave_workspace, window_from_ext_handle,
        },
        toplevel_management::ToplevelManagementHandler,
        workspace::WorkspaceUpdateGuard,
    },
};
use calloop::LoopHandle;
use indexmap::IndexSet;
use smithay::{
    output::Output,
    reexports::wayland_server::{
        Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    },
    wayland::seat::WaylandFocus,
};
use std::{
    cell::Cell,
    collections::HashMap,
    fs,
    os::unix::fs::MetadataExt,
    time::{Duration, Instant},
};

mod generated {
    use smithay::reexports::{
        wayland_protocols::ext::foreign_toplevel_list::v1::server::*, wayland_server,
    };
    pub mod __interfaces {
        use smithay::reexports::wayland_protocols::ext::foreign_toplevel_list::v1::server::__interfaces::*;
        use wayland_backend;
        wayland_scanner::generate_interfaces!("resources/protocols/aster-project-windows-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("resources/protocols/aster-project-windows-v1.xml");
}
use generated::aster_project_manager_v1::{AsterProjectManagerV1 as Manager, Request};

thread_local! {
    static SWITCHING: Cell<bool> = const { Cell::new(false) };
}

pub(in crate::shell) fn switching() -> bool {
    SWITCHING.get()
}

#[derive(Default, Debug)]
pub(super) struct Projects {
    owner: Option<Manager>,
    switcher: Option<(u32, Instant)>,
    generation: u64,
    serial: u64,
    active: u64,
    hide_others: bool,
    tracked: bool,
    dirty: bool,
    launches: Vec<Launch>,
}

#[derive(Clone, Copy, Default)]
struct Assignment {
    serial: u64,
    project: Option<u64>,
}

// All per-window data shares the native surface's lifetime. No retained
// windows, buffers, titles, process list or local IDs on disk.
#[derive(Clone, Copy, Default)]
struct Member {
    generation: u64,
    cookie: Option<u32>,
    assigned: Assignment,
    parked: bool,
    published: (Option<u64>, bool),
}

fn member(surface: &CosmicSurface) -> &Cell<Member> {
    surface.user_data().get_or_insert(Cell::default)
}

impl Projects {
    fn read(&self, surface: &CosmicSurface) -> Member {
        let current = member(surface).get();
        if current.generation == self.generation {
            return current;
        }
        // A shell can disconnect mid-drag or while locked. Its cookie
        // expires immediately. Its recovery obligation survives the grab.
        Member {
            generation: self.generation,
            parked: current.parked,
            ..Member::default()
        }
    }

    fn assign(&mut self, surface: &CosmicSurface, project: Option<u64>) {
        self.serial += 1;
        let mut tag = self.read(surface);
        tag.assigned = Assignment {
            serial: self.serial,
            project,
        };
        member(surface).set(tag);
        self.dirty = true;
    }

    fn publish(&self, surface: &CosmicSurface, assigned: Assignment, parked: bool) {
        let mut tag = self.read(surface);
        tag.assigned = assigned;
        tag.parked = parked;
        let status = (assigned.project, parked);
        if status != tag.published
            && let (Some(owner), Some(cookie)) = (&self.owner, tag.cookie)
        {
            owner.changed(
                cookie,
                assigned
                    .project
                    .map(|id| id.to_string())
                    .unwrap_or_default(),
                parked as u32,
            );
            tag.published = status;
        }
        member(surface).set(tag);
    }

    fn watch(&mut self, surface: &CosmicSurface, cookie: u32, dh: &DisplayHandle) {
        let mut tag = self.read(surface);
        tag.cookie = Some(cookie);
        tag.published = (None, false);
        member(surface).set(tag);
        self.dirty |= self.tracked || tag.parked;
        // Only a fresh native window can consume a launch. A translated
        // X11 connection has the Xwayland process as its Wayland peer.
        self.launches.retain(Launch::current);
        if !self.launches.is_empty()
            && tag.assigned.serial == 0
            && surface.x11_surface().is_none()
            && !crate::shell::layout::is_dialog(surface)
            && let Some(client) = surface.wl_surface().and_then(|w| w.client())
            && let Ok(cred) = client.get_credentials(dh)
            && cred.uid == rustix::process::geteuid().as_raw()
            && let Some(index) = self.launches.iter().position(|item| item.matches(cred.pid))
        {
            let launch = self.launches.swap_remove(index);
            self.assign(surface, Some(launch.project));
        }
    }
}

#[derive(Debug)]
struct Launch {
    pid: i32,
    birth: u64,
    project: u64,
    start: Instant,
}

impl Launch {
    fn birth(pid: i32) -> Option<u64> {
        if pid <= 1 {
            return None;
        }
        // /proc/PID/stat field 22. The parenthesized command may contain
        // whitespace and closing parentheses. Ignore dead or opaque PIDs.
        fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()?
            .rsplit_once(')')?
            .1
            .split_ascii_whitespace()
            .nth(19)?
            .parse()
            .ok()
    }

    fn current(&self) -> bool {
        self.start.elapsed() < Duration::from_secs(10)
    }

    fn matches(&self, pid: i32) -> bool {
        self.pid == pid && Self::birth(pid) == Some(self.birth)
    }
}

pub(super) fn install(dh: &DisplayHandle, expected: fs::Metadata) {
    dh.create_global::<State, Manager, _>(2, ExpectedShell(expected));
}

// Keyboard focus stays with the selected application. Only the previously
// authenticated project manager may arm this single dismissal. An abandoned
// turn expires even if the shell stops dispatching events.
impl Shell {
    pub(crate) fn dismiss_aster_switcher(&mut self) -> bool {
        let projects = &mut self.aster_tools.projects;
        let Some((serial, start)) = projects.switcher.take() else {
            return false;
        };
        if self.session_lock.is_none()
            && start.elapsed() < Duration::from_millis(900)
            && let Some(owner) = projects
                .owner
                .as_ref()
                .filter(|m| m.version() >= 2 && m.is_alive())
        {
            owner.dismiss_switcher(serial);
            return true;
        }
        false
    }
}

struct ExpectedShell(fs::Metadata);

impl GlobalDispatch<Manager, ExpectedShell> for State {
    fn can_view(client: Client, _: &ExpectedShell) -> bool {
        client
            .get_data::<ClientState>()
            .is_some_and(|c| c.security_context.is_none())
    }

    fn bind(
        state: &mut Self,
        dh: &DisplayHandle,
        client: &Client,
        res: New<Manager>,
        expected: &ExpectedShell,
        init: &mut DataInit<'_, Self>,
    ) {
        let mut shell = state.common.shell.write();
        let projects = &mut shell.aster_tools.projects;
        let trusted = projects.owner.is_none()
            && client.get_credentials(dh).is_ok_and(|cred| {
                cred.uid == rustix::process::geteuid().as_raw()
                    && fs::metadata(format!("/proc/{}/exe", cred.pid)).is_ok_and(|actual| {
                        actual.dev() == expected.0.dev() && actual.ino() == expected.0.ino()
                    })
            });
        let manager = init.init(res, trusted);
        manager.available(trusted as u32);
        if trusted {
            projects.owner = Some(manager);
        }
    }
}

impl Dispatch<Manager, bool> for State {
    fn destroyed(
        state: &mut Self,
        _: wayland_backend::server::ClientId,
        manager: &Manager,
        trusted: &bool,
    ) {
        if !trusted {
            return;
        }
        let mut shell = state.common.shell.write();
        let projects = &mut shell.aster_tools.projects;
        if projects.owner.as_ref() != Some(manager) {
            return;
        }
        projects.owner = None;
        projects.switcher = None;
        projects.generation += 1;
        projects.hide_others = false;
        projects.launches.clear();
        projects.dirty = true;
        drop(shell);
        update(state);
    }

    fn request(
        state: &mut Self,
        _: &Client,
        manager: &Manager,
        request: Request,
        trusted: &bool,
        dh: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if !trusted {
            return;
        }
        let surface = match &request {
            Request::Assign { window, .. } | Request::Watch { window, .. } => {
                window_from_ext_handle::<CosmicSurface, _>(state, window).cloned()
            }
            _ => None,
        };
        let mut shell = state.common.shell.write();
        let projects = &mut shell.aster_tools.projects;
        if projects.owner.as_ref() != Some(manager) {
            return;
        }
        let mut restore_focus = 0;
        match request {
            Request::Switcher { serial } => {
                projects.switcher = (serial != 0).then(|| (serial, Instant::now()));
                return;
            }
            Request::Watch { cookie, .. } => {
                if let Some(surface) = surface {
                    projects.watch(&surface, cookie, dh);
                }
            }
            Request::Select {
                project,
                hide_others,
                focus,
            } => {
                let Ok(project) = project.parse() else { return };
                projects.active = project;
                projects.hide_others = hide_others == 1;
                restore_focus = focus;
                projects.dirty |= projects.tracked;
            }
            Request::Assign { project, .. } => {
                if let Some(surface) = surface {
                    projects.assign(&surface, project.parse().ok());
                }
            }
            Request::Release { project } => {
                let target = project.parse::<u64>().ok();
                projects
                    .launches
                    .retain(|l| target.is_some_and(|id| id != l.project));
                for surface in state.common.toplevel_info_state.registered_toplevels() {
                    if projects
                        .read(surface)
                        .assigned
                        .project
                        .is_some_and(|p| target.is_none_or(|id| id == p))
                    {
                        projects.assign(surface, None);
                    }
                }
            }
            Request::Launched { pid, project } => {
                projects.launches.retain(|l| l.current() && l.pid != pid);
                if projects.launches.len() < 32
                    && let (Some(birth), Ok(project)) = (Launch::birth(pid), project.parse())
                {
                    projects.launches.push(Launch {
                        pid,
                        birth,
                        project,
                        start: Instant::now(),
                    });
                }
                return;
            }
            Request::Destroy => return,
        }
        drop(shell);
        update(state);
        if restore_focus != 0 {
            // Validate against live compositor state after restoring. A
            // minimize in flight on another connection must still win.
            let shell = state.common.shell.read();
            let projects = &shell.aster_tools.projects;
            if shell.session_lock.is_some() || shell.aster_busy() || projects.dirty {
                return;
            }
            let target = state
                .common
                .toplevel_info_state
                .registered_toplevels()
                .find(|s| {
                    projects.read(s).cookie == Some(restore_focus)
                        && !s.is_minimized()
                        && shell.aster_project_visible(s)
                })
                .cloned();
            drop(shell);
            if let Some(surface) = target {
                ToplevelManagementHandler::activate(state, dh, &surface, None);
            }
        }
    }
}

fn update(state: &mut State) {
    let mut shell = state.common.shell.write();
    if shell.aster_refresh_projects(&state.common.event_loop_handle) {
        for output in shell.outputs() {
            state.backend.schedule_render(output);
        }
    }
}

struct Frame {
    active: CosmicSurface,
    tabs: smallvec::SmallVec<[CosmicSurface; 1]>,
    group: u64,
    minimized: bool,
}

impl Frame {
    fn mapped(frame: &CosmicMapped) -> Self {
        Self {
            active: frame.active_window(),
            tabs: frame.windows().map(|(s, _)| s).collect(),
            group: frame.aster.group(),
            minimized: false,
        }
    }

    fn minimized(frame: &MinimizedWindow) -> Self {
        let active = frame.active_window();
        Self {
            group: frame.mapped().map_or_else(
                || super::tools::suspended_group(&active),
                |m| m.aster.group(),
            ),
            active,
            tabs: frame.windows().collect(),
            minimized: true,
        }
    }
}

impl Shell {
    /// Aster exposes projects over the active native workspace on each output.
    /// With two occupied outputs, the default hot-unplug path would append the
    /// departing workspace as an inactive one, unreachable from Overview.
    pub(in crate::shell) fn aster_rehome_output(
        &mut self,
        output: &Output,
        state: &mut WorkspaceUpdateGuard<'_, State>,
        handle: &LoopHandle<'static, State>,
    ) {
        if self.aster_tools.projects.owner.is_none() {
            return;
        }
        // Match Workspaces::remove_output's choice of the first surviving set.
        // Leave last-output backup, sticky windows and empty-target activation
        // to the normal compositor paths.
        let sets = &mut self.workspaces.sets;
        let Some(target) = sets.keys().find(|o| *o != output).cloned() else {
            return;
        };
        let [Some(src), Some(dst)] = sets.get_disjoint_mut([output, &target]) else {
            return;
        };
        let source = &mut src.workspaces[src.active];
        let dest = &mut dst.workspaces[dst.active];
        if dest.is_empty() || source.is_empty() {
            return;
        }
        let (from, to) = (source.handle, dest.handle);
        let frames = source.mapped().cloned().collect::<IndexSet<_>>();
        let fullscreen: Vec<_> = source
            .get_fullscreen_surfaces()
            .map(|f| f.surface.clone())
            .collect();

        // Move each seat's history in order, including minimized parents.
        // Keeping only the top dialog would send the next keystroke to an
        // unrelated app once the dialog closed. Preserve the surviving
        // display's focus if a visible window there was already in use.
        for seat in self.seats.iter() {
            let incoming = source.focus_stack.get_mut(seat);
            let current = dest.focus_stack.get_mut(seat);
            if seat.focused_or_active_output() != *output && incoming.last().is_some() {
                std::mem::swap(incoming.0, current.0);
            }
            current.0.extend(incoming.0.drain(..));
        }

        // Carry user-minimized and project-parked frames intact. Restoring
        // them to move them would briefly expose other projects and lose tabs.
        for mut frame in source.minimized_windows.drain(..) {
            match &mut frame {
                MinimizedWindow::Floating { .. } => {}
                MinimizedWindow::Tiling { previous, .. } => previous.state = None,
                MinimizedWindow::Fullscreen { surface, previous } => {
                    surface.set_geometry(target.geometry(), 0);
                    surface.send_configure();
                    if let Some(data) = previous {
                        match &mut data.previous_state {
                            FullscreenRestoreState::Floating { workspace, .. } => *workspace = to,
                            FullscreenRestoreState::Tiling {
                                workspace, state, ..
                            } => {
                                *workspace = to;
                                state.state = None;
                            }
                            FullscreenRestoreState::Sticky { output, .. } => {
                                *output = target.downgrade()
                            }
                            FullscreenRestoreState::Stack { .. } => {}
                        }
                    }
                }
            }
            for surface in frame.windows() {
                toplevel_leave_workspace(&surface, &from);
                toplevel_leave_output(&surface, output);
                toplevel_enter_output(&surface, &target);
                toplevel_enter_workspace(&surface, &to);
            }
            dest.minimized_windows.push(frame);
        }
        // Floating frames enumerate top-first. Remap bottom-first so dialogs
        // stay above their parents. Keep stacked and maximized frames whole.
        for frame in frames.into_iter().rev() {
            let _ = self.move_element(None, &frame, &from, &to, false, None, state);
        }
        for surface in fullscreen {
            let _ = self.move_window(None, &surface, &from, &to, false, None, state, handle);
        }
        self.aster_projects_changed();
    }

    pub(in crate::shell) fn aster_projects_changed(&mut self) {
        self.aster_tools.projects.dirty |= self.aster_tools.projects.tracked;
    }

    pub(in crate::shell) fn aster_project_visible(&self, surface: &CosmicSurface) -> bool {
        let projects = &self.aster_tools.projects;
        !projects.tracked
            || projects
                .read(surface)
                .assigned
                .project
                .is_none_or(|p| p == projects.active)
    }

    /// Ignore stale activations from launchers or clients. Restoring a
    /// user-minimized window and then parking it would lose that distinction.
    /// Explicit project switches bypass this path via unminimize_one.
    pub(in crate::shell) fn aster_minimized_elsewhere<S>(&self, surface: &S) -> bool
    where
        CosmicSurface: PartialEq<S>,
    {
        let projects = &self.aster_tools.projects;
        projects.tracked
            && projects.hide_others
            && self.workspaces.sets.values().any(|set| {
                set.minimized_windows
                    .iter()
                    .chain(set.workspaces.iter().flat_map(|ws| &ws.minimized_windows))
                    .any(|frame| {
                        frame
                            .windows()
                            .any(|w| &w == surface && !self.aster_project_visible(&w))
                    })
            })
    }

    fn project_frames(&self) -> Vec<Frame> {
        let mut frames = Vec::new();
        for set in self.workspaces.sets.values() {
            frames.extend(set.sticky_layer.mapped().map(Frame::mapped));
            frames.extend(set.minimized_windows.iter().map(Frame::minimized));
            for ws in &set.workspaces {
                frames.extend(ws.mapped().map(Frame::mapped));
                frames.extend(ws.minimized_windows.iter().map(Frame::minimized));
                frames.extend(ws.get_fullscreen_surfaces().map(|f| Frame {
                    active: f.surface.clone(),
                    tabs: smallvec::smallvec![f.surface.clone()],
                    group: super::tools::suspended_group(&f.surface),
                    minimized: false,
                }));
            }
        }
        frames
    }

    pub(in crate::shell) fn aster_refresh_projects(
        &mut self,
        handle: &LoopHandle<'static, State>,
    ) -> bool {
        if !self.aster_tools.projects.dirty
            || self.session_lock.is_some()
            || self.aster_busy()
            || self.seats.iter().next().is_none()
        {
            return false;
        }
        let frames = self.project_frames();
        let projects = &mut self.aster_tools.projects;
        projects.dirty = false;
        let mut assigned: Vec<_> = frames
            .iter()
            .map(|frame| {
                frame
                    .tabs
                    .iter()
                    .map(|t| projects.read(t).assigned)
                    .max_by_key(|tag| tag.serial)
                    .unwrap_or_default()
            })
            .collect();
        let mut family = (0..frames.len()).collect::<Vec<_>>();
        let mut parent = vec![None; frames.len()];
        // Resolve native parent IDs once per tab. Desktop switches should
        // not require checking each client against every other client.
        let mut groups = HashMap::new();
        let mut surfaces = HashMap::new();
        let mut relations = Vec::new();
        for (i, f) in frames.iter().enumerate() {
            if f.group != 0 {
                join(&mut family, i, *groups.entry(f.group).or_insert(i));
            }
            for tab in &f.tabs {
                if let Some(toplevel) = tab.0.toplevel() {
                    surfaces.insert(Identity::Native(toplevel.wl_surface().id()), i);
                    if let Some(owner) = toplevel.parent() {
                        relations.push((i, Identity::Native(owner.id())));
                    }
                } else if let Some(x11) = tab.x11_surface() {
                    surfaces.insert(Identity::X11(x11.window_id()), i);
                    if let Some(owner) = x11.is_transient_for() {
                        relations.push((i, Identity::X11(owner)));
                    }
                }
            }
        }
        for (i, owner) in relations {
            if let Some(&j) = surfaces.get(&owner)
                && i != j
            {
                parent[i] = Some(j);
                join(&mut family, i, j);
            }
        }
        for i in 0..frames.len() {
            let root = root(&family, i);
            if assigned[i].serial > assigned[root].serial {
                assigned[root] = assigned[i];
            }
        }
        projects.tracked = false;
        let mut operations = Vec::new();
        for (i, frame) in frames.iter().enumerate() {
            let assignment = assigned[root(&family, i)];
            projects.tracked |= assignment.project.is_some();
            let parked = frame.minimized && frame.tabs.iter().any(|s| projects.read(s).parked);
            let away =
                projects.hide_others && assignment.project.is_some_and(|id| id != projects.active);
            let hide = away && !frame.minimized;
            let restore = !away && parked;
            if hide || restore {
                let depth = depth(&parent, i);
                operations.push((
                    restore,
                    if restore { depth } else { usize::MAX - depth },
                    i,
                    assignment,
                ));
            } else {
                for tab in &frame.tabs {
                    projects.publish(tab, assignment, parked);
                }
            }
        }

        // Hide children first. Restore their parents first. Keep the
        // native stacking order within a level, including snapped pairs.
        operations.sort_by_key(|op| (op.0, op.1));
        let seat = self.seats.last_active().clone();
        SWITCHING.set(true);
        for &(restore, _, i, assignment) in &operations {
            let frame = &frames[i];
            if restore {
                self.unminimize_one(&frame.active, &seat, handle);
            } else {
                self.minimize_one(&frame.active);
            }
            let parked = frame.active.is_minimized();
            let projects = &mut self.aster_tools.projects;
            projects.tracked |= parked;
            projects.dirty |= parked == restore;
            for tab in &frame.tabs {
                projects.publish(tab, assignment, parked);
            }
        }
        SWITCHING.set(false);
        !operations.is_empty()
    }
}

#[derive(PartialEq, Eq, Hash)]
enum Identity {
    Native(wayland_backend::server::ObjectId),
    X11(u32),
}

fn root(family: &[usize], mut i: usize) -> usize {
    while family[i] != i {
        i = family[i];
    }
    i
}

fn join(family: &mut [usize], first: usize, second: usize) {
    let left = root(family, first);
    let right = root(family, second);
    family[left] = right;
}

fn depth(parent: &[Option<usize>], mut i: usize) -> usize {
    for level in 0..parent.len() {
        let Some(next) = parent[i] else { return level };
        i = next;
    }
    parent.len()
}
