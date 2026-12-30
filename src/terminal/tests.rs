//! These checks require an accessible GTK display. They run in a private
//! process so the user's shell profile and actual settings are never changed.
use super::*;
use std::time::{Duration, Instant};

mod preferences;
mod workspaces;

// The optional tour drives a real PTY on a disposable Wayland display.
// Neither this hook nor the VTE input function is in the release binary.
impl Terminal {
    pub(crate) fn test_gear(&self) -> gtk::Button {
        settings_button(&self.0)
    }

    pub(crate) fn test_popover(&self) -> Option<gtk::Popover> {
        self.0.popup.upgrade()
    }

    /// Inspect PTYs directly, without writing a command into any tab.
    pub(crate) fn test_tab_directories(&self) -> Vec<Option<PathBuf>> {
        self.0
            .tabs
            .borrow()
            .iter()
            .map(|tab| tab.shell.test_directory())
            .collect()
    }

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

    /// Exercise the active drawer, including its real VTE selection, only
    /// on the scripted Wayland seat. Keep arbitrary input out of this hook.
    pub(crate) fn test_diagnostic(&self, selected: bool) {
        assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        assert_eq!(
            std::env::var("ASTER_TEST_OUTPUT").as_deref(),
            Ok("/case/results")
        );
        let tab = self.0.current_tab().unwrap();
        wait_until(|| tab.shell.ready());
        if selected {
            tab.shell.select_test_text();
        } else {
            tab.shell.send_test_input("printf 'diagnostic-%d\\n' 374\n");
            wait_until(|| tab.shell.test_text().contains("diagnostic-374"));
        }
    }
}

fn settings_button(inner: &Inner) -> gtk::Button {
    inner
        .notebook
        .action_widget(gtk::PackType::End)
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap()
        .children()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|w| {
            w.tooltip_text()
                .is_some_and(|tip| tip.starts_with("Terminal Settings"))
        })
        .unwrap()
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
            // Sample inside the VTE band regardless of which edge owns
            // the opaque tab strip.
            let color = pixel(x, top + tab.shell.widget().allocated_height() - 24);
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

/// GTK and the settings writer must run in a subprocess with a throwaway
/// home. Keep this setup identical for the drawer and standalone controls.
fn private_case(test: &str) -> bool {
    if std::env::var_os("ASTER_TERMINAL_TEST_CHILD").is_none() {
        let home = tempfile::tempdir().unwrap();
        let result = std::process::Command::new("/proc/self/exe")
            .arg("--exact")
            .arg(test)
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
        return false;
    }
    gtk::init().unwrap();
    true
}

#[test]
#[ignore = "Needs a graphical session and private /bin/sh processes"]
fn live_tabs() {
    if !private_case("terminal::tests::live_tabs") {
        return;
    }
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
    for extra in [
        ModifierType::MOD4_MASK,
        ModifierType::SUPER_MASK,
        ModifierType::MOD1_MASK,
    ] {
        for key in [key::T, key::W, key::V, key::J, key::D] {
            assert!(!press(&terminal, shifted | extra, key));
        }
    }
    assert_eq!(inner.notebook.n_pages(), 1);
    assert_eq!(inner.notebook.tab_pos(), gtk::PositionType::Bottom);
    assert!(inner.notebook.style_context().has_class("attached-top"));
    assert!(!press(&terminal, ctrl, key::d));
    assert!(!press(&terminal, ctrl, key::j));
    // A deliberate request with no selection opens an empty draft by
    // default. Granting recent-line access applies to the very next click.
    // This callback never contacts an agent or forwards text to a network.
    let draft = Rc::new(RefCell::new(None));
    terminal.on_troubleshoot(Rc::new(glib::clone!(@strong draft => move |text| {
        draft.replace(Some(text));
    })));
    assert!(press(&terminal, shifted, key::J));
    assert_eq!(draft.take().as_deref(), Some(""));
    let controls = inner.notebook.action_widget(gtk::PackType::End).unwrap();
    let troubleshoot = preferences::control(&controls, "terminal-troubleshoot")
        .downcast::<gtk::Button>()
        .unwrap();
    config::save("terminal-recent-lines", &true).unwrap();
    troubleshoot.emit_clicked();
    assert!(draft.take().is_some_and(|text| text.contains("first-57")));
    config::save("terminal-recent-lines", &false).unwrap();
    assert!(press(&terminal, shifted, key::D));
    assert_eq!(inner.notebook.tab_pos(), gtk::PositionType::Top);
    assert!(!inner.notebook.style_context().has_class("attached-top"));
    assert_eq!(config::load::<Geometry>("terminal").vertical, 50);
    assert!(press(&terminal, shifted, key::D));
    assert!(config::load::<Geometry>("terminal").attached());
    assert_eq!(inner.current_tab().unwrap().page, first.page);
    assert!(!press(&terminal, ctrl, key::c));
    assert!(!press(&terminal, ModifierType::empty(), key::Escape));
    assert!(!press(&terminal, ModifierType::empty(), key::Tab));
    assert!(!press(
        &terminal,
        ModifierType::SHIFT_MASK,
        key::ISO_Left_Tab
    ));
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
    troubleshoot.emit_clicked();
    assert!(draft.borrow().is_none());
    assert!(terminal.has_running_sessions());
    assert!(editor.is_focus());
    let hidden_close = first
        .label
        .children()
        .last()
        .unwrap()
        .clone()
        .downcast::<gtk::Button>()
        .unwrap();
    hidden_close.emit_clicked();
    settings_button(inner).emit_clicked();
    assert_eq!(inner.notebook.n_pages(), 2);
    assert!(inner.popup.upgrade().is_none());
    assert!(!press(&terminal, shifted, key::T));
    terminal.show();
    wait_until(|| inner.opening_since.get().is_none());
    first
        .shell
        .send_test_input("echo resumed-$((sample * 3))\n");
    wait_until(|| first.shell.test_text().contains("resumed-162"));
    editor.grab_focus();
    assert!(!press(&terminal, shifted, key::T));
    assert!(!press(&terminal, shifted, key::comma));
    first.shell.widget().grab_focus();

    let button = settings_button(inner);
    assert!(press(&terminal, shifted, key::less));
    assert!(!press(&terminal, shifted, key::comma));
    let layout = inner.popup.upgrade().unwrap();
    let (x, y) = button.translate_coordinates(&host, 0, 0).unwrap();
    let anchor = layout.pointing_to().unwrap();
    assert_eq!(anchor.x(), x + button.allocated_width() / 2);
    assert_eq!(anchor.y(), y);
    assert_eq!(anchor.height(), button.allocated_height());
    let body = preferences::control(layout.upcast_ref(), "terminal-settings-form")
        .downcast::<gtk::Box>()
        .unwrap();
    let controls = body
        .children()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Box>().ok())
        .flat_map(|row| row.children())
        .collect::<Vec<_>>();
    let picker = controls
        .iter()
        .find_map(|w| w.downcast_ref::<gtk::MenuButton>())
        .unwrap();
    let sliders = controls
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::Scale>())
        .collect::<Vec<_>>();
    assert_eq!(sliders.len(), 6);
    for control in controls
        .iter()
        .filter(|w| w.is::<gtk::MenuButton>() || w.is::<gtk::Scale>())
    {
        let accessible = control.accessible().unwrap();
        assert!(accessible.name().is_some_and(|text|!text.is_empty()) ||
            accessible.ref_relation_set().is_some_and(|relations|relations.contains(gtk::atk::RelationType::LabelledBy)),
            "missing accessible label for {}", control.widget_name());
    }
    assert_eq!(picker.tooltip_text().as_deref(), Some("Monospace"));
    assert_eq!(sliders[0].widget_name(), "terminal-font-size");
    assert_eq!(sliders[1].widget_name(), "terminal-opacity");
    check_appearance(inner, 100);
    let family = preferences::choose_font(picker);
    assert!(
        layout.is_mapped(),
        "font selection leaves the terminal gear open"
    );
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
        assert_eq!(
            layout.pointing_to(),
            Some(anchor),
            "sliders moved the anchor"
        );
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
    assert_eq!(restored.0.notebook.tab_pos(), gtk::PositionType::Top);
    preferences::preview_live_tabs(&terminal);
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

    // A foreground job can finish and exit its shell with the question
    // still open. The surviving tab must immediately be usable again.
    assert!(press(&terminal, shifted, key::T));
    let exiting = inner.current_tab().unwrap();
    wait_until(|| exiting.shell.ready());
    exiting.shell.send_test_input("sleep 0.5; exit\n");
    wait_until(|| exiting.shell.confirm_close());
    assert!(press(&terminal, shifted, key::W));
    assert!(inner.popup.upgrade().is_some());
    wait_until(|| inner.notebook.n_pages() == 1);
    assert!(inner.popup.upgrade().is_none());
    assert_eq!(inner.current_tab().unwrap().page, first.page);
    assert!(first.shell.widget().is_focus());
    first.shell.send_test_input("exit\n");
    wait_until(|| !terminal.is_visible());
    assert!(!terminal.has_running_sessions());

    // The next tab inherits the last preview without retaining the old PTY.
    terminal.show();
    let third = inner.current_tab().unwrap();
    wait_until(|| third.shell.ready() && inner.opening_since.get().is_none());
    assert_eq!(third.shell.font().family(), appearance.font().family());
    assert_eq!(third.shell.font().size(), 16 * pango::SCALE);
    let button = settings_button(inner);
    button.clicked();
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
