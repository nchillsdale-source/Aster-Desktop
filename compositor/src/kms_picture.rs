// SPDX-License-Identifier: GPL-3.0-only
//! Bind each picture to a real connector and renderer. An EDID saying PQ is
//! insufficient: the render target, driver and active link must also agree.
use super::drm_helpers::{edid_info, get_max_bpc, get_property_val};
use crate::{
    backend::render::{
        GlMultiRenderer,
        input_color::InputShader,
        output_transform::{PictureShader, Transform, srgb_matrix},
    },
    utils::prelude::OutputExt,
    wayland::protocols::output_configuration::picture::{set_capabilities, supported},
};
use anyhow::{Context, Result, ensure};
use cosmic_comp_config::output::picture::{
    ACCURACY, BRIGHTNESS, HDR, ICC, INTENSITY, SRGB, TEARING,
};
use glam::Mat3;
#[cfg(test)]
use glam::Vec3;
use smithay::{
    backend::{
        allocator::Fourcc,
        drm::{DrmDevice, DrmSurface},
        renderer::gles::GlesRenderer,
    },
    output::Output,
    reexports::drm::{
        Device, DriverCapability,
        control::{connector, property},
    },
};
use std::borrow::Borrow;

#[derive(Clone, Copy, Default)]
pub(super) struct Probe {
    srgb: Option<Mat3>,
    bt2020: Option<u64>,
    peak: u32,
    has_signal: bool,
    asynchronous: bool,
}

impl Probe {
    pub(super) fn read(drm: &DrmDevice, conn: connector::Handle, before_resume: bool) -> Self {
        let mut found = Probe::default();
        if drm.is_atomic() {
            found.asynchronous = drm
                .get_driver_capability(DriverCapability::AtomicASyncPageFlip)
                .unwrap_or_default()
                != 0;
            if let Ok((property::ValueType::Enum(choices), _)) =
                get_property_val(drm, conn, "Colorspace")
                && matches!(
                    get_property_val(drm, conn, "HDR_OUTPUT_METADATA"),
                    Ok((property::ValueType::Blob, _))
                )
            {
                found.has_signal = true;
                found.bt2020 = choices
                    .values()
                    .1
                    .iter()
                    .find(|v| matches!(v.name().to_bytes(), b"BT2020_RGB" | b"BT2020 RGB"))
                    .map(|v| v.value());
            }
        }
        let Ok(info) = edid_info(drm, conn) else {
            found.bt2020 = None;
            return found;
        };
        let primaries = info.default_color_primaries();
        if primaries.has_primaries && primaries.has_default_white_point {
            found.srgb = srgb_matrix(
                primaries.primary.map(|p| (p.x, p.y)),
                (primaries.default_white.x, primaries.default_white.y),
            );
        }
        let hdr = info.hdr_static_metadata();
        let deep_link = get_max_bpc(drm, conn).is_ok_and(|v| {
            v.is_none_or(|(current, range)| {
                if before_resume {
                    range.end >= 10
                } else {
                    current >= 10
                }
            })
        });
        if !deep_link || !hdr.pq || !hdr.type1 || !info.supported_signal_colorimetry().bt2020_rgb {
            found.bt2020 = None;
        } else if (200.0..=10000.0).contains(&hdr.desired_content_max_luminance) {
            found.peak = hdr.desired_content_max_luminance.round() as u32;
        }
        found
    }

    fn report(&self, output: &Output, shader: bool, deep: bool) {
        let mut bits = if self.asynchronous { TEARING } else { 0 };
        if shader {
            bits |= BRIGHTNESS | ICC | ACCURACY;
            if self.srgb.is_some() {
                bits |= SRGB | INTENSITY;
            }
            if deep && self.bt2020.is_some() {
                bits |= HDR | INTENSITY;
            }
        }
        if std::env::var_os("ASTER_SAFE_MODE").is_some() {
            bits = 0;
        }
        set_capabilities(output, bits, if bits & HDR != 0 { self.peak } else { 0 });
    }
}

/// Establish which saved preferences can survive a reconnect before trying
/// the mode. Disabled connectors keep them. Active ones get a second check
/// below against the selected scanout format and render context.
pub(super) fn probe(drm: &DrmDevice, conn: connector::Handle, output: &Output) {
    Probe::read(drm, conn, true).report(output, true, true);
}

type Signal = (connector::Handle, Option<([u8; 32], u64)>);

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct RenderPicture {
    pub transform: Transform,
    pub signal: Option<Signal>,
}

impl RenderPicture {
    pub(super) fn stage(self, surface: &DrmSurface, test: bool) -> Result<()> {
        if let Some((conn, signal)) = self.signal {
            // Plain SDR must not fail startup just because an optional
            // connector property cannot be tested on a disabled CRTC.
            if !test || signal.is_some() {
                surface
                    .picture_signal(conn, signal, test)
                    .context("Connector rejected picture settings")?;
            }
        }
        Ok(())
    }
}

pub(super) fn prepare(
    found: Probe,
    conn: connector::Handle,
    output: &Output,
    renderer: &GlMultiRenderer<'_>,
    format: Fourcc,
    test: bool,
) -> Result<RenderPicture> {
    let programs = Borrow::<GlesRenderer>::borrow(renderer.as_ref())
        .egl_context()
        .user_data();
    let shader = programs.get::<PictureShader>();
    let fp16 = shader.is_some_and(|program| program.fp16);
    let can_convert_hdr = fp16 && programs.get::<InputShader>().is_some();
    let ten_bit = matches!(
        format,
        Fourcc::Abgr2101010 | Fourcc::Argb2101010 | Fourcc::Xrgb2101010 | Fourcc::Xbgr2101010
    );
    if !test {
        found.report(output, shader.is_some(), can_convert_hdr && ten_bit);
    }
    let settings = output.config().picture;
    ensure!(
        settings.valid(supported(output)),
        "Unsupported picture settings on {}",
        output.name()
    );
    let transform = Transform {
        settings,
        native: found.srgb.unwrap_or(Mat3::IDENTITY),
        ten_bit,
        fp16,
    };
    ensure!(
        !transform.active() || shader.is_some(),
        "Output shader is unavailable"
    );
    let signal = if settings.hdr {
        ensure!(
            can_convert_hdr && ten_bit,
            "HDR requires a floating-point scene and a 10-bit target"
        );
        let cs = found.bt2020.context("Missing BT.2020 RGB output support")?;
        Some((conn, Some((hdr10(settings.peak), cs))))
    } else {
        found.has_signal.then_some((conn, None))
    };
    Ok(RenderPicture { transform, signal })
}

/// Linux hdr_output_metadata, HDMI static metadata type 1. Explicit native
/// endian fields also zero the two tail padding bytes in the kernel ABI.
/// PQ, BT.2020 RGB, D65. No invented black level or frame-average bound.
fn hdr10(peak: u32) -> [u8; 32] {
    let peak = peak.clamp(200, 10000) as u16;
    let mut bytes = [0; 32];
    bytes[4] = 2;
    for (field, value) in bytes[6..30].as_chunks_mut::<2>().0.iter_mut().zip([
        35400, 14600, 8500, 39850, 6550, 2300, 15635, 16450, peak, 0, peak, 0,
    ]) {
        *field = value.to_ne_bytes();
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn color_primaries_are_bounded_and_white_preserving() {
        let white = (0.3127, 0.329);
        let srgb = srgb_matrix([(0.64, 0.33), (0.3, 0.6), (0.15, 0.06)], white).unwrap();
        assert!(srgb.abs_diff_eq(Mat3::IDENTITY, 0.001));
        let wide = srgb_matrix([(0.708, 0.292), (0.170, 0.797), (0.131, 0.046)], white).unwrap();
        assert!(wide.abs_diff_eq(
            crate::backend::render::output_transform::SRGB_TO_2020,
            0.001
        ));
        assert!((wide * Vec3::ONE).abs_diff_eq(Vec3::ONE, 0.0001));
        for p in [(0., 0.), (0.2, 0.3), (f32::NAN, 1.), (1., 1.)] {
            assert!(srgb_matrix([p; 3], white).is_none());
        }
    }

    #[test]
    fn pq_metadata_uses_type_one_and_requested_peak() {
        let m = hdr10(1234);
        assert_eq!(m[..6], [0, 0, 0, 0, 2, 0]);
        assert_eq!(m[6..8], 35400u16.to_ne_bytes());
        assert_eq!(m[22..24], 1234u16.to_ne_bytes());
        assert_eq!(m[26..28], 1234u16.to_ne_bytes());
        assert_eq!(m[28..], [0; 4]);
    }
}
