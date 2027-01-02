//! Exercise both Phase 3 entry points through real mapped controls. All
//! providers, workspaces and credentials belong to the disposable session.
use super::*;
use crate::{config, panel::Adjustment};
use serde_json::Value;

fn select(shell: &Shell, menu: &str, value: &str) {
    let combo = named(shell, menu)
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert!(combo.set_active_id(Some(value)));
    pump(80);
}

fn prompt(shell: &Shell, value: &str) {
    text_buffer(shell, "assistant-prompt").set_text(value);
    pump(20);
}

fn status(shell: &Shell) -> String {
    named(shell, "agent-client-status")
        .and_then(|w| w.downcast::<gtk::Label>().ok())
        .map_or_else(String::new, |w| w.text().to_string())
}

/// Compare the complete pointer targets before and after rebuilding the
/// footer. A double-click on Review must never land on its approval.
pub(super) fn review_step(shell: &Shell, review: &str, approve: &str, back: &str) {
    let bounds = |id| {
        let button = button(shell, id);
        let x = button
            .translate_coordinates(&shell.focus_host(), 0, 0)
            .unwrap()
            .0;
        assert!(button.allocated_width() > 1);
        (x, x + button.allocated_width())
    };
    let (left, right) = bounds(review);
    click(shell, review);
    let (start, end) = bounds(approve);
    assert!(
        right <= start || end <= left,
        "{approve} overlaps the previous {review} button"
    );
    let safe = button(shell, back);
    assert!(
        safe.is_focus() || safe.has_focus(),
        "Expected focus on {back}"
    );
}

#[test]
#[ignore = "requires scripts/test-wayland and a disposable session"]
fn desktop_commands() {
    let shell = private_shell("desktop-commands");
    let mut access = shell.project().access;
    access.local_ai = false;
    shell.edit_workspace(0, "Home", access).unwrap();
    shell.adjust_panel(Adjustment::Taskbar);
    shell.show(Page::Assistant);
    pump(100);
    assert!(!shell.assistant.busy(0));
    // A transfer must not hide the only editable copy when both AI
    // destinations are disabled. Offline desktop actions still work.
    prompt(&shell, "Keep this draft available");
    click(&shell, "assistant-task");
    assert_eq!(opened(&shell), Some(Page::Assistant));
    assert_eq!(
        text_content(&shell, "assistant-prompt"),
        "Keep this draft available"
    );
    click(&shell, "Clear This Chat");
    if let Some(toast) = shell.toast.upgrade() {
        toast.hide();
    }

    click(&shell, "assistant-actions");
    screenshot(&shell, "desktop-commands");
    let example = "Change my taskbar to a centered Dock";
    click(&shell, example);
    assert_eq!(text_content(&shell, "assistant-prompt"), example);
    let before = shell.panel_status();
    review_step(
        &shell,
        "assistant-send",
        "assistant-action-approve",
        "assistant-action-back",
    );
    assert!(named(&shell, "assistant-action-review").is_some());
    let detached = button(&shell, "assistant-action-approve");
    assert_eq!(shell.panel_status(), before);
    screenshot(&shell, "desktop-review");
    // A queued activation may arrive while the original card remains
    // mapped underneath another Aster tool.
    shell.show(Page::Palette);
    until("palette over command review", || {
        shell
            .palette_search
            .upgrade()
            .is_some_and(|entry| entry.has_focus())
    });
    assert!(detached.is_mapped() && !shell.in_front(&detached));
    detached.clicked();
    assert_eq!(shell.panel_status(), before);
    shell.show(Page::Assistant);
    until("return to command review", || {
        shell.sensitive_action(&detached)
    });
    click(&shell, "assistant-action-back");
    assert_eq!(text_content(&shell, "assistant-prompt"), example);
    detached.clicked();
    assert_eq!(shell.panel_status(), before);
    click(&shell, "assistant-send");
    click(&shell, "assistant-action-approve");
    assert_eq!(shell.panel_status()["layout"], "dock");
    assert_eq!(shell.taskbar().root.halign(), gtk::Align::Center);

    shell.show(Page::Assistant);
    pump(100);
    assert!(text_content(&shell, "assistant-prompt").is_empty());
    for unknown in [
        "Run a command",
        "/aster run an arbitrary shell command",
        "Open workspace never-opened",
    ] {
        prompt(&shell, unknown);
        click(&shell, "assistant-send");
        assert!(named(&shell, "assistant-action-review").is_none());
        assert_eq!(text_content(&shell, "assistant-prompt"), unknown);
        assert!(!shell.assistant.busy(0));
    }
    prompt(&shell, "/aster show me which agents are currently working");
    click(&shell, "assistant-send");
    click(&shell, "assistant-action-approve");
    assert_eq!(opened(&shell), Some(Page::Agents));
    assert_eq!(shell.agents.count(None), 0);
    let labels = activity_labels(&shell);
    assert_eq!(labels.iter().filter(|s| *s == "Center Dock").count(), 1);
    assert!(labels.iter().any(|s| s == "Open Agent Activity"));
    assert!(!labels
        .iter()
        .any(|s| s == "Apply Once" || s.contains(example)));
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland and its local CLI fixture"]
fn client_review() {
    assert_eq!(env::var("ANTHROPIC_API_KEY").as_deref(), Ok("fixture-only"));
    crate::clients::take_session_keys();
    for key in ["ANTHROPIC_API_KEY", "CODEX_API_KEY", "GEMINI_API_KEY"] {
        assert!(env::var_os(key).is_none());
    }
    let shell = private_shell("handoff");
    let folder = Path::new("/case/fixture/home/Projects/PRIVATE_CONTEXT");
    std::fs::create_dir_all(folder).unwrap();
    shell.open_project(folder, "Iterator Lab").unwrap();
    let id = shell.project().id;
    assert!(!shell.project().access.external_ai);
    shell
        .assistant
        .sample("PRIVATE_CONTEXT", "Earlier private reply.");
    shell.show(Page::Assistant);
    pump(80);
    let question = "Suggest a Rust test for an iterator with no even values.";
    prompt(&shell, question);
    click(&shell, "assistant-task");
    assert_eq!(opened(&shell), Some(Page::Agents));
    assert_eq!(text_content(&shell, "agent-prompt"), question);
    // A second transfer cannot overwrite a pending request, even if it
    // comes from the same project.
    shell.show(Page::Assistant);
    pump(80);
    assert!(text_content(&shell, "assistant-prompt").is_empty());
    assert!(!button(&shell, "assistant-send").is_sensitive());
    let other = "Keep my second draft separate";
    prompt(&shell, other);
    click(&shell, "assistant-task");
    assert_eq!(opened(&shell), Some(Page::Assistant));
    assert_eq!(text_content(&shell, "assistant-prompt"), other);
    shell.show(Page::Agents);
    agent_center::active_center(&shell);
    assert_eq!(text_content(&shell, "agent-prompt"), question);
    select(&shell, "agent-client", "claude");
    assert!(!button(&shell, "Review Task").is_sensitive());
    assert!(named(&shell, "agent-client-check").is_none());
    click(&shell, "agent-client-permissions");
    click(&shell, "workspace-external-ai");
    click(&shell, "workspace-history");
    click(&shell, "workspace-save");
    assert!(shell.project().access.external_ai && shell.project().access.keep_results);
    assert_eq!(opened(&shell), Some(Page::Agents));
    agent_center::active_center(&shell);
    // Copy is a separate reviewed operation. No provider or job is started
    // and the clipboard stays untouched until the second click.
    select(&shell, "agent-client", "antigravity");
    until("missing or unsupported local client", || {
        button(&shell, "agent-client-check").is_sensitive()
    });
    assert!(!button(&shell, "Review Task").is_sensitive());
    let clipboard = shell.window.clipboard(&gdk::SELECTION_CLIPBOARD);
    clipboard.set_text("prior");
    review_step(
        &shell,
        "agent-review-copy",
        "agent-copy-prompt",
        "Edit Task",
    );
    let manual = text_content(&shell, "agent-copy-text");
    assert!(manual.contains(question) && !manual.contains("PRIVATE_CONTEXT"));
    assert_eq!(clipboard.wait_for_text().unwrap().as_str(), "prior");
    assert!(named(&shell, "agent-submit").is_none());
    let copy = button(&shell, "agent-copy-prompt");
    shell.show(Page::Assistant);
    until("Assistant covers Copy Prompt", || {
        opened(&shell) == Some(Page::Assistant) && shell.focus_host().is_active()
    });
    assert!(copy.is_mapped());
    copy.clicked();
    assert_eq!(clipboard.wait_for_text().unwrap().as_str(), "prior");
    shell.show(Page::Agents);
    agent_center::active_center(&shell);
    click(&shell, "agent-copy-prompt");
    assert_eq!(clipboard.wait_for_text().unwrap().as_str(), manual);
    assert_eq!(shell.agents.count(None), 0);
    assert_eq!(text_content(&shell, "agent-prompt"), question);
    select(&shell, "agent-client", "claude");
    until("client reprobe", || {
        button(&shell, "agent-client-check").is_sensitive()
    });
    click(&shell, "agent-client-check");
    until("local client check", || {
        button(&shell, "agent-client-check").is_sensitive()
    });
    assert!(
        button(&shell, "Review Task").is_sensitive(),
        "{}",
        status(&shell)
    );
    assert_eq!(text_content(&shell, "agent-prompt"), question);
    if let Some(toast) = shell.toast.upgrade() {
        toast.hide();
    }
    screenshot(&shell, "client-draft");
    review_step(&shell, "Review Task", "agent-submit", "Edit Task");
    let request = text_content(&shell, "agent-request");
    assert!(request.contains(question) && request.contains("Using Aster Desktop"));
    for forbidden in [
        "PRIVATE_CONTEXT",
        "Earlier private",
        "/case/fixture",
        "fixture-only",
    ] {
        assert!(!request.contains(forbidden));
    }
    screenshot(&shell, "client-review");
    let stale = button(&shell, "agent-submit");
    shell.show(Page::Assistant);
    until("Assistant covers Send", || {
        opened(&shell) == Some(Page::Assistant) && shell.focus_host().is_active()
    });
    assert!(stale.is_mapped());
    stale.clicked();
    assert_eq!(shell.agents.count(None), 0);
    shell.show(Page::Agents);
    agent_center::active_center(&shell);
    click(&shell, "Edit Task");
    stale.clicked();
    assert_eq!(shell.agents.count(None), 0);
    click(&shell, "Review Task");
    assert_eq!(text_content(&shell, "agent-request"), request);
    let layout = shell.panel_status()["layout"].clone();
    click(&shell, "Send to Claude Code");
    until("text-only reply", || shell.agents.count(None) == 0);
    let saved: Value = config::load_for(id, "agent-history");
    assert_eq!(saved[0]["status"], "Completed", "{saved}");
    assert_eq!(saved[0]["client"], "claude");
    assert_eq!(saved[0]["attachments"], 0);
    assert!(saved[0]["answer"]
        .as_str()
        .unwrap()
        .contains("[[aster:dock]]"));
    assert!(named(&shell, "agent-answer").is_some());
    assert!(named(&shell, "aster-suggestion").is_none());
    assert_eq!(shell.panel_status()["layout"], layout);
    screenshot(&shell, "client-result");

    // The second task waits for cancellation. A workspace switch must
    // neither redirect the request nor accidentally expose its prompt.
    click(&shell, "Reuse Task");
    assert_eq!(text_content(&shell, "agent-prompt"), question);
    text_buffer(&shell, "agent-prompt").set_text("HOLD_TASK");
    click(&shell, "Review Task");
    click(&shell, "agent-submit");
    assert_eq!(shell.agents.count(Some(id)), 1);
    let mut access = shell.project().access;
    access.external_ai = false;
    assert!(shell.edit_workspace(id, "Iterator Lab", access).is_err());
    shell.switch_workspace(0).unwrap();
    assert!(shell.agents.activity().contains("Claude Code"));
    assert!(!shell.agents.activity().contains("HOLD_TASK"));
    assert_eq!(shell.agents.count(Some(0)), 0);
    shell.switch_workspace(id).unwrap();
    shell.show(Page::Agents);
    agent_center::active_center(&shell);
    click(&shell, "Stop Task");
    until("cancelled task", || shell.agents.count(None) == 0);
    shell.edit_workspace(id, "Iterator Lab", access).unwrap();
    shell.show(Page::Agents);
    agent_center::active_center(&shell);
    click(&shell, "agent-new");
    assert!(named(&shell, "agent-client-permissions").is_some());
    assert!(!button(&shell, "Review Task").is_sensitive());
    shell.window.close();
}
