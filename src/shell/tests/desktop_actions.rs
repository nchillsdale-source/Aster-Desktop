//! Drive the execution boundary independently from the chat parser. All
//! folders, shell processes and workspaces belong to the Wayland fixture.
use super::*;
use crate::{
    config,
    guidance::{intent::Intent, Target, ACTIONS},
};
use std::fs;

fn apply(shell: &Rc<Shell>, intent: Intent) {
    let plan = shell.plan_action(intent).unwrap();
    assert!(!plan.title.is_empty() && !plan.detail.is_empty());
    shell.apply_action(&plan).unwrap();
    assert!(
        shell.apply_action(&plan).is_err(),
        "a second click must do nothing"
    );
}

fn git_text(shell: &Shell) -> String {
    named(shell, "git-overview-status")
        .map(|widget| widget.downcast::<gtk::Label>().unwrap().text().to_string())
        .unwrap_or_default()
}

fn show_widgets(shell: &Rc<Shell>, index: Option<usize>) {
    shell.show(Page::Widgets(index));
    until("mapped widget controls", || {
        shell
            .popup
            .borrow()
            .as_ref()
            .is_some_and(|p| p.surface.is_mapped())
    });
}

fn git_card(shell: &Rc<Shell>, folder: &Path) {
    use Intent::GitStatus;
    let id = shell.project().id;
    let git = folder.join(".git");
    fs::create_dir_all(git.join("refs/heads")).unwrap();
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(git.join("refs/heads/main"), "0123456789".repeat(4)).unwrap();
    let mut access = shell.project().access;

    // Revocation between the preview and the user's click invalidates it.
    show_widgets(shell, None);
    let detached = button(shell, "add-git-overview");
    shell.close();
    detached.clicked();
    assert!(named(shell, "git-overview-status").is_none());
    let plan = shell.plan_action(GitStatus).unwrap();
    assert!(plan.warning.is_some() && plan.detail.contains(&folder.display().to_string()));
    assert!(named(shell, "git-overview-status").is_none());
    access.overview = false;
    shell.edit_workspace(id, "Iterator Lab", access).unwrap();
    assert!(shell.apply_action(&plan).is_err());
    assert!(shell.plan_action(GitStatus).is_err());
    assert!(named(shell, "git-overview-status").is_none());
    show_widgets(shell, None);
    assert!(named(shell, "add-git-overview").is_none());
    shell.close();
    access.overview = true;
    shell.edit_workspace(id, "Iterator Lab", access).unwrap();
    apply(shell, GitStatus);
    until("project metadata", || {
        git_text(shell).contains("0123456789")
    });
    assert!(git_text(shell).contains("main"));
    let saved: serde_json::Value = config::load_for(id, "desktop");
    let index = saved["widgets"]
        .as_array()
        .unwrap()
        .iter()
        .position(|card| card["kind"] == "git_overview")
        .unwrap();
    assert!(!saved.to_string().contains("0123456789"));
    assert!(
        shell.plan_action(GitStatus).is_err(),
        "avoid duplicate cards"
    );
    fs::write(git.join("MERGE_HEAD"), "").unwrap();
    shell.window.check_resize();
    shell.board.refresh_for_test();
    assert!(!git_text(shell).contains("Merge"), "no timer-driven reads");
    click(shell, "git-overview-refresh");
    until("manual refresh", || git_text(shell).contains("Merge"));
    screenshot(shell, "git-overview");
    let branch = "long-branch-".repeat(16);
    fs::write(git.join("HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap();
    fs::write(git.join("refs/heads").join(&branch), "e".repeat(40)).unwrap();
    click(shell, "git-overview-refresh");
    until("long branch", || git_text(shell).contains(&branch));
    let status = named(shell, "git-overview-status").unwrap();
    assert_eq!(
        status.tooltip_text().as_deref(),
        Some(git_text(shell).as_str())
    );
    screenshot(shell, "git-long");

    // Revoke while a response is queued. It must not repopulate the label
    // or tooltip, even when access is restored on the same GTK card.
    button(shell, "git-overview-refresh").clicked();
    access.overview = false;
    shell.edit_workspace(id, "Iterator Lab", access).unwrap();
    pump(90);
    assert_eq!(git_text(shell), "Project overview is off");
    assert!(status.tooltip_text().is_none());
    assert!(!button(shell, "git-overview-refresh").is_sensitive());
    access.overview = true;
    shell.edit_workspace(id, "Iterator Lab", access).unwrap();
    assert!(git_text(shell).starts_with("Refresh"));
    click(shell, "git-overview-refresh");
    until("freshly permitted snapshot", || {
        git_text(shell).contains("Merge")
    });
    shell.switch_workspace(0).unwrap();
    assert!(named(shell, "git-overview-status").is_none());
    assert!(status
        .downcast_ref::<gtk::Label>()
        .unwrap()
        .text()
        .is_empty());
    assert!(status.tooltip_text().is_none());
    shell.switch_workspace(id).unwrap();
    pump(90);
    assert!(
        git_text(shell).starts_with("Refresh"),
        "restoring a card never reads Git"
    );
    click(shell, "git-overview-refresh");
    until("refreshed remounted card", || {
        git_text(shell).contains("Merge")
    });

    // The native gallery uses the same permission gate. Removing the card
    // makes its explicit Add button available again, even without chat.
    show_widgets(shell, None);
    assert!(named(shell, "add-git-overview").is_none());
    shell.close();
    let removed = named(shell, "git-overview-status").unwrap();
    let old_refresh = button(shell, "git-overview-refresh");
    show_widgets(shell, Some(index));
    click(shell, "Remove");
    click(shell, "Remove");
    assert!(named(shell, "git-overview-status").is_none());
    assert!(!old_refresh.is_sensitive() && removed.tooltip_text().is_none());
    show_widgets(shell, None);
    click(shell, "add-git-overview");
    until("gallery snapshot", || git_text(shell).contains("Merge"));
    old_refresh.clicked();
    assert!(removed
        .downcast_ref::<gtk::Label>()
        .unwrap()
        .text()
        .is_empty());
}

fn panel_and_wallpapers(shell: &Rc<Shell>) {
    use Intent::*;
    for action in ACTIONS {
        apply(shell, Action(action.tag));
        match action.target {
            Target::Open(page) => assert_eq!(opened(shell), Some(page)),
            Target::Setting(id) => {
                assert_eq!(opened(shell), Some(Page::Settings));
                assert!(
                    named(shell, &format!("settings-page-{id}")).is_some(),
                    "missing link {id}"
                );
            }
            Target::Panel(_) => assert_eq!(opened(shell), None),
        }
        shell.close();
    }
    let summary = shell.plan_action(AgentActivity).unwrap();
    assert_eq!(summary.detail, shell.agents.activity());
    shell.apply_action(&summary).unwrap();
    assert!(named(shell, "activity-rows").is_some());
    assert_eq!(opened(shell), Some(Page::Agents));
    shell.close();

    // The seeded Dock starts on the right. A regular Dock activation must
    // preserve that preference until a centered Dock is explicitly chosen.
    apply(shell, Action("dock"));
    assert_eq!(shell.taskbar().root.halign(), gtk::Align::End);
    apply(shell, CenteredDock);
    assert_eq!(shell.panel_status()["layout"], "dock");
    assert_eq!(shell.taskbar().root.halign(), gtk::Align::Center);
    shell.taskbar().flush();
    let value: serde_json::Value = config::load("taskbar");
    assert_eq!(value["dock_style"]["align"], "center");
    assert_eq!(value["bar_style"]["align"], "left");

    let id = shell.project().id;
    for name in [
        "Northlight",
        "Emberfall",
        "Tidelight",
        "Starveil",
        "Jellylight",
        "Cindergrove",
        "Prismflow",
        "Sunspoke",
        "Overtone",
        "Umbra",
    ] {
        apply(shell, Wallpaper(name));
        // The previous player remains mounted until the new one is ready.
        // Wait for the committed source so we cannot count an earlier frame.
        let source = name.to_ascii_lowercase();
        until(name, || {
            config::load_for::<serde_json::Value>(id, "wallpaper")["source"] == source
        });
        assert!(shell.board.animation_state().is_some());
    }
    for name in ["Plain", "Dusk", "Night"] {
        apply(shell, Wallpaper(name));
        assert!(shell.board.animation_state().is_none());
        let saved: serde_json::Value = config::load_for(id, "desktop");
        assert_eq!(saved["wallpaper"], name.to_lowercase());
    }
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland desktop_actions"]
fn reviewed_actions() {
    use Intent::*;
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/action-config");
    config::save(
        "taskbar",
        &serde_json::json!({"dock_style":{"align":"right"}}),
    )
    .unwrap();
    let shell = private_shell("action-config");
    assert!(shell.plan_action(GitStatus).is_err());
    assert!(shell.plan_action(Action("unknown")).is_err());
    assert!(shell.plan_action(Wallpaper("user.svg")).is_err());
    for n in [0, 7, 255] {
        assert!(shell.plan_action(TerminalTabs(n, None)).is_err());
    }
    // A dropped plan represents cancellation. Even the max tab count must
    // cause no UI mutation or process launch without a separate approval.
    drop(shell.plan_action(TerminalTabs(6, None)).unwrap());
    assert!(!shell.terminal.is_visible() && !shell.terminal.has_running_sessions());

    let root = Path::new("/case/fixture/home/Desktop actions");
    let folder = root.join("Iterator $(wrong) Lab");
    let other = root.join("Training");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&other).unwrap();
    shell.open_project(&folder, "Iterator Lab").unwrap();
    let id = shell.project().id;
    shell.open_project(&other, "Training").unwrap();
    let before = shell.project();
    assert!(shell.plan_action(SwitchProject("iterator".into())).is_err());
    let target = || SwitchProject("iterator lab".into());
    let stale = shell.plan_action(target()).unwrap();
    shell.switch_workspace(0).unwrap();
    shell.switch_workspace(before.id).unwrap();
    assert!(
        shell.apply_action(&stale).is_err(),
        "same ID after a round trip"
    );

    // Check identity rather than only spelling. The replacement is itself
    // a directory with a valid canonical path, not a broken symlink.
    let plan = shell
        .plan_action(TerminalTabs(2, Some("Iterator Lab".into())))
        .unwrap();
    assert!(plan.detail.contains("Switch") && plan.detail.contains(folder.to_str().unwrap()));
    let moved = root.join("moved");
    fs::rename(&folder, &moved).unwrap();
    fs::create_dir(&folder).unwrap();
    assert!(shell.apply_action(&plan).is_err());
    assert_eq!(shell.project(), before);
    assert!(!shell.terminal.has_running_sessions());
    fs::remove_dir(&folder).unwrap();
    fs::rename(&moved, &folder).unwrap();
    apply(&shell, target());
    assert_eq!(shell.project().id, id);
    shell.archive_workspace(before.id).unwrap();
    assert!(shell.plan_action(SwitchProject("Training".into())).is_err());

    panel_and_wallpapers(&shell);
    git_card(&shell, &folder);
    apply(&shell, SwitchProject("Home".into()));
    apply(&shell, TerminalTabs(2, Some("Iterator LAB".into())));
    let book = shell.terminal.widget().downcast::<gtk::Notebook>().unwrap();
    assert!(shell.terminal.is_visible());
    assert_eq!(book.n_pages(), 2);
    let first = book.nth_page(Some(0)).unwrap();
    shell.terminal.hide();
    apply(&shell, TerminalTabs(1, None));
    apply(&shell, TerminalTabs(1, None));
    assert_eq!(book.n_pages(), 4);
    assert_eq!(book.nth_page(Some(0)).unwrap(), first);
    until("four fresh PTYs in the literal project path", || {
        shell.terminal.test_tab_directories() == vec![Some(folder.clone()); 4]
    });
    shell.window.close();
    pump(75);
    click(&shell, "Close Aster");
    assert!(!shell.window.is_mapped());
}
