//! Keep the native folder/file chooser on the existing settings surface.
//! A second toplevel would open behind the shell's Wayland overlay.
use super::*;
use gtk::prelude::*;
use std::path::PathBuf;

pub(super) fn location(content: &gtk::Box, exporting: bool) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_widget_name("backup-path");
    entry.set_placeholder_text(Some("Absolute path or ~/filename.json"));
    entry.set_hexpand(true);
    if exporting {
        let stamp = glib::DateTime::now_local()
            .and_then(|t| t.format("%Y%m%d-%H%M%S"))
            .map_or_else(|_| "backup".into(), |v| v.to_string());
        entry.set_text(&format!("~/aster-settings-{stamp}.json"));
    }
    let caption = if exporting { "Save as" } else { "Backup file" };
    if let Some(a) = entry.accessible() {
        a.set_name(caption);
    }
    let row = ui::hbox(9);
    row.pack_start(&entry, true, true, 0);
    let browse = ui::button("Browse…", "secondary");
    browse.set_widget_name("backup-browse");
    row.add(&browse);
    content.add(&ui::label(caption, "pref-title"));
    content.add(&row);
    browse.connect_clicked(clone!(@weak content,@weak entry=>move |b|{
        if !b.is_mapped() {return}
        let Some(root)=content.parent().and_then(|p|p.downcast::<gtk::Box>().ok()) else{return};
        choose(&root,&content,&entry,exporting);
    }));
    entry
}

pub(super) fn path(entry: &gtk::Entry) -> PathBuf {
    let text = entry.text();
    match text.strip_prefix("~/") {
        Some(name) => glib::home_dir().join(name.trim_start_matches('/')),
        None => PathBuf::from(&text),
    }
}

fn choose(root: &gtk::Box, content: &gtk::Box, entry: &gtk::Entry, exporting: bool) {
    let page = ui::vbox(10);
    let bar = ui::hbox(8);
    let (caption, action) = if exporting {
        ("Choose destination", gtk::FileChooserAction::SelectFolder)
    } else {
        ("Choose backup", gtk::FileChooserAction::Open)
    };
    bar.pack_start(&ui::label(caption, "pref-title"), true, true, 0);
    let cancel = ui::button("Cancel", "secondary");
    cancel.set_widget_name("backup-picker-cancel");
    let accept = ui::button("Choose", "primary");
    accept.set_widget_name("backup-picker-accept");
    accept.set_sensitive(false);
    bar.add(&cancel);
    bar.add(&accept);
    page.add(&bar);

    let files = gtk::FileChooserWidget::new(action);
    files.set_local_only(true);
    files.set_create_folders(false);
    files.set_select_multiple(false);
    if !exporting {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("JSON settings"));
        filter.add_pattern("*.[jJ][sS][oO][nN]");
        files.add_filter(filter);
    }
    let view = ui::scroll(&files);
    view.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    view.set_size_request(410, 305);
    view.style_context().add_class("aster-files");
    page.add(&view);
    files.set_current_folder(glib::home_dir());
    files.connect_selection_changed(
        clone!(@weak accept=>move |f|accept.set_sensitive(f.filename().is_some())),
    );
    files.connect_file_activated(
        clone!(@weak accept=>move |_|if accept.is_sensitive(){accept.clicked()}),
    );

    // The old form is detached, not rebuilt, so cancelling preserves all
    // checkboxes. Never act on a selection delivered after this page left.
    let filename = path(entry)
        .file_name()
        .map(|v| v.to_owned())
        .unwrap_or_else(|| "aster-settings.json".into());
    for (button, accepted) in [(&accept, true), (&cancel, false)] {
        button.connect_clicked(clone!(@weak root,@weak page,@weak entry,@weak files,@strong content,@strong filename=>move |b|{
            if !b.is_mapped() || !b.is_sensitive(){return}
            let selection=if accepted {files.filename()}else{None};
            if let Some(path)=selection{
                let target=if exporting{path.join(&filename)}else{path};
                entry.set_text(&target.to_string_lossy());
            }
            root.remove(&page);
            root.add(&content);
            content.show_all();
            entry.grab_focus();
        }));
    }
    page.connect_map(clone!(@weak cancel,@weak files=>move |page|{
        let Some(window)=page.toplevel() else{return};
        let group=gio::SimpleActionGroup::new();
        let back=gio::SimpleAction::new("cancel",None);
        back.connect_activate(clone!(@weak cancel=>move |_,_|cancel.clicked()));
        group.add_action(&back);
        window.insert_action_group("aster-picker",Some(&group));
        files.grab_focus();
    }));
    page.connect_unmap(|page| {
        if let Some(window) = page.toplevel() {
            window.insert_action_group("aster-picker", gio::ActionGroup::NONE);
        }
    });
    root.remove(content);
    root.add(&page);
    page.show_all();
}
