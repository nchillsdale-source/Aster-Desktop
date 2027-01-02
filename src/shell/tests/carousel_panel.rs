//! Real compositor stacking and input in the private test seat. Client
//! focus and panel buttons must keep working over the full-screen scene.
use super::*;
use crate::panel::Adjustment;
use std::fs;

#[test]
#[ignore = "scripts/test-wayland --nested carousel_desktop_input"]
fn carousel_desktop_input() {
    if env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic")
        || env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() != Ok("1")
    {
        return;
    }
    let shell = private_shell("carousel-seat");
    let pulse = env::var("ASTER_TEST_PULSE").unwrap();
    let input = |steps: &str| {
        for step in steps.bytes() {
            fs::write(&pulse, [step]).unwrap();
            pump(64);
        }
    };
    let panel = shell.taskbar();
    let windows = panel.windows();
    assert!(
        windows.manages_projects(),
        "the test compositor needs the private task connection"
    );
    let escape_count = Rc::new(Cell::new(0));
    let typed = Rc::new(Cell::new(0));
    let mut clients = Vec::new();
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
        client.set_default_size(340, 250);
        client.set_title(name);
        client.add(&gtk::Entry::new());
        client.connect_key_press_event(
            glib::clone!(@strong escape_count,@strong typed=>move |_,event|{
                match event.keyval().to_lower() {
                    key::Escape => escape_count.set(escape_count.get()+1),
                    key::z|key::x|key::q|key::w=>typed.set(typed.get()+1),
                    _=>{}
                }
                glib::Propagation::Proceed
            }),
        );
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
    // Enter the private output before opening the overlay. Otherwise the
    // first move into a nested compositor is only a seat-enter event.
    input("0");
    shell.fixture_carousel();
    let show = || {
        let previous = windows.active_id().unwrap();
        shell.cycle_window(false);
        until("selected window and desktop layer", || {
            windows.active_id().is_some_and(|id| id != previous)
                && shell.fixture_carousel_widget().is_some()
        });
        shell.fixture_carousel_art();
        until("desktop frame", || shell.fixture_carousel_frame());
        pump(55);
        assert!(clients.iter().any(|w| w.is_active()));
        assert!(shell.carousel_on_panel());
    };
    // Escape closes just the visual on a client-focused seat. A second
    // Escape must reach that application after the switcher has closed.
    show();
    input("e");
    until("Escape dismisses the desktop layer", || {
        shell.fixture_carousel_widget().is_none()
    });
    assert_eq!(escape_count.get(), 0);
    input("e");
    until("next Escape reaches the client", || escape_count.get() == 1);
    show();
    input("q");
    until("ordinary typing reaches the chosen app", || {
        typed.get() == 4
    });
    assert!(shell.fixture_carousel_widget().is_none());
    // Locate Start using its actual panel allocation. Let the compositor
    // decide which surface receives the click, for both panel styles.
    for dock in [false, true] {
        if dock {
            panel.adjust(Adjustment::CenteredDock);
            panel.adjust(Adjustment::Top);
            panel.adjust(Adjustment::AutoHide);
            input("0");
            pump(730);
        }
        show();
        let layer = &shell.layers.as_ref().unwrap().panel;
        let start = tree(layer)
            .into_iter()
            .find(|w| w.is_mapped() && w.style_context().has_class("start"))
            .unwrap();
        let (x, mut y) = start
            .translate_coordinates(
                layer,
                start.allocated_width() / 2,
                start.allocated_height() / 2,
            )
            .unwrap();
        if !panel.top() {
            y += shell.window.allocated_height() - layer.allocated_height();
        }
        eprintln!("Start at {x},{y} (Dock {dock})");
        fs::write(
            "/case/fixture/runtime/aster-window-point",
            format!("{x} {y}"),
        )
        .unwrap();
        input(":bu");
        until("Start above the carousel", || {
            opened(&shell) == Some(Page::Menu)
        });
        assert!(shell.fixture_carousel_widget().is_none());
        shell.close();
        pump(150);
        clients.last().unwrap().present();
        until("client focused again", || windows.active_id().is_some());
    }
    for client in clients {
        client.close();
    }
    shell.window.close();
}
