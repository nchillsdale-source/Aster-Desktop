//! Plain worker data. GTK never receives protocol tuples, service errors,
//! arbitrary command lines or credentials. A row carries a typed operation
//! against its original target, never a mutable index into a list of names.
use super::{audio, bluetooth, network, power};
use gio::prelude::*;
use std::{
    io,
    os::fd::{AsRawFd, BorrowedFd},
    time::{Duration, Instant},
};

pub(super) type Result<T> = std::result::Result<T, &'static str>;
pub(super) const STALE: &str = "This device changed. Review its current settings and try again.";
pub(super) const TIMEOUT: &str = "The service did not finish in time. Refresh to check the device.";
pub(super) const DENIED: &str =
    "Permission denied. Check your desktop’s authorization prompt or hardware switch.";

#[derive(Clone, Copy)]
pub(super) enum Screen {
    Network,
    Bluetooth,
    Audio,
    Power,
}

#[derive(Clone, Default)]
pub(super) struct Session {
    // Scanning one adapter must never expose cached nearby names from
    // another. Each page remembers only the last successful scan target.
    // Hide, a refused scan or unmapping the page clears this choice.
    pub scanned: Option<super::bus::Path>,
    #[cfg(test)]
    pub fixture: std::sync::Arc<std::sync::Mutex<super::fixture::Rig>>,
}

pub(super) struct Job {
    pub cancel: gio::Cancellable,
    pub session: Session,
    pub deadline: Instant,
    // The GTK language is thread-local. Carry only the display choice
    // across the worker boundary, keeping protocol values unchanged.
    spanish: bool,
}

impl Job {
    pub fn new(cancel: gio::Cancellable, session: Session) -> Self {
        Self {
            cancel,
            session,
            deadline: Instant::now() + Duration::from_secs(8),
            spanish: crate::locale::spanish(),
        }
    }

    /// Only Aster's static status labels go through the catalog. Never
    /// translate service, adapter, SSID, peer or audio endpoint names.
    pub fn label(&self, text: &'static str) -> &'static str {
        if self.spanish {
            crate::locale::devices::worker(text)
        } else {
            text
        }
    }

    pub fn remaining(&self) -> Result<Duration> {
        if self.cancel.is_cancelled() {
            return Err(TIMEOUT);
        }
        self.deadline
            .checked_duration_since(Instant::now())
            .ok_or(TIMEOUT)
    }

    pub fn pause(&self, ms: u64) -> Result<()> {
        self.wait_until(Instant::now() + Duration::from_millis(ms), None)
    }

    /// Sleep until the next radio check or until an audio helper is ready.
    /// A page change wakes the worker even during a long discovery delay.
    pub fn wait_until(&self, end: Instant, input: Option<BorrowedFd<'_>>) -> Result<()> {
        let event = |fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            let budget = self.remaining()?;
            let Some(left) = end.checked_duration_since(Instant::now()) else {
                return Ok(());
            };
            let cancel = self.cancel.fd();
            let mut fds = [event(cancel), event(input.map_or(-1, |fd| fd.as_raw_fd()))];
            let mut wait = left.min(budget);
            if cancel < 0 {
                // If GIO cannot allocate a wakeup fd, still bound cancellation.
                wait = wait.min(Duration::from_millis(50));
            }
            let ms = wait.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32;
            // SAFETY: both pollfd entries are live until poll returns. A
            // negative descriptor is ignored. Balance every GIO acquisition.
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, ms) };
            let error = (ready < 0).then(io::Error::last_os_error);
            if cancel >= 0 {
                self.cancel.release_fd();
            }
            if fds[0].revents != 0 || error.is_some_and(|e| e.kind() != io::ErrorKind::Interrupted)
            {
                return Err(TIMEOUT);
            }
            if fds[1].revents != 0 {
                return self.remaining().map(|_| ());
            }
        }
    }
}

pub(super) struct Reply {
    pub cards: Vec<Card>,
    pub notice: Option<Result<&'static str>>,
    pub session: Session,
}

impl Job {
    pub fn run(mut self, screen: Screen, action: Option<Action>) -> Reply {
        #[cfg(test)]
        {
            let lag = self.session.fixture.lock().unwrap().delay_ms;
            let _ = self.pause(lag);
        }
        // A release binary used in a private walkthrough must not escape
        // into a real bus or audio socket either. Unit builds use only Rig.
        if !cfg!(test) && std::env::var_os("ASTER_TEST_MODE").is_some() {
            return Reply {
                cards: Vec::new(),
                notice: Some(Err("Hardware access is disabled in test mode.")),
                session: self.session,
            };
        }
        let notice = action.map(|action| {
            self.deadline = Instant::now() + Duration::from_secs(40);
            match action {
                // A denied discovery request must not look successful by
                // revealing an older nearby list cached by another app.
                Action::Network(cmd) => {
                    let scan = match &cmd {
                        network::Command::Scan(adapter) => Some(adapter.path.clone()),
                        _ => None,
                    };
                    let result = network::apply(&self, cmd);
                    if let Some(path) = scan {
                        self.session.scanned = result.is_ok().then_some(path);
                    }
                    result.map(|progress| match progress {
                        network::Progress::Finished(message) => message,
                        network::Progress::Activating => {
                            "Connection requested. Check for a desktop prompt, then Refresh to verify the link."
                        }
                    })
                }
                Action::Bluetooth(bluetooth::Command::Scan(path)) => {
                    let result = bluetooth::apply(&self, bluetooth::Command::Scan(path.clone()));
                    self.session.scanned = result.is_ok().then_some(path);
                    result
                }
                Action::Bluetooth(cmd) => bluetooth::apply(&self, cmd),
                Action::Audio(cmd) => audio::apply(&self, cmd),
                Action::Power(cmd) => power::apply(&self, cmd),
            }
        });
        // Read back from the service after success *or* failure. Never
        // optimistically display a requested level or an assumed connection.
        self.deadline = Instant::now() + Duration::from_secs(8);
        let mut cards = Vec::new();
        if !self.cancel.is_cancelled() {
            match screen {
                Screen::Network => cards.extend(network::cards(&self)),
                Screen::Bluetooth => cards.extend(bluetooth::cards(&self)),
                Screen::Audio => cards.extend(audio::cards(&self)),
                Screen::Power => cards.extend(power::cards(&self)),
            }
        }
        Reply {
            cards,
            notice,
            session: self.session,
        }
    }
}

#[derive(Clone)]
pub(super) enum Action {
    Network(network::Command),
    Bluetooth(bluetooth::Command),
    Audio(audio::Command),
    Power(power::Command),
}

impl Action {
    pub fn level(&mut self, percent: u8) {
        match self {
            Self::Audio(cmd) => cmd.set_level(percent),
            Self::Power(power::Command::Brightness(_, level)) => *level = percent,
            _ => {}
        }
    }
}

pub(super) struct Card {
    pub title: String,
    pub icon: &'static str,
    pub rows: Vec<Row>,
    pub note: Option<&'static str>,
    /// Used only for a charge reading. An absent battery or unknown level
    /// should never be drawn as zero percent.
    pub charge: Option<(u8, String)>,
}

impl Card {
    pub fn new(title: impl Into<String>, icon: &'static str) -> Self {
        Self {
            title: title.into(),
            icon,
            rows: Vec::new(),
            note: None,
            charge: None,
        }
    }

    pub fn explain(mut self, note: &'static str) -> Self {
        self.note = Some(note);
        self
    }
}

pub(super) struct Row {
    pub title: String,
    pub detail: String,
    pub controls: Vec<Control>,
    pub active: bool,
}

impl Row {
    pub fn new(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            controls: Vec::new(),
            active: false,
        }
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn button(
        mut self,
        label: &'static str,
        action: Action,
        confirm: Option<&'static str>,
    ) -> Self {
        self.controls.push(Control {
            label,
            action,
            confirm,
            level: None,
        });
        self
    }

    pub fn slider(mut self, current: u16, minimum: u8, action: Action) -> Self {
        self.controls.push(Control {
            label: "Set",
            action,
            confirm: None,
            // Keep the actual reading separate from the slider range. A
            // PulseAudio level can exceed 100% and a panel can start at 0.
            level: Some((current, minimum)),
        });
        self
    }
}

pub(super) struct Control {
    pub label: &'static str,
    pub action: Action,
    pub confirm: Option<&'static str>,
    pub level: Option<(u16, u8)>,
}

/// Device names can originate from nearby radios. Display bounded plain
/// text, strip line breaks and reject directional formatting characters.
pub(super) fn clean(name: &str) -> String {
    crate::text::external_label(name, 96)
}
