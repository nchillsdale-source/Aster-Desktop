// SPDX-License-Identifier: GPL-3.0-only
//! Per-display adjustments share the lifetime, serial and rollback of the
//! corresponding wlr-output-management configuration. There is no second
//! apply step and no path or profile file descriptor is accepted here.
use super::{OutputConfigurationHandler, PendingConfiguration, PendingOutputConfiguration};
use crate::{
    state::{ClientState, State},
    utils::prelude::OutputExt,
};
use cosmic_comp_config::output::{
    comp::OutputConfig,
    picture::{Picture, X11},
};
use smithay::{
    output::Output,
    reexports::wayland_server::{
        Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    },
};
use std::{cell::Cell, fs, os::unix::fs::MetadataExt};

mod generated {
    use smithay::reexports::{
        wayland_protocols_wlr::output_management::v1::server::*, wayland_server,
    };
    pub mod __interfaces {
        use smithay::reexports::wayland_protocols_wlr::output_management::v1::server::__interfaces::*;
        use wayland_backend;
        wayland_scanner::generate_interfaces!("resources/protocols/aster-output-management-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("resources/protocols/aster-output-management-v1.xml");
}
pub(super) use generated::aster_output_head_v1::AsterOutputHeadV1;
pub(crate) use generated::aster_output_manager_v1::AsterOutputManagerV1;
use generated::aster_output_manager_v1::Request;

/// Also hold the old values in memory for a connector set that has no saved
/// layout yet. A hot plug must never seed a new layout from a trial.
#[derive(Debug)]
pub(crate) struct Preview {
    pub owner: AsterOutputManagerV1,
    pub before: Vec<(Output, OutputConfig)>,
}

#[derive(Clone, Copy, Default)]
struct Capabilities {
    bits: u32,
    peak: u32,
    xwayland: bool,
}

fn capabilities(output: &Output) -> &Cell<Capabilities> {
    output.user_data().get_or_insert(Cell::default)
}

pub(super) fn set_xwayland(output: &Output, xwayland: bool) {
    let info = capabilities(output);
    info.set(Capabilities {
        xwayland,
        ..info.get()
    });
}

pub(crate) fn set_capabilities(output: &Output, bits: u32, peak: u32) {
    let info = capabilities(output);
    info.set(Capabilities {
        bits,
        peak,
        ..info.get()
    });
}

pub(crate) fn supported(output: &Output) -> u32 {
    let info = capabilities(output).get();
    if info.bits != 0 && info.xwayland {
        info.bits | X11
    } else {
        info.bits
    }
}

pub(super) fn send(obj: &AsterOutputHeadV1, output: &Output) {
    obj.state(
        supported(output),
        capabilities(output).get().peak,
        output.config().picture.encode(),
    );
}

// The preview watchdog is a separate invocation of the session's shell.
// Pin its file identity once so a package upgrade cannot change the expected
// peer midway through a preview. Other clients keep the usual wlr protocol.
pub(crate) struct Shell(fs::Metadata);
pub(crate) fn install(dh: &DisplayHandle) {
    if let Some(meta) = std::env::var_os("ASTER_SHELL_EXE").and_then(|p| fs::metadata(p).ok()) {
        dh.create_global::<State, AsterOutputManagerV1, _>(2, Shell(meta));
    }
}

impl GlobalDispatch<AsterOutputManagerV1, Shell> for State {
    fn can_view(client: Client, _: &Shell) -> bool {
        client
            .get_data::<ClientState>()
            .is_some_and(|c| c.security_context.is_none())
    }

    fn bind(
        _: &mut Self,
        dh: &DisplayHandle,
        client: &Client,
        res: New<AsterOutputManagerV1>,
        expected: &Shell,
        init: &mut DataInit<'_, Self>,
    ) {
        let trusted = client.get_credentials(dh).is_ok_and(|cred| {
            cred.uid == rustix::process::geteuid().as_raw()
                && fs::metadata(format!("/proc/{}/exe", cred.pid)).is_ok_and(|actual| {
                    actual.dev() == expected.0.dev() && actual.ino() == expected.0.ino()
                })
        });
        init.init(res, trusted);
    }
}

impl Dispatch<AsterOutputManagerV1, bool> for State {
    fn destroyed(
        state: &mut Self,
        _: wayland_backend::server::ClientId,
        owner: &AsterOutputManagerV1,
        _: &bool,
    ) {
        // The normal path is the shell watchdog's topology-aware rollback.
        // Recover even if that process itself dies. Avoid loading saved
        // state inside dispatch or after another client replaced the layout.
        let owner = owner.clone();
        state.common.event_loop_handle.insert_idle(move |state| {
            if state
                .common
                .config
                .preview
                .as_ref()
                .is_some_and(|p| p.owner == owner)
                && let Err(err) = state.refresh_output_config()
            {
                tracing::warn!(?err, "Could not restore the abandoned display preview");
            }
        });
    }

    fn request(
        state: &mut Self,
        _: &Client,
        owner: &AsterOutputManagerV1,
        request: Request,
        trusted: &bool,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            Request::GetHead { extended, head } => {
                // A head can disappear between the manager snapshot and this
                // request. Always initialize the child and leave it inert then.
                let obj = init.init(extended, ());
                let inner = state.output_configuration_state();
                for manager in &mut inner.instances {
                    if let Some(item) = manager
                        .heads
                        .iter_mut()
                        .find(|h| !h.finished && h.obj == head)
                    {
                        if *trusted {
                            send(&obj, &item.output);
                            item.picture_obj = Some(obj);
                        } else {
                            obj.state(0, 0, Picture::default().encode());
                        }
                        manager.obj.done(inner.serial_counter);
                        break;
                    }
                }
            }
            Request::SetPicture { config_head, data } => {
                if let Some(pending) = config_head.data::<PendingOutputConfiguration>() {
                    let mut pending = pending.lock().unwrap();
                    pending.picture = Some(if *trusted && pending.picture.is_none() {
                        Picture::decode(&data).ok_or(())
                    } else {
                        Err(())
                    });
                }
            }
            Request::Preview { configuration } => {
                if *trusted && let Some(data) = configuration.data::<PendingConfiguration>() {
                    let mut pending = data.lock().unwrap();
                    if !pending.used {
                        pending.preview = Some(owner.clone());
                    }
                }
            }
            Request::Keep { serial } => {
                let c = &mut state.common;
                let accepted = *trusted
                    && serial == c.output_configuration_state.serial_counter
                    && c.config.preview.as_ref().is_some_and(|p| p.owner == *owner);
                if accepted {
                    c.config.preview = None;
                    c.config
                        .write_outputs(c.output_configuration_state.outputs());
                }
                owner.kept(accepted as u32);
            }
            Request::Destroy => {}
        }
    }
}

impl Dispatch<AsterOutputHeadV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        obj: &AsterOutputHeadV1,
        _: <AsterOutputHeadV1 as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        for head in state
            .output_configuration_state()
            .instances
            .iter_mut()
            .flat_map(|m| &mut m.heads)
        {
            if head.picture_obj.as_ref() == Some(obj) {
                head.picture_obj = None;
            }
        }
    }
}
