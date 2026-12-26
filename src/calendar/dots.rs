//! Draw color chips and the entire row of markers with small Cairo circles.
//! Repainting a busy month needs no per-event GTK objects or generated CSS.
use super::{
    color::{Color, Marks, PALETTE},
    view::{style, visible},
};
use crate::ui;
use glib::clone;
use gtk::prelude::*;
use std::{cell::Cell, f64::consts::TAU, rc::Rc};

fn circle(cr: &cairo::Context, color: Color, x: f64, y: f64, r: f64, selected: bool) {
    let Color(r8, g8, b8) = color;
    let (red, green, blue) = (
        f64::from(r8) / 255.,
        f64::from(g8) / 255.,
        f64::from(b8) / 255.,
    );
    cr.arc(x, y, r, 0., TAU);
    cr.set_source_rgb(red, green, blue);
    let _ = cr.fill_preserve();
    // A dark rim keeps pale dots clear on the peach selection. Lift dark
    // custom shades away from the graphite background on other days.
    if selected {
        cr.set_source_rgba(0.13, 0.10, 0.13, 0.93);
    } else if 0.213 * red + 0.715 * green + 0.072 * blue < 0.47 {
        cr.set_source_rgba(0.88, 0.92, 1., 0.95);
    } else {
        cr.set_source_rgba(0.08, 0.10, 0.14, 0.15);
    }
    cr.set_line_width(1.);
    let _ = cr.stroke();
}

pub(super) struct Dots {
    pub area: gtk::DrawingArea,
    state: Rc<Cell<(Marks, bool)>>,
}

impl Dots {
    pub fn new() -> Self {
        let state = Rc::new(Cell::new((Marks::default(), false)));
        let area = gtk::DrawingArea::new();
        area.set_valign(gtk::Align::End);
        area.set_height_request(8);
        area.set_margin_bottom(2);
        area.style_context().add_class("calendar-dot");
        area.connect_draw(clone!(@strong state=>move |area,cr|{
            let (marks,selected)=state.get();
            let colors=marks.colors().iter().copied()
                .chain(marks.alarm.then_some(Color(255,189,150)))
                .chain(marks.task.then_some(Color(141,215,192)));
            let count=marks.colors().len()+usize::from(marks.alarm)+usize::from(marks.task)+usize::from(marks.more);
            if count==0 {return glib::Propagation::Proceed;}
            let width=f64::from(area.allocated_width());
            let step=((width-4.)/count as f64).clamp(3.,8.);
            let radius=(step*0.39).min(3.);
            let mut x=width/2.-step*(count-1) as f64/2.;
            for color in colors {
                circle(cr,color,x,4.,radius,selected);
                x+=step;
            }
            if marks.more {
                if selected {cr.set_source_rgb(0.16,0.12,0.12);}else{cr.set_source_rgb(0.87,0.9,0.98);}
                cr.set_line_width(1.4);
                cr.move_to(x-radius,4.);cr.line_to(x+radius,4.);
                cr.move_to(x,4.-radius);cr.line_to(x,4.+radius);
                let _=cr.stroke();
            }
            glib::Propagation::Proceed
        }));
        Self { area, state }
    }

    pub fn set(&self, marks: Marks, selected: bool) {
        style(&self.area, "event", marks.count > 0);
        style(&self.area, "alarm", marks.alarm);
        style(&self.area, "task", marks.task);
        visible(&self.area, marks.count > 0 || marks.alarm || marks.task);
        if self.state.replace((marks, selected)) != (marks, selected) {
            self.area.queue_draw();
        }
    }
}

pub(super) fn agenda_dot(color: Color) -> gtk::DrawingArea {
    let dot = gtk::DrawingArea::new();
    dot.set_size_request(32, 24);
    let hint = format!(
        "{} · {} · {}",
        crate::locale::tr("Event color"),
        color.label(),
        color.hex()
    );
    dot.set_tooltip_text(Some(&hint));
    if let Some(accessible) = dot.accessible() {
        accessible.set_name(&hint);
    }
    dot.connect_draw(move |dot, cr| {
        circle(
            cr,
            color,
            16.,
            f64::from(dot.allocated_height()) / 2.,
            6.,
            false,
        );
        glib::Propagation::Proceed
    });
    dot
}

/// Named quick picks cover ordinary use. The editable hex field is the
/// single source of truth, including when reopening a custom color.
pub(super) fn choices(input: &gtk::Entry) -> gtk::Box {
    let row = ui::hbox(4);
    for (name, color) in PALETTE {
        let pick = gtk::Button::new();
        pick.style_context().add_class("calendar-swatch");
        pick.set_widget_name(&format!("calendar-color-{}", name.to_lowercase()));
        let name = crate::locale::tr(name);
        pick.set_tooltip_text(Some(&format!("{name} · {}", color.hex())));
        if let Some(accessible) = pick.accessible() {
            accessible.set_name(name);
        }
        let chip = gtk::DrawingArea::new();
        chip.set_size_request(23, 26);
        chip.connect_draw(
            clone!(@weak input=>@default-return glib::Propagation::Proceed,move |area,cr|{
                let x=f64::from(area.allocated_width())/2.;
                let y=f64::from(area.allocated_height())/2.;
                circle(cr,color,x,y,8.5,false);
                if input.text().parse::<Color>()==Ok(color){
                    cr.set_line_width(1.9);
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.set_source_rgb(0.08,0.09,0.12);
                    cr.move_to(x-3.5,y);cr.line_to(x-1.,y+2.5);cr.line_to(x+3.6,y-2.5);
                    let _=cr.stroke();
                }
                glib::Propagation::Proceed
            }),
        );
        pick.add(&chip);
        pick.connect_clicked(clone!(@weak input=>move |_|input.set_text(&color.hex())));
        row.add(&pick);
    }
    let sample = gtk::DrawingArea::new();
    sample.set_size_request(14, 22);
    sample.set_halign(gtk::Align::End);
    sample.set_margin_end(6);
    sample.connect_draw(
        clone!(@weak input=>@default-return glib::Propagation::Proceed,move |area,cr|{
            if let Ok(color)=input.text().parse::<Color>(){
                circle(cr,color,7.,f64::from(area.allocated_height())/2.,5.5,false);
            }
            glib::Propagation::Proceed
        }),
    );
    let field = gtk::Overlay::new();
    field.add(input);
    field.add_overlay(&sample);
    field.set_overlay_pass_through(&sample, true);
    input.set_width_chars(7);
    input.set_max_width_chars(7);
    input.style_context().add_class("calendar-hex");
    input.set_tooltip_text(Some("Custom event color · #RRGGBB"));
    if let Some(accessible) = input.accessible() {
        accessible.set_name("Event color in hexadecimal");
    }
    input.connect_changed(clone!(@weak row=>move |entry|{
        style(entry,"invalid",entry.text().parse::<Color>().is_err());
        row.queue_draw();
    }));
    row.pack_start(&field, true, true, 0);
    row
}
