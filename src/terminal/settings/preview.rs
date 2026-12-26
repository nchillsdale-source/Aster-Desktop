//! A live sample and a draggable miniature drawer for Aster Settings.
//! Use ordinary GTK text and the existing geometry calculation. Opening
//! the editor must never start a shell or read a real terminal's contents.

use super::{tr, Inner};
use crate::ui::{
    self,
    preferences::{backdrop, preview, rounded},
};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

pub(super) fn sample(
    inner: &Rc<Inner>,
    family: &gtk::ComboBoxText,
    size: &gtk::Scale,
    opacity: &gtk::Scale,
) -> gtk::Overlay {
    let sample = gtk::Overlay::new();
    sample.set_widget_name("terminal-sample");
    let background = gtk::DrawingArea::new();
    background.set_height_request(68);
    background.connect_draw(
        glib::clone!(@weak inner => @default-return glib::Propagation::Proceed, move |area, cr| {
            backdrop(cr, area.allocated_width().into(), area.allocated_height().into());
            let alpha = f64::from(inner.appearance.borrow().opacity) / 100.;
            cr.set_source_rgba(21. / 255., 24. / 255., 32. / 255., alpha);
            let _ = cr.paint();
            glib::Propagation::Proceed
        }),
    );
    sample.add(&background);
    let line = ui::short("~/project $ cargo test", "terminal-example", 38);
    line.set_widget_name("terminal-example");
    line.set_margin_start(14);
    line.set_margin_end(14);
    line.set_single_line_mode(true);
    // Font sizes from 6 to 36 pt can change the width substantially. As
    // an overlay this sample may ellipsize but can never enlarge its host.
    sample.add_overlay(&line);
    let font = glib::clone!(@weak inner, @weak line => move || {
        let attrs = pango::AttrList::new();
        attrs.insert(pango::AttrFontDesc::new(&inner.appearance.borrow().font()));
        line.set_attributes(Some(&attrs));
    });
    font();
    family.connect_changed(glib::clone!(@strong font => move |_| font()));
    size.connect_value_changed(move |_| font());
    opacity
        .connect_value_changed(glib::clone!(@weak background => move |_| background.queue_draw()));
    sample
}

fn host(inner: &Inner) -> (i32, i32) {
    let (top, bottom) = inner.insets.get();
    let Some(area) = inner.notebook.parent().filter(|p| p.allocated_width() > 1) else {
        // A detached editor can still show proportions before first map.
        return (1280, 720);
    };
    (
        area.allocated_width(),
        (area.allocated_height() - top - bottom).max(1),
    )
}

/// Convert a position in the miniature back into the percentage of the
/// remaining travel used by Geometry. A full-width (or full-height) drawer
/// has no travel along that axis, so retain the user's preferred position.
fn percent(pointer: f64, offset: f64, span: i32, size: i32, old: u8) -> u8 {
    if span <= size {
        return old;
    }
    ((pointer - offset) * 100. * f64::from(span) / f64::from(span - size))
        .round()
        .clamp(0., 100.) as u8
}

fn draw_position(cr: &cairo::Context, w: f64, h: f64, inner: &Inner) {
    backdrop(cr, w, h);
    let (sw, sh) = host(inner);
    let layout = inner.geometry.get();
    let rect = layout.rectangle(sw, sh);
    let (sx, sy) = (w / f64::from(sw), h / f64::from(sh));
    let (x, y) = (f64::from(rect.x()) * sx, f64::from(rect.y()) * sy);
    let (width, height) = (f64::from(rect.width()) * sx, f64::from(rect.height()) * sy);
    // Clip the upper corner arcs at the work-area edge when attached, as
    // on the actual drawer. The pale strip follows the tabs on either side.
    let extension = if layout.attached() { 4. } else { 0. };
    rounded(cr, x, y - extension, width, height + extension, 4.);
    cr.set_source_rgb(0.09, 0.10, 0.14);
    let _ = cr.fill_preserve();
    cr.set_source_rgb(1., 0.70, 0.54);
    cr.set_line_width(1.7);
    let _ = cr.stroke();
    let strip = if layout.attached() {
        y + height - 6.
    } else {
        y + 3.
    };
    cr.set_source_rgb(0.46, 0.51, 0.62);
    cr.rectangle(x + 4., strip, width - 8., 3.);
    let _ = cr.fill();
    if width < 24. || height < 20. {
        return;
    }
    // A small prompt glyph distinguishes the drawer from its host.
    let prompt = if layout.attached() { y + 6. } else { y + 10. };
    cr.set_source_rgb(1., 0.70, 0.54);
    cr.move_to(x + 7., prompt);
    cr.line_to(x + 11., prompt + 3.);
    cr.line_to(x + 7., prompt + 6.);
    cr.move_to(x + 13., prompt + 6.);
    cr.line_to(x + 19., prompt + 6.);
    let _ = cr.stroke();
}

fn position_at(
    inner: &Inner,
    area: &gtk::DrawingArea,
    (x, y): (f64, f64),
    anchor: &Cell<(f64, f64)>,
    start: bool,
) -> (f64, f64) {
    let x = x / f64::from(area.allocated_width().max(1));
    let y = y / f64::from(area.allocated_height().max(1));
    let (sw, sh) = host(inner);
    let layout = inner.geometry.get();
    let rect = layout.rectangle(sw, sh);
    if start {
        // A drag must not jump under the pointer. Clicking an empty
        // spot instead centers the drawer there, clamped to the edges.
        let px = x * f64::from(sw) - f64::from(rect.x());
        let py = y * f64::from(sh) - f64::from(rect.y());
        let (rw, rh) = (f64::from(rect.width()), f64::from(rect.height()));
        let (dx, dy) = if (0.0..rw).contains(&px) && (0.0..rh).contains(&py) {
            (px, py)
        } else {
            (rw / 2., rh / 2.)
        };
        anchor.set((dx / f64::from(sw), dy / f64::from(sh)));
    }
    let (dx, dy) = anchor.get();
    let left = percent(x, dx, sw, rect.width(), layout.horizontal);
    let top = percent(y, dy, sh, rect.height(), layout.vertical);
    (left.into(), top.into())
}

pub(super) fn position(
    inner: &Rc<Inner>,
    width: &gtk::Scale,
    height: &gtk::Scale,
    horizontal: &gtk::Scale,
    vertical: &gtk::Scale,
) -> gtk::DrawingArea {
    let area = preview(
        "terminal-position-preview",
        tr("Drag to position the drawer"),
        glib::clone!(@weak inner => move |cr, w, h| draw_position(cr, w, h, &inner)),
    );
    for slider in [width, height, horizontal, vertical] {
        slider.connect_value_changed(glib::clone!(@weak area => move |_| area.queue_draw()));
    }
    area.set_tooltip_text(Some(tr("Drag the drawer or click the preview to move it")));
    area.connect_realize(|a| {
        if let Some(window) = a.window().filter(|_| a.has_window()) {
            window.set_cursor(gdk::Cursor::from_name(&a.display(), "move").as_ref());
        }
    });
    area.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON1_MOTION_MASK);
    let anchor = Rc::new(Cell::new((0., 0.)));
    let place = glib::clone!(@weak inner, @weak horizontal, @weak vertical => move |area: &gtk::DrawingArea, point, start| {
        let (left, top) = position_at(&inner, area, point, &anchor, start);
        horizontal.set_value(left);
        vertical.set_value(top);
    });
    area.connect_button_press_event(glib::clone!(@strong place => move |area, event| {
        if event.button() != 1 { return glib::Propagation::Proceed; }
        place(area, event.position(), true);
        glib::Propagation::Stop
    }));
    area.connect_motion_notify_event(move |area, event| {
        if !event.state().contains(gdk::ModifierType::BUTTON1_MASK) {
            return glib::Propagation::Proceed;
        }
        place(area, event.position(), false);
        glib::Propagation::Stop
    });
    area
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dragging_clamps_to_edges_and_keeps_a_full_drawers_anchor() {
        assert_eq!(percent(0., 0.25, 1000, 500, 40), 0);
        assert_eq!(percent(0.5, 0.25, 1000, 500, 40), 50);
        assert_eq!(percent(1., 0.25, 1000, 500, 40), 100);
        assert_eq!(percent(1., 0.25, 1000, 1000, 40), 40);
    }
}
