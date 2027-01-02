use super::*;
use std::{
    ffi::OsString,
    os::unix::{
        ffi::OsStringExt,
        fs::{symlink, FileExt, PermissionsExt},
    },
    time::Instant,
};
use tempfile::{Builder, TempDir};

struct Fixture {
    tmp: TempDir,
    home: PathBuf,
    drive: PathBuf,
    cache: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = Builder::new().prefix("aster-search-").tempdir().unwrap();
        let home = tmp.path().join("My Home");
        let drive = tmp.path().join("External SSD");
        let cache = tmp.path().join("Cache");
        for dir in [&home, &drive, &cache] {
            config::ensure_directory(dir).unwrap();
        }
        Self {
            tmp,
            home,
            drive,
            cache,
        }
    }

    fn plan(&self, prefs: Preferences) -> Plan {
        Plan::fixture(
            self.tmp.path(),
            self.home.clone(),
            self.cache.clone(),
            prefs,
        )
    }

    fn mounted(&self) -> Plan {
        let mut plan = self.plan(Preferences::default());
        plan.add_volume(self.drive.clone(), "/dev/fixture".into());
        plan
    }
}

fn read(service: &Search, plan: &Plan, text: &str) -> Vec<Hit> {
    let text = query::fold(text);
    let mut q = Query::new(&plan.home, &text);
    let indexes = &service.state.lock().unwrap().indexes;
    for (id, _) in plan.volumes() {
        if let Some(index) = indexes.get(&id) {
            index.search(&mut q, || false).unwrap();
        }
    }
    q.finish(plan, &|| false)
}

#[test]
fn mounted_external_drives_join_and_leave_without_rebuilding_the_system() {
    use crate::lumen::mount::local;
    for kind in [
        "exfat", "vfat", "ntfs", "ntfs3", "ext4", "xfs", "btrfs", "fuseblk", "hfsplus",
    ] {
        assert!(
            local(
                kind,
                Path::new("/dev/sdb1"),
                Path::new("/run/media/owner/Travel SSD")
            ),
            "{kind}"
        );
    }
    for kind in [
        "proc",
        "sysfs",
        "devtmpfs",
        "nfs",
        "cifs",
        "fuse.sshfs",
        "autofs",
        "tmpfs",
        "fuse.gvfsd-fuse",
    ] {
        assert!(
            !local(kind, Path::new("server"), Path::new("/mnt/Other")),
            "{kind}"
        );
    }
    let f = Fixture::new();
    let service = Search::default();
    let internal = f.plan(Preferences::default());
    let system_id = internal.volumes()[0].0;
    let system_name = f.cache.join(format!("{system_id:016x}.names"));
    fs::write(f.home.join("Budget.ods"), "private").unwrap();
    service.build(&internal, Request::Use, 0).unwrap();
    let original = fs::metadata(&system_name).unwrap().ino();
    fs::write(f.drive.join("Budget.ods"), "another drive").unwrap();
    let mounted = f.mounted();
    service.build(&mounted, Request::Use, 0).unwrap();
    assert_eq!(fs::metadata(&system_name).unwrap().ino(), original);
    assert_eq!(service.status().volumes, 2);
    let mut drives = Query::new(&f.home, "external ssd");
    mounted.recent(&mut drives, 0, None, &|| false);
    let drives = drives.finish(&mounted, &|| false);
    assert_eq!(drives.len(), 1);
    assert!(drives[0].folder && drives[0].drive);
    assert_eq!(drives[0].path, f.drive);
    let hits = read(&service, &mounted, "budget");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].path, f.home.join("Budget.ods"));
    assert_eq!(hits[1].path, f.drive.join("Budget.ods"));
    assert_eq!(read(&service, &mounted, "ssd budget"), [hits[1].clone()]);
    assert_eq!(
        read(&service, &mounted, &hits[1].path.to_string_lossy()),
        [hits[1].clone()]
    );
    let restarted = Search::default();
    restarted.build(&mounted, Request::Inspect, 0).unwrap();
    assert_eq!(hits, read(&restarted, &mounted, "budget"));
    fs::remove_file(&hits[1].path).unwrap();
    assert_eq!(read(&restarted, &mounted, "budget"), [hits[0].clone()]);
    restarted.build(&internal, Request::Use, 0).unwrap();
    assert_eq!(restarted.status().volumes, 1);
    assert_eq!(fs::read_dir(&f.cache).unwrap().count(), 1);
    assert_eq!(fs::metadata(&system_name).unwrap().ino(), original);
}

#[test]
fn a_separate_home_is_indexed_before_the_system_and_other_drives() {
    let f = Fixture::new();
    let mut plan = f.mounted();
    plan.add_volume(f.home.clone(), "/dev/home".into());
    let volumes = plan.volumes();
    assert_eq!(volumes[0].1, f.home);
    assert_eq!(volumes.len(), 3);
    let document = f.home.join("My report.pdf");
    fs::write(&document, "").unwrap();
    let service = Search::default();
    service.build(&plan, Request::Use, 0).unwrap();
    let hits = read(&service, &plan, "report");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, document);
    assert_eq!(service.status().count, 1);
}

#[test]
fn search_indexes_names_only_and_rechecks_permission_type_and_identity() {
    let f = Fixture::new();
    let folder = f.home.join("Research");
    fs::create_dir(&folder).unwrap();
    let doc = folder.join("2026 Notes.txt");
    fs::write(&doc, "unique secret content").unwrap();
    let program = folder.join("Project.AppImage");
    fs::write(&program, "AppImage").unwrap();
    let desktop = folder.join("Shortcut.desktop");
    fs::write(&desktop, "[Desktop Entry]").unwrap();
    let script = folder.join("show.sh");
    fs::write(&script, "exit").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    symlink(&doc, folder.join("alias")).unwrap();
    symlink(&folder, folder.join("loop")).unwrap();
    let _socket = std::os::unix::net::UnixListener::bind(folder.join("socket")).unwrap();
    fs::write(folder.join(".hidden"), "").unwrap();
    fs::write(f.cache.join("unrelated"), "").unwrap();
    let trash = f.drive.join(".Trash-1000/files");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("tossed.txt"), "").unwrap();
    let plan = f.mounted();
    let service = Search::default();
    service.build(&plan, Request::Use, 0).unwrap();
    for term in [
        "unique secret",
        "alias",
        "loop",
        "socket",
        "hidden",
        "tossed",
        "unrelated",
    ] {
        assert!(read(&service, &plan, term).is_empty(), "{term}");
    }
    for term in ["appimage", "desktop", "show.sh"] {
        assert!(read(&service, &plan, term)[0].reveal_only);
    }
    let hit = &read(&service, &plan, "Research notes")[0];
    assert_eq!(hit.path, doc);
    assert!(!hit.reveal_only && !hit.folder);
    assert_eq!(
        read(&service, &plan, "~/Research/2026 Notes.txt"),
        std::slice::from_ref(hit)
    );
    assert_eq!(read(&service, &plan, "research")[0].path, folder);
    assert!(read(&service, &plan, "/2026").is_empty());
    if unsafe { libc::geteuid() } != 0 {
        fs::set_permissions(&doc, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(read(&service, &plan, "notes").is_empty());
        fs::set_permissions(&doc, fs::Permissions::from_mode(0o600)).unwrap();
    }
    fs::rename(&doc, folder.join("moved")).unwrap();
    symlink(&script, &doc).unwrap();
    assert!(plan.inspect(&doc, Kind::File).is_none());
    fs::remove_file(&doc).unwrap();
    fs::write(&doc, "replacement").unwrap();
    assert_ne!(
        plan.inspect(&doc, Kind::File).unwrap().identity,
        hit.identity
    );
    let hidden = f.plan(Preferences {
        hidden: true,
        ..Preferences::default()
    });
    service.build(&hidden, Request::Use, 0).unwrap();
    assert_eq!(read(&service, &hidden, "hidden").len(), 1);
    assert!(read(&service, &hidden, "tossed").is_empty());
    service.build(&hidden, Request::Clear, 0).unwrap();
    assert!(service.state.lock().unwrap().indexes.is_empty());
    assert!(f.cache.join("unrelated").exists() && doc.exists());
    assert_eq!(fs::read_dir(&f.cache).unwrap().count(), 1);
}

#[test]
fn home_scope_recent_files_invalid_bytes_and_cancelled_build() {
    let f = Fixture::new();
    let plan = f.plan(Preferences {
        home_only: true,
        ..Preferences::default()
    });
    let dir = f.home.join("Projects");
    fs::create_dir(&dir).unwrap();
    let unsafe_name = OsString::from_vec(b"plan-\xff\n.pdf".to_vec());
    fs::write(dir.join(&unsafe_name), "").unwrap();
    fs::write(f.drive.join("plan-2026.pdf"), "").unwrap();
    let service = Search::default();
    service.build(&plan, Request::Use, 0).unwrap();
    let hits = read(&service, &plan, "plan-");
    assert_eq!(hits.len(), 1);
    assert!(!hits[0].name().contains('\n'));
    assert_eq!(hits[0].path, dir.join(unsafe_name));
    fs::write(dir.join("new-project.txt"), "").unwrap();
    let mut q = Query::new(&f.home, "new-project");
    plan.recent(&mut q, 0, Some(&dir), &|| false);
    assert_eq!(q.finish(&plan, &|| false).len(), 1);
    let mut writer = Writer::new(tempfile::tempfile().unwrap(), now());
    assert_eq!(
        plan.walk(f.tmp.path(), &mut writer, &|| true, |_| {})
            .unwrap_err()
            .kind(),
        io::ErrorKind::Interrupted
    );
    let mounted = f.mounted();
    let mut recent = Query::new(&f.home, "plan-2026");
    mounted.recent(&mut recent, 0, None, &|| false);
    assert_eq!(
        recent.finish(&mounted, &|| false)[0].path,
        f.drive.join("plan-2026.pdf")
    );
}

#[test]
fn partial_groups_and_stored_filters_preserve_unicode_and_query_semantics() {
    let file = tempfile::tempfile().unwrap();
    let mut writer = Writer::new(file.try_clone().unwrap(), 500);
    let dir = Path::new("/media/Ámbar Travel/Projects");
    let home = Path::new("/home/guest");
    let entries = [
        "notes.txt",
        "Notes",
        "notes-2027.txt",
        "old notes.md",
        "Straße.ods",
        "Café.pdf",
        "north coast.png",
        "über.jpg",
        "abc;$(x)*.pdf",
    ];
    for name in entries {
        writer.push(dir, OsStr::new(name), Kind::File).unwrap();
    }
    writer.publish().unwrap();
    let mut first = Query::new(home, "notes");
    assert_eq!(writer.index.search(&mut first, || false).unwrap(), 1);
    assert_eq!(
        first.paths(),
        ["Notes", "notes.txt", "notes-2027.txt", "old notes.md"].map(|name| dir.join(name))
    );
    for number in 0..16897 {
        writer
            .push(
                dir,
                OsStr::new(&format!("Document-{number:05}")),
                Kind::File,
            )
            .unwrap();
    }
    let count = writer.count;
    let index = writer.finish(7).unwrap();
    use std::io::{Seek, SeekFrom};
    let mut file = file;
    file.seek(SeekFrom::Start(0)).unwrap();
    let (loaded, n) = Index::load(file, 7).unwrap();
    assert_eq!(n, count);
    for db in [index, loaded] {
        for (input, expected) in [
            ("STRASSE", "Straße.ods"),
            ("cafe\u{301}", "Café.pdf"),
            ("ámbar north .png", "north coast.png"),
            ("Projects/über", "über.jpg"),
            ("$(x)*", "abc;$(x)*.pdf"),
            ("document-16789", "Document-16789"),
            ("/media/ámbar travel/projects/Café.pdf", "Café.pdf"),
        ] {
            let text = query::fold(input);
            let mut q = Query::new(home, &text);
            db.search(&mut q, || false).unwrap();
            assert_eq!(q.paths(), [dir.join(expected)], "{input}");
        }
        let mut broad = Query::new(home, "doc");
        assert_eq!(db.search(&mut broad, || true).unwrap(), 0);
        db.search(&mut broad, || false).unwrap();
        let paths = broad.paths();
        assert_eq!(paths.len(), LIMIT * 2);
        assert_eq!(paths[0], dir.join("Document-00000"));
    }
}

#[test]
fn cache_lock_ends_with_the_writer_even_when_a_descriptor_is_duplicated() {
    let fixture = Fixture::new();
    let first = Cache::open(&fixture.cache).unwrap();
    let duplicate = first.lock.try_clone().unwrap();
    assert!(Cache::open(&fixture.cache).is_err());
    drop(first);
    let next = Cache::open(&fixture.cache).unwrap();
    drop(duplicate);
    assert!(Cache::open(&fixture.cache).is_err());
    drop(next);
    assert!(Cache::open(&fixture.cache).is_ok());
}

#[test]
fn private_cache_recovers_from_truncation_and_never_follows_cache_links() {
    let f = Fixture::new();
    let mut cache = Cache::open(&f.cache).unwrap();
    assert!(Cache::open(&f.cache).is_err());
    let mut writer = Writer::new(cache.stage().unwrap(), now());
    writer
        .push(&f.home, OsStr::new("notes"), Kind::File)
        .unwrap();
    writer.finish(42).unwrap();
    cache.commit(42).unwrap();
    assert_eq!(fs::metadata(cache.name(42)).unwrap().mode() & 0o777, 0o600);
    let alias = f.home.join("linked-index");
    fs::hard_link(cache.name(42), &alias).unwrap();
    assert!(cache.read(42).is_err());
    fs::remove_file(alias).unwrap();
    assert!(cache.read(42).is_ok());
    let file = File::options().write(true).open(cache.name(42)).unwrap();
    file.write_all_at(&u64::MAX.to_le_bytes(), 32).unwrap();
    assert!(cache.read(42).is_err());
    file.set_len(3).unwrap();
    assert!(cache.read(42).is_err());
    let target = f.home.join("private");
    fs::write(&target, "untouched").unwrap();
    symlink(&target, cache.name(43)).unwrap();
    assert!(cache.read(43).is_err());
    cache.prune(&[], true).unwrap();
    assert_eq!(fs::read_to_string(target).unwrap(), "untouched");
    drop(cache);
    let link = f.home.join("cache");
    symlink(&f.cache, &link).unwrap();
    assert!(Cache::open(&link).is_err());
}

#[test]
fn cache_publish_and_cleanup_apply_only_to_the_generation_we_opened() {
    let fixture = Fixture::new();
    let mut cache = Cache::open(&fixture.cache).unwrap();
    let temp = fixture.cache.join("building");
    let alias = fixture.home.join("alias");
    let completed = cache.name(11);
    let writer = cache.stage().unwrap();
    fs::hard_link(&temp, &alias).unwrap();
    assert!(cache.commit(11).is_err());
    fs::remove_file(&alias).unwrap();
    fs::rename(&temp, &alias).unwrap();
    fs::write(&temp, b"unrelated").unwrap();
    assert!(cache.commit(11).is_err());
    assert!(!completed.exists());
    drop(writer);
    drop(cache);
    assert_eq!(fs::read(&temp).unwrap(), b"unrelated");
}

#[test]
fn rare_queries_read_only_a_fraction_of_the_name_blocks() {
    let large = std::env::var_os("ASTER_BENCH_FILE_SEARCH").is_some();
    let n = if large { 1_000_000 } else { 40_000 };
    let start = Instant::now();
    let file = tempfile::tempfile().unwrap();
    let mut writer = Writer::new(file.try_clone().unwrap(), now());
    let mut number = 13u64;
    let mut dir = PathBuf::new();
    for i in 0..n {
        if i % 100 == 0 {
            dir = PathBuf::from(format!("/home/aster/Projects/Client No. {}/Docs", i / 100));
        }
        number = number.wrapping_mul(6364136223846793005).wrapping_add(1);
        let name = if i == 31533 {
            "Winter-Expedition-Photos.pdf".to_owned()
        } else {
            format!("report-{number:016x}.pdf")
        };
        writer.push(&dir, OsStr::new(&name), Kind::File).unwrap();
    }
    let index = writer.finish(19).unwrap();
    let home = Path::new("/home/aster");
    let mut query = Query::new(home, "expedition");
    let build = start.elapsed();
    let start = Instant::now();
    let reads = index.search(&mut query, || false).unwrap();
    assert_eq!(query.paths().len(), 1);
    assert!(reads < n / 128 / 10, "Read {reads} blocks");
    eprintln!(
        "{n} names · {} bytes · built in {build:?} · expedition {reads} blocks in {:?}",
        file.metadata().unwrap().len(),
        start.elapsed()
    );
    if large {
        for input in [
            "winter",
            "expedition",
            "45a91",
            "client photos",
            ".pdf",
            "r",
        ] {
            let start = Instant::now();
            let mut q = Query::new(home, input);
            let blocks = index.search(&mut q, || false).unwrap();
            eprintln!(
                "{input:?} · {blocks} blocks in {:?} · {} candidates",
                start.elapsed(),
                q.paths().len()
            );
        }
    }
}

fn advanced(service: &Search, plan: &Plan, criteria: &Criteria) -> io::Result<Vec<Hit>> {
    let mut q = Query::new(&plan.home, &criteria.text);
    q.restrict(plan, criteria, 1)?;
    for (id, root) in plan.volumes() {
        if criteria.location.as_ref().is_some_and(|s| s.volume != root) {
            continue;
        }
        if let Some(idx) = service.state.lock().unwrap().indexes.get(&id) {
            idx.search(&mut q, || false)?;
        }
    }
    Ok(q.finish(plan, &|| false))
}

#[test]
fn advanced_search_checks_live_metadata_before_ranking_and_readmits_matches() {
    use filters::{Category, Filters, Period};
    let f = Fixture::new();
    let plan = f.mounted();
    let project = f.home.join("Long Project Name");
    fs::create_dir(&project).unwrap();
    for n in 0..(LIMIT * 3) {
        fs::write(project.join(format!("{n}.pdf")), b"tiny").unwrap();
    }
    let late = project.join("longest eligible result with uppercase.PDF");
    let old = project.join("old.pdf");
    let elsewhere = f.drive.join("report.pdf");
    fs::write(&late, b"123456").unwrap();
    fs::write(&old, b"123456").unwrap();
    File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(UNIX_EPOCH)
        .unwrap();
    fs::write(&elsewhere, b"123456").unwrap();
    fs::write(project.join("same-size.jpg"), b"123456").unwrap();
    fs::write(f.home.join("report.pdf"), b"123456").unwrap();
    fs::create_dir(project.join("Folder.pdf")).unwrap();
    symlink(&late, project.join("linked.pdf")).unwrap();
    let service = Search::default();
    service.build(&plan, Request::Use, 0).unwrap();
    let mut criteria = Criteria {
        filters: Filters {
            category: Category::Pdf,
            modified: Period::Seven,
            min: Some(6),
            max: Some(6),
            ..Default::default()
        },
        location: plan.location(&project, None),
        ..Default::default()
    };
    let select = |query: &Criteria| {
        advanced(&service, &plan, query)
            .unwrap()
            .into_iter()
            .map(|hit| hit.path)
            .collect::<Vec<_>>()
    };
    assert_eq!(select(&criteria), std::slice::from_ref(&late));
    criteria.text = "eligible".into();
    fs::write(&late, b"12345").unwrap();
    assert!(select(&criteria).is_empty());
    fs::write(&late, b"123456").unwrap();
    assert_eq!(select(&criteria), std::slice::from_ref(&late));
    criteria.text.clear();
    criteria.location = plan.location(&f.drive, None);
    assert_eq!(select(&criteria), [elsewhere]);
    assert_eq!(
        advanced(&service, &f.plan(Preferences::default()), &criteria)
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotConnected
    );
    assert_eq!(
        advanced(
            &service,
            &f.plan(Preferences {
                home_only: true,
                ..Default::default()
            }),
            &criteria
        )
        .unwrap_err()
        .kind(),
        io::ErrorKind::NotConnected
    );
    criteria.location = plan.location(&project, None);
    criteria.filters = Filters {
        category: Category::Folders,
        ..Default::default()
    };
    assert_eq!(select(&criteria), [project.join("Folder.pdf")]);
}

#[test]
fn saved_roots_reject_missing_media_links_and_replacements_without_fallback() {
    let f = Fixture::new();
    let plan = f.mounted();
    let folder = f.drive.join("Plans");
    fs::create_dir(&folder).unwrap();
    let location = plan.location(&folder, None).unwrap();
    let root = SavedRoot::capture(&plan, &location).unwrap();
    let bytes = serde_json::to_vec(&root).unwrap();
    let restored: SavedRoot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(restored.resolve(&plan), Some(location));
    assert!(restored.resolve(&f.plan(Preferences::default())).is_none());
    let mut other = serde_json::to_value(&restored).unwrap();
    other["id"]["Session"]["instance"] = serde_json::json!(234);
    let swapped: SavedRoot = serde_json::from_value(other).unwrap();
    assert!(swapped.resolve(&plan).is_none());
    let backup = f.drive.join("Original");
    fs::rename(&folder, &backup).unwrap();
    assert!(restored.resolve(&plan).is_none());
    symlink(&backup, &folder).unwrap();
    assert!(restored.resolve(&plan).is_none());
    fs::remove_file(&folder).unwrap();
    fs::create_dir(&folder).unwrap();
    assert!(restored.resolve(&plan).is_none());
}

#[test]
fn project_root_skips_unrelated_index_blocks_even_for_a_blank_name() {
    use filters::{Category, Filters};
    let f = Fixture::new();
    let plan = f.mounted();
    let project = f.home.join("Équinoxe Project");
    fs::create_dir(&project).unwrap();
    let mut writer = Writer::new(tempfile::tempfile().unwrap(), now());
    let n = if std::env::var_os("ASTER_BENCH_FILE_SEARCH").is_some() {
        1_000_000
    } else {
        32_768
    };
    let directories = [f.home.join("Other"), f.drive.join("Documents")];
    for i in 0..n {
        if i == 20_002 {
            writer
                .push(
                    &project.join("Diagrams"),
                    OsStr::new("New logo.SVG"),
                    Kind::File,
                )
                .unwrap();
            writer
                .push(&project, OsStr::new("notes.rtf"), Kind::File)
                .unwrap();
            writer
                .push(
                    &f.home.join("Équinoxe Project copy"),
                    OsStr::new("Wrong logo.svg"),
                    Kind::File,
                )
                .unwrap();
        } else {
            writer
                .push(
                    &directories[i / 100 % 2],
                    OsStr::new(&format!("image-{i}.png")),
                    Kind::File,
                )
                .unwrap();
        }
    }
    let index = writer.finish(9).unwrap();
    let criteria = Criteria {
        filters: Filters {
            category: Category::Images,
            ..Default::default()
        },
        location: plan.location(&project, None),
        ..Default::default()
    };
    let mut query = Query::new(&plan.home, "");
    query.restrict(&plan, &criteria, 1).unwrap();
    let start = Instant::now();
    let blocks = index.search(&mut query, || false).unwrap();
    assert_eq!(query.paths(), [project.join("Diagrams/New logo.SVG")]);
    assert!(blocks < n / 128 / 8, "read {blocks} unrelated blocks");
    eprintln!(
        "Project and type across {n} names · {blocks} blocks in {:?}",
        start.elapsed()
    );
}
