//! Exercise actual handoffs from a keyboard-opened draft. The model below is
//! tests/wayland's disposable loopback responder, never a user's service.
use super::{agent_center::fixture, *};
use crate::support::Mode;
use std::fs;

fn review_laid_out(shell: &Shell) -> bool {
    // A mapped widget can still be stuck at GTK's initial 1 × 1
    // allocation after replacing an already visible page.
    ["support-review-scroll", "support-review", "support-restart"]
        .into_iter()
        .all(|id| {
            named(shell, id).is_some_and(|w| w.allocated_width() > 40 && w.allocated_height() > 24)
        })
}

fn ready_for_request(shell: &Shell) {
    until("reviewed local evidence", || {
        opened(shell) == Some(Page::Explanation)
            && shell.focus_host().is_active()
            && named(shell, "explain-submit")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .is_some_and(|b| b.is_sensitive() && b.label().as_deref() == Some("Ask Assistant"))
    });
}

#[test]
#[ignore = "requires the isolated model fixture from scripts/test-wayland"]
fn workflow() {
    let shell = private_shell("report-handoffs");
    assert!(fixture("ready").is_file());
    let keys = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    press(&shell, keys, key::b);
    assert_eq!(opened(&shell), Some(Page::Support(Mode::Bug)));
    assert!(named(&shell, "support-description").unwrap().is_focus());
    let notes = text_buffer(&shell, "support-description");
    let original = "Test issue. Private detail to be removed.";
    notes.set_text(original);
    press(&shell, keys, key::b);
    assert_eq!(text_content(&shell, "support-description"), original);
    click(&shell, "support-prepare");
    until("draft for review", || review_laid_out(&shell));
    assert!(!fixture("tags-1").exists());
    let review = text_buffer(&shell, "support-review");
    review.set_text("Reviewed note for the local model.");
    assert!(!button(&shell, "support-codex").is_sensitive());
    click(&shell, "support-ask");
    ready_for_request(&shell);
    assert_eq!(
        text_content(&shell, "explain-input"),
        "Reviewed note for the local model."
    );
    assert!(!fixture("chat-1.json").exists());
    assert!(fixture("tags-1").exists());
    assert_eq!(
        named(&shell, "explain-model")
            .unwrap()
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
            .model()
            .unwrap()
            .iter_n_children(None),
        1
    );
    assert!(shell
        .review_evidence("Do not replace an existing review.".into())
        .is_err());
    let input = text_buffer(&shell, "explain-input");
    assert!(named(&shell, "explain-input").unwrap().is_focus());
    input.insert_at_cursor("unsafe\u{202e}fragment");
    assert_eq!(
        text_content(&shell, "explain-input"),
        "Reviewed note for the local model."
    );
    let final_text = "What does this line mean? Test fixture: switch to the Dock";
    input.set_text(final_text);
    screenshot(&shell, "troubleshoot-evidence");
    click(&shell, "explain-submit");
    until("plain selectable response", || {
        named(&shell, "explain-answer").is_some_and(|w| w.is_mapped())
    });
    assert!(text_content(&shell, "explain-answer").contains("[[aster:dock]]"));
    let answer = text_buffer(&shell, "explain-answer");
    let raw = fs::read_to_string(fixture("chat-1.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(json["messages"].as_array().unwrap().len(), 2);
    assert_eq!(json["messages"][1]["content"], final_text);
    assert!(!raw.contains(original) && !raw.contains("Reviewed note"));
    assert!(json["tools"].is_null());
    assert_eq!(opened(&shell), Some(Page::Explanation));
    screenshot(&shell, "troubleshoot-reply");
    click(&shell, "explain-submit");
    assert_eq!(answer.char_count(), 0);
    assert_eq!(text_content(&shell, "explain-input"), final_text);
    fs::write(fixture("pause-2"), "").unwrap();
    click(&shell, "explain-submit");
    until("second request", || fixture("chat-2.json").is_file());
    click(&shell, "explain-submit");
    fs::remove_file(fixture("pause-2")).unwrap();
    ready_for_request(&shell);
    assert_eq!(answer.char_count(), 0);
    fs::write(fixture("pause-3"), "").unwrap();
    click(&shell, "explain-submit");
    until("request pending during lock", || {
        fixture("chat-3.json").is_file()
    });
    shell.revoke_support();
    fs::remove_file(fixture("pause-3")).unwrap();
    pump(240);
    assert_ne!(opened(&shell), Some(Page::Explanation));
    for buffer in [review, input, answer] {
        assert_eq!(buffer.char_count(), 0);
    }
    let mut access = shell.project().access;
    access.local_ai = false;
    shell.edit_workspace(0, "Home", access).unwrap();
    assert!(shell.review_evidence("no AI".into()).is_err());
    assert!(!fixture("chat-4.json").exists());
}

#[test]
#[ignore = "requires the isolated Wayland test seat"]
fn codex_report_is_a_separate_unsent_draft() {
    let shell = private_shell("report-codex");
    let mut access = shell.project().access;
    let send = |value: &str| shell.agents.codex_report(&shell.project(), value);
    assert!(send("no external permission").is_err());
    access.external_ai = true;
    access.local_ai = false;
    shell.edit_workspace(0, "Home", access).unwrap();
    assert!(send(&"x".repeat(8193)).is_err());
    shell.report_bug();
    until("active report", || {
        opened(&shell) == Some(Page::Support(Mode::Bug)) && shell.focus_host().is_active()
    });
    text_buffer(&shell, "support-description").set_text("Unreviewed text");
    click(&shell, "support-prepare");
    until("editable report", || review_laid_out(&shell));
    let clean = "Only this line belongs in the Codex task.";
    text_buffer(&shell, "support-review").set_text(clean);
    assert!(!button(&shell, "support-ask").is_sensitive());
    click(&shell, "support-codex");
    super::agent_center::active_center(&shell);
    assert_eq!(text_content(&shell, "agent-prompt"), clean);
    let menu = named(&shell, "agent-client")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert_eq!(
        menu.active_id().as_deref(),
        Some(crate::clients::Client::Codex.key())
    );
    assert_eq!(shell.job_count(0), 0);
    assert!(send("cannot overwrite a task").is_err());
    assert_eq!(text_content(&shell, "agent-prompt"), clean);
    assert_eq!(
        crate::config::load_for::<Option<crate::clients::Client>>(0, "agent-client"),
        None
    );
    screenshot(&shell, "report-codex-draft");
    let destination = || {
        named(&shell, "agent-client")
            .unwrap()
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
            .active_id()
            .unwrap()
            .to_string()
    };
    let prior = text_buffer(&shell, "agent-prompt");
    click(&shell, "agent-review-copy");
    let external = text_content(&shell, "agent-copy-text");
    assert!(external.contains(clean) && external.ends_with(crate::guidance::MANUAL));
    assert!(!external.contains("Unreviewed text"));
    let payload = text_buffer(&shell, "agent-copy-text");
    click(&shell, "Edit Task");
    click(&shell, "agent-clear-draft");
    assert_eq!(prior.char_count(), 0);
    assert_eq!(payload.char_count(), 0);
    assert_eq!(destination(), "ollama");
    assert!(text_content(&shell, "agent-prompt").is_empty());
    send(clean).unwrap();
    pump(150);
    let prompt = text_buffer(&shell, "agent-prompt");
    prompt.set_text("Edited after the report was transferred.");
    assert_eq!(destination(), "codex");
    shell.lock_private_tools();
    pump(160);
    assert_eq!(prompt.char_count(), 0);
    assert_eq!(destination(), "ollama");
    assert_eq!(shell.job_count(0), 0);
}

#[test]
#[ignore = "requires a private Wayland seat without a running Ollama service"]
fn report_settings_and_performance() {
    let shell = private_shell("evidence-results");
    shell.show_setting("support");
    until("report controls", || {
        named(&shell, "support-open-explain").is_some()
    });
    screenshot(&shell, "reports-settings");
    click(&shell, "support-open-explain");
    until("answer source picker", || {
        opened(&shell) == Some(Page::Support(Mode::Explain))
            && named(&shell, "support-description").is_some()
    });
    text_buffer(&shell, "support-description").set_text("Why did the pointer pause?");
    click(&shell, "support-prepare");
    until("review", || review_laid_out(&shell));
    assert!(!text_content(&shell, "support-review").contains("Peak CPU"));
    let source = text_buffer(&shell, "support-review");
    click(&shell, "support-ask");
    until("offline message", || {
        named(&shell, "explain-status")
            .and_then(|v| v.downcast::<gtk::Label>().ok())
            .is_some_and(|l| l.text().contains("local model") && l.text().contains("refresh"))
    });
    assert!(!button(&shell, "explain-submit").is_sensitive());
    assert!(button(&shell, "explain-refresh").is_sensitive());
    let input = text_buffer(&shell, "explain-input");
    assert!(text_content(&shell, "explain-input").contains("pointer pause"));
    let project = std::path::Path::new("/case/fixture/home/Projects/report-sample");
    fs::create_dir_all(project).unwrap();
    shell.open_project(project, "New Project").unwrap();
    pump(260);
    assert_eq!(input.char_count(), 0);
    assert_eq!(source.char_count(), 0);
    shell.report_bug();
    until("active report after workspace change", || {
        opened(&shell) == Some(Page::Support(Mode::Bug))
            && shell.focus_host().is_active()
            && named(&shell, "support-description").is_some_and(|w| w.is_mapped())
    });
    let project = shell.project();
    assert_ne!(project.id, 0);
    text_buffer(&shell, "support-description").set_text("Preserve this review.");
    click(&shell, "support-prepare");
    until("draft before rename", || review_laid_out(&shell));
    let reviewed = text_buffer(&shell, "support-review");
    reviewed.set_text("Edited after redaction");
    shell
        .edit_workspace(project.id, "Renamed", project.access)
        .unwrap();
    assert_eq!(
        text_content(&shell, "support-review"),
        "Edited after redaction"
    );
    let mut access = project.access;
    access.external_ai = !access.external_ai;
    shell.edit_workspace(project.id, "Renamed", access).unwrap();
    assert_eq!(reviewed.char_count(), 0);
    assert!(named(&shell, "support-review").is_none());
    shell.switch_workspace(0).unwrap();
    pump(250);
    click(&shell, "tray-system");
    click(&shell, "status-diagnostics");
    assert!(named(&shell, "diagnostics-explain").is_none());
    click(&shell, "diagnostics-run");
    until("completed performance summary", || {
        named(&shell, "diagnostics-explain").is_some()
    });
    let readings = crate::tray::performance_report().unwrap();
    assert!(readings.contains("Performance check"));
    assert!(!readings.contains("/case") && !readings.contains("PID"));
    click(&shell, "diagnostics-explain");
    until("report opened from Diagnostics", || {
        opened(&shell) == Some(Page::Explanation) && named(&shell, "explain-input").is_some()
    });
    assert_eq!(text_content(&shell, "explain-input"), readings);
    screenshot(&shell, "troubleshoot-performance");
}

#[test]
#[ignore = "requires a private Wayland seat with disposable Settings"]
fn evidence_compact_spanish() {
    let shell = private_shell_at("evidence-es", 760, 560);
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    crate::config::save(
        "explanation-window",
        &serde_json::json!({"width":410,"height":380}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    click(&shell, "access-motion");
    shell
        .review_evidence(format!(
            "¿Por qué se bloquea la ventana?\n{}",
            "A".repeat(1600)
        ))
        .unwrap();
    until("local review", || named(&shell, "explain-input").is_some());
    pump(350);
    let entry = named(&shell, "explain-input").unwrap();
    let button = button(&shell, "explain-submit");
    assert_eq!(button.label().as_deref(), Some("Preguntar al Asistente"));
    let surface = shell.popup.borrow().as_ref().unwrap().surface.clone();
    let (w, h) = (surface.allocated_width(), surface.allocated_height());
    ui::capture_widget(&surface, "explain-compact");
    assert!(w <= 415 && h <= 385, "{w} × {h}");
    assert!(
        entry.allocated_height() >= 46,
        "text area {} at {h}",
        entry.allocated_height()
    );
    for child in [
        &entry,
        button.upcast_ref(),
        &named(&shell, "explain-refresh").unwrap(),
    ] {
        let (x, y) = child.translate_coordinates(&surface, 0, 0).unwrap();
        assert!(
            x >= 0
                && x + child.allocated_width() <= w
                && y >= 0
                && y + child.allocated_height() <= h,
            "{}",
            child.widget_name()
        );
    }
    assert!(entry.is_focus());
    send_key(&shell, key::Tab);
    assert!(!entry.is_focus());
}
