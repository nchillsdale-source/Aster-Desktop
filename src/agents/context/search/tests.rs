//! Search tests operate on disposable projects only. Nothing here needs a
//! model, a graphical session, or access to a real project directory.
use super::*;
use crate::{agents::context::inspect, workspaces::Access};
use std::{fs, os::unix::fs::symlink, path::Path};
use tempfile::tempdir;

static LIVE: AtomicBool = AtomicBool::new(false);

fn project(root: &Path) -> Project {
    Project {
        id: 1,
        name: "Fixture".into(),
        root: Some(root.to_owned()),
        archived: false,
        access: Access {
            files: true,
            search: true,
            local_ai: false,
            ..Access::default()
        },
    }
}

fn scope(root: &Path) -> Scope {
    Scope::new(&project(root), &inspect(root, &LIVE).unwrap()).unwrap()
}

#[test]
fn requires_all_grants_but_no_model_and_obeys_cancellation() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("lib.rs"), "example").unwrap();
    let scan = inspect(root, &LIVE).unwrap();
    let mut p = project(root);
    p.access.search = false;
    assert!(Scope::new(&p, &scan).is_none());
    p.access.search = true;
    p.access.files = false;
    assert!(Scope::new(&p, &scan).is_none());
    p.access.files = true;
    p.access.overview = false;
    assert!(Scope::new(&p, &scan).is_none());
    p.access.overview = true;
    p.archived = true;
    assert!(Scope::new(&p, &scan).is_none());
    p.archived = false;
    p.id = 0;
    assert!(Scope::new(&p, &scan).is_none());
    let scope = scope(root);
    for bad in ["", "  ", "a\nb", &"a".repeat(QUERY_LIMIT + 1)] {
        assert!(scope.search(bad, false, &LIVE).is_err());
    }
    let cancelled = AtomicBool::new(true);
    assert!(scope.search("example", false, &cancelled).is_err());
    let results = scope.search("example", false, &LIVE).unwrap();
    assert!(scope.preview(&results.hits[0], &cancelled).is_err());
}

#[test]
fn links_are_literal_numbered_and_clip_to_two_surrounding_lines() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("src/main.rs"),
        "omit\r\n\r\n   Ā音\r\n[A].* [A].*\r\n    five\r\n6\r\n[a].*\r\n",
    )
    .unwrap();
    fs::write(root.join("src/two.rs"), format!("{}[A].*", "İ".repeat(300))).unwrap();
    let scope = scope(root);
    let found = scope.search("[a].*", false, &LIVE).unwrap();
    assert_eq!(
        found.hits.iter().map(Hit::label).collect::<Vec<_>>(),
        ["src/main.rs:4", "src/main.rs:7", "src/two.rs:1"]
    );
    assert!(found.hits[2].snippet.ends_with("[A].*"));
    assert_eq!(found.hits[2].excerpt_position(), (0, 310));
    assert_eq!(found.hits[0].excerpt_position(), (2, 10));
    assert_eq!(
        scope.preview(&found.hits[0], &LIVE).unwrap(),
        "      2 | \n      3 |    Ā音\n>     4 | [A].* [A].*\n      5 |     five\n      6 | 6"
    );
    assert_eq!(
        scope
            .preview(&found.hits[1], &LIVE)
            .unwrap()
            .lines()
            .count(),
        3
    );
    assert_eq!(scope.search("[a].*", true, &LIVE).unwrap().hits.len(), 1);
}

#[test]
fn search_never_exposes_omitted_files_binary_text_or_sensitive_neighbors() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    for (file, text) in [
        ("lib.rs", "needle"),
        ("README.md", "needle\npassword=omitted"),
        ("binary.rs", "needle\0"),
        ("bidi.rs", "needle\u{202e}hidden"),
        ("suspicious.rs", "needle\rhidden"),
        ("secrets.md", "needle"),
        (".hidden.md", "needle"),
        ("unknown.xyz", "needle"),
    ] {
        fs::write(root.join(file), text).unwrap();
    }
    fs::write(root.join("large.rs"), "needle".repeat(3000)).unwrap();
    fs::write(root.join("swap.rs"), "needle").unwrap();
    let scope = scope(root);
    // Changes after discovery cannot expand the set of eligible paths.
    fs::write(root.join("new.rs"), "needle").unwrap();
    fs::remove_file(root.join("swap.rs")).unwrap();
    symlink("new.rs", root.join("swap.rs")).unwrap();
    let result = scope.search("needle", false, &LIVE).unwrap();
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].label(), "lib.rs:1");
    assert_eq!(result.skipped, 5);
}

#[test]
fn races_fail_closed_on_file_or_directory_replacement() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("lib.rs"), "example").unwrap();
    let scope = scope(&root);
    let hit = scope
        .search("example", false, &LIVE)
        .unwrap()
        .hits
        .remove(0);
    assert!(scope.preview(&hit, &LIVE).is_ok());
    // Simulate a timestamp that failed to change during a same-size write.
    let mut stale = hit.clone();
    stale.fingerprint = fingerprint("another");
    assert!(scope.preview(&stale, &LIVE).is_err());
    fs::write(root.join("new.rs"), "example").unwrap();
    fs::rename(root.join("new.rs"), root.join("lib.rs")).unwrap();
    assert!(scope.preview(&hit, &LIVE).is_err());
    let current = scope
        .search("example", false, &LIVE)
        .unwrap()
        .hits
        .remove(0);
    fs::rename(&root, temp.path().join("old")).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("lib.rs"), "another example").unwrap();
    assert!(scope.search("example", false, &LIVE).is_err());
    assert!(scope.preview(&current, &LIVE).is_err());
}

#[test]
fn limits_are_visible_and_bounded_even_without_matches() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("lib.rs"), "match\n".repeat(MAX_MATCHES)).unwrap();
    let found = scope(root).search("match", false, &LIVE).unwrap();
    assert_eq!(found.hits.len(), MAX_MATCHES);
    assert!(!found.truncated);
    for index in 0..MAX_CHOICES {
        fs::write(root.join(format!("z{index}.txt")), "match").unwrap();
    }
    let scope = scope(root);
    let found = scope.search("match", false, &LIVE).unwrap();
    assert!(found.truncated && found.message().contains("Partial"));
    assert_eq!(found.hits.len(), MAX_MATCHES);
    let empty = scope.search("absent", false, &LIVE).unwrap();
    assert!(empty.partial && empty.message().contains("Partial"));
    assert_eq!(empty.scanned, MAX_CHOICES);
}
