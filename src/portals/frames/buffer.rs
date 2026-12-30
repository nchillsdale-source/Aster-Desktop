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
    file: File,
    width: i32,
    height: i32,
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
            file,
            width,
            height,
            scratch: Vec::new(),
        })
    }

    pub fn attach(&self, frame: &Image, first: bool) {
        frame.attach_buffer(&self.object);
        // This is the same, unmodified wl_buffer between captures.
        if first {
            frame.damage_buffer(0, 0, self.width, self.height);
        }
    }

    pub fn len(&self) -> usize {
        (self.width * self.height * 4) as usize
    }

    pub fn frame(&self, transform: Transform, rgba: Vec<u8>) -> Result<Frame> {
        let (width, height) = dimensions(transform, self.width as u32, self.height as u32)?;
        Ok(Frame {
            width,
            height,
            rgba,
        })
    }

    pub fn read_region(&self, region: Region, cancel: &AtomicBool) -> Result<Frame> {
        read_region(
            &self.file,
            (self.width as u32, self.height as u32),
            region,
            cancel,
        )
    }

    pub fn read(
        &mut self,
        transform: Transform,
        mut storage: Vec<u8>,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>> {
        let len = self.len();
        ensure(&mut storage, len)?;
        if transform == Transform::Normal {
            self.file
                .read_exact_at(&mut storage, 0)
                .map_err(|_| FAILED)?;
            normalize_alpha(&mut storage);
        } else {
            ensure(&mut self.scratch, len)?;
            self.file
                .read_exact_at(&mut self.scratch, 0)
                .map_err(|_| FAILED)?;
            orient(
                &self.scratch,
                &mut storage,
                transform,
                self.width as u32,
                self.height as u32,
                cancel,
            )?;
        }
        Ok(storage)
    }
}

/// The compositor still owns a full-size shared buffer. Read just the
/// selected byte ranges into a tightly packed private image. In particular
/// no neighbouring pixels can be sampled when scaling the result.
fn read_region(
    file: &File,
    size: (u32, u32),
    ((x, y, width, height), original): Region,
    cancel: &AtomicBool,
) -> Result<Frame> {
    check(cancel)?;
    let (w, h) = size;
    if size != original
        || width == 0
        || height == 0
        || width > w
        || height > h
        || x > w - width
        || y > h - height
    {
        return Err(CHANGED);
    }
    // Constraints::layout has already bounded the entire source to 128 MiB.
    let stride = u64::from(w) * 4;
    let start = u64::from(y) * stride + u64::from(x) * 4;
    let row = width as usize * 4;
    let mut rgba = Vec::new();
    ensure(&mut rgba, row * height as usize)?;
    if width == w {
        file.read_exact_at(&mut rgba, start).map_err(|_| FAILED)?;
    } else {
        for (index, dest) in rgba.chunks_exact_mut(row).enumerate() {
            check(cancel)?;
            file.read_exact_at(dest, start + stride * index as u64)
                .map_err(|_| FAILED)?;
        }
    }
    normalize_alpha(&mut rgba);
    Ok(Frame {
        width,
        height,
        rgba,
    })
}

// Captures are opaque. The X component of XBGR is unspecified,
// and toplevel alpha has already been premultiplied over black.
fn normalize_alpha(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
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
    use Transform::*;
    let (w, h) = dimensions(transform, width, height)?;
    let src = input.as_chunks::<4>().0;
    let dest = output.as_chunks_mut::<4>().0;
    for y in 0..h {
        check(cancel)?;
        for x in 0..w {
            let (u, v) = match transform {
                Normal => (x, y),
                Transform::_90 => (y, height - 1 - x),
                Transform::_180 => (width - 1 - x, height - 1 - y),
                Transform::_270 => (width - 1 - y, x),
                Flipped => (width - 1 - x, y),
                Flipped90 => (y, x),
                Flipped180 => (x, height - 1 - y),
                Flipped270 => (width - 1 - y, height - 1 - x),
                _ => return Err(UNSUPPORTED),
            };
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
    fn picture_crop_reads_only_the_selected_row_spans() {
        let file = tempfile::tempfile().unwrap();
        let stop = AtomicBool::new(false);
        let source = (6, 4);
        let image = (0..24).flat_map(|n| [n, 21, 53, 0]).collect::<Vec<u8>>();
        file.write_all_at(&image, 0).unwrap();
        let crop = |bounds| read_region(&file, source, (bounds, source), &stop);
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
                read_region(&empty, size, region, &stop),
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
