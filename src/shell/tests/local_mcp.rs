//! Native controls, the real stdio process, a private Unix socket and GTK.
//! No AI service, client account, host session or third-party SDK is used.
use super::*;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::MetadataExt,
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
    toggle(&s, "Enable local MCP", true);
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
    toggle(&s, "Share workspace names", true);
    client.call(5, "aster_workspaces", json!({}));
    let list = client.result(5, true);
    assert!(list.contains("Embedding Lab") && !list.contains("private-lab"));
    toggle(&s, "Allow desktop requests", true);
    screenshot(&s, "local-mcp");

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
    click(&s, "Approve once");
    assert!(client.result(7, true).contains("Dock"));
    assert_eq!(s.panel_status()["layout"], "dock");
    assert!(!s.bridge.waiting());

    // The requester cannot change projects behind the user's back or
    // carry over a request after the desktop selects another profile.
    client.call(8, "aster_switch_workspace", json!({"id":0}));
    until("project switch", || s.bridge.waiting());
    assert_eq!(s.project().id, project);
    assert_eq!(opened(&s), None);
    s.switch_workspace(0).unwrap();
    assert!(client.result(8, false).contains("workspace changed"));
    assert!(!s.bridge.waiting());
    client.call(9, "aster_switch_workspace", json!({"id":project}));
    until("explicit switch", || s.bridge.waiting());
    press(&s, shortcut, key::m);
    click(&s, "Approve once");
    assert!(client.result(9, true).contains("switched"));
    assert_eq!(s.project().id, project);

    let draft = "List the checks needed before our next release.";
    let args = json!({"role":"Reviewer","prompt":draft});
    client.call(10, "aster_prepare_task", args.clone());
    until("draft arrival", || s.bridge.waiting());
    press(&s, shortcut, key::m);
    click(&s, "Approve once");
    assert!(client.result(10, true).contains("review"));
    assert_eq!(opened(&s), Some(Page::Agents));
    assert_eq!(text_content(&s, "agent-prompt"), draft);
    assert_eq!(s.job_count(project), 0);
    client.call(11, "aster_prepare_task", args);
    until("second draft", || s.bridge.waiting());
    press(&s, shortcut, key::m);
    click(&s, "Approve once");
    assert!(client.result(11, false).contains("existing draft"));
    client.call(12, "aster_open", json!({"view":"projects"}));
    until("proposal before disconnect", || s.bridge.waiting());
    click(&s, "Disconnect");
    assert!(client.result(12, false).contains("disabled"));
    assert!(!s.bridge.enabled() && !s.bridge.waiting() && !socket.exists());

    // Reopening the same endpoint never restores the prior grants.
    toggle(&s, "Enable local MCP", true);
    client.call(13, "aster_status", json!({}));
    let reset: Value = serde_json::from_str(&client.result(13, true)).unwrap();
    assert_eq!(reset["request_controls"], false);
    assert_eq!(reset["workspace_names"], false);
    // Test the human approval window with a real timer so that reopening
    // the popup or changing focus cannot restart the original deadline.
    toggle(&s, "Allow desktop requests", true);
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
    toggle(&s, "Enable local MCP", false);
    assert!(!socket.exists());
    s.close();
    s.window.close();
    pump(100);
}
