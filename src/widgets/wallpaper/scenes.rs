//! Display targeting and time-of-day controls shared by Settings and Widgets.
use super::{
    daylight::{Controls, Cycle, Light, Weather, PREVIEW_ASPECT},
    gallery, note, Origin, Picture, Preferences, Source, Workspace, DYNAMIC,
};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::rc::Rc;

const LIGHTS: &[(&str, Light)] = &[
    ("Local time", Light::Local),
    ("Sunrise", Light::Sunrise),
    ("Daylight", Light::Day),
    ("Sunset", Light::Sunset),
    ("Night", Light::Night),
];
const SKIES: &[(&str, Weather)] = &[
    ("Changing skies", Weather::Changing),
    ("Clear skies", Weather::Clear),
    ("Fog", Weather::Fog),
    ("Rain", Weather::Rain),
    ("Snow", Weather::Snow),
];

fn menu(id: &str, title: &str) -> gtk::ComboBoxText {
    let menu = gtk::ComboBoxText::new();
    ui::preferences::scroll_page_first(&menu);
    menu.set_widget_name(id);
    menu.set_height_request(44);
    ui::accessible_name(&menu, tr(title));
    menu
}

fn focus_output(page: &gtk::Box) {
    fn find(widget: &gtk::Widget) -> Option<gtk::Widget> {
        if widget.widget_name() == "wallpaper-output" {
            return Some(widget.clone());
        }
        widget
            .downcast_ref::<gtk::Container>()?
            .children()
            .iter()
            .find_map(find)
    }
    if let Some(combo) = find(page.upcast_ref()) {
        glib::idle_add_local_once(glib::clone!(@weak combo => move || {
            if combo.is_mapped() && combo.is_sensitive() { combo.grab_focus(); }
        }));
    }
}

impl Workspace {
    /// This is an editor selection, not an Apply action. Two open editors
    /// can customize different displays without stealing each other's target.
    pub(super) fn display_selector(
        self: &Rc<Self>,
        picture: &Rc<Picture>,
        page: &gtk::Box,
        origin: &Origin,
        fields: &gtk::Box,
    ) -> bool {
        let mut targets = vec![self.wall.shared.clone()];
        let mut labels = vec![tr("Workspace default").to_string()];
        let screens = self.wall.screens.borrow().clone();
        for screen in &screens {
            let Some(port) = &screen.port else { continue };
            let Some(target) = self.wall.displays.borrow().get(port).cloned() else {
                continue;
            };
            targets.push(target);
            let label = if screen.canvas == self.canvas {
                format!("{port} · {}", tr("Primary"))
            } else {
                port.clone()
            };
            labels.push(label);
        }
        for (name, target) in self.wall.displays.borrow().iter() {
            if self.wall.screen(target).is_none()
                && (!target.prefs.borrow().inherited || Rc::ptr_eq(picture, target))
            {
                targets.push(target.clone());
                labels.push(format!("{name} · {}", tr("Disconnected")));
            }
        }
        if targets.len() == 1 {
            return true;
        }

        let group = ui::preferences::group("");
        let row = ui::hbox(10);
        let choice = menu("wallpaper-output", "Wallpaper for");
        // Never let an exceptionally long connector name dictate the
        // minimum size of the whole Settings window.
        for cell in choice.cells() {
            if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::Middle);
                text.set_max_width_chars(24);
            }
        }
        for label in &labels {
            choice.append_text(label);
        }
        let index = targets
            .iter()
            .position(|t| Rc::ptr_eq(t, picture))
            .unwrap_or(0);
        choice.set_active(Some(index as u32));
        choice.set_tooltip_text(Some(&labels[index]));
        let targets: Vec<_> = targets.iter().map(Rc::downgrade).collect();
        choice.connect_changed(glib::clone!(@weak self as board, @weak page, @strong origin => move |choice| {
            if !choice.is_mapped() {return;}
            if let Some(target) = choice.active().and_then(|i|targets.get(i as usize)).and_then(std::rc::Weak::upgrade) {
                board.show_wallpaper(&target, &page, origin.clone());
                focus_output(&page);
            }
        }));
        row.add(&ui::label(tr("Wallpaper for"), "widget-title"));
        row.pack_start(&choice, true, true, 0);
        group.add(&row);
        let connected = self.wall.screen(picture).is_some();
        let inherited = picture.prefs.borrow().inherited;
        let caption = if picture.port.is_none() {
            if self.wall.consumer(picture).is_some() {
                tr("Displays without their own wallpaper use this selection.").to_owned()
            } else {
                tr("Each display has its own wallpaper. Choose a display and select Use default to apply this choice.").to_owned()
            }
        } else if !connected {
            tr("Reconnect this display to change its wallpaper.").to_owned()
        } else if inherited {
            let secondary = self
                .wall
                .screen(picture)
                .is_some_and(|s| s.canvas != self.canvas);
            let animated = self
                .wall
                .shared
                .player
                .borrow()
                .as_ref()
                .is_some_and(|p| p.animated());
            let text = if secondary && animated {
                "Using a still frame of {title}. Choose an animation here to play it on this display."
            } else {
                "Using {title}. Choose a wallpaper for this display or keep the workspace default."
            };
            tr(text).replace("{title}", &self.picture_name(&self.wall.shared))
        } else {
            tr("This display has its own wallpaper and playback settings.").to_owned()
        };
        let help = ui::hbox(10);
        help.pack_start(&note(&caption, "pref-help"), true, true, 0);
        if picture.port.is_some() && !inherited {
            let reset = ui::button(tr("Use default"), "secondary");
            reset.set_widget_name("wallpaper-use-default");
            reset.set_height_request(44);
            reset.set_valign(gtk::Align::Center);
            reset.connect_clicked(glib::clone!(@weak self as board,@weak picture, @weak page, @strong origin => move |button| {
                if !button.is_mapped() || picture.loading.borrow().is_some() { return; }
                board.inherit(&picture);
                let target = if connected { &picture } else { &board.wall.shared };
                board.show_wallpaper(target,&page,origin.clone());
                focus_output(&page);
            }));
            help.add(&reset);
        }
        group.add(&help);
        fields.add(&group);
        connected
    }

    fn inherit(self: &Rc<Self>, picture: &Rc<Picture>) {
        if picture.port.is_none() {
            return;
        }
        // Keep a validated private import available under Use Saved SVG.
        let imported = picture.prefs.borrow().imported.clone();
        picture.prefs.replace(Preferences {
            inherited: true,
            imported,
            ..Default::default()
        });
        self.replace_picture(picture);
        self.save_wallpaper();
        self.restore_visible_svg(&self.wall.shared);
    }

    pub(super) fn set_dynamic(&self, picture: &Rc<Picture>, source: Source) {
        {
            let mut prefs = picture.prefs.borrow_mut();
            if !prefs.inherited && prefs.source == source {
                return;
            }
            prefs.source = source;
            prefs.inherited = false;
        }
        self.replace_picture(picture);
        self.save_wallpaper();
    }

    pub(super) fn dynamic_gallery(
        self: &Rc<Self>,
        picture: &Rc<Picture>,
        page: &gtk::Box,
        origin: &Origin,
        active: Option<Source>,
    ) -> gtk::Box {
        let group = ui::preferences::group(tr("Dynamic Wallpapers"));
        let tiles = ui::hbox(8);
        tiles.set_homogeneous(true);
        tiles.set_widget_name("wallpaper-dynamic");
        for (name, source) in DYNAMIC {
            let content = ui::vbox(6);
            if let Some(scene) = source.dynamic() {
                let current = (active == Some(source)).then(|| picture.prefs.borrow().daylight);
                let preview = Cycle::preview(scene, current);
                preview.view.set_height_request(72);
                gallery::preview_height(&preview.view, PREVIEW_ASPECT);
                content.add(&preview.view);
                // This content owns the preview. The observer holds only
                // a weak link back to the user's display preferences.
                picture.playback_editors.observe(
                    &content,
                    glib::clone!(@weak picture => move || {
                        if current.is_some() { preview.set(picture.prefs.borrow().daylight); }
                    }),
                );
            }
            let button = gallery::tile(name, active == Some(source), &content);
            button.connect_clicked(glib::clone!(@weak self as board,@weak picture,@weak page,@strong origin => move |button| {
                if !button.is_mapped() || !button.is_sensitive() || active == Some(source) || picture.loading.borrow().is_some() {return;}
                let focus = button.is_focus();
                board.set_dynamic(&picture,source);
                board.show_wallpaper(&picture,&page,origin.clone());
                if focus { gallery::focus_selection(&page); }
            }));
            tiles.pack_start(&button, true, true, 0);
        }
        group.add(&tiles);
        if active.and_then(Source::dynamic).is_some() {
            let options = ui::hbox(12);
            options.set_homogeneous(true);
            options.pack_start(
                &self.scenery(
                    picture,
                    "wallpaper-lighting",
                    "Lighting",
                    LIGHTS,
                    |c| c.light,
                    |c, v| c.light = v,
                ),
                true,
                true,
                0,
            );
            options.pack_start(
                &self.scenery(
                    picture,
                    "wallpaper-weather",
                    "Weather",
                    SKIES,
                    |c| c.weather,
                    |c, v| c.weather = v,
                ),
                true,
                true,
                0,
            );
            group.add(&options);
            if crate::accessibility::reduce_motion() {
                group.add(&note(tr("Automatic changes are paused by Reduce motion. You can still choose lighting and weather."),"pref-value"));
            }
        }
        group.add(&note(
            tr("Lighting can follow your local clock. Weather is simulated offline."),
            "pref-help",
        ));
        group
    }

    fn scenery<T: Copy + Eq + 'static>(
        self: &Rc<Self>,
        picture: &Rc<Picture>,
        id: &str,
        label: &str,
        choices: &'static [(&'static str, T)],
        get: fn(Controls) -> T,
        set: fn(&mut Controls, T),
    ) -> gtk::Box {
        let column = ui::vbox(4);
        let choice = menu(id, label);
        for (name, _) in choices {
            choice.append_text(tr(name));
        }
        let index = move |state| {
            choices
                .iter()
                .position(|(_, v)| *v == get(state))
                .map(|i| i as u32)
        };
        choice.set_active(index(picture.prefs.borrow().daylight));
        choice.connect_changed(glib::clone!(@weak self as board, @weak picture => move |choice| {
            if !choice.is_mapped() { return; }
            let Some(&(_,value)) = choice.active().and_then(|i| choices.get(i as usize)) else {return};
            if get(picture.prefs.borrow().daylight) == value { return; }
            set(&mut picture.prefs.borrow_mut().daylight,value);
            board.wall.update_daylight(&picture);
            board.save_wallpaper();
            picture.playback_editors.notify();
        }));
        picture.playback_editors.observe(
            &choice,
            glib::clone!(@weak picture, @weak choice => move || {
                let selected = index(picture.prefs.borrow().daylight);
                if choice.active() != selected { choice.set_active(selected); }
            }),
        );
        column.add(&ui::label(tr(label), "pref-value"));
        column.add(&choice);
        column
    }
}
