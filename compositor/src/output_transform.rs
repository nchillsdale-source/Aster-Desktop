// SPDX-License-Identifier: GPL-3.0-only
//! Final display-referred color transform. Normal output stays eligible for
//! direct scan-out. Calibrated output, including its cursor, always goes
//! through this pass. Capture sees the scene before the monitor calibration.
use super::{
    GlesRenderer, GlesTexProgram, GlesTexture, Offscreen, POSTPROCESS_SHADER, Uniform, UniformName,
    UniformType,
};
use cosmic_comp_config::output::picture::Picture;
use glam::{Mat3, Vec3};
use smithay::backend::{
    allocator::Fourcc,
    renderer::{Bind, gles::UniformValue},
};

pub(crate) const SRGB_TO_2020: Mat3 = Mat3::from_cols(
    Vec3::new(0.627404, 0.069097, 0.016391),
    Vec3::new(0.329283, 0.919540, 0.088013),
    Vec3::new(0.043313, 0.011363, 0.895596),
);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Transform {
    pub settings: Picture,
    pub native: Mat3,
    pub ten_bit: bool,
    pub fp16: bool,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            settings: Picture::default(),
            native: Mat3::IDENTITY,
            ten_bit: false,
            fp16: false,
        }
    }
}

impl Transform {
    pub fn active(&self) -> bool {
        let p = self.settings;
        p.brightness != 100 || p.hdr || p.profile != 0 || p.accurate
    }

    pub fn scene_format(&self) -> Fourcc {
        // This texture is local to GLES. A BGR scanout does not imply GLES
        // can also allocate it as a texture (especially XRGB2101010).
        if self.fp16 && (self.settings.hdr || self.settings.accurate) {
            Fourcc::Abgr16161616f
        } else if self.ten_bit {
            Fourcc::Abgr2101010
        } else {
            Fourcc::Abgr8888
        }
    }

    pub(super) fn matrix(&self) -> Mat3 {
        let p = self.settings;
        if let Some(icc) = p.icc {
            return Mat3::from_cols_array_2d(&icc.matrix.map(|row| row.map(|v| v as f32 / 65536.)))
                .transpose();
        }
        let standard = if p.hdr {
            SRGB_TO_2020
        } else if p.profile == 1 {
            self.native
        } else {
            return Mat3::IDENTITY;
        };
        let amount = p.intensity as f32 / 100.;
        standard * (1. - amount) + Mat3::IDENTITY * amount
    }

    pub fn uniforms(&self) -> Vec<Uniform<'static>> {
        let p = self.settings;
        let step = if !p.accurate {
            0.
        } else if self.ten_bit {
            1. / 1023.
        } else {
            1. / 255.
        };
        let mut values = vec![
            Uniform::new(
                "picture",
                [
                    p.brightness as f32 / 100.,
                    if p.hdr { p.paper_white as f32 } else { 0. },
                    p.peak as f32,
                    step,
                ],
            ),
            Uniform::new("calibrated", if p.icc.is_some() { 1. } else { 0. }),
            Uniform::new(
                "color_matrix",
                UniformValue::Matrix3x3 {
                    matrices: vec![self.matrix().to_cols_array()],
                    transpose: false,
                },
            ),
        ];
        if let Some(icc) = p.icc {
            for (name, curve) in ["curve_r", "curve_g", "curve_b"]
                .into_iter()
                .zip(icc.curves)
            {
                let slopes = std::array::from_fn(|i| f32::from(curve[i + 1] - curve[i]) / 65535.);
                values.push(Uniform::new(
                    name,
                    UniformValue::Matrix4x4 {
                        matrices: vec![slopes],
                        transpose: false,
                    },
                ));
            }
        }
        values
    }
}

pub(crate) struct PictureShader {
    pub program: GlesTexProgram,
    pub fp16: bool,
}

pub(crate) fn install(renderer: &mut GlesRenderer) {
    let shader = POSTPROCESS_SHADER
        .replace("//_ASTER_COLOR_", include_str!("picture.frag"))
        .replace("//_ASTER_OUTPUT_", "color.rgb = display_color(color.rgb);");
    let program = renderer.compile_custom_texture_shader(
        &shader,
        &[
            UniformName::new("invert", UniformType::_1f),
            UniformName::new("color_mode", UniformType::_1f),
            UniformName::new("color_matrix", UniformType::Matrix3x3),
            UniformName::new("picture", UniformType::_4f),
            UniformName::new("calibrated", UniformType::_1f),
            UniformName::new("curve_r", UniformType::Matrix4x4),
            UniformName::new("curve_g", UniformType::Matrix4x4),
            UniformName::new("curve_b", UniformType::Matrix4x4),
        ],
    );
    match program {
        Ok(program) => {
            // Check renderability, not just acceptance of the texture format.
            let fp16 = Offscreen::<GlesTexture>::create_buffer(
                renderer,
                Fourcc::Abgr16161616f,
                (8, 8).into(),
            )
            .is_ok_and(|mut tex| renderer.bind(&mut tex).is_ok());
            renderer
                .egl_context()
                .user_data()
                .insert_if_missing(|| PictureShader { program, fp16 });
        }
        Err(err) => tracing::warn!(
            ?err,
            "Display color transforms unavailable on this renderer"
        ),
    }
}

// CIE xy -> XYZ at unit luminance. Normalize each channel at white to keep
// the monitor's own neutral axis and reject unreliable EDID chromaticities.
pub(crate) fn srgb_matrix(rgb: [(f32, f32); 3], white: (f32, f32)) -> Option<Mat3> {
    let xyz = |(x, y): (f32, f32)| {
        ((0.001..=1.).contains(&x) && (0.001..=1.).contains(&y) && x + y <= 1.002)
            .then(|| Vec3::new(x / y, 1., (1. - x - y) / y))
    };
    let [r, g, b] = rgb;
    let unscaled = Mat3::from_cols(xyz(r)?, xyz(g)?, xyz(b)?);
    if unscaled.determinant() < 0.001 {
        return None;
    }
    let scale = unscaled.inverse() * xyz(white)?;
    if scale.min_element() < 0.001 {
        return None;
    }
    let display = unscaled * Mat3::from_diagonal(scale);
    let srgb = Mat3::from_cols(
        Vec3::new(0.412456, 0.212673, 0.019334),
        Vec3::new(0.357576, 0.715152, 0.119192),
        Vec3::new(0.180438, 0.072175, 0.950304),
    );
    let raw = display.inverse() * srgb;
    let neutral = raw * Vec3::ONE;
    if neutral.min_element() < 0.25 {
        return None;
    }
    let adjusted = Mat3::from_diagonal(neutral.recip()) * raw;
    adjusted
        .to_cols_array()
        .iter()
        .all(|v| (-2.0..=3.0).contains(v))
        .then_some(adjusted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_output_keeps_fast_path_and_srgb_intensity_preserves_neutrals() {
        let mut t = Transform::default();
        assert!(!t.active());
        assert_eq!(t.scene_format(), Fourcc::Abgr8888);
        t.ten_bit = true;
        assert_eq!(t.scene_format(), Fourcc::Abgr2101010);
        t.settings.hdr = true;
        t.fp16 = true;
        assert!(t.active());
        assert_eq!(t.scene_format(), Fourcc::Abgr16161616f);
        assert!(
            t.matrix()
                .x_axis
                .abs_diff_eq(Vec3::new(0.627404, 0.069097, 0.016391), 0.00001)
        );
        for level in 0..=100 {
            t.settings.intensity = level;
            assert!((t.matrix() * Vec3::ONE).abs_diff_eq(Vec3::ONE, 1e-5));
        }
        assert_eq!(t.matrix(), Mat3::IDENTITY);
        t.settings = Picture {
            tearing: true,
            x11_system: true,
            ..Default::default()
        };
        assert!(!t.active());
    }
}
