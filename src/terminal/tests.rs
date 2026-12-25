//! These checks require an accessible GTK display. They run in a private
//! process so the user's shell profile and actual settings are never changed.
use super::*;
use std::time::{Duration, Instant};

mod workspaces;

// The optional tour drives a real PTY on a disposable Wayland display.
// Neither this hook nor the VTE input function is in the release binary.
impl Terminal {
    pub(crate) fn tour_command(&self, command: &'static str) {
        assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        assert_eq!(std::env::var("ASTER_EXPORT_TOUR").as_deref(), Ok("1"));
        let tab = self.0.current_tab().unwrap();
        wait_until(|| tab.shell.ready());
        tab.shell.send_test_input(command);
    }

    pub(crate) fn tour_output(&self) -> String {
        self.0.current_tab().unwrap().shell.test_text().to_string()
    }
}

#[track_caller]
fn wait_until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for GTK/VTE");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn press(terminal: &Terminal, modifier: ModifierType, key: gdk::keys::Key) -> bool {
    let mut event = gdk::Event::new(gdk::EventType::KeyPress)
        .downcast::<gdk::EventKey>()
        .unwrap();
    event.as_mut().keyval = *key;
    event.as_mut().state = modifier.bits();
    terminal.handle_key(&event)
}

/// Draw the real GTK tree twice. A bare RGBA surface models a transparent
/// layer above other apps. A red backdrop models the wallpaper in a normal
/// window. Inspect text pixels as well as empty cells and the side padding.
fn check_appearance(inner: &Inner, opacity: u8) {
    // Allow GTK to finish font relayout and CSS invalidation before drawing.
    let start = Instant::now();
    wait_until(|| start.elapsed() >= Duration::from_millis(180));
    let book = &inner.notebook;
    let (width, height) = (book.allocated_width(), book.allocated_height());
    let tab = inner.current_tab().unwrap();
    let (left, top) = tab
        .shell
        .widget()
        .translate_coordinates(book, 0, 0)
        .unwrap();
    let alpha = (f64::from(opacity) * 2.55).round() as u8;
    for solid in [false, true] {
        let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).unwrap();
        let ctx = cairo::Context::new(&image).unwrap();
        if solid {
            ctx.set_source_rgb(1., 0., 0.);
            ctx.paint().unwrap();
        }
        book.draw(&ctx);
        drop(ctx);
        let stride = image.stride() as usize;
        let pixels = image.data().unwrap();
        let pixel = |x: i32, y: i32| {
            let n = y as usize * stride + 4 * x as usize;
            u32::from_ne_bytes(pixels[n..n + 4].try_into().unwrap())
        };
        for x in [6, width - 50] {
            let color = pixel(x, height - 36);
            let expected = if solid { 255 } else { alpha };
            assert!(
                ((color >> 24) as u8).abs_diff(expected) <= 2,
                "expected alpha {expected} at x={x}, got {color:#010x}"
            );
            if solid {
                // #151820 over red. A second fill would be noticeably darker.
                let red = 255 - (234 * i32::from(opacity) / 100) as u8;
                assert!(
                    ((color >> 16) as u8).abs_diff(red) <= 2,
                    "expected red {red} at x={x}, got {color:#010x}"
                );
            }
        }
        assert!(
            (top..top + 80).any(|y| (left..width - 48).any(|x| {
                let color = pixel(x, y);
                color >> 24 >= 240 && (color & 255) >= 210
            })),
            "expected opaque text at {opacity}% background opacity"
        );
    }
}

#[test]
#[ignore = "Needs a graphical session and private /bin/sh processes"]
fn live_tabs() {
    if std::env::var_os("ASTER_TERMINAL_TEST_CHILD").is_none() {
        let home = tempfile::tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("terminal::tests::live_tabs")
            .arg("--ignored")
            .arg("--nocapture")
            .arg("--test-threads=1")
            .env("ASTER_TERMINAL_TEST_CHILD", "1")
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .env("SHELL", "/bin/sh")
            .env_remove("BASH_ENV")
            .env_remove("ENV")
            .env_remove("HISTFILE")
            .env_remove("PROMPT_COMMAND")
            .env_remove("INPUTRC")
            .env_remove("PS1")
            .status()
            .unwrap();
        assert!(result.success());
        return;
    }
    gtk::init().unwrap();
    let native = std::env::var_os("ASTER_TERMINAL_TEST_NATIVE").is_some();
    let window: gtk::Window = if native {
        let w = gtk::Window::new(gtk::WindowType::Toplevel);
        w.set_decorated(false);
        w
    } else {
        // Offscreen windows use the child minimum, ignoring the toplevel
        // default. Reserve enough room to inspect the VTE text area.
        let w = gtk::OffscreenWindow::new();
        w.set_size_request(1000, 700);
        w.upcast()
    };
    window.set_default_size(1000, 700);
    let host = gtk::Overlay::new();
    let editor = gtk::Entry::new();
    host.add(&editor);
    let terminal = Terminal::new();
    let inner = &terminal.0;
    host.add_overlay(&terminal.widget());
    window.add(&host);
    let provider = gtk::CssProvider::new();
    provider
        .load_from_data(
            concat!(
                include_str!("../../assets/base.css"),
                "\n",
                include_str!("../../assets/terminal.css")
            )
            .as_bytes(),
        )
        .unwrap();
    gtk::StyleContext::add_provider_for_screen(
        &gdk::Screen::default().unwrap(),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    window.show_all();
    editor.grab_focus();
    assert!(!terminal.is_visible());
    assert!(!terminal.has_running_sessions());
    terminal.toggle();
    let first = inner.current_tab().unwrap();
    wait_until(|| {
        first.shell.ready()
            && inner.opening_since.get().is_none()
            && inner.notebook.allocated_width() > 1
    });
    // COSMIC may grant a smaller area than the client's initial request.
    let (width, height) = (host.allocated_width(), host.allocated_height());
    assert_eq!(inner.notebook.allocated_width(), width * 78 / 100);
    assert_eq!(inner.notebook.allocated_height(), height / 2);
    assert!(terminal.has_running_sessions());
    first
        .shell
        .send_test_input("sample=54; echo first-$((sample + 3))\n");
    wait_until(|| first.shell.test_text().contains("first-57"));

    let ctrl = ModifierType::CONTROL_MASK;
    let shifted = ctrl | ModifierType::SHIFT_MASK;
    assert!(!press(&terminal, ctrl, key::c));
    assert!(!press(&terminal, ModifierType::empty(), key::Escape));
    assert!(press(&terminal, shifted, key::T));
    let second = inner.current_tab().unwrap();
    // Keep the old tab label alive to check that an inactive close button
    // cannot hold onto the terminal or affect another session.
    let cached_label = inner.notebook.tab_label(&second.page).unwrap();
    assert_ne!(first.page, second.page);
    wait_until(|| second.shell.ready());
    second
        .shell
        .send_test_input("echo second-${sample:-empty}\n");
    wait_until(|| second.shell.test_text().contains("second-empty"));
    assert!(press(&terminal, ctrl, key::Page_Up));
    assert_eq!(inner.current_tab().unwrap().page, first.page);
    assert!(press(&terminal, shifted, key::ISO_Left_Tab));
    assert_eq!(inner.current_tab().unwrap().page, second.page);
    assert!(press(&terminal, ctrl, key::Tab));
    assert_eq!(inner.current_tab().unwrap().page, first.page);
    terminal.toggle();
    assert!(!terminal.is_visible());
    assert!(terminal.has_running_sessions());
    assert!(editor.is_focus());
    assert!(!press(&terminal, shifted, key::T));
    terminal.show();
    wait_until(|| inner.opening_since.get().is_none());
    first
        .shell
        .send_test_input("echo resumed-$((sample * 3))\n");
    wait_until(|| first.shell.test_text().contains("resumed-162"));
    editor.grab_focus();
    assert!(!press(&terminal, shifted, key::T));
    first.shell.widget().grab_focus();

    settings::edit(inner);
    let layout = inner.popup.upgrade().unwrap();
    let body = layout.child().unwrap().downcast::<gtk::Box>().unwrap();
    let controls = body
        .children()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Box>().ok())
        .flat_map(|row| row.children())
        .collect::<Vec<_>>();
    let picker = controls
        .iter()
        .find_map(|w| w.downcast_ref::<gtk::ComboBoxText>())
        .unwrap();
    let sliders = controls
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::Scale>())
        .collect::<Vec<_>>();
    assert_eq!(sliders.len(), 6);
    assert_eq!(picker.active_id().as_deref(), Some("Monospace"));
    assert_eq!(sliders[0].widget_name(), "terminal-font-size");
    assert_eq!(sliders[1].widget_name(), "terminal-opacity");
    check_appearance(inner, 100);
    picker.set_active(Some(1));
    let family = picker.active_id().unwrap().to_string();
    assert_ne!(family, "Monospace");
    sliders[0].set_value(16.);
    sliders[1].set_value(0.);
    check_appearance(inner, 0);
    for shell in [&first.shell, &second.shell] {
        let font = shell.font();
        assert_eq!(font.family().as_deref(), Some(family.as_str()));
        assert_eq!(font.size(), 16 * pango::SCALE);
    }
    assert_eq!(inner.geometry.get(), Geometry::default());
    sliders[1].set_value(35.);
    check_appearance(inner, 35);
    assert!(!config::directory()
        .join("terminal-appearance.json")
        .exists());
    for (scale, value) in sliders[2..].iter().zip([60., 63., 0., 100.]) {
        scale.set_value(value);
    }
    wait_until(|| {
        inner.notebook.allocated_width() == width * 60 / 100
            && inner.notebook.allocated_height() == height * 63 / 100
    });
    assert_eq!(
        inner.notebook.translate_coordinates(&host, 0, 0),
        Some((0, height - height * 63 / 100))
    );
    if native {
        // GtkOffscreenWindow omits allocation of native popovers. The
        // isolated Wayland variant checks both popover surfaces as well.
        wait_until(|| layout.is_mapped() && layout.allocated_height() > 100);
        assert!(layout.allocated_height() <= 480);
        assert!(layout.allocated_width() <= 460);
    }
    layout.popdown();
    wait_until(|| inner.popup.upgrade().is_none());
    assert_eq!(config::load::<Geometry>("terminal"), inner.geometry.get());
    let appearance = Appearance {
        font_family: family,
        font_size: 16,
        opacity: 35,
    };
    assert_eq!(
        config::load::<Appearance>("terminal-appearance"),
        appearance
    );
    let restored = Terminal::new();
    assert_eq!(*restored.0.appearance.borrow(), appearance);
    assert_eq!(restored.0.geometry.get(), inner.geometry.get());
    inner.notebook.reorder_child(&second.page, Some(0));
    assert!(press(&terminal, ModifierType::MOD1_MASK, key::_1));
    assert_eq!(inner.current_tab().unwrap().page, second.page);
    second.shell.send_test_input("sleep 1\n");
    wait_until(|| second.shell.confirm_close());
    assert!(press(&terminal, shifted, key::W));
    assert_eq!(inner.notebook.n_pages(), 2);
    let confirmation = inner.popup.upgrade().unwrap();
    if native {
        wait_until(|| confirmation.is_mapped() && confirmation.allocated_width() > 150);
    }
    confirmation.popdown();
    wait_until(|| !second.shell.confirm_close() && inner.popup.upgrade().is_none());
    assert!(press(&terminal, shifted, key::W));
    assert_eq!(inner.notebook.n_pages(), 1);
    let released = second.shell.widget().downgrade();
    drop(second);
    wait_until(|| released.upgrade().is_none());
    drop(cached_label);
    first.shell.send_test_input("exit\n");
    wait_until(|| !terminal.is_visible());
    assert!(!terminal.has_running_sessions());

    // The next tab inherits the last preview without retaining the old PTY.
    terminal.show();
    let third = inner.current_tab().unwrap();
    wait_until(|| third.shell.ready() && inner.opening_since.get().is_none());
    assert_eq!(third.shell.font().family(), appearance.font().family());
    assert_eq!(third.shell.font().size(), 16 * pango::SCALE);
    settings::edit(inner);
    let reset_popup = inner.popup.upgrade().unwrap();
    let body = reset_popup.child().unwrap().downcast::<gtk::Box>().unwrap();
    let header = body.children()[0].clone().downcast::<gtk::Box>().unwrap();
    let reset = header
        .children()
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Button>().ok())
        .unwrap();
    reset.emit_clicked();
    assert_eq!(*inner.appearance.borrow(), Appearance::default());
    assert_eq!(inner.geometry.get(), Geometry::default());
    assert_eq!(third.shell.font().size(), 11 * pango::SCALE);
    reset_popup.popdown();
    wait_until(|| inner.popup.upgrade().is_none());
    assert_eq!(
        config::load::<Appearance>("terminal-appearance"),
        Appearance::default()
    );
    assert_eq!(config::load::<Geometry>("terminal"), Geometry::default());
    third.shell.send_test_input("exit\n");
    wait_until(|| !terminal.is_visible());
    workspaces::exercise(&terminal);
    window.hide();
}
