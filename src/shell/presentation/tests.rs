use super::*;
use std::os::unix::fs::{self as unix, MetadataExt};

#[test]
fn presentation_only_recovers_in_the_same_login() {
    let first = tempfile::tempdir().unwrap();
    let next = tempfile::tempdir().unwrap();
    let marker = first.path().join(MARKER);
    assert!(!State::new(Some(marker.clone())).enabled.get());
    State::mark(&marker, true).unwrap();
    assert!(State::new(Some(marker.clone())).enabled.get());
    let meta = fs::symlink_metadata(&marker).unwrap();
    assert!(meta.is_file());
    assert_eq!(meta.len(), 0, "the marker must not contain user data");
    assert_eq!(meta.mode() & 0o077, 0);
    assert!(!State::new(Some(next.path().join(MARKER))).enabled.get());
    assert!(!State::new(None).enabled.get());
    State::mark(&marker, false).unwrap();
    State::mark(&marker, false).unwrap();
    assert!(!State::new(Some(marker)).enabled.get());
}

#[test]
fn presentation_uses_only_a_private_marker_and_never_overwrites() {
    let login = tempfile::tempdir().unwrap();
    let marker = login.path().join(MARKER);
    let other = login.path().join("sample");
    fs::write(&other, b"keep").unwrap();
    unix::symlink(&other, &marker).unwrap();
    assert!(State::new(Some(marker.clone())).enabled.get());
    assert!(State::mark(&marker, true).is_err());
    State::mark(&marker, false).unwrap();
    assert_eq!(fs::read(&other).unwrap(), b"keep");
    // Session teardown must not recreate the supervisor's directory.
    drop(login);
    assert!(State::mark(&marker, true).is_err());
    assert!(!marker.exists());
}

#[test]
fn presentation_covers_private_tools_and_keeps_settings_and_launching_available() {
    for page in [
        Page::Widgets(None),
        Page::Widgets(Some(1)),
        Page::Status(false),
        Page::Status(true),
        Page::Clipboard,
        Page::Trash,
        Page::Calendar,
        Page::Assistant,
        Page::Workspaces,
        Page::WorkspaceSettings(42, true),
        Page::Handoff,
        Page::LocalMcp,
        Page::Agents,
        Page::ModelMonitor,
        Page::Explanation,
        Page::Support(crate::support::Mode::Bug),
    ] {
        assert!(page.private_when_presenting(), "{page:?}");
    }
    for page in [
        Page::Settings,
        Page::Quick,
        Page::Keys,
        Page::Power,
        Page::Palette,
        Page::Overview,
        Page::Quit,
    ] {
        assert!(!page.private_when_presenting(), "{page:?}");
    }
    let private = |id: &str| {
        super::super::settings::ENTRIES
            .iter()
            .find(|entry| entry.id == id)
            .unwrap()
            .private_when_presenting()
    };
    for id in [
        "network",
        "bluetooth",
        "audio",
        "theme-studio",
        "workspace",
        "widgets",
        "file-search",
        "windows",
        "project-apps",
        "support",
        "displays",
        "display-profiles",
        "audio-profiles",
        "time-machine",
        "agent-activity",
        "wallpaper",
        "backups",
        "system",
    ] {
        assert!(private(id), "{id}");
    }
    for id in [
        "presentation",
        "gaming",
        "accessibility",
        "keyboard",
        "language",
        "portals",
    ] {
        assert!(!private(id), "{id}");
    }
}
