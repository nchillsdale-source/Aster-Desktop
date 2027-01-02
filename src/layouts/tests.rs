use super::{
    catalog::{Catalog, Key},
    config::{self, Config},
    xkb, Scope,
};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
};

const CATALOG: &str = "! layout
 us English (US)
 de German
 fr French
 custom User-defined symbols
 ! variant
 dvorak us: English (Dvorak)
 other missing: Unknown
 neo de: German (Neo)
 ! option
 grp:shifts_toggle Both Shift keys
 grp:alt_shift_toggle Alt + Shift";

#[test]
fn catalog_keeps_variants_tied_to_layouts_and_sorts_exact_codes_first() {
    let catalog = Catalog::parse(CATALOG).unwrap();
    assert_eq!(catalog.names.len(), 5);
    assert_eq!(catalog.matching("DE")[0], &Key::new("de", ""));
    assert_eq!(catalog.matching("DvoRak US"), [&Key::new("us", "dvorak")]);
    assert!(catalog.matching("custom").is_empty());
    assert!(catalog.matching("../").is_empty());
}

#[test]
fn preserves_empty_slots_repeat_and_compose_options() {
    let catalog = Catalog::parse(CATALOG).unwrap();
    let text = r#"(
        layout: "us,de,fr",
        variant: ",neo,",
        model: "pc105",
        rules: "evdev",
        options: Some("compose:ralt,grp:alt_shift_toggle"),
        repeat_delay: 720, repeat_rate: 36,
    )"#;
    let mut config = Config::parse(text, &catalog).unwrap();
    assert_eq!(config.toggle, "grp:alt_shift_toggle");
    config.groups.swap(0, 1);
    let saved = config.render();
    assert!(saved.contains("layout: \"de,us,fr\"") && saved.contains("variant: \"neo,,\""));
    assert!(saved.contains("compose:ralt,grp:alt_shift_toggle"));
    assert!(saved.contains("repeat_delay: 720,") && saved.contains("repeat_rate: 36,"));
    assert!(Config::parse(&saved, &catalog).unwrap() == config);
    config.groups.truncate(1);
    let saved = config.render();
    assert!(saved.contains("compose:ralt") && !saved.contains("grp:"));
}

#[test]
fn unsupported_maps_never_turn_into_guessed_settings() {
    let catalog = Catalog::parse(CATALOG).unwrap();
    let first = Config::default_map(&catalog).render();
    for invalid in [
        first.replace("\"us\"", "\"../other\""),
        first.replace("\"us\"", "\"us,us\""),
        first.replace("\"us\"", "\"us,fr,us,fr,de\""),
        first.replace("variant: \"\"", "variant: \"neo\""),
        first.replace("Some(\"\")", "Some(\"grp:unsupported\")"),
        first.replace("rules:", "new_setting: 52, rules:"),
        first.replace("model:", "model: \"pc105\", model:"),
        first.replace("Some(\"\")", "Some(\"compose:ralt\\\"oops\")"),
    ] {
        assert!(Config::parse(&invalid, &catalog).is_err());
    }
    assert!(Config::parse(&first.replace("Some(\"\")", "None"), &catalog).is_ok());
}

#[test]
fn refuses_stale_files_links_and_oversized_documents() {
    let profile = tempfile::tempdir().unwrap();
    let root = profile.path();
    let path = root.join("cosmic/com.system76.CosmicComp/v1");
    fs::create_dir_all(&path).unwrap();
    let target = path.join("xkb_config");
    let catalog = Catalog::parse(CATALOG).unwrap();
    let (base, old) = config::load(root, &catalog).unwrap();
    assert!(old.is_none());
    config::store(root, None, &base.render()).unwrap();
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(config::store(root, None, "other").is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), base.render());
    fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(config::load(root, &catalog).is_ok());
    fs::set_permissions(&target, fs::Permissions::from_mode(0o664)).unwrap();
    assert!(config::load(root, &catalog).is_err());
    assert!(config::store(root, Some(&base.render()), "other").is_err());
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    let second = path.join("duplicate");
    fs::hard_link(&target, &second).unwrap();
    assert!(config::load(root, &catalog).is_err());
    assert!(config::store(root, Some(&base.render()), "other").is_err());
    fs::remove_file(second).unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), base.render());
    fs::write(&target, vec![b'x'; 16 * 1024 + 1]).unwrap();
    assert!(config::load(root, &catalog).is_err());
    fs::remove_file(&target).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let other = outside.path().join("copy");
    fs::write(&other, "private fixture").unwrap();
    symlink(&other, &target).unwrap();
    assert!(config::store(root, None, &base.render()).is_err());
    assert_eq!(fs::read_to_string(&other).unwrap(), "private fixture");
    fs::remove_dir_all(root.join("cosmic")).unwrap();
    symlink(outside.path(), root.join("cosmic")).unwrap();
    assert!(config::store(root, None, &base.render()).is_err());
    assert!(!outside.path().join("com.system76.CosmicComp").exists());
    assert!(Scope::Login.path().is_none() && Scope::Preview.path().is_none());
}

#[test]
fn system_keymap_accepts_four_groups_and_same_language_variants() {
    // The ordinary suite remains usable on a source-only builder without
    // keyboard data. The private graphical tests require the real library.
    if !std::path::Path::new("/usr/share/X11/xkb/rules/evdev.lst").is_file() {
        return;
    }
    let catalog = Catalog::load().unwrap();
    let mut config = Config::default_map(&catalog);
    config.groups.extend([
        Key::new("us", "dvorak"),
        Key::new("de", ""),
        Key::new("fr", ""),
    ]);
    config.validate(&catalog).unwrap();
    xkb::check(&config).unwrap();
    config.groups.push(Key::new("de", "neo"));
    assert!(config.validate(&catalog).is_err());
}
