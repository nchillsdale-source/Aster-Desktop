use super::*;

#[test]
fn space_requires_both_numbers_and_allows_a_full_drive() {
    let info = gio::FileInfo::new();
    info.set_attribute_uint64("filesystem::size", 1024);
    assert_eq!(Capacity::from_info(&info), None);
    info.set_attribute_uint64("filesystem::free", 0);
    assert_eq!(
        Capacity::from_info(&info),
        Some(Capacity {
            total: 1024,
            free: 0
        })
    );
    info.set_attribute_uint64("filesystem::free", 1025);
    assert_eq!(Capacity::from_info(&info), None);
    info.set_attribute_uint64("filesystem::size", 0);
    info.set_attribute_uint64("filesystem::free", 0);
    assert_eq!(Capacity::from_info(&info), None);
}

#[test]
fn admit_local_mounts_only() {
    let disk = Path::new("/dev/sda1");
    let root = Path::new("/run/media/A drive");
    for kind in ["ext4", "btrfs", "xfs", "exfat", "vfat", "ntfs3", "fuseblk"] {
        assert!(local(kind, disk, root));
    }
    for kind in [
        "nfs",
        "nfs4",
        "cifs",
        "fuse.sshfs",
        "fuse.gvfsd-fuse",
        "autofs",
        "overlay",
    ] {
        assert!(!local(kind, disk, root));
    }
    assert!(!local("fuseblk", Path::new("server:/files"), root));
    assert!(local("overlay", Path::new("overlay"), Path::new("/")));
}

#[test]
#[ignore = "scripts/test-wayland lumen_drive_space_timeout"]
fn lumen_drive_space_timeout() {
    use crate::lumen::batch::fixture::{init, open, until};
    let fixture = init();
    let browser = open(fixture.path());
    let state = &browser.drive_space;
    let slow = fixture.path().join("slow");
    let fast = fixture.path().join("fast");
    let sample = Capacity {
        free: 40,
        total: 100,
    };
    // Simulate an uninterruptible filesystem call. No local or remote
    // I/O is issued. The other row must complete before we release it.
    let (release, wait) = std::sync::mpsc::channel();
    request(&browser, slow.clone(), move |_, _| {
        wait.recv_timeout(Duration::from_secs(7)).ok()?;
        Some(sample)
    });
    let second = open(fixture.path());
    request(&browser, fast.clone(), move |_, _| Some(sample));
    // A second window requesting this same mount before the first
    // completion is dispatched must receive the first result, too.
    request(&second, fast.clone(), |_, _| None);
    until(|| state.readings.borrow().get(&fast) == Some(&Some(sample)));
    assert_eq!(second.drive_space.readings.borrow()[&fast], Some(sample));
    second.window.upgrade().unwrap().close();
    assert!(!state.readings.borrow().contains_key(&slow));
    until(|| state.readings.borrow().get(&slow) == Some(&None));
    let duplicated = Arc::new(AtomicBool::new(false));
    let flag = duplicated.clone();
    request(&browser, slow.clone(), move |_, _| {
        flag.store(true, Ordering::Relaxed);
        Some(sample)
    });
    release.send(()).unwrap();
    until(|| REQUESTS.with_borrow(|requests| !requests.contains_key(&slow)));
    assert!(!duplicated.load(Ordering::Relaxed));
    assert_eq!(state.readings.borrow()[&slow], None);
    request(&browser, slow.clone(), move |_, _| Some(sample));
    until(|| state.readings.borrow()[&slow] == Some(sample));
    browser.window.upgrade().unwrap().close();
    until(|| browser.closed.get());
}

#[test]
#[ignore = "scripts/test-wayland lumen_drive_space_replacement"]
fn lumen_drive_space_replacement() {
    use crate::lumen::batch::fixture::{init, open, until};
    let fixture = init();
    let browser = open(fixture.path());
    let path = fixture.path().join("mounted-here");
    let before = Capacity {
        free: 20,
        total: 80,
    };
    let after = Capacity {
        free: 63,
        total: 120,
    };
    let (start, started) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    request(&browser, path.clone(), move |_, _| {
        start.send(()).ok()?;
        wait.recv_timeout(Duration::from_secs(7)).ok()?;
        Some(before)
    });
    until(|| started.try_recv().is_ok());
    // Simulate F5 or a replacement volume arriving at the same path.
    browser.drive_space.invalidate();
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for _ in 0..3 {
        let count = reads.clone();
        request(&browser, path.clone(), move |_, _| {
            count.fetch_add(1, Ordering::Relaxed);
            Some(after)
        });
    }
    assert_eq!(reads.load(Ordering::Relaxed), 0);
    release.send(()).unwrap();
    until(|| !REQUESTS.with_borrow(|requests| requests.contains_key(&path)));
    assert_eq!(reads.load(Ordering::Relaxed), 1);
    assert_eq!(browser.drive_space.readings.borrow()[&path], Some(after));
    browser.window.upgrade().unwrap().close();
}

#[test]
#[ignore = "scripts/test-wayland lumen_drive_space_status"]
fn lumen_drive_space_status() {
    use crate::lumen::batch::fixture::{init, open, settle, until};
    let fixture = init();
    let first = fixture.path().join("first");
    let next = fixture.path().join("next");
    for folder in [&first, &next] {
        std::fs::create_dir(folder).unwrap();
        std::fs::write(folder.join("ready"), b"ok").unwrap();
    }
    let browser = open(&first);
    until(|| !browser.view.space.text().is_empty());
    // The status bar still works when Devices capacity is hidden. A worker
    // inside a kernel call may return even after the request was cancelled.
    browser.show_drive_space(false);
    let (start, started) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let (report, cancelled) = std::sync::mpsc::channel();
    browser.request_status_space(move |path, token| {
        start.send(path.to_owned()).ok()?;
        wait.recv_timeout(Duration::from_secs(7)).ok()?;
        report.send(token.is_cancelled()).ok()?;
        Some(1)
    });
    until(|| started.try_recv().is_ok_and(|path| path == first));
    browser.change(next.clone());
    until(|| browser.current.borrow().is_none() && browser.folder() == next);
    assert_eq!(browser.listing.borrow().entries[0].path, next.join("ready"));
    browser.request_status_space(|_, _| Some(42));
    let expected = format!("{} {}", glib::format_size(42), tr("free"));
    until(|| browser.view.space.text() == expected);
    release.send(()).unwrap();
    until(|| cancelled.try_recv().is_ok_and(|yes| yes));
    settle();
    assert_eq!(browser.view.space.text(), expected);
    // A timed-out result cannot overwrite the next one either.
    let (release, wait) = std::sync::mpsc::channel();
    browser.request_status_space(move |_, _| {
        wait.recv_timeout(Duration::from_secs(7)).ok()?;
        Some(3)
    });
    until(|| browser.drive_space.status.borrow().is_none());
    assert!(browser.view.space.text().is_empty());
    release.send(()).unwrap();
    settle();
    assert!(browser.view.space.text().is_empty());
    browser.window.upgrade().unwrap().close();
}

#[test]
#[ignore = "scripts/test-wayland lumen_drive_space"]
fn lumen_drive_space() {
    use crate::lumen::{
        batch::fixture::{init, open, settle, until},
        tests::capture_window,
    };
    let fixture = init();
    let browser = open(fixture.path());
    let window = browser.window.upgrade().unwrap();
    let space = &browser.drive_space;
    let root = Path::new("/");
    until(|| space.readings.borrow().contains_key(root));
    let size = space.readings.borrow()[root].expect("the lab root is a local disk");
    // The guest root can reserve blocks for the administrator. Its
    // available count for the unprivileged GUI must exclude those.
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the literal is NUL-terminated, statvfs initializes the
    // supplied buffer on success and we check its return value first.
    assert_eq!(
        unsafe { libc::statvfs(c"/".as_ptr(), stats.as_mut_ptr()) },
        0
    );
    // SAFETY: statvfs returned success.
    let stats = unsafe { stats.assume_init() };
    let available = stats.f_bavail * stats.f_frsize;
    let free = stats.f_bfree * stats.f_frsize;
    assert_eq!(size.total, stats.f_blocks * stats.f_frsize);
    eprintln!(
        "Drive free {} available {available} including reserved {free}",
        size.free
    );
    if free > available {
        assert!(size.free.abs_diff(available) < size.free.abs_diff(free));
    }
    let first_button = space.rows.borrow()[0].button.clone();
    let first_label = space.rows.borrow()[0].label.clone();
    assert_eq!(first_label.text().as_str(), size.text());
    assert!(first_button
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains(&size.text()));
    assert!(first_label.is_mapped());
    let mut options = settings::options();
    options.drive_space = false;
    config::save(settings::KEY, &options).unwrap();
    until(|| !first_label.is_visible());
    assert!(space.readings.borrow().is_empty() && space.timer.borrow().is_none());
    assert_eq!(first_button.tooltip_text().as_deref(), Some("/"));
    options.drive_space = true;
    config::save(settings::KEY, &options).unwrap();
    until(|| first_label.is_mapped() && space.readings.borrow().contains_key(root));
    browser.view.toggle.clicked();
    settle();
    assert!(space.readings.borrow().is_empty() && space.timer.borrow().is_none());
    browser.view.toggle.clicked();
    until(|| space.readings.borrow().contains_key(root));

    // A second row exercises the device menu's reserved width, a long
    // name and a missing mount. No real drive is attached or changed.
    let detail = label();
    let (row, button) = browser.place_row("Project backup", Icon::Removable, true, Some(&detail));
    row.add(&view::button(
        "device",
        "view-more-symbolic",
        "Device Actions",
    ));
    browser.view.places.add(&row);
    row.show_all();
    let mut demo = Row {
        root: None,
        hint: "Project backup\n/run/media/sample".to_owned(),
        button,
        label: detail,
    };
    demo.update(&Readings::new(), true);
    assert_eq!(demo.label.text().as_str(), tr("Not mounted"));
    let path = fixture.path().to_owned();
    demo.root = Some(path.clone());
    let unavailable = Readings::from([(path.clone(), read(&path, &gio::Cancellable::new()))]);
    demo.update(&unavailable, true);
    assert_eq!(demo.label.text().as_str(), tr("Space unavailable"));
    let example = Capacity {
        total: 2_000_000_000_000,
        free: 375_000_000_000,
    };
    demo.update(&Readings::from([(path, Some(example))]), true);
    for (width, scaled) in [(188, false), (144, false), (320, false), (144, true)] {
        if scaled {
            config::save(
                "accessibility",
                &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
            )
            .unwrap();
            until(crate::accessibility::reduce_motion);
        }
        config::save("lumen-sidebar", &width).unwrap();
        until(|| browser.view.sidebar.allocated_width() == width);
        settle();
        let table = &browser.view.table;
        let size = table.column(1).unwrap();
        for status in [tr("Counting…"), tr("Unknown"), tr("Limit")] {
            let text = table.create_pango_layout(Some(status)).pixel_size().0;
            assert!(size.width() >= text + 14, "{status} clipped at {width}");
        }
        assert_eq!(demo.label.text().as_str(), example.text());
        let hint = demo.button.tooltip_text().unwrap();
        assert!(hint.contains("Project backup") && hint.contains(&example.text()));
        let (line_width, height) = demo.label.layout().unwrap().pixel_size();
        assert!(line_width <= demo.label.allocated_width() + 1);
        assert!(height <= demo.label.allocated_height());
        assert!(demo.label.allocated_width() <= width);
        let suffix = if scaled { "-large" } else { "" };
        capture_window(&window, &format!("device-space-{width}{suffix}"));
    }
    window.close();
    settle();
    assert!(space.readings.borrow().is_empty() && space.timer.borrow().is_none());
}

#[test]
fn navigating_does_not_recheck_unrelated_mounts() {
    let roots: Vec<_> = [
        "/",
        "/media/archive",
        "/media/archive/usb",
        "/media/slow",
        "/new",
    ]
    .map(PathBuf::from)
    .into();
    let known = roots[..4].iter().map(|path| (path.clone(), None)).collect();
    let changed = |path: &str| targets(roots.clone(), Path::new(path), &known);
    assert_eq!(
        changed("/home/photos"),
        [roots[0].clone(), roots[4].clone()]
    );
    assert_eq!(
        changed("/media/archive/usb/A"),
        [roots[2].clone(), roots[4].clone()]
    );
    assert_eq!(
        changed("/media/archive/usb2"),
        [roots[1].clone(), roots[4].clone()]
    );
    assert_eq!(changed("/media/slow"), [roots[3].clone(), roots[4].clone()]);
    assert_eq!(
        targets(roots.clone(), Path::new("/"), &Readings::new()),
        roots
    );
}
