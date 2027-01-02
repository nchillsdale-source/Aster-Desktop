//! Native controls, the real stdio process, a private Unix socket and GTK.
//! No AI service, client account, host session or third-party SDK is used.
use super::*;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{fs::MetadataExt, net::UnixStream},
    process::{Child, Command, Stdio},
    sync::mpsc::{channel, Receiver},
};

/// Leave both pipes open like a real client. A separate reader drains the
/// guide in the initialization reply even on systems with small pipe buffers.
pub(super) struct Client {
    process: Child,
    replies: Receiver<Value>,
}

impl Client {
    pub(super) fn new(nested: bool) -> Self {
        let mut cmd = Command::new("/case/test app/aster-mcp");
        if nested {
            cmd.arg("--nested");
        }
        let mut process = cmd
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = BufReader::new(process.stdout.take().unwrap());
        let (writer, replies) = channel();
        std::thread::spawn(move || {
            for line in input.lines().map_while(Result::ok) {
                if writer.send(serde_json::from_str(&line).unwrap()).is_err() {
                    break;
                }
            }
        });
        let mut client = Self { process, replies };
        client.send(
            json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
                "protocolVersion":"2025-11-25","capabilities":{},
                "clientInfo":{"name":"aster-test","version":"1"}
            }}),
        );
        assert!(client.reply(0)["instructions"]
            .as_str()
            .unwrap()
            .contains("Ctrl+Alt+W"));
        client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        client
    }

    fn send(&mut self, request: Value) {
        let pipe = self.process.stdin.as_mut().unwrap();
        writeln!(pipe, "{request}").unwrap();
        pipe.flush().unwrap();
    }

    pub(super) fn call(&mut self, id: i32, name: &str, arguments: Value) {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}}));
    }

    fn reply(&self, id: i32) -> Value {
        let mut response = None;
        until(&format!("MCP response {id}"), || {
            response = self.replies.try_recv().ok();
            response.is_some()
        });
        let message = response.unwrap();
        assert_eq!(message["id"], id, "{message}");
        assert!(message.get("error").is_none(), "{message}");
        message["result"].clone()
    }

    pub(super) fn result(&self, id: i32, ok: bool) -> String {
        let result = self.reply(id);
        assert_eq!(result["isError"], !ok, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_owned()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn toggle(shell: &Shell, name: &str, enable: bool) {
    let switch = named(shell, name)
        .unwrap_or_else(|| panic!("Missing switch {name}"))
        .downcast::<gtk::Switch>()
        .unwrap();
    assert_ne!(switch.is_active(), enable);
    switch.set_active(enable);
    pump(75);
}

fn proposal(s: &Rc<Shell>, client: &mut Client, id: i32, tool: &str, args: Value) {
    if opened(s) != Some(Page::LocalMcp) {
        s.show(Page::LocalMcp);
        pump(90);
    }
    client.call(id, tool, args);
    until(tool, || {
        s.bridge.waiting() && named(s, "mcp-allow-once").is_some()
    });
}

/// Exercise the real adapter with name sharing off. Every change needs an
/// explicit click and replies contain neither local nor proposed content.
fn decide(s: &Rc<Shell>, client: &Client, id: i32, approve: bool, success: bool) {
    click(
        s,
        if approve {
            "mcp-allow-once"
        } else {
            "mcp-decline"
        },
    );
    let reply = client.result(id, success);
    for private in [
        "Embedding Lab",
        "private-lab",
        "/case/",
        "Private trip",
        "Cabin",
    ] {
        assert!(!reply.contains(private), "MCP data leak: {reply}");
    }
    assert!(!s.bridge.waiting());
}

fn calendar_drafts(s: &Rc<Shell>, client: &mut Client) {
    let entry = |id| {
        named(s, id)
            .unwrap()
            .downcast::<gtk::Entry>()
            .unwrap()
            .text()
    };
    let path = crate::config::directory().join("calendar.json");
    let original = fs::read(&path).ok();
    let trip = json!({"kind":"event","title":"Private trip","notes":"Cabin",
        "date":"2032-02-01","end_date":"2032-02-28","color":"#51D8DD"});
    proposal(s, client, 50, "aster_prepare_calendar", trip.clone());
    assert!(text_content(s, "mcp-draft").contains("2032-02-28"));
    assert!(text_content(s, "mcp-draft").contains("Cabin"));
    decide(s, client, 50, false, false);
    assert_eq!(opened(s), Some(Page::LocalMcp));
    proposal(s, client, 51, "aster_prepare_calendar", trip);
    decide(s, client, 51, true, true);
    assert_eq!(opened(s), Some(Page::Calendar));
    assert_eq!(entry("calendar-title"), "Private trip");
    assert_eq!(entry("calendar-end-date"), "2032-02-28");
    assert_eq!(entry("calendar-color"), "#51D8DD");
    assert!(named(s, "calendar-time").is_none());
    click(s, "calendar-cancel");
    assert_eq!(fs::read(&path).ok(), original);

    // The fresh form normally suggests one hour. A reviewed interval keeps
    // both endpoints across midnight, even after editing the start date.
    proposal(
        s,
        client,
        52,
        "aster_prepare_calendar",
        json!({
        "kind":"event","title":"Private trip","date":"2032-02-01","time":"23:45",
        "end_date":"2032-02-02","end_time":"04:15","reminder_minutes":37}),
    );
    assert!(text_content(s, "mcp-draft").contains("23:45"));
    decide(s, client, 52, true, true);
    assert_eq!(entry("calendar-time"), "23:45");
    assert_eq!(entry("calendar-end-time"), "04:15");
    named(s, "calendar-time")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap()
        .set_text("22:45");
    assert_eq!(entry("calendar-end-date"), "2032-02-02");
    assert_eq!(entry("calendar-end-time"), "04:15");
    assert_eq!(fs::read(&path).ok(), original);
    click(s, "calendar-save");
    let saved: Value = crate::config::load("calendar");
    assert_eq!(saved["items"][0]["end"]["minute"], 255);
    assert_eq!(saved["items"][0]["reminder"], 37);

    proposal(s, client, 53, "aster_set_clock", json!({"format":"12h"}));
    decide(s, client, 53, true, true);
    proposal(
        s,
        client,
        54,
        "aster_prepare_calendar",
        json!({
        "kind":"alarm","title":"Wake","date":"2032-02-28","time":"14:35","sound":false}),
    );
    assert!(text_content(s, "mcp-draft").contains("2:35"));
    decide(s, client, 54, true, true);
    assert!(entry("calendar-time").ends_with("2:35"));
    assert!(named(s, "calendar-time-period").is_some());
    click(s, "calendar-cancel");
    proposal(
        s,
        client,
        55,
        "aster_prepare_calendar",
        json!({
        "kind":"task","title":"Pack","date":"2032-02-28"}),
    );
    decide(s, client, 55, true, true);
    assert_eq!(entry("calendar-title"), "Pack");
    click(s, "calendar-cancel");
    assert_eq!(crate::config::load::<Value>("calendar"), saved);
}

fn desktop_controls(s: &Rc<Shell>, client: &mut Client, folder: &Path) {
    // A device or access page may be opened, but a remote value cannot be
    // inserted. Even direct Unix-socket requests use the same validation.
    client.call(
        30,
        "aster_open_settings",
        json!({"page":"network","enabled":true}),
    );
    client.result(30, false);
    assert!(!s.bridge.waiting());
    for (i, page) in ["windows", "compatibility", "updates", "agent-activity"]
        .iter()
        .enumerate()
    {
        let id = 31 + i as i32;
        proposal(s, client, id, "aster_open_settings", json!({"page":page}));
        assert_eq!(opened(s), Some(Page::LocalMcp));
        decide(s, client, id, true, true);
        assert_eq!(opened(s), Some(Page::Settings));
        assert!(named(s, &format!("settings-page-{page}")).is_some());
    }
    proposal(
        s,
        client,
        35,
        "aster_set_do_not_disturb",
        json!({"enabled":true}),
    );
    assert!(!s.do_not_disturb());
    decide(s, client, 35, true, true);
    assert!(s.do_not_disturb());
    proposal(
        s,
        client,
        36,
        "aster_set_do_not_disturb",
        json!({"enabled":true}),
    );
    s.set_do_not_disturb(false);
    decide(s, client, 36, true, false);
    assert!(!s.do_not_disturb());
    proposal(s, client, 37, "aster_set_clock", json!({"format":"24h"}));
    decide(s, client, 37, true, true);
    assert!(s.taskbar().hours24());
    calendar_drafts(s, client);

    // A folder replacement between display and approval must invalidate
    // the exact path, even when the new directory has the same name.
    proposal(s, client, 38, "aster_open", json!({"view":"lumen"}));
    assert!(named(s, "mcp-destination").is_some());
    let old = folder.with_file_name("previous-lab");
    fs::rename(folder, &old).unwrap();
    fs::create_dir(folder).unwrap();
    decide(s, client, 38, true, false);
    fs::remove_dir(folder).unwrap();
    fs::rename(old, folder).unwrap();
    proposal(s, client, 39, "aster_open", json!({"view":"lumen-bin"}));
    decide(s, client, 39, false, false);
    proposal(
        s,
        client,
        40,
        "aster_set_wallpaper",
        json!({"preset":"Night"}),
    );
    decide(s, client, 40, true, true);
    let desktop: Value = crate::config::load_for(s.project().id, "desktop");
    assert_eq!(desktop["wallpaper"], "night");
    proposal(
        s,
        client,
        41,
        "aster_add_widget",
        json!({"kind":"agent-queue"}),
    );
    decide(s, client, 41, true, true);
    assert!(named(s, "agent-queue-running").is_some());
    client.call(42, "aster_add_widget", json!({"kind":"agent-queue"}));
    client.result(42, false);
    assert!(!s.bridge.waiting());
    proposal(
        s,
        client,
        43,
        "aster_open",
        json!({"view":"agent-activity"}),
    );
    decide(s, client, 43, true, true);
    let log = activity_labels(s).join("\n");
    assert!(log.contains("Local MCP"), "{log}");
    assert!(!log.contains("Private trip") && !log.contains("Cabin"));
    proposal(s, client, 44, "aster_open_terminal", json!({"tabs":2}));
    assert!(!s.terminal.is_visible());
    decide(s, client, 44, true, true);
    assert_eq!(
        s.terminal
            .widget()
            .downcast::<gtk::Notebook>()
            .unwrap()
            .n_pages(),
        2
    );
    s.terminal.hide();
    s.show(Page::LocalMcp);
    pump(80);
}

/// Both entry points are live tools, not mutually exclusive pages. Exercise
/// them with a real stdio client and keep the same grants for the next case.
fn stacked_reviews(s: &Rc<Shell>, client: &mut Client) {
    let standalone = s.popup.borrow().as_ref().unwrap().layer.clone();
    let names = named(s, "Share Workspace Names")
        .unwrap()
        .downcast::<gtk::Switch>()
        .unwrap();
    s.show_setting("mcp");
    pump(150);
    let embedded = s.popup.borrow().as_ref().unwrap().layer.clone();
    assert!(standalone.is_mapped() && embedded.is_mapped());
    assert!(!s.in_front(&names));
    toggle(s, "Share Workspace Names", false);
    assert!(!names.is_active(), "background control kept an old grant");
    // A delayed GTK notify from an obscured switch must not grant access.
    names.set_active(true);
    assert!(!names.is_active());
    click(s, "mcp-disconnect");
    assert!(!s.bridge.enabled() && !names.is_sensitive());
    toggle(s, "Enable Local MCP", true);
    toggle(s, "Share Workspace Names", true);
    toggle(s, "Allow Desktop Requests", true);
    assert!(names.is_active() && names.is_sensitive());

    // A new proposal must reach both views without taking the keyboard
    // from an unrelated tool or accepting clicks from the covered cards.
    s.show(Page::Palette);
    let entry = s.palette_search.upgrade().unwrap();
    until("palette keyboard focus", || entry.has_focus());
    entry.set_text("unsent query");
    client.call(60, "aster_set_do_not_disturb", json!({"enabled":true}));
    until("background review", || s.bridge.waiting());
    pump(110);
    assert!(entry.has_focus());
    assert_eq!(entry.text(), "unsent query");
    assert!(s
        .toast
        .upgrade()
        .is_some_and(|t| t.text().contains("Ctrl+Alt+M")));
    let approvals = [&standalone, &embedded].map(|layer| {
        tree(layer)
            .into_iter()
            .find(|w| w.is_mapped() && w.widget_name() == "mcp-allow-once")
            .expect("both mapped views show the proposal")
            .downcast::<gtk::Button>()
            .unwrap()
    });
    for button in &approvals {
        button.clicked();
        assert!(s.bridge.waiting() && !s.do_not_disturb());
    }
    s.show(Page::LocalMcp);
    until("raised approval window", || s.has_popup());
    click(s, "mcp-decline");
    assert!(client.result(60, false).contains("declined"));
    assert!(approvals.iter().all(|b| !b.is_mapped()));

    // Closing Settings must not unregister the still-mapped standalone
    // window. Its next request must have a fresh token and a safe default.
    s.show(Page::Settings);
    until("raise Settings", || s.has_popup());
    s.close();
    s.show(Page::LocalMcp);
    until("standalone review after Settings closes", || {
        !embedded.is_mapped() && s.has_popup()
    });
    proposal(
        s,
        client,
        61,
        "aster_set_do_not_disturb",
        json!({"enabled":true}),
    );
    until("Decline has focus", || button(s, "mcp-decline").has_focus());
    approvals[0].clicked();
    assert!(s.bridge.waiting() && !s.do_not_disturb());
    decide(s, client, 61, false, false);

    // Retire approvals when the seat locks or their contents are covered.
    // An already queued click must not apply or revive the old request.
    for (id, presenting) in [(62, false), (63, true)] {
        proposal(
            s,
            client,
            id,
            "aster_prepare_task",
            json!({"role":"Reviewer", "prompt":"Private review text"}),
        );
        let stale = button(s, "mcp-allow-once");
        assert_eq!(text_content(s, "mcp-draft"), "Private review text");
        if presenting {
            s.toggle_presentation_mode();
        } else {
            s.lock_private_tools();
        }
        assert!(client.result(id, false).contains("no longer active"));
        assert!(!stale.is_mapped() && !s.bridge.waiting() && s.bridge.enabled());
        assert!(named(s, "mcp-draft").is_none());
        stale.clicked();
        assert_eq!(opened(s), Some(Page::LocalMcp));
        if presenting {
            client.call(64, "aster_set_do_not_disturb", json!({"enabled":true}));
            assert!(client.result(64, false).contains("unavailable"));
            assert!(!s.bridge.waiting() && !s.do_not_disturb());
            s.lock_private_tools();
            s.toggle_presentation_mode();
            until("restored MCP controls", || named(s, "mcp-access").is_some());
            assert!(named(s, "mcp-draft").is_none());
        }
    }
    client.call(65, "aster_status", json!({}));
    let state: Value = serde_json::from_str(&client.result(65, true)).unwrap();
    assert_eq!(state["request_controls"], true);
    assert_eq!(state["workspace_names"], true);
    assert_eq!(state["approval_pending"], false);
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn approvals() {
    let s = private_shell("local-mcp-config");
    let shortcut = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    let folder = Path::new("/case/fixture/home/private-lab");
    fs::create_dir_all(folder).unwrap();
    s.open_project(folder, "Embedding Lab").unwrap();
    let project = s.project().id;
    let socket = Path::new("/case/fixture/runtime/aster-desktop").join(if s.nested {
        "nested.sock"
    } else {
        "desktop.sock"
    });
    let mut client = Client::new(s.nested);
    client.call(1, "aster_status", json!({}));
    assert!(client.result(1, false).contains("Local MCP"));
    assert!(!s.bridge.enabled());
    assert!(!socket.exists());
    press(&s, shortcut, key::m);
    assert_eq!(opened(&s), Some(Page::LocalMcp));
    toggle(&s, "Enable Local MCP", true);
    assert!(s.bridge.enabled());
    assert_eq!(fs::metadata(&socket).unwrap().mode() & 0o777, 0o600);
    client.call(2, "aster_status", json!({}));
    let text = client.result(2, true);
    assert!(!text.contains("Embedding Lab") && !text.contains("private-lab"));
    let status: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(status["mode"], if s.nested { "nested" } else { "window" });
    assert_eq!(status["request_controls"], false);
    assert_eq!(status["workspace_names"], false);
    assert_eq!(status["panel"], s.panel_status());
    client.call(3, "aster_workspaces", json!({}));
    assert!(client.result(3, false).contains("off"));
    client.call(4, "aster_set_panel", json!({"setting":"dock"}));
    assert!(client.result(4, false).contains("Read-only"));
    assert!(!s.bridge.waiting());
    toggle(&s, "Share Workspace Names", true);
    client.call(5, "aster_workspaces", json!({}));
    let list = client.result(5, true);
    assert!(list.contains("Embedding Lab") && !list.contains("private-lab"));
    toggle(&s, "Allow Desktop Requests", true);
    screenshot(&s, "local-mcp");
    stacked_reviews(&s, &mut client);

    // The default button must never grant a request. A second client can
    // read the state while an approval is pending, but cannot replace it.
    let mut other = Client::new(s.nested);
    let initial = s.panel_status();
    assert_eq!(initial["layout"], "taskbar");
    client.call(6, "aster_set_panel", json!({"setting":"dock"}));
    until("the panel proposal", || s.bridge.waiting());
    pump(100);
    assert_eq!(s.panel_status(), initial);
    assert!(all_widgets(&s).into_iter().any(|w| w.has_focus()
        && w.downcast_ref::<gtk::Button>()
            .is_some_and(|b| b.label().as_deref() == Some("Decline"))));
    screenshot(&s, "mcp-approval");
    other.call(1, "aster_open", json!({"view":"projects"}));
    assert!(other.result(1, false).contains("Another request"));
    click(&s, "Decline");
    assert!(client.result(6, false).contains("declined"));
    assert_eq!(s.panel_status(), initial);

    // A vanished client must leave neither an actionable prompt nor a
    // blocked approval slot. A closed stdin simulates a host shutting down.
    other.call(2, "aster_set_panel", json!({"setting":"dock"}));
    until("second proposal", || s.bridge.waiting());
    other.process.stdin.take();
    until("withdrawal after closing the client", || {
        !s.bridge.waiting()
    });
    assert_eq!(s.panel_status(), initial);
    drop(other);

    // A client may withdraw one pending action while keeping its process
    // connected. Pings and the next proposal must remain usable.
    client.call(14, "aster_set_panel", json!({"setting":"dock"}));
    until("cancellable proposal", || s.bridge.waiting());
    client.send(
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":14}}),
    );
    until("proposal cancellation", || !s.bridge.waiting());
    client.send(json!({"jsonrpc":"2.0","id":15,"method":"ping"}));
    assert_eq!(client.reply(15), json!({}));
    assert_eq!(s.panel_status(), initial);

    client.call(7, "aster_set_panel", json!({"setting":"dock"}));
    until("new proposal after disconnect", || s.bridge.waiting());
    click(&s, "Approve Once");
    assert!(client.result(7, true).contains("Dock"));
    assert_eq!(s.panel_status()["layout"], "dock");
    assert!(!s.bridge.waiting());

    // The requester cannot change projects behind the user's back or
    // carry over a request after the desktop selects another profile.
    client.call(8, "aster_switch_workspace", json!({"id":0}));
    until("project switch", || s.bridge.waiting());
    assert_eq!(s.project().id, project);
    assert_eq!(opened(&s), None);
    // Leave a second request part-way through its bounded IPC frame.
    // Cancelling the visible approval alone would let this delayed draft
    // reappear against the newly selected project.
    let mut late = UnixStream::connect(&socket).unwrap();
    let call = serde_json::to_vec(&json!({
        "name":"aster_prepare_task",
        "args":{"role":"Planner","prompt":"Plan an offline test."}
    }))
    .unwrap();
    late.write_all(&(call.len() as u32).to_be_bytes()).unwrap();
    pump(100);
    s.switch_workspace(0).unwrap();
    assert!(client.result(8, false).contains("workspace changed"));
    late.write_all(&call).unwrap();
    late.set_nonblocking(true).unwrap();
    let mut reply = Vec::new();
    until("withdrawal of the delayed request", || {
        match late.read_to_end(&mut reply) {
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => false,
            Err(e) => panic!("delayed request: {e}"),
        }
    });
    let result: Result<String, String> = serde_json::from_slice(&reply[4..]).unwrap();
    assert!(result.unwrap_err().contains("changed"));
    assert!(!s.bridge.waiting());
    client.call(9, "aster_switch_workspace", json!({"id":project}));
    until("explicit switch", || s.bridge.waiting());
    press(&s, shortcut, key::m);
    click(&s, "Approve Once");
    assert!(client.result(9, true).contains("switched"));
    assert_eq!(s.project().id, project);

    // A reused panel must display the source of the proposed text even
    // when its map hook has no reason to discard and rebuild its content.
    s.show_agent_activity();
    pump(65);
    s.minimize();
    let draft = "List the checks needed before our next release.";
    let args = json!({"role":"Reviewer","prompt":draft});
    client.call(10, "aster_prepare_task", args.clone());
    until("draft arrival", || s.bridge.waiting());
    press(&s, shortcut, key::m);
    click(&s, "Approve Once");
    assert!(client.result(10, true).contains("review"));
    assert_eq!(opened(&s), Some(Page::Agents));
    assert_eq!(text_content(&s, "agent-prompt"), draft);
    let note = named(&s, "agent-notice")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(note.text().contains("local MCP client"));
    assert_eq!(s.job_count(project), 0);
    client.call(11, "aster_prepare_task", args);
    until("second draft", || s.bridge.waiting());
    press(&s, shortcut, key::m);
    click(&s, "Approve Once");
    assert!(client.result(11, false).contains("existing draft"));
    client.call(12, "aster_open", json!({"view":"projects"}));
    until("proposal before disconnect", || s.bridge.waiting());
    click(&s, "Disconnect");
    assert!(client.result(12, false).contains("disabled"));
    assert!(!s.bridge.enabled() && !s.bridge.waiting() && !socket.exists());

    // Reopening the same endpoint never restores the prior grants.
    toggle(&s, "Enable Local MCP", true);
    client.call(13, "aster_status", json!({}));
    let reset: Value = serde_json::from_str(&client.result(13, true)).unwrap();
    assert_eq!(reset["request_controls"], false);
    assert_eq!(reset["workspace_names"], false);
    // Test the human approval window with a real timer so that reopening
    // the popup or changing focus cannot restart the original deadline.
    toggle(&s, "Allow Desktop Requests", true);
    desktop_controls(&s, &mut client, folder);
    client.call(16, "aster_set_panel", json!({"setting":"taskbar"}));
    until("proposal deadline", || s.bridge.waiting());
    let start = Instant::now();
    s.close();
    pump(1300);
    press(&s, shortcut, key::m);
    while s.bridge.waiting() && start.elapsed() < Duration::from_secs(33) {
        pump(50);
    }
    assert!(!s.bridge.waiting());
    assert!(start.elapsed() >= Duration::from_secs(29));
    assert!(client.result(16, false).contains("timed out"));
    assert_eq!(s.panel_status()["layout"], "dock");
    toggle(&s, "Enable Local MCP", false);
    assert!(!socket.exists());
    // Desktop controls opened Settings earlier. Retire that English,
    // full-size window before loading the compact Spanish profile; merely
    // raising a live tool keeps its previous size and translated header.
    s.dismiss_all_tools();
    pump(80);

    // Show a translated request inside the compact Settings window. The
    // original draft is plain text. Neither HTML-looking content nor UI
    // words are interpreted, and Decline has initial keyboard focus.
    crate::config::save("language", &json!({"language":"spanish"})).unwrap();
    crate::config::save("settings-window", &json!({"width":700,"height":450})).unwrap();
    crate::locale::initialize();
    s.show_setting("mcp");
    pump(180);
    toggle(&s, "Enable Local MCP", true);
    toggle(&s, "Allow Desktop Requests", true);
    let frame = s.popup.borrow().as_ref().unwrap().surface.clone();
    assert_eq!(
        (frame.allocated_width(), frame.allocated_height()),
        (700, 450)
    );
    let end = button(&s, "mcp-disconnect")
        .translate_coordinates(&frame, 0, 0)
        .unwrap()
        .0;
    let draft = "<b>Aster Settings</b>\nOpen calendar";
    client.call(
        17,
        "aster_prepare_task",
        json!({"role":"Reviewer","prompt":draft}),
    );
    until("Spanish request", || named(&s, "mcp-decline").is_some());
    pump(120);
    let label = named(&s, "mcp-review-action")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(label.text(), "Preparar un borrador editable · Revisión");
    let decline = button(&s, "mcp-decline");
    assert_eq!(decline.label().as_deref(), Some("Rechazar"));
    assert!(decline.is_focus() || decline.has_focus());
    assert_eq!(text_content(&s, "mcp-draft"), draft);
    let once = button(&s, "mcp-allow-once");
    let (x, y) = once.translate_coordinates(&frame, 0, 0).unwrap();
    assert!(
        x + once.allocated_width() < end,
        "Approve replaced Disconnect"
    );
    assert!(y + once.allocated_height() <= frame.allocated_height() - 8);
    screenshot(&s, "mcp-review-es");
    click(&s, "mcp-decline");
    assert!(client.result(17, false).contains("declined"));
    once.clicked();
    assert!(!s.bridge.waiting() && s.bridge.enabled());
    click(&s, "mcp-disconnect");
    assert!(!socket.exists());
    s.close();
    s.window.close();
    pump(100);
}

#[test]
#[ignore = "scripts/test-wayland [--nested] mcp_preferences"]
fn mcp_preferences() {
    let shell = private_shell("mcp-preferences");
    shell.show_setting("mcp");
    pump(180);
    let state = || {
        named(&shell, "mcp-access")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
    };
    assert_eq!(state(), "Off");
    assert!(!named(&shell, "Share Workspace Names")
        .unwrap()
        .is_sensitive());
    assert!(!named(&shell, "Allow Desktop Requests")
        .unwrap()
        .is_sensitive());
    toggle(&shell, "Enable Local MCP", true);
    assert_eq!(state(), "Read Only");
    let requests = named(&shell, "Allow Desktop Requests").unwrap();
    requests.grab_focus();
    toggle(&shell, "Allow Desktop Requests", true);
    assert_eq!(requests, named(&shell, "Allow Desktop Requests").unwrap());
    assert!(requests.has_focus() || requests.is_focus());
    assert_eq!(state(), "Ask Each Time");
    screenshot(&shell, "mcp-preferences");
    click(&shell, "mcp-disconnect");
    assert_eq!(state(), "Off");
    assert!(!shell.bridge.enabled());
    // A late animation signal from the old control cannot silently re-enable
    // an optional grant after the user has chosen Disconnect.
    let names = named(&shell, "Share Workspace Names")
        .unwrap()
        .downcast::<gtk::Switch>()
        .unwrap();
    names.set_active(true);
    pump(75);
    assert!(!names.is_active());
    toggle(&shell, "Enable Local MCP", true);
    assert_eq!(state(), "Read Only");
    toggle(&shell, "Enable Local MCP", false);
    assert!(!shell.bridge.enabled());
    shell.close();
}
