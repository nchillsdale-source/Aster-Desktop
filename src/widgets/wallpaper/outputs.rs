//! The default belongs to the workspace, overrides belong to connector
//! names, and GTK surfaces belong to a topology. None of those lifetimes
//! match. Keep the three separate so moving the panel never moves a choice.
use super::{daylight, Picture, Preferences, Source, State, Wallpaper, Workspace};
use crate::{accessibility, landscape, nested, session, svg::Player};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) fn valid(port: &str) -> bool {
    !port.is_empty() && port.len() <= 128 && crate::text::external_label(port, 128) == port
}

pub(super) struct Screen {
    pub(super) port: Option<String>,
    pub(super) canvas: gtk::Overlay,
    primary: bool,
    paused: Cell<bool>,
    layer: RefCell<Option<Layer>>,
}

enum Layer {
    Still(landscape::Backdrop),
    Dynamic(Rc<daylight::Cycle>),
    Svg(Rc<Player>),
}

impl Screen {
    fn mount(&self, picture: &Picture, fallback: Wallpaper) {
        let prefs = picture.prefs.borrow().clone();
        let layer = if session::recovery() {
            Layer::Still(landscape::wallpaper(Wallpaper::Plain))
        } else if let Some(scene) = prefs.source.dynamic() {
            Layer::Dynamic(daylight::Cycle::new(
                scene,
                prefs.daylight,
                self.paused.get() || accessibility::reduce_motion(),
            ))
        } else if let Some(player) = picture.player.borrow().clone() {
            if self.primary || picture.port.is_some() {
                Layer::Svg(player)
            } else {
                // Inheriting the default on an extra output stays economical.
                // Selecting an animation explicitly gives it its own player.
                Layer::Still(player.snapshot(prefs.playback.fit))
            }
        } else {
            // Show a lightweight gradient while preparing a restored SVG.
            let style = if prefs.source == Source::Still {
                prefs.still.unwrap_or(fallback)
            } else {
                Wallpaper::Plain
            };
            Layer::Still(landscape::wallpaper(style))
        };
        let view: gtk::Widget = match &layer {
            Layer::Still(still) => still.view.clone().upcast(),
            Layer::Dynamic(cycle) => cycle.view.clone().upcast(),
            Layer::Svg(player) => player.view.clone().upcast(),
        };
        self.layer.replace(Some(layer));
        if let Some(old) = self.canvas.child() {
            if old == view {
                return;
            }
            self.canvas.remove(&old);
        }
        // The panel may have moved onto an existing animated output.
        if let Some(parent) = view
            .parent()
            .and_then(|w| w.downcast::<gtk::Container>().ok())
        {
            parent.remove(&view);
        }
        self.canvas.add(&view);
        view.show();
    }
}

impl State {
    pub(super) fn selected(&self, screen: &Screen) -> Rc<Picture> {
        screen
            .port
            .as_ref()
            .and_then(|port| self.displays.borrow().get(port).cloned())
            .filter(|picture| !picture.prefs.borrow().inherited)
            .unwrap_or_else(|| self.shared.clone())
    }

    pub(super) fn primary(&self) -> Rc<Picture> {
        self.screens
            .borrow()
            .first()
            .map(|screen| self.selected(screen))
            .unwrap_or_else(|| self.shared.clone())
    }

    /// A chooser can target a connected display before it overrides the
    /// default. Only a consumer needs a loaded renderer, including an
    /// inherited static snapshot on a secondary screen.
    pub(super) fn consumer(&self, picture: &Rc<Picture>) -> Option<Rc<Screen>> {
        self.screens
            .borrow()
            .iter()
            .find(|screen| Rc::ptr_eq(&self.selected(screen), picture))
            .cloned()
    }

    fn release_default(&self) {
        if self.consumer(&self.shared).is_none() {
            self.shared.player.take();
        }
    }

    pub(super) fn playback(&self, picture: &Rc<Picture>) -> super::Playback {
        let mut playback = picture.prefs.borrow().playback;
        playback.paused |= accessibility::reduce_motion()
            || self.consumer(picture).is_none_or(|screen| {
                screen.paused.get() || (!screen.primary && picture.port.is_none())
            });
        playback
    }

    /// The default SVG's actual player is mounted only on the primary.
    /// Secondary displays inheriting its snapshot don't affect its pause.
    pub(super) fn screen(&self, picture: &Picture) -> Option<Rc<Screen>> {
        self.screens
            .borrow()
            .iter()
            .find(|screen| match &picture.port {
                None => screen.primary,
                Some(port) => screen.port.as_ref() == Some(port),
            })
            .cloned()
    }

    pub(super) fn sync_motion(&self) {
        let reduced = accessibility::reduce_motion();
        for screen in self.screens.borrow().clone() {
            let paused = screen.paused.get() || reduced;
            match screen.layer.borrow().as_ref() {
                Some(Layer::Dynamic(cycle)) => cycle.pause(paused),
                Some(Layer::Svg(player)) => {
                    let mut playback = self.selected(&screen).prefs.borrow().playback;
                    playback.paused |= paused;
                    player.configure(playback);
                }
                _ => {}
            }
        }
    }

    pub(super) fn update_daylight(&self, picture: &Rc<Picture>) {
        let options = picture.prefs.borrow().daylight;
        for screen in self.screens.borrow().clone() {
            if Rc::ptr_eq(picture, &self.selected(&screen)) {
                if let Some(Layer::Dynamic(cycle)) = screen.layer.borrow().as_ref() {
                    cycle.set(options);
                }
            }
        }
    }
}

impl super::super::Board {
    /// A transition can reuse the active SVG's pixels without reading back
    /// GPU textures. Only return a player mounted on this exact canvas.
    pub(crate) fn wallpaper_player(&self, canvas: &gtk::Overlay) -> Option<Rc<Player>> {
        let child = canvas.child()?;
        let active = self.active.borrow();
        let screens = active.wall.screens.borrow();
        let screen = screens.iter().find(|s| s.canvas == *canvas)?;
        let player = active.wall.selected(screen).player.borrow().clone();
        player.filter(|p| p.view.upcast_ref::<gtk::Widget>() == &child)
    }

    pub(crate) fn wallpaper_pending(&self, canvas: &gtk::Overlay) -> bool {
        if session::recovery() {
            return false;
        }
        let active = self.active.borrow();
        let screens = active.wall.screens.borrow();
        let Some(screen) = screens.iter().find(|s| s.canvas == *canvas) else {
            return false;
        };
        let picture = active.wall.selected(screen);
        if picture.prefs.borrow().source.svg() && picture.player.borrow().is_none() {
            return true;
        }
        let pending = match screen.layer.borrow().as_ref() {
            Some(Layer::Dynamic(cycle)) => cycle.pending(),
            Some(Layer::Still(still)) => still.pending(),
            _ => false,
        };
        pending
    }

    pub(crate) fn refresh_outputs(&self, redraw: bool) {
        self.active.borrow().bind_outputs(
            nested::current_connector(),
            nested::wallpaper_canvases(),
            redraw,
        );
        self.update_coverage();
    }

    /// A fullscreen game on one monitor must not freeze the other one.
    /// Maximized windows can still expose the background around their edges.
    pub(crate) fn update_coverage(&self) {
        let active = self.active.borrow().clone();
        let windows = self.windows.get().and_then(std::rc::Weak::upgrade);
        let gaming = self.gaming.get();
        for screen in active.wall.screens.borrow().clone() {
            let covered = (screen.port.is_some() || !session::standalone())
                && windows.as_ref().is_some_and(|windows| {
                    windows.covers(screen.port.as_deref(), |task, _| {
                        task.fullscreen && !task.minimized
                    })
                });
            screen.paused.set(covered || gaming);
            if screen.primary {
                active.set_coverage(covered, gaming);
            }
        }
        active.wall.sync_motion();
    }

    pub(crate) fn apply_motion_preference(&self) {
        let active = self.active.borrow().clone();
        active.wall.sync_motion();
        active.wall.changed();
        active.wall.editors.notify();
    }
}

impl Workspace {
    /// Reconcile by (name, canvas), never by monitor index. Any number of
    /// unnamed outputs can inherit the default without sharing an override.
    pub(super) fn bind_outputs(
        self: &Rc<Self>,
        primary: Option<String>,
        extras: Vec<(Option<String>, gtk::Overlay)>,
        redraw: bool,
    ) {
        let old = self.wall.screens.take();
        let mut screens = Vec::new();
        let mut updates = Vec::new();
        let mut changed = false;
        // Repeated connector IDs cannot identify either monitor, even
        // the primary. Apply no override until the ID is unambiguous.
        let mut counts = std::collections::BTreeMap::new();
        for name in primary
            .iter()
            .chain(extras.iter().filter_map(|(port, _)| port.as_ref()))
        {
            *counts.entry(name.clone()).or_insert(0usize) += 1;
        }
        for (i, (port, canvas)) in std::iter::once((primary, self.canvas.clone()))
            .chain(extras)
            .enumerate()
        {
            let primary = i == 0;
            let port = port.filter(|name| valid(name) && counts[name] == 1);
            if let Some(name) = &port {
                self.wall
                    .displays
                    .borrow_mut()
                    .entry(name.clone())
                    .or_insert_with(|| {
                        Rc::new(Picture::new(
                            name.clone(),
                            Preferences {
                                inherited: true,
                                ..Default::default()
                            },
                        ))
                    });
            }
            if let Some(screen) = old
                .iter()
                .find(|s| s.primary == primary && s.port == port && s.canvas == canvas)
            {
                screens.push(screen.clone());
                if redraw && !primary && self.wall.selected(screen).port.is_none() {
                    updates.push(screen.clone());
                }
            } else {
                changed = true;
                let screen = Rc::new(Screen {
                    port,
                    canvas,
                    primary,
                    paused: Cell::new(false),
                    layer: RefCell::default(),
                });
                screens.push(screen.clone());
                updates.push(screen);
            }
        }
        changed |= old.len() != screens.len();
        self.wall.screens.replace(screens);
        drop(old);
        for picture in self.wall.displays.borrow().values() {
            if self.wall.screen(picture).is_none() {
                // Keep the selection on disk, release the renderer immediately.
                picture.player.take();
            }
        }
        let fallback = self.desktop.borrow().wallpaper;
        let mut restore = vec![self.wall.shared.clone()];
        for screen in updates {
            let picture = self.wall.selected(&screen);
            screen.mount(&picture, fallback);
            if picture.port.is_some() {
                restore.push(picture);
            }
        }
        self.wall.release_default();
        for picture in restore {
            if !session::recovery()
                && self.wall.consumer(&picture).is_some()
                && picture.prefs.borrow().source.svg()
                && picture.player.borrow().is_none()
            {
                // A restored display may not have its final resolution yet.
                // A topology change before idle can make this load unnecessary.
                glib::idle_add_local_once(
                    glib::clone!(@weak self as board, @weak picture => move || {
                        board.restore_visible_svg(&picture);
                    }),
                );
            }
        }
        if changed {
            self.wall.changed();
            self.wall.editors.notify();
        }
    }

    pub(super) fn restore_visible_svg(self: &Rc<Self>, picture: &Rc<Picture>) {
        let source = picture.prefs.borrow().source;
        if source.svg()
            && !session::recovery()
            && picture.player.borrow().is_none()
            && self.wall.consumer(picture).is_some()
        {
            self.load_svg(picture, source, None, || {});
        }
    }

    /// Change only the main child of each affected overlay. Widgets and
    /// running workspace transitions live on separate overlay children.
    pub(super) fn mount(&self, picture: &Rc<Picture>) {
        let fallback = self.desktop.borrow().wallpaper;
        for screen in self.wall.screens.borrow().clone() {
            let selected = self.wall.selected(&screen);
            let reset = picture.port.is_some() && picture.port == screen.port;
            if reset || Rc::ptr_eq(picture, &selected) {
                screen.mount(&selected, fallback);
            }
        }
        self.wall.release_default();
        self.wall.sync_motion();
    }
}
