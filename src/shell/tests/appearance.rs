//! These exercise the actual Settings page. Run only with private profiles.
use super::*;
use crate::{appearance::blur, config};

fn get<T: glib::IsA<gtk::Widget>>(s: &Shell, id: &str) -> T {
    named(s, id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast()
        .unwrap()
}

fn size_check(s: &Shell) {
    let sample: gtk::DrawingArea = get(s, "theme-sample");
    let scroll = sample
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let adj = scroll.hadjustment();
    if scroll.allocated_height() >= 300 {
        assert_eq!(sample.allocated_height(), 156);
    }
    assert!(
        adj.upper() <= adj.page_size() + 1.,
        "page {} exceeds viewport {}",
        adj.upper(),
        adj.page_size()
    );
    let page: gtk::Stack = get(s, "theme-studio");
    let end = button(s, "theme-apply");
    let (x, y) = end.translate_coordinates(&page, 0, 0).unwrap();
    assert!(
        x >= 0
            && y >= 0
            && x + end.allocated_width() <= page.allocated_width()
            && y + end.allocated_height() <= page.allocated_height()
    );
}

fn search(s: &Rc<Shell>) {
    s.show_setting("panel");
    pump(170);
    press(s, Mod::CONTROL_MASK, key::f);
    let input: gtk::SearchEntry = get(s, "settings-search");
    input.set_text("glass");
    input.emit_activate();
    pump(240);
    assert!(named(s, "theme-studio").is_some());
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] theme_studio"]
fn theme_studio() {
    let s = private_shell("studio");
    search(&s);
    let path = config::directory().join("appearance.json");
    assert!(!path.exists());
    let choices: gtk::ComboBoxText = get(&s, "theme-selector");
    let accent: gtk::Entry = get(&s, "theme-accent");
    choices.set_active(Some(2));
    assert_eq!(accent.text(), "#7dd0ff");
    accent.set_text("#gg22ff");
    assert!(!button(&s, "theme-apply").is_sensitive());
    click(&s, "theme-accent-3");
    assert_eq!(accent.text(), "#6be0b5");
    let name: gtk::Entry = get(&s, "theme-name");
    name.set_text("Mint Ice");
    let save = button(&s, "theme-save");
    let apply = button(&s, "theme-apply");
    s.toggle_presentation_mode();
    pump(120);
    assert!(!save.is_mapped() && !apply.is_mapped());
    save.clicked();
    apply.clicked();
    assert!(!path.exists());
    s.toggle_presentation_mode();
    pump(120);
    assert_eq!(name.text(), "Mint Ice");
    click(&s, "theme-save");
    let stored = || config::read::<serde_json::Value>(&path).unwrap();
    assert_eq!(stored()["current"]["glass"]["enabled"], false);
    assert_eq!(stored()["saved"][0]["name"], "Mint Ice");
    assert_eq!(blur::active_regions(), 0);
    assert!(button(&s, "theme-apply").is_sensitive());
    size_check(&s);
    screenshot(&s, "studio-colors");
    click(&s, "theme-tab-glass");
    let blur_control: gtk::Scale = get(&s, "glass-blur");
    assert_eq!(blur_control.value(), 9.);
    click(&s, "glass-enabled");
    assert!(!blur_control.is_sensitive());
    click(&s, "glass-enabled");
    blur_control.set_value(12.);
    click(&s, "theme-link-effects");
    assert!(named(&s, "settings-page-effects").is_some());
    s.show_setting("theme-studio");
    pump(170);
    assert_eq!(get::<gtk::Scale>(&s, "glass-blur").value(), 12.);
    click(&s, "theme-tab-windows");
    click(&s, "decoration-color");
    click(&s, "decoration-left");
    let radius: gtk::Scale = get(&s, "decoration-radius");
    radius.set_value(20.);
    assert_eq!(stored()["current"]["glass"]["enabled"], false);
    click(&s, "theme-apply");
    pump(250);
    assert_eq!(stored()["current"]["glass"]["blur"], 12);
    assert_eq!(stored()["current"]["decorations"]["radius"], 20);
    assert_eq!(stored()["current"]["decorations"]["side"], "left");
    size_check(&s);
    screenshot(&s, "studio-decorations");
    click(&s, "theme-tab-glass");
    screenshot(&s, "studio-glass");
    if s.nested {
        until("Aster compositor blur regions", || {
            blur::active_regions() > 0
        });
        crate::appearance::set_gaming(true);
        until("stop blurring in Gaming Mode", || {
            blur::active_regions() == 0
        });
        crate::appearance::set_gaming(false);
        until("resume blurring", || blur::active_regions() > 0);
    }
    click(&s, "theme-tab-themes");
    click(&s, "theme-save");
    assert_ne!(stored()["saved"][0]["design"], stored()["current"]);
    click(&s, "theme-save");
    assert_eq!(stored()["saved"].as_array().unwrap().len(), 1);
    assert_eq!(stored()["saved"][0]["design"], stored()["current"]);
    choices.set_active(Some(1));
    click(&s, "theme-revert");
    assert_eq!(accent.text(), "#6be0b5");
    choices.set_active(Some(7));
    click(&s, "theme-delete");
    click(&s, "theme-tab-glass");
    click(&s, "theme-tab-themes");
    click(&s, "theme-accent-4");
    click(&s, "theme-delete");
    assert_eq!(stored()["saved"].as_array().unwrap().len(), 1);
    click(&s, "theme-delete");
    assert_eq!(stored()["saved"].as_array().unwrap().len(), 0);
    assert_eq!(accent.text(), "#ff9ec3");
    for i in [3, 4, 5, 6, 2, 1] {
        choices.set_active(Some(i));
        click(&s, "theme-apply");
        assert!(!button(&s, "theme-apply").is_sensitive());
    }
    until("clear blur", || blur::active_regions() == 0);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    choices.set_active(Some(2));
    click(&s, "theme-apply");
    assert!(button(&s, "theme-apply").is_sensitive());
    assert_eq!(blur::active_regions(), 0);
    assert!(get::<gtk::Label>(&s, "theme-status")
        .text()
        .contains("Could not save"));
    std::fs::remove_dir(&path).unwrap();
    click(&s, "theme-revert");
    assert_eq!(accent.text(), "#ffb38b");
    s.window.close();
}

#[test]
#[ignore = "scripts/test-wayland theme_studio_compact"]
fn theme_studio_compact() {
    let wheel = |widget: &gtk::Widget| {
        let scroll = widget
            .ancestor(gtk::ScrolledWindow::static_type())
            .unwrap()
            .downcast::<gtk::ScrolledWindow>()
            .unwrap();
        let adj = scroll.vadjustment();
        assert!(adj.upper() > adj.page_size());
        let mut event = gdk::Event::new(gdk::EventType::Scroll);
        event
            .downcast_mut::<gdk::EventScroll>()
            .unwrap()
            .as_mut()
            .direction = gdk::ffi::GDK_SCROLL_DOWN;
        assert!(
            !widget.emit_by_name::<bool>("scroll-event", &[&event]),
            "mouse wheel must reach scrolling page"
        );
    };
    let s = private_shell_at("studio-small", 760, 560);
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    s.show_setting("accessibility");
    pump(160);
    click(&s, "access-size-125");
    click(&s, "access-contrast");
    s.show_setting("theme-studio");
    pump(170);
    let choices: gtk::ComboBoxText = get(&s, "theme-selector");
    choices.set_active(Some(3));
    pump(90);
    wheel(choices.upcast_ref());
    assert_eq!(choices.active(), Some(3));
    get::<gtk::Entry>(&s, "theme-name").set_text(&"W".repeat(40));
    click(&s, "theme-save");
    click(&s, "theme-apply");
    assert_eq!(blur::active_regions(), 0);
    for (id, first) in [
        ("themes", "theme-selector"),
        ("glass", "glass-enabled"),
        ("windows", "decoration-height"),
    ] {
        let b = button(&s, &format!("theme-tab-{id}"));
        b.grab_focus();
        assert!(s.focus_host().activate_focus());
        pump(270);
        if id == "glass" {
            let blur = get::<gtk::Scale>(&s, "glass-blur");
            let before = blur.value();
            wheel(blur.upcast_ref());
            assert_eq!(before, blur.value());
        }
        screenshot(&s, &format!("studio-compact-{id}"));
        size_check(&s);
        let sample: gtk::DrawingArea = get(&s, "theme-sample");
        let viewport = sample.ancestor(gtk::Viewport::static_type()).unwrap();
        let control = named(&s, first).unwrap();
        let (_, y) = control.translate_coordinates(&viewport, 0, 0).unwrap();
        assert!(sample.allocated_height() < 156);
        assert!(
            y >= 0 && y + control.allocated_height() <= viewport.allocated_height(),
            "{first} at {y} + {} must fit in {} px without scrolling",
            control.allocated_height(),
            viewport.allocated_height()
        );
    }
    s.window.close();
}

fn choose(s: &Shell, button_id: &str, path: &Path) {
    click(s, button_id);
    let open_picker = || {
        all_widgets(s)
            .into_iter()
            .filter(|w| w.is_mapped())
            .find_map(|w| w.downcast::<gtk::FileChooserWidget>().ok())
    };
    until("embedded file chooser", || open_picker().is_some());
    let picker = open_picker().unwrap();
    assert!(picker.set_filename(path));
    until("selected file to match picker result", || {
        picker.filename().as_deref() == Some(path) && button(s, "picker-accept").is_sensitive()
    });
    click(s, "picker-accept");
    until("picker is gone and theme transfer is complete", || {
        !picker.is_mapped() && named(s, "theme-selector").is_some_and(|w| w.is_sensitive())
    });
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] theme_studio_files"]
fn theme_studio_files() {
    let s = private_shell("studio-files");
    let dir = glib::home_dir().join("Designs");
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("Rainy Day.aster-theme.json");
    s.show_setting("theme-studio");
    pump(240);
    let name: gtk::Entry = get(&s, "theme-name");
    let choices: gtk::ComboBoxText = get(&s, "theme-selector");
    let status: gtk::Label = get(&s, "theme-status");
    choices.set_active(Some(2));
    name.set_text("Rainy Day");
    click(&s, "theme-import");
    assert!(s.picker_actions().is_some());
    press(&s, Mod::empty(), key::Escape);
    pump(120);
    assert!(s.picker_actions().is_none() && name.is_mapped());
    assert_eq!(name.text(), "Rainy Day");
    choose(&s, "theme-export", &dir);
    assert!(status.text().contains("Exported"), "{}", status.text());
    let bytes = std::fs::read(&path).unwrap();
    choices.set_active(Some(3));
    name.set_text("Rainy Day");
    choose(&s, "theme-export", &dir);
    assert!(status.text().contains("exists"), "{}", status.text());
    assert_eq!(bytes, std::fs::read(&path).unwrap());
    click(&s, "theme-revert");
    choose(&s, "theme-import", &path);
    assert_eq!(name.text(), "Rainy Day");
    assert_eq!(get::<gtk::Entry>(&s, "theme-accent").text(), "#7dd0ff");
    assert!(button(&s, "theme-apply").is_sensitive());
    assert!(!config::directory().join("appearance.json").exists());
    screenshot(&s, "studio-import");
    std::fs::write(&path, b"not a theme").unwrap();
    choose(&s, "theme-import", &path);
    assert!(status.text().contains("Could not read"));
    assert_eq!(name.text(), "Rainy Day");
    click(&s, "theme-apply");
    let first = get::<gtk::Stack>(&s, "theme-studio").downgrade();
    s.close();
    pump(100);
    assert!(first.upgrade().is_none_or(|f| !f.is_mapped()));
    s.show_setting("theme-studio");
    pump(150);
    assert_eq!(get::<gtk::Entry>(&s, "theme-accent").text(), "#7dd0ff");
    s.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested theme_studio_resume"]
fn theme_studio_resume() {
    let s = private_shell("studio-resume");
    s.show_setting("theme-studio");
    pump(220);
    let choices: gtk::ComboBoxText = get(&s, "theme-selector");
    choices.set_active(Some(2));
    let name: gtk::Entry = get(&s, "theme-name");
    name.set_text("Frost");
    click(&s, "theme-save");
    click(&s, "theme-apply");
    if s.nested {
        until("initial blur", || blur::active_regions() > 0);
    }
    choices.set_active(Some(4));
    name.set_text("frost");
    assert!(
        named(&s, "theme-delete").is_none(),
        "typing a saved name must not select it"
    );
    assert_eq!(button(&s, "theme-save").label().as_deref(), Some("Replace"));
    choices.set_active(Some(7));
    let accent: gtk::Entry = get(&s, "theme-accent");
    accent.set_text("#bedfff");
    let remove = button(&s, "theme-delete");
    remove.grab_focus();
    click(&s, "theme-delete");
    assert_eq!(remove.label().as_deref(), Some("Delete now"));
    s.show_setting("accessibility");
    pump(160);
    click(&s, "access-contrast");
    until("contrast clears glass", || blur::active_regions() == 0);
    s.show_setting("theme-studio");
    pump(170);
    assert_eq!(accent.text(), "#bedfff");
    assert_eq!(remove.label().as_deref(), Some("Delete"));
    let status: gtk::Label = get(&s, "theme-status");
    assert!(status.text().contains("High contrast"), "{}", status.text());
    s.show_setting("accessibility");
    pump(180);
    click(&s, "access-contrast");
    s.show_setting("theme-studio");
    pump(150);
    assert!(!status.text().contains("High contrast"));
    if s.nested {
        until("profile blur resumed", || blur::active_regions() > 0);
    }
    click(&s, "theme-revert");
    assert_eq!(accent.text(), "#7dd0ff");
    choices.set_active(Some(1));
    click(&s, "theme-apply");
    until("restored default", || blur::active_regions() == 0);
    let saved =
        config::read::<serde_json::Value>(&config::directory().join("appearance.json")).unwrap();
    assert_eq!(saved["saved"][0]["name"], "Frost");
    s.window.close();
}
