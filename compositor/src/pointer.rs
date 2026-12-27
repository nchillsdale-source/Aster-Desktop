// SPDX-License-Identifier: GPL-3.0-only
//! Aster mouse overrides run after the base libinput configuration. Only the
//! KMS backend can apply them. Nested previews never update host devices.
use super::{mouse::Mouse, protocol::Reply, smoothing::Filter};
use crate::state::{BackendData, State};
use smithay::{
    backend::input::Device as BackendDevice,
    reexports::{
        input::{AccelProfile, Device, DeviceCapability},
        udev,
    },
    utils::{Logical, Point},
};
use std::{collections::HashMap, ffi::OsStr};

#[derive(Debug, Default)]
pub(crate) struct Pointers {
    profile: Option<Mouse>,
    mice: HashMap<String, Filter>,
}

// Decide on attach, never in the motion path. Hybrid devices can report
// pointer capability as well as touch, tablet or pointing-stick events.
fn is_mouse(device: &Device) -> bool {
    if !device.has_capability(DeviceCapability::Pointer)
        || device.config_tap_finger_count() > 0
        || device.has_capability(DeviceCapability::TabletTool)
        || device.has_capability(DeviceCapability::Touch)
    {
        return false;
    }
    let Some(info) = device
        .syspath()
        .and_then(|p| udev::Device::from_syspath(&p).ok())
    else {
        return false;
    };
    // Virtual tablets can carry ID_INPUT_MOUSE and a wheel. Require
    // relative X and Y specifically, not simply a nonempty REL bitmask.
    let relative_xy = info.parent().is_some_and(|input| {
        input
            .attribute_value("capabilities/rel")
            .and_then(OsStr::to_str)
            .and_then(|s| s.split_ascii_whitespace().last())
            .and_then(|s| u64::from_str_radix(s, 16).ok())
            .is_some_and(|bits| bits & 3 == 3)
    });
    if !relative_xy {
        return false;
    }
    let tagged = |name: &str| info.property_value(name) == Some(OsStr::new("1"));
    (tagged("ID_INPUT_MOUSE") || tagged("ID_INPUT_TRACKBALL"))
        && ![
            "ID_INPUT_TOUCHPAD",
            "ID_INPUT_TOUCHSCREEN",
            "ID_INPUT_TABLET",
            "ID_INPUT_POINTINGSTICK",
        ]
        .into_iter()
        .any(tagged)
}

/// Apply independent settings even if the mouse lacks one capability.
/// Libinput handles a button being held while handedness changes.
fn apply(device: &mut Device, mouse: Mouse) -> bool {
    let mut complete = true;
    if device.config_accel_is_available() {
        let profile = if mouse.acceleration {
            AccelProfile::Adaptive
        } else {
            AccelProfile::Flat
        };
        if device.config_accel_profile() != Some(profile) {
            complete &= device.config_accel_profiles().contains(&profile)
                && device.config_accel_set_profile(profile).is_ok();
        }
        complete &= device
            .config_accel_set_speed(f64::from(mouse.speed) / 100.)
            .is_ok();
    } else {
        complete &= mouse.speed == 0 && mouse.acceleration;
    }
    if device.config_left_handed_is_available() {
        complete &= device.config_left_handed_set(mouse.swap_buttons).is_ok();
    } else {
        complete &= !mouse.swap_buttons;
    }
    if device.config_scroll_has_natural_scroll() {
        complete &= device
            .config_scroll_set_natural_scroll_enabled(mouse.natural_scroll)
            .is_ok();
    } else {
        complete &= !mouse.natural_scroll;
    }
    complete
}

pub(super) fn configure(state: &mut State, mouse: Mouse) -> Reply {
    let BackendData::Kms(kms) = &mut state.backend else {
        return Reply::Unavailable;
    };
    if !mouse.valid() {
        return Reply::Unavailable;
    }
    let pointers = &mut state.common.config.aster_mouse;
    pointers.profile = Some(mouse);
    let mut connected = false;
    let mut complete = true;
    for device in kms.input_devices.values_mut() {
        if let Some(filter) = pointers.mice.get_mut(device.sysname()) {
            *filter = Filter::default();
            connected = true;
            complete &= apply(device, mouse);
        }
    }
    Reply::Mouse {
        connected,
        complete,
    }
}

impl Pointers {
    pub fn attached(&mut self, device: &mut Device) {
        self.removed(device);
        if is_mouse(device) {
            self.mice
                .insert(device.sysname().to_owned(), Filter::default());
            if let Some(mouse) = self.profile {
                apply(device, mouse);
            }
        }
    }

    pub fn removed(&mut self, device: &Device) {
        self.mice.remove(device.sysname());
    }

    pub fn scroll_factor(&self, device: &Device) -> Option<f64> {
        let mouse = self.profile?;
        self.mice
            .contains_key(device.sysname())
            .then_some(f64::from(mouse.scroll_speed) / 100.)
    }

    pub fn smoothing(&self) -> bool {
        self.profile.is_some_and(|m| m.smoothing > 0)
    }

    pub fn motion(
        &mut self,
        device: &Device,
        us: u64,
        delta: &mut Point<f64, Logical>,
        locked: bool,
    ) {
        if let Some(filter) = self.mice.get_mut(device.sysname()) {
            if locked {
                *filter = Filter::default();
            } else if let Some(mouse) = self.profile {
                *delta = filter
                    .motion(us, (delta.x, delta.y), mouse.smoothing)
                    .into();
            }
        }
    }
}
