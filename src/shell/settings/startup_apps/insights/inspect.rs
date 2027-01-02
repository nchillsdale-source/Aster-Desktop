//! A process list exists only while the user is on the Processes tab.
//! No refresh timer, launch actions, task controls or persistence.
use super::{
    process::{Context, Evidence, Missing, Row, Snapshot},
    *,
};

const PAGE_SIZE: usize = 12;

#[cfg(test)]
thread_local! {
    pub(super) static FIXTURE: Cell<bool> = const { Cell::new(false) };
}

fn available() -> bool {
    #[cfg(test)]
    if FIXTURE.get() {
        return true;
    }
    Context::current().is_some()
}

async fn read() -> Option<Snapshot> {
    #[cfg(test)]
    if FIXTURE.get() {
        return Some(super::fixture::snapshot());
    }
    let context = Context::current()?;
    gio::spawn_blocking(move || Snapshot::read(context))
        .await
        .ok()?
        .ok()
}

pub(super) fn page() -> gtk::Widget {
    let root = ui::vbox(8);
    let actions = ui::hbox(8);
    let inspect = action("insights-inspect", "Inspect Processes", "primary");
    inspect.set_sensitive(available());
    actions.pack_start(&inspect, true, true, 0);
    let forget = action("insights-forget", "Clear", "secondary");
    ui::accessible_name(&forget, tr("Clear the current process list"));
    forget.set_no_show_all(true);
    actions.add(&forget);
    root.add(&actions);
    let filter = gtk::SearchEntry::new();
    filter.set_widget_name("insights-filter");
    filter.set_height_request(44);
    filter.set_width_chars(10);
    filter.set_max_length(80);
    filter.style_context().add_class("aster-search");
    filter.set_placeholder_text(Some(tr("Filter by app, process, PID or group")));
    ui::accessible_name(&filter, tr("Filter by app, process, PID or group"));
    filter.set_no_show_all(true);
    root.add(&filter);

    let content = ui::vbox(8);
    let message = status("insights-process-status");
    content.add(&message);
    let list = ui::vbox(8);
    content.add(&list);
    let more = action("insights-more", "Show More", "secondary");
    more.set_no_show_all(true);
    content.add(&more);
    content.add(&ui::paragraph(
        tr("This list stays in memory until you clear it or leave this tab. Inspecting processes does not change sign-in history."),
        "pref-help",
    ));
    let scroll = scroll("insights-process-list", "Processes", &content);
    root.pack_start(&scroll, true, true, 0);
    let view = Rc::new(View {
        inspect,
        forget,
        filter,
        message,
        list,
        more,
        scroll,
        snapshot: RefCell::default(),
        pending: RefCell::default(),
        shown: Cell::new(PAGE_SIZE),
    });
    view.inspect
        .connect_clicked(clone!(@weak view => move |button| {
            if button.is_mapped() && button.is_sensitive() && view.pending.borrow().is_none() {
                view.refresh();
            }
        }));
    view.forget
        .connect_clicked(clone!(@weak view => move |button| {
            if button.is_mapped() {
                view.reset();
                view.inspect.grab_focus();
            }
        }));
    view.filter
        .connect_changed(clone!(@weak view => move |entry| {
            if entry.is_mapped() {
                view.shown.set(PAGE_SIZE);
                view.scroll.vadjustment().set_value(0.);
                view.render();
            }
        }));
    view.more
        .connect_clicked(clone!(@weak view => move |button| {
            if button.is_mapped() {
                // Keep the reader at the first new item as the list grows.
                view.scroll.grab_focus();
                view.shown.set(view.shown.get() + PAGE_SIZE);
                view.render();
            }
        }));
    view.reset();
    root.connect_unmap(move |_| view.reset());
    root.upcast()
}

struct View {
    inspect: gtk::Button,
    forget: gtk::Button,
    filter: gtk::SearchEntry,
    message: gtk::Label,
    list: gtk::Box,
    more: gtk::Button,
    scroll: gtk::ScrolledWindow,
    snapshot: RefCell<Option<Snapshot>>,
    pending: RefCell<Option<glib::JoinHandle<()>>>,
    shown: Cell<usize>,
}

impl View {
    fn reset(&self) {
        if let Some(task) = self.pending.take() {
            task.abort();
        }
        self.snapshot.take();
        self.inspect.set_label(tr("Inspect Processes"));
        self.forget.hide();
        self.more.hide();
        self.filter.hide();
        self.filter.set_text("");
        clear(&self.list);
        self.scroll.vadjustment().set_value(0.);
        announce(
            &self.message,
            if available() {
                tr("Take a one-time reading of your processes, their proportional memory (PSS) and what may have started them.")
            } else {
                tr("Process inspection is available only during a normal Aster sign-in. Previews leave your host desktop alone.")
            },
        );
    }

    fn refresh(self: &Rc<Self>) {
        self.snapshot.take();
        clear(&self.list);
        self.shown.set(PAGE_SIZE);
        self.scroll.vadjustment().set_value(0.);
        self.inspect.set_label(tr("Checking…"));
        self.forget.show();
        self.more.hide();
        announce(&self.message, tr("Reading process memory…"));
        let weak = Rc::downgrade(self);
        let task = glib::MainContext::default().spawn_local(async move {
            let result = read().await;
            let Some(view) = weak.upgrade() else { return };
            view.pending.take();
            if !view.inspect.is_mapped() {
                return;
            }
            if let Some(snapshot) = result {
                view.snapshot.replace(Some(snapshot));
                view.inspect.set_label(tr("Refresh"));
                view.filter.show();
                view.render();
            } else {
                view.reset();
                announce(
                    &view.message,
                    tr("Could not read these processes. Try again."),
                );
            }
        });
        self.pending.replace(Some(task));
    }

    fn render(&self) {
        let snapshot = self.snapshot.borrow();
        let Some(snapshot) = snapshot.as_ref() else {
            return;
        };
        let filter = self.filter.text().trim().to_lowercase();
        let matches = snapshot.rows.iter().filter(|row| {
            filter.is_empty()
                || row.name.to_lowercase().contains(&filter)
                || row
                    .app()
                    .is_some_and(|name| name.to_lowercase().contains(&filter))
                || row.pid.to_string().contains(&filter)
                || tr(row.group.label()).to_lowercase().contains(&filter)
        });
        let shown = self.shown.get();
        let count = matches.clone().count();
        let total = snapshot.totals.total();
        let memory = if total.count == total.missing {
            tr("Unavailable").to_owned()
        } else {
            format!("{} MiB PSS", mib(total.kib))
        };
        let mut summary = format!(
            "{} · {} {} · {memory}",
            tr("Snapshot"),
            total.count,
            process_word(total.count)
        );
        if !filter.is_empty() {
            let word = tr(if count == 1 {
                "matching process"
            } else {
                "matching processes"
            });
            summary.push_str(&format!(" · {count} {word}"));
        }
        if total.missing != 0 {
            summary.push_str(&format!(" · {}", unavailable(total.missing)));
        }
        if snapshot.totals.limited {
            summary.push_str(&format!(" · {}", tr("Scan limit reached")));
        }
        announce(&self.message, &summary);
        clear(&self.list);
        if count == 0 {
            self.list
                .add(&ui::paragraph(tr("No matches"), "pref-caption"));
        } else {
            for row in matches.take(shown) {
                self.list.add(&item(row));
            }
        }
        self.list.show_all();
        self.more.set_visible(count > shown);
    }
}

fn item(row: &Row) -> gtk::Box {
    let card = ui::preferences::group("");
    card.set_spacing(3);
    let header = ui::hbox(8);
    let title = if let Some(app) = row.app().filter(|&app| app != row.name) {
        format!("{app} · {} · PID {}", row.name, row.pid)
    } else {
        format!("{} · PID {}", row.name, row.pid)
    };
    let name = ui::paragraph(&title, "pref-caption");
    name.set_widget_name(&format!("insights-process-{}", row.pid));
    header.pack_start(&name, true, true, 0);
    let amount = match row.kib {
        Ok(kib) => format!("{} MiB", mib(kib)),
        Err(Missing::Restricted) => tr("PSS restricted").to_owned(),
        Err(Missing::Unavailable) => tr("PSS unavailable").to_owned(),
    };
    let value = ui::label(&amount, "pref-caption");
    value.set_widget_name(&format!("insights-pss-{}", row.pid));
    header.add(&value);
    card.add(&header);
    let reason = match &row.evidence {
        Evidence::Desktop(name) => format!("{} · {}", tr(name), tr("Session PID")),
        Evidence::Helper(name) => format!("{} · {}", tr(name), tr("Service membership")),
        Evidence::Direct(_) => tr("Launched directly at sign-in").to_owned(),
        Evidence::Child(pid) => format!("{} {pid}", tr("Child of sign-in process PID")),
        Evidence::Service(name) => format!("{} · {}", tr(name), tr("Trigger unknown")),
        Evidence::Parent(pid, name) => format!(
            "{} · {} {name} (PID {pid})",
            tr("Origin unknown"),
            tr("Parent")
        ),
        Evidence::Unknown => tr("Origin unknown").to_owned(),
    };
    let description = format!("{} · {reason}", tr(row.group.label()));
    let source = ui::paragraph(&description, "pref-help");
    source.set_widget_name(&format!("insights-source-{}", row.pid));
    card.add(&source);
    card
}
