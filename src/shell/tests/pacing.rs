//! Measure the cadence actually painted in the real shell. This probe listens
//! to existing draws. Installing its own tick loop would change the result.
//! Compare animation steps with the GTK frame clock to distinguish a
//! renderer that missed a frame from a deliberately held low-rate frame.
use super::*;

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_pacing() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/pacing-profile");
    gtk::init().unwrap();
    crate::install_styles();
    crate::config::save("wallpaper", &serde_json::json!({"source":"northlight"})).unwrap();
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    let shell = Shell::build(&window, nested);
    if !nested {
        window.fullscreen();
    }
    window.show_all();
    pump(850);
    let draws = Rc::new(RefCell::new(Vec::new()));
    window.connect_draw(glib::clone!(@strong draws, @weak shell => @default-return glib::Propagation::Proceed, move |window,_| {
        if let Some((time,_)) = shell.board.animation_state() {
            let mut frames = draws.borrow_mut();
            if frames.last().is_none_or(|&(_,t,_)|time>t) {
                frames.push((Instant::now(), time, window.frame_clock().unwrap().frame_time()));
            }
        }
        glib::Propagation::Proceed
    }));
    let measure = |mode: &str| {
        pump(350);
        draws.borrow_mut().clear();
        pump(2350);
        let frames = draws.borrow();
        assert!(frames.len() > 4, "no visible motion");
        let mut elapsed = frames
            .windows(2)
            .map(|f| f[1].0.duration_since(f[0].0).as_secs_f64() * 1000.)
            .collect::<Vec<_>>();
        let mut steps = frames
            .windows(2)
            .map(|f| (f[1].1 - f[0].1) * 1000.)
            .collect::<Vec<_>>();
        let mut ticks = frames
            .windows(2)
            .map(|f| (f[1].2 - f[0].2) as f64 / 1000.)
            .collect::<Vec<_>>();
        let stats = |data: &mut [f64]| {
            data.sort_by(f64::total_cmp);
            format!(
                "p50 {:.2} ms, p95 {:.2} ms",
                data[data.len() / 2],
                data[data.len() * 95 / 100]
            )
        };
        let fps = elapsed.len() as f64 * 1000. / elapsed.iter().sum::<f64>();
        let backend = if all_widgets(&shell)
            .iter()
            .any(|w| w.is::<gtk::GLArea>() && w.is_mapped())
        {
            "GL"
        } else {
            "Cairo"
        };
        eprintln!("Wallpaper cadence {mode}, {backend}, {}×{}, {:.1} fps. Draws {}. Animation {}. GTK frames {}.",
            window.allocated_width(),window.allocated_height(),fps,stats(&mut elapsed),stats(&mut steps),stats(&mut ticks));
        fps
    };
    let sync = measure("sync");
    click(&shell, "Widgets");
    click(&shell, "Change Wallpaper");
    click(&shell, "12 fps");
    click(&shell, "Done");
    let smooth = measure("12 + smoothing");
    click(&shell, "Widgets");
    click(&shell, "Change Wallpaper");
    click(&shell, "Smooth Motion Between Frames");
    pump(1350);
    let label = super::wallpaper::readout(&shell);
    let measured: f64 = label.split_whitespace().next().unwrap().parse().unwrap();
    eprintln!("Wallpaper control shows {label}.");
    assert!(
        measured > 0. && measured < 14.,
        "strict cap readout: {label}"
    );
    click(&shell, "Done");
    let strict = measure("12 strict");
    assert!(strict < 13.5);
    if sync > 20. {
        assert!(
            smooth > strict * 1.4,
            "smoothing should provide additional in-between positions"
        );
    }
    window.close();
}
