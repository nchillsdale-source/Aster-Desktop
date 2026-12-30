//! Recognize auxiliary data in a phone JPEG before decoding its pixels.
//! The primary photo may be followed by a smaller JPEG (HDR gain map),
//! a movie, or both. A conventional PNG/JPEG export cannot preserve them.
use super::{Cancel, IMAGE_BYTES};
use std::io::{self, Read};

const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

// Only look for the camera's explicit flags. A disabled MotionPhoto="0",
// a MotionPhotoVersion or a description mentioning HDR isn't a signal.
fn auxiliary_xmp(packet: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(packet) else {
        return false;
    };
    let attribute = |name: &str, value: &str| {
        text.split(name).skip(1).any(|suffix| {
            let Some(rest) = suffix.trim_start().strip_prefix('=') else {
                return false;
            };
            let rest = rest.trim_start();
            let Some(quote @ ('\'' | '"')) = rest.chars().next() else {
                return false;
            };
            rest[1..]
                .strip_prefix(value)
                .is_some_and(|s| s.starts_with(quote))
        })
    };
    let hdr =
        text.contains("http://ns.adobe.com/hdr-gain-map/1.0/") && attribute(":Version", "1.0");
    let motion = text.contains("http://ns.google.com/photos/1.0/camera/")
        && (attribute(":MotionPhoto", "1") || attribute(":MicroVideo", "1"));
    let container = text.contains("http://ns.google.com/photos/1.0/container/item/")
        && (attribute(":Semantic", "GainMap") || attribute(":Semantic", "MotionPhoto"));
    hdr || motion || container
}

/// Look only in the primary JPEG's standard XMP markers. Never search an
/// EXIF thumbnail, compressed image bytes or the appended video for tags.
/// A match permits extracting the first frame for export to a new file
/// only. FFmpeg still validates and decodes the image inside its sandbox.
pub(super) fn has_auxiliary_data(input: impl Read, cancel: &Cancel) -> io::Result<bool> {
    // Bound even a concurrently growing file, without a separate, smaller
    // size limit for photos with large embedded color profiles.
    let mut input = input.take(IMAGE_BYTES);
    let mut word = [0; 2];
    input.read_exact(&mut word)?;
    if word != [0xff, 0xd8] {
        return Ok(false);
    }
    let mut payload = Vec::new();
    loop {
        if cancel.stopped() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        input.read_exact(&mut word)?;
        if word[0] != 0xff {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // JPEG permits fill bytes before the marker code.
        while word[1] == 0xff {
            if cancel.stopped() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            input.read_exact(&mut word[1..])?;
        }
        let marker = word[1];
        match marker {
            0xda | 0xd9 => return Ok(false), // start of scan or end of image
            0x01 | 0xd0..=0xd7 => continue,  // standalone markers
            _ => {}
        }
        input.read_exact(&mut word)?;
        let size = u16::from_be_bytes(word)
            .checked_sub(2)
            .ok_or(io::ErrorKind::InvalidData)?;
        // A segment fits in 64 KiB. Reuse one buffer across segments.
        payload.resize(usize::from(size), 0);
        input.read_exact(&mut payload)?;
        if marker == 0xe1 && payload.strip_prefix(XMP).is_some_and(auxiliary_xmp) {
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERA: &str = "xmlns:cam='http://ns.google.com/photos/1.0/camera/'";
    const HDR: &str = "xmlns:hdr='http://ns.adobe.com/hdr-gain-map/1.0/' hdr:Version='1.0'";

    fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
        let mut out = vec![0xff, marker];
        out.extend_from_slice(&u16::try_from(data.len() + 2).unwrap().to_be_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn recognizes_camera_flags_and_container_items_independently() {
        let camera =
            |property: &str| auxiliary_xmp(format!("<r {CAMERA} cam:{property}/>").as_bytes());
        assert!(camera("MotionPhoto = \"1\""));
        assert!(camera("MicroVideo='1'"));
        assert!(!camera("MotionPhoto='0' cam:MotionPhotoVersion='1'"));
        assert!(!camera("MicroVideoOffset='100'"));
        assert!(!camera("MotionPhoto='10'"));
        assert!(!auxiliary_xmp(b"cam:MotionPhoto='1'"));
        assert!(auxiliary_xmp(HDR.as_bytes()));
        let item = "xmlns:i='http://ns.google.com/photos/1.0/container/item/'";
        for value in ["GainMap", "MotionPhoto"] {
            assert!(auxiliary_xmp(
                format!("{item} i:Semantic='{value}'").as_bytes()
            ));
            assert!(!auxiliary_xmp(
                format!("{item} i:Caption='{value}'").as_bytes()
            ));
        }
    }

    #[test]
    fn only_primary_app1_xmp_can_enable_still_extraction() {
        let scan = |bytes: &[u8]| has_auxiliary_data(bytes, &Cancel::default()).unwrap();
        let packet = [XMP, HDR.as_bytes()].concat();
        let app1 = segment(0xe1, &packet);
        let start = b"\xff\xd8".as_slice();
        let end = b"\xff\xda".as_slice();
        assert!(scan(
            &[start, b"\xff", &segment(0xe0, b"JFIF\0"), &app1, end].concat()
        ));
        let exif = [b"Exif\0\0".as_slice(), &app1].concat();
        assert!(!scan(&[start, &segment(0xe1, &exif), end].concat()));
        assert!(!scan(&[start, &segment(0xfe, &packet), end].concat()));
        assert!(!scan(&[start, end, &app1].concat()));
        assert!(!scan(&[start, b"\xff\xd9", start, &app1, end].concat()));
        assert!(!scan(&[b"\x89PNG".as_slice(), &app1].concat()));
    }

    #[test]
    fn rejects_invalid_and_interrupted_marker_reads() {
        for bytes in [
            b"\xff\xd8\xff\xe1\x00\x01".as_slice(),
            b"\xff\xd8\xff\xe1\xff\xff",
            b"\xff\xd8\xff\xff",
            b"\xff\xd8\x00\x01",
        ] {
            assert!(has_auxiliary_data(bytes, &Cancel::default()).is_err());
        }
        let cancel = Cancel::default();
        cancel.stop();
        assert!(has_auxiliary_data(b"\xff\xd8\xff\xda".as_slice(), &cancel).is_err());
    }
}
