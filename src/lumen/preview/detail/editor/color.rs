//! An opaque brush color stays provisional until Use Color. Presets, an
//! editable web color and the keyboard-adjustable channels share one value.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rgb([u8; 3]);

const COLORS: [(&str, Rgb); 12] = [
    ("Red", Rgb([255, 61, 38])),
    ("Orange", Rgb([255, 137, 42])),
    ("Yellow", Rgb([255, 220, 53])),
    ("Green", Rgb([73, 216, 93])),
    ("Teal", Rgb([0, 185, 155])),
    ("Cyan", Rgb([66, 221, 253])),
    ("Blue", Rgb([61, 137, 255])),
    ("Purple", Rgb([163, 110, 255])),
    ("Pink", Rgb([255, 94, 179])),
    ("White", Rgb([255; 3])),
    ("Gray", Rgb([142, 151, 168])),
    ("Black", Rgb([0; 3])),
];

impl Rgb {
    pub const RED: Self = COLORS[0].1;

    pub fn channels(self) -> [f64; 3] {
        self.0.map(|c| f64::from(c) / 255.)
    }

    fn hex(self) -> String {
        let [r, g, b] = self.0;
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    fn parse(input: &str) -> Option<Self> {
        let text = input.trim();
        let text = text.strip_prefix('#').unwrap_or(text);
        if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        match text.len() {
            3 => Some(Self(std::array::from_fn(|i| {
                (text.as_bytes()[i] as char).to_digit(16).unwrap() as u8 * 17
            }))),
            6 => {
                let [_, r, g, b] = u32::from_str_radix(text, 16).ok()?.to_be_bytes();
                Some(Self([r, g, b]))
            }
            _ => None,
        }
    }

    // Dark or light checkmark chosen by relative luminance for a contrast
    // of at least 4.5:1, including colors typed into the custom field.
    fn check(self) -> f64 {
        let [r, g, b] = self.channels().map(|v| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        if 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179 {
            0.
        } else {
            1.
        }
    }
}

fn swatch(color: impl Fn() -> (Rgb, bool) + 'static) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_has_window(false);
    area.set_size_request(32, 26);
    area.connect_draw(move |area, cr| {
        let (color, checked) = color();
        let [r, g, b] = color.channels();
        let (w, h) = (
            f64::from(area.allocated_width()),
            f64::from(area.allocated_height()),
        );
        let quarter = std::f64::consts::FRAC_PI_2;
        for (x, y, i) in [
            (w - 6., 6., -1.),
            (w - 6., h - 6., 0.),
            (6., h - 6., 1.),
            (6., 6., 2.),
        ] {
            cr.arc(x, y, 5., i * quarter, (i + 1.) * quarter);
        }
        cr.close_path();
        cr.set_source_rgb(r, g, b);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(1., 1., 1., 0.4);
        cr.set_line_width(1.);
        let _ = cr.stroke();
        if checked {
            let v = color.check();
            cr.set_source_rgb(v, v, v);
            cr.set_line_width(2.6);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);
            cr.move_to(w * 0.5 - 6., h * 0.5);
            cr.line_to(w * 0.5 - 2., h * 0.5 + 4.);
            cr.line_to(w * 0.5 + 6., h * 0.5 - 5.);
            let _ = cr.stroke();
        }
        glib::Propagation::Proceed
    });
    area
}

pub(super) fn button(editor: &Rc<Editor>) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_widget_name("lumen-image-color");
    button.add(&swatch(
        glib::clone!(@weak editor => @default-return (Rgb::RED, false),
        move || (editor.color.get(), false)),
    ));
    let describe = |button: &gtk::Button, rgb: Rgb| {
        let tip = format!("{} · {}", tr("Brush Color"), rgb.hex());
        button.set_tooltip_text(Some(&tip));
        ui::accessible_name(button, &tip);
        button.queue_draw();
    };
    describe(&button, editor.color.get());
    button.connect_clicked(glib::clone!(@weak editor => move |button| {
        let Some(window) = editor.window.upgrade() else { return };
        let dialog = view::dialog(
            &window, tr("Brush Color"), "applications-graphics-symbolic", (398, -1),
            &[(tr("Cancel"), Response::Cancel), (tr("Use Color"), Response::Accept)],
        );
        dialog.set_widget_name("lumen-brush-picker");
        dialog.set_default_response(Response::Accept);
        let palette = Palette::new(&dialog, editor.color.get());
        dialog.connect_response(glib::clone!(@weak editor, @weak button => move |dialog, response| {
            if response == Response::Accept {
                let Some(color) = Rgb::parse(&palette.hex.text()) else { return };
                editor.color.set(color);
                describe(&button, color);
            }
            dialog.close();
            button.grab_focus();
        }));
        dialog.show_all();
    }));
    button
}

struct Palette {
    syncing: Cell<bool>,
    color: Rc<Cell<Rgb>>,
    options: Vec<gtk::RadioButton>,
    custom: gtk::RadioButton,
    hex: gtk::Entry,
    sliders: Vec<(gtk::Scale, gtk::Label)>,
    error: gtk::Label,
    apply: gtk::Widget,
}

impl Palette {
    fn new(dialog: &gtk::Dialog, value: Rgb) -> Rc<Self> {
        let body = dialog.content_area();
        body.set_spacing(8);
        let grid = gtk::Grid::new();
        grid.style_context().add_class("lumen-brush-palette");
        grid.set_column_homogeneous(true);
        grid.set_row_spacing(2);
        grid.set_column_spacing(2);
        let custom = gtk::RadioButton::new();
        custom.set_mode(false);
        custom.set_size_request(56, 40);
        custom.set_widget_name("lumen-color-preview");
        ui::accessible_name(&custom, tr("Hex Color"));
        let color = Rc::new(Cell::new(value));
        custom.add(&swatch(
            glib::clone!(@strong color => move || (color.get(), false)),
        ));
        let mut options = Vec::new();
        for (i, (name, rgb)) in COLORS.into_iter().enumerate() {
            let button = gtk::RadioButton::from_widget(&custom);
            button.set_mode(false);
            button.set_size_request(44, 44);
            button.set_hexpand(true);
            button.set_widget_name(&format!("lumen-color-{}", name.to_ascii_lowercase()));
            button.set_tooltip_text(Some(&format!("{} · {}", tr(name), rgb.hex())));
            ui::accessible_name(&button, tr(name));
            button.add(&swatch(
                glib::clone!(@weak button => @default-return (rgb,false),
                move || (rgb,button.is_active())),
            ));
            grid.attach(&button, (i % 6) as i32, (i / 6) as i32, 1, 1);
            options.push(button);
        }
        body.add(&grid);
        let field = ui::hbox(10);
        field.add(&ui::label(tr("Hex Color"), "caption"));
        let hex = gtk::Entry::new();
        hex.set_widget_name("lumen-color-hex");
        hex.set_width_chars(9);
        hex.set_max_length(24);
        hex.set_activates_default(true);
        ui::accessible_name(&hex, tr("Hex Color"));
        field.pack_start(&hex, true, true, 0);
        field.add(&custom);
        body.add(&field);
        let error = ui::paragraph(tr("Enter a hex color such as #FF3D26."), "warning");
        error.set_no_show_all(true);
        body.add(&error);
        let channels = gtk::Grid::new();
        channels.set_column_spacing(12);
        let mut sliders = Vec::new();
        for (index, name) in ["Red", "Green", "Blue"].into_iter().enumerate() {
            let row = index as i32;
            channels.attach(&ui::label(tr(name), "caption"), 0, row, 1, 1);
            let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0., 255., 1.);
            scale.style_context().add_class("pref-adjustment");
            scale.set_widget_name(&format!("lumen-channel-{}", name.to_ascii_lowercase()));
            scale.set_draw_value(false);
            scale.set_hexpand(true);
            scale.set_round_digits(0);
            ui::accessible_name(&scale, tr(name));
            channels.attach(&scale, 1, row, 1, 1);
            let number = ui::label("", "caption");
            number.set_width_chars(3);
            number.set_xalign(1.);
            channels.attach(&number, 2, row, 1, 1);
            sliders.push((scale, number));
        }
        body.add(&channels);
        let apply = dialog.widget_for_response(Response::Accept).unwrap();
        apply.style_context().add_class("primary");
        dialog
            .widget_for_response(Response::Cancel)
            .unwrap()
            .style_context()
            .add_class("secondary");
        let palette = Rc::new(Self {
            syncing: Cell::default(),
            color,
            options,
            custom,
            hex,
            sliders,
            error,
            apply,
        });
        for (preset, (_, rgb)) in palette.options.iter().zip(COLORS) {
            preset.connect_toggled(glib::clone!(@weak palette => move |button| {
                if button.is_active() { palette.update(rgb, false); }
            }));
        }
        for (index, (scale, _)) in palette.sliders.iter().enumerate() {
            scale.connect_value_changed(glib::clone!(@weak palette => move |scale| {
                let mut next = palette.color.get();
                next.0[index] = scale.value().round() as u8;
                palette.update(next, false);
            }));
        }
        palette
            .hex
            .connect_changed(glib::clone!(@weak palette => move |entry| {
                if let Some(rgb) = Rgb::parse(&entry.text()) {
                    palette.update(rgb,true);
                } else if !palette.syncing.get() {
                    // An unfinished entry no longer matches a preset. Deselect
                    // it so the user can reselect the same swatch to recover.
                    palette.syncing.set(true);
                    palette.custom.set_active(true);
                    palette.syncing.set(false);
                    palette.error.show();
                    palette.apply.set_sensitive(false);
                }
            }));
        palette
            .custom
            .connect_clicked(glib::clone!(@weak palette => move |button| {
                if button.is_active() && !palette.syncing.get() { palette.hex.grab_focus(); }
            }));
        palette.update(value, false);
        palette
    }

    fn update(&self, rgb: Rgb, from_hex: bool) {
        if self.syncing.replace(true) {
            return;
        }
        self.color.set(rgb);
        self.error.hide();
        self.apply.set_sensitive(true);
        if !from_hex {
            self.hex.set_text(&rgb.hex());
        }
        let selected = COLORS
            .iter()
            .position(|(_, c)| *c == rgb)
            .map_or(&self.custom, |index| &self.options[index]);
        selected.set_active(true);
        for ((slider, number), channel) in self.sliders.iter().zip(rgb.0) {
            slider.set_value(channel.into());
            number.set_text(&channel.to_string());
        }
        self.custom.queue_draw();
        self.syncing.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_opaque_hex_colors_only() {
        assert_eq!(Rgb::parse(" #ff3d26 "), Some(Rgb::RED));
        assert_eq!(Rgb::parse("0F2"), Some(Rgb([0, 255, 34])));
        for (name, rgb) in COLORS {
            assert_eq!(Rgb::parse(&rgb.hex()), Some(rgb), "{name}");
        }
        for bad in [
            "#", "##abc", "#0000", "1234AAff", "+12345", "123 45", "ßßß", "red",
        ] {
            assert!(Rgb::parse(bad).is_none(), "{bad}");
        }
    }
}
