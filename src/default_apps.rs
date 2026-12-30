//! Account-wide defaults use the same GIO associations as Lumen. This page
//! never opens a sample, launches the selected app or creates a desktop file.
//! The three steps are current defaults, installed apps, scoped review.
mod catalog;

pub(crate) use catalog::Association;

use crate::{locale::tr, ui};
use catalog::{Choices, Defaults, Outcome, Plan, Role};
use glib::clone;
use gtk::prelude::*;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

enum Work {
    Overview,
    Choose(Role),
    Apply(Box<Plan>),
}

enum Response {
    Overview(Vec<Defaults>, Option<catalog::Result<Outcome>>),
    Choose(Choices),
}

struct Page {
    content: gtk::Box,
    refresh: gtk::Button,
    status: gtk::Label,
    work: RefCell<Option<Arc<AtomicBool>>>,
}

pub(crate) fn panel() -> gtk::Widget {
    let root = ui::vbox(14);
    let heading = ui::hbox(12);
    // A normal Aster login and a window on Plasma share the user's XDG
    // profile. The nested preview launcher sets a separate config root.
    let scope = if glib::user_config_dir().ends_with("aster-desktop/nested") {
        "These defaults affect apps using the nested desktop’s separate profile. Choose an app to review the exact changes."
    } else {
        "These defaults can affect Lumen and other apps in this account, including Plasma. Choose an app to review the exact changes."
    };
    let help = ui::paragraph(tr(scope), "pref-help");
    heading.pack_start(&help, true, true, 0);
    let refresh = ui::button(tr("Refresh"), "secondary");
    let icon = ui::icon("view-refresh-symbolic", 16);
    icon.set_margin_end(6);
    refresh.set_image(Some(&icon));
    refresh.set_always_show_image(true);
    refresh.set_widget_name("default-apps-refresh");
    refresh.set_valign(gtk::Align::Start);
    heading.add(&refresh);
    root.add(&heading);
    let status = ui::paragraph("", "pref-help");
    if let Some(info) = status.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    status.set_widget_name("default-apps-status");
    status.set_no_show_all(true);
    root.add(&status);
    let content = ui::vbox(14);
    root.add(&content);

    let page = Rc::new(Page {
        content,
        refresh,
        status,
        work: RefCell::default(),
    });
    page.refresh.connect_clicked(clone!(@weak page => move |b| {
        if b.is_mapped() && b.is_sensitive() { page.start(Work::Overview); }
    }));
    root.connect_map(clone!(@strong page => move |_| page.start(Work::Overview)));
    root.connect_unmap(move |_| {
        if let Some(cancel) = page.work.take() {
            cancel.store(true, Ordering::Release);
        }
        page.clear();
    });
    root.upcast()
}

impl Page {
    fn clear(&self) {
        for child in self.content.children() {
            self.content.remove(&child);
        }
        // Choosing the last row in the list should reveal the beginning
        // of its review even on the smallest Settings window.
        if let Some(scroll) = self
            .content
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
        {
            let y = scroll.vadjustment();
            y.set_value(y.lower());
        }
        self.status.hide();
    }

    fn notice(&self, message: &str, warning: bool) {
        let css = self.status.style_context();
        css.remove_class(if warning { "pref-help" } else { "warning" });
        css.add_class(if warning { "warning" } else { "pref-help" });
        self.status.set_text(tr(message));
        self.status.show();
    }

    fn start(self: &Rc<Self>, job: Work) {
        if self.work.borrow().is_some() {
            return;
        }
        self.clear();
        self.refresh.set_sensitive(false);
        self.notice(
            match job {
                Work::Overview => "Checking default apps…",
                Work::Choose(_) => "Looking for compatible apps…",
                Work::Apply(_) => "Saving and verifying defaults…",
            },
            false,
        );
        let cancel = Arc::new(AtomicBool::new(false));
        self.work.replace(Some(cancel.clone()));
        let owner = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let guard = cancel.clone();
            let reply = gio::spawn_blocking(move || match job {
                Work::Choose(role) => Choices::read(role).map(Response::Choose),
                Work::Overview => Ok(Response::Overview(catalog::overview(), None)),
                Work::Apply(plan) => {
                    let outcome = plan.apply(&guard);
                    Ok(Response::Overview(catalog::overview(), Some(outcome)))
                }
            })
            .await;
            let Some(page) = owner.upgrade().filter(|_| !cancel.load(Ordering::Acquire)) else {
                return;
            };
            page.work.take();
            page.refresh.set_sensitive(true);
            page.clear();
            match reply {
                Ok(Ok(Response::Overview(roles, notice))) => {
                    if let Some(notice) = notice {
                        match notice {
                            Ok(result) => page.notice(&result.message, result.warning),
                            Err(message) => page.notice(message, true),
                        }
                    }
                    page.overview(roles);
                }
                Ok(Ok(Response::Choose(choices))) => page.choose(Rc::new(choices), None),
                Ok(Err(message)) => page.notice(message, true),
                Err(_) => page.notice(
                    "Could not read the desktop’s app preferences. Try Refresh.",
                    true,
                ),
            }
            page.content.show_all();
        });
    }

    fn overview(self: &Rc<Self>, roles: Vec<Defaults>) {
        let mut group = "";
        let mut section = ui::vbox(0);
        for entry in roles {
            let role = entry.role;
            if role.group != group {
                group = role.group;
                section = ui::preferences::group(tr(group));
                self.content.add(&section);
            } else {
                section.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            let row = ui::hbox(10);
            row.add(&ui::icon(role.icon, 22));
            let caption = ui::vbox(2);
            caption.add(&ui::label(tr(role.name), "pref-title"));
            caption.add(&ui::label(&formats(role, 0..role.types.len()), "pref-help"));
            row.pack_start(&caption, true, true, 0);
            let current = ui::short(entry.summary(), "pref-value", 23);
            current.set_widget_name(&format!("default-current-{}", role.id));
            row.add(&current);
            let choose = ui::button(tr("Choose"), "secondary");
            choose.set_widget_name(&format!("default-choose-{}", role.id));
            accessible(&choose, &format!("{} {}", tr("Choose"), tr(role.name)));
            choose.connect_clicked(clone!(@weak self as page => move |button| {
                if button.is_mapped() && button.is_sensitive() { page.start(Work::Choose(role)); }
            }));
            row.add(&choose);
            section.add(&row);
        }
    }

    fn choose(self: &Rc<Self>, choices: Rc<Choices>, return_to: Option<usize>) {
        self.clear();
        let role = choices.defaults.role;
        let head = ui::hbox(10);
        head.add(&ui::icon(role.icon, 22));
        head.pack_start(&ui::label(tr(role.name), "pref-title"), true, true, 0);
        let back = ui::button(tr("All Defaults"), "secondary");
        let mut focus = back.clone();
        back.set_widget_name("default-apps-back");
        back.connect_clicked(clone!(@weak self as page => move |button| {
            if button.is_mapped() { page.start(Work::Overview); }
        }));
        head.add(&back);
        self.content.add(&head);
        let current = ui::preferences::group(tr("Current Defaults"));
        for (i, &(label, _)) in role.types.iter().enumerate() {
            let row = ui::hbox(8);
            row.pack_start(&ui::label(tr(label), "pref-help"), true, true, 0);
            row.add(&ui::short(choices.defaults.label(i), "pref-value", 38));
            current.add(&row);
        }
        self.content.add(&current);

        let list = ui::preferences::group(tr("Compatible Apps"));
        if choices.apps.is_empty() {
            let missing = ui::paragraph(tr("No compatible app is registered. Install an app that supports this type, then refresh."), "pref-help");
            missing.set_widget_name("default-apps-empty");
            list.add(&missing);
        }
        for (index, item) in choices.apps.iter().enumerate() {
            if index > 0 {
                list.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            let row = ui::hbox(12);
            let caption = ui::vbox(3);
            caption.add(&ui::short(&item.app.name, "pref-title", 38));
            caption.add(&ui::short(&item.app.id, "pref-help", 38));
            row.pack_start(&caption, true, true, 0);
            if role.types.len() > 1 {
                row.add(&ui::short(
                    &formats(role, item.supported.iter().copied()),
                    "pref-help",
                    20,
                ));
            }
            let change = item
                .supported
                .iter()
                .any(|&i| choices.defaults.changes(item, i));
            let caption = tr(if change { "Review" } else { "Current" });
            let review = ui::button(caption, "secondary");
            if return_to == Some(index) && change {
                focus = review.clone();
            }
            review.set_sensitive(change);
            review.set_valign(gtk::Align::Center);
            review.set_widget_name(&format!("default-review-{}", item.app.id));
            accessible(
                &review,
                &format!(
                    "{caption} {} {} {}",
                    item.app.name,
                    tr("for"),
                    tr(role.name)
                ),
            );
            review.connect_clicked(clone!(@weak self as page, @strong choices => move |button| {
                if button.is_mapped() && button.is_sensitive() { page.review(choices.clone(), index); }
            }));
            row.add(&review);
            list.add(&row);
        }
        self.content.add(&list);
        self.content.show_all();
        // A slow catalog read may finish after focus has moved to Settings
        // search. Cancel, in contrast, returns directly to the reviewed app.
        if return_to.is_some()
            || self
                .content
                .toplevel()
                .and_then(|w| w.downcast::<gtk::Window>().ok())
                .and_then(|w| w.focused_widget())
                .is_none()
        {
            focus.grab_focus();
        }
    }

    fn review(self: &Rc<Self>, choices: Rc<Choices>, index: usize) {
        self.clear();
        let defaults = &choices.defaults;
        let role = defaults.role;
        let target = &choices.apps[index];
        let plan = ui::preferences::group(tr("Review Default App"));
        let heading = ui::hbox(10);
        heading.add(&ui::icon(role.icon, 22));
        let identity = ui::vbox(3);
        identity.add(&ui::short(&target.app.name, "pref-value", 50));
        identity.add(&ui::short(&target.app.id, "pref-help", 50));
        heading.pack_start(&identity, true, true, 0);
        plan.add(&heading);
        plan.add(&ui::paragraph(tr("Only the checked types will change. The app will receive these links or files when you open them."), "pref-help"));
        let rows = ui::vbox(9);
        let mut checks = Vec::new();
        for &i in &target.supported {
            if !defaults.changes(target, i) {
                continue;
            }
            let (label, mime) = role.types[i];
            let label = tr(label);
            let row = ui::hbox(10);
            let check = gtk::CheckButton::with_label(label);
            check.set_widget_name(&format!("default-check-{i}"));
            // A browser normally handles both schemes together, but either
            // can be left alone. Media formats always require an opt-in.
            check.set_active(role.types.len() == 1 || role.id == "browser");
            let from = format!("{} {}", tr("Currently"), defaults.label(i));
            accessible(&check, &format!("{label} · {mime} · {from}"));
            row.add(&check);
            row.pack_start(&ui::label(mime, "pref-help"), true, true, 0);
            row.add(&ui::short(&from, "pref-help", 24));
            rows.add(&row);
            checks.push((i, check));
        }
        plan.add(&rows);
        self.content.add(&plan);
        let buttons = ui::hbox(9);
        buttons.set_halign(gtk::Align::End);
        let cancel = ui::button(tr("Cancel"), "secondary");
        cancel.set_widget_name("default-apps-cancel");
        cancel.connect_clicked(
            clone!(@weak self as page, @strong choices => move |button| {
                if button.is_mapped() { page.choose(choices.clone(), Some(index)); }
            }),
        );
        let confirm = ui::button(tr("Set Default"), "primary");
        confirm.set_widget_name("default-apps-confirm");
        let checks = Rc::new(checks);
        confirm.set_sensitive(checks.iter().any(|(_, b)| b.is_active()));
        for (_, check) in checks.iter() {
            check.connect_toggled(clone!(@weak confirm, @weak checks => move |_| {
                confirm.set_sensitive(checks.iter().any(|(_,b)| b.is_active()));
            }));
        }
        confirm.connect_clicked(clone!(@weak self as page, @strong checks => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
            let checked = checks.iter().filter_map(|(i,b)| b.is_active().then_some(*i)).collect();
            page.start(Work::Apply(Box::new(choices.plan(&choices.apps[index], checked))));
        }));
        buttons.add(&cancel);
        buttons.add(&confirm);
        self.content.add(&buttons);
        self.content.show_all();
        if let Some((_, check)) = checks.first() {
            check.grab_focus();
        }
    }
}

fn formats(role: Role, indices: impl Iterator<Item = usize>) -> String {
    indices
        .map(|i| tr(role.types[i].0))
        .collect::<Vec<_>>()
        .join(", ")
}

fn accessible(widget: &impl IsA<gtk::Widget>, name: &str) {
    if let Some(accessible) = widget.accessible() {
        accessible.set_name(name);
    }
}
