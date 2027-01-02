//! The host-side tests feed only these synthetic fixtures to the embedded
//! stdlib reader. The ignored Wayland test exercises the actual sandbox.
use super::*;
use std::{
    collections::HashSet,
    fs::{self, File},
    os::unix::fs::{symlink, MetadataExt},
    process::Command,
    time::{Duration, Instant},
};

const FIXTURES: &str = r#"
import io, sys, tarfile, zipfile
files = [("docs/info.txt", "café".encode()), ("docs/data.bin", b"\x00\nend\n" * 30000),
         ("docs-other.txt", b"skip"), ("A & B <copy>.txt", b"<>")]
with zipfile.ZipFile("Good.ZIP", "w", zipfile.ZIP_DEFLATED) as z:
    for name, data in files:
        z.writestr(name, data)
    z.mkdir("empty/")
with zipfile.ZipFile("link.zip", "w") as z:
    link = zipfile.ZipInfo("link")
    link.external_attr = 0o120777 << 16
    z.writestr(link, "../other")
with zipfile.ZipFile("bad.zip", "w") as z:
    z.writestr("docs/../../outside", b"no")
with zipfile.ZipFile("corrupt.zip", "w") as z:
    z.writestr("first", b"ok")
    z.writestr("second", b"stored-data")
with open("corrupt.zip", "r+b") as f:
    data = f.read().replace(b"stored-data", b"broken-data")
    f.seek(0)
    f.write(data)
for ext, mode in [("tar", "w"), ("tgz", "w:gz"), ("tar.bz2", "w:bz2"),
                  ("tar.xz", "w:xz"), ("tar.zst", "w:zst")]:
    if mode == "w:zst" and sys.version_info < (3, 14):
        continue
    with tarfile.open("Good." + ext, mode) as tar:
        for name, data in files:
            info = tarfile.TarInfo("./" + name)
            info.mode = 0o6777
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
        for name in [".", "./docs", "./empty"]:
            folder = tarfile.TarInfo(name)
            folder.type = tarfile.DIRTYPE
            tar.addfile(folder)
with tarfile.open("link.tar", "w") as tar:
    info = tarfile.TarInfo("ref")
    info.type, info.linkname = tarfile.LNKTYPE, "../other"
    tar.addfile(info)
"#;

fn fixtures() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    assert!(Command::new("/usr/bin/python3")
        .env_clear()
        .current_dir(tmp.path())
        .args(["-I", "-B", "-S", "-c", FIXTURES])
        .status()
        .unwrap()
        .success());
    tmp
}

#[test]
fn late_crc_error_discards_the_whole_stage() {
    let tmp = fixtures();
    let source = tmp.path().join("corrupt.zip");
    let archive = decode(&source, &run_fixture(&source, "-").stdout).unwrap();
    let cancel = preview::Cancel::default();
    let out = tmp.path().join("out");
    let stream = run_fixture(&source, "11");
    assert!(!stream.status.success());
    let mut stage = extract::Stage::new(&out).unwrap();
    assert!(stage
        .receive(&archive, "11", &mut stream.stdout.as_slice(), &cancel)
        .is_err());
    drop(stage);
    assert!(!out.exists());
    assert!(!tmp.path().read_dir().unwrap().any(|e| e
        .unwrap()
        .file_name()
        .as_encoded_bytes()
        .starts_with(b".lumen-extract-")));
}

#[test]
fn opening_again_checks_the_source_from_the_shown_inventory() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("source.zip");
    fs::write(&path, b"original").unwrap();
    let archive = decode(&path, b"end\n").unwrap();
    assert!(archive.reopen().is_ok());
    fs::rename(&path, tmp.path().join("old")).unwrap();
    fs::write(&path, b"new data").unwrap();
    assert_eq!(archive.reopen().unwrap_err(), catalog::CHANGED);
}

fn run_fixture(path: &Path, choices: &str) -> std::process::Output {
    Command::new("/usr/bin/python3")
        .env_clear()
        .stdin(File::open(path).unwrap())
        .args(catalog::args(path, choices))
        .output()
        .unwrap()
}

fn decode(path: &Path, mut data: &[u8]) -> Result<Archive> {
    let stamp = operations::Stamp::new(&fs::metadata(path).unwrap());
    catalog::decode(path, stamp, &mut data, &preview::Cancel::default())
}

#[test]
fn zip_and_tar_preserve_bytes_strip_permissions_and_select_by_component() {
    let tmp = fixtures();
    let cancel = preview::Cancel::default();
    for ext in ["ZIP", "tar", "tgz", "tar.bz2", "tar.xz", "tar.zst"] {
        let path = tmp.path().join(format!("Good.{ext}"));
        if ext == "tar.zst" && !path.exists() {
            continue;
        }
        assert!(supported(&path));
        assert_eq!(catalog::default_folder(&path), tmp.path().join("Good"));
        let scan = run_fixture(&path, "-");
        assert!(scan.status.success(), "{ext} {:?}", scan.stdout);
        let archive = decode(&path, &scan.stdout).unwrap();
        assert_eq!(archive.bytes, 180_011);
        assert_eq!(archive.nodes.len(), 6);
        let selected = HashSet::from([PathBuf::from("docs")]);
        for (selection, suffix) in [(None, "all"), (Some(&selected), "docs")] {
            let choices = archive.choices(selection);
            let stream = run_fixture(&path, &choices);
            assert!(stream.status.success(), "{ext} {suffix}");
            let out = tmp.path().join(format!("{ext}-{suffix}"));
            let mut stage = extract::Stage::new(&out).unwrap();
            stage
                .receive(&archive, &choices, &mut stream.stdout.as_slice(), &cancel)
                .unwrap();
            assert!(!out.exists());
            stage.publish(&cancel).unwrap();
            let info = out.join("docs/info.txt");
            assert_eq!(fs::read_to_string(&info).unwrap(), "café");
            assert_eq!(fs::metadata(info).unwrap().mode() & 0o7777, 0o600);
            assert_eq!(fs::metadata(&out).unwrap().mode() & 0o7777, 0o700);
            assert_eq!(
                fs::read(out.join("docs/data.bin")).unwrap(),
                b"\0\nend\n".repeat(30_000)
            );
            for item in ["empty", "docs-other.txt", "A & B <copy>.txt"] {
                assert_eq!(out.join(item).exists(), selection.is_none());
            }
        }
    }
    for name in ["link.zip", "link.tar", "bad.zip"] {
        let path = tmp.path().join(name);
        let output = run_fixture(&path, "-");
        assert!(decode(&path, &output.stdout).is_err());
    }
}

#[test]
fn reject_ambiguous_or_excessive_catalogs() {
    let tmp = tempfile::tempdir().unwrap();
    let parse = |raw: &str| decode(tmp.path(), raw.as_bytes());
    for name in [
        "",
        "/",
        "./",
        "..",
        "../file",
        "a/../b",
        "a//b",
        "a/./b",
        "/abs",
        "C:/abs",
        "a\\b",
        "spoof\u{202e}exe",
        "control\0",
        "newline\n",
        &"x".repeat(256),
        &"x/".repeat(33),
    ] {
        let header = serde_json::to_string(&(name, false, 1)).unwrap();
        assert!(parse(&format!("{header}\nend\n")).is_err(), "{name}");
    }
    for frames in [
        "[\"a\",false,1]\n[\"./a\",false,1]\n",
        "[\"a/b\",false,1]\n[\"a\",false,1]\n",
        "[\"a\",false,1]\n[\"a/b\",false,1]\n",
        "[\"a\",true,0]\n[\"a\",false,1]\n",
        "[\"a\",true,1]\n",
        "[\"a\",false,18446744073709551615]\n",
        "[\"a\",false,2147483648]\n[\"b\",false,1]\n",
        "encrypted\n",
        "special\n",
        "end\n",
        &"x".repeat(32768),
    ] {
        assert!(parse(&format!("{frames}end\n")).is_err());
    }
    let many = "[\".\",true,0]\n".repeat(20001) + "end\n";
    assert_eq!(parse(&many).err(), Some(catalog::LARGE));
    assert!(parse("[\"a\",false,1]\n").is_err());
    assert!(parse("end\n").unwrap().nodes.is_empty());
    assert!(!supported(Path::new("not.zip.exe")));
    assert_eq!(
        catalog::default_folder(Path::new(".hidden.tgz")),
        Path::new("Extracted")
    );
}

#[test]
fn never_replace_a_destination_or_publish_changed_or_cancelled_data() {
    for name in ["", "relative", "/", "/path/", "/a/../b", "/a/./b", "/a/\n"] {
        assert!(extract::target(name).is_err());
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let output = root.join("new");
    let cancel = preview::Cancel::default();
    let stage = extract::Stage::new(&output).unwrap();
    fs::write(&output, b"keep").unwrap();
    assert!(stage.publish(&cancel).is_err());
    assert_eq!(fs::read(&output).unwrap(), b"keep");
    assert!(extract::Stage::new(&output).is_err());
    fs::remove_file(&output).unwrap();
    let placeholder = root.join("redirect");
    symlink(root, &placeholder).unwrap();
    assert!(extract::Stage::new(&placeholder.join("unsafe")).is_err());
    assert!(catalog::pin(&placeholder, true).is_err());
    assert!(extract::Stage::new(&root.join(".Trash-1000")).is_err());
    let bin = operations::trash_root();
    assert!(catalog::trash(&bin.parent().unwrap().join("info/test")));
    fs::remove_file(placeholder).unwrap();
    let archive = decode(root, b"[\"f\",false,5]\nend\n").unwrap();
    for data in [
        "[\"f\",false,5]\nshort",
        "[\"f\",false,5]\nabc",
        "[\"x\",false,5]\nshortend\n",
        "[\"f\",false,1]\nxend\n",
        "end\n",
    ] {
        let mut stage = extract::Stage::new(&output).unwrap();
        assert!(stage
            .receive(&archive, "1", &mut data.as_bytes(), &cancel)
            .is_err());
    }
    let stage = extract::Stage::new(&output).unwrap();
    cancel.stop();
    assert_eq!(stage.publish(&cancel), Err(catalog::CANCELLED));
    assert_eq!(root.read_dir().unwrap().count(), 0);
}

#[test]
fn extraction_cancels_when_the_private_stage_becomes_shared() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let output = tmp.path().join("output");
    let cancel = preview::Cancel::default();
    let archive = decode(tmp.path(), b"[\"one\",false,1]\nend\n").unwrap();
    let mut stage = extract::Stage::new(&output).unwrap();
    let folder = tmp
        .path()
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o750)).unwrap();
    let mut frame = &b"[\"one\",false,1]\nxend\n"[..];
    assert!(stage.receive(&archive, "1", &mut frame, &cancel).is_err());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    assert!(stage.publish(&cancel).is_err());
    assert!(!output.exists());
}

#[test]
fn replaced_subfolder_and_moved_parent_cannot_redirect_extraction() {
    let tmp = tempfile::tempdir().unwrap();
    let parent = tmp.path().join("parent");
    let moved = tmp.path().join("moved");
    fs::create_dir(&parent).unwrap();
    let output = parent.join("output");
    let cancel = preview::Cancel::default();
    let archive = decode(&parent, b"[\"sub/f\",false,1]\nend\n").unwrap();
    let mut stage = extract::Stage::new(&output).unwrap();
    let private = parent.read_dir().unwrap().next().unwrap().unwrap().path();
    symlink(tmp.path(), private.join("sub")).unwrap();
    let mut data = &b"[\"sub/f\",false,1]\nxend\n"[..];
    assert!(stage.receive(&archive, "1", &mut data, &cancel).is_err());
    assert!(!tmp.path().join("f").exists());
    drop(stage);
    let stage = extract::Stage::new(&output).unwrap();
    fs::rename(&parent, &moved).unwrap();
    fs::create_dir(&parent).unwrap();
    assert!(stage.publish(&cancel).is_err());
    assert_eq!(moved.read_dir().unwrap().count(), 0);
    assert_eq!(parent.read_dir().unwrap().count(), 0);
}

fn until(ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Archive operation timed out"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
#[ignore = "Requires the disposable Wayland test session with Bubblewrap"]
fn archive_window() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let tmp = fixtures();
    gtk::init().unwrap();
    crate::lumen::styles();
    let browser = Browser::open(None, tmp.path().to_path_buf());
    until(|| browser.current.borrow().is_none());
    let viewer = open(&browser, tmp.path().join("Good.ZIP"), Mode::Browse).unwrap();
    let nav = viewer.navigation.as_ref().unwrap();
    let window = viewer.window.upgrade().unwrap();
    until(|| window.is_mapped() && !viewer.spinner.is_active());
    assert!(
        viewer.archive.borrow().is_some(),
        "{}",
        viewer.status.text()
    );
    assert!(!window.is_modal() && window.must_destroy_with_parent());
    assert_eq!(nav.store.iter_n_children(None), 4);
    let first = gtk::TreePath::from_indicesv(&[0]);
    nav.table
        .row_activated(&first, &nav.table.column(0).unwrap());
    assert_eq!(nav.store.iter_n_children(None), 2);
    nav.up.emit_clicked();
    assert_eq!(nav.store.iter_n_children(None), 4);
    nav.search.set_text("INFO.TXT");
    until(|| nav.store.iter_n_children(None) == 1);
    nav.table.selection().select_path(&first);
    let apply = window.widget_for_response(ResponseType::Apply).unwrap();
    until(|| apply.is_sensitive() && apply.is_mapped());
    // Capture the settled action rather than its first transition frame.
    let start = Instant::now();
    until(|| start.elapsed() >= Duration::from_millis(160));
    crate::lumen::tests::capture_window(window.upcast_ref(), "archive");
    window.response(ResponseType::Apply);
    until(|| !browser.operations.busy());
    let folder = tmp.path().join("Good");
    assert!(folder.exists(), "{}", viewer.status.text());
    assert_eq!(
        fs::read_to_string(folder.join("docs/info.txt")).unwrap(),
        "café"
    );
    assert!(!folder.join("docs/data.bin").exists());
    browser.window.upgrade().unwrap().close();
}

#[test]
#[ignore = "scripts/test-wayland archive_context_extract with Bubblewrap"]
fn archive_context_extract() {
    use crate::lumen::{
        batch::fixture,
        tests::{capture_window, named, select},
    };
    let _profile = fixture::init();
    let tmp = fixtures();
    let root = tmp.path();
    let result = root.join("Good");
    let existing = root.join("Existing");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("keep"), b"keep").unwrap();
    symlink(root.join("Good.ZIP"), root.join("shortcut.zip")).unwrap();
    let browser = fixture::open(root);

    let menu = |name: &str| {
        select(&browser, name);
        browser.menu(&browser.view.table, None, false);
        until(|| browser.frame.popup.upgrade().is_some_and(|p| p.is_mapped()));
        fixture::settle();
        browser.frame.popup.upgrade().unwrap()
    };
    let shortcut = menu("shortcut.zip");
    assert!(named(&shortcut, "lumen-menu-extract").is_none());
    shortcut.popdown();
    until(|| !shortcut.is_mapped());

    // Another file operation can begin with an already open menu.
    let pending = menu("Good.ZIP");
    let extract = named(&pending, "lumen-menu-extract")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    let _job = browser.operations.begin("Preparing…").unwrap();
    extract.clicked();
    until(|| !pending.is_mapped());
    assert!(!gtk::Window::list_toplevels()
        .iter()
        .any(|w| w.widget_name() == "lumen-extract" && w.is_mapped()));
    browser.operations.finish("", String::new());

    let prompt = |name: &str| {
        let menu = menu(name);
        let browse = named(&menu, "lumen-menu-archive").unwrap();
        let button = named(&menu, "lumen-menu-extract")
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap();
        assert!(browse.is_mapped() && button.is_mapped() && button.is_sensitive());
        assert_eq!(
            button.accessible().unwrap().name().as_deref(),
            Some(tr("Extract…"))
        );
        button.clicked();
        let dialog = fixture::dialog(&browser, "lumen-extract");
        assert!(named(&dialog, "lumen-archive-list").is_none());
        let status = fixture::named(&dialog, "lumen-archive-status")
            .downcast::<gtk::Label>()
            .unwrap();
        assert_eq!(
            status.accessible().unwrap().role(),
            gtk::atk::Role::Statusbar
        );
        until(|| status.text() != tr("Reading archive…"));
        let accept = dialog.widget_for_response(ResponseType::Accept).unwrap();
        let destination = fixture::named(&dialog, "lumen-archive-destination")
            .downcast::<gtk::Entry>()
            .unwrap();
        (dialog, status, accept, destination)
    };

    // A matching extension cannot bypass the checked inventory.
    let (bad, status, accept, _) = prompt("bad.zip");
    assert!(!accept.is_sensitive());
    assert_eq!(
        status.text(),
        tr("The archive contains unsafe or conflicting paths.")
    );
    fixture::close(&browser, &bad, ResponseType::Cancel);
    assert!(!root.join("bad").exists());

    let (cancel, status, accept, destination) = prompt("Good.ZIP");
    assert!(accept.is_sensitive(), "{}", status.text());
    assert!(destination.is_focus());
    assert_eq!(destination.text(), result.to_str().unwrap());
    assert!(!result.exists());
    fixture::settle();
    capture_window(cancel.upcast_ref(), "extract");
    accept.grab_focus();
    fixture::settle();
    assert!(accept.is_focus());
    capture_window(cancel.upcast_ref(), "extract-focus");
    fixture::close(&browser, &cancel, ResponseType::Cancel);
    assert!(!result.exists());

    let (dialog, status, accept, destination) = prompt("Good.tar.xz");
    assert!(accept.is_sensitive(), "{}", status.text());
    assert_eq!(destination.text(), result.to_str().unwrap());
    destination.set_text(existing.to_str().unwrap());
    dialog.response(ResponseType::Accept);
    until(|| !browser.operations.busy());
    assert!(dialog.is_mapped() && accept.is_sensitive());
    assert_eq!(
        status.text(),
        tr("That destination already exists. Choose a new folder name.")
    );
    assert_eq!(fs::read(existing.join("keep")).unwrap(), b"keep");
    assert_eq!(existing.read_dir().unwrap().count(), 1);
    destination.set_text(result.to_str().unwrap());
    fixture::close(&browser, &dialog, ResponseType::Accept);
    assert_eq!(
        fs::read_to_string(result.join("docs/info.txt")).unwrap(),
        "café"
    );
    assert!(result.join("empty").is_dir());
    let data = fs::metadata(result.join("docs/data.bin")).unwrap();
    assert_eq!(data.len(), 180_000);
    assert_eq!(data.mode() & 0o177, 0);
    browser.window.upgrade().unwrap().close();
}

#[test]
#[ignore = "scripts/test-wayland archive_context_extract_spanish with Bubblewrap"]
fn archive_context_extract_spanish() {
    use crate::{config, lumen::batch::fixture};
    let _profile = fixture::init();
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
    )
    .unwrap();
    until(crate::accessibility::reduce_motion);
    let tmp = fixtures();
    let source = tmp.path().join("Imágenes de otoño.zip");
    fs::rename(tmp.path().join("Good.ZIP"), &source).unwrap();
    let browser = fixture::open(tmp.path());
    let viewer = open(&browser, source, Mode::Extract).unwrap();
    let dialog = fixture::dialog(&browser, "lumen-extract");
    dialog.resize(380, 300);
    until(|| !viewer.spinner.is_active());
    fixture::settle();
    crate::lumen::tests::capture_window(dialog.upcast_ref(), "extract-spanish");
    assert_eq!(tr("Extract…"), "Extraer…");
    // The native header draws its own label. view::dialog supplies the
    // same translated name to AT-SPI independently of GtkWindow:title.
    assert_eq!(
        dialog.accessible().unwrap().name().as_deref(),
        Some("Extraer archivo comprimido")
    );
    let accept = dialog.widget_for_response(ResponseType::Accept).unwrap();
    let cancel = dialog.widget_for_response(ResponseType::Cancel).unwrap();
    assert!(accept.is_sensitive() && accept.is_mapped() && cancel.is_mapped());
    assert!(dialog.content_area().preferred_width().0 <= 380);
    assert!(viewer.destination.is_focus());
    let (start, end) = viewer.destination.selection_bounds().unwrap();
    assert_eq!(
        viewer.destination.chars(start, end).as_deref(),
        Some("Imágenes de otoño")
    );
    viewer.destination.emit_activate();
    until(|| !dialog.is_mapped() && !browser.operations.busy());
    assert_eq!(
        fs::read_to_string(tmp.path().join("Imágenes de otoño/docs/info.txt")).unwrap(),
        "café"
    );
    browser.window.upgrade().unwrap().close();
}
