//! Scalable strokes for shell tools. Application icons come from the host
//! theme. Small fixed controls have a consistent weight across themes.
use crate::ui;
use gtk::prelude::*;
use std::f64::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Glyph {
    Logo,
    Search,
    Projects,
    Files,
    Agents,
    Terminal,
    Assistant,
    Widgets,
    Clipboard,
    Bin,
    System,
    Status,
    Settings,
    Power,
    Keyboard,
    Expand,
}

fn glyph(mark: Glyph, button: &gtk::Button) -> (gtk::DrawingArea, super::wave::Icon) {
    let image = gtk::DrawingArea::new();
    let wave = super::wave::Icon::new(&image);

    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    // Leave enough space in every zoomable slot. Only the drawing changes
    // on hover so adjacent buttons never run away from the cursor.
    button.connect_state_flags_changed(glib::clone!(@weak image => move |_,_| image.queue_draw()));
    let owner = button.downgrade();
    image.connect_draw(move |area, c| {
        let highlighted = owner
            .upgrade()
            .is_some_and(|b| b.state_flags().contains(gtk::StateFlags::PRELIGHT));
        let slot = area.allocated_width().min(area.allocated_height());
        let extra = if area.style_context().has_class("zoom") && !highlighted {
            10
        } else {
            0
        };
        let size = (slot - extra).max(1);
        c.translate(
            f64::from(area.allocated_width() - size) / 2.,
            f64::from(area.allocated_height() - size) / 2.,
        );
        // Use the same vector masters as Settings. The drawing area keeps
        // the dock's fixed hit target and paints at the hovered size only.
        // The manual paths below also cover a missing librsvg installation.
        let asset = match mark {
            Glyph::Bin if area.style_context().has_class("full") => "aster-bin-full",
            Glyph::Status if area.style_context().has_class("unread") => "aster-unread",
            Glyph::Bin => "aster-bin",
            Glyph::Clipboard => "aster-clipboard",
            Glyph::Files => "aster-files",
            Glyph::Logo => "aster-logo",
            Glyph::Keyboard => "aster-keyboard",
            Glyph::Widgets => crate::widgets::ICON,
            Glyph::Terminal => "aster-terminal",
            Glyph::Settings => "aster-settings",
            Glyph::Power => "aster-power",
            Glyph::System => "aster-computer",
            Glyph::Status => "aster-notifications",
            _ => "",
        };
        // Wave captures a high-resolution version once for the entire lift.
        let scale = area
            .scale_factor()
            .max(c.target().device_scale().0.ceil() as i32);
        if let Some(surface) =
            ui::system_icons::lookup(asset).and_then(|art| art.surface(size, scale))
        {
            if c.set_source_surface(&surface, 0., 0.).is_ok() && c.paint().is_ok() {
                return glib::Propagation::Stop;
            }
        }
        c.scale(size as f64 / 24., size as f64 / 24.);
        c.set_line_width(1.75);
        c.set_line_cap(cairo::LineCap::Round);
        c.set_line_join(cairo::LineJoin::Round);
        c.set_source_rgb(0.915, 0.927, 0.965);
        let line = |points: &[(f64, f64)]| {
            c.move_to(points[0].0, points[0].1);
            for &(x, y) in &points[1..] {
                c.line_to(x, y);
            }
            let _ = c.stroke();
        };
        let rect = |x: f64, y: f64, w: f64, h: f64, r: f64| {
            c.new_sub_path();
            for (x, y, angle) in [
                (x + w - r, y + r, -1.),
                (x + w - r, y + h - r, 0.),
                (x + r, y + h - r, 1.),
                (x + r, y + r, 2.),
            ] {
                c.arc(x, y, r, TAU * angle / 4., TAU * (angle + 1.) / 4.);
            }
            c.close_path();
            let _ = c.stroke();
        };
        match mark {
            Glyph::Logo => {
                // A simplified, recognizable flower when librsvg is absent.
                c.translate(12., 12.);
                for i in 0..11 {
                    c.rotate(TAU / 11.);
                    c.move_to(0., -1.);
                    c.curve_to(-4., -5., -1., -8., 0., -11.);
                    c.curve_to(3., -8., 2.8, -4., 0., -1.);
                    c.set_source_rgb(0.66 + 0.1 * (i % 2) as f64, 0.47, 0.95);
                    let _ = c.fill();
                }
                c.set_source_rgb(1., 0.70, 0.17);
                c.arc(0., 0., 2.4, 0., TAU);
                let _ = c.fill();
            }
            Glyph::Search => {
                c.arc(10.4, 10.4, 7., 0., TAU);
                let _ = c.stroke();
                line(&[(15.6, 15.6), (21., 21.)]);
            }
            Glyph::Files => {
                c.set_source_rgb(1., 0.79, 0.58);
                line(&[
                    (2., 18.),
                    (2., 5.),
                    (4., 3.5),
                    (9., 3.5),
                    (11.5, 6.),
                    (19., 6.),
                    (20., 7.),
                    (20., 9.),
                ]);
                line(&[
                    (2., 18.),
                    (5., 10.),
                    (22., 10.),
                    (19., 19.),
                    (18., 20.),
                    (3., 20.),
                    (2., 18.),
                ]);
            }
            Glyph::Projects => {
                if area.style_context().has_class("project-active") {
                    c.set_source_rgb(1., 0.73, 0.55);
                }
                line(&[
                    (2., 8.),
                    (2., 4.),
                    (8., 4.),
                    (10.5, 6.5),
                    (21., 6.5),
                    (21., 9.),
                ]);
                rect(2., 9., 20., 11., 2.);
                line(&[(6., 13.), (12., 13.)]);
            }
            Glyph::Agents => {
                for (x, y) in [(6., 16.5), (18., 16.5), (12., 5.5)] {
                    c.new_sub_path();
                    c.arc(x, y, 3., 0., TAU);
                    let _ = c.stroke();
                }
                line(&[(7.5, 13.9), (10.5, 8.2)]);
                line(&[(16.5, 13.9), (13.5, 8.2)]);
                line(&[(9., 16.5), (15., 16.5)]);
                if area.style_context().has_class("working") {
                    c.arc(20., 4., 3.5, 0., TAU);
                    c.set_source_rgb(0.45, 0.93, 0.72);
                    let _ = c.fill();
                }
            }
            Glyph::Terminal => {
                rect(1.8, 3.9, 20.4, 16.2, 3.);
                line(&[(6., 9.), (9.2, 12.), (6., 15.)]);
                line(&[(12., 15.3), (16.9, 15.3)]);
            }
            Glyph::Assistant => {
                c.set_source_rgb(1., 0.76, 0.60);
                c.move_to(10., 3.5);
                for _ in 0..4 {
                    c.curve_to(10.9, 10.1, 12.4, 11.6, 19., 12.5);
                    c.translate(10., 12.5);
                    c.rotate(TAU / 4.);
                    c.translate(-10., -12.5);
                }
                let _ = c.stroke();
                line(&[(19., 1.7), (19., 7.3)]);
                line(&[(16.2, 4.5), (21.8, 4.5)]);
            }
            Glyph::Widgets => {
                for (x, y) in [(3., 3.), (3., 14.), (14., 14.)] {
                    rect(x, y, 7., 7., 1.6);
                }
                line(&[(17.5, 3.), (17.5, 10.)]);
                line(&[(14., 6.5), (21., 6.5)]);
            }
            Glyph::Clipboard => {
                line(&[
                    (8., 4.7),
                    (6., 4.7),
                    (4.5, 6.2),
                    (4.5, 20.),
                    (6., 21.5),
                    (18., 21.5),
                    (19.5, 20.),
                    (19.5, 6.2),
                    (18., 4.7),
                    (16., 4.7),
                ]);
                rect(8., 2., 8., 5., 2.);
                line(&[(8., 11.7), (16., 11.7)]);
                line(&[(8., 16.), (13.5, 16.)]);
            }
            Glyph::Bin => {
                line(&[(3., 6.), (21., 6.)]);
                line(&[(8.6, 5.6), (9.7, 2.5), (14.3, 2.5), (15.4, 5.6)]);
                line(&[
                    (5., 7.),
                    (6., 19.7),
                    (7.5, 21.),
                    (16.5, 21.),
                    (18., 19.7),
                    (19., 7.),
                ]);
                line(&[(9.6, 10.), (10., 17.)]);
                line(&[(14.4, 10.), (14., 17.)]);
                if area.style_context().has_class("full") {
                    c.set_source_rgb(1., 0.7, 0.52);
                    c.arc(19.8, 18.9, 3.2, 0., TAU);
                    let _ = c.fill();
                }
            }
            Glyph::System => {
                rect(2., 4., 20., 14., 2.);
                line(&[(12., 18.), (12., 21.)]);
                line(&[(8., 21.), (16., 21.)]);
                line(&[
                    (5., 12.),
                    (8., 12.),
                    (10., 8.),
                    (13., 14.),
                    (15., 10.),
                    (19., 10.),
                ]);
            }
            Glyph::Status => {
                c.move_to(5., 10.);
                c.curve_to(5., 1., 19., 1., 19., 10.);
                c.line_to(19., 13.);
                c.line_to(21., 17.);
                c.line_to(3., 17.);
                c.line_to(5., 13.);
                c.close_path();
                let _ = c.stroke();
                line(&[(10., 20.), (11., 21.), (13., 21.), (14., 20.)]);
                if area.style_context().has_class("unread") {
                    c.set_source_rgb(1., 0.7, 0.52);
                    c.arc(19., 5., 3.75, 0., TAU);
                    let _ = c.fill();
                }
            }
            Glyph::Settings => {
                for (y, x) in [(5., 8.), (12., 16.), (19., 10.)] {
                    line(&[(2., y), (x - 2.5, y)]);
                    line(&[(x + 2.5, y), (22., y)]);
                    c.arc(x, y, 2.5, 0., TAU);
                    let _ = c.stroke();
                }
            }
            Glyph::Power => {
                c.arc(12., 13., 8.5, -0.95, 4.1);
                let _ = c.stroke();
                line(&[(12., 2.), (12., 11.)]);
            }
            Glyph::Keyboard => {
                rect(1.5, 5., 21., 14., 2.3);
                c.set_line_width(2.);
                for p in [5., 8.5, 12., 15.5, 19.] {
                    for q in [9., 12.] {
                        line(&[(p, q), (p + 0.1, q)]);
                    }
                }
                line(&[(8., 15.5), (16., 15.5)]);
            }
            Glyph::Expand => {
                for _ in 0..4 {
                    line(&[(3., 8.), (3., 3.), (8., 3.)]);
                    c.translate(12., 12.);
                    c.rotate(TAU / 4.);
                    c.translate(-12., -12.);
                }
            }
        }
        glib::Propagation::Stop
    });
    (image, wave)
}

pub(super) struct Tool {
    pub mark: Glyph,
    pub button: gtk::Button,
    pub image: gtk::DrawingArea,
    pub wave: super::wave::Icon,
    pub(super) label: gtk::Label,
}

pub(super) fn flag(widget: &impl IsA<gtk::Widget>, name: &str, value: bool) {
    let ctx = widget.style_context();
    if value {
        ctx.add_class(name);
    } else {
        ctx.remove_class(name);
    }
}

impl Tool {
    pub fn new(mark: Glyph, title: &str, hint: &str, action: impl Fn() + 'static) -> Self {
        let button = gtk::Button::new();
        // A popup returns focus to its previous owner. Keep a pointer
        // click from making the shortcut that owner, just like app pins.
        // The button remains reachable with Tab and the keyboard menu key.
        button.set_focus_on_click(false);
        button.set_no_show_all(true);
        let content = ui::hbox(8);
        let (image, wave) = glyph(mark, &button);
        let label = ui::label(crate::locale::tr(title), "tool-text");
        let hint = crate::locale::tr(hint);
        label.set_no_show_all(true);
        content.add(&image);
        if !title.is_empty() {
            content.add(&label);
        }
        button.add(&content);
        content.show_all();
        button.set_tooltip_text(Some(hint));
        button.set_widget_name(title);
        if let Some(accessible) = button.accessible() {
            accessible.set_name(hint);
        }
        button.connect_clicked(move |_| action());
        Self {
            mark,
            button,
            image,
            wave,
            label,
        }
    }

    pub fn style(&self, show: bool, size: i32, zoom: bool, labels: bool) {
        self.button.set_visible(show);
        self.label.set_visible(labels);
        let slot = size + if zoom { 10 } else { 0 };
        self.image.set_size_request(slot, slot);
        flag(&self.image, "zoom", zoom);
        self.image.queue_draw();
    }
}
