//! Per-connector controls are based on the compositor's actual report.
//! The only shared control is X11 scaling. Never infer support from a
//! monitor name or the specifications of another connector.
mod profiles;
use super::{layout::Output, picture::*, ui, Choice, Draft, Page, Section};
use crate::locale::tr;
use glib::clone;
use gtk::prelude::*;
use std::{ops::RangeInclusive, rc::Rc};

pub(super) fn login_hint() -> gtk::Label {
    let help = ui::paragraph(
        tr("An Aster login can adjust brightness, color profiles and HDR on supported displays."),
        "pref-help",
    );
    help.set_widget_name("display-color-info");
    help
}

pub(super) fn x11_label(system: bool) -> &'static str {
    tr(if system {
        "Aster scales apps"
    } else {
        "Apps scale themselves"
    })
}

fn icc_label(icc: Icc) -> String {
    format!("ICC · {}", crate::text::external_label(icc.label(), 32))
}

pub(super) fn profile_label(p: Picture) -> String {
    match p.icc {
        Some(profile) => icc_label(profile),
        None if p.profile == 1 => "sRGB".into(),
        None => tr("Built-in").into(),
    }
}

pub(super) fn describe_changes(edits: &mut Vec<String>, old: Picture, new: Picture) {
    let flag = |on| tr(if on { "On" } else { "Off" });
    for (label, a, b) in [
        ("HDR", old.hdr, new.hdr),
        ("Prefer color accuracy", old.accurate, new.accurate),
        ("Fullscreen tearing", old.tearing, new.tearing),
    ] {
        if a != b {
            edits.push(format!("{}   {} → {}", tr(label), flag(a), flag(b)));
        }
    }
    if old.hdr == new.hdr && old.hdr_calibrated != new.hdr_calibrated {
        edits.push(format!(
            "{}   {} → {}",
            tr("Saved HDR calibration"),
            flag(old.hdr_calibrated),
            flag(new.hdr_calibrated)
        ));
    }
    if (old.profile, old.icc) != (new.profile, new.icc) {
        edits.push(format!(
            "{}   {} → {}",
            tr("Color profile"),
            profile_label(old),
            profile_label(new)
        ));
    }
    for (label, a, b, unit) in [
        ("Brightness", old.brightness, new.brightness, "%"),
        ("sRGB color intensity", old.intensity, new.intensity, "%"),
        ("HDR peak brightness", old.peak, new.peak, " nits"),
        ("SDR white", old.paper_white, new.paper_white, " nits"),
    ] {
        if new.hdr && !old.hdr && unit == " nits" {
            edits.push(format!("{}   {b}{unit}", tr(label)));
        } else if a != b {
            edits.push(format!("{}   {a}{unit} → {b}{unit}", tr(label)));
        }
    }
}

impl Draft {
    fn edit_picture(&mut self, edit: impl FnOnce(&mut Picture)) {
        if let Some(p) = self.choices[self.selected].picture.as_mut() {
            edit(p);
        }
    }

    pub(super) fn set_profile(&mut self, id: u32, imported: Option<Icc>) {
        let saved = &mut self.profiles[self.selected];
        *saved = (id, imported.or(saved.1));
        let icc = (id == 2).then_some(saved.1).flatten();
        self.edit_picture(|p| {
            p.profile = id;
            p.icc = icc;
        });
    }

    pub(super) fn set_hdr(&mut self, on: bool) {
        let index = self.selected;
        let output = &self.layout.outputs[index];
        let Some((before, p)) = output
            .current
            .picture
            .zip(self.choices[index].picture.as_mut())
        else {
            return;
        };
        if p.hdr == on {
            return;
        }
        p.hdr = on;
        if on {
            // Seed only a first trial from the monitor's own peak. A
            // deliberate calibration to 1000 nits is distinct from the
            // fallback of 1000 on displays that don't advertise a peak.
            let reported = output.recommended_peak;
            let first =
                !before.hdr && !before.hdr_calibrated && before.peak == Picture::default().peak;
            let initial = if first && (200..=10_000).contains(&reported) {
                reported
            } else {
                before.peak
            };
            let (peak, white) = self.calibrations[index].unwrap_or((initial, before.paper_white));
            p.peak = peak;
            p.paper_white = white.min(peak);
            p.hdr_calibrated = before.hdr_calibrated || !before.hdr;
            p.profile = 0;
            p.icc = None;
        } else {
            if p.paper_white <= p.peak {
                self.calibrations[index] = Some((p.peak, p.paper_white));
            }
            p.peak = before.peak;
            p.paper_white = before.paper_white;
            p.hdr_calibrated = before.hdr_calibrated;
            let (profile, icc) = self.profiles[index];
            self.set_profile(profile, icc);
        }
    }
}

fn information(body: &gtk::Box, name: &str, title: &str, message: &str) {
    let text = ui::vbox(3);
    text.add(&ui::paragraph(tr(title), "pref-title"));
    let reason = ui::paragraph(tr(message), "pref-help");
    reason.set_widget_name(name);
    text.add(&reason);
    body.add(&text);
}

impl Page {
    fn flag(
        self: &Rc<Self>,
        name: &str,
        label: &str,
        description: &str,
        active: bool,
        edit: impl Fn(&mut Draft, bool) + 'static,
    ) -> gtk::CheckButton {
        let toggle = gtk::CheckButton::new();
        toggle.set_widget_name(name);
        toggle.set_active(active);
        let text = ui::vbox(3);
        text.add(&ui::paragraph(tr(label), "pref-title"));
        text.add(&ui::paragraph(tr(description), "pref-help"));
        if let Some(info) = toggle.accessible() {
            info.set_name(tr(label));
            info.set_description(tr(description));
        }
        toggle.add(&text);
        toggle.connect_toggled(clone!(@weak self as page => move |b| {
            if b.is_mapped() && b.is_sensitive() {
                page.change(|d| edit(d, b.is_active()));
            }
        }));
        toggle
    }

    fn range(
        self: &Rc<Self>,
        name: &str,
        label: &str,
        bounds: RangeInclusive<u32>,
        value: u32,
        hint: &str,
        edit: fn(&mut Picture, u32),
    ) -> gtk::Box {
        let unit = if *bounds.end() == 100 { "%" } else { "nits" };
        let title = format!("{} ({unit})", tr(label));
        let values = gtk::Adjustment::new(
            value.into(),
            (*bounds.start()).into(),
            (*bounds.end()).into(),
            1.,
            if *bounds.end() > 500 { 100. } else { 10. },
            0.,
        );
        let slider = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&values));
        slider.set_widget_name(name);
        slider.set_draw_value(false);
        slider.set_round_digits(0);
        slider.set_height_request(44);
        slider.style_context().add_class("pref-adjustment");
        let number = gtk::SpinButton::new(Some(&values), 1., 0);
        number.set_widget_name(&format!("{name}-value"));
        number.set_numeric(true);
        number.set_width_chars(5);
        number.set_height_request(44);
        for control in [slider.upcast_ref::<gtk::Widget>(), number.upcast_ref()] {
            ui::preferences::scroll_page_first(control);
            if let Some(info) = control.accessible() {
                info.set_name(&title);
                info.set_description(tr(hint));
            }
        }
        let body = ui::vbox(2);
        let caption = ui::paragraph(&title, "pref-title");
        caption.set_mnemonic_widget(Some(&number));
        body.add(&caption);
        let row = ui::hbox(14);
        row.pack_start(&slider, true, true, 0);
        row.add(&number);
        body.add(&row);
        body.add(&ui::paragraph(tr(hint), "pref-help"));
        values.connect_value_changed(clone!(@weak self as page, @weak slider => move |v| {
            if slider.is_mapped() && slider.is_sensitive() {
                page.adjust(|d| d.edit_picture(|p| edit(p, v.value().round() as u32)));
            }
        }));
        body
    }

    fn calibration(self: &Rc<Self>, body: &gtk::Box, output: &Output, p: Picture) {
        let controls = ui::vbox(10);
        controls.set_widget_name("display-hdr-calibration");
        controls.style_context().add_class("display-calibration");
        controls.add(&ui::paragraph(tr("For calibration, set brightness to 100% and move Settings to this screen before Apply. Compare the white steps during the trial."), "pref-help"));
        controls.add(&self.range(
            "display-peak", "HDR peak brightness", 200..=10_000, p.peak,
            "Match your display’s peak luminance. Check the display specifications if it is unknown.",
            |p, v| p.peak = v,
        ));
        let peak = output.recommended_peak;
        if (200..=10_000).contains(&peak) {
            let suggested =
                tr("Use reported peak · {nits} nits").replace("{nits}", &peak.to_string());
            let button = ui::button(&suggested, "secondary");
            button.set_widget_name("display-use-peak");
            button.set_halign(gtk::Align::Start);
            button.connect_clicked(clone!(@weak self as page => move |b| {
                if b.is_mapped() && b.is_sensitive() {
                    page.change(|d| d.edit_picture(|p| {
                        p.peak = peak;
                        p.paper_white = p.paper_white.min(peak);
                    }));
                }
            }));
            controls.add(&button);
        }
        controls.add(&self.range(
            "display-paper-white",
            "SDR white",
            80..=500,
            p.paper_white,
            "Set how bright white looks in standard apps while HDR is on. Start at 203 nits.",
            |p, v| p.paper_white = v,
        ));
        body.add(&controls);
    }

    pub(super) fn color(self: &Rc<Self>, draft: &Draft) -> gtk::Box {
        let body = Section::Color.card();
        let output = &draft.layout.outputs[draft.selected];
        let picture = draft.choices[draft.selected].picture;
        let Some(p) = picture.filter(|_| {
            output.current.on && output.supports(BRIGHTNESS | SRGB | ICC | HDR | ACCURACY)
        }) else {
            let reason = if !output.current.on {
                "Enable and confirm this display to check its picture settings."
            } else if picture.is_none() {
                "Aster could not read this display’s picture settings. Check that the shell and compositor are up to date."
            } else {
                "This display and connection do not offer brightness, color profiles or HDR."
            };
            let hint = ui::paragraph(tr(reason), "pref-help");
            hint.set_widget_name("display-color-info");
            body.add(&hint);
            return body;
        };
        if output.supports(BRIGHTNESS) {
            body.add(&self.range(
                "display-brightness",
                "Brightness",
                10..=100,
                p.brightness,
                "Dim the image in software. The monitor’s backlight stays at its current level.",
                |p, v| p.brightness = v,
            ));
        }
        if output.supports(HDR) {
            body.add(&self.flag(
                "display-hdr", "High dynamic range (HDR)",
                if p.hdr {
                    "HDR10 output is selected. Turn HDR off to choose an SDR color profile."
                } else {
                    "Use HDR10 output in place of the SDR profile. Check the picture during the trial."
                }, p.hdr, Draft::set_hdr,
            ));
        } else {
            information(
                &body,
                "display-hdr-info",
                "High dynamic range (HDR)",
                "This mode, display and connection do not offer HDR10 output.",
            );
        }
        if p.hdr {
            self.calibration(&body, output, p);
        } else {
            self.profiles(&body, draft, output, p);
        }
        if output.supports(INTENSITY) && (p.hdr || p.profile == 1) {
            body.add(&self.range(
                "display-intensity", "sRGB color intensity", 0..=100, p.intensity,
                if p.hdr {
                    "Keep standard colors at 0%. Raise the value to extend them toward BT.2020."
                } else {
                    "Keep sRGB colors at 0%. Raise the value to use more of your display’s native color range."
                },
                |p, v| p.intensity = v,
            ));
        }
        if output.supports(ACCURACY) {
            body.add(&self.flag(
                "display-accuracy",
                "Prefer color accuracy",
                "Use dithering for smoother gradients. This can increase GPU work.",
                p.accurate,
                |d, on| d.edit_picture(|p| p.accurate = on),
            ));
        }
        body
    }

    pub(super) fn motion(self: &Rc<Self>, output: &Output, value: Choice) -> gtk::Box {
        let body = Section::Motion.card();
        body.add(&self.sync_row(output, value));
        if let Some(p) = value
            .picture
            .filter(|_| output.current.on && output.supports(TEARING))
        {
            body.add(&self.flag(
                "display-tearing",
                "Allow fullscreen tearing",
                "Let compatible fullscreen apps trade visible tears for lower latency.",
                p.tearing,
                |d, on| d.edit_picture(|p| p.tearing = on),
            ));
        } else {
            information(
                &body,
                "display-tearing-info",
                "Fullscreen tearing",
                "This connection does not offer asynchronous fullscreen updates.",
            );
        }
        body
    }

    pub(super) fn x11(self: &Rc<Self>, body: &gtk::Box, draft: &Draft) {
        if draft.layout.x11_policy().is_none() {
            information(
                body,
                "display-x11-info",
                "X11 scaling",
                "X11 scaling is unavailable in this session. Check XWayland in Apps & Tools → Compatibility. Changes take effect next session.",
            );
            return;
        }
        let app = draft.choices[draft.selected]
            .picture
            .is_some_and(|p| p.x11_system);
        let items = [false, true].map(|v| x11_label(v).to_owned());
        let picker = self.picker(
            "display-x11",
            "X11 scaling",
            &items,
            usize::from(app),
            |d, i| super::Layout::set_x11_policy(&mut d.choices, i == 1),
        );
        picker.add(&ui::paragraph(tr(
            "Applies to legacy X11 apps on every display. System scaling can make text blurry. Native Wayland apps keep their own scale."
        ), "pref-help"));
        body.add(&picker);
    }
}
