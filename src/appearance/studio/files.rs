//! A file import always stops at preview. Neither importing nor exporting
//! changes the local library, which needs a separate, explicit action.
use super::*;
use std::{io, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Confirmation {
    Delete,
    Replace,
}

impl Studio {
    pub(super) fn named(&self) -> Named {
        Named {
            name: self.colors.name.text().trim().into(),
            design: self.draft.get(),
        }
    }

    pub(super) fn existing(&self) -> Option<usize> {
        let key = self.named().name.to_lowercase();
        self.library
            .borrow()
            .saved
            .iter()
            .position(|n| n.name.to_lowercase() == key)
    }

    pub(super) fn selected_saved(&self, i: usize) -> bool {
        self.colors
            .themes
            .active()
            .is_some_and(|n| n as usize == presets().len() + 1 + i)
    }

    pub(super) fn cancel_confirmation(&self) {
        if self.colors.confirm.take().is_some() {
            self.refresh();
        }
    }

    fn confirm_change(&self, action: Confirmation, name: &str) -> bool {
        if self.colors.confirm.take() == Some(action) {
            self.refresh();
            return true;
        }
        self.refresh();
        self.colors.confirm.set(Some(action));
        let (button, action, prompt) = if action == Confirmation::Delete {
            (&self.colors.remove, "Delete now", "Delete saved theme")
        } else {
            (&self.colors.save, "Replace now", "Replace saved theme")
        };
        button.set_label(tr(action));
        self.status.set_text(&format!("{} “{name}”?", tr(prompt)));
        false
    }

    pub(super) fn save(&self) {
        if !self.colors.valid() {
            return;
        }
        let mut lib = self.library.borrow().clone();
        let item = self.named();
        let index = if let Some(i) = self.existing() {
            if !self.confirm_change(Confirmation::Replace, &lib.saved[i].name) {
                return;
            }
            lib.saved[i] = item;
            i
        } else {
            lib.saved.push(item);
            lib.saved.len() - 1
        };
        if self.write(lib) {
            let choice = presets().len() + 1 + index;
            self.rebuild_choices(choice);
            self.select(choice);
            self.status.set_text(tr("Theme saved to My themes"));
        }
    }

    pub(super) fn remove(&self) {
        let Some(index) = self.existing() else {
            return;
        };
        if !self.selected_saved(index) {
            return;
        }
        let mut lib = self.library.borrow().clone();
        if !self.confirm_change(Confirmation::Delete, &lib.saved[index].name) {
            return;
        }
        lib.saved.remove(index);
        if self.write(lib) {
            self.rebuild_choices(0);
            // Keep the edited colors, glass and decorations as a draft.
            self.colors.name.set_text("");
            self.refresh();
            self.colors.themes.grab_focus();
            self.status.set_text(tr("Theme deleted"));
        }
    }

    pub(super) fn choose(self: &Rc<Self>, writing: bool, opener: &gtk::Button) {
        self.cancel_confirmation();
        let focus = opener.downgrade();
        use ui::picker::{self, Kind};
        let Some(stack) = self.root.upgrade() else {
            return;
        };
        let kind = if writing {
            Kind::ThemeFolder
        } else {
            Kind::LocalFile {
                title: tr("Import Theme"),
                patterns: &["*.json"],
            }
        };
        let owner = Rc::downgrade(self);
        let picker = picker::browser(kind, glib::home_dir(), move |path| {
            let Some(e) = owner.upgrade() else {
                return;
            };
            let Some(root) = e.root.upgrade() else {
                return;
            };
            let Some(files) = root.child_by_name("files") else {
                return;
            };
            // Settings may cancel the picker as Presentation Mode begins.
            if path.is_some() && Studio::active(&owner, &files).is_none() {
                return;
            }
            root.set_visible_child_name("studio");
            root.remove(&files);
            if let Some(path) = path {
                e.transfer(path, writing, focus.clone());
            } else {
                restore_focus(&root, &focus);
            }
        });
        stack.add_named(&picker, "files");
        picker.show_all();
        stack.set_visible_child_name("files");
    }

    fn transfer(self: &Rc<Self>, path: PathBuf, writing: bool, focus: glib::WeakRef<gtk::Button>) {
        let Some(root) = self.root.upgrade() else {
            return;
        };
        root.set_sensitive(false);
        self.status.set_text(tr(if writing {
            "Exporting theme…"
        } else {
            "Reading theme…"
        }));
        let mut theme = self.named();
        if theme.name.is_empty() {
            theme.name = tr("My Theme").into();
        }
        let owner = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || {
                if writing {
                    export(&path, theme).map(Transfer::Exported)
                } else {
                    read_theme(&path).map(Transfer::Imported)
                }
            })
            .await;
            let Some(e) = owner.upgrade() else {
                return;
            };
            let Some(root) = e.root.upgrade() else {
                return;
            };
            root.set_sensitive(true);
            restore_focus(&root, &focus);
            let message = match result {
                Ok(Ok(Transfer::Imported(named))) => {
                    let index = e.library.borrow().saved.len() + presets().len() + 1;
                    e.imported.replace(Some(named));
                    e.rebuild_choices(index);
                    e.select(index);

                    tr("Imported for preview. Save a copy or apply it.")
                }
                Ok(Ok(Transfer::Exported(filename))) => {
                    e.status.set_text(&format!("{} {filename}", tr("Exported")));
                    return;
                }
                Ok(Err(err)) if writing && err.kind() == io::ErrorKind::AlreadyExists => {
                    tr("That file already exists. Change the name or folder.")
                }
                _ if writing => tr("Could not export the theme to this folder."),
                _ => tr("Could not read this file as an Aster theme."),
            };
            e.status.set_text(message);
        });
    }
}
fn restore_focus(root: &gtk::Stack, opener: &glib::WeakRef<gtk::Button>) {
    if !root.is_mapped() {
        return;
    }
    let current = root
        .toplevel()
        .and_then(|w| w.downcast::<gtk::Window>().ok())
        .and_then(|w| w.focused_widget());
    if current.is_some_and(|w| w.is_mapped() && !w.is_ancestor(root)) {
        return;
    }
    if let Some(b) = opener
        .upgrade()
        .filter(|b| b.is_mapped() && b.is_sensitive())
    {
        b.grab_focus();
    }
}

enum Transfer {
    Imported(Named),
    Exported(String),
}
