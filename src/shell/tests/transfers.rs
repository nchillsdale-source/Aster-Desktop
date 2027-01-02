//! Private Wayland seats only. No real browser profile or personal files.
use super::*;
use crate::panel::TransferStatus;

fn find(shell: &Rc<Shell>, query: &str, expected: &str) {
    press(shell, Mod::CONTROL_MASK, key::f);
    let input = shell.settings_search.upgrade().unwrap();
    input.set_text(query);
    input.emit_activate();
    until(query, || {
        named(shell, expected).is_some_and(|w| w.is_focus())
    });
}

#[test]
#[ignore = "scripts/test-wayland transfer_controls"]
fn transfer_controls() {
    let shell = private_shell_at("transfer-controls", 820, 560);
    shell.show(Page::Settings);
    pump(180);
    assert!(!crate::downloads::enabled());
    for (term, expected) in [
        ("Brave downloads", "Brave"),
        ("Brave Origin", "Brave Origin"),
        ("browser downloads", "Brave Origin"),
        ("Descargas del navegador", "Brave Origin"),
        ("browser extension", "Brave Origin"),
    ] {
        find(&shell, term, "settings-downloads-enable");
        let privacy = named(&shell, "settings-downloads-privacy").unwrap();
        let view = privacy
            .ancestor(gtk::ScrolledWindow::static_type())
            .unwrap();
        pump(180);
        let hint = format!(
            "{term} privacy at {:?} in {}×{} view, {}×{} label",
            privacy.translate_coordinates(&view, 0, 0),
            view.allocated_width(),
            view.allocated_height(),
            privacy.allocated_width(),
            privacy.allocated_height()
        );
        until(&hint, || {
            privacy
                .translate_coordinates(&view, 0, 0)
                .is_some_and(|(x, y)| {
                    privacy.is_mapped()
                        && privacy.allocated_height() > 1
                        && x >= 0
                        && y >= 0
                        && x + privacy.allocated_width() <= view.allocated_width()
                        && y + privacy.allocated_height() <= view.allocated_height()
                })
        });
        if term == "Brave downloads" {
            screenshot(&shell, "transfers-browser-consent");
        }
        let browser = named(&shell, "settings-downloads-browser")
            .unwrap()
            .downcast::<gtk::ComboBoxText>()
            .unwrap();
        assert_eq!(browser.active_text().as_deref(), Some(expected), "{term}");
    }
    let control = named(&shell, "settings-downloads-enable")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(!control.is_active());
    let prepare = button(&shell, "settings-downloads-connect");
    assert!(!prepare.is_sensitive());
    assert!(control.allocated_height() >= 44);
    assert!(!glib::home_dir().join(".config/BraveSoftware").exists());
    control.set_active(true);
    pump(120);
    assert!(crate::downloads::enabled() && prepare.is_sensitive());
    find(&shell, "browser extension", "settings-downloads-connect");
    let browser = named(&shell, "settings-downloads-browser")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    for (i, title) in [
        "Firefox",
        "Brave",
        "Brave Origin",
        "Chromium",
        "Google Chrome",
    ]
    .into_iter()
    .enumerate()
    {
        browser.set_active(Some(i as u32));
        assert_eq!(browser.active_text().as_deref(), Some(title));
    }
    browser.set_active(Some(2));
    pump(150);
    screenshot(&shell, "transfers-browser-settings");
    control.set_active(false);
    assert!(!crate::downloads::enabled());
    assert!(!prepare.is_sensitive());
    shell.toggle_presentation_mode();
    pump(160);
    assert!(named(&shell, "settings-downloads-enable").is_none());
    shell.toggle_presentation_mode();
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland transfer_panel"]
fn transfer_panel() {
    let shell = private_shell("transfer-panel");
    let panel = shell.taskbar();
    assert!(named(&shell, "panel-transfers").is_none());
    let mut status = TransferStatus {
        count: 5,
        paused: 1,
        waiting: 0,
        percent: Some(62),
        browser_only: false,
    };
    panel.transfer_progress(status);
    pump(210);
    let button = button(&shell, "panel-transfers");
    let hint = button.accessible().unwrap().name().unwrap();
    assert!(hint.contains("62%") && hint.contains("5") && hint.contains("Super+Shift+J"));
    let before = button.allocated_width();
    assert!(button.can_focus() && before >= 32);
    status.waiting = 2;
    status.percent = None;
    panel.transfer_progress(status);
    pump(90);
    assert!(!button.tooltip_text().unwrap().contains('%'));
    assert!(button.tooltip_text().unwrap().contains("attention"));
    assert_eq!(button.allocated_width(), before);
    shell.toggle_presentation_mode();
    pump(150);
    assert!(!button.is_mapped());
    shell.toggle_presentation_mode();
    pump(150);
    assert!(button.is_mapped());
    panel.adjust(crate::panel::Adjustment::Dock);
    pump(260);
    assert!(panel.is_dock() && button.is_mapped());
    screenshot(&shell, "transfers-dock");
    panel.transfer_progress(Default::default());
    pump(110);
    assert!(!button.is_mapped());
    shell.notifications.transfer(false);
    shell.show(Page::Status(true));
    pump(140);
    assert!(all_widgets(&shell).iter().any(|w| w
        .downcast_ref::<gtk::Label>()
        .is_some_and(|s| s.text().contains("Transfer needs attention"))));
    shell.window.close();
}
