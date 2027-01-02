use super::{
    link,
    protocol::{Action, Record, State},
    registration::Browser,
};
use crate::{
    locale::tr,
    ui::{self, preferences::form},
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

const ACTIONS: [(Action, &str); 5] = [
    (Action::Pause, "download-pause"),
    (Action::Resume, "download-resume"),
    (Action::Show, "download-folder"),
    (Action::Cancel, "download-cancel"),
    (Action::Dismiss, "download-dismiss"),
];

fn progress(item: &Record, rate: u64) -> String {
    let mut parts = vec![tr(item.state.label()).to_owned()];
    let done = glib::format_size(item.received);
    if matches!(
        item.state,
        State::Running | State::Paused | State::Interrupted
    ) && item.total > 0
    {
        let percent = item.received.min(item.total) * 100 / item.total;
        parts.push(format!("{percent}%"));
        parts.push(format!("{done} / {}", glib::format_size(item.total)));
    } else if item.received != 0 {
        parts.push(done.to_string());
    }
    if item.state == State::Running && rate > 0 {
        parts.push(format!("{}/s", glib::format_size(rate)));
        let time = item.total.saturating_sub(item.received).div_ceil(rate);
        let eta = match time {
            0 => None,
            1..=59 => Some(format!("{time} s")),
            60..=3599 => Some(format!("{} min", time.div_ceil(60))),
            _ => Some(format!("{} h {} min", time / 3600, (time / 60) % 60)),
        };
        if let Some(eta) = eta {
            parts.push(format!("{} {eta}", tr("Time remaining")));
        }
    }
    parts.join("  ·  ")
}

pub(super) struct Row {
    pub root: gtk::Box,
    owner: String,
    browser: Browser,
    current: RefCell<Record>,
    source: gtk::Label,
    stop: gtk::Button,
    detail: gtk::Label,
    bar: gtk::ProgressBar,
    buttons: gtk::Box,
    actions: Vec<(Action, gtk::Button)>,
    confirm: gtk::Box,
    keep: gtk::Button,
    feedback: gtk::Label,
    rate: Cell<u64>,
    last: Cell<(u64, Instant)>,
    busy: Cell<bool>,
}

impl Row {
    pub fn new(owner: &str, browser: Browser, record: &Record, source: &str) -> Rc<Self> {
        let root = ui::preferences::group("");
        root.style_context().add_class("download-item");
        let name = ui::short(&record.name, "pref-title", 55);
        name.set_widget_name("download-name");
        name.set_ellipsize(pango::EllipsizeMode::Middle);
        ui::accessible_name(&name, &record.name);
        let detail = ui::paragraph("", "pref-help");
        detail.set_widget_name("download-progress");
        let bar = gtk::ProgressBar::new();
        bar.set_widget_name("download-progress-bar");
        root.add(&name);
        let origin = ui::paragraph("", "download-source");
        root.add(&origin);
        root.add(&detail);
        root.add(&bar);
        let buttons = form::row();
        let mut actions = vec![];
        for (action, id) in ACTIONS {
            let button = form::action(id, action.label(), false);
            if action == Action::Dismiss {
                button.set_tooltip_text(Some(tr(
                    "Hide from Lumen. Keep the file and browser history.",
                )));
            }
            buttons.pack_start(&button, true, true, 0);
            actions.push((action, button));
        }
        root.add(&buttons);
        let confirm = ui::vbox(6);
        let question = tr("Cancel this download? The browser may remove the unfinished file.");
        confirm.add(&form::note(question));
        let line = form::row();
        let keep = form::action("download-keep", "Keep download", true);
        let stop = form::action("download-stop", "Confirm cancellation", false);
        if let Some(a) = keep.accessible() {
            a.set_description(question);
        }
        line.pack_start(&keep, true, true, 0);
        line.pack_start(&stop, true, true, 0);
        confirm.add(&line);
        root.add(&confirm);
        let feedback = form::status("download-feedback");
        root.add(&feedback);
        root.show_all();
        root.set_no_show_all(true);
        confirm.hide();
        let row = Rc::new(Self {
            root,
            owner: owner.to_owned(),
            browser,
            current: RefCell::new(record.clone()),
            detail,
            source: origin,
            stop: stop.clone(),
            bar,
            buttons,
            actions,
            confirm,
            keep,
            feedback,
            rate: Cell::new(0),
            last: Cell::new((record.received, Instant::now())),
            busy: Cell::new(false),
        });
        for &(action, ref button) in &row.actions {
            button.connect_clicked(glib::clone!(@weak row=>move |_|{
                if action==Action::Cancel{
                    row.confirm.show();
                    row.buttons.hide();
                    row.keep.grab_focus();
                }else{row.apply(action);}
            }));
        }
        row.keep
            .connect_clicked(glib::clone!(@weak row=>move |_| row.back()));
        stop.connect_clicked(glib::clone!(@weak row=>move |_|row.apply(Action::Cancel)));
        for button in [&row.keep, &stop] {
            button.connect_key_press_event(
                glib::clone!(@weak row=>@default-return glib::Propagation::Proceed,move |_,e|{
                    if e.keyval()==gdk::keys::constants::Escape {
                        row.back();
                        return glib::Propagation::Stop;
                    }
                    glib::Propagation::Proceed
                }),
            );
        }
        row.update(record, source);
        row
    }

    fn back(&self) {
        self.confirm.hide();
        self.buttons.show();
        if let Some((_, cancel)) = self.actions.iter().find(|(a, _)| *a == Action::Cancel) {
            cancel.grab_focus();
        }
    }

    fn apply(self: &Rc<Self>, action: Action) {
        let item = self.current.borrow();
        if !self.root.is_mapped() || !item.allows(action) || self.busy.replace(true) {
            return;
        }
        let request = item.request(action);
        if action == Action::Cancel {
            self.back();
        }
        self.feedback.set_text(tr("Waiting for the browser…"));
        self.feedback.show();
        // Keep the focused button in the tab order while the command is
        // pending. The busy guard prevents a second dispatch.
        let row = self.clone();
        glib::spawn_future_local(async move {
            let ok = link::control(&row.owner, row.browser, &request).await;
            row.busy.set(false);
            if !ok {
                row.feedback.set_text(tr("Download changed or browser unavailable. Check the browser before trying again."));
            } else {
                row.feedback.hide();
            }
        });
    }

    pub fn update(&self, record: &Record, source: &str) {
        if self.source.text().as_str() != source {
            self.source.set_text(source);
            ui::accessible_name(&self.bar, &format!("{} · {source}", record.name));
            let label = |action: &str| format!("{} · {} · {source}", tr(action), record.name);
            ui::accessible_name(&self.keep, &label("Keep download"));
            ui::accessible_name(&self.stop, &label("Confirm cancellation"));
            for (action, button) in &self.actions {
                ui::accessible_name(button, &label(action.label()));
            }
        }
        let had_focus =
            self.buttons.focus_child().is_some() || self.confirm.focus_child().is_some();
        let now = Instant::now();
        let (start, t) = self.last.get();
        let elapsed = now.duration_since(t);
        let old = self.current.replace(record.clone());
        if record.state != old.state || record.state != State::Running || record.received < start {
            self.last.set((record.received, now));
            self.rate.set(0);
        } else if elapsed >= Duration::from_millis(950) {
            self.rate
                .set(((record.received - start) as f64 / elapsed.as_secs_f64()).round() as u64);
            self.last.set((record.received, now));
        }
        let text = progress(record, self.rate.get());
        if self.detail.text().as_str() != text {
            self.detail.set_text(&text);
        }
        self.bar.set_visible(
            record.total > 0 && matches!(record.state, State::Running | State::Paused),
        );
        if self.bar.is_visible() {
            let fraction = (record.received as f64 / record.total as f64).min(1.0);
            if self.bar.fraction() != fraction {
                self.bar.set_fraction(fraction);
            }
        }
        if old.state != record.state || old.resumable != record.resumable {
            self.confirm.hide();
            self.feedback.hide();
        }
        for (action, button) in &self.actions {
            button.set_visible(record.allows(*action));
        }
        self.buttons.set_visible(
            !self.confirm.is_visible() && self.actions.iter().any(|(a, _)| record.allows(*a)),
        );
        if had_focus
            && self.buttons.is_visible()
            && self.buttons.focus_child().is_none_or(|b| !b.is_visible())
        {
            self.focus();
        }
    }

    pub fn focus(&self) -> bool {
        if self.confirm.is_visible() {
            self.keep.grab_focus();
            return true;
        }
        if let Some((_, button)) = self.actions.iter().find(|(_, b)| b.is_visible()) {
            button.grab_focus();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::protocol::fixture;

    #[test]
    fn estimates_require_a_live_source_and_known_size() {
        let mut row = fixture();
        row.total = 0;
        assert!(!progress(&row, 8).contains('%'));
        assert!(!progress(&row, 8).contains(tr("Time remaining")));
        row.total = 150;
        assert!(progress(&row, 10).contains("20%"));
        assert!(progress(&row, 10).contains("12 s"));
        row.state = State::Paused;
        assert!(!progress(&row, 10).contains("/s"));
        row.state = State::Running;
        row.total = 1;
        assert!(progress(&row, 10).contains("100%"));
    }
}
