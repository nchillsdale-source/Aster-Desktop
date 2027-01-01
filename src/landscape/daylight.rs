//! Local-time landscape scenes. The renderer gets an immutable sample of
//! the clock. It never queries a location, contacts a service or opens a file.
//! One cached scene per visible display, with no frame-rate animation loop.
mod paint;

use super::{Landscape, Renderer};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Daybreak,
    Breakwater,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    #[default]
    Local,
    Sunrise,
    Day,
    Sunset,
    Night,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weather {
    #[default]
    Changing,
    Clear,
    Fog,
    Rain,
    Snow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Controls {
    pub light: Light,
    pub weather: Weather,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    scene: Scene,
    minute: u16,
    weather: Weather,
}

impl Controls {
    fn automatic(self) -> bool {
        self.light == Light::Local || self.weather == Weather::Changing
    }

    fn at(self, scene: Scene, day: u32, minute: u16) -> Frame {
        let time = match self.light {
            Light::Local => minute / 5 * 5,
            Light::Sunrise => 6 * 60 + 30,
            Light::Day => 12 * 60,
            Light::Sunset => 17 * 60 + 30,
            Light::Night => 0,
        };
        // Repeatable three-hour patterns keep the sky stable across resume
        // and workspace switches. Conditions here are illustrative.
        let weather = match self.weather {
            Weather::Changing => {
                let period = u32::from(minute / 180);
                match (day * 7 + period * 5) % 13 {
                    0..=2 => Weather::Fog,
                    3 | 4 => Weather::Rain,
                    5 if scene == Scene::Daybreak => Weather::Snow,
                    _ => Weather::Clear,
                }
            }
            choice => choice,
        };
        Frame {
            scene,
            minute: time,
            weather,
        }
    }

    fn now(self, scene: Scene) -> Frame {
        let Ok(clock) = glib::DateTime::now_local() else {
            return self.at(scene, 0, 720);
        };
        self.at(
            scene,
            clock.day_of_year() as u32,
            (clock.hour() * 60 + clock.minute()) as u16,
        )
    }
}

impl Frame {
    fn renderer(self) -> Renderer {
        Arc::new(move |(w, h)| paint::render(w, h, self).ok()?.take_data().ok())
    }
}

pub const PREVIEW_ASPECT: f64 = 144. / 344.;

pub struct Cycle {
    pub view: gtk::DrawingArea,
    cache: Rc<Landscape>,
    frame: Cell<Frame>,
    controls: Cell<Controls>,
    paused: Cell<bool>,
    timer: RefCell<Option<glib::SourceId>>,
}

impl Cycle {
    pub fn new(scene: Scene, controls: Controls, paused: bool) -> Rc<Self> {
        Self::build(scene, controls, paused, false)
    }

    /// Draw selected lighting and weather in the active tile. An unselected
    /// tile uses its signature light. No preview starts a clock of its own.
    pub fn preview(scene: Scene, controls: Option<Controls>) -> Rc<Self> {
        let light = match scene {
            Scene::Daybreak => Light::Sunrise,
            Scene::Breakwater => Light::Day,
        };
        Self::build(
            scene,
            controls.unwrap_or(Controls {
                light,
                weather: Weather::Clear,
            }),
            true,
            true,
        )
    }

    fn build(scene: Scene, controls: Controls, paused: bool, preview: bool) -> Rc<Self> {
        let frame = controls.now(scene);
        let view = gtk::DrawingArea::new();
        view.set_hexpand(true);
        view.set_vexpand(!preview);
        view.set_widget_name(if preview {
            "daylight-thumbnail"
        } else {
            "daylight-wallpaper"
        });
        let cache = Landscape::with_renderer(frame.renderer());
        cache.clone().attach(&view, preview);
        let cycle = Rc::new(Self {
            view,
            cache,
            frame: Cell::new(frame),
            controls: Cell::new(controls),
            paused: Cell::new(paused),
            timer: RefCell::default(),
        });
        cycle
            .view
            .connect_map(glib::clone!(@weak cycle => move |_| cycle.schedule()));
        cycle
            .view
            .connect_unmap(glib::clone!(@weak cycle => move |_| cycle.cancel()));
        cycle
    }

    pub(crate) fn pending(&self) -> bool {
        self.cache.image.borrow().is_none()
    }

    pub fn pause(self: &Rc<Self>, paused: bool) {
        if self.paused.replace(paused) != paused {
            self.schedule();
        }
    }

    pub fn set(self: &Rc<Self>, controls: Controls) {
        if self.controls.replace(controls) != controls {
            // A deliberate choice is still visible when motion is reduced.
            self.refresh();
            self.schedule();
        }
    }

    fn refresh(&self) {
        let frame = self.controls.get().now(self.frame.get().scene);
        if self.frame.replace(frame) != frame {
            self.cache.update(&self.view, frame.renderer());
        }
    }

    fn cancel(&self) {
        if let Some(id) = self.timer.take() {
            id.remove();
        }
    }

    fn schedule(self: &Rc<Self>) {
        self.cancel();
        if !self.controls.get().automatic() || self.paused.get() || !self.view.is_mapped() {
            return;
        }
        self.refresh();
        // Check the wall clock once per minute, including timezone changes
        // and jumps over a suspend. A new picture is needed at most every
        // five minutes during ordinary playback.
        let id = glib::timeout_add_seconds_local(
            60,
            glib::clone!(@weak self as cycle => @default-return glib::ControlFlow::Break, move || {
                cycle.refresh();
                glib::ControlFlow::Continue
            }),
        );
        self.timer.replace(Some(id));
    }
}

impl Drop for Cycle {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_phases_are_local_stable_and_deterministic() {
        let auto = Controls::default();
        let fixed = Controls {
            light: Light::Night,
            weather: Weather::Clear,
        };
        assert!(auto.automatic());
        assert!(!fixed.automatic());
        for scene in [Scene::Daybreak, Scene::Breakwater] {
            assert_eq!(auto.at(scene, 123, 6), auto.at(scene, 123, 9));
            assert_ne!(auto.at(scene, 123, 9), auto.at(scene, 123, 10));
            assert_eq!(fixed.at(scene, 2, 0), fixed.at(scene, 365, 1271));
            let weather = (0..8)
                .map(|n| auto.at(scene, 100, n * 180).weather)
                .collect::<Vec<_>>();
            assert!(weather.contains(&Weather::Clear));
            assert!(weather.contains(&Weather::Fog) || weather.contains(&Weather::Rain));
            assert!(!weather.contains(&Weather::Changing));
        }
    }

    #[test]
    fn daylight_changes_actual_pixels_and_preserves_resolution() {
        for scene in [Scene::Daybreak, Scene::Breakwater] {
            let preview = paint::render(688, 288, Controls::default().at(scene, 1, 720)).unwrap();
            assert_eq!((preview.width(), preview.height()), (688, 288));
            let pixels = |light, weather| {
                let frame = Controls { light, weather }.at(scene, 1, 0);
                paint::render(320, 140, frame)
                    .unwrap()
                    .take_data()
                    .unwrap()
                    .to_vec()
            };
            let noon = pixels(Light::Day, Weather::Clear);
            assert_eq!(noon, pixels(Light::Day, Weather::Clear));
            for lighting in [Light::Sunrise, Light::Sunset, Light::Night] {
                assert_ne!(noon, pixels(lighting, Weather::Clear));
            }
            for weather in [Weather::Fog, Weather::Rain, Weather::Snow] {
                assert_ne!(noon, pixels(Light::Day, weather));
            }
        }
    }
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn daylight_suspends_hidden_or_fixed_scenes_and_repaints_same_size() {
    use std::time::{Duration, Instant};
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    gtk::init().unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(930, 530);
    let cycle = Cycle::new(Scene::Daybreak, Controls::default(), false);
    assert!(cycle.timer.borrow().is_none());
    window.add(&cycle.view);
    window.show_all();
    assert!(cycle.timer.borrow().is_some());
    let wait = || {
        let deadline = Instant::now() + Duration::from_secs(6);
        while cycle.cache.size() != Some(crate::svg::canvas_size(&cycle.view)) {
            assert!(Instant::now() < deadline);
            gtk::main_iteration_do(false);
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    wait();
    let size = cycle.cache.size().unwrap();
    assert_eq!(size, crate::svg::canvas_size(&cycle.view));
    cycle.pause(true);
    assert!(cycle.timer.borrow().is_none());
    cycle.set(Controls {
        light: Light::Night,
        weather: Weather::Rain,
    });
    cycle.set(Controls {
        light: Light::Day,
        weather: Weather::Snow,
    });
    wait();
    assert_eq!(cycle.cache.size(), Some(size));
    assert_eq!(cycle.frame.get().weather, Weather::Snow);
    assert_eq!(cycle.cache.displayed.get(), cycle.cache.revision.get());
    cycle.pause(false);
    assert!(
        cycle.timer.borrow().is_none(),
        "fixed lighting and weather need no timer"
    );
    cycle.set(Controls::default());
    assert!(cycle.timer.borrow().is_some());
    window.hide();
    assert!(cycle.timer.borrow().is_none());
    window.show_all();
    assert!(cycle.timer.borrow().is_some());
    window.close();
}
