//! The page only displays saved, typed preferences. No screenshot, window
//! title, or clipboard content is read, even when positions are requested.
mod review;
mod watch;
pub(super) use watch::Watch;

use super::{
    settings::{toggle, windows},
    Shell,
};
use crate::{
    backups::timeline::{self, count, Arrangement, Edit, Point, Review, View},
    config,
    locale::{self, tr},
    ui::{
        self,
        preferences::{
            self,
            form::{action, check, note, row, status},
        },
    },
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

const FAILED: &str = "Could not finish the checkpoint operation. Try again.";

struct Page {
    root: glib::WeakRef<gtk::Box>,
    shell: Weak<Shell>,
    session: u64,
    project: u64,
    busy: Cell<bool>,
    draft: RefCell<String>,
    positions: Cell<bool>,
    automatic: glib::WeakRef<gtk::CheckButton>,
    name_input: glib::WeakRef<gtk::Entry>,
    include: glib::WeakRef<gtk::CheckButton>,
    refresh: glib::WeakRef<gtk::Button>,
    search: Cell<Option<&'static str>>,
    return_index: Cell<Option<usize>>,
    note: gtk::Label,
    body: gtk::Box,
}

impl Shell {
    pub(in crate::shell) fn timeline_panel(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(10);
        root.set_widget_name("timeline");
        let page = Rc::new(Page {
            root: root.downgrade(),
            shell: Rc::downgrade(self),
            session: self.workspace_session.get(),
            project: self.project().id,
            busy: Cell::new(false),
            return_index: Cell::new(None),
            note: status("timeline-status"),
            body: ui::vbox(12),
            draft: RefCell::default(),
            positions: Cell::new(false),
            automatic: glib::WeakRef::new(),
            search: Cell::new(None),
            name_input: glib::WeakRef::new(),
            include: glib::WeakRef::new(),
            refresh: glib::WeakRef::new(),
        });
        root.add(&page.note);
        root.add(&page.body);
        // The page owns the callbacks. They only keep weak references to
        // the page, so navigation releases every unsaved choice.
        root.connect_destroy(glib::clone!(@strong page => move |_|page.busy.set(true)));
        // Search may complete before the initial asynchronous disk read.
        preferences::on_search(
            &root,
            glib::clone!(@weak page=>move |q|page.reveal(search_target(q))),
        );
        page.update(Edit::Open, "", None);
        root.upcast()
    }
}

fn search_target(query: &str) -> &'static str {
    let query = query.to_lowercase();
    if query.contains("auto") {
        "auto"
    } else if ["position", "posici", "window", "ventana", "arrangement"]
        .iter()
        .any(|word| query.contains(word))
    {
        "positions"
    } else if [
        "history",
        "historial",
        "timeline",
        "compare",
        "comparar",
        "restore",
        "restaurar",
    ]
    .iter()
    .any(|word| query.contains(word))
    {
        "refresh"
    } else {
        "name"
    }
}

fn group(title: &str) -> gtk::Box {
    let group = preferences::group("");
    group.add(&ui::paragraph(title, "pref-title"));
    group
}

fn stamp(point: &Point) -> String {
    let Ok(at) = glib::DateTime::from_unix_local(point.timestamp()) else {
        return tr("Date unavailable").into();
    };
    format!(
        "{} · {}",
        locale::date(&at, "%b %-d %Y"),
        locale::timestamp_seconds(&at)
    )
}

fn title(point: &Point) -> String {
    if point.name.is_empty() {
        tr(if point.automatic {
            "Automatic checkpoint"
        } else {
            "Manual checkpoint"
        })
        .into()
    } else {
        point.name.clone()
    }
}

fn focus(widget: &impl IsA<gtk::Widget>) {
    focus_with_notice(widget, None);
}

fn focus_with_notice(widget: &impl IsA<gtk::Widget>, notice: Option<&gtk::Label>) {
    let weak = widget.downgrade();
    let notice = notice.map(|label| label.downgrade());
    glib::idle_add_local_once(move || {
        if let Some(target) = weak.upgrade().filter(|w| w.is_mapped() && w.is_sensitive()) {
            target.grab_focus();
            // GTK can focus a 1×1 row before its new page has a scroll
            // range. Recheck once after layout, without taking focus back
            // from someone who has already moved to the next control.
            let laid_out = Cell::new(false);
            target.add_tick_callback(move |target, _| {
                if !target.is_focus() || !target.is_mapped() {
                    return glib::ControlFlow::Break;
                }
                if !laid_out.replace(true) {
                    return glib::ControlFlow::Continue;
                }
                let scroll = target
                    .ancestor(gtk::ScrolledWindow::static_type())
                    .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok());
                if let Some(scroll) = scroll {
                    let adjustment = scroll.vadjustment();
                    if let Some((_, y)) = target.translate_coordinates(&scroll, 0, 0) {
                        let mut top = adjustment.value() + f64::from(y);
                        let bottom = top + f64::from(target.allocated_height());
                        if let Some((_, offset)) = notice
                            .as_ref()
                            .and_then(|l| l.upgrade())
                            .and_then(|l| l.translate_coordinates(target, 0, 0))
                        {
                            let start = top + f64::from(offset);
                            if bottom - start + 8. <= adjustment.page_size() {
                                top = top.min(start);
                            }
                        }
                        adjustment.clamp_page((top - 4.).max(0.), bottom + 4.);
                    }
                }
                glib::ControlFlow::Break
            });
        }
    });
}

impl Page {
    fn reveal(&self, target: &'static str) {
        if self.busy.get() {
            self.search.set(Some(target));
            return;
        }
        let widget = match target {
            "positions" => self.include.upgrade().map(|w| w.upcast::<gtk::Widget>()),
            "auto" => self.automatic.upgrade().map(|w| w.upcast()),
            "refresh" => self.refresh.upgrade().map(|w| w.upcast()),
            "name" => None,
            _ => return,
        };
        if let Some(w) = widget.filter(|w| w.is_sensitive()) {
            focus(&w);
        } else if let Some(name) = self.name_input.upgrade() {
            focus(&name);
        }
    }

    // Presentation Mode hides the whole editor but keeps its draft.
    // Complete reads while covered, and require visibility before writes.
    fn attached(&self) -> Option<Rc<Shell>> {
        let root = self.root.upgrade()?;
        self.shell.upgrade().filter(|shell| {
            root.parent().is_some()
                && shell.workspace_session.get() == self.session
                && shell.project().id == self.project
        })
    }

    fn current(&self) -> Option<Rc<Shell>> {
        self.attached().filter(|shell| !shell.presenting())
    }

    fn start(&self) -> bool {
        if self.current().is_none() || self.busy.replace(true) {
            return false;
        }
        self.body.set_sensitive(false);
        self.message("", false);
        true
    }

    fn finish(&self) {
        self.busy.set(false);
        self.body.set_sensitive(true);
    }

    fn message(&self, message: &str, error: bool) {
        let css = self.note.style_context();
        for class in ["warning", "accent"] {
            css.remove_class(class);
        }
        css.add_class(if error { "warning" } else { "accent" });
        self.note.set_text(message);
        self.note.set_visible(!message.is_empty());
    }

    fn reset(&self) {
        for child in self.body.children() {
            self.body.remove(&child);
        }
    }

    fn update(
        self: &Rc<Self>,
        edit: Edit,
        notice: &'static str,
        restore_focus: Option<&'static str>,
    ) {
        if self.busy.replace(true) {
            return;
        }
        self.body.set_sensitive(false);
        self.message(tr("Reading checkpoints…"), false);
        let root = config::directory();
        let page = Rc::downgrade(self);
        let owner = self.shell.clone();
        let saved = matches!(edit, Edit::Save(..));
        let rollback = if let Edit::Automatic(active) = &edit {
            Some(!*active)
        } else {
            None
        };
        glib::MainContext::default().spawn_local(async move{
            let result=gio::spawn_blocking(move||timeline::update(&root,edit)).await.unwrap_or_else(|_|Err(FAILED.into()));
            // Monitoring belongs to the shell. The user can navigate away
            // as soon as they toggle automatic checkpoints.
            if let (Ok(view),Some(shell))=(&result,owner.upgrade()){
                shell.watch_timeline(view.history.automatic);
            }
            let Some(this)=page.upgrade() else { return; };
            if let (Err(_),Some(old),Some(button))=(&result,rollback,this.automatic.upgrade()){
                button.set_active(old);
                focus(&button);
            }
            this.finish();
            let Some(shell)=this.attached() else {return;};
            let message=match result {
                Ok(view)=>{
                    if view.deletion_refused {
                        let target = if view.history.points.is_empty() { "refresh" } else { "first" };
                        this.message("",false);
                        this.home(&shell,view,Some(target));
                        return;
                    }
                    if saved {
                        this.draft.borrow_mut().clear();
                        this.positions.set(false);
                    }
                    this.home(&shell,view,restore_focus);
                    if shell.timeline.failed.get(){
                        this.message(tr("Automatic checkpoints are unavailable. Check your profile and try again."),true);
                        return;
                    }
                    this.message(tr(notice),false);
                    return;
                }
                Err(message)=>message,
            };
            this.message(tr(&message),true);
            if this.body.children().is_empty(){
                let retry=action("timeline-retry","Retry",false);
                retry.connect_clicked(glib::clone!(@weak this=>move |_|this.update(Edit::Open,"",Some("name"))));
                this.body.add(&retry);
                retry.show_all();
            }
        });
    }

    fn save(self: &Rc<Self>, name: String, positions: bool) {
        let Some(shell) = self.current() else {
            return;
        };
        // Only the Home launcher's layout and Home wallpaper playback
        // are part of a profile checkpoint. Leave project drafts alone.
        if shell.taskbar().try_flush().is_err()
            || self.project == 0
                && (shell.launcher.flush_for_switch().is_err()
                    || shell.board.flush_for_switch().is_err())
        {
            self.message(tr("Some settings are still unsaved. Check free space and permissions, then try again."),true);
            return;
        }
        if !positions {
            self.update(Edit::Save(name, None), "Checkpoint saved.", Some("first"));
            return;
        }
        if !self.start() {
            return;
        }
        self.message(tr("Reading window positions…"), false);
        let weak = Rc::downgrade(self);
        windows::positions(move |result| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            this.finish();
            if this.current().is_none() {
                this.message(tr("Checkpoint interrupted. Try saving again."), true);
                return;
            }
            match result {
                Some(slots) if crate::shell::valid_layout(&slots) => {
                    let arrangement = Arrangement {
                        project: this.project,
                        slots,
                    };
                    this.update(
                        Edit::Save(name, Some(arrangement)),
                        "Checkpoint saved.",
                        Some("first"),
                    );
                }
                Some(slots) if slots.is_empty() => this.message(
                    tr("Open a floating window or uncheck window positions to save just settings."),
                    true,
                ),
                _ => this.message(tr("Window management is unavailable. Try Refresh."), true),
            }
        });
    }

    fn home(self: &Rc<Self>, shell: &Rc<Shell>, view: View, restore_focus: Option<&'static str>) {
        self.reset();
        if view.blocked || view.pending {
            let group = group(tr("Restore status"));
            let text = if view.blocked {
                tr("Open Backup & Restore to check the recovery plan.").to_owned()
            } else if view.selected > 0 {
                format!("{} · {}", tr("Restore on next start"), count(view.selected))
            } else {
                tr("Another restore is scheduled in Backup & Restore.").into()
            };
            group.add(&note(&text));
            if view.selected > 0 && !view.blocked {
                let cancel = action("timeline-cancel", "Cancel Restore", false);
                cancel.connect_clicked(glib::clone!(@weak self as page => move |b|{
                    if b.is_mapped() && page.current().is_some(){
                        match timeline::cancel(&config::directory()) {
                            Ok(())=>page.update(Edit::Open,"Scheduled restore cancelled.",Some("name")),
                            Err(e)=>page.message(tr(&e),true)
                        }
                    }
                }));
                group.add(&cancel);
                if restore_focus == Some("pending") {
                    focus(&cancel);
                }
            }
            self.body.add(&group);
        }
        let form = group(tr("New checkpoint"));
        let name = gtk::Entry::new();
        name.set_widget_name("timeline-name");
        name.set_max_length(48);
        name.set_width_chars(8);
        name.set_height_request(44);
        name.set_text(&self.draft.borrow());
        name.connect_changed(glib::clone!(@weak self as page=>move |entry|{page.draft.replace(entry.text().into());}));
        form.add(&ui::paragraph(
            tr("Checkpoint name (optional)"),
            "pref-caption",
        ));
        ui::accessible_name(&name, tr("Checkpoint name (optional)"));
        let save = action("timeline-save", "Save Checkpoint", true);
        let line = row();
        line.pack_start(&name, true, true, 0);
        line.add(&save);
        form.add(&line);
        let available = windows::can_arrange();
        let windows = check(
            "timeline-positions",
            "Include window positions in this workspace",
            available && self.positions.get(),
        );
        windows.connect_toggled(
            glib::clone!(@weak self as page=>move |b|page.positions.set(b.is_active())),
        );
        windows.set_sensitive(available);
        form.add(&windows);
        form.add(&note(if available{
            "Positions include app and display IDs for up to 32 floating windows. Aster never takes a screenshot."
        }else{
            "Use an Aster login to include open windows. Settings are available in this preview."
        }));
        save.set_sensitive(view.history.manual() < timeline::MANUAL);
        if !save.is_sensitive() {
            form.add(&note(
                "Remove a manual checkpoint to make room for another.",
            ));
        }
        save.connect_clicked(glib::clone!(@weak self as page,@weak name,@weak windows=>move |b|{
            if b.is_sensitive() && b.is_mapped(){page.save(name.text().into(),windows.is_active());}
        }));
        name.connect_activate(
            glib::clone!(@weak save=>move |_|if save.is_sensitive(){save.clicked()}),
        );
        let (automatic,_)=toggle("timeline-auto","Automatic checkpoints",
            "Save settings after changes. Keep the latest 24 automatic and up to 12 manual checkpoints.");
        automatic.set_active(view.history.automatic);
        self.automatic.set(Some(&automatic));
        automatic.set_sensitive(!crate::session::recovery());
        if crate::session::recovery() {
            form.add(&note("Automatic checkpoints are paused in Safe Mode."));
        }
        automatic.connect_toggled(glib::clone!(@weak self as page=>move|b|{
            if b.is_mapped() && b.is_sensitive() && page.current().is_some() {
                page.update(Edit::Automatic(b.is_active()),if b.is_active(){"Automatic checkpoints enabled."}else{"Automatic checkpoints paused."}, Some("auto"));
            }
        }));
        form.add(&automatic);
        self.body.add(&form);
        let head = row();
        let heading = ui::paragraph(tr("Timeline"), "pref-title");
        head.pack_start(&heading, true, true, 0);
        let refresh = action("timeline-refresh", "Refresh", false);
        refresh.connect_clicked(
            glib::clone!(@weak self as page=>move |_|page.update(Edit::Open,"",Some("refresh"))),
        );
        head.add(&refresh);
        self.body.add(&head);
        // Keep the explanation beside the returned focus. The page's
        // usual status at the top scrolls out of view with larger text.
        let refreshed = view.deletion_refused.then(|| {
            let warning = status("timeline-refreshed");
            warning.style_context().add_class("warning");
            self.body.add(&warning);
            warning.show();
            warning.set_text(tr("Timeline updated. Nothing was deleted."));
            warning
        });
        self.name_input.set(Some(&name));
        self.include.set(Some(&windows));
        self.refresh.set(Some(&refresh));
        if let Some(target) = self.search.take().or(restore_focus) {
            self.reveal(target);
        }
        let ids = view.ids();
        let return_index = self.return_index.take();
        if view.history.points.is_empty() {
            self.body.add(&note(
                "Save a checkpoint to compare settings or return to an earlier window layout.",
            ));
        }
        for (index, point) in view.history.points.into_iter().enumerate() {
            let link = gtk::Button::new();
            link.set_widget_name(&format!("timeline-open-{index}"));
            link.set_height_request(52);
            link.style_context().add_class("settings-link");
            let line = ui::hbox(12);
            line.add(&ui::icon(
                if point.automatic {
                    "aster-time-machine"
                } else {
                    "aster-restore"
                },
                20,
            ));
            let labels = ui::vbox(3);
            let name = title(&point);
            labels.add(&ui::paragraph(&name, "pref-caption"));
            let mut summary = stamp(&point);
            if let Some(changes) = view.changes.get(index) {
                summary.push_str(&format!(
                    " · {} {}",
                    changes.len(),
                    tr(if changes.len() == 1 {
                        "change"
                    } else {
                        "changes"
                    })
                ));
                if let Some(first) = changes
                    .first()
                    .filter(|c| changes.iter().all(|other| other.group == c.group))
                {
                    summary.push_str(&format!(" · {}", tr(first.group)));
                }
            }
            if point.arrangement.is_some() {
                summary.push_str(&format!(" · {}", tr("Window positions")));
            }
            labels.add(&note(&summary));
            line.pack_start(&labels, true, true, 0);
            line.add(&ui::icon("go-next-symbolic", 16));
            link.add(&line);
            ui::accessible_name(
                &link,
                &format!("{} · {name} · {summary}", tr("Compare checkpoint")),
            );
            let earlier = view.changes.get(index).cloned();
            link.connect_clicked(glib::clone!(@weak self as page=>move |b|if b.is_mapped(){
                page.compare(point.clone(),earlier.clone(),index);
            }));
            self.body.add(&link);
            if (restore_focus == Some("first") && index == 0) || return_index == Some(index) {
                focus_with_notice(&link, refreshed.as_ref());
            }
        }
        self.body.add(&note("Saved desktop preferences include the Home menu, panel, theme, accessibility and tool layouts. Personal files, notes, clipboard and permissions stay out."));
        let actions = row();
        let undo = action("timeline-backups", "Backup & Restore", false);
        undo.connect_clicked(
            glib::clone!(@weak shell=>move |b|if b.is_mapped(){shell.show_setting("backups")}),
        );
        actions.add(&undo);
        if !ids.is_empty() {
            let clear = action("timeline-clear", "Clear Timeline…", false);
            clear.connect_clicked(glib::clone!(@weak self as page=>move |b|if b.is_mapped(){
                page.remove(None,&ids);
            }));
            actions.add(&clear);
        }
        self.body.add(&actions);
        self.body.show_all();
    }
}
