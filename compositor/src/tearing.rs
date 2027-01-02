// SPDX-License-Identifier: GPL-3.0-only
//! A Wayland tearing hint is double-buffered. The user and the fullscreen
//! client must both opt in, and a forced variable-refresh policy takes priority.
use crate::state::State;
use smithay::{
    reexports::{
        wayland_protocols::wp::tearing_control::v1::server::{
            wp_tearing_control_manager_v1::{
                self as manager, WpTearingControlManagerV1 as Manager,
            },
            wp_tearing_control_v1::{self as control, WpTearingControlV1 as Control},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum, Weak,
            protocol::wl_surface::WlSurface,
        },
    },
    wayland::compositor::{Cacheable, with_states},
};
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) fn install(dh: &DisplayHandle) {
    dh.create_global::<State, Manager, _>(1, ());
}

#[derive(Default)]
struct Attached(AtomicBool);
#[derive(Clone, Copy, Default)]
struct Hint(bool);
impl Cacheable for Hint {
    fn commit(&mut self, _: &DisplayHandle) -> Self {
        *self
    }
    fn merge_into(self, into: &mut Self, _: &DisplayHandle) {
        *into = self;
    }
}

pub(crate) fn requested(surface: &WlSurface) -> bool {
    with_states(surface, |data| {
        data.data_map.get::<Attached>().is_some() && data.cached_state.get::<Hint>().current().0
    })
}

impl GlobalDispatch<Manager, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        res: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(res, ());
    }
}
impl Dispatch<Manager, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        obj: &Manager,
        req: manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let manager::Request::GetTearingControl { id, surface } = req {
            init.init(id, surface.downgrade());
            with_states(&surface, |data| {
                // The KMS worker reads the committed hint on a different thread.
                let flag = data.data_map.get_or_insert_threadsafe(Attached::default);
                if flag.0.swap(true, Ordering::Relaxed) {
                    obj.post_error(
                        manager::Error::TearingControlExists,
                        "The surface has a tearing control",
                    );
                }
            });
        }
    }
}

impl Dispatch<Control, Weak<WlSurface>> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Control,
        req: control::Request,
        surface: &Weak<WlSurface>,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let Ok(surface) = surface.upgrade() else {
            return;
        };
        with_states(&surface, |data| {
            let mut state = data.cached_state.get::<Hint>();
            match req {
                control::Request::SetPresentationHint { hint } => {
                    state.pending().0 =
                        matches!(hint, WEnum::Value(control::PresentationHint::Async));
                }
                control::Request::Destroy => {
                    state.pending().0 = false;
                    data.data_map
                        .get_or_insert_threadsafe(Attached::default)
                        .0
                        .store(false, Ordering::Relaxed);
                }
                _ => {}
            }
        });
    }
}

pub(crate) fn allow(user: bool, fullscreen_hint: bool, forced_vrr: bool, composing: bool) -> bool {
    user && fullscreen_hint && !forced_vrr && !composing
}

#[test]
fn async_requires_unobstructed_fullscreen_hint_and_opt_in() {
    for n in 0..16 {
        assert_eq!(
            allow(n & 1 != 0, n & 2 != 0, n & 4 != 0, n & 8 != 0),
            n == 3
        );
    }
}
