// SPDX-License-Identifier: GPL-3.0-only
//! Aster Desktop additions to cosmic-comp, 2026-12-26.
//! Commands run on the compositor event loop. A single parked worker
//! handles placement writes without delaying input or rendering.
pub(crate) mod frame_reads;
mod geometry;
mod motion;
mod mouse;
pub(crate) mod performance;
mod placement;
pub(crate) mod pointer;
pub(crate) mod project_windows;
mod protocol;
mod recall;
mod reopen;
mod smoothing;
mod tools;

pub use self::placement::Snap;
pub(super) use self::protocol::MAX_WINDOWS;
pub(super) use self::recall::Recall;
pub(super) use self::tools::{Arrangement, WindowTools};

/// A blur pass needs a second full-size texture. Keep it with Smithay's
/// per-output effect cache, never in a pool shared by render threads. Bound
/// the *extra* retained RGBA8 storage across all displays and captures.
pub(crate) mod blur_scratch {
    use smithay::backend::renderer::{Texture, gles::GlesTexture};
    use std::sync::atomic::{AtomicUsize, Ordering};

    // Fits a 3440 × 1440 capture plus the largest kernel margins.
    const LIMIT: usize = 32 * 1024 * 1024;
    static HELD: AtomicUsize = AtomicUsize::new(0);

    fn reserve(held: &AtomicUsize, width: usize, height: usize) -> Option<usize> {
        let bytes = width.checked_mul(height)?.checked_mul(4)?;
        // Account only for retained textures. No renderer data or GPU
        // synchronization depends on the order of these reservations.
        held.try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
            used.checked_add(bytes).filter(|total| *total <= LIMIT)
        })
        .ok()?;
        Some(bytes)
    }

    pub(crate) struct Scratch {
        pub(crate) texture: GlesTexture,
        bytes: usize,
    }

    impl Scratch {
        pub(crate) fn new(texture: GlesTexture) -> Self {
            #[cfg(test)]
            ALLOCATIONS.with(|n| n.set(n.get() + 1));
            let bytes =
                reserve(&HELD, texture.width() as usize, texture.height() as usize).unwrap_or(0);
            Self { texture, bytes }
        }

        /// Oversized or over-budget passes still render, using the same
        /// temporary allocation lifetime as an uncached compositor.
        pub(crate) fn retain(self) -> Option<Self> {
            (self.bytes != 0).then_some(self)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            if self.bytes != 0 {
                HELD.fetch_sub(self.bytes, Ordering::Relaxed);
            }
        }
    }

    #[cfg(test)]
    thread_local! {
        pub(crate) static ALLOCATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[cfg(test)]
    #[test]
    fn scratch_budget_limits_multiple_outputs_and_rejects_overflow() {
        let held = AtomicUsize::new(0);
        let large = reserve(&held, 3740, 1740).unwrap();
        assert!(reserve(&held, 1920, 1080).is_none());
        assert!(reserve(&held, usize::MAX, 8).is_none());
        assert_eq!(held.load(Ordering::Relaxed), large);
        held.fetch_sub(large, Ordering::Relaxed);
        assert_eq!(reserve(&held, 4096, 2048), Some(LIMIT));
        assert!(reserve(&held, 1, 1).is_none());
    }
}

/// The render path can run on another thread (KMS). Copy a small snapshot,
/// never a reference to mutable shell state or a guard held across drawing.
pub(crate) mod effects {
    pub(crate) use super::motion::*;
    use super::protocol::Appearance;
    use parking_lot::RwLock;

    static SETTINGS: RwLock<Option<Effects>> = RwLock::new(None);
    static APPEARANCE: RwLock<Option<Appearance>> = RwLock::new(None);

    // Latest profile change wins while locked. A lock never starts
    // rendering decorations or blur on behalf of an incoming request.
    static DEFERRED: RwLock<Option<Appearance>> = RwLock::new(None);

    pub(super) fn defer_appearance(value: Appearance) {
        *DEFERRED.write() = Some(value);
    }

    pub(crate) fn resume_appearance() {
        if let Some(value) = DEFERRED.write().take() {
            set_appearance(value);
        }
    }

    pub(super) fn set_appearance(value: Appearance) {
        *APPEARANCE.write() = Some(value);
    }

    pub(crate) fn frame_style() -> Option<(u8, Option<u8>)> {
        APPEARANCE.read().map(|value| (value.radius, value.shadow))
    }

    // None keeps the upstream policy. Gaming Mode requests zero to
    // suspend the effect even for an independent Lumen process.
    pub(crate) fn blur_strength(default: usize) -> usize {
        APPEARANCE
            .read()
            .and_then(|value| value.blur)
            .map_or(default, usize::from)
    }

    pub(crate) fn current() -> Effects {
        SETTINGS.read().unwrap_or_default()
    }

    pub(super) fn set(value: Effects) {
        *SETTINGS.write() = Some(value.effective(false));
    }
}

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
    project_windows::install(&common.display_handle, expected.clone());
    common.shell.write().aster_recall.load();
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
                            if let Request::Appearance(value) = request
                                && value.valid()
                            {
                                effects::defer_appearance(value);
                                Reply::Configured
                            } else if matches!(request, Request::DisplayProbe(_)) {
                                Reply::DisplayLocked
                            } else {
                                Reply::Unavailable
                            }
                        } else if let Request::Appearance(value) = request {
                            if value.valid() {
                                effects::set_appearance(value);
                                drop(shell);
                                for output in state.common.shell.read().outputs() {
                                    state.backend.schedule_render(output);
                                }
                                Reply::Configured
                            } else {
                                Reply::Unavailable
                            }
                        } else if let Request::Mouse(mouse) = request {
                            drop(shell);
                            pointer::configure(state, mouse)
                        } else if let Request::DisplayProbe(output) = request {
                            let valid = output.as_ref().is_none_or(|name| {
                                protocol::valid_id(name)
                                    && shell.outputs().any(|o| o.name() == *name)
                            });
                            drop(shell);
                            if valid && matches!(&state.backend, crate::state::BackendData::Kms(_))
                            {
                                performance::sample_display(output)
                            } else {
                                Reply::Unavailable
                            }
                        } else if let Request::FrameProbe { id, finish } = request {
                            drop(shell);
                            if matches!(&state.backend, crate::state::BackendData::Kms(_)) {
                                performance::sample(id, finish)
                            } else {
                                Reply::Unavailable
                            }
                        } else if matches!(request, Request::WindowRenderer) {
                            // Layout and renderer snapshots are independent.
                            drop(shell);
                            window_renderer(&state.backend)
                        } else if matches!(request, Request::DesktopAcceleration) {
                            drop(shell);
                            desktop_acceleration(&state.backend)
                        } else {
                            shell.aster_request(request)
                        }
                    };
                    if matches!(&reply, Reply::Moved(count) if *count > 0)
                        || matches!(&reply, Reply::Pinned(_))
                    {
                        for output in state.common.shell.read().outputs() {
                            state.backend.schedule_render(output);
                        }
                    }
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

/// Take a copy at winit initialization. A later with_context call would
/// leave EGL without the draw surface expected by the next age query.
/// Never construct a second context or probe individual application GPUs.
pub(crate) fn renderer_name(
    renderer: &mut smithay::backend::renderer::gles::GlesRenderer,
) -> Option<String> {
    use smithay::backend::renderer::gles::ffi;
    use std::ffi::CStr;
    renderer
        .with_context(|gl| {
            // SAFETY: Smithay made the renderer current. OpenGL ES supplies a
            // static NUL-terminated driver string or a null pointer on failure.
            // Copy the text now. No pointer escapes this context.
            let ptr = unsafe { gl.GetString(ffi::RENDERER) };
            if ptr.is_null() {
                return None;
            }
            let name = unsafe { CStr::from_ptr(ptr.cast()) }.to_str().ok()?;
            protocol::valid_id(name).then(|| name.to_owned())
        })
        .ok()
        .flatten()
}

/// A boot GPU or an explicit primary node can also be software. Ignore
/// inactive devices and the offscreen capture fallback. Only report a
/// hardware path if the primary and all live output devices agree.
fn software_outputs(primary: Option<bool>, mut active: impl Iterator<Item = bool>) -> Option<bool> {
    let software = active.next()?;
    (active.all(|other| other == software)
        && (primary == Some(software) || (primary.is_none() && software)))
        .then_some(software)
}

#[test]
fn display_acceleration_requires_a_consistent_active_device_set() {
    let check = |primary, active: &[bool]| software_outputs(primary, active.iter().copied());
    assert_eq!(check(None, &[]), None);
    assert_eq!(check(None, &[true]), Some(true));
    assert_eq!(check(None, &[false]), None);
    assert_eq!(check(Some(false), &[]), None);
    assert_eq!(check(Some(true), &[true]), Some(true));
    assert_eq!(check(Some(true), &[false]), None);
    assert_eq!(check(Some(false), &[true]), None);
    assert_eq!(check(Some(false), &[false, true]), None);
    assert_eq!(check(Some(false), &[false, false]), Some(false));
}

fn drm_name(node: smithay::backend::drm::DrmNode) -> Option<String> {
    use smithay::backend::drm::NodeType;
    let prefix = match node.ty() {
        NodeType::Render => "renderD",
        NodeType::Primary => "card",
        _ => return None,
    };
    Some(format!("{prefix}{}", node.minor()))
}

/// KMS render threads own their contexts, so never bind one here. A busy
/// state, unknown primary renderer or mixed output set cannot grant 3D.
fn desktop_acceleration(backend: &crate::state::BackendData) -> Reply {
    use self::protocol::DesktopAcceleration;
    let crate::state::BackendData::Kms(state) = backend else {
        return Reply::Unavailable;
    };
    let Ok(primary) = state.primary_node.try_read() else {
        return Reply::Unavailable;
    };
    let primary_software = primary.and_then(|node| {
        state
            .drm_devices
            .values()
            .find(|d| d.inner.render_node == node)
            .map(|d| d.inner.is_software)
    });
    let active = state
        .drm_devices
        .values()
        .filter(|d| !d.inner.surfaces.is_empty())
        .map(|d| d.inner.is_software);
    let result = match software_outputs(primary_software, active) {
        Some(false) => {
            let Some(name) = primary.and_then(drm_name) else {
                return Reply::Unavailable;
            };
            DesktopAcceleration::HardwareDrmNode(name)
        }
        Some(true) => DesktopAcceleration::Software,
        None => return Reply::Unavailable,
    };
    Reply::DesktopAcceleration(result)
}

/// Preserve the descriptive renderer query, including the primary device
/// on mixed configurations where acceleration cannot be confirmed.
fn window_renderer(backend: &crate::state::BackendData) -> Reply {
    use self::protocol::WindowRenderer;
    use crate::state::BackendData;

    let info = match backend {
        BackendData::Winit(state) => match &state.renderer_name {
            Some(name) => WindowRenderer::OpenGlEs(name.clone()),
            None => return Reply::Unavailable,
        },
        BackendData::Kms(state) => {
            let Ok(primary) = state.primary_node.try_read() else {
                return Reply::Unavailable;
            };
            if let Some(node) = *primary {
                let Some(name) = drm_name(node) else {
                    return Reply::Unavailable;
                };
                WindowRenderer::PrimaryDrmNode(name)
            } else {
                let active = state
                    .drm_devices
                    .values()
                    .filter(|d| !d.inner.surfaces.is_empty())
                    .map(|d| d.inner.is_software);
                if software_outputs(None, active) != Some(true) {
                    return Reply::Unavailable;
                }
                WindowRenderer::Software
            }
        }
        _ => return Reply::Unavailable,
    };
    Reply::WindowRenderer(info)
}
