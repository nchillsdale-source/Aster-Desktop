// SPDX-License-Identifier: GPL-3.0-only
//! Aster window effects. Only render geometry changes during a transition.
//! Clients receive a single configure for the final size, so neither pointer
//! targeting nor app layout depends on the compositor's animation frame rate.
use crate::{
    shell::aster::effects::{self, Maximize, TaskStyle},
    utils::{prelude::Local, tween::EaseRectangle},
};
use keyframe::CanTween;
use smithay::utils::Rectangle;
use std::time::{Duration, Instant};

type Rect = Rectangle<i32, Local>;

pub(in crate::shell) fn task_duration(restoring: bool) -> Duration {
    if crate::shell::aster::project_windows::switching() {
        return Duration::ZERO;
    }
    let prefs = effects::current();
    if prefs.task_style(restoring) == TaskStyle::Off {
        Duration::ZERO
    } else {
        Duration::from_millis(prefs.duration_ms.into())
    }
}

pub(in crate::shell) fn maximize_duration() -> Duration {
    if crate::shell::aster::project_windows::switching() {
        return Duration::ZERO;
    }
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

/// The caller supplies visibility in [0,1], increasing on restore. The
/// task icon is a render target only and never changes the client size.
pub(in crate::shell) fn task(
    window: Rect,
    icon: Rect,
    visible: f64,
    restoring: bool,
) -> (Rect, f32) {
    task_with(
        effects::current().task_style(restoring),
        window,
        icon,
        visible,
        restoring,
    )
}

fn task_with(
    style: TaskStyle,
    window: Rect,
    icon: Rect,
    visible: f64,
    restoring: bool,
) -> (Rect, f32) {
    let frame = style.sample(visible);
    let hidden = match style {
        TaskStyle::Off => return (window, if restoring { 1. } else { 0. }),
        TaskStyle::Fade => return (window, frame.alpha as f32),
        TaskStyle::Slide => {
            let distance = (window.size.h / 4).clamp(16, 96);
            let top = icon.loc.y.saturating_add(icon.size.h / 2)
                < window.loc.y.saturating_add(window.size.h / 2);
            let mut hidden = window;
            hidden.loc.y = window
                .loc
                .y
                .saturating_add(if top { -distance } else { distance });
            hidden
        }
        TaskStyle::Zoom | TaskStyle::Spring => {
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
            hidden
        }
    };
    let (x, w) = frame.axis((hidden.loc.x, hidden.size.w), (window.loc.x, window.size.w));
    let (y, h) = frame.axis((hidden.loc.y, hidden.size.h), (window.loc.y, window.size.h));
    (Rect::new((x, y).into(), (w, h).into()), frame.alpha as f32)
}

pub(in crate::shell) fn maximize(from: Rect, to: Rect, t: f64) -> (Rect, f32) {
    maximize_with(effects::current().maximize, from, to, t)
}

fn maximize_with(style: Maximize, from: Rect, to: Rect, t: f64) -> (Rect, f32) {
    match style {
        Maximize::Off => (to, 1.),
        Maximize::Zoom => (tween(from, to, effects::ease(t)), 1.),
        Maximize::Spring => {
            let progress =
                effects::resize_spring(t, (from.size.w, from.size.h), (to.size.w, to.size.h));
            (tween(from, to, progress), 1.)
        }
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
        assert_eq!(task_with(TaskStyle::Off, w, icon, 0.4, false), (w, 0.));
        assert_eq!(task_with(TaskStyle::Off, w, icon, 0.4, true), (w, 1.));
        assert_eq!(maximize_with(Maximize::Off, icon, w, 0.1), (w, 1.));
    }

    #[test]
    fn task_frames_follow_the_selected_direction_and_land_exactly() {
        use effects::{Effects, Minimize};
        let w = Rect::new((30, 20).into(), (640, 480).into());
        let icon = Rect::new((400, 830).into(), (40, 40).into());
        let prefs = Effects {
            minimize: Minimize::Fade,
            maximize: Maximize::Spring,
            ..Effects::default()
        };
        let sample = |t, restoring| task_with(prefs.task_style(restoring), w, icon, t, restoring);
        assert_eq!(sample(0.5, false), (w, 0.5));
        assert_eq!(sample(0., false), (w, 0.));
        assert!(sample(0.5, true).0.size.w > w.size.w);
        assert!(sample(0.75, true).0.size.w < w.size.w);
        assert_eq!(sample(0.75, true).1, 1.);
        for style in [TaskStyle::Zoom, TaskStyle::Fade, TaskStyle::Spring] {
            assert_eq!(task_with(style, w, icon, 1., true), (w, 1.));
        }
        let slide = task_with(TaskStyle::Slide, w, icon, 0.5, false).0;
        assert_eq!(slide.size, w.size);
        assert!(slide.loc.y > w.loc.y);
        let zoom = task_with(TaskStyle::Zoom, w, icon, 0.5, true).0;
        assert_eq!(zoom.size.w * 3, zoom.size.h * 4);
        assert!(zoom.size.w < w.size.w && zoom.size.w > icon.size.w);
    }

    #[test]
    fn slide_tracks_both_panel_edges_and_limits_travel() {
        for (height, distance) in [(36, 16), (256, 64), (1024, 96)] {
            let window = Rect::new((40, 300).into(), (640, height).into());
            for (edge, sign) in [(0, -1), (1560, 1)] {
                let icon = Rect::new((500, edge).into(), (40, 40).into());
                let hidden = task_with(TaskStyle::Slide, window, icon, 0., false).0;
                assert_eq!(hidden.loc.y, window.loc.y + sign * distance);
                let halfway = task_with(TaskStyle::Slide, window, icon, 0.5, false).0;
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
