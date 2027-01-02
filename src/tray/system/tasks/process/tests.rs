use super::*;

#[test]
fn fields_after_parentheses_use_kernel_column_numbers() {
    let row =
        "78 (editor ) worker) S 12 5 6 7 8 9 10 11 12 13 30 5 16 17 18 19 20 21 999 23 149 25";
    let found = stat(row, 78).unwrap();
    assert_eq!(found.name, "editor ) worker");
    assert_eq!(found.parent, 12);
    assert_eq!(found.ticks, 35);
    assert_eq!(found.start, 999);
    assert_eq!(found.resident, 149);
    assert!(stat(row, 77).is_none());
    for malformed in [
        row.replace(") S ", ") Z "),
        row.replace("editor", "name\n"),
        row.replace("worker", "evil\u{202e}"),
        row.replace("30", &u64::MAX.to_string()),
        row.replace("149", "-1"),
        "78 (short) S".into(),
    ] {
        assert!(stat(&malformed, 78).is_none());
    }
}

#[test]
fn task_ownership_and_protection_are_conservative() {
    assert!(same_user("Name:\tapp\nUid:\t7\t7\t7\t7\n", 7));
    for uids in [
        "0 7 7 7",
        "7 0 7 7",
        "7 7 0 7",
        "7 7 7 0",
        "7",
        "7 7 7 x",
        "7 7 7 7 7",
    ] {
        assert!(!same_user(&format!("Uid: {uids}"), 7));
    }
    assert!(!same_user("Name: 7 7 7 7", 7));
    for name in [
        "aster-comp",
        "aster-desktop",
        "systemd",
        "aster-swaylock",
        "session-lock",
        "session-idle",
        "xfce-polkit",
        "swaylock",
        "dbus-broker-lau",
        "xdg-desktop-portal",
        "pipewire",
    ] {
        assert!(essential(name));
    }
    assert!(!essential("editor"));
    assert!(session_pids()
        .unwrap()
        .contains(&(std::process::id() as i32)));
    let mut id = fixture().tasks.remove(0).id;
    for pid in [-1, 0, 1, std::process::id() as i32] {
        id.pid = pid;
        assert_eq!(verify(&id), Err(PROTECTED));
    }
    assert!(!allowed());
    assert!(matches!(Review::prepare(id), Err(DENIED)));
}

#[test]
fn tasks_keep_duplicate_names_separate_and_report_per_core_usage() {
    let tasks = fixture().tasks;
    assert_eq!(tasks.iter().filter(|t| t.matches("edit")).count(), 2);
    assert_eq!(tasks.iter().filter(|t| t.matches("800")).count(), 1);
    assert!(!tasks[0].protected);
    assert!(tasks[2].protected);
    let elapsed = Duration::from_millis(200);
    assert_eq!(cpu(12, 42, 100, elapsed), Some(150));
    assert_eq!(cpu(12, 12, 100, elapsed), Some(0));
    assert_eq!(cpu(12, 9, 100, elapsed), None);
    assert_eq!(cpu(12, 13, 0, elapsed), None);
    assert_eq!(cpu(12, 13, 100, Duration::ZERO), None);
}

// All action paths below use only an unreaped child of this test, never
// a PID obtained by enumerating the host. Production preview stays read-only.
#[test]
fn one_owned_child_only_after_explicit_confirmation() {
    use std::{os::unix::process::ExitStatusExt, process::Command};
    // SAFETY: This call only queries the kernel's effective UID.
    let uid = unsafe { libc::geteuid() };
    if uid == 0 {
        return; // task control intentionally unavailable to a root shell
    }
    let mut child = Command::new("/usr/bin/sleep").arg("4").spawn().unwrap();
    let (id, info) = sample(child.id() as i32, uid).unwrap();
    assert_eq!(info.parent, std::process::id() as i32);
    assert_eq!(id.name, "sleep");
    let mut stale = id.clone();
    stale.start = stale.start.wrapping_add(1);
    assert!(matches!(Review::pin(stale), Err(CHANGED)));
    let cancel = Review::pin(id.clone()).unwrap();
    drop(cancel);
    assert!(child.try_wait().unwrap().is_none());
    let mut changed = Review::pin(id.clone()).unwrap();
    changed.image.1 = changed.image.1.wrapping_add(1);
    assert_eq!(changed.request(), Err(CHANGED));
    let mut changed = Review::pin(id.clone()).unwrap();
    changed.id.inode = changed.id.inode.wrapping_add(1);
    assert_eq!(changed.request(), Err(CHANGED));
    assert_eq!(Review::pin(id.clone()).unwrap().end(), Err(DENIED));
    assert!(child.try_wait().unwrap().is_none());
    let already_pending = Review::pin(id.clone()).unwrap();
    let confirm = Review::pin(id).unwrap();
    assert_eq!(confirm.request(), Ok("Task ended."));
    assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGTERM));
    assert_eq!(already_pending.request(), Err(CHANGED));
}
