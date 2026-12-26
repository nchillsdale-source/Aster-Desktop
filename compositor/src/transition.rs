// SPDX-License-Identifier: GPL-3.0-only
//! Aster window effects. Only render geometry changes during a transition.
//! Clients receive a single configure for the final size, so neither pointer
//! targeting nor app layout depends on the compositor's animation frame rate.
use crate::{
    shell::aster::effects::{self, Maximize, Minimize},
    utils::{prelude::Local, tween::EaseRectangle},
};
use keyframe::CanTween;
use smithay::utils::Rectangle;
use std::time::{Duration, Instant};

type Rect = Rectangle<i32, Local>;

pub(in crate::shell) fn minimize_duration() -> Duration {
    let prefs = effects::current();
    if prefs.minimize == Minimize::Off {
        Duration::ZERO
    } else {
        Duration::from_millis(prefs.duration_ms.into())
    }
}

pub(in crate::shell) fn maximize_duration() -> Duration {
    let prefs = effects::current();
    if prefs.maximize == Maximize::Off {
        Duration::ZERO
    } else {
        Duration::from_millis(prefs.duration_ms.into())
    }
}

/// A disabled effect or an expired frame always resolves to its endpoint.
/// This also handles a live Reduce Motion change during an animation.
pub(in crate::shell) fn progress(start: Instant, duration: Duration) -> f64 {
    if duration.is_zero() {
        1.0
    } else {
        (start.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.0)
    }
}

fn tween(a: Rect, b: Rect, fraction: f64) -> Rect {
    // CanTween allows the small spring overshoot. Very narrow restored
    // windows still need positive dimensions for the renderer's scale.
    let mut rect = EaseRectangle::ease(EaseRectangle(a), EaseRectangle(b), fraction).0;
    rect.size.w = rect.size.w.max(1);
    rect.size.h = rect.size.h.max(1);
    rect
}

/// The tiling queue has already eased its timestamps. Pass a visibility in
/// [0,1] here, reversing it for minimize, so the two directions trace the
/// same path. The icon is a destination only, never a new client size.
pub(in crate::shell) fn minimize(
    window: Rect,
    icon: Rect,
    visible: f64,
    restoring: bool,
) -> (Rect, f32) {
    minimize_with(
        effects::current().minimize,
        window,
        icon,
        visible,
        restoring,
    )
}

fn minimize_with(
    style: Minimize,
    window: Rect,
    icon: Rect,
    visible: f64,
    restoring: bool,
) -> (Rect, f32) {
    let visible = visible.clamp(0., 1.);
    match style {
        Minimize::Off => (window, if restoring { 1. } else { 0. }),
        Minimize::Fade => (window, visible as f32),
        Minimize::Slide => {
            // Move toward the task icon (or the panel edge fallback).
            // Limit travel on tall displays. The reverse uses the same path.
            let distance = (window.size.h / 4).clamp(16, 96);
            let top = icon.loc.y.saturating_add(icon.size.h / 2)
                < window.loc.y.saturating_add(window.size.h / 2);
            let mut hidden = window;
            hidden.loc.y = window
                .loc
                .y
                .saturating_add(if top { -distance } else { distance });
            (tween(hidden, window, visible), visible as f32)
        }
        Minimize::Zoom => {
            // Keep the window's aspect ratio even for a square Dock icon.
            let scale = (icon.size.w.max(1) as f64 / window.size.w.max(1) as f64)
                .min(icon.size.h.max(1) as f64 / window.size.h.max(1) as f64)
                .min(1.);
            let mut hidden = icon;
            hidden.size = (window.size.to_f64() * scale).to_i32_round();
            hidden.loc += (
                (icon.size.w - hidden.size.w) / 2,
                (icon.size.h - hidden.size.h) / 2,
            )
                .into();
            (
                tween(hidden, window, visible),
                (visible * 2.).min(1.) as f32,
            )
        }
    }
}

pub(in crate::shell) fn maximize(from: Rect, to: Rect, t: f64) -> (Rect, f32) {
    maximize_with(effects::current().maximize, from, to, t)
}

fn maximize_with(style: Maximize, from: Rect, to: Rect, t: f64) -> (Rect, f32) {
    match style {
        Maximize::Off => (to, 1.),
        Maximize::Zoom => (tween(from, to, effects::ease(t)), 1.),
        Maximize::Spring => (tween(from, to, effects::spring_ease(t)), 1.),
        // A single live buffer at the destination avoids snapshots of
        // private window contents and never leaves the window invisible.
        Maximize::Fade => (to, (0.25 + 0.75 * effects::ease(t)) as f32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instant_and_expired_transitions_always_finish() {
        assert_eq!(progress(Instant::now(), Duration::ZERO), 1.);
        assert_eq!(
            progress(
                Instant::now() - Duration::from_secs(1),
                Duration::from_millis(80)
            ),
            1.
        );
        let w = Rect::new((30, 20).into(), (640, 480).into());
        let icon = Rect::new((400, 830).into(), (40, 40).into());
        assert_eq!(minimize_with(Minimize::Off, w, icon, 0.4, false), (w, 0.));
        assert_eq!(minimize_with(Minimize::Off, w, icon, 0.4, true), (w, 1.));
        assert_eq!(maximize_with(Maximize::Off, icon, w, 0.1), (w, 1.));
    }

    #[test]
    fn minimized_frames_follow_the_selected_path_and_reverse_cleanly() {
        let w = Rect::new((30, 20).into(), (640, 480).into());
        let icon = Rect::new((400, 830).into(), (40, 40).into());
        for style in [Minimize::Zoom, Minimize::Fade, Minimize::Slide] {
            assert_eq!(minimize_with(style, w, icon, 1., true), (w, 1.));
            assert_eq!(minimize_with(style, w, icon, 0., false).1, 0.);
            assert_eq!(
                minimize_with(style, w, icon, 0.3, false),
                minimize_with(style, w, icon, 0.3, true)
            );
        }
        assert_eq!(minimize_with(Minimize::Fade, w, icon, 0.5, true), (w, 0.5));
        let slide = minimize_with(Minimize::Slide, w, icon, 0.5, false).0;
        assert_eq!(slide.size, w.size);
        assert!(slide.loc.y > w.loc.y);
        let zoom = minimize_with(Minimize::Zoom, w, icon, 0.5, true).0;
        assert_eq!(zoom.size.w * 3, zoom.size.h * 4);
        assert!(zoom.size.w < w.size.w && zoom.size.w > icon.size.w);
    }

    #[test]
    fn slide_tracks_both_panel_edges_and_limits_travel() {
        for (height, distance) in [(36, 16), (256, 64), (1024, 96)] {
            let window = Rect::new((40, 300).into(), (640, height).into());
            for (edge, sign) in [(0, -1), (1560, 1)] {
                let icon = Rect::new((500, edge).into(), (40, 40).into());
                let hidden = minimize_with(Minimize::Slide, window, icon, 0., false).0;
                assert_eq!(hidden.loc.y, window.loc.y + sign * distance);
                let halfway = minimize_with(Minimize::Slide, window, icon, 0.5, true).0;
                assert_eq!(halfway.loc.y, window.loc.y + sign * distance / 2);
                assert_eq!(halfway.size, window.size);
                assert_eq!(halfway.loc.x, window.loc.x);
            }
        }
    }

    #[test]
    fn maximize_modes_end_exactly_at_the_requested_geometry() {
        let tiny = Rect::new((5, 5).into(), (1, 1).into());
        let screen = Rect::new((0, 0).into(), (3840, 2160).into());
        for style in [Maximize::Zoom, Maximize::Fade, Maximize::Spring] {
            assert_eq!(maximize_with(style, tiny, screen, 1.), (screen, 1.));
            assert_eq!(maximize_with(style, screen, tiny, 1.), (tiny, 1.));
        }
        for i in 0..=100 {
            let (g, _) = maximize_with(Maximize::Spring, screen, tiny, f64::from(i) / 100.);
            assert!(g.size.w > 0 && g.size.h > 0);
        }
    }
}
