//! Use the same in-window chooser as the lock screen. A worker reads a
//! bounded regular file and returns only an RGB transform. Neither a user
//! path nor ICC source bytes may appear in a compositor request.
use super::*;
use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt, path::Path};

const FAILED: &str = "Could not read this profile. Choose a local file up to 8 MiB.";
const INVALID: &str = "Choose an ICC v2 or v4 RGB monitor profile with a matrix and tone curves.";

fn load(path: &Path) -> Result<Icc, &'static str> {
    const MAX: u64 = 8 << 20;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_NOCTTY)
        .open(path)
        .map_err(|_| FAILED)?;
    let meta = file.metadata().map_err(|_| FAILED)?;
    if !meta.is_file() || meta.len() > MAX {
        return Err(FAILED);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FAILED)?;
    Icc::parse(&bytes).ok_or(INVALID)
}

impl Page {
    pub(in crate::displays) fn close_picker(&self) {
        if let Some(stack) = self.stack.upgrade() {
            if let Some(picker) = stack.child_by_name("pick") {
                stack.set_visible_child_name("form");
                stack.remove(&picker);
            }
        }
    }

    fn choose(self: &Rc<Self>, button: &gtk::Button, status: &gtk::Label) {
        let Some(stack) = self.stack.upgrade() else {
            return;
        };
        let kind = ui::picker::Kind::LocalFile {
            title: tr("Choose a display profile"),
            patterns: &["*.[iI][cC][cC]", "*.[iI][cC][mM]"],
        };
        let picker = ui::picker::browser(
            kind,
            glib::home_dir(),
            clone!(
                @weak self as page, @weak button, @weak status => move |path| {
                    page.close_picker();
                    button.grab_focus();
                    let Some(path) = path else { return };
                    status.set_text(tr("Reading color profile…"));
                    button.set_sensitive(false);
                    let weak = button.downgrade();
                    glib::MainContext::default().spawn_local(clone!(
                        @weak page, @weak status => async move {
                            let result = gio::spawn_blocking(move || load(&path)).await.unwrap_or(Err(FAILED));
                            // Any real hotplug, Refresh or edit replaces the
                            // form. A late result must not follow the selection.
                            let Some(button) = weak.upgrade().filter(|b| b.is_mapped()) else { return };
                            button.set_sensitive(true);
                            button.grab_focus();
                            match result {
                                Ok(icc) => page.change(|d| d.set_profile(2, Some(icc))),
                                Err(error) => {
                                    status.style_context().remove_class("pref-help");
                                    status.style_context().add_class("warning");
                                    status.set_text(tr(error));
                                }
                            }
                        }
                    ));
                }
            ),
        );
        stack.add_named(&picker, "pick");
        picker.show_all();
        stack.set_visible_child_name("pick");
    }

    pub(super) fn profiles(
        self: &Rc<Self>,
        body: &gtk::Box,
        draft: &Draft,
        output: &Output,
        p: Picture,
    ) {
        if !output.supports(ICC | SRGB) {
            information(
                body,
                "display-profile-info",
                "Color profile",
                "Only this display’s built-in colors are available.",
            );
            return;
        }
        let row = ui::hbox(10);
        let mut ids = vec![0];
        let mut labels = vec![tr("Built-in").to_owned()];
        if output.supports(SRGB) {
            ids.push(1);
            labels.push("sRGB".into());
        }
        if let Some(icc) = draft.profiles[draft.selected].1 {
            ids.push(2);
            labels.push(format!("ICC · {}", icc.label()));
        }
        let selected = ids
            .iter()
            .position(|id| *id == p.profile)
            .unwrap_or_default();
        let picker = self.picker(
            "display-profile",
            "Color profile",
            &labels,
            selected,
            move |d, i| {
                d.set_profile(ids[i], None);
            },
        );
        row.pack_start(&picker, true, true, 0);
        let message = match p.profile {
            1 => "Use the display’s reported primaries to reproduce sRGB colors.",
            2 => "Aster uses the profile’s RGB matrix and tone curves. The original file stays in place.",
            _ if output.supports(ICC) => "Use native colors or choose an ICC or ICM profile made for this display.",
            _ => "Use the display’s native colors without correction.",
        };
        let status = ui::paragraph(tr(message), "pref-help");
        if let Some(a) = status.accessible() {
            a.set_role(gtk::atk::Role::Statusbar);
        }
        status.set_widget_name("display-profile-info");
        if output.supports(ICC) {
            let choose = ui::button(tr("Choose ICC…"), "secondary");
            choose.set_widget_name("display-choose-icc");
            choose.set_valign(gtk::Align::End);
            choose.connect_clicked(clone!(@weak self as page, @weak status => move |button| {
                if button.is_mapped() && button.is_sensitive() {
                    page.choose(button, &status);
                }
            }));
            row.add(&choose);
        }
        body.add(&row);
        body.add(&status);
    }
}

#[test]
fn profile_reads_are_bounded_and_require_a_regular_file() {
    use std::{fs, os::unix::fs::symlink};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("not-an-icc.icc");
    let link = dir.path().join("link.icc");
    fs::write(&file, b"fake").unwrap();
    symlink(&file, &link).unwrap();
    assert_eq!(load(dir.path()), Err(FAILED));
    assert_eq!(load(&link), Err(FAILED));
    assert_eq!(load(&file), Err(INVALID));
    fs::File::create(&file)
        .unwrap()
        .set_len((8 << 20) + 1)
        .unwrap();
    assert_eq!(load(&file), Err(FAILED));
}
