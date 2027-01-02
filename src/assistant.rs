//! Optional assistant sidebar. The shell has no background model process and
//! the client never receives a reference to a file, terminal, note or clip.
//! Drafts stay in memory. Saved conversations are an explicit per-workspace
//! preference. Agent Center shares formatting, transport and completed
//! output speeds. The sidebar keeps its context and conversations separate.
mod actions;
pub(crate) mod explain;
pub(crate) mod markdown;
pub(crate) mod monitor;
pub(crate) mod ollama;
mod workspace;

use crate::{locale::tr, ui};
use gtk::prelude::*;
use ollama::Message;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
pub struct Assistant {
    shell: std::rc::Weak<crate::shell::Shell>,
    current: Cell<u64>,
    remember: Cell<bool>,
    chats: RefCell<std::collections::BTreeMap<u64, Rc<Chat>>>,
}

#[derive(Default)]
struct Chat {
    shell: std::rc::Weak<crate::shell::Shell>,
    workspace: u64,
    remember: Cell<bool>,
    models: RefCell<Vec<String>>,
    selected: RefCell<String>,
    desktop_only: Cell<bool>,
    messages: RefCell<Vec<Message>>,
    draft: RefCell<String>,
    request: RefCell<Option<gio::Subprocess>>,
    sequence: Cell<u64>,
    warning: RefCell<Option<String>>,
    view: glib::WeakRef<gtk::Box>,
}

impl Assistant {
    pub fn new(shell: std::rc::Weak<crate::shell::Shell>) -> Self {
        Self {
            shell,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub fn sample(&self, prompt: &str, answer: &str) {
        let chat = self.chat();
        chat.models.replace(vec!["Local example".to_string()]);
        chat.selected.replace("Local example".to_string());
        chat.messages
            .replace(vec![Message::user(prompt), Message::reply(answer)]);
    }

    pub fn panel(&self) -> gtk::Widget {
        let root = ui::vbox(13);
        root.set_width_request(356);
        root.style_context().add_class("assistant");
        let chat = self.chat();
        chat.view.set(Some(&root));
        if chat.local_ai()
            && !chat.desktop_only.get()
            && chat.request.borrow().is_none()
            && chat.models.borrow().is_empty()
        {
            chat.discover();
        } else {
            chat.render();
        }
        root.upcast()
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        if let Some(child) = self.request.take() {
            child.force_exit();
        }
    }
}

impl Chat {
    /// A delayed activation can arrive after a project switch, a new
    /// editor, or a different tool taking focus. Only this editor and
    /// its own foreground controls may send text or approve a command.
    fn active(&self, widget: &impl IsA<gtk::Widget>) -> bool {
        self.view
            .upgrade()
            .is_some_and(|root| widget.is_ancestor(&root))
            && self.shell.upgrade().is_some_and(|shell| {
                !shell.presenting()
                    && shell.project().id == self.workspace
                    && shell.sensitive_action(widget)
            })
    }

    fn discover(self: &Rc<Self>) {
        if !self.local_ai() || self.request.borrow().is_some() {
            return;
        }
        self.warning.take();
        self.models.borrow_mut().clear();
        let weak = Rc::downgrade(self);
        let seq = self.sequence.get();
        let task = ollama::request(None, move |reply| {
            let Some(chat) = weak.upgrade().filter(|c| c.sequence.get() == seq) else {
                return;
            };
            chat.request.take();
            match reply.and_then(|value| ollama::models(&value)) {
                Ok(names) => {
                    if names.is_empty() {
                        chat.warning.replace(Some(
                            tr("No local models found. Add a model in Ollama, then refresh.")
                                .into(),
                        ));
                    }
                    let mut selected = chat.selected.borrow_mut();
                    if !names.contains(&selected) {
                        *selected = names.first().cloned().unwrap_or_default();
                    }
                    chat.models.replace(names);
                }
                Err(error) => {
                    chat.warning.replace(Some(error));
                }
            }
            chat.render();
        });
        self.start(task);
    }

    fn submit(self: &Rc<Self>) {
        if self.request.borrow().is_some() {
            return;
        }
        let prompt = self.draft.borrow().trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        if prompt.len() > 32768 {
            self.warning
                .replace(Some(tr("Shorten the message to 32 KiB or less.").into()));
            self.render();
            return;
        }
        self.warning.take();
        // Resolve explicit requests on the desktop before constructing a
        // chat body. Neither a command nor its result enters model context.
        if self.handle_command(&prompt) {
            return;
        }
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let project = shell.project();
        if project.id != self.workspace || !project.access.local_ai || self.offline() {
            return;
        }
        let guide = crate::guidance::Guide::new(&project, shell.nested);
        let model = self.selected.borrow().clone();
        let body = ollama::question(
            guide.system(),
            &model,
            project.access.local_context,
            &self.messages.borrow(),
            &prompt,
        );
        let weak = Rc::downgrade(self);
        let seq = self.sequence.get();
        let task = ollama::request(Some(body), move |result| {
            let Some(chat) = weak.upgrade().filter(|c| c.sequence.get() == seq) else {
                return;
            };
            chat.request.take();
            match result.and_then(|value| {
                let answer = ollama::answer(&value)?;
                monitor::record(chat.workspace, monitor::measurement(model, &value));
                Ok(answer)
            }) {
                Ok(answer) => {
                    chat.draft.take();
                    let mut history = chat.messages.borrow_mut();
                    history.push(Message::user(&prompt));
                    history.push(Message::reply(&answer));
                    // A short rolling context bounds both memory and request size.
                    if history.len() > 16 {
                        history.drain(..2);
                    }
                    drop(history);
                    chat.save_history();
                }
                Err(error) => {
                    chat.warning.replace(Some(error));
                }
            }
            chat.render();
        });
        self.start(task);
    }

    fn start(self: &Rc<Self>, task: Result<gio::Subprocess, String>) {
        match task {
            Ok(task) => {
                self.request.replace(Some(task));
            }
            Err(error) => {
                self.warning.replace(Some(error));
            }
        }
        self.render();
    }

    fn stop(self: &Rc<Self>) {
        // A completion can be queued before the Stop click reaches GTK. Ignore
        // late callbacks from cancelled requests, including after a retry.
        self.sequence.set(self.sequence.get().wrapping_add(1));
        if let Some(task) = self.request.take() {
            task.force_exit();
        }
        self.render();
    }

    fn render(self: &Rc<Self>) {
        let Some(root) = self.view.upgrade() else {
            return;
        };
        for child in root.children() {
            root.remove(&child);
        }
        let busy = self.request.borrow().is_some();
        let available = !self.models.borrow().is_empty();
        let offline = self.offline();
        let head = ui::window::header(
            tr("Assistant"),
            "system-users-symbolic",
            tr("Close Assistant"),
        );
        let clear = ui::icon_button("edit-clear-all-symbolic", tr("Clear This Chat"));
        clear.set_sensitive(
            !busy && (!self.messages.borrow().is_empty() || !self.draft.borrow().is_empty()),
        );
        clear.connect_clicked(glib::clone!(@weak self as chat=>move |button| {
            if !chat.active(button) {return;}
            chat.clear_history();
            chat.render();
        }));
        let guide = ui::icon_button("help-browser-symbolic", tr("Aster User Guide · F1"));
        guide.connect_clicked(glib::clone!(@weak self as chat=>move |_| if let Some(shell)=chat.shell.upgrade(){shell.show(crate::shell::Page::Guide(crate::shell::GuideOrigin::Assistant))}));
        head.add(&guide);
        head.add(&clear);
        let root = ui::window::body(&root, &head, 13);
        let controls = ui::hbox(4);
        let selector = gtk::ComboBoxText::new();
        selector.set_widget_name("assistant-destination");
        selector.set_tooltip_text(Some(tr(
            "Use only desktop actions or choose a local chat model",
        )));
        if let Some(accessible) = selector.accessible() {
            accessible.set_name(tr("Assistant Destination"));
        }
        // An unusually long model tag must not set a minimum sidebar width.
        for cell in selector.cells() {
            if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::Middle);
                text.set_max_width_chars(32);
            }
        }
        // This row has no model ID, even if Ollama itself has a model
        // whose name happens to resemble the label.
        selector.append_text(tr("Desktop Only"));
        if self.local_ai() {
            for name in self.models.borrow().iter() {
                selector.append(Some(name), name);
            }
        }
        if !offline {
            selector.set_active_id(Some(&self.selected.borrow()));
        } else {
            selector.set_active(Some(0));
        }
        selector.set_sensitive(!busy && available && self.local_ai());
        selector.connect_changed(glib::clone!(@weak self as chat=>move |list| {
            if !list.is_mapped() || !chat.local_ai() { return; }
            chat.warning.take();
            chat.desktop_only.set(list.active_id().is_none());
            if let Some(name)=list.active_id(){
                chat.selected.replace(name.to_string());
                if crate::config::save_for(chat.workspace,"assistant-model",name.as_str()).is_err() {
                    chat.warning.replace(Some(tr("Could not remember this model.").into()));
                }
            }
            chat.render();
        }));
        controls.pack_start(&selector, true, true, 0);
        if self.local_ai() {
            let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh Local Models"));
            refresh.set_sensitive(!busy);
            refresh.connect_clicked(glib::clone!(@weak self as chat=>move |_|chat.discover()));
            controls.add(&refresh);
        } else {
            let settings =
                ui::icon_button("preferences-system-symbolic", tr("Workspace Permissions"));
            settings.connect_clicked(glib::clone!(@weak self as chat=>move |_|{
                if let Some(shell) = chat.shell.upgrade() {
                    shell.show(crate::shell::Page::WorkspaceSettings(chat.workspace,false));
                }
            }));
            controls.add(&settings);
        }
        let examples = ui::button(tr("Actions"), "secondary");
        examples.set_tooltip_text(Some(tr("Examples of local desktop requests")));
        examples.set_widget_name("assistant-actions");
        examples.set_sensitive(!busy);
        examples.connect_clicked(glib::clone!(@weak self as chat=>move |_|chat.examples()));
        controls.add(&examples);
        root.add(&controls);
        root.add(&ui::paragraph(
            if offline {
                tr("Desktop commands stay on this device")
            } else {
                tr("Ollama   ·   127.0.0.1:11434   ·   Last 8 exchanges")
            },
            "caption",
        ));
        let scroll = crate::ui::scroller();
        scroll.set_widget_name("assistant-history");
        let log = ui::vbox(8);
        log.set_margin_end(8);
        let mut newest = None;
        if self.messages.borrow().is_empty() {
            log.set_valign(gtk::Align::Center);
            log.add(&ui::paragraph(
                if offline {
                    tr("What would you like to change?")
                } else {
                    tr("Ask a question or control Aster")
                },
                "chat-heading",
            ));
            log.add(&wrapped(tr("Try “Change my taskbar to a centered Dock” or open Actions. Aster shows what will change before you approve it."), "muted"));
            if !offline {
                log.add(&wrapped(tr("Other messages go to local Ollama with this chat and the built-in guide. Start with /aster to keep a request on the desktop."), "caption"));
            }
        }
        for row in self.messages.borrow().iter() {
            let human = row.role == "user";
            let heading = ui::hbox(8);
            heading.pack_start(
                &ui::label(
                    if human { tr("You") } else { tr("Assistant") },
                    if human { "accent" } else { "widget-title" },
                ),
                true,
                true,
                0,
            );
            log.add(&heading);
            if human {
                let message = wrapped(&row.content, "chat-text");
                message.set_selectable(true);
                log.add(&message);
            } else {
                let copy = ui::icon_button("edit-copy-symbolic", tr("Copy Reply as Markdown"));
                let (reply, source) =
                    crate::guidance::reply(&row.content, self.shell.upgrade().as_ref());
                copy.connect_clicked(move |button| {
                    button.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(&source);
                    button.set_tooltip_text(Some(tr("Copied")));
                    glib::timeout_add_local_once(std::time::Duration::from_secs(2),
                        glib::clone!(@weak button => move || button.set_tooltip_text(Some(tr("Copy Reply as Markdown")))));
                });
                heading.add(&copy);
                heading.set_widget_name("assistant-reply-heading");
                newest = Some(heading);
                log.add(&reply);
            }
        }
        scroll.add(&log);
        root.pack_start(&scroll, true, true, 0);
        if let Some(message) = &*self.warning.borrow() {
            root.add(&wrapped(message, "warning"));
        }
        let input = gtk::TextView::new();
        input.set_widget_name("assistant-prompt");
        ui::accessible_name(&input, tr("Message to Assistant"));
        input.set_wrap_mode(gtk::WrapMode::WordChar);
        input.set_accepts_tab(false);
        input.set_sensitive(!busy);
        let buffer = input.buffer().unwrap();
        buffer.set_text(&self.draft.borrow());
        let field = crate::ui::scroller();
        field.style_context().add_class("field");
        field.set_min_content_height(62);
        field.add(&input);
        root.add(&field);
        let foot = ui::hbox(6);
        let status = match (busy, available) {
            (true, true) => "Waiting for model…",
            (true, false) => "Checking Ollama…",
            _ => "Shift+Enter for a new line",
        };
        foot.pack_start(&ui::short(tr(status), "caption", 24), true, true, 0);
        let stage = ui::button(tr("Agent Task"), "secondary");
        stage.set_tooltip_text(Some(tr("Move this draft to Agent Center to choose a client and review it. No chat history is included.")));
        stage.set_widget_name("assistant-task");
        stage.set_sensitive(!busy);
        stage.connect_clicked(
            glib::clone!(@weak self as chat, @weak buffer =>move |b|if chat.active(b){chat.task(&buffer)}),
        );
        foot.add(&stage);
        let send = ui::button(
            if busy {
                tr("Stop")
            } else if offline || is_command(&self.draft.borrow()) {
                tr("Review")
            } else {
                tr("Send")
            },
            "primary",
        );
        send.set_widget_name("assistant-send");
        send.set_sensitive(busy || !self.draft.borrow().trim().is_empty());
        send.connect_clicked(glib::clone!(@weak self as chat=>move |button| {
            if !chat.active(button) {return;}
            if busy {chat.stop();} else {chat.submit();}
        }));
        buffer.connect_changed(glib::clone!(@weak self as chat,@weak send,@weak clear =>move |buf| {
            let draft=buf.text(&buf.start_iter(),&buf.end_iter(),true).unwrap_or_default().to_string();
            send.set_sensitive(!draft.trim().is_empty());
            // Keep "Send" distinct from a local review on the combined route.
            send.set_label(if offline || is_command(&draft) { tr("Review") } else { tr("Send") });
            clear.set_sensitive(!draft.is_empty() || !chat.messages.borrow().is_empty());
            chat.draft.replace(draft);
        }));
        input.connect_key_press_event(glib::clone!(@weak self as chat=> @default-return glib::Propagation::Proceed, move |input,event| {
            if matches!(event.keyval(),gdk::keys::constants::Return|gdk::keys::constants::KP_Enter)
              && !event.state().contains(gdk::ModifierType::SHIFT_MASK) {
                if chat.active(input) {chat.submit();}
                glib::Propagation::Stop
            }else{glib::Propagation::Proceed}
        }));
        foot.add(&send);
        root.add(&foot);
        root.show_all();
        // The panel can be built before it is attached to a toplevel.
        // Request focus after the overlay has been mapped in both modes.
        glib::idle_add_local_once(
            glib::clone!(@weak self as chat, @weak input, @weak send => move || {
                if !chat.shell.upgrade().is_some_and(|shell| shell.in_front(&send)) {
                    return;
                }
                if busy {
                    send.grab_focus();
                } else {
                    input.grab_focus();
                }
            }),
        );
        // Jump to the start of the most recent answer after GTK has laid
        // out the formatted text. Scrolling to the bottom skips the opening
        // paragraphs of long replies. Later resizes leave the reader in place.
        // A native Wayland window gets an initial unconstrained allocation
        // before its configured size. Measuring then loses the heading when
        // a long question reflows. Wait for the first actual draw, then set
        // the adjustment outside the paint callback. No resize polling.
        let first = Cell::new(true);
        log.connect_draw(
            glib::clone!(@weak scroll => @default-return glib::Propagation::Proceed, move |log,_| {
                if first.replace(false) {
                    let y = newest.as_ref().and_then(|head| head.translate_coordinates(log,0,0))
                        .map_or(0., |(_,y)| y as f64);
                    glib::idle_add_local_once(glib::clone!(@weak scroll => move || {
                        let adj = scroll.vadjustment();
                        adj.set_value(if busy {adj.upper()-adj.page_size()} else {y});
                    }));
                }
                glib::Propagation::Proceed
            }),
        );
    }
}

// Inserted examples, restored drafts and live edits must all show the same
// destination before a click, including after cancelling an action review.
fn is_command(draft: &str) -> bool {
    !matches!(crate::guidance::intent::parse(draft.trim()), Ok(None))
}

fn wrapped(text: &str, style: &str) -> gtk::Label {
    let line = ui::label(text, style);
    line.set_line_wrap(true);
    line.set_line_wrap_mode(pango::WrapMode::WordChar);
    line.set_max_width_chars(40);
    line
}

#[cfg(test)]
mod tests {
    use super::ollama::*;
    use serde_json::json;
    #[test]
    fn no_remote_aliases_or_control_characters() {
        let tags = json!({"models":[{"name":"dev"},{"name":"dev"},{"name":"model:cloud"},
            {"name":"alias","remote_model":"other"},{"name":"proxy","remote_host":"host"},{"name":"bad\nvalue"}]});
        assert_eq!(models(&tags).unwrap(), vec!["dev"]);
        assert!(models(&json!({})).is_err());
    }

    #[test]
    fn preserve_code_indentation_and_replace_nul_for_gtk() {
        let input = json!({"done":true,"message":{"content":"\n    let n = 3;\n    // \0\n"}});
        assert_eq!(answer(&input).unwrap(), "    let n = 3;\n    // �");
    }

    #[test]
    fn conversation_uses_only_explicit_text_and_renders_as_text() {
        let q = question(
            crate::guidance::Guide::default().system(),
            "local",
            ContextWindow::default(),
            &[Message::user("first"), Message::reply("second")],
            "a \"line\"\n{title}",
        );
        assert_eq!(q["messages"][3]["content"], "a \"line\"\n{title}");
        assert_eq!(q["messages"].as_array().unwrap().len(), 4);
        assert_eq!(q["messages"][0]["role"], "system");
        assert!(q["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains(ContextWindow::default().guide()));
        assert!(!q["stream"].as_bool().unwrap());
        assert_eq!(q["truncate"], false);
        assert_eq!(q["shift"], false);
        assert_eq!(q["options"]["num_ctx"], 8192);
        assert_eq!(
            answer(&json!({"done":true,"message":{"content":"<b>plain text</b>"}})).unwrap(),
            "<b>plain text</b>"
        );
        assert!(answer(&json!({"message":{}})).is_err());
    }
}
