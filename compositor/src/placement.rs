// SPDX-License-Identifier: GPL-3.0-only
//! Place windows through the same floating layer as interactive moves.
//! Changing an output scale, taskbar or resolution changes the usable area,
//! so the shell saves fractions of that area instead of device pixels.
use super::{
    geometry::{Anchor, encode, fit},
    protocol::*,
};
use crate::shell::{
    CosmicMapped, CosmicSurface, Shell, Workspace,
    layout::{floating::TiledCorners, is_dialog},
};
use crate::utils::prelude::{Local, SizeExt};
use smithay::{
    desktop::layer_map_for_output,
    utils::{Logical, Rectangle, Size},
};
use std::sync::atomic::{AtomicU64, Ordering};

struct Sequence(u64);

pub(super) fn sequence(window: &CosmicSurface) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    window
        .user_data()
        .get_or_insert(|| Sequence(NEXT.fetch_add(1, Ordering::Relaxed)))
        .0
}

impl Shell {
    // Record map order once per normal surface. Raising or focusing a
    // window changes stacking order but must not exchange its saved slot.
    pub(in crate::shell) fn aster_rule(&self, window: &CosmicSurface) -> Option<Zone> {
        sequence(window);
        if self.aster.rules.is_empty() || self.session_lock.is_some() {
            return None;
        }
        let id = window.app_id();
        self.aster
            .rules
            .iter()
            .find(|r| r.app == id)
            .map(|r| r.zone)
    }

    pub(in crate::shell) fn aster_request(&mut self, request: Request) -> Reply {
        match request {
            Request::Configure(options) if options.valid() => {
                self.aster = options;
                return Reply::Configured;
            }
            Request::Configure(_) => return Reply::Unavailable,
            Request::Effects(value) => {
                if !value.valid() {
                    return Reply::Unavailable;
                }
                super::effects::set(value);
                return Reply::Configured;
            }
            Request::Restore(ref slots) if !valid_layout(slots) => return Reply::Unavailable,
            Request::Manage(tool) => return self.aster_manage(tool),
            Request::Restore(_) | Request::Place(..) if self.aster_busy() => {
                return Reply::Unavailable;
            }
            _ => {}
        }
        let mut result = vec![];
        let mut before = Vec::new();
        // A window can only be moved within its own visible output. Never
        // pull a hidden project, dialog or minimized app into view.
        let outputs = self.outputs().cloned().collect::<Vec<_>>();
        for output in outputs {
            let Some(workspace) = self.active_space(&output) else {
                continue;
            };
            let name = output.name();
            if !valid_id(&name) {
                continue;
            }
            let area = layer_map_for_output(&output).non_exclusive_zone();
            if area.size.w <= 0 || area.size.h <= 0 {
                continue;
            }
            let mut candidates: Vec<_> = workspace
                .floating_layer
                .mapped()
                .filter(|w| {
                    !w.is_stack()
                        && self.aster_project_visible(&w.active_window())
                        && !w.is_fullscreen(true)
                        && !w.is_maximized(true)
                        && !is_dialog(&w.active_window())
                })
                .map(|w| (sequence(&w.active_window()), w.clone()))
                .collect();
            candidates.sort_unstable_by_key(|(order, _)| *order);
            let mut seen = std::collections::HashMap::<String, u8>::new();
            for (instance, window) in candidates {
                let app = window.active_window().app_id();
                if !valid_id(&app) {
                    continue;
                }
                let next = seen.entry(app.clone()).or_default();
                let key = Key {
                    app,
                    output: name.clone(),
                    ordinal: *next,
                };
                *next = next.saturating_add(1);
                // A blocked parent keeps its ordinal, so a sibling can
                // never inherit its slot while a dialog is open.
                if usize::from(key.ordinal) >= MAX_WINDOWS
                    || self
                        .deepest_modal_child_for(&window.active_window())
                        .is_some()
                {
                    continue;
                }
                let Some(workspace) = self.active_space(&output) else {
                    continue;
                };
                let Some(geo) = workspace.floating_layer.element_geometry(&window) else {
                    continue;
                };
                match &request {
                    Request::Inventory => {
                        if result.len() == MAX_WINDOWS {
                            return Reply::Windows(result);
                        }
                        let (x, w) = encode(geo.loc.x - area.loc.x, geo.size.w, area.size.w);
                        let (y, h) = encode(geo.loc.y - area.loc.y, geo.size.h, area.size.h);
                        result.push(LiveSlot {
                            instance,
                            slot: Slot {
                                key,
                                rect: [x, y, w, h],
                            },
                        });
                    }
                    // A minimized or closed sibling can change an ordinal.
                    // Only move the actual surface the user last selected.
                    Request::Place(id, target, zone) if *id == instance && *target == key => {
                        self.aster_remember(&window, false);
                        let Some(workspace) = self.active_space_mut(&output) else {
                            return Reply::Unavailable;
                        };
                        workspace.aster_place(window, *zone);
                        return Reply::Moved(1);
                    }
                    Request::Restore(slots) => {
                        if let Some(slot) = slots.iter().find(|s| s.key == key)
                            && let Some(previous) = super::tools::Before::from(workspace, &window)
                            && let Some(workspace) = self.active_space_mut(&output)
                        {
                            before.push(previous);
                            workspace.aster_rect(window, slot.rect, area, Anchor::Start);
                        }
                    }
                    _ => {}
                }
            }
        }
        if matches!(request, Request::Inventory) {
            Reply::Windows(result)
        } else {
            let count = before.len();
            self.aster_tools.save(before);
            Reply::Moved(count)
        }
    }
}

/// A preset is a starting size. Keep edge identity for keyboard navigation
/// and the pre-snap floating size for dragging away, separately from any
/// rectangle the user chose by resizing the snapped window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snap {
    Preset(TiledCorners, Option<Region>),
    Custom(Region),
}

impl From<TiledCorners> for Snap {
    fn from(corner: TiledCorners) -> Self {
        Self::Preset(corner, None)
    }
}

impl Snap {
    // A freeform rectangle has no directional edge. Pressing an arrow
    // after dropping into a zone starts the ordinary snap sequence.
    pub(in crate::shell) fn corner(self) -> Option<TiledCorners> {
        match self {
            Self::Preset(corner, _) => Some(corner),
            Self::Custom(_) => None,
        }
    }

    pub(super) fn adjusted(self) -> Option<Region> {
        match self {
            Self::Preset(_, rect) => rect,
            Self::Custom(rect) => Some(rect),
        }
    }

    pub(super) fn saved_zone(self) -> Zone {
        use TiledCorners::*;
        match self.corner() {
            Some(Left) => Zone::Left,
            Some(Right) => Zone::Right,
            Some(Top) => Zone::Top,
            Some(Bottom) => Zone::Bottom,
            Some(TopLeft) => Zone::TopLeft,
            Some(TopRight) => Zone::TopRight,
            Some(BottomLeft) => Zone::BottomLeft,
            Some(BottomRight) => Zone::BottomRight,
            None => Zone::Center,
        }
    }

    fn restored(zone: Zone, rect: Region, adjusted: bool) -> Option<Self> {
        match corners(zone) {
            Some(corner) => Some(Self::Preset(corner, adjusted.then_some(rect))),
            None => adjusted.then_some(Self::Custom(rect)),
        }
    }

    pub(in crate::shell) fn record_resize(
        &mut self,
        area: Rectangle<i32, Logical>,
        actual: Rectangle<i32, Local>,
    ) {
        if area.size.w < 1 || area.size.h < 1 || actual.size.w < 1 || actual.size.h < 1 {
            return;
        }
        let (x, w) = encode(actual.loc.x - area.loc.x, actual.size.w, area.size.w);
        let (y, h) = encode(actual.loc.y - area.loc.y, actual.size.h, area.size.h);
        let rect = [x, y, w, h];
        match self {
            Self::Preset(_, adjusted) => *adjusted = Some(rect),
            Self::Custom(area) => *area = rect,
        }
    }

    pub(in crate::shell) fn geometry(
        self,
        window: &CosmicMapped,
        area: Rectangle<i32, Logical>,
        gaps: (i32, i32),
    ) -> Rectangle<i32, Local> {
        let (corner, adjusted) = match self {
            Self::Custom(rect) => {
                if area.size.w <= 0 || area.size.h <= 0 {
                    // An output may lose its usable area while being removed.
                    return Rectangle::new((0, 0).into(), (1, 1).into());
                }
                return fitted(window, rect, area, Anchor::Start, Anchor::Start);
            }
            Self::Preset(corner, adjusted) => (corner, adjusted),
        };
        let preset = corner.relative_geometry(area, gaps);
        if area.size.w < 1 || area.size.h < 1 {
            return preset;
        }
        let rect = adjusted.unwrap_or_else(|| {
            let (x, w) = encode(preset.loc.x - area.loc.x, preset.size.w, area.size.w);
            let (y, h) = encode(preset.loc.y - area.loc.y, preset.size.h, area.size.h);
            [x, y, w, h]
        });
        use TiledCorners::*;
        let horizontal = match corner {
            Right | TopRight | BottomRight => Anchor::End,
            Top | Bottom if adjusted.is_none() => Anchor::Center,
            _ => Anchor::Start,
        };
        let vertical = match corner {
            Bottom | BottomRight | BottomLeft => Anchor::End,
            Left | Right if adjusted.is_none() => Anchor::Center,
            _ => Anchor::Start,
        };
        fitted(window, rect, area, horizontal, vertical)
    }
}

pub(super) fn fitted(
    window: &CosmicMapped,
    rect: [i32; 4],
    area: Rectangle<i32, Logical>,
    horizontal: Anchor,
    vertical: Anchor,
) -> Rectangle<i32, Local> {
    let min = window.min_size().unwrap_or_default();
    let max = window.max_size().unwrap_or_default();
    let (x, w) = fit(rect[0], rect[2], area.size.w, min.w, max.w, horizontal);
    let (y, h) = fit(rect[1], rect[3], area.size.h, min.h, max.h, vertical);
    Rectangle::new((area.loc.x + x, area.loc.y + y).into(), (w, h).into())
}

impl Workspace {
    pub(in crate::shell) fn aster_reopen(
        &mut self,
        window: CosmicMapped,
        rect: [i32; 4],
        snapped: Option<Zone>,
        adjusted: bool,
    ) -> Option<Size<i32, Logical>> {
        let area = layer_map_for_output(&self.output).non_exclusive_zone();
        if area.size.w < 1 || area.size.h < 1 {
            self.floating_layer.map(window, None);
            return None;
        }
        if let Some(snap) = snapped.and_then(|zone| Snap::restored(zone, rect, adjusted)) {
            return Some(
                self.floating_layer
                    .restore_snap(&window, snap)
                    .size
                    .as_logical(),
            );
        }
        Some(self.aster_rect(window, rect, area, Anchor::Start))
    }

    pub(in crate::shell) fn aster_place(&mut self, window: CosmicMapped, zone: Zone) {
        let area = layer_map_for_output(&self.output).non_exclusive_zone();
        if area.size.w < 1 || area.size.h < 1 {
            if self.floating_layer.element_geometry(&window).is_none() {
                self.floating_layer.map(window, None);
            }
            return;
        }
        if let Some(corner) = corners(zone) {
            if window.floating_tiled.lock().unwrap().is_none() {
                *window.last_geometry.lock().unwrap() =
                    self.floating_layer.element_geometry(&window);
            }
            self.floating_layer.restore_snap(&window, corner.into());
        } else {
            self.aster_rect(window, [1500, 1500, 7000, 7000], area, Anchor::Center);
        }
    }

    pub(super) fn aster_rect(
        &mut self,
        window: CosmicMapped,
        rect: [i32; 4],
        area: Rectangle<i32, Logical>,
        anchor: Anchor,
    ) -> Size<i32, Logical> {
        let geo = fitted(&window, rect, area, anchor, anchor);
        let old = self.floating_layer.element_geometry(&window);
        *window.floating_tiled.lock().unwrap() = None;
        *window.last_geometry.lock().unwrap() = None;
        window.moved_since_mapped.store(true, Ordering::SeqCst);
        self.floating_layer
            .map_internal(window, Some(geo.loc), Some(geo.size.as_logical()), old);
        geo.size.as_logical()
    }
}

fn corners(zone: Zone) -> Option<TiledCorners> {
    Some(match zone {
        Zone::Center => return None,
        Zone::Left => TiledCorners::Left,
        Zone::Right => TiledCorners::Right,
        Zone::Top => TiledCorners::Top,
        Zone::Bottom => TiledCorners::Bottom,
        Zone::TopLeft => TiledCorners::TopLeft,
        Zone::TopRight => TiledCorners::TopRight,
        Zone::BottomLeft => TiledCorners::BottomLeft,
        Zone::BottomRight => TiledCorners::BottomRight,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_custom_zone_has_no_directional_history_after_resize_or_reopen() {
        let mut snap = Snap::Custom([7500, 0, 2500, UNIT]);
        assert_eq!(snap.corner(), None);
        snap.record_resize(
            Rectangle::new((0, 0).into(), (3440, 1380).into()),
            Rectangle::new((2846, 0).into(), (594, 1380).into()),
        );
        let adjusted = snap.adjusted().unwrap();
        assert_ne!(adjusted[2], 2500);
        let reopened = Snap::restored(snap.saved_zone(), adjusted, true).unwrap();
        assert_eq!(snap, reopened);
        assert_eq!(reopened.corner(), None);
        let side = Snap::restored(Zone::Right, adjusted, true).unwrap();
        assert_eq!(side.corner(), Some(TiledCorners::Right));
        assert_eq!(side.saved_zone(), Zone::Right);
        assert_eq!(side.adjusted(), Some(adjusted));
        assert_eq!(Snap::restored(Zone::Center, adjusted, false), None);
    }
}
