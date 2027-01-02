//! Local names in the Command Palette. GTK holds just the current page and
//! a bounded result list. A low-priority builder publishes immutable groups
//! for a separate, cancellable reader. There is no login scan or daemon.
pub(crate) mod filters;
mod form;
pub(crate) use form::Form;
mod index;
mod location;
pub(crate) use location::{display_path, Location, SavedRoot, UNAVAILABLE};
mod query;
mod settings;
#[cfg(test)]
mod tests;
mod walk;

use crate::{config, locale::tr};
use index::{Index, Kind, Writer};
use query::Query;
pub(crate) use query::{Hit, LIMIT};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use walk::Plan;

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Criteria {
    pub text: String,
    pub filters: filters::Filters,
    pub location: Option<Location>,
    pub recursive: bool,
}

impl Criteria {
    pub fn advanced(&self) -> bool {
        self.location.is_some() || self.filters.active()
    }

    pub fn active(&self) -> bool {
        !self.text.trim().is_empty() || self.advanced()
    }

    pub fn summary(&self) -> String {
        let mut parts = self.filters.summary();
        if let Some(scope) = &self.location {
            parts.push(scope.title(None));
        }
        parts.join(" · ")
    }
}

const KEY: &str = "file-search";
const REFRESH: u64 = 6 * 3600;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub enabled: bool,
    pub in_all: bool,
    home_only: bool,
    hidden: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            enabled: true,
            in_all: true,
            home_only: false,
            hidden: false,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub(crate) enum Phase {
    #[default]
    Idle,
    Loading,
    Building,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub(crate) struct Status {
    pub phase: Phase,
    pub count: u64,
    pub volumes: usize,
    pub revision: u64,
}

impl Status {
    pub fn busy(self) -> bool {
        matches!(self.phase, Phase::Loading | Phase::Building)
    }
    pub fn message(self) -> String {
        match self.phase {
            Phase::Idle => tr("The index starts on your first file search.").into(),
            Phase::Loading => tr("Checking local drives…").into(),
            Phase::Building => tr("Indexing files and folders… {count} so far")
                .replace("{count}", &self.count.to_string()),
            Phase::Ready => {
                tr("{count} files and folders indexed").replace("{count}", &self.count.to_string())
            }
            Phase::Failed => tr(
                "Could not finish the index. Check available space and permissions, then refresh.",
            )
            .into(),
        }
    }
}

#[derive(Default)]
struct State {
    prefs: Preferences,
    status: Status,
    indexes: HashMap<u64, Arc<Index>>,
    loaded_at: u64,
    request: Option<Request>,
    mounts: Option<File>,
    recheck_mounts: bool,
}

#[derive(Default)]
pub(crate) struct Search {
    state: Mutex<State>,
    // Serialize disk mutations. Never join a thread from GTK.
    writer: Mutex<()>,
    epoch: AtomicU64,
    last_use: AtomicU64,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Request {
    Inspect,
    CheckMounts,
    Use,
    Rebuild,
    Clear,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Search {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                prefs: config::load(KEY),
                ..State::default()
            }),
            ..Self::default()
        })
    }

    pub fn preferences(&self) -> Preferences {
        self.state.lock().unwrap().prefs
    }
    pub fn status(&self) -> Status {
        self.state.lock().unwrap().status
    }

    pub fn start(self: &Arc<Self>, refresh: bool) {
        self.schedule(if refresh {
            Request::Rebuild
        } else {
            Request::Use
        });
    }

    // Linux signals changes to the mount namespace via POLLPRI. An open
    // descriptor on procfs does not pin any of the drives. GIO time stamps
    // alone are unreliable when no system volume monitor is running.
    pub fn check_mounts(self: &Arc<Self>) {
        self.schedule(Request::CheckMounts);
    }

    fn schedule(self: &Arc<Self>, mut request: Request) {
        use std::os::fd::AsRawFd;
        let mut state = self.state.lock().unwrap();
        if !state.prefs.enabled && request != Request::Clear {
            return;
        }
        let mounted = state.mounts.as_ref().is_some_and(|file| {
            let mut watch = libc::pollfd {
                fd: file.as_raw_fd(),
                events: libc::POLLPRI,
                revents: 0,
            };
            // SAFETY: one live descriptor and one writable pollfd, zero wait.
            unsafe { libc::poll(&mut watch, 1, 0) > 0 && watch.revents & libc::POLLPRI != 0 }
        });
        if request == Request::CheckMounts {
            if !mounted {
                return;
            }
            request = Request::Use;
        }
        if state.mounts.is_none() && request != Request::Clear {
            state.mounts = File::open("/proc/self/mountinfo").ok();
        }
        self.last_use.fetch_add(1, Ordering::Relaxed);
        let status = state.status;
        // Flatpak and other apps may change unrelated mounts several times
        // during a large scan. Keep the work already done. Readers use the
        // live mount list immediately and the writer reconciles it once.
        if matches!(request, Request::Inspect | Request::Use)
            && status.busy()
            && matches!(state.request, Some(Request::Use | Request::Rebuild))
        {
            if mounted {
                state.recheck_mounts = true;
                state.status.revision += 1;
            }
            return;
        }
        if request == Request::Inspect
            && (status.busy()
                || (status.phase != Phase::Idle && !mounted && !state.indexes.is_empty()))
        {
            return;
        }
        if request == Request::Use
            && !mounted
            && status.phase == Phase::Ready
            && !state.indexes.is_empty()
            && now().saturating_sub(state.loaded_at) < REFRESH
        {
            return;
        }
        let epoch = self.epoch.fetch_add(1, Ordering::Relaxed) + 1;
        let prefs = state.prefs;
        state.request = Some(request);
        state.recheck_mounts = false;
        if request == Request::Clear {
            state.indexes.clear();
        }
        state.status = Status {
            revision: status.revision + 1,
            phase: Phase::Loading,
            ..Status::default()
        };
        drop(state);
        let service = self.clone();
        let job = std::thread::Builder::new()
            .name("aster-file-index".into())
            .spawn(move || {
                // SAFETY: On Linux zero selects just this worker. Failure only
                // affects scheduling, never permissions or search results.
                unsafe {
                    libc::setpriority(libc::PRIO_PROCESS, 0, 12);
                }
                let _guard = service.writer.lock().unwrap();
                while service.epoch.load(Ordering::Relaxed) == epoch {
                    let plan = Plan::load(prefs);
                    if service.build(&plan, request, epoch).is_err() {
                        service.failed(epoch);
                        break;
                    }
                    let mut state = service.state.lock().unwrap();
                    if service.epoch.load(Ordering::Relaxed) != epoch
                        || !std::mem::take(&mut state.recheck_mounts)
                    {
                        break;
                    }
                    request = Request::Use;
                    state.status.phase = Phase::Loading;
                    state.status.revision += 1;
                }
            });
        if job.is_err() {
            self.failed(epoch);
        }
    }

    fn failed(&self, epoch: u64) {
        let mut state = self.state.lock().unwrap();
        if self.epoch.load(Ordering::Relaxed) == epoch {
            state.status.phase = Phase::Failed;
            state.status.revision += 1;
        }
    }

    fn build(&self, plan: &Plan, request: Request, epoch: u64) -> io::Result<()> {
        let stop = || self.epoch.load(Ordering::Relaxed) != epoch;
        let mut cache = Cache::open(&plan.cache)?;
        let volumes = plan.volumes();
        let mut indexes = HashMap::new();
        let mut pending = vec![];
        let mut count = 0;
        let current = now();
        let mut timestamp = current;
        cache.prune(&volumes, request == Request::Clear)?;
        if request != Request::Clear {
            for (id, root) in &volumes {
                if stop() {
                    return Ok(());
                }
                if let Ok((index, n)) = cache.read(*id) {
                    let expired =
                        current.saturating_sub(index.started) >= REFRESH || index.started > current;
                    if request != Request::Rebuild && !expired {
                        timestamp = timestamp.min(index.started);
                    }
                    indexes.insert(*id, index);
                    count += n;
                    if request == Request::Rebuild || expired {
                        pending.push((*id, root, n));
                    }
                } else {
                    pending.push((*id, root, 0));
                }
            }
        }
        let mut status = Status {
            count,
            volumes: volumes.len(),
            ..Status::default()
        };
        let publish = |mut status: Status, indexes: &HashMap<_, _>, stamp: u64| {
            let mut state = self.state.lock().unwrap();
            if !stop() {
                status.revision = state.status.revision + 1;
                state.status = status;
                state.indexes = indexes.clone();
                state.loaded_at = stamp;
            }
        };
        if request == Request::Inspect || request == Request::Clear {
            if !indexes.is_empty() {
                status.phase = Phase::Ready;
            }
            publish(status, &indexes, 0);
            return Ok(());
        }
        if volumes.is_empty() {
            return Err(io::Error::other("No local volumes"));
        }
        for (id, volume, old_count) in pending {
            if stop() {
                return Ok(());
            }
            let mut writer = Writer::new(cache.stage()?, now());
            // Keep searching the old, complete volume while replacing it.
            // A fresh volume can already answer while it is being built.
            let partial = !indexes.contains_key(&id);
            if partial {
                indexes.insert(id, writer.index.clone());
            }
            status.phase = Phase::Building;
            publish(status, &indexes, timestamp);
            plan.walk(volume, &mut writer, &stop, |n| {
                publish(
                    Status {
                        count: status.count - old_count + n,
                        ..status
                    },
                    &indexes,
                    timestamp,
                );
            })?;
            if stop() {
                return Ok(());
            }
            status.count = status.count - old_count + writer.count;
            let index = writer.finish(id)?;
            if stop() {
                return Ok(());
            }
            cache.commit(id)?;
            indexes.insert(id, index);
        }
        status.phase = Phase::Ready;
        publish(status, &indexes, timestamp);
        Ok(())
    }

    // Do not hold open file descriptors on any indexed drive between
    // queries. Drop even the filter tables once the palette has been idle.
    pub fn release_later(self: &Arc<Self>) {
        {
            let state = self.state.lock().unwrap();
            if state.mounts.is_none() && state.indexes.is_empty() && !state.status.busy() {
                return;
            }
        }
        let ticket = self.last_use.fetch_add(1, Ordering::Relaxed) + 1;
        let weak = Arc::downgrade(self);
        glib::timeout_add_seconds_local_once(90, move || {
            if let Some(search) = weak
                .upgrade()
                .filter(|s| s.last_use.load(Ordering::Relaxed) == ticket)
            {
                let mut state = search.state.lock().unwrap();
                if !state.status.busy() {
                    state.indexes.clear();
                    state.mounts = None;
                } else {
                    drop(state);
                    search.release_later();
                }
            }
        });
    }

    pub fn find(
        &self,
        criteria: &Criteria,
        week_start: i32,
        project: Option<&Path>,
        cancel: &AtomicBool,
    ) -> io::Result<Vec<Hit>> {
        let epoch = self.epoch.load(Ordering::Relaxed);
        let stop = || cancel.load(Ordering::Relaxed) || self.epoch.load(Ordering::Relaxed) != epoch;
        let (prefs, indexes) = {
            let state = self.state.lock().unwrap();
            (state.prefs, state.indexes.clone())
        };
        if !prefs.enabled || stop() || !criteria.active() {
            return Ok(Vec::new());
        }
        let plan = Plan::load(prefs);
        let selected = criteria.location.as_ref();
        let mut q = Query::new(&plan.home, &criteria.text);
        q.restrict(&plan, criteria, week_start)?;
        let started = indexes
            .values()
            .map(|idx| idx.started)
            .min()
            .unwrap_or_default();
        plan.recent(
            &mut q,
            started,
            selected.map(|s| s.path.as_path()).or(project),
            &stop,
        );
        for (id, root) in plan.volumes() {
            if selected.is_some_and(|scope| scope.volume != root) {
                continue;
            }
            if let Some(idx) = indexes.get(&id) {
                idx.search(&mut q, stop)?;
            }
        }
        Ok(q.finish(&plan, &stop))
    }

    pub fn check(&self, hit: &Hit, criteria: &Criteria, week_start: i32) -> bool {
        let prefs = self.preferences();
        if !prefs.enabled {
            return false;
        }
        let plan = Plan::load(prefs);
        let Ok(matcher) = criteria.filters.compile(week_start) else {
            return false;
        };
        if criteria
            .location
            .as_ref()
            .is_some_and(|s| plan.verify(s).is_none() || !plan.contains(s, &hit.path))
        {
            return false;
        }
        plan.inspect_matching(
            &hit.path,
            if hit.folder { Kind::Folder } else { Kind::File },
            matcher,
        )
        .as_ref()
            == Some(hit)
    }
}

struct Cache {
    dir: PathBuf,
    lock: File,
    staged: Option<File>,
}

impl Cache {
    fn open(dir: &Path) -> io::Result<Self> {
        config::ensure_directory(dir)?;
        let lock = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(dir)?;
        let meta = lock.metadata()?;
        // SAFETY: geteuid takes no arguments and cannot fail.
        if meta.mode() & 0o077 != 0 || meta.uid() != unsafe { libc::geteuid() } {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        use std::os::fd::AsRawFd;
        lock.try_lock()?;
        let cache = Self {
            dir: PathBuf::from(format!("/proc/self/fd/{}", lock.as_raw_fd())),
            lock,
            staged: None,
        };
        // A crash can leave our last partial generation behind. Never
        // follow or remove a link or a foreign object occupying this slot.
        let building = cache.dir.join("building");
        if fs::symlink_metadata(&building).is_ok_and(|m| Self::private(&m)) {
            fs::remove_file(building)?;
        }
        Ok(cache)
    }

    fn private(meta: &fs::Metadata) -> bool {
        // SAFETY: geteuid takes no arguments and cannot fail.
        meta.is_file()
            && meta.nlink() == 1
            && meta.mode() & 0o077 == 0
            && meta.uid() == unsafe { libc::geteuid() }
    }

    fn name(&self, key: u64) -> PathBuf {
        self.dir.join(format!("{key:016x}.names"))
    }

    fn prune(&self, keep: &[(u64, PathBuf)], clear: bool) -> io::Result<()> {
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|v| v == "names")
                && path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .is_some_and(|v| v.len() == 16 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                && (clear || !keep.iter().any(|(id, _)| self.name(*id) == path))
            {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    fn read(&self, key: u64) -> io::Result<(Arc<Index>, u64)> {
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.name(key))?;
        let meta = file.metadata()?;
        if !Self::private(&meta) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Index::load(file, key)
    }

    fn stage(&mut self) -> io::Result<File> {
        let path = self.dir.join("building");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        self.staged = Some(file.try_clone()?);
        if !Self::private(&file.metadata()?) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(file)
    }

    fn staged_entry(&self) -> Option<fs::Metadata> {
        let file = self.staged.as_ref()?.metadata().ok()?;
        let entry = fs::symlink_metadata(self.dir.join("building")).ok()?;
        ((file.dev(), file.ino()) == (entry.dev(), entry.ino())).then_some(entry)
    }

    fn commit(&mut self, key: u64) -> io::Result<()> {
        if !self.staged_entry().as_ref().is_some_and(Self::private) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        fs::rename(self.dir.join("building"), self.name(key))?;
        self.staged = None;
        Ok(())
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        if self.staged_entry().is_some() {
            let _ = fs::remove_file(self.dir.join("building"));
        }
        // A concurrent fork can hold this descriptor until exec. Release
        // the writer lock as soon as cleanup finishes, even in that case.
        let _ = self.lock.unlock();
    }
}
