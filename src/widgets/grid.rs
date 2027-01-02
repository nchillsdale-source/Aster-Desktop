//! Grid settings are local to a workspace. Only deliberate moves and new
//! additions consult the grid. Stored anchors and temporary reflow do not.
use super::Workspace;
use crate::{locale::tr, ui, ui::preferences as pref};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

const SPACINGS: [i32; 6] = [8, 16, 24, 32, 48, 64];
type Point = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "serde_json::Value")]
pub(super) struct Grid {
    pub enabled: bool,
    pub spacing: i32,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            enabled: false,
            spacing: 16,
        }
    }
}

// A bad or unsupported spacing must not invalidate the entire desktop,
// which also contains personal notes and checklist entries.
impl From<serde_json::Value> for Grid {
    fn from(value: serde_json::Value) -> Self {
        let spacing = value["spacing"].as_i64();
        Self {
            enabled: value["enabled"].as_bool().unwrap_or(false),
            spacing: SPACINGS
                .into_iter()
                .find(|&size| Some(i64::from(size)) == spacing)
                .unwrap_or(Self::default().spacing),
        }
    }
}

impl Grid {
    // The two edges are also stops so a card can be parked flush against
    // the available work area even when its travel is not a whole cell.
    pub(super) fn below(self, value: i32, end: i32) -> i32 {
        if !self.enabled || value <= 0 || value >= end {
            return value;
        }
        value - value % self.spacing
    }

    pub(super) fn above(self, value: i32, end: i32) -> i32 {
        if !self.enabled || value <= 0 || value >= end {
            return value;
        }
        self.below(value - 1, end)
            .saturating_add(self.spacing)
            .min(end)
    }

    fn nearest(self, value: i32, end: i32) -> i32 {
        let value = value.clamp(0, end.max(0));
        let low = self.below(value, end);
        let high = self.above(value, end);
        if value - low < high - value {
            low
        } else {
            high
        }
    }

    pub(super) fn target(self, (x, y): Point, size: Point, space: Point) -> Point {
        (
            self.nearest(x, space.0 - size.0),
            self.nearest(y, space.1 - size.1),
        )
    }

    /// From a previously free position the first arrow key reaches the
    /// next stop in that direction, without skipping a cell.
    pub(super) fn nudge(self, start: Point, direction: Point, size: Point, space: Point) -> Point {
        let shift = |value: i32, delta: i32, end: i32| match delta {
            -1 => self.below(value - 1, end).max(0),
            1 => self.above(value + 1, end).min(end.max(0)),
            _ => self.nearest(value, end),
        };
        let x = shift(start.0, direction.0, space.0 - size.0);
        let y = shift(start.1, direction.1, space.1 - size.1);
        if (direction.0 != 0 && x == start.0) || (direction.1 != 0 && y == start.1) {
            return start;
        }
        (x, y)
    }
}

// Paint a tiny repeated tile behind the cards. Cost on large monitors is
// bounded by Cairo's clip, with no screen-sized grid or idle animation.
pub(super) fn dots(cr: &cairo::Context, spacing: i32) {
    let Ok(tile) = cairo::ImageSurface::create(cairo::Format::ARgb32, spacing, spacing) else {
        return;
    };
    let Ok(dot) = cairo::Context::new(&tile) else {
        return;
    };
    dot.set_source_rgba(0.02, 0.05, 0.10, 0.38);
    dot.rectangle(0., 0., 3., 3.);
    let _ = dot.fill();
    dot.set_source_rgba(1., 1., 1., if spacing <= 8 { 0.42 } else { 0.64 });
    dot.rectangle(0., 0., 2., 2.);
    let _ = dot.fill();
    let pattern = cairo::SurfacePattern::create(&tile);
    pattern.set_extend(cairo::Extend::Repeat);
    let _ = cr.save();
    let _ = cr.set_source(&pattern);
    let _ = cr.paint();
    let _ = cr.restore();
}

impl Workspace {
    pub(super) fn placement(self: &Rc<Self>, page: &gtk::Box) -> gtk::Box {
        let group = pref::group(tr("Widget Placement"));
        group.style_context().add_class("widget-placement");
        let row = ui::hbox(12);
        let controls = ui::vbox(4);
        let grid = self.desktop.borrow().grid;
        let help =
            tr("Align new and moved widgets. Changing the grid leaves existing widgets in place.");
        let toggle = gtk::CheckButton::with_label(tr("Snap to Grid"));
        toggle.set_widget_name("widget-snap-to-grid");
        toggle.style_context().add_class("pref-check");
        toggle.set_height_request(44);
        toggle.set_active(grid.enabled);
        if let Some(info) = toggle.accessible() {
            info.set_name(tr("Snap to Grid"));
            info.set_description(help);
        }
        controls.add(&toggle);
        let spacing = gtk::ComboBoxText::new();
        spacing.set_widget_name("widget-grid-spacing");
        spacing.set_size_request(104, 44);
        pref::scroll_page_first(&spacing);
        for size in SPACINGS {
            spacing.append_text(&format!("{size} px"));
        }
        spacing.set_active(
            SPACINGS
                .iter()
                .position(|size| *size == grid.spacing)
                .map(|i| i as u32),
        );
        spacing.set_sensitive(grid.enabled);
        let line = ui::hbox(8);
        let caption = ui::paragraph(tr("Grid Spacing"), "pref-caption");
        caption.set_mnemonic_widget(Some(&spacing));
        ui::accessible_name(&spacing, tr("Grid Spacing"));
        line.pack_start(&caption, true, true, 0);
        line.add(&spacing);
        controls.add(&line);
        row.pack_start(&controls, true, true, 0);

        let preview = pref::preview(
            "widget-grid-preview",
            tr("Grid Spacing"),
            glib::clone!(@weak self as board => move |cr, w, h| {
                let grid = board.desktop.borrow().grid;
                pref::backdrop(cr, w, h);
                let step = grid.spacing / 4 + 3;
                if grid.enabled {
                    dots(cr, step);
                }
                let unit = f64::from(step);
                let x = if grid.enabled { (18. / unit).ceil() * unit } else { 10. };
                let y = if grid.enabled { (10. / unit).ceil() * unit } else { 18. };
                pref::rounded(cr, x, y, 35., 25., 5.);
                cr.set_source_rgba(0.08, 0.10, 0.18, 0.93);
                let _ = cr.fill();
                let lower = if grid.enabled { y + (34. / unit).ceil() * unit } else { 53. };
                pref::rounded(cr, if grid.enabled { x } else { 27. }, lower, 52., 18., 5.);
                cr.set_source_rgb(0.62, 0.85, 0.97);
                let _ = cr.fill();
            }),
        );
        preview.set_size_request(104, 90);
        row.add(&preview);
        group.add(&row);
        group.add(&ui::paragraph(help, "pref-help"));

        toggle.connect_toggled(
            glib::clone!(@weak self as board, @weak spacing, @weak preview => move |button| {
                if !button.is_mapped() || !button.is_sensitive() { return; }
                let enabled = button.is_active();
                board.desktop.borrow_mut().grid.enabled = enabled;
                spacing.set_sensitive(enabled);
                preview.queue_draw();
                board.library_changed();
                board.save();
            }),
        );
        spacing.connect_changed(glib::clone!(@weak self as board, @weak preview => move |combo| {
            if !combo.is_mapped() || !combo.is_sensitive() { return; }
            let Some(&size) = combo.active().and_then(|i| SPACINGS.get(i as usize)) else { return };
            board.desktop.borrow_mut().grid.spacing = size;
            preview.queue_draw();
            board.library_changed();
            board.save();
        }));
        pref::on_search(
            page,
            glib::clone!(@weak toggle, @weak spacing => move |query: &str| {
                let query = crate::launcher::fold(query);
                let has = |terms: &[&str]| terms.iter().any(|term| query.contains(term));
                if has(&["grid", "snap", "align", "spacing", "placement", "cuadrícula", "cuadricula", "aline", "espaciado", "colocar"]) {
                    if spacing.is_sensitive() && has(&["size", "spacing", "tamaño", "tamano", "espaciado"]) {
                        spacing.grab_focus();
                    } else {
                        toggle.grab_focus();
                    }
                }
            }),
        );
        group
    }
}

#[cfg(test)]
mod tests;
