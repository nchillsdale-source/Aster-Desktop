// SPDX-License-Identifier: GPL-3.0-only
//! Aster Desktop additions to cosmic-comp, 2026-12-26.
//! Commands only run on the compositor's event loop. No polling, threads,
//! file watchers or child programs are needed to manage normal windows.
mod geometry;
mod placement;
mod protocol;

pub(super) use self::protocol::Options;
use self::protocol::{PACKET_BYTES, Reply, Request};
use crate::state::Common;
use anyhow::{Context, Result};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendFlags, recvmsg, sendto,
    sockopt::set_socket_passcred,
};
use smithay::reexports::calloop::{Interest, Mode, PostAction, generic::Generic};
use std::{
    env, fs,
    io::{IoSliceMut, Write},
    mem::MaybeUninit,
    os::unix::{fs::MetadataExt, net::UnixDatagram},
    path::PathBuf,
};
use tracing::warn;

/// Only a supervisor creates this private directory. A standalone launch
/// outside Aster exposes no additional control socket or readiness file.
fn directory() -> Option<PathBuf> {
    let path = PathBuf::from(env::var_os("ASTER_SESSION_DIR")?);
    let meta = fs::symlink_metadata(&path).ok()?;
    (path.is_absolute()
        && meta.is_dir()
        && meta.mode() & 0o777 == 0o700
        && meta.uid() == rustix::process::geteuid().as_raw())
    .then_some(path)
}

/// Report the display chosen by Smithay, including failure to initialize
/// XWayland. The supervisor reads two literal lines and validates both.
/// Publishing by rename means it cannot consume half a startup record.
pub(crate) fn ready(common: &Common) {
    let Some(dir) = directory() else { return };
    let report = || -> Result<()> {
        let env = crate::session::get_env(common)?;
        let partial = dir.join("starting");
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&partial)?;
        writeln!(file, "{}", env["WAYLAND_DISPLAY"])?;
        writeln!(
            file,
            "{}",
            env.get("DISPLAY").map(String::as_str).unwrap_or("none")
        )?;
        fs::rename(partial, dir.join("ready"))?;
        Ok(())
    };
    if let Err(err) = report() {
        warn!(?err, "Could not notify the Aster session supervisor");
    }
}

pub(crate) fn install(common: &Common) -> Result<()> {
    let Some(dir) = directory() else {
        return Ok(());
    };
    let expected = fs::metadata(env::var_os("ASTER_SHELL_EXE").context("missing Aster shell")?)?;
    let socket = UnixDatagram::bind(dir.join("windows"))?;
    socket.set_nonblocking(true)?;
    set_socket_passcred(&socket, true)?;
    let mut bytes = vec![0u8; PACKET_BYTES + 1];
    common
        .event_loop_handle
        .insert_source(
            Generic::new(socket, Interest::READ, Mode::Level),
            move |_, socket, state| {
                // A single packet per event keeps pointer and frame processing
                // responsive even when another client sends unusable traffic.
                let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmCredentials(1))];
                let mut control = RecvAncillaryBuffer::new(&mut space);
                let result = recvmsg(
                    &*socket,
                    &mut [IoSliceMut::new(&mut bytes)],
                    &mut control,
                    RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC,
                );
                let Ok(packet) = result else {
                    return Ok(PostAction::Continue);
                };
                let Some(address) = packet.address else {
                    return Ok(PostAction::Continue);
                };
                // The kernel associates credentials with this datagram. Pin the
                // original executable inode, even across package replacement.
                let trusted = control.drain().any(|c| {
                    let RecvAncillaryMessage::ScmCredentials(peer) = c else {
                        return false;
                    };
                    peer.uid == rustix::process::geteuid()
                        && fs::metadata(format!("/proc/{}/exe", peer.pid.as_raw_nonzero()))
                            .is_ok_and(|f| f.ino() == expected.ino() && f.dev() == expected.dev())
                });
                if trusted
                    && packet.bytes <= PACKET_BYTES
                    && let Ok(request) = serde_json::from_slice::<Request>(&bytes[..packet.bytes])
                {
                    let reply = {
                        let mut shell = state.common.shell.write();
                        if shell.session_lock.is_some() {
                            Reply::Unavailable
                        } else {
                            shell.aster_request(request)
                        }
                    };
                    if let Ok(reply) = serde_json::to_vec(&reply)
                        && reply.len() <= PACKET_BYTES
                    {
                        // A client that closed its reply socket needs no retry.
                        let _ = sendto(&*socket, &reply, SendFlags::DONTWAIT, &address);
                    }
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| e.error)?;
    Ok(())
}
