//! Only the private disposable compositor fixture may run these tests.
use super::*;
use crate::config;

fn shortcut(shell: &Rc<Shell>) {
    press(shell, Mod::CONTROL_MASK | Mod::MOD1_MASK, key::h);
}

fn mode(shell: &Shell) -> gtk::CheckButton {
    named(shell, "presentation-mode")
        .unwrap()
        .downcast()
        .unwrap()
}

fn cover(shell: &Shell) -> bool {
    named(shell, "presentation-cover").is_some()
}

fn board(shell: &Shell) -> gtk::Layout {
    tree(&shell.board.canvas)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Layout>().ok())
        .unwrap()
}

// Include names and tooltip strings. A private task with an icon alone
// must not expose its window title on hover or through assistive software.
fn no_visible_secret(shell: &Shell, secret: &str) {
    for widget in all_widgets(shell).into_iter().filter(|w| w.is_mapped()) {
        let field = widget.downcast_ref::<gtk::Entry>().map(|w| w.text());
        let text = widget.downcast_ref::<gtk::Label>().map(|w| w.text());
        let name = widget.accessible().and_then(|w| w.name());
        let description = widget.accessible().and_then(|w| w.description());
        for value in [field, text, name, description, widget.tooltip_text()]
            .into_iter()
            .flatten()
        {
            assert!(
                !value.contains(secret),
                "private content visible in {}: {value}",
                widget.widget_name()
            );
        }
    }
}

#[test]
#[ignore = "scripts/test-wayland [--nested] presentation_controls"]
fn presentation_controls() {
    let shell = private_shell("presentation-controls");
    assert!(!shell.presenting() && board(&shell).is_mapped());
    assert!(named(&shell, "panel-presentation").is_none());
    shell.show(Page::Settings);
    pump(145);
    let search = shell.settings_search.upgrade().unwrap();
    search.set_text("Ctrl+Alt+H");
    search.emit_activate();
    pump(180);
    let mode = mode(&shell);
    assert!(mode.is_focus());
    assert!(!mode.is_active());
    assert_eq!(
        mode.accessible().unwrap().name().as_deref(),
        Some("Presentation Mode")
    );
    assert!(mode
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains("Ctrl+Alt+H"));
    assert!(mode.allocated_height() >= 44);
    screenshot(&shell, "presentation-settings");
    shortcut(&shell);
    assert!(mode.is_active() && shell.presenting());
    assert!(!board(&shell).is_mapped());
    assert!(!shell.notifications.silent() && !shell.gaming_active());
    let end = button(&shell, "panel-presentation");
    assert!(end.can_focus() && end.allocated_height() >= 44);
    assert!(end
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Ctrl+Alt+H"));
    shell.lock_private_tools();
    shell.window.show_all();
    pump(160);
    assert!(shell.presenting() && !board(&shell).is_mapped());
    screenshot(&shell, "presentation-on");
    click(&shell, "panel-presentation");
    assert!(!shell.presenting() && !mode.is_active());
    assert!(board(&shell).is_mapped());
    mode.clicked();
    assert!(shell.presenting());
    shell.close();
    // A dismissed menu cannot outlive the mode it was built in.
    shell.show(Page::Menu);
    pump(145);
    assert_eq!(opened(&shell), Some(Page::Quick));
    shortcut(&shell);
    assert_eq!(opened(&shell), None);
    assert!(!shell.presenting());
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] presentation_notifications"]
fn presentation_notifications() {
    let shell = private_shell("presentation-notifications");
    let banner = || named(&shell, "notification-banner").is_some();
    shell
        .notifications
        .calendar("First reminder", "Visible", false);
    until("first banner", banner);
    shell.notifications.calendar("Pending", "Hidden", false);
    // Race the queued delivery before the next main-loop iteration.
    shell.toggle_presentation_mode();
    assert!(!banner());
    shell.notifications.calendar("New", "Hidden", false);
    shell.message("Hidden");
    pump(240);
    assert!(!banner());
    no_visible_secret(&shell, "Hidden");
    assert_eq!(shell.unread.get(), 3);
    shell.toggle_presentation_mode();
    pump(240);
    assert!(!banner(), "a queued or suppressed notice was replayed");
    shell.notifications.set_silent(true);
    shell.toggle_presentation_mode();
    shell.toggle_gaming_mode();
    assert!(shell.notifications.silent() && shell.gaming_active());
    shell.toggle_presentation_mode();
    assert!(shell.notifications.silent() && shell.gaming_active());
    shell
        .notifications
        .calendar("Still silent", "Private", false);
    pump(180);
    assert!(!banner());
    shell.notifications.set_silent(false);
    shell.notifications.calendar("Gaming", "Private", false);
    pump(180);
    assert!(!banner());
    shell.toggle_gaming_mode();
    shell
        .notifications
        .calendar("Back to usual", "Fresh", false);
    until("next fresh banner", banner);
    assert_eq!(shell.unread.get(), 6);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] presentation_private_tools"]
fn presentation_private_tools() {
    let shell = private_shell("presentation-tools");
    let dir = tempfile::tempdir_in("/case/fixture/home").unwrap();
    let secret = "Private Aster test";
    shell.open_project(dir.path(), secret).unwrap();
    assert!(shell.window.title().unwrap().contains(secret));
    shell.show(Page::Workspaces);
    pump(200);
    click(&shell, "workspace-open-folder");
    let draft = named(&shell, "workspace-name")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    draft.set_text(secret);
    draft.grab_focus();
    shortcut(&shell);
    assert!(!draft.is_mapped() && cover(&shell));
    assert_eq!(shell.window.title().as_deref(), Some("Aster Desktop"));
    assert!(shell.switch_workspace(0).is_err());
    assert_eq!(shell.project().name, secret);
    let host = draft.toplevel().unwrap();
    host.show_all();
    pump(165);
    assert!(!draft.is_mapped());
    no_visible_secret(&shell, secret);
    screenshot(&shell, "presentation-covered-tool");
    click(&shell, "presentation-uncover");
    assert!(draft.is_mapped() && draft.text() == secret);
    assert!(shell.window.title().unwrap().contains(secret));
    shell.close();
    shell.show(Page::Clipboard);
    pump(110);
    assert_eq!(opened(&shell), Some(Page::Clipboard));
    shortcut(&shell);
    assert_eq!(opened(&shell), None);
    for page in [
        Page::Clipboard,
        Page::Workspaces,
        Page::Calendar,
        Page::Status(true),
    ] {
        shell.show(page);
        pump(100);
        assert_eq!(opened(&shell), Some(Page::Settings));
        assert!(mode(&shell).is_active());
    }
    shell.show(Page::Palette);
    pump(165);
    for id in [
        "palette-files",
        "palette-projects",
        "palette-windows",
        "palette-draft",
    ] {
        assert!(named(&shell, id).is_none(), "{id}");
    }
    no_visible_secret(&shell, secret);
    let field = shell.palette_search.upgrade().unwrap();
    field.set_text(secret);
    pump(110);
    assert!(named(&shell, "palette-result-0").is_none());
    shell.close();
    shell.show(Page::Overview);
    pump(165);
    no_visible_secret(&shell, secret);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] presentation_spanish"]
fn presentation_spanish() {
    let shell = private_shell("presentation-es");
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(165);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.show_setting("presentation");
    pump(185);
    let mode = mode(&shell);
    mode.grab_focus();
    assert_eq!(
        mode.accessible().unwrap().name().as_deref(),
        Some("Modo de presentación")
    );
    let viewport = mode.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let (x, y) = mode.translate_coordinates(&viewport, 0, 0).unwrap();
    assert!(x >= 0 && x + mode.allocated_width() <= viewport.allocated_width());
    assert!(y >= 0 && y + mode.allocated_height() <= viewport.allocated_height());
    screenshot(&shell, "presentation-es-compact");
    let scroll = viewport.downcast::<gtk::ScrolledWindow>().unwrap();
    assert!(scroll.can_focus());
    scroll.grab_focus();
    send_key(&shell, key::Page_Down);
    until("read the disclosure by keyboard", || {
        scroll.vadjustment().value() > 0.
    });
    shell.show_setting("workspace");
    pump(185);
    let editor = named(&shell, "settings-page-workspace").unwrap();
    shortcut(&shell);
    assert!(cover(&shell) && !editor.is_mapped());
    assert_eq!(
        button(&shell, "panel-presentation").label().as_deref(),
        Some("Terminar presentación")
    );
    shortcut(&shell);
    assert!(!cover(&shell) && editor.is_mapped());
    shortcut(&shell);
    for id in [
        "network",
        "bluetooth",
        "audio",
        "theme-studio",
        "audio-profiles",
        "display-profiles",
        "workspace",
        "displays",
        "time-machine",
    ] {
        assert!(Shell::setting_destinations().any(|(name, _)| name == id));
        shell.show_setting(id);
        pump(95);
        assert!(cover(&shell), "expected a substitute for {id}");
        assert!(named(&shell, &format!("settings-page-{id}")).is_none());
    }
    let end = button(&shell, "presentation-uncover");
    end.grab_focus();
    assert!(end.is_focus() && end.allocated_height() >= 44);
    screenshot(&shell, "presentation-es-cover");
    end.clicked();
    pump(155);
    assert!(named(&shell, "settings-page-time-machine").is_some());
    assert!(!cover(&shell) && !shell.presenting());
    shortcut(&shell);
    assert!(cover(&shell));
    shell.show_setting("gaming");
    assert!(!cover(&shell));
    shell.show_setting("presentation");
    assert!(!cover(&shell) && shell.presenting());
    shortcut(&shell);
    assert!(!shell.presenting());
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested presentation_window_titles"]
fn presentation_window_titles() {
    if env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic") {
        return;
    }
    let shell = private_shell("presentation-titles");
    let windows = shell.taskbar().windows();
    let client = gtk::Window::new(gtk::WindowType::Toplevel);
    let secret = "Sensitive document";
    client.set_title(secret);
    client.set_default_size(320, 210);
    client.show_all();
    until("private test client", || {
        windows
            .active_id()
            .and_then(|id| windows.title(id))
            .as_deref()
            == Some(secret)
    });
    let id = windows.active_id().unwrap();
    let tile = button(&shell, secret);
    let hover = gdk::Event::new(gdk::EventType::EnterNotify);
    let _ = tile.emit_by_name::<bool>("enter-notify-event", &[&hover]);
    until("ordinary title hint", || {
        shell.hints.bubble.upgrade().is_some()
    });
    shell.toggle_presentation_mode();
    assert!(!tile.is_mapped() && shell.hints.bubble.upgrade().is_none());
    assert!(!shell.taskbar().live_previews());
    no_visible_secret(&shell, secret);
    let changed = "Sensitive document edited";
    client.set_title(changed);
    until("updated application title", || {
        windows.title(id).as_deref() == Some(changed)
    });
    shell.cycle_window(false);
    pump(80);
    assert!(named(&shell, "overview-step").is_some());
    no_visible_secret(&shell, secret);
    shell.show(Page::Overview);
    pump(165);
    assert!(named(&shell, "overview-open-0").is_some());
    assert!(named(&shell, "overview-move-bar").is_none());
    no_visible_secret(&shell, secret);
    let input = named(&shell, "overview-search")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    input.set_text(secret);
    pump(150);
    assert!(named(&shell, "overview-open-0").is_none());
    shortcut(&shell);
    assert_eq!(opened(&shell), None);
    assert!(button(&shell, changed).is_mapped());
    client.close();
    shell.window.close();
}
