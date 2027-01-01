//! Settings and the widget gallery share one wallpaper editor. A background
//! is always the main child of the canvas, below the separate widget layout.
//! A failed import changes neither the canvas nor the last usable profile.
mod gallery;
mod outputs;
mod scenes;

use super::{
    editor::{clear, Origin},
    Workspace,
};
use crate::{
    config,
    landscape::{daylight, Wallpaper},
    locale::tr,
    svg::{self, Fit, Motion, Playback, Player},
    ui,
};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    #[default]
    Still,
    Daybreak,
    Breakwater,
    Northlight,
    Emberfall,
    Tidelight,
    Starveil,
    Jellylight,
    Cindergrove,
    Prismflow,
    Sunspoke,
    Overtone,
    Umbra,
    Imported,
}

// Keep "northlight", "still" and "imported" stable for existing profiles.
// The name a user sees, the serialized choice and the source document are
// separate. Only the small poster is decoded when browsing this table.
struct Scene {
    title: &'static str,
    source: Source,
    xml: &'static str,
    preview: &'static [u8],
    animated: bool,
}

// Keep one address for the gallery. A const slice can embed every SVG and
// preview more than once when the shell builds across several codegen units.
static SCENES: [Scene; 10] = [
    Scene {
        title: "Northlight",
        source: Source::Northlight,
        xml: svg::AURORA,
        animated: true,
        preview: include_bytes!("../../assets/wallpapers/aurora-preview.png"),
    },
    Scene {
        title: "Emberfall",
        source: Source::Emberfall,
        xml: svg::EMBERFALL,
        animated: true,
        preview: include_bytes!("../../assets/wallpapers/emberfall-preview.png"),
    },
    Scene {
        title: "Tidelight",
        source: Source::Tidelight,
        xml: svg::TIDELIGHT,
        animated: true,
        preview: include_bytes!("../../assets/wallpapers/tidelight-preview.png"),
    },
    Scene {
        title: "Starveil",
        source: Source::Starveil,
        xml: svg::STARVEIL,
        animated: true,
        preview: include_bytes!("../../assets/wallpapers/starveil-preview.png"),
    },
    Scene {
        title: "Jellylight",
        source: Source::Jellylight,
        xml: svg::JELLYLIGHT,
        animated: true,
        preview: include_bytes!("../../assets/wallpapers/jellylight-preview.png"),
    },
    Scene {
        title: "Cindergrove",
        source: Source::Cindergrove,
        xml: svg::CINDERGROVE,
        animated: true,
        preview: include_bytes!("../../assets/wallpapers/cindergrove-preview.png"),
    },
    Scene {
        title: "Prismflow",
        source: Source::Prismflow,
        xml: svg::PRISMFLOW,
        animated: true,
        preview: include_bytes!("../../assets/wallpapers/prismflow-preview.png"),
    },
    Scene {
        title: "Sunspoke",
        source: Source::Sunspoke,
        xml: svg::SUNSPOKE,
        animated: false,
        preview: include_bytes!("../../assets/wallpapers/sunspoke-preview.png"),
    },
    Scene {
        title: "Overtone",
        source: Source::Overtone,
        xml: svg::OVERTONE,
        animated: false,
        preview: include_bytes!("../../assets/wallpapers/overtone-preview.png"),
    },
    Scene {
        title: "Umbra",
        source: Source::Umbra,
        xml: svg::UMBRA,
        animated: false,
        preview: include_bytes!("../../assets/wallpapers/umbra-preview.png"),
    },
];

const DYNAMIC: [(&str, Source); 2] = [
    ("Daybreak", Source::Daybreak),
    ("Breakwater", Source::Breakwater),
];

impl Source {
    fn dynamic(self) -> Option<daylight::Scene> {
        match self {
            Self::Daybreak => Some(daylight::Scene::Daybreak),
            Self::Breakwater => Some(daylight::Scene::Breakwater),
            _ => None,
        }
    }

    fn svg(self) -> bool {
        self != Source::Still && self.dynamic().is_none()
    }
}

const STILLS: [(&str, Wallpaper); 3] = [
    ("Dusk", Wallpaper::Dusk),
    ("Night", Wallpaper::Night),
    ("Plain", Wallpaper::Plain),
];

/// The parser and review step use the same closed set as both galleries.
/// A conversation can never supply an XML document or a filesystem path.
pub(crate) fn preset_name(name: &str) -> Option<&'static str> {
    preset_names().find(|title| title.eq_ignore_ascii_case(name))
}

/// Discovery can list the same built-ins without loading a single preview.
pub(crate) fn preset_names() -> impl Iterator<Item = &'static str> {
    STILLS
        .iter()
        .map(|(title, _)| *title)
        .chain(DYNAMIC.iter().map(|(title, _)| *title))
        .chain(SCENES.iter().map(|scene| scene.title))
}

pub(crate) const PRESET_HELP: &str =
    "Choose Dusk, Night, Plain, Daybreak, Breakwater, Northlight, Emberfall, Tidelight, Starveil, Jellylight, Cindergrove, Prismflow, Sunspoke, Overtone or Umbra.";

impl super::Board {
    /// Quick Setup only offers the bundled stills. Treat every other
    /// source as "Keep Current", including a user file named "Dusk".
    pub(crate) fn current_still(&self) -> Option<Wallpaper> {
        self.active.borrow().current_still()
    }

    /// Follow the workspace this draft belongs to, never one selected later.
    /// Switching between two animations does not change the setup preview.
    pub(crate) fn observe_still(
        &self,
        owner: &impl IsA<gtk::Widget>,
        update: impl Fn(Option<Wallpaper>) + 'static,
    ) {
        let active = self.active.borrow().clone();
        let seen = Cell::new(active.current_still());
        active.wall.editors.observe(
            owner,
            glib::clone!(@weak active => move || {
                let current = active.current_still();
                if seen.replace(current) != current {
                    update(current);
                }
            }),
        );
    }

    /// The image and the choice of still vs. animated live in separate
    /// documents. Stage both from the latest in-memory workspace, including
    /// any note awaiting its debounce timer. Only cancel that timer after
    /// the whole setup has been saved.
    pub(crate) fn stage_still(
        &self,
        setup: &mut config::setup::Setup<'_>,
        style: Wallpaper,
    ) -> std::io::Result<()> {
        let active = self.active.borrow().clone();
        if active.wall.shared.loading.borrow().is_some() {
            return Err(std::io::ErrorKind::WouldBlock.into());
        }
        let mut desktop = active.desktop.borrow().clone();
        desktop.wallpaper = style;
        let mut wall = active.wall.document();
        wall.shared.source = Source::Still;
        setup.stage(active.id, "desktop", &desktop)?;
        setup.stage(active.id, "wallpaper", &wall)?;
        setup.after_commit(move || {
            if let Some(timer) = active.pending_write.take() {
                timer.remove();
            }
            active.dirty.set(false);
            active.wall.dirty.set(false);
            active.apply_still(&active.wall.shared, style);
        });
        Ok(())
    }

    /// Reuse the taskbar's toplevel stream. There is no polling, new
    /// Wayland connection, or attempt to inspect the host's windows.
    pub(crate) fn track_fullscreen(self: &Rc<Self>, windows: &Rc<crate::windows::Windows>) {
        if !windows.supported() || self.windows.set(Rc::downgrade(windows)).is_err() {
            return;
        }
        windows.connect_fullscreen_changed(
            glib::clone!(@weak self as board => move || board.update_coverage()),
        );
        self.update_coverage();
    }

    /// A session override must apply to newly loaded projects and clear
    /// without resuming a wallpaper already paused by fullscreen or its owner.
    pub(crate) fn set_gaming(&self, enabled: bool) {
        if self.gaming.replace(enabled) != enabled {
            self.update_coverage();
        }
    }

    /// Open the shared controls directly, without first creating a widget
    /// gallery. Every handler below holds only a weak reference to this
    /// visit's workspace, even if a chooser survives a project switch.
    pub fn wallpaper_preferences(&self) -> gtk::Widget {
        let active = self.active.borrow().clone();
        let page = ui::vbox(12);
        page.set_width_request(436);
        active.wallpaper_settings(&page, Origin::WallpaperInSettings);
        page.upcast()
    }

    pub(crate) fn use_preset(&self, name: &str) -> Result<(), String> {
        let active = self.active.borrow().clone();
        if active.wall.shared.loading.borrow().is_some() {
            return Err(
                "Another wallpaper is loading. Wait until it finishes and try again.".into(),
            );
        }
        if let Some(scene) = SCENES.iter().find(|scene| scene.title == name) {
            active.load_svg(&active.wall.shared, scene.source, None, || {});
        } else if let Some((_, style)) = STILLS.iter().find(|(title, _)| *title == name) {
            active.set_still(&active.wall.shared, *style);
        } else if let Some((_, source)) = DYNAMIC.iter().find(|(title, _)| *title == name) {
            active.set_dynamic(&active.wall.shared, *source);
        } else {
            return Err(PRESET_HELP.into());
        }
        Ok(())
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    source: Source,
    // Only a display name. Never reopen a path read from the preferences.
    imported: String,
    playback: Playback,
    daylight: daylight::Controls,
    // The default still remains in desktop.json for existing profiles.
    #[serde(skip_serializing_if = "Option::is_none")]
    still: Option<Wallpaper>,
    inherited: bool,
}

impl Preferences {
    fn normalized(mut self) -> Self {
        self.playback = self.playback.normalized();
        self.imported = self
            .imported
            .chars()
            .filter(|c| !c.is_control())
            .take(150)
            .collect();
        self
    }
}

/// Keep the workspace default at the existing top level. Profiles that
/// predate multi-monitor support have no displays collection at all.
#[derive(Default, Serialize, Deserialize)]
struct Document {
    #[serde(flatten)]
    shared: Preferences,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    displays: BTreeMap<String, Preferences>,
}

struct Loading {
    task: glib::JoinHandle<()>,
    // Settings and Widgets can be minimized independently. A second visit
    // must not steal the first visit's completion or leave it disabled.
    // Each callback observes its own page through weak GTK references.
    refresh: Vec<Box<dyn FnOnce()>>,
}

#[derive(Default)]
struct Picture {
    port: Option<String>,
    prefs: RefCell<Preferences>,
    player: RefCell<Option<Rc<Player>>>,
    loading: RefCell<Option<Loading>>,
    // Keep focus and scroll intact on a small playback or lighting edit.
    playback_editors: ui::preferences::Observers,
    error: RefCell<Option<String>>,
    // A fallback is local to the running session. Editing a different
    // monitor must never commit it in place of an unavailable saved SVG.
    unavailable: Cell<Option<Source>>,
}

impl Picture {
    fn new(port: String, prefs: Preferences) -> Self {
        Self {
            port: Some(port),
            prefs: RefCell::new(prefs),
            player: RefCell::default(),
            loading: RefCell::default(),
            playback_editors: Default::default(),
            error: RefCell::default(),
            unavailable: Cell::default(),
        }
    }

    fn saved(&self) -> Preferences {
        let mut prefs = self.prefs.borrow().clone();
        if let Some(source) = self.unavailable.get() {
            prefs.source = source;
        }
        prefs
    }
}

#[derive(Default)]
pub(super) struct State {
    shared: Rc<Picture>,
    displays: RefCell<BTreeMap<String, Rc<Picture>>>,
    screens: RefCell<Vec<Rc<outputs::Screen>>>,
    // Keep interactive countdowns responsive during Gaming Mode.
    pub(super) background_paused: Cell<bool>,
    pub(super) covered: Cell<bool>,
    revision: Cell<u64>,
    editors: ui::preferences::Observers,
    dirty: Cell<bool>,
}

impl State {
    fn document(&self) -> Document {
        let mut displays = BTreeMap::new();
        for (port, picture) in self.displays.borrow().iter() {
            let prefs = picture.saved();
            // Simply connecting a display does not create saved settings.
            if !prefs.inherited || !prefs.imported.is_empty() {
                displays.insert(port.clone(), prefs);
            }
        }
        Document {
            shared: self.shared.saved(),
            displays,
        }
    }

    /// A minimized editor may outlive a scene change elsewhere. Comparing
    /// preferences alone misses the still stored in the desktop document,
    /// a new SVG with the same filename and loads that are still pending.
    fn changed(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // Stop the completion task immediately. A blocking rasterization
        // already in progress may finish, but its result cannot reach GTK
        // or replace a project's stored SVG after the switch.
        if let Some(load) = self.loading.take() {
            load.task.abort();
        }
    }
}

fn note(message: &str, class: &str) -> gtk::Label {
    let label = ui::label(message, class);
    label.set_line_wrap(true);
    label.set_line_wrap_mode(pango::WrapMode::WordChar);
    label.set_max_width_chars(49);
    label
}

/// Attach the observer only while settings are visible. Updating a label
/// inside a draw signal can invalidate the layout mid-paint, so defer the
/// text change until GTK has completed that frame.
fn motion_label(player: &Rc<Player>) -> gtk::Label {
    let label = ui::label("Measuring…", "caption");
    label.set_widget_name("wallpaper-rate");
    label.set_xalign(1.);
    label.set_tooltip_text(Some(
        "Distinct wallpaper frames drawn per second. The monitor can refresh at a different rate.",
    ));
    let handler = Rc::new(Cell::new(None));
    label.connect_map(glib::clone!(@weak player, @strong handler => move |label| {
        let id = player.observe_rate(glib::clone!(@weak label => move |state| {
            glib::idle_add_local_once(glib::clone!(@weak label => move || {
                let text = match state {
                    Motion::Playing { fps, accelerated } => {
                        format!("{fps} fps · {}", if accelerated { "GPU" } else { "CPU" })
                    }
                    Motion::Measuring => "Measuring…".into(),
                    Motion::Paused => "Paused".into(),
                    Motion::Finished => "Finished".into(),
                    Motion::Stopped => "Stopped".into(),
                };
                label.set_text(&text);
            }));
        }));
        handler.set(Some(id));
    }));
    label.connect_unmap(glib::clone!(@weak player => move |_| {
        if let Some(id) = handler.take() {
            player.view.disconnect(id);
        }
    }));
    label
}

impl Workspace {
    fn current_still(&self) -> Option<Wallpaper> {
        let still = self.wall.shared.prefs.borrow().source == Source::Still;
        still.then(|| self.desktop.borrow().wallpaper)
    }

    pub(super) fn set_coverage(self: &Rc<Self>, covered: bool, gaming: bool) {
        if self.wall.covered.replace(covered) != covered {
            self.sync_timers();
            if !covered && gaming {
                // No periodic refresh will arrive for newly visible cards.
                self.refresh_clock();
            }
        }
        let paused = covered || gaming;
        if self.wall.background_paused.replace(paused) == paused {
            return;
        }
        if paused {
            self.stop_sampling();
        } else {
            // Refresh the clock and counters as soon as the desktop is
            // visible again, instead of waiting up to three seconds.
            self.refresh();
        }
    }

    fn apply_still(&self, picture: &Rc<Picture>, style: Wallpaper) {
        let mut prefs = picture.prefs.borrow_mut();
        let current = prefs.still.unwrap_or(self.desktop.borrow().wallpaper);
        let changed = prefs.inherited || prefs.source != Source::Still || current != style;
        prefs.source = Source::Still;
        prefs.inherited = false;
        if picture.port.is_some() {
            prefs.still = Some(style);
        } else {
            self.desktop.borrow_mut().wallpaper = style;
        }
        drop(prefs);
        if changed || picture.unavailable.get().is_some() || picture.error.borrow().is_some() {
            self.replace_picture(picture);
        }
    }

    fn set_still(&self, picture: &Rc<Picture>, style: Wallpaper) {
        self.apply_still(picture, style);
        if picture.port.is_none() {
            self.save();
        }
        self.save_wallpaper();
    }

    fn replace_picture(&self, picture: &Rc<Picture>) {
        self.wall.changed();
        picture.player.take();
        picture.error.take();
        picture.unavailable.take();
        self.mount(picture);
        self.wall.editors.notify();
    }

    pub(super) fn restore_wallpaper(self: &Rc<Self>) {
        let document: Document = config::load_for(self.id, "wallpaper");
        let mut shared = document.shared.normalized();
        shared.inherited = false;
        shared.still = None;
        self.wall.shared.prefs.replace(shared);
        for (port, prefs) in document.displays {
            if outputs::valid(&port) {
                self.wall.displays.borrow_mut().insert(
                    port.clone(),
                    Rc::new(Picture::new(port, prefs.normalized())),
                );
            }
        }
        self.bind_outputs(
            crate::nested::current_connector(),
            crate::nested::wallpaper_canvases(),
            false,
        );
    }

    fn wallpaper_name(&self) -> String {
        self.picture_name(&self.wall.primary())
    }

    fn picture_name(&self, picture: &Picture) -> String {
        let prefs = picture.prefs.borrow();
        match prefs.source {
            Source::Still => match prefs.still.unwrap_or(self.desktop.borrow().wallpaper) {
                Wallpaper::Dusk => tr("Dusk").into(),
                Wallpaper::Night => tr("Night").into(),
                Wallpaper::Plain => tr("Plain").into(),
            },
            Source::Imported => prefs.imported.clone(),
            Source::Daybreak => "Daybreak".into(),
            Source::Breakwater => "Breakwater".into(),
            selected => SCENES
                .iter()
                .find(|scene| scene.source == selected)
                .map_or(tr("Animated SVG"), |scene| scene.title)
                .into(),
        }
    }

    fn save_wallpaper(&self) {
        self.wall.dirty.set(true);
        if let Err(err) = self.flush_wallpaper() {
            (self.report)(&format!("Couldn’t save the wallpaper choice. {err}"));
        }
    }

    pub(super) fn flush_wallpaper(&self) -> std::io::Result<()> {
        if self.wall.dirty.get() {
            config::save_for(self.id, "wallpaper", &self.wall.document())?;
            self.wall.dirty.set(false);
        }
        Ok(())
    }

    fn change_playback(&self, picture: &Rc<Picture>, change: impl FnOnce(&mut Playback)) {
        let previous = picture.prefs.borrow().playback;
        let mut next = previous;
        change(&mut next);
        // GTK emits toggled synchronously when reflecting another editor's
        // selection. An echo must never write, restart playback or notify.
        if previous == next {
            return;
        }
        picture.prefs.borrow_mut().playback = next;
        self.wall.sync_motion();
        if picture.port.is_none() && previous.fit != next.fit {
            crate::nested::refresh_backgrounds();
        }
        self.save_wallpaper();
        picture.playback_editors.notify();
    }

    fn playback_choices<T: Copy + Eq + 'static>(
        self: &Rc<Self>,
        picture: &Rc<Picture>,
        caption: &str,
        options: &'static [(&str, T)],
        get: fn(Playback) -> T,
        set: fn(&mut Playback, T),
    ) -> gtk::Box {
        let index = move |state| {
            let value = get(state);
            options.iter().position(|&(_, v)| v == value).unwrap_or(0)
        };
        let labels: Vec<_> = options.iter().map(|&(label, _)| label).collect();
        let (row, buttons) = ui::preferences::choice_buttons(
            caption,
            &labels,
            index(picture.prefs.borrow().playback),
            glib::clone!(@weak picture, @weak self as board => move |i| {
                board.change_playback(&picture,|state| set(state, options[i].1));
            }),
        );
        picture.playback_editors.observe(
            &row,
            glib::clone!(@weak picture => move || {
                let selected = index(picture.prefs.borrow().playback);
                if !buttons[selected].is_active() {
                    buttons[selected].set_active(true);
                }
            }),
        );
        row
    }

    fn load_svg(
        self: &Rc<Self>,
        picture: &Rc<Picture>,
        source: Source,
        import: Option<PathBuf>,
        refresh: impl FnOnce() + 'static,
    ) {
        if picture.loading.borrow().is_some() {
            return;
        }
        self.wall.changed();
        picture.error.take();
        let Some(screen) = self
            .wall
            .consumer(picture)
            .or_else(|| self.wall.screen(picture))
        else {
            return;
        };
        let size = svg::canvas_size(&screen.canvas);
        let settings = picture.prefs.borrow().playback;
        // Loading an existing choice is read-only. Rewriting unchanged
        // settings could block a later switch on a read-only filesystem.
        let changed = import.is_some()
            || picture.prefs.borrow().source != source
            || picture.prefs.borrow().inherited;
        let input = if source == Source::Imported {
            import.clone().map_or(
                svg::Input::Saved(self.id, picture.port.clone()),
                svg::Input::File,
            )
        } else if let Some(scene) = SCENES.iter().find(|scene| scene.source == source) {
            svg::Input::Bundled(scene.xml)
        } else {
            return;
        };
        let weak = Rc::downgrade(self);
        let target = Rc::downgrade(picture);
        let task = glib::MainContext::default().spawn_local(async move {
            let prepared = svg::prepare(input, size, settings.fit).await;
            let (Some(board), Some(picture)) = (weak.upgrade(), target.upgrade()) else {
                return;
            };
            // A restore can finish after unplug or after the last display
            // starts using its own picture. Discard even load errors then.
            let result = if !changed && board.wall.consumer(&picture).is_none() {
                Ok(())
            } else {
                prepared.and_then(|prepared| {
                    if let Some(path) = import {
                        let xml = prepared
                            .original
                            .as_deref()
                            .ok_or("Missing wallpaper source")?;
                        // Store only user-chosen, validated artwork. No file
                        // watching or dependency on an external mount at login.
                        config::save_wallpaper(board.id, picture.port.as_deref(), xml.as_bytes())
                            .map_err(|e| format!("Could not store this wallpaper. {e}"))?;
                        picture.prefs.borrow_mut().imported = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(150)
                            .collect();
                    }
                    {
                        let mut prefs = picture.prefs.borrow_mut();
                        prefs.source = source;
                        prefs.inherited = false;
                    }
                    picture.unavailable.take();
                    if board.wall.consumer(&picture).is_some() {
                        let player = Player::new(
                            prepared,
                            board.wall.playback(&picture),
                            !config::load::<bool>("software-rendering"),
                            glib::clone!(@weak board => move |message| {
                                (board.report)(message);
                            }),
                        );
                        picture.player.replace(Some(player));
                        board.mount(&picture);
                    } else {
                        picture.player.take();
                    }
                    if changed {
                        board.save_wallpaper();
                    }
                    Ok::<_, String>(())
                })
            };
            let load = picture.loading.take();
            let mut notify = result.is_ok();
            if let Err(message) = result {
                if changed {
                    // A brief disconnect may have released the previous
                    // player and blocked its restore behind this import.
                    // Reload only the saved, visible SVG with no player.
                    // Start before recording the error so it stays visible.
                    board.restore_visible_svg(&picture);
                } else if picture.player.borrow().is_none() {
                    // A failed restore falls back in memory without retrying.
                    picture.unavailable.set(Some(source));
                    picture.prefs.borrow_mut().source = Source::Still;
                    board.mount(&picture);
                    notify = true;
                }
                picture.error.replace(Some(message.clone()));
                (board.report)(&message);
            }
            if notify {
                // Another display may have rebuilt an editor while this
                // request was pending. Completion is a new visible change.
                board.wall.changed();
                board.wall.editors.notify();
            }
            if let Some(load) = load {
                for refresh in load.refresh {
                    refresh();
                }
            }
        });
        picture.loading.replace(Some(Loading {
            task,
            refresh: vec![Box::new(refresh)],
        }));
    }

    pub(super) fn wallpaper_row(self: &Rc<Self>, page: &gtk::Box, origin: Origin) -> gtk::Box {
        let line = ui::hbox(12);
        line.add(&ui::label(tr("Wallpaper"), "widget-title"));
        let active = ui::label(&self.wallpaper_name(), "caption");
        active.set_widget_name("widget-wallpaper-name");
        active.set_max_width_chars(22);
        active.set_ellipsize(pango::EllipsizeMode::Middle);
        // Settings or Quick Setup can replace the wallpaper while this
        // row stays mapped. Back also remains usable during a load.
        self.wall.editors.observe(
            &active,
            glib::clone!(@weak self as board, @weak active as name => move || {
                let primary = board.wall.primary();
                let mut loading = primary.loading.borrow_mut();
                if let Some(load) = loading.as_mut() {
                    name.set_text(tr("Preparing…"));
                    load.refresh.push(Box::new(glib::clone!(@weak board, @weak name => move || {
                        name.set_text(&board.wallpaper_name());
                    })));
                } else {
                    name.set_text(&board.wallpaper_name());
                }
            }),
        );
        line.pack_start(&active, true, true, 0);
        let button = ui::button(tr("Change Wallpaper"), "secondary");
        button.connect_clicked(
            glib::clone!(@weak self as board, @weak page => move |button| {
                if button.is_mapped() {
                    board.wallpaper_settings(&page, origin.clone());
                }
            }),
        );
        line.add(&button);
        line
    }

    fn select_svg(
        self: &Rc<Self>,
        picture: &Rc<Picture>,
        page: &gtk::Box,
        origin: Origin,
        source: Source,
        path: Option<PathBuf>,
    ) {
        if picture.loading.borrow().is_some() {
            return;
        }
        self.load_svg(picture, source, path, || {});
        self.show_wallpaper(picture, page, origin);
    }

    /// The editor reuses one outer page. A completion can update only the
    /// visit that still owns this particular child, never the next screen
    /// reached by Back or a later workspace using the same canvas.
    fn refresh_after_load(
        self: &Rc<Self>,
        picture: &Rc<Picture>,
        page: &gtk::Box,
        origin: Origin,
        child: &impl IsA<gtk::Widget>,
    ) -> impl FnOnce() + 'static {
        let child = child.as_ref();
        glib::clone!(@weak picture, @weak self as board, @weak page, @weak child => move || {
            if child.is_ancestor(&page) {
                board.show_wallpaper(&picture,&page, origin);
            }
        })
    }

    fn wallpaper_settings(self: &Rc<Self>, page: &gtk::Box, origin: Origin) {
        self.show_wallpaper(&self.wall.primary(), page, origin);
    }

    fn show_wallpaper(self: &Rc<Self>, picture: &Rc<Picture>, page: &gtk::Box, origin: Origin) {
        // Acquire any decoded posters before frame() removes the old page.
        let fields = gallery::fields();
        let (head, body) =
            origin.frame(page, "Wallpaper", "preferences-desktop-wallpaper-symbolic");
        origin.fields(&body).add(&fields);
        if !matches!(origin, Origin::WallpaperInSettings) {
            let back = ui::icon_button("go-previous-symbolic", tr("Back to Widgets"));
            back.set_valign(gtk::Align::Center);
            back.set_widget_name("wallpaper-back");
            back.connect_clicked(
                glib::clone!(@weak picture, @weak self as board, @weak page, @strong origin => move |button| {
                    if button.is_mapped() { board.library(&page, origin.clone()); }
                }),
            );
            head.add(&back);
            if origin.standalone() {
                let done = ui::button("Done", "primary");
                done.set_valign(gtk::Align::Center);
                done.set_widget_name("wallpaper-done");
                done.connect_clicked(
                    glib::clone!(@weak self as _current, @strong origin => move |button| {
                        if button.is_mapped() { origin.done(); }
                    }),
                );
                head.add(&done);
            } else {
                head.reorder_child(&back, 0);
            }
        }
        // Reopening the editor during a load must show the *new* choice
        // when ready. Back and Done remain available in the meantime.
        if let Some(load) = picture.loading.borrow_mut().as_mut() {
            let waiting = ui::label(tr("Preparing wallpaper…"), "muted");
            fields.add(&waiting);
            load.refresh.push(Box::new(
                self.refresh_after_load(picture, page, origin, &waiting),
            ));
            page.show_all();
            return;
        }
        let prefs = picture.prefs.borrow();
        // Another window can change the wallpaper even while this page
        // stays mapped. Rebuild only if this visit still owns its fields.
        let shown = self.wall.revision.get();
        self.wall.editors.observe(&fields, glib::clone!(
            @weak picture, @weak self as board, @weak page, @weak fields, @strong origin => move || {
                if shown != board.wall.revision.get() {
                    glib::idle_add_local_once(board.refresh_after_load(&picture,&page, origin.clone(), &fields));
                }
            }
        ));
        if crate::session::recovery() {
            fields.add(&note(
                tr("Recovery mode uses a still background for this session."),
                "pref-help",
            ));
            page.show_all();
            return;
        }
        if !self.display_selector(picture, page, &origin, fields.upcast_ref()) {
            page.show_all();
            return;
        }
        let selected = (!prefs.inherited).then_some(prefs.source);
        fields.add(&self.dynamic_gallery(picture, page, &origin, selected));
        let gallery = ui::preferences::group("");
        fields.add(&gallery);
        let animated = ui::hbox(12);
        let heading = ui::label(tr("Animated SVG"), "widget-title");
        animated.pack_start(&heading, true, true, 0);
        let choose = ui::button(tr("Choose SVG…"), "secondary");
        choose.connect_clicked(
            glib::clone!(@weak picture, @weak self as board, @weak page, @strong origin => move |button| {
                if button.is_mapped() {
                    board.choose_svg(&picture,&page, origin.clone());
                }
            }),
        );
        animated.pack_end(&choose, false, false, 0);
        gallery.add(&animated);
        // Leave the old artwork and all previews in place until the worker
        // has a complete first frame. Only Back and Done stay actionable.
        let stills = ui::preferences::group("");
        let still_heading = ui::label(tr("Still Backgrounds"), "pref-title");
        stills.add(&still_heading);
        let select_scene = glib::clone!(
            @weak picture, @weak self as board, @weak page, @weak fields, @weak heading, @weak still_heading,
            @strong origin => move |scene: &Scene, focus: bool| {
                if picture.loading.borrow().is_some() { return; }
                fields.set_sensitive(false);
                let status = if scene.animated { &heading } else { &still_heading };
                status.set_text(&tr("Preparing {title}…").replace("{title}", scene.title));
                board.load_svg(&picture,scene.source, None, glib::clone!(
                    @weak picture, @weak board, @weak page, @weak fields, @strong origin => move || {
                        if fields.is_ancestor(&page) {
                            board.show_wallpaper(&picture,&page, origin);
                            if focus { gallery::focus_selection(&page); }
                        }
                    }
                ));
            }
        );
        gallery.add(&fields.svg_gallery(selected, true, select_scene.clone()));
        if !prefs.imported.is_empty() {
            let saved = ui::hbox(12);
            let name = ui::label(&prefs.imported, "muted");
            name.set_ellipsize(pango::EllipsizeMode::Middle);
            name.set_max_width_chars(28);
            saved.pack_start(&name, true, true, 0);
            let apply = ui::button(
                if selected == Some(Source::Imported) {
                    tr("In use")
                } else {
                    tr("Use Saved SVG")
                },
                "secondary",
            );
            apply.set_sensitive(selected != Some(Source::Imported));
            apply.connect_clicked(
                glib::clone!(@weak picture, @weak self as board, @weak page, @strong origin => move |button| {
                    if button.is_mapped() && button.is_sensitive() {
                        board.select_svg(&picture,&page, origin.clone(), Source::Imported, None);
                    }
                }),
            );
            saved.add(&apply);
            gallery.add(&saved);
        }
        if let Some(message) = picture.error.borrow().as_ref() {
            fields.add(&note(message, "warning"));
        }
        gallery.add(&note(
            tr("Import a self-contained SVG up to 2 MiB. Aster keeps a local copy."),
            "pref-help",
        ));
        stills.add(&fields.svg_gallery(selected, false, select_scene));
        stills.add(&self.still_gallery(picture, page, &origin, selected));
        fields.add(&stills);
        if selected.is_some_and(Source::svg) {
            let playback = ui::preferences::group(tr("Playback"));
            fields.add(&playback);
            playback.add(&self.playback_choices(
                picture,
                "Fit",
                &[
                    ("Cover", Fit::Cover),
                    ("Contain", Fit::Contain),
                    ("Stretch", Fit::Stretch),
                ],
                |p| p.fit,
                |p, fit| p.fit = fit,
            ));
            if !Rc::ptr_eq(picture, &self.wall.primary()) && picture.port.is_none() {
                if picture
                    .player
                    .borrow()
                    .as_ref()
                    .is_some_and(|p| p.animated())
                {
                    playback.add(&note(tr("Extra displays show a still frame of the default animation. Choose an animation for a display to play it there."), "pref-help"));
                }
            } else if let Some(player) = picture.player.borrow().as_ref().filter(|p| p.animated()) {
                animated.add(&motion_label(player));
                if crate::accessibility::reduce_motion() {
                    playback.add(&note(crate::locale::tr("Paused by Reduce motion in Accessibility. Your animation settings are saved."),"pref-value"));
                } else {
                    playback.add(&self.playback_choices(
                        picture,
                        "Frame Rate",
                        &[
                            ("Sync", 0),
                            ("60 fps", 60),
                            ("30 fps", 30),
                            ("20 fps", 20),
                            ("12 fps", 12),
                        ],
                        |p| p.fps,
                        |p, fps| p.fps = fps,
                    ));
                    let smooth = gtk::CheckButton::with_label("Smooth Motion Between Frames");
                    smooth.set_active(prefs.playback.smooth);
                    smooth.set_tooltip_text(Some("Fill gaps between slower frames at display speed. Turn off to keep a strict frame cap."));
                    smooth.connect_toggled(
                        glib::clone!(@weak picture, @weak self as board => move |button| {
                            if button.is_mapped() {
                                board.change_playback(&picture,|p| p.smooth = button.is_active());
                            }
                        }),
                    );
                    smooth.style_context().add_class("pref-check");
                    let actions = ui::hbox(6);
                    actions.pack_start(&smooth, true, true, 0);
                    let pause_title = |paused| {
                        if paused {
                            "Resume Animation"
                        } else {
                            "Pause Animation"
                        }
                    };
                    let pause = ui::button(pause_title(prefs.playback.paused), "secondary");
                    pause.connect_clicked(
                        glib::clone!(@weak picture, @weak self as board => move |button| {
                            if button.is_mapped() {
                                board.change_playback(&picture,|p| p.paused = !p.paused);
                            }
                        }),
                    );
                    actions.add(&pause);
                    picture.playback_editors.observe(
                        &actions,
                        glib::clone!(
                            @weak picture, @weak smooth, @weak pause => move || {
                                let state = picture.prefs.borrow().playback;
                                if smooth.is_active() != state.smooth {
                                    smooth.set_active(state.smooth);
                                }
                                let title = pause_title(state.paused);
                                if pause.label().as_deref() != Some(title) {
                                    pause.set_label(title);
                                }
                            }
                        ),
                    );
                    playback.add(&actions);
                    playback.add(&note("Sync follows your screen. Smoothing fills the gaps at lower frame rates. Turn it off to keep a strict frame limit.", "pref-help"));
                }
            }
        }
        page.show_all();
    }

    fn choose_svg(self: &Rc<Self>, picture: &Rc<Picture>, page: &gtk::Box, origin: Origin) {
        let pictures = glib::user_special_dir(glib::UserDirectory::Pictures)
            .filter(|path| path.is_dir())
            .unwrap_or_else(glib::home_dir);
        // The standalone browser supplies its own title bar and fills the
        // current frame. Both embedded entry points share Settings' detail
        // pane, so size the file list relative to that viewport.
        let kind = if origin.standalone() {
            ui::picker::Kind::WindowWallpaper
        } else {
            let height = std::iter::successors(page.parent(), |w| w.parent())
                .find(|w| w.style_context().has_class("settings-detail"))
                .map_or_else(|| page.allocated_height(), |w| w.allocated_height());
            ui::picker::Kind::Wallpaper {
                width: 436,
                height: (height - 96).clamp(220, 440),
            }
        };
        clear(page);
        let browser = ui::picker::browser(
            kind,
            pictures,
            glib::clone!(@weak picture, @weak self as board, @weak page => move |choice| match choice {
                Some(path) => board.select_svg(&picture,&page, origin.clone(), Source::Imported, Some(path)),
                None => board.show_wallpaper(&picture,&page, origin.clone()),
            }),
        );
        page.pack_start(&browser, true, true, 0);
        page.show_all();
    }
}

#[cfg(test)]
impl State {
    pub(super) fn playback_state(&self) -> Option<(f64, bool)> {
        self.primary().player.borrow().as_ref().map(|p| p.state())
    }
}

#[cfg(test)]
mod tests;

/// The compositor, other clients, and Aster's wallpaper can use different
/// drivers. Report the actual player independently from a manual GL probe.
/// A still wallpaper never opens a GL context just to populate this page.
impl super::Board {
    pub fn graphics_preferences(&self) -> gtk::Widget {
        let active = self.active.borrow().clone();
        let page = ui::vbox(13);
        let behavior = ui::preferences::group(tr("Wallpaper Rendering"));
        let enable = gtk::CheckButton::with_label(tr("Use Hardware Acceleration When Available"));
        enable.set_widget_name("graphics-acceleration");
        enable.set_active(!config::load::<bool>("software-rendering"));
        enable.set_sensitive(!svg::forced_cairo());
        enable.style_context().add_class("pref-check");
        behavior.add(&enable);
        behavior.add(&note(tr(if svg::forced_cairo() {
            "Software rendering is forced by ASTER_WALLPAPER_RENDERER=cairo for this session."
        } else {
            "Aster uses the GPU for animated wallpapers when available. If OpenGL fails, the CPU takes over. This setting does not affect other apps."
        }), "pref-help"));
        let error = note("", "warning");
        error.set_no_show_all(true);
        behavior.add(&error);
        page.add(&behavior);
        let current = ui::preferences::group("");
        let row = ui::hbox(8);
        row.pack_start(
            &ui::label(tr("Current Wallpaper"), "pref-title"),
            true,
            true,
            0,
        );
        let rate = ui::hbox(0);
        row.add(&rate);
        current.add(&row);
        let backend = note("", "graphics-backend");
        backend.set_widget_name("graphics-backend");
        let detail = note("", "pref-help");
        current.add(&backend);
        current.add(&detail);
        page.add(&current);
        // A different scene may finish loading while Graphics is open or
        // minimized. Bind the rate observer to that player's lifetime only.
        let observed = RefCell::new(std::rc::Weak::<Player>::new());
        let refresh = glib::clone!(@weak active, @weak backend, @weak detail, @weak rate => move || {
            let current = active.wall.primary().player.borrow().clone();
            let report: svg::GraphicsStatus = current.as_ref().map(|player| player.graphics()).unwrap_or_default();
            let player = current.as_ref().filter(|p| p.animated());
            let next = player.map(Rc::downgrade).unwrap_or_default();
            if !observed.borrow().ptr_eq(&next) {
                observed.replace(next);
                clear(&rate);
                if let Some(player) = player {
                    rate.add(&motion_label(player));
                    rate.show_all();
                }
            }
            if report.accelerated {
                backend.style_context().add_class("accent");
            } else {
                backend.style_context().remove_class("accent");
            }
            let summary = tr(&report.summary);
            // Driver and device descriptions are supplied by the graphics stack.
            let description = if report.accelerated { report.detail.as_str() } else { tr(&report.detail) };
            if backend.text().as_str() != summary { backend.set_text(summary); }
            if detail.text().as_str() != description { detail.set_text(description); }
        });
        // Driver discovery and fallback finish on a future frame. The
        // same page may return from the minimized tools list many times.
        // Subscribe on each map and remove the source when hidden.
        let monitor = Rc::new(Cell::new(None));
        let refresh = Rc::new(refresh);
        backend.connect_map(glib::clone!(@strong monitor=>move |_|{
            refresh();
            let id=glib::timeout_add_local(
                std::time::Duration::from_millis(750),
                glib::clone!(@strong refresh=>move ||{
                    refresh();
                    glib::ControlFlow::Continue
                })
            );
            monitor.set(Some(id));
        }));
        backend.connect_unmap(move |_| {
            if let Some(id) = monitor.take() {
                id.remove();
            }
        });
        enable.connect_toggled(glib::clone!(@weak active, @weak error => move |button| {
            if !button.is_mapped() { return; }
            let enabled = button.is_active();
            let mut targets = vec![active.wall.shared.clone()];
            targets.extend(active.wall.displays.borrow().values().cloned());
            for picture in targets {
                if let Some(player) = picture.player.borrow().as_ref() {
                    player.set_acceleration(enabled);
                }
            }
            match config::save("software-rendering", &!enabled) {
                Ok(()) => error.hide(),
                Err(e) => {
                    error.set_text(&format!("{} {e}", tr("Applied temporarily. Could not save graphics settings.")));
                    error.show();
                }
            }
        }));
        let checks = ui::preferences::group(tr("Graphics Support"));
        let row = ui::hbox(12);
        row.pack_start(&ui::paragraph(tr("Check which driver can draw an animated wallpaper without changing your background."), "pref-help"), true, true, 0);
        let check = ui::button(tr("Check Graphics Support"), "secondary");
        check.set_widget_name("graphics-check");
        check.set_halign(gtk::Align::Start);
        check.set_valign(gtk::Align::Center);
        let device = note("", "pref-help");
        device.set_no_show_all(true);
        device.set_widget_name("graphics-device");
        device.set_selectable(true);
        check.connect_clicked(glib::clone!(@weak device => move |button| {
            if !button.is_mapped() { return; }
            device.show();
            device.set_text(&match svg::probe_graphics(button) {
                Ok(driver) => format!("{} · {driver}", tr("Hardware acceleration available")),
                Err(why) => format!("{} {why}", tr("Hardware acceleration unavailable.")),
            });
        }));
        row.add(&check);
        checks.add(&row);
        checks.add(&device);
        page.add(&checks);
        page.upcast()
    }
}
