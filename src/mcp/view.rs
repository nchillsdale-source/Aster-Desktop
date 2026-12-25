//! Session-local connection controls. There is deliberately no "always
//! approve" mode. The requester can never choose the wording of an action.
use super::*;
use crate::{guidance::Target, shell::Page, ui};
use gtk::prelude::*;

/// Only the native desktop chooses the action summary and its scope. Keep
/// untrusted text out of markup, action labels and the confirmation button.
fn review_card(shell: &Shell, request: &Pending) -> gtk::Box {
    let card = ui::vbox(10);
    card.style_context().add_class("mcp-review");
    let head = ui::hbox(8);
    head.add(&ui::icon("dialog-question-symbolic", 18));
    head.pack_start(&ui::label("Desktop request", "accent"), true, true, 0);
    let deadline = request.deadline;
    let remaining = move || {
        let seconds = deadline
            .saturating_duration_since(Instant::now())
            .as_secs_f64()
            .ceil();
        format!("Expires in {seconds:.0} s")
    };
    let timer = ui::label(&remaining(), "caption");
    // This display timer runs only while the proposal is visible. The
    // actual deadline is enforced independently by Bridge, even if hidden.
    glib::timeout_add_local(
        Duration::from_secs(1),
        glib::clone!(@weak timer=>@default-return glib::ControlFlow::Break,move||{
            if !timer.is_mapped(){return glib::ControlFlow::Break;}
            timer.set_text(&remaining());
            glib::ControlFlow::Continue
        }),
    );
    head.add(&timer);
    card.add(&head);
    card.add(&ui::paragraph(&request.title, "title"));
    let project = shell.project();
    let context = match &request.action {
        Tool::Switch(_) => format!("Current workspace · {}", project.name),
        Tool::Native(action) if matches!(action.target, Target::Panel(_)) => {
            let panel = shell.panel_status();
            let layout = if panel["layout"] == "dock" {
                "Dock"
            } else {
                "Taskbar"
            };
            let edge = if panel["edge"] == "top" {
                "top edge"
            } else {
                "bottom edge"
            };
            format!("Current panel · {layout} · {edge}")
        }
        _ => format!("Workspace · {}", project.name),
    };
    card.add(&ui::short(&context, "workspace-title", 48));
    let scope=match &request.action {
        Tool::Switch(_)=>"Your other projects and terminal sessions will stay open.",
        Tool::Draft{..}=>"Only an editable draft will open. Review it in Agent Center before running a model.",
        Tool::Native(action) if matches!(action.target,Target::Panel(_))=>
            "Affects all workspaces in this desktop. Change it back in Taskbar & Dock with Ctrl+Alt+P.",
        _=>"Opens a panel on this desktop. The client cannot read what it displays.",
    };
    card.add(&ui::paragraph(scope, "muted"));
    card
}

impl Bridge {
    pub fn panel(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(12);
        root.style_context().add_class("local-mcp");
        self.view.set(Some(&root));
        self.render();
        root.upcast()
    }

    pub(super) fn render(self: &Rc<Self>) {
        let Some(root) = self.view.upgrade() else {
            return;
        };
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let enabled = self.enabled();
        for child in root.children() {
            root.remove(&child);
        }
        let head = ui::hbox(8);
        let back = ui::icon_button("go-previous-symbolic", "Back to Agent Center");
        back.connect_clicked(glib::clone!(@weak shell=>move|_|shell.show(Page::Agents)));
        head.add(&back);
        head.pack_start(&ui::label("Local MCP", "title"), true, true, 0);
        let state = if !enabled {
            "Off"
        } else if self.controls.get() {
            "Ask each time"
        } else {
            "Read only"
        };
        head.add(&ui::label(
            state,
            if enabled { "task-done" } else { "muted" },
        ));
        let close = ui::icon_button("window-close-symbolic", "Close Local MCP");
        close.connect_clicked(glib::clone!(@weak shell=>move|_|shell.close()));
        head.add(&close);
        root.add(&head);

        if let Some(request) = self.pending.borrow().as_ref() {
            let token = request.token;
            root.add(&review_card(&shell, request));
            // Names need not be unique. Show the destination to the person
            // deciding, and keep its path out of every response to the client.
            if let Tool::Switch(id) = &request.action {
                if let Some(target) = shell.workspace_registry().find(*id) {
                    let path = ui::short(&target.location(), "caption", 56);
                    path.set_tooltip_text(Some(&target.location()));
                    root.add(&path);
                }
            }
            if let Tool::Draft { text, .. } = &request.action {
                let field = gtk::TextView::new();
                field.set_editable(false);
                field.set_wrap_mode(gtk::WrapMode::WordChar);
                field.buffer().unwrap().set_text(text);
                let scroll = ui::scroll(&field);
                scroll.style_context().add_class("field");
                root.pack_start(&scroll, true, true, 0);
            } else {
                let spacer = ui::vbox(0);
                root.pack_start(&spacer, true, true, 0);
            }
            root.add(&ui::paragraph("A process under your Linux account made this request. Aster cannot verify its brand or model. Approve only if you recognize the action.","muted"));
            let buttons = ui::hbox(8);
            let off = ui::button("Disconnect", "danger");
            off.connect_clicked(
                glib::clone!(@weak self as bridge=>move |_|{bridge.disable();bridge.render();}),
            );
            buttons.add(&off);
            let deny = ui::button("Decline", "secondary");
            deny.connect_clicked(
                glib::clone!(@weak self as bridge=>move |_|bridge.resolve(token,false)),
            );
            let approve = ui::button("Approve once", "primary");
            approve.connect_clicked(glib::clone!(@weak self as bridge=>move |b|{
                if b.is_mapped(){bridge.resolve(token,true);}
            }));
            buttons.pack_end(&approve, false, false, 0);
            buttons.pack_end(&deny, false, false, 0);
            root.add(&buttons);
            root.show_all();
            glib::idle_add_local_once(
                glib::clone!(@weak deny=>move||if deny.is_mapped(){deny.grab_focus();}),
            );
            return;
        }

        let body = ui::vbox(12);
        body.add(&ui::paragraph("Connect local AI clients through standard input and output. Only processes under your Linux account can use this desktop socket. Access resets when Aster closes.","muted"));
        self.toggle(
            &body,
            "Enable local MCP",
            "Share version, desktop mode, task count and panel layout. No network port.",
            enabled,
            |bridge, value| {
                if value {
                    if let Err(err) = bridge.enable() {
                        bridge
                            .notice
                            .replace(Some(format!("Cannot enable local access. {err}")));
                    }
                } else {
                    bridge.disable();
                }
            },
        );
        if enabled {
            self.toggle(&body,"Share workspace names","Let clients list active and available workspaces by name and ID. Folder paths stay private.",self.share_names.get(),|bridge,value|bridge.share_names.set(value));
            self.toggle(&body,"Allow desktop requests","Review each proposed action here with Ctrl+Alt+M. No shell commands, file access or automatic changes.",self.controls.get(),|bridge,value|bridge.controls.set(value));
        }
        body.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let client = ui::hbox(8);
        client.pack_start(
            &ui::label("Client command · stdio", "workspace-title"),
            true,
            true,
            0,
        );
        // Do not interpolate a user-chosen path into shell code. A client
        // receives a path and (for COSMIC) one explicit extra argument.
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent()?.parent().map(|p| p.join("aster-mcp")));
        if let Some(path) = exe.filter(|p| p.is_file()) {
            let command = path.display().to_string();
            let args: Vec<&str> = if shell.nested {
                vec!["--nested"]
            } else {
                vec![]
            };
            let mut entry = json!({"mcpServers":{"aster":{"command":command,"args":args}}});
            // Most clients need only the path and arguments. For a custom
            // runtime, forward its verified outer directory even when the
            // client filters environment variables before launching stdio.
            let custom = transport::session_dir(shell.nested)
                .ok()
                .filter(|dir| *dir != transport::standard_runtime());
            if let Some(path) = custom.as_deref().and_then(std::path::Path::to_str) {
                entry["mcpServers"]["aster"]["env"] = json!({"XDG_RUNTIME_DIR":path});
            }
            for (label, source) in [
                ("Copy path", command.clone()),
                ("Copy JSON", serde_json::to_string_pretty(&entry).unwrap()),
            ] {
                let copy = ui::button(label, "secondary");
                copy.connect_clicked(move |b| {
                    b.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(&source);
                    b.set_label("Copied");
                    glib::timeout_add_local_once(
                        Duration::from_secs(2),
                        glib::clone!(@weak b=>move||b.set_label(label)),
                    );
                });
                client.add(&copy);
            }
            body.add(&client);
            let name = ui::short(&command, "caption", 58);
            name.set_selectable(true);
            body.add(&name);
            body.add(&ui::paragraph("For JSON clients, merge the aster entry into mcpServers. Keep your other settings.","caption"));
        } else {
            body.add(&client);
            body.add(&ui::paragraph(
                "Use the absolute path to aster-mcp in the project folder.",
                "caption",
            ));
        }
        body.add(&ui::paragraph(
            if shell.nested {
                "Add --nested as a separate argument for this COSMIC session."
            } else {
                "Use no arguments for the Plasma window."
            },
            "caption",
        ));
        body.add(&ui::paragraph("Local connection only. A client using a cloud model can still share tool results with its provider.","warning"));
        if let Some(message) = self.notice.borrow().as_ref() {
            body.add(&ui::paragraph(message, "accent"));
        }
        root.pack_start(&ui::scroll(&body), true, true, 0);
        root.show_all();
    }

    fn toggle(
        self: &Rc<Self>,
        body: &gtk::Box,
        name: &str,
        help: &str,
        value: bool,
        update: impl Fn(&Rc<Self>, bool) + 'static,
    ) {
        let row = ui::hbox(12);
        let labels = ui::vbox(4);
        labels.add(&ui::label(name, "workspace-title"));
        labels.add(&ui::paragraph(help, "caption"));
        row.pack_start(&labels, true, true, 0);
        let button = gtk::Switch::new();
        button.set_widget_name(name);
        button.set_valign(gtk::Align::Center);
        button.set_active(value);
        if let Some(accessible) = button.accessible() {
            accessible.set_name(name);
        }
        button.connect_active_notify(glib::clone!(@weak self as bridge=>move |b|{
            if !b.is_mapped() {return;}
            bridge.notice.take();
            update(&bridge,b.is_active());
            bridge.render();
        }));
        row.add(&button);
        body.add(&row);
    }
}
