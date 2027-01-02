// SPDX-License-Identifier: GPL-3.0-only
//! Live arrangements belong to the mapped windows. Undo uses short-lived
//! instance numbers, weak frame IDs and rectangles, never live surfaces, pixels,
//! titles or processes. Dropping a window cannot keep a client buffer alive.
use super::{
    geometry::{Anchor, encode},
    placement::{Snap, fitted, sequence},
    protocol::{MAX_WINDOWS, Region, Reply, Tool, WindowInfo, valid_id, valid_zones},
};
use crate::{
    shell::{
        CosmicMapped, CosmicSurface, MinimizedWindow, Shell, Workspace, element::CosmicMappedKey,
        focus::target::KeyboardFocusTarget, layout::is_dialog,
    },
    utils::prelude::Local,
};
use smithay::{
    desktop::layer_map_for_output,
    output::Output,
    utils::{Logical, Point, Rectangle},
};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU8, AtomicU64, Ordering},
};

const HISTORY: usize = 32;
static NEXT_GROUP: AtomicU64 = AtomicU64::new(1);

#[derive(Default, Debug)]
pub(crate) struct Arrangement {
    group: AtomicU64,
    pin: AtomicU8,
    inherited: AtomicU8,
}

#[derive(Default)]
struct Suspended {
    group: AtomicU64,
    pin: AtomicU8,
}

pub(super) fn suspended_group(surface: &CosmicSurface) -> u64 {
    surface
        .user_data()
        .get::<Suspended>()
        .map_or(0, |state| state.group.load(Ordering::Relaxed))
}

impl Arrangement {
    // Fullscreen remaps the same surface in a fresh CosmicMapped. Carry
    // just these scalars on that surface, never a compositor reference.
    pub(in crate::shell) fn suspend(&self, surface: &CosmicSurface) {
        let state = surface.user_data().get_or_insert(Suspended::default);
        state.group.store(self.group(), Ordering::Relaxed);
        state.pin.store(self.pin(), Ordering::Relaxed);
    }

    pub(in crate::shell) fn resume(&self, surface: &CosmicSurface) {
        if let Some(state) = surface.user_data().get::<Suspended>() {
            self.group
                .store(state.group.swap(0, Ordering::Relaxed), Ordering::Relaxed);
            self.pin
                .store(state.pin.swap(0, Ordering::Relaxed), Ordering::Relaxed);
        }
    }

    pub(in crate::shell) fn group(&self) -> u64 {
        self.group.load(Ordering::Relaxed)
    }

    pub(in crate::shell) fn pin(&self) -> u8 {
        self.pin.load(Ordering::Relaxed)
    }

    pub(in crate::shell) fn level(&self) -> u8 {
        if self.pin() != 0 {
            240
        } else {
            self.inherited.load(Ordering::Relaxed)
        }
    }

    // A transient must stay above its pinned parent for both paint and
    // hit testing. Clamp nested dialogs without following untrusted cycles.
    pub(in crate::shell) fn above_parent(&self, parent: u8) {
        self.inherited.store(
            if parent == 0 {
                0
            } else {
                parent.saturating_add(1)
            },
            Ordering::Relaxed,
        );
    }

    pub(in crate::shell) fn alpha(&self) -> f32 {
        match self.pin() {
            0 => 1.,
            opacity => f32::from(opacity) / 100.,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Before {
    instance: u64,
    stack: Option<CosmicMappedKey>,
    output: String,
    rect: Region,
    snapped: Option<Snap>,
    floating: Option<Region>,
}

#[derive(Default, Debug)]
pub(crate) struct WindowTools {
    pub(super) projects: super::project_windows::Projects,
    zones: Vec<Region>,
    history: VecDeque<Vec<Before>>,
    drag: Vec<Before>,
    tab_origins: VecDeque<Before>,
}

fn id(window: &CosmicMapped) -> u64 {
    sequence(&window.active_window())
}

fn normal(w: &CosmicMapped) -> bool {
    !w.is_minimized()
        && !w.is_fullscreen(true)
        && !w.is_maximized(true)
        && !is_dialog(&w.active_window())
}

fn usable(output: &Output) -> Option<Rectangle<i32, Logical>> {
    let a = layer_map_for_output(output).non_exclusive_zone();
    (a.size.w > 0 && a.size.h > 0).then_some(a)
}

fn relative(a: Rectangle<i32, Logical>, geo: Rectangle<i32, Local>) -> Region {
    let (x, w) = encode(geo.loc.x - a.loc.x, geo.size.w, a.size.w);
    let (y, h) = encode(geo.loc.y - a.loc.y, geo.size.h, a.size.h);
    [x, y, w, h]
}

impl Before {
    pub(super) fn from(ws: &Workspace, w: &CosmicMapped) -> Option<Self> {
        let area = usable(&ws.output)?;
        let geo = ws.floating_layer.element_geometry(w)?;
        let snapped = *w.floating_tiled.lock().unwrap();
        let floating =
            snapped.and_then(|_| w.last_geometry.lock().unwrap().map(|g| relative(area, g)));
        Some(Self {
            instance: id(w),
            stack: w.is_stack().then(|| w.key()),
            output: ws.output.name(),
            rect: relative(area, geo),
            snapped,
            floating,
        })
    }
}

impl WindowTools {
    pub(super) fn save(&mut self, batch: Vec<Before>) {
        if !batch.is_empty() && self.history.back() != Some(&batch) {
            if self.history.len() == HISTORY {
                self.history.pop_front();
            }
            self.history.push_back(batch);
        }
    }

    fn origin(&mut self, previous: Before) {
        self.tab_origins.retain(|p| p.instance != previous.instance);
        if self.tab_origins.len() == MAX_WINDOWS * 4 {
            self.tab_origins.pop_front();
        }
        self.tab_origins.push_back(previous);
    }

    pub(in crate::shell) fn target(
        &self,
        point: Point<i32, Local>,
        output: &Output,
        window: &CosmicMapped,
    ) -> Option<(Region, Rectangle<i32, Local>)> {
        if self.zones.is_empty() || !normal(window) {
            return None;
        }
        let area = usable(output)?;
        // Later regions lie on top in the editor. Hit-test unadjusted
        // rectangles, then honor app minimum sizes in the actual preview.
        self.zones.iter().rev().copied().find_map(|r| {
            let (x, w) = super::geometry::fit(r[0], r[2], area.size.w, 1, 0, Anchor::Start);
            let (y, h) = super::geometry::fit(r[1], r[3], area.size.h, 1, 0, Anchor::Start);
            Rectangle::new((x + area.loc.x, y + area.loc.y).into(), (w, h).into())
                .contains(point)
                .then(|| (r, fitted(window, r, area, Anchor::Start, Anchor::Start)))
        })
    }
}

impl CosmicMapped {
    pub(in crate::shell) fn aster_can_stack(&self, source: &Self) -> bool {
        self.is_stack()
            && self != source
            && normal(self)
            && normal(source)
            && self.aster.group() == 0
            && source.aster.group() == 0
            && source.aster.pin() == 0
            && self.windows().count() + source.windows().count() <= MAX_WINDOWS
    }
}

impl Workspace {
    // Include members temporarily hidden by fullscreen or minimize when
    // merging or dissolving a group. A fullscreen surface has no frame.
    fn aster_group_slots(&self) -> impl Iterator<Item = &AtomicU64> {
        let ordinary = self
            .mapped()
            .chain(self.minimized_windows.iter().filter_map(|m| m.mapped()))
            .map(|p| &p.aster.group);
        let fullscreen = self
            .get_fullscreen_surfaces()
            .map(|f| &f.surface)
            .chain(self.minimized_windows.iter().filter_map(|m| match m {
                MinimizedWindow::Fullscreen { surface, .. } => Some(surface),
                _ => None,
            }))
            .filter_map(|surface| surface.user_data().get::<Suspended>())
            .map(|state| &state.group);
        ordinary.chain(fullscreen)
    }

    // An app may have closed or moved away since the group was created.
    // Never prune while the drag leader is detached from the workspace.
    fn aster_prune_groups(&self) {
        let mut singles = std::collections::HashMap::new();
        for slot in self.aster_group_slots() {
            let group = slot.load(Ordering::Relaxed);
            if group != 0 {
                singles
                    .entry(group)
                    .and_modify(|p| *p = None)
                    .or_insert(Some(slot));
            }
        }
        for slot in singles.into_values().flatten() {
            slot.store(0, Ordering::Relaxed);
        }
    }

    pub(in crate::shell) fn aster_custom(&mut self, w: &CosmicMapped, rect: Region) {
        if w.floating_tiled.lock().unwrap().is_none() {
            *w.last_geometry.lock().unwrap() = self.floating_layer.element_geometry(w);
        }
        // An adjusted snap keeps its exact rectangle through a minimize
        // or reopen. The leading edge is the anchor for custom regions.
        let snap = Snap::Custom(rect);
        self.floating_layer.restore_snap(w, snap);
    }
}

impl Shell {
    pub(in crate::shell) fn aster_drop_allowed(
        &self,
        output: &Output,
        source: &CosmicMapped,
    ) -> bool {
        self.active_space(output)
            .and_then(|ws| ws.floating_layer.aster_stack_target())
            .is_some_and(|target| {
                target.aster_can_stack(source)
                    && self
                        .deepest_modal_child_for(&target.active_window())
                        .is_none()
                    && self
                        .deepest_modal_child_for(&source.active_window())
                        .is_none()
            })
    }

    fn aster_lookup(&self, instance: u64, allow_maximized: bool) -> Option<(Output, CosmicMapped)> {
        self.outputs().find_map(|output| {
            let ws = self.active_space(output)?;
            let w = ws.floating_layer.mapped().find(|w| {
                id(w) == instance
                    && self.aster_project_visible(&w.active_window())
                    && (normal(w)
                        || (allow_maximized
                            && !w.is_minimized()
                            && !w.is_fullscreen(true)
                            && w.is_maximized(true)
                            && !is_dialog(&w.active_window())))
            })?;
            self.deepest_modal_child_for(&w.active_window())
                .is_none()
                .then(|| (output.clone(), w.clone()))
        })
    }

    fn aster_roster(&self) -> Reply {
        let mut windows = Vec::new();
        for output in self.outputs() {
            let Some(ws) = self.active_space(output) else {
                continue;
            };
            if !valid_id(&output.name()) {
                continue;
            }
            for w in ws.floating_layer.mapped().filter(|w| normal(w)) {
                if !self.aster_project_visible(&w.active_window()) {
                    continue;
                }
                let app = w.active_window().app_id();
                if !valid_id(&app) || self.deepest_modal_child_for(&w.active_window()).is_some() {
                    continue;
                }
                windows.push(WindowInfo {
                    instance: id(w),
                    app,
                    output: output.name(),
                    group: w.aster.group(),
                    pin: w.aster.pin(),
                    tabs: if w.is_stack() {
                        w.windows().count().min(u16::MAX as usize) as u16
                    } else {
                        0
                    },
                });
                if windows.len() == MAX_WINDOWS {
                    break;
                }
            }
            if windows.len() == MAX_WINDOWS {
                break;
            }
        }
        windows.sort_unstable_by_key(|w| w.instance);
        Reply::Roster {
            windows,
            undo: !self.aster_tools.history.is_empty(),
        }
    }

    pub(in crate::shell) fn aster_remember(&mut self, w: &CosmicMapped, drag: bool) {
        if drag {
            self.aster_tools.drag.clear()
        }
        if self.session_lock.is_some()
            || !normal(w)
            || self.deepest_modal_child_for(&w.active_window()).is_some()
        {
            return;
        }
        let Some(ws) = self.space_for(w) else { return };
        if drag && w.aster.group() != 0 && ws.floating_layer.element_geometry(w).is_some() {
            ws.aster_prune_groups();
        }
        let Some(before) = Before::from(ws, w) else {
            return;
        };
        let mut batch = vec![before];
        let group = w.aster.group();
        if drag && group != 0 {
            batch.extend(
                ws.floating_layer
                    .mapped()
                    .filter(|other| {
                        *other != w
                            && other.aster.group() == group
                            && normal(other)
                            && self
                                .deepest_modal_child_for(&other.active_window())
                                .is_none()
                    })
                    .filter_map(|other| Before::from(ws, other))
                    .take(MAX_WINDOWS - 1),
            );
            self.aster_tools.drag.clone_from(&batch);
        }
        self.aster_tools.save(batch);
    }

    /// Translate peers from their original locations on every pointer
    /// event. Moving away from an edge therefore reverses a clamp cleanly.
    pub(in crate::shell) fn aster_follow(
        &mut self,
        w: &CosmicMapped,
        output: &Output,
        point: Point<i32, Local>,
    ) {
        if w.aster.group() == 0 || self.aster_tools.drag.len() < 2 {
            return;
        }
        let drag = std::mem::take(&mut self.aster_tools.drag);
        let first = &drag[0];
        if first.instance == id(w)
            && first.output == output.name()
            && let Some(area) = usable(output)
            && let Some(ws) = self.active_space(output)
        {
            let origin = fitted(w, first.rect, area, Anchor::Start, Anchor::Start).loc;
            let delta = point - origin;
            let mut moves = Vec::with_capacity(drag.len() - 1);
            for peer in ws
                .floating_layer
                .mapped()
                .filter(|p| p.aster.group() == w.aster.group())
            {
                let Some(previous) = drag[1..].iter().find(|p| p.instance == id(peer)) else {
                    continue;
                };
                if !normal(peer)
                    || self
                        .deepest_modal_child_for(&peer.active_window())
                        .is_some()
                {
                    continue;
                }
                let mut next = fitted(peer, previous.rect, area, Anchor::Start, Anchor::Start);
                next.loc.x = (next.loc.x + delta.x)
                    .clamp(area.loc.x, area.loc.x + area.size.w - next.size.w);
                next.loc.y = (next.loc.y + delta.y)
                    .clamp(area.loc.y, area.loc.y + area.size.h - next.size.h);
                if ws
                    .floating_layer
                    .element_geometry(peer)
                    .is_some_and(|g| g.loc != next.loc)
                {
                    moves.push((peer.clone(), next));
                }
            }
            if !moves.is_empty()
                && let Some(ws) = self.active_space_mut(output)
            {
                for (peer, next) in moves {
                    ws.floating_layer.aster_relocate(&peer, next, output);
                }
                ws.floating_layer.space.refresh();
                ws.dirty.store(true, Ordering::SeqCst);
            }
        }
        self.aster_tools.drag = drag;
    }

    fn aster_restore_one(&mut self, previous: Before) -> bool {
        // Switching tabs changes the active surface, but keeps the same
        // frame. Never replay a pre-tab move against the whole stack.
        let target = if let Some(key) = &previous.stack {
            self.outputs().find_map(|output| {
                let w = self
                    .active_space(output)?
                    .floating_layer
                    .mapped()
                    .find(|w| *w == key)?;
                self.aster_lookup(id(w), true)
            })
        } else {
            self.aster_lookup(previous.instance, true)
                .filter(|(_, w)| !w.is_stack())
        };
        let Some((output, w)) = target else {
            return false;
        };
        if output.name() != previous.output {
            return false;
        }
        let Some(area) = usable(&output) else {
            return false;
        };
        let maximized = w.is_maximized(true);
        if maximized
            && self
                .unmaximize_request(&w, crate::shell::ModalBehavior::Block)
                .is_none()
        {
            return false;
        }
        let Some(ws) = self.active_space_mut(&output) else {
            return false;
        };
        if !maximized && Before::from(ws, &w).as_ref() == Some(&previous) {
            return false;
        }
        if let Some(snap) = previous.snapped {
            *w.last_geometry.lock().unwrap() = previous
                .floating
                .map(|r| fitted(&w, r, area, Anchor::Start, Anchor::Start));
            ws.floating_layer.restore_snap(&w, snap);
        } else {
            ws.aster_rect(w, previous.rect, area, Anchor::Start);
        }
        true
    }

    // Never consume history or change frame membership while a lead
    // surface is detached for a move or a resize is in progress.
    pub(super) fn aster_busy(&self) -> bool {
        self.resize_state.is_some()
            || self.seats.iter().any(|seat| {
                seat.user_data()
                    .get::<crate::shell::grabs::SeatMoveGrabState>()
                    .is_some_and(|s| s.lock().unwrap().is_some())
                    || seat
                        .user_data()
                        .get::<crate::shell::layout::floating::ResizeGrabMarker>()
                        .is_some_and(|marker| marker.get())
            })
    }

    fn aster_undo(&mut self) -> Reply {
        while let Some(batch) = self.aster_tools.history.pop_back() {
            let mut moved = 0;
            for previous in batch {
                if self.aster_restore_one(previous) {
                    moved += 1;
                }
            }
            if moved > 0 {
                return Reply::Moved(moved);
            }
        }
        Reply::Moved(0)
    }

    // A link is local to a workspace. A minimized or moved sibling on a
    // different workspace must not pull the user out of the current one.
    pub(in crate::shell) fn aster_peers<S>(
        &self,
        surface: &S,
        restoring: bool,
    ) -> Vec<CosmicSurface>
    where
        CosmicSurface: PartialEq<S>,
    {
        let Some(w) = self.element_for_surface(surface) else {
            return vec![];
        };
        let group = w.aster.group();
        if group == 0 {
            return vec![];
        }
        for ws in self.workspaces.spaces() {
            if restoring {
                if ws.minimized_windows.iter().any(|m| m.mapped() == Some(w)) {
                    return ws
                        .minimized_windows
                        .iter()
                        .filter_map(|m| m.mapped())
                        .filter(|p| *p != w && p.aster.group() == group)
                        .map(|m| m.active_window())
                        .collect();
                }
            } else if ws.floating_layer.mapped().any(|m| m == w) {
                return ws
                    .floating_layer
                    .mapped()
                    .filter(|p| *p != w && p.aster.group() == group)
                    .map(|m| m.active_window())
                    .collect();
            }
        }
        vec![]
    }

    pub(in crate::shell) fn aster_restore_tab_origin(&mut self, surface: &CosmicSurface) {
        let instance = sequence(surface);
        if let Some(idx) = self
            .aster_tools
            .tab_origins
            .iter()
            .position(|p| p.instance == instance)
            && let Some(before) = self.aster_tools.tab_origins.remove(idx)
        {
            self.aster_restore_one(before);
        }
    }

    pub(super) fn aster_manage(&mut self, action: Tool) -> Reply {
        if matches!(action, Tool::AddTab(..) | Tool::Link(..)) {
            self.aster_projects_changed();
        }
        let seat = self.seats.last_active().clone();
        let focused = || match seat.get_keyboard()?.current_focus()? {
            KeyboardFocusTarget::Element(w) => Some(w),
            _ => None,
        };
        if matches!(action, Tool::List | Tool::AddTab(..) | Tool::Link(..)) && !self.aster_busy() {
            for ws in self.outputs().filter_map(|o| self.active_space(o)) {
                ws.aster_prune_groups();
            }
        }
        let toggle = matches!(action, Tool::TogglePin);
        let action = match action {
            Tool::List => return self.aster_roster(),
            Tool::Zones(zones) if valid_zones(&zones) => {
                self.aster_tools.zones = zones;
                return Reply::Configured;
            }
            _ if self.aster_busy() => return Reply::Unavailable,
            Tool::Undo => return self.aster_undo(),
            Tool::NextTab | Tool::PreviousTab => {
                let Some(w) = focused() else {
                    return Reply::Unavailable;
                };
                let Some(stack) = w.stack_ref() else {
                    return Reply::Unavailable;
                };
                let current = w.active_window();
                if self.deepest_modal_child_for(&current).is_some() {
                    return Reply::Unavailable;
                }
                let tabs: Vec<_> = stack.surfaces().collect();
                let Some(index) = tabs.iter().position(|s| *s == current) else {
                    return Reply::Unavailable;
                };
                if tabs.len() < 2 {
                    return Reply::Unavailable;
                }
                let next = match action {
                    Tool::NextTab => (index + 1) % tabs.len(),
                    _ => (index + tabs.len() - 1) % tabs.len(),
                };
                stack.set_active(&tabs[next]);
                if let Some(ws) = self.space_for(&w) {
                    ws.dirty.store(true, Ordering::SeqCst);
                }
                return Reply::Moved(1);
            }
            Tool::SnapFocused(index) => {
                let Some(w) = focused() else {
                    return Reply::Unavailable;
                };
                let Some(zone) = self.aster_tools.zones.get(index as usize) else {
                    return Reply::Unavailable;
                };
                Tool::Snap(id(&w), *zone)
            }
            Tool::TogglePin => {
                let Some(w) = focused() else {
                    return Reply::Unavailable;
                };
                Tool::Pin(id(&w), if w.aster.pin() > 0 { 0 } else { 100 })
            }
            other => other,
        };
        let target = match action {
            Tool::Snap(t, _)
            | Tool::Pin(t, _)
            | Tool::Unlink(t)
            | Tool::Link(t, _)
            | Tool::AddTab(t, _)
            | Tool::Separate(t) => t,
            _ => return Reply::Unavailable,
        };
        let Some((output, w)) = self.aster_lookup(target, matches!(action, Tool::Pin(..))) else {
            return Reply::Unavailable;
        };
        match action {
            Tool::Pin(_, value) if value == 0 || (30..=100).contains(&value) => {
                w.aster.pin.store(value, Ordering::Relaxed);
                let ws = self.active_space_mut(&output).unwrap();
                crate::shell::focus::raise_with_children(&mut ws.floating_layer, &w, false);
                ws.dirty.store(true, Ordering::SeqCst);
                if toggle {
                    return Reply::Pinned(value > 0);
                }
            }
            Tool::Snap(_, rect) if valid_zones(&[rect]) && usable(&output).is_some() => {
                self.aster_remember(&w, false);
                self.active_space_mut(&output)
                    .unwrap()
                    .aster_custom(&w, rect);
            }
            Tool::Link(_, b) | Tool::AddTab(_, b) if target != b => {
                let Some((other_output, other)) = self.aster_lookup(b, false) else {
                    return Reply::Unavailable;
                };
                if output != other_output || other.is_stack() {
                    return Reply::Unavailable;
                }
                if matches!(action, Tool::Link(..)) {
                    if w.is_stack() {
                        return Reply::Unavailable;
                    }
                    let groups = [w.aster.group(), other.aster.group()];
                    let ws = self.active_space(&output).unwrap();
                    let mut members = vec![&w.aster.group, &other.aster.group];
                    if groups != [0, 0] {
                        members.extend(ws.aster_group_slots().filter(|slot| {
                            let group = slot.load(Ordering::Relaxed);
                            group != 0
                                && groups.contains(&group)
                                && !std::ptr::eq(*slot, &w.aster.group)
                                && !std::ptr::eq(*slot, &other.aster.group)
                        }));
                    }
                    if members.len() > MAX_WINDOWS {
                        return Reply::Unavailable;
                    }
                    let group = NEXT_GROUP.fetch_add(1, Ordering::Relaxed);
                    for slot in members {
                        slot.store(group, Ordering::Relaxed);
                    }
                } else {
                    if w.aster.group() != 0
                        || other.aster.group() != 0
                        || other.aster.pin() != 0
                        || w.windows().count() >= MAX_WINDOWS
                    {
                        return Reply::Unavailable;
                    }
                    let ws = self.active_space(&output).unwrap();
                    let origins = [&w, &other]
                        .into_iter()
                        .filter(|p| !p.is_stack())
                        .filter_map(|p| Before::from(ws, p))
                        .collect::<Vec<_>>();
                    let stack = if w.is_stack() {
                        w.clone()
                    } else if let Some(KeyboardFocusTarget::Element(stack)) =
                        self.toggle_stacking(&seat, &w)
                    {
                        stack
                    } else {
                        return Reply::Unavailable;
                    };
                    let Some(tabs) = stack.stack_ref() else {
                        return Reply::Unavailable;
                    };
                    let ws = self.active_space_mut(&output).unwrap();
                    if ws.floating_layer.unmap(&other, None).is_none() {
                        return Reply::Unavailable;
                    }
                    ws.focus_stack.get_mut(&seat).remove(&other);
                    tabs.add_window(other.active_window(), None, Some(&seat));
                    ws.floating_layer.aster_fit_stack(&stack);
                    ws.focus_stack.get_mut(&seat).append(stack.clone());
                    ws.floating_layer.space.raise_element(&stack, false);
                    ws.dirty.store(true, Ordering::SeqCst);
                    for previous in origins {
                        self.aster_tools.origin(previous);
                    }
                }
            }
            Tool::Unlink(_) if w.aster.group() != 0 => {
                let group = w.aster.group();
                let ws = self.active_space(&output).unwrap();
                for slot in ws.aster_group_slots() {
                    if slot.load(Ordering::Relaxed) == group {
                        slot.store(0, Ordering::Relaxed);
                    }
                }
            }
            Tool::Separate(_) if w.is_stack() => {
                if self.toggle_stacking(&seat, &w).is_none() {
                    return Reply::Unavailable;
                }
            }
            _ => return Reply::Unavailable,
        }
        // Keep the invoking Settings window reachable after a rearrangement.
        if let Some(current) = focused()
            && current != w
            && let Some(ws) = self.active_space_mut(&output)
            && ws.floating_layer.element_geometry(&current).is_some()
        {
            crate::shell::focus::raise_with_children(&mut ws.floating_layer, &current, false);
            ws.focus_stack.get_mut(&seat).append(current);
        }
        Reply::Moved(1)
    }
}
