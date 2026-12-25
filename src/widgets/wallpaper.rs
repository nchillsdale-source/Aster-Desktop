//! Wallpaper choices share the widget gallery's existing popup. A background
//! is always the main child of the canvas, below the separate widget layout.
//! A failed import changes neither the canvas nor the last usable profile.
use super::{
    editor::{choices, clear},
    Board,
};
use crate::{
    config,
    landscape::Wallpaper,
    svg::{self, Fit, Motion, Playback, Player},
    ui,
};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

type Close = Rc<dyn Fn()>;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    #[default]
    Still,
    Northlight,
    Imported,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    source: Source,
    // Only a display name. Never reopen a path read from the preferences.
    imported: String,
    playback: Playback,
}

#[derive(Default)]
pub(super) struct State {
    prefs: RefCell<Preferences>,
    player: RefCell<Option<Rc<Player>>>,
    loading: Cell<bool>,
    error: RefCell<Option<String>>,
}

fn saved_file() -> PathBuf {
    config::directory().join("wallpaper.svg")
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

impl Board {
    /// Draw the old, cached wallpaper immediately during startup. Read and
    /// render an opted-in SVG on a worker after GTK has measured the canvas.
    pub(super) fn restore_wallpaper(self: &Rc<Self>) {
        self.background();
        let mut prefs: Preferences = config::load("wallpaper");
        prefs.playback = prefs.playback.normalized();
        prefs.imported = prefs
            .imported
            .chars()
            .filter(|c| !c.is_control())
            .take(150)
            .collect();
        let source = prefs.source;
        self.wall.prefs.replace(prefs);
        if source != Source::Still {
            glib::idle_add_local_once(glib::clone!(@weak self as board => move || {
                board.load_svg(source,None,||{});
            }));
        }
    }

    fn wallpaper_name(&self) -> String {
        let prefs = self.wall.prefs.borrow();
        match prefs.source {
            Source::Still => match self.desktop.borrow().wallpaper {
                Wallpaper::Dusk => "Dusk".into(),
                Wallpaper::Night => "Night".into(),
                Wallpaper::Plain => "Plain".into(),
            },
            Source::Northlight => "Northlight".into(),
            Source::Imported => prefs.imported.clone(),
        }
    }

    fn save_wallpaper(&self) {
        if let Err(err) = config::save("wallpaper", &*self.wall.prefs.borrow()) {
            (self.report)(&format!("Couldn’t save the wallpaper choice. {err}"));
        }
    }

    fn change_playback(&self, change: impl FnOnce(&mut Playback)) {
        change(&mut self.wall.prefs.borrow_mut().playback);
        if let Some(player) = self.wall.player.borrow().as_ref() {
            player.configure(self.wall.prefs.borrow().playback);
        }
        self.save_wallpaper();
    }

    fn load_svg(
        self: &Rc<Self>,
        source: Source,
        import: Option<PathBuf>,
        done: impl FnOnce() + 'static,
    ) {
        if self.wall.loading.replace(true) {
            return;
        }
        self.wall.error.take();
        let size = svg::canvas_size(&self.canvas);
        let settings = self.wall.prefs.borrow().playback;
        let file = (source == Source::Imported).then(|| import.clone().unwrap_or_else(saved_file));
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let prepared = svg::prepare(file, size, settings.fit).await;
            let Some(board) = weak.upgrade() else {
                return;
            };
            let result = prepared.and_then(|prepared| {
                if let Some(path) = import {
                    let xml = prepared
                        .original
                        .as_deref()
                        .ok_or("Missing wallpaper source")?;
                    // Store only user-chosen, validated artwork. No file
                    // watching or dependency on an external mount at login.
                    config::write_bytes(&saved_file(), xml.as_bytes())
                        .map_err(|e| format!("Could not store this wallpaper. {e}"))?;
                    board.wall.prefs.borrow_mut().imported = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(150)
                        .collect();
                }
                let player = Player::new(
                    prepared,
                    settings,
                    glib::clone!(@weak board => move |message| {
                        (board.report)(message);
                    }),
                );
                if let Some(old) = board.canvas.child() {
                    board.canvas.remove(&old);
                }
                board.canvas.add(&player.view);
                player.view.show();
                board.wall.player.replace(Some(player));
                board.wall.prefs.borrow_mut().source = source;
                board.save_wallpaper();
                Ok::<_, String>(())
            });
            board.wall.loading.set(false);
            if let Err(message) = result {
                if board.wall.player.borrow().is_none() {
                    board.wall.prefs.borrow_mut().source = Source::Still;
                }
                board.wall.error.replace(Some(message.clone()));
                (board.report)(&message);
            }
            done();
        });
    }

    pub(super) fn wallpaper_row(self: &Rc<Self>, page: &gtk::Box, close: Close) {
        let line = ui::hbox(12);
        line.add(&ui::label("Wallpaper", "widget-title"));
        let active = ui::label(&self.wallpaper_name(), "caption");
        active.set_max_width_chars(22);
        active.set_ellipsize(pango::EllipsizeMode::Middle);
        line.pack_start(&active, true, true, 0);
        let button = ui::button("Change wallpaper", "secondary");
        button.connect_clicked(glib::clone!(@strong self as board,@weak page => move |_| board.wallpaper_settings(&page,close.clone())));
        line.add(&button);
        page.add(&line);
    }

    fn select_svg(
        self: &Rc<Self>,
        page: &gtk::Box,
        close: Close,
        source: Source,
        path: Option<PathBuf>,
    ) {
        if self.wall.loading.get() {
            return;
        }
        clear(page);
        let waiting = ui::label("Preparing wallpaper…", "muted");
        page.add(&waiting);
        page.show_all();
        // Weakly track the waiting panel. Closing the popup is always safe
        // and a late completion never navigates a different settings page.
        self.load_svg(
            source,
            path,
            glib::clone!(@weak self as board,@weak page,@weak waiting => move || {
                if waiting.parent().is_some() {
                    board.wallpaper_settings(&page,close);
                }
            }),
        );
    }

    fn wallpaper_settings(self: &Rc<Self>, page: &gtk::Box, close: Close) {
        clear(page);
        let prefs = self.wall.prefs.borrow();
        let head = ui::hbox(8);
        let back = ui::icon_button("go-previous-symbolic", "Back to widgets");
        back.connect_clicked(glib::clone!(@strong self as board,@weak page,@strong close => move |_|board.library(&page,close.clone())));
        head.add(&back);
        head.pack_start(&ui::label("Wallpaper", "title"), true, true, 0);
        let done = ui::button("Done", "primary");
        done.connect_clicked(glib::clone!(@strong close => move |_|close()));
        head.add(&done);
        page.add(&head);
        page.add(&ui::label("Still backgrounds", "widget-title"));
        let row = ui::hbox(6);
        row.set_homogeneous(true);
        for (title, style) in [
            ("Dusk", Wallpaper::Dusk),
            ("Night", Wallpaper::Night),
            ("Plain", Wallpaper::Plain),
        ] {
            let active = prefs.source == Source::Still && self.desktop.borrow().wallpaper == style;
            let button = ui::button(title, if active { "primary" } else { "preset" });
            button.connect_clicked(
                glib::clone!(@strong self as board,@weak page,@strong close => move |_| {
                    if board.wall.loading.get() {return;}
                    board.wall.player.take();
                    board.wall.error.take();
                    board.wall.prefs.borrow_mut().source=Source::Still;
                    board.desktop.borrow_mut().wallpaper=style;
                    board.background();
                    board.save();
                    board.save_wallpaper();
                    board.wallpaper_settings(&page,close.clone());
                }),
            );
            row.add(&button);
        }
        page.add(&row);
        page.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let animated = ui::hbox(8);
        animated.pack_start(&ui::label("Animated SVG", "widget-title"), true, true, 0);
        page.add(&animated);
        let sources = ui::hbox(6);
        sources.set_homogeneous(true);
        let bundled = ui::button(
            "Northlight",
            if prefs.source == Source::Northlight {
                "primary"
            } else {
                "preset"
            },
        );
        bundled.set_tooltip_text(Some("Play the built-in northern lights"));
        bundled.connect_clicked(
            glib::clone!(@strong self as board,@weak page,@strong close => move |_| {
                board.select_svg(&page,close.clone(),Source::Northlight,None);
            }),
        );
        sources.add(&bundled);
        let choose = ui::button("Choose SVG…", "preset");
        choose.connect_clicked(glib::clone!(@strong self as board,@weak page,@strong close => move |_|board.choose_svg(&page,close.clone())));
        sources.add(&choose);
        page.add(&sources);
        if !prefs.imported.is_empty() {
            let saved = ui::hbox(12);
            let name = ui::label(&prefs.imported, "muted");
            name.set_ellipsize(pango::EllipsizeMode::Middle);
            name.set_max_width_chars(28);
            saved.pack_start(&name, true, true, 0);
            let apply = ui::button(
                if prefs.source == Source::Imported {
                    "In use"
                } else {
                    "Use saved SVG"
                },
                "secondary",
            );
            apply.set_sensitive(prefs.source != Source::Imported);
            apply.connect_clicked(
                glib::clone!(@strong self as board,@weak page,@strong close =>move |_| {
                    board.select_svg(&page,close.clone(),Source::Imported,None);
                }),
            );
            saved.add(&apply);
            page.add(&saved);
        }
        if let Some(message) = self.wall.error.borrow().as_ref() {
            page.add(&note(message, "warning"));
        }
        if prefs.source != Source::Still {
            page.add(&choices("Fit",&[("Cover",Fit::Cover),("Contain",Fit::Contain),("Stretch",Fit::Stretch)],prefs.playback.fit,
                glib::clone!(@strong self as board => move |fit|board.change_playback(|p|p.fit=fit))));
            if let Some(player) = self.wall.player.borrow().as_ref().filter(|p| p.animated()) {
                animated.add(&motion_label(player));
                page.add(&choices(
                    "Frame rate",
                    &[("Sync",0), ("60 fps",60), ("30 fps",30), ("20 fps",20), ("12 fps",12)],
                    prefs.playback.fps,
                    glib::clone!(@strong self as board => move |fps| board.change_playback(|p| p.fps = fps))
                ));
                let smooth = gtk::CheckButton::with_label("Smooth motion between frames");
                smooth.set_active(prefs.playback.smooth);
                smooth.set_tooltip_text(Some("Fill gaps between slower frames at display speed. Turn off to keep a strict frame cap."));
                smooth.connect_toggled(glib::clone!(@strong self as board => move |button| {
                    board.change_playback(|p| p.smooth = button.is_active());
                }));
                page.add(&smooth);
                let pause = ui::button(
                    if prefs.playback.paused {
                        "Resume animation"
                    } else {
                        "Pause animation"
                    },
                    "secondary",
                );
                pause.connect_clicked(glib::clone!(@strong self as board => move |button|{
                    board.change_playback(|p| p.paused = !p.paused);
                    button.set_label(if board.wall.prefs.borrow().playback.paused {"Resume animation"} else {"Pause animation"});
                }));
                page.add(&pause);
            }
        }
        page.add(&note("Choose a self-contained SVG up to 2 MiB. Aster keeps a local copy and supports SVG animation and CSS keyframes.","caption"));
        page.show_all();
    }

    /// An embedded chooser stays on the same Wayland layer as the settings.
    /// A separate file dialog could otherwise open behind the overlay.
    fn choose_svg(self: &Rc<Self>, page: &gtk::Box, close: Close) {
        clear(page);
        let top = ui::hbox(8);
        let cancel = ui::button("Cancel", "secondary");
        cancel.connect_clicked(glib::clone!(@strong self as board,@weak page,@strong close => move |_|board.wallpaper_settings(&page,close.clone())));
        top.add(&cancel);
        top.pack_start(
            &ui::label("Choose an SVG wallpaper", "title"),
            true,
            true,
            0,
        );
        let apply = ui::button("Use wallpaper", "primary");
        apply.set_sensitive(false);
        top.add(&apply);
        page.add(&top);
        let picker = gtk::FileChooserWidget::new(gtk::FileChooserAction::Open);
        picker.set_local_only(true);
        picker.set_create_folders(false);
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("SVG images"));
        filter.add_pattern("*.[sS][vV][gG]");
        filter.add_mime_type("image/svg+xml");
        picker.add_filter(filter);
        picker.set_current_folder(
            glib::user_special_dir(glib::UserDirectory::Pictures).unwrap_or_else(glib::home_dir),
        );
        picker.connect_selection_changed(glib::clone!(@weak apply => move |picker| {
            apply.set_sensitive(picker.filename().is_some_and(|path|path.is_file()));
        }));
        picker.connect_file_activated(glib::clone!(@weak apply => move |_| apply.clicked()));
        apply.connect_clicked(
            glib::clone!(@strong self as board,@weak page,@weak picker => move |_| {
                if let Some(path) = picker.filename() {
                    board.select_svg(&page,close.clone(),Source::Imported,Some(path));
                }
            }),
        );
        let fit = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        fit.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        let w = (self.canvas.allocated_width() - 96).clamp(436, 780);
        let h = (self.canvas.allocated_height() - 244).clamp(240, 440);
        fit.set_size_request(w, h);
        fit.add(&picker);
        page.add(&fit);
        page.show_all();
    }
}

#[cfg(test)]
impl State {
    pub(super) fn playback_state(&self) -> Option<(f64, bool)> {
        self.player.borrow().as_ref().map(|p| p.state())
    }
}
