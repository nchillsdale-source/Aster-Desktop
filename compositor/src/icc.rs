// SPDX-License-Identifier: GPL-3.0-only
//! Read the matrix/TRC path of ICC v2 and v4 RGB monitor profiles. This small
//! subset is sufficient to map sRGB to a calibrated display without running
//! arbitrary profile pipelines in the compositor. Reject other profile types.
//! Format reference: ICC.1:2022, sections 7, 8.4, 9 and 10.
use super::Icc;

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*data.get(offset..)?.first_chunk()?))
}

fn word(data: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_be_bytes(*data.get(offset..)?.first_chunk()?) as usize)
}

fn fixed(data: &[u8], offset: usize) -> Option<f64> {
    Some(f64::from(i32::from_be_bytes(*data.get(offset..)?.first_chunk()?)) / 65536.)
}

// Relative colorimetric sRGB primaries adapted to the ICC D50 PCS.
const SRGB_D50: [[f64; 3]; 3] = [
    [0.436075, 0.385065, 0.143080],
    [0.222505, 0.716879, 0.060616],
    [0.013932, 0.097105, 0.714173],
];

fn matrix(rgb: [[f64; 3]; 3]) -> Option<[[i32; 3]; 3]> {
    // rgb is column-major. Each cross product gives one row of its inverse.
    let [r, g, b] = rgb;
    let cross =
        |[x, y, z]: [f64; 3], [u, v, w]: [f64; 3]| [y * w - z * v, z * u - x * w, x * v - y * u];
    let rows = [cross(g, b), cross(b, r), cross(r, g)];
    let [x, y, z] = rows[0];
    let det = r[0] * x + r[1] * y + r[2] * z;
    if !(0.001..=2.).contains(&det) || rgb.iter().flatten().any(|v| !(-0.25..=1.6).contains(v)) {
        return None;
    }
    Some(rows.map(|[x, y, z]| {
        std::array::from_fn(|c| {
            let v = x * SRGB_D50[0][c] + y * SRGB_D50[1][c] + z * SRGB_D50[2][c];
            (65536. * v / det).round() as i32
        })
    }))
}

fn inverse_curve(data: &[u8]) -> Option<[u16; 17]> {
    // Sample in encoded sRGB space rather than in linear light. This
    // spends more samples near black and reproduces sRGB exactly.
    let encode = |f: &dyn Fn(f64) -> f64| -> Option<[u16; 17]> {
        let mut previous = 0.;
        for i in 0..=512 {
            let y = f(f64::from(i) / 512.);
            if !y.is_finite()
                || y < previous - 0.0001
                || !(0.0..=1.05).contains(&y)
                || (i == 0 && y > 0.02)
                || (i == 512 && y < 0.95)
            {
                return None;
            }
            previous = y;
        }
        let mut samples = [0; 17];
        samples[16] = u16::MAX;
        for (i, v) in samples.iter_mut().enumerate().take(16).skip(1) {
            let s = i as f64 / 16.;
            let target = ((s + 0.055) / 1.055).powf(2.4);
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..18 {
                let mid = (lo + hi) * 0.5;
                if f(mid) < target {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            *v = ((hi + lo) * 0.5 * 65535.).round() as u16;
        }
        Some(samples)
    };
    match data.get(..4)? {
        b"curv" => match word(data, 8)? {
            0 => encode(&|x| x),
            1 => {
                let gamma = f64::from(u16_at(data, 12)?) / 256.;
                (0.2..=5.)
                    .contains(&gamma)
                    .then(|| encode(&|x| x.powf(gamma)))?
            }
            count @ 2..=65536 => {
                let samples = data.get(12..12 + count * 2)?;
                let get = |i| f64::from(u16_at(samples, i * 2).unwrap()) / 65535.;
                if (1..count).any(|i| get(i) < get(i - 1)) {
                    return None;
                }
                encode(&|x| {
                    let pos = x * (count - 1) as f64;
                    let i = (pos as usize).min(count - 2);
                    get(i) + (get(i + 1) - get(i)) * (pos - i as f64)
                })
            }
            _ => None,
        },
        b"para" => {
            let kind = u16_at(data, 8)? as usize;
            let count = *[1, 3, 4, 5, 7].get(kind)?;
            let mut p = [0.; 7];
            for (i, v) in p[..count].iter_mut().enumerate() {
                *v = fixed(data, 12 + 4 * i)?;
            }
            let [gamma, a, b, c, d, e, f] = p;
            if !(0.2..=5.).contains(&gamma) || (kind != 0 && a <= 0.) {
                return None;
            }
            encode(&|x| match kind {
                0 => x.powf(gamma),
                1 | 2 => (a * x + b).max(0.).powf(gamma) + c,
                _ if x >= d => (a * x + b).max(0.).powf(gamma) + e,
                _ => c * x + f,
            })
        }
        _ => None,
    }
}

fn description(data: &[u8]) -> Option<String> {
    match data.get(..4)? {
        b"desc" => {
            let value = data.get(12..)?.get(..word(data, 8)?.min(256))?;
            Some(
                String::from_utf8_lossy(value)
                    .trim_end_matches('\0')
                    .to_string(),
            )
        }
        b"mluc" if word(data, 8)? > 0 && word(data, 12)? == 12 => {
            let size = word(data, 20)?.min(256);
            let start = word(data, 24)?;
            let text = data.get(start..)?.get(..size)?;
            let chars = text
                .as_chunks::<2>()
                .0
                .iter()
                .map(|v| u16::from_be_bytes([v[0], v[1]]));
            char::decode_utf16(chars).collect::<Result<_, _>>().ok()
        }
        _ => None,
    }
}

impl Icc {
    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() > 8 * 1024 * 1024
            || word(data, 0)? != data.len()
            || !matches!(data.get(8)?, 2 | 4)
            || data.get(12..24)? != b"mntrRGB XYZ "
            || data.get(36..40)? != b"acsp"
        {
            return None;
        }
        let count = word(data, 128)?;
        if !(6..=512).contains(&count) {
            return None;
        }
        let end = 132 + count * 12;
        let table = data.get(132..end)?;
        let tag = |key: &[u8; 4]| {
            let mut matches = table.as_chunks::<12>().0.iter().filter(|t| &t[..4] == key);
            let entry = matches.next()?;
            let start = word(entry, 4)?;
            if matches.next().is_some() || start < end || start % 4 != 0 {
                return None;
            }
            data.get(start..)?.get(..word(entry, 8)?)
        };
        let xyz = |key| {
            let v = tag(key)?;
            (v.get(..4)? == b"XYZ ").then_some([fixed(v, 8)?, fixed(v, 12)?, fixed(v, 16)?])
        };
        let matrix = matrix([xyz(b"rXYZ")?, xyz(b"gXYZ")?, xyz(b"bXYZ")?])?;
        let curves = [
            inverse_curve(tag(b"rTRC")?)?,
            inverse_curve(tag(b"gTRC")?)?,
            inverse_curve(tag(b"bTRC")?)?,
        ];
        let mut name = [0; 32];
        let title = tag(b"desc").and_then(description).unwrap_or_default();
        let text: String = title
            .chars()
            .filter(|c| {
                !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
            .collect();
        let text = text.trim();
        let text = if text.is_empty() { "ICC" } else { text };
        let length = text.floor_char_boundary(32);
        name[..length].copy_from_slice(&text.as_bytes()[..length]);
        let result = Self {
            name,
            matrix,
            curves,
        };
        result.valid().then_some(result)
    }
}
