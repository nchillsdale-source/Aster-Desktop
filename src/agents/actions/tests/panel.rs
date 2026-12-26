//! Exercise only the desktop's own GTK controls, on the harness's private
//! KWin or nested COSMIC display. The network namespace also owns its own
//! fake Ollama endpoint. Never contact a real model or a user's session.

use crate::shell::{Page, Shell};
use gtk::prelude::*;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

fn find(name: &str) -> Option<gtk::Widget> {
    fn visit(w: gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if !w.is_mapped() {
            return None;
        }
        if w.widget_name() == name {
            return Some(w);
        }
        w.downcast::<gtk::Container>()
            .ok()?
            .children()
            .into_iter()
            .find_map(|child| visit(child, name))
    }
    gtk::Window::list_toplevels()
        .into_iter()
        .find_map(|w| visit(w, name))
}

fn wait(why: &str, ready: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(6);
    while !ready() {
        assert!(Instant::now() < end, "Waiting for {why}");
        gtk::main_iteration_do(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn widget(name: &str) -> gtk::Widget {
    wait(name, || find(name).is_some());
    find(name).unwrap()
}

#[track_caller]
fn click(name: &str) {
    let button = widget(name).downcast::<gtk::Button>().unwrap();
    // Emitting "clicked" directly bypasses the real click-to-focus path.
    // Wait for the compositor to activate the requested window first.
    let owner = button
        .toplevel()
        .unwrap()
        .downcast::<gtk::Window>()
        .unwrap();
    wait(
        &format!(
            "{name} window activation at {}",
            std::panic::Location::caller()
        ),
        || owner.is_active(),
    );
    assert!(button.is_sensitive(), "{name} is disabled");
    button.emit_clicked();
}

fn activity_contains(text: &str) -> bool {
    fn contains(widget: &gtk::Widget, text: &str) -> bool {
        widget
            .downcast_ref::<gtk::Label>()
            .is_some_and(|l| l.text().contains(text))
            || widget
                .downcast_ref::<gtk::Container>()
                .is_some_and(|c| c.children().iter().any(|child| contains(child, text)))
    }
    contains(&widget("activity-rows"), text)
}

fn buffer(name: &str) -> gtk::TextBuffer {
    widget(name)
        .downcast::<gtk::TextView>()
        .unwrap()
        .buffer()
        .unwrap()
}

fn content(name: &str) -> String {
    let buf = buffer(name);
    buf.text(&buf.start_iter(), &buf.end_iter(), true)
        .unwrap()
        .into()
}

/// Capture the Agent Center panel itself. No display screenshot protocol or
/// access to other clients is needed, including in the nested compositor.
fn capture(name: &str) {
    let mut panel = widget(if name == "activity-settings-es" {
        "activity-history"
    } else {
        "agent-actions"
    });
    while !panel.style_context().has_class("surface") {
        panel = panel.parent().expect("Agent Center surface");
    }
    let end = Instant::now() + Duration::from_millis(140);
    wait("panel layout", || Instant::now() > end);
    let (width, height) = (panel.allocated_width(), panel.allocated_height());
    // Settings has a slightly shorter minimum than Agent Center. Check
    // the visible viewport, which can scroll a taller list of approvals.
    let desktop = panel.toplevel().unwrap();
    let (x, y) = panel.translate_coordinates(&desktop, 0, 0).unwrap();
    let min_height = if name == "activity-settings-es" {
        450
    } else {
        455
    };
    assert!(
        x >= 0 && y >= 0 && width >= 700 && height >= min_height,
        "{name} panel at {x},{y} ({width}×{height})"
    );
    assert!(x + width <= desktop.allocated_width() && y + height <= desktop.allocated_height());
    let controls = match name {
        "activity" => ["activity-scroll", "activity-settings", "activity-undo-1"],
        "activity-es" => ["agent-activity", "activity-settings", "activity-scroll"],
        "activity-settings-es" => [
            "activity-open",
            "activity-history",
            "settings-page-agent-activity",
        ],
        _ => ["action-preview", "action-approve", "action-reject"],
    };
    for name in controls {
        let control = widget(name);
        let (x, y) = control.translate_coordinates(&panel, 0, 0).unwrap();
        assert!(x >= 0 && y >= 0, "{name} clipped");
        let (w, h) = (control.allocated_width(), control.allocated_height());
        assert!(
            x + w <= width && y + h <= height,
            "{name} at {x},{y} ({w}×{h}) clipped in {width}×{height}"
        );
    }
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    panel.draw(&cr);
    drop(cr);
    let mode = env::var("ASTER_TEST_COMPOSITOR").unwrap();
    let mut file = fs::File::create(format!("/case/results/{mode}-action-{name}.png")).unwrap();
    image.write_to_png(&mut file).unwrap();
}

/// Answer discovery and one reviewed proposal request. The caller checks
/// the complete, captured schema, and joins the listener before proceeding.
fn ollama() -> std::thread::JoinHandle<Value> {
    let listener = TcpListener::bind(("127.0.0.1", 11434)).unwrap();
    std::thread::spawn(move || loop {
        let (socket, _) = listener.accept().unwrap();
        let mut input = BufReader::new(socket);
        let mut line = String::new();
        input.read_line(&mut line).unwrap();
        let chat = line.starts_with("POST /api/chat ");
        let mut size = 0;
        loop {
            line.clear();
            input.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                size = n.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; size];
        input.read_exact(&mut body).unwrap();
        let reply = if chat {
            let proposal = json!({"path":"sample.txt","text":"proposed\n"});
            json!({"done":true,"message":{"role":"assistant","content":proposal.to_string()}})
        } else {
            json!({"models":[{"name":"sample-local"}]})
        }
        .to_string();
        write!(input.get_mut(),"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",reply.len()).unwrap();
        if chat {
            return serde_json::from_slice(&body).unwrap();
        }
    })
}

#[test]
#[ignore = "private Wayland display via scripts/test-wayland"]
fn project_actions() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("XDG_RUNTIME_DIR").as_deref(),
        Ok("/case/fixture/runtime")
    );
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/action-profile");
    gtk::init().unwrap();
    crate::install_styles();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(1120, 740);
    window.set_decorated(false);
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let shell = Shell::build(&window, nested);
    window.show_all();
    let project = std::path::Path::new("/case/fixture/home/Projects/Number Tools");
    fs::create_dir_all(project.join("src")).unwrap();
    let path = project.join("sample.txt");
    fs::write(&path, "original\n").unwrap();
    shell.open_project(project, "Number Tools").unwrap();
    let project_state = shell.project();
    let id = project_state.id;
    let mut access = project_state.access;
    access.local_ai = false;
    shell.edit_workspace(id, "Number Tools", access).unwrap();
    shell.show(Page::Agents);
    click("agent-actions");
    assert!(find("action-approve").is_none());
    assert!(find("action-path").is_none());
    shell.show(Page::WorkspaceSettings(id, true));
    for control in ["workspace-files", "workspace-edits", "workspace-commands"] {
        let item = widget(control).downcast::<gtk::CheckButton>().unwrap();
        assert!(item.is_sensitive());
        assert!(!item.is_active());
        item.set_active(true);
    }
    click("workspace-save");
    access = shell.project().access;
    assert!(access.edits && access.commands);
    let example = "pub fn sum_even(values: &[i32]) -> i32 {\n    values.iter().filter(|n| *n % 2 != 0).sum()\n}\n";
    fs::write(project.join("src/lib.rs"), example).unwrap();
    click("action-browse");
    let picker = widget("action-picker")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert!(picker.set_active_id(Some("src/lib.rs")));
    click("action-load");
    assert_eq!(content("action-content"), example);
    buffer("action-content").set_text(&example.replace("!=", "=="));
    click("action-review");
    widget("action-preview");
    capture("edit");
    click("action-reject");
    assert_eq!(
        fs::read_to_string(project.join("src/lib.rs")).unwrap(),
        example
    );
    click("action-clear");
    widget("action-path")
        .downcast::<gtk::Entry>()
        .unwrap()
        .set_text("sample.txt");
    click("action-load");
    assert_eq!(content("action-content"), "original\n");
    buffer("action-content").set_text("changed\n");
    click("action-review");
    assert!(content("action-preview").contains("-original\n+changed\n"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "original\n");
    // The preview unmaps the tool. On Wayland both the title control
    // and the compositor taskbar can minimize it while GTK stays mapped.
    let windows = crate::windows::Windows::new(nested);
    for taskbar in [false, true] {
        if taskbar && !nested {
            break;
        }
        let old = widget("action-approve").downcast::<gtk::Button>().unwrap();
        if taskbar {
            wait("active Agent Center task", || windows.active_id().is_some());
            windows.minimize(windows.active_id().unwrap());
        } else {
            click("frame-minimize");
        }
        wait("minimize discarded approval", || !old.is_mapped());
        if nested {
            wait("compositor acknowledged minimize", || {
                windows.minimized_tool("Agent Center")
            });
        }
        old.clicked();
        assert_eq!(fs::read_to_string(&path).unwrap(), "original\n");
        shell.show(Page::Agents);
        widget("action-review");
        wait("restored editor has focus", || shell.has_popup());
        assert!(find("action-approve").is_none());
        assert_eq!(content("action-content"), "changed\n");
        click("action-review");
        widget("action-approve");
    }
    let stale = widget("action-approve").downcast::<gtk::Button>().unwrap();
    shell.switch_workspace(0).unwrap();
    stale.emit_clicked();
    shell.switch_workspace(id).unwrap();
    shell.show(Page::Agents);
    widget("action-review");
    assert!(find("action-approve").is_none());
    click("action-review");
    click("action-reject");
    assert_eq!(fs::read_to_string(&path).unwrap(), "original\n");
    click("action-review");
    click("action-approve");
    assert!(content("action-output").contains("Updated"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "changed\n");
    click("action-back");

    // The same guarded inverse is accessible from Activity. The list
    // shows only the relative name of a retained copy, never file text.
    click("agent-activity");
    shell.record_approval(id, "Local MCP", "Open Calendar", true);
    assert!(activity_contains("Completed"));
    assert!(activity_contains("Open Calendar"));
    assert!(activity_contains("sample.txt"));
    assert!(!activity_contains("original"));
    assert!(!activity_contains("changed\n"));
    capture("activity");
    click("activity-settings");
    widget("settings-page-agent-activity");
    click("activity-clear-history");
    click("activity-confirm-history");
    let history = widget("activity-history")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    history.set_active(false);
    shell.record_approval(id, "Local MCP", "Hidden from history", true);
    let prefs: Value = crate::config::load_for(id, "agent-activity");
    assert_eq!(prefs, json!({"record":false, "undo":true}));
    history.set_active(true);
    click("activity-open");
    assert!(!activity_contains("Hidden from history"));
    assert!(!activity_contains("Open Calendar"));
    click("activity-undo-1");
    assert!(content("action-preview").contains("-changed\n+original\n"));
    click("action-reject");
    assert_eq!(fs::read_to_string(&path).unwrap(), "changed\n");

    widget("action-path")
        .downcast::<gtk::Entry>()
        .unwrap()
        .set_text("later.txt");
    buffer("action-content").set_text("keep this draft");
    click("action-check");
    buffer("action-files").set_text("sample.txt");
    // The check list and the replacement editor are independent. Clearing
    // either tab must leave every field of the other draft intact.
    click("action-clear");
    assert!(content("action-files").is_empty());
    click("action-edit");
    assert_eq!(content("action-content"), "keep this draft");
    click("action-check");
    buffer("action-files").set_text("sample.txt");
    click("action-undo");
    assert!(content("action-preview").contains("-changed\n+original\n"));
    click("action-approve");
    assert!(content("action-output").contains("Restored"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "original\n");
    click("action-back");
    assert_eq!(content("action-files"), "sample.txt");
    click("action-edit");
    assert_eq!(content("action-content"), "keep this draft");
    assert_eq!(
        widget("action-path")
            .downcast::<gtk::Entry>()
            .unwrap()
            .text(),
        "later.txt"
    );
    assert!(!project.join("later.txt").exists());
    click("action-clear");
    click("action-check");
    assert_eq!(content("action-files"), "sample.txt");
    buffer("action-files").set_text("src/lib.rs\nsample.txt");
    click("action-review");
    let review = content("action-preview");
    assert!(review.contains("/usr/bin/wc") && review.contains("/project"));
    capture("check");
    click("action-approve");
    assert!(content("action-output").contains("sample.txt"));
    click("action-back");
    fs::write(
        project.join("test_sleep.py"),
        "import time\ntime.sleep(30)\n",
    )
    .unwrap();
    widget("action-tool")
        .downcast::<gtk::ComboBoxText>()
        .unwrap()
        .set_active(Some(3));
    buffer("action-files").set_text("test_sleep.py");
    click("action-review");
    click("action-approve");
    widget("action-stop");
    assert_eq!(shell.job_count(id), 1);
    access.commands = false;
    assert!(shell.edit_workspace(id, "Action test", access).is_err());
    assert!(shell.archive_workspace(id).is_err());
    click("agent-activity");
    click("activity-stop-check");
    wait("check cancellation", || shell.job_count(id) == 0);
    assert!(activity_contains("Stopped"));
    click("agent-actions");
    let output = content("action-output");
    assert!(output.contains("stopped"), "{output}");
    assert_eq!(shell.job_count(id), 0);

    // Erasing undo copies must leave actual files untouched. A button
    // saved from a now-closed panel cannot access a superseded plan.
    click("action-back");
    click("action-edit");
    widget("action-path")
        .downcast::<gtk::Entry>()
        .unwrap()
        .set_text("scratch.txt");
    buffer("action-content").set_text("leave this in the project");
    click("action-review");
    click("action-approve");
    assert!(content("action-output").contains("Created"));
    click("agent-activity");
    let stale = widget("activity-undo-2").downcast::<gtk::Button>().unwrap();
    click("activity-settings");
    click("activity-clear-undo");
    click("activity-confirm-undo");
    click("activity-open");
    stale.emit_clicked();
    assert!(find("activity-undo-2").is_none());
    assert!(!activity_contains("scratch.txt"));
    assert!(find("action-approve").is_none());
    assert_eq!(
        fs::read_to_string(project.join("scratch.txt")).unwrap(),
        "leave this in the project"
    );
    click("agent-actions");
    shell.close();

    // Ordinary local proposals still require review before sending the
    // task. Their replies cannot even read the target until the user asks.
    let server = ollama();
    access.local_ai = true;
    access.keep_results = true;
    shell.edit_workspace(id, "Action test", access).unwrap();
    shell.show(Page::Agents);
    // A path with no replacement text can be an intentional empty file.
    // Preserve it even if Ask Ollama is chosen before typing any text.
    widget("action-path")
        .downcast::<gtk::Entry>()
        .unwrap()
        .set_text("unfinished.txt");
    click("action-ask");
    assert!(find("agent-notice").is_some());
    assert_eq!(
        widget("action-path")
            .downcast::<gtk::Entry>()
            .unwrap()
            .text(),
        "unfinished.txt"
    );
    click("action-clear");
    click("action-ask");
    wait("discovery", || {
        find("agent-model").is_some_and(|w| w.is_sensitive())
    });
    buffer("agent-prompt").set_text("Propose a greeting in sample.txt.");
    click("agent-review-task");
    assert!(content("agent-request").contains("JSON"));
    click("agent-submit");
    widget("action-import");
    let request = server.join().unwrap();
    assert_eq!(request["truncate"], false);
    assert_eq!(request["shift"], false);
    assert_eq!(request["options"]["num_ctx"], 8192);
    assert_eq!(request["format"], super::Kind::Edit.schema());
    click("action-import");
    assert_eq!(content("action-content"), "proposed\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), "original\n");
    assert!(find("action-approve").is_none());
    click("action-review");
    assert!(content("action-preview").contains("-original\n+proposed\n"));
    fs::write(&path, "later\n").unwrap();
    click("action-approve");
    assert!(content("action-output").contains("changed"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "later\n");
    let history: Value = crate::config::load_for(id, "agent-history");
    assert!(!history.to_string().contains("proposed"));
    shell.close();

    // Exercise the real language, contrast and text-size policies. Only
    // the KWin test is a resizable toplevel. COSMIC owns the output size.
    if !nested {
        window.resize(760, 560);
        let end = Instant::now() + Duration::from_millis(220);
        wait("narrow desktop", || Instant::now() > end);
    }
    crate::config::save("language", &json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    shell.show_setting("accessibility");
    click("access-size-125");
    click("access-contrast");
    assert_eq!(crate::accessibility::reading_width(125), 100);
    shell.close();
    shell.record_approval(id, "Local MCP", "Open Calendar", true);
    shell.show_agent_activity();
    assert!(activity_contains("Acciones aprobadas"));
    assert!(activity_contains("Abrir el calendario"));
    assert!(activity_contains("Completada"));
    capture("activity-es");
    click("activity-settings");
    let history = widget("activity-history")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert_eq!(history.label().as_deref(), Some("Recordar aprobaciones"));
    capture("activity-settings-es");
    let mut parent = history.parent().unwrap();
    while !parent.is::<gtk::ScrolledWindow>() {
        parent = parent.parent().expect("Settings scroll area");
    }
    let scroll = parent.downcast::<gtk::ScrolledWindow>().unwrap();
    assert!(scroll.hadjustment().upper() <= scroll.hadjustment().page_size() + 1.0);
    click("activity-clear-history");
    let confirm = widget("activity-confirm-history");
    assert!(!confirm.is_focus());
    assert!(confirm.is_mapped());
    shell.close();
    window.close();
}
