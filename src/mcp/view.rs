//! Session-local connection controls. There is deliberately no "always
//! approve" mode. The requester can never choose the wording of an action.
use super::*;
use crate::{guidance::Target, locale::tr, shell::Page, ui, widgets::Kind};
use gtk::prelude::*;

/// The staged login and the portable build both place the stdio wrapper
/// one directory above dist/aster-desktop. Keep paths as paths, including
/// spaces and quotes, and let serde_json handle any required escaping.
fn client_path(shell: &std::path::Path) -> Option<std::path::PathBuf> {
    Some(shell.parent()?.parent()?.join("aster-mcp"))
}

fn client_entry(
    command: &str,
    preview_bus: bool,
    runtime: Option<&std::path::Path>,
) -> serde_json::Value {
    let args = if preview_bus {
        vec!["--nested"]
    } else {
        Vec::new()
    };
    let mut entry = json!({"mcpServers":{"aster":{"command":command,"args":args}}});
    // For a custom runtime, forward the verified outer directory even when
    // a client filters environment variables before launching stdio.
    if let Some(path) = runtime
        .filter(|dir| *dir != transport::standard_runtime())
        .and_then(std::path::Path::to_str)
    {
        entry["mcpServers"]["aster"]["env"] = json!({"XDG_RUNTIME_DIR":path});
    }
    entry
}

/// Only the native desktop chooses the action summary and its scope. Keep
/// untrusted text out of markup, action labels and the confirmation button.
fn review_card(shell: &Shell, request: &Pending) -> gtk::Box {
    let card = ui::vbox(10);
    card.style_context().add_class("mcp-review");
    let head = ui::hbox(8);
    head.add(&ui::icon("dialog-question-symbolic", 18));
    head.pack_start(
        &ui::paragraph(tr("Desktop Request"), "pref-title"),
        true,
        true,
        0,
    );
    let deadline = request.deadline;
    let remaining = move || {
        let seconds = deadline
            .saturating_duration_since(Instant::now())
            .as_secs_f64()
            .ceil();
        format!("{} {seconds:.0} s", tr("Expires in"))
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
    // Only translate the static parts. The target name, ID and any draft
    // stay literal. Display the destination captured by the approval, even
    // if a workspace was renamed while this settings page was minimized.
    let heading = match &request.action {
        Tool::Native(action) => tr(action.label).to_owned(),
        Tool::Open(_, label) => tr(label).to_owned(),
        Tool::Setting { label, .. } => format!("{} · {}", tr("Aster Settings"), tr(label)),
        Tool::Switch(_) => match &request.guard {
            Guard::Switch(target, _) => format!(
                "{} {} · {}",
                tr("Switch to Workspace"),
                target.id,
                target.name
            ),
            _ => tr("Switch to Workspace").to_owned(),
        },
        Tool::Draft { role, .. } => format!("{} · {}", tr("Prepare an Editable Draft"), tr(role)),
        Tool::Calendar(draft) => format!("{} · {}", tr("Prepare an Editable Draft"), draft.kind()),
        Tool::CenteredDock => tr("Switch to a Centered Dock").to_owned(),
        Tool::Wallpaper(name) => format!("{} · {name}", tr("Set Wallpaper")),
        Tool::Terminal(count) => format!("{} · {count}", tr("Open Terminal Tabs")),
        Tool::Widget(kind) => format!("{} · {}", tr("Add Widget"), tr(kind.name())),
        Tool::Clock(enabled) => tr(if *enabled {
            "Use a 24-Hour Clock"
        } else {
            "Use a 12-Hour Clock"
        })
        .to_owned(),
        Tool::Silent(enabled) => tr(if *enabled {
            "Turn On Do Not Disturb"
        } else {
            "Turn Off Do Not Disturb"
        })
        .to_owned(),
        Tool::Status | Tool::Workspaces => unreachable!("read-only requests have no review"),
    };
    let action = ui::paragraph(&heading, "title");
    action.set_widget_name("mcp-review-action");
    card.add(&action);
    card.add(&ui::paragraph(tr("A process on your account sent this request. Aster cannot verify the app or model. Approve only actions you recognize."),"warning"));
    let project = shell.project();
    let context = match &request.action {
        Tool::Switch(_) => format!("{} · {}", tr("Current Workspace"), project.name),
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
            format!("{} · {} · {}", tr("Current Panel"), tr(layout), tr(edge))
        }
        _ => format!("{} · {}", tr("Workspace"), project.name),
    };
    card.add(&ui::paragraph(&context, "pref-title"));
    let scope = match &request.action {
        Tool::Switch(_) => "Your other projects and terminal sessions will stay open.",
        Tool::Draft { .. } => "Only an editable draft will open. Review it in Agent Center before running a model.",
        Tool::Calendar(_) => "Review the draft in Calendar. Nothing is scheduled until you choose Add.",
        Tool::Native(action) if matches!(action.target,Target::Panel(_)) =>
            "Affects all workspaces in this desktop. Change it back in Taskbar & Dock with Ctrl+Alt+P.",
        Tool::CenteredDock => "Affects all workspaces in this desktop. Change it back in Taskbar & Dock with Ctrl+Alt+P.",
        Tool::Wallpaper(_) => "Changes the workspace default. Individual display choices and imported files stay saved.",
        Tool::Terminal(_) | Tool::Widget(Kind::GitOverview) => {
            if let Guard::Plan(plan) = &request.guard {
                card.add(&ui::paragraph(&plan.detail, "pref-help"));
            }
            "The client receives no folder paths, metadata or terminal output."
        }
        Tool::Widget(Kind::FileChanges) => "Watch direct filename changes in the project root, src, app, lib and tests. Only this desktop sees them.",
        Tool::Widget(_) => "Adds a widget to this workspace. The client cannot read its contents.",
        Tool::Clock(_) => "Changes the panel and calendar clock format across all workspaces.",
        Tool::Silent(true) => "Pauses banners and calendar sounds for this session. Messages still reach the inbox.",
        Tool::Silent(false) => "Resumes banners and calendar sounds for this session.",
        Tool::Setting { .. } => "Open this page in Aster Settings. You choose any changes there.",
        _ => "Opens a view on this desktop. The client cannot read what it displays.",
    };
    card.add(&ui::paragraph(tr(scope), "pref-help"));
    if let Guard::Plan(plan) = &request.guard {
        if let Some(warning) = &plan.warning {
            card.add(&ui::paragraph(tr(warning), "warning"));
        }
    }
    card
}

/// The shell permits one Local MCP window and one Settings page. Weak
/// references let either close independently without retaining a request,
/// a form or an entire tool window until the next connection.
#[derive(Default)]
pub(super) struct View {
    root: glib::WeakRef<gtk::Box>,
    policy: RefCell<Weak<Policy>>,
}

/// Wayland keeps iconified toplevels mapped. A covered preview tool also
/// shares its GtkWindow with the active editor. Check both kinds of focus
/// before suppressing a reminder or moving keyboard focus.
fn foreground(shell: &Shell, widget: &impl IsA<gtk::Widget>) -> bool {
    shell.in_front(widget)
        && widget
            .toplevel()
            .and_then(|top| top.downcast::<gtk::Window>().ok())
            .is_some_and(|host| host.is_active())
}

impl Bridge {
    pub fn panel(self: &Rc<Self>) -> gtk::Widget {
        self.view_for(false)
    }

    pub fn preferences(self: &Rc<Self>) -> gtk::Widget {
        self.view_for(true)
    }

    fn view_for(self: &Rc<Self>, embedded: bool) -> gtk::Widget {
        let root = ui::vbox(12);
        if embedded {
            root.set_widget_name("settings-mcp");
        }
        root.style_context().add_class("local-mcp");
        let slot = usize::from(embedded);
        self.views[slot].root.set(Some(&root));
        self.render_one(&self.views[slot], &root);
        // Reattach only this form on restore. A preview minimize unmaps it
        // while the sibling form may still be live and receiving updates.
        root.connect_map(glib::clone!(@weak self as bridge => move |view| {
            let target = &bridge.views[slot];
            if target.root.upgrade().as_ref() != Some(view) {
                target.root.set(Some(view));
                bridge.render_one(target, view);
            }
        }));
        root.connect_unmap(glib::clone!(@weak self as bridge => move |view| {
            let target = &bridge.views[slot];
            if target.root.upgrade().as_ref() == Some(view) {
                target.root.set(None);
                target.policy.take();
            }
        }));
        root.upcast()
    }

    pub(super) fn review_in_front(&self, shell: &Shell) -> bool {
        self.views.iter().any(|slot| {
            slot.root
                .upgrade()
                .is_some_and(|root| foreground(shell, &root))
        })
    }

    /// Toggling a grant must not rebuild either page, even if the other
    /// one currently has its own scroll position and keyboard selection.
    fn sync_policies(&self) {
        for slot in &self.views {
            let current = slot.policy.borrow().upgrade();
            if let Some(policy) = current {
                policy.sync(self);
            }
        }
    }

    pub(super) fn render(self: &Rc<Self>) {
        for slot in &self.views {
            if let Some(root) = slot.root.upgrade() {
                self.render_one(slot, &root);
            }
        }
    }

    fn render_one(self: &Rc<Self>, slot: &View, root: &gtk::Box) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        slot.policy.take();
        for child in root.children() {
            root.remove(&child);
        }
        let embedded = root.widget_name() == "settings-mcp";
        let root = if embedded {
            root.clone()
        } else {
            let head = ui::window::header(
                tr("Local MCP"),
                "network-wired-symbolic",
                tr("Close Local MCP"),
            );
            let back = ui::icon_button("go-previous-symbolic", tr("Back to Agent Center"));
            back.connect_clicked(glib::clone!(@weak shell=>move|_|shell.show(Page::Agents)));
            head.add(&back);
            ui::window::body(root, &head, 12)
        };

        if let Some(request) = self.pending.borrow().as_ref() {
            let token = request.token;
            // Keep consent controls fixed while long requests and the
            // exact destination remain scrollable at the minimum size.
            let review = ui::vbox(12);
            review.add(&review_card(&shell, request));
            // Names need not be unique. Show the destination to the person
            // deciding, and keep its path out of every response to the client.
            let destination = match &request.guard {
                Guard::Switch(target, _) if target.id == 0 => {
                    Some(tr("Original Desktop").to_owned())
                }
                Guard::Switch(_, folder) | Guard::Folder(folder) => {
                    Some(folder.path().display().to_string())
                }
                _ => None,
            };
            if let Some(destination) = destination {
                let path = ui::paragraph(&destination, "pref-help");
                path.set_widget_name("mcp-destination");
                review.add(&path);
            }
            let draft = match &request.action {
                Tool::Draft { text, .. } => Some(std::borrow::Cow::Borrowed(text.as_str())),
                Tool::Calendar(item) => Some(std::borrow::Cow::Owned(
                    item.preview(shell.panel.get().is_some_and(|p| p.hours24())),
                )),
                _ => None,
            };
            if let Some(text) = draft {
                review.add(&ui::label(tr("Draft from Client"), "pref-title"));
                let field = gtk::TextView::new();
                field.set_widget_name("mcp-draft");
                if let Some(a) = field.accessible() {
                    a.set_name(tr("Draft from Client"));
                }
                field.set_editable(false);
                field.set_wrap_mode(gtk::WrapMode::WordChar);
                field.buffer().unwrap().set_text(&text);
                let scroll = ui::scroll(&field);
                scroll.style_context().add_class("field");
                scroll.set_min_content_height(116);
                review.pack_start(&scroll, true, true, 0);
            }
            root.pack_start(&ui::scroll(&review), true, true, 0);
            let buttons = ui::hbox(8);
            let off = ui::button(tr("Disconnect"), "danger");
            off.set_widget_name("mcp-end-access");
            off.connect_clicked(glib::clone!(@weak self as bridge, @weak shell => move |b| {
                if shell.in_front(b) {
                    bridge.notice.take();
                    bridge.disable();
                    bridge.render();
                }
            }));
            buttons.pack_end(&off, false, false, 0);
            let deny = ui::button(tr("Decline"), "secondary");
            deny.set_widget_name("mcp-decline");
            deny.connect_clicked(glib::clone!(@weak self as bridge, @weak shell => move |b| {
                if shell.in_front(b) { bridge.resolve(token, false); }
            }));
            let approve = ui::button(tr("Approve Once"), "primary");
            approve.set_widget_name("mcp-allow-once");
            if let Some(a) = approve.accessible() {
                a.set_description(tr("Allow only the action shown above."));
            }
            approve.connect_clicked(glib::clone!(@weak self as bridge, @weak shell => move |b| {
                if shell.in_front(b) { bridge.resolve(token, true); }
            }));
            // The old Disconnect position must never become Approve when
            // a new request arrives under the user's pointer.
            buttons.pack_start(&deny, false, false, 0);
            buttons.pack_start(&approve, false, false, 0);
            root.add(&buttons);
            root.show_all();
            glib::idle_add_local_once(glib::clone!(@weak deny, @weak shell => move || {
                // A different tool may have opened since this request
                // arrived. Never redirect its keystrokes to this form.
                if foreground(&shell, &deny) { deny.grab_focus(); }
            }));
            return;
        }

        let body = ui::vbox(14);
        let access = ui::vbox(12);
        access.set_widget_name("mcp-permissions");
        access.style_context().add_class("pref-group");
        let enable=toggle(&access,
            "Enable Local MCP",
            "Any app under your Linux account can read desktop status, task counts and panel layout. No network port opens.");
        access.add(&ui::paragraph(
            tr("A cloud client may send these details to its provider."),
            "warning",
        ));
        access.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let names=toggle(&access,
            "Share Workspace Names",
            "Share names and IDs of unarchived workspaces across this session. Folder paths stay private.");
        let requests=toggle(&access,
            "Allow Desktop Requests",
            "Review each action with Ctrl+Alt+M. Clients can ask to open desktop tools, start terminal tabs, customize the desktop or prepare drafts. Switching workspaces also requires name sharing.");
        access.add(&ui::paragraph(
            tr("Clients cannot read files, run commands or approve actions."),
            "pref-help",
        ));
        body.add(&access);
        let setup = ui::vbox(8);
        setup.style_context().add_class("pref-group");
        let client = ui::hbox(8);
        client.pack_start(
            &ui::paragraph(tr("Client Command · stdio"), "pref-title"),
            true,
            true,
            0,
        );
        // Only the nested preview has a second endpoint. The Aster login
        // also uses layers, but the client's bus and runtime remain standard.
        let preview_bus = crate::session::preview_bus(shell.nested);
        let exe = std::env::current_exe().ok().and_then(|p| client_path(&p));
        if let Some(path) = exe
            .as_deref()
            .filter(|p| p.is_file())
            .and_then(std::path::Path::to_str)
        {
            let command = path.to_owned();
            let runtime = transport::session_dir(preview_bus).ok();
            let entry = client_entry(&command, preview_bus, runtime.as_deref());
            for (label, source) in [
                ("Copy Path", command.clone()),
                ("Copy JSON", serde_json::to_string_pretty(&entry).unwrap()),
            ] {
                let label = tr(label);
                let copy = ui::button(label, "secondary");
                copy.connect_clicked(move |b| {
                    if !b.is_mapped() {
                        return;
                    }
                    b.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(&source);
                    b.set_label(tr("Copied"));
                    glib::timeout_add_local_once(
                        Duration::from_secs(2),
                        glib::clone!(@weak b=>move||b.set_label(label)),
                    );
                });
                client.add(&copy);
            }
            setup.add(&client);
            let name = ui::short(&command, "pref-help", 58);
            name.set_ellipsize(pango::EllipsizeMode::Middle);
            name.set_selectable(true);
            setup.add(&name);
            setup.add(&ui::paragraph(
                tr("Merge the aster entry into mcpServers in your client. Keep its other settings."),
                "pref-help",
            ));
        } else {
            setup.add(&client);
            setup.add(&ui::paragraph(
                tr("Use the absolute path to aster-mcp in the project folder."),
                "pref-help",
            ));
        }
        setup.add(&ui::paragraph(
            if preview_bus {
                tr("Add --nested as a separate argument for this nested Aster session.")
            } else {
                tr("Launch with no arguments in this session.")
            },
            "pref-help",
        ));
        body.add(&setup);
        root.pack_start(&ui::scroll(&body), true, true, 0);
        let notice = ui::paragraph("", "pref-value");
        notice.set_no_show_all(true);
        root.add(&notice);

        // Keep the current policy in view even while reading setup steps.
        let footer = ui::hbox(10);
        let badge = ui::label("", "pref-value");
        badge.set_widget_name("mcp-access");
        footer.add(&badge);
        let disclosure = ui::paragraph("", "pref-help");
        disclosure.set_widget_name("mcp-disclosure");
        footer.pack_start(&disclosure, true, true, 0);
        let disconnect = ui::button(tr("Disconnect"), "secondary");
        disconnect.set_widget_name("mcp-disconnect");
        disconnect.set_no_show_all(true);
        disconnect.set_valign(gtk::Align::Center);
        footer.add(&disconnect);
        root.add(&footer);
        let policy = Rc::new(Policy {
            enable,
            names,
            requests,
            badge,
            notice,
            disclosure,
            disconnect,
            syncing: Cell::new(false),
        });
        slot.policy.replace(Rc::downgrade(&policy));
        policy.connect(self);
        access.connect_map(
            glib::clone!(@strong policy,@weak self as bridge => move |_|policy.sync(&bridge)),
        );
        root.show_all();
    }
}

fn toggle(body: &gtk::Box, id: &str, help: &str) -> gtk::Switch {
    let row = ui::hbox(12);
    let labels = ui::vbox(4);
    let caption = ui::paragraph(tr(id), "pref-title");
    labels.add(&caption);
    labels.add(&ui::paragraph(tr(help), "pref-help"));
    row.pack_start(&labels, true, true, 0);
    let button = gtk::Switch::new();
    button.set_widget_name(id);
    button.set_valign(gtk::Align::Center);
    caption.set_mnemonic_widget(Some(&button));
    if let Some(accessible) = button.accessible() {
        accessible.set_name(tr(id));
        accessible.set_description(tr(help));
    }
    row.add(&button);
    body.add(&row);
    button
}

/// Keep these controls alive while their page is visible. Rebuilding it
/// after every switch used to lose keyboard focus and vertical position.
/// The bridge owns all grants and a newly mapped form reads them afresh.
struct Policy {
    enable: gtk::Switch,
    names: gtk::Switch,
    requests: gtk::Switch,
    badge: gtk::Label,
    notice: gtk::Label,
    disclosure: gtk::Label,
    disconnect: gtk::Button,
    syncing: Cell<bool>,
}

impl Policy {
    fn sync(&self, bridge: &Bridge) {
        self.syncing.set(true);
        let enabled = bridge.enabled();
        self.enable.set_active(enabled);
        self.names.set_sensitive(enabled);
        self.requests.set_sensitive(enabled);
        self.names.set_active(enabled && bridge.share_names.get());
        self.requests.set_active(enabled && bridge.controls.get());
        self.disconnect.set_visible(enabled);
        let status = if !enabled {
            "Off"
        } else if bridge.controls.get() {
            "Ask Each Time"
        } else {
            "Read Only"
        };
        self.badge.set_text(tr(status));
        self.disclosure.set_text(tr(if !enabled {
            "Changes apply now and reset when Aster closes."
        } else if bridge.share_names.get() {
            "Names shared until you disconnect or close Aster."
        } else {
            "Names private. Access ends when Aster closes."
        }));
        let message = bridge.notice.borrow();
        self.notice.set_text(tr(message.as_deref().unwrap_or("")));
        self.notice.set_visible(message.is_some());
        self.syncing.set(false);
    }

    fn connect(self: &Rc<Self>, bridge: &Rc<Bridge>) {
        self.disconnect.connect_clicked(
            glib::clone!(@weak self as page, @weak bridge => move |b| {
                if bridge.shell.upgrade().is_some_and(|shell| shell.in_front(b)) {
                    bridge.notice.take();
                    bridge.disable();
                    bridge.sync_policies();
                    page.enable.grab_focus();
                }
            }),
        );
        for switch in [&self.enable, &self.names, &self.requests] {
            switch.connect_active_notify(glib::clone!(@weak self as page,@weak bridge=>move|b|{
                if page.syncing.get() || !b.is_mapped() {return;}
                // Reject late signals after disconnect, even from a control
                // that was sensitive when GTK started animating its slider.
                if !b.is_sensitive() || bridge.waiting()
                    || !bridge.shell.upgrade().is_some_and(|shell| shell.in_front(b)) {
                    page.sync(&bridge);
                    return;
                }
                bridge.notice.take();
                let value=b.is_active();
                if b==&page.enable {
                    if value {
                        if let Err(error)=bridge.enable() {
                            bridge.notice.replace(Some(format!("{} {error}",tr("Cannot enable local access."))));
                        }
                    } else {
                        bridge.disable();
                    }
                } else if bridge.enabled() {
                    if b==&page.names {bridge.share_names.set(value);}
                    if b==&page.requests {bridge.controls.set(value);}
                }
                bridge.sync_policies();
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn login_and_nested_clients_use_the_same_endpoint_as_the_shell() {
        let shell = Path::new("/usr/libexec/aster-desktop/dist/aster-desktop");
        let path = client_path(shell).unwrap();
        let native = client_entry(
            path.to_str().unwrap(),
            false,
            Some(&transport::standard_runtime()),
        );
        assert_eq!(
            native,
            json!({"mcpServers":{"aster":{
                "command":"/usr/libexec/aster-desktop/aster-mcp", "args":[]
            }}})
        );
        let shell = Path::new("/fixture/Aster Files/dist/aster-desktop");
        let path = client_path(shell).unwrap();
        let preview = client_entry(
            path.to_str().unwrap(),
            true,
            Some(Path::new("/fixture/runtime")),
        );
        assert_eq!(
            preview,
            json!({"mcpServers":{"aster":{
                "command":"/fixture/Aster Files/aster-mcp", "args":["--nested"],
                "env":{"XDG_RUNTIME_DIR":"/fixture/runtime"}
            }}})
        );
    }
}
