// SPDX-License-Identifier: GPL-3.0-only
//! Exercise the real GLES programs on synthetic pixels, without display
//! access. This catches uniform mismatches, incorrect matrix transposition,
//! clipped highlights between passes and accidental double PQ encoding.
use super::{
    init_shaders,
    input_color::{InputShader, Source, for_output},
    output_transform::{PictureShader, SRGB_TO_2020, Transform as PictureTransform},
};
use cosmic_comp_config::output::picture::Picture;
use glam::Mat3;
use smithay::{
    backend::{
        allocator::Fourcc,
        egl::{EGLContext, EGLDevice, EGLDisplay},
        renderer::{
            Bind, ExportMem, Frame, ImportMem, Offscreen, Renderer,
            gles::{GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformValue},
        },
    },
    utils::{Rectangle, Transform},
};

fn pass(
    renderer: &mut GlesRenderer,
    texture: &GlesTexture,
    program: &GlesTexProgram,
    uniforms: &[Uniform<'_>],
    format: Fourcc,
) -> GlesTexture {
    let mut result: GlesTexture = renderer.create_buffer(format, (4, 4).into()).unwrap();
    {
        let mut fb = renderer.bind(&mut result).unwrap();
        let mut frame = renderer
            .render(&mut fb, (4, 4).into(), Transform::Normal)
            .unwrap();
        let dst = Rectangle::from_size((4, 4).into());
        frame
            .render_texture_from_to(
                texture,
                Rectangle::from_size((4., 4.).into()),
                dst,
                &[dst],
                &[dst],
                Transform::Normal,
                1.,
                Some(program),
                uniforms,
            )
            .unwrap();
        frame.finish().unwrap().wait().unwrap();
    }
    result
}

fn sample(
    renderer: &mut GlesRenderer,
    color: [u32; 3],
    source: Option<Source>,
    settings: Picture,
) -> [u32; 3] {
    let mut texture = renderer
        .import_memory(
            &(color[0] | color[1] << 10 | color[2] << 20 | 3 << 30)
                .to_ne_bytes()
                .repeat(16),
            Fourcc::Abgr2101010,
            (4, 4).into(),
            false,
        )
        .unwrap();
    let t = PictureTransform {
        settings,
        fp16: true,
        ten_bit: true,
        ..Default::default()
    };
    if let Some(source) = source {
        let program = renderer
            .egl_context()
            .user_data()
            .get::<InputShader>()
            .unwrap()
            .0
            .clone();
        let mut uniforms = vec![
            Uniform::new("geo_size", (4., 4.)),
            Uniform::new("corner_radius", [0.; 4]),
            Uniform::new(
                "input_to_geo",
                UniformValue::Matrix3x3 {
                    matrices: vec![Mat3::IDENTITY.to_cols_array()],
                    transpose: false,
                },
            ),
            Uniform::new("noise", 0.),
        ];
        uniforms.extend(for_output(&t, || source.uniforms()));
        texture = pass(
            renderer,
            &texture,
            &program,
            &uniforms,
            Fourcc::Abgr16161616f,
        );
    }
    let shader = renderer
        .egl_context()
        .user_data()
        .get::<PictureShader>()
        .unwrap();
    assert!(shader.fp16);
    let program = shader.program.clone();
    let mut uniforms = t.uniforms();
    uniforms.extend([Uniform::new("invert", 0.), Uniform::new("color_mode", 0.)]);
    let mut target = pass(renderer, &texture, &program, &uniforms, Fourcc::Abgr2101010);
    let fb = renderer.bind(&mut target).unwrap();
    let mapping = renderer
        .copy_framebuffer(
            &fb,
            Rectangle::from_size((4, 4).into()),
            Fourcc::Abgr2101010,
        )
        .unwrap();
    let pixel = renderer
        .map_texture(&mapping)
        .unwrap()
        .first_chunk()
        .copied()
        .unwrap();
    let word = u32::from_ne_bytes(pixel);
    [word & 1023, (word >> 10) & 1023, (word >> 20) & 1023]
}

fn pq(nits: f64) -> u32 {
    let p = (nits / 10000.).powf(2610. / 16384.);
    (1023. * ((3424. + 2413. * 32. * p) / (4096. + 2392. * 32. * p)).powf(2523. / 32.)).round()
        as u32
}

#[test]
#[ignore = "requires surfaceless EGL, with no monitor access"]
fn calibrated_output_pixels() {
    let gpu = std::env::var("ASTER_TEST_GPU").as_deref() == Ok("1");
    let device = EGLDevice::enumerate()
        .unwrap()
        .find(|d| d.is_software() != gpu)
        .unwrap();
    // SAFETY: One fresh context and offscreen textures owned by this thread.
    let display = unsafe { EGLDisplay::new(device) }.unwrap();
    let ctx = EGLContext::new(&display).unwrap();
    let mut renderer = unsafe { GlesRenderer::new(ctx) }.unwrap();
    init_shaders(&mut renderer).unwrap();
    let close = |actual: [u32; 3], expected: [u32; 3]| {
        eprintln!("10-bit output {actual:?}, expected {expected:?}");
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, e)| a.abs_diff(e) <= 3)
        );
    };
    let mut settings = Picture::default();
    close(
        sample(&mut renderer, [64, 512, 975], None, settings),
        [64, 512, 975],
    );
    settings.brightness = 40;
    close(sample(&mut renderer, [1023; 3], None, settings), [680; 3]);
    settings = Picture {
        hdr: true,
        ..Default::default()
    };
    close(
        sample(&mut renderer, [1023; 3], None, settings),
        [pq(203.); 3],
    );
    close(
        sample(&mut renderer, [1023, 0, 0], None, settings),
        [
            pq(203. * 0.627404),
            pq(203. * 0.069097),
            pq(203. * 0.016391),
        ],
    );
    let tagged = Some(Source {
        power: -1.,
        maximum: 10000.,
        reference: 203.,
        extended: true,
        to_srgb: SRGB_TO_2020.inverse(),
    });
    for intensity in [0, 50, 100] {
        settings.intensity = intensity;
        for level in [10., 80., 203., 800., 900., 1000., 1100., 4000.] {
            close(
                sample(&mut renderer, [pq(level); 3], tagged, settings),
                [pq(level.min(1000.)); 3],
            );
        }
        close(
            sample(
                &mut renderer,
                [pq(1000.), pq(80.), pq(30.)],
                tagged,
                settings,
            ),
            [pq(1000.), pq(80.), pq(30.)],
        );
    }
    settings = Picture::default();
    let middle = sample(&mut renderer, [pq(80.); 3], tagged, settings);
    let highlights = sample(&mut renderer, [pq(1000.); 3], tagged, settings);
    assert!(middle[0] > 500 && middle[0] < highlights[0] && highlights[0] >= 1000);
}
