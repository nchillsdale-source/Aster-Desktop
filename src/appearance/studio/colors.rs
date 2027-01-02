use super::*;

pub(super) struct Colors {
    pub root: gtk::Box,
    pub themes: gtk::ComboBoxText,
    pub name: gtk::Entry,
    tone: gtk::ComboBoxText,
    hex: gtk::Entry,
    swatches: Vec<gtk::Button>,
    note: gtk::Label,
    pub(super) save: gtk::Button,
    pub(super) remove: gtk::Button,
    export: gtk::Button,
    pub confirm: Cell<Option<super::files::Confirmation>>,
}

fn field(body: &gtk::Box, title: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = ui::hbox(8);
    let label = ui::label(tr(title), "pref-caption");
    label.set_width_request(90);
    label.set_mnemonic_widget(Some(widget));
    ui::accessible_name(widget, tr(title));
    row.add(&label);
    row.pack_start(widget, true, true, 0);
    body.add(&row);
    row
}

impl Colors {
    pub(super) fn new(owner: &Weak<Studio>) -> Self {
        let root = ui::vbox(10);
        let palette = pref::group("");
        let themes = gtk::ComboBoxText::new();
        pref::scroll_page_first(&themes);
        themes.set_widget_name("theme-selector");
        for cell in themes.cells() {
            if let Ok(text) = cell.downcast::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::End);
                text.set_max_width_chars(20);
            }
        }
        themes.connect_changed(glib::clone!(@strong owner => move |list|{
            if let (Some(e),Some(i))=(owner.upgrade(),list.active()){e.select(i as usize);}
        }));
        field(&palette, "Theme", &themes);
        let tone = gtk::ComboBoxText::new();
        pref::scroll_page_first(&tone);
        tone.set_widget_name("theme-tone");
        for (_, title) in TONES {
            tone.append_text(tr(title));
        }
        tone.connect_changed(glib::clone!(@strong owner => move |combo|{
            if let (Some(e),Some(i))=(owner.upgrade(),combo.active()){
                e.edit(|d| d.tone=TONES[i as usize].0);
            }
        }));
        field(&palette, "Base color", &tone);
        let hex = gtk::Entry::new();
        hex.set_placeholder_text(Some("#ffb38b"));
        hex.set_width_chars(8);
        hex.set_widget_name("theme-accent");
        hex.set_max_length(8);
        hex.connect_changed(glib::clone!(@strong owner => move |field|{
            if let Some(e)=owner.upgrade(){
                if let Some(c)=Rgb::parse(&field.text()){e.edit(|d|d.accent=c);}else{e.refresh();}
            }
        }));
        field(&palette, "Accent color", &hex);
        let dots = ui::hbox(4);
        dots.set_homogeneous(true);
        let mut swatches = Vec::new();
        for (i, (color, caption)) in ACCENTS.into_iter().enumerate() {
            let b = gtk::Button::new();
            b.set_widget_name(&format!("theme-accent-{i}"));
            b.style_context().add_class("swatch");
            let label = format!("{} · {}", tr(caption), color.hex());
            b.set_tooltip_text(Some(&label));
            ui::accessible_name(&b, &label);
            let dot = gtk::DrawingArea::new();
            dot.set_size_request(24, 26);
            dot.connect_draw(glib::clone!(@weak hex => @default-return glib::Propagation::Proceed, move |widget,cr|{
                let x=f64::from(widget.allocated_width())/2.;
                let y=f64::from(widget.allocated_height())/2.;
                let [r,g,b]=color.0.map(|n|f64::from(n)/255.);
                cr.set_source_rgb(r,g,b);
                cr.arc(x,y,10.,0.,std::f64::consts::TAU);
                let _=cr.fill();
                if Rgb::parse(&hex.text())==Some(color){
                    cr.set_source_rgb(0.04,0.09,0.14);
                    cr.set_line_width(2.);
                    cr.move_to(x-5.,y);
                    cr.line_to(x-1.,y+4.);
                    cr.line_to(x+5.,y-4.);
                    let _=cr.stroke();
                }
                glib::Propagation::Proceed
            }));
            b.add(&dot);
            b.connect_clicked(glib::clone!(@weak hex => move |_| hex.set_text(&color.hex())));
            dots.add(&b);
            swatches.push(b);
        }
        palette.add(&dots);
        let note = ui::paragraph("", "pref-help");
        note.set_no_show_all(true);
        palette.add(&note);
        root.add(&palette);

        let library = pref::group(tr("My themes"));
        let name = gtk::Entry::new();
        name.set_widget_name("theme-name");
        name.set_width_chars(10);
        name.set_max_length(40);
        name.set_placeholder_text(Some(tr("Name your theme")));
        name.connect_changed(glib::clone!(@strong owner => move |_|{
            if let Some(e)=owner.upgrade(){e.refresh();}
        }));
        let row = field(&library, "Name", &name);
        let save = ui::button(tr("Save"), "secondary");
        save.set_widget_name("theme-save");
        save.connect_clicked(glib::clone!(@strong owner => move |button|{
            if let Some(e)=Studio::active(&owner, button){e.save();}
        }));
        row.add(&save);
        let buttons = ui::hbox(8);
        let import = ui::button(tr("Import…"), "secondary");
        let export = ui::button(tr("Export…"), "secondary");
        for (b, id, writing) in [
            (&import, "theme-import", false),
            (&export, "theme-export", true),
        ] {
            b.set_widget_name(id);
            b.connect_clicked(glib::clone!(@strong owner => move |b|{
                if let Some(e)=Studio::active(&owner, b){e.choose(writing,b);}
            }));
            buttons.add(b);
        }
        let remove = ui::button(tr("Delete"), "secondary");
        remove.set_widget_name("theme-delete");
        remove.set_no_show_all(true);
        remove.connect_clicked(glib::clone!(@strong owner => move |button|{
            if let Some(e)=Studio::active(&owner, button){e.remove();}
        }));
        // A fresh confirmation is required after leaving a button, page
        // or tab, even when GTK keeps this editor alive in Settings.
        for control in [&save, &remove] {
            control.connect_unmap(glib::clone!(@strong owner => move |_|{
                if let Some(e)=owner.upgrade(){e.cancel_confirmation();}
            }));
            control.connect_focus_out_event(glib::clone!(@strong owner => move |_,_|{
                if let Some(e)=owner.upgrade(){e.cancel_confirmation();}
                glib::Propagation::Proceed
            }));
        }
        buttons.pack_end(&remove, false, false, 0);
        library.add(&buttons);
        root.add(&library);
        Self {
            root,
            themes,
            tone,
            hex,
            swatches,
            note,
            name,
            save,
            remove,
            export,
            confirm: Cell::new(None),
        }
    }

    pub(super) fn sync(&self, d: Design, name: &str) {
        self.hex.set_text(&d.accent.hex());
        self.tone
            .set_active(TONES.iter().position(|p| p.0 == d.tone).map(|i| i as u32));
        self.name.set_text(name);
    }

    pub(super) fn valid(&self) -> bool {
        Rgb::parse(&self.hex.text()).is_some()
    }

    pub(super) fn refresh(&self, e: &Studio) {
        self.confirm.set(None);
        self.remove.set_label(tr("Delete"));
        let value = e.named();
        let valid = valid_name(&value.name);
        let existing = e.existing();
        let builtin = presets()
            .iter()
            .any(|(n, _)| n.to_lowercase() == value.name.to_lowercase());
        self.remove
            .set_visible(existing.is_some_and(|i| e.selected_saved(i)));
        self.save.set_label(tr(if existing.is_some() {
            "Replace"
        } else {
            "Save"
        }));
        let full = existing.is_none() && e.library.borrow().saved.len() >= LIMIT;
        self.save
            .set_sensitive(self.valid() && valid && !builtin && !full);
        self.export
            .set_sensitive(self.valid() && (valid || value.name.is_empty()));
        self.themes
            .set_tooltip_text(self.themes.active_text().as_deref());
        let accent = value.design.accent;
        let hint = if !value.name.is_empty() && !valid {
            tr("Use letters, numbers, spaces or - _ ( ) .")
        } else if builtin {
            tr("Choose another name to save a copy of a built-in theme.")
        } else if full {
            tr("You have 32 themes. Delete one to save another.")
        } else if self.valid() && accent != accent.readable() {
            tr("Dark accents are lightened for readability.")
        } else {
            ""
        };
        self.note.set_text(hint);
        self.note.set_visible(!hint.is_empty());
        for (button, (color, caption)) in self.swatches.iter().zip(ACCENTS) {
            button.queue_draw();
            let checked = self.valid() && accent == color;
            let suffix = if checked { tr("Selected") } else { "" };
            ui::accessible_name(button, &format!("{} {} {suffix}", tr(caption), color.hex()));
        }
    }
}
