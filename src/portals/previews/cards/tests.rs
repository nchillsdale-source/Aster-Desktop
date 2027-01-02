use super::*;

fn target(distance: u32) -> Target {
    Target {
        id: 4,
        lease: 123,
        source: "window:source-one".to_owned(),
        distance,
    }
}

#[test]
fn selection_can_move_but_identity_must_match_all_handles() {
    let current = target(0);
    let mut other = target(5);
    assert!(current.matches(&other));
    other.source = "window:source-two".to_owned();
    assert!(!current.matches(&other));
    assert!(!current.matches(&Target { id: 5, ..target(0) }));
    assert!(!current.matches(&Target {
        lease: 456,
        ..target(0)
    }));
    let slot = Slot::new(other);
    let cancel = slot.cancel.clone();
    assert!(!cancel.load(Ordering::Acquire));
    drop(slot);
    assert!(cancel.load(Ordering::Acquire));
}

#[test]
fn foreground_keeps_priority_and_evicted_windows_back_off() {
    let (front, side, far) = (target(0), target(1), target(3));
    assert_eq!(front.interval(true), front.interval(false));
    assert!(front.interval(false) < side.interval(false));
    assert!(side.interval(false) < far.interval(false));
    assert!(side.interval(true) > side.interval(false));
    assert!(far.interval(true) > far.interval(false));
    let mut slot = Slot::new(side);
    let now = Instant::now();
    assert!(slot.ready(now));
    slot.last = Some(now);
    assert!(!slot.ready(now));
    assert!(slot.ready(now + slot.target.interval(false)));
    slot.reader = None;
    assert!(!slot.ready(now + Duration::from_secs(1)));
}

#[test]
fn rapid_reopen_cannot_overbook_the_reader_pool() {
    let first = Permit::reserve().unwrap();
    let second = Permit::reserve().unwrap();
    assert!(Permit::reserve().is_none());
    drop(first);
    assert!(Permit::reserve().is_some());
    drop(second);
    assert_eq!(READING.get(), 0);
}

#[test]
fn idle_stream_budget_is_shared_in_order_of_proximity() {
    let mut slots: Vec<_> = (0..11).map(|n| Slot::new(target(n))).collect();
    for (i, s) in slots.iter_mut().enumerate() {
        s.reader.as_mut().unwrap().cost = if i == 0 { 8 << 20 } else { 1 << 20 };
    }
    trim(&mut slots);
    assert_eq!(
        slots
            .iter()
            .map(|s| s.reader.as_ref().unwrap().cost)
            .sum::<u64>(),
        RETAINED_PIXELS
    );
    assert_eq!(slots[0].reader.as_ref().unwrap().cost, 8 << 20);
    assert_eq!(slots[3].reader.as_ref().unwrap().cost, 0);
}
