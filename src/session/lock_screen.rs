//! Lock screen artwork and non-authentication preferences. The lock service
//! never opens source media, SVG, a settings document or a user-chosen path.
//! This module neither talks to a fingerprint reader nor makes PAM decisions.
use crate::{config, svg};
use gdk_pixbuf::{prelude::*, Colorspace, InterpType, Pixbuf, PixbufLoader};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Mutex,
};

pub(crate) const DEFAULT: &[u8] = include_bytes!("../../assets/lock-screen.png");
const IMAGE: &str = "lock-screen.png";
const LAYOUT: &str = "lock-hide-layout";
const LANGUAGE: &str = "lock-spanish";
const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PIXELS: i64 = 10_000_000;
const MAX_AXIS: i32 = 5120;
// Initial publication and a very early Settings visit can race after a restart.
static SNAPSHOT: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub show_layout: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { show_layout: true }
    }
}

#[derive(Clone)]
pub(crate) enum Picture {
    Default,
    Solid,
    Scene(&'static str),
    Local(PathBuf),
}

pub(crate) enum Failure {
    Picture,
    Save,
}

// The verified login supervisor created this directory with mktemp. Never
// create a replacement after logout or inherit a preview's injected path.
pub(crate) fn runtime() -> Option<PathBuf> {
    if cfg!(test) || !super::standalone() {
        return None;
    }
    let path = PathBuf::from(std::env::var_os("ASTER_SESSION_DIR")?);
    let uid = unsafe { libc::getuid() };
    let parent = PathBuf::from(format!("/run/user/{uid}"));
    let suffix = path.file_name()?.to_str()?.strip_prefix("aster.session.")?;
    let meta = fs::symlink_metadata(&path).ok()?;
    (path.parent()? == parent
        && suffix.len() == 8
        && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
        && meta.is_dir()
        && meta.uid() == uid
        && meta.mode() & 0o077 == 0)
        .then_some(path)
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn marker(dir: &Path, name: &str, present: bool) -> io::Result<()> {
    let path = dir.join(name);
    if present {
        config::write_bytes(&path, b"1\n")
    } else {
        remove(&path)
    }
}

pub(crate) fn set_spanish(spanish: bool) {
    if let Some(dir) = runtime() {
        let _ = marker(&dir, LANGUAGE, spanish);
    }
}

pub(crate) fn save_layout(show_layout: bool) -> io::Result<bool> {
    config::save("lock-screen", &Preferences { show_layout })?;
    Ok(runtime().is_none_or(|dir| marker(&dir, LAYOUT, !show_layout).is_ok()))
}

pub(crate) fn initialize(spanish: bool) {
    let Some(dir) = runtime() else {
        return;
    };
    set_spanish(spanish);
    let prefs: Preferences = config::load("lock-screen");
    let _ = marker(&dir, LAYOUT, !prefs.show_layout);
    // Slow profile reads are outside both the GTK thread and lock path.
    glib::MainContext::default().spawn_local(async move {
        let _ = gio::spawn_blocking(move || {
            let Ok(_guard) = SNAPSHOT.lock() else {
                return;
            };
            let saved = saved_picture(&config::directory())
                .ok()
                .filter(|data| valid_snapshot(data));
            let _ = publish(&dir, saved.as_deref());
        })
        .await;
    });
}

fn publish(dir: &Path, bytes: Option<&[u8]>) -> io::Result<()> {
    let target = dir.join(IMAGE);
    if let Some(bytes) = bytes {
        if let Err(error) = config::write_bytes(&target, bytes) {
            // A stale personal image must not outlive a replacement.
            let _ = remove(&target);
            return Err(error);
        }
        Ok(())
    } else {
        remove(&target)
    }
}

// A saved picture is Aster's private copy. A photo selected explicitly
// for import may be on shared media and has separate checks below.
fn saved_picture(root: &Path) -> io::Result<Vec<u8>> {
    let profile = config::ProfileDir::open(root, 0, false)?;
    config::read_private_bytes(&profile.path().join(IMAGE), MAX_BYTES)
}

fn read_bounded(path: &Path) -> io::Result<Vec<u8>> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_NOCTTY)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

// A broken profile must not send a tiny compressed decompression bomb to
// the locker. All Aster-generated snapshots have an opaque RGB PNG header.
fn snapshot_size(bytes: &[u8]) -> Option<(i32, i32)> {
    if bytes.len() as u64 > MAX_BYTES
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        || bytes.get(24..29)? != [8, 2, 0, 0, 0]
    {
        return None;
    }
    let w = i32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h = i32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    ((1..=MAX_AXIS).contains(&w)
        && (1..=MAX_AXIS).contains(&h)
        && i64::from(w) * i64::from(h) <= MAX_PIXELS)
        .then_some((w, h))
}

fn valid_snapshot(mut bytes: &[u8]) -> bool {
    snapshot_size(bytes).is_some() && cairo::ImageSurface::create_from_png(&mut bytes).is_ok()
}

pub(crate) fn current_preview() -> Option<Vec<u8>> {
    saved_picture(&config::directory())
        .ok()
        .and_then(|data| thumbnail(&data))
        .or_else(|| thumbnail(DEFAULT))
}

fn thumbnail(mut bytes: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = snapshot_size(bytes)?;
    let image = cairo::ImageSurface::create_from_png(&mut bytes).ok()?;
    let scale = 720.0 / f64::from(w.max(h));
    let target = cairo::ImageSurface::create(
        cairo::Format::Rgb24,
        (f64::from(w) * scale).round().max(1.) as i32,
        (f64::from(h) * scale).round().max(1.) as i32,
    )
    .ok()?;
    let ctx = cairo::Context::new(&target).ok()?;
    ctx.scale(scale, scale);
    ctx.set_source_surface(&image, 0., 0.).ok()?;
    ctx.source().set_extend(cairo::Extend::Pad);
    ctx.paint().ok()?;
    let mut out = Vec::new();
    target.write_to_png(&mut out).ok()?;
    Some(out)
}

/// Preserve aspect ratio and the full 3440 × 1440 desktop. A bounded PNG
/// keeps lock startup predictable, including on machines with multiple GPUs.
fn bounded_size(w: i32, h: i32) -> Option<(i32, i32)> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let scale = (MAX_PIXELS as f64 / (f64::from(w) * f64::from(h)))
        .sqrt()
        .min(f64::from(MAX_AXIS) / f64::from(w.max(h)))
        .min(1.);
    Some(((f64::from(w) * scale) as i32, (f64::from(h) * scale) as i32))
        .filter(|(w, h)| *w > 0 && *h > 0)
}

fn custom_picture(bytes: &[u8]) -> Option<Vec<u8>> {
    // Select the decoder from the signature. Renamed SVG, animated GIF and
    // arbitrary external loaders must never be entered through this chooser.
    let format = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "jpeg"
    } else {
        return None;
    };
    let decoder = PixbufLoader::with_type(format).ok()?;
    let valid = Rc::new(Cell::new(false));
    let accepted = valid.clone();
    decoder.connect_size_prepared(move |loader, w, h| {
        if w > 0 && h > 0 && w.max(h) <= 32768 && i64::from(w) * i64::from(h) <= 48_000_000 {
            accepted.set(true);
        } else {
            loader.set_size(1, 1);
        }
    });
    let wrote = decoder.write(bytes);
    decoder.close().ok()?;
    wrote.ok()?;
    if !valid.get() {
        return None;
    }
    let pixels = decoder.pixbuf()?.apply_embedded_orientation()?;
    let (w, h) = bounded_size(pixels.width(), pixels.height())?;
    // A new opaque surface strips orientation and all original metadata.
    let out = Pixbuf::new(Colorspace::Rgb, false, 8, w, h)?;
    out.fill(0x151823ff);
    pixels.composite(
        &out,
        0,
        0,
        w,
        h,
        0.,
        0.,
        f64::from(w) / f64::from(pixels.width()),
        f64::from(h) / f64::from(pixels.height()),
        InterpType::Bilinear,
        255,
    );
    out.save_to_bufferv("png", &[("compression", "2")]).ok()
}

impl Picture {
    fn prepare(&self, size: (i32, i32)) -> Option<Vec<u8>> {
        match self {
            Self::Default => Some(DEFAULT.to_vec()),
            Self::Solid => {
                let image = Pixbuf::new(Colorspace::Rgb, false, 8, 1, 1)?;
                image.fill(0x151823ff);
                image.save_to_bufferv("png", &[]).ok()
            }
            Self::Scene(xml) => svg::lock_snapshot(xml, bounded_size(size.0, size.1)?).ok(),
            Self::Local(path) => custom_picture(&read_bounded(path).ok()?),
        }
    }

    pub(crate) fn save(self, size: (i32, i32)) -> Result<bool, Failure> {
        let data = self.prepare(size).ok_or(Failure::Picture)?;
        snapshot_size(&data).ok_or(Failure::Picture)?;
        let _guard = SNAPSHOT.lock().map_err(|_| Failure::Save)?;
        let profile =
            config::ProfileDir::open(&config::directory(), 0, true).map_err(|_| Failure::Save)?;
        let path = profile.path().join(IMAGE);
        let reset = matches!(self, Self::Default);
        if reset {
            remove(&path)
        } else {
            config::write_bytes(&path, &data)
        }
        .map_err(|_| Failure::Save)?;
        let ready =
            runtime().is_none_or(|dir| publish(&dir, (!reset).then_some(data.as_slice())).is_ok());
        Ok(ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_pictures_require_a_private_copy_in_a_trusted_profile() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let file = root.join(IMAGE);
        let second_name = root.join("shared.png");
        config::write_bytes(&file, DEFAULT).unwrap();
        assert_eq!(saved_picture(root).unwrap(), DEFAULT);
        fs::hard_link(&file, &second_name).unwrap();
        assert!(saved_picture(root).is_err());
        fs::remove_file(second_name).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(saved_picture(root).is_err());
        assert_eq!(read_bounded(&file).unwrap(), DEFAULT);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        fs::set_permissions(root, fs::Permissions::from_mode(0o770)).unwrap();
        assert!(saved_picture(root).is_err());
    }

    #[test]
    fn bundled_lock_wallpapers_are_bounded_still_pngs() {
        assert!(valid_snapshot(DEFAULT));
        assert!(thumbnail(DEFAULT).is_some());
        let size = (3440, 1440);
        for xml in [
            include_str!("../../assets/wallpapers/prismflow-still.svg"),
            include_str!("../../assets/wallpapers/jellylight-still.svg"),
            crate::svg::OVERTONE,
            crate::svg::UMBRA,
        ] {
            let bytes = Picture::Scene(xml).prepare(size).unwrap();
            assert_eq!(snapshot_size(&bytes), Some(size));
            assert!(valid_snapshot(&bytes));
            assert!(thumbnail(&bytes).is_some());
        }
        let solid = Picture::Solid.prepare(size).unwrap();
        assert_eq!(snapshot_size(&solid), Some((1, 1)));
        assert!(valid_snapshot(&solid));
        let (w, h) = bounded_size(7680, 4320).unwrap();
        assert!(w >= 3440 && h >= 1440);
        assert!(i64::from(w) * i64::from(h) <= MAX_PIXELS);
        assert_eq!(bounded_size(3440, 1440), Some(size));
        assert!(bounded_size(i32::MAX, 1).is_none());
    }

    #[test]
    fn picture_import_removes_metadata_and_refuses_redirects() {
        let temp = tempfile::tempdir().unwrap();
        let image = Pixbuf::new(Colorspace::Rgb, true, 8, 10, 15).unwrap();
        image.fill(0x40ad6677);
        let file = temp.path().join("source image (1)");
        let marker = "private thumbnail title";
        let data = image
            .save_to_bufferv("png", &[("tEXt::Title", marker)])
            .unwrap();
        assert!(data
            .windows(marker.len())
            .any(|part| part == marker.as_bytes()));
        fs::write(&file, data).unwrap();
        let copied = Picture::Local(file.clone()).prepare((3440, 1440)).unwrap();
        assert!(!copied
            .windows(marker.len())
            .any(|part| part == marker.as_bytes()));
        assert_eq!(snapshot_size(&copied), Some((10, 15)));
        assert!(valid_snapshot(&copied));
        let jpeg = image.save_to_bufferv("jpeg", &[("quality", "88")]).unwrap();
        assert_eq!(
            snapshot_size(&custom_picture(&jpeg).unwrap()),
            Some((10, 15))
        );
        let link = temp.path().join("not-a-picture.png");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(read_bounded(&link).is_err());
        assert!(read_bounded(temp.path()).is_err());
        assert!(custom_picture(b"<svg/>").is_none());
        assert!(custom_picture(b"\xff\xd8\xff").is_none());
        assert!(custom_picture(b"\x89PNG\r\n\x1a\n").is_none());
        File::create(&file).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert!(read_bounded(&file).is_err());
    }

    #[test]
    fn damaged_settings_never_disable_the_locker_or_retain_old_picture() {
        assert!(
            serde_json::from_str::<Preferences>("{}")
                .unwrap()
                .show_layout
        );
        assert!(
            !serde_json::from_str::<Preferences>(r#"{"show_layout":false}"#)
                .unwrap()
                .show_layout
        );
        let mut bad = DEFAULT.to_vec();
        bad[16..20].copy_from_slice(&100_000_u32.to_be_bytes());
        assert!(!valid_snapshot(&bad));
        assert!(thumbnail(&bad).is_none());
        assert!(!valid_snapshot(&DEFAULT[..40]));
        let temp = tempfile::tempdir().unwrap();
        let runtime = temp.path();
        let copy = runtime.join(IMAGE);
        publish(runtime, Some(DEFAULT)).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), DEFAULT);
        assert_eq!(fs::metadata(&copy).unwrap().mode() & 0o777, 0o600);
        for marker_file in [LAYOUT, LANGUAGE] {
            marker(runtime, marker_file, true).unwrap();
            assert!(runtime.join(marker_file).is_file());
            marker(runtime, marker_file, false).unwrap();
            assert!(!runtime.join(marker_file).exists());
        }
        // A failed replacement must not keep displaying an older photo.
        let collision = copy.with_added_extension(format!("{}.tmp", std::process::id()));
        fs::create_dir(&collision).unwrap();
        assert!(publish(runtime, Some(DEFAULT)).is_err());
        assert!(!copy.exists());
        publish(runtime, None).unwrap();
    }
}
