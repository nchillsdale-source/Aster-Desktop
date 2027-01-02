use super::*;
use std::fs;
use std::os::unix::fs::{symlink, MetadataExt};

fn edit(root: &Path, path: &str, text: &str) -> Result<Plan, String> {
    Form {
        path: path.into(),
        text: text.into(),
        ..Form::default()
    }
    .prepare(root, &AtomicBool::new(false))
}

fn check(root: &Path, tool: Tool, files: &str) -> Result<Plan, String> {
    Form {
        kind: Kind::Check,
        tool,
        paths: files.into(),
        ..Form::default()
    }
    .prepare(root, &AtomicBool::new(false))
}

#[test]
fn withdrawn_reviews_stop_before_validating_paths_or_checks() {
    for kind in [Kind::Edit, Kind::Check] {
        let form = Form {
            kind,
            ..Form::default()
        };
        let result = form.prepare(Path::new("not-a-project"), &AtomicBool::new(true));
        assert_eq!(result.unwrap_err(), "Project read cancelled.");
    }
}

fn apply(plan: Plan, root: &Path) -> Result<(String, Option<Plan>), String> {
    plan.execute(root, &AtomicBool::new(false))
}

#[test]
fn reviewed_text_allows_crlf_but_rejects_bare_carriage_returns() {
    assert!(check_text("one\r\ntwo\nthree\r\n").is_ok());
    for text in [
        "one\rtwo",
        "one\r\r\n",
        "one\r\ntwo\r",
        "one\u{00ad}two",
        "one\r\nApi_Key=example",
    ] {
        assert!(check_text(text).is_err(), "{text:?}");
    }
}

#[test]
fn only_structured_bounded_candidates_reach_the_editor() {
    for reply in [
        r#"{"path":"a.rs","text":"ok","command":"something"}"#,
        r#"{"path":"a.rs","path":"b.rs","text":"ok"}"#,
        r#"{"path":"a.rs","text":"x\u202ey"}"#,
        r#"{"path":"a.rs","text":"token=demo"}"#,
        r#"{"path":"../a.rs","text":"ok"}"#,
        r#"{"path":".env","text":"ok"}"#,
        r#"{"path":"a.rs","text":null}"#,
        r#"{"path":"a.rs","text":"ok"} anything else"#,
    ] {
        assert!(Form::proposal(Kind::Edit, reply).is_err(), "{reply}");
    }
    for reply in [
        r#"{"tool":"sh","files":["main.rs"]}"#,
        r#"{"tool":"count","files":["../notes.md"]}"#,
        r#"{"tool":"count","files":["README.md"],"argv":["-v"]}"#,
        r#"{"tool":"count","files":["main.rs\nsecret.py"]}"#,
    ] {
        assert!(Form::proposal(Kind::Check, reply).is_err(), "{reply}");
    }
    let form = Form::proposal(
        Kind::Check,
        r#"{"tool":"json","files":["a.json","b.json"]}"#,
    )
    .unwrap();
    assert_eq!(form.paths, "a.json\nb.json");
    assert_eq!(form.tool, Tool::Json);
}

#[test]
fn exact_file_or_nothing_on_edit_create_and_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("src")).unwrap();
    let path = root.join("src/lib.rs");
    fs::write(&path, "first\n").unwrap();
    let permissions = || {
        let meta = fs::metadata(&path).unwrap();
        (meta.uid(), meta.gid(), meta.mode())
    };
    let before = permissions();
    let plan = edit(root, "src/lib.rs", "second\n").unwrap();
    assert!(plan.details().contains("-first\n+second\n"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "first\n");
    let (_, undo) = apply(plan, root).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "second\n");
    assert_eq!(permissions(), before);
    apply(undo.unwrap(), root).unwrap();
    assert_eq!(permissions(), before);
    assert_eq!(fs::read_to_string(&path).unwrap(), "first\n");
    let (_, undo) = apply(edit(root, "src/New name.txt", "hello").unwrap(), root).unwrap();
    assert!(root.join("src/New name.txt").is_file());
    apply(undo.unwrap(), root).unwrap();
    assert_eq!(root.join("src").read_dir().unwrap().count(), 1);

    let plan = edit(root, "src/lib.rs", "proposed").unwrap();
    fs::write(&path, "concurrent").unwrap();
    assert!(apply(plan, root).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "concurrent");
    let plan = edit(root, "src/a.txt", "new").unwrap();
    fs::write(root.join("src/a.txt"), "other").unwrap();
    assert!(apply(plan, root).is_err());
    assert_eq!(fs::read_to_string(root.join("src/a.txt")).unwrap(), "other");
    let (_, undo) = apply(edit(root, "src/lib.rs", "third").unwrap(), root).unwrap();
    fs::write(&path, "later").unwrap();
    assert!(apply(undo.unwrap(), root).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "later");
}

#[test]
fn edit_refuses_to_discard_metadata_including_changes_after_review() {
    use std::os::fd::AsRawFd;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let path = root.join("sample.txt");
    fs::write(&path, "original").unwrap();
    let reviewed = edit(root, "sample.txt", "update").unwrap();
    let file = fs::File::open(&path).unwrap();
    let original = file.metadata().unwrap().ino();
    // SAFETY: only the disposable file is touched. Both the static C name
    // and the one-byte value are valid for the duration of the syscall.
    let rc = unsafe {
        libc::fsetxattr(
            file.as_raw_fd(),
            c"user.aster_test".as_ptr(),
            b"x".as_ptr().cast(),
            1,
            0,
        )
    };
    if rc != 0 {
        // Some temporary filesystems cannot represent extended attributes.
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ENOTSUP)
        );
        return;
    }
    assert!(apply(reviewed, root).is_err());
    assert!(edit(root, "sample.txt", "again")
        .unwrap_err()
        .contains("attributes"));
    assert_eq!(fs::metadata(&path).unwrap().ino(), original);
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    assert_eq!(root.read_dir().unwrap().count(), 1);
}

#[test]
fn links_checkout_replacements_and_hidden_or_sensitive_paths_are_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("checkout");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("main.rs"), "old").unwrap();
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("main.rs"), "private data").unwrap();
    symlink(outside.join("main.rs"), src.join("link.rs")).unwrap();
    fs::hard_link(outside.join("main.rs"), src.join("hard.rs")).unwrap();
    fs::write(src.join("report.txt"), "password = demo").unwrap();
    for path in [
        "",
        "src/link.rs",
        "src/hard.rs",
        "src/report.txt",
        "src/.env",
        "/tmp/notes.txt",
        "src/../main.rs",
        "src/private.rs",
        "target/main.rs",
        "src/keys.json",
    ] {
        assert!(edit(&root, path, "test").is_err(), "{path}");
    }
    let plan = edit(&root, "src/main.rs", "proposed").unwrap();
    fs::rename(&src, root.join("old")).unwrap();
    symlink(&outside, &src).unwrap();
    assert!(apply(plan, &root).is_err());
    assert_eq!(
        fs::read_to_string(outside.join("main.rs")).unwrap(),
        "private data"
    );
    let plan = edit(&root, "doc.md", "new").unwrap();
    fs::rename(&root, tmp.path().join("previous")).unwrap();
    fs::create_dir(&root).unwrap();
    assert!(apply(plan, &root).is_err());
    assert!(root.read_dir().unwrap().next().is_none());
}

#[test]
#[ignore = "private Bubblewrap namespace via scripts/test-wayland"]
fn sandboxed_checks() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("a name.txt"), "hello world\n").unwrap();
    fs::write(root.join("-version.txt"), "test\n").unwrap();
    let count = check(root, Tool::Count, "a name.txt\n-version.txt").unwrap();
    assert!(count.details().contains("./-version.txt"));
    let (text, _) = apply(count, root).unwrap();
    assert!(
        text.contains("a name.txt") && text.contains("total"),
        "{text}"
    );
    fs::write(root.join("a.json"), r#"{"ok":true}"#).unwrap();
    let plan = check(root, Tool::Json, "a.json").unwrap();
    apply(plan.clone(), root).unwrap();
    fs::write(root.join("a.json"), "{").unwrap();
    assert!(apply(plan, root).unwrap_err().contains("changed"));
    assert!(apply(check(root, Tool::Json, "a.json").unwrap(), root).is_err());
    fs::write(root.join("a.json"), "false").unwrap();
    for second in ["", "   \n", "{} {}", "[1]\ntrue"] {
        fs::write(root.join("b.json"), second).unwrap();
        let plan = check(root, Tool::Json, "a.json\nb.json").unwrap();
        assert!(apply(plan, root).unwrap_err().contains("b.json"));
    }
    fs::write(root.join("b.json"), "null\n").unwrap();
    apply(check(root, Tool::Json, "a.json\nb.json").unwrap(), root).unwrap();

    if Path::new("/usr/bin/rustfmt").is_file() {
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        apply(check(root, Tool::Rustfmt, "src/main.rs").unwrap(), root).unwrap();
    }
    fs::write(root.join("extra.py"), "total = 7\n").unwrap();
    fs::write(root.join("pyproject.toml"), "[project]\nname = 'sample'\n").unwrap();
    fs::write(
        root.join("test_sum.py"),
        r#"
import os, pathlib, socket, unittest, extra
class TestSum(unittest.TestCase):
    def test_scope(self):
        self.assertEqual(extra.total, 7)
        self.assertEqual(os.getcwd(), '/project')
        self.assertEqual(set(os.listdir()), {'test_sum.py', 'extra.py', 'pyproject.toml'})
        self.assertFalse(os.path.exists('/case'))
        self.assertFalse(os.path.exists('/bin/sh'))
        self.assertFalse(os.path.exists('/proc'))
        self.assertNotIn('WAYLAND_DISPLAY', os.environ)
        self.assertNotIn('DBUS_SESSION_BUS_ADDRESS', os.environ)
        with self.assertRaises(OSError): pathlib.Path('extra.py').write_text('bad')
        with self.assertRaises(OSError): pathlib.Path('new.txt').write_text('bad')
        with self.assertRaises(PermissionError): socket.socket()
        with self.assertRaises(PermissionError): os.fork()
"#,
    )
    .unwrap();
    let (answer, _) = apply(
        check(
            root,
            Tool::Unittest,
            "extra.py\npyproject.toml\ntest_sum.py",
        )
        .unwrap(),
        root,
    )
    .unwrap();
    assert!(
        answer.contains("Ran 1 test") && answer.contains("OK"),
        "{answer}"
    );
    fs::write(root.join("test_sum.py"), "print('x' * 65536)\n").unwrap();
    assert!(
        apply(check(root, Tool::Unittest, "test_sum.py").unwrap(), root)
            .unwrap_err()
            .contains("32 KiB")
    );
    fs::write(root.join("test_sum.py"), "import time\ntime.sleep(60)\n").unwrap();
    let sleeper = check(root, Tool::Unittest, "test_sum.py").unwrap();
    let cancel = AtomicBool::new(false);
    let start = std::time::Instant::now();
    std::thread::scope(|s| {
        let job = s.spawn(|| sleeper.execute(root, &cancel));
        std::thread::sleep(std::time::Duration::from_millis(170));
        cancel.store(true, std::sync::atomic::Ordering::Release);
        assert!(job.join().unwrap().unwrap_err().contains("stopped"));
    });
    assert!(start.elapsed().as_secs() < 3);
    assert_eq!(
        fs::read_to_string(root.join("extra.py")).unwrap(),
        "total = 7\n"
    );
}

mod panel;

#[test]
fn activity_keeps_one_undo_per_file_and_never_replays_a_superseded_id() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut book = Undo::default();
    let epoch = Some(book.epoch());
    for file in ["one.txt", "two.txt", "three.txt", "four.txt", "five.txt"] {
        fs::write(root.join(file), "before").unwrap();
        let (_, inverse) = apply(edit(root, file, "edited").unwrap(), root).unwrap();
        book.committed(file, inverse, epoch);
    }
    assert_eq!(book.entries().count(), 4);
    assert!(book.plan(1).is_none());
    let (_, inverse) = apply(edit(root, "three.txt", "newest").unwrap(), root).unwrap();
    book.committed("three.txt", inverse, epoch);
    assert_eq!(book.entries().count(), 4);
    assert!(book.plan(3).is_none());
    let newest = book.entries().next().unwrap();
    assert_eq!(newest, (6, "three.txt"));

    // A non-head item can be restored without consuming the other copies.
    for (id, path, expected) in [(2, "two.txt", "before"), (6, "three.txt", "edited")] {
        let (_, inverse) = apply(book.plan(id).unwrap(), root).unwrap();
        book.committed(path, inverse, epoch);
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), expected);
        assert!(book.plan(id).is_none());
    }
    assert_eq!(book.entries().count(), 2);
    assert_eq!(fs::read_to_string(root.join("one.txt")).unwrap(), "edited");
}

#[test]
fn cleared_and_disabled_undo_copies_stay_gone_after_worker_completion() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut book = Undo::default();
    let old_epoch = Some(book.epoch());
    let (_, first) = apply(edit(root, "new.txt", "written").unwrap(), root).unwrap();
    book.committed("new.txt", first, old_epoch);
    assert!(book.plan(1).is_some());
    let (_, delayed) = apply(edit(root, "second.txt", "changed").unwrap(), root).unwrap();
    book.clear();
    book.committed("second.txt", delayed, old_epoch);
    let (_, disabled) = apply(edit(root, "last.txt", "changed").unwrap(), root).unwrap();
    book.committed("last.txt", disabled, None);
    assert_eq!(book.entries().count(), 0);
    assert!(book.plan(1).is_none());
    // Clearing local snapshots never removes the files themselves.
    assert_eq!(root.read_dir().unwrap().count(), 3);
}

#[test]
fn undo_refuses_changed_modes_replaced_checkout_and_same_text_at_a_new_inode() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("checkout");
    fs::create_dir(&root).unwrap();
    let mut book = Undo::default();
    for file in ["permissions.txt", "same.txt", "root.txt"] {
        fs::write(root.join(file), "original").unwrap();
        let (_, inverse) = apply(edit(&root, file, "installed").unwrap(), &root).unwrap();
        book.committed(file, inverse, Some(book.epoch()));
    }
    // Change only a mode bit. Even though the file stays writable, the
    // inverse must not publish with permissions the user never reviewed.
    let path = root.join("permissions.txt");
    let mut mode = path.metadata().unwrap().permissions();
    mode.set_mode(mode.mode() ^ 0o100);
    fs::set_permissions(&path, mode).unwrap();
    assert!(apply(book.plan(1).unwrap(), &root).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "installed");
    fs::write(root.join("replacement.txt"), "installed").unwrap();
    fs::rename(root.join("replacement.txt"), root.join("same.txt")).unwrap();
    assert!(apply(book.plan(2).unwrap(), &root).is_err());
    assert_eq!(
        fs::read_to_string(root.join("same.txt")).unwrap(),
        "installed"
    );
    fs::rename(&root, tmp.path().join("previous")).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("root.txt"), "installed").unwrap();
    assert!(apply(book.plan(3).unwrap(), &root).is_err());
    assert_eq!(
        fs::read_to_string(root.join("root.txt")).unwrap(),
        "installed"
    );
}
