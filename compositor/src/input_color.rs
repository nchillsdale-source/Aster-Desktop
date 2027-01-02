// SPDX-License-Identifier: GPL-3.0-only
//! Surface-side color conversion. The same surface can be drawn on an SDR
//! and an HDR monitor, with different transforms in one compositor frame.
use super::{
    GlesRenderer, GlesTexProgram, Uniform, UniformName, UniformType,
    output_transform::{SRGB_TO_2020, Transform},
    wayland::clipped_surface::CLIPPING_SHADER,
};
use glam::Mat3;
use smithay::backend::renderer::gles::{GlesError, UniformValue};
use std::cell::Cell;

pub(crate) struct InputShader(pub GlesTexProgram);

pub(crate) fn install(renderer: &mut GlesRenderer) -> Result<(), GlesError> {
    let shader = CLIPPING_SHADER
        .replace("//_ASTER_COLOR_", include_str!("input_color.frag"))
        .replace(
            "//_ASTER_INPUT_",
            "color.rgb = scene_color(color.rgb / color.a) * color.a;",
        );
    let program = renderer.compile_custom_texture_shader(
        &shader,
        &[
            UniformName::new("geo_size", UniformType::_2f),
            UniformName::new("corner_radius", UniformType::_4f),
            UniformName::new("input_to_geo", UniformType::Matrix3x3),
            UniformName::new("noise", UniformType::_1f),
            UniformName::new("input_matrix", UniformType::Matrix3x3),
            UniformName::new("input_transfer", UniformType::_3f),
        ],
    )?;
    renderer
        .egl_context()
        .user_data()
        .insert_if_missing(|| InputShader(program));
    Ok(())
}

// Only scene construction sees this target. Each element retains its own
// uniforms. Scope exit (including an error) restores the default SDR path
// for captures, thumbnails and other independent render targets.
#[derive(Clone, Copy)]
struct Target {
    white: f32,
    preserve_hdr: Mat3,
}

thread_local! {
    static TARGET: Cell<Option<Target>> = const { Cell::new(None) };
}

pub(crate) fn for_output<R>(transform: &Transform, build: impl FnOnce() -> R) -> R {
    let target = transform.settings.hdr.then(|| Target {
        white: transform.settings.paper_white as f32,
        // Increasing sRGB intensity must not stretch already-wide HDR colors.
        preserve_hdr: transform.matrix().inverse() * SRGB_TO_2020,
    });
    struct Reset(Option<Target>);
    impl Drop for Reset {
        fn drop(&mut self) {
            TARGET.set(self.0);
        }
    }
    let _reset = Reset(TARGET.replace(target));
    build()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Source {
    pub to_srgb: Mat3,
    /// -1 for absolute PQ, 0 for sRGB, otherwise a power curve.
    pub power: f32,
    pub maximum: f32,
    pub reference: f32,
    pub extended: bool,
}

impl Source {
    pub(crate) fn uniforms(&self) -> [Uniform<'static>; 2] {
        let target = TARGET.get();
        let mut matrix = self.to_srgb;
        let mut white = self.reference;
        if let Some(t) = target.filter(|_| self.extended) {
            white = t.white;
            matrix = t.preserve_hdr * matrix;
        }
        let scale = if self.power < 0. {
            1. / white
        } else {
            self.maximum / white
        };
        [
            Uniform::new(
                "input_matrix",
                UniformValue::Matrix3x3 {
                    matrices: vec![matrix.to_cols_array()],
                    transpose: false,
                },
            ),
            Uniform::new(
                "input_transfer",
                [
                    self.power,
                    scale,
                    if self.extended && target.is_none() {
                        1.0
                    } else {
                        0.0
                    },
                ],
            ),
        ]
    }
}
