// SPDX-License-Identifier: GPL-3.0-only
//! Track only ordinary, unparented floating windows. The display manager
//! supplies the profile, never a client or a filename from a window.
use super::{
    geometry::encode,
    placement::sequence,
    protocol::{Zone, valid_id},
    reopen::{History, Saved},
};
use crate::shell::{
    CosmicSurface, Shell, WorkspaceRestoreData,
    layout::{floating::TiledCorners, is_dialog},
};
use parking_lot::Mutex;
use smithay::{desktop::layer_map_for_output, output::Output};
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::PathBuf,
    sync::{Arc, mpsc},
};
use tracing::warn;

// Never re-read a destroyed Wayland role. This also distinguishes Aster
// tools while keeping their public application ID and icon unchanged.
#[derive(Default)]
struct Identity(Mutex<Option<String>>);

#[derive(Debug, Default)]
pub(in crate::shell) struct Recall {
    recent: History,
    writer: Option<Writer>,
}

#[derive(Debug)]
struct Writer {
    latest: Arc<Mutex<Option<History>>>,
    wake: mpsc::SyncSender<()>,
}

impl Recall {
    pub(super) fn load(&mut self) {
        let Some(dir) = env::var_os("ASTER_WINDOW_STATE_DIR").map(PathBuf::from) else {
            return;
        };
        if !dir.is_absolute() {
            return;
        }
        let open = || -> io::Result<_> {
            fs::DirBuilder::new()
                .mode(0o700)
                .recursive(true)
                .create(&dir)?;
            let meta = fs::symlink_metadata(&dir)?;
            if !meta.is_dir() || meta.uid() != rustix::process::geteuid().as_raw() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let path = dir.join("window-positions.json");
            let read = || -> io::Result<History> {
                let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
                let file = fs::File::options()
                    .read(true)
                    .custom_flags(flags.bits() as i32)
                    .open(&path)?;
                let meta = file.metadata()?;
                if !meta.is_file() || meta.len() > 192 * 1024 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let mut bytes = Vec::new();
                file.take(192 * 1024).read_to_end(&mut bytes)?;
                Ok(serde_json::from_slice::<History>(&bytes)?.validated())
            };
            match read() {
                Ok(saved) => self.recent = saved,
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => warn!(%e, "Ignoring unreadable Aster window placements"),
            }
            // A slow filesystem must never stall the display server. Keep
            // only the most recent pending snapshot during a burst of closes.
            let (wake, wait) = mpsc::sync_channel(1);
            let latest = Arc::new(Mutex::new(None::<History>));
            let pending = latest.clone();
            std::thread::Builder::new()
                .name("aster-placement".into())
                .spawn(move || {
                    while wait.recv().is_ok() {
                        let Some(history) = pending.lock().take() else {
                            continue;
                        };
                        let tmp =
                            dir.join(format!(".window-positions-{:016x}", rand::random::<u64>()));
                        let write = || -> io::Result<()> {
                            let mut file = fs::OpenOptions::new()
                                .write(true)
                                .create_new(true)
                                .mode(0o600)
                                .open(&tmp)?;
                            let result = file
                                .write_all(&serde_json::to_vec(&history)?)
                                .and_then(|_| fs::rename(&tmp, &path));
                            if result.is_err() {
                                let _ = fs::remove_file(&tmp);
                            }
                            result
                        };
                        if let Err(e) = write() {
                            warn!(%e, "Could not save Aster window placements");
                        }
                    }
                })?;
            Ok(Writer { latest, wake })
        };
        match open() {
            Ok(writer) => self.writer = Some(writer),
            Err(e) => warn!(%e, "Window positions will last for this session only"),
        }
    }

    pub(in crate::shell) fn release(&mut self, surface: &CosmicSurface) {
        if let Some(identity) = surface.user_data().get::<Identity>()
            && identity.0.lock().take().is_some()
        {
            self.recent.release(sequence(surface));
        }
    }

    pub(in crate::shell) fn closed(
        &mut self,
        surface: &CosmicSurface,
        output: &Output,
        old: WorkspaceRestoreData,
        enabled: bool,
    ) {
        let Some(identity) = surface.user_data().get::<Identity>() else {
            return;
        };
        let Some(app) = identity.0.lock().take() else {
            return;
        };
        let number = sequence(surface);
        let WorkspaceRestoreData::Floating(previous) = old else {
            self.recent.release(number);
            return;
        };
        let area = layer_map_for_output(output).non_exclusive_zone();
        let geo = previous.geometry;
        if !enabled || area.size.w < 1 || area.size.h < 1 || geo.size.w < 1 || geo.size.h < 1 {
            self.recent.release(number);
            return;
        }
        let (x, w) = encode(geo.loc.x - area.loc.x, geo.size.w, area.size.w);
        let (y, h) = encode(geo.loc.y - area.loc.y, geo.size.h, area.size.h);
        let adjusted = previous.was_snapped.and_then(|snap| snap.adjusted);
        let saved = Saved {
            app,
            output: output.name(),
            rect: adjusted.unwrap_or([x, y, w, h]),
            adjusted: adjusted.is_some(),
            maximized: previous.was_maximized,
            snapped: previous.was_snapped.map(|snap| match snap.corner {
                TiledCorners::Left => Zone::Left,
                TiledCorners::Right => Zone::Right,
                TiledCorners::Top => Zone::Top,
                TiledCorners::Bottom => Zone::Bottom,
                TiledCorners::TopLeft => Zone::TopLeft,
                TiledCorners::TopRight => Zone::TopRight,
                TiledCorners::BottomLeft => Zone::BottomLeft,
                TiledCorners::BottomRight => Zone::BottomRight,
            }),
            instance: None,
        };
        if self.recent.closed(number, saved)
            && let Some(writer) = &self.writer
        {
            *writer.latest.lock() = Some(self.recent.clone());
            let _ = writer.wake.try_send(());
        }
    }
}

impl Shell {
    pub(in crate::shell) fn aster_reopen(&mut self, window: &CosmicSurface) -> Option<Saved> {
        if self.session_lock.is_some() || is_dialog(window) {
            return None;
        }
        let id = window.aster_placement_id();
        if !valid_id(&id) || id.contains('/') || id == "io.asterdesktop.Shell" {
            return None;
        }
        // The user may turn remembering on while the window is open.
        // Cache its role either way, but don't consume history when off.
        let saved = if self.aster.remember {
            self.aster_recall.recent.claim(&id, sequence(window))
        } else {
            None
        };
        *window.user_data().get_or_insert(Identity::default).0.lock() = Some(id);
        saved
    }
}
