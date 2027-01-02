//! Concrete card renderers. Each view exposes a lightweight refresh callback
//! and drops its references when removed. Notes never trigger metric polling.
use super::{
    data::{self, Readings, Sources},
    drag_handle,
    model::{Card, Kind, Recipe, Size},
    Binding, Workspace,
};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::{
    cell::Cell,
    f64::consts::{FRAC_PI_2, TAU},
    rc::Rc,
};

pub(super) struct View {
    pub widget: gtk::Box,
    pub sources: Sources,
    pub shows_clock: bool,
    pub timer: Option<super::focus::Timer>,
    pub refresh: Box<dyn Fn(&Readings)>,
}

pub(super) fn build(board: &Rc<Workspace>, index: usize, card: &Card) -> View {
    let recipe = &card.recipe;
    let outer = ui::vbox(9);
    outer.set_size_request(recipe.width(), recipe.height());
    outer.style_context().add_class(recipe.tint.class());
    let mut view = View {
        widget: outer.clone(),
        sources: Sources::default(),
        shows_clock: recipe.kind == Kind::Clock,
        timer: None,
        refresh: Box::new(|_| {}),
    };
    if recipe.kind == Kind::Clock {
        let (face, refresh) = clock(recipe);
        outer.add(&drag_handle(board, index, &face));
        view.refresh = refresh;
        return view;
    }
    outer.style_context().add_class("widget");
    // Preserve both lines of Git metadata and all three file activity
    // rows without letting GTK expand a Small card into its neighbors.
    if recipe.size == Size::Small
        && matches!(
            recipe.kind,
            Kind::GitOverview | Kind::AgentQueue | Kind::FileChanges
        )
    {
        outer.style_context().add_class("compact-development");
        outer.set_spacing(5);
    }
    if matches!(
        recipe.kind,
        Kind::Checklist | Kind::FocusTimer | Kind::Converter
    ) {
        outer.style_context().add_class("utility");
    } else if recipe.kind == Kind::Calculator {
        // The keypad has its own compact input layout.
        outer.style_context().add_class("calculator-card");
    }
    let head = ui::hbox(7);
    let mark = ui::icon(recipe.kind.icon(), 17);
    mark.style_context().add_class("tint");
    let title = ui::label(recipe.display_title(), "widget-title");
    title.set_ellipsize(pango::EllipsizeMode::End);
    head.add(&mark);
    head.pack_start(&title, true, true, 0);
    let row = ui::hbox(0);
    row.pack_start(&drag_handle(board, index, &head), true, true, 0);
    let menu = ui::icon_button("view-more-horizontal-symbolic", tr("Edit Widget"));
    board.observe_title(
        &outer,
        index,
        glib::clone!(@weak title, @weak menu => move |name| {
            update(&title, name);
            title.set_tooltip_text(Some(name));
            menu.set_tooltip_text(Some(tr("Edit Widget")));
            ui::accessible_name(&menu, tr("Edit Widget"));
        }),
    );
    menu.style_context().add_class("widget-edit");
    let weak = Rc::downgrade(board);
    menu.connect_clicked(move |button| {
        if let Some(board) = weak.upgrade().filter(|_| button.is_mapped()) {
            (board.open)(Some(index));
        }
    });
    row.add(&menu);
    outer.add(&row);
    let binding = || Binding::new(board, &outer, index, card);
    match recipe.kind {
        Kind::Checklist => super::checklist::build(&outer, card, binding()),
        Kind::FocusTimer => view.timer = Some(super::focus::build(&outer, card, binding())),
        Kind::Converter => super::converter::build(&outer, card, binding()),
        Kind::Calculator => super::calculator::build(&outer, card, binding()),
        Kind::Monitor => {
            let (monitor, refresh) = monitor(recipe, board);
            outer.pack_start(&monitor, true, true, 0);
            view.refresh = refresh;
            view.sources = Sources::ALL;
        }
        Kind::Note => note(&outer, recipe, board, index),
        Kind::GitOverview => board.git.attach(&outer, board, index, recipe.live_git),
        Kind::AgentQueue => board.agent_card(&outer),
        Kind::FileChanges => board.changes.attach(&outer),
        Kind::Custom => {
            let body = ui::label("", "custom-text");
            body.set_line_wrap(true);
            body.set_line_wrap_mode(pango::WrapMode::WordChar);
            body.set_ellipsize(pango::EllipsizeMode::End);
            body.set_lines(match recipe.size {
                Size::Small => 2,
                Size::Medium => 3,
                Size::Large => 5,
            });
            body.set_max_width_chars(1);
            body.set_yalign(0.);
            outer.pack_start(&body, true, true, 0);
            let text = recipe.display_text().into_owned();
            view.sources = Sources::for_template(&text);
            view.shows_clock = data::FIELDS[..3].iter().any(|(_, t)| text.contains(t));
            // Populate even a static card mounted during Gaming Mode.
            body.set_text(&data::expand(&text, &board.metrics.borrow()));
            view.refresh = Box::new(move |metrics| update(&body, &data::expand(&text, metrics)));
        }
        Kind::Clock => unreachable!(),
    }
    view
}

fn update(label: &gtk::Label, text: &str) {
    // Setting even an unchanged label triggers a new allocation in GTK.
    if label.text().as_str() != text {
        label.set_text(text);
    }
}

type Live = (gtk::Box, Box<dyn Fn(&Readings)>);

fn clock(recipe: &Recipe) -> Live {
    let face = ui::vbox(0);
    face.style_context().add_class(match recipe.size {
        Size::Small => "clock-small",
        Size::Medium => "clock-medium",
        Size::Large => "clock-large",
    });
    let row = ui::hbox(9);
    let time = ui::label("", "clock-time");
    let period = ui::label("", "clock-period");
    let day = ui::label("", "clock-date");
    period.set_valign(gtk::Align::End);
    let military = recipe.twenty_four_hour;
    row.add(&time);
    if !military {
        row.add(&period);
    }
    face.add(&row);
    face.add(&day);
    (
        face,
        Box::new(move |_| {
            update(
                &time,
                &data::date(if military { "%H:%M" } else { "%-I:%M" }),
            );
            if !military {
                update(&period, &data::date("%p"));
            }
            update(&day, &data::date("%A, %B %-d"));
        }),
    )
}

/// The rings are plain Cairo paths, redrawn only when a percentage changes.
/// The text equivalent is also exposed as a tooltip for each reading.
fn monitor(recipe: &Recipe, board: &Workspace) -> Live {
    fn describe(label: &gtk::Label, usage: &str) {
        let detail = format!("{} · {}", tr(usage), label.text());
        label.set_tooltip_text(Some(&detail));
        ui::accessible_name(label, &detail);
    }
    let row = ui::hbox(2);
    row.set_homogeneous(true);
    row.set_valign(gtk::Align::Center);
    let mut rings = Vec::new();
    let width = match recipe.size {
        Size::Small => 49,
        Size::Medium => 61,
        Size::Large => 78,
    };
    for (name, usage, color) in [
        ("CPU", "CPU usage", (1., 0.70, 0.54)),
        ("RAM", "RAM usage", (0.61, 0.79, 1.)),
        ("Disk", "Disk usage", (0.58, 0.855, 0.77)),
    ] {
        let dial = gtk::Overlay::new();
        let gauge = gtk::DrawingArea::new();
        gauge.set_size_request(width, width);
        let reading = Rc::new(Cell::new(None::<u8>));
        gauge.connect_draw(glib::clone!(@strong reading => move |w,c| {
            let x=w.allocated_width() as f64/2.;
            let y=w.allocated_height() as f64/2.;
            let r=x.min(y)-3.;
            c.set_line_width(4.);
            c.set_line_cap(cairo::LineCap::Round);
            c.set_source_rgba(color.0,color.1,color.2,0.16);
            c.arc(x,y,r,0.,TAU);
            let _ = c.stroke();
            if let Some(value) = reading.get() {
                c.set_source_rgb(color.0,color.1,color.2);
                c.arc(x,y,r,-FRAC_PI_2, -FRAC_PI_2+TAU*(f64::from(value)/100.));
                let _ = c.stroke();
            }
            glib::Propagation::Stop
        }));
        dial.add(&gauge);
        let percent = ui::label("–", "reading");
        percent.set_xalign(0.5);
        dial.add_overlay(&percent);
        let col = ui::vbox(7);
        col.add(&dial);
        let caption = ui::label(tr(name), "gauge-label");
        board.language.observe(
            &col,
            glib::clone!(@weak caption, @weak percent => move || {
                update(&caption, tr(name));
                describe(&percent, usage);
            }),
        );
        caption.set_xalign(0.5);
        col.add(&caption);
        row.add(&col);
        rings.push((reading, gauge, percent, usage));
    }
    (
        row,
        Box::new(move |metrics| {
            for (i, (old, gauge, label, usage)) in rings.iter().enumerate() {
                if old.replace(metrics.values[i]) != metrics.values[i] {
                    let value = metrics.format(i);
                    label.set_text(&value);
                    describe(label, usage);
                    gauge.queue_draw();
                }
            }
        }),
    )
}

fn note(parent: &gtk::Box, recipe: &Recipe, board: &Rc<Workspace>, index: usize) {
    let area = gtk::Overlay::new();
    let text = gtk::TextView::new();
    ui::accessible_name(&text, recipe.display_title());
    text.set_wrap_mode(gtk::WrapMode::WordChar);
    text.set_pixels_below_lines(4);
    text.style_context().add_class("note-text");
    let buffer = text.buffer().expect("GTK creates a text buffer");
    buffer.set_text(&recipe.display_text());
    let scroll = crate::ui::scroller();
    scroll.add(&text);
    area.add(&scroll);
    let hint = ui::label(tr("Write a note…"), "note-placeholder");
    board.observe_title(
        &area,
        index,
        glib::clone!(@weak hint, @weak text => move |name| {
            update(&hint, tr("Write a note…"));
            ui::accessible_name(&text, name);
        }),
    );
    hint.set_valign(gtk::Align::Start);
    hint.set_no_show_all(true);
    hint.set_visible(recipe.text.is_empty());
    area.add_overlay(&hint);
    area.set_overlay_pass_through(&hint, true);
    // A pending GTK paste can outlive the view. Ignore it after the card
    // was removed or rebuilt, when this index could belong to another note.
    buffer.connect_changed(glib::clone!(@weak board, @weak parent => move |buffer| {
        if parent.parent().is_none() {
            return;
        }
        hint.set_visible(buffer.char_count() == 0);
        let text = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), true)
            .unwrap_or_default();
        board.note(index, text.to_string());
    }));
    parent.pack_start(&area, true, true, 0);
}
