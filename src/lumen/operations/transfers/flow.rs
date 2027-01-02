//! User-controlled copy IO. The UI only changes a gate and reads counters.
//! Each pause parks its own transfer thread between bounded blocks. No
//! process-wide GTK or GIO thread pool is held up by a paused transfer.

use super::super::engine::{checkpoint, failed, Result, Stamp};
use super::prefs::Preferences;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};

pub(in crate::lumen::operations) const MIB: u64 = 1 << 20;
const BLOCK: usize = 128 * 1024;

/// Every active copy books its next chunk against the same clock. An idle
/// period cannot accumulate credit and cause a burst when a disk reconnects.
#[derive(Default)]
pub(super) struct Budget {
    limit: u32,
    next: Option<Instant>,
}
impl Budget {
    pub fn set(&mut self, limit: u32) {
        if self.limit != limit {
            self.limit = limit;
            self.next = None;
        }
    }

    fn book(&mut self, n: usize, now: Instant) -> Option<Instant> {
        if self.limit == 0 {
            return None;
        }
        let slot = self.next.unwrap_or(now).max(now);
        let seconds = n as f64 / (f64::from(self.limit) * MIB as f64);
        self.next = Some(slot + Duration::from_secs_f64(seconds));
        Some(slot)
    }
}

pub(in crate::lumen::operations) struct Flow {
    running: Mutex<bool>,
    changed: Condvar,
    budget: Arc<Mutex<Budget>>,
    pub verify: bool,
    pub recovery: bool,
    pub disconnected: AtomicBool,
    pub reading: AtomicU64,
    pub writing: AtomicU64,
    pub checking: AtomicBool,
    pub checked: AtomicU64,
    pub throttled: AtomicU64,
    pub unrecorded: AtomicBool,
    pub destination_full: AtomicBool,
    pub cleanup_pending: Arc<AtomicBool>,
    pub resumed: AtomicU64,
    pub retiring: AtomicBool,
    epoch: AtomicU64,
}

impl Flow {
    pub(super) fn new(prefs: Preferences, budget: Arc<Mutex<Budget>>) -> Self {
        Self {
            running: Mutex::new(false),
            changed: Condvar::new(),
            budget,
            verify: prefs.verify,
            recovery: prefs.recovery,
            disconnected: AtomicBool::new(false),
            reading: AtomicU64::new(0),
            writing: AtomicU64::new(0),
            checking: AtomicBool::new(false),
            checked: AtomicU64::new(0),
            throttled: AtomicU64::new(0),
            unrecorded: AtomicBool::new(false),
            destination_full: AtomicBool::new(false),
            cleanup_pending: Default::default(),
            resumed: AtomicU64::default(),
            retiring: AtomicBool::default(),
            epoch: AtomicU64::default(),
        }
    }

    pub(super) fn run(&self, running: bool) {
        let mut was = self.running.lock().unwrap();
        if *was != running {
            *was = running;
            if !running {
                self.epoch.fetch_add(1, Relaxed);
            }
            self.changed.notify_all();
        }
    }

    fn wait(&self, cancel: &gio::Cancellable, until: Option<Instant>) -> Result<()> {
        let mut running = self.running.lock().unwrap();
        loop {
            checkpoint(cancel)?;
            let wait = if *running {
                let Some(delay) = until.and_then(|t| t.checked_duration_since(Instant::now()))
                else {
                    return Ok(());
                };
                delay.min(Duration::from_millis(75))
            } else {
                Duration::from_millis(75)
            };
            running = self.changed.wait_timeout(running, wait).unwrap().0;
        }
    }
}

pub(in crate::lumen::operations) struct Progress<'a> {
    pub token: &'a gio::Cancellable,
    pub bytes: &'a AtomicU64,
    pub flow: Option<&'a Flow>,
}

impl Progress<'_> {
    pub fn checkpoint(&self) -> Result<()> {
        if let Some(flow) = self.flow {
            flow.wait(self.token, None)
        } else {
            checkpoint(self.token)
        }
    }

    fn epoch(&self) -> u64 {
        self.flow.map_or(0, |flow| flow.epoch.load(Relaxed))
    }

    // Synchronize the final transition with a pause, without holding a
    // scheduler lock across the actual (potentially slow) Trash operation.
    fn retire(&self, epoch: u64) -> Option<Retiring<'_>> {
        if let Some(flow) = self.flow {
            let running = flow.running.lock().unwrap();
            if !*running || epoch != self.epoch() {
                return None;
            }
            flow.retiring.store(true, Relaxed);
        }
        Some(Retiring(self.flow))
    }

    // Pause after publication may have let another application edit a
    // member that was already verified. Repeat the entire inventory pass
    // before allowing a cross-volume move to retire its original.
    pub fn verify_retirement(
        &self,
        mut verify: impl FnMut() -> std::result::Result<(), String>,
    ) -> std::result::Result<Retiring<'_>, String> {
        loop {
            let epoch = self.epoch();
            verify()?;
            self.checkpoint()
                .map_err(|_| "Cancelled after copying. The original was kept.")?;
            if let Some(permit) = self.retire(epoch) {
                return Ok(permit);
            }
        }
    }

    fn pace(&self, n: usize) -> Result<()> {
        self.checkpoint()?;
        if let Some(flow) = self.flow {
            let started = Instant::now();
            let slot = flow.budget.lock().unwrap().book(n, started);
            if let Some(slot) = slot {
                flow.wait(self.token, Some(slot))?;
                charge(&flow.throttled, started);
            }
        }
        Ok(())
    }

    // Inspect only destination writes. A full profile while saving the
    // journal is a different problem. Preserve the original error for Details.
    fn write_error(&self, error: &io::Error) {
        if let (Some(flow), io::ErrorKind::StorageFull) = (self.flow, error.kind()) {
            flow.destination_full.store(true, Relaxed);
        }
    }

    /// Work on already opened descriptors. A resumed copy verifies the
    /// existing prefix in full before appending a single new byte.
    pub fn copy(
        &self,
        source: &mut File,
        output: &mut File,
        size: u64,
        resume: u64,
    ) -> Result<Stamp> {
        let initial = output.metadata()?;
        if resume > size || initial.len() != resume {
            return Err(failed("The partial copy changed."));
        }
        if resume > 0 {
            self.compare(source, output, resume)?;
            if let Some(flow) = self.flow {
                flow.resumed.fetch_add(resume, Relaxed);
                if resume != size {
                    flow.checked.store(0, Relaxed);
                }
            }
            self.bytes.fetch_add(resume, Relaxed);
            if resume == size {
                check_end(source)?;
                return self.stable(output, Stamp::new(&initial));
            }
        }
        let mut data = vec![0; BLOCK];
        let mut left = size - resume;
        while left > 0 {
            let n = left.min(BLOCK as u64) as usize;
            self.pace(n)?;
            let read = Instant::now();
            source.read_exact(&mut data[..n])?;
            if let Some(flow) = self.flow {
                charge(&flow.reading, read);
            }
            self.checkpoint()?;
            let write = Instant::now();
            output
                .write_all(&data[..n])
                .inspect_err(|e| self.write_error(e))?;
            if let Some(flow) = self.flow {
                charge(&flow.writing, write);
            }
            self.bytes.fetch_add(n as u64, Relaxed);
            left -= n as u64;
        }
        self.checkpoint()?;
        check_end(source)?;
        let write = Instant::now();
        output.sync_data().inspect_err(|e| self.write_error(e))?;
        if let Some(flow) = self.flow {
            charge(&flow.writing, write);
        }
        let written = Stamp::new(&output.metadata()?);
        if self.flow.is_some_and(|f| f.verify) || resume > 0 {
            self.compare(source, output, size)?;
        }
        self.stable(output, written)
    }

    // A pause partway through verification permits an earlier block to
    // change. Do not let restoring the source timestamp hide that edit.
    fn stable(&self, output: &File, before: Stamp) -> Result<Stamp> {
        self.checkpoint()?;
        if Stamp::new(&output.metadata()?) != before {
            return Err(failed("The private copy changed before completion."));
        }
        Ok(before)
    }

    fn compare(&self, a: &mut File, b: &mut File, size: u64) -> Result<()> {
        if let Some(flow) = self.flow {
            flow.checking.store(true, Relaxed);
        }
        let result = compare(a, b, size, self);
        if let Some(flow) = self.flow {
            flow.checking.store(false, Relaxed);
        }
        if result? {
            Ok(())
        } else {
            Err(failed("Verification failed. File contents differ."))
        }
    }
}

pub(in crate::lumen::operations) struct Retiring<'a>(Option<&'a Flow>);
impl Drop for Retiring<'_> {
    fn drop(&mut self) {
        if let Some(flow) = self.0 {
            flow.retiring.store(false, Relaxed);
        }
    }
}

fn check_end(source: &mut File) -> Result<()> {
    if source.read(&mut [0])? != 0 {
        return Err(failed("The source size changed during transfer."));
    }
    Ok(())
}

fn charge(counter: &AtomicU64, start: Instant) {
    counter.fetch_add(start.elapsed().as_micros() as u64, Relaxed);
}

/// Reopen the pinned object, not a new lookup of a possibly replaced path.
/// Even a FIFO substituted at the last moment cannot block a worker.
pub(in crate::lumen::operations) fn source_file(path: &Path, stamp: Stamp) -> Result<File> {
    let handle = crate::lumen::preview::pin(path).map_err(failed)?;
    let meta = handle.metadata()?;
    if !meta.is_file() || Stamp::new(&meta) != stamp {
        return Err(failed("The source changed. Refresh and try again."));
    }
    Ok(File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(format!("/proc/self/fd/{}", handle.as_raw_fd()))?)
}

/// Source and target are both open regular files. The caller rechecks stamps.
pub(in crate::lumen::operations) fn compare(
    a: &mut File,
    b: &mut File,
    mut size: u64,
    progress: &Progress<'_>,
) -> Result<bool> {
    a.rewind()?;
    b.rewind()?;
    let mut first = vec![0; BLOCK];
    let mut second = vec![0; BLOCK];
    while size > 0 {
        let n = size.min(BLOCK as u64) as usize;
        progress.checkpoint()?;
        a.read_exact(&mut first[..n])?;
        b.read_exact(&mut second[..n])?;
        if first[..n] != second[..n] {
            return Ok(false);
        }
        size -= n as u64;
        if let Some(flow) = progress.flow {
            flow.checked.fetch_add(n as u64, Relaxed);
        }
    }
    Ok(true)
}

/// The new copy starts as an owner-only file. Apply GIO's ordinary metadata
/// policy after the last write, retaining the existing ACL and move checks.
pub(in crate::lumen::operations) fn attributes(
    source: &Path,
    target: &Path,
    stamp: Stamp,
    output: &File,
    written: Stamp,
    token: &gio::Cancellable,
) -> Result<()> {
    stamp.check(source)?;
    let before = output.metadata()?;
    let named = fs::symlink_metadata(target)?;
    if before.nlink() != 1
        || !named.is_file()
        || Stamp::new(&before) != written
        || Stamp::new(&named) != written
    {
        return Err(failed("The private copy changed before completion."));
    }
    checkpoint(token)?;
    // Apply file-only metadata by handle. GIO's generic copy_attributes
    // may include unsupported fields such as standard::size. The manifest
    // handles xattrs and ACLs explicitly, and checks move fidelity.
    let original = fs::symlink_metadata(source)?;
    if Stamp::new(&original) != stamp || original.len() != before.len() {
        return Err(failed("The source changed while copying."));
    }
    use std::os::unix::fs::PermissionsExt;
    let mode = original.mode() & 0o1777; // never copy setuid or setgid
    if let Err(error) = output.set_permissions(fs::Permissions::from_mode(mode)) {
        // A volume can lack chmod. Do not expose a less restrictive copy.
        if output.metadata()?.mode() & 0o7777 & !mode != 0 {
            return Err(error.into());
        }
    }
    // FAT-like volumes may report success without changing the effective
    // permissions. A failed copy must not broaden access to private data.
    if output.metadata()?.mode() & 0o7777 & !mode != 0 {
        return Err(failed("The destination cannot preserve file permissions."));
    }
    let _ = output.set_modified(original.modified()?);
    Ok(())
}

pub(in crate::lumen::operations) fn create(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

#[cfg(test)]
mod tests {
    use super::super::super::engine::Error;
    use super::*;
    use gio::prelude::*;
    use std::sync::atomic::AtomicU64;

    #[test]
    fn full_destination_is_identified_by_io_kind_only() {
        let flow = Flow::new(Preferences::default(), Default::default());
        let progress = Progress {
            token: &gio::Cancellable::new(),
            bytes: &AtomicU64::default(),
            flow: Some(&flow),
        };
        progress.write_error(&io::Error::other("No space left on device (os error 28)"));
        progress.write_error(&io::Error::from_raw_os_error(libc::EACCES));
        assert!(!flow.destination_full.load(Relaxed));
        progress.write_error(&io::Error::from_raw_os_error(libc::ENOSPC));
        assert!(flow.destination_full.load(Relaxed));
        flow.destination_full.store(false, Relaxed);
        progress.write_error(&io::Error::new(io::ErrorKind::StorageFull, "Sin espacio"));
        assert!(flow.destination_full.load(Relaxed));
    }

    #[test]
    fn global_rate_has_no_backlog_credit_or_per_window_multiplier() {
        let mut cap = Budget::default();
        let now = Instant::now();
        assert_eq!(cap.book(BLOCK, now), None);
        cap.set(2);
        assert_eq!(cap.book(BLOCK, now), Some(now));
        assert_eq!(
            cap.book(BLOCK, now),
            Some(now + Duration::from_micros(62_500))
        );
        let idle = now + Duration::from_secs(2);
        assert_eq!(cap.book(BLOCK, idle), Some(idle));
        cap.set(0);
        assert_eq!(cap.book(BLOCK, idle), None);
    }

    #[test]
    fn paused_at_a_block_boundary_can_resume_or_cancel() {
        let gate = Flow::new(Preferences::default(), Default::default());
        for cancelled in [false, true] {
            gate.run(false);
            let token = gio::Cancellable::new();
            std::thread::scope(|scope| {
                let work = scope.spawn(|| gate.wait(&token, None));
                std::thread::sleep(Duration::from_millis(25));
                assert!(!work.is_finished());
                if cancelled {
                    token.cancel();
                } else {
                    gate.run(true);
                }
                assert_eq!(
                    work.join().unwrap(),
                    if cancelled {
                        Err(Error::Cancelled)
                    } else {
                        Ok(())
                    }
                );
            });
        }
    }

    #[test]
    fn pause_invalidates_prior_inventory_review_before_a_move_can_retire_its_source() {
        let gate = Flow::new(Preferences::default(), Default::default());
        let progress = Progress {
            token: &gio::Cancellable::new(),
            bytes: &AtomicU64::default(),
            flow: Some(&gate),
        };
        gate.run(true);
        let before = progress.epoch();
        gate.run(false);
        assert!(progress.retire(before).is_none());
        gate.run(true);
        assert!(
            progress.retire(before).is_none(),
            "a pre-pause verification was reused"
        );
        let permit = progress.retire(progress.epoch()).unwrap();
        assert!(gate.retiring.load(Relaxed));
        drop(permit);
        assert!(!gate.retiring.load(Relaxed));
    }

    #[test]
    fn changes_during_a_post_publication_pause_always_keep_the_original() {
        use super::super::super::copy_tree::Stage;
        for edit_source in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let from = dir.path().join("from");
            let to = dir.path().join("to");
            fs::create_dir(&from).unwrap();
            fs::write(from.join("file"), b"before").unwrap();
            let token = gio::Cancellable::new();
            let bytes = AtomicU64::default();
            let stage = Stage::copy(&from, dir.path(), true, &token, &bytes).unwrap();
            let published = stage.publish(&to).unwrap();
            let gate = Flow::new(Preferences::default(), Default::default());
            gate.run(true);
            let progress = Progress {
                token: &token,
                bytes: &bytes,
                flow: Some(&gate),
            };
            let mut passes = 0;
            let result = progress.verify_retirement(|| {
                passes += 1;
                stage.verify_move(&from, &to, published, &token)?;
                if passes == 1 {
                    gate.run(false);
                    let dir = if edit_source { &from } else { &to };
                    fs::write(dir.join("file"), b"edited while paused").unwrap();
                    gate.run(true);
                }
                Ok(())
            });
            assert!(result.is_err());
            assert_eq!(passes, 2);
            assert!(from.join("file").is_file() && to.join("file").is_file());
            assert!(!gate.retiring.load(Relaxed));
        }
    }

    #[test]
    fn final_checkpoint_rejects_an_edit_to_already_verified_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copy");
        fs::write(&path, b"1234").unwrap();
        let output = File::open(&path).unwrap();
        let before = Stamp::new(&output.metadata().unwrap());
        let gate = Flow::new(Preferences::default(), Default::default());
        let progress = Progress {
            token: &gio::Cancellable::new(),
            bytes: &AtomicU64::default(),
            flow: Some(&gate),
        };
        std::thread::scope(|threads| {
            let pending = threads.spawn(|| progress.stable(&output, before));
            std::thread::sleep(Duration::from_millis(12));
            assert!(!pending.is_finished());
            fs::write(&path, b"xxxx").unwrap();
            gate.run(true);
            assert!(pending.join().unwrap().is_err());
        });
    }

    #[test]
    fn an_unreported_trailing_payload_is_not_truncated_silently() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        fs::write(&path, b"payload").unwrap();
        let mut from = File::open(&path).unwrap();
        let mut output = create(&dir.path().join("to")).unwrap();
        let progress = Progress {
            token: &gio::Cancellable::new(),
            bytes: &AtomicU64::default(),
            flow: None,
        };
        assert!(progress.copy(&mut from, &mut output, 0, 0).is_err());
    }

    #[test]
    fn resume_checks_prefix_verifies_bytes_and_counts_only_payload() {
        let dir = tempfile::tempdir().unwrap();
        let data = vec![0x4c; BLOCK * 2 + 4];
        let src = dir.path().join("source");
        let dst = dir.path().join("partial");
        fs::write(&src, &data).unwrap();
        let mut output = create(&dst).unwrap();
        output.write_all(b"bad").unwrap();
        let count = AtomicU64::default();
        let gate = Flow::new(Preferences::default(), Default::default());
        gate.run(true);
        let progress = Progress {
            token: &gio::Cancellable::new(),
            bytes: &count,
            flow: Some(&gate),
        };
        let mut reader = File::open(&src).unwrap();
        assert!(progress
            .copy(&mut reader, &mut output, data.len() as u64, 3)
            .is_err());
        assert_eq!(fs::read(&dst).unwrap(), b"bad");
        output.rewind().unwrap();
        output.write_all(&data[..3]).unwrap();
        progress
            .copy(&mut reader, &mut output, data.len() as u64, 3)
            .unwrap();
        assert_eq!(count.load(Relaxed), data.len() as u64);
        assert_eq!(gate.checked.load(Relaxed), data.len() as u64);
        assert_eq!(gate.resumed.load(Relaxed), 3);
        assert_eq!(fs::read(dst).unwrap(), data);
    }
}
