//! The taskbar consumes private, filename-free, numeric summaries only.
//! Lumen and native browser hosts never cause the desktop to start.
use super::*;
use crate::{downloads, lumen, panel::TransferStatus, session::peers::peer};
use std::{collections::HashMap, time::Instant};

type Summary = (u32, u32, u32, u32, u64, u64);
type Key = (String, bool);
const EXPIRY: Duration = Duration::from_secs(9);
const MAX_PEERS: usize = 16;

struct Active {
    last: Instant,
    data: Summary,
}

fn aggregate(sources: &HashMap<Key, Active>) -> TransferStatus {
    let mut status = TransferStatus::default();
    let mut known = true;
    let mut files = false;
    let (mut done, mut total) = (0u128, 0u128);
    for ((_, browser), source) in sources {
        let (running, queued, paused, waiting, received, size) = source.data;
        status.count += [running, queued, paused, waiting]
            .into_iter()
            .map(u64::from)
            .sum::<u64>();
        status.paused += u64::from(paused);
        status.waiting += u64::from(waiting);
        files |= !*browser;
        if running != 0 || paused != 0 || queued != 0 {
            known &= size != 0;
            done += u128::from(received.min(size));
            total += u128::from(size);
        }
    }
    if known && total > 0 {
        status.percent = Some((done * 100 / total) as u8);
    }
    status.browser_only = status.count > 0 && !files;
    status
}

#[derive(Copy, Clone)]
enum Event {
    State(Summary),
    Finished(bool),
}

struct Hub {
    shell: Weak<Shell>,
    active: RefCell<HashMap<Key, Active>>,
    pending: RefCell<HashMap<Key, Vec<Event>>>,
    watching: Cell<bool>,
}

impl Hub {
    fn refresh(self: &Rc<Self>) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let status = aggregate(&self.active.borrow());
        shell.taskbar().transfer_progress(status);
        if status.count > 0 && !self.watching.replace(true) {
            // Paused jobs send a heartbeat too. A crashed process cannot
            // strand a stale status button. No periodic timer when idle.
            let weak = Rc::downgrade(self);
            glib::timeout_add_local(Duration::from_secs(3), move || {
                let Some(hub) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let mut active = hub.active.borrow_mut();
                let before = active.len();
                active.retain(|(_, browser), state| {
                    state.last.elapsed() < EXPIRY && (!browser || downloads::enabled())
                });
                let changed = active.len() != before;
                let empty = active.is_empty();
                drop(active);
                if changed {
                    hub.refresh();
                }
                if empty {
                    hub.watching.set(false);
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
    }

    fn apply(self: &Rc<Self>, key: Key, event: Event) {
        match event {
            Event::State(data) => {
                let empty = data.0 | data.1 | data.2 | data.3 == 0;
                if empty {
                    self.active.borrow_mut().remove(&key);
                } else {
                    self.active.borrow_mut().insert(
                        key,
                        Active {
                            last: Instant::now(),
                            data,
                        },
                    );
                }
                self.refresh();
            }
            Event::Finished(ok) => {
                if let Some(shell) = self.shell.upgrade() {
                    shell.notifications.transfer(ok);
                }
            }
        }
    }

    fn signal(
        self: &Rc<Self>,
        bus: &gio::DBusConnection,
        sender: &str,
        browser: bool,
        event: Event,
    ) {
        if !sender.starts_with(':') {
            return;
        }
        let key = (sender.to_owned(), browser);
        // Unique names are never reused on this bus. Authenticate on the
        // first event and expire trust when the active job group ends.
        if self.active.borrow().contains_key(&key) {
            self.apply(key, event);
            return;
        }
        let mut pending = self.pending.borrow_mut();
        if let Some(queue) = pending.get_mut(&key) {
            if queue.len() < 32 {
                queue.push(event);
            }
            return;
        }
        if pending.len() + self.active.borrow().len() >= MAX_PEERS {
            return;
        }
        pending.insert(key.clone(), vec![event]);
        let bus = bus.clone();
        let hub = self.clone();
        glib::spawn_future_local(async move {
            let source = if browser {
                key.0.as_str()
            } else {
                lumen::APP_ID
            };
            let genuine = peer(&bus, source).await.as_ref() == Some(&key.0)
                && (!browser || downloads::enabled());
            let backlog = hub.pending.borrow_mut().remove(&key).unwrap_or_default();
            if genuine {
                for event in backlog {
                    hub.apply(key.clone(), event);
                }
            }
        });
    }
}

impl Shell {
    pub(crate) fn watch_transfers(self: &Rc<Self>, app: &gtk::Application) {
        let Some(bus) = app.dbus_connection() else {
            return;
        };
        let hub = Rc::new(Hub {
            shell: Rc::downgrade(self),
            active: RefCell::default(),
            pending: RefCell::default(),
            watching: Cell::new(false),
        });
        let mut hooks = vec![];
        for (browser, path, interface) in [
            (false, lumen::APP_PATH, lumen::APP_ID),
            (true, downloads::PATH, downloads::IFACE),
        ] {
            let hub = hub.clone();
            // All reports are directed explicitly to this shell. A
            // broadcast match rule on a shared session bus is unnecessary.
            hooks.push(bus.signal_subscribe(
                None,
                Some(interface),
                None,
                Some(path),
                None,
                gio::DBusSignalFlags::NO_MATCH_RULE,
                move |bus, sender, _, _, method, args| {
                    let event = match method {
                        "TransfersChanged" => args.get::<Summary>().map(Event::State),
                        "TransferFinished" if !browser => {
                            args.get::<(bool,)>().map(|(ok,)| Event::Finished(ok))
                        }
                        _ => None,
                    };
                    if let Some(event) = event {
                        hub.signal(bus, sender, browser, event);
                    }
                },
            ));
        }
        let hooks = RefCell::new(hooks);
        self.window.connect_destroy(move |_| {
            for hook in hooks.take() {
                bus.signal_unsubscribe(hook);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_double_counting_or_invented_percentages() {
        let mut map = HashMap::new();
        assert_eq!(aggregate(&map), TransferStatus::default());
        let add = |data| Active {
            last: Instant::now(),
            data,
        };
        map.insert((":2".into(), true), add((2, 0, 1, 1, 100, 200)));
        assert_eq!(
            aggregate(&map),
            TransferStatus {
                count: 4,
                paused: 1,
                waiting: 1,
                percent: Some(50),
                browser_only: true
            }
        );
        let local = (":3".into(), false);
        map.insert(local.clone(), add((0, 1, 0, 0, 0, 0)));
        assert_eq!(aggregate(&map).percent, None);
        assert!(!aggregate(&map).browser_only);
        map.insert(local.clone(), add((1, 0, 0, 0, 50, 400)));
        assert_eq!(aggregate(&map).percent, Some(25));
        map.insert(local, add((1, 0, 0, 0, u64::MAX, u64::MAX)));
        assert_eq!(aggregate(&map).percent, Some(99));
    }
}
