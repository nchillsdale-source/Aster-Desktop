//! Verified login controls. Neither preview is allowed to send the host
//! to sleep or to change its lock policy. Confirmation buttons are bound
//! to one action, are never the default focus and expire with their page.
mod lock_screen;
use super::*;
use crate::{
    locale::tr,
    session::{
        self as login,
        power::{self, Access, Action},
    },
};

impl Action {
    fn label(self) -> &'static str {
        tr(match self {
            Self::Lock => "Lock Now",
            Self::Suspend => "Suspend",
            Self::SignOut => "Sign Out",
            Self::Restart => "Restart",
            Self::ShutDown => "Shut Down",
        })
    }

    fn info(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Lock => ("lock", "aster-lock", "Keep apps open and require sign-in."),
            Self::Suspend => (
                "suspend",
                "aster-sleep",
                "Lock the screen and put the computer to sleep.",
            ),
            Self::SignOut => (
                "sign-out",
                "aster-logout",
                "Close this login and return to the sign-in screen.",
            ),
            Self::Restart => (
                "restart",
                "aster-restart",
                "Close all sessions and restart the computer.",
            ),
            Self::ShutDown => (
                "shut-down",
                "aster-power",
                "Close all sessions and turn off the computer.",
            ),
        }
    }
}

fn focus_cancel(button: &gtk::Button) {
    glib::idle_add_local_once(glib::clone!(@weak button => move || {
        if button.is_mapped() { button.grab_focus(); }
    }));
}

impl Shell {
    /// A failed optional service must not leave a login looking protected.
    /// Check once off the GTK thread, including when the supervisor restarts
    /// this shell. Both previews leave the surrounding session alone.
    pub(crate) fn check_idle_watcher(self: &Rc<Self>) {
        if cfg!(test) || !login::standalone() {
            return;
        }
        login::lock_screen::initialize(crate::locale::spanish());
        let shell = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let ready = gio::spawn_blocking(|| power::idle_active(login::idle_minutes()))
                .await
                .unwrap_or(false);
            if !ready {
                if let Some(shell) = shell.upgrade().filter(|s| !s.quitting.get()) {
                    shell.message(tr(
                        "Automatic locking could not be verified. Use Lock now or sign out.",
                    ));
                }
            }
        });
    }

    pub(super) fn session_menu(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(12);
        root.set_widget_name("session-menu");
        root.set_width_request(426);
        let head = ui::hbox(10);
        head.add(&ui::icon("aster-power", 21));
        head.pack_start(&ui::label(tr("Session & Power"), "title"), true, true, 0);
        let cancel = ui::icon_button("window-close-symbolic", tr("Cancel"));
        cancel.set_widget_name("session-cancel");
        cancel.connect_clicked(glib::clone!(@weak self as shell => move |b| {
            if b.is_mapped() { shell.close(); }
        }));
        head.add(&cancel);
        root.add(&head);
        let container = ui::vbox(10);
        root.add(&container);
        self.session_choices(&container, &cancel);
        root.upcast()
    }

    fn session_choices(self: &Rc<Self>, content: &gtk::Box, cancel: &gtk::Button) {
        for child in content.children() {
            content.remove(&child);
        }
        let list = ui::vbox(4);
        let preview = !login::standalone();
        if preview {
            let note = ui::paragraph(tr("Sign in to Aster to use these actions."), "pref-help");
            note.set_widget_name("session-power-preview");
            note.set_margin_bottom(4);
            list.add(&note);
        }
        let view = ui::scroll(&list);
        let available =
            (self.window.allocated_height() - self.taskbar().height() - 152).clamp(195, 366);
        view.set_max_content_height(available);
        view.set_propagate_natural_height(true);
        content.add(&view);
        let mut controls = Vec::new();
        for action in power::ACTIONS {
            let (id, icon, detail) = action.info();
            let button = gtk::Button::new();
            button.set_widget_name(&format!("session-{id}"));
            button.style_context().add_class("session-action");
            let row = ui::hbox(13);
            row.add(&ui::icon(icon, 23));
            let copy = ui::vbox(3);
            copy.add(&ui::label(action.label(), "pref-title"));
            row.pack_start(&copy, true, true, 0);
            button.add(&row);
            if let Some(a) = button.accessible() {
                a.set_name(action.label());
                a.set_description(tr(detail));
            }
            button.set_sensitive(false);
            list.add(&button);
            if preview {
                // A preview has no route to host actions, even through a
                // programmatic click or a stale sensitivity update.
                button.set_height_request(44);
                copy.set_valign(gtk::Align::Center);
                continue;
            }
            let note = ui::paragraph(tr("Checking availability…"), "pref-help");
            copy.add(&note);
            if !matches!(action, Action::Lock) {
                row.add(&ui::icon("go-next-symbolic", 16));
            }
            button.connect_clicked(
                glib::clone!(@weak self as shell, @weak content, @weak cancel => move |b| {
                    if !b.is_mapped() || !b.is_sensitive() { return; }
                    if action == Action::Lock {
                        shell.run_session_action(action);
                    } else {
                        shell.confirm_session_action(&content, &cancel, action);
                    }
                }),
            );
            controls.push((button.downgrade(), note.downgrade(), detail));
        }
        let settings = ui::button(tr("Lock & Sleep Settings"), "secondary");
        settings.set_widget_name("open-lock-settings");
        settings.connect_clicked(glib::clone!(@weak self as shell => move |b| {
            if b.is_mapped() { shell.show_setting("session"); }
        }));
        content.add(&settings);
        content.show_all();
        // Back removes the focused confirmation button. Always return
        // keyboard focus to Cancel while the action list is checked.
        focus_cancel(cancel);
        if preview {
            return;
        }
        glib::MainContext::default().spawn_local(async move {
            let permissions = gio::spawn_blocking(power::availability)
                .await
                .unwrap_or([Access::Unavailable("Cannot reach the login service."); 5]);
            for ((button, note, detail), status) in controls.into_iter().zip(permissions) {
                let (Some(button), Some(note)) = (button.upgrade(), note.upgrade()) else {
                    continue;
                };
                let text = match status {
                    Access::Ready => tr(detail),
                    Access::Authenticate => tr("Requires system approval."),
                    Access::Unavailable(reason) => tr(reason),
                };
                note.set_text(text);
                if let Some(a) = button.accessible() {
                    a.set_description(text);
                }
                button.set_sensitive(!matches!(status, Access::Unavailable(_)));
            }
        });
    }

    fn confirm_session_action(
        self: &Rc<Self>,
        content: &gtk::Box,
        cancel: &gtk::Button,
        action: Action,
    ) {
        for child in content.children() {
            content.remove(&child);
        }
        let info = ui::preferences::group(action.label());
        info.add(&ui::paragraph(tr(match action {
            Action::SignOut => "Save your work first. Signing out ends this Aster session, including all terminal tabs and agent tasks.",
            Action::Suspend => "Aster will lock before suspending. Running tasks will pause until the computer wakes.",
            Action::Restart => "Save your work first. Restarting closes apps and ends sessions for everyone on this computer.",
            Action::ShutDown => "Save your work first. Shutting down closes apps and ends sessions for everyone on this computer.",
            Action::Lock => return,
        }), "pref-help"));
        content.add(&info);
        let row = ui::hbox(9);
        let back = ui::button(tr("Back"), "secondary");
        back.set_widget_name("session-back");
        back.connect_clicked(
            glib::clone!(@weak self as shell, @weak content, @weak cancel => move |b| {
                if b.is_mapped() { shell.session_choices(&content, &cancel); }
            }),
        );
        let confirm = ui::button(action.label(), "primary");
        confirm.set_widget_name("session-confirm");
        confirm.connect_clicked(glib::clone!(@weak self as shell => move |b| {
            if !b.is_mapped() || !b.is_sensitive() { return; }
            b.set_sensitive(false);
            shell.run_session_action(action);
        }));
        row.pack_end(&confirm, false, false, 0);
        row.pack_end(&back, false, false, 0);
        content.add(&row);
        content.show_all();
        focus_cancel(&back);
    }

    fn run_session_action(self: &Rc<Self>, action: Action) {
        if !login::standalone() {
            return;
        }
        self.end_transitions();
        self.revoke_support();
        crate::portals::stop();
        self.close();
        if action == Action::SignOut {
            // Exit normally. The login supervisor handles shutdown of its
            // own target and compositor and returns control to the greeter.
            self.quitting.set(true);
            self.window.close();
            return;
        }
        glib::MainContext::default().spawn_local(glib::clone!(@weak self as shell => async move {
            let result = gio::spawn_blocking(move || power::perform(action)).await;
            match result {
                Ok(Ok(())) => (),
                Ok(Err(why)) => shell.message(tr(why)),
                Err(_) => shell.message(tr("Could not finish the session action.")),
            }
        }));
    }

    pub(super) fn lock_preferences(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(14);
        root.set_widget_name("session-preferences");
        let intro = ui::preferences::group(tr("Screen Lock"));
        let appearance = ui::button(tr("Lock Screen Appearance"), "secondary");
        appearance.set_widget_name("session-lock-appearance");
        appearance.set_height_request(44);
        appearance.set_halign(gtk::Align::Start);
        appearance.connect_clicked(glib::clone!(@weak self as shell => move |button| {
            if button.is_mapped() { shell.show_setting("lock-screen"); }
        }));
        let row = ui::hbox(12);
        row.add(&ui::icon("aster-lock", 25));
        if !login::standalone() {
            // Do not even enumerate the host's capabilities in preview.
            let explanation = ui::paragraph(tr("Your current desktop manages the screen lock and sleep. Sign into Aster from the login screen to change its automatic lock timer."), "pref-help");
            explanation.set_widget_name("session-preview");
            row.pack_start(&explanation, true, true, 0);
            intro.add(&row);
            intro.add(&appearance);
            root.add(&intro);
            let more = ui::preferences::group(tr("In an Aster login"));
            more.add(&ui::paragraph(tr("Use Super+L to lock. Ctrl+Alt+Delete opens session and power controls. Aster waits for the screen to lock before requesting sleep."), "pref-help"));
            root.add(&more);
            return root.upcast();
        }
        row.pack_start(
            &ui::paragraph(
                tr("Press Super+L to lock immediately. Your system controls how you unlock."),
                "pref-help",
            ),
            true,
            true,
            0,
        );
        let lock = ui::button(tr("Lock Now"), "secondary");
        lock.set_valign(gtk::Align::Center);
        lock.set_widget_name("session-lock-now");
        lock.connect_clicked(glib::clone!(@weak self as shell => move |b| {
            if b.is_mapped() { shell.minimize(); shell.run_session_action(Action::Lock); }
        }));
        row.add(&lock);
        intro.add(&row);
        intro.add(&appearance);
        root.add(&intro);
        root.add(&idle_form());
        let more = ui::preferences::group(tr("Session & Power"));
        let row = ui::hbox(10);
        row.pack_start(&ui::paragraph(tr("Ctrl+Alt+Delete opens the power menu. Aster waits for the screen to lock before requesting sleep."), "pref-help"), true, true, 0);
        let menu = ui::button(tr("Power Menu"), "secondary");
        menu.set_widget_name("session-open-menu");
        menu.set_valign(gtk::Align::Center);
        menu.connect_clicked(glib::clone!(@weak self as shell => move |b| {
            if b.is_mapped() { shell.minimize(); shell.show(Page::Power); }
        }));
        row.add(&menu);
        more.add(&row);
        root.add(&more);
        root.upcast()
    }
}

fn idle_label(minutes: u32) -> String {
    match minutes {
        0 => tr("Never").to_owned(),
        1 => tr("1 minute").to_owned(),
        n => format!("{} {}", n, tr("minutes")),
    }
}

fn idle_form() -> gtk::Box {
    let body = ui::preferences::group(tr("Automatic Lock"));
    let row = ui::hbox(12);
    row.pack_start(
        &ui::label(tr("Lock When Idle For"), "pref-title"),
        true,
        true,
        0,
    );
    let current = Rc::new(Cell::new(login::idle_minutes()));
    let choice = gtk::ComboBoxText::new();
    choice.set_widget_name("session-timeout");
    if let Some(info) = choice.accessible() {
        info.set_name(tr("Lock When Idle For"));
    }
    for minutes in login::IDLE_MINUTES {
        choice.append(Some(&minutes.to_string()), &idle_label(minutes));
    }
    choice.set_active_id(Some(&current.get().to_string()));
    row.add(&choice);
    let apply = ui::button(tr("Apply"), "primary");
    apply.set_widget_name("session-apply");
    apply.set_sensitive(false);
    row.add(&apply);
    body.add(&row);
    let status = ui::paragraph(tr("Checking the lock timer…"), "pref-help");
    status.set_widget_name("session-timer-status");
    body.add(&status);
    let active = Rc::new(Cell::new(false));
    let describe = glib::clone!(@strong current, @strong active, @weak status, @weak apply => move |choice:&gtk::ComboBoxText| {
        let Some(next) = choice.active_id().and_then(|v| v.parse::<u32>().ok()) else {return};
        let changed = next != current.get();
        apply.set_sensitive(changed || !active.get());
        status.set_text(&if !active.get() {
            tr("The lock timer is inactive. Apply the setting to restart it.").to_string()
        } else if changed && next == 0 {
            tr("Automatic locking will turn off. Aster will still lock before sleep.").to_string()
        } else if changed {
            format!("{}  ·  {}. {}", tr("Current Timer"), idle_label(current.get()), tr("Choose Apply to change it."))
        } else if next == 0 {
            tr("Automatic locking is off. Aster still locks before sleep.").to_string()
        } else {
            format!("{}  ·  {}", tr("Active Timer"), idle_label(next))
        });
    });
    choice.connect_changed(describe.clone());
    choice.set_sensitive(false);
    // Check only while opening the pane. A disabled watchdog is always
    // reported even when the configuration file still looks correct.
    let weak = choice.downgrade();
    let show = describe.clone();
    let live = active.clone();
    let minutes = current.get();
    glib::MainContext::default().spawn_local(async move {
        let ready = gio::spawn_blocking(move || power::idle_active(minutes))
            .await
            .unwrap_or(false);
        if let Some(choice) = weak.upgrade() {
            live.set(ready);
            choice.set_sensitive(true);
            show(&choice);
        }
    });
    apply.connect_clicked(glib::clone!(@weak choice, @weak status => move |b| {
        if !b.is_mapped() || !b.is_sensitive() { return; }
        let Some(next) = choice.active_id().and_then(|v| v.parse::<u32>().ok()) else {return};
        let previous = current.get();
        b.set_sensitive(false);
        choice.set_sensitive(false);
        status.set_text(tr("Applying lock time…"));
        let current = current.clone();
        let active = active.clone();
        let describe = describe.clone();
        glib::MainContext::default().spawn_local(glib::clone!(@weak choice, @weak status, @weak b => async move {
            let result = gio::spawn_blocking(move || {
                let result = power::set_idle(previous, next);
                // A rejected setting can still leave a healthy timer
                // running after rollback. Report what is really active.
                let ready = result.is_ok() || power::idle_active(previous);
                (result, ready)
            }).await.unwrap_or((Err("Could not apply the lock time."), false));
            choice.set_sensitive(true);
            active.set(result.1);
            match result.0 {
                Ok(()) => {
                    current.set(next);
                    describe(&choice);
                }
                Err(why) => {
                    b.set_sensitive(true);
                    status.set_text(tr(why));
                }
            }
        }));
    }));
    body
}
