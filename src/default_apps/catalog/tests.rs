//! Pure validation and local disposable files only. GIO application reads
//! and writes are covered in the private Wayland association suite.
use super::*;

#[test]
fn small_explicit_roles_cover_only_reviewable_types() {
    let mut mimes = std::collections::BTreeSet::new();
    assert_eq!(ROLES.len(), 8);
    for role in ROLES {
        assert!((1..=3).contains(&role.types.len()));
        for (_, mime) in role.types {
            assert!(!mime.contains('*'));
            assert!(mimes.insert(*mime));
        }
    }
    assert!(mimes.contains("x-scheme-handler/http") && mimes.contains("x-scheme-handler/https"));
    assert!(mimes.contains("inode/directory") && !mimes.contains("text/html"));
    assert!(!mimes.contains("image/svg+xml") && !mimes.contains("application/octet-stream"));
}

#[test]
fn only_desktop_ids_are_eligible_not_paths_or_control_characters() {
    for bad in [
        "./app.desktop",
        "test.desktop;other.desktop",
        "test\n.desktop",
        "/app.desktop",
        "file:///tmp/app.desktop",
        "app",
    ] {
        assert!(!valid_id(bad));
    }
    for good in [
        "org.example.Draw.desktop",
        "io.asterdesktop.Lumen.desktop",
        "App-2+.desktop",
    ] {
        assert!(valid_id(good));
    }
    assert_eq!(clean("My\napp\u{202e}"), "My�app�");
}

#[test]
fn review_rejects_hidden_unsupported_duplicate_and_current_indices() {
    let target = Candidate {
        app: Handler {
            name: "Gallery".into(),
            id: "Gallery.desktop".into(),
        },
        stamp: Stamp(1, 1, 1, 1, 1),
        supported: vec![0, 1],
    };
    let image = ROLES
        .iter()
        .copied()
        .find(|role| role.id == "images")
        .unwrap();
    let list = Choices {
        defaults: Defaults {
            role: image,
            current: vec![Some(target.app.clone()), None, None],
        },
        profile: None,
        apps: vec![],
    };
    for invalid in [vec![], vec![0], vec![2], vec![1, 1], vec![usize::MAX]] {
        assert!(!list.plan(&target, invalid).reviewed());
    }
    assert!(list.plan(&target, vec![1]).reviewed());
}

#[test]
fn profile_guard_protects_existing_preferences() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mimeapps.list");
    assert!(matches!(profile(&file), Ok(None)));
    let original = "[Default Applications]\ntext/plain=test.desktop;\n";
    fs::write(&file, original).unwrap();
    let first = profile(&file).unwrap();
    assert!(first.is_some());
    fs::write(&file, format!("{original}\n")).unwrap();
    assert!(profile(&file).unwrap() != first);
    let link = dir.path().join("linked");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert!(profile(&link).is_err());
    let duplicate = dir.path().join("duplicate");
    fs::hard_link(&file, &duplicate).unwrap();
    assert!(profile(&file).is_err());
    fs::remove_file(&duplicate).unwrap();
    for mode in [0o444, 0o464, 0o666] {
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
        assert!(profile(&file).is_err());
    }
    fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
    assert!(profile(&file).is_ok());
    assert!(profile(dir.path()).is_err());
    for invalid in [
        "[Unrelated]\nx=y",
        "not a key file",
        "[Added Associations]\n\0invalid",
    ] {
        fs::write(&file, invalid).unwrap();
        assert!(profile(&file).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), invalid);
    }
    fs::File::create(&file).unwrap().set_len(LIMIT + 1).unwrap();
    assert!(profile(&file).is_err());
}
