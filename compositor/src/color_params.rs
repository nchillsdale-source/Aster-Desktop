// SPDX-License-Identifier: GPL-3.0-only
//! Parametric client descriptions. Only explicitly advertised transforms
//! are accepted. No file descriptors or profile parsing on the render thread.
use super::*;
use wp_image_description_creator_params_v1::{
    self as params, WpImageDescriptionCreatorParamsV1 as Creator,
};

pub(super) const PRIMARIES: &[Primaries] =
    &[Primaries::Srgb, Primaries::Bt2020, Primaries::DisplayP3];
pub(super) const FUNCTIONS: &[Tf] = &[
    Tf::Srgb,
    Tf::St2084Pq,
    Tf::ExtLinear,
    Tf::Gamma22,
    Tf::Bt1886,
];

#[derive(Debug, Default)]
pub(super) struct Parameters {
    matrix: Option<Option<Mat3>>,
    power: Option<f32>,
    luminances: Option<(u32, u32, u32)>,
    mastering: Option<(u32, u32)>,
    mastering_primaries: bool,
    cll: Option<u32>,
    fall: Option<u32>,
}

impl Parameters {
    fn source(&self) -> Result<Option<Source>, params::Error> {
        use params::Error::*;
        let (Some(matrix), Some(power)) = (self.matrix, self.power) else {
            return Err(IncompleteSet);
        };
        let pq = power < 0.;
        let (min, max, reference) =
            self.luminances
                .unwrap_or(if pq { (0, 10000, 203) } else { (2000, 80, 80) });
        let max = if pq { 10000 } else { max };
        let (min_l, max_l) = self.mastering.unwrap_or((min, max));
        if self
            .fall
            .zip(self.cll)
            .is_some_and(|(fall, cll)| fall > cll)
            || [self.cll, self.fall]
                .into_iter()
                .flatten()
                .any(|v| v > max_l || u64::from(v) * 10000 <= u64::from(min_l))
        {
            return Err(InvalidLuminance);
        }
        if max > 10000 || reference > 10000 {
            return Ok(None);
        }
        Ok(matrix.map(|to_srgb| Source {
            to_srgb,
            power,
            maximum: max as f32,
            reference: reference as f32,
            extended: pq || max > reference,
        }))
    }
}

fn custom([rx, ry, gx, gy, bx, by, wx, wy]: [i32; 8]) -> Option<Mat3> {
    let pair = |x, y| (x as f32 / 1e6, y as f32 / 1e6);
    let from_srgb = crate::backend::render::output_transform::srgb_matrix(
        [pair(rx, ry), pair(gx, gy), pair(bx, by)],
        pair(wx, wy),
    )?;
    if from_srgb.determinant() < 0.01 {
        return None;
    }
    let m = from_srgb.inverse();
    m.to_cols_array().iter().all(|v| v.abs() < 8.).then_some(m)
}

fn once<T>(slot: &mut Option<T>, value: T) -> Result<(), params::Error> {
    if slot.is_some() {
        return Err(params::Error::AlreadySet);
    }
    *slot = Some(value);
    Ok(())
}

impl Dispatch<Creator, Mutex<Parameters>> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        creator: &Creator,
        request: params::Request,
        data: &Mutex<Parameters>,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use params::{Error::*, Request::*};
        let mut p = data.lock();
        let result = match request {
            Create { image_description } => match p.source() {
                Ok(source) => {
                    client_description(init, image_description, source);
                    Ok(())
                }
                Err(e) => {
                    init.init(image_description, Description::Failed);
                    Err(e)
                }
            },
            SetTfNamed {
                tf: WEnum::Value(tf),
            } if FUNCTIONS.contains(&tf) => {
                let power = match tf {
                    Tf::St2084Pq => -1.,
                    Tf::ExtLinear => 1.,
                    Tf::Gamma22 => 2.2,
                    Tf::Bt1886 => 2.4,
                    _ => 0.,
                };
                once(&mut p.power, power)
            }
            SetTfPower {
                eexp: n @ 10000..=100000,
            } => once(&mut p.power, n as f32 / 10000.),
            SetTfNamed { .. } | SetTfPower { .. } => Err(InvalidTf),
            SetPrimariesNamed {
                primaries: WEnum::Value(v),
            } if PRIMARIES.contains(&v) => {
                let matrix = match v {
                    Primaries::Bt2020 => Some(SRGB_TO_2020.inverse()),
                    Primaries::DisplayP3 => custom([
                        680000, 320000, 265000, 690000, 150000, 60000, 312700, 329000,
                    ]),
                    _ => Some(Mat3::IDENTITY),
                };
                once(&mut p.matrix, matrix)
            }
            SetPrimariesNamed { .. } => Err(InvalidPrimariesNamed),
            SetPrimaries {
                r_x,
                r_y,
                g_x,
                g_y,
                b_x,
                b_y,
                w_x,
                w_y,
            } => once(
                &mut p.matrix,
                custom([r_x, r_y, g_x, g_y, b_x, b_y, w_x, w_y]),
            ),
            SetLuminances {
                min_lum,
                max_lum,
                reference_lum,
            } => {
                if u64::from(max_lum.min(reference_lum)) * 10000 <= u64::from(min_lum) {
                    Err(InvalidLuminance)
                } else {
                    once(&mut p.luminances, (min_lum, max_lum, reference_lum))
                }
            }
            SetMasteringDisplayPrimaries { .. } => {
                if std::mem::replace(&mut p.mastering_primaries, true) {
                    Err(AlreadySet)
                } else {
                    Ok(())
                }
            }
            SetMasteringLuminance { min_lum, max_lum } => {
                if u64::from(max_lum) * 10000 <= u64::from(min_lum) {
                    Err(InvalidLuminance)
                } else {
                    once(&mut p.mastering, (min_lum, max_lum))
                }
            }
            SetMaxCll { max_cll } => once(&mut p.cll, max_cll),
            SetMaxFall { max_fall } => once(&mut p.fall, max_fall),
            _ => Err(UnsupportedFeature),
        };
        if let Err(error) = result {
            creator.post_error(error, "Invalid image description parameter");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pq_uses_absolute_nits_and_rejects_incoherent_metadata() {
        let mut p = Parameters::default();
        assert_eq!(p.source(), Err(params::Error::IncompleteSet));
        p.matrix = Some(Some(SRGB_TO_2020.inverse()));
        p.power = Some(-1.);
        let s = p.source().unwrap().unwrap();
        assert_eq!((s.maximum, s.reference, s.extended), (10000., 203., true));
        p.mastering = Some((0, 1000));
        p.cll = Some(900);
        p.fall = Some(901);
        assert_eq!(p.source(), Err(params::Error::InvalidLuminance));
        p.fall = Some(100);
        assert!(p.source().is_ok());
        p.matrix = Some(custom([0; 8]));
        assert_eq!(p.source(), Ok(None));
        assert!(
            custom([
                680000, 320000, 265000, 690000, 150000, 60000, 312700, 329000
            ])
            .is_some()
        );
    }
}
