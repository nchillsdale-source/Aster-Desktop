//! Every fixture lives in a fresh temporary folder. No scan inspects a real
//! checkout, the developer's home, credentials or the desktop session.

use super::*;
use std::{
    ffi::CString,
    fs,
    os::unix::{ffi::OsStrExt, fs::symlink},
};
use tempfile::tempdir;

fn overview(root: &Path) -> Overview {
    inspect(root, &AtomicBool::new(false)).unwrap()
}

#[test]
fn names_only_overview_lists_builds_sources_and_entry_points() {
    let sandbox = tempdir().unwrap();
    let root = sandbox.path();
    fs::create_dir_all(root.join("src/bin")).unwrap();
    let paths = [
        "Cargo.toml",
        "README.md",
        "src/bin/tool.rs",
        "src/lib.rs",
        "src/main.rs",
        "web.ts",
    ];
    for name in paths {
        fs::write(root.join(name), "BODY_NEVER_BELONGS_IN_REPORT").unwrap();
    }
    let scan = overview(root);
    assert_eq!(scan.files, paths);
    assert!(scan.report.contains("Rust (3)"));
    assert!(scan.report.contains("TypeScript (1)"));
    assert!(scan.report.contains("Cargo.toml"));
    assert!(scan.report.contains("src/bin/tool.rs"));
    assert!(scan.report.contains("src/main.rs"));
    assert!(!scan.report.contains("BODY_NEVER"));
    assert!(!scan.report.contains(root.to_str().unwrap()));
    assert_eq!(scan.report, overview(root).report);
    // An overview has no dependency on file contents, even invalid UTF-8.
    fs::write(root.join("src/main.rs"), [0xff, 0]).unwrap();
    assert_eq!(scan.report, overview(root).report);
    assert!(attachment(root, "src/main.rs").is_err());
}

#[test]
fn policy_is_identical_for_picker_and_direct_requests() {
    let sandbox = tempdir().unwrap();
    let root = sandbox.path();
    for path in [
        "target",
        "dist",
        "node_modules",
        "vendor",
        "build",
        "__pycache__",
        ".git",
        "secrets",
    ] {
        fs::create_dir(root.join(path)).unwrap();
        let file = format!("{path}/main.rs");
        fs::write(root.join(&file), "private").unwrap();
        assert!(attachment(root, &file).is_err());
    }
    for name in [
        ".env",
        ".config.toml",
        "API_KEY.txt",
        "private-key.pem.txt",
        "credentialS.JSON",
        "token.ts",
        "service-account.json",
        "id_rsa.txt",
        "config.local.json",
        "bad\nfile.rs",
        "bad\u{202e}txt.rs",
        "file.bin",
        "bundle.min.js",
    ] {
        fs::write(root.join(name), "private").unwrap();
        assert!(attachment(root, name).is_err(), "{name:?}");
    }
    for name in [
        "/outside.rs",
        "../outside.rs",
        "src/../main.rs",
        "src//main.rs",
        "src/./main.rs",
        "src\\main.rs",
        "src/",
        "",
        "src/a/b/c/d/main.rs",
        "main.rs\0",
    ] {
        assert!(!allowed_path(name), "{name:?}");
    }
    fs::write(root.join("a file.py"), "print('ok')\n").unwrap();
    let scan = overview(root);
    assert_eq!(scan.files, ["a file.py"]);
    assert!(!scan.report.contains("bad"));
    assert!(!scan.report.contains("main.rs"));
}

#[test]
fn preview_is_exact_bounded_plain_text() {
    let sandbox = tempdir().unwrap();
    let root = sandbox.path();
    let preview = |body: &[u8]| {
        fs::write(root.join("note.txt"), body).unwrap();
        attachment(root, "note.txt")
    };
    let original = "Café\t— 你好\r\n";
    assert_eq!(preview(original.as_bytes()).unwrap(), original);
    let full = "é".repeat(MAX_FILE as usize / 2);
    assert_eq!(preview(full.as_bytes()).unwrap(), full);
    let too_long = format!("{full}x");
    assert!(preview(too_long.as_bytes()).unwrap_err().contains("16 KiB"));
    assert!(overview(root).files.is_empty());
    assert!(preview(b"hello\0there").is_err());
    assert!(preview(b"replace\rthis").is_err());
    assert!(preview("draft\u{202e}txt.exe".as_bytes()).is_err());
    assert!(preview(b"\x1b[2J").is_err());
    assert!(preview(b"\xfe\xff").is_err());
    for example in [
        "-----BEGIN OPENSSH PRIVATE KEY-----",
        "API_KEY=example",
        r#"{"name":"app","password":"example"}"#,
        "authorization: Bearer example",
    ] {
        let error = preview(example.as_bytes()).unwrap_err();
        assert!(!error.contains("example"));
    }
}

#[test]
fn root_ancestors_children_hardlinks_and_special_files_cannot_escape() {
    let sandbox = tempdir().unwrap();
    let base = sandbox.path();
    let root = base.join("real/project");
    fs::create_dir_all(&root).unwrap();
    fs::write(base.join("outside.rs"), "outside").unwrap();
    symlink(base.join("real"), base.join("alias")).unwrap();
    symlink(base, root.join("external")).unwrap();
    symlink(base.join("outside.rs"), root.join("alias.rs")).unwrap();
    fs::hard_link(base.join("outside.rs"), root.join("hard.rs")).unwrap();
    let pipe = CString::new(root.join("pipe.rs").as_os_str().as_bytes()).unwrap();
    // SAFETY: create a private FIFO with a valid NUL-terminated path. No
    // writer exists, so a blocking open would hang this regression test.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    assert!(overview(&root).files.is_empty());
    for name in ["external/outside.rs", "alias.rs", "hard.rs", "pipe.rs"] {
        assert!(attachment(&root, name).is_err());
    }
    let alias = base.join("alias/project");
    assert!(inspect(&alias, &AtomicBool::new(false)).is_err());
    fs::write(root.join("main.rs"), "visible").unwrap();
    assert!(attachment(&alias, "main.rs").is_err());
    assert_eq!(attachment(&root, "main.rs").unwrap(), "visible");
}

#[test]
fn replacing_a_name_cannot_redirect_a_pinned_read() {
    let sandbox = tempdir().unwrap();
    let root = files::project(sandbox.path()).unwrap();
    let path = sandbox.path().join("main.rs");
    fs::write(&path, "inspected").unwrap();
    let pinned = files::pin(Some(&root), "main.rs".as_ref()).unwrap();
    fs::rename(&path, sandbox.path().join("saved.rs")).unwrap();
    fs::write(&path, "replacement").unwrap();
    let info = pinned.metadata().unwrap();
    let (text, _) = files::read_pinned(&pinned, &info).unwrap();
    assert_eq!(text, "inspected");
    assert_eq!(files::read(&root, "main.rs").unwrap(), "replacement");
}

#[test]
fn replaced_directory_is_rechecked_after_discovery() {
    let sandbox = tempdir().unwrap();
    let base = sandbox.path();
    let root = base.join("project");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("main.rs"), "inside").unwrap();
    fs::write(base.join("main.rs"), "outside").unwrap();
    let path = overview(&root).files.pop().unwrap();
    fs::rename(&src, root.join("saved")).unwrap();
    symlink(base, &src).unwrap();
    assert!(attachment(&root, &path).is_err());
    fs::remove_file(&src).unwrap();
    fs::rename(root.join("saved"), &src).unwrap();

    // Whether a particular open sees a real directory, no entry or a link
    // while it is being exchanged, it must never see the outside file.
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..64 {
                fs::rename(&src, root.join("saved")).unwrap();
                symlink(base, &src).unwrap();
                fs::remove_file(&src).unwrap();
                fs::rename(root.join("saved"), &src).unwrap();
            }
        });
        for _ in 0..128 {
            if let Ok(text) = attachment(&root, &path) {
                assert_eq!(text, "inside");
            }
        }
    });
    assert_eq!(attachment(&root, &path).unwrap(), "inside");
}

#[test]
fn bounded_scans_report_limits_and_prefer_entry_points() {
    let sandbox = tempdir().unwrap();
    let root = sandbox.path();
    for i in 0..MAX_CHOICES + 10 {
        fs::write(root.join(format!("item{i}.rs")), "").unwrap();
    }
    fs::write(root.join("main.rs"), "").unwrap();
    for i in 0..MAX_FOLDERS + 1 {
        let dir = root.join(format!("folder{i}"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("app.ts"), "").unwrap();
    }
    let scan = overview(root);
    assert_eq!(scan.files.len(), MAX_CHOICES);
    assert!(scan.files.iter().any(|p| p == "main.rs"));
    assert!(scan.report.len() <= 4096);
    assert!(scan.report.contains("Partial scan"));
    assert!(inspect(root, &AtomicBool::new(true)).is_err());
}

#[test]
fn ignored_names_still_consume_the_directory_budget() {
    let sandbox = tempdir().unwrap();
    for i in 0..MAX_DIRECTORY + 1 {
        fs::write(sandbox.path().join(format!(".ignored{i}")), "").unwrap();
    }
    let scan = overview(sandbox.path());
    assert!(scan.files.is_empty());
    assert!(scan.report.contains("Partial scan"));
}

#[test]
fn project_wide_budget_applies_across_small_folders() {
    let sandbox = tempdir().unwrap();
    let root = sandbox.path();
    // Eight folders just below the single-directory threshold and their
    // entries consume the entire budget before reaching the last sibling.
    for i in 0..MAX_ENTRIES / MAX_DIRECTORY {
        let dir = root.join(format!("a{i}"));
        fs::create_dir(&dir).unwrap();
        for item in 0..MAX_DIRECTORY - 1 {
            fs::write(dir.join(format!(".item{item}")), "").unwrap();
        }
    }
    fs::create_dir(root.join("z")).unwrap();
    fs::write(root.join("z/app.py"), "").unwrap();
    let scan = overview(root);
    assert!(scan.report.contains("Partial scan"));
    assert!(scan.files.is_empty());
}

#[test]
fn depth_limit_and_build_only_hints_do_not_invent_source_counts() {
    let sandbox = tempdir().unwrap();
    let root = sandbox.path();
    fs::create_dir_all(root.join("a/b/c/d/e")).unwrap();
    fs::write(root.join("a/b/c/d/e/main.rs"), "").unwrap();
    fs::write(root.join("Cargo.toml"), "").unwrap();
    fs::write(root.join("a/b/c/d/page.tsx"), "").unwrap();
    let scan = overview(root);
    assert!(scan.report.contains("Rust (build file)"));
    assert!(scan.report.contains("TypeScript (1)"));
    assert!(!scan.report.contains("main.rs"));
    assert!(scan.report.contains("Partial scan"));
    assert!(attachment(root, "a/b/c/d/e/main.rs").is_err());
    assert_eq!(scan.files, ["Cargo.toml", "a/b/c/d/page.tsx"]);
}
