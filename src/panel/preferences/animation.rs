//! Preview only the miniature. Both Settings and the standalone editor
//! deliberately keep the real panel available throughout an edit.
use super::{draw_panel, panel_dimensions, pref, rounded, tr, ui, Form, Panel, Settings};
use crate::panel::{model::HideAnimation, motion};
use gtk::prelude::*;
use std::{cell::RefCell, rc::Rc, time::Duration};

const CHOICES: [(HideAnimation, &str); 4] = [
    (HideAnimation::Slide, "Slide"),
    (HideAnimation::Fade, "Fade"),
    (HideAnimation::SlideFade, "Slide and Fade"),
    (HideAnimation::Instant, "Instant"),
];
const SCALE: f64 = 1.45;

struct Sample {
    view: gtk::Revealer,
    pending: RefCell<Option<glib::SourceId>>,
}

impl Sample {
    fn stop(&self) {
        if let Some(id) = self.pending.take() {
            id.remove();
        }
        motion::finish(&self.view);
        self.view.set_transition_duration(0);
        self.view.set_reveal_child(true);
    }

    fn play(self: &Rc<Self>, panel: &Rc<Panel>) {
        if !self.view.is_mapped() || !motion::enabled(&self.view) {
            return;
        }
        self.stop();
        panel.reveal(&self.view, false);
        let delay = u64::from(self.view.transition_duration()) + 300;
        let id = glib::timeout_add_local_once(
            Duration::from_millis(delay),
            glib::clone!(@weak self as sample, @weak panel => move || {
                sample.pending.take();
                panel.reveal(&sample.view, true);
            }),
        );
        self.pending.replace(Some(id));
    }
}

impl Panel {
    pub(super) fn animation_controls(
        self: &Rc<Self>,
        body: &gtk::Box,
        form: &mut Form,
        prefs: &Settings,
    ) -> gtk::ComboBoxText {
        let row = ui::hbox(8);
        let caption = ui::paragraph("", "pref-title");
        row.pack_start(&caption, true, true, 0);
        let combo = gtk::ComboBoxText::new();
        combo.set_widget_name("panel-hide-animation");
        combo.set_size_request(252, 44);
        pref::scroll_page_first(&combo);
        for (_, label) in CHOICES {
            combo.append_text(tr(label));
        }
        row.add(&combo);
        body.add(&row);

        let line = ui::hbox(12);
        let scene = gtk::Overlay::new();
        let sky = pref::preview("panel-motion-sample", tr("Hide and Reveal"), pref::backdrop);
        sky.set_size_request(144, 60);
        scene.add(&sky);
        let view = gtk::Revealer::new();
        view.set_widget_name("panel-motion-revealer");
        let miniature = gtk::DrawingArea::new();
        miniature.connect_draw(glib::clone!(@weak self as panel => @default-return glib::Propagation::Proceed, move |area, cr| {
            let w = f64::from(area.allocated_width());
            let h = f64::from(area.allocated_height());
            if w > 40. && h > 0. {
                let settings = panel.settings();
                rounded(cr, 0., if settings.top { 0. } else { -8. }, w, h + 8., 8.);
                cr.clip();
                cr.scale(SCALE, SCALE);
                draw_panel(cr, w / SCALE, h / SCALE, settings);
            }
            glib::Propagation::Proceed
        }));
        view.add(&miniature);
        view.set_reveal_child(true);
        self.bind_motion(&view);
        scene.add_overlay(&view);
        let sample = Rc::new(Sample {
            view,
            pending: RefCell::default(),
        });
        scene.connect_unmap(glib::clone!(@weak sample => move |_| sample.stop()));
        line.add(&scene);
        let hint = ui::paragraph("", "pref-help");
        line.pack_start(&hint, true, true, 0);
        let play = ui::button(tr("Preview"), "secondary");
        play.set_widget_name("panel-motion-play");
        play.set_valign(gtk::Align::Center);
        play.set_height_request(44);
        if let Some(info) = play.accessible() {
            info.set_name(tr("Preview Hide and Reveal"));
        }
        play.connect_clicked(
            glib::clone!(@weak self as panel, @strong sample => move |_| {
                sample.play(&panel);
            }),
        );
        line.add(&play);
        body.add(&line);
        crate::accessibility::observe_motion(
            self,
            &line,
            glib::clone!(@weak sample, @weak combo => move |_| {
                let enabled = motion::enabled(&combo);
                if !enabled {
                    sample.stop();
                }
                play.set_sensitive(enabled);
                let text = tr(if enabled {
                    "Taskbar and Dock keep separate animations. Preview works even with Always Visible."
                } else {
                    "Animations are off. Aster keeps your choice."
                });
                hint.set_text(text);
                if let Some(info) = combo.accessible() {
                    info.set_description(text);
                }
            }),
        );
        let update = glib::clone!(@weak combo, @weak sample => move |settings: &Settings| {
            let name = tr(if settings.dock { "Dock Animation" } else { "Taskbar Animation" });
            caption.set_text(name);
            if let Some(info) = combo.accessible() {
                info.set_name(name);
            }
            let selected = CHOICES.iter().position(|(value, _)| *value == settings.style().hide_animation).map(|i| i as u32);
            if combo.active() != selected {
                combo.set_active(selected);
            }
            let (height, gap) = panel_dimensions(settings);
            miniature.set_height_request(((height + gap) * SCALE).ceil() as i32);
            sample.view.set_valign(if settings.top { gtk::Align::Start } else { gtk::Align::End });
            miniature.queue_draw();
        });
        update(prefs);
        form.changes.push(Box::new(update));
        combo.connect_changed(glib::clone!(@weak self as panel, @weak sample => move |combo| {
            if let Some(i) = combo.active() {
                let effect = CHOICES[i as usize].0;
                if combo.is_mapped() && panel.settings.borrow().style().hide_animation != effect {
                    panel.edit(|settings| settings.look().hide_animation = effect);
                    sample.play(&panel);
                }
            }
        }));
        combo
    }
}

/// Give the matching control room for its preview or explanation below.
/// Wait for the new tab to receive its allocation in a compact window.
fn focus_match(page: &gtk::Box, target: &impl IsA<gtk::Widget>) {
    let target = target.as_ref();
    target.grab_focus();
    target.add_tick_callback(glib::clone!(@weak page => @default-return glib::ControlFlow::Break, move |target, _| {
        glib::idle_add_local_once(glib::clone!(@weak page, @weak target => move || {
            if !target.is_mapped() {
                return;
            }
            if let (Some((_, y)), Some(scroll)) = (
                target.translate_coordinates(&page, 0, 0),
                page.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>(),
            ) {
                let v = scroll.vadjustment();
                let h = f64::from(target.allocated_height());
                let padding = (v.page_size() - h).max(0.) / 3.;
                v.clamp_page(f64::from(y) - padding, f64::from(y) + h + padding);
            }
        }));
        glib::ControlFlow::Break
    }));
}

/// Search may switch tabs, never the user's current layout or preferences.
pub(super) fn on_search(
    page: &gtk::Box,
    tabs: &[gtk::RadioButton],
    animation: &gtk::ComboBoxText,
    taskbar: &gtk::RadioButton,
    magnification: &[gtk::RadioButton],
) {
    let (appearance, behavior) = (&tabs[0], &tabs[1]);
    let modes = magnification.to_vec();
    pref::on_search(
        page,
        glib::clone!(@weak page, @weak appearance, @weak behavior, @weak animation, @weak taskbar => move |query: &str| {
            let query = crate::launcher::fold(query);
            let matches = |terms: &[&str]| terms.iter().any(|term| query.contains(term));
            if matches(&["wave", "onda", "magnif", "macos", "ampliar", "ampliaci", "zoom", "ripple", "single icon"]) {
                appearance.set_active(true);
                if taskbar.is_active() {
                    focus_match(&page, &taskbar);
                } else if let Some(active) = modes.iter().find(|b| b.is_active()) {
                    focus_match(&page, active);
                }
            } else if matches(&[
                "hide", "reveal", "reappear", "animat", "slide", "fade", "instant", "motion",
                "ocult", "reapare", "animaci", "desliz", "fundido",
            ]) {
                behavior.set_active(true);
                focus_match(&page, &animation);
            }
        }),
    );
}
