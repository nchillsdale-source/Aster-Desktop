//! A single normal login can outlive multiple shell processes. A claim
//! under the supervisor's private session directory survives those restarts
//! and disappears at sign-out. No system or XDG autostart entries are made.
use super::{insights, model, Choices, Shell};
use crate::{config, launcher::App, locale::tr, session, ui};
use gtk::prelude::*;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    env, fs, io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ResultKind {
    Sent,
    Unavailable,
    Failed,
}

#[derive(Clone, Copy)]
pub(super) struct Dispatch {
    pub kind: ResultKind,
    pub elapsed: Duration,
}

#[derive(Default)]
pub(super) struct Report {
    pub requests: BTreeMap<String, Dispatch>,
}

impl Report {
    pub fn totals(&self) -> (usize, usize, Duration) {
        let sent = self
            .requests
            .values()
            .filter(|r| r.kind == ResultKind::Sent)
            .count();
        let elapsed = self.requests.values().map(|request| request.elapsed).sum();
        (sent, self.requests.len() - sent, elapsed)
    }
}

// Only the current shell's requests are shown. Timings are never written
// to the profile, and the Settings page needs no polling timer.
thread_local! {
    static REPORT: RefCell<Report> = RefCell::default();
    static WATCHERS: ui::preferences::Observers = ui::preferences::Observers::default();
}

pub(super) fn observe(owner: &gtk::Box, update: impl Fn() + 'static) {
    WATCHERS.with(|watchers| watchers.observe(owner, update));
}

pub(super) fn with_report(update: impl FnOnce(&Report)) {
    REPORT.with_borrow(update);
}

fn claim(runtime: &Path, session_dir: &Path) -> io::Result<bool> {
    let name = session_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if !runtime.is_absolute()
        || session_dir.parent() != Some(runtime)
        || !name
            .strip_prefix("aster.session.")
            .is_some_and(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let info = fs::symlink_metadata(session_dir)?;
    if !info.is_dir() || info.uid() != fs::metadata(runtime)?.uid() || info.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(session_dir.join("startup-apps.claim"))
    {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(err) => Err(err),
    }
}

fn claim_login() -> io::Result<bool> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").ok_or(io::ErrorKind::NotFound)?;
    let session_dir = env::var_os("ASTER_SESSION_DIR").ok_or(io::ErrorKind::NotFound)?;
    claim(Path::new(&runtime), Path::new(&session_dir))
}

impl Shell {
    pub(crate) fn start_login_apps(self: &Rc<Self>) {
        // The existing verifier rejects previews, stale compositors and
        // the test harness. Never consult an unverified session path.
        if !session::standalone() || session::recovery() {
            return;
        }
        match claim_login() {
            Ok(false) => return,
            Err(_) => {
                self.message(tr(
                    "Startup Manager could not verify this sign-in. No apps were requested.",
                ));
                return;
            }
            Ok(true) => {}
        }
        insights::after_login();
        let path = config::directory().join(model::FILE);
        let Ok(choices) = Choices::read(&path) else {
            self.message(tr(
                "Could not read startup apps. Check Startup Manager in Settings.",
            ));
            return;
        };
        self.reopen_project_apps(
            &choices
                .apps
                .iter()
                .filter(|item| item.enabled)
                .map(|item| item.desktop_id.clone())
                .collect(),
        );
        let mut enabled = choices
            .apps
            .into_iter()
            .filter(|item| item.enabled)
            .peekable();
        if enabled.peek().is_none() {
            return;
        }

        // Yield to input and initial painting between launches. A successful
        // GIO request does not prove that a window appeared or finished loading.
        glib::idle_add_local(
            glib::clone!(@weak self as shell => @default-return glib::ControlFlow::Break, move || {
                let Some(choice) = enabled.next() else { return glib::ControlFlow::Break };
                let Ok(allowed) = Choices::still_enabled(&path, &choice.desktop_id) else {
                    shell.message(tr("Could not read startup apps. Check Startup Manager in Settings."));
                    return glib::ControlFlow::Break;
                };
                let start = Instant::now();
                let app = allowed.then(|| App::installed(&choice.desktop_id)).flatten();
                if allowed && !super::helpers::managed(&choice.desktop_id, app.as_ref()) {
                    let kind = match app {
                        None => ResultKind::Unavailable,
                        Some(app) => match shell.launcher.launch_observed(&app, &shell.window.display(), &[], |pid, _, name| insights::launched(pid, name, false)) {
                            Ok(()) => ResultKind::Sent,
                            Err(_) => ResultKind::Failed,
                        },
                    };
                    let request = Dispatch { kind, elapsed: start.elapsed() };
                    REPORT.with_borrow_mut(|report| {
                        report.requests.insert(choice.desktop_id, request);
                    });
                    WATCHERS.with(ui::preferences::Observers::notify);
                }
                if enabled.peek().is_some() {
                    return glib::ControlFlow::Continue;
                }
                if REPORT.with_borrow(|report| report.totals().1 > 0) {
                    shell.message(tr("Some startup apps could not start. Review them in Startup Manager."));
                }
                glib::ControlFlow::Break
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn a_shell_restart_does_not_repeat_or_cross_login_claims() {
        let runtime = tempfile::tempdir().unwrap();
        let root = runtime.path();
        let first = root.join("aster.session.F2h99Ty7");
        let second = root.join("aster.session.MZ37ds9K");
        let link = root.join("aster.session.7HQa7uaA");
        for dir in [&first, &second] {
            fs::create_dir(dir).unwrap();
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
        assert!(claim(root, &first).unwrap());
        assert!(!claim(root, &first).unwrap());
        symlink(&second, &link).unwrap();
        assert!(claim(root, &link).is_err());
        assert!(claim(root, &root.join("unrelated")).is_err());
        assert!(claim(&first, &second).is_err());
        fs::set_permissions(&second, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(claim(root, &second).is_err());
        fs::set_permissions(&second, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(claim(root, &second).unwrap());
        assert!(!claim(root, &second).unwrap());
    }

    #[test]
    fn request_time_sums_dispatches_without_sleep_or_app_load_time() {
        let mut report = Report::default();
        assert_eq!(report.totals(), (0, 0, Duration::ZERO));
        for (index, kind) in [
            ResultKind::Sent,
            ResultKind::Unavailable,
            ResultKind::Failed,
        ]
        .into_iter()
        .enumerate()
        {
            report.requests.insert(
                index.to_string(),
                Dispatch {
                    kind,
                    elapsed: Duration::from_micros(350),
                },
            );
        }
        assert_eq!(report.totals(), (1, 2, Duration::from_micros(1050)));
    }
}
