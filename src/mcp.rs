//! Optional local MCP access. The GTK side is inert until the person at
//! the desktop enables it. The stdio side starts without initializing GTK,
//! touching the user's configuration or acquiring the shell's D-Bus name.
mod protocol;
mod review;
mod tools;
mod transport;
mod view;

use crate::{guidance::MANUAL, shell::Shell};
use review::Guard;
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    io,
    os::{fd::AsRawFd, unix::net::UnixStream},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use tools::Tool;
use transport::{respond, Endpoint};

fn instructions() -> String {
    format!("Aster Desktop {}. Local-only bridge. Use aster_status first and tools/list for available controls. Every desktop request requires the user's approval in Aster (Ctrl+Alt+M). Never claim an action succeeded before its tool returns success. This client cannot read files, calendars, chat, notes, clipboard or terminal output, run commands or grant access. aster_open_terminal starts interactive shells without sending commands. aster_prepare_task and aster_prepare_calendar open editable drafts only. The desktop guide follows and is also available at aster://guide.\n\n{MANUAL}",env!("CARGO_PKG_VERSION"))
}

pub fn stdio(nested: bool) -> glib::ExitCode {
    match transport::serve(io::stdin().lock(), io::stdout().lock(), nested) {
        Ok(()) => glib::ExitCode::SUCCESS,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => glib::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Aster MCP transport failed. {error}");
            glib::ExitCode::FAILURE
        }
    }
}

struct Service {
    source: Option<glib::SourceId>,
    _guard: Endpoint,
}

impl Drop for Service {
    fn drop(&mut self) {
        if let Some(watch) = self.source.take() {
            watch.remove();
        }
    }
}

struct Pending {
    token: u64,
    origin: u64,
    action: Tool,
    guard: Guard,
    channel: UnixStream,
    timer: Option<glib::SourceId>,
    // Only live while approval is pending. A client that exits or cancels
    // must not leave behind a button which could change the desktop later.
    watch: Option<glib::SourceId>,
    deadline: Instant,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(watch) = self.watch.take() {
            watch.remove();
        }
    }
}

/// Per-process grants are deliberately not restored at login. One pending
/// action at a time prevents a flood of modal requests and ambiguous consent.
pub struct Bridge {
    shell: Weak<Shell>,
    service: RefCell<Option<Service>>,
    share_names: Cell<bool>,
    controls: Cell<bool>,
    generation: Cell<u64>,
    reading: Cell<u8>,
    serial: Cell<u64>,
    pending: RefCell<Option<Pending>>,
    // Settings and the standalone tool can both remain mapped. Each has
    // its own weak slot, while consent and the 30-second deadline are shared.
    views: [view::View; 2],
    notice: RefCell<Option<String>>,
}

impl Bridge {
    pub fn new(shell: Weak<Shell>) -> Rc<Self> {
        Rc::new(Self {
            shell,
            service: Default::default(),
            share_names: Cell::new(false),
            controls: Cell::new(false),
            generation: Cell::new(0),
            reading: Cell::new(0),
            serial: Cell::new(0),
            pending: Default::default(),
            views: Default::default(),
            notice: Default::default(),
        })
    }

    pub fn enabled(&self) -> bool {
        self.service.borrow().is_some()
    }
    pub fn waiting(&self) -> bool {
        self.pending.borrow().is_some()
    }

    fn enable(self: &Rc<Self>) -> io::Result<()> {
        if self.enabled() {
            return Ok(());
        }
        let nested = self
            .shell
            .upgrade()
            .is_some_and(|shell| crate::session::preview_bus(shell.nested));
        let (guard, listener) = Endpoint::bind(transport::endpoint(nested)?)?;
        let weak = Rc::downgrade(self);
        // Register a readiness event rather than a timer or a permanent
        // worker. Blocking reads only run in a bounded GIO worker pool.
        let source = glib::source::unix_fd_add_local(
            listener.as_raw_fd(),
            glib::IOCondition::IN,
            move |_, _| {
                let Some(bridge) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if let Ok((stream, _)) = listener.accept() {
                    bridge.accept(stream);
                }
                glib::ControlFlow::Continue
            },
        );
        self.service.replace(Some(Service {
            source: Some(source),
            _guard: guard,
        }));
        Ok(())
    }

    pub fn disable(&self) {
        self.service.take();
        self.share_names.set(false);
        self.controls.set(false);
        self.invalidate("Local MCP was disabled.");
    }

    fn set_grants(&self, names: bool, controls: bool) {
        if (self.share_names.get(), self.controls.get()) == (names, controls) {
            return;
        }
        self.share_names.set(names);
        self.controls.set(controls);
        // A frame can take several reads. A request accepted under the
        // old policy must not inherit a later grant, even after a toggle
        // off and back on while the reader finishes.
        self.invalidate("Local MCP access changed. Retry the request.");
    }

    /// A socket may already be accepted but still be assembling a request
    /// on a worker. Invalidate those readers as well as the visible approval
    /// so no old call can be interpreted in the next workspace.
    pub(crate) fn invalidate(&self, reason: &str) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.cancel_pending(reason);
    }

    /// A lock or privacy cover ends the current approval without changing
    /// the session's explicit grants. Retire accepted readers too. A covered
    /// form will rebuild on map and a visible one must lose its buttons now.
    pub(crate) fn interrupt_reviews(self: &Rc<Self>) {
        let waiting = self.waiting();
        self.invalidate("This request is no longer active. Retry the request.");
        if waiting {
            self.notice.take();
            self.render();
        }
    }

    fn accept(self: &Rc<Self>, stream: UnixStream) {
        if self.reading.get() >= 4 {
            return;
        }
        self.reading.set(self.reading.get() + 1);
        let generation = self.generation.get();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let input = gio::spawn_blocking(move || transport::incoming(stream)).await;
            let Some(bridge) = weak.upgrade() else { return };
            bridge.reading.set(bridge.reading.get() - 1);
            if !bridge.enabled() {
                return;
            }
            let Ok(Ok((stream, call))) = input else {
                return;
            };
            if generation != bridge.generation.get() {
                respond(
                    stream,
                    Err("The workspace or connection changed. Retry the request.".into()),
                );
                return;
            }
            match Tool::parse(call) {
                Ok(tool) => bridge.route(stream, tool),
                Err(error) => respond(stream, Err(error)),
            }
        });
    }

    fn route(self: &Rc<Self>, stream: UnixStream, tool: Tool) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let project = shell.project();
        let names = self.share_names.get();
        match tool {
            Tool::Status => {
                let mut status = json!({
                    "version":env!("CARGO_PKG_VERSION"),
                    "mode":if crate::session::standalone(){"session"}else if shell.nested{"nested"}else{"window"},
                    "panel":shell.panel_status(),
                    "workspace_kind":if project.id==0{"home"}else{"project"},
                    "pending_agent_tasks":shell.job_count(project.id),
                    "workspace_names":names,
                    "request_controls":self.controls.get(),
                    "approval_pending":self.waiting()
                });
                if names {
                    status["workspace_id"] = json!(project.id);
                    status["workspace_name"] = json!(project.name);
                }
                respond(stream, Ok(status.to_string()));
            }
            Tool::Workspaces if names => {
                let registry = shell.workspace_registry();
                let rows: Vec<_> = registry
                    .list()
                    .iter()
                    .filter(|p| !p.archived)
                    .take(100)
                    .map(|p| json!({"id":p.id,"name":p.name,"current":p.id==project.id}))
                    .collect();
                respond(
                    stream,
                    Ok(json!({"workspaces":rows,"limit":100}).to_string()),
                );
            }
            Tool::Workspaces => respond(
                stream,
                Err("Workspace name sharing is off. Enable it in Local MCP.".into()),
            ),
            _ if !self.controls.get() => respond(
                stream,
                Err("Read-only connection. Enable desktop requests in Local MCP first.".into()),
            ),
            _ if shell.presenting() => respond(
                stream,
                Err("Desktop approvals are unavailable. Try again later.".into()),
            ),
            _ if self.waiting() => respond(
                stream,
                Err("Another request is waiting for approval.".into()),
            ),
            _ => {
                if !transport::connected(&stream) {
                    return;
                }
                let Ok(guard) = tool.review(&shell, names) else {
                    respond(
                        stream,
                        Err(
                            "This action is unavailable in the current workspace or access is off."
                                .into(),
                        ),
                    );
                    return;
                };
                let token = self.serial.get().wrapping_add(1);
                self.serial.set(token);
                let timeout = Duration::from_secs(30);
                let weak = Rc::downgrade(self);
                let timer = glib::timeout_add_local_once(timeout, move || {
                    if let Some(bridge) = weak.upgrade() {
                        bridge.expire(token);
                    }
                });
                // There is exactly one request per connection. After the
                // request body any readability means extra data or EOF.
                let weak = Rc::downgrade(self);
                let events = glib::IOCondition::IN
                    | glib::IOCondition::HUP
                    | glib::IOCondition::ERR
                    | glib::IOCondition::NVAL;
                let watch =
                    glib::source::unix_fd_add_local(stream.as_raw_fd(), events, move |_, _| {
                        if let Some(bridge) = weak.upgrade() {
                            bridge.disconnected(token);
                        }
                        glib::ControlFlow::Break
                    });
                self.pending.replace(Some(Pending {
                    token,
                    origin: project.id,
                    action: tool,
                    guard,
                    channel: stream,
                    timer: Some(timer),
                    watch: Some(watch),
                    deadline: Instant::now() + timeout,
                }));
                // Never take focus, synthesize keystrokes, or interrupt an
                // editor. A person opens Local MCP to read the proposal.
                if !self.review_in_front(&shell) {
                    shell.message(crate::locale::tr("Local MCP Request · Ctrl+Alt+M"));
                }
                shell.agent_progress();
                self.render();
            }
        }
    }

    fn disconnected(self: &Rc<Self>, token: u64) {
        {
            let mut pending = self.pending.borrow_mut();
            let Some(current) = pending.as_mut().filter(|p| p.token == token) else {
                return;
            };
            // Returning Break removes this source. Drop still owns the timer.
            current.watch.take();
            pending.take();
        }
        if let Some(shell) = self.shell.upgrade() {
            shell.agent_progress();
        }
        self.notice
            .replace(Some("Client disconnected. No changes made.".into()));
        self.render();
    }

    fn expire(self: &Rc<Self>, token: u64) {
        {
            let mut pending = self.pending.borrow_mut();
            let Some(current) = pending.as_mut().filter(|p| p.token == token) else {
                return;
            };
            current.timer.take(); // This timer is currently firing.
        }
        self.cancel_pending("The local approval timed out.");
        self.notice
            .replace(Some("Request expired. No changes made.".into()));
        self.render();
    }

    fn cancel_pending(&self, reason: &str) {
        if let Some(request) = self.pending.take() {
            request.reply(Err(reason.into()));
        }
        if let Some(shell) = self.shell.upgrade() {
            shell.agent_progress();
        }
    }

    fn resolve(self: &Rc<Self>, token: u64, allowed: bool) {
        if self
            .pending
            .borrow()
            .as_ref()
            .is_none_or(|p| p.token != token)
        {
            return;
        }
        let Some(req) = self.pending.take() else {
            return;
        };
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let current = allowed
            && !shell.presenting()
            && self.enabled()
            && self.controls.get()
            && req.origin == shell.project().id
            && Instant::now() < req.deadline
            && transport::connected(&req.channel)
            && req.guard.current(&shell, self.share_names.get());
        let result = if !allowed {
            Err("The user declined this request.".into())
        } else if !current {
            Err("This request is no longer active. No action taken.".into())
        } else {
            let result = req.action.apply(&shell, &req.guard);
            shell.record_approval(
                req.origin,
                "Local MCP",
                req.action.audit_title(),
                result.is_ok(),
            );
            result
        };
        self.notice.replace(Some(match &result {
            Ok(msg) | Err(msg) => msg.clone(),
        }));
        req.reply(result);
        shell.agent_progress();
        self.render();
    }
}

impl Pending {
    fn reply(&self, result: Result<String, String>) {
        if let Ok(stream) = self.channel.try_clone() {
            respond(stream, result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_flight_readers_cannot_inherit_new_grants_or_survive_a_regrant() {
        let bridge = Bridge::new(Weak::new());
        let original = bridge.generation.get();
        bridge.set_grants(true, false);
        let names = bridge.generation.get();
        assert_ne!(names, original);
        bridge.set_grants(true, true);
        let controls = bridge.generation.get();
        assert_ne!(controls, names);
        bridge.set_grants(true, true);
        assert_eq!(bridge.generation.get(), controls);
        bridge.set_grants(false, false);
        assert_ne!(bridge.generation.get(), original);
        bridge.set_grants(true, true);
        assert_ne!(bridge.generation.get(), controls);
        let granted = bridge.generation.get();
        bridge.interrupt_reviews();
        assert_ne!(bridge.generation.get(), granted);
        assert!(bridge.share_names.get() && bridge.controls.get());
    }
}
