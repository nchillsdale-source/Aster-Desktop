//! End-to-end search only inside scripts/test-wayland's disposable project.
//! The loopback fixture records every model request, including accidental ones.
use super::*;

fn open_search(shell: &Shell) {
    active_center(shell);
    click(shell, "Project Overview");
    until("bounded project inventory", || {
        named(shell, "agent-overview").is_some()
    });
    click(shell, "agent-project-search");
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn workflow() {
    let shell = private_shell("project-search-config");
    assert!(fixture("ready").exists());
    let dir = Path::new("/case/fixture/home/Projects/search-lab");
    fs::create_dir_all(dir.join("src")).unwrap();
    let file = dir.join("src/lib.rs");
    let source = "// outside the excerpt\n\n// Inputs are signed.\nfn sum_even(values: &[i32]) -> i32 {\n    values.iter().filter(|n| *n % 2 == 0).sum()\n}\n// SUM_EVEN outside\n";
    fs::write(&file, source).unwrap();
    fs::write(dir.join("README.md"), "sum_even\npassword=omitted").unwrap();
    shell.open_project(dir, "Search Lab").unwrap();
    let id = shell.project().id;
    let mut access = shell.project().access;
    access.files = true;
    access.local_ai = false;
    shell.edit_workspace(id, "Search Lab", access).unwrap();
    shell.show(Page::Agents);
    open_search(&shell);
    // A legacy single-file grant never enables multi-file reads.
    assert!(named(&shell, "agent-search-query").is_none());
    assert!(button(&shell, "Workspace Permissions").is_sensitive());
    shell.close();

    access.search = true;
    shell.edit_workspace(id, "Search Lab", access).unwrap();
    shell.show(Page::Agents);
    open_search(&shell);
    let query = named(&shell, "agent-search-query")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    assert!(query.is_focus());
    assert!(!button(&shell, "agent-search-run").is_sensitive());
    query.set_text("sum_even");
    pump(50);
    assert!(named(&shell, "agent-search-hit-0").is_none());
    // Cancel before the worker can publish its results to the GTK thread.
    query.emit_by_name::<()>("activate", &[]);
    assert_eq!(
        button(&shell, "agent-search-run").label().as_deref(),
        Some("Cancel")
    );
    click(&shell, "agent-search-run");
    assert!(named(&shell, "agent-search-hit-0").is_none());
    query.emit_by_name::<()>("activate", &[]);
    // While this local reader is active, update only the token budget.
    // Subsequent Preview and Search actions must still use the same grant.
    access.local_context = crate::assistant::ollama::ContextWindow::SixteenK;
    shell.edit_workspace(id, "Search Lab", access).unwrap();
    until("two separate matches in one source file", || {
        named(&shell, "agent-search-hit-1").is_some()
    });
    assert!(named(&shell, "agent-search-hit-2").is_none());
    assert!(button(&shell, "agent-search-hit-0").is_focus());
    screenshot(&shell, "agent-project-search");
    click(&shell, "agent-search-hit-1");
    until("offline excerpt", || {
        named(&shell, "agent-search-preview").is_some()
    });
    assert!(text_content(&shell, "agent-search-preview").contains(">     7 | // SUM_EVEN"));
    assert!(named(&shell, "agent-search-attach").is_none());
    assert!(!fixture("tags-1").exists());
    click(&shell, "Back to Results");
    assert!(button(&shell, "agent-search-hit-1").is_focus());
    click(&shell, "agent-search-case");
    assert!(named(&shell, "agent-search-hit-0").is_none());
    click(&shell, "agent-search-run");
    until("case-sensitive result", || {
        named(&shell, "agent-search-hit-0").is_some()
    });
    assert!(named(&shell, "agent-search-hit-1").is_none());
    shell.close();

    access.local_ai = true;
    shell.edit_workspace(id, "Search Lab", access).unwrap();
    shell.show(Page::Agents);
    compose(&shell, PROMPT);
    open_search(&shell);
    let query = named(&shell, "agent-search-query")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    assert_eq!(query.text().as_str(), "");
    query.set_text("sum_even");
    for changed in [true, false] {
        click(&shell, "agent-search-run");
        until("search result", || {
            named(&shell, "agent-search-hit-0").is_some()
        });
        click(&shell, "agent-search-hit-0");
        until("review before attaching", || {
            named(&shell, "agent-search-attach").is_some()
        });
        let seen = text_content(&shell, "agent-search-preview");
        assert!(seen.contains(">     4 | fn sum_even"));
        assert!(!seen.contains("outside"));
        if changed {
            fs::write(&file, format!("{source}// changed after review")).unwrap();
            click(&shell, "agent-search-attach");
            until("stale preview rejected", || {
                named(&shell, "agent-search-attach").is_none()
            });
            assert!(named(&shell, "agent-search-query").is_some());
            assert!(named(&shell, "agent-prompt").is_none());
        } else {
            screenshot(&shell, "agent-search-excerpt");
            click(&shell, "agent-search-attach");
            until("unchanged draft", || {
                named(&shell, "agent-prompt").is_some()
            });
            assert_eq!(text_content(&shell, "agent-prompt"), PROMPT);
            click(&shell, "Review Task");
            let approved = text_content(&shell, "agent-request");
            assert!(approved.contains("src/lib.rs:4") && approved.ends_with(&seen));
            assert!(!approved.contains("outside") && !approved.contains("omitted"));
        }
    }
    assert!(!fixture("chat-1.json").exists());
    shell.close();
}
