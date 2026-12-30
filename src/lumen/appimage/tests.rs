//! Fixtures are headers followed by zeroes, without executable code or
//! filesystem payloads. The guest retry test uses an invalid CPU type.
use super::*;
use crate::lumen::{batch::fixture, operations::Stamp};
use std::{
    fs,
    os::unix::{
        fs::{symlink, PermissionsExt},
        net::UnixListener,
    },
};

fn bytes(kind: u8) -> [u8; 128] {
    let mut data = [0; 128];
    data[..11].copy_from_slice(b"\x7fELF\x02\x01\x01\x00AI\x02");
    data[10] = kind;
    data[16] = 3;
    data[18] = 62;
    data[20] = 1;
    data[32] = 64;
    data[52] = 64;
    data[54] = 56;
    data[56] = 1;
    data
}

fn sample(root: &Path, name: &str, mode: u32) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, bytes(2)).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    path
}

fn inspect(path: &Path) -> Result<Image, &'static str> {
    Image::inspect(
        path.to_owned(),
        Stamp::new(&fs::symlink_metadata(path).unwrap()),
    )
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn suffix_never_suffices_to_run_a_program() {
    let temp = tempfile::tempdir().unwrap();
    let path = sample(temp.path(), "portable app.AppIMagES", 0o755);
    for kind in [1, 2] {
        fs::write(&path, bytes(kind)).unwrap();
        assert!(!inspect(&path).unwrap().needs_permission());
    }
    for (offset, value) in [
        (0, 0),
        (4, 0),
        (5, 0),
        (6, 0),
        (8, 0),
        (10, 3),
        (16, 1),
        (18, 0),
        (20, 0),
        (32, 217),
        (52, 0),
        (54, 1),
        (56, 0),
    ] {
        let mut header = bytes(2);
        header[offset] = value;
        fs::write(&path, header).unwrap();
        assert!(inspect(&path).is_err(), "header byte {offset}");
    }
    fs::write(&path, b"#!/bin/sh\n").unwrap();
    assert!(inspect(&path).is_err());
    let text = sample(temp.path(), "app.AppImage.txt", 0o755);
    assert!(!candidate(&text) && inspect(&text).is_err());
}

#[test]
fn reject_invisible_formatting_in_file_and_folder_names() {
    let temp = tempfile::tempdir().unwrap();
    for hidden in ['\u{202e}', '\u{00ad}', '\u{200b}', '\u{2060}', '\u{feff}'] {
        let path = sample(temp.path(), &format!("app{hidden}txt.AppImage"), 0o644);
        assert!(inspect(&path).is_err(), "hidden character {hidden:?}");
        let folder = temp.path().join(format!("app{hidden}dir"));
        fs::create_dir(&folder).unwrap();
        assert!(inspect(&sample(&folder, "app.AppImage", 0o644)).is_err());
    }
    let joined = sample(temp.path(), "Diseño 👩\u{200d}🎨.AppImage", 0o644);
    assert!(inspect(&joined).is_ok());
}

#[test]
fn only_regular_local_files_without_links_or_special_permissions() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = sample(root, "valid.AppImage", 0o644);
    let link = root.join("link.appimage");
    symlink(&path, &link).unwrap();
    assert!(inspect(&link).is_err());
    let folder = root.join("directory");
    symlink(root, &folder).unwrap();
    assert!(inspect(&folder.join("valid.AppImage")).is_err());
    let trash = root.join(".Trash-500");
    fs::create_dir(&trash).unwrap();
    assert!(inspect(&sample(&trash, "deleted.AppImage", 0o755)).is_err());
    let socket = root.join("socket.AppImage");
    let _listener = UnixListener::bind(&socket).unwrap();
    assert!(inspect(&socket).is_err());
    let hard = root.join("shared.AppImage");
    fs::hard_link(&path, &hard).unwrap();
    assert!(inspect(&path).is_err());
    fs::remove_file(&hard).unwrap();
    for mode in [0o4755, 0o2755, 0o1777, 0o664, 0o646] {
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        assert!(inspect(&path).is_err(), "mode {mode:o}");
    }
}

#[test]
fn only_explicit_owner_access_is_added() {
    let temp = tempfile::tempdir().unwrap();
    let path = sample(temp.path(), "a $(literal) <file> & data.AppImage", 0o640);
    let image = inspect(&path).unwrap();
    assert!(image.needs_permission());
    assert!(image.authorize(false).is_err());
    assert_eq!(mode(&path), 0o640);
    inspect(&path).unwrap().authorize(true).unwrap();
    assert_eq!(mode(&path), 0o740);
    let image = inspect(&path).unwrap();
    assert!(!image.needs_permission());
    image.authorize(false).unwrap();
    assert_eq!(mode(&path), 0o740);
}

#[test]
fn changing_or_replacing_a_reviewed_file_cancels_before_chmod() {
    let temp = tempfile::tempdir().unwrap();
    let path = sample(temp.path(), "file.AppImage", 0o600);
    let image = inspect(&path).unwrap();
    let original = temp.path().join("moved.AppImage");
    fs::rename(&path, &original).unwrap();
    sample(temp.path(), "file.AppImage", 0o600);
    assert!(image.authorize(true).is_err());
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(&original), 0o600);

    let image = inspect(&path).unwrap();
    fs::write(&path, b"changed").unwrap();
    assert!(image.authorize(true).is_err());
    assert_eq!(mode(&path), 0o600);
}

#[test]
#[ignore = "scripts/test-wayland lumen_appimage_review"]
fn lumen_appimage_review() {
    dialog_review(false);
}

#[test]
#[ignore = "scripts/test-wayland lumen_appimage_spanish"]
fn lumen_appimage_spanish() {
    dialog_review(true);
}

#[test]
#[ignore = "scripts/test-wayland lumen_appimage_retry"]
fn lumen_appimage_retry() {
    use fixture::{close, dialog, named, until};
    let root = fixture::init();
    let child = root.path().join("nested");
    fs::create_dir(&child).unwrap();
    let path = sample(&child, "Retry.AppImage", 0o644);
    let mut invalid = bytes(2);
    invalid[18..20].copy_from_slice(&u16::MAX.to_le_bytes());
    fs::write(&path, invalid).unwrap();
    let browser = fixture::open(root.path());
    browser.find();
    browser.view.below.set_active(true);
    browser.view.search.set_text("Retry");
    browser.filter();
    until(|| browser.current.borrow().is_none());
    browser.activate(path.clone());
    let prompt = dialog(&browser, "lumen-appimage");
    named(&prompt, "lumen-appimage-permission")
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .set_active(true);
    close(&browser, &prompt, ResponseType::Accept);
    until(|| !browser.reviewing_appimage.get() && browser.current.borrow().is_none());
    assert_eq!(mode(&path), 0o744);
    assert!(browser.view.notice.is_visible());
    // No F5 or folder change between launches. The updated stamp must
    // also be available for results outside the monitored directory.
    browser.activate(path);
    let retry = dialog(&browser, "lumen-appimage");
    assert!(named(&retry, "lumen-appimage-run").is_sensitive());
    assert!(crate::lumen::tests::named(&retry, "lumen-appimage-permission").is_none());
    close(&browser, &retry, ResponseType::Cancel);
    browser.window.upgrade().unwrap().close();
    until(|| browser.closed.get());
}

fn dialog_review(spanish: bool) {
    use fixture::{close, dialog, named, until};
    let root = fixture::init();
    if spanish {
        config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        crate::locale::initialize();
        config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
        )
        .unwrap();
        until(crate::accessibility::reduce_motion);
        assert_ne!(tr("Run AppImage?"), "Run AppImage?");
        assert_ne!(tr(TRUST), TRUST);
        assert_ne!(tr(EARLY_EXIT), EARLY_EXIT);
    }
    let name = if spanish {
        format!("{} <preview> & demo.APPIMAGE", "Test-".repeat(35))
    } else {
        "Sketch <preview> & demo.AppImage".to_owned()
    };
    let path = sample(root.path(), &name, 0o644);
    let executable = sample(root.path(), "installed.AppImage", 0o755);
    symlink(&path, root.path().join("shortcut.AppImage")).unwrap();
    let browser = fixture::open(root.path());
    let row = |file: &Path| {
        let index = browser
            .listing
            .borrow()
            .entries
            .iter()
            .position(|entry| entry.path == file)
            .unwrap();
        gtk::TreePath::from_indicesv(&[index as i32])
    };
    let item = row(&path);
    browser.view.table.selection().select_path(&item);
    browser
        .view
        .table
        .row_activated(&item, &browser.view.table.columns()[0]);
    let prompt = dialog(&browser, "lumen-appimage");
    assert!(
        prompt.size().0 <= 520 && prompt.size().1 <= 440,
        "{:?}",
        prompt.size()
    );
    let cancel = prompt.widget_for_response(ResponseType::Cancel).unwrap();
    assert!(cancel.is_focus());
    let label = named(&prompt, "lumen-appimage-path")
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(label.text().as_str(), path.to_str().unwrap());
    assert!(!label.uses_markup());
    let run = named(&prompt, "lumen-appimage-run");
    let allow = named(&prompt, "lumen-appimage-permission")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(!run.is_sensitive() && !allow.is_active());
    allow.grab_focus();
    assert!(allow.allocated_height() >= 32 && allow.is_focus());
    fixture::settle();
    if spanish {
        let position = label
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
            .unwrap()
            .vadjustment();
        assert!(position.upper() > position.page_size());
        assert!(position.value() + position.page_size() >= position.upper() - 1.);
    }
    let capture = if spanish {
        "appimage-spanish"
    } else {
        "appimage-review"
    };
    crate::lumen::tests::capture_window(prompt.upcast_ref(), capture);
    allow.set_active(true);
    assert!(run.is_sensitive());
    run.grab_focus();
    fixture::settle();
    assert!(run.is_focus());
    let focused = if spanish {
        "appimage-run-es"
    } else {
        "appimage-run"
    };
    crate::lumen::tests::capture_window(prompt.upcast_ref(), focused);
    close(&browser, &prompt, ResponseType::Cancel);
    assert_eq!(mode(&path), 0o644);

    browser.view.icons.item_activated(&row(&executable));
    let installed = dialog(&browser, "lumen-appimage");
    assert!(named(&installed, "lumen-appimage-run").is_sensitive());
    assert!(installed
        .widget_for_response(ResponseType::Cancel)
        .unwrap()
        .is_focus());
    close(&browser, &installed, ResponseType::Cancel);

    config::save(
        settings::KEY,
        &settings::Options {
            appimages: false,
            ..Default::default()
        },
    )
    .unwrap();
    browser.activate(path.clone());
    close(
        &browser,
        &dialog(&browser, "lumen-chooser"),
        ResponseType::Cancel,
    );
    let menu = |name: &str| {
        crate::lumen::tests::select(&browser, name);
        browser.menu(&browser.view.table, None, false);
        until(|| browser.frame.popup.upgrade().is_some_and(|p| p.is_mapped()));
        fixture::settle();
        browser.frame.popup.upgrade().unwrap()
    };
    let shortcut = menu("shortcut.AppImage");
    assert!(crate::lumen::tests::named(&shortcut, "lumen-menu-run-appimage").is_none());
    shortcut.popdown();
    until(|| !shortcut.is_mapped());
    let regular = menu(&name);
    let run = crate::lumen::tests::named(&regular, "lumen-menu-run-appimage")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    assert!(run.is_mapped() && run.is_sensitive());
    assert_eq!(
        run.accessible().unwrap().name().as_deref(),
        Some(tr("Run AppImage…"))
    );
    run.clicked();
    close(
        &browser,
        &dialog(&browser, "lumen-appimage"),
        ResponseType::Cancel,
    );
    assert_eq!(mode(&path), 0o644);
    browser.window.upgrade().unwrap().close();
    until(|| browser.closed.get());
}
