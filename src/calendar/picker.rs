//! A transient date chooser inside the clock menu. Keeping the draft in a
//! sibling stack page avoids creating another Wayland surface and preserves
//! focus when the menu is on a different edge or monitor.
use super::{grid::DayGrid, model::Day, view::View};
use crate::{locale::tr, ui};
use glib::clone;
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

struct Picker {
    selected: Cell<Day>,
    days: DayGrid,
    month: gtk::ComboBoxText,
    year: gtk::SpinButton,
}

impl Picker {
    fn show(&self, day: Day, focus: bool) {
        // Update the local date first, so a synchronous combo or spin
        // notification can see that its value already matches the date.
        self.selected.set(day);
        self.month.set_active(Some(day.month as u32 - 1));
        self.year.set_value(f64::from(day.year));
        self.days.paint(
            day,
            Day::now(),
            DayGrid::dates(day),
            [super::color::Marks::default(); 42],
        );
        if focus {
            self.days.focus(day);
        }
    }

    fn shift(&self, delta: i32) {
        if let Some(day) = self.selected.get().months(delta) {
            self.show(day, false);
        }
    }
}

impl View {
    pub fn date_field(self: &Rc<Self>, entry: &gtk::Entry, hint: &'static str) -> gtk::Box {
        let field = ui::hbox(3);
        let hint = tr(hint);
        let pick = ui::icon_button("x-office-calendar-symbolic", hint);
        pick.set_widget_name(&format!("{}-pick", entry.widget_name()));
        if let Some(accessible) = pick.accessible() {
            accessible.set_name(hint);
        }
        entry.set_width_chars(10);
        entry.set_tooltip_text(Some(tr("Local date · YYYY-MM-DD")));
        entry.style_context().add_class("calendar-date");
        pick.connect_clicked(
            clone!(@weak self as view,@weak entry=>move |_|view.pick_day(&entry,hint)),
        );
        field.pack_start(entry, true, true, 0);
        field.add(&pick);
        field
    }

    fn pick_day(self: &Rc<Self>, entry: &gtk::Entry, hint: &str) {
        if self.pages.visible_child_name().as_deref() != Some("editor") {
            return;
        }
        let initial = entry.text().parse().unwrap_or(self.selected.get());
        let page = ui::vbox(11);
        let header = self.secondary_heading(hint);
        let today = ui::button(tr("Today"), "secondary");
        today.set_widget_name("calendar-pick-today");
        today.connect_clicked(clone!(@weak self as view,@weak entry=>move |_|{
            entry.set_text(&Day::now().iso());
            view.back();
            entry.grab_focus();
        }));
        header.pack_end(&today, false, false, 0);
        page.add(&header);
        let month = gtk::ComboBoxText::new();
        ui::accessible_name(&month, tr("Choose Month"));
        for number in 1..=12 {
            month.append_text(
                &Day {
                    month: number,
                    ..initial.first()
                }
                .label("%B"),
            );
        }
        let year = gtk::SpinButton::with_range(1., 9999., 1.);
        year.set_numeric(true);
        year.set_width_chars(4);
        year.set_widget_name("calendar-pick-year");
        ui::accessible_name(&year, tr("Choose Year"));
        let picker = Rc::new(Picker {
            selected: Cell::new(initial),
            days: DayGrid::new(),
            month,
            year,
        });
        let controls = ui::hbox(5);
        let prev = ui::icon_button("go-previous-symbolic", tr("Previous Month"));
        prev.connect_clicked(clone!(@weak picker=>move |_|picker.shift(-1)));
        let next = ui::icon_button("go-next-symbolic", tr("Next Month"));
        next.connect_clicked(clone!(@weak picker=>move |_|picker.shift(1)));
        controls.add(&prev);
        controls.pack_start(&picker.month, true, true, 0);
        controls.add(&picker.year);
        controls.add(&next);
        page.add(&controls);
        picker
            .month
            .connect_changed(clone!(@weak picker=>move |menu|{
                if let Some(i)=menu.active(){
                    let delta=i as i32+1-picker.selected.get().month;
                    if delta!=0 {picker.shift(delta);}
                }
            }));
        picker
            .year
            .connect_value_changed(clone!(@weak picker=>move |spin|{
                let delta=spin.value_as_int()-picker.selected.get().year;
                if delta!=0 {picker.shift(delta*12);}
            }));
        let days = picker.days.build(
            clone!(@weak picker,@weak self as view,@weak entry=>move |day,focus|{
                if focus {
                    picker.show(day,true);
                } else {
                    entry.set_text(&day.iso());
                    view.back();
                    entry.grab_focus();
                }
            }),
        );
        page.add(&days);
        page.add(&ui::label(
            tr("Choose a day or press Esc to go back."),
            "caption",
        ));
        // The chooser owns the grid for this visit only. Its controls
        // capture weak references so dropping the page frees every cell.
        page.connect_map(clone!(@strong picker=>move |_|picker.show(initial,false)));
        self.pages.add_named(&page, "date-picker");
        page.show_all();
        self.pages.set_visible_child(&page);
        picker.days.focus(initial);
    }
}
