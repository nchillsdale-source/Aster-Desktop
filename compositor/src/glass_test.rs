// SPDX-License-Identifier: GPL-3.0-only
//! Optional surfaceless EGL test of the real window, blur and bend wrappers.
//! All pixels come from an offscreen stripe pattern, never the desktop.
use super::{Curve, Rect, bend};
use crate::{
    backend::render::{
        init_shaders,
        wayland::{
            SurfaceRenderElement,
            blur_effect::{BlurElement, BlurState},
        },
    },
    shell::element::{CosmicMappedRenderElement, window::CosmicWindowRenderElement},
};
use smithay::{
    backend::{
        allocator::Fourcc,
        egl::{EGLContext, EGLDevice, EGLDisplay},
        renderer::{
            Bind, ExportMem, Offscreen,
            damage::OutputDamageTracker,
            element::{
                Element, Kind,
                solid::{SolidColorBuffer, SolidColorRenderElement},
                utils::CropRenderElement,
            },
            gles::GlesTexture,
            glow::GlowRenderer,
        },
    },
    utils::{Rectangle, Transform},
};
use std::borrow::BorrowMut;

smithay::render_elements! {
    Layer<=GlowRenderer>;
    Glass=CosmicMappedRenderElement<GlowRenderer>,
    Cropped=CropRenderElement<CosmicMappedRenderElement<GlowRenderer>>,
    Stripe=SolidColorRenderElement,
}

#[test]
#[ignore = "needs a software EGL device or ASTER_TEST_GPU=1 and a GPU render node"]
fn glass_drag_offscreen() {
    let gpu = std::env::var("ASTER_TEST_GPU").as_deref() == Ok("1");
    let device = EGLDevice::enumerate()
        .unwrap()
        .find(|device| device.is_software() != gpu)
        .expect("requested EGL device unavailable");
    // SAFETY: This test owns the enumerated device and the fresh context
    // on a single thread. There is no window system or shared draw surface.
    let display = unsafe { EGLDisplay::new(device) }.unwrap();
    let context = EGLContext::new(&display).unwrap();
    let mut renderer = unsafe { GlowRenderer::new(context) }.unwrap();
    eprintln!(
        "Offscreen renderer: {:?}",
        crate::shell::aster::renderer_name(renderer.borrow_mut())
    );
    init_shaders(renderer.borrow_mut()).unwrap();

    let mut texture: GlesTexture = renderer
        .create_buffer(Fourcc::Abgr8888, (960, 640).into())
        .unwrap();
    let stripes: Vec<_> = (0..120)
        .map(|i| {
            let value = (i % 2) as f32;
            SolidColorBuffer::new((8, 640), [value, value, value, 1.])
        })
        .collect();
    let rect = Rect::new((150, 120).into(), (640, 380).into());
    for scale in [1., 1.25, 1.5, 2.] {
        let before = crate::shell::aster::blur_scratch::ALLOCATIONS.get();
        let mut tracker = OutputDamageTracker::new((960, 640), scale, Transform::Normal);
        let mut state = BlurState::default();
        let geo = rect.to_f64().to_logical(scale);
        let region = vec![Rectangle::from_size(geo.size.to_i32_round())];
        for alpha in [1., 0.92, 0.7, 0.35, 1.] {
            for shift in [
                (0., 0.),
                (28., -2.),
                (12., -8.),
                (0.12, 0.),
                (-18., 6.),
                (-1., 1.),
                (12., 3.),
                (0., 0.),
                (6., -3.),
                (0., 0.),
            ] {
                let glass = BlurElement::internal(
                    &mut renderer,
                    &mut state,
                    geo,
                    &region,
                    alpha,
                    scale,
                    [12; 4],
                    6,
                )
                .unwrap()
                .unwrap();
                let window = CosmicWindowRenderElement::Window(SurfaceRenderElement::Blur(glass));
                let curve = Curve::new(rect, 146, shift, scale);
                let item = bend(
                    CosmicMappedRenderElement::Window(window),
                    curve,
                    scale.into(),
                );
                assert!(item.is_framebuffer_effect());
                assert_eq!(item.alpha(), alpha);
                let mut scene = vec![Layer::Glass(item)];
                scene.extend(stripes.iter().enumerate().map(|(x, stripe)| {
                    Layer::Stripe(SolidColorRenderElement::from_buffer(
                        stripe,
                        (8 * x as i32, 0),
                        1.,
                        1.,
                        Kind::Unspecified,
                    ))
                }));

                // Bind once per frame just like KMS. The blur and readback
                // use their own targets between consecutive frames.
                let contrast = {
                    let mut fb = renderer.bind(&mut texture).unwrap();
                    tracker
                        .render_output(&mut renderer, &mut fb, 1, &scene, [0., 0., 0., 1.])
                        .unwrap()
                        .sync
                        .wait()
                        .unwrap();
                    let area = Rectangle::new((280, 160).into(), (384, 288).into());
                    let copy = renderer
                        .copy_framebuffer(&fb, area, Fourcc::Abgr8888)
                        .unwrap();
                    let pixels = renderer.map_texture(&copy).unwrap();
                    let sum: f64 = pixels
                        .chunks_exact(4)
                        .map(|px| (f64::from(px[0]) / 255. - 0.5).abs())
                        .sum();
                    sum / (pixels.len() / 4) as f64
                };
                // Blurred stripes average to mid-grey. The original stripes
                // remain visible in proportion to the requested transparency.
                let expected = 0.5 * (1. - f64::from(alpha));
                assert!(
                    (contrast - expected).abs() < 0.03,
                    "scale {scale}, drag alpha {alpha}, lag {shift:?}, contrast {contrast}"
                );
            }
        }
        let allocated = crate::shell::aster::blur_scratch::ALLOCATIONS.get() - before;
        eprintln!("Scale {scale}, 50 glass frames, {allocated} scratch allocations");
        assert_eq!(allocated, 1);
    }
    check_clipped_glass(&mut renderer, &mut texture);
}

// A white quadrant behind the window gives two fixed edges. The distance
// each edge appears to move is the change in integrated brightness across
// it, measured in pixels. Use actual output crops on both sides.
fn check_clipped_glass(renderer: &mut GlowRenderer, texture: &mut GlesTexture) {
    let screen = Rect::from_size((960, 640).into());
    let mut tracker = OutputDamageTracker::new(screen.size, 1., Transform::Normal);
    let mut state = BlurState::default();
    let white = SolidColorBuffer::new((960, 640), [1.; 4]);
    for left in [-180, 490] {
        let rect = Rect::new((left, 15).into(), (640, 410).into());
        let geo = rect.to_f64().to_logical(1.);
        let region = vec![Rectangle::from_size(geo.size.to_i32_round())];
        let (x, y) = (left + 300, 150);
        for alpha in [1., 0.7] {
            let mut reference = None;
            for lag in [(0., 0.), (-42., 3.), (24., -18.), (0., 36.), (0., 0.)] {
                let glass = BlurElement::internal(
                    renderer, &mut state, geo, &region, alpha, 1., [12; 4], 6,
                )
                .unwrap()
                .unwrap();
                let window = CosmicWindowRenderElement::Window(SurfaceRenderElement::Blur(glass));
                let bent = bend(
                    CosmicMappedRenderElement::Window(window),
                    Curve::new(rect, 42, lag, 1.),
                    1.0.into(),
                );
                let scene = [
                    Layer::Cropped(CropRenderElement::from_element(bent, 1., screen).unwrap()),
                    Layer::Stripe(SolidColorRenderElement::from_buffer(
                        &white,
                        (x, y),
                        1.,
                        1.,
                        Kind::Unspecified,
                    )),
                ];
                let current = {
                    let mut fb = renderer.bind(texture).unwrap();
                    tracker
                        .render_output(renderer, &mut fb, 1, &scene, [0., 0., 0., 1.])
                        .unwrap()
                        .sync
                        .wait()
                        .unwrap();
                    let mut sample = |loc, size| {
                        let area = Rectangle::new(loc, size);
                        let copy = renderer
                            .copy_framebuffer(&fb, area, Fourcc::Abgr8888)
                            .unwrap();
                        renderer
                            .map_texture(&copy)
                            .unwrap()
                            .iter()
                            .step_by(4)
                            .copied()
                            .collect::<Vec<_>>()
                    };
                    [
                        sample((x - 80, y + 105).into(), (160, 8).into()),
                        sample((x + 105, y - 80).into(), (8, 160).into()),
                        sample((x + 90, y + 90).into(), (32, 32).into()),
                    ]
                };
                let baseline = reference.get_or_insert_with(|| current.clone());
                for (index, (a, b)) in current.iter().zip(baseline.iter()).enumerate() {
                    let diff: f64 = a
                        .iter()
                        .zip(b)
                        .map(|(x, y)| f64::from(x.abs_diff(*y)))
                        .sum();
                    if index == 2 {
                        assert!(diff / (a.len() as f64) < 0.5, "grain changed at {lag:?}");
                    } else {
                        let drift = diff / (8. * 255.);
                        assert!(drift < 2., "edge {index} moved by {drift:.2} px at {lag:?}");
                    }
                }
            }
        }
    }
}
