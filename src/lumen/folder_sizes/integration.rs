//! A real GApplication exit between each pair of opens. Count directory
//! opens from a separate process so a stale UI value cannot fake a hit.
use super::{cache, session, watch, Total};
use crate::lumen::{batch::fixture, settings, views, Browser, APP_ID};
use gtk::prelude::*;
use std::{
    cell::RefCell,
    env,
    ffi::CString,
    fs,
    os::{fd::AsRawFd, unix::ffi::OsStrExt},
    path::Path,
    process::Command,
    rc::Rc,
    time::Duration,
};

fn launch(path: &Path, pass: &str) {
    let enable_later = pass == "enable";
    if enable_later {
        let options = settings::Options {
            folder_sizes: false,
            ..Default::default()
        };
        crate::config::save(settings::KEY, &options).unwrap();
    }
    let app = gtk::Application::new(Some(APP_ID), gio::ApplicationFlags::empty());
    app.connect_startup(|app| {
        crate::lumen::styles();
        session::connect(app);
    });
    let observed = Rc::new(RefCell::new(None));
    let root = path.to_owned();
    let first = pass == "first";
    let force = pass == "refresh";
    let busy = pass == "busy";
    let pending = Rc::new(RefCell::new(None));
    app.connect_activate(glib::clone!(@strong observed, @strong pending => move |app| {
        let browser = Browser::open(Some(app), root.clone());
        if first { browser.change_view(views::Change::Layout(views::Mode::Tiles)); }
        if enable_later {
            assert!(!browser.folder_sizes.enabled.get());
            crate::config::save(settings::KEY, &settings::Options::default()).unwrap();
        }
        if force {
            glib::timeout_add_local(Duration::from_millis(5), glib::clone!(@strong browser => move || {
                if !browser.loaded.get() || browser.current.borrow().is_some() {
                    return glib::ControlFlow::Continue;
                }
                assert!(session::resuming(), "F5 should precede the delayed cache reply");
                browser.act(crate::lumen::actions::Action::Refresh);
                glib::ControlFlow::Break
            }));
        }
        glib::timeout_add_local_once(Duration::from_millis(1100), glib::clone!(@strong observed, @strong pending => move || {
            let sizes: Vec<_> = browser.listing.borrow().entries.iter().map(|e| e.folder_size).collect();
            observed.replace(Some((browser.views.get().mode, sizes)));
            if busy {
                // A separate read still in flight when the last window
                // closes must not lose already completed folders.
                let mut work = cache::begin().unwrap();
                let pin = fs::File::open(browser.folder()).unwrap();
                work.watch(&pin, true);
                pending.replace(Some(work));
            }
            browser.window.upgrade().unwrap().close();
        }));
    }));
    assert_eq!(app.run_with_args(&[APP_ID]), glib::ExitCode::SUCCESS);
    let bytes = if pass == "changed" { 7 } else { 3 };
    assert_eq!(
        observed.take(),
        Some((
            views::Mode::Tiles,
            vec![Some(Total::Bytes(bytes)), Some(Total::Bytes(2))]
        ))
    );
}

#[test]
#[ignore = "needs a private Wayland display and session bus"]
fn lumen_folder_size_relaunch() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    if let Some(path) = env::var_os("ASTER_TEST_CACHE_ROOT") {
        launch(
            Path::new(&path),
            &env::var("ASTER_TEST_CACHE_PASS").unwrap(),
        );
        return;
    }
    let tmp = fixture::init();
    let shell = gtk::Application::new(Some(crate::SHELL_ID), gio::ApplicationFlags::empty());
    shell.register(gio::Cancellable::NONE).unwrap();
    assert!(!shell.is_remote());
    session::keep(&shell);
    let parent = tmp.path().join("Examples");
    let queue = watch::open().unwrap();
    let mut ids = vec![];
    for (name, bytes) in [("A", "one"), ("B", "ok")] {
        let folder = parent.join(name).join("deep/nested");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("item"), bytes).unwrap();
        let path = CString::new(folder.as_os_str().as_bytes()).unwrap();
        // SAFETY: private fixture path and queue are valid across the call.
        let id = unsafe {
            libc::inotify_add_watch(
                queue.as_raw_fd(),
                path.as_ptr(),
                libc::IN_OPEN | libc::IN_ONLYDIR,
            )
        };
        assert!(id >= 0);
        ids.push(id);
    }
    let open = |pass: &str, expected: &[i32]| {
        watch::drain(&queue).unwrap();
        let mut child = Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--ignored",
                "--nocapture",
            ])
            .env("ASTER_TEST_CACHE_ROOT", &parent)
            .env("ASTER_TEST_CACHE_PASS", pass)
            .spawn()
            .unwrap();
        fixture::until(|| child.try_wait().unwrap().is_some());
        assert!(child.wait().unwrap().success());
        let actual = watch::drain(&queue).unwrap();
        eprintln!("{pass}: {} subtrees opened", actual.len());
        assert_eq!(actual, expected.iter().copied().collect(), "{pass}");
    };
    open("first", &ids);
    open("unchanged", &[]);
    open("refresh", &ids);
    open("after-refresh", &[]);
    open("busy", &[]);
    open("after-busy", &[]);
    open("enable", &ids);
    open("after-enable", &[]);
    fs::write(parent.join("A/deep/nested/item"), "changed").unwrap();
    open("changed", &ids[..1]);
}
