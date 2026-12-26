//! The Wayland namespace supplies the only Ollama endpoint for workflow.
//! The offline case deliberately runs without that fixture.
use super::agent_center::{compose, fixture, PROMPT};
use super::*;
use std::fs;

fn reading(shell: &Shell, key: &str) -> String {
    named(shell, key)
        .and_then(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .unwrap_or_default()
}

#[test]
#[ignore = "requires the isolated model fixture from scripts/test-wayland"]
fn workflow() {
    let shell = private_shell("model-monitor");
    assert!(fixture("ready").is_file());
    assert!(!fixture("status-1").exists());
    shell.show(Page::ModelMonitor);
    until("loaded model snapshot", || {
        reading(&shell, "model-monitor-name") == "sample-local:latest"
    });
    assert!(fixture("status-1").exists());
    assert!(reading(&shell, "model-monitor-vram").contains("75%"));
    assert!(reading(&shell, "model-monitor-outside").contains("GiB"));
    assert_eq!(reading(&shell, "model-monitor-speed"), "No speed sample");
    assert_eq!(
        named(&shell, "model-monitor-list")
            .unwrap()
            .downcast::<gtk::Box>()
            .unwrap()
            .children()
            .len(),
        2
    );
    let refresh = "model-monitor-refresh";
    let status = "model-monitor-status";
    fs::write(fixture("pause-status-2"), "").unwrap();
    click(&shell, refresh);
    until("an outstanding read", || fixture("status-2").exists());
    assert_eq!(button(&shell, refresh).label().as_deref(), Some("Cancel"));
    click(&shell, refresh);
    fs::remove_file(fixture("pause-status-2")).unwrap();
    pump(100);
    assert!(reading(&shell, status).contains("canceled"));
    fs::write(fixture("empty-status"), "").unwrap();
    click(&shell, refresh);
    until("no loaded models", || {
        reading(&shell, status).starts_with("No local models")
    });
    assert!(named(&shell, "model-monitor-name").is_none());
    assert!(!fixture("tags-1").exists() && !fixture("chat-1.json").exists());
    fs::remove_file(fixture("empty-status")).unwrap();

    // Only this explicitly approved test task may send a chat. The monitor
    // shows its 64 output tokens in 2 s for the matching model alone.
    shell.show(Page::Agents);
    compose(&shell, PROMPT);
    click(&shell, "Review Task");
    click(&shell, "Run Task");
    until("completed fixture reply", || {
        fixture("chat-1.json").exists() && shell.job_count(0) == 0
    });
    shell.show(Page::ModelMonitor);
    until("measured speed", || {
        reading(&shell, "model-monitor-speed") == "32.0 tokens/s"
    });
    let speeds: Vec<_> = all_widgets(&shell)
        .into_iter()
        .filter(|w| w.widget_name() == "model-monitor-speed")
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect();
    assert_eq!(speeds, ["32.0 tokens/s", "No speed sample"]);
    pump(180);
    screenshot(&shell, "model-monitor");

    // Persistent tool windows can sit side by side. Starting or stopping
    // the next periodic refresh must apply to this exact mapped instance.
    let live = named(&shell, status)
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    // Nested tools have separate native windows. Hold the monitor's
    // controls directly instead of assuming a focus change has arrived.
    let reload = button(&shell, refresh);
    let list = named(&shell, "model-monitor-list")
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap();
    let preview = (!shell.nested).then(|| shell.popup.borrow().as_ref().unwrap().layer.clone());
    shell.show_setting("ai-tools");
    until("refresh preference", || {
        shell.focus_host().is_active() && named(&shell, "settings-model-monitor-refresh").is_some()
    });
    let auto = named(&shell, "settings-model-monitor-refresh")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(!auto.is_active());
    auto.set_active(true);
    assert!(live.text().contains("Automatic refresh paused"));
    auto.set_active(false);
    assert!(live.text().contains("Refresh for a new reading"));
    assert!(!fixture("status-5").exists());
    auto.set_active(true);
    if let Some(layer) = preview {
        // Clicking bare space in a tool raises it without transferring
        // focus to a new widget in the shared preview toplevel.
        let settings = shell.popup.borrow().as_ref().unwrap().layer.clone();
        let previous = shell.focus_host().focused_widget();
        shell.activate_layer(&layer);
        assert!(live.text().contains("every 10 seconds"));
        shell.activate_layer(&settings);
        assert!(live.text().contains("Automatic refresh paused"));
        assert_eq!(shell.focus_host().focused_widget(), previous);
    }
    shell.show(Page::ModelMonitor);
    let host = reload
        .toplevel()
        .unwrap()
        .downcast::<gtk::Window>()
        .unwrap();
    until("active monitor", || {
        host.is_active() && shell.in_front(&reload)
    });
    let windows = shell.taskbar().windows();
    let task = shell.nested.then(|| {
        until("active model task", || {
            windows
                .list()
                .iter()
                .any(|w| w.title == "Model Monitor" && w.active && !w.minimized)
        });
        windows.active_id().unwrap()
    });

    // The title button must cancel a response in progress even when GTK
    // leaves the native Wayland window mapped. A restore resumes it once.
    fs::write(fixture("pause-status-5"), "").unwrap();
    click(&shell, refresh);
    until("read before minimizing", || fixture("status-5").exists());
    assert_eq!(reload.label().as_deref(), Some("Cancel"));
    assert!(!fixture("status-6").exists());
    click(&shell, "frame-minimize");
    until("read stopped when minimized", || {
        (!host.is_active() || !reload.is_mapped())
            && reload.label().as_deref() == Some("Refresh")
            && task.is_none_or(|id| windows.list().iter().any(|w| w.id == id && w.minimized))
    });
    fs::remove_file(fixture("pause-status-5")).unwrap();
    pump(200);
    assert!(!fixture("status-6").exists());
    shell.show(Page::ModelMonitor);
    until("read resumed after restoring", || {
        fixture("status-6").exists()
            && live.text().contains("every 10 seconds")
            && host.is_active()
            && shell.in_front(&reload)
            && task.is_none_or(|id| windows.active_id() == Some(id))
    });

    // Exercise the compositor taskbar path independently. In the shared
    // preview the same panel control removes and remaps the entire layer.
    if let Some(id) = task {
        windows.toggle(id);
        until("taskbar minimized the native monitor", || {
            !host.is_active() && windows.list().iter().any(|w| w.id == id && w.minimized)
        });
        assert!(reload.is_mapped(), "Wayland keeps the tool mapped");
    } else {
        shell.minimize();
        until("preview monitor hidden", || !reload.is_mapped());
    }
    pump(11_300);
    assert!(!fixture("status-7").exists(), "poll while minimized");
    if let Some(id) = task {
        windows.toggle(id);
        until("taskbar restore", || {
            host.is_active() && shell.in_front(&reload)
        });
        // Reactivation restarts the original cadence without a fresh map.
        pump(11_300);
    } else {
        shell.show(Page::ModelMonitor);
    }
    until("automatic refresh after restoring", || {
        fixture("status-7").exists() && live.text().contains("every 10 seconds")
    });
    assert!(crate::config::load::<bool>("model-monitor-refresh"));

    // Revoke a live read. An already queued completion must never replace
    // the disabled state, and reopening with access off must stay offline.
    fs::write(fixture("pause-status-8"), "").unwrap();
    assert!(reload.is_mapped());
    reload.clicked();
    until("pending permission change", || fixture("status-8").exists());
    let mut access = shell.project().access;
    access.local_ai = false;
    shell.edit_workspace(0, "Home", access).unwrap();
    fs::remove_file(fixture("pause-status-8")).unwrap();
    pump(140);
    assert!(!reload.is_sensitive());
    assert!(list.children().is_empty());
    // A background frame can be retired before policy notification. A
    // surviving visible frame must explain denial, a retired one is blank.
    if reload.is_mapped() {
        assert!(live.text().starts_with("Local AI is off"));
    } else {
        assert!(live.text().is_empty());
    }
    reload.clicked();
    shell.close_page(Page::ModelMonitor);
    shell.show(Page::ModelMonitor);
    until("denied monitor on reopen", || {
        reading(&shell, status).starts_with("Local AI is off")
    });
    assert!(!button(&shell, refresh).is_sensitive());
    assert!(named(&shell, "model-monitor-name").is_none());
    pump(180);
    assert!(!fixture("status-9").exists() && !fixture("chat-2.json").exists());
    shell.window.close();
}

#[test]
#[ignore = "requires the offline namespace from scripts/test-wayland"]
fn offline() {
    let shell = private_shell("model-monitor-offline");
    shell.show(Page::ModelMonitor);
    until("offline model status", || {
        reading(&shell, "model-monitor-status").contains("unavailable")
    });
    assert!(button(&shell, "model-monitor-refresh").is_sensitive());
    assert!(named(&shell, "model-monitor-name").is_none());
    shell.window.close();
}
