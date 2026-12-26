//! Exercise the real notebook and private PTYs from live_tabs. Use shell
//! variables and actual working directories to detect accidental restarts,
//! even if a replacement tab happened to receive the same visible number.

use super::*;
use std::{env, fs, path::Path};

#[track_caller]
fn cwd(tab: &Tab, expected: &Path) {
    wait_until(|| tab.shell.test_directory().as_deref() == Some(expected));
}

pub(super) fn exercise(terminal: &Terminal) {
    let drawer = terminal.widget();
    let inner = &terminal.0;
    let before = env::current_dir().unwrap();
    let home = glib::home_dir();
    // Deliberately include shell syntax. It must remain a literal filename.
    let a = home.join("A $(printf wrong) 'α';");
    let child = a.join("child");
    let b = home.join("B");
    fs::create_dir_all(&child).unwrap();
    fs::create_dir(&b).unwrap();
    let shifted = ModifierType::CONTROL_MASK | ModifierType::SHIFT_MASK;

    // Visiting even many projects must not retain empty workspaces or start
    // shell profiles that the user did not ask to run.
    for id in 1..=40 {
        terminal.switch_workspace(id, Some(&a));
    }
    terminal.switch_workspace(1, Some(&a));
    assert!(inner.parked.borrow().is_empty());
    assert!(!terminal.has_running_sessions());

    // GTK publishes page-added synchronously during both initial creation
    // and reattachment. A host checking quit or archive at that instant must
    // already see the tab as busy. Assert outside the GTK callback.
    let added = Rc::new(RefCell::new(Vec::new()));
    let seen = added.clone();
    let weak = Rc::downgrade(inner);
    let listener = inner.notebook.connect_page_added(move |_, _, _| {
        if let Some(owner) = weak.upgrade() {
            let workspace = owner.workspace.get();
            seen.borrow_mut()
                .push(Terminal(owner).workspace_busy(workspace));
        }
    });
    terminal.show();
    let first = inner.current_tab().unwrap();
    // Switch before GTK gets a turn to deliver VTE's asynchronous callback.
    assert!(terminal.workspace_busy(1));
    terminal.switch_workspace(2, Some(&b));
    assert!(!terminal.is_visible());
    assert!(!terminal.workspace_busy(2));
    assert_eq!(inner.notebook.n_pages(), 0);
    assert!(first.page.parent().is_none());
    terminal.forget_workspace(1);
    assert!(terminal.workspace_busy(1));
    cwd(&first, &a);
    // More than a PTY buffer and the entire 5,000-line scrollback. The
    // parked VTE must keep draining output for the shell to reach the cd.
    first
        .shell
        .send_test_input("token=34; seq 1 30000 && cd child; echo ready-$((token + 1))\n");
    cwd(&first, &child);

    terminal.show();
    let other = inner.current_tab().unwrap();
    cwd(&other, &b);
    assert_ne!(first.page, other.page);
    assert_eq!(inner.notebook.n_pages(), 1);
    assert!(!press(terminal, ModifierType::MOD1_MASK, key::_2));
    other
        .shell
        .send_test_input("echo project-B-${token:-separate}\n");
    wait_until(|| other.shell.test_text().contains("project-B-separate"));
    inner.preview(|settings| settings.font_size = 14);
    for tab in [&first, &other] {
        assert_eq!(tab.shell.font().size(), 14 * pango::SCALE);
    }

    // Switch with a foreground job running and a close confirmation open.
    // Even a stale click retained by accessibility tools must be inert.
    other
        .shell
        .send_test_input("sleep 0.5; echo job-$((3 + 9))\n");
    wait_until(|| other.shell.confirm_close());
    assert!(press(terminal, shifted, key::W));
    let confirmation = inner.popup.upgrade().unwrap();
    let body = confirmation
        .child()
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap();
    let stale_close = body
        .children()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Box>().ok())
        .flat_map(|row| row.children())
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| button.label().as_deref() == Some("Close Tab"))
        .unwrap();
    terminal.switch_workspace(1, Some(&a));
    inner.notebook.disconnect(listener);
    assert_eq!(added.take(), [true, true, true]);
    assert!(inner.popup.upgrade().is_none());
    stale_close.emit_clicked();
    assert!(terminal.workspace_busy(2));
    terminal.show();
    assert_eq!(inner.current_tab().unwrap().page, first.page);
    cwd(&first, &child);
    first
        .shell
        .send_test_input("echo preserved-$((token + 8))\n");
    wait_until(|| first.shell.test_text().contains("preserved-42"));
    assert!(first.shell.test_text().contains("ready-35"));

    assert!(press(terminal, shifted, key::T));
    let second = inner.current_tab().unwrap();
    cwd(&second, &a); // Starting folder is independent of the first tab's cd.
    assert!(press(terminal, shifted, key::T));
    let third = inner.current_tab().unwrap();
    cwd(&third, &a);
    inner.notebook.reorder_child(&third.page, Some(0));
    inner.notebook.set_current_page(Some(2));
    assert_eq!(inner.current_tab().unwrap().page, second.page);

    terminal.switch_workspace(2, Some(&b));
    terminal.show();
    assert_eq!(inner.current_tab().unwrap().page, other.page);
    wait_until(|| other.shell.test_text().contains("job-12"));
    stale_close.emit_clicked();
    assert!(terminal.workspace_busy(2));
    // A stale close button or a late child exit in another workspace must
    // not act on the visible page with the same tab index.
    let close = second
        .label
        .children()
        .last()
        .unwrap()
        .clone()
        .downcast::<gtk::Button>()
        .unwrap();
    close.emit_clicked();
    third.shell.send_test_input("exit\n");
    let released = third.shell.widget().downgrade();
    drop(third);
    wait_until(|| released.upgrade().is_none());
    assert!(terminal.is_visible());
    assert_eq!(inner.current_tab().unwrap().page, other.page);

    terminal.switch_workspace(1, Some(&a));
    terminal.show();
    assert_eq!(inner.notebook.n_pages(), 2);
    assert_eq!(inner.current_tab().unwrap().page, second.page);
    assert!(press(terminal, ModifierType::MOD1_MASK, key::_1));
    assert_eq!(inner.current_tab().unwrap().page, first.page);
    other.shell.send_test_input("exit\n");
    wait_until(|| !terminal.workspace_busy(2));
    assert!(!inner.parked.borrow().contains_key(&2));
    assert!(terminal.is_visible());
    assert_eq!(inner.current_tab().unwrap().page, first.page);

    terminal.switch_workspace(3, Some(&home.join("missing")));
    terminal.show();
    let failed = inner.current_tab().unwrap();
    wait_until(|| failed.shell.test_text().contains("Cannot enter"));
    assert!(!terminal.workspace_busy(3));
    assert!(terminal.has_running_sessions());
    terminal.forget_workspace(3);
    assert_eq!(inner.notebook.n_pages(), 1); // Don't drop an active page.
    let failed_view = failed.shell.widget().downgrade();
    drop(failed);

    let original = home.join("checkout");
    fs::create_dir(&original).unwrap();
    terminal.switch_workspace(4, Some(&original));
    terminal.forget_workspace(3);
    wait_until(|| failed_view.upgrade().is_none());
    fs::rename(&original, home.join("renamed")).unwrap();
    std::os::unix::fs::symlink(&b, &original).unwrap();
    terminal.show();
    assert!(!terminal.workspace_busy(4));
    assert!(!inner.current_tab().unwrap().shell.has_process());

    terminal.switch_workspace(0, None);
    terminal.forget_workspace(4);
    terminal.show();
    let personal = inner.current_tab().unwrap();
    cwd(&personal, &home);
    assert!(terminal.workspace_busy(0));
    personal.shell.send_test_input("exit\n");
    wait_until(|| !terminal.is_visible());
    assert!(terminal.has_running_sessions()); // Both A jobs still exist.
    first.shell.send_test_input("exit\n");
    second.shell.send_test_input("exit\n");
    wait_until(|| !terminal.has_running_sessions());
    assert!(inner.parked.borrow().is_empty());
    assert_eq!(terminal.widget(), drawer);
    assert_eq!(env::current_dir().unwrap(), before);
}
