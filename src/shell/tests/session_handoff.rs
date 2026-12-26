//! Only the private display's disposable project and settings are touched.
//! This workflow intentionally has no model fixture or network access.
use super::*;
use crate::config;
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn workflow() {
    let shell = private_shell("session-handoff-config");
    shell.show(Page::Handoff);
    pump(80);
    assert!(named(&shell, "handoff-projects").is_some());
    assert!(named(&shell, "handoff-note").is_none());
    shell.close();
    let root = Path::new("/case/fixture/home/Projects/return-lab");
    fs::create_dir_all(root).unwrap();
    shell.open_project(root, "Return Lab").unwrap();
    let project = shell.project();
    let profile = config::directory_for(project.id);
    let preference = profile.join("session-handoff.json");
    let note = profile.join("handoff-note.json");
    assert!(!project.access.keep_results);
    assert!(!project.access.files);
    assert!(!project.access.search);
    shell.show_handoff_if_enabled();
    assert!(named(&shell, "handoff-note").is_none());

    // No task is started. Merely having a draft must never copy its text
    // into either the return page or the explicit note on disk.
    shell
        .agents
        .stage_draft(&project, "PRIVATE_DRAFT_TEXT")
        .unwrap();
    shell.show_setting("ai-tools");
    until("settings handoff", || {
        named(&shell, "handoff-auto").is_some()
    });
    assert!(!preference.exists() && !note.exists());
    click(&shell, "handoff-auto");
    assert!(preference.exists());
    assert!(!note.exists());
    click(&shell, "handoff-open");
    until("session handoff", || {
        named(&shell, "handoff-note").is_some()
    });
    let summary = named(&shell, "handoff-summary")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(summary.text().contains("Unsent draft"));
    assert!(!summary.text().contains("PRIVATE_DRAFT_TEXT"));
    let editor = text_buffer(&shell, "handoff-note");
    assert_eq!(text_content(&shell, "handoff-note"), "");
    editor.set_text(&"z".repeat(2049));
    assert!(!button(&shell, "handoff-save").is_sensitive());
    editor.set_text("Check the failing test.\nReview the fixture.");
    assert!(button(&shell, "handoff-save").is_sensitive());
    assert!(!note.exists());
    // Selecting the same project or changing permissions in a separate
    // editor must never discard or silently save a Next Steps draft.
    shell.switch_workspace(project.id).unwrap();
    assert_eq!(text_buffer(&shell, "handoff-note"), editor);
    shell.show(Page::Workspaces);
    pump(90);
    let mut access = project.access;
    access.files = true;
    shell
        .edit_workspace(project.id, "Renamed Lab", access)
        .unwrap();
    shell.show(Page::Handoff);
    until("live handoff after a policy change", || shell.has_popup());
    assert_eq!(text_buffer(&shell, "handoff-note"), editor);
    assert_eq!(
        shell.handoff_heading.upgrade().unwrap().text(),
        "Renamed Lab"
    );
    assert!(!note.exists());
    click(&shell, "handoff-save");
    let saved = fs::read_to_string(&note).unwrap();
    assert!(saved.contains("Review the fixture.") && !saved.contains("PRIVATE_DRAFT_TEXT"));
    assert!(!fs::read_to_string(&preference).unwrap().contains("fixture"));
    assert_eq!(
        fs::metadata(&note).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!button(&shell, "handoff-save").is_sensitive());
    editor.set_text("Discard this edit.");
    click(&shell, "handoff-revert");
    assert!(text_content(&shell, "handoff-note").contains("Review the fixture."));
    screenshot(&shell, "session-handoff");

    editor.set_text("Do not save this on a switch.");
    let stale = button(&shell, "handoff-save");
    shell.switch_workspace(0).unwrap();
    pump(70);
    assert!(named(&shell, "handoff-note").is_none());
    stale.clicked();
    assert_eq!(fs::read_to_string(&note).unwrap(), saved);
    shell.switch_workspace(project.id).unwrap();
    shell.show_handoff_if_enabled();
    until("return to project", || {
        named(&shell, "handoff-note").is_some()
    });
    assert!(text_content(&shell, "handoff-note").contains("Review the fixture."));
    stale.clicked();
    assert_eq!(fs::read_to_string(&note).unwrap(), saved);
    click(&shell, "handoff-settings");
    until("handoff preferences", || {
        named(&shell, "handoff-auto").is_some()
    });
    click(&shell, "handoff-auto");
    shell.dismiss_all_tools();
    shell.show_handoff_if_enabled();
    assert!(named(&shell, "handoff-note").is_none());
    assert_eq!(fs::read_to_string(&note).unwrap(), saved);
    shell.show(Page::Handoff);
    until("manual handoff", || named(&shell, "handoff-note").is_some());
    text_buffer(&shell, "handoff-note").set_text("");
    assert_eq!(
        button(&shell, "handoff-save").label().as_deref(),
        Some("Delete Note")
    );
    click(&shell, "handoff-save");
    assert!(!fs::read_to_string(&note)
        .unwrap()
        .contains("Review the fixture."));
    assert!(!profile.join("agent-history.json").exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    assert_eq!(shell.agents.count(None), 0);
    shell.close();
}
