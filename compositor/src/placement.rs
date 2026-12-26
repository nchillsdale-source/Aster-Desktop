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
use smithay::{
    desktop::layer_map_for_output,
    utils::{Logical, Rectangle},
};
use std::sync::atomic::{AtomicU64, Ordering};

struct Sequence(u64);

fn sequence(window: &CosmicSurface) -> u64 {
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
            _ => {}
        }
        let mut result = vec![];
        let mut count = 0;
        // A window can only be moved within its own visible output. Never
        // pull a hidden project, dialog or minimized app into view.
        let outputs = self.outputs().cloned().collect::<Vec<_>>();
        for output in outputs {
            let Some(workspace) = self.active_space_mut(&output) else {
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
                if usize::from(key.ordinal) >= MAX_WINDOWS {
                    continue;
                }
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
                        workspace.aster_place(window, *zone);
                        return Reply::Moved(1);
                    }
                    Request::Restore(slots) => {
                        if let Some(slot) = slots.iter().find(|s| s.key == key) {
                            workspace.aster_rect(window, slot.rect, area, Target::Saved);
                            count += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
        if matches!(request, Request::Inventory) {
            Reply::Windows(result)
        } else {
            Reply::Moved(count)
        }
    }
}

enum Target {
    Saved,
    Center,
    Tile(TiledCorners),
}

impl Workspace {
    pub(in crate::shell) fn aster_place(&mut self, window: CosmicMapped, zone: Zone) {
        let area = layer_map_for_output(&self.output).non_exclusive_zone();
        if area.size.w < 1 || area.size.h < 1 {
            if self.floating_layer.element_geometry(&window).is_none() {
                self.floating_layer.map(window, None);
            }
            return;
        }
        let corners = match zone {
            Zone::Center => {
                return self.aster_rect(window, [1500, 1500, 7000, 7000], area, Target::Center);
            }
            Zone::Left => TiledCorners::Left,
            Zone::Right => TiledCorners::Right,
            Zone::Top => TiledCorners::Top,
            Zone::Bottom => TiledCorners::Bottom,
            Zone::TopLeft => TiledCorners::TopLeft,
            Zone::TopRight => TiledCorners::TopRight,
            Zone::BottomLeft => TiledCorners::BottomLeft,
            Zone::BottomRight => TiledCorners::BottomRight,
        };
        let target = self.floating_layer.snapped_geometry(&corners);
        let (x, w) = encode(target.loc.x - area.loc.x, target.size.w, area.size.w);
        let (y, h) = encode(target.loc.y - area.loc.y, target.size.h, area.size.h);
        self.aster_rect(window, [x, y, w, h], area, Target::Tile(corners));
    }

    fn aster_rect(
        &mut self,
        window: CosmicMapped,
        rect: [i32; 4],
        area: Rectangle<i32, Logical>,
        target: Target,
    ) {
        let min = window.min_size().unwrap_or_default();
        let max = window.max_size().unwrap_or_default();
        let (zone, horizontal, vertical) = match target {
            Target::Saved => (None, Anchor::Start, Anchor::Start),
            Target::Center => (None, Anchor::Center, Anchor::Center),
            Target::Tile(side) => {
                use TiledCorners::*;
                let horizontal = match side {
                    Right | TopRight | BottomRight => Anchor::End,
                    Top | Bottom => Anchor::Center,
                    _ => Anchor::Start,
                };
                let vertical = match side {
                    Bottom | BottomRight | BottomLeft => Anchor::End,
                    Left | Right => Anchor::Center,
                    _ => Anchor::Start,
                };
                (Some(side), horizontal, vertical)
            }
        };
        let (x, w) = fit(rect[0], rect[2], area.size.w, min.w, max.w, horizontal);
        let (y, h) = fit(rect[1], rect[3], area.size.h, min.h, max.h, vertical);
        let old = self.floating_layer.element_geometry(&window);
        let previous = std::mem::replace(&mut *window.floating_tiled.lock().unwrap(), zone);
        if previous.is_none() && zone.is_some() {
            *window.last_geometry.lock().unwrap() = old;
        } else if zone.is_none() {
            *window.last_geometry.lock().unwrap() = None;
        }
        window.moved_since_mapped.store(true, Ordering::SeqCst);
        self.floating_layer.map_internal(
            window,
            Some((area.loc.x + x, area.loc.y + y).into()),
            Some((w, h).into()),
            old,
        );
    }
}
