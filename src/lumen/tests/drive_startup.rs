//! Start a delayed GVfs service on a dedicated bus. The test is useful on
//! Fedora with a native udisks monitor and harmless on Unix-only GIO builds.
use super::*;
use std::{env, process::Command};

const PROVIDER: &str = "/usr/libexec/gvfs-udisks2-volume-monitor";
const CHILD: &str = "ASTER_TEST_DELAYED_VOLUME_MONITOR";

#[test]
#[ignore = "isolated Wayland and D-Bus session with GVfs"]
fn lumen_slow_drive_startup() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    if !Path::new(PROVIDER).exists() {
        eprintln!("No native GVfs udisks monitor on this test image");
        return;
    }
    if let Some(root) = env::var_os(CHILD) {
        exercise(Path::new(&root));
        return;
    }
    let profile = tempfile::tempdir_in("/case/fixture/home").unwrap();
    let home = profile.path();
    let services = home.join("dbus-1/services");
    fs::create_dir_all(&services).unwrap();
    let delay = if env::var_os("ASTER_TEST_LONG_DRIVE").is_some() {
        31
    } else {
        5
    };
    let name = "org.gtk.vfs.UDisks2VolumeMonitor";
    let script = home.join("delayed-monitor");
    fs::write(
        &script,
        format!(
            "set -eu\ntouch {0}/started\nsleep {delay}\ntouch {0}/ready\nexec {PROVIDER}\n",
            home.display()
        ),
    )
    .unwrap();
    fs::write(
        services.join(format!("{name}.service")),
        format!(
            "[D-BUS Service]\nName={name}\nExec=/bin/sh {}\n",
            script.display()
        ),
    )
    .unwrap();
    let status = Command::new("dbus-run-session")
        .arg("--")
        .arg(env::current_exe().unwrap())
        .args([
            "--exact",
            std::thread::current().name().unwrap(),
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, home)
        .env("XDG_DATA_HOME", home)
        .status()
        .unwrap();
    assert!(status.success() && home.join("passed").exists());
}

fn exercise(root: &Path) {
    use crate::lumen::batch::fixture;
    let profile = fixture::init();
    let files = profile.path().join("Files");
    let second = files.join("A second folder");
    fs::create_dir_all(&second).unwrap();
    for i in 0..512 {
        fs::write(files.join(format!("Example-{i}.txt")), b"ok").unwrap();
    }
    fs::write(second.join("Hello.txt"), b"test").unwrap();
    let start = Instant::now();
    let browser = fixture::open(&files);
    assert_eq!(browser.listing.borrow().entries.len(), 513);
    fixture::until(|| root.join("started").exists());
    browser.edit_location();
    assert!(browser.view.location.is_focus());
    let first = start.elapsed();
    browser.view.location.set_text(second.to_str().unwrap());
    browser.view.location.emit_activate();
    fixture::until(|| browser.folder() == second && browser.current.borrow().is_none());
    assert_eq!(browser.listing.borrow().entries.len(), 1);
    eprintln!(
        "Location editable after {first:?}, second folder open at {:?}",
        start.elapsed()
    );
    assert!(browser.finding_devices.get() && !root.join("ready").exists());
    capture(&browser, "delayed-drive");
    // Monitor late completion without blocking event dispatch.
    while browser.volumes.get().is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(39),
            "Drive failed to attach"
        );
        pump(50);
    }
    assert!(root.join("ready").exists());
    assert_eq!(browser.folder(), second);
    eprintln!("Live drive monitor attached after {:?}", start.elapsed());
    browser.window.upgrade().unwrap().close();
    fixture::until(|| browser.closed.get());
    fs::write(root.join("passed"), b"ok").unwrap();
}
