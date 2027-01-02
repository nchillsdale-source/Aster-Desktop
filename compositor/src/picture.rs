// SPDX-License-Identifier: GPL-3.0-only
//! Shared by the display editor, the preview guard and the compositor.
//! The wire image contains device-independent values, never a filesystem path.
use serde::{Deserialize, Serialize};

#[path = "icc.rs"]
mod icc;

pub const BRIGHTNESS: u32 = 1;
pub const SRGB: u32 = 2;
pub const ICC: u32 = 4;
pub const HDR: u32 = 8;
pub const ACCURACY: u32 = 16;
pub const INTENSITY: u32 = 32;
pub const TEARING: u32 = 64;
pub const X11: u32 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub brightness: u32,
    pub profile: u32,
    pub hdr: bool,
    pub paper_white: u32,
    pub peak: u32,
    pub accurate: bool,
    pub intensity: u32,
    pub tearing: bool,
    pub x11_system: bool,
    /// Distinguish a saved 1000-nit choice from a first-use fallback.
    #[serde(default)]
    pub hdr_calibrated: bool,
    pub icc: Option<Icc>,
}

impl Default for Picture {
    fn default() -> Self {
        Self {
            brightness: 100,
            profile: 0,
            hdr: false,
            paper_white: 203,
            peak: 1000,
            accurate: false,
            intensity: 0,
            tearing: false,
            x11_system: false,
            hdr_calibrated: false,
            icc: None,
        }
    }
}

/// A matrix from linear sRGB to linear display RGB in signed 16.16,
/// and inverse tone curves at 17 non-uniformly spaced points per channel.
/// The fixed size lets the watchdog restore the old calibration even if
/// the file is renamed or removed during a preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Icc {
    name: [u8; 32],
    pub matrix: [[i32; 3]; 3],
    pub curves: [[u16; 17]; 3],
}

impl Icc {
    pub fn label(&self) -> &str {
        std::str::from_utf8(&self.name)
            .unwrap_or("")
            .trim_end_matches('\0')
    }

    fn valid(&self) -> bool {
        let name = self.label();
        !name.trim().is_empty()
            && !name.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
            && self
                .matrix
                .iter()
                .flatten()
                .all(|v| v.unsigned_abs() <= 8 * 65536)
            && self
                .matrix
                .iter()
                .all(|row| (32768..=98304).contains(&row.iter().sum::<i32>()))
            && {
                let [[a, b, c], [d, e, f], [g, h, i]] =
                    self.matrix.map(|row| row.map(|v| f64::from(v) / 65536.));
                a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g) > 0.001
            }
            && self.curves.iter().all(|trc| {
                trc[0] == 0 && trc[16] == u16::MAX && trc.windows(2).all(|pair| pair[1] >= pair[0])
            })
    }
}

impl Picture {
    pub fn valid(&self, caps: u32) -> bool {
        (10..=100).contains(&self.brightness)
            && (self.brightness == 100 || caps & BRIGHTNESS != 0)
            && (80..=500).contains(&self.paper_white)
            && (200..=10000).contains(&self.peak)
            && self.paper_white <= self.peak
            && (!self.hdr || (caps & HDR != 0 && self.profile == 0))
            && (!self.accurate || caps & ACCURACY != 0)
            && self.intensity <= 100
            && (self.intensity == 0 || caps & INTENSITY != 0)
            && (!self.tearing || caps & TEARING != 0)
            && (!self.x11_system || caps & X11 != 0)
            && match (self.profile, self.icc) {
                (0, None) => true,
                (1, None) => caps & SRGB != 0,
                (2, Some(icc)) => caps & ICC != 0 && icc.valid(),
                _ => false,
            }
    }

    /// Version 1 is 10 little-endian words followed by an optional 170-byte
    /// RGB transform. Missing, trailing and noncanonical values are invalid.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(if self.icc.is_some() { 210 } else { 40 });
        for word in [
            self.brightness,
            self.profile,
            self.hdr as u32,
            self.paper_white,
            self.peak,
            self.accurate as u32,
            self.intensity,
            self.tearing as u32,
            self.x11_system as u32,
            self.hdr_calibrated as u32,
        ] {
            bytes.extend(word.to_le_bytes());
        }
        if let Some(icc) = self.icc {
            bytes.extend(icc.name);
            for n in icc.matrix.iter().flatten() {
                bytes.extend(n.to_le_bytes());
            }
            for n in icc.curves.iter().flatten() {
                bytes.extend(n.to_le_bytes());
            }
        }
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut bytes = bytes;
        let mut next = || Some(u32::from_le_bytes(bytes.split_off(..4)?.try_into().ok()?));
        let flag = |v| match v {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        let mut picture = Self {
            brightness: next()?,
            profile: next()?,
            hdr: flag(next()?)?,
            paper_white: next()?,
            peak: next()?,
            accurate: flag(next()?)?,
            intensity: next()?,
            tearing: flag(next()?)?,
            x11_system: flag(next()?)?,
            hdr_calibrated: flag(next()?)?,
            icc: None,
        };
        if picture.profile == 2 {
            let name = bytes.split_off(..32)?.try_into().ok()?;
            let mut matrix = [[0; 3]; 3];
            for v in matrix.iter_mut().flatten() {
                *v = i32::from_le_bytes(bytes.split_off(..4)?.try_into().ok()?);
            }
            let mut curves = [[0; 17]; 3];
            for v in curves.iter_mut().flatten() {
                *v = u16::from_le_bytes(bytes.split_off(..2)?.try_into().ok()?);
            }
            picture.icc = Some(Icc {
                name,
                matrix,
                curves,
            });
        }
        (bytes.is_empty() && picture.valid(u32::MAX)).then_some(picture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calibrated() -> Picture {
        let mut name = [0; 32];
        name[..4].copy_from_slice(b"Desk");
        Picture {
            profile: 2,
            icc: Some(Icc {
                name,
                matrix: [[65536, 0, 0], [0, 65536, 0], [0, 0, 65536]],
                curves: [std::array::from_fn(|i| (65535 * i / 16) as u16); 3],
            }),
            ..Picture::default()
        }
    }

    #[test]
    fn each_wire_record_has_one_exact_length_and_canonical_flags() {
        for (p, length) in [(Picture::default(), 40), (calibrated(), 210)] {
            let mut bytes = p.encode();
            assert_eq!(bytes.len(), length);
            assert_eq!(Picture::decode(&bytes), Some(p));
            for end in 0..length {
                assert!(Picture::decode(&bytes[..end]).is_none());
            }
            for index in [2, 5, 7, 8, 9] {
                bytes[index * 4] = 2;
                assert!(Picture::decode(&bytes).is_none());
                bytes[index * 4] = 0;
            }
            bytes.push(0);
            assert!(Picture::decode(&bytes).is_none());
        }
    }

    #[test]
    fn invalid_display_transforms_never_reach_rendering() {
        let mut p = calibrated();
        assert!(p.valid(ICC));
        assert!(!p.valid(0));
        let base = p.icc.unwrap();
        let mut icc = base;
        icc.matrix[0] = icc.matrix[1];
        assert!(!icc.valid());
        icc.matrix[0] = [i32::MIN; 3];
        assert!(!icc.valid());
        icc = base;
        icc.curves[1][8] = 0;
        assert!(!icc.valid());
        icc = base;
        icc.name[1] = b'\n';
        assert!(!icc.valid());
        p.icc = Some(icc);
        assert!(Picture::decode(&p.encode()).is_none());
        p.icc = Some(base);
        p.hdr = true;
        assert!(!p.valid(ICC | HDR));
    }
}
