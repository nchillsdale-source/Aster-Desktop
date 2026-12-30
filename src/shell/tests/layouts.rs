//! Both private compositors must stay read-only. A separate test-only
//! controller writes to the disposable fixture after verifying that rule.
use super::*;

fn editor(
    shell: &Rc<Shell>,
    root: &Path,
    w: i32,
    h: i32,
) -> (gtk::ScrolledWindow, std::path::PathBuf) {
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":w,"height":h}),
    )
    .unwrap();
    shell.show_setting("layouts");
    until("preview catalog", || {
        named(shell, "layout-search").is_some()
    });
    assert!(named(shell, "layout-apply").is_none());
    assert!(named(shell, "layout-toggle").is_none());
    assert!(!crate::config::directory().join("compositor").exists());
    let old = button(shell, "layout-refresh");
    old.clicked();
    until("refreshed catalog", || {
        !old.is_mapped() && named(shell, "layout-search").is_some()
    });
    if w > 700 {
        screenshot(shell, "keyboard-preview");
    }
    let page = named(shell, "settings-page-layouts")
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap();
    for old in page.children() {
        page.remove(&old);
    }
    let dir = root.join("cosmic/com.system76.CosmicComp/v1");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("xkb_config");
    let panel = crate::layouts::test_panel(root.to_path_buf());
    panel.set_margin_end(10);
    let scroll = crate::ui::scroll(&panel);
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    page.pack_start(&scroll, true, true, 0);
    page.show_all();
    until("editable catalog", || {
        named(shell, "layout-apply").is_some()
    });
    (scroll, path)
}

#[test]
#[ignore = "scripts/test-wayland keyboard_layout_controls or --cosmic"]
fn keyboard_layout_controls() {
    let shell = private_shell("layouts-ui");
    let (scroll, path) = editor(
        &shell,
        Path::new("/case/fixture/layouts-test/compositor"),
        1040,
        680,
    );
    let search = named(&shell, "layout-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    let apply = button(&shell, "layout-apply");
    assert_eq!(
        search.accessible().unwrap().name().as_deref(),
        Some("Search by language, code or variant")
    );
    button(&shell, "layout-next").grab_focus();
    click(&shell, "layout-next");
    assert!(button(&shell, "layout-next").is_focus());
    click(&shell, "layout-previous");
    assert!(button(&shell, "layout-next").is_focus());
    let badge = named(&shell, "layout-state")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(badge.text(), "Suggested · 1 of 4");
    assert!(!named(&shell, "layout-toggle").unwrap().is_sensitive());
    assert!(apply.is_sensitive());
    assert!(!button(&shell, "layout-reset").is_sensitive());
    search.set_text("de");
    until("German", || named(&shell, "layout-add-de").is_some());
    screenshot(&shell, "keyboard-add");
    click(&shell, "layout-add-de");
    assert!(search.is_focus());
    assert!(!path.exists());
    assert_eq!(badge.text(), "Draft · 2 of 4");
    assert!(!button(&shell, "layout-refresh").is_sensitive());
    assert!(named(&shell, "layout-toggle").unwrap().is_sensitive());
    assert!(apply.is_sensitive());
    screenshot(&shell, "keyboard-draft");
    click(&shell, "layout-reset");
    assert!(!path.exists() && !button(&shell, "layout-reset").is_sensitive());
    assert!(button(&shell, "layout-refresh").is_sensitive());
    assert_eq!(badge.text(), "Suggested · 1 of 4");
    click(&shell, "layout-add-de");
    click(&shell, "layout-apply");
    let notice = named(&shell, "layout-status")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    until("saved layouts", || notice.text().starts_with("Saved"));
    assert!(!apply.is_sensitive());
    assert_eq!(badge.text(), "Saved · 2 of 4");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("layout: \"us,de\"") && saved.contains("variant: \",\""));
    assert!(saved.contains("grp:shifts_toggle"));
    screenshot(&shell, "keyboard-layouts");
    search.set_text("us dvorak");
    until("Dvorak variant", || {
        named(&shell, "layout-add-us-dvorak").is_some()
    });
    click(&shell, "layout-add-us-dvorak");
    click(&shell, "layout-edit-2-up");
    assert!(button(&shell, "layout-edit-1-up").is_focus());
    let combo = named(&shell, "layout-toggle")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    combo.set_active_id(Some("grp:alt_shift_toggle"));
    click(&shell, "layout-apply");
    until("saved variant", || notice.text().starts_with("Saved"));
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("layout: \"us,us,de\"") && saved.contains("variant: \",dvorak,\""));
    assert!(saved.contains("grp:alt_shift_toggle"));
    click(&shell, "layout-edit-2-remove");
    std::fs::write(&path, "externally edited").unwrap();
    click(&shell, "layout-apply");
    until("stale update", || {
        notice.text().contains("changed elsewhere")
    });
    assert_eq!(std::fs::read_to_string(path).unwrap(), "externally edited");
    click(&shell, "layout-reset");
    click(&shell, "layout-refresh");
    until("external change loaded read-only", || {
        named(&shell, "layout-search").is_some() && named(&shell, "layout-apply").is_none()
    });
    assert!(!apply.is_mapped());
    let adjustment = scroll.hadjustment();
    assert!(adjustment.upper() <= adjustment.page_size() + 1.);
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland keyboard_layout_controls or --cosmic"]
fn keyboard_layout_controls_compact() {
    let shell = private_shell("layouts-small");
    let (scroll, path) = editor(
        &shell,
        Path::new("/case/fixture/layouts-compact/compositor"),
        700,
        450,
    );
    let search = named(&shell, "layout-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    for code in ["de", "fr", "jp", "gb"] {
        search.set_text(code);
        let add = format!("layout-add-{code}");
        until("exact code", || named(&shell, &add).is_some());
        if code == "gb" {
            assert!(!button(&shell, &add).is_sensitive());
        } else {
            click(&shell, &add);
        }
    }
    let x = scroll.hadjustment();
    let y = scroll.vadjustment();
    assert!(x.upper() <= x.page_size() + 1. && y.upper() > y.page_size());
    screenshot(&shell, "keyboard-compact");
    assert!(!path.exists());
    click(&shell, "layout-reset");
    click(&shell, "layout-apply");
    let notice = named(&shell, "layout-status")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    until("single configuration", || {
        notice.text().starts_with("Saved")
    });
    assert!(std::fs::read_to_string(path)
        .unwrap()
        .contains("layout: \"us\""));
    shell.close();
}

#[test]
#[ignore = "private Wayland, read-only keyboard and backup forms"]
fn keyboard_layout_controls_spanish() {
    let shell = private_shell("layouts-spanish");
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(140);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    let (scroll, path) = editor(
        &shell,
        Path::new("/case/fixture/layouts-spanish/compositor"),
        700,
        450,
    );
    assert_eq!(
        button(&shell, "layout-apply").label().as_deref(),
        Some("Aplicar cambios")
    );
    let search = named(&shell, "layout-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    assert_eq!(
        search.accessible().unwrap().name().as_deref(),
        Some("Buscar por idioma, código o variante")
    );
    search.set_text("de");
    until("German", || named(&shell, "layout-add-de").is_some());
    click(&shell, "layout-add-de");
    let toggle = named(&shell, "layout-toggle")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert_eq!(toggle.active_text().as_deref(), Some("Ambas Mayús"));
    assert_eq!(toggle.active_id().as_deref(), Some("grp:shifts_toggle"));
    toggle.grab_focus();
    pump(160);
    let x = scroll.hadjustment();
    assert!(x.upper() <= x.page_size() + 1.);
    screenshot(&shell, "keyboard-es-draft");
    click(&shell, "layout-reset");
    assert!(search.is_focus());
    assert!(!path.exists());
    shell.show_setting("backups");
    pump(150);
    assert_eq!(
        button(&shell, "backup-save").label().as_deref(),
        Some("Guardar copia")
    );
    assert_eq!(
        named(&shell, "backup-check-launcher")
            .unwrap()
            .accessible()
            .unwrap()
            .name()
            .as_deref(),
        Some("Menú Inicio del espacio principal")
    );
    screenshot(&shell, "backups-es");
    click(&shell, "backup-restore");
    assert_eq!(
        button(&shell, "backup-review").label().as_deref(),
        Some("Revisar copia")
    );
    assert!(named(&shell, "backup-confirm").is_none());
    shell.close();
}
