use super::*;

pub(super) struct Controls {
    pub root: gtk::Box,
    pub sliders: gtk::Box,
    enabled: gtk::CheckButton,
    amounts: Vec<gtk::Scale>,
}

impl Controls {
    pub(super) fn new(owner: &Weak<Studio>, initial: Glass) -> Self {
        let root = pref::group("");
        let enabled = gtk::CheckButton::with_label(tr("Enable glass effects"));
        enabled.set_widget_name("glass-enabled");
        enabled.style_context().add_class("pref-check");
        let captions = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        enabled.connect_toggled(glib::clone!(@strong owner => move |b|{
            if let Some(e)=owner.upgrade(){e.edit(|d| d.glass.enabled=b.is_active());}
        }));
        root.add(&enabled);
        let sliders = ui::vbox(8);
        let mut amounts = Vec::new();
        for (index, (name, id, limit, value, suffix)) in [
            (
                "Transparency",
                "glass-transparency",
                30,
                initial.transparency,
                "%",
            ),
            ("Background blur", "glass-blur", 14, initial.blur, ""),
            (
                "Reflection",
                "glass-reflection",
                40,
                initial.reflection,
                "%",
            ),
            ("Shadow", "glass-shadow", 80, initial.shadow, "%"),
        ]
        .into_iter()
        .enumerate()
        {
            let scale = pref::slider(
                &sliders,
                tr(name),
                0..=limit,
                1,
                value.into(),
                suffix,
                glib::clone!(@strong owner => move |n|{
                    if let Some(e)=owner.upgrade(){e.edit(|d|{
                        let g=&mut d.glass;
                        let field=match index{0=>&mut g.transparency,1=>&mut g.blur,2=>&mut g.reflection,_=>&mut g.shadow};
                        *field=n as u8;
                    });}
                }),
            );
            scale.set_widget_name(id);
            for label in scale.list_mnemonic_labels() {
                captions.add_widget(&label);
            }
            amounts.push(scale);
        }
        root.add(&sliders);
        root.add(&ui::paragraph(tr("Blur needs the Aster compositor and pauses in Gaming Mode. Set it to zero to keep just the tint."),"pref-help"));
        let links = ui::hbox(8);
        for (id, title) in [
            ("panel", "Taskbar & Dock"),
            ("wallpaper", "Wallpaper"),
            ("effects", "Desktop Effects"),
        ] {
            let button = ui::button(tr(title), "secondary");
            button.set_widget_name(&format!("theme-link-{id}"));
            button.connect_clicked(glib::clone!(@strong owner => move |button|{
                if let Some(shell)=Studio::active(&owner, button).and_then(|e|e.shell.upgrade()){shell.show_setting(id);}
            }));
            links.add(&button);
        }
        root.add(&links);
        Self {
            root,
            sliders,
            enabled,
            amounts,
        }
    }
    pub(super) fn sync(&self, v: Glass) {
        self.enabled.set_active(v.enabled);
        for (widget, n) in self
            .amounts
            .iter()
            .zip([v.transparency, v.blur, v.reflection, v.shadow])
        {
            widget.set_value(n.into());
        }
    }
}
