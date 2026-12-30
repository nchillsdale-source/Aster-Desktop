//! The same native, labelled controls live in Aster Settings and Lumen's
//! popover. Only the owning Lumen window needs an immediate callback.
//! Other open windows receive the atomic save through their file monitors.
use super::{folders::Target, Browser, Change, Mode, Options, Spacing};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

pub(in crate::lumen) fn panel() -> gtk::Box {
    let group = ui::preferences::group(tr("File Views"));
    group.add(&ui::paragraph(
        tr("Choose the default layout, icon size and spacing for folders without a saved view."),
        "pref-help",
    ));
    group.add(&controls(Target::Defaults, |_| {}));
    crate::lumen::settings::view_memory(&group);
    group
}

impl Browser {
    pub(in crate::lumen) fn view_options(self: &Rc<Self>) {
        let anchor = &self.frame.more;
        let popover = crate::launcher::actions::popup(anchor, anchor);
        ui::accessible_name(&popover, tr("View Options"));
        let body = ui::vbox(10);
        body.set_widget_name("lumen-view-menu");
        body.set_margin(7);
        body.set_width_request(300);
        let target = self.view_target();
        let title = if target == Target::Defaults {
            tr("View Options")
        } else {
            tr("View for This Folder")
        };
        body.add(&ui::label(title, "pref-title"));
        body.add(&controls(
            target,
            glib::clone!(@weak self as browser => move |options| browser.view_saved(options)),
        ));
        self.present_menu(&popover, &body, crate::lumen::menu::Kind::Options);
    }
}

fn choice(grid: &gtk::Grid, row: i32, id: &str, label: &str) -> gtk::ComboBoxText {
    let control = gtk::ComboBoxText::new();
    control.set_widget_name(id);
    control.set_hexpand(true);
    control.set_height_request(38);
    ui::accessible_name(&control, label);
    // GtkScrolledWindow asks for a natural height at the smallest width.
    // A character-wrapping grid caption can then reserve one line per
    // letter, leaving an empty half-page below this three-row popover.
    let caption = ui::label(label, "pref-caption");
    caption.set_mnemonic_widget(Some(&control));
    grid.attach(&caption, 0, row, 1, 1);
    grid.attach(&control, 1, row, 1, 1);
    control
}

fn controls(target: Target, on_save: impl Fn(Options) + 'static) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_column_spacing(12);
    grid.set_row_spacing(8);
    grid.style_context().add_class("lumen-view-controls");
    let layout = choice(&grid, 0, "lumen-layout", tr("Layout"));
    for name in ["Details", "Icons", "Compact", "Tiles", "Gallery"] {
        layout.append_text(tr(name));
    }
    let size = choice(&grid, 1, "lumen-icon-size", tr("Icon Size"));
    let spacing = choice(&grid, 2, "lumen-spacing", tr("Spacing"));
    for name in ["Tight", "Normal", "Roomy"] {
        spacing.append_text(tr(name));
    }
    let reset = ui::button(
        if target == Target::Defaults {
            tr("Reset View")
        } else {
            tr("Use Default View")
        },
        "secondary",
    );
    reset.set_widget_name("lumen-reset-view");
    reset.set_halign(gtk::Align::End);
    grid.attach(&reset, 0, 3, 2, 1);
    let error = ui::paragraph(tr("Could not save view options."), "warning");
    error.set_widget_name("lumen-view-error");
    error.set_no_show_all(true);
    if let Some(info) = error.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    grid.attach(&error, 0, 4, 2, 1);

    // Changing layout changes the available sizes too. Suppress the
    // signals emitted as the combo boxes are repopulated and on rollback.
    let syncing = Rc::new(Cell::new(false));
    let current = Rc::new(Cell::new(None));
    let reflect = glib::clone!(@weak layout, @weak size, @weak spacing, @strong syncing, @strong current => move |options: Options| {
        syncing.set(true);
        layout.set_active(Some(options.mode as u32));
        if current.replace(Some(options.mode)) != Some(options.mode) {
            size.remove_all();
            for step in options.mode.sizes() {
                size.append_text(&format!("{} px", step as i32));
            }
        }
        size.set_active(Some(options.profile().size.into()));
        spacing.set_active(Some(options.profile().spacing as u32));
        syncing.set(false);
    });
    let save = Rc::new(
        glib::clone!(@strong reflect, @weak error, @strong target => move |change| {
            if syncing.get() { return; }
            match target.save(change) {
                Ok(value) => {
                    error.hide();
                    reflect(value);
                    on_save(value);
                }
                Err(_) => {
                    reflect(target.load());
                    error.show();
                }
            }
        }),
    );
    layout.connect_changed(glib::clone!(@strong save => move |combo| {
        if let Some(index) = combo.active() {
            save(Change::Layout(Mode::ALL[index as usize]));
        }
    }));
    size.connect_changed(glib::clone!(@strong save => move |combo| {
        if let Some(index) = combo.active() {
            save(Change::Size(index as u8));
        }
    }));
    spacing.connect_changed(glib::clone!(@strong save => move |combo| {
        if let Some(index) = combo.active() {
            save(Change::Spacing([Spacing::Tight, Spacing::Normal, Spacing::Roomy][index as usize]));
        }
    }));
    reset.connect_clicked(move |_| save(Change::Reset));

    let observer = Rc::new(Cell::new(None));
    grid.connect_map(glib::clone!(@strong observer => move |_| {
        observer.set(Options::watch(glib::clone!(@strong target, @strong reflect => move |defaults| reflect(target.resolve(defaults)))));
        reflect(target.load());
    }));
    grid.connect_unmap(move |_| {
        if let Some(monitor) = observer.take() {
            monitor.cancel();
        }
    });
    grid
}
