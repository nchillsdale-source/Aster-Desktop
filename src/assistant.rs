//! Optional assistant sidebar. The shell has no background model process and
//! the client never receives a reference to a file, terminal, note or clip.
//! Drafts stay in memory. Saved conversations are an explicit per-workspace
//! preference. Only the display formatter and local transport are shared with
//! the Agent Center, never the sidebar's context or conversation.
pub(crate) mod markdown;
pub(crate) mod ollama;
mod resize;
mod workspace;

use crate::ui;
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
    size: Cell<resize::Size>,
    expand: glib::WeakRef<gtk::Button>,
    models: RefCell<Vec<String>>,
    selected: RefCell<String>,
    messages: RefCell<Vec<Message>>,
    draft: RefCell<String>,
    request: RefCell<Option<gio::Subprocess>>,
    sequence: Cell<u64>,
    warning: RefCell<Option<String>>,
    view: glib::WeakRef<gtk::Box>,
    close: RefCell<Option<Rc<dyn Fn()>>>,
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

    pub fn panel(&self, close: Rc<dyn Fn()>) -> gtk::Widget {
        let root = ui::vbox(13);
        root.set_width_request(356);
        root.style_context().add_class("assistant");
        let chat = self.chat();
        chat.view.set(Some(&root));
        chat.close.replace(Some(close));
        if chat.request.borrow().is_none() && chat.models.borrow().is_empty() {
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
    fn discover(self: &Rc<Self>) {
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
                            "No local models found. Add a model in Ollama, then refresh.".into(),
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
        if self.request.borrow().is_some() || self.models.borrow().is_empty() {
            return;
        }
        let prompt = self.draft.borrow().trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        if prompt.len() > 32768 {
            self.warning
                .replace(Some("Shorten the message to 32 KiB or less.".into()));
            self.render();
            return;
        }
        self.warning.take();
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let project = shell.project();
        if project.id != self.workspace || !project.access.local_ai {
            return;
        }
        let guide = crate::guidance::Guide::new(&project, shell.nested);
        let body = ollama::question(
            guide.system(),
            &self.selected.borrow(),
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
            match result.and_then(|value| ollama::answer(&value)) {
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
        let head = ui::hbox(8);
        head.pack_start(&ui::label("Assistant", "title"), true, true, 0);
        let clear = ui::icon_button("edit-clear-all-symbolic", "Clear this chat");
        clear.set_sensitive(
            !busy && (!self.messages.borrow().is_empty() || !self.draft.borrow().is_empty()),
        );
        clear.connect_clicked(glib::clone!(@weak self as chat=>move |_| {
            chat.draft.take();
            chat.messages.borrow_mut().clear();
            chat.warning.take();
            chat.save_history();
            chat.render();
        }));
        let guide = ui::icon_button("help-browser-symbolic", "Aster guide · F1");
        guide.connect_clicked(glib::clone!(@weak self as chat=>move |_| if let Some(shell)=chat.shell.upgrade(){shell.show(crate::shell::Page::Guide(false))}));
        head.add(&guide);
        head.add(&clear);
        head.add(&self.expand_button());
        let close = ui::icon_button("window-close-symbolic", "Close assistant");
        close.connect_clicked(glib::clone!(@weak self as chat=>move |_| {
            let close=chat.close.borrow().clone();
            if let Some(close)=close{close();}
        }));
        head.add(&close);
        root.add(&head);
        let controls = ui::hbox(4);
        let selector = gtk::ComboBoxText::new();
        // An unusually long model tag must not set a minimum sidebar width.
        for cell in selector.cells() {
            if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::Middle);
                text.set_max_width_chars(32);
            }
        }
        for name in self.models.borrow().iter() {
            selector.append(Some(name), name);
        }
        if available {
            selector.set_active_id(Some(&self.selected.borrow()));
        } else {
            selector.append_text(if busy {
                "Finding local models…"
            } else {
                "No models available"
            });
            selector.set_active(Some(0));
        }
        selector.set_sensitive(!busy && available);
        selector.connect_changed(glib::clone!(@weak self as chat=>move |list| {
            if let Some(name)=list.active_id(){
                chat.selected.replace(name.to_string());
                if crate::config::save_for(chat.workspace,"assistant-model",name.as_str()).is_err() {
                    chat.warning.replace(Some("Could not remember this model.".into()));
                }
            }
        }));
        controls.pack_start(&selector, true, true, 0);
        let refresh = ui::icon_button("view-refresh-symbolic", "Refresh local models");
        refresh.set_sensitive(!busy);
        refresh.connect_clicked(glib::clone!(@weak self as chat=>move |_|chat.discover()));
        controls.add(&refresh);
        root.add(&controls);
        root.add(&ui::label(
            "Ollama   ·   127.0.0.1:11434   ·   Last 8 exchanges",
            "caption",
        ));
        let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_widget_name("assistant-history");
        let log = ui::vbox(8);
        log.set_margin_end(8);
        let mut newest = None;
        if self.messages.borrow().is_empty() {
            log.set_valign(gtk::Align::Center);
            log.add(&ui::label("Ask a development question", "chat-heading"));
            log.add(&wrapped("The built-in Aster guide and this chat go to local Ollama. Private files, notes and terminal output stay out. You choose whether to use a suggested control.","muted"));
        }
        for row in self.messages.borrow().iter() {
            let human = row.role == "user";
            let heading = ui::hbox(8);
            heading.pack_start(
                &ui::label(
                    if human { "You" } else { "Assistant" },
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
                let copy = ui::icon_button("edit-copy-symbolic", "Copy reply as Markdown");
                let source = crate::guidance::visible_text(&row.content).to_owned();
                copy.connect_clicked(move |button| {
                    button.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(&source);
                    button.set_tooltip_text(Some("Copied"));
                    glib::timeout_add_local_once(std::time::Duration::from_secs(2),
                        glib::clone!(@weak button => move || button.set_tooltip_text(Some("Copy reply as Markdown"))));
                });
                heading.add(&copy);
                heading.set_widget_name("assistant-reply-heading");
                newest = Some(heading);
                log.add(&crate::guidance::reply(
                    &row.content,
                    self.shell.upgrade().as_ref(),
                ));
            }
        }
        scroll.add(&log);
        root.pack_start(&scroll, true, true, 0);
        if let Some(message) = &*self.warning.borrow() {
            root.add(&wrapped(message, "warning"));
        }
        let input = gtk::TextView::new();
        input.set_widget_name("assistant-prompt");
        input.set_wrap_mode(gtk::WrapMode::WordChar);
        input.set_accepts_tab(false);
        input.set_sensitive(!busy);
        let buffer = input.buffer().unwrap();
        buffer.set_text(&self.draft.borrow());
        let field = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        field.style_context().add_class("field");
        field.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        field.set_min_content_height(62);
        field.add(&input);
        root.add(&field);
        let foot = ui::hbox(6);
        let status = match (busy, available) {
            (true, true) => "Waiting for model…",
            (true, false) => "Checking Ollama…",
            _ => "Enter to send · Shift+Enter for a new line",
        };
        foot.pack_start(&ui::label(status, "caption"), true, true, 0);
        let send = ui::button(if busy { "Stop" } else { "Send" }, "primary");
        send.set_sensitive(busy || (available && !self.draft.borrow().trim().is_empty()));
        send.connect_clicked(glib::clone!(@weak self as chat=>move |_| {
            if busy {chat.stop();} else {chat.submit();}
        }));
        buffer.connect_changed(glib::clone!(@weak self as chat,@weak send,@weak clear =>move |buf| {
            let draft=buf.text(&buf.start_iter(),&buf.end_iter(),true).unwrap_or_default().to_string();
            send.set_sensitive(available && !draft.trim().is_empty());
            clear.set_sensitive(!draft.is_empty() || !chat.messages.borrow().is_empty());
            chat.draft.replace(draft);
        }));
        input.connect_key_press_event(glib::clone!(@weak self as chat=> @default-return glib::Propagation::Proceed, move |_,event| {
            if matches!(event.keyval(),gdk::keys::constants::Return|gdk::keys::constants::KP_Enter)
              && !event.state().contains(gdk::ModifierType::SHIFT_MASK) {
                chat.submit();
                glib::Propagation::Stop
            }else{glib::Propagation::Proceed}
        }));
        foot.add(&send);
        root.add(&foot);
        root.show_all();
        // The panel can be built before it is attached to a toplevel.
        // Request focus after the overlay has been mapped in both modes.
        glib::idle_add_local_once(glib::clone!(@weak input, @weak send => move || {
            if busy {
                send.grab_focus();
            } else {
                input.grab_focus();
            }
        }));
        // Jump to the start of the most recent answer after GTK has laid
        // out the formatted text. Scrolling to the bottom skips the opening
        // paragraphs of long replies. Later resizes leave the reader in place.
        let first = Cell::new(true);
        log.connect_size_allocate(glib::clone!(@weak scroll => move |log,allocation| {
            if allocation.height() <= 1 || !first.replace(false) {return;}
            let y = newest.as_ref().and_then(|head| head.translate_coordinates(log,0,0))
                .map_or(0., |(_,y)| y as f64);
            glib::idle_add_local_once(glib::clone!(@weak scroll => move || {
                let adj = scroll.vadjustment();
                adj.set_value(if busy {adj.upper()-adj.page_size()} else {y});
            }));
        }));
    }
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
        let input = json!({"message":{"content":"\n    let n = 3;\n    // \0\n"}});
        assert_eq!(answer(&input).unwrap(), "    let n = 3;\n    // �");
    }

    #[test]
    fn conversation_uses_only_explicit_text_and_renders_as_text() {
        let q = question(
            crate::guidance::Guide::default().system(),
            "local",
            &[Message::user("first"), Message::reply("second")],
            "a \"line\"\n{title}",
        );
        assert_eq!(q["messages"][3]["content"], "a \"line\"\n{title}");
        assert_eq!(q["messages"].as_array().unwrap().len(), 4);
        assert_eq!(q["messages"][0]["role"], "system");
        assert!(q["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains(include_str!("../docs/aster-guide.md")));
        assert!(!q["stream"].as_bool().unwrap());
        assert_eq!(
            answer(&json!({"message":{"content":"<b>plain text</b>"}})).unwrap(),
            "<b>plain text</b>"
        );
        assert!(answer(&json!({"message":{}})).is_err());
    }
}
