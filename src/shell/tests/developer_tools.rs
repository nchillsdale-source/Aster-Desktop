//! Drive the same Debugger entry points that GTK actions and the desktop
//! shortcut use, exclusively on the disposable display and loopback fixture.
use super::agent_center::{body, fixture};
use super::*;
use crate::config;

fn recent_preference(shell: &Shell) -> gtk::CheckButton {
    // On native Wayland a mapped Settings window may still be waiting for
    // its first keyboard enter. Don't send the next shortcut ahead of it.
    until("focused AI Tools", || {
        (!shell.nested || shell.focus_host().is_active())
            && named(shell, "settings-terminal-recent").is_some()
    });
    named(shell, "settings-terminal-recent")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap()
}

#[track_caller]
fn editor(shell: &Shell) -> gtk::TextView {
    let line = std::panic::Location::caller().line();
    let why = format!("focused Debugger with local model from line {line}");
    until(&why, || {
        // GtkWindow remembers a focused widget even when the compositor
        // has not yet routed keyboard input to the new toplevel.
        opened(shell) == Some(Page::Agents)
            && shell.focus_host().is_active()
            && named(shell, "agent-model").is_some_and(|w| w.is_sensitive())
            && named(shell, "agent-prompt").is_some_and(|w| w.is_focus())
    });
    assert!(button(shell, "Debugger")
        .style_context()
        .has_class("chosen"));
    let prompt = named(shell, "agent-prompt")
        .unwrap()
        .downcast::<gtk::TextView>()
        .unwrap();
    let buffer = prompt.buffer().unwrap();
    assert_eq!(buffer.cursor_position(), buffer.char_count());
    assert!(!buffer.has_selection());
    prompt
}

fn check_width(shell: &Shell, names: &[&str]) {
    let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
    for &name in names {
        let item = named(shell, name).unwrap();
        let (left, _) = item.translate_coordinates(&frame, 0, 0).unwrap();
        let right = left + item.allocated_width();
        assert!(
            left >= 0 && right <= frame.allocated_width(),
            "{name} occupies {left}..{right} in a {} px frame",
            frame.allocated_width()
        );
    }
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn workflow() {
    let shell = private_shell("developer-tools");
    assert!(fixture("ready").is_file());
    let desktop = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    let drawer = Mod::CONTROL_MASK | Mod::SHIFT_MASK;
    let error = "Export failed — cannot write report.pdf\nStorage is full.";
    let clipboard = shell.window.clipboard(&gdk::SELECTION_CLIPBOARD);
    clipboard.set_text(error);

    // A disabled workspace must not even ask Ollama which models it has.
    let mut access = shell.project().access;
    access.local_ai = false;
    shell.edit_workspace(0, "Home", access).unwrap();
    press(&shell, desktop, key::j);
    assert!(named(&shell, "agent-prompt").is_none());
    assert!(!shell.agents.handoff(0).draft);
    assert!(!fixture("tags-1").exists());
    access.local_ai = true;
    shell.edit_workspace(0, "Home", access).unwrap();
    shell.show_setting("ai-tools");
    let recent = recent_preference(&shell);
    assert!(!recent.is_active());
    assert!(!fixture("tags-1").exists());
    click(&shell, "open-troubleshoot");
    let prompt = editor(&shell);
    let template = text_content(&shell, "agent-prompt");
    assert!(template.ends_with('\n') && !template.contains(error));
    assert!(named(&shell, "agent-notice").is_some());
    assert!(!button(&shell, "agent-review-task").is_sensitive());
    assert!(!fixture("chat-1.json").exists());

    // An ordinary GTK paste must append below the editable guidance, not
    // overwrite it or consume the clipboard automatically on entry.
    prompt.emit_by_name::<()>("paste-clipboard", &[]);
    let pasted = format!("{template}{error}");
    until("explicit clipboard paste", || {
        text_content(&shell, "agent-prompt") == pasted
    });
    assert!(button(&shell, "agent-review-task").is_sensitive());
    if let Some(toast) = shell.toast.upgrade() {
        toast.hide();
    }
    screenshot(&shell, "debugger-draft");
    check_width(&shell, &["agent-prompt", "agent-review-task"]);
    let long = format!("{pasted}\n{}", "a".repeat(4096));
    let buffer = prompt.buffer().unwrap();
    buffer.set_text(&long);
    pump(100);
    check_width(&shell, &["agent-prompt", "agent-review-task"]);
    buffer.set_text(&pasted);
    shell.troubleshoot("replacement must be rejected");
    assert_eq!(text_content(&shell, "agent-prompt"), pasted);
    click(&shell, "agent-review-task");
    check_width(&shell, &["agent-request", "agent-submit"]);
    let approved = text_content(&shell, "agent-request");
    assert!(approved.ends_with(&pasted));
    assert!(approved.contains("Diagnose the reported issue"));
    assert!(!fixture("chat-1.json").exists());
    assert_eq!(shell.job_count(0), 0);
    click(&shell, "Edit Task");
    let retired = text_buffer(&shell, "agent-prompt");
    click(&shell, "Clear");
    retired.set_text("delayed paste into a closed editor");
    assert!(text_content(&shell, "agent-prompt").is_empty());
    assert!(!shell.agents.handoff(0).draft);
    assert!(named(&shell, "agent-notice").is_none());

    // The CLI action and desktop chord stage an empty template even if
    // the user has opted into recent text inside the drawer.
    shell.present("troubleshoot");
    editor(&shell);
    assert_eq!(text_content(&shell, "agent-prompt"), template);
    click(&shell, "Clear");
    shell.dismiss_all_tools();
    shell.terminal();
    until("active terminal", || shell.terminal.focused());
    shell.terminal.test_diagnostic(false);
    press(&shell, drawer, key::J);
    editor(&shell);
    assert_eq!(text_content(&shell, "agent-prompt"), template);
    click(&shell, "Clear");
    shell.terminal.hide();
    shell.show_setting("ai-tools");
    let recent = recent_preference(&shell);
    recent.set_active(true);
    assert!(config::load::<bool>("terminal-recent-lines"));
    press(&shell, desktop, key::j);
    editor(&shell);
    assert_eq!(text_content(&shell, "agent-prompt"), template);
    click(&shell, "Clear");
    shell.terminal();
    until("terminal with recent opt-in", || shell.terminal.focused());
    press(&shell, drawer, key::J);
    editor(&shell);
    assert!(text_content(&shell, "agent-prompt").contains("diagnostic-374"));
    click(&shell, "Clear");
    shell.terminal.hide();
    recent.set_active(false);
    assert!(!config::load::<bool>("terminal-recent-lines"));
    shell.terminal();
    until("terminal selection", || shell.terminal.focused());
    shell.terminal.test_diagnostic(true);
    press(&shell, drawer, key::J);
    editor(&shell);
    let saved = text_content(&shell, "agent-prompt");
    assert!(saved.contains("diagnostic-374"));
    assert_eq!(clipboard.wait_for_text().as_deref(), Some(error));

    // A second workspace starts clean. Only Run may send that workspace's
    // reviewed error and no part of Home's terminal or previous paste.
    let dir = Path::new("/case/fixture/home/Projects/diagnostics");
    std::fs::create_dir_all(dir).unwrap();
    shell.open_project(dir, "Diagnostics").unwrap();
    let id = shell.project().id;
    // Even a saved external destination must not inherit diagnostics.
    let saved_client = Some(crate::clients::Client::Claude);
    config::save_for(id, "agent-client", &saved_client).unwrap();
    shell.troubleshoot("A different failure");
    editor(&shell);
    assert_eq!(
        config::load_for::<Option<crate::clients::Client>>(id, "agent-client"),
        saved_client
    );
    click(&shell, "agent-review-task");
    let approved = text_content(&shell, "agent-request");
    assert!(approved.ends_with("A different failure"));
    assert!(!fixture("chat-1.json").exists());
    click(&shell, "agent-submit");
    let request = body(1);
    assert_eq!(request["messages"][1]["content"], approved);
    assert!(!request.to_string().contains("diagnostic-374"));
    assert!(!request.to_string().contains("report.pdf"));
    until("finished task", || shell.job_count(id) == 0);
    shell.switch_workspace(0).unwrap();
    shell.show(Page::Agents);
    editor(&shell);
    assert_eq!(text_content(&shell, "agent-prompt"), saved);
    // Keep an old Run button alive across permission revocation. A delayed
    // activation must never send Home's terminal output after access ends.
    click(&shell, "agent-review-task");
    let retired_run = button(&shell, "agent-submit");
    shell.show_setting("ai-tools");
    recent_preference(&shell);
    access.local_ai = false;
    shell.edit_workspace(0, "Home", access).unwrap();
    assert!(!retired_run.is_mapped());
    retired_run.clicked();
    pump(120);
    assert_eq!(shell.job_count(0), 0);
    assert!(!fixture("chat-2.json").exists());
    shell.window.close();
}
