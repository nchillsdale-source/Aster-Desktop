//! A deliberately small Wayland transcript over an anonymous socketpair.
//! No session socket, local compositor, display or additional dependency.
//! Assert the actual requests, including absence of writes to other heads.
use super::*;
use crate::displays::{
    guard::confirmation,
    layout::Scope,
    protocols::{
        zcosmic_output_configuration_head_v1 as precise, zcosmic_output_manager_v1 as cosmic,
    },
};
use std::io::{Read, Write};
use wayland_client::protocol::{wl_callback, wl_display};

struct Peer(UnixStream);

impl Peer {
    fn word(&mut self) -> u32 {
        let mut buf = [0; 4];
        self.0.read_exact(&mut buf).unwrap();
        u32::from_ne_bytes(buf)
    }

    fn request(&mut self, object: u32, opcode: u16) -> Vec<u32> {
        let (id, header) = (self.word(), self.word());
        assert_eq!((id, header as u16), (object, opcode));
        (2..(header >> 18)).map(|_| self.word()).collect()
    }

    fn send(&mut self, object: u32, opcode: u16, payload: &[u32]) {
        // Native-endian Wayland messages start with object and size/opcode.
        let header = ((payload.len() as u32 + 2) << 18) | u32::from(opcode);
        for word in [object, header].iter().chain(payload) {
            self.0.write_all(&word.to_ne_bytes()).unwrap();
        }
    }

    fn global(&mut self, registry: u32, id: u32, name: &str, version: u32) {
        let mut data = vec![id, name.len() as u32 + 1];
        let mut bytes = name.as_bytes().to_vec();
        bytes.resize((name.len() + 1).next_multiple_of(4), 0);
        data.extend(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| u32::from_ne_bytes(*b)),
        );
        data.push(version);
        self.send(registry, wl_registry::EVT_GLOBAL_OPCODE, &data);
    }

    fn sync(&mut self) {
        let cb = self.request(1, wl_display::REQ_SYNC_OPCODE)[0];
        self.send(cb, wl_callback::EVT_DONE_OPCODE, &[0]);
        self.send(1, wl_display::EVT_DELETE_ID_OPCODE, &[cb]);
    }

    fn announce_head(&mut self, manager: u32, head: u32, x: u32) {
        self.send(manager, manager::EVT_HEAD_OPCODE, &[head]);
        let name = if x == 0 { b"DP-1" } else { b"DP-2" };
        self.send(
            head,
            head::EVT_NAME_OPCODE,
            &[5, u32::from_ne_bytes(*name), 0],
        );
    }

    fn simulate(mut self) {
        let registry = self.request(1, wl_display::REQ_GET_REGISTRY_OPCODE)[0];
        self.global(registry, 1, Manager::interface().name, 4);
        self.global(registry, 2, Cosmic::interface().name, 3);
        self.sync();
        let manager = *self
            .request(registry, wl_registry::REQ_BIND_OPCODE)
            .last()
            .unwrap();
        let cosmic = *self
            .request(registry, wl_registry::REQ_BIND_OPCODE)
            .last()
            .unwrap();
        // Server-created objects use IDs in the high range. Two adjoining
        // monitors have different support and different active policies.
        let heads = [0xff00_0000, 0xff00_0002];
        for (head, x) in heads.into_iter().zip([0, 3440]) {
            self.announce_head(manager, head, x);
            self.send(head, head::EVT_MODE_OPCODE, &[head + 1]);
            self.send(head + 1, mode::EVT_SIZE_OPCODE, &[3440, 1440]);
            self.send(head + 1, mode::EVT_REFRESH_OPCODE, &[240_000]);
            self.send(head, head::EVT_CURRENT_MODE_OPCODE, &[head + 1]);
            self.send(head, head::EVT_ENABLED_OPCODE, &[1]);
            self.send(head, head::EVT_POSITION_OPCODE, &[x, 0]);
        }
        self.send(manager, manager::EVT_DONE_OPCODE, &[10]);
        self.sync();
        let [left, right] = heads.map(|head| {
            let args = self.request(cosmic, cosmic::REQ_GET_HEAD_OPCODE);
            assert_eq!(args[1], head);
            self.send(args[0], ext::EVT_SCALE_1000_OPCODE, &[1000]);
            args[0]
        });
        self.send(
            left,
            ext::EVT_ADAPTIVE_SYNC_AVAILABLE_OPCODE,
            &[Capability::RequiresModeset as u32],
        );
        self.send(
            left,
            ext::EVT_ADAPTIVE_SYNC_EXT_OPCODE,
            &[Policy::Always as u32],
        );
        self.send(
            right,
            ext::EVT_ADAPTIVE_SYNC_AVAILABLE_OPCODE,
            &[Capability::Supported as u32],
        );
        self.send(
            right,
            ext::EVT_ADAPTIVE_SYNC_EXT_OPCODE,
            &[Policy::Automatic as u32],
        );
        self.send(manager, manager::EVT_DONE_OPCODE, &[11]);
        self.sync();

        // Apply, roll back, then reject a VRR-only change. Any extra WLR
        // setter or second extension on the same head fails this transcript.
        for (serial, scale, policy) in [
            (11, Some(1250), Policy::Always),
            (12, Some(1000), Policy::Automatic),
            (13, None, Policy::Disabled),
        ] {
            let config = self.request(manager, manager::REQ_CREATE_CONFIGURATION_OPCODE);
            assert_eq!(config[1], serial);
            let [_, second] = heads.map(|head| {
                let args = self.request(config[0], reply::REQ_ENABLE_HEAD_OPCODE);
                assert_eq!(args[1], head);
                args[0]
            });
            let ext = self.request(cosmic, cosmic::REQ_GET_CONFIGURATION_HEAD_OPCODE);
            assert_eq!(ext[1], second);
            if let Some(scale) = scale {
                assert_eq!(
                    self.request(ext[0], precise::REQ_SET_SCALE_1000_OPCODE),
                    [scale]
                );
            }
            assert_eq!(
                self.request(ext[0], precise::REQ_SET_ADAPTIVE_SYNC_EXT_OPCODE),
                [policy as u32]
            );
            self.request(ext[0], precise::REQ_RELEASE_OPCODE);
            self.request(config[0], reply::REQ_APPLY_OPCODE);
            if let Some(scale) = scale {
                self.send(right, ext::EVT_SCALE_1000_OPCODE, &[scale]);
                self.send(right, ext::EVT_ADAPTIVE_SYNC_EXT_OPCODE, &[policy as u32]);
                self.send(manager, manager::EVT_DONE_OPCODE, &[serial + 1]);
                self.send(config[0], reply::EVT_SUCCEEDED_OPCODE, &[]);
                self.request(config[0], reply::REQ_DESTROY_OPCODE);
            } else {
                self.send(config[0], reply::EVT_FAILED_OPCODE, &[]);
            }
        }
        // Keep the peer alive until the client has consumed the rejection.
        let mut end = [0; 8];
        let _ = self.0.read(&mut end);
    }
}

#[test]
fn combined_change_and_rollback_use_one_extension_and_preserve_untouched_outputs() {
    let (client, server) = UnixStream::pair().unwrap();
    server
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let peer = std::thread::spawn(move || Peer(server).simulate());
    let mut wire = Wire::open(client).unwrap();
    let old = wire.snapshot().unwrap();
    assert_eq!(old.outputs[0].name, "DP-1");
    assert_eq!(old.outputs[1].name, "DP-2");
    assert_eq!(old.outputs[1].current.mode.rate(), "240 Hz");
    assert_eq!(old.outputs[0].current.sync, Some(AdaptiveSync::On));
    assert_eq!(old.outputs[1].current.sync, Some(AdaptiveSync::Automatic));
    let mut next = old.choices();
    next[1].scale = 1250;
    next[1].sync = Some(AdaptiveSync::On);
    old.validate(Scope::Login, &next).unwrap();
    assert!(wire.apply(old.serial - 1, &next).is_err());
    let preview = confirmation(&old, &next, wire.apply(old.serial, &next))
        .unwrap()
        .unwrap();
    let previous = preview.rollback(Scope::Login, &old, &preview).unwrap();
    assert_eq!(previous, old.choices());
    let restored = confirmation(&preview, &previous, wire.apply(preview.serial, &previous))
        .unwrap()
        .unwrap();
    assert_eq!(restored.outputs, old.outputs);
    let mut reject = restored.choices();
    reject[1].sync = Some(AdaptiveSync::Off);
    assert!(wire.apply(restored.serial, &reject).is_err());
    assert_eq!(wire.snapshot(), Some(restored));
    drop(wire);
    peer.join().unwrap();
}

impl Peer {
    fn emit_picture(&mut self, head: u32, p: Picture) {
        use crate::displays::tests::picture::ALL;
        let mut bytes = p.encode();
        let mut payload = vec![ALL, 900, bytes.len() as u32];
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        payload.extend(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(u32::from_ne_bytes),
        );
        self.send(head, picture_head::EVT_STATE_OPCODE, &payload);
    }

    /// This transcript deliberately interleaves a picture-only commit
    /// with an unrelated second head. An extra request on that head,
    /// missing rollback payload or separate Apply fails immediately.
    fn simulate_pictures(mut self, icc: Picture, hdr: Picture) {
        use crate::displays::protocols::aster_output_manager_v1 as aster;
        let registry = self.request(1, wl_display::REQ_GET_REGISTRY_OPCODE)[0];
        self.global(registry, 1, Manager::interface().name, 4);
        self.global(registry, 2, Cosmic::interface().name, 3);
        self.global(registry, 3, Aster::interface().name, 2);
        self.sync();
        let [manager, cosmic, aster] = std::array::from_fn(|_| {
            *self
                .request(registry, wl_registry::REQ_BIND_OPCODE)
                .last()
                .unwrap()
        });
        let heads = [0xff00_0000, 0xff00_0002];
        for (head, x) in heads.into_iter().zip([0, 1920]) {
            self.announce_head(manager, head, x);
            self.send(
                head,
                head::EVT_MAKE_OPCODE,
                &[5, u32::from_ne_bytes(*b"Make"), 0],
            );
            self.send(head, head::EVT_MODE_OPCODE, &[head + 1]);
            self.send(head + 1, mode::EVT_SIZE_OPCODE, &[1920, 1080]);
            self.send(head + 1, mode::EVT_REFRESH_OPCODE, &[60_000]);
            self.send(head, head::EVT_CURRENT_MODE_OPCODE, &[head + 1]);
            self.send(head, head::EVT_ENABLED_OPCODE, &[1]);
            self.send(head, head::EVT_POSITION_OPCODE, &[x, 0]);
        }
        self.send(manager, manager::EVT_DONE_OPCODE, &[20]);
        self.sync();
        let native = Picture::default();
        let extensions = heads.map(|head| {
            let args = self.request(cosmic, cosmic::REQ_GET_HEAD_OPCODE);
            assert_eq!(args[1], head);
            self.send(args[0], ext::EVT_SCALE_1000_OPCODE, &[1000]);
            let args = self.request(aster, aster::REQ_GET_HEAD_OPCODE);
            assert_eq!(args[1], head);
            self.emit_picture(args[0], if head == heads[0] { native } else { icc });
            args[0]
        });
        self.send(manager, manager::EVT_DONE_OPCODE, &[21]);
        self.sync();
        let system = |p: Picture| Picture {
            x11_system: true,
            ..p
        };
        for (serial, expected) in [
            (21, [None, Some(hdr)]),
            (22, [None, Some(icc)]),
            (23, [Some(system(native)), Some(system(icc))]),
        ] {
            let config = self.request(manager, manager::REQ_CREATE_CONFIGURATION_OPCODE);
            assert_eq!(config[1], serial);
            for (head, p) in heads.into_iter().zip(expected) {
                let enable = self.request(config[0], reply::REQ_ENABLE_HEAD_OPCODE);
                assert_eq!(enable[1], head);
                if let Some(p) = p {
                    let data = self.request(aster, aster::REQ_SET_PICTURE_OPCODE);
                    assert_eq!(data[0], enable[0]);
                    let bytes = data[2..]
                        .iter()
                        .flat_map(|word| word.to_ne_bytes())
                        .collect::<Vec<_>>();
                    assert_eq!(data[1] as usize, p.encode().len());
                    assert_eq!(Picture::decode(&bytes[..data[1] as usize]), Some(p));
                }
            }
            // Only a new trial needs a preview request. Serial 22 restores
            // the original profile and must not start a second preview.
            if serial != 22 {
                assert_eq!(self.request(aster, aster::REQ_PREVIEW_OPCODE), [config[0]]);
            }
            self.request(config[0], reply::REQ_APPLY_OPCODE);
            for (head, p) in extensions.into_iter().zip(expected) {
                if let Some(p) = p {
                    self.emit_picture(head, p);
                }
            }
            self.send(manager, manager::EVT_DONE_OPCODE, &[serial + 1]);
            self.send(config[0], reply::EVT_SUCCEEDED_OPCODE, &[]);
            self.request(config[0], reply::REQ_DESTROY_OPCODE);
            if serial != 22 {
                assert_eq!(self.request(aster, aster::REQ_KEEP_OPCODE), [serial + 1]);
                self.send(aster, aster::EVT_KEPT_OPCODE, &[u32::from(serial == 23)]);
            }
        }
        let _ = self.0.read(&mut [0; 8]);
    }
}

fn picture_server() -> (Wire, Picture, Picture, std::thread::JoinHandle<()>) {
    use crate::displays::{picture::Icc, tests::picture::profile_bytes};
    let icc = Picture {
        profile: 2,
        icc: Icc::parse(&profile_bytes()),
        ..Picture::default()
    };
    let hdr = Picture {
        hdr: true,
        hdr_calibrated: true,
        brightness: 85,
        paper_white: 205,
        peak: 900,
        ..Picture::default()
    };
    let (client, server) = UnixStream::pair().unwrap();
    server
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let peer = std::thread::spawn(move || Peer(server).simulate_pictures(icc, hdr));
    (Wire::open(client).unwrap(), icc, hdr, peer)
}

#[test]
fn saved_profile_rechecks_the_worker_snapshot_and_restores_rejected_hdr() {
    use crate::displays::guard::confirm_fixture_profile;
    let (mut wire, icc, hdr, peer) = picture_server();
    let old = wire.snapshot().unwrap();
    assert_eq!(old.outputs[0].make, "Make");
    assert_eq!(old.outputs[1].current.picture, Some(icc));
    let mut desired = old.clone();
    desired.outputs[1].current.picture = Some(hdr);
    assert_eq!(
        confirm_fixture_profile(&mut wire, &desired),
        "Previous settings restored on connected displays."
    );
    assert_eq!(wire.snapshot().unwrap().outputs, old.outputs);
    let mut shared = old;
    for output in &mut shared.outputs {
        output.current.picture.as_mut().unwrap().x11_system = true;
    }
    shared.outputs.swap(0, 1);
    assert_eq!(
        confirm_fixture_profile(&mut wire, &shared),
        "Display settings kept."
    );
    assert_eq!(wire.snapshot().unwrap().x11_policy(), Some(true));
    drop(wire);
    peer.join().unwrap();
}

#[test]
fn picture_only_trial_restores_icc_and_only_global_x11_writes_both_heads() {
    let (mut wire, icc, hdr, peer) = picture_server();
    let old = wire.snapshot().unwrap();
    assert_eq!(old.outputs[1].current.picture, Some(icc));
    assert_eq!(old.outputs[1].recommended_peak, 900);
    let mut next = old.choices();
    next[1].picture = Some(hdr);
    old.validate(Scope::Login, &next).unwrap();
    let trial = confirmation(&old, &next, wire.preview(old.serial, &next))
        .unwrap()
        .unwrap();
    assert!(!wire.keep(trial.serial).unwrap());
    let previous = trial.rollback(Scope::Login, &old, &trial).unwrap();
    assert_eq!(previous, old.choices());
    let restored = confirmation(&trial, &previous, wire.apply(trial.serial, &previous))
        .unwrap()
        .unwrap();
    assert_eq!(restored.outputs, old.outputs);
    let mut all = restored.choices();
    all[0].picture.as_mut().unwrap().x11_system = true;
    assert!(wire.apply(restored.serial, &all).is_err());
    Layout::set_x11_policy(&mut all, true);
    let shared = confirmation(&restored, &all, wire.preview(restored.serial, &all))
        .unwrap()
        .unwrap();
    assert_eq!(shared.x11_policy(), Some(true));
    assert!(wire.keep(shared.serial).unwrap());
    wire.queue.flush().unwrap();
    drop(wire);
    peer.join().unwrap();
}
