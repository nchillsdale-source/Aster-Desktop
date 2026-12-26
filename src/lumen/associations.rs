//! Keep an ordinary Open With genuinely one-shot. GtkAppChooserDialog
//! records a last-used association in its response handler. Embed the
//! native chooser widget directly so only our explicit opt-in writes one.

use super::*;
use crate::default_apps::Association;
use gtk::ResponseType;
use std::fs;

impl Browser {
    pub(super) async fn choose(self: &Rc<Self>, path: PathBuf, meta: &fs::Metadata) {
        let original = operations::Stamp::new(meta);
        let directory = meta.is_dir();
        // Never ask GTK to sniff a path synchronously on the desktop thread.
        let mime = if directory {
            "inode/directory".to_owned()
        } else {
            model::file_type(&path)
        };
        let epoch = self.navigation.get();
        let requested = mime.clone();
        let association = gio::spawn_blocking(move || Association::read(requested))
            .await
            .unwrap_or(Err("Could not check the current app preferences."));
        let Some(window) = self
            .window
            .upgrade()
            .filter(|_| !self.closed.get() && self.navigation.get() == epoch)
        else {
            return;
        };
        let dialog = view::dialog(
            &window,
            "Open With",
            "application-x-executable-symbolic",
            (456, 435),
            &[
                ("Cancel", ResponseType::Cancel),
                ("Open Once", ResponseType::Ok),
            ],
        );
        dialog.set_widget_name("lumen-chooser");
        let area = dialog.content_area();
        area.set_spacing(9);
        area.add(&ui::short(&basename(&path), "lumen-chooser-name", 36));
        let chooser = gtk::AppChooserWidget::new(&mime);
        chooser.set_show_default(true);
        chooser.set_show_fallback(true);
        chooser.set_vexpand(true);
        area.pack_start(&chooser, true, true, 0);
        if !directory {
            let others = gtk::CheckButton::with_label("Show Other Applications");
            others.connect_toggled(glib::clone!(@weak chooser => move |button| chooser.set_show_other(button.is_active())));
            area.add(&others);
        }
        let remember = gtk::CheckButton::with_label(&format!("Set as Default for {mime}"));
        remember.set_widget_name("lumen-set-default");
        area.add(&remember);
        let current = match &association {
            Ok(choice) => format!("Current default  ·  {}", choice.label()),
            Err(message) => {
                remember.set_sensitive(false);
                message.to_string()
            }
        };
        let scope = ui::short(&current, "muted", 43);
        area.add(&scope);
        let open = dialog
            .widget_for_response(ResponseType::Ok)
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap();
        open.style_context().add_class("primary");
        open.set_sensitive(chooser.app_info().is_some());
        chooser.connect_application_selected(
            glib::clone!(@weak open => move |_,_| open.set_sensitive(true)),
        );
        chooser.connect_application_activated(
            glib::clone!(@weak dialog => move |_,_| dialog.response(ResponseType::Ok)),
        );
        remember.connect_toggled(glib::clone!(@weak open, @weak scope => move |check|{
            if check.is_active() {
                open.set_label("Set Default and Open");
                scope.set_text("Changes this profile for other applications too.");
            } else {
                open.set_label("Open Once");
                scope.set_text(&current);
            }
            scope.set_tooltip_text(Some(&scope.text()));
        }));
        dialog.set_default_response(ResponseType::Ok);
        let answer = view::dialog_response(&dialog).await;
        if matches!(answer, ResponseType::None | ResponseType::DeleteEvent) {
            return;
        }
        // Retire the dialog and snapshot the reviewed choice before any
        // other asynchronous work can change the selection or checkbox.
        let app = chooser.app_info();
        let save = remember.is_active() && remember.is_sensitive();
        dialog.close();
        let Some(app) = app.filter(|_| answer == ResponseType::Ok) else {
            return;
        };
        let owner = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            // A volume may have gone away or a different item may now occupy
            // the same name. An explicitly followed symlink must still lead
            // to the original regular file or folder when the picker closes.
            let target = path.clone();
            let valid = gio::spawn_blocking(move || {
                super::actions::open_target(&target, true)
                    .ok()
                    .flatten()
                    .is_some_and(|latest| {
                        let stamp = operations::Stamp::new(&latest);
                        if directory {
                            latest.is_dir() && original.id == stamp.id
                        } else {
                            latest.is_file() && original == stamp
                        }
                    })
            })
            .await;
            let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
                return;
            };
            if !matches!(valid, Ok(true)) {
                browser.notice("The item changed or is unavailable. Refresh and select it again.");
                return;
            }
            let context = super::handler_context(&browser.view.root.display());
            if let Err(error) = app.launch(&[gio::File::for_path(path)], context.as_ref()) {
                browser.notice(&format!("Could not open the item. {error}"));
                return;
            }
            // A failed launch must never install a broken default handler.
            if save {
                // A slow profile must not stall other open browser windows.
                // Keep the process alive if the user immediately closes this one.
                let _hold = browser
                    .window
                    .upgrade()
                    .and_then(|w| w.application())
                    .map(|app| app.hold());
                let id = app.id().unwrap_or_default().to_string();
                let result = gio::spawn_blocking(move || association?.save(&id))
                    .await
                    .unwrap_or(Err("Could not save the default application."));
                if !browser.closed.get() {
                    match result {
                        Err(error) => browser.notice(&format!("Opened once. {error}")),
                        Ok(()) => browser.notice(&format!(
                            "{} is now the default for {mime}.",
                            app.display_name()
                        )),
                    }
                }
            }
        });
    }
}
