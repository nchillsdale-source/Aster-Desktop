//! Aster Studio's non-destructive clip editor. Keep only one pinned source
//! and a single preview. Late workers have no authority over a new selection.
mod layout;
mod media;
#[cfg(test)]
mod tests;

use crate::{
    locale::tr,
    lumen::decoder::{self, Cancel},
    ui,
};
use glib::{clone, Propagation};
use gtk::prelude::*;
use layout::Controls;
use media::{Edit, Kind, Source};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

thread_local! {
    static ACTIVE: RefCell<Weak<Editor>> = const { RefCell::new(Weak::new()) };
}

pub(crate) fn open(parent: &gtk::Window) {
    open_sized(parent, (730, 660));
}

fn open_sized(parent: &gtk::Window, size: (i32, i32)) {
    let previous = ACTIVE.with(|a| a.borrow().upgrade());
    if let Some(window) = previous.and_then(|v| v.window.upgrade()) {
        window.present();
        return;
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    let title = tr("Aster Studio · Trim & Export");
    window.set_title(title);
    window.set_widget_name("aster-clip-editor");
    window.set_type_hint(gdk::WindowTypeHint::Dialog);
    window.set_transient_for(Some(parent));
    window.set_destroy_with_parent(true);
    window.set_skip_taskbar_hint(true);
    window.set_modal(true);
    ui::accessible_name(&window, title);
    ui::window::native(&window, title, "aster-capture", true).show_all();
    ui::window::native_size(&window, size, (380, 320));
    let controls = Controls::new(&window);
    let editor = Rc::new(Editor {
        window: window.downgrade(),
        controls,
        source: RefCell::default(),
        job: RefCell::default(),
        preview: RefCell::default(),
        updating: Cell::new(false),
        dead: Cell::new(false),
    });
    ACTIVE.with(|a| a.replace(Rc::downgrade(&editor)));
    editor.connect(&window);
    editor.choose();

    // The toplevel owns the editor. Widgets and worker callbacks never own it.
    window.connect_destroy(move |_| editor.shutdown());
    window.show_all();
    window.present();
}

pub(crate) fn revoke() {
    let active = ACTIVE.with(|a| a.borrow().upgrade());
    if let Some(editor) = active {
        editor.shutdown();
        if let Some(window) = editor.window.upgrade() {
            window.hide();
            // The owner has synchronously released the decoded frame, file
            // and all jobs. Tear down the hidden toplevel outside this signal.
            glib::idle_add_local_once(move || unsafe { window.destroy() });
        }
    }
}

fn videos() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Videos)
        .unwrap_or_else(|| glib::home_dir().join("Videos"))
}

fn stamp(ms: u64) -> String {
    let (s, m, h) = (ms / 1000 % 60, ms / 60000 % 60, ms / 3600000);
    if h == 0 {
        format!("{m:02}:{s:02}.{:03}", ms % 1000)
    } else {
        format!("{h}:{m:02}:{s:02}.{:03}", ms % 1000)
    }
}

struct Editor {
    window: glib::WeakRef<gtk::Window>,
    controls: Controls,
    source: RefCell<Option<Arc<Source>>>,
    job: RefCell<Option<Cancel>>,
    preview: RefCell<Cancel>,
    updating: Cell<bool>,
    dead: Cell<bool>,
}

impl Editor {
    fn shutdown(&self) {
        if self.dead.replace(true) {
            return;
        }
        ACTIVE.with(|a| {
            a.take();
        });
        if let Some(work) = self.job.take() {
            work.stop();
        }
        self.preview.borrow().stop();
        self.source.take();
        self.controls.clear();
    }

    fn connect(self: &Rc<Self>, window: &gtk::Window) {
        let this = self;
        window.connect_key_press_event(clone!(@weak this => @default-return Propagation::Proceed,move|window,event|{
            if event.keyval()==gdk::keys::constants::Escape {
                if let Some(actions)=ui::picker::actions(window) {
                    actions.activate_action("cancel",None);
                } else if this.job.borrow().is_some() {
                    this.stop();
                } else {
                    window.close();
                }
                return Propagation::Stop;
            }
            if event.keyval()==gdk::keys::constants::o && event.state().contains(gdk::ModifierType::CONTROL_MASK) {
                this.choose(); return Propagation::Stop;
            }
            Propagation::Proceed
        }));
        let c = &self.controls;
        c.open
            .connect_clicked(clone!(@weak this => move |_|this.choose()));
        c.scale
            .connect_value_changed(clone!(@weak this => move |_|this.scrub()));
        for (mark, spin) in [(&c.mark_start, &c.start), (&c.mark_end, &c.end)] {
            mark.connect_clicked(clone!(@weak this,@weak spin=>move |_|{
                spin.set_value(this.controls.scale.value());
            }));
            spin.connect_value_changed(clone!(@weak this => move |_|this.refresh()));
        }
        c.reset
            .connect_clicked(clone!(@weak this => move |_|this.reset()));
        c.format
            .connect_changed(clone!(@weak this=>move |_|this.refresh()));
        c.audio
            .connect_toggled(clone!(@weak this=>move |_|this.refresh()));
        c.save
            .connect_clicked(clone!(@weak this=>move |_|this.export()));
        c.cancel
            .connect_clicked(clone!(@weak this=>move |_|this.stop()));
    }

    fn choose(self: &Rc<Self>) {
        if self.dead.get()
            || self.job.borrow().is_some()
            || self.controls.pages.child_by_name("choose").is_some()
        {
            return;
        }
        let dir = self
            .source
            .borrow()
            .as_ref()
            .and_then(|s| s.path.parent().map(|p| p.to_owned()))
            .unwrap_or_else(|| videos().join("Screencasts"));
        let weak = Rc::downgrade(self);
        let browser = ui::picker::browser(
            ui::picker::Kind::LocalFile {
                title: tr("Choose a Recording"),
                patterns: &[
                    "*.[wW][eE][bB][mM]",
                    "*.[mM][kK][vV]",
                    "*.[mM][pP]4",
                    "*.[mM][oO][vV]",
                ],
            },
            dir,
            move |chosen| {
                let Some(this) = weak.upgrade().filter(|e| !e.dead.get()) else {
                    return;
                };
                let pages = &this.controls.pages;
                pages.set_visible_child_name("edit");
                if let Some(picker) = pages.child_by_name("choose") {
                    pages.remove(&picker);
                }
                if let Some(path) = chosen {
                    this.load(path);
                } else if this.source.borrow().is_none() {
                    if let Some(window) = this.window.upgrade() {
                        window.close();
                    }
                } else {
                    this.controls.open.grab_focus();
                }
            },
        );
        browser.set_border_width(12);
        self.controls.pages.add_named(&browser, "choose");
        browser.show_all();
        self.controls.pages.set_visible_child_name("choose");
    }

    fn begin(&self, label: &str) -> Cancel {
        let cancel = Cancel::default();
        self.job.replace(Some(cancel.clone()));
        self.controls.busy(true);
        self.controls.status(tr(label), false);
        cancel
    }
    fn stop(&self) {
        // Wait for the writer to finish before advertising cancellation.
        // An atomic publish could already have won the race with this click.
        if let Some(work) = self.job.borrow().as_ref() {
            work.stop();
            self.controls.cancel.set_sensitive(false);
            self.controls.status(tr("Canceling…"), false);
        }
    }
    fn load(self: &Rc<Self>, path: PathBuf) {
        let cancel = self.begin("Opening recording…");
        let weak = Rc::downgrade(self);
        let worker = cancel.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || Source::load(path, &worker))
                .await
                .unwrap_or(Err("Could not open the recording."));
            let Some(this) = weak.upgrade().filter(|e| !e.dead.get()) else {
                return;
            };
            this.job.take();
            let c = &this.controls;
            c.busy(false);
            if cancel.stopped() {
                this.refresh();
                c.status(tr("Canceled. No new clip was saved."), false);
                c.open.grab_focus();
                return;
            }
            match result {
                Ok(source) => {
                    this.updating.set(true);
                    let label = source
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    c.name.set_text(&label);
                    c.name
                        .set_tooltip_text(Some(&source.path.to_string_lossy()));
                    let info = source.info;
                    c.details.set_text(&format!(
                        "{} × {}   ·   {}   ·   {}",
                        info.width,
                        info.height,
                        stamp(info.length),
                        tr(if info.sound {
                            "Audio track"
                        } else {
                            "No audio"
                        })
                    ));
                    let end = info.length as f64 / 1000.;
                    c.start.set_range(0., end);
                    c.end.set_range(0., end);
                    c.scale.set_range(0., end);
                    c.scale.set_value(0.);
                    c.audio.set_active(info.sound);
                    c.format.set_active(Some(0));
                    c.frame(None, "");
                    this.source.replace(Some(Arc::new(source)));
                    this.updating.set(false);
                    this.reset();
                    this.scrub();
                    c.scale.grab_focus();
                }
                Err(message) => {
                    this.refresh();
                    c.status(tr(message), true);
                    c.open.grab_focus();
                }
            }
        });
    }

    fn reset(&self) {
        let Some(info) = self.source.borrow().as_ref().map(|v| v.info) else {
            return;
        };
        self.updating.set(true);
        self.controls.start.set_value(0.);
        self.controls.end.set_value(info.length as f64 / 1000.);
        self.updating.set(false);
        self.refresh();
    }

    fn edit(&self) -> Edit {
        let c = &self.controls;
        Edit {
            start: millis(c.start.value()),
            end: millis(c.end.value()),
            kind: if c.format.active() == Some(1) {
                Kind::Gif
            } else {
                Kind::Webm
            },
            sound: c.audio.is_active(),
        }
    }

    fn refresh(&self) {
        if self.dead.get() || self.updating.get() || self.job.borrow().is_some() {
            return;
        }
        let c = &self.controls;
        let Some(info) = self.source.borrow().as_ref().map(|s| s.info) else {
            c.set_loaded(false);
            return;
        };
        let edit = self.edit();
        c.set_loaded(true);
        c.audio.set_sensitive(info.sound && edit.kind == Kind::Webm);
        c.audio.set_visible(info.sound && edit.kind == Kind::Webm);
        c.limit.set_text(tr(match edit.kind {
            Kind::Gif => "Silent GIF · 12 fps · up to 800 px and 30 seconds",
            Kind::Webm => "WebM · up to 15 minutes",
        }));
        c.range(edit.start, edit.end, info.length);
        c.scale.clear_marks();
        for time in [edit.start, edit.end] {
            c.scale
                .add_mark(time as f64 / 1000., gtk::PositionType::Bottom, None);
        }
        match edit.duration(info) {
            Ok(length) => {
                c.save.set_sensitive(true);
                c.status(
                    &format!(
                        "{}   ·   {}",
                        stamp(length),
                        tr("Saves a copy to Videos → Clips.")
                    ),
                    false,
                );
            }
            Err(reason) => {
                c.save.set_sensitive(false);
                c.status(tr(reason), true);
            }
        }
    }

    fn scrub(self: &Rc<Self>) {
        if self.dead.get() || self.updating.get() || self.job.borrow().is_some() {
            return;
        }
        let Some(source) = self.source.borrow().clone() else {
            return;
        };
        let time = millis(self.controls.scale.value());
        self.controls.time.set_text(&stamp(time));
        self.controls.loading();
        let cancel = Cancel::default();
        self.preview.replace(cancel.clone()).stop();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            glib::timeout_future(Duration::from_millis(110)).await;
            if cancel.stopped() {
                return;
            }
            let worker = cancel.clone();
            let result = gio::spawn_blocking(move || source.poster(time, &worker)).await;
            let Some(this) = weak.upgrade().filter(|_| !cancel.stopped()) else {
                return;
            };
            match result {
                Ok(Ok(pixels)) => this.controls.frame(Some(decoder::pixbuf(pixels)), ""),
                Ok(Err(msg)) => this.controls.frame(None, tr(msg)),
                Err(_) => this.controls.frame(None, tr("Could not load a preview.")),
            }
        });
    }

    fn export(self: &Rc<Self>) {
        if self.dead.get() || self.job.borrow().is_some() || !self.controls.save.is_mapped() {
            return;
        }
        let Some(source) = self.source.borrow().clone() else {
            return;
        };
        self.controls.start.update();
        self.controls.end.update();
        let edit = self.edit();
        if edit.duration(source.info).is_err() {
            self.refresh();
            return;
        }
        let folder = videos().join("Clips");
        let cancel = self.begin("Exporting a new copy…");
        let worker = cancel.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || source.export(edit, &folder, &worker))
                .await
                .unwrap_or(Err(
                    "The export stopped before completion. Try a shorter clip.",
                ));
            let Some(this) = weak.upgrade().filter(|e| !e.dead.get()) else {
                return;
            };
            this.job.take();
            this.controls.busy(false);
            this.refresh();
            match result {
                Ok(path) => this
                    .controls
                    .status(&format!("{}  {}", tr("Saved"), path.display()), false),
                Err(_) if cancel.stopped() => this
                    .controls
                    .status(tr("Canceled. No new clip was saved."), false),
                Err(message) => this.controls.status(tr(message), true),
            }
            this.controls.save.grab_focus();
        });
    }
}

fn millis(seconds: f64) -> u64 {
    (seconds * 1000.).round() as u64
}
