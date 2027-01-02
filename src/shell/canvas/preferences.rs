//! The opening scale belongs to the current profile. Zoom commands in
//! the map itself last only until the next opening.
use super::*;
use crate::{
    config,
    ui::preferences::{self as pref, form},
};
use serde::{Deserialize, Serialize};

const KEY: &str = "canvas";
pub(super) const MIN: i32 = 60;
pub(super) const MAX: i32 = 160;
const BAD_FILE: &str =
    "Canvas settings could not be read. Check the file and its permissions. Changes are paused.";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Options {
    pub zoom: i32,
    pub titles: bool,
    pub minimized: bool,
    pub motion: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            zoom: 100,
            titles: true,
            minimized: true,
            motion: true,
        }
    }
}

impl Options {
    fn valid(self) -> bool {
        (MIN..=MAX).contains(&self.zoom)
    }

    fn read() -> Option<Self> {
        config::private_profile::<Self>(0, KEY, 4096)
            .ok()
            .filter(|v| v.valid())
    }

    pub fn open() -> Self {
        // A malformed file may previously have opted out of window titles.
        Self::read().unwrap_or(Self {
            titles: false,
            motion: false,
            minimized: false,
            zoom: 100,
        })
    }
}

struct Form {
    saved: Cell<Options>,
    busy: Cell<bool>,
    zoom: gtk::ComboBoxText,
    titles: gtk::CheckButton,
    minimized: gtk::CheckButton,
    motion: gtk::CheckButton,
    warning: gtk::Label,
    controls: gtk::Box,
}

impl Form {
    fn reflect(&self, value: Options) {
        self.busy.set(true);
        self.saved.set(value);
        let id = value.zoom.to_string();
        if !self.zoom.set_active_id(Some(&id)) {
            // An imported profile can use a percentage between presets.
            self.zoom.append(Some(&id), &format!("{id}%"));
            self.zoom.set_active_id(Some(&id));
        }
        self.titles.set_active(value.titles);
        self.minimized.set_active(value.minimized);
        self.motion.set_active(value.motion);
        self.busy.set(false);
    }

    fn warn(&self, text: &str) {
        self.warning.set_text(tr(text));
        self.warning.set_visible(!text.is_empty());
    }

    fn commit(&self) {
        if self.busy.get() || !self.controls.is_mapped() || !self.controls.is_sensitive() {
            return;
        }
        let previous = self.saved.get();
        let next = Options {
            zoom: self
                .zoom
                .active_id()
                .and_then(|v| v.parse().ok())
                .unwrap_or(previous.zoom),
            titles: self.titles.is_active(),
            minimized: self.minimized.is_active(),
            motion: self.motion.is_active(),
        };
        if previous == next {
            return;
        }
        // Never replace an unreadable file or change a different setting
        // made in another copy of the editor.
        match Options::read() {
            None => {
                self.reflect(previous);
                self.controls.set_sensitive(false);
                self.warn(BAD_FILE);
            }
            Some(current) if current != previous => {
                self.reflect(current);
                self.warn("Canvas settings changed. Review them before trying again.");
            }
            Some(_) if next.valid() && config::save(KEY, &next).is_ok() => {
                self.saved.set(next);
                self.warn("");
            }
            _ => {
                self.reflect(previous);
                self.warn(
                    "Could not save Canvas settings. Your previous choices are still in use.",
                );
            }
        }
    }

    fn search(&self, query: &str) -> gtk::Widget {
        let query = crate::launcher::fold(query);
        let contains = |terms: &[&str]| terms.iter().any(|word| query.contains(word));
        if contains(&["minimiz", "minimis"]) {
            self.minimized.clone().upcast()
        } else if contains(&["titl", "títul", "titul", "name", "nombre"]) {
            self.titles.clone().upcast()
        } else if contains(&["motion", "anim", "movim"]) {
            self.motion.clone().upcast()
        } else if contains(&["zoom", "size", "tama", "scale", "escal"]) {
            self.zoom.clone().upcast()
        } else {
            self.controls.clone().upcast()
        }
    }
}

impl Shell {
    pub(in crate::shell) fn canvas_preferences(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(12);
        root.set_margin_end(10);
        let intro = pref::group(tr("Project desktops"));
        intro.add(&form::note("Super+Shift+Space opens a live map of your projects. Drag a window to another desktop or press Ctrl+M to move it."));
        let open = form::action("canvas-open", "Open Canvas", true);
        open.connect_clicked(
            glib::clone!(@weak self as shell => move|b|if b.is_mapped() {shell.show_canvas();}),
        );
        intro.add(&open);
        root.add(&intro);
        let controls = pref::group(tr("Canvas view"));
        let line = form::row();
        let label = ui::paragraph(tr("Starting zoom"), "pref-caption");
        let zoom = gtk::ComboBoxText::new();
        zoom.set_widget_name("canvas-zoom");
        zoom.set_height_request(44);
        pref::scroll_page_first(&zoom);
        label.set_mnemonic_widget(Some(&zoom));
        ui::accessible_name(&zoom, tr("Starting zoom"));
        let initial = Options::open();
        for n in (MIN..=MAX).step_by(10) {
            zoom.append(Some(&n.to_string()), &format!("{n}%"));
        }
        line.pack_start(&label, true, true, 0);
        line.add(&zoom);
        controls.add(&line);
        controls.add(&form::note("A smaller scale fits more desktops. Zoom changes inside Canvas last until you close it."));
        let add = |id, title, hint| {
            let (button, _) = settings::toggle(id, title, hint);
            controls.add(&button);
            button
        };
        let titles = add(
            "canvas-titles",
            "Show window titles",
            "Turn off to show application names instead. Project names remain visible.",
        );
        let minimized = add(
            "canvas-minimized",
            "Include minimized windows",
            "Select a minimized window to restore it.",
        );
        let motion = add(
            "canvas-motion",
            "Animate Canvas zoom",
            "Reduce Motion, Gaming Mode and Safe Mode take precedence.",
        );
        root.add(&controls);
        let warning = form::status("canvas-notice");
        root.add(&warning);
        let privacy = pref::group(tr("Window privacy"));
        privacy.add(&form::note("Canvas uses icons and window positions without capturing window contents. Presentation Mode hides Canvas."));
        root.add(&privacy);
        let form = Rc::new(Form {
            saved: Cell::new(initial),
            busy: Cell::new(false),
            zoom,
            titles,
            minimized,
            motion,
            warning,
            controls,
        });
        form.reflect(initial);
        for button in [&form.titles, &form.minimized, &form.motion] {
            button.connect_toggled(glib::clone!(@weak form=>move |_|form.commit()));
        }
        form.zoom
            .connect_changed(glib::clone!(@weak form=>move |_|form.commit()));
        let scroll = ui::scroll(&root);
        ui::accessible_name(&scroll, tr("Aster Canvas"));
        pref::on_search(
            &scroll,
            glib::clone!(@weak form,@weak open=>move |query| {
                let target=form.search(query);
                if target.is_mapped() && target.is_sensitive() && target.can_focus() {
                    target.grab_focus();
                } else if target.is::<gtk::ComboBoxText>() && target.is_mapped() && target.is_sensitive() {
                    target.child_focus(gtk::DirectionType::TabForward);
                } else if open.is_mapped(){open.grab_focus();}
            }),
        );
        root.connect_map(move |_| {
            let value = Options::read();
            form.controls.set_sensitive(value.is_some());
            if let Some(value) = value {
                form.reflect(value);
                form.warn("");
            } else {
                form.warn(BAD_FILE);
            }
        });
        scroll.upcast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_map_preferences_are_bounded_and_forbid_extra_data() {
        let options = Options::default();
        assert!(options.valid() && options.titles && options.minimized);
        assert_eq!(serde_json::from_str::<Options>("{}").unwrap(), options);
        assert!(!Options {
            zoom: MAX + 1,
            ..options
        }
        .valid());
        assert!(!Options {
            zoom: MIN - 1,
            ..options
        }
        .valid());
        assert!(serde_json::from_str::<Options>(r#"{"zoom":1,"capture":true}"#).is_err());
    }
}
