//! The portable format is a small data record shared with the Settings
//! editor. These tests never look at the logged-in user's profile.
use super::{model::*, valid_backup};
use serde_json::{json, Value};
use std::{
    fs, io,
    os::unix::{
        ffi::OsStrExt,
        fs::{symlink, PermissionsExt},
    },
};
use tempfile::tempdir;

fn named(name: &str) -> Named {
    Named {
        name: name.into(),
        design: presets()[2].1,
    }
}

#[test]
fn presets_round_trip_without_changing_the_active_design() {
    let dir = tempdir().unwrap();
    for (name, design) in presets() {
        assert!(design.valid());
        let theme = Named {
            name: name.to_owned(),
            design,
        };
        let path = dir.path().join(export(dir.path(), theme.clone()).unwrap());
        assert_eq!(read_theme(&path).unwrap(), theme);
        let design = serde_json::to_value(design).unwrap();
        assert!(valid_backup(&design));
        let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(
            file,
            json!({"aster_theme":1, "theme":{"name":name,"design":design}})
        );
    }
}

#[test]
fn stored_library_rejects_duplicate_names_impossible_designs_and_overflow() {
    let mut lib = Library::default();
    let accepted = |lib: &Library| {
        let value = serde_json::to_value(lib).unwrap();
        let restored = serde_json::from_value::<Library>(value);
        assert_eq!(restored.is_ok(), lib.valid());
        restored.is_ok_and(|other| other == *lib)
    };
    assert!(accepted(&lib));
    lib.saved.push(named("CAFÉ"));
    assert!(!accepted(&lib));
    lib.saved = vec![named("Fog"), named("fog")];
    assert!(!accepted(&lib));
    lib.saved = (0..LIMIT).map(|i| named(&format!("Glass {i}"))).collect();
    assert!(accepted(&lib));
    lib.saved.push(named("Overflow"));
    assert!(!accepted(&lib));
    lib.saved.pop();
    lib.saved[1].design.decorations.height = 41;
    assert!(!accepted(&lib));
    lib.saved.clear();
    lib.current.glass.blur = 15;
    assert!(!accepted(&lib));
}

#[test]
fn import_accepts_only_known_fields_with_supported_values() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("cloud.json");
    let doc = json!({"aster_theme":1,"theme":named("Cloud")});
    let reject = |value: Value| {
        fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(read_theme(&file).is_err(), "{value}");
    };
    for (path, invalid) in [
        ("/aster_theme", json!(2)),
        ("/theme/name", json!("../hidden")),
        ("/theme/design/accent", json!([255, -1, 0])),
        ("/theme/design/tone", json!("not-a-tone")),
        ("/theme/design/glass/blur", json!(15)),
        (
            "/theme/design/glass/beauty",
            json!("url(file:///tmp/input)"),
        ),
        ("/theme/design/glass/transparency", json!(31)),
        ("/theme/design/glass/reflection", json!(41)),
        ("/theme/design/glass/shadow", json!(81)),
        ("/theme/design/decorations/radius", json!(21)),
        ("/theme/design/decorations/height", json!(65)),
        ("/theme/design/decorations/side", json!("bottom")),
    ] {
        let mut copy = doc.clone();
        let (parent, key) = path.rsplit_once('/').unwrap();
        copy.pointer_mut(parent).unwrap()[key] = invalid;
        if path.starts_with("/theme/design/") {
            assert!(!valid_backup(&copy["theme"]["design"]));
        }
        reject(copy);
    }
    let mut extra = doc.clone();
    extra["css"] = json!("untrusted");
    reject(extra);
    let mut partial = doc["theme"]["design"].clone();
    partial["decorations"]
        .as_object_mut()
        .unwrap()
        .remove("height");
    assert!(!valid_backup(&partial));
    fs::write(&file, b"{").unwrap();
    assert!(read_theme(&file).is_err());
}

#[test]
fn export_is_private_visible_and_does_not_replace_files_or_links() {
    let dir = tempdir().unwrap();
    let folder = dir.path();
    let item = named(".Rain");
    let name = export(folder, item.clone()).unwrap();
    assert!(!name.starts_with('.'));
    let path = folder.join(&name);
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        export(folder, item.clone()).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(read_theme(&path).unwrap(), item);
    let link = folder.join("Link.aster-theme.json");
    symlink(&path, &link).unwrap();
    assert!(export(folder, named("Link")).is_err());
    assert!(link.is_symlink());
    assert_eq!(read_theme(&path).unwrap(), item);
    assert!(read_theme(&link).is_err());
    assert_eq!(folder.read_dir().unwrap().count(), 2);
    for name in [
        "",
        ".",
        "..",
        " ",
        "../file",
        "name/",
        "Rain\nDay",
        " snow",
        "snow ",
        "星/夜",
        &"x".repeat(41),
    ] {
        assert!(export(folder, named(name)).is_err());
    }
    assert!(valid_name(&"星".repeat(40)));
}

#[test]
fn import_rejects_oversize_and_nonregular_files_without_waiting_for_a_writer() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("large.json");
    let mut data = serde_json::to_vec(&json!({"aster_theme":1,"theme":named("Cloud")})).unwrap();
    data.resize(16 * 1024 + 1, b' ');
    fs::write(&file, data).unwrap();
    assert!(read_theme(&file).is_err());
    assert!(read_theme(dir.path()).is_err());
    let pipe = dir.path().join("pipe");
    let name = std::ffi::CString::new(pipe.as_os_str().as_bytes()).unwrap();
    // SAFETY: the path lives inside the test's unique temporary directory
    // and the NUL-terminated byte buffer outlives this call.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    assert!(read_theme(&pipe).is_err());
}

#[test]
fn custom_hex_preserves_the_original_while_adjusting_display_contrast() {
    for value in ["#12", "1234567", "12345z", "##12ff55", "🪨ab", "red", ""] {
        assert!(Rgb::parse(value).is_none());
    }
    let color = Rgb::parse(" #0a0B0c ").unwrap();
    assert_eq!(color.hex(), "#0a0b0c");
    assert_eq!(Rgb::parse("0a0B0C"), Some(color));
    assert_ne!(color.readable(), color);
    assert_eq!(color.readable().readable(), color.readable());
    for (accent, _) in ACCENTS {
        assert_eq!(accent.readable(), accent);
    }
}
