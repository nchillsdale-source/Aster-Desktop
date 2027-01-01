use super::*;
use crate::displays::tests::sample;
use ext::{AdaptiveSyncAvailability as Capability, AdaptiveSyncStateExt as Policy};
mod transcript;

#[test]
fn polling_only_returns_immediately_at_an_expired_deadline() {
    assert_eq!(poll_timeout(Duration::ZERO), 0);
    assert_eq!(poll_timeout(Duration::from_nanos(1)), 1);
    assert_eq!(poll_timeout(Duration::from_millis(1)), 1);
    assert_eq!(poll_timeout(Duration::from_micros(1001)), 2);
    assert_eq!(poll_timeout(Duration::MAX), i32::MAX);
}

#[test]
fn cosmic_policies_round_trip_and_unknown_events_are_read_only() {
    assert_eq!(sync_policy(WEnum::Unknown(99)), None);
    assert_eq!(sync_support(WEnum::Unknown(99)), SyncSupport::Unknown);
    for (wire, state) in [
        (Capability::Unsupported, SyncSupport::Unsupported),
        (Capability::RequiresModeset, SyncSupport::RequiresModeset),
        (Capability::Supported, SyncSupport::Supported),
    ] {
        assert_eq!(sync_support(WEnum::Value(wire)), state);
    }
    let mut output = sample(1).outputs.remove(0);
    output.sync_support = SyncSupport::Supported;
    for (wire, policy) in [
        (Policy::Disabled, AdaptiveSync::Off),
        (Policy::Automatic, AdaptiveSync::Automatic),
        (Policy::Always, AdaptiveSync::On),
    ] {
        assert_eq!(sync_policy(WEnum::Value(wire)), Some(policy));
        let next = Choice {
            sync: Some(policy),
            ..output.current
        };
        output.current.sync = Some(if policy == AdaptiveSync::On {
            AdaptiveSync::Off
        } else {
            AdaptiveSync::On
        });
        assert!(sync_request(&output, next, 1).is_err());
        assert_eq!(sync_request(&output, next, 2), Ok(Some(wire)));
        output.current.sync = next.sync;
        // An ordinary refresh rate change must never send the VRR setter.
        let hz = Choice {
            mode: output.modes[1],
            ..next
        };
        assert_eq!(sync_request(&output, hz, 2), Ok(None));
    }
    output.sync_support = SyncSupport::RequiresModeset;
    let automatic = Choice {
        sync: Some(AdaptiveSync::Automatic),
        ..output.current
    };
    assert!(sync_request(&output, automatic, 3).is_err());
    output.current.on = false;
    output.current.sync = None;
    assert_eq!(sync_request(&output, automatic, 3), Ok(None));
}
