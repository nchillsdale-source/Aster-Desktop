//! Only the isolated Wayland harness supplies the disposable profile and
//! software GL context. Production must decline the latter unconditionally.
use super::*;
use crate::{
    config,
    effects::{self, Switcher, Switching},
};
use std::fs;

fn picture(shell: &Shell, name: &str) {
    until("settled desktop carousel", || {
        shell.fixture_carousel_frame()
    });
    pump(85);
    let image = shell.fixture_carousel_picture();
    let filename = format!("{}-{name}.png", env::var("ASTER_TEST_COMPOSITOR").unwrap());
    let mut file =
        File::create(Path::new(&env::var("ASTER_TEST_OUTPUT").unwrap()).join(filename)).unwrap();
    image.write_to_png(&mut file).unwrap();
}

fn option(shell: &Shell, id: &str) -> gtk::RadioButton {
    named(shell, id).unwrap().downcast().unwrap()
}

fn lookup(shell: &Rc<Shell>, term: &str, expected_focus: &str) {
    press(shell, Mod::CONTROL_MASK, key::f);
    let input = shell.settings_search.upgrade().unwrap();
    input.set_text(term);
    input.emit_activate();
    until(term, || {
        named(shell, expected_focus).is_some_and(|w| w.is_focus())
    });
    pump(120);
}

#[test]
#[ignore = "scripts/test-wayland [--nested] carousel_settings"]
fn carousel_settings() {
    if env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() != Ok("1") {
        return;
    }
    let shell = private_shell("carousel-settings");
    let file = config::directory().join("alt-tab.json");
    assert!(!file.exists());
    shell.show(Page::Settings);
    pump(180);
    for term in [
        "3D Alt+Tab",
        "Classic Alt+Tab",
        "carrusel 3D",
        "Classic Alt-Tab",
        "3D Alt-Tab",
    ] {
        lookup(&shell, term, "effects-classic");
    }
    let classic = option(&shell, "effects-classic");
    let carousel = option(&shell, "effects-carousel");
    let previews = named(&shell, "effects-live-previews")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(previews.is_active() && previews.is_sensitive());
    assert!(previews.can_focus() && previews.allocated_height() >= 44);
    let info = previews.accessible().unwrap();
    assert_eq!(
        info.name().as_deref(),
        Some("Alt+Tab, Live window previews")
    );
    let hint = info.description().unwrap();
    for phrase in [
        "3D Carousel",
        "Screen Sharing",
        "locked",
        "presenting",
        "app icons",
    ] {
        assert!(hint.contains(phrase), "{hint}");
    }
    let hover = shell.taskbar().live_previews();
    let capture = crate::portals::previews::ticket().is_some();
    assert!(!hover && effects::switcher().live_previews);
    let status = named(&shell, "effects-carousel-status")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(status.text().contains("Classic"));
    assert!(!shell.carousel_available());
    assert!(classic.is_active() && !carousel.is_sensitive() && !carousel.is_active());
    assert!(effects::switcher().carousel);
    assert!(
        !file.exists(),
        "opening the page must not rewrite the preference"
    );
    for (widget, label) in [
        (&classic, "Alt+Tab, Classic"),
        (&carousel, "Alt+Tab, 3D Carousel"),
    ] {
        assert!(widget.can_focus() && widget.allocated_height() >= 44);
        let accessible = widget.accessible().unwrap();
        assert_eq!(accessible.name().as_deref(), Some(label));
        assert_eq!(
            accessible.description().as_deref(),
            Some(status.text().as_str())
        );
    }
    // Synthetic signals cannot force the disabled choice on an unsupported system.
    carousel.clicked();
    assert!(classic.is_active() && !carousel.is_active());
    assert!(!file.exists());
    screenshot(&shell, "carousel-settings-classic");

    // Opt out before changing hardware. Selecting a style must not undo
    // this choice or affect the panel's independent hover preference.
    previews.grab_focus();
    assert!(shell.focus_host().activate_focus());
    until("keyboard disables window contents", || {
        !effects::switcher().live_previews
    });
    assert!(effects::switcher().carousel);
    assert!(!config::load::<Switcher>("alt-tab").live_previews);
    assert_eq!(
        config::load::<serde_json::Value>("alt-tab"),
        serde_json::json!({"live_previews":false}),
        "changing previews must not create a portable switcher choice"
    );
    assert!(classic.is_active() && !carousel.is_sensitive());

    // The effective Classic radio is already active. Keyboard selection
    // should still pin it before moving the profile to a different GPU.
    classic.grab_focus();
    assert!(shell.focus_host().activate_focus());
    until("explicit Classic", || !effects::switcher().carousel);
    assert!(!config::load::<Switcher>("alt-tab").carousel);
    assert!(button(&shell, "effects-reset").is_sensitive());

    shell.fixture_carousel();
    assert!(carousel.is_sensitive() && classic.is_active());
    let before = effects::switching();
    carousel.grab_focus();
    assert!(shell.focus_host().activate_focus());
    until("keyboard selects 3D", || effects::switcher().carousel);
    assert!(config::load::<Switcher>("alt-tab").carousel);
    assert!(!config::load::<Switcher>("alt-tab").live_previews);
    assert!(carousel.is_active() && !classic.is_active());
    assert_eq!(effects::switching(), before);
    assert!(!previews.is_active());
    screenshot(&shell, "carousel-settings-icons");
    click(&shell, "effects-live-previews");
    assert!(effects::switcher().live_previews && previews.is_active());
    assert_eq!(
        config::load::<serde_json::Value>("alt-tab")["carousel"],
        true,
        "changing previews must preserve an explicit 3D choice"
    );
    assert_eq!(shell.taskbar().live_previews(), hover);
    assert_eq!(crate::portals::previews::ticket().is_some(), capture);
    assert_eq!(effects::switching(), before);
    screenshot(&shell, "carousel-settings-enabled");

    click(&shell, "effects-alt-tab-off");
    assert!(classic.is_active() && !carousel.is_sensitive());
    assert!(effects::switcher().carousel);
    click(&shell, "effects-alt-tab-slide");
    assert!(carousel.is_active());
    shell.toggle_gaming_mode();
    assert!(classic.is_active() && !carousel.is_sensitive());
    assert!(status.text().contains("Gaming Mode"));
    shell.toggle_gaming_mode();
    assert!(carousel.is_active());

    // Failed writes roll back the selected radio and leave the older
    // animation document intact. Reset stages multiple changes together.
    let blocked = file.with_added_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    click(&shell, "effects-live-previews");
    assert!(named(&shell, "effects-warning").is_some());
    assert!(effects::switcher().live_previews && previews.is_active());
    click(&shell, "effects-classic");
    assert!(named(&shell, "effects-warning").is_some() && carousel.is_active());
    fs::remove_dir(blocked).unwrap();
    click(&shell, "effects-live-previews");
    assert!(!effects::switcher().live_previews);
    click(&shell, "effects-classic");
    click(&shell, "effects-wobble");
    let (windows, animations) = (effects::preferences(), effects::switching());
    let blocker = file.with_extension(format!("setup-{}", std::process::id()));
    fs::create_dir(&blocker).unwrap();
    click(&shell, "effects-reset");
    assert!(named(&shell, "effects-warning").is_some() && classic.is_active());
    assert!(!previews.is_active() && !effects::switcher().live_previews);
    assert_eq!(config::load::<Switching>("switching-effects"), animations);
    assert_eq!(config::load::<effects::Effects>("desktop-effects"), windows);
    fs::remove_dir(&blocker).unwrap();
    click(&shell, "effects-reset");
    assert_eq!(effects::switching(), Switching::default());
    assert!(carousel.is_active() && !button(&shell, "effects-reset").is_sensitive());
    assert!(previews.is_active() && effects::switcher().live_previews);

    for term in ["3D Alt-Tab", "3D Carousel", "carrusel 3D"] {
        lookup(&shell, term, "effects-carousel");
    }
    for term in [
        "Alt+Tab previews",
        "carousel icons only",
        "vistas previas del carrusel",
    ] {
        lookup(&shell, term, "effects-live-previews");
    }
    lookup(&shell, "Classic Alt-Tab", "effects-classic");
    assert!(effects::switcher().carousel, "search only changes focus");
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    click(&shell, "access-motion");
    lookup(&shell, "3D Carousel", "effects-classic");
    assert!(option(&shell, "effects-classic").is_active());
    assert!(!option(&shell, "effects-carousel").is_sensitive());
    assert!(effects::switcher().carousel);
    screenshot(&shell, "carousel-settings-reduced");
    lookup(&shell, "Alt+Tab thumbnails", "effects-live-previews");
    click(&shell, "effects-live-previews");
    assert!(!effects::switcher().live_previews && effects::switcher().carousel);
    assert!(option(&shell, "effects-classic").is_active());
    assert_eq!(shell.taskbar().live_previews(), hover);
    effects::install();
    assert!(!effects::switcher().live_previews);

    // The opt-out remains reachable with translated, enlarged labels even
    // on the smallest Settings surface and while 3D motion is paused.
    shell.close();
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("effects");
    pump(180);
    lookup(
        &shell,
        "vistas previas del carrusel",
        "effects-live-previews",
    );
    let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
    assert_eq!(
        (frame.allocated_width(), frame.allocated_height()),
        (700, 450)
    );
    let previews = named(&shell, "effects-live-previews")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(!previews.is_active() && previews.is_sensitive() && previews.is_focus());
    assert!(previews.allocated_height() >= 44);
    let info = previews.accessible().unwrap();
    assert_eq!(
        info.name().as_deref(),
        Some("Alt+Tab, Vistas previas de ventanas en directo")
    );
    assert!(info.description().unwrap().contains("Compartir pantalla"));
    let view = previews
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    assert!(!view.hscrollbar().unwrap().is_mapped());
    until("full preview control and hint visible", || {
        previews
            .translate_coordinates(&view, 0, 0)
            .is_some_and(|(x, y)| {
                x >= 0
                    && y >= 0
                    && x + previews.allocated_width() <= view.allocated_width()
                    && y + previews.allocated_height() <= view.allocated_height()
            })
    });
    screenshot(&shell, "carousel-live-settings-compact-es");

    config::save("alt-tab", &serde_json::json!({"live_previews":"invalid"})).unwrap();
    effects::install();
    assert!(!effects::switcher().carousel && !effects::switcher().live_previews);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested carousel_focus_and_rendering"]
fn carousel_focus_and_rendering() {
    if env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() != Ok("1")
        || env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic")
    {
        return;
    }
    let shell = private_shell("carousel-focus");
    let windows = shell.taskbar().windows();
    let mut clients = vec![];
    for title in [
        "Research",
        "Transcript",
        "Calendar",
        "Design review",
        "Cartography",
        "Notes",
        "Settings",
        "Mail",
    ] {
        let client = gtk::Window::new(gtk::WindowType::Toplevel);
        client.set_default_size(300, 220);
        client.set_title(title);
        client.show_all();
        until(title, || {
            windows
                .active_id()
                .and_then(|id| windows.title(id))
                .as_deref()
                == Some(title)
        });
        clients.push((client, windows.active_id().unwrap()));
    }
    let selected = |i: usize| windows.active_id() == Some(clients[i].1);
    shell.cycle_window(false);
    until("software Classic activation", || {
        selected(6) && named(&shell, "overview-step").is_some()
    });
    assert!(!shell.carousel_available());
    assert!(shell.fixture_carousel_widget().is_none());
    shell.end_cycle();

    shell.fixture_carousel();
    shell.cycle_window(false);
    until("3D focus", || {
        selected(7) && shell.fixture_carousel_widget().is_some()
    });
    let hint = shell.fixture_carousel_widget().unwrap();
    assert!(!hint.can_focus());
    let notice = hint.accessible().unwrap();
    assert_eq!(notice.role(), gtk::atk::Role::Notification);
    assert!(notice.name().unwrap().contains("Mail"));
    assert!(named(&shell, "overview-step").is_none());
    shell.fixture_carousel_rekey();
    shell.fixture_carousel_art();
    until("projected GL pixels", || shell.fixture_carousel_frame());
    picture(&shell, "carousel-window-ring");
    assert!(clients[7].0.is_active());

    shell.cycle_window(false);
    shell.cycle_window(false);
    shell.cycle_window(true);
    until("repeat and immediate reversal", || selected(5));
    assert!(notice.name().unwrap().contains("Notes"));
    shell.fixture_lose_carousel();
    until("GL loss keeps Classic feedback", || {
        named(&shell, "overview-step").is_some()
    });
    assert!(!shell.carousel_available() && selected(5));
    assert!(shell.fixture_carousel_widget().is_none());
    shell.cycle_window(false);
    until("burst order survives GL loss", || selected(4));
    shell.end_cycle();

    shell.fixture_carousel();
    shell.cycle_window(true);
    until("restored scene", || {
        shell.fixture_carousel_widget().is_some()
    });
    let id = windows.active_id();
    clients
        .iter()
        .find(|(_, w)| Some(*w) != id)
        .unwrap()
        .0
        .close();
    until("closed neighbor retired", || {
        shell.fixture_carousel_widget().is_none()
    });
    shell.fixture_carousel_empty();
    shell.cycle_window(false);
    until("second burst", || shell.fixture_carousel_widget().is_some());
    shell.toggle_presentation_mode();
    shell.fixture_carousel_empty();
    shell.cycle_window(false);
    until("redacted Classic", || {
        named(&shell, "overview-step").is_some()
    });
    let label = named(&shell, "overview-step")
        .unwrap()
        .accessible()
        .unwrap()
        .name()
        .unwrap();
    assert!(label.ends_with(" ·    Window"), "{label}");
    assert!(shell.fixture_carousel_widget().is_none());
    shell.toggle_presentation_mode();
    shell.cycle_window(true);
    until("visible ring before ordinary timeout", || {
        shell.fixture_carousel_widget().is_some()
    });
    until("timeout", || shell.fixture_carousel_widget().is_none());
    shell.fixture_carousel_empty();
    // A lock notification, another shell surface and the terminal can
    // preempt a live switch before its normal dismissal timer expires.
    for action in 0..3 {
        shell.cycle_window(false);
        until("switch before interruption", || {
            shell.fixture_carousel_widget().is_some()
        });
        match action {
            0 => shell.lock_private_tools(),
            1 => shell.show(Page::Quick),
            _ => shell.terminal(),
        }
        shell.fixture_carousel_empty();
        assert!(named(&shell, "overview-step").is_none());
        match action {
            1 => shell.close_page(Page::Quick),
            2 => shell.terminal(),
            _ => {}
        }
        pump(130);
    }
    for (client, _) in clients {
        client.close();
    }
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested carousel_cold_two_and_many"]
fn carousel_cold_two_and_many() {
    if env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() != Ok("1")
        || env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic")
    {
        return;
    }
    assert_eq!(
        env::var("XDG_DATA_HOME").as_deref(),
        Ok("/case/fixture/data")
    );
    let apps = Path::new("/case/fixture/data/applications");
    fs::create_dir_all(apps).unwrap();
    glib::set_prgname(Some("org.aster.EditorFixture"));
    fs::write(
        apps.join("org.aster.EditorFixture.desktop"),
        "[Desktop Entry]\nType=Application\nName=Studio Editor\nIcon=accessories-text-editor-symbolic\nExec=/usr/bin/false\n",
    ).unwrap();
    let shell = private_shell("carousel-cold");
    let controls = &shell.layers.as_ref().unwrap().controls;
    let mapped = controls.is_mapped();
    shell.fixture_carousel();
    assert_eq!(
        controls.is_mapped(),
        mapped,
        "warmup must not surface the controls layer"
    );
    assert!(shell.fixture_carousel_widget().is_none());
    let windows = shell.taskbar().windows();
    let mut clients = vec![];
    for i in 1..=13 {
        let title = format!("Draft {i}");
        let client = gtk::Window::new(gtk::WindowType::Toplevel);
        client.set_default_size(300, 220);
        client.set_title(&title);
        client.show_all();
        until("editor client", || {
            windows.active_id().and_then(|id| windows.title(id)) == Some(title.clone())
        });
        clients.push((client, windows.active_id().unwrap()));
        if i == 2 {
            shell.cycle_window(false);
            until("first burst before any popup", || {
                windows.active_id() == Some(clients[0].1) && shell.fixture_carousel_frame()
            });
            clients[0].0.set_title("Budget revised\u{202e}today");
            until("live title refresh", || {
                shell
                    .fixture_carousel_widget()
                    .and_then(|w| w.accessible())
                    .and_then(|a| a.name())
                    .is_some_and(|name| name.contains("Budget revised today"))
            });
            picture(&shell, "carousel-two");
            shell.toggle_gaming_mode();
            until("Gaming Mode swaps an active ring to Classic", || {
                named(&shell, "overview-step").is_some()
            });
            assert_eq!(windows.active_id(), Some(clients[0].1));
            shell.fixture_carousel_empty();
            shell.end_cycle();
            shell.toggle_gaming_mode();
        }
    }
    // Eleven graphical slots at most, with every one of the thirteen
    // real clients reachable in both directions and around the boundary.
    for client in [11usize, 10, 9, 8, 7, 6, 5, 4, 3, 2, 0, 1, 12] {
        shell.cycle_window(false);
        until("next client beyond the visible neighborhood", || {
            windows.active_id() == Some(clients[client].1)
        });
        let hint = shell.fixture_carousel_widget().unwrap();
        assert!(hint.accessible().unwrap().name().unwrap().contains("of 13"));
    }
    shell.cycle_window(true);
    until("reverse around the ring boundary", || {
        windows.active_id() == Some(clients[1].1) && shell.fixture_carousel_frame()
    });
    picture(&shell, "carousel-many");
    shell.end_cycle();
    shell.fixture_carousel_empty();
    for (client, _) in clients {
        client.close();
    }
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested carousel_panel_and_dock"]
fn carousel_panel_and_dock() {
    use crate::panel::Adjustment;
    if env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() != Ok("1")
        || env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic")
    {
        return;
    }
    let shell = private_shell("carousel-panel");
    let panel = shell.taskbar();
    let panel_open = || {
        panel
            .root
            .child()
            .unwrap()
            .downcast::<gtk::Revealer>()
            .unwrap()
            .reveals_child()
    };
    let windows = panel.windows();
    let mut clients = vec![];
    for name in [
        "Research",
        "Transcript",
        "Calendar",
        "Design review",
        "Cartography",
        "Notes",
        "Settings",
        "Mail",
    ] {
        let client = gtk::Window::new(gtk::WindowType::Toplevel);
        client.set_default_size(260, 175);
        client.set_title(name);
        client.show_all();
        until(name, || {
            windows
                .active_id()
                .and_then(|id| windows.title(id))
                .as_deref()
                == Some(name)
        });
        clients.push(client);
    }
    shell.fixture_carousel();
    panel.adjust(Adjustment::CenteredDock);
    panel.adjust(Adjustment::Top);
    panel.adjust(Adjustment::AutoHide);
    until("Dock initially hidden", || !panel_open());
    shell.cycle_window(false);
    until("visible top Dock and focused Settings", || {
        selected_title(&shell, "Settings") && shell.carousel_on_panel() && panel_open()
    });
    shell.fixture_carousel_art();
    picture(&shell, "carousel-top-dock");
    let destination = windows.active_id();
    press(&shell, Mod::MOD1_MASK, key::Escape);
    assert!(!shell.dismiss_carousel() && windows.active_id() == destination);
    shell.fixture_carousel_empty();
    assert_eq!(panel.reserve(), 0);
    until("Dock auto-hide resumes", || !panel_open());

    // Holding the shortcut generates Tab repeats. A turn that is still
    // underway must not unmap the layer or advance on an Alt release.
    panel.adjust(Adjustment::Bottom);
    panel.adjust(Adjustment::Visible);
    pump(160);
    for i in 0..19 {
        shell.cycle_window(i >= 15);
        pump(15);
        assert!(shell.carousel_on_panel() && panel_open());
    }
    until("repeated burst settles", || shell.fixture_carousel_frame());
    shell.fixture_carousel_art();
    pump(70);
    picture(&shell, "carousel-bottom-dock");
    let destination = windows.active_id();
    let root = shell.fixture_carousel_widget().unwrap();
    let host = root.toplevel().unwrap().downcast::<gtk::Window>().unwrap();
    host.hide();
    shell.fixture_carousel_empty();
    assert_eq!(windows.active_id(), destination);
    assert!(panel_open() && panel.reserve() > 0);
    for client in clients {
        client.close();
    }
    shell.window.close();
}

fn selected_title(shell: &Shell, title: &str) -> bool {
    let windows = shell.taskbar().windows();
    windows
        .active_id()
        .and_then(|id| windows.title(id))
        .as_deref()
        == Some(title)
}

#[test]
#[ignore = "scripts/test-wayland --nested carousel_output_shapes"]
fn carousel_output_shapes() {
    if env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() != Ok("1")
        || env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic")
    {
        return;
    }
    let shell = private_shell("carousel-output-shapes");
    shell.fixture_carousel();
    for (w, h) in [(700, 450), (1440, 600), (620, 900), (3440, 1440)] {
        shell.fixture_carousel_output(w, h, false);
        until("full output projection", || shell.fixture_carousel_frame());
        let root = shell.fixture_carousel_widget().unwrap();
        assert_eq!((root.allocated_width(), root.allocated_height()), (w, h));
        assert!(!shell.carousel_on_panel());
        picture(&shell, &format!("carousel-secondary-{w}x{h}"));
        assert!(shell.dismiss_carousel());
        shell.fixture_carousel_empty();
        pump(75);
    }
    shell
        .taskbar()
        .adjust(crate::panel::Adjustment::CenteredDock);
    pump(220);
    shell.fixture_carousel_output(3440, 1440, true);
    until("ultrawide with Dock", || shell.fixture_carousel_frame());
    assert!(shell.carousel_on_panel());
    let root = shell.fixture_carousel_widget().unwrap();
    assert_eq!(
        (root.allocated_width(), root.allocated_height()),
        (3440, 1440)
    );
    picture(&shell, "carousel-ultrawide-dock");
    let host = root.toplevel().unwrap().downcast::<gtk::Window>().unwrap();
    let mut event = gdk::Event::new(gdk::EventType::ButtonPress)
        .downcast::<gdk::EventButton>()
        .unwrap();
    event.as_mut().button = 1;
    assert!(host.emit_by_name::<bool>("button-press-event", &[&*event]));
    shell.fixture_carousel_empty();
    shell.window.close();
}
