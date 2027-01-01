//! COSMIC's configuration protocol extends WLR output management. Use
//! WLR's atomic done serial and real mode objects, COSMIC's precise scale,
//! mirror state and three-way VRR policy. Keep handles away from GTK.
use super::{
    layout::{AdaptiveSync, Choice, Layout, Mode, Output, SyncSupport},
    protocols::{
        zcosmic_output_configuration_head_v1::ZcosmicOutputConfigurationHeadV1 as PreciseConfig,
        zcosmic_output_head_v1::{self as ext, ZcosmicOutputHeadV1 as Extension},
        zcosmic_output_manager_v1::ZcosmicOutputManagerV1 as Cosmic,
        zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1 as HeadConfig,
        zwlr_output_configuration_v1::{self as reply, ZwlrOutputConfigurationV1 as Config},
        zwlr_output_head_v1::{self as head, ZwlrOutputHeadV1 as Head},
        zwlr_output_manager_v1::{self as manager, ZwlrOutputManagerV1 as Manager},
        zwlr_output_mode_v1::{self as mode, ZwlrOutputModeV1 as Timing},
    },
};
use std::{
    io,
    os::fd::{AsFd, AsRawFd, RawFd},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};
use wayland_client::{
    backend::WaylandError,
    delegate_noop, event_created_child,
    globals::{registry_queue_init, GlobalListContents},
    protocol::wl_registry,
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
};

#[cfg(test)]
mod tests;

// The WLR boolean collapses Automatic and Always into the same value.
// Listen only to the COSMIC extension for this property. Missing and
// future enum values leave this control read-only, without affecting Hz.
fn sync_policy(raw: WEnum<ext::AdaptiveSyncStateExt>) -> Option<AdaptiveSync> {
    use ext::AdaptiveSyncStateExt::*;
    match raw {
        WEnum::Value(Disabled) => Some(AdaptiveSync::Off),
        WEnum::Value(Automatic) => Some(AdaptiveSync::Automatic),
        WEnum::Value(Always) => Some(AdaptiveSync::On),
        _ => None,
    }
}

fn sync_support(raw: WEnum<ext::AdaptiveSyncAvailability>) -> SyncSupport {
    use ext::AdaptiveSyncAvailability::*;
    match raw {
        WEnum::Value(Unsupported) => SyncSupport::Unsupported,
        WEnum::Value(RequiresModeset) => SyncSupport::RequiresModeset,
        WEnum::Value(Supported) => SyncSupport::Supported,
        _ => SyncSupport::Unknown,
    }
}

fn sync_request(
    output: &Output,
    next: Choice,
    version: u32,
) -> Result<Option<ext::AdaptiveSyncStateExt>> {
    // A rollback can re-enable a connector whose policy was last known
    // before it went dark. Let KMS recover its own retained policy.
    if !next.on || !output.current.on || next.sync == output.current.sync {
        return Ok(None);
    }
    if version < 2 {
        return Err(STALE);
    }
    output.validate_sync(next)?;
    use ext::AdaptiveSyncStateExt::*;
    Ok(Some(match next.sync.ok_or(STALE)? {
        AdaptiveSync::Off => Disabled,
        AdaptiveSync::Automatic => Automatic,
        AdaptiveSync::On => Always,
    }))
}

struct Rate {
    object: Timing,
    mode: Mode,
    preferred: bool,
}

struct Screen {
    head: Head,
    ext: Extension,
    // A newly connected head has a WLR done serial before our get_head
    // round trip supplies COSMIC's precise scale and mirror information.
    // Don't let the earlier, incomplete batch become a rollback baseline.
    precise: bool,
    active: Option<Timing>,
    rates: Vec<Rate>,
    output: Output,
}

impl Screen {
    fn snapshot(&self) -> Output {
        let mut o = self.output.clone();
        let available = || self.rates.iter().filter(|r| r.mode.valid());
        o.modes = available().map(|r| r.mode).collect();
        o.modes.sort_unstable_by(|a, b| b.cmp(a));
        o.modes.dedup();
        o.preferred = available().find(|r| r.preferred).map(|r| r.mode);
        o.current.mode = if o.current.on {
            available()
                .find(|r| Some(&r.object) == self.active.as_ref())
                .map(|r| r.mode)
        } else {
            // Disabled connectors have no current properties. Give the user
            // a concrete starting mode when turning one back on.
            o.current.scale = 1000;
            o.preferred.or_else(|| o.modes.first().copied())
        }
        .unwrap_or_default();
        o
    }
}

struct Model {
    manager: Manager,
    cosmic: Cosmic,
    screens: Vec<Screen>,
    next: u64,
    serial: Option<u32>,
    failed: bool,
    pending: Option<Config>,
    result: Option<bool>,
}

impl Dispatch<Manager, ()> for Model {
    event_created_child!(Model, Manager, [manager::EVT_HEAD_OPCODE => (Head, ())]);
    fn event(
        s: &mut Self,
        _: &Manager,
        e: manager::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        match e {
            manager::Event::Head { head } => {
                s.serial = None;
                s.next += 1;
                let ext = s.cosmic.get_head(&head, q, ());
                s.screens.push(Screen {
                    head,
                    ext,
                    precise: false,
                    rates: Vec::new(),
                    active: None,
                    output: Output {
                        id: s.next,
                        name: String::new(),
                        model: String::new(),
                        current: Choice::default(),
                        mirrored: false,
                        sync_support: SyncSupport::Unknown,
                        modes: Vec::new(),
                        preferred: None,
                    },
                });
            }
            manager::Event::Done { serial } => s.serial = Some(serial),
            manager::Event::Finished => s.failed = true,
        }
    }
}

impl Dispatch<Head, ()> for Model {
    event_created_child!(Model, Head, [head::EVT_MODE_OPCODE => (Timing, ())]);
    fn event(
        s: &mut Self,
        proxy: &Head,
        e: head::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(idx) = s.screens.iter().position(|o| o.head == *proxy) else {
            return;
        };
        s.serial = None;
        let h = &mut s.screens[idx];
        match e {
            head::Event::Name { name } => h.output.name = name,
            head::Event::Model { model } => h.output.model = model,
            head::Event::Mode { mode } => h.rates.push(Rate {
                object: mode,
                mode: Mode::default(),
                preferred: false,
            }),
            head::Event::Enabled { enabled } => {
                h.output.current.on = enabled != 0;
                if !h.output.current.on {
                    h.precise = false;
                    h.output.current.sync = None;
                    h.output.sync_support = SyncSupport::Unknown;
                }
            }
            head::Event::CurrentMode { mode } => h.active = Some(mode),
            head::Event::Position { x, y } => (h.output.current.x, h.output.current.y) = (x, y),
            head::Event::Transform { transform } => {
                // Odd wl_output.transform values swap the logical axes.
                h.output.current.transform = u32::from(transform);
            }
            head::Event::Finished => {
                let removed = s.screens.remove(idx);
                removed.ext.release();
                removed.head.release();
            }
            // The generic description can include a hardware serial number.
            // Only connector name and product model cross into the UI.
            _ => {}
        }
    }
}

impl Dispatch<Extension, ()> for Model {
    fn event(
        s: &mut Self,
        p: &Extension,
        e: ext::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(h) = s.screens.iter_mut().find(|o| o.ext == *p) else {
            return;
        };
        s.serial = None;
        match e {
            ext::Event::Scale1000 { scale_1000 } => {
                h.output.current.scale = scale_1000;
                h.precise = true;
            }
            ext::Event::Mirroring { name } => h.output.mirrored = name.is_some(),
            ext::Event::AdaptiveSyncAvailable { available } => {
                h.output.sync_support = sync_support(available);
            }
            ext::Event::AdaptiveSyncExt { state } => {
                h.output.current.sync = sync_policy(state);
            }
            _ => {}
        }
    }
}

impl Dispatch<Timing, ()> for Model {
    fn event(
        s: &mut Self,
        p: &Timing,
        e: mode::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        for h in &mut s.screens {
            let Some(idx) = h.rates.iter().position(|r| r.object == *p) else {
                continue;
            };
            let r = &mut h.rates[idx];
            s.serial = None;
            match e {
                mode::Event::Size { width, height } => (r.mode.w, r.mode.h) = (width, height),
                mode::Event::Refresh { refresh } => r.mode.mhz = refresh,
                mode::Event::Preferred => r.preferred = true,
                mode::Event::Finished => {
                    h.rates.remove(idx);
                    p.release();
                }
            }
            break;
        }
    }
}

impl Dispatch<Config, ()> for Model {
    fn event(
        s: &mut Self,
        p: &Config,
        e: reply::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if s.pending.as_ref() == Some(p) {
            s.pending.take();
            s.result = Some(matches!(e, reply::Event::Succeeded));
            p.destroy();
        }
    }
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Model {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Model: ignore Cosmic);
delegate_noop!(Model: ignore HeadConfig);
delegate_noop!(Model: ignore PreciseConfig);

pub(super) struct Wire {
    queue: EventQueue<Model>,
    model: Model,
}

pub(super) type Result<T> = std::result::Result<T, &'static str>;
const LOST: &str = "The Aster display connection closed.";
const STALE: &str = "The displays changed. Review the new layout.";
const TIMED_OUT: &str = "Aster did not confirm the display change in time.";

/// A late modeset may need undoing even if hotplug has already changed
/// another head. A rejected or cancelled request, by contrast, must never
/// make us undo another client's configuration that happened to match ours.
pub(super) enum Commit {
    Confirmed(Layout),
    Late,
}

// poll(2) interprets zero as a nonblocking check. Rounding down the
// last fraction of a millisecond spins through the modeset watchdog.
fn poll_timeout(remaining: Duration) -> i32 {
    remaining
        .as_nanos()
        .div_ceil(1_000_000)
        .min(i32::MAX as u128) as i32
}

impl Wire {
    pub fn open(socket: UnixStream) -> Result<Self> {
        let conn = Connection::from_socket(socket).map_err(|_| LOST)?;
        let (globals, mut queue) = registry_queue_init::<Model>(&conn).map_err(|_| LOST)?;
        let q = queue.handle();
        let manager = globals
            .bind(&q, 3..=4, ())
            .map_err(|_| "Output management is unavailable.")?;
        let cosmic = globals
            .bind(&q, 1..=3, ())
            .map_err(|_| "The display scaling extension is unavailable.")?;
        let mut model = Model {
            manager,
            cosmic,
            screens: Vec::new(),
            next: 0,
            serial: None,
            failed: false,
            pending: None,
            result: None,
        };
        // The first batch announces heads. Each get_head request issued
        // there causes a second batch with mirroring and precise scale.
        queue.roundtrip(&mut model).map_err(|_| LOST)?;
        queue.roundtrip(&mut model).map_err(|_| LOST)?;
        let wire = Self { queue, model };
        if !wire.ready() {
            return Err(STALE);
        }
        Ok(wire)
    }

    fn ready(&self) -> bool {
        !self.model.failed
            && self.model.serial.is_some()
            && self
                .model
                .screens
                .iter()
                .all(|s| !s.output.current.on || s.precise)
    }

    pub fn snapshot(&self) -> Option<Layout> {
        if !self.ready() {
            return None;
        }
        Some(Layout {
            serial: self.model.serial?,
            outputs: self.model.screens.iter().map(Screen::snapshot).collect(),
        })
    }

    /// Sleep until a display event, a user decision, socket closure, or a
    /// monotonic deadline. No sleep/poll loop runs while the panel is idle.
    pub fn wait(&mut self, command: RawFd, deadline: Option<Instant>) -> Result<bool> {
        let writable = match self.queue.flush() {
            Ok(()) => false,
            Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => true,
            Err(_) => return Err(LOST),
        };
        let mut fds = [
            libc::pollfd {
                fd: self.queue.as_fd().as_raw_fd(),
                events: libc::POLLIN | if writable { libc::POLLOUT } else { 0 },
                revents: 0,
            },
            libc::pollfd {
                fd: command,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        if let Some(read) = self.queue.prepare_read() {
            let ms = deadline.map_or(-1, |until| {
                poll_timeout(until.saturating_duration_since(Instant::now()))
            });
            // SAFETY: fds contains exactly two live descriptors, or -1
            // for the second while waiting on a compositor transaction.
            if unsafe { libc::poll(fds.as_mut_ptr(), 2, ms) } < 0
                && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted
            {
                return Err(LOST);
            }
            if fds[0].revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                return Err(LOST);
            }
            if fds[0].revents & libc::POLLIN != 0 {
                match read.read() {
                    Ok(_) => (),
                    Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => (),
                    Err(_) => return Err(LOST),
                }
            }
        }
        self.queue
            .dispatch_pending(&mut self.model)
            .map_err(|_| LOST)?;
        if self.model.failed {
            return Err(LOST);
        }
        Ok(fds[1].revents != 0)
    }

    /// COSMIC 0681eaf can update and persist display state on a successful
    /// test request. Validate locally instead. Submit once, and require both
    /// a success event AND an atomic, newer snapshot before offering Keep.
    pub fn apply(&mut self, serial: u32, choices: &[Choice]) -> Result<Commit> {
        self.submit(serial, choices, false)
    }

    pub fn refresh_modes(&mut self, layout: &Layout) -> Result<()> {
        if self.snapshot().as_ref() != Some(layout) {
            return Err(STALE);
        }
        match self.submit(layout.serial, &layout.choices(), true)? {
            Commit::Confirmed(_) => Ok(()),
            Commit::Late => Err(TIMED_OUT),
        }
    }

    fn submit(&mut self, serial: u32, choices: &[Choice], refresh: bool) -> Result<Commit> {
        let model = &mut self.model;
        if model.serial != Some(serial)
            || choices.len() != model.screens.len()
            || model.pending.is_some()
        {
            return Err(STALE);
        }
        let q = self.queue.handle();
        let config = model.manager.create_configuration(serial, &q, ());
        for (screen, value) in model.screens.iter().zip(choices) {
            if !value.on {
                config.disable_head(&screen.head);
                continue;
            }
            let Some(rate) = screen.rates.iter().find(|r| r.mode == value.mode) else {
                config.destroy();
                return Err(STALE);
            };
            let h = config.enable_head(&screen.head, &q, ());
            // Every head must be mentioned, but an omitted property keeps
            // its compositor value. Winit receives only a scale adjustment.
            let current = screen.output.current;
            if refresh || !current.on || screen.active.as_ref() != Some(&rate.object) {
                h.set_mode(&rate.object);
            }
            if !current.on || (current.x, current.y) != (value.x, value.y) {
                h.set_position(value.x, value.y);
            }
            if value.transform != current.transform || !current.on {
                let Ok(transform) =
                    wayland_client::protocol::wl_output::Transform::try_from(value.transform)
                else {
                    config.destroy();
                    return Err(STALE);
                };
                h.set_transform(transform);
            }
            let sync = match sync_request(&screen.output, *value, model.cosmic.version()) {
                Ok(policy) => policy,
                Err(message) => {
                    config.destroy();
                    return Err(message);
                }
            };
            let set_scale = !current.on || value.scale != current.scale;
            if set_scale || sync.is_some() {
                // COSMIC permits exactly one extension object per config
                // head, even when scale and VRR change in the same Apply.
                let precise = model.cosmic.get_configuration_head(&h, &q, ());
                if set_scale {
                    precise.set_scale_1000(value.scale);
                }
                if let Some(policy) = sync {
                    precise.set_adaptive_sync_ext(policy);
                }
                precise.release();
            }
        }
        model.result = None;
        config.apply();
        model.pending = Some(config);
        let timely = Instant::now() + Duration::from_secs(4);
        let until = timely + Duration::from_secs(20);
        while Instant::now() < until {
            // A slow modeset may still take effect after the UI's normal
            // wait. Retain ownership of the outstanding serial instead of
            // treating a timeout as proof that nothing changed. Late
            // successes go straight to rollback without offering Keep.
            self.wait(
                -1,
                Some(if Instant::now() < timely {
                    timely
                } else {
                    until
                }),
            )?;
            match self.model.result {
                Some(false) => {
                    return Err(
                        "Aster rejected or cancelled the layout. Review the current displays.",
                    )
                }
                // There may be no new serial after a same-mode commit.
                // No settings changed and no new state needs confirming.
                Some(true) if refresh => {
                    return self.snapshot().map(Commit::Confirmed).ok_or(STALE)
                }
                Some(true) if self.ready() && self.model.serial.is_some_and(|v| v != serial) => {
                    if Instant::now() >= timely {
                        return Ok(Commit::Late);
                    }
                    return self.snapshot().map(Commit::Confirmed).ok_or(STALE);
                }
                _ if Instant::now() >= timely
                    && self.snapshot().is_some_and(|s| s.matches(choices)) =>
                {
                    break
                }
                _ => {}
            }
        }
        // A compositor may have published the requested state but missed
        // the completion event. Drop the one-shot reply object before the
        // guard attempts a restore against the new serial.
        if let Some(config) = self.model.pending.take() {
            config.destroy();
        }
        if self.model.result == Some(true) || self.snapshot().is_some_and(|s| s.matches(choices)) {
            Ok(Commit::Late)
        } else {
            Err(TIMED_OUT)
        }
    }
}
