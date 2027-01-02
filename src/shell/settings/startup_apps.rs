//! Startup Manager is scoped to Aster sign-in across all workspaces.
//! Application selection uses the same catalog as Start. Opening the page
//! or choosing an app must never launch anything.
mod helpers;
pub(in crate::shell::settings) mod insights;
#[cfg(test)]
pub(in crate::shell) use insights::install_fixture;
mod login;
mod model;

use super::*;
use crate::{
    config,
    launcher::{self, App},
    session,
};
use glib::clone;
use login::{Report, ResultKind};
use model::{Choice, Choices};
use std::path::PathBuf;

const BATCH: usize = 24;

/// Project Apps must skip both Aster’s named helpers and launcher aliases.
pub(in crate::shell) fn managed_helper(id: &str) -> bool {
    helpers::managed(id, App::installed(id).as_ref())
}

/// Only automatic, reviewed Project Apps launches supply a PID here.
pub(in crate::shell) fn project_started(pid: i32, name: &str) {
    insights::launched(pid, name, true);
}

fn startup_scroll(content: &gtk::Box) -> gtk::ScrolledWindow {
    let scroll = ui::scroll(content);
    scroll.set_widget_name("startup-list");
    ui::accessible_name(&scroll, tr("Startup Manager"));
    // A keyboard user must be able to read the last status even when
    // all visible rows are labels. Add a tab stop only on overflow.
    scroll
        .vadjustment()
        .connect_changed(clone!(@weak scroll => move |a| {
            scroll.set_can_focus(a.upper() > a.page_size() + 1.0);
        }));
    scroll
}

pub(super) fn page(shell: &Rc<Shell>) -> gtk::Widget {
    let root = ui::vbox(10);
    root.set_widget_name("startup-apps");
    root.set_margin_end(8);
    root.style_context().add_class("project-apps");
    if session::safe_mode() {
        root.add(&ui::paragraph(
            tr("Safe Mode skips startup apps. Sign in normally to edit your list."),
            "pref-help",
        ));
        root.add(&helpers::group());
        return startup_scroll(&root).upcast();
    }

    // Keep search, Add and Cancel reachable regardless of list height.
    let header = gtk::Stack::new();
    header.set_homogeneous(false);
    let saved = ui::hbox(8);
    let count = ui::short("", "pref-title", 28);
    count.set_widget_name("startup-count");
    saved.pack_start(&count, true, true, 0);
    let insights = ui::button(tr("Startup Insights"), "secondary");
    insights.set_widget_name("startup-open-insights");
    insights.set_height_request(44);
    insights.set_tooltip_text(Some(tr("Compare sign-ins and inspect current processes")));
    insights.connect_clicked(clone!(@weak shell => move |button| {
        if button.is_mapped() { shell.show_setting("startup-insights"); }
    }));
    saved.add(&insights);
    let add = ui::button(tr("Add App"), "primary");
    add.set_widget_name("startup-add");
    add.set_height_request(44);
    saved.add(&add);
    header.add_named(&saved, "saved");
    let choosing = ui::hbox(8);
    let query = gtk::SearchEntry::new();
    query.set_widget_name("startup-search");
    query.set_width_chars(10);
    query.set_max_length(255);
    query.style_context().add_class("aster-search");
    query.set_placeholder_text(Some(tr("Find an installed app")));
    ui::accessible_name(&query, tr("Find an installed app"));
    choosing.pack_start(&query, true, true, 0);
    let cancel = ui::button(tr("Cancel"), "secondary");
    cancel.set_height_request(44);
    cancel.set_widget_name("startup-cancel");
    ui::picker::bind_cancel(&cancel);
    choosing.add(&cancel);
    header.add_named(&choosing, "choose");
    root.add(&header);
    let error = ui::paragraph("", "warning");
    error.set_widget_name("startup-error");
    error.set_no_show_all(true);
    root.add(&error);
    let list = ui::vbox(7);
    list.set_margin_end(4);
    let scroll = startup_scroll(&list);
    root.pack_start(&scroll, true, true, 0);

    let view = Rc::new(Manager {
        launcher: shell.launcher.clone(),
        path: config::directory().join(model::FILE),
        choices: RefCell::default(),
        header,
        count,
        add,
        query,
        error,
        list,
        scroll: scroll.vadjustment(),
        shown: Cell::new(BATCH),
        first: glib::WeakRef::new(),
    });
    view.add.connect_clicked(clone!(@weak view => move |b| {
        if b.is_mapped() && b.is_sensitive() {
            view.error.hide();
            view.header.set_visible_child_name("choose");
            view.shown.set(BATCH);
            view.render(None);
            view.query.grab_focus();
        }
    }));
    cancel.connect_clicked(clone!(@weak view => move |b| {
        if b.is_mapped() { view.saved(None); }
    }));
    view.query
        .connect_changed(clone!(@weak view => move |entry| {
            if entry.is_mapped() {
                view.shown.set(BATCH);
                view.render(None);
            }
        }));
    view.query.connect_activate(clone!(@weak view => move |_| {
        if let Some(first) = view.first.upgrade() { first.grab_focus(); }
    }));
    let updates = view.launcher.watch(clone!(@weak view => move |change| {
        if matches!(change, launcher::Change::Catalog(_)) && view.list.is_mapped() {
            view.reload();
        }
    }));
    // The page owns both the catalog subscription and its controller.
    // Detached buttons only have weak references and cannot save old state.
    login::observe(&root, move || {
        let _keep_subscription = &updates;
        view.reload();
    });
    root.upcast()
}

struct Manager {
    launcher: Launcher,
    path: PathBuf,
    choices: RefCell<Choices>,
    header: gtk::Stack,
    count: gtk::Label,
    add: gtk::Button,
    query: gtk::SearchEntry,
    error: gtk::Label,
    list: gtk::Box,
    scroll: gtk::Adjustment,
    shown: Cell<usize>,
    first: glib::WeakRef<gtk::Button>,
}

impl Manager {
    fn reload(self: &Rc<Self>) {
        match Choices::read(&self.path) {
            Ok(choices) => {
                self.choices.replace(choices);
                let old = self
                    .controls()
                    .find(|w| w.is_focus())
                    .map(|w| w.widget_name());
                self.render(old.as_deref());
            }
            Err(_) => {
                self.header.set_visible_child_name("saved");
                self.count.set_text(tr("Startup list unavailable"));
                self.add.set_sensitive(false);
                clear(&self.list);
                self.list.add(&ui::paragraph(tr("Could not read startup-apps.json. Check the file in your Aster settings folder. Your choices have been left untouched."), "warning"));
                let retry = ui::button(tr("Try Again"), "secondary");
                retry.set_widget_name("startup-retry");
                retry.connect_clicked(clone!(@weak self as view => move |_| {
                    view.error.hide();
                    view.reload();
                    if view.add.is_sensitive() { view.add.grab_focus(); }
                }));
                self.list.add(&retry);
                self.list.add(&helpers::group());
                self.list.show_all();
            }
        }
    }

    fn controls(&self) -> impl Iterator<Item = gtk::Widget> {
        self.list
            .children()
            .into_iter()
            .filter_map(|row| row.downcast::<gtk::Box>().ok())
            .flat_map(|row| row.children())
    }

    fn saved(self: &Rc<Self>, focus: Option<&str>) {
        self.header.set_visible_child_name("saved");
        self.query.set_text("");
        self.render(focus);
        if focus.is_none() {
            self.add.grab_focus();
        }
    }

    fn edit(self: &Rc<Self>, update: impl FnOnce(&mut Choices), focus: Option<&str>) {
        let mut next = self.choices.borrow().clone();
        update(&mut next);
        let saved = self.choices.borrow().save(&self.path, &next);
        if saved.is_ok() {
            self.error.hide();
            self.choices.replace(next);
            self.saved(focus);
        } else {
            self.error.set_text(tr(
                "Could not save the change. Check your startup list and try again.",
            ));
            self.error.show();
            self.reload();
        }
    }

    fn render(self: &Rc<Self>, focus: Option<&str>) {
        clear(&self.list);
        self.first.set(gtk::Button::NONE);
        let choices = self.choices.borrow().clone();
        let apps = self.launcher.apps();
        let enabled = choices
            .apps
            .iter()
            .filter(|item| {
                item.enabled && !helpers::managed(&item.desktop_id, apps.by_id(&item.desktop_id))
            })
            .count();
        let title = if choices.apps.is_empty() {
            tr("Your Startup Apps").to_owned()
        } else {
            format!(
                "{} · {enabled} / {}",
                tr("Enabled at sign-in"),
                choices.apps.len()
            )
        };
        self.count.set_text(&title);
        self.count.set_tooltip_text(Some(&title));
        self.add.set_sensitive(choices.apps.len() < model::LIMIT);
        if self.header.visible_child_name().as_deref() == Some("choose") {
            self.candidates(&choices);
        } else {
            login::with_report(|report| self.selected(&choices, report));
        }
        self.list.show_all();
        if let Some(target) = focus.and_then(|id| self.controls().find(|w| w.widget_name() == id)) {
            target.grab_focus();
        } else {
            self.scroll.set_value(0.0);
        }
    }

    fn selected(self: &Rc<Self>, choices: &Choices, report: &Report) {
        let scope = ui::paragraph(
            tr("Checked apps open when you sign in to Aster. KDE Plasma has its own startup list."),
            "pref-help",
        );
        scope.set_widget_name("startup-scope");
        self.list.add(&scope);
        if !session::standalone() {
            self.list.add(&ui::paragraph(
                tr("Preview only. Apps never start automatically here."),
                "pref-help",
            ));
        }
        if choices.apps.is_empty() {
            let empty = ui::preferences::group(tr("No apps added"));
            empty.add(&ui::paragraph(
                tr("Choose Add App to pick an installed application."),
                "pref-help",
            ));
            self.list.add(&empty);
        }
        if choices.apps.len() == model::LIMIT {
            self.list.add(&ui::paragraph(
                tr("Remove a startup app before adding another."),
                "pref-help",
            ));
        }
        let apps = self.launcher.apps();
        for (index, choice) in choices.apps.iter().enumerate() {
            let id = &choice.desktop_id;
            let app = apps.by_id(id);
            let managed = helpers::managed(id, app);
            let name = app.map_or(id, |app| &app.name);
            let row = app_row();
            let check = gtk::CheckButton::new();
            check.set_widget_name(&format!("startup-enable-{id}"));
            check.set_height_request(44);
            // An entry saved before this helper became session-managed can
            // still be removed without rewriting the rest of the list.
            check.set_active(choice.enabled && !managed);
            check.set_sensitive(!managed);
            let result = report.requests.get(id);
            let status = match result.map(|r| r.kind) {
                _ if managed => Some((tr("Managed separately by Aster"), "pref-help")),
                _ if app.is_none() => Some((tr("Unavailable"), "warning")),
                Some(ResultKind::Failed) => Some((tr("Request failed"), "warning")),
                Some(ResultKind::Unavailable) => Some((tr("Unavailable at sign-in"), "warning")),
                Some(ResultKind::Sent) => Some((tr("Request sent"), "pref-help")),
                None => None,
            };
            let detail = status.map(|(label, class)| {
                let text = match result {
                    Some(request) if app.is_some() => {
                        format!("{label} · {}", timing(request.elapsed))
                    }
                    _ => label.to_string(),
                };
                (text, class)
            });
            check.add(&identity(app, id, detail.as_ref()));
            ui::accessible_name(&check, &format!("{} · {name}", tr("Open at sign-in")));
            if let Some(a) = check.accessible() {
                a.set_description(
                    &detail.map_or_else(|| id.clone(), |(message, _)| format!("{id} · {message}")),
                );
            }
            check.connect_toggled(clone!(@weak self as view, @strong id => move |b| {
                if !b.is_mapped() || !b.is_sensitive() { return; }
                view.edit(|list| {
                    if let Some(item) = list.apps.iter_mut().find(|app| app.desktop_id == id) {
                        item.enabled = b.is_active();
                    }
                }, Some(&b.widget_name()));
            }));
            row.pack_start(&check, true, true, 0);
            let remove = ui::icon_button(
                "list-remove-symbolic",
                &format!("{} · {name}", tr("Remove from startup")),
            );
            remove.set_widget_name(&format!("startup-remove-{id}"));
            remove.set_size_request(44, 44);
            remove.set_valign(gtk::Align::Center);
            let neighbor = choices
                .apps
                .get(index + 1)
                .or_else(|| index.checked_sub(1).and_then(|i| choices.apps.get(i)))
                .map(|item| {
                    let id = &item.desktop_id;
                    if helpers::managed(id, apps.by_id(id)) {
                        format!("startup-remove-{id}")
                    } else {
                        format!("startup-enable-{id}")
                    }
                });
            remove.connect_clicked(clone!(@weak self as view, @strong id => move |b| {
                if b.is_mapped() {
                    view.edit(|list| list.apps.retain(|item| item.desktop_id != id), neighbor.as_deref());
                }
            }));
            row.add(&remove);
            self.list.add(&row);
        }
        if !report.requests.is_empty() {
            let (sent, failed, total) = report.totals();
            let summary = ui::preferences::group(tr("This Sign-In"));
            summary.set_widget_name("startup-summary");
            summary.add(&ui::paragraph(
                &format!(
                    "{} {sent}   ·   {} {failed}   ·   {} {}",
                    tr("Requests sent"),
                    tr("Failed requests"),
                    tr("Request time"),
                    timing(total)
                ),
                "pref-caption",
            ));
            summary.add(&ui::paragraph(
                tr("Time spent finding apps and sending requests. Apps may take longer to open."),
                "pref-help",
            ));
            self.list.add(&summary);
        }
        self.list.add(&helpers::group());
    }

    fn candidates(self: &Rc<Self>, choices: &Choices) {
        self.list.add(&ui::paragraph(
            tr("Only add apps you trust. Each new entry is enabled for the next Aster sign-in."),
            "pref-help",
        ));
        let apps = self.launcher.apps();
        let query = launcher::fold(self.query.text().trim());
        let mut matches: Vec<_> = apps
            .iter()
            .filter_map(|app| {
                if !model::valid_id(&app.id)
                    || choices.selected(&app.id)
                    || helpers::managed(&app.id, Some(app))
                {
                    return None;
                }
                let rank = app
                    .rank(&query)
                    .or_else(|| launcher::fold(&app.id).contains(&query).then_some(4))?;
                Some((rank, app))
            })
            .collect();
        matches.sort_by_key(|(rank, _)| *rank);
        if matches.is_empty() {
            self.list
                .add(&ui::paragraph(tr("No other matching apps."), "pref-help"));
        }
        for (_, app) in matches.iter().take(self.shown.get()) {
            let id = &app.id;
            let row = app_row();
            row.pack_start(&identity(Some(app), id, None), true, true, 0);
            let add = ui::button(tr("Add"), "secondary");
            add.set_height_request(44);
            add.set_widget_name(&format!("startup-choose-{id}"));
            ui::accessible_name(&add, &format!("{} · {}", tr("Add to startup"), app.name));
            if let Some(a) = add.accessible() {
                a.set_description(id);
            }
            if self.first.upgrade().is_none() {
                self.first.set(Some(&add));
            }
            add.connect_clicked(clone!(@weak self as view, @strong id => move |button| {
                if !button.is_mapped() { return; }
                if App::installed(&id).is_none_or(|app| helpers::managed(&id, Some(&app))) {
                    view.error.set_text(tr("This app is no longer available."));
                    view.error.show();
                    return;
                }
                let focus = format!("startup-enable-{id}");
                view.edit(|choices| choices.apps.push(Choice { desktop_id: id.clone(), enabled: true }), Some(&focus));
            }));
            row.add(&add);
            self.list.add(&row);
        }
        if let Some((_, app)) = matches.get(self.shown.get()) {
            let next = ui::button(tr("Show More"), "secondary");
            next.set_widget_name("startup-more");
            let target = format!("startup-choose-{}", app.id);
            next.connect_clicked(clone!(@weak self as view => move |button| {
                if button.is_mapped() {
                    view.shown.set(view.shown.get()+BATCH);
                    view.render(Some(&target));
                }
            }));
            self.list.add(&next);
        }
    }
}

fn app_row() -> gtk::Box {
    let row = ui::hbox(8);
    row.style_context().add_class("project-app");
    row
}

fn identity(app: Option<&App>, id: &str, detail: Option<&(String, &str)>) -> gtk::Box {
    let row = ui::hbox(8);
    let icon = app
        .and_then(|a| a.info.icon())
        .map(|icon| gtk::Image::from_gicon(&icon, gtk::IconSize::Button))
        .unwrap_or_else(|| ui::icon("application-x-executable-symbolic", 22));
    icon.set_pixel_size(22);
    row.add(&icon);
    let text = ui::vbox(2);
    let name = app.map_or(id, |a| &a.name);
    let title = ui::short(name, "pref-title", 30);
    title.set_single_line_mode(true);
    text.add(&title);
    if app.is_some() {
        text.add(&ui::short(id, "pref-help", 38));
    }
    if let Some((message, class)) = detail {
        text.add(&ui::short(message, class, 35));
    }
    row.pack_start(&text, true, true, 0);
    row
}

fn timing(duration: Duration) -> String {
    if duration.as_millis() == 0 {
        "< 1 ms".into()
    } else {
        format!("{} ms", duration.as_millis())
    }
}
