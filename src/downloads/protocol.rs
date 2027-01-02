//! The extension sends an allowlisted summary, never a URI, file path or
//! browser history record. Treat even these labels and sizes as untrusted.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(super) const MAX_FRAME: usize = 128 * 1024;
const MAX_ROWS: usize = 64;
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum State {
    Running,
    Paused,
    Interrupted,
    Stopped,
    Review,
    Completed,
    Missing,
}

impl State {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Running => "Downloading",
            Self::Paused => "Paused",
            Self::Interrupted => "Interrupted",
            Self::Stopped => "Stopped",
            Self::Review => "Check in browser",
            Self::Completed => "Completed",
            Self::Missing => "File no longer available",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub id: u32,
    pub token: String,
    pub name: String,
    pub state: State,
    pub resumable: bool,
    pub received: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    pub items: Vec<Record>,
    pub more: bool,
    pub unavailable: bool,
}

pub(super) fn uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

impl Snapshot {
    pub(super) fn valid(&self) -> bool {
        let mut ids = HashSet::new();
        let mut tokens = HashSet::new();
        self.items.len() <= MAX_ROWS
            && (!self.unavailable || self.items.is_empty())
            && self.items.iter().all(|row| {
                ids.insert(row.id)
                    && uuid(&row.token)
                    && tokens.insert(&row.token)
                    && !row.name.trim().is_empty()
                    && !matches!(row.name.as_str(), "." | "..")
                    && !row.name.contains(['/', '\\'])
                    && row.name.chars().count() <= 256
                    && !row.name.chars().any(crate::text::invisible)
                    && row.total <= MAX_SAFE_INTEGER
                    && row.received <= MAX_SAFE_INTEGER
            })
    }

    pub(super) fn accepts(&self, request: &Request) -> bool {
        self.items.iter().any(|item| {
            item.id == request.id
                && item.token == request.token
                && item.state == request.state
                && item.allows(request.action)
        })
    }

    pub(super) fn summary(&self) -> (u32, u32, u32, u32, u64, u64) {
        let mut active = 0;
        let mut paused = 0;
        let mut attention = 0;
        let mut done = 0;
        let mut total = Some(0);
        for item in &self.items {
            match item.state {
                State::Running => active += 1,
                State::Paused => paused += 1,
                State::Interrupted | State::Review => {
                    attention += 1;
                    continue;
                }
                _ => continue,
            }
            done += item.received;
            total = total.filter(|_| item.total > 0).map(|n| n + item.total);
        }
        (
            active,
            0,
            paused,
            attention,
            done,
            total.unwrap_or_default(),
        )
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Message {
    Snapshot { items: Vec<Record>, more: bool },
    Unavailable {},
    Ack { serial: u32, ok: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Action {
    Pause,
    Resume,
    Cancel,
    Show,
    Dismiss,
}

impl Action {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Pause => "Pause",
            Self::Resume => "Resume",
            Self::Cancel => "Cancel download",
            Self::Show => "Show in folder",
            Self::Dismiss => "Dismiss",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    pub action: Action,
    pub id: u32,
    pub token: String,
    pub state: State,
}

impl Record {
    pub(super) fn allows(&self, action: Action) -> bool {
        match action {
            Action::Pause => self.state == State::Running,
            Action::Resume => {
                self.resumable && matches!(self.state, State::Paused | State::Interrupted)
            }
            Action::Cancel => matches!(self.state, State::Running | State::Paused),
            Action::Show => self.state == State::Completed,
            Action::Dismiss => matches!(
                self.state,
                State::Completed | State::Stopped | State::Missing | State::Interrupted
            ),
        }
    }

    pub(super) fn request(&self, action: Action) -> Request {
        Request {
            action,
            id: self.id,
            token: self.token.clone(),
            state: self.state,
        }
    }
}

#[cfg(test)]
pub(super) fn fixture() -> Record {
    Record {
        id: 7,
        token: "20270102-0000-4000-8000-000000000001".into(),
        name: "Aster 2027.pdf".into(),
        state: State::Running,
        resumable: false,
        received: 30,
        total: 100,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(item: Record) -> Snapshot {
        Snapshot {
            items: vec![item],
            ..Default::default()
        }
    }

    #[test]
    fn only_current_public_controls_can_be_dispatched() {
        let mut item = fixture();
        let pause = item.request(Action::Pause);
        assert!(one(item.clone()).accepts(&pause));
        assert!(!item.allows(Action::Resume));
        assert!(!item.allows(Action::Show));
        item.state = State::Paused;
        assert!(!one(item.clone()).accepts(&pause));
        assert!(!item.allows(Action::Resume));
        item.resumable = true;
        assert!(item.allows(Action::Resume));
        item.state = State::Running;
        item.token = glib::uuid_string_random().to_string();
        assert!(!one(item.clone()).accepts(&pause));
        item.state = State::Review;
        assert!(![
            Action::Pause,
            Action::Resume,
            Action::Show,
            Action::Cancel,
            Action::Dismiss
        ]
        .into_iter()
        .any(|act| item.allows(act)));
        item.state = State::Missing;
        assert!(!item.allows(Action::Show));
        item.state = State::Completed;
        assert!(item.allows(Action::Show));
        assert!(item.allows(Action::Dismiss));
        assert!(!item.allows(Action::Cancel));
    }

    #[test]
    fn reject_extra_fields_duplicate_handles_and_unsafe_labels() {
        let mut row = serde_json::to_value(fixture()).unwrap();
        row["url"] = "https://invalid.example/".into();
        assert!(serde_json::from_value::<Record>(row).is_err());
        assert!(serde_json::from_str::<Message>(r#"{"type":"unavailable","data":1}"#).is_err());
        for name in ["..", "", "x/y", "c:\\file", "abc\u{202e}fdp", ".\nfile"] {
            assert!(!one(Record {
                name: name.into(),
                ..fixture()
            })
            .valid());
        }
        let mut s = one(fixture());
        assert!(s.valid());
        assert_eq!(s.summary(), (1, 0, 0, 0, 30, 100));
        s.items.push(fixture());
        assert!(!s.valid());
        s.items[1].id += 1;
        assert!(!s.valid());
        s.items[1].token = glib::uuid_string_random().to_string();
        s.items[1].total = 0;
        s.items[1].state = State::Paused;
        assert!(s.valid());
        assert_eq!(s.summary(), (1, 0, 1, 0, 60, 0));
        s.items[1].received = u64::MAX;
        assert!(!s.valid());
    }
}
