pub(in crate::portals) fn guest() -> bool {
    use std::env;
    env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic")
        && env::var("HOME").as_deref() == Ok("/case/fixture/home")
        && env::var("WAYLAND_DISPLAY").as_deref() == Ok("/run/user/1000/wayland-1")
        && env::var_os("WAYLAND_SOCKET").is_none()
        && std::fs::read_to_string("/proc/sys/kernel/hostname")
            .is_ok_and(|s| s.trim() == "aster-lab")
}

use super::*;
use gtk::prelude::*;

fn pump(ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        if gtk::events_pending() {
            gtk::main_iteration_do(false);
        } else {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

#[test]
fn thumbnails_reject_displays_before_opening_a_connection() {
    let stop = AtomicBool::new(true);
    for id in ["", "display:12:DP-1", "window:", "Window:test", "output:1"] {
        assert!(matches!(thumbnail(id, &stop), Err(UNAVAILABLE)));
    }
    assert!(matches!(thumbnail("window:one", &stop), Err(CANCELLED)));
}

#[test]
fn cancelled_before_discovery() {
    let stop = AtomicBool::new(true);
    assert_eq!(sources(&stop).unwrap_err(), CANCELLED);
    assert!(matches!(
        open("display:12:DP-1", true, &stop),
        Err(CANCELLED)
    ));
}

fn verify(frame: &Frame, swapped: bool) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    assert!(w >= 300 && h >= 200);
    assert_eq!(frame.rgba.len(), w * h * 4);
    let sample = |row| frame.rgba.as_chunks::<4>().0[row * w + w / 3];
    let red = |[r, g, b, a]: [u8; 4]| r > 200 && g < 45 && b < 45 && a == 255;
    let blue = |[r, g, b, a]: [u8; 4]| r < 45 && g < 45 && b > 200 && a == 255;
    let (top, bottom) = (sample(h / 4), sample(h * 3 / 4));
    assert!(
        if swapped {
            blue(top) && red(bottom)
        } else {
            red(top) && blue(bottom)
        },
        "unexpected orientation or channels at {w} × {h}: {top:?} and {bottom:?}"
    );
    let right = |row| frame.rgba.as_chunks::<4>().0[row * w + w * 2 / 3];
    assert_eq!(right(h / 4), [0, 255, 0, 255]);
    assert_eq!(right(h * 3 / 4), [255, 255, 0, 255]);
}

/// Test the actual file reader without opening a real screen or display.
pub(in crate::portals) fn sample_region(frame: Frame, region: Region) -> Result<Frame> {
    use std::os::unix::fs::FileExt;
    let file = tempfile::tempfile().unwrap();
    file.write_all_at(&frame.rgba, 0).unwrap();
    buffer::Reader::new(file, (frame.width, frame.height)).read(
        Transform::Normal,
        Some(region),
        Vec::new(),
        &AtomicBool::new(false),
        false,
    )
}

// Compare packed rows with the same patch on the fully oriented image.
fn verify_region(id: &str, reference: &Frame, cancel: &AtomicBool) {
    let mut stream = open(id, false, cancel).unwrap();
    let size = (reference.width, reference.height);
    let (x, y) = (size.0 / 2 - 3, size.1 / 2 - 2);
    let region = ((x, y, 7, 5), size);
    let image = stream.next_reuse(cancel, Vec::new(), Some(region)).unwrap();
    assert!(!stream.unchanged());
    assert_eq!((image.width, image.height, image.rgba.len()), (7, 5, 140));
    for row in 0..5 {
        let start = (4 * row * image.width) as usize;
        let expected = (4 * ((y + row) * reference.width + x)) as usize;
        assert_eq!(
            &image.rgba[start..start + 28],
            &reference.rgba[expected..expected + 28]
        );
    }
}

const TARGET: &str = "Aster capture test target";

fn sample() -> (
    gtk::Window,
    gtk::DrawingArea,
    std::rc::Rc<std::cell::Cell<bool>>,
) {
    assert!(guest());
    gtk::init().unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(TARGET);
    window.set_default_size(640, 420);
    let area = gtk::DrawingArea::new();
    let change = std::rc::Rc::new(std::cell::Cell::new(false));
    area.connect_draw(glib::clone!(@strong change => move |area, cr| {
        let width = f64::from(area.allocated_width());
        let height = f64::from(area.allocated_height()) / 2.;
        for index in 0..2 {
            if change.get() == (index != 0) {
                cr.set_source_rgb(1., 0., 0.);
            } else {
                cr.set_source_rgb(0., 0., 1.);
            }
            cr.rectangle(0., height * f64::from(index), width, height);
            cr.fill().unwrap();
            cr.set_source_rgb(f64::from(index), 1., 0.);
            cr.rectangle(width / 2., height * f64::from(index), width / 2., height);
            cr.fill().unwrap();
        }
        glib::Propagation::Stop
    }));
    window.add(&area);
    window.fullscreen();
    window.show_all();
    window.present();
    pump(650);
    (window, area, change)
}

/// Only the offline guest can exercise the capture APIs, using its own
/// full-screen four-color target. No pixels are saved or sent anywhere.
#[test]
#[ignore = "private Aster test guest with a compositor-owned Wayland seat"]
fn capture_native_sources() {
    let (window, area, change) = sample();
    let cancel = AtomicBool::new(false);
    let choices = sources(&cancel).unwrap();
    let display = choices.iter().find(|s| !s.window).expect("no output");
    let target = choices
        .iter()
        .find(|s| s.window && s.title.starts_with(TARGET))
        .expect("missing test target");
    assert!(matches!(
        open("window:expired", false, &cancel),
        Err(MISSING)
    ));
    let mut desktop = open(&display.id, false, &cancel).unwrap();
    let first = desktop.next(&cancel).unwrap();
    verify(&first, false);
    assert_eq!((first.width, first.height), (1600, 1000));
    verify_region(&display.id, &first, &cancel);
    verify_region(&target.id, &first, &cancel);
    let began = Instant::now();
    let spare = desktop.next_reuse(&cancel, first.rgba, None).unwrap();
    assert!(began.elapsed() < Duration::from_secs(1));
    verify(&spare, false);
    let mut stream = open(&target.id, true, &cancel).unwrap();
    verify(&stream.next(&cancel).unwrap(), false);
    change.set(true);
    area.queue_draw();
    pump(300);
    // If the static screen did not respond immediately, it still owns
    // one pending frame. Wait for the newly drawn image.
    let mut storage = spare.rgba;
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        let frame = desktop.next_reuse(&cancel, storage, None).unwrap();
        if !desktop.unchanged() && frame.rgba[4 * (frame.width as usize * 250 + 400) + 2] > 200 {
            verify(&frame, true);
            break;
        }
        assert!(Instant::now() < until, "capture did not update");
        storage = frame.rgba;
    }
    verify(&stream.next(&cancel).unwrap(), true);
    window.close();
    pump(400);
    assert!(stream.next(&cancel).is_err());
    assert!(matches!(open(&target.id, false, &cancel), Err(MISSING)));
    cancel.store(true, Ordering::Release);
    assert!(matches!(desktop.next(&cancel), Err(CANCELLED)));
}

/// A separate guest run checks the correspondence between the client
/// rotation matrix and Aster's compositor rather than only its dimensions.
#[test]
#[ignore = "disposable Aster test guest with one Virtual-1 output"]
fn capture_native_rotation() {
    use std::process::Command;
    assert!(guest());
    let cancel = AtomicBool::new(false);
    let choices = sources(&cancel).unwrap();
    let mut displays = choices.iter().filter(|s| !s.window);
    let display = displays.next().unwrap();
    assert!(displays.next().is_none() && display.id.ends_with(":Virtual-1"));
    gtk::init().unwrap();

    fn transform(value: &str) -> bool {
        assert!(guest());
        Command::new("/usr/bin/wlr-randr")
            .args(["--output", "Virtual-1", "--transform", value])
            .status()
            .is_ok_and(|s| s.success())
    }
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = transform("normal");
        }
    }
    let _restore = Restore;
    for (value, dimensions) in [
        ("90", (1000, 1600)),
        ("270", (1000, 1600)),
        ("180", (1600, 1000)),
        ("flipped", (1600, 1000)),
        ("flipped-90", (1000, 1600)),
        ("flipped-180", (1600, 1000)),
        ("flipped-270", (1000, 1600)),
    ] {
        println!("Checking Virtual-1 transform {value}");
        assert!(transform(value), "Failed to apply {value}");
        pump(300);
        // Some clients keep their old surface dimensions until fullscreen
        // is re-entered. Paint a fresh target at the new desktop size.
        let (window, area, _) = sample();
        let size = (
            area.allocated_width() as u32,
            area.allocated_height() as u32,
        );
        println!("Target window occupies {size:?}");
        let mut stream = open(&display.id, false, &cancel).unwrap();
        let frame = stream.next(&cancel).unwrap();
        assert_eq!((frame.width, frame.height), dimensions);
        assert_eq!(size, dimensions);
        verify(&frame, false);
        verify_region(&display.id, &frame, &cancel);
        window.close();
        pump(150);
    }
}

/// A silent compositor must not prevent lock or Stop from cancelling
/// capture. This test uses an anonymous socket pair with no display access.
#[test]
fn capture_stall_cancel_and_disconnect() {
    use std::os::unix::net::UnixStream;
    let (client, other) = UnixStream::pair().unwrap();
    let connection = Connection::from_socket(client).unwrap();
    let mut wire = Wire {
        queue: connection.new_event_queue(),
        model: Model::default(),
    };
    let cancel = AtomicBool::new(false);
    connection.display().sync(&wire.queue.handle(), ());
    let wait = |wire: &mut Wire, ms| {
        wire.wait(&cancel, Instant::now() + Duration::from_millis(ms), |m| {
            m.sync_done
        })
    };
    assert_eq!(wait(&mut wire, 30), Ok(false));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(40));
            cancel.store(true, Ordering::Release);
        });
        let start = Instant::now();
        assert_eq!(wait(&mut wire, 2000), Err(CANCELLED));
        assert!(start.elapsed() < Duration::from_secs(1));
    });
    cancel.store(false, Ordering::Release);
    drop(other);
    assert_eq!(wait(&mut wire, 2000), Err(LOST));
}

/// Compare the same pointer over an opaque patch in the output and the
/// isolated window. A hardware cursor and a software cursor must behave alike.
#[test]
#[ignore = "disposable Aster test guest with a virtual pointer"]
fn capture_native_pointer() {
    use gdk_pixbuf::{Colorspace, Pixbuf};
    use std::os::unix::fs::FileTypeExt;
    assert!(guest());
    let pipe = std::env::var("ASTER_TEST_PULSE").unwrap();
    assert_eq!(pipe, "/case/fixture/runtime/shift");
    assert!(std::fs::symlink_metadata(&pipe)
        .unwrap()
        .file_type()
        .is_fifo());
    let (window, area, _) = sample();
    let cursor = Pixbuf::new(Colorspace::Rgb, true, 8, 24, 24).unwrap();
    cursor.fill(0xff00ffff);
    let marker = gdk::Cursor::from_pixbuf(&area.display(), &cursor, 0, 0);
    area.window().unwrap().set_cursor(Some(&marker));
    std::fs::write("/case/fixture/runtime/aster-window-point", "334 401").unwrap();
    std::fs::write(pipe, b":").unwrap();
    pump(450);
    let cancel = AtomicBool::new(false);
    let choices = sources(&cancel).unwrap();
    let display = choices.iter().find(|s| !s.window).unwrap();
    let target = choices
        .iter()
        .find(|s| s.window && s.title.starts_with(TARGET))
        .unwrap();
    let mut mismatches = Vec::new();
    for source in [display, target] {
        let kind = if source.window { "window" } else { "display" };
        for cursor in [false, true, false] {
            let mut stream = open(&source.id, cursor, &cancel).unwrap();
            let frame = stream.next(&cancel).unwrap();
            let (width, height) = (frame.width as usize, frame.height as usize);
            assert_eq!((width, height), (1600, 1000));
            let pixels = frame.rgba.as_chunks::<4>().0;
            let magenta = pixels
                .iter()
                .filter(|&&[r, g, b, _]| r > 200 && g < 45 && b > 200)
                .count();
            let sample = pixels[410 * width + 345];
            println!("{kind} pointer={cursor} magenta={magenta} sample={sample:?}");
            if cursor && (magenta < 320 || sample != [255, 0, 255, 255])
                || !cursor && (magenta != 0 || sample != [255, 0, 0, 255])
            {
                mismatches.push((kind, cursor, magenta, sample));
            }
        }
    }
    window.close();
    pump(200);
    assert!(
        mismatches.is_empty(),
        "incorrect pointer visibility: {mismatches:?}"
    );
}
