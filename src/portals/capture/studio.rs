//! Studio options are shared between the one-off Print chooser and Settings.
//! Only Settings saves preferences. The recording worker receives an immutable
//! copy of the controls at confirmation.
use super::*;
use glib::Propagation;
use recording::Studio;

pub(super) struct Controls {
    pub body: gtk::Box,
    pub mic: gtk::CheckButton,
    pub desktop: gtk::CheckButton,
    pub hardware: gtk::CheckButton,
    pub replay: gtk::ComboBoxText,
}

impl Controls {
    pub fn new(values: Studio) -> Self {
        let body = ui::preferences::group(tr("Audio, Encoder & Replay"));
        body.set_widget_name("studio-options");
        let toggle = |id: &str, label: &str| {
            let button = gtk::CheckButton::new();
            button.set_widget_name(id);
            ui::accessible_name(&button, tr(label));
            button.add(&ui::paragraph(tr(label), "pref-value"));
            body.add(&button);
            button
        };
        let mic = toggle("studio-mic", "Microphone");
        let desktop = toggle("studio-desktop", "Desktop audio");
        body.add(&ui::paragraph(tr("Uses your default microphone and the sound playing through your default output. Desktop audio includes other apps, even when recording one window. Both sources mix into one track."),"pref-help"));
        let hardware = toggle("studio-hardware", "Prefer hardware encoding");
        body.add(&ui::paragraph(tr("Try NVENC or VA-API. If unavailable, Studio uses software VP8. Recordings use WebM, or MKV with H.264."),"pref-help"));
        let replay = gtk::ComboBoxText::new();
        replay.set_widget_name("studio-replay");
        ui::accessible_name(&replay, tr("Instant Replay"));
        ui::preferences::scroll_page_first(&replay);
        for seconds in Studio::LENGTHS {
            if seconds == 0 {
                replay.append_text(tr("Off"));
            } else {
                replay.append_text(&format!("{seconds} s"));
            }
        }
        let row = ui::hbox(10);
        let title = ui::paragraph(tr("Instant Replay"), "pref-value");
        title.set_mnemonic_widget(Some(&replay));
        row.pack_start(&title, true, true, 0);
        row.add(&replay);
        body.add(&row);
        body.add(&ui::paragraph(tr("Keep the most recent seconds in memory, up to 64 MiB. Press Print to stop and choose Save or Discard. Discard before locking to be sure the replay is gone."),"pref-help"));
        if crate::session::recovery() {
            for button in [&mic, &desktop, &hardware] {
                button.set_sensitive(false);
            }
            replay.set_sensitive(false);
            body.add(&ui::paragraph(
                tr("Audio, replay and hardware recording are unavailable in Safe Mode."),
                "pref-help",
            ));
        }
        let form = Self {
            body,
            mic,
            desktop,
            hardware,
            replay,
        };
        form.set(values);
        form
    }

    pub fn set(&self, values: Studio) {
        self.mic.set_active(values.microphone);
        self.desktop.set_active(values.desktop_audio);
        self.hardware.set_active(values.hardware);
        self.replay.set_active(
            Studio::LENGTHS
                .iter()
                .position(|s| *s == values.normalized().replay_seconds)
                .map(|i| i as u32),
        );
    }

    pub fn selected(&self) -> Option<Studio> {
        Some(Studio {
            microphone: self.mic.is_active(),
            desktop_audio: self.desktop.is_active(),
            hardware: self.hardware.is_active(),
            replay_seconds: *Studio::LENGTHS.get(self.replay.active()? as usize)?,
        })
    }
}

pub(super) fn editor() -> gtk::Button {
    let button = ui::button(tr("Trim or Export GIF"), "portal-action");
    button.set_widget_name("studio-trim");
    button.connect_clicked(|button| {
        if !button.is_mapped() || !button.is_sensitive() {
            return;
        }
        if let Some(parent) = button
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
        {
            crate::clip_editor::open(&parent);
        }
    });
    button
}

fn dialog(tool: &Tool, name: &str, title: &str) -> gtk::Window {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_widget_name(name);
    window.set_title(tr(title));
    window.set_type_hint(gdk::WindowTypeHint::Dialog);
    window.set_modal(true);
    window.set_skip_taskbar_hint(true);
    window.set_transient_for(Some(&tool.chooser.window));
    window.set_destroy_with_parent(true);
    ui::accessible_name(&window, tr(title));
    ui::window::native(&window, tr(title), "aster-capture", true).show_all();
    window.connect_key_press_event(|window, event| {
        if event.keyval() == gdk::keys::constants::Escape {
            window.close();
            return Propagation::Stop;
        }
        Propagation::Proceed
    });
    window
}

fn content(window: &gtk::Window) -> gtk::Box {
    let body = ui::vbox(12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(14);
    body.set_margin_bottom(14);
    window.add(&body);
    body
}

pub(super) fn options(tool: &Rc<Tool>) {
    if tool.phase.get() != Phase::Choose || tool.child.borrow().is_some() {
        return;
    }
    let window = dialog(tool, "studio-dialog", "Recording Options");
    let body = content(&window);
    let controls = Controls::new(tool.chooser.studio.get());
    let scroll = ui::scroll(&controls.body);
    body.pack_start(&scroll, true, true, 0);
    let actions = ui::hbox(10);
    let cancel = ui::button(tr("Cancel"), "secondary");
    let apply = ui::button(tr("Use for This Capture"), "primary");
    apply.set_widget_name("studio-use");
    actions.add(&cancel);
    actions.pack_start(&apply, true, true, 0);
    body.add(&actions);
    cancel.connect_clicked(glib::clone!(@weak window=>move |_|window.close()));
    apply.connect_clicked(glib::clone!(@weak tool,@weak window =>move |button|{
        if button.is_mapped() && tool.phase.get()==Phase::Choose {
            if let Some(value)=controls.selected() {
                tool.chooser.studio.set(value);
                tool.chooser.update();
                window.close();
            }
        }
    }));
    window.connect_destroy(glib::clone!(@weak tool =>move |_|{
        tool.child.take();
        if tool.phase.get()==Phase::Choose { tool.chooser.extra.grab_focus(); }
    }));
    tool.child.replace(Some(window.clone()));
    ui::window::native_size(&window, (500, 500), (310, 245));
    window.show_all();
    window.present();
}

pub(super) fn sound(studio: Studio) -> &'static str {
    match (studio.microphone, studio.desktop_audio) {
        (true, true) => "Mic + desktop",
        (true, false) => "Microphone",
        (false, true) => "Desktop audio",
        (false, false) => "Silent",
    }
}

pub(super) fn action(studio: Studio) -> &'static str {
    match (studio.replay(), studio.audio()) {
        (true, true) => "Start Replay with Audio",
        (true, false) => "Start Replay",
        (false, true) => "Record with Audio",
        (false, false) => "Start Recording",
    }
}

pub(super) fn summary(studio: Studio) -> String {
    let mut parts = vec![tr(sound(studio)).to_owned()];
    if studio.hardware {
        parts.push(tr("Prefer GPU").to_owned());
    }
    if studio.replay() {
        parts.push(format!("{} {} s", tr("Replay"), studio.replay_seconds));
    }
    parts.push(tr("Print to stop").to_owned());
    parts.join(" · ")
}

impl Tool {
    pub(super) fn review_replay(self: &Rc<Self>, clip: recording::Clip) {
        if self.discard.load(Ordering::Acquire) || self.phase.get() != Phase::Finish {
            self.complete(String::new());
            return;
        }
        self.phase.set(Phase::Replay);
        let window = dialog(self, "studio-replay-review", "Save Replay?");
        let body = content(&window);
        let card = ui::preferences::group(tr("Instant Replay"));
        let duration = if clip.length() < Duration::from_millis(100) {
            "< 0.1".to_owned()
        } else {
            format!("{:.1}", clip.length().as_secs_f64())
        };
        let backend = self.encoder.get().map(tr).unwrap_or_default();
        card.add(&ui::paragraph(
            &format!(
                "{} · {duration} s · {} · {backend}",
                tr("Buffered"),
                tr(sound(self.studio.get()))
            ),
            "pref-value",
        ));
        let note = ui::paragraph(
            tr("Recording stopped. Save this clip to Videos → Screencasts or discard it now. Closing this window discards the clip."),
            "pref-help",
        );
        note.set_widget_name("studio-replay-note");
        card.add(&note);
        body.add(&card);
        let row = ui::hbox(8);
        let discard = ui::button(tr("Discard"), "secondary");
        let save = ui::button(tr("Save Replay"), "primary");
        discard.set_widget_name("studio-discard");
        save.set_widget_name("studio-save");
        row.add(&discard);
        row.pack_start(&save, true, true, 0);
        body.add(&row);
        // The review owns one immutable buffer. A worker only borrows its
        // packets via Arc, even if it exits before opening the output folder.
        let pending = Rc::new(RefCell::new(Some(Arc::new(clip))));
        let owner = Rc::downgrade(self);
        let held = pending.clone();
        window.connect_destroy(move |_| {
            held.take();
            if let Some(tool) = owner.upgrade() {
                if matches!(tool.phase.get(), Phase::Replay | Phase::Finish) {
                    tool.revoke();
                }
            }
        });
        discard.connect_clicked(glib::clone!(@weak window=>move |_|window.close()));
        let owner = Rc::downgrade(self);
        let dialog = window.downgrade();
        save.connect_clicked(move |button| {
            let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Replay) else {
                return;
            };
            if !button.is_mapped() || tool.discard.load(Ordering::Acquire) {
                return;
            }
            let (Some(window), Some(clip)) = (dialog.upgrade(), pending.borrow().clone()) else {
                return;
            };
            tool.phase.set(Phase::Finish);
            window.hide();
            tool.update();
            let owner = owner.clone();
            let destination = destination(true);
            let cancel = tool.discard.clone();
            let note = note.clone();
            let button = button.clone();
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || clip.save(&destination, &cancel))
                    .await
                    .unwrap_or(Err(
                        "Could not save the recording. Check the Videos folder and free space.",
                    ));
                // A lock, permission change or close retires the review even
                // if a previous write is just about to report an error.
                let Some(tool) = owner.upgrade().filter(|t| {
                    t.phase.get() == Phase::Finish && !t.discard.load(Ordering::Acquire)
                }) else {
                    return;
                };
                match result {
                    Ok(path) => {
                        tool.complete(format!("{}  {}", tr("Replay saved"), path.display()))
                    }
                    Err(reason) => {
                        tool.phase.set(Phase::Replay);
                        note.style_context().add_class("warning");
                        if let Some(info) = note.accessible() {
                            info.set_role(gtk::atk::Role::Alert);
                        }
                        note.set_text(&format!(
                            "{} {}",
                            tr(reason),
                            tr("The replay is still in memory. Closing this window discards it.")
                        ));
                        button.set_label(tr("Retry Save"));
                        tool.update();
                        window.show();
                        window.present();
                        button.grab_focus();
                    }
                }
            });
        });
        self.child.replace(Some(window.clone()));
        ui::window::native_size(&window, (455, -1), (315, -1));
        window.show_all();
        window.present();
        discard.grab_focus();
        self.update();
    }
}
