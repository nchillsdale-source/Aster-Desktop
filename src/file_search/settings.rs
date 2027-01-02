//! Searching Settings only visits the static catalog. Showing this page can
//! inspect a previous index, but building a new one requires an explicit
//! refresh or a search in the Command Palette.
use super::*;
use crate::ui;
use gtk::prelude::*;
use std::time::Duration;

#[derive(Clone, Copy)]
enum OptionKey {
    Enabled,
    All,
    Drives,
    Hidden,
}

impl OptionKey {
    fn active(self, prefs: Preferences) -> bool {
        match self {
            Self::Enabled => prefs.enabled,
            Self::All => prefs.in_all,
            Self::Drives => !prefs.home_only,
            Self::Hidden => prefs.hidden,
        }
    }

    fn set(self, prefs: &mut Preferences, value: bool) {
        match self {
            Self::Enabled => prefs.enabled = value,
            Self::All => prefs.in_all = value,
            Self::Drives => prefs.home_only = !value,
            Self::Hidden => prefs.hidden = value,
        }
    }
}

impl Search {
    fn update(self: &Arc<Self>, key: OptionKey, value: bool) -> io::Result<()> {
        let mut prefs = self.preferences();
        if key.active(prefs) == value {
            return Ok(());
        }
        key.set(&mut prefs, value);
        config::save(KEY, &prefs)?;
        self.state.lock().unwrap().prefs = prefs;
        // A previously broader index must never survive opting out.
        if !prefs.enabled || matches!(key, OptionKey::Drives | OptionKey::Hidden) {
            self.schedule(Request::Clear);
        }
        Ok(())
    }

    pub(crate) fn panel(self: &Arc<Self>) -> gtk::Widget {
        let page = ui::vbox(12);
        let palette = ui::preferences::group(tr("Command Palette"));
        let locations = ui::preferences::group(tr("Search Locations"));
        let index = ui::preferences::group(tr("Local Index"));
        let warning = ui::paragraph(tr("Could not save file search settings."), "warning");
        warning.set_no_show_all(true);
        if let Some(a) = warning.accessible() {
            a.set_role(gtk::atk::Role::Alert);
        }
        page.add(&warning);
        let toggle = |group: &gtk::Box, key: OptionKey, id: &str, title: &str, detail: &str| {
            let title = tr(title);
            let help = tr(detail);
            let button = gtk::CheckButton::with_label(title);
            button.set_widget_name(&format!("file-search-{id}"));
            button.style_context().add_class("pref-check");
            button.set_height_request(44);
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_line_wrap(true);
                label.set_line_wrap_mode(pango::WrapMode::WordChar);
                label.set_xalign(0.0);
            }
            if let Some(a) = button.accessible() {
                a.set_name(title);
                a.set_description(help);
            }
            button.set_active(key.active(self.preferences()));
            group.add(&button);
            let hint = ui::paragraph(help, "pref-help");
            hint.set_margin_start(24);
            group.add(&hint);
            let search = self.clone();
            button.connect_toggled(glib::clone!(@weak warning => move |b|{
                if !b.is_mapped() || !b.is_sensitive() || key.active(search.preferences())==b.is_active(){return;}
                let result=search.update(key,b.is_active());
                if result.is_err(){b.set_active(key.active(search.preferences()));}
                warning.set_visible(result.is_err());
            }));
            button
        };
        let enabled=toggle(&palette,OptionKey::Enabled,"enabled","Enable File Search",
            "Press Ctrl+F in the Command Palette to search by name, extension or path. Turning this off clears the index.");
        let all=toggle(&palette,OptionKey::All,"all","Show Files in All",
            "Include file and folder matches after three characters. Turn this off to search only in the Files tab.");
        let drives=toggle(&locations,OptionKey::Drives,"drives","Include System Folders and Mounted Drives",
            "Search readable local folders, including external hard drives, SSDs and USB drives. Turn this off to search only your home folder.");
        let hidden=toggle(&locations,OptionKey::Hidden,"hidden","Include Hidden Files and Folders",
            "Include names that start with a dot. Network shares, symbolic links and the Recycle Bin are always skipped.");
        page.add(&palette);
        page.add(&locations);
        let advanced = ui::preferences::group(tr("Advanced File Search"));
        advanced.add(&ui::paragraph(tr("Press Ctrl+G in the Command Palette or Lumen to filter by location, file type, date and size. Lumen saves named searches separately from the file index."),"pref-help"));
        let saved = crate::lumen::search_controls(&advanced);
        page.add(&advanced);
        let status = ui::paragraph("", "pref-caption");
        status.set_widget_name("file-search-status");
        if let Some(a) = status.accessible() {
            a.set_role(gtk::atk::Role::Statusbar);
        }
        index.add(&status);
        index.add(&ui::paragraph(tr("Only names and paths are saved locally. The next search refreshes an index over six hours old. Press F5 in the palette for new or moved files."),"pref-help"));
        let controls = ui::hbox(8);
        let refresh = ui::button(tr("Refresh Index"), "secondary");
        refresh.set_widget_name("file-search-refresh");
        refresh.set_height_request(40);
        let clear = ui::button(tr("Clear Index"), "secondary");
        clear.set_widget_name("file-search-clear");
        clear.set_height_request(40);
        clear.set_tooltip_text(Some(tr(
            "Remove saved names and paths. Your files stay in place.",
        )));
        controls.add(&refresh);
        controls.add(&clear);
        index.add(&controls);
        page.add(&index);
        let search = self.clone();
        let update = glib::clone!(@weak status,@weak locations,@weak all,@weak refresh,@weak clear => move ||{
            let current=search.status();
            let enabled=search.preferences().enabled;
            let text=if !enabled && current.phase!=Phase::Failed {tr("File search is off.").to_owned()}else{current.message()};
            if status.text().as_str()!=text { status.set_text(&text); }
            locations.set_sensitive(enabled);
            all.set_sensitive(enabled);
            refresh.set_sensitive(enabled && !current.busy());
            clear.set_sensitive(!matches!(current.phase,Phase::Idle | Phase::Loading));
        });
        let search = self.clone();
        refresh.connect_clicked(glib::clone!(@strong update => move |b|{
            if b.is_mapped() && b.is_sensitive(){search.start(true);update();}
        }));
        let search = self.clone();
        clear.connect_clicked(glib::clone!(@strong update => move |b|{
            if b.is_mapped() && b.is_sensitive(){search.schedule(Request::Clear);update();}
        }));
        enabled.connect_toggled(glib::clone!(@strong update => move |_|update()));
        for button in [&drives, &hidden] {
            button.connect_toggled(glib::clone!(@strong update => move |_|update()));
        }
        let search = self.clone();
        page.connect_map(move |page| {
            search.schedule(Request::Inspect);
            update();
            let weak = page.downgrade();
            let update = update.clone();
            glib::timeout_add_local(Duration::from_millis(400), move || {
                if weak.upgrade().is_some_and(|w| w.is_mapped()) {
                    update();
                    glib::ControlFlow::Continue
                } else {
                    glib::ControlFlow::Break
                }
            });
        });
        let search = self.clone();
        page.connect_unmap(move |_| search.release_later());
        ui::preferences::on_search(
            &page,
            glib::clone!(@weak drives,@weak hidden,@weak enabled,@weak all,@weak refresh,@weak saved => move |q| {
                let q=q.to_lowercase();
                let has=|words:&[&str]|words.iter().any(|word|q.contains(word));
                if has(&["advanced","filter","saved","modified","date","size","minimum","maximum","file type","project","lumen","avanz","filtro","guardad","fecha","modific","tipo","tamaño","mínimo","máximo","proyecto"]){saved.grab_focus();}
                else if !enabled.is_active(){enabled.grab_focus();}
                else if has(&["external","mount","usb","ssd","drive","system","extern","disco","unidades","montad","home","personal"]){drives.grab_focus();}
                else if has(&["hidden","ocult"]){hidden.grab_focus();}
                else if has(&["index","refresh","índice","actualizar"]) && refresh.is_sensitive(){refresh.grab_focus();}
                else if has(&["all","todo"]){all.grab_focus();}
                else {enabled.grab_focus();}
            }),
        );
        page.upcast()
    }
}
