//! The month and date pickers share a fixed-size, keyboard-navigable grid.
//! No marker participates in measuring the label or its selection rectangle.
use super::{
    color::Marks,
    dots::Dots,
    model::{Day, GridDates},
    view::style,
};
use glib::clone;
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

// The day label occupies the *entire* uniform button. Indicators are
// overlays, so adding an event never changes the number's baseline.
struct DayCell {
    date: Rc<Cell<Option<Day>>>,
    button: gtk::Button,
    text: gtk::Label,
    markers: Dots,
}

impl DayCell {
    fn new() -> Self {
        let button = gtk::Button::new();
        button.style_context().add_class("calendar-day");
        let overlay = gtk::Overlay::new();
        let text = gtk::Label::new(None);
        text.set_justify(gtk::Justification::Center);
        overlay.add(&text);
        let markers = Dots::new();
        overlay.add_overlay(&markers.area);
        overlay.set_overlay_pass_through(&markers.area, true);
        button.add(&overlay);
        Self {
            date: Rc::new(Cell::new(None)),
            button,
            text,
            markers,
        }
    }

    fn set(&self, day: Option<Day>, selected: Day, today: Day, marks: Marks) {
        self.date.set(day);
        self.button.set_sensitive(day.is_some());
        // Treat all six weeks as one Tab stop. Arrow and Page keys move
        // this stop along with the selection, including across months.
        self.button.set_can_focus(day == Some(selected));
        let Some(day) = day else {
            // At the limits of the supported years this reused cell is
            // blank. Clear the previous month's styling and spoken name.
            self.button.set_widget_name("calendar-empty-day");
            for class in ["outside", "current", "chosen"] {
                style(&self.button, class, false);
            }
            if let Some(accessible) = self.button.accessible() {
                accessible.set_name("");
            }
            self.text.set_text("");
            self.markers.set(Marks::default(), false);
            self.button.set_tooltip_text(None);
            return;
        };
        self.button
            .set_widget_name(&format!("calendar-day-{}", day.iso()));
        self.text.set_text(&day.day.to_string());
        style(&self.button, "outside", day.month != selected.month);
        style(&self.button, "current", day == today);
        style(&self.button, "chosen", day == selected);
        let mut hint = day.label("%A, %B %e, %Y");
        if day == today {
            hint.push_str(" · ");
            hint.push_str(crate::locale::tr("Today"));
        }
        if day == selected {
            hint.push_str(" · ");
            hint.push_str(crate::locale::tr("Selected"));
        }
        self.markers.set(marks, day == selected);
        hint.push_str(&marks.hint());
        if let Some(accessible) = self.button.accessible() {
            accessible.set_name(&hint);
        }
        self.button.set_tooltip_text(Some(&hint));
    }
}

pub(super) struct DayGrid {
    cells: [DayCell; 42],
}

impl DayGrid {
    pub fn new() -> Self {
        Self {
            cells: std::array::from_fn(|_| DayCell::new()),
        }
    }

    pub fn dates(selected: Day) -> GridDates {
        GridDates::new(selected, crate::locale::week_offset())
    }

    pub fn focus(&self, day: Day) {
        if let Some(cell) = self.cells.iter().find(|cell| cell.date.get() == Some(day)) {
            cell.button.grab_focus();
        }
    }

    pub fn paint(&self, selected: Day, today: Day, dates: GridDates, marks: [Marks; 42]) {
        for ((cell, date), marks) in self.cells.iter().zip(dates.days).zip(marks) {
            cell.set(date, selected, today, marks);
        }
    }

    pub fn build(&self, activate: impl Fn(Day, bool) + 'static) -> gtk::Grid {
        let activate = Rc::new(activate);
        let grid = gtk::Grid::new();
        grid.set_widget_name("calendar-grid");
        grid.set_column_homogeneous(true);
        grid.set_column_spacing(4);
        grid.set_row_spacing(3);
        grid.set_hexpand(true);
        // A known Sunday gives short, localized weekday names without
        // coupling the display order to the current date.
        let sunday = Day {
            year: 2023,
            month: 1,
            day: 1,
        };
        for column in 0..7 {
            let name = sunday
                .shift(column + crate::locale::week_offset())
                .unwrap()
                .label("%a");
            let text = gtk::Label::new(Some(&name));
            text.style_context().add_class("calendar-week");
            grid.attach(&text, column, 0, 1, 1);
        }
        for (index, cell) in self.cells.iter().enumerate() {
            grid.attach(&cell.button, index as i32 % 7, index as i32 / 7 + 1, 1, 1);
            let date = cell.date.clone();
            cell.button
                .connect_clicked(clone!(@strong date,@strong activate=>move |_| {
                    if let Some(day)=date.get() {activate(day,false);}
                }));
            cell.button.connect_key_press_event(
                clone!(@strong activate=>@default-return glib::Propagation::Proceed,move |_,key| {
                    use gdk::keys::constants as k;
                    let Some(day)=date.get() else {return glib::Propagation::Proceed};
                    let step=if key.state().contains(gdk::ModifierType::CONTROL_MASK) {12}else{1};
                    let target=match key.keyval() {
                        k::Left=>day.shift(-1),k::Right=>day.shift(1),
                        k::Up=>day.shift(-7),k::Down=>day.shift(7),
                        k::Page_Up=>day.months(-step),k::Page_Down=>day.months(step),
                        k::Home=>Some(Day::now()),
                        _=>return glib::Propagation::Proceed,
                    };
                    if let Some(target)=target {activate(target,true);}
                    glib::Propagation::Stop
                }),
            );
        }
        grid
    }
}
