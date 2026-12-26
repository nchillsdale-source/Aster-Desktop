//! Exercise the same GTK buttons, curl transport and JSON boundaries a user
//! sees. The isolated session supplies its own short-lived Ollama fixture.
use super::*;
use crate::config;
use serde_json::Value;
use std::{fs, os::unix::fs::MetadataExt, path::PathBuf};

pub(super) const PROMPT: &str =
    "Review sum_even for empty input and suggest a small regression test.";
pub(super) const EXAMPLE: &str =
    "fn sum_even(values: &[i32]) -> i32 {\n    values.iter().filter(|n| *n % 2 == 0).sum()\n}\n";

pub(super) fn fixture(name: &str) -> PathBuf {
    Path::new("/case/fixture/model").join(name)
}

pub(super) fn body(n: usize) -> Value {
    let path = fixture(&format!("chat-{n}.json"));
    until("captured loopback request", || path.exists());
    let request: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(request["model"], "sample-local:latest");
    assert_eq!(request["truncate"], false);
    assert_eq!(request["shift"], false);
    let messages = request["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages.iter().filter(|m| m["role"] == "system").count(), 1);
    let guide = messages[0]["content"].as_str().unwrap();
    assert!(guide.contains(crate::guidance::MANUAL));
    assert!(guide.contains("[[aster:dock]]") && guide.contains("Ctrl+Alt+W"));
    assert!(!guide.contains("Iterator Lab") && !guide.contains("/case/fixture"));
    request
}

pub(super) fn compose(shell: &Shell, text: &str) {
    until("the local model", || {
        named(shell, "agent-model").is_some_and(|w| w.is_sensitive())
    });
    let menu = named(shell, "agent-model")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert_eq!(menu.active_id().as_deref(), Some("sample-local:latest"));
    assert_eq!(
        menu.model().unwrap().iter_n_children(None),
        1,
        "cloud tags are hidden"
    );
    text_buffer(shell, "agent-prompt").set_text(text);
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn workflow() {
    let shell = private_shell("agent-center-config");
    assert!(fixture("ready").exists());
    let shortcut = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    let dir = Path::new("/case/fixture/home/Projects/iterator-lab");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    for (file, content) in [
        ("Cargo.toml", "[package]\nname = \"iterator-lab\"\n"),
        ("src/lib.rs", EXAMPLE),
        ("src/main.rs", "fn main() {}\n"),
        ("tests/empty.rs", "// not attached\n"),
        ("README.md", "# Iterator lab"),
        (".env", "excluded"),
        ("secrets.json", "excluded"),
    ] {
        fs::write(dir.join(file), content).unwrap();
    }
    if env::var("ASTER_EXPORT_TOUR").as_deref() == Ok("2") {
        project_tour::record(&shell, dir);
        return;
    }
    shell.open_project(dir, "Iterator Lab").unwrap();
    let id = shell.project().id;
    let mut access = shell.project().access;
    access.local_ai = false;
    shell.edit_workspace(id, "Iterator Lab", access).unwrap();

    // Inventory does not require a model. Disabling AI must stop even a
    // background model list fetch. Hidden and sensitive names stay absent.
    press(&shell, shortcut, key::a);
    assert_eq!(opened(&shell), Some(Page::Agents));
    assert!(named(&shell, "agent-prompt").is_none());
    click(&shell, "Project overview");
    until("offline inventory", || {
        named(&shell, "agent-overview").is_some()
    });
    let report = text_content(&shell, "agent-overview");
    assert!(report.contains("Rust") && report.contains("src/lib.rs"));
    for fragment in [".env", "secrets.json", "fn sum_even", "not attached"] {
        assert!(!report.contains(fragment));
    }
    assert!(!fixture("tags-1").exists());
    shell.close();
    shell.show(Page::Assistant);
    // An AI-disabled project still has offline desktop controls. Opening
    // them must never start model discovery.
    assert_eq!(opened(&shell), Some(Page::Assistant));
    assert!(named(&shell, "assistant-prompt").is_some());
    assert!(!fixture("tags-1").exists());
    shell.close();
    access.local_ai = true;
    access.local_context = crate::assistant::ollama::ContextWindow::SixteenK;
    access.keep_results = true;
    access.files = true;
    shell.edit_workspace(id, "Iterator Lab", access).unwrap();
    if let Some(toast) = shell.toast.upgrade() {
        toast.hide();
    }
    // An Activity deep link does not contact Ollama. The first visit to
    // New task must load models without requiring a manual Refresh click.
    shell.show_agent_activity();
    pump(65);
    assert!(!fixture("tags-1").exists());
    click(&shell, "agent-new");
    compose(&shell, PROMPT);
    click(&shell, "Reviewer");
    screenshot(&shell, "agents");
    click(&shell, "Project overview");
    until("refreshed inventory", || {
        named(&shell, "agent-overview").is_some()
    });
    screenshot(&shell, "agent-overview");
    click(&shell, "Choose file");
    assert!(named(&shell, "agent-file-secrets.json").is_none());
    // Unmap before the main loop can start the queued file read. A restored
    // panel must offer the picker again, without a hidden read or spinner.
    let mut panel = button(&shell, "agent-file-src/lib.rs").upcast::<gtk::Widget>();
    while !panel.style_context().has_class("agent-center") {
        panel = panel.parent().unwrap();
    }
    button(&shell, "agent-file-src/lib.rs").clicked();
    panel.hide();
    pump(80);
    panel.show();
    pump(80);
    assert!(named(&shell, "agent-preview").is_none());
    let search = named(&shell, "agent-file-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    search.set_text("lib.rs");
    assert!(named(&shell, "agent-file-src/main.rs").is_none());
    click(&shell, "agent-file-src/lib.rs");
    until("source preview", || {
        named(&shell, "agent-preview").is_some()
    });
    assert_eq!(text_content(&shell, "agent-preview"), EXAMPLE);
    click(&shell, "Attach file");
    click(&shell, "Review task");
    let approved = text_content(&shell, "agent-request");
    assert!(approved.starts_with("Review the supplied material"));
    assert!(approved.contains(PROMPT) && approved.ends_with(EXAMPLE));
    assert!(!approved.contains("not attached"));
    assert!(!fixture("chat-1.json").exists());
    screenshot(&shell, "agent-review");
    press(&shell, Mod::empty(), key::F1);
    assert_eq!(opened(&shell), Some(Page::Guide(true)));
    assert!(named(&shell, "aster-guide").is_some());
    screenshot(&shell, "aster-guide");
    let input = shell.guide_search.upgrade().unwrap();
    press(&shell, Mod::CONTROL_MASK, key::f);
    assert!(input.is_focus());
    input.set_text("no-such-documentation-topic");
    assert!(named(&shell, "guide-empty").unwrap().is_mapped());
    input.set_text("wifi");
    assert!(named(&shell, "guide-empty").is_none());
    screenshot(&shell, "guide-search");
    click(&shell, "guide-inspect");
    let prompt = named(&shell, "guide-prompt")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(prompt.text().contains("[[aster:network]]"));
    assert!(prompt.text().contains(crate::guidance::MANUAL));
    assert!(!prompt.text().contains("/case/fixture"));
    click(&shell, "guide-inspect");
    assert_eq!(input.text().as_str(), "wifi");
    press(&shell, Mod::empty(), key::Escape);
    assert!(input.text().is_empty());
    click(&shell, "Back from Aster guide");
    assert_eq!(text_content(&shell, "agent-request"), approved);
    fs::write(dir.join("src/lib.rs"), "edited after review").unwrap();

    // Hold a real curl open while a second task is queued. Cancellation
    // of the queued item must never reach the network or cancel the first.
    fs::write(fixture("pause-1"), "").unwrap();
    click(&shell, "Run task");
    let first = body(1);
    assert_eq!(first["options"]["num_ctx"], 16384);
    assert_eq!(first["messages"][1]["content"], approved);
    assert_eq!(shell.job_count(id), 1);
    assert!(shell.archive_workspace(id).is_err());
    let mut denied = access;
    denied.local_ai = false;
    assert!(shell.edit_workspace(id, "Iterator Lab", denied).is_err());
    click(&shell, "agent-new");
    click(&shell, "Debugger");
    compose(&shell, "Explain a failing assertion.");
    click(&shell, "Review task");
    click(&shell, "Run task");
    assert_eq!(shell.job_count(id), 2);
    assert!(!fixture("chat-2.json").exists());
    // Activity must target the queued ID even when a different task is
    // running. After cancellation, keyboard focus goes to a safe control.
    click(&shell, "agent-activity");
    assert_eq!(
        button(&shell, "activity-stop-1").label().as_deref(),
        Some("Stop")
    );
    let queued = button(&shell, "activity-stop-2");
    assert_eq!(queued.label().as_deref(), Some("Cancel"));
    queued.grab_focus();
    click(&shell, "activity-stop-2");
    assert!(named(&shell, "activity-stop-2").is_none());
    assert!(button(&shell, "activity-settings").is_focus());
    queued.clicked();
    assert_eq!(shell.job_count(id), 1);
    assert!(!fixture("chat-2.json").exists());

    // The approved request belongs to Iterator Lab even if Home is now
    // visible. A task from Home may wait in the same queue with its own ID.
    shell.switch_workspace(0).unwrap();
    press(&shell, shortcut, key::a);
    compose(&shell, "Plan the next milestone.");
    assert!(named(&shell, "agent-job-1").is_none());
    click(&shell, "Review task");
    click(&shell, "Run task");
    assert_eq!(shell.agents.count(None), 2);
    assert!(!fixture("chat-2.json").exists());
    fs::write(fixture("pause-2"), "").unwrap();
    fs::remove_file(fixture("pause-1")).unwrap();
    let second = body(2);
    // Home keeps its own budget even though the request waited behind
    // another workspace and was picked up by the same dispatcher.
    assert_eq!(second["options"]["num_ctx"], 8192);
    assert!(second["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("Home, without a project folder"));
    assert!(!second.to_string().contains("fn sum_even"));
    assert_eq!(shell.job_count(id), 0);
    click(&shell, "Stop task");
    assert_eq!(shell.agents.count(None), 0);
    fs::remove_file(fixture("pause-2")).unwrap();
    assert!(!config::directory_for(0).join("agent-history.json").exists());

    shell.switch_workspace(id).unwrap();
    if let Some(toast) = shell.toast.upgrade() {
        toast.hide();
    }
    press(&shell, shortcut, key::a);
    click(&shell, "agent-job-1");
    assert!(named(&shell, "agent-answer").is_some());
    assert!(named(&shell, "aster-suggestion").is_none());
    assert_eq!(shell.panel_status()["layout"], "taskbar");
    screenshot(&shell, "agent-result");
    click(&shell, "Copy task result");
    let clipboard = shell.window.clipboard(&gdk::SELECTION_CLIPBOARD);
    let copy = clipboard.wait_for_text().unwrap();
    assert!(copy.contains("**zero**") && !copy.contains("[[aster:"));
    shell.close();

    let history = config::directory_for(id).join("agent-history.json");
    assert_eq!(fs::metadata(&history).unwrap().mode() & 0o777, 0o600);
    let saved = fs::read_to_string(&history).unwrap();
    assert!(saved.contains(PROMPT) && !saved.contains("values.iter()"));
    // Restore from a saved record rather than a parked GTK view.
    shell.agents.forget(id);
    press(&shell, shortcut, key::a);
    click(&shell, "agent-job-1");
    click(&shell, "Reuse task");
    assert_eq!(text_content(&shell, "agent-prompt"), PROMPT);
    click(&shell, "Review task");
    assert!(!text_content(&shell, "agent-request").contains(EXAMPLE));
    click(&shell, "Edit task");
    click(&shell, "Clear");
    // Block the atomic writer in this disposable profile. The user must
    // still see the saved task and have a way to retry deleting it.
    click(&shell, "agent-job-1");
    let blocker = history.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir(&blocker).unwrap();
    click(&shell, "agent-remove-result");
    assert!(named(&shell, "agent-notice").is_some());
    assert!(named(&shell, "agent-answer").is_some());
    assert_eq!(fs::read_to_string(&history).unwrap(), saved);
    fs::remove_dir(blocker).unwrap();
    click(&shell, "agent-remove-result");
    assert!(named(&shell, "agent-job-1").is_none());
    assert!(!fs::read_to_string(&history).unwrap().contains(PROMPT));
    shell.close();

    // Two chat exchanges each receive exactly one fresh guide. Clear
    // drops the conversation but never the embedded operator instructions.
    shell.show(Page::Assistant);
    until("assistant discovery", || !shell.assistant.busy(id));
    // Successful discovery must never divert a desktop request to Ollama.
    // Switching to Desktop only also handles unknown input entirely locally.
    text_buffer(&shell, "assistant-prompt").set_text("Switch my wallpaper to Northlight.");
    assert_eq!(
        button(&shell, "assistant-send").label().as_deref(),
        Some("Review")
    );
    click(&shell, "assistant-send");
    assert!(named(&shell, "assistant-action-review").is_some());
    click(&shell, "assistant-action-back");
    assert_eq!(
        button(&shell, "assistant-send").label().as_deref(),
        Some("Review")
    );
    let menu = || {
        named(&shell, "assistant-destination")
            .unwrap()
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
    };
    let original = menu().active_id().unwrap();
    menu().set_active(Some(0));
    pump(60);
    assert!(menu().active_id().is_none());
    text_buffer(&shell, "assistant-prompt").set_text("What is recursion?");
    click(&shell, "assistant-send");
    assert!(!shell.assistant.busy(id));
    assert!(menu().set_active_id(Some(&original)));
    pump(60);
    text_buffer(&shell, "assistant-prompt").set_text("/aster unknown action");
    click(&shell, "assistant-send");
    assert!(!shell.assistant.busy(id));
    assert!(!fixture("chat-3.json").exists());
    for n in 3..=5 {
        if n == 5 {
            let chat = config::directory_for(id).join("assistant-history.json");
            let saved = fs::read(&chat).unwrap();
            let blocker = chat.with_extension(format!("{}.tmp", std::process::id()));
            fs::create_dir(&blocker).unwrap();
            click(&shell, "Clear this chat");
            assert!(named(&shell, "assistant-reply-heading").is_some());
            assert_eq!(fs::read(&chat).unwrap(), saved);
            fs::remove_dir(blocker).unwrap();
            click(&shell, "Clear this chat");
            assert!(named(&shell, "assistant-reply-heading").is_none());
            assert_eq!(fs::read_to_string(&chat).unwrap().trim(), "[]");
        }
        text_buffer(&shell, "assistant-prompt").set_text("How do I switch to the Dock?");
        click(&shell, "Send");
        until("chat reply", || !shell.assistant.busy(id));
        let request = body(n);
        assert_eq!(request["options"]["num_ctx"], 16384);
        assert_eq!(
            request["messages"].as_array().unwrap().len(),
            if n == 4 { 4 } else { 2 }
        );
        assert!(named(&shell, "aster-suggestion").is_some());
    }
    let chat = config::directory_for(id).join("assistant-history.json");
    assert_eq!(fs::metadata(&chat).unwrap().mode() & 0o777, 0o600);
    assert!(!fs::read_to_string(&chat)
        .unwrap()
        .contains("Using Aster Desktop"));
    assert_eq!(shell.panel_status()["layout"], "taskbar");
    click(&shell, "Copy reply as Markdown");
    let answer = clipboard.wait_for_text().unwrap();
    assert!(answer.contains("Dock") && !answer.contains("[[aster:"));
    let detached = button(&shell, "aster-suggestion");
    click(&shell, "aster-suggestion");
    assert_eq!(shell.panel_status()["layout"], "dock");
    assert_eq!(opened(&shell), None);
    detached.clicked();
    shell.show_agent_activity();
    pump(65);
    let labels = activity_labels(&shell);
    // Only the actual click counts. Rendering three suggestions and replaying
    // a detached control must not produce additional entries.
    assert_eq!(labels.iter().filter(|s| *s == "Switch to Dock").count(), 1);
    assert_eq!(
        labels
            .iter()
            .filter(|s| s.starts_with("Ollama suggestion"))
            .count(),
        1
    );
    shell.close();
    access.keep_results = false;
    shell.edit_workspace(id, "Iterator Lab", access).unwrap();
    for record in [history, chat] {
        assert_eq!(fs::read_to_string(record).unwrap().trim(), "[]");
    }
    if !shell.nested {
        // The preview is a normal, resizable Plasma window. Shrink it
        // while the draft is open. The review footer must stay above the
        // Dock, and opening the guide must leave the draft intact.
        press(&shell, shortcut, key::a);
        compose(&shell, PROMPT);
        shell.window.resize(760, 560);
        pump(220);
        let check = |name: &str| {
            let widget = all_widgets(&shell)
                .into_iter()
                .find(|w| {
                    w.is_mapped()
                        && (w.widget_name() == name
                            || w.downcast_ref::<gtk::Button>()
                                .is_some_and(|b| b.label().as_deref() == Some(name)))
                })
                .unwrap_or_else(|| panic!("missing {name}"));
            let (x, y) = widget.translate_coordinates(&shell.window, 0, 0).unwrap();
            assert!(
                x >= 0 && x + widget.allocated_width() <= shell.window.allocated_width(),
                "{name} outside window"
            );
            assert!(
                y >= 0
                    && y + widget.allocated_height()
                        <= shell.window.allocated_height() - shell.taskbar().height(),
                "{name} overlaps Dock"
            );
        };
        check("Review task");
        screenshot(&shell, "agents-compact");
        handoffs::review_step(&shell, "Review task", "agent-submit", "Edit task");
        check("Run task");
        press(&shell, Mod::empty(), key::F1);
        check("aster-guide");
        press(&shell, Mod::empty(), key::F1);
        assert!(text_content(&shell, "agent-request").contains(PROMPT));
        shell.close();
        press(&shell, shortcut, key::m);
        check("Enable local MCP");
        screenshot(&shell, "local-mcp-compact");
        shell.close();
    }
    shell.window.close();
    pump(100);
}
