use super::{
    super::{
        hardware::{Gpu, Hardware, Temperature},
        readings::Capacity,
    },
    model::{Frame, History},
    *,
};
use std::time::{Duration, Instant, SystemTime};

fn frame(second: u64, cpu: Option<u8>) -> Frame {
    Frame {
        at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + second),
        epoch: 0,
        cpu,
        ram: Capacity::new(16 << 30, 5 << 30),
        sensors: None,
    }
}

fn gpu(slot: &str, usage: u8) -> Gpu {
    Gpu {
        slot: slot.into(),
        name: "Identical card".into(),
        busy: Some(usage),
        vram: Capacity::new(100, 100 - u64::from(usage)),
        temp: Some(Temperature {
            degrees: 50,
            sensor: "GPU",
        }),
    }
}

fn sensors(second: u64, gpus: Vec<Gpu>, cpu: i16) -> Frame {
    Frame {
        sensors: Some(Hardware {
            cpu_temp: Some(Temperature {
                degrees: cpu,
                sensor: "Tctl",
            }),
            gpus,
        }),
        ..frame(second, Some(25))
    }
}

#[test]
fn whole_millisecond_timeouts_reach_the_sensor_deadline_on_the_third_tick() {
    let mut elapsed = Duration::ZERO;
    for work in [160_300, 210, 1_750].map(Duration::from_micros) {
        let delay = record::poll_delay(work);
        let timeout = Duration::from_millis(delay.as_millis() as u64);
        assert!(work + timeout >= model::STEP);
        assert!(work + timeout < model::STEP + Duration::from_millis(1));
        elapsed += work + timeout;
    }
    assert!(elapsed >= model::SENSOR_STEP);
    assert_eq!(
        record::poll_delay(model::STEP * 2),
        Duration::from_millis(100)
    );
}

#[test]
fn cpu_only_ticks_expire_sensors_after_suspend_or_reopening() {
    let mut history = History::default();
    history.push(sensors(0, vec![gpu("a", 14)], 24));
    history.push(frame(4, Some(33)));
    assert!(history.window(60).series(Metric::Gpu, "a", None).latest);

    // A suspend can advance the wall clock without advancing the
    // monotonic clock enough for the next hardware query.
    history.push(frame(45, Some(35)));
    let window = history.window(60);
    let stale_gpu = window.series(Metric::Gpu, "a", None);
    assert!(!stale_gpu.latest);
    assert_eq!(stale_gpu.points.len(), 1);
    assert!(!window.series(Metric::CpuTemp, "", Some("Tctl")).latest);
    assert!(window.series(Metric::Cpu, "", None).latest);

    history.push(sensors(47, vec![gpu("a", 38)], 33));
    let gpu = history.window(60).series(Metric::Gpu, "a", None);
    assert!(gpu.latest && !gpu.points[1].continuous);
    history.push(Frame {
        epoch: 1,
        ..frame(49, Some(31))
    });
    assert!(!history.window(60).series(Metric::Gpu, "a", None).latest);
}

#[test]
fn bounded_history_uses_elapsed_time_at_every_zoom_level() {
    let mut history = History::default();
    for tick in 0..=2200 {
        history.push(frame(tick * 2, Some(12)));
    }
    for seconds in RANGES {
        let window = history.window(seconds);
        assert_eq!(window.len() as u64, seconds / 2 + 1);
        let points = window.series(Metric::Cpu, "", None).points;
        assert_eq!(points.first().unwrap().x, 0.);
        assert_eq!(points.last().unwrap().x, 1.);
    }
    // Opening and closing quickly can't exceed the hard sample cap.
    for tick in 0..2200 {
        history.push(frame(4500 + tick, Some(55)));
    }
    assert_eq!(history.window(3600).len(), 1801);
    history.push(frame(12_000, None));
    assert_eq!(history.window(3600).len(), 1, "discard time before suspend");
    history.push(frame(1, Some(44)));
    assert_eq!(
        history.window(3600).len(),
        1,
        "discard future samples after a clock correction"
    );
}

#[test]
fn no_lines_across_pauses_missing_values_or_stalls() {
    let mut history = History::default();
    for (second, value) in [
        (0, Some(35)),
        (2, Some(0)),
        (4, None),
        (6, Some(80)),
        (45, Some(40)),
    ] {
        history.push(frame(second, value));
    }
    history.push(Frame {
        epoch: 1,
        ..frame(47, Some(55))
    });
    history.push(frame(49, None));
    let window = history.window(60);
    let series = window.series(Metric::Cpu, "", None);
    assert!(!series.latest);
    assert_eq!(
        series
            .points
            .iter()
            .map(|p| p.continuous)
            .collect::<Vec<_>>(),
        [false, true, false, false, false]
    );
    assert_eq!(series.points[1].value.number, 0.);
    assert_eq!(series.closest(0.), Some(0));
    assert_eq!(series.closest(1.), Some(4));
    assert_eq!(series.closest(0.90), Some(3));
    let ram = window.series(Metric::Ram, "", None);
    assert_eq!(ram.points[0].value.used, Some(11 << 30));
    assert_eq!(ram.points[0].value.number, 68.75);
}

#[test]
fn track_each_graphics_card_through_reordering_and_disconnect() {
    let mut history = History::default();
    history.push(sensors(0, vec![gpu("a", 14), gpu("b", 69)], 24));
    history.push(frame(2, Some(18)));
    history.push(frame(4, Some(7)));
    history.push(sensors(6, vec![gpu("b", 88), gpu("a", 38)], 45));
    history.push(sensors(12, vec![gpu("a", 6)], 64));
    let window = history.window(60);
    assert_eq!(window.devices().len(), 2);
    let a = window.series(Metric::Gpu, "a", None);
    assert_eq!(a.points[1].value.number, 38.);
    assert!(a.latest && a.points[1].continuous);
    let b = window.series(Metric::Vram, "b", None);
    assert_eq!(b.points[0].value.used, Some(69));
    assert_eq!(b.points[1].value.used, Some(88));
    assert!(!b.latest);
    let missing = window.series(Metric::GpuTemp, "missing", None);
    assert!(missing.points.is_empty());
    assert!(missing.closest(0.).is_none());
}

#[test]
fn temperatures_use_the_selected_sensor_and_fit_the_axis() {
    let mut history = History::default();
    history.push(sensors(0, Vec::new(), -12));
    history.push(sensors(6, Vec::new(), 109));
    let window = history.window(60);
    assert_eq!(window.cpu_sensor(), Some("Tctl"));
    let series = window.series(Metric::CpuTemp, "", window.cpu_sensor());
    assert_eq!(series.bounds(), (-20., 110.));
    assert!(window
        .series(Metric::CpuTemp, "", Some("Die"))
        .points
        .is_empty());
}

fn find(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    widget
        .downcast_ref::<gtk::Container>()?
        .children()
        .iter()
        .find_map(|child| find(child, name))
}

fn wait(check: impl Fn() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "history did not update"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
#[ignore = "scripts/test-wayland resource_history"]
fn resource_history() {
    check_history(false);
}

#[test]
#[ignore = "scripts/test-wayland resource_history_spanish"]
fn resource_history_spanish() {
    check_history(true);
}

fn check_history(spanish: bool) {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    if spanish {
        std::env::set_var("XDG_CONFIG_HOME", "/case/fixture/history-es");
        crate::config::save("language", &serde_json::json!({"language": "spanish"})).unwrap();
        crate::config::save(
            "accessibility",
            &serde_json::json!({"size": "larger","contrast":true}),
        )
        .unwrap();
        crate::locale::initialize();
        assert_eq!(tr("Pause"), "Pausar");
    }
    gtk::init().unwrap();
    crate::install_styles();
    let view = panel();
    let control = |name: &str| find(&view, name).unwrap_or_else(|| panic!("no {name}"));
    let click = |name| {
        control(name)
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked()
    };
    let background = control("history-background")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    let range = control("history-range")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    let recorder = shared();
    let count = || recorder.frames.borrow().window(3600).len();
    assert_eq!(count(), 0);
    assert!(!recorder.scheduled());
    let host = gtk::Window::new(gtk::WindowType::Toplevel);
    host.set_decorated(false);
    host.set_default_size(420, 350);
    host.add(&view);
    host.show_all();
    wait(|| count() >= 1 && recorder.scheduled());
    let cpu = control("history-cpu");
    wait(|| cpu.is_mapped() && cpu.allocated_width() > 50);
    let description = cpu.accessible().unwrap().name().unwrap();
    assert!(description.contains("23%"), "{description}");
    assert!(cpu.can_focus());
    let chart = control("history-vram");
    assert!(chart
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("3.0 GiB"));
    assert!(control("resource-history").preferred_width().0 <= 405);
    range.set_active(Some(2));
    assert_eq!(recorder.range.get(), 2);
    // Fill the chart with fixture values for the review image.
    click("history-pause");
    assert!(!recorder.scheduled() && recorder.paused.get());
    recorder.frames.take();
    for i in 0..=30 {
        let mut row = sensors(i * 2, vec![gpu("a", 22), gpu("b", 67)], 43);
        row.cpu = Some((((i * 43) % 45) + 12) as u8);
        recorder.frames.borrow_mut().push(row);
    }
    range.set_active(Some(0));
    let picker = control("history-device")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert!(picker.is_visible());
    picker.set_active(Some(1));
    assert!(chart.accessible().unwrap().name().unwrap().contains("67%"));
    cpu.grab_focus();
    assert!(cpu.is_focus());
    let key = |key: gdk::keys::Key| {
        use glib::translate::ToGlibPtr;
        let mut event = gdk::Event::new(gdk::EventType::KeyPress)
            .downcast::<gdk::EventKey>()
            .unwrap();
        event.as_mut().window = host.window().unwrap().to_glib_full();
        event.set_device(host.display().default_seat().unwrap().keyboard().as_ref());
        event.as_mut().keyval = *key;
        assert!(host.propagate_key_event(&event));
    };
    key(gdk::keys::constants::Home);
    assert!(cpu.accessible().unwrap().name().unwrap().contains("12%"));
    key(gdk::keys::constants::Right);
    assert!(cpu.accessible().unwrap().name().unwrap().contains("55%"));
    key(gdk::keys::constants::End);
    assert!(cpu.accessible().unwrap().name().unwrap().contains("42%"));
    let ready = Instant::now();
    wait(|| ready.elapsed() > Duration::from_millis(250));
    let image = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        host.allocated_width(),
        host.allocated_height(),
    )
    .unwrap();
    host.draw(&cairo::Context::new(&image).unwrap());
    let file = if spanish {
        "resource-history-es"
    } else {
        "resource-history"
    };
    image
        .write_to_png(&mut std::fs::File::create(format!("/case/results/{file}.png")).unwrap())
        .unwrap();
    view.hide();
    assert!(!recorder.scheduled());
    view.show();
    assert_eq!(count(), 31);
    click("history-clear");
    assert_eq!(count(), 31);
    click("history-erase");
    assert_eq!(count(), 0);
    click("history-pause");
    wait(|| recorder.scheduled());
    view.hide();
    assert!(!recorder.scheduled());
    view.show();
    wait(|| recorder.scheduled());
    background.set_active(true);
    view.hide();
    assert!(recorder.scheduled());
    view.show();
    background.set_active(false);
    host.close();
    wait(|| !recorder.scheduled());
}
