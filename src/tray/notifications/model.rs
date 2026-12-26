//! Bounded, session-only notification history. A row can outlive its
//! protocol ID. This lets someone read an expired banner without allowing
//! a second NotificationClosed signal or an update to an expired ID.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const LIMIT: usize = 32;

pub(super) struct Notice {
    pub app: String,
    pub heading: String,
    pub body: String,
    pub transient: bool,
    pub urgency: u8,
    pub requested: i32,
}

pub(super) struct Entry {
    pub id: u32,
    /// Replacing a notification keeps its public ID but publishes new text.
    /// Views use this serial to keep unrelated rows and selections intact.
    pub version: u64,
    pub sender: String,
    pub notice: Notice,
    /// Format when viewed so an existing notification changes along
    /// with the taskbar clock. This history lives only in memory.
    pub received: Option<glib::DateTime>,
    pub unread: bool,
    pub active: bool,
    pub expires: Option<Instant>,
}

#[derive(Clone, Copy)]
pub(super) enum Reason {
    Expired = 1,
    Dismissed = 2,
    Withdrawn = 3,
    Capacity = 4,
}

pub(super) struct Closed {
    pub id: u32,
    pub sender: String,
    pub reason: Reason,
}

impl Entry {
    fn close(&mut self, reason: Reason) -> Option<Closed> {
        if !self.active {
            return None;
        }
        self.active = false;
        self.expires = None;
        Some(Closed {
            id: self.id,
            sender: self.sender.clone(),
            reason,
        })
    }

    pub fn banner(&self) -> (String, String, u32) {
        let caption = format!("{}  ·  {}", self.notice.app, self.notice.heading);
        // A persistent notification remains live in the center. Its banner
        // is temporary so an application cannot permanently cover the shell.
        let ttl = self.expires.map_or(8000, |t| {
            t.saturating_duration_since(Instant::now())
                .as_millis()
                .clamp(1, 8000) as u32
        });
        (caption, self.notice.body.clone(), ttl)
    }
}

impl Notice {
    fn deadline(&self, now: Instant) -> Option<Instant> {
        if self.requested == 0 || self.urgency == 2 {
            return None;
        }
        let ms = match self.requested {
            n if n > 0 => n as u64,
            _ if self.urgency == 0 => 3500,
            _ => 6000,
        };
        Some(now + Duration::from_millis(ms))
    }
}

#[derive(Default)]
pub(super) struct Inbox {
    pub entries: VecDeque<Entry>,
    pub revision: u64,
    counter: u32,
}

impl Inbox {
    pub fn unread(&self) -> usize {
        self.entries.iter().filter(|e| e.unread).count()
    }

    pub fn seen(&mut self) {
        for entry in &mut self.entries {
            entry.unread = false;
        }
    }

    /// Keep the sender's unique bus name, never its self-reported app
    /// name, as the authority to update or withdraw an active ID.
    fn position(&self, sender: &str, id: u32) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.active && e.id == id && e.sender == sender)
    }

    pub fn receive(
        &mut self,
        sender: &str,
        replacement: u32,
        notice: Notice,
        unread: bool,
        now: Instant,
    ) -> Option<(u32, Option<Closed>)> {
        let id = if replacement != 0 {
            let slot = self.position(sender, replacement)?;
            self.entries.remove(slot);
            replacement
        } else {
            loop {
                self.counter = self.counter.wrapping_add(1).max(1);
                if !self.entries.iter().any(|e| e.id == self.counter) {
                    break self.counter;
                }
            }
        };
        let evicted = if self.entries.len() == LIMIT {
            // Reclaim an expired entry before retiring a live one.
            let slot = self
                .entries
                .iter()
                .rposition(|item| !item.active)
                .unwrap_or(LIMIT - 1);
            self.entries
                .remove(slot)
                .and_then(|mut item| item.close(Reason::Capacity))
        } else {
            None
        };
        self.revision = self.revision.wrapping_add(1);
        self.entries.push_front(Entry {
            id,
            version: self.revision,
            sender: sender.into(),
            expires: notice.deadline(now),
            notice,
            received: glib::DateTime::now_local().ok(),
            active: true,
            unread,
        });
        Some((id, evicted))
    }

    pub fn withdraw(&mut self, sender: &str, id: u32) -> Option<Closed> {
        let slot = self.position(sender, id)?;
        self.revision = self.revision.wrapping_add(1);
        self.entries.remove(slot)?.close(Reason::Withdrawn)
    }

    pub fn dismiss(&mut self, id: Option<u32>) -> Vec<Closed> {
        self.revision = self.revision.wrapping_add(1);
        let mut signals = vec![];
        self.entries.retain_mut(|entry| {
            if id.is_some_and(|id| entry.id != id) {
                return true;
            }
            signals.extend(entry.close(Reason::Dismissed));
            false
        });
        signals
    }

    pub fn expire(&mut self, now: Instant) -> Vec<Closed> {
        let before = self.entries.len();
        let mut signals = vec![];
        self.entries.retain_mut(|entry| {
            if entry.expires.is_some_and(|when| when <= now) {
                signals.extend(entry.close(Reason::Expired));
                !entry.notice.transient
            } else {
                true
            }
        });
        if before != self.entries.len() {
            self.revision = self.revision.wrapping_add(1);
        }
        signals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(timeout: i32) -> Notice {
        Notice {
            app: "My app".into(),
            heading: "Update".into(),
            body: String::new(),
            transient: false,
            urgency: 1,
            requested: timeout,
        }
    }

    #[test]
    fn replacement_changes_the_deadline_without_changing_owner_or_emitting_close() {
        let mut inbox = Inbox::default();
        let now = Instant::now();
        let (id, _) = inbox.receive(":1.8", 0, message(10), true, now).unwrap();
        assert_ne!(id, 0);
        assert!(inbox.receive(":1.9", id, message(0), true, now).is_none());
        assert!(inbox.withdraw(":1.9", id).is_none());
        let (updated, signal) = inbox.receive(":1.8", id, message(0), true, now).unwrap();
        assert_eq!(updated, id);
        assert!(signal.is_none());
        assert!(inbox.expire(now + Duration::from_secs(1)).is_empty());
        assert_eq!(inbox.unread(), 1);
        inbox.seen();
        assert_eq!(inbox.unread(), 0);
        assert!(matches!(
            inbox.withdraw(":1.8", id).unwrap().reason,
            Reason::Withdrawn
        ));
        assert!(inbox.withdraw(":1.8", id).is_none());
        assert!(inbox.entries.is_empty());
    }

    #[test]
    fn transient_expiry_and_retained_history_never_double_report_closure() {
        let now = Instant::now();
        let mut inbox = Inbox::default();
        let mut transient = message(15);
        transient.transient = true;
        let mut urgent = message(-1);
        urgent.urgency = 2;
        let (expired, _) = inbox.receive(":1.1", 0, message(-1), true, now).unwrap();
        inbox.receive(":1.1", 0, transient, true, now).unwrap();
        inbox.receive(":1.1", 0, urgent, true, now).unwrap();
        let closed = inbox.expire(now + Duration::from_secs(20));
        assert_eq!(closed.len(), 2);
        assert!(closed
            .iter()
            .all(|signal| matches!(signal.reason, Reason::Expired)));
        assert_eq!(inbox.entries.len(), 2);
        assert!(inbox.withdraw(":1.1", expired).is_none());
        assert!(inbox.dismiss(Some(expired)).is_empty());
        let closed = inbox.dismiss(None);
        assert_eq!(closed.len(), 1);
        assert!(matches!(closed[0].reason, Reason::Dismissed));
    }

    #[test]
    fn bounded_ids_skip_zero_and_surviving_records_on_wrap() {
        let now = Instant::now();
        let mut inbox = Inbox::default();
        for i in 1..=LIMIT {
            let (id, eviction) = inbox.receive(":1.1", 0, message(0), true, now).unwrap();
            assert!(eviction.is_none());
            assert_eq!(id, i as u32);
        }
        inbox.counter = u32::MAX;
        let (id, eviction) = inbox.receive(":1.1", 0, message(0), true, now).unwrap();
        assert_eq!(id, LIMIT as u32 + 1);
        let eviction = eviction.unwrap();
        assert_eq!(eviction.id, 1);
        assert!(matches!(eviction.reason, Reason::Capacity));
        assert_eq!(inbox.unread(), LIMIT);
        assert_eq!(inbox.dismiss(None).len(), LIMIT);
    }
}
