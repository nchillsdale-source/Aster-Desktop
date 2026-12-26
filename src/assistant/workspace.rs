//! A request holds a weak reference to its own Chat. Switching projects
//! cannot make the new project's view the recipient of an earlier reply.
use super::{Assistant, Chat, Message};
use crate::{config, workspaces::Project};
use std::rc::Rc;

type Transcript = Vec<(String, String)>;

impl Assistant {
    pub fn select(&self, project: &Project) {
        self.current.set(project.id);
        self.remember.set(project.access.keep_results);
    }

    pub fn configure(&self, project: &Project) {
        super::monitor::permission(project.id, project.access.local_ai);
        if let Some(chat) = self.chats.borrow().get(&project.id) {
            if !project.access.local_ai {
                chat.models.borrow_mut().clear();
                chat.warning.take();
            }
            if !project.access.local_ai && chat.request.borrow().is_some() {
                chat.stop();
            }
            if chat.remember.replace(project.access.keep_results) != project.access.keep_results
                && project.access.keep_results
            {
                chat.save_history();
            }
        }
    }

    pub fn busy(&self, id: u64) -> bool {
        self.chats
            .borrow()
            .get(&id)
            .is_some_and(|c| c.request.borrow().is_some())
    }

    pub fn forget(&self, id: u64) {
        super::monitor::permission(id, false);
        self.chats.borrow_mut().remove(&id);
    }

    pub(super) fn chat(&self) -> Rc<Chat> {
        let id = self.current.get();
        let mut chats = self.chats.borrow_mut();
        chats
            .entry(id)
            .or_insert_with(|| {
                // Chat owns cancellation on Drop, so finish initialization
                // before wrapping it in Rc rather than moving its fields out.
                let mut state = Chat::default();
                state.shell = self.shell.clone();
                state.workspace = id;
                let chat = Rc::new(state);
                chat.remember.set(self.remember.get());
                let model = config::load_for::<String>(id, "assistant-model");
                if !model.contains(char::is_control) {
                    chat.selected.replace(model);
                }
                if self.remember.get() {
                    let history: Transcript = config::load_for(id, "assistant-history");
                    // Reconstruct the roles ourselves. A saved JSON string must
                    // never supply a system message or a new instruction channel.
                    let mut messages = chat.messages.borrow_mut();
                    for (question, answer) in history.iter().skip(history.len().saturating_sub(8)) {
                        if question.len() <= 32768
                            && !question.contains('\0')
                            && !answer.contains('\0')
                        {
                            messages.push(Message::user(question));
                            messages.push(Message::reply(answer));
                        }
                    }
                }
                chat
            })
            .clone()
    }
}

impl Chat {
    /// If clearing a saved conversation fails, keep it visible and let the
    /// user retry. A clear-looking panel must not hide a surviving disk copy.
    pub(super) fn clear_history(&self) {
        if self.remember.get()
            && config::save_for(self.workspace, "assistant-history", &Transcript::new()).is_err()
        {
            self.warning.replace(Some(
                "Could not clear saved chat. Check profile storage and try again.".into(),
            ));
            return;
        }
        self.draft.take();
        self.messages.borrow_mut().clear();
        self.warning.take();
    }

    pub(super) fn save_history(&self) {
        if !self.remember.get() {
            return;
        }
        let messages = self.messages.borrow();
        let pairs: Vec<_> = messages
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (&pair[0].content, &pair[1].content))
            .collect();
        if config::save_for(self.workspace, "assistant-history", &pairs).is_err() {
            self.warning.replace(Some(
                "Could not save this conversation. It is still available in this session.".into(),
            ));
        }
    }
}
