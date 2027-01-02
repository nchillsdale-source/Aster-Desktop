//! The two columns always describe whole sign-ins. A missing PSS value
//! remains visible, and an incomplete pair never produces a savings claim.
use super::{
    history::{self, Group, History, SignIn, Total},
    record::{self, Phase},
    *,
};
use crate::locale;

pub(super) fn page(shell: &Rc<Shell>) -> gtk::Widget {
    let root = ui::vbox(10);
    let (enable, _) = toggle(
        "insights-enable",
        "Compare memory at sign-in",
        "From your next Aster sign-in, keep the last five dates and group totals on this device. Turn this off to stop new readings.",
    );
    root.add(&enable);
    let message = status("insights-status");
    root.add(&message);
    let results = ui::vbox(8);
    root.add(&results);

    let actions = gtk::Stack::new();
    actions.set_homogeneous(false);
    let remove = action("insights-clear", "Clear History", "secondary");
    actions.add_named(&remove, "clear");
    let confirm = ui::vbox(6);
    confirm.set_widget_name("insights-confirm");
    let question =
        tr("Clear all sign-in readings and stop any in progress? Your preference stays the same.");
    confirm.add(&ui::paragraph(question, "pref-caption"));
    let row = ui::hbox(6);
    row.set_homogeneous(true);
    let cancel = action("insights-cancel", "Cancel", "secondary");
    if let Some(info) = cancel.accessible() {
        info.set_description(question);
    }
    ui::picker::bind_cancel(&cancel);
    row.add(&cancel);
    let erase = action("insights-erase", "Clear", "secondary");
    ui::accessible_name(&erase, tr("Clear all sign-in readings"));
    row.add(&erase);
    confirm.add(&row);
    actions.add_named(&confirm, "confirm");
    actions.set_no_show_all(true);
    remove.show_all();
    confirm.show_all();
    root.add(&actions);
    root.add(&ui::paragraph(
        tr("Aster checks your readable processes 20, 25 and 30 seconds after sign-in and shows the median memory total. Proportional memory (PSS) splits shared pages among processes."),
        "pref-help",
    ));
    let startup = action("insights-manager", "Startup Manager", "secondary");
    startup.connect_clicked(clone!(@weak shell => move |button| {
        if button.is_mapped() { shell.show_setting("startup-apps"); }
    }));
    root.add(&startup);
    let scroll = scroll("insights-history-list", "Sign-ins", &root);
    // Switching to the taller prompt can put the focused Cancel button
    // below the viewport. Reveal the question and both actions together.
    confirm.connect_map(clone!(@weak scroll, @weak root, @weak cancel => move |prompt| {
        let weak = prompt.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(45), clone!(@weak scroll, @weak root, @weak cancel => move || {
            let Some(prompt) = weak.upgrade().filter(|p| p.is_mapped() && cancel.is_focus()) else { return };
            if let Some((_, top)) = prompt.translate_coordinates(&root, 0, 0) {
                scroll.vadjustment().clamp_page(f64::from(top - 4), f64::from(top + prompt.allocated_height() + 4));
            }
        }));
    }));

    let view = Rc::new(View {
        enable,
        actions,
        message,
        results,
        remove,
        updating: Cell::new(false),
    });
    view.enable.connect_toggled(clone!(@weak view => move |button| {
        if !view.updating.get() && button.is_mapped() && button.is_sensitive() {
            let enabled = button.is_active();
            if !enabled { record::reset(); }
            if history::set_enabled(&config::directory(), enabled).is_err() {
                view.load();
                announce(&view.message, tr("Could not save this choice. Check your Aster settings folder."));
                return;
            }
            record::OBSERVERS.with(ui::preferences::Observers::notify);
            if !enabled {
                announce(&view.message, tr("New readings are off. Saved readings stay here until you clear them."));
            }
        }
    }));
    view.remove
        .connect_clicked(clone!(@weak view, @weak cancel => move |button| {
            if button.is_mapped() {
                view.actions.set_visible_child_name("confirm");
                cancel.grab_focus();
            }
        }));
    cancel.connect_clicked(clone!(@weak view => move |button| {
        if button.is_mapped() {
            view.actions.set_visible_child_name("clear");
            view.remove.grab_focus();
        }
    }));
    erase.connect_clicked(clone!(@weak view => move |button| {
        if !button.is_mapped() { return; }
        record::reset();
        let cleared = History::clear(&config::directory()).is_ok();
        record::OBSERVERS.with(ui::preferences::Observers::notify);
        announce(&view.message, if cleared {
            tr("Sign-in history cleared.")
        } else {
            tr("Could not clear history. Check your Aster settings folder.")
        });
        if view.enable.is_sensitive() { view.enable.grab_focus(); }
        else { view.remove.grab_focus(); }
    }));
    root.connect_unmap(clone!(@weak view => move |_| view.actions.set_visible_child_name("clear")));
    record::OBSERVERS.with(|observers| observers.observe(&root, move || view.load()));
    scroll.upcast()
}

struct View {
    enable: gtk::CheckButton,
    actions: gtk::Stack,
    remove: gtk::Button,
    message: gtk::Label,
    results: gtk::Box,
    updating: Cell<bool>,
}

impl View {
    fn load(&self) {
        let root = config::directory();
        let enabled = history::enabled(&root);
        self.updating.set(true);
        self.enable.set_active(matches!(enabled, Ok(true)));
        self.enable.set_sensitive(enabled.is_ok());
        self.updating.set(false);
        let phase = record::phase();
        let hint = match enabled {
            Err(_) => "New readings are paused. Check startup-insights.json in your Aster settings folder.",
            Ok(false) => "",
            Ok(true) => match phase {
                Phase::Idle => "Ready for your next normal Aster sign-in.",
                Phase::Waiting => "Measuring this sign-in…",
                Phase::Saved => "",
                Phase::Interrupted => "Aster could not complete all three readings. It will try again at your next sign-in.",
                Phase::Failed => "Could not save this reading. Check your Aster settings folder.",
            },
        };
        announce(&self.message, tr(hint));
        clear(&self.results);
        self.actions.set_visible_child_name("clear");
        self.actions.set_visible(true);
        match History::load(&root) {
            Err(_) => self.results.add(&ui::paragraph(tr(
                "Could not read the saved history. Clear it to start again or check startup-insights-history.json."
            ), "warning")),
            Ok(history) if history.logins.is_empty() => {
                self.actions.set_visible(phase == Phase::Waiting);
                let empty = ui::preferences::group("");
                empty.add(&ui::paragraph(tr("No sign-in readings yet"), "pref-title"));
                empty.add(&ui::paragraph(tr("To check what is running now without saving anything, choose Processes."), "pref-help"));
                self.results.add(&empty);
            }
            Ok(history) => self.results.add(&comparison(history)),
        }
        self.results.show_all();
    }
}

fn date(entry: &SignIn) -> String {
    glib::DateTime::from_unix_local(entry.when)
        .map(|dt| {
            format!(
                "{} · {}",
                locale::date(&dt, "%b %-d, %Y"),
                locale::timestamp(&dt)
            )
        })
        .unwrap_or_else(|_| tr("Unknown").into())
}

fn range(entry: &SignIn) -> String {
    format!(
        "{} · {}–{} MiB · {} {} s",
        tr("Memory range"),
        mib(entry.low),
        mib(entry.high),
        tr("Reading at"),
        entry.seconds
    )
}

fn comparison(history: History) -> gtk::Box {
    let latest = history.logins[0];
    let card = ui::preferences::group("");
    let stamp = ui::paragraph(
        &format!("{} · {}", tr("Latest"), date(&latest)),
        "pref-caption",
    );
    stamp.set_widget_name("insights-latest");
    card.add(&stamp);
    let total = latest.sample.total();
    let counts = if total.missing == 0 {
        format!("{} {}", total.count, process_word(total.count))
    } else {
        format!(
            "{}/{} {}",
            total.count - total.missing,
            total.count,
            tr("processes measured")
        )
    };
    let title = ui::paragraph(
        &format!("{} MiB PSS · {counts}", mib(total.kib)),
        "pref-title",
    );
    title.set_widget_name("insights-total");
    card.add(&title);
    card.add(&ui::paragraph(&range(&latest), "pref-help"));
    let table = ui::vbox(6);
    if history.logins.len() > 1 {
        let previous = gtk::ComboBoxText::new();
        previous.set_widget_name("insights-earlier");
        previous.set_height_request(44);
        ui::preferences::scroll_page_first(&previous);
        ui::accessible_name(&previous, tr("Compare with an earlier sign-in"));
        for (index, entry) in history.logins.iter().skip(1).enumerate() {
            previous.append_text(&format!("{} · {}", index + 1, date(entry)));
        }
        previous.set_active(Some(0));
        card.add(&ui::paragraph(
            tr("Compare with an earlier sign-in"),
            "pref-caption",
        ));
        card.add(&previous);
        breakdown(&table, latest, Some(history.logins[1]));
        previous.connect_changed(clone!(@weak table => move |combo| {
            if let Some(earlier) = combo.active().and_then(|i| history.logins.get(1 + i as usize)) {
                breakdown(&table, latest, Some(*earlier));
            }
        }));
    } else {
        card.add(&ui::paragraph(
            tr("A second sign-in will let you compare readings."),
            "pref-help",
        ));
        breakdown(&table, latest, None);
    }
    card.add(&table);
    card.add(&ui::paragraph(tr("Other activity on your account can change these totals. For a fair comparison, wait 30 seconds before opening apps."), "pref-help"));
    card
}

fn signed_mib(kib: i64) -> String {
    let mib = kib as f64 / 1024.;
    match kib.unsigned_abs() {
        0 => "0.0".to_owned(),
        1..52 => format!("{mib:+.3}"),
        _ => format!("{mib:+.1}"),
    }
}

fn breakdown(container: &gtk::Box, latest: SignIn, earlier: Option<SignIn>) {
    clear(container);
    if let Some(previous) = earlier {
        container.add(&ui::paragraph(&range(&previous), "pref-help"));
        if let Some(delta) = latest.change(&previous, &Group::STARTUP) {
            let headline = ui::paragraph(
                &format!(
                    "{} · {} MiB",
                    tr("Change for Aster, helpers and sign-in apps"),
                    signed_mib(delta)
                ),
                "pref-title",
            );
            headline.set_widget_name("insights-startup-change");
            container.add(&headline);
            let totals = format!(
                "{} {} MiB · {} {} MiB · {}",
                tr("Latest"),
                mib(latest.sample.sum(&Group::STARTUP).kib),
                tr("Earlier"),
                mib(previous.sample.sum(&Group::STARTUP).kib),
                tr("Includes Startup Manager and Project Apps.")
            );
            container.add(&ui::paragraph(&totals, "pref-help"));
        }
    }
    let partial = latest.partial || earlier.is_some_and(|e| e.partial);
    if partial {
        let note = if latest.capped() || earlier.is_some_and(|e| e.capped()) {
            tr("Scan limit reached. Some processes are missing. Changes are unavailable.")
        } else {
            tr("Partial reading. Unavailable memory is excluded. Counts show measured processes out of those listed. Only complete groups can be compared.")
        };
        let warning = ui::paragraph(note, "warning");
        warning.set_widget_name("insights-partial");
        container.add(&warning);
    }
    container.add(&table(latest, earlier, partial));
    container.show_all();
}

fn table(latest: SignIn, earlier: Option<SignIn>, partial: bool) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_column_spacing(20);
    grid.set_row_spacing(6);
    let column = |x, y, text: &str, class| {
        let label = ui::paragraph(text, class);
        label.set_hexpand(x == 0);
        if x > 0 {
            label.set_xalign(1.);
        }
        grid.attach(&label, x, y, 1, 1);
        label
    };
    column(0, 0, tr("MiB · processes"), "pref-help");
    column(1, 0, tr("Latest"), "pref-help");
    if earlier.is_some() {
        column(2, 0, tr("Earlier"), "pref-help");
        column(3, 0, tr("Change (MiB)"), "pref-help");
    }
    let mut row = 1;
    let mut line = |name: &str, groups: &[Group], id: &str| {
        let now = latest.sample.sum(groups);
        let then = earlier.map(|e| e.sample.sum(groups));
        if now.count == 0 && then.is_none_or(|t| t.count == 0) {
            return;
        }
        column(0, row, name, "pref-caption");
        for (index, value) in [Some(now), then].into_iter().enumerate() {
            let Some(value) = value else { continue };
            let period = [tr("Latest"), tr("Earlier")][index];
            let (caption, spoken) = measured(value, partial);
            let cell = column(index as i32 + 1, row, &caption, "pref-caption");
            cell.set_widget_name(&format!("{id}-{index}"));
            ui::accessible_name(&cell, &format!("{name}, {period}, {spoken}"));
        }
        if let Some(previous) = earlier {
            let change = latest.change(&previous, groups).map(signed_mib);
            let delta = column(3, row, change.as_deref().unwrap_or("—"), "pref-caption");
            let description = match change {
                Some(amount) => {
                    delta.set_widget_name(id);
                    format!("{} {amount} MiB", tr("Memory change"))
                }
                None => tr("Change unavailable").to_owned(),
            };
            ui::accessible_name(&delta, &format!("{name}, {description}"));
        }
        row += 1;
    };
    line(tr("Measured total"), &Group::ALL, "insights-change");
    for group in Group::ALL {
        line(
            tr(group.label()),
            &[group],
            &format!("insights-group-{}", group as usize),
        );
    }
    grid
}

fn measured(value: Total, partial: bool) -> (String, String) {
    let readable = value.count - value.missing;
    let amount = if readable == 0 && value.count > 0 {
        None
    } else {
        Some(mib(value.kib))
    };
    let count = if partial && value.count > 0 {
        format!("{readable}/{}", value.count)
    } else {
        value.count.to_string()
    };
    let caption = format!("{} · {count}", amount.as_deref().unwrap_or("—"));
    let memory = amount
        .map(|v| format!("{v} MiB"))
        .unwrap_or_else(|| tr("PSS unavailable").into());
    let mut spoken = format!("{memory}, {} {}", value.count, process_word(value.count));
    if value.missing != 0 && readable > 0 {
        spoken.push_str(&format!(", {}", unavailable(value.missing)));
    }
    (caption, spoken)
}
