//! Running an AppImage is a separate, explicit local operation. Neither
//! listing files nor selecting an item ever prepares or starts a program.
mod file;
mod process;
#[cfg(test)]
mod tests;

use super::*;
use file::Image;
use gtk::ResponseType;
use std::time::Instant;

pub(super) fn candidate(path: &Path) -> bool {
    path.extension().is_some_and(|suffix| {
        suffix.eq_ignore_ascii_case("appimage") || suffix.eq_ignore_ascii_case("appimages")
    })
}

const TRUST: &str = "Only run apps you trust. This program has your account’s permissions. It can change files and use the network.";
const PERMIT: &str = "Make this file executable for my account";
const STORED: &str = "This permission stays on the file. Lumen still asks before each run.";
const UNAVAILABLE: &str = "Could not inspect this AppImage. Refresh the folder and try again.";
const EARLY_EXIT: &str =
    "The AppImage exited with an error. Check its requirements. Some apps need FUSE or XWayland.";

/// The full path is selectable plain text, never markup. The only content
/// that may need scrolling is a long path, so permission and response
/// controls stay reachable on compact desktops and with larger text.
async fn confirm(parent: &gtk::Window, image: &Image) -> Option<bool> {
    let dialog = view::dialog(
        parent,
        tr("Run AppImage?"),
        "application-x-executable-symbolic",
        (458, -1),
        &[
            (tr("Cancel"), ResponseType::Cancel),
            (tr("Run"), ResponseType::Accept),
        ],
    );
    dialog.set_widget_name("lumen-appimage");
    let area = dialog.content_area();
    area.set_spacing(10);
    area.set_border_width(6);
    area.add(&ui::paragraph(tr(TRUST), "lumen-appimage-trust"));
    let path = ui::paragraph(&display(&image.path), "lumen-appimage-path");
    path.set_widget_name("lumen-appimage-path");
    path.set_selectable(true);
    let scroll = ui::scroll(&path);
    scroll.set_max_content_height(96);
    scroll.set_propagate_natural_height(true);
    // GTK may reflow the path after the first map. Follow size changes
    // so the filename stays visible, without overriding manual scrolling.
    scroll
        .vadjustment()
        .connect_changed(|a| a.set_value(a.upper() - a.page_size()));
    area.pack_start(&scroll, true, true, 0);
    let allow = gtk::CheckButton::with_label(tr(PERMIT));
    if image.needs_permission() {
        allow.set_widget_name("lumen-appimage-permission");
        allow.set_height_request(36);
        if let Some(label) = allow.child().and_downcast::<gtk::Label>() {
            label.set_line_wrap(true);
            label.set_line_wrap_mode(pango::WrapMode::WordChar);
            label.set_xalign(0.);
        }
        if let Some(info) = allow.accessible() {
            info.set_description(tr(STORED));
        }
        let note = ui::paragraph(tr(STORED), "muted");
        note.set_margin_start(24);
        area.add(&allow);
        area.add(&note);
        dialog.set_response_sensitive(ResponseType::Accept, false);
        allow.connect_toggled(glib::clone!(@weak dialog => move |toggle| {
            dialog.set_response_sensitive(ResponseType::Accept, toggle.is_active());
        }));
    }
    dialog.set_default_response(ResponseType::Cancel);
    if let Some(run) = dialog.widget_for_response(ResponseType::Accept) {
        run.set_widget_name("lumen-appimage-run");
        run.style_context().add_class("primary");
    }
    dialog.connect_map(|dialog| {
        if let Some(cancel) = dialog.widget_for_response(ResponseType::Cancel) {
            cancel.grab_focus();
        }
    });
    let answer = view::dialog_response(&dialog).await;
    let approved = (answer == ResponseType::Accept
        && (!image.needs_permission() || allow.is_active()))
    .then(|| allow.is_active());
    if !matches!(answer, ResponseType::DeleteEvent | ResponseType::None) {
        dialog.close();
    }
    approved
}

impl Browser {
    pub(super) fn review_appimage(self: &Rc<Self>, path: PathBuf) {
        if self.closed.get() || self.trash() || !candidate(&path) || self.reviewing_appimage.get() {
            return;
        }
        let Some(stamp) = self.visible_entry(&path).map(|entry| entry.stamp) else {
            self.notice(tr(UNAVAILABLE));
            return;
        };
        let epoch = self.navigation.get();
        let owner = Rc::downgrade(self);
        self.reviewing_appimage.set(true);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || Image::inspect(path, stamp))
                .await
                .unwrap_or(Err(UNAVAILABLE));
            if let Some(browser) = owner.upgrade() {
                browser.finish_review(result, epoch).await;
                browser.reviewing_appimage.set(false);
            }
        });
    }

    async fn finish_review(self: &Rc<Self>, result: Result<Image, &'static str>, epoch: u64) {
        let current = || !self.closed.get() && self.is_current() && self.navigation.get() == epoch;
        let Some(window) = self.window.upgrade().filter(|_| current()) else {
            return;
        };
        let image = match result {
            Ok(image) => image,
            Err(error) => return self.notice(tr(error)),
        };
        let Some(allow) = confirm(&window, &image).await.filter(|_| current()) else {
            return;
        };
        // Closing the last window after Run must not interrupt a confirmed
        // launch between setting the execute bit and starting the program.
        let _hold = window.application().map(|app| app.hold());
        let started = Instant::now();
        let launch = gio::spawn_blocking(move || process::start(image, allow)).await;
        // chmod advances the stamp even if exec fails. A recursive search
        // watches only its root, so changes below it may send no event.
        if allow && current() {
            self.refresh();
        }
        match launch {
            Ok(Ok(pid)) => {
                let owner = Rc::downgrade(self);
                glib::child_watch_add_local(glib::Pid(pid as i32), move |_, status| {
                    if status != 0 && started.elapsed() < Duration::from_secs(8) {
                        if let Some(browser) = owner
                            .upgrade()
                            .filter(|b| !b.closed.get() && b.navigation.get() == epoch)
                        {
                            browser.notice(tr(EARLY_EXIT));
                        }
                    }
                });
            }
            Ok(Err(error)) if current() => self.notice(tr(error)),
            Err(_) if current() => self.notice(tr(UNAVAILABLE)),
            _ => {}
        }
    }
}
