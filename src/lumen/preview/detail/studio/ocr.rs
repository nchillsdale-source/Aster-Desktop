//! One local, revocable job per explicit Read Text action. The child has
//! neither a screen connection nor access to the user's home. OCR receives
//! the actual edited area, including any masks, before it can examine pixels.
use super::{
    super::{
        super::{process, Result},
        plan::{Image, Plan, Rect},
        Cancel,
    },
    Language,
};
use std::{fs::File, io::Write, os::fd::FromRawFd, path::Path};

const LIMIT: &str = "Text recognition exceeded its limit. Try a smaller area.";
const FAILED: &str = "Could not read the text. Try a clearer area or another language.";
const INSTALL: &str = "Install tesseract-libs and the language pack for the selected language.";
const EMPTY: &str = "No text found. Select a clearer block of text or change the language.";
const MAX_PIXELS: i32 = 16_777_216;

fn model(language: Language) -> Result<&'static str> {
    let code = language.code();
    if code.contains("eng") && !Path::new("/usr/share/tesseract/tessdata/eng.traineddata").is_file()
    {
        return Err("English text recognition needs tesseract-langpack-eng.");
    }
    if code.contains("spa") && !Path::new("/usr/share/tesseract/tessdata/spa.traineddata").is_file()
    {
        return Err("Spanish text recognition needs tesseract-langpack-spa.");
    }
    Ok(code)
}

/// Make a plain grayscale image on white. Upscale smaller selections to
/// help small interface fonts. Resampling happens *after* the region has
/// been clipped and masked, so no neighboring text bleeds into the input.
fn grayscale(image: &Image, cancel: &Cancel) -> Result<(i32, i32, Vec<u8>)> {
    let scale = if image.width <= 2048 && image.height <= 1024 {
        2
    } else {
        1
    };
    let (w, h) = (image.width * scale, image.height * scale);
    let mut data = Vec::with_capacity((w * h) as usize);
    let mut total = 0u64;
    for row in image.pixels().chunks_exact(image.width as usize) {
        if cancel.stopped() {
            return Err(FAILED);
        }
        let start = data.len();
        for pixel in row {
            let [r, g, b, a] = pixel.map(u32::from);
            let gray = (77 * r + 150 * g + 29 * b + 128) >> 8;
            let value = ((gray * a + 255 * (255 - a) + 127) / 255) as u8;
            total += u64::from(value);
            data.push(value);
            if scale == 2 {
                data.push(value);
            }
        }
        if scale == 2 {
            data.extend_from_within(start..);
        }
    }
    // Dark terminals often yield much clearer lines after inversion.
    if total < (image.width * image.height) as u64 * 118 {
        data.iter_mut().for_each(|v| *v = !*v);
    }
    Ok((w, h, data))
}

fn parse(bytes: &[u8]) -> Result<String> {
    match bytes.split_first() {
        Some((b'?', _)) => Err(INSTALL),
        Some((b'=', output)) => {
            let decoded = std::str::from_utf8(output).map_err(|_| FAILED)?;
            let text = decoded
                .trim()
                .chars()
                .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
                .collect::<String>();
            if text.trim().is_empty() {
                Err(EMPTY)
            } else {
                Ok(text)
            }
        }
        _ => Err(FAILED),
    }
}

pub(in crate::lumen::preview::detail) fn recognize(
    source: &Image,
    mut plan: Plan,
    selection: Rect,
    language: Language,
    cancel: &Cancel,
) -> Result<String> {
    let region = plan.region.crop(selection).ok_or(FAILED)?;
    if cancel.stopped() {
        return Err(FAILED);
    }
    if region.width * region.height > MAX_PIXELS {
        return Err(LIMIT);
    }
    let code = model(language)?;
    plan.set(region);
    let (w, h, pixels) = grayscale(&plan.render(source)?, cancel)?;
    if cancel.stopped() {
        return Err(FAILED);
    }
    // SAFETY: A successful memfd_create returns one owned, anonymous
    // descriptor, closed on drop. The reader in process::launch reopens it
    // read-only at offset zero and the temporary handle is never named.
    let mut input = unsafe {
        let fd = libc::memfd_create(c"aster-text".as_ptr(), libc::MFD_CLOEXEC);
        if fd < 0 {
            return Err(FAILED);
        }
        File::from_raw_fd(fd)
    };
    input.write_all(&pixels).map_err(|_| FAILED)?;
    drop(pixels);
    if cancel.stopped() {
        return Err(FAILED);
    }
    let bytes = process::ocr(
        &input,
        &[
            "-I",
            "-B",
            "-S",
            "-c",
            include_str!("recognize.py"),
            &w.to_string(),
            &h.to_string(),
            code,
        ],
        cancel,
    )?;
    parse(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lumen::preview::{detail::plan::Mark, Pixels};

    #[test]
    fn recognition_receives_only_the_final_selected_pixels() {
        let prepare = |hidden: [u8; 4]| {
            let mut data = [255; 4].repeat(60 * 15);
            data[..4].copy_from_slice(&hidden);
            data[10 * 4..11 * 4].copy_from_slice(&hidden);
            let image = Image::new(Pixels {
                width: 60,
                height: 15,
                channels: 4,
                data,
            });
            let mut plan = Plan::new(&image);
            plan.mark(
                Mark::Redact,
                Rect {
                    x: 10,
                    y: 0,
                    width: 1,
                    height: 1,
                },
            );
            let cut = plan
                .region
                .crop(Rect {
                    x: 10,
                    y: 0,
                    width: 25,
                    height: 10,
                })
                .unwrap();
            plan.set(cut);
            grayscale(&plan.render(&image).unwrap(), &Cancel::default()).unwrap()
        };
        let (w, h, pixels) = prepare([254, 233, 34, 144]);
        assert_eq!(pixels, prepare([77, 89, 243, 255]).2);
        assert_eq!((w, h), (50, 20));
        assert_eq!(&pixels[..4], &[0, 0, 255, 255]);
        assert_eq!(pixels.iter().filter(|v| **v == 0).count(), 4);
    }

    #[test]
    fn terminal_backgrounds_are_inverted_after_selection_and_scaling() {
        let source = Image::new(Pixels {
            width: 3,
            height: 1,
            channels: 4,
            data: vec![0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255],
        });
        let (w, h, output) = grayscale(&source, &Cancel::default()).unwrap();
        assert_eq!((w, h), (6, 2));
        assert_eq!(output, [255, 255, 0, 0, 255, 255].repeat(2));
    }

    #[test]
    fn response_protocol_requires_success_nonempty_and_utf8() {
        assert_eq!(
            parse("= Hóla\nprivado\0\n".as_bytes()),
            Ok("Hóla\nprivado".to_owned())
        );
        assert_eq!(parse(b"?"), Err(INSTALL));
        assert_eq!(parse(b"="), Err(EMPTY));
        assert_eq!(parse(b"=\n \t"), Err(EMPTY));
        for invalid in [b"non-text".as_slice(), b"!", b"=\xff"] {
            assert_eq!(parse(invalid), Err(FAILED));
        }
    }

    #[test]
    fn canceled_or_empty_selections_do_not_start_recognition() {
        let image = Image::new(Pixels {
            width: 1,
            height: 1,
            channels: 4,
            data: vec![255; 4],
        });
        let area = Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        let cancel = Cancel::default();
        assert!(recognize(
            &image,
            Plan::new(&image),
            Rect { width: 0, ..area },
            Language::English,
            &cancel
        )
        .is_err());
        cancel.stop();
        assert!(recognize(&image, Plan::new(&image), area, Language::English, &cancel).is_err());
        assert!(grayscale(&image, &cancel).is_err());
    }
}
