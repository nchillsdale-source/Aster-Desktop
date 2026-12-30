//! A single searchable Settings page owns no sampler. Opening this page
//! cannot start a game session, raise a layer or wake hardware sensors.
use super::{Corner, Preferences, Shell};
use crate::{
    locale::tr,
    shell::settings::toggle,
    ui::{self, preferences::group},
};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

const CORNERS: [(Corner, &str); 4] = [
    (Corner::TopLeft, "Top left"),
    (Corner::TopRight, "Top right"),
    (Corner::BottomLeft, "Bottom left"),
    (Corner::BottomRight, "Bottom right"),
];

impl Shell {
    pub(in crate::shell) fn gaming_panel(self: &Rc<Self>) -> gtk::Widget {
        let page = ui::vbox(12);
        let play = group(tr("While playing"));
        let (mode, _) = toggle(
            "gaming-mode",
            "Gaming Mode",
            "Super+Shift+G · Pause animated wallpaper and background widget updates. Silence notification banners and calendar sounds without clearing the inbox.",
        );
        play.add(&mode);
        let (auto, _) = toggle(
            "gaming-fullscreen",
            "Turn on for fullscreen apps",
            "Follow the focused fullscreen window, including videos. Leave fullscreen to restore your previous settings.",
        );
        auto.set_sensitive(self.taskbar().windows().supported());
        play.add(&auto);
        let status = ui::paragraph("", "pref-help");
        status.set_widget_name("gaming-status");
        play.add(&status);
        page.add(&play);

        let stats = group(tr("Performance Overlay"));
        let (overlay, _) = toggle(
            "gaming-overlay",
            "Show Performance Overlay",
            "Super+Shift+O · See frame timing, CPU, GPU, video memory and temperatures. Clicks pass through to the app underneath.",
        );
        stats.add(&overlay);
        let row = ui::hbox(10);
        let label = ui::paragraph(tr("Corner"), "pref-caption");
        row.add(&label);
        let corner = gtk::ComboBoxText::new();
        corner.set_widget_name("gaming-corner");
        corner.set_height_request(44);
        ui::accessible_name(&corner, tr("Overlay corner"));
        label.set_mnemonic_widget(Some(&corner));
        for (_, name) in CORNERS {
            corner.append_text(tr(name));
        }
        row.pack_start(&corner, true, true, 0);
        stats.add(&row);
        let (compact, _) = toggle(
            "gaming-compact",
            "Frame timing only",
            "Use less space and skip hardware sensor queries.",
        );
        stats.add(&compact);
        let note = ui::paragraph("", "pref-help");
        note.set_widget_name("gaming-overlay-notice");
        stats.add(&note);
        page.add(&stats);

        let updating = Rc::new(Cell::new(false));
        for button in [&mode, &auto, &overlay, &compact] {
            button.connect_toggled(glib::clone!(@weak self as shell, @strong updating => move |b| {
                if updating.get() || !b.is_mapped() || !b.is_sensitive() { return; }
                let on = b.is_active();
                let current = shell.gaming.prefs.get();
                match b.widget_name().as_str() {
                    "gaming-mode" => shell.set_gaming_mode(on),
                    "gaming-overlay" if on != shell.gaming.visible.get() => shell.toggle_performance_overlay(),
                    "gaming-fullscreen" => shell.gaming_preference(Preferences { fullscreen: on, ..current }),
                    "gaming-compact" => shell.gaming_preference(Preferences { compact: on, ..current }),
                    _ => {}
                }
            }));
        }
        corner.connect_changed(glib::clone!(@weak self as shell, @strong updating => move |combo| {
            if updating.get() || !combo.is_mapped() { return; }
            if let Some((corner,_)) = combo.active().and_then(|i| CORNERS.get(i as usize)) {
                shell.gaming_preference(Preferences { corner: *corner, ..shell.gaming.prefs.get() });
            }
        }));
        self.gaming.editors.observe(&page, glib::clone!(@weak self as shell => move || {
            updating.set(true);
            let prefs = shell.gaming.prefs.get();
            let now = shell.gaming.mode.get();
            mode.set_active(now.enabled());
            auto.set_active(prefs.fullscreen);
            overlay.set_active(shell.gaming.visible.get());
            compact.set_active(prefs.compact);
            corner.set_active(CORNERS.iter().position(|c| c.0 == prefs.corner).map(|i| i as u32));
            status.set_text(tr(if now.manual {
                "On until you switch it off or sign out."
            } else if now.enabled() {
                "On for the focused fullscreen app."
            } else if !auto.is_sensitive() {
                "Fullscreen detection requires an Aster desktop session."
            } else if prefs.fullscreen {
                "Waiting for a fullscreen app."
            } else {
                "Off. Follow fullscreen apps automatically or use the shortcut when you play."
            }));
            note.set_text(tr(if shell.gaming.capturing.get() && shell.gaming.visible.get() {
                "Overlay hidden while Aster captures or shares the screen."
            } else if !crate::session::standalone() {
                "Display frame timing requires an Aster login. Missing readings appear as dashes."
            } else {
                "FPS counts frames presented on the panel display. Game FPS can differ. Missing readings appear as dashes. The overlay turns off on lock or sign-out."
            }));
            updating.set(false);
        }));
        page.upcast()
    }
}
