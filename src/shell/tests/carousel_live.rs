//! Content, identity and cleanup on a private compositor. Never capture
//! the host session. The harness creates disposable windows in this guest.
use super::*;
use crate::{effects, portals};

#[test]
#[ignore = "requires the isolated Aster capture seat"]
fn carousel_live_content() {
    portals::enable_guest_capture();
    let shell = private_shell("carousel-live");
    let windows = shell.taskbar().windows();
    assert!(portals::previews::ticket().is_some());
    let change = Rc::new(Cell::new(false));
    let create = |blue: bool| {
        let client = gtk::Window::new(gtk::WindowType::Toplevel);
        client.set_title("Same title");
        client.set_default_size(522, 319);
        let canvas = gtk::DrawingArea::new();
        canvas.connect_draw(glib::clone!(@strong change => move |_,cr| {
            if blue && change.get() {
                cr.set_source_rgb(0., 1., 0.);
            } else if blue {
                cr.set_source_rgb(0., 0., 1.);
            } else {
                cr.set_source_rgb(1., 0., 0.);
            }
            cr.paint().unwrap();
            glib::Propagation::Stop
        }));
        let previous = windows.active_id();
        client.add(&canvas);
        client.show_all();
        until("new client focused", || {
            windows.active_id() != previous && client.is_active()
        });
        (client, canvas, windows.active_id().unwrap())
    };
    let (first, canvas, left) = create(true);
    let (second, _, right) = create(false);
    assert_ne!(left, right);
    assert_ne!(windows.preview_source(left), windows.preview_source(right));
    shell.fixture_carousel();
    let show = || {
        shell.cycle_window(false);
        shell.fixture_hold_carousel();
        until("composited ring", || shell.fixture_carousel_frame());
    };
    let sample = |id| shell.fixture_carousel_pixels(id).map(|(_, rgb)| rgb);
    let previews = |on| {
        assert!(effects::save_all(
            effects::preferences(),
            effects::switching(),
            effects::Switcher {
                carousel: true,
                live_previews: on
            },
        ));
        shell.refresh_carousel();
    };
    show();
    until("same-name windows show distinct compositor pixels", || {
        sample(left) == Some(0x0000ff) && sample(right) == Some(0xff0000)
    });
    let displayed = |channel: usize| {
        shell.fixture_carousel_center().is_some_and(|rgb| {
            rgb.iter().enumerate().all(|(i, &component)| {
                if i == channel {
                    component > 220
                } else {
                    component < 20
                }
            })
        })
    };
    until("blue source reached the GPU", || displayed(2));
    // Revealing the panel directly under a pointer can fire a hover.
    // It must neither revoke this turn nor start a second set of streams.
    let ticket = portals::previews::ticket().unwrap();
    assert!(portals::previews::build(ticket, windows, &[left], 1200).is_none());
    portals::previews::stop_hover();
    assert!(shell.fixture_carousel_widget().is_some());
    let original = shell.fixture_carousel_pixels(left).unwrap().0;
    change.set(true);
    canvas.queue_draw();
    until("client changed under the overlay", || {
        sample(left) == Some(0x00ff00)
    });
    until("GPU texture refreshed in place", || displayed(1));
    assert_ne!(original, shell.fixture_carousel_pixels(left).unwrap().0);
    assert_eq!(sample(right), Some(0xff0000));

    // Changing direction must not attach a thumbnail to a different ID.
    shell.cycle_window(true);
    shell.fixture_hold_carousel();
    until("reverse turn", || {
        shell.fixture_carousel_frame() && displayed(0)
    });
    assert_eq!(
        (sample(left), sample(right)),
        (Some(0x00ff00), Some(0xff0000))
    );
    let size = || (first.allocated_width(), first.allocated_height());
    let initial = size();
    eprintln!(
        "source before resize {initial:?}, maximized={}",
        first.is_maximized()
    );
    if first.is_maximized() {
        first.unmaximize();
    } else {
        first.maximize();
    }
    until("client resized under the overlay", || size() != initial);
    eprintln!("source after resize {:?}", size());
    change.set(false);
    canvas.queue_draw();
    until("same ID recovered after resize", || {
        sample(left) == Some(0x0000ff)
    });

    windows.minimize(left);
    until("minimized content discarded", || {
        windows.preview_source(left).is_none() && sample(left).is_none()
    });
    assert_eq!(sample(right), Some(0xff0000));
    previews(false);
    pump(150);
    assert!(shell.fixture_carousel_widget().is_some());
    assert!(sample(right).is_none());
    previews(true);
    until("preview re-enabled", || sample(right) == Some(0xff0000));
    assert_eq!(sample(left), None);
    // The same revocation path is used for lock, capture and sign-out.
    portals::stop();
    shell.fixture_carousel_empty();
    pump(130);
    shell.fixture_carousel_empty();

    show();
    shell.dismiss_carousel();
    pump(150);
    shell.fixture_carousel_empty();
    show();
    until("selected client available", || sample(right).is_some());
    second.close();
    until("closed client removed", || sample(right).is_none());
    shell.dismiss_carousel();
    shell.fixture_carousel_empty();
    first.close();
    shell.window.close();
}
