//! Read the shared buffer only after the frame's ready event. pread keeps
//! the compositor's writable memory separate from Rust slices, including
//! during teardown and cancellation.
use super::{check, AtomicBool, Frame, Image, Model, Region, Result, CHANGED, FAILED, UNSUPPORTED};
use std::{
    fs::File,
    os::{
        fd::{AsFd, AsRawFd, FromRawFd},
        unix::fs::FileExt,
    },
};
use wayland_client::{
    protocol::{
        wl_buffer::WlBuffer,
        wl_output::Transform,
        wl_shm::{Format, WlShm},
    },
    QueueHandle,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Constraints {
    pub size: (u32, u32),
    format: Option<Format>,
}

impl Constraints {
    /// Aster advertises ABGR8888 (RGBA bytes) and XBGR8888, plus
    /// optional 10-bit formats. Use 8-bit output for PNG and video.
    pub fn advertise(&mut self, format: Format) {
        if format == Format::Abgr8888 || (self.format.is_none() && format == Format::Xbgr8888) {
            self.format = Some(format);
        }
    }

    fn layout(self) -> Result<(i32, i32, Format)> {
        let (width @ 1..=16_384, height @ 1..=16_384) = self.size else {
            return Err(UNSUPPORTED);
        };
        // Up to 8K UHD, with at most 128 MiB per shared buffer. The
        // geometry and pitch must also fit the signed wl_shm fields.
        if width * height > 32 * 1024 * 1024 {
            return Err(UNSUPPORTED);
        }
        Ok((width as i32, height as i32, self.format.ok_or(UNSUPPORTED)?))
    }
}

pub(super) struct Buffer {
    pub object: WlBuffer,
    pub reader: Reader,
}

/// Separating the backing file from the Wayland object lets the same
/// read path cover screenshots, live views and recordings.
pub(super) struct Reader {
    file: File,
    size: (u32, u32),
    scratch: Vec<u8>,
}

impl Buffer {
    pub fn new(shm: &WlShm, params: Constraints, qh: &QueueHandle<Model>) -> Result<Self> {
        let (width, height, format) = params.layout()?;
        let stride = width * 4;
        let len = stride * height;
        // SAFETY: name is a static C string. A successful memfd_create
        // returns one owned descriptor, immediately handed off to File.
        let fd = unsafe {
            libc::memfd_create(
                c"aster-capture".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
            )
        };
        if fd < 0 {
            return Err(FAILED);
        }
        // SAFETY: nonnegative, newly created fd; no other owner.
        let file = unsafe { File::from_raw_fd(fd) };
        file.set_len(len as u64).map_err(|_| FAILED)?;
        let seals = libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
        // SAFETY: this is a live descriptor; F_ADD_SEALS takes an int.
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals) } < 0 {
            return Err(FAILED);
        }
        let pool = shm.create_pool(file.as_fd(), len, qh, ());
        let object = pool.create_buffer(0, width, height, stride, format, qh, ());
        pool.destroy();
        Ok(Self {
            object,
            reader: Reader::new(file, params.size),
        })
    }

    pub fn attach(&self, frame: &Image, first: bool) {
        frame.attach_buffer(&self.object);
        // This is the same, unmodified wl_buffer between captures.
        if first {
            let (w, h) = self.reader.size;
            frame.damage_buffer(0, 0, w as i32, h as i32);
        }
    }
}

impl Reader {
    pub fn new(file: File, size: (u32, u32)) -> Self {
        Self {
            file,
            size,
            scratch: Vec::new(),
        }
    }

    /// Pack a selection before it leaves the capture worker. For rotated
    /// outputs the two opposite corners bound a rectangle in the raw
    /// buffer. Read and rotate only that rectangle, never its neighbours.
    pub fn read(
        &mut self,
        transform: Transform,
        region: Option<Region>,
        mut storage: Vec<u8>,
        cancel: &AtomicBool,
        unchanged: bool,
    ) -> Result<Frame> {
        check(cancel)?;
        let (w, h) = self.size;
        let oriented = dimensions(transform, w, h)?;
        let ((x, y, width, height), original) =
            region.unwrap_or(((0, 0, oriented.0, oriented.1), oriented));
        if original != oriented
            || width == 0
            || height == 0
            || width > oriented.0
            || height > oriented.1
            || x > oriented.0 - width
            || y > oriented.1 - height
        {
            return Err(CHANGED);
        }
        if !unchanged {
            // Constraints::layout bounds the source and every selection
            // within it to 128 MiB. Reuse the encoder's spare allocation.
            let len = (width * height * 4) as usize;
            ensure(&mut storage, len)?;
            if transform == Transform::Normal {
                read_rows(
                    &self.file,
                    w,
                    (x, y, width),
                    &mut storage,
                    cancel,
                    normalize_alpha,
                )?;
            } else {
                let a = source_point(transform, w, h, x, y)?;
                let b = source_point(transform, w, h, x + width - 1, y + height - 1)?;
                let columns = a.0.abs_diff(b.0) + 1;
                let rows = a.1.abs_diff(b.1) + 1;
                ensure(&mut self.scratch, len)?;
                read_rows(
                    &self.file,
                    w,
                    (a.0.min(b.0), a.1.min(b.1), columns),
                    &mut self.scratch,
                    cancel,
                    |_| {}, // orient sets the alpha while copying.
                )?;
                orient(
                    &self.scratch,
                    &mut storage,
                    transform,
                    columns,
                    rows,
                    cancel,
                )?;
            }
            check(cancel)?;
        }
        Ok(Frame {
            width,
            height,
            rgba: storage,
        })
    }
}

/// Contiguous selections, including whole screens, require one pread.
/// Otherwise read the selected bytes from each row into packed storage.
fn read_rows(
    file: &File,
    stride: u32,
    (x, y, columns): (u32, u32, u32),
    dest: &mut [u8],
    cancel: &AtomicBool,
    finish: impl Fn(&mut [u8]),
) -> Result<()> {
    let start = (u64::from(y) * u64::from(stride) + u64::from(x)) * 4;
    if columns == stride {
        file.read_exact_at(dest, start).map_err(|_| FAILED)?;
        finish(dest);
    } else {
        for (index, row) in dest.chunks_exact_mut(columns as usize * 4).enumerate() {
            check(cancel)?;
            file.read_exact_at(row, start + u64::from(stride) * 4 * index as u64)
                .map_err(|_| FAILED)?;
            finish(row);
        }
    }
    Ok(())
}

// Captures are opaque. The X component of XBGR is unspecified,
// and toplevel alpha has already been premultiplied over black.
fn normalize_alpha(rgba: &mut [u8]) {
    // Work four pixels at a time even in size-optimized builds. A clipped
    // row can start unaligned and can end with one to three extra pixels.
    const ALPHA: u128 = 0xff00_0000_ff00_0000_ff00_0000_ff00_0000;
    let (blocks, tail) = rgba.as_chunks_mut::<16>();
    for block in blocks {
        *block = (u128::from_le_bytes(*block) | ALPHA).to_le_bytes();
    }
    for pixel in tail.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
}

fn ensure(bytes: &mut Vec<u8>, len: usize) -> Result<()> {
    bytes
        .try_reserve_exact(len.saturating_sub(bytes.len()))
        .map_err(|_| FAILED)?;
    bytes.resize(len, 0);
    Ok(())
}

pub(super) fn dimensions(transform: Transform, width: u32, height: u32) -> Result<(u32, u32)> {
    use Transform::*;
    match transform {
        Normal | Transform::_180 | Flipped | Flipped180 => Ok((width, height)),
        Transform::_90 | Transform::_270 | Flipped90 | Flipped270 => Ok((height, width)),
        _ => Err(UNSUPPORTED),
    }
}

#[inline]
fn source_point(
    transform: Transform,
    width: u32,
    height: u32,
    x: u32,
    y: u32,
) -> Result<(u32, u32)> {
    use Transform::*;
    Ok(match transform {
        Normal => (x, y),
        Transform::_90 => (y, height - 1 - x),
        Transform::_180 => (width - 1 - x, height - 1 - y),
        Transform::_270 => (width - 1 - y, x),
        Flipped => (width - 1 - x, y),
        Flipped90 => (y, x),
        Flipped180 => (x, height - 1 - y),
        Flipped270 => (width - 1 - y, height - 1 - x),
        _ => return Err(UNSUPPORTED),
    })
}

/// The frame transform describes what was applied to the captured buffer.
/// Undo that transform to recover the desktop as seen by the user. Keep
/// every physical pixel, swapping axes without resampling for quarter turns.
fn orient(
    input: &[u8],
    output: &mut [u8],
    transform: Transform,
    width: u32,
    height: u32,
    cancel: &AtomicBool,
) -> Result<()> {
    let (w, h) = dimensions(transform, width, height)?;
    let src = input.as_chunks::<4>().0;
    let dest = output.as_chunks_mut::<4>().0;
    for y in 0..h {
        check(cancel)?;
        for x in 0..w {
            let (u, v) = source_point(transform, width, height, x, y)?;
            let [r, g, b, _] = src[(v * width + u) as usize];
            dest[(y * w + x) as usize] = [r, g, b, 255];
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_selection_matches_the_full_oriented_frame_and_reuses_storage() {
        let file = tempfile::tempfile().unwrap();
        let stop = AtomicBool::new(false);
        let src = (0..20)
            .flat_map(|n| [n, n + 1, n + 2, 0])
            .collect::<Vec<_>>();
        file.write_all_at(&src, 0).unwrap();
        let mut reader = Reader::new(file, (5, 4));
        let mut spare = vec![0; src.len()];
        let pointer = spare.as_ptr();
        for transform in [
            Transform::Normal,
            Transform::_90,
            Transform::_180,
            Transform::_270,
            Transform::Flipped,
            Transform::Flipped90,
            Transform::Flipped180,
            Transform::Flipped270,
        ] {
            let full = reader
                .read(transform, None, Vec::new(), &stop, false)
                .unwrap();
            let (w, h) = (full.width, full.height);
            for y in 0..h {
                for x in 0..w {
                    for height in 1..=h - y {
                        for width in 1..=w - x {
                            let region = Some(((x, y, width, height), (w, h)));
                            let patch =
                                reader.read(transform, region, spare, &stop, false).unwrap();
                            assert_eq!((patch.width, patch.height), (width, height));
                            assert_eq!(patch.rgba.as_ptr(), pointer);
                            assert_eq!(patch.rgba.len(), (width * height * 4) as usize);
                            for (i, row) in patch.rgba.chunks_exact(width as usize * 4).enumerate()
                            {
                                let start = (4 * ((y + i as u32) * w + x)) as usize;
                                assert_eq!(row, &full.rgba[start..start + row.len()]);
                            }
                            spare = patch.rgba;
                        }
                    }
                }
            }
        }
        // A timeout may leave the compositor writing into the buffer.
        // Even an empty file must return the original spare untouched.
        reader.file.set_len(0).unwrap();
        let same = reader
            .read(
                Transform::Normal,
                Some(((0, 0, 3, 2), (5, 4))),
                spare,
                &stop,
                true,
            )
            .unwrap();
        assert_eq!((same.width, same.height), (3, 2));
        assert_eq!(same.rgba.as_ptr(), pointer);
        assert_eq!(same.rgba, [0, 1, 2, 255]);
    }

    #[test]
    fn picture_crop_reads_only_the_selected_row_spans() {
        let file = tempfile::tempfile().unwrap();
        let stop = AtomicBool::new(false);
        let source = (6, 4);
        let image = (0..24).flat_map(|n| [n, 21, 53, 0]).collect::<Vec<u8>>();
        file.write_all_at(&image, 0).unwrap();
        let mut reader = Reader::new(file.try_clone().unwrap(), source);
        let mut crop = |bounds| {
            reader.read(
                Transform::Normal,
                Some((bounds, source)),
                Vec::new(),
                &stop,
                false,
            )
        };
        for (bounds, expected) in [
            ((0, 0, 1, 1), vec![0]),
            ((5, 3, 1, 1), vec![23]),
            ((2, 1, 2, 2), vec![8, 9, 14, 15]),
            ((0, 2, 6, 1), vec![12, 13, 14, 15, 16, 17]),
            ((1, 1, 1, 3), vec![7, 13, 19]),
            ((0, 0, 6, 4), (0..24).collect()),
        ] {
            let frame = crop(bounds).unwrap();
            assert_eq!((frame.width, frame.height), (bounds.2, bounds.3));
            assert_eq!(
                frame.rgba,
                expected
                    .into_iter()
                    .flat_map(|r| [r, 21, 53, 255])
                    .collect::<Vec<u8>>()
            );
        }
        // Deliberately truncate after the final selected byte. An
        // accidental full-frame or full-row read would hit EOF.
        file.set_len(16 * 4).unwrap();
        assert_eq!(crop((2, 1, 2, 2)).unwrap().rgba.len(), 16);
        assert!(matches!(crop((2, 1, 3, 2)), Err(FAILED)));
        stop.store(true, std::sync::atomic::Ordering::Release);
        assert!(matches!(crop((2, 1, 2, 2)), Err(super::super::CANCELLED)));
    }

    #[test]
    fn picture_crop_rejects_resized_and_invalid_sources_before_io() {
        let empty = tempfile::tempfile().unwrap();
        let stop = AtomicBool::new(false);
        let size = (3440, 1440);
        let mut reader = Reader::new(empty, size);
        for region in [
            ((0, 0, 1, 1), (1440, 3440)),
            ((0, 0, 1, 1), (1920, 1080)),
            ((0, 0, 0, 1), size),
            ((0, 0, 1, 0), size),
            ((3439, 1438, 2, 2), size),
            ((3438, 1439, 2, 2), size),
            ((u32::MAX, 0, 2, 2), size),
            ((0, u32::MAX, 2, 2), size),
            ((1, 1, u32::MAX, u32::MAX), size),
        ] {
            assert!(matches!(
                reader.read(Transform::Normal, Some(region), Vec::new(), &stop, false),
                Err(CHANGED)
            ));
        }
    }

    #[test]
    fn capture_rejects_invalid_or_unbounded_buffers() {
        let mut params = Constraints {
            size: (3440, 1440),
            format: None,
        };
        assert_eq!(params.layout(), Err(UNSUPPORTED));
        params.advertise(Format::Xbgr8888);
        params.advertise(Format::Abgr8888);
        params.advertise(Format::Xbgr8888);
        assert_eq!(params.layout(), Ok((3440, 1440, Format::Abgr8888)));
        for size in [(0, 32), (32, 0), (16384, 16384), (u32::MAX, u32::MAX)] {
            params.size = size;
            assert_eq!(params.layout(), Err(UNSUPPORTED));
        }
    }

    #[test]
    fn capture_preserves_all_pixels_and_normalizes_alpha() {
        let src = (1..=6).flat_map(|r| [r, 12, 48, 0]).collect::<Vec<_>>();
        let mut dest = [0u8; 24];
        let stop = AtomicBool::new(false);
        for (transform, result) in [
            (Transform::Normal, [1, 2, 3, 4, 5, 6]),
            (Transform::_90, [4, 1, 5, 2, 6, 3]),
            (Transform::_180, [6, 5, 4, 3, 2, 1]),
            (Transform::_270, [3, 6, 2, 5, 1, 4]),
            (Transform::Flipped, [3, 2, 1, 6, 5, 4]),
            (Transform::Flipped90, [1, 4, 2, 5, 3, 6]),
            (Transform::Flipped180, [4, 5, 6, 1, 2, 3]),
            (Transform::Flipped270, [6, 3, 5, 2, 4, 1]),
        ] {
            orient(&src, &mut dest, transform, 3, 2, &stop).unwrap();
            assert_eq!(dest.as_chunks::<4>().0, result.map(|r| [r, 12, 48, 255]));
        }
        stop.store(true, std::sync::atomic::Ordering::Release);
        assert!(orient(&src, &mut dest, Transform::_90, 3, 2, &stop).is_err());
    }
}
