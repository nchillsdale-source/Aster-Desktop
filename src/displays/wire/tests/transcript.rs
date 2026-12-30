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
            self.send(manager, manager::EVT_HEAD_OPCODE, &[head]);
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
