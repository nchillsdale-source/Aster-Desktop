//! A client is selected per workspace. Only the chosen client can be
//! checked and its executable is never launched merely to populate a menu.
use super::*;
use crate::clients::Client;

impl Desk {
    pub(super) fn destination_controls(self: &Rc<Self>, body: &gtk::Box) {
        let choice = self.draft.borrow().client;
        let access = self.project.borrow().access;
        let line = ui::hbox(7);
        let provider = gtk::ComboBoxText::new();
        provider.set_widget_name("agent-client");
        provider.set_sensitive(self.draft.borrow().proposal.is_none());
        provider.set_tooltip_text(Some("Choose a destination for this workspace"));
        if let Some(info) = provider.accessible() {
            info.set_name("Task destination");
        }
        provider.append(Some("ollama"), "Ollama");
        for client in Client::ALL {
            provider.append(Some(client.key()), client.label());
        }
        provider.set_active_id(Some(choice.map_or("ollama", Client::key)));
        provider.connect_changed(glib::clone!(@weak self as desk => move |menu| {
            if !desk.valid() || !menu.is_mapped() { return; }
            let Some(key) = menu.active_id() else { return };
            if key == "ollama" {
                desk.select_client(None);
            } else if let Some(client) = Client::ALL.into_iter().find(|c| c.key() == key.as_str()) {
                desk.select_client(Some(client));
            }
        }));
        line.add(&provider);
        body.add(&line);
        let permitted = if choice.is_none() {
            access.local_ai
        } else {
            access.external_ai
        };
        if !permitted {
            let kind = if choice.is_none() {
                "Local AI"
            } else {
                "External AI clients"
            };
            let settings = self.action("Permissions", "secondary", |d| d.permissions());
            settings.set_widget_name("agent-client-permissions");
            line.pack_end(&settings, false, false, 0);
            body.add(&ui::paragraph(
                &format!("{kind} is off for this workspace. Enable it in Permissions to continue."),
                "muted",
            ));
            return;
        }
        if choice.is_none() {
            self.model_control(&line);
            if let Some(error) = self.model_error.borrow().as_ref() {
                body.add(&ui::paragraph(error, "warning"));
            }
            return;
        }

        let installed = self.installation.borrow();
        let probing = self.client_probe.borrow().is_some();
        let (status, class) = match installed.as_ref() {
            None if probing => ("Checking client locally…".to_owned(), "caption"),
            None => (
                "Check this client before reviewing a task.".to_owned(),
                "caption",
            ),
            Some(Err(why)) => (why.clone(), "warning"),
            Some(Ok(app)) => {
                let name = ui::short(&app.model, "caption", 20);
                name.set_tooltip_text(Some(&format!(
                    "{} · {}\n{}",
                    app.model,
                    app.version,
                    app.path.display()
                )));
                line.pack_start(&name, true, true, 0);
                if app.key_present() {
                    (
                        "Cloud provider · Review required for every send. Usage charges may apply."
                            .to_owned(),
                        "task-running",
                    )
                } else {
                    (format!("Start Aster with {} set for this provider. Never paste a key in a prompt.", app.client.key_env()), "warning")
                }
            }
        };
        let check = self.action(
            if probing {
                "Checking…"
            } else {
                "Check client"
            },
            "secondary",
            |d| d.probe(),
        );
        check.set_widget_name("agent-client-check");
        check.set_sensitive(!probing);
        line.pack_end(&check, false, false, 0);
        let hint = ui::paragraph(&status, class);
        hint.set_widget_name("agent-client-status");
        body.add(&hint);
    }

    fn model_control(self: &Rc<Self>, line: &gtk::Box) {
        let selector = gtk::ComboBoxText::new();
        selector.set_widget_name("agent-model");
        for cell in selector.cells() {
            if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::Middle);
                text.set_max_width_chars(24);
            }
        }
        let loading = self.discovery.borrow().is_some();
        let available = !self.models.borrow().is_empty();
        if available {
            for model in self.models.borrow().iter() {
                selector.append(Some(model), model);
            }
            selector.set_active_id(Some(&self.draft.borrow().model));
        } else {
            selector.append_text(if loading {
                "Checking Ollama…"
            } else {
                "No local model"
            });
            selector.set_active(Some(0));
        }
        selector.set_sensitive(available);
        selector.connect_changed(glib::clone!(@weak self as desk => move |menu|{
            if let Some(name)=menu.active_id(){
                desk.draft.borrow_mut().model=name.to_string();
                if config::save_for(desk.id(),"agent-model",name.as_str()).is_err(){
                    desk.warn("Could not save model preference.".into());
                }
            }
        }));
        line.pack_start(&selector, true, true, 0);
        let reload = ui::icon_button("view-refresh-symbolic", "Refresh agent models");
        reload.set_sensitive(!loading);
        self.bind(&reload, |d| d.discover());
        line.add(&reload);
    }
}
