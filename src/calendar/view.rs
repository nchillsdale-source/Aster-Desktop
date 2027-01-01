//! The clock opens a fresh, compact calendar. Its selection, editor and
//! filters belong to this visit. The persistent agenda owns no GTK widget.
use super::{
    grid::DayGrid,
    model::{time, Day, Item, Kind, Repeat},
    Calendar,
};
use crate::{locale::tr, ui};
use glib::{clone, DateTime};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

const PAGE: usize = 4;

pub(super) struct View {
    pub store: Rc<Calendar>,
    pub selected: Cell<Day>,
    pub hours24: bool,
    pub pages: gtk::Stack,
    days: DayGrid,
    month: gtk::Button,
    heading: gtk::Label,
    agenda: gtk::Box,
    page: Cell<usize>,
    pub list: Cell<Option<Kind>>,
    status: gtk::Label,
    alerts: gtk::Box,
    pending_refresh: Cell<bool>,
}

fn icon(symbol: &str, hint: &str, id: &str) -> gtk::Button {
    let hint = tr(hint);
    let button = ui::icon_button(symbol, hint);
    button.set_widget_name(id);
    if let Some(accessible) = button.accessible() {
        accessible.set_name(hint);
    }
    button
}

// A screen reader's list of buttons has no surrounding row for context.
// Translate the action alone, never the user's calendar title or notes.
fn name_action(button: &gtk::Button, action: &str, item: &Item) {
    if let Some(accessible) = button.accessible() {
        accessible.set_name(&format!("{} · {}", tr(action), item.title));
    }
}

pub(super) fn visible(widget: &impl IsA<gtk::Widget>, show: bool) {
    widget.set_no_show_all(true);
    widget.set_visible(show);
}

pub(super) fn style(widget: &impl IsA<gtk::Widget>, class: &str, enabled: bool) {
    let context = widget.style_context();
    if enabled {
        context.add_class(class);
    } else {
        context.remove_class(class);
    }
}

fn clear(box_: &gtk::Box) {
    for child in box_.children() {
        box_.remove(&child);
    }
}

impl View {
    pub fn build(store: Rc<Calendar>, hours24: bool) -> gtk::Widget {
        let main = ui::vbox(11);
        let pages = gtk::Stack::new();
        pages.set_homogeneous(false);
        pages.add_named(&main, "month");
        let root = ui::scroll(&pages);
        root.style_context().add_class("calendar-panel");
        root.set_widget_name("calendar");
        root.set_width_request(381);
        root.set_propagate_natural_height(true);
        root.set_max_content_height(658);
        let view = Rc::new(Self {
            store: store.clone(),
            selected: Cell::new(Day::now()),
            hours24,
            pages,
            days: DayGrid::new(),
            month: ui::button("", "calendar-month"),
            heading: ui::label("", "calendar-heading"),
            agenda: ui::vbox(5),
            page: Cell::new(0),
            list: Cell::new(None),
            status: ui::paragraph("", "warning"),
            alerts: ui::vbox(5),
            pending_refresh: Cell::new(false),
        });
        view.navigation(&main);
        main.add(
            &view
                .days
                .build(clone!(@weak view=>move |day,_|view.select(day,true))),
        );
        main.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        main.add(&view.alerts);
        view.actions(&main);
        main.add(&view.agenda);
        main.add(&view.status);
        view.paint();
        store.open.replace(Rc::downgrade(&view));
        // The scroll viewport anchors the view's lifetime. All button
        // closures below are weak, including callbacks on transient editors.
        root.connect_map(move |_| {
            if view.pending_refresh.take() {
                view.refresh_visible();
            }
        });
        root.upcast()
    }

    fn navigation(self: &Rc<Self>, body: &gtk::Box) {
        let head = ui::hbox(5);
        let today = ui::button(tr("Today"), "secondary");
        today.set_widget_name("calendar-today");
        today.connect_clicked(clone!(@weak self as view=>move |_|view.select(Day::now(),false)));
        self.month.set_widget_name("calendar-month");
        self.month
            .set_tooltip_text(Some(tr("Choose a Month and Year")));
        self.month
            .connect_clicked(clone!(@weak self as view=>move |_|view.month_picker()));
        self.month.set_halign(gtk::Align::Start);
        head.pack_start(&self.month, true, true, 0);
        head.add(&today);
        for (delta, symbol, hint, id) in [
            (
                -1,
                "go-previous-symbolic",
                "Previous Month",
                "calendar-previous",
            ),
            (1, "go-next-symbolic", "Next Month", "calendar-next"),
        ] {
            let arrow = icon(symbol, hint, id);
            arrow.connect_clicked(clone!(@weak self as view=>move |_| {
                if let Some(day)=view.selected.get().months(delta) {view.select(day,false);}
            }));
            head.add(&arrow);
        }
        body.add(&head);
    }

    pub fn focus_selected(&self) {
        self.days.focus(self.selected.get());
    }

    pub fn select(self: &Rc<Self>, date: Day, focus: bool) {
        self.selected.set(date);
        self.page.set(0);
        self.list.set(None);
        self.paint();
        if focus {
            self.focus_selected();
        }
    }

    fn actions(self: &Rc<Self>, body: &gtk::Box) {
        let head = ui::hbox(6);
        head.pack_start(&self.heading, true, true, 0);
        let lists = ui::button(tr("All Items"), "calendar-link");
        lists.set_widget_name("calendar-all");
        lists.set_tooltip_text(Some(tr("Browse All Events, Alarms and Tasks")));
        lists.connect_clicked(clone!(@weak self as view => move |_|view.browse()));
        head.add(&lists);
        body.add(&head);
        let actions = ui::hbox(7);
        actions.set_homogeneous(true);
        for kind in Kind::ALL {
            let button = gtk::Button::new();
            button.set_widget_name(&format!("calendar-add-{}", kind.id()));
            button.style_context().add_class("calendar-add");
            let label = ui::hbox(7);
            label.set_halign(gtk::Align::Center);
            let glyph = ui::icon(kind.icon(), 16);
            glyph.style_context().add_class(kind.id());
            label.add(&glyph);
            label.add(&ui::label(
                &format!("+ {}", kind.label()),
                "calendar-action",
            ));
            button.add(&label);
            button.set_sensitive(!self.store.locked);
            button.set_tooltip_text(Some(&format!(
                "{} {}",
                tr(&format!("Add {}", kind.english_label())),
                tr("on the selected date")
            )));
            if let Some(accessible) = button.accessible() {
                accessible.set_name(tr(&format!("Add {}", kind.english_label())));
            }
            button.connect_clicked(clone!(@weak self as view => move |_| {
                if let Ok(now)=DateTime::now_local() {
                    view.edit(Item::draft(kind,view.selected.get(),&now));
                }
            }));
            actions.add(&button);
        }
        body.add(&actions);
    }

    fn paint(self: &Rc<Self>) {
        let day = self.selected.get();
        let today = self.store.today.get();
        let dates = DayGrid::dates(day);
        let data = self.store.data.borrow();
        let mut marks = [super::color::Marks::default(); 42];
        for item in &data.items {
            item.mark_days(&dates, &mut marks);
        }
        self.days.paint(day, today, dates, marks);
        self.month.set_label(&day.label("%B %Y"));
        self.heading.set_text(&day.label("%A, %b %-d"));
        self.render_alerts(&data.items);
        let mut entries = data
            .items
            .iter()
            .filter(|it| it.listed_on(day))
            .collect::<Vec<_>>();
        entries.sort_by_key(|it| (it.done, it.minute, it.id));
        self.rows(&self.agenda, &entries, false);
        let status = if self.store.locked {
            "Cannot read calendar.json. The existing file is protected."
        } else if self.store.save_failed.get() {
            "Could not save a reminder. Retrying in a minute."
        } else {
            ""
        };
        self.status.set_text(tr(status));
        visible(&self.status, !status.is_empty());
    }

    fn render_alerts(self: &Rc<Self>, items: &[Item]) {
        clear(&self.alerts);
        let ringing = items.iter().filter(|item| item.pending.is_some());
        // Surface the newest alert first. Match the notification's first
        // entry when several alarms share a scheduled time.
        if let Some(item) = ringing.clone().max_by_key(|item| item.alert_priority()) {
            let more = ringing.count() - 1;
            let detail = if more == 0 {
                item.kind.label().into()
            } else {
                format!("{} · {more} {}", item.kind.label(), tr("more"))
            };
            let group = ui::vbox(7);
            group.style_context().add_class("calendar-ringing");
            let title = ui::short(&item.title, "calendar-heading", 26);
            let top = ui::hbox(6);
            top.pack_start(&title, true, true, 0);
            top.add(&ui::label(&detail, "caption"));
            group.add(&top);
            let actions = ui::hbox(6);
            let id = item.id;
            for (label, name, snooze) in [
                ("Snooze 5 min", "calendar-snooze", true),
                ("Dismiss", "calendar-dismiss", false),
            ] {
                let action = ui::button(tr(label), "secondary");
                action.set_widget_name(name);
                name_action(&action, label, item);
                action.connect_clicked(clone!(@weak self as view => move |button|{
                    if !button.is_mapped() {return;}
                    view.change(id,|item,now|{
                        item.pending=None;
                        item.snooze=snooze.then_some(now+300);
                        Ok(())
                    });
                }));
                actions.pack_start(&action, true, true, 0);
            }
            group.add(&actions);
            self.alerts.add(&group);
        }
        self.alerts.set_no_show_all(false);
        self.alerts.show_all();
        visible(&self.alerts, !self.alerts.children().is_empty());
    }

    fn change(
        self: &Rc<Self>,
        id: u64,
        edit: impl FnOnce(&mut Item, i64) -> Result<(), &'static str>,
    ) {
        let Ok(now) = DateTime::now_local() else {
            return;
        };
        let result = self
            .store
            .change(|data| edit(data.get_mut(id)?, now.to_unix()));
        match result {
            Ok(()) => self.refresh_rows(),
            Err(message) => {
                if self.list.get().is_some() {
                    self.back();
                }
                self.status.set_text(tr(message));
                visible(&self.status, true);
            }
        }
    }

    fn summary(&self, item: &Item, dated: bool) -> String {
        let mut info = Vec::new();
        let selected = self.selected.get();
        if let Some((day, minute)) = item.snoozed_until() {
            let when = time(minute, self.hours24);
            return if day == self.store.today.get() {
                format!("{} {when}", tr("Snoozed until"))
            } else {
                format!("{} {} {when}", tr("Snoozed until"), day.label("%b %-d"))
            };
        }
        if let Some(end) = item.end {
            let (first, last) = if dated {
                (item.day, end.day)
            } else {
                item.range_on(selected).unwrap_or((item.day, end.day))
            };
            let start_time = item.minute.map(|m| time(m, self.hours24));
            let end_time = end.minute.map(|m| time(m, self.hours24));
            let start_label = first.label("%b %-d");
            let end_label = last.label("%b %-d");
            if first == last {
                if dated {
                    info.push(first.iso());
                }
                info.push(match (start_time, end_time) {
                    (Some(start), Some(finish)) => format!("{start} – {finish}"),
                    _ => tr("All Day").into(),
                });
            } else if dated {
                if let (Some(start), Some(finish)) = (start_time, end_time) {
                    let dates = if first.year == last.year {
                        "%b %-d"
                    } else {
                        "%b %-d %Y"
                    };
                    info.push(format!(
                        "{} {start} – {} {finish}",
                        first.label(dates),
                        last.label(dates)
                    ));
                } else {
                    info.push(format!("{} – {}", first.iso(), last.iso()));
                }
            } else {
                info.push(match (start_time, end_time) {
                    (Some(start), Some(finish)) if selected == first => {
                        // An overnight daily or weekday shift may also end
                        // this morning. Keep both times in the agenda.
                        let also_ends_today = item.repeat != Repeat::Once
                            && selected
                                .shift(-1)
                                .and_then(|day| item.range_on(day))
                                .is_some_and(|(_, end)| end == selected);
                        if also_ends_today {
                            format!("{} {finish} · {} {start}", tr("Ends"), tr("Starts"))
                        } else {
                            format!(
                                "{} {start} · {} {end_label} {finish}",
                                tr("Starts"),
                                tr("Until")
                            )
                        }
                    }
                    (Some(_), Some(finish)) if selected == last => {
                        format!("{} {finish} · {} {start_label}", tr("Ends"), tr("From"))
                    }
                    (Some(_), Some(finish)) => {
                        format!("{} {end_label} {finish}", tr("Continues until"))
                    }
                    _ => format!("{} · {start_label} – {end_label}", tr("All Day")),
                });
            }
        } else {
            if dated {
                info.push(item.day.iso());
            }
            info.push(
                item.minute
                    .map_or_else(|| tr("Task").into(), |m| time(m, self.hours24)),
            );
        }
        if item.done {
            info.push(tr("Completed").into());
        } else if !item.enabled {
            info.push(tr("Off").into());
        } else if item.repeat != Repeat::Once {
            info.push(item.repeat.label().into());
        } else if item.kind != Kind::Alarm && item.reminder.is_some() {
            info.push(tr("Reminder").into());
        }
        info.join("  ·  ")
    }

    fn row(self: &Rc<Self>, item: &Item, dated: bool) -> gtk::Box {
        let row = ui::hbox(6);
        row.style_context().add_class("calendar-item");
        let id = item.id;
        let kind = item.kind;
        let toggle = match kind {
            Kind::Task => Some(if item.done {
                ("checkbox-checked-symbolic", "Mark Incomplete")
            } else {
                ("checkbox-symbolic", "Mark Complete")
            }),
            Kind::Alarm => Some(if item.enabled {
                ("alarm-symbolic", "Turn Alarm Off")
            } else {
                ("alarm-symbolic", "Enable Alarm")
            }),
            _ => None,
        };
        if item.snooze.is_some() {
            let cancel = icon(
                "alarm-symbolic",
                "Cancel Snooze",
                &format!("calendar-cancel-snooze-{id}"),
            );
            name_action(&cancel, "Cancel Snooze", item);
            cancel.style_context().add_class("alarm");
            cancel.connect_clicked(clone!(@weak self as view=>move |button|{
                if button.is_mapped() { view.change(id,|item,_|{item.snooze=None;Ok(())}); }
            }));
            row.add(&cancel);
        }
        // A snooze adds a cancel action. Keep the checkbox available so
        // finishing a task also clears its snooze in one step. A one-shot
        // alarm is already off while snoozed and must not be rearmed here.
        if let Some((glyph, hint)) = toggle.filter(|_| kind == Kind::Task || item.snooze.is_none())
        {
            let button = icon(glyph, hint, &format!("calendar-toggle-{id}"));
            name_action(&button, hint, item);
            button
                .style_context()
                .add_class(if item.enabled { kind.id() } else { "muted" });
            button.connect_clicked(clone!(@weak self as view=>move |button|{
                if !button.is_mapped() {return}
                view.change(id,|item,now|{
                    if kind==Kind::Task {
                        item.done = !item.done;
                        item.checked_at=now;
                        item.pending=None;
                        item.snooze=None;
                        Ok(())
                    } else {
                        item.enabled = !item.enabled;
                        item.scheduled(now)
                    }
                });
            }));
            row.add(&button);
        } else if kind == Kind::Event {
            row.add(&super::dots::agenda_dot(item.color));
        }
        let edit = gtk::Button::new();
        edit.set_widget_name(&format!("calendar-edit-{id}"));
        let summary = self.summary(item, dated);
        let action = format!("Edit {}", kind.english_label());
        name_action(&edit, &action, item);
        if let Some(accessible) = edit.accessible() {
            accessible.set_description(&summary);
        }
        edit.set_tooltip_text(Some(&format!(
            "{} · {}\n{summary}",
            tr(&action),
            item.title
        )));
        let content = ui::hbox(4);
        let description = ui::vbox(2);
        let title = ui::short(
            &item.title,
            if item.done {
                "calendar-done"
            } else {
                "calendar-name"
            },
            30,
        );
        title.set_single_line_mode(true);
        description.add(&title);
        let detail = ui::short(&summary, "caption", 35);
        detail.set_single_line_mode(true);
        description.add(&detail);
        content.pack_start(&description, true, true, 0);
        content.add(&ui::icon("document-edit-symbolic", 14));
        edit.add(&content);
        edit.connect_clicked(clone!(@weak self as view=>move |button|{
            if !button.is_mapped(){return;}
            let entry=view.store.data.borrow().items.iter().find(|i|i.id==id).cloned();
            if let Some(entry)=entry {view.edit(entry);}
        }));
        row.pack_start(&edit, true, true, 0);
        row
    }

    fn rows(self: &Rc<Self>, target: &gtk::Box, entries: &[&Item], dated: bool) {
        clear(target);
        let last = entries.len().saturating_sub(1) / PAGE;
        let page = self.page.get().min(last);
        self.page.set(page);
        if entries.is_empty() {
            let label = if dated {
                "No saved items in this list."
            } else {
                "Nothing scheduled for this day."
            };
            let empty = ui::label(tr(label), "caption");
            empty.set_xalign(0.5);
            empty.set_margin(12);
            target.add(&empty);
        }
        for item in entries.iter().skip(page * PAGE).take(PAGE) {
            target.add(&self.row(item, dated));
        }
        if last > 0 {
            let nav = ui::hbox(10);
            let previous = icon(
                "go-previous-symbolic",
                "Previous Entries",
                "calendar-list-previous",
            );
            let next = icon("go-next-symbolic", "Next Entries", "calendar-list-next");
            previous.set_sensitive(page > 0);
            next.set_sensitive(page < last);
            for (button, index) in [(&previous, page.saturating_sub(1)), (&next, page + 1)] {
                button.connect_clicked(clone!(@weak self as view=>move |_|{
                    view.page.set(index);
                    view.refresh_rows();
                }));
            }
            nav.add(&previous);
            let count = ui::label(
                &format!("{} {} {}", page + 1, tr("of"), last + 1),
                "caption",
            );
            count.set_xalign(0.5);
            nav.pack_start(&count, true, true, 0);
            nav.add(&next);
            target.add(&nav);
        }
        target.show_all();
    }

    fn refresh_rows(self: &Rc<Self>) {
        if self.list.get().is_some() {
            self.browse();
        } else {
            self.paint();
        }
    }

    fn browse(self: &Rc<Self>) {
        let root = ui::vbox(10);
        root.add(&self.secondary_heading(tr("All Items")));
        let categories = ui::hbox(6);
        categories.set_homogeneous(true);
        let kind = self.list.get().unwrap_or(Kind::Event);
        if self.list.replace(Some(kind)).is_none() {
            self.page.set(0);
        }
        for choice in Kind::ALL {
            let tab = ui::button(&format!("{}s", choice.label()), "secondary");
            tab.set_widget_name(&format!("calendar-list-{}", choice.id()));
            style(&tab, "selected", kind == choice);
            tab.connect_clicked(clone!(@weak self as view => move |_| {
                view.list.set(Some(choice));view.page.set(0);view.browse();
            }));
            categories.add(&tab);
        }
        root.add(&categories);
        let items = ui::vbox(5);
        let data = self.store.data.borrow();
        let mut entries = data
            .items
            .iter()
            .filter(|v| v.kind == kind)
            .collect::<Vec<_>>();
        // Future dates and incomplete tasks first. Keep past entries for
        // reference without burying today's appointments at the bottom.
        let today = self.store.today.get();
        entries.sort_by_key(|item| {
            (
                item.done || !item.enabled,
                item.repeat == Repeat::Once && item.end.map_or(item.day, |end| end.day) < today,
                item.day,
                item.minute,
                item.id,
            )
        });
        self.rows(&items, &entries, true);
        root.add(&items);
        drop(data);
        self.secondary("items", &root);
    }

    fn month_picker(self: &Rc<Self>) {
        let page = ui::vbox(12);
        page.add(&self.secondary_heading("Choose Month"));
        let selected = self.selected.get();
        let year = gtk::SpinButton::with_range(1., 9999., 1.);
        year.set_numeric(true);
        year.set_value(f64::from(selected.year));
        year.set_widget_name("calendar-year");
        ui::accessible_name(&year, tr("Choose Year"));
        page.add(&year);
        let months = gtk::Grid::new();
        months.set_column_spacing(7);
        months.set_row_spacing(7);
        months.set_column_homogeneous(true);
        months.set_hexpand(true);
        for i in 0..12 {
            let month = Day {
                year: selected.year,
                month: i + 1,
                day: 1,
            };
            let button = ui::button(&month.label("%b"), "secondary");
            button.set_widget_name(&format!("calendar-month-{}", i + 1));
            button.set_hexpand(true);
            style(&button, "selected", month.month == selected.month);
            button.connect_clicked(clone!(@weak self as view,@weak year => move |_|{
                year.update();
                let chosen=Day{year:year.value_as_int(),..month};
                // Back paints the selected month. Avoid first repainting
                // the old month and rebuilding its agenda just to discard it.
                view.selected.set(chosen);
                view.back();
            }));
            months.attach(&button, i % 3, i / 3, 1, 1);
        }
        page.add(&months);
        self.secondary("chooser", &page);
    }

    pub fn secondary_heading(self: &Rc<Self>, title: &str) -> gtk::Box {
        let head = ui::hbox(7);
        let back = icon("go-previous-symbolic", "Back to Calendar", "calendar-back");
        back.connect_clicked(clone!(@weak self as view=>move |_|{view.back();}));
        head.add(&back);
        head.add(&ui::label(tr(title), "title"));
        head
    }

    pub fn secondary(&self, name: &str, content: &gtk::Box) {
        let previous = self
            .pages
            .visible_child()
            .filter(|_| self.pages.visible_child_name().as_deref() != Some("month"));
        if let Some(previous) = previous {
            self.pages.remove(&previous);
        }
        self.pages.add_named(content, name);
        content.show_all();
        self.pages.set_visible_child(content);
    }

    pub fn back(self: &Rc<Self>) -> bool {
        if self.pages.visible_child_name().as_deref() == Some("month") {
            return false;
        }
        // The date chooser lives above its editor. Escape and Back must
        // preserve the draft, including a partially entered date.
        if self.pages.visible_child_name().as_deref() == Some("date-picker") {
            if let Some(child) = self.pages.visible_child() {
                self.pages.remove(&child);
            }
            self.pages.set_visible_child_name("editor");
            return true;
        }
        if let Some(child) = self.pages.visible_child() {
            self.pages.remove(&child);
        }
        self.pages.set_visible_child_name("month");
        self.list.set(None);
        self.page.set(0);
        self.paint();
        true
    }

    pub fn update(self: &Rc<Self>) {
        if self.pages.is_mapped() {
            self.refresh_visible();
        } else {
            // Several ticks while hidden only need one repaint on remap.
            self.pending_refresh.set(true);
        }
    }

    fn refresh_visible(self: &Rc<Self>) {
        // Refresh the visible list, leaving a draft or chooser untouched.
        // Keep a user-selected date fixed when the clock rolls over.
        match self.pages.visible_child_name().as_deref() {
            Some("month") => self.paint(),
            Some("items") => self.browse(),
            _ => {}
        }
    }
}
