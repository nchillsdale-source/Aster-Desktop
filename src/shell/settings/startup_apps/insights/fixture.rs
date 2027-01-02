//! Synthetic processes and numeric sign-ins for the isolated GTK test.
//! Enabling this fixture cannot select /proc, a launcher or a service.
use super::{
    config,
    history::{Group, History, Sample, SignIn},
    inspect,
    process::{Evidence, Missing, Row, Snapshot},
};

pub(in crate::shell) fn install() {
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let root = config::directory();
    for (i, desktop) in [182, 188, 191, 205, 180].into_iter().enumerate() {
        let sample = |adjust: u64| {
            let mut snapshot = Sample::default();
            for (group, value) in [desktop + adjust, 32, 81, 44, 27, 108]
                .into_iter()
                .enumerate()
            {
                snapshot.groups[group].add(Some(value * 1024));
            }
            if i == 0 && adjust == 0 {
                snapshot.limited = true;
            }
            if i == 1 && adjust == 0 {
                snapshot.groups[3].add(None);
            }
            if i == 2 {
                snapshot.groups[5].add(None);
                snapshot.groups[5].add(None);
            }
            snapshot
        };
        let entry = SignIn::summarize(
            1_796_000_000 + (i as i64 * 86_400),
            [sample(0), sample(4), sample(1)],
        )
        .unwrap();
        History::record(&root, entry).unwrap();
    }
    inspect::FIXTURE.set(true);
}

pub(super) fn snapshot() -> Snapshot {
    let mut snapshot = Snapshot::default();
    let mut add = |name: &str, pid: i32, group, evidence, mib: Option<u64>| {
        let kib = mib.map(|n| n * 1024);
        let item = Row {
            name: name.to_owned(),
            pid,
            group,
            evidence,
            kib: kib.ok_or(Missing::Restricted),
        };
        snapshot.totals.groups[group as usize].add(kib);
        snapshot.rows.push(item);
    };
    add(
        "aster-desktop",
        120,
        Group::Desktop,
        Evidence::Desktop("Aster shell"),
        Some(108),
    );
    add(
        "editor",
        205,
        Group::Personal,
        Evidence::Direct(Some("Study Notes".into())),
        Some(86),
    );
    add(
        "aster-desktop",
        206,
        Group::Project,
        Evidence::Direct(Some("Lumen".into())),
        Some(82),
    );
    add(
        "pipewire",
        210,
        Group::Services,
        Evidence::Service("Audio and video service"),
        Some(47),
    );
    add(
        "helper",
        211,
        Group::Helpers,
        Evidence::Helper("Automatic Lock"),
        Some(33),
    );
    add(
        "worker",
        219,
        Group::Personal,
        Evidence::Child(205),
        Some(22),
    );
    for pid in 230..=238 {
        add(
            "sample",
            pid,
            Group::Other,
            Evidence::Parent(120, "aster-desktop".into()),
            Some(5),
        );
    }
    add("Open <&>", 250, Group::Other, Evidence::Unknown, None);
    snapshot
}
