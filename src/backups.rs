//! Portable Aster preferences. Only a closed set of non-executable options
//! is transferable. The shell owns the exclusive profile lock on startup.
mod files;
mod picker;
mod recovery;
mod schema;
mod selection;
#[cfg(test)]
mod tests;
pub(crate) mod timeline;

use crate::{config, locale::tr, ui};
use glib::clone;
use gtk::prelude::*;
use recovery::Plan;
use schema::{Group, Snapshot, GROUPS};
use selection::Selection;
use std::{cell::Cell, rc::Rc};

type Result<T> = std::result::Result<T, String>;

/// Main calls this exactly once after acquiring the directory lock and
/// before constructing the shell's long-lived in-memory preferences.
pub(crate) fn startup() -> Option<String> {
    recovery::start(&config::directory())
        .unwrap_or_else(|reason| Some(format!("Restore needs attention. {reason}")))
}

pub(crate) fn panel() -> gtk::Widget {
    let root = ui::vbox(0);
    root.style_context().add_class("backups");
    home(&root, true, "");
    root.upcast()
}

fn form(root: &gtk::Box) -> gtk::Box {
    for old in root.children() {
        root.remove(&old);
    }
    let content = ui::vbox(14);
    root.add(&content);
    content
}

fn action(label: &str, id: &str, primary: bool) -> gtk::Button {
    let b = ui::button(tr(label), if primary { "primary" } else { "secondary" });
    b.set_widget_name(&format!("backup-{id}"));
    b
}

fn notice(content: &gtk::Box, message: &str) -> gtk::Label {
    let status = ui::paragraph(tr(message), "accent");
    status.set_widget_name("backup-notice");
    status.set_no_show_all(true);
    status.set_visible(!message.is_empty());
    content.add(&status);
    status
}

fn error(status: &gtk::Label, message: &str) {
    status.style_context().remove_class("accent");
    status.style_context().add_class("warning");
    status.set_text(message);
    status.show();
}

fn stamp(snapshot: &Snapshot) -> String {
    glib::DateTime::from_unix_local(snapshot.exported_at)
        .and_then(|date| date.format("%d %b %Y · %H:%M:%S %Z"))
        .map_or_else(|_| tr("Date unavailable").into(), |s| s.to_string())
}

/// Both export and restore use identical groups. On review, each row
/// also shows how many saved preferences would change. An unreadable
/// group stays unavailable without blocking independent, valid groups.
fn choices(
    content: &gtk::Box,
    groups: &[Group],
    button: &gtk::Button,
    comparisons: Option<&[Result<Vec<String>>]>,
) -> impl Fn() -> Vec<Group> {
    let list = ui::preferences::group("");
    let top = ui::hbox(10);
    top.pack_start(
        &ui::label(
            if comparisons.is_some() {
                tr("Groups to Restore")
            } else {
                tr("Groups to Export")
            },
            "pref-title",
        ),
        true,
        true,
        0,
    );
    let amount = ui::label("", "pref-value");
    amount.set_widget_name("backup-selected");
    top.add(&amount);
    list.add(&top);
    let count = Rc::new(Cell::new(0usize));
    let total = groups.len();
    let update = Rc::new(clone!(@weak button, @weak amount => move |n| {
        amount.set_text(&format!("{n} {} {total} {}", tr("of"), tr("selected")));
        button.set_sensitive(n > 0);
    }));
    let mut rows = Vec::new();
    for (index, &group) in groups.iter().enumerate() {
        let (title, subtitle) = group.label();
        let (title, subtitle) = (tr(title), tr(subtitle));
        let check = gtk::CheckButton::new();
        check.set_widget_name(&format!("backup-check-{}", group.files()[0]));
        if let Some(a) = check.accessible() {
            a.set_name(title);
            a.set_description(subtitle);
        }
        let item = ui::vbox(2);
        item.set_margin_start(5);
        let heading = ui::hbox(8);
        heading.pack_start(&ui::label(title, "backup-label"), true, true, 0);
        let comparison = comparisons.map(|rows| &rows[index]);
        if let Some(Ok(changes)) = comparison {
            let summary = match changes.len() {
                0 => ui::label(tr("Matches"), "pref-help"),
                1 => ui::label(tr("1 change"), "pref-value"),
                n => ui::label(&format!("{n} {}", tr("changes")), "pref-value"),
            };
            summary.set_widget_name(&format!("backup-diff-{}", group.files()[0]));
            heading.add(&summary);
        }
        item.add(&heading);
        if let Some(Err(message)) = comparison {
            item.add(&ui::paragraph(message, "warning"));
            check.set_sensitive(false);
        } else {
            item.add(&ui::paragraph(subtitle, "pref-help"));
            check.set_active(true);
            count.set(count.get() + 1);
        }
        check.add(&item);
        check.connect_toggled(clone!(@strong count, @strong update => move |b| {
            let n = count.get();
            count.set(if b.is_active() { n + 1 } else { n.saturating_sub(1) });
            update(count.get());
        }));
        list.add(&check);
        rows.push((group, check));
    }
    update(count.get());
    content.add(&list);
    move || {
        rows.iter()
            .filter(|(_, check)| check.is_active() && check.is_sensitive())
            .map(|(group, _)| *group)
            .collect()
    }
}

fn home(root: &gtk::Box, exporting: bool, message: &str) {
    let content = form(root);
    let plan = Plan::load(&config::directory());
    let nav = ui::hbox(8);
    for (name, label, save) in [("export", "Export", true), ("restore", "Restore", false)] {
        let b = action(label, name, false);
        if save == exporting {
            b.style_context().add_class("backup-active");
        }
        b.connect_clicked(
            clone!(@weak root=>move |b|if b.is_mapped() && save != exporting {home(&root,save,"")}),
        );
        nav.add(&b);
    }
    if let Ok(plan) = &plan {
        if let Some(previous) = plan.undo.clone().filter(|_| plan.pending.is_none()) {
            let only = plan.undo_fields.clone();
            let undo = action("Review Undo", "undo", false);
            undo.connect_clicked(
                clone!(@weak root=>move |b|if b.is_mapped(){review(&root,previous.clone(),true,only.clone())}),
            );
            nav.pack_end(&undo, false, false, 0);
        }
    }
    content.add(&nav);
    if !message.is_empty() {
        let text = ui::paragraph(tr(message), "accent");
        text.set_widget_name("backup-success");
        content.add(&text);
    }
    let blocked = match plan {
        Err(reason) => {
            content.add(&ui::paragraph(&reason, "warning"));
            true
        }
        Ok(plan) if plan.recovery.is_some() => {
            content.add(&ui::paragraph(tr("Recovery is incomplete. Check your profile permissions and free space, then restart Aster."),"warning"));
            true
        }
        Ok(plan) if plan.pending.is_some() => {
            let pending = plan.pending.unwrap();
            let explanation = if plan.pending_fields.is_empty() {
                tr("Reopen this profile to apply these groups.").to_owned()
            } else {
                format!(
                    "{} · {}",
                    timeline::count(plan.pending_fields.0.len()),
                    tr("Reopen this profile to apply only the selected settings.")
                )
            };
            let note = ui::hbox(10);
            note.style_context().add_class("pref-group");
            let groups = pending
                .groups()
                .into_iter()
                .map(|g| tr(g.label().0))
                .collect::<Vec<_>>()
                .join(", ");
            let text = ui::paragraph(
                &format!(
                    "{} · {}\n{groups}\n{}",
                    tr("Restore scheduled"),
                    stamp(&pending),
                    explanation
                ),
                "pref-value",
            );
            text.set_widget_name("backup-pending");
            note.pack_start(&text, true, true, 0);
            let cancel = action("Cancel Restore", "cancel", false);
            cancel.set_valign(gtk::Align::Center);
            cancel.connect_clicked(clone!(@weak root,@weak text=>move |b|{
                if !b.is_mapped(){return}
                match Plan::cancel(&config::directory()){
                    Ok(())=>home(&root,true,"Scheduled restore cancelled."),
                    Err(e)=>error(&text,&e),
                }
            }));
            note.add(&cancel);
            content.add(&note);
            true
        }
        Ok(_) => false,
    };
    content.add(&ui::paragraph(
        tr("Only saved preferences transfer. Projects, paths, pins, notes, clipboard history, credentials, commands and AI data stay out."),
        "pref-help",
    ));
    if !exporting && blocked {
        root.show_all();
        return;
    }
    let button = if exporting {
        action("Save Backup", "save", true)
    } else {
        action("Review Backup", "review", true)
    };
    let selected = exporting.then(|| choices(&content, &GROUPS, &button, None));
    let path = picker::location(&content, exporting);
    let row = ui::hbox(10);
    row.pack_start(
        &ui::paragraph(
            if exporting {
                tr("A new JSON file. Existing files stay untouched.")
            } else {
                tr("Review the groups before scheduling a restore.")
            },
            "pref-help",
        ),
        true,
        true,
        0,
    );
    row.pack_end(&button, false, false, 0);
    let status = notice(&content, "");
    content.add(&row);
    path.connect_activate(clone!(@weak button=>move |_|if button.is_sensitive(){button.clicked()}));
    button.connect_clicked(clone!(@weak root,@weak content,@weak status,@weak path=>move |b|{
        if !b.is_mapped()||!b.is_sensitive(){return}
        let groups=selected.as_ref().map(|f|f());
        let file=picker::path(&path);
        let profile=config::directory();
        content.set_sensitive(false);
        status.set_text(tr(if exporting { "Saving backup…" } else { "Reading backup…" }));
        status.show();
        // A user-selected local path may be on a slow removable volume.
        // Keep filesystem work off GTK and don't revisit a closed page.
        glib::MainContext::default().spawn_local(clone!(@weak root,@weak content,@weak status=>async move{
            let result=gio::spawn_blocking(move ||{
                if let Some(groups)=groups{
                    let snapshot=recovery::collect(&profile,&groups)?;
                    files::export(&profile,&file,&snapshot)?;
                    Ok(snapshot)
                }else{files::import(&file)}
            }).await.unwrap_or_else(|_|Err("Could not finish the backup operation.".into()));
            content.set_sensitive(true);
            if content.parent().is_none(){return}
            match result{
                Ok(snapshot) if exporting=>{
                    status.style_context().remove_class("warning");
                    status.style_context().add_class("accent");
                    status.set_text(&format!("{} · {}", tr("Backup saved"), stamp(&snapshot)));
                }
                Ok(snapshot)=>review(&root,snapshot,false, Selection::default()),
                Err(e)=>error(&status,&e),
            }
        }));
    }));
    root.show_all();
}

/// Compare only the same allowlisted, typed values that can be restored.
/// Unchecked groups still appear in the inspector for review. A launcher's
/// private pins or a project's paths can never enter this comparison.
fn compare(current: &Snapshot, next: &Snapshot, group: Group) -> Vec<String> {
    if matches!(group, Group::Canvas | Group::Transfers | Group::Switching) {
        // The current projection has exactly this group's documents. Use
        // the same names, switcher choices and units as Desktop Time Machine.
        return timeline::compare(current, next)
            .into_iter()
            .map(|change| format!("{}    {}", change.label(), change.values()))
            .collect();
    }
    let describe = |value: &serde_json::Value| match value {
        serde_json::Value::Null => tr("Default").into(),
        serde_json::Value::Bool(true) => tr("On").into(),
        serde_json::Value::Bool(false) => tr("Off").into(),
        serde_json::Value::String(s) => s.replace('_', " "),
        _ => value.to_string(),
    };
    let mut differences = Vec::new();
    for &file in group.files() {
        for (name, value) in &next.settings[file] {
            let saved = &current.settings[file][name];
            if saved != value {
                if group == Group::Appearance {
                    // Compare readable fields instead of showing a JSON object.
                    for (field, title) in [
                        ("/tone", "Base color"),
                        ("/accent", "Accent color"),
                        ("/glass/enabled", "Enable glass effects"),
                        ("/glass/transparency", "Transparency"),
                        ("/glass/blur", "Background blur"),
                        ("/glass/reflection", "Reflection"),
                        ("/glass/shadow", "Shadow"),
                        ("/decorations/style", "Button style"),
                        ("/decorations/side", "Buttons"),
                        ("/decorations/radius", "Corner radius"),
                        ("/decorations/height", "Title bar height"),
                    ] {
                        let before = saved.pointer(field).unwrap_or(&serde_json::Value::Null);
                        let after = value.pointer(field).unwrap_or(&serde_json::Value::Null);
                        if before != after {
                            differences.push(format!(
                                "{}    {} → {}",
                                tr(title),
                                describe(before),
                                describe(after)
                            ));
                        }
                    }
                    continue;
                }
                // Profiles are stored as an array, but a reviewer needs
                // to see exactly which view will change. Only present the
                // entries that differ. An absent array restores defaults.
                if group == Group::Lumen && name == "profiles" {
                    let profile = |p: &serde_json::Value| match p["size"].as_u64() {
                        Some(n) => format!("{}/4, {}", n + 1, describe(&p["spacing"])),
                        None => describe(p),
                    };
                    for (i, mode) in schema::VIEW_MODES.iter().enumerate() {
                        if saved[i] != value[i] {
                            differences.push(format!(
                                "{mode} · size, spacing    {} → {}",
                                profile(&saved[i]),
                                profile(&value[i])
                            ));
                        }
                    }
                    continue;
                }
                let setting = name.replace('_', " ").replace('.', " · ");
                let prefix = if group.files().len() > 1 {
                    format!("{} · ", file.replace('-', " "))
                } else {
                    String::new()
                };
                differences.push(format!(
                    "{prefix}{setting}    {} → {}",
                    describe(saved),
                    describe(value)
                ));
            }
        }
    }
    differences
}

fn review(root: &gtk::Box, snapshot: Snapshot, undo: bool, only: Selection) {
    let content = form(root);
    let loading = ui::label(tr("Comparing saved preferences…"), "pref-help");
    content.add(&loading);
    root.show_all();
    let profile = config::directory();
    // A tool-window backup spans several preference files. Read them off
    // the GTK thread. The real transaction preflights again under the lock.
    glib::MainContext::default().spawn_local(
        clone!(@weak root, @weak content, @weak loading => async move {
            let result = gio::spawn_blocking(move || {
                // A selective undo compares only the fields originally restored,
                // even if other settings in that group have since changed.
                let snapshot = if only.is_empty() { snapshot } else {
                    let current = recovery::collect(&profile, &snapshot.groups()).ok()?;
                    only.apply(&snapshot, &current).ok()?
                };
                let rows = snapshot.groups().into_iter().map(|group| {
                    (group, recovery::collect(&profile, &[group]))
                }).collect::<Vec<_>>();
                Some((snapshot, rows, only))
            }).await;
            if content.parent().is_none(){ return; }
            let Ok(Some((snapshot, rows, only))) = result else {
                home(&root, false, "Could not compare the saved preferences.");
                return;
            };
            // Locale preferences are thread-local. Format only the resulting
            // typed, approved values here after the worker has finished all IO.
            let comparisons = rows.into_iter().map(|(group, current)| {
                current.map(|values| compare(&values, &snapshot, group))
            }).collect();
            content.remove(&loading);
            review_ready(&root, &content, snapshot, comparisons, undo, only);
        }),
    );
}

fn inspect(content: &gtk::Box, title: &str, hint: &str, raw: &str) {
    let details = gtk::Expander::new(Some(tr(title)));
    let text = gtk::TextView::new();
    text.set_editable(false);
    text.set_monospace(true);
    text.set_wrap_mode(gtk::WrapMode::WordChar);
    text.set_cursor_visible(false);
    let view = ui::scroll(&text);
    view.set_height_request(174);
    text.buffer().unwrap().set_text(raw);
    let values = ui::vbox(6);
    values.add(&ui::paragraph(tr(hint), "pref-help"));
    values.add(&view);
    details.add(&values);
    content.add(&details);
}

fn review_ready(
    root: &gtk::Box,
    content: &gtk::Box,
    snapshot: Snapshot,
    comparisons: Vec<Result<Vec<String>>>,
    undo: bool,
    only: Selection,
) {
    let heading = ui::hbox(9);
    heading.add(&ui::icon("aster-restore", 19));
    heading.pack_start(
        &ui::label(
            tr(if undo {
                "Undo Last Restore"
            } else {
                "Review Backup"
            }),
            "pref-title",
        ),
        true,
        true,
        0,
    );
    heading.add(&ui::short(&stamp(&snapshot), "pref-value", 32));
    content.add(&heading);
    content.add(&ui::paragraph(
        tr(if only.is_empty() {
            "Selected groups replace their saved settings on the next start. Unset options return to defaults. Aster keeps one undo point."
        } else {
            "Undo changes only the settings restored by Desktop Time Machine in the selected groups."
        }),
        "pref-help",
    ));
    let confirm = action(
        if undo {
            "Undo on Next Start"
        } else {
            "Restore on Next Start"
        },
        "confirm",
        true,
    );
    let groups = snapshot.groups();
    let selected = choices(content, &groups, &confirm, Some(&comparisons));
    let changes = groups
        .iter()
        .zip(&comparisons)
        .filter_map(|(group, differences)| {
            let values = differences.as_ref().ok()?;
            (!values.is_empty()).then(|| format!("{}\n{}", tr(group.label().0), values.join("\n")))
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    if !changes.is_empty() {
        inspect(
            content,
            "Compare with Saved Settings",
            "Saved value → backup value for all groups. Only checked groups will be restored.",
            &changes,
        );
    }
    let raw = serde_json::to_string_pretty(&snapshot.settings).unwrap_or_default();
    inspect(
        content,
        "Inspect All Values in This Backup",
        "A null value restores the default for that setting.",
        &raw,
    );
    let row = ui::hbox(8);
    let cancel = action("Cancel", "back", false);
    cancel.connect_clicked(clone!(@weak root=>move |b|if b.is_mapped(){home(&root,undo,"")}));
    row.add(&cancel);
    row.pack_end(&confirm, false, false, 0);
    let status = notice(content, "");
    content.add(&row);
    confirm.connect_clicked(clone!(@weak root,@weak status=>move |b|{
        if !b.is_mapped()||!b.is_sensitive(){return}
        match snapshot.selected(&selected()).and_then(|next| {
            if only.is_empty() { Plan::queue(&config::directory(), next) }
            else {
                let limited = only.for_snapshot(&next);
                if limited.is_empty() { return Err(tr("Select a setting to restore.").into()); }
                Plan::queue_selection(&config::directory(), next, limited)
            }
        }){
            Ok(())=>home(&root,false,""),
            Err(e)=>error(&status,&e),
        }
    }));
    root.show_all();
}
