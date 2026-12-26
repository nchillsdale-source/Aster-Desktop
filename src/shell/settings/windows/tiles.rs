//! Native GTK radio buttons provide names, checked state and arrow-key
//! navigation. Each thumbnail repeats its position in visible text below.
use super::{protocol::Zone, tr, ui};
use gtk::prelude::*;

pub(super) const TILES: [(Zone, &str); 9] = [
    (Zone::TopLeft, "Top left"),
    (Zone::Top, "Top half"),
    (Zone::TopRight, "Top right"),
    (Zone::Left, "Left half"),
    (Zone::Center, "Center"),
    (Zone::Right, "Right half"),
    (Zone::BottomLeft, "Bottom left"),
    (Zone::Bottom, "Bottom half"),
    (Zone::BottomRight, "Bottom right"),
];

pub(super) fn title(zone: Zone) -> &'static str {
    tr(TILES.iter().find(|(z, _)| *z == zone).unwrap().1)
}

fn diagram(zone: Zone) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_size_request(48, 31);
    area.connect_draw(move |area, cr| {
        let w = 36_f64.min(f64::from(area.allocated_width()) - 2.);
        let h = 23_f64.min(f64::from(area.allocated_height()) - 2.);
        let x = ((f64::from(area.allocated_width()) - w) / 2.).round();
        let y = ((f64::from(area.allocated_height()) - h) / 2.).round();
        ui::preferences::rounded(cr, x, y, w, h, 3.);
        cr.set_source_rgb(0.075, 0.09, 0.125);
        let _ = cr.fill_preserve();
        cr.set_source_rgb(0.68, 0.73, 0.81);
        cr.set_line_width(1.2);
        let _ = cr.stroke();
        let (left, top, width, height) = match zone {
            Zone::TopLeft => (0., 0., 0.5, 0.5),
            Zone::Top => (0., 0., 1., 0.5),
            Zone::TopRight => (0.5, 0., 0.5, 0.5),
            Zone::Left => (0., 0., 0.5, 1.),
            Zone::Center => (0.15, 0.15, 0.7, 0.7),
            Zone::Right => (0.5, 0., 0.5, 1.),
            Zone::BottomLeft => (0., 0.5, 0.5, 0.5),
            Zone::Bottom => (0., 0.5, 1., 0.5),
            Zone::BottomRight => (0.5, 0.5, 0.5, 0.5),
        };
        ui::preferences::rounded(
            cr,
            x + 2.5 + left * (w - 4.),
            y + 2.5 + top * (h - 4.),
            width * (w - 4.) - 1.,
            height * (h - 4.) - 1.,
            1.3,
        );
        cr.set_source_rgb(1., 0.73, 0.56);
        let _ = cr.fill();
        glib::Propagation::Proceed
    });
    area
}

pub(super) fn grid(select: impl Fn(Zone) + Clone + 'static) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_column_homogeneous(true);
    grid.set_row_spacing(4);
    grid.set_column_spacing(4);
    let mut first = None;
    for (i, (zone, _)) in TILES.into_iter().enumerate() {
        let button = gtk::RadioButton::new();
        if let Some(leader) = first.as_ref() {
            button.join_group(Some(leader));
        } else {
            first = Some(button.clone());
        }
        button.set_mode(false);
        button.style_context().add_class("window-position");
        button.set_widget_name(&format!("window-position-{i}"));
        button.set_active(zone == Zone::Left);
        button.set_tooltip_text(Some(title(zone)));
        if let Some(a) = button.accessible() {
            a.set_name(title(zone));
        }
        button.add(&diagram(zone));
        let change = select.clone();
        button.connect_toggled(move |button| {
            if button.is_active() {
                change(zone);
            }
        });
        // GTK normally steps through a radio group in creation order.
        // A two-dimensional picker should follow the drawing instead.
        button.connect_key_press_event(glib::clone!(@weak grid => @default-return glib::Propagation::Proceed, move |button,event| {
            use gdk::keys::constants as key;
            if event.state().intersects(gtk::accelerator_get_default_mod_mask()) {
                return glib::Propagation::Proceed;
            }
            let (x,y) = (i as i32 % 3, i as i32 / 3);
            let pos = match event.keyval() {
                key::Left => ((x+2)%3,y),
                key::Right => ((x+1)%3,y),
                key::Up => (x,(y+2)%3),
                key::Down => (x,(y+1)%3),
                key::space | key::Return | key::KP_Enter => {
                    button.set_active(true);
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            };
            if let Some(other) = grid.child_at(pos.0,pos.1).and_then(|w|w.downcast::<gtk::RadioButton>().ok()) {
                other.set_active(true);
                other.grab_focus();
            }
            glib::Propagation::Stop
        }));
        grid.attach(&button, i as i32 % 3, i as i32 / 3, 1, 1);
    }
    grid
}
