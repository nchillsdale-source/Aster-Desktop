//! Run only with scripts/test-wayland. All configuration, cups, clipboard and
//! screenshots belong to a disposable compositor, never to the host session.
use super::*;
mod agent_center;
mod appearance;
mod assistant;
mod backups;
mod calendar;
mod canvas;
mod carousel;
mod carousel_live;
mod carousel_panel;
mod desktop_actions;
mod developer_tools;
mod devices;
mod displays;
mod frames;
mod gaming;
mod handoffs;
mod indicators;
mod layouts;
mod local_mcp;
mod lock_screen;
mod model_monitor;
mod overview;
mod pacing;
mod palette;
mod panel;
mod portals;
mod presenting;
mod project_tour;
mod projects;
mod reopen;
mod reports;
mod session_handoff;
mod settings;
mod startup_apps;
mod time_machine;
mod tour;
mod transfers;
mod wallpaper;
mod welcome;
mod window_tools;

const SAMPLE: &str = r#"## A small Rust iterator

Use **filter** to keep the numbers you want, then call `sum` to combine them.

```rust
fn sum_even(numbers: &[i32]) -> i32 {
    numbers.iter().filter(|n| *n % 2 == 0).sum()
}
```

### What happens here?

1. `iter()` borrows each item in the slice.
2. `filter` keeps values divisible by two.
3. The return type tells `sum` which type to produce.

> An empty slice returns zero. The input stays unchanged.

| Input | Result |
| --- | --- |
| 1, 2, 3, 4 | 6 |
| 1, 3, 5 | 0 |

- Try a slice with negative values.
- Include an empty slice in the unit tests.
"#;
use std::{env, fs::File, path::Path, time::Instant};

fn pump(ms: u64) {
    // Software composition can keep the queue continuously populated.
    // Recheck the deadline after every event so an animated background
    // cannot postpone the next simulated click or timing sample forever.
    let deadline = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < deadline {
        if gtk::events_pending() {
            gtk::main_iteration_do(false);
        } else {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

fn draw_shell(shell: &Shell) -> cairo::ImageSurface {
    // Clock and system widgets can invalidate their allocations
    // between GTK's frame callback and this offscreen capture.
    shell.window.check_resize();
    if let Some(layers) = &shell.layers {
        layers.panel.check_resize();
        layers.controls.check_resize();
    }
    let target = shell.window.child().unwrap();
    let (w, h) = (target.allocated_width(), target.allocated_height());
    let image = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    target.draw(&cr);
    // These are captures of our own GTK widgets only. Composite the three
    // surfaces at the same logical positions as the nested desktop.
    if let Some(layers) = &shell.layers {
        cr.save().unwrap();
        if !shell.taskbar().top() {
            cr.translate(0., (h - layers.panel.allocated_height()) as f64);
        }
        layers.panel.child().unwrap().draw(&cr);
        cr.restore().unwrap();
        // Wayland does not expose toplevel positions to a client. These
        // fixture images are layout checks; compositor stacking is tested
        // separately through real pointer events on the disposable seat.
        if let Some(tool) = shell.popup.borrow().as_ref().filter(|p| p.host.is_some()) {
            let layer = &tool.layer;
            cr.save().unwrap();
            cr.translate(
                ((w - layer.allocated_width()) / 2) as f64,
                ((h - layers.panel.allocated_height() - layer.allocated_height()) / 2) as f64,
            );
            layer.draw(&cr);
            cr.restore().unwrap();
        }
        if layers.controls.is_mapped() {
            shell.stage.draw(&cr);
        }
    }
    drop(cr);
    image
}

fn screenshot(shell: &Shell, name: &str) {
    pump(175);
    let image = draw_shell(shell);
    let filename = format!(
        "{}-{}.png",
        env::var("ASTER_TEST_COMPOSITOR").unwrap(),
        name
    );
    let mut file =
        File::create(Path::new(&env::var("ASTER_TEST_OUTPUT").unwrap()).join(filename)).unwrap();
    image.write_to_png(&mut file).unwrap();
}

fn tree(widget: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    let mut all = vec![widget.as_ref().clone()];
    if let Some(container) = widget.as_ref().downcast_ref::<gtk::Container>() {
        for child in container.children() {
            all.extend(tree(&child));
        }
    }
    all
}

fn all_widgets(shell: &Shell) -> Vec<gtk::Widget> {
    // Resolve controls in the active tool first, even if more than one
    // frame has the same close, titlebar and navigation labels.
    let mut all = shell
        .popup
        .borrow()
        .as_ref()
        .map(|p| tree(&p.layer))
        .unwrap_or_default();
    let existing = all
        .iter()
        .cloned()
        .collect::<std::collections::HashSet<_>>();
    all.extend(
        tree(&shell.window)
            .into_iter()
            .filter(|w| !existing.contains(w)),
    );
    if let Some(layers) = &shell.layers {
        all.extend(tree(&layers.panel));
        all.extend(
            tree(&layers.controls)
                .into_iter()
                .filter(|w| !existing.contains(w)),
        );
    }
    all
}

fn button(shell: &Shell, name: &str) -> gtk::Button {
    let buttons = all_widgets(shell)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok());
    for button in buttons {
        if button.is_mapped()
            && (button.label().as_deref() == Some(name)
                || button.widget_name() == name
                || button.tooltip_text().as_deref() == Some(name))
        {
            return button;
        }
    }
    panic!("missing button {name}");
}

fn click(shell: &Shell, name: &str) {
    button(shell, name).clicked();
    pump(65);
}

fn press(shell: &Rc<Shell>, modifiers: Mod, key: gdk::keys::Key) {
    let mut event = gdk::Event::new(gdk::EventType::KeyPress)
        .downcast::<gdk::EventKey>()
        .unwrap();
    event.as_mut().keyval = *key;
    event.as_mut().state = modifiers.bits();
    assert!(
        shell.key(&shell.focus_host(), &event),
        "shortcut {key:?} not handled"
    );
    pump(65);
}

/// Direct events only to the private GTK window. Exercise the same
/// focused-widget dispatch that GTK uses for keyboard navigation.
fn send_key(shell: &Shell, key: gdk::keys::Key) {
    use glib::translate::ToGlibPtr;
    let mut event = gdk::Event::new(gdk::EventType::KeyPress)
        .downcast::<gdk::EventKey>()
        .unwrap();
    event.as_mut().window = shell.focus_host().window().unwrap().to_glib_full();
    event.set_device(
        shell
            .controls()
            .display()
            .default_seat()
            .unwrap()
            .keyboard()
            .as_ref(),
    );
    event.as_mut().keyval = *key;
    // GTK's native range bindings translate the physical key before
    // dispatch. Use the disposable compositor's own XKB map.
    event.as_mut().hardware_keycode = gdk::Keymap::for_display(&shell.controls().display())
        .unwrap()
        .entries_for_keyval(*key)[0]
        .keycode() as u16;
    assert!(shell.focus_host().propagate_key_event(&event), "{key:?}");
    pump(90);
}

fn opened(shell: &Shell) -> Option<Page> {
    shell.popup.borrow().as_ref().map(|p| p.page)
}

/// Each GTK test runs in a fresh process. Select a separate profile as
/// well, since several tests can share the same disposable compositor.
fn private_shell(profile: &str) -> Rc<Shell> {
    private_shell_at(profile, 1280, 800)
}

fn private_shell_at(profile: &str, width: i32, height: i32) -> Rc<Shell> {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    env::set_var("XDG_CONFIG_HOME", format!("/case/fixture/{profile}"));
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    gtk::init().unwrap();
    crate::install_styles();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(width, height);
    let shell = Shell::build(&window, nested);
    assert_eq!(shell.nested, nested);
    window.show_all();
    pump(300);
    shell
}

fn until(why: &str, mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(6);
    while !ready() {
        assert!(Instant::now() < end, "Timed out waiting for {why}");
        pump(12);
    }
}

fn named(shell: &Shell, name: &str) -> Option<gtk::Widget> {
    all_widgets(shell)
        .into_iter()
        .find(|w| w.is_mapped() && w.widget_name() == name)
}

/// Inspect only the Activity pane. Recent task labels in the sidebar
/// must never be mistaken for journal entries or an approval source.
fn activity_labels(shell: &Shell) -> Vec<String> {
    let rows = named(shell, "activity-rows").unwrap();
    tree(&rows)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect()
}

fn text_buffer(shell: &Shell, name: &str) -> gtk::TextBuffer {
    named(shell, name)
        .unwrap_or_else(|| panic!("Missing text view {name}"))
        .downcast::<gtk::TextView>()
        .unwrap()
        .buffer()
        .unwrap()
}

fn text_content(shell: &Shell, name: &str) -> String {
    let buffer = text_buffer(shell, name);
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), true)
        .unwrap()
        .to_string()
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn integrated_shell() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let export = env::var("ASTER_EXPORT_TOUR").as_deref() == Ok("1");
    if export {
        tour::prepare();
    }
    gtk::init().unwrap();
    crate::install_styles();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    if export {
        window.set_default_size(1600, 1000);
    } else {
        window.set_default_size(1280, 800);
    }
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let shell = Shell::build(&window, nested);
    assert_eq!(shell.nested, nested, "Layer Shell attached");
    window.show_all();
    pump(350);
    assert_eq!(
        window.window().unwrap().display().type_().name(),
        "GdkWaylandDisplay"
    );
    assert!(window.is_mapped());
    if nested {
        assert_eq!(
            (window.allocated_width(), window.allocated_height()),
            (1600, 1000)
        );
    }
    assert!(!shell.terminal.has_running_sessions());
    shell.board.refresh_for_test();
    if export {
        tour::record(&shell);
        return;
    }
    screenshot(&shell, "desktop");
    click(&shell, "Aster");
    assert_eq!(opened(&shell), Some(Page::Menu));
    screenshot(&shell, "menu");
    press(&shell, Mod::empty(), key::Escape);
    let start = all_widgets(&shell)
        .into_iter()
        .find(|w| w.widget_name() == "Aster")
        .unwrap();
    let mut event = gdk::Event::new(gdk::EventType::ButtonPress)
        .downcast::<gdk::EventButton>()
        .unwrap();
    event.as_mut().button = 3;
    assert!(start.emit_by_name::<bool>("button-press-event", &[&*event]));
    assert_eq!(opened(&shell), Some(Page::MenuSettings));
    screenshot(&shell, "settings");
    let start_settings = shell.popup.borrow().as_ref().unwrap().surface.clone();
    press(&shell, Mod::SUPER_MASK, key::a);
    assert_eq!(opened(&shell), Some(Page::Palette));
    let input = named(&shell, "palette-input").unwrap();
    assert!(input.is_focus() || input.has_focus());
    press(&shell, Mod::CONTROL_MASK, key::space);
    assert_eq!(opened(&shell), Some(Page::Quick));
    let entry = shell
        .controls()
        .focused_widget()
        .unwrap()
        .downcast::<gtk::Entry>()
        .expect("type immediately on open");
    entry.set_text("kon");
    screenshot(&shell, "quick");
    let surface = all_widgets(&shell)
        .into_iter()
        .find(|w| w.style_context().has_class("surface"))
        .unwrap();
    let (x, y) = surface
        .translate_coordinates(shell.controls(), 0, 0)
        .unwrap();
    let dx = (x * 2 + surface.allocated_width() - window.allocated_width()).abs();
    let dy = (y * 2 + surface.allocated_height() - window.allocated_height()).abs();
    assert!(
        dx < 4 && dy < 4,
        "launcher off center by ({dx},{dy}) half-pixels"
    );
    press(&shell, Mod::CONTROL_MASK, key::space);
    assert!(!shell.menu_open());
    assert!(
        start_settings.is_mapped(),
        "launcher must leave the editor open"
    );
    shell.close_page(Page::MenuSettings);
    until("Start settings closed", || !start_settings.is_mapped());
    click(&shell, "Widgets");
    screenshot(&shell, "widgets");
    click(&shell, "Create Widget");
    screenshot(&shell, "create");
    click(&shell, "Save a Reusable Template");
    click(&shell, "Add Widget");
    assert_eq!(opened(&shell), None);
    screenshot(&shell, "custom");
    let doc: serde_json::Value = crate::config::load("desktop");
    assert_eq!(doc["widgets"].as_array().unwrap().len(), 4);
    let notes = all_widgets(&shell)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    notes
        .buffer()
        .unwrap()
        .set_text("Private fixture\nAutosave me");
    pump(540);
    let saved: serde_json::Value = crate::config::load("desktop");
    assert_eq!(saved["widgets"][2]["text"], "Private fixture\nAutosave me");
    notes.buffer().unwrap().set_text("");
    click(&shell, "Clipboard History · Ctrl+Shift+V");
    screenshot(&shell, "clipboard");
    click(&shell, "Recycle Bin");
    screenshot(&shell, "trash");
    click(&shell, "Assistant");
    pump(200);
    screenshot(&shell, "assistant-offline");
    click(&shell, "Close Assistant");
    assert_eq!(opened(&shell), None);
    click(&shell, "Keyboard Shortcuts · Capture with Ctrl+Alt+K");
    screenshot(&shell, "shortcuts");
    click(&shell, "Capture Shortcuts");
    assert!(shell.capture.borrow().is_some());
    press(&shell, Mod::CONTROL_MASK | Mod::MOD1_MASK, key::k);
    assert!(shell.capture.borrow().is_none());
    press(&shell, Mod::empty(), key::F12);
    pump(250);
    assert!(shell.terminal.has_running_sessions());
    press(&shell, Mod::CONTROL_MASK | Mod::SHIFT_MASK, key::t);
    screenshot(&shell, "terminal");
    press(&shell, Mod::CONTROL_MASK, key::grave);
    assert!(!shell.terminal.is_visible());
    assert!(shell.terminal.has_running_sessions());
    window.resize(800, 560);
    pump(220);
    shell.board.refresh_for_test();
    shell.show(Page::Widgets(None));
    screenshot(&shell, "compact");
    window.close();
    pump(90);
    assert_eq!(opened(&shell), Some(Page::Quit));
    click(&shell, "Close Aster");
    assert!(!window.is_mapped());
}

mod default_apps;

mod locale;

mod accessibility;
