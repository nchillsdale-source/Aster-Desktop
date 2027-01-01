//! Offscreen readbacks from a real GtkGLArea on a private display. Run
//! scripts/test-wayland gpu_composite_and_fallback for the software path.
//! Use --probe-gl to test automatic detection of software GL without a
//! session override, or --gpu (and optionally --gles) for hardware. All
//! support --cosmic. No host display or configuration is used.

use super::*;
use std::time::{Duration, Instant};

#[test]
fn corners_and_rotation_use_top_left_pixels() {
    let texture = Texture {
        id: 1,
        width: 40,
        height: 30,
        serial: None,
    };
    let mut pose = Pose {
        matrix: [2., 0., 0., 2., 0., 0.],
        opacity: 1.,
        clip: None,
    };
    assert_eq!(
        pose.transform(&texture, 80, 60),
        [2., -0., 0., 0., -2., 0., -1., 1., 1.]
    );
    pose.matrix = [0., 1., -1., 0., 30., 0.];
    assert_eq!(
        pose.transform(&texture, 30, 40),
        [0., -2., 0., -2., 0., 0., 1., 1., 1.]
    );
}

#[test]
fn clip_uses_physical_pixels_and_clamps_before_subtraction() {
    assert_eq!(scissor([5., 3., 40., 20.], 200, 80, 2), [10, 34, 80, 40]);
    assert_eq!(scissor([-30., 4., 300., 600.], 200, 80, 2), [0, 0, 200, 72]);
    assert_eq!(scissor([30., 50., -5., 60.], 200, 80, 2), [60, 0, 0, 0]);
}

#[test]
fn software_renderers_are_never_an_acceleration_path() {
    for name in [
        "llvmpipe (LLVM 21)",
        "softpipe",
        "Google SwiftShader",
        "Zink (lavapipe)",
    ] {
        assert!(software(name));
    }
    assert!(!software("AMD Radeon RX 7600"));
    assert!(!software("Mesa Intel(R) Graphics"));
}

fn sample(area: &gtk::GLArea, x: i32, y: i32, expected: [u8; 4]) {
    area.make_current();
    assert!(area.error().is_none());
    area.attach_buffers();
    let gl = Gl::load().unwrap();
    let scale = area.scale_factor();
    let mut pixel = [0u8; 4];
    // SAFETY: The GLArea owns the current framebuffer. A single RGBA8
    // pixel needs exactly four bytes with no pack buffer or row skips.
    unsafe {
        type Read = unsafe extern "C" fn(i32, i32, i32, i32, u32, u32, *mut c_void);
        let read = **gl
            ._epoxy
            .get::<*const Read>(b"epoxy_glReadPixels\0")
            .unwrap();
        (*gl.BindBuffer)(0x88eb, 0); // GL_PIXEL_PACK_BUFFER
        (*gl.PixelStorei)(0x0d03, 0); // GL_PACK_SKIP_ROWS
        (*gl.PixelStorei)(0x0d04, 0); // GL_PACK_SKIP_PIXELS
        read(
            x * scale,
            (area.allocated_height() - y) * scale - 1,
            1,
            1,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            pixel.as_mut_ptr().cast(),
        );
    }
    gl.check("test readback").unwrap();
    assert!(
        pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
        "pixel {x},{y} was {pixel:?}, expected {expected:?}"
    );
}

#[track_caller]
fn wait_until(test: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !test() {
        assert!(
            Instant::now() < deadline,
            "Timed out waiting for the GLArea"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
#[ignore = "Private Wayland display via scripts/test-wayland"]
fn gpu_composite_and_fallback() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let hardware = std::env::var("ASTER_TEST_GPU").as_deref() == Ok("1");
    let probe = std::env::var("ASTER_TEST_GL_PROBE").as_deref() == Ok("1");
    assert_eq!(
        std::env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() == Ok("1"),
        !hardware && !probe,
    );
    gtk::init().unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(400, 300);
    window.set_decorated(false);

    let failures = Rc::new(RefCell::new(Vec::new()));
    let rendered = Rc::new(RefCell::new(None));
    let report = glib::clone!(@strong failures, @strong rendered => move |_: &gtk::GLArea, state| {
        match state {
            State::Failed(reason) => failures.borrow_mut().push(reason),
            State::Active(description) => { rendered.replace(Some(description)); }
            State::Waiting => { rendered.take(); }
        }
    });
    if !hardware {
        let fallback = area(
            |_, _| Sample::Layers(Rc::default(), Rc::default()),
            report.clone(),
            |cr, _, _| {
                cr.set_source_rgb(0., 1., 0.);
                cr.paint().unwrap();
            },
        );
        window.add(&fallback);
        window.show_all();
        wait_until(|| !failures.borrow().is_empty());
        let reason = failures.borrow_mut().pop().unwrap();
        eprintln!("Production fallback: {reason}");
        // Keep the rejected area mounted, as it is before the player's
        // deferred switch to the CPU widget. Its first draw must be useful.
        window.check_resize();
        let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, 8, 8).unwrap();
        fallback.draw(&cairo::Context::new(&image).unwrap());
        assert_eq!(image.data().unwrap()[..4], 0xff00ff00_u32.to_ne_bytes());
        if fallback.error().is_some() {
            // Headless builds with no GL still exercise the fallback.
            assert!(probe_graphics(&window).is_err());
            window.close();
            return;
        }
        assert!(reason.contains("software renderer"), "{reason}");
        window.remove(&fallback);
    }

    // Two 8×8 textures, with 8 extra bytes of row padding. The first
    // has red and blue halves. The second is premultiplied half-green.
    let texture = |top: u32, bottom: u32| {
        let mut bytes = vec![0u8; 40 * 8];
        for (y, row) in bytes.chunks_mut(40).enumerate() {
            let color = if y < 4 { top } else { bottom };
            for pixel in row[..32].chunks_mut(4) {
                pixel.copy_from_slice(&color.to_ne_bytes());
            }
        }
        cairo::ImageSurface::create_for_data(bytes, cairo::Format::ARgb32, 8, 8, 40).unwrap()
    };
    let base = texture(0xffff0000, 0xff0000ff);
    let overlay = texture(0x80008000, 0x80008000);
    let count = Rc::new(Cell::new(0));
    let step = Rc::new(Cell::new(0));
    // With software forced, exercise shaders on llvmpipe after proving it
    // was rejected above. Hardware mode retains every production check.
    let sample_frame = {
        let step = step.clone();
        let count = count.clone();
        move |_, _| {
            count.set(count.get() + 1);
            if step.get() == 2 {
                return Vec::new();
            }
            let rotate = step.get() == 1;
            vec![
                Pose {
                    matrix: if rotate {
                        [0., 10., -10., 0., 90., 20.]
                    } else {
                        [10., 0., 0., 10., 20., 10.]
                    },
                    opacity: 1.,
                    clip: (!rotate).then_some([25., 10., 70., 60.]),
                },
                Pose {
                    matrix: [5., 0., 0., 5., 50., 10.],
                    opacity: if rotate { 0. } else { 0.5 },
                    clip: None,
                },
            ]
        }
    };
    let images = Rc::new(RefCell::new(Rc::new(vec![base.clone(), overlay])));
    let accelerated = build(
        glib::clone!(@strong images => move |w, h| Sample::Layers(images.borrow().clone(), sample_frame(w, h).into())),
        report.clone(),
        !hardware,
        |_, _, _| {},
    );
    window.add(&accelerated);
    window.show_all();
    wait_until(|| count.get() > 0 || !failures.borrow().is_empty());
    assert!(failures.borrow().is_empty(), "{:?}", failures.borrow());
    let description = rendered.borrow().clone().expect("successful first draw");
    eprintln!("Wallpaper renderer: {description}");
    assert_ne!(software(&description), hardware);
    let context = accelerated.context().unwrap();
    if std::env::var("GDK_GL").as_deref() == Ok("gles") {
        assert!(context.uses_es());
        assert!(description.starts_with("OpenGL ES 3."));
    }
    // An on-demand check must leave the active scene and its GL context
    // alone. It also must not leave a hidden diagnostic window behind.
    accelerated.make_current();
    let windows = gtk::Window::list_toplevels().len();
    let probe = probe_graphics(&window);
    if hardware {
        assert_eq!(probe.unwrap(), description);
    } else {
        assert!(probe.unwrap_err().contains("software renderer"));
    }
    assert_eq!(gdk::GLContext::current().as_ref(), Some(&context));
    wait_until(|| gtk::Window::list_toplevels().len() == windows);
    drop(context);
    sample(&accelerated, 21, 20, [12, 20, 37, 255]);
    sample(&accelerated, 30, 20, [255, 0, 0, 255]);
    sample(&accelerated, 30, 60, [0, 0, 255, 255]);
    sample(&accelerated, 30, 80, [12, 20, 37, 255]);
    sample(&accelerated, 70, 25, [191, 64, 0, 255]);

    // Repainting the Cairo original should not change an uploaded
    // texture until GTK tears down and recreates the GL context.
    cairo::Context::new(&base).unwrap().paint().unwrap();
    let before = count.get();
    step.set(1);
    accelerated.queue_render();
    wait_until(|| count.get() > before);
    sample(&accelerated, 20, 45, [0, 0, 255, 255]);
    sample(&accelerated, 70, 45, [255, 0, 0, 255]);

    let before = count.get();
    window.remove(&accelerated);
    window.add(&accelerated);
    accelerated.show();
    wait_until(|| count.get() > before || !failures.borrow().is_empty());
    assert!(failures.borrow().is_empty(), "{:?}", failures.borrow());
    sample(&accelerated, 70, 45, [0, 0, 0, 255]);

    // Resizing replaces the image set without replacing the GLArea. The
    // renderer must notice new pixels even when the dimensions are equal.
    let before = count.get();
    let context = accelerated.context().unwrap();
    let green = texture(0xff00ff00, 0xff00ff00);
    images.replace(Rc::new(vec![green.clone(), green]));
    accelerated.queue_render();
    wait_until(|| count.get() > before);
    assert_eq!(accelerated.context().as_ref(), Some(&context));
    sample(&accelerated, 70, 45, [0, 255, 0, 255]);

    step.set(2);
    accelerated.queue_render();
    wait_until(|| !failures.borrow().is_empty());
    assert_eq!(failures.borrow().len(), 1);
    assert!(failures.borrow_mut().pop().unwrap().contains("pose count"));
    window.remove(&accelerated);
    assert!(rendered.borrow().is_none());
    check_frame_uploads(&window, hardware);
    check_live_toggle(&window, hardware);
    check_layer_resize(&window, hardware);
    window.close();
    if std::env::var_os("ASTER_TEST_THROUGHPUT").is_some() {
        assert!(hardware);
        throughput();
    }
}

/// Optional hardware benchmark. Use the real shader, texture cache, pose
/// sampler and GLArea framebuffer. Do not swap buffers during measurement.
/// The result describes layer compositing, excluding GTK and compositor
/// presentation, so it cannot be interpreted as a monitor refresh rate.
fn throughput() {
    use crate::svg::{
        layers::Batch, Fit, Scene, AURORA, CINDERGROVE, EMBERFALL, JELLYLIGHT, PRISMFLOW, STARVEIL,
        TIDELIGHT,
    };
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    let area = gtk::GLArea::new();
    area.set_required_version(3, 2);
    area.set_auto_render(false);
    let ready = Rc::new(Cell::new((0, 0)));
    area.connect_render(glib::clone!(@strong ready => move |area, _| {
        ready.set(crate::svg::canvas_size(area));
        glib::Propagation::Stop
    }));
    window.set_decorated(false);
    window.add(&area);
    window.fullscreen();
    window.show_all();
    let size = if std::env::var("ASTER_TEST_SIZE").as_deref() == Ok("3840x2160") {
        (3840, 2160)
    } else {
        (3440, 1440)
    };
    wait_until(|| ready.get() == size);
    area.make_current();
    area.attach_buffers();
    let mut renderer = Renderer::new(area.context().unwrap(), false).unwrap();
    // SAFETY: The validated GTK context stays current throughout the loop
    // and the renderer retains the library that owns the function pointer.
    let finish = unsafe {
        **renderer
            .gl
            ._epoxy
            .get::<*const unsafe extern "C" fn()>(b"epoxy_glFinish\0")
            .unwrap()
    };
    let (w, h) = (area.allocated_width(), area.allocated_height());
    // Verify the far corner of the allocated framebuffer. Window geometry
    // can arrive before GTK has resized the GL backing store.
    // SAFETY: Our GLArea is current and owns the bound framebuffer.
    unsafe {
        (*renderer.gl.Disable)(GL_SCISSOR_TEST);
        (*renderer.gl.ClearColor)(1., 0., 1., 1.);
        (*renderer.gl.Clear)(GL_COLOR_BUFFER_BIT);
    }
    sample(&area, w - 1, 0, [255, 0, 255, 255]);
    for (name, xml) in [
        ("Northlight", AURORA),
        ("Emberfall", EMBERFALL),
        ("Tidelight", TIDELIGHT),
        ("Starveil", STARVEIL),
        ("Jellylight", JELLYLIGHT),
        ("Cindergrove", CINDERGROVE),
        ("Prismflow", PRISMFLOW),
    ] {
        let scene = Scene::load(xml).unwrap();
        let cache = Batch::build(&scene.source, size, Fit::Cover)
            .unwrap()
            .into_cache();
        let mut draw = |frame| {
            let poses = cache.poses(f64::from(frame) / 240., w, h, Fit::Cover);
            let sample = Sample::Layers(cache.images.clone(), poses);
            renderer.draw(w, h, area.scale_factor(), &sample).unwrap();
        };
        draw(0);
        // SAFETY: The context stays current throughout. Finish upload
        // and warmup before timing. Synchronize every draw so the driver
        // cannot skip intermediate frames that overwrite one another.
        unsafe { finish() };
        let start = Instant::now();
        for frame in 1..=240 {
            draw(frame);
            unsafe { finish() };
        }
        let elapsed = start.elapsed().as_secs_f64();
        // Check the final image against a small Cairo readback at the same
        // timestamp. This avoids measuring clear-only or empty submissions.
        let image = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).unwrap();
        let cr = cairo::Context::new(&image).unwrap();
        cache.paint(&cr, 1., w, h, Fit::Cover).unwrap();
        drop(cr);
        let data = image.take_data().unwrap();
        let [a, r, g, b] = u32::from_ne_bytes(data[..4].try_into().unwrap()).to_be_bytes();
        sample(&area, 0, 0, [r, g, b, a]);
        eprintln!("{name} {}×{}: 240 offscreen composites in {:.2} ms, mean {:.3} ms each (no presentation)",
            size.0, size.1, elapsed * 1000., elapsed * 1000. / 240.);
    }
    drop(renderer);
    window.close();
}

/// A startup allocation can be stale by the time preparation completes.
/// The player should refine it once, even when paused, without advancing
/// playback, replacing the area, or keeping a frame callback installed.
fn check_layer_resize(window: &gtk::Window, hardware: bool) {
    use crate::svg::{prepare, Fit, Input, Playback, Player};
    const XML: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
        <rect width="100" height="100" fill="navy"/>
        <circle cx="40" cy="60" r="10"><animate attributeName="opacity" values="0;1" dur="8s"/></circle>
        </svg>"#;
    let ctx = glib::MainContext::default();
    let prepared = ctx
        .block_on(prepare(Input::Bundled(XML), (80, 80), Fit::Cover))
        .unwrap();
    let paused = Playback {
        paused: true,
        ..Playback::default()
    };
    let player = Player::new(prepared, paused, true, |message| panic!("{message}"));
    window.add(&player.view);
    player.view.show();
    wait_until(|| player.view.is_mapped() && player.layers_current());
    let children = player.view.children();
    assert_eq!(player.graphics().accelerated, hardware);
    assert_eq!(player.state(), (0., false));
    let contain = Playback {
        fit: Fit::Contain,
        ..paused
    };
    player.configure(contain);
    player.configure(paused);
    player.configure(contain);
    assert!(!player.layers_current());
    wait_until(|| player.layers_current());
    assert_eq!(player.view.children(), children);
    assert_eq!(player.state(), (0., false));
    window.remove(&player.view);
}

/// Changing the blend weight or advancing one endpoint must leave uploaded
/// texels untouched. Deliberately mutating an already uploaded fixture makes
/// an accidental transfer visible through a pixel readback.
fn check_frame_uploads(window: &gtk::Window, hardware: bool) {
    use crate::svg::frames::Frames;
    let solid = |n, color: u32| {
        let bytes = color.to_ne_bytes().repeat((n * n) as usize);
        cairo::ImageSurface::create_for_data(bytes, cairo::Format::ARgb32, n, n, n * 4).unwrap()
    };
    let red = solid(8, 0xffff0000);
    let blue = solid(8, 0xff0000ff);
    let frames = Rc::new(RefCell::new(Frames::new(red.clone())));
    frames.borrow_mut().push(blue.clone(), 1., 0.01);
    let time = Rc::new(Cell::new(0.25));
    let count = Rc::new(Cell::new(0));
    let failure = Rc::new(RefCell::new(None));
    let area = build(
        glib::clone!(@strong frames, @strong time, @strong count => move |_,_| {
            count.set(count.get()+1);
            Sample::Frames(frames.borrow().blend(time.get()))
        }),
        glib::clone!(@strong failure => move |_, state| {
            if let State::Failed(message) = state { failure.replace(Some(message)); }
        }),
        !hardware,
        |_, _, _| {},
    );
    window.add(&area);
    area.show();
    let draw = |stamp, expected| {
        let before = count.get();
        time.set(stamp);
        area.queue_render();
        wait_until(|| count.get() > before || failure.borrow().is_some());
        assert_eq!(*failure.borrow(), None);
        sample(&area, 30, 20, expected);
    };
    draw(0.25, [191, 0, 64, 255]);
    for image in [red, blue] {
        cairo::Context::new(&image).unwrap().paint().unwrap();
    }
    draw(0.75, [64, 0, 191, 255]);
    frames.borrow_mut().advance(1., true);
    draw(1., [0, 0, 255, 255]);
    frames.borrow_mut().push(solid(8, 0xff00ff00), 2., 0.01);
    draw(1.25, [0, 64, 191, 255]);
    frames.borrow_mut().reset((5, 5));
    frames.borrow_mut().replace(solid(5, 0xffffff00), 1.);
    draw(1., [255, 255, 0, 255]);
    window.remove(&area);
}

/// Exercise the actual player, including software-only production behavior,
/// switching without restarting playback, and a static image staying idle.
fn check_live_toggle(window: &gtk::Window, hardware: bool) {
    use crate::svg::{Fit, GraphicsStatus, Playback, Player, Prepared, Scene};
    use std::sync::Arc;
    let make = |animated, enabled| {
        let effect = if animated {
            r##"<animate attributeName="fill" values="#ff0000;#0000ff" dur="3s" repeatCount="indefinite"/>"##
        } else {
            ""
        };
        let xml = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><rect width="8" height="8">{effect}</rect></svg>"#
        );
        let scene = Arc::new(Scene::load(&xml).unwrap());
        let prepared = Prepared {
            pixels: crate::svg::Pixels::Frame(
                scene.render(0., (8, 8), Fit::Cover).unwrap(),
                Fit::Cover,
            ),
            scene,
            original: None,
        };
        Player::new(prepared, Playback::default(), enabled, |message| {
            eprintln!("Rendering failed: {message}")
        })
    };
    let still = make(false, true);
    window.add(&still.view);
    still.view.show();
    wait_until(|| still.view.is_mapped() && !still.state().1);
    assert_eq!(still.graphics(), GraphicsStatus::default());
    assert_eq!(still.view.children().len(), 1);
    assert_eq!(still.state(), (0., false));
    window.remove(&still.view);

    let player = make(true, false);
    window.add(&player.view);
    player.view.show();
    wait_until(|| player.state().0 > 0.);
    assert!(!player.graphics().accelerated);
    assert_eq!(player.view.children().len(), 1);
    player.configure(Playback {
        paused: true,
        ..Playback::default()
    });
    wait_until(|| !player.state().1);
    let paused = player.state();
    player.set_acceleration(true);
    // An explicit software request must bypass GLArea entirely. Otherwise
    // the real context gets a chance to draw or report a deferred failure.
    if std::env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() == Ok("1") {
        assert_eq!(player.view.children().len(), 1);
        assert!(player.graphics().detail.contains("LIBGL_ALWAYS_SOFTWARE"));
    } else {
        assert_eq!(player.view.children().len(), 2);
    }
    wait_until(|| {
        player.graphics().accelerated || player.graphics().detail.contains("software renderer")
    });
    let actual = player.graphics();
    eprintln!("Player: {} · {}", actual.summary, actual.detail);
    assert_eq!(actual.accelerated, hardware);
    assert_eq!(player.view.children().len(), if hardware { 2 } else { 1 });
    assert_eq!(paused, player.state());
    player.set_acceleration(false);
    assert!(player.graphics().detail.contains("Aster Settings"));
    assert_eq!(player.view.children().len(), 1);
    assert_eq!(paused, player.state());
    player.configure(Playback::default());
    wait_until(|| player.state().0 > paused.0);
    window.remove(&player.view);
    wait_until(|| !player.state().1);
}
