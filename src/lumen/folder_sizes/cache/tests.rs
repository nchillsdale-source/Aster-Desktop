use super::*;
use std::fs;

fn stamp(path: &Path) -> Stamp {
    Stamp::new(&fs::metadata(path).unwrap())
}

fn saved(key: Key, ids: Vec<i32>) -> Saved {
    Saved {
        key,
        ids,
        bytes: 3,
        used: 0,
    }
}

#[test]
fn overlapping_walks_and_changes_during_a_count() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let nested = root.join("deep");
    fs::create_dir(&nested).unwrap();
    let file = nested.join("test");
    fs::write(&file, b"abc").unwrap();
    let monitor = Arc::new(watch::open().unwrap());
    let mut index = Index::default();
    let mut a = Recording::new(monitor.clone(), &mut index);
    let mut b = Recording::new(monitor.clone(), &mut index);
    let parent = stamp(root);
    let child = stamp(&nested);
    let outer = File::open(root).unwrap();
    let inner = File::open(&nested).unwrap();
    a.watch(&outer, true);
    a.watch(&inner, true);
    b.watch(&inner, true);
    a.finish(root, parent, Total::Bytes(3));
    b.finish(&nested, child, Total::Bytes(3));
    assert!(index.complete(a).is_empty());
    assert_eq!(index.entries.len(), 1);
    // A child write changes neither directory's stamp. It must invalidate
    // both the completed parent and the unpublished nested count.
    fs::write(&file, b"different").unwrap();
    assert_eq!(stamp(root), parent);
    assert_eq!(stamp(&nested), child);
    assert_eq!(
        index.invalidate(watch::drain(&monitor).unwrap()),
        HashSet::from([parent])
    );
    index.collect(&monitor);
    assert!(!index.retired.is_empty());
    assert_eq!(index.complete(b), HashSet::from([child]));
    index.collect(&monitor);
    assert!(index.entries.is_empty() && index.changed.is_empty() && index.retired.is_empty());
    assert_eq!(index.watches, 0);
}

#[test]
fn a_slow_drive_cannot_force_repeated_rescans_on_another_drive() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let file = root.join("report");
    fs::write(&file, b"old").unwrap();
    let key = Key::new(stamp(root), root);
    let handle = File::open(root).unwrap();
    let queue = Arc::new(watch::open().unwrap());
    let mut index = Index::default();
    let blocked = Recording::new(queue.clone(), &mut index);
    let count = |index: &mut Index, bytes| {
        let mut scan = Recording::new(queue.clone(), index);
        scan.watch(&handle, true);
        scan.finish(root, key.stamp, Total::Bytes(bytes));
        scan
    };
    let early = count(&mut index, 3);
    let original = early.rows[0].ids.clone();
    fs::write(&file, b"edited").unwrap();
    index.invalidate(watch::drain(&queue).unwrap());
    assert_eq!(index.complete(early), HashSet::from([key.stamp]));
    index.collect(&queue);
    let current = count(&mut index, 6);
    assert_eq!(current.rows[0].ids, original);
    assert!(index.complete(current).is_empty());
    assert_eq!(index.entries[&key].bytes, 6);
    assert!(index.complete(blocked).is_empty());
    index.collect(&queue);
    fs::write(&file, b"new").unwrap();
    assert_eq!(
        index.invalidate(watch::drain(&queue).unwrap()),
        HashSet::from([key.stamp])
    );
}

#[test]
fn shutdown_retires_only_unshared_watches_and_stops_new_registrations() {
    let fixture = tempfile::tempdir().unwrap();
    let keep = fixture.path().join("keep");
    let busy = fixture.path().join("pending");
    fs::create_dir(&keep).unwrap();
    fs::create_dir(&busy).unwrap();
    let queue = Arc::new(watch::open().unwrap());
    let mut index = Index::default();
    let a = File::open(&keep).unwrap();
    let b = File::open(&busy).unwrap();
    let mut finished = Recording::new(queue.clone(), &mut index);
    let mut blocked = Recording::new(queue.clone(), &mut index);
    finished.watch(&a, true);
    let retained = finished.ids[0];
    finished.finish(&keep, stamp(&keep), Total::Bytes(0));
    blocked.watch(&a, true);
    blocked.watch(&b, true);
    let retired = blocked.ids[1];
    assert!(index.complete(finished).is_empty());
    index.seal(&queue).unwrap();
    assert_eq!(watch::drain(&queue), Some(HashSet::from([retired])));
    assert!(blocked.register(&b, true).is_none());
    fs::write(busy.join("changed"), b"new").unwrap();
    assert!(watch::drain(&queue).unwrap().is_empty());
    fs::write(keep.join("changed"), b"new").unwrap();
    assert_eq!(watch::drain(&queue), Some(HashSet::from([retained])));
}

#[test]
fn shutdown_never_waits_for_an_in_progress_registration() {
    let queue = Arc::new(watch::open().unwrap());
    let mut index = Index::default();
    let work = Recording::new(queue.clone(), &mut index);
    let _guard = work.registrations.lock().unwrap();
    assert!(index.seal(&queue).is_none());
}

#[test]
fn cancelled_overlapping_scan_keeps_a_shared_watch() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let handle = File::open(root).unwrap();
    let monitor = Arc::new(watch::open().unwrap());
    let mut index = Index::default();
    let scans = [Total::Unknown, Total::Bytes(0)]
        .map(|value| (Recording::new(monitor.clone(), &mut index), value));
    for (mut scan, value) in scans {
        scan.watch(&handle, true);
        scan.finish(root, stamp(root), value);
        index.complete(scan);
        index.collect(&monitor);
    }
    assert_eq!(index.watches, 1);
    let original = stamp(root);
    fs::write(root.join("created"), b"new file").unwrap();
    assert_eq!(
        index.invalidate(watch::drain(&monitor).unwrap()),
        HashSet::from([original])
    );
    assert_eq!(index.watches, 0);
}

#[test]
fn dropped_changed_or_external_hard_links_are_never_reused() {
    let fixture = tempfile::tempdir().unwrap();
    let parent = fixture.path().join("parent");
    fs::create_dir(&parent).unwrap();
    let item = parent.join("here");
    let elsewhere = fixture.path().join("there");
    fs::write(&item, b"abc").unwrap();
    fs::hard_link(&item, &elsewhere).unwrap();
    let original = stamp(&parent);
    let monitor = Arc::new(watch::open().unwrap());
    let mut index = Index::default();
    let mut scan = Recording::new(monitor.clone(), &mut index);
    scan.watch(&File::open(&parent).unwrap(), true);
    scan.watch(&File::open(&item).unwrap(), false);
    scan.finish(&parent, original, Total::Bytes(3));
    index.complete(scan);
    fs::write(elsewhere, b"outside the watched tree").unwrap();
    assert_eq!(stamp(&parent), original);
    assert_eq!(
        index.invalidate(watch::drain(&monitor).unwrap()),
        HashSet::from([original])
    );
    assert!(index.entries.is_empty());
}

#[test]
fn bounded_snapshot_refuses_incomplete_and_duplicate_records() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let key = Key::new(stamp(root), root);
    let encoded = |rows: Vec<Saved>| serde_json::to_vec(&rows).unwrap();
    for bad in [
        vec![],
        vec![saved(key, vec![])],
        vec![saved(key, vec![-1])],
        vec![saved(key, vec![1; MAX_WATCHES + 1])],
        vec![saved(key, vec![1]), saved(key, vec![2])],
    ] {
        assert!(decode(&encoded(bad)).is_none());
    }
    assert!(decode(b"invalid data").is_none());
    let valid = encoded(vec![saved(key, vec![1, 2])]);
    assert!(!String::from_utf8_lossy(&valid).contains(root.to_str().unwrap()));
    let index = decode(&valid).unwrap();
    assert_eq!(index.entries[&key].bytes, 3);
    assert_eq!(index.watches, 2);
}

#[test]
fn capacity_evicts_least_recent_and_limits_pending_changes() {
    let fixture = tempfile::tempdir().unwrap();
    let original = stamp(fixture.path());
    let mut index = Index::default();
    let at = |n: usize| Key {
        stamp: original,
        at: n as u64,
    };
    for i in 0..MAX_TOTALS {
        index.insert(saved(at(i), vec![(i + 1) as i32]));
    }
    index.insert(saved(at(0), vec![1]));
    index.insert(saved(at(MAX_TOTALS), vec![i32::MAX]));
    assert_eq!(index.entries.len(), MAX_TOTALS);
    assert_eq!(index.usage.len(), MAX_TOTALS);
    assert!(index.entries.contains_key(&at(0)));
    assert!(!index.entries.contains_key(&at(1)));
    assert_eq!(index.watches, MAX_TOTALS);
    index.pending.push(Arc::new(Mutex::new(Some(Vec::new()))));
    index.invalidate((1..=MAX_WATCHES as i32 + 1).collect());
    assert!(!index.within_budget());
}

#[test]
fn hits_and_invalidations_keep_eviction_order_in_sync() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    fs::create_dir(root.join("recent")).unwrap();
    let mut listing = crate::lumen::tests::scan(root)
        .run(&std::sync::atomic::AtomicBool::new(false))
        .unwrap();
    let entry = &listing.entries[0];
    let recent = Key::new(entry.stamp, &entry.path);
    let old = Key::new(stamp(root), root);
    let next = Key::new(stamp(root), &root.join("next"));
    let mut index = Index::default();
    index.insert(saved(recent, vec![1]));
    index.insert(saved(old, (2..=MAX_WATCHES as i32).collect()));
    let place = Place::at(root.to_owned());
    index.fill(&place, &mut listing);
    assert_eq!(listing.entries[0].folder_size, Some(Total::Bytes(3)));
    let alias = Place {
        resolved: Some(root.to_owned()),
        ..Place::at(root.join("alias"))
    };
    listing.entries[0].path = alias.folder.join("recent");
    listing.entries[0].folder_size = None;
    index.fill(&alias, &mut listing);
    assert_eq!(listing.entries[0].folder_size, Some(Total::Bytes(3)));
    assert_eq!(index.usage.len(), 2);
    index.insert(saved(next, vec![i32::MAX]));
    assert!(!index.entries.contains_key(&old));
    assert!(index.entries.contains_key(&recent));
    assert_eq!(index.usage.len(), 2);
    index.invalidate(HashSet::from([1, i32::MAX]));
    assert!(index.entries.is_empty() && index.usage.is_empty());
    assert_eq!(index.watches, 0);
}
