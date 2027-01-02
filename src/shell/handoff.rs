//! A project-local return page, independent of AI and chat retention. The
//! automatic-opening preference and the explicitly saved note live in
//! separate files. Testing the preference never opens the note or a project
//! file. The work summary is assembled from live, content-free state only.
use super::*;
use crate::{config, locale::tr, ui::preferences};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

const PREF: &str = "session-handoff";
const NOTE: &str = "handoff-note";
const LIMIT: i32 = 2048;
// Include JSON escapes and metadata. Refuse oversized files before decoding.
const MAX_BYTES: u64 = 16 * 1024;
const UNAVAILABLE: &str = "Cannot read this handoff. Check the project profile and reopen it.";
const UNSAVED: &str = "Unsaved changes. Save before closing or switching projects.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record<T> {
    project: u64,
    value: T,
}

/// Missing profiles are ordinary on a first visit. Treat other failures as
/// errors so an unreadable or redirected note can never appear as empty
/// and then be overwritten. Reading never creates a profile or backup.
fn read<T: DeserializeOwned + Default>(root: &Path, id: u64, name: &str) -> io::Result<T> {
    if id == 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = config::ProfileDir::open(root, id, false).and_then(|dir| {
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(dir.path().join(format!("{name}.json")))
    });
    let file = match file {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        other => other?,
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.len() > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != meta.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let record: Record<T> = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if record.project != id {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(record.value)
}

fn note(id: u64) -> io::Result<String> {
    let text: String = read(&config::directory(), id, NOTE)?;
    if text.chars().count() > LIMIT as usize || text.contains('\0') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(text)
}

fn status_label(name: &str) -> gtk::Label {
    let label = ui::paragraph("", "pref-help");
    label.set_widget_name(name);
    if let Some(info) = label.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    label
}

impl Shell {
    /// Called only for a normal startup or a full workspace switch. Never
    /// replace a pending confirmation, active tool, or visible terminal.
    pub(super) fn show_handoff_if_enabled(self: &Rc<Self>) {
        let project = self.project();
        if self.presenting()
            || project.id == 0
            || project.archived
            || project.root.is_none()
            || self.quitting.get()
            || self.popup.borrow().is_some()
            || !self.background.borrow().is_empty()
            || self.terminal.is_visible()
        {
            return;
        }
        if read::<bool>(&config::directory(), project.id, PREF).unwrap_or(false) {
            self.show(Page::Handoff);
        }
    }

    /// A switch away and back starts a new session. Changes to AI grants,
    /// the project name or another project's archive state do not.
    fn current_handoff(&self, id: u64, revision: u64) -> bool {
        let project = self.project();
        id != 0
            && project.id == id
            && !project.archived
            && project.root.is_some()
            && self.workspace_session.get() == revision
    }

    pub(super) fn handoff_preferences(self: &Rc<Self>, parent: &gtk::Box) {
        let card = preferences::group(tr("Session Handoff"));
        parent.add(&card);
        if self.project().id == 0 {
            self.handoff_home(&card);
            return;
        }
        let project = self.project();
        let revision = self.workspace_session.get();
        let row = ui::hbox(8);
        row.add(&ui::icon("folder-symbolic", 16));
        row.pack_start(&ui::short(&project.name, "pref-title", 28), true, true, 0);
        let open = ui::button(tr("Open Handoff"), "secondary");
        open.set_widget_name("handoff-open");
        open.connect_clicked(glib::clone!(@weak self as shell => move |b| {
            if shell.in_front(b) && b.is_sensitive() && shell.current_handoff(project.id, revision) {
                shell.show(Page::Handoff);
            }
        }));
        row.add(&open);
        card.add(&row);
        self.handoff_toggle(&card);
    }

    fn handoff_home(self: &Rc<Self>, parent: &gtk::Box) {
        parent.add(&ui::paragraph(
            tr("Open a project to save next steps and see unfinished work here."),
            "pref-help",
        ));
        let open = ui::button(tr("Project Workspaces"), "secondary");
        open.set_widget_name("handoff-projects");
        open.connect_clicked(glib::clone!(@weak self as shell => move |b| {
            if shell.in_front(b) && b.is_sensitive() && shell.project().id == 0 {
                shell.show(Page::Workspaces);
            }
        }));
        parent.add(&open);
    }

    fn handoff_toggle(self: &Rc<Self>, parent: &gtk::Box) {
        let project = self.project().id;
        let revision = self.workspace_session.get();
        let check = gtk::CheckButton::with_label(tr("Show When I Return to This Project"));
        check.style_context().add_class("pref-check");
        check.set_widget_name("handoff-auto");
        let status = status_label("handoff-pref-status");
        let help = tr("Open this handoff on startup or when switching to this project. Turning it off keeps your saved note.");
        if let Some(info) = check.accessible() {
            info.set_description(help);
        }
        parent.add(&check);
        parent.add(&status);
        // Recheck when a minimized Settings view returns. Programmatic
        // changes during restoration must never rewrite the preference.
        let loading = Rc::new(Cell::new(false));
        check.connect_map(
            glib::clone!(@weak status, @strong loading => move |button| {
                loading.set(true);
                match read::<bool>(&config::directory(), project, PREF) {
                    Ok(enabled) => {
                        button.set_sensitive(true);
                        button.set_active(enabled);
                        status.set_text(help);
                    }
                    Err(_) => {
                        button.set_sensitive(false);
                        status.set_text(tr(UNAVAILABLE));
                    }
                }
                loading.set(false);
            }),
        );
        check.connect_toggled(glib::clone!(@weak self as shell, @weak status => move |button| {
            if loading.get() || !shell.in_front(button) || !button.is_sensitive()
                || !shell.current_handoff(project, revision) {
                return;
            }
            let value = button.is_active();
            if config::save_for(project, PREF, &Record { project, value }).is_err() {
                loading.set(true);
                button.set_active(!value);
                loading.set(false);
                status.set_text(tr("Could not save this preference. Check the project profile."));
            } else {
                status.set_text(help);
            }
        }));
    }

    /// No task prompt, file, model output, command line, or terminal buffer
    /// enters the return page. This also works when both AI routes are off.
    fn handoff_summary(&self, id: u64) -> String {
        let info = self.agents.handoff(id);
        let mut lines = Vec::new();
        if info.draft {
            lines.push(tr("Unsent draft in Agent Center").to_owned());
        }
        if let Some(action) = info.action {
            lines.push(format!("{} · {}", tr(action), tr("Running")));
        }
        if self.terminal.workspace_busy(id) {
            lines.push(tr("Terminal session open").to_owned());
        }
        if self.assistant.busy(id) {
            lines.push(tr("Assistant is busy").to_owned());
        }
        for (number, role, state) in info.jobs {
            lines.push(format!(
                "{} #{number} · {} · {}",
                tr("Task"),
                tr(role),
                tr(state)
            ));
        }
        if lines.is_empty() {
            tr("No unfinished work in this session.").to_owned()
        } else {
            lines.join("\n")
        }
    }

    pub(super) fn handoff_panel(self: &Rc<Self>) -> gtk::Widget {
        let project = self.project();
        let id = project.id;
        let revision = self.workspace_session.get();
        let header = ui::window::header(
            tr("Session Handoff"),
            "aster-handoff",
            tr("Close Session Handoff"),
        );
        if id != 0 && project.root.is_some() && !project.archived {
            // Settings owns the single auto-show control. Keep a direct link
            // here instead of two toggles drifting in simultaneously open tools.
            let settings = ui::icon_button("aster-settings", tr("Handoff Settings"));
            settings.set_widget_name("handoff-settings");
            settings.connect_clicked(glib::clone!(@weak self as shell => move |b| {
                if shell.in_front(b) && shell.current_handoff(id, revision) {
                    shell.show_setting("ai-tools");
                }
            }));
            header.add(&settings);
        }
        let page = ui::vbox(10);
        let window = ui::window::wrap(&header, &page);
        if id == 0 || project.root.is_none() || project.archived {
            self.handoff_home(&page);
            return window.upcast();
        }
        let content = ui::vbox(10);
        page.pack_start(&ui::scroll(&content), true, true, 0);
        let overview = preferences::group("");
        let row = ui::hbox(8);
        row.add(&ui::icon("folder-symbolic", 16));
        let name = ui::short(&project.name, "chat-heading", 28);
        self.handoff_heading.set(Some(&name));
        row.pack_start(&name, true, true, 0);
        let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh Unfinished Work"));
        refresh.set_widget_name("handoff-refresh");
        row.add(&refresh);
        let agents = ui::button(tr("Agent Center"), "secondary");
        agents.set_widget_name("handoff-agents");
        agents.connect_clicked(glib::clone!(@weak self as shell => move |b| {
            if shell.in_front(b) && b.is_sensitive() && shell.current_handoff(id, revision) {
                shell.show(Page::Agents);
            }
        }));
        row.add(&agents);
        overview.add(&row);
        let summary = status_label("handoff-summary");
        overview.add(&summary);
        summary.connect_map(glib::clone!(@weak self as shell => move |summary| {
            if shell.current_handoff(id, revision) {
                summary.set_text(&shell.handoff_summary(id));
            }
        }));
        refresh.connect_clicked(
            glib::clone!(@weak self as shell, @weak summary => move |b| {
                if shell.in_front(b) && shell.current_handoff(id, revision) {
                    summary.set_text(&shell.handoff_summary(id));
                }
            }),
        );
        content.add(&overview);
        self.handoff_editor(&content, id, revision);
        window.upcast()
    }

    fn handoff_editor(self: &Rc<Self>, parent: &gtk::Box, project: u64, revision: u64) {
        let card = preferences::group(tr("Next Steps"));
        parent.pack_start(&card, true, true, 0);
        let Ok(text) = note(project) else {
            card.add(&ui::paragraph(tr(UNAVAILABLE), "warning"));
            return;
        };
        let saved = Rc::new(RefCell::new(text));
        let help = tr("Only Save Note writes this text to your project profile. It stays on this device as plain text, separate from AI history.");
        card.add(&ui::paragraph(help, "pref-help"));
        let editor = gtk::TextView::new();
        editor.set_widget_name("handoff-note");
        editor.set_wrap_mode(gtk::WrapMode::WordChar);
        editor.set_accepts_tab(false);
        if let Some(info) = editor.accessible() {
            info.set_name(tr("Next Steps"));
            info.set_description(help);
        }
        let buffer = editor.buffer().expect("GTK text buffer");
        buffer.set_text(&saved.borrow());
        let scroll = ui::wrapped_scroll(&editor);
        scroll.set_min_content_height(122);
        // Match Agent Center's editable fields, including high contrast.
        // The note gets the spare space at any window size, while the
        // outer scroller keeps all actions reachable on a small screen.
        scroll.style_context().add_class("field");
        card.pack_start(&scroll, true, true, 0);
        let status = status_label("handoff-note-status");
        let line = ui::hbox(8);
        let count = ui::label(&format!("{} / {LIMIT}", buffer.char_count()), "pref-help");
        count.set_widget_name("handoff-count");
        line.pack_start(&count, true, true, 0);
        let revert = ui::button(tr("Revert Edits"), "secondary");
        revert.set_widget_name("handoff-revert");
        revert.set_sensitive(false);
        line.add(&revert);
        let save = ui::button(tr("Save Note"), "primary");
        save.set_tooltip_text(Some("Ctrl+S"));
        save.set_widget_name("handoff-save");
        save.set_sensitive(false);
        line.add(&save);
        card.add(&line);
        card.add(&status);
        buffer.connect_changed(glib::clone!(@weak save, @weak count, @weak revert, @weak status, @strong saved => move |buffer| {
            let n = buffer.char_count();
            count.set_text(&format!("{n} / {LIMIT}"));
            // Do not copy a large paste out of GTK just to reject it.
            let valid = n <= LIMIT;
            let changed = !valid || !same_text(buffer, &saved.borrow());
            save.set_sensitive(changed && valid);
            save.set_label(if n == 0 && changed { tr("Delete Note") } else { tr("Save Note") });
            revert.set_sensitive(changed);
            status.set_text(if !valid {
                tr("Shorten your note to 2,048 characters before saving.")
            } else if changed {
                tr(UNSAVED)
            } else {
                ""
            });
        }));
        editor.connect_key_press_event(glib::clone!(@weak save => @default-return glib::Propagation::Proceed, move |_, event| {
            if event.keyval().to_lower() == key::s
                && event.state().contains(Mod::CONTROL_MASK)
                && !event.state().intersects(Mod::MOD1_MASK | Mod::SHIFT_MASK | Mod::SUPER_MASK) {
                if save.is_sensitive() { save.clicked(); }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }));
        revert.connect_clicked(glib::clone!(@weak buffer, @strong saved => move |b| {
            if b.is_mapped() && b.is_sensitive() {
                buffer.set_text(&saved.borrow());
            }
        }));
        save.connect_clicked(glib::clone!(@weak self as shell, @weak buffer, @weak status, @weak revert => move |b| {
            if !shell.in_front(b) || !b.is_sensitive() || !shell.current_handoff(project, revision)
                || buffer.char_count() > LIMIT {
                return;
            }
            // A minimized editor must not clobber a newer version written
            // from another desktop instance while this window was inactive.
            if !note(project).is_ok_and(|value| value == *saved.borrow()) {
                status.set_text(tr("This note changed elsewhere. Reopen the handoff before saving."));
                return;
            }
            let Some(text) = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true) else {
                return;
            };
            if config::save_for(project, NOTE, &Record { project, value: text.as_str() }).is_err() {
                status.set_text(tr("Could not save the note. Check the project profile."));
                return;
            }
            saved.replace(text.to_string());
            b.set_sensitive(false);
            b.set_label(tr("Save Note"));
            revert.set_sensitive(false);
            status.set_text(if text.is_empty() { tr("Note deleted.") } else { tr("Note saved locally.") });
        }));
    }
}

fn same_text(buffer: &gtk::TextBuffer, value: &str) -> bool {
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), true)
        .is_some_and(|v| v.as_str() == value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn reads_are_bounded_project_specific_and_do_not_mutate_storage() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        assert!(read::<bool>(root, 0, PREF).is_err());
        assert!(!read::<bool>(root, 7, PREF).unwrap());
        assert!(!root.join("projects").exists());
        let dir = config::ProfileDir::open(root, 7, true).unwrap();
        let path = dir.path().join("handoff-note.json");
        config::write(
            &path,
            &Record {
                project: 6,
                value: "other project",
            },
        )
        .unwrap();
        assert!(read::<String>(root, 7, NOTE).is_err());
        config::write(
            &path,
            &Record {
                project: 7,
                value: "saved",
            },
        )
        .unwrap();
        assert_eq!(read::<String>(root, 7, NOTE).unwrap(), "saved");
        let other = root.join("other");
        fs::hard_link(&path, &other).unwrap();
        assert!(read::<String>(root, 7, NOTE).is_err());
        fs::remove_file(&path).unwrap();
        symlink(&other, &path).unwrap();
        assert!(read::<String>(root, 7, NOTE).is_err());
        fs::remove_file(&path).unwrap();
        fs::write(&path, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(read::<String>(root, 7, NOTE).is_err());
        fs::write(&path, "{broken").unwrap();
        assert!(read::<String>(root, 7, NOTE).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{broken");
    }
}
