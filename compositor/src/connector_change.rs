// SPDX-License-Identifier: GPL-3.0-only
//! Switching HDR can itself send a DRM change notification. Re-enumerating
//! resets planes and loads the saved layout, cancelling the preview. Only
//! skip that work if a fresh probe still finds the same healthy displays.
use super::device::Device;
use crate::state::{BackendData, State};
use smithay::{
    backend::{drm::DrmDevice, session::Session},
    output::Output,
    reexports::{
        drm::control::{Device as _, Mode, connector},
        rustix::fs::Dev,
    },
};
use std::{cell::RefCell, collections::HashSet, io};

#[derive(Default, PartialEq, Eq)]
struct Display {
    edid: Option<Vec<u8>>,
    size: Option<(u32, u32)>,
    modes: HashSet<Mode>,
    vrr: Option<u64>,
    non_desktop: Option<u64>,
    link_status: Option<u64>,
}

impl Display {
    fn read(drm: &DrmDevice, info: &connector::Info) -> io::Result<Self> {
        let mut display = Self {
            size: info.size(),
            modes: info.modes().iter().copied().collect(),
            ..Self::default()
        };
        // Compare EDID contents, not blob IDs. Ignore the properties the
        // trial itself writes, such as Colorspace and HDR_OUTPUT_METADATA.
        for (id, value) in drm.get_properties(info.handle())? {
            match drm.get_property(id)?.name().to_bytes() {
                b"EDID" if value != 0 => display.edid = Some(drm.get_property_blob(value)?),
                b"vrr_capable" => display.vrr = Some(value),
                b"non-desktop" => display.non_desktop = Some(value),
                b"link-status" => display.link_status = Some(value),
                _ => {}
            }
        }
        Ok(display)
    }

    fn unchanged(&self, previous: Option<&Self>) -> bool {
        // Drivers without link-status are allowed. Bad or unknown link
        // values must always go through normal recovery, even if repeated.
        self.link_status.unwrap_or(0) == 0 && previous == Some(self)
    }
}

type LastDisplay = RefCell<Option<Display>>;

pub(super) fn remember(drm: &DrmDevice, info: &connector::Info, output: &Output) {
    output
        .user_data()
        .get_or_insert(LastDisplay::default)
        .replace(Display::read(drm, info).ok());
}

impl Device {
    fn unchanged_displays(&self) -> io::Result<bool> {
        let drm = self.drm.device();
        let mut connected = 0;
        for &handle in drm.resource_handles()?.connectors() {
            let info = drm.get_connector(handle, true)?;
            if info.state() != connector::State::Connected {
                continue;
            }
            let Some(output) = self.inner.outputs.get(&handle) else {
                return Ok(false);
            };
            let Some(last) = output.user_data().get::<LastDisplay>() else {
                return Ok(false);
            };
            if !Display::read(drm, &info)?.unchanged(last.borrow().as_ref()) {
                return Ok(false);
            }
            let actual = match info.current_encoder() {
                Some(enc) => drm.get_encoder(enc)?.crtc(),
                None => None,
            };
            let expected = self.inner.surfaces.iter().find_map(|(crtc, surface)| {
                (surface.connector == handle && surface.is_active()).then_some(*crtc)
            });
            if actual != expected {
                return Ok(false);
            }
            connected += 1;
        }
        Ok(connected == self.inner.outputs.len())
    }
}

impl State {
    /// Called for change notifications only, never for device addition,
    /// removal, session resume or loss of the preview client.
    pub(crate) fn preview_displays_unchanged(&self, device: Option<Dev>) -> bool {
        let BackendData::Kms(kms) = &self.backend else {
            return false;
        };
        if self.common.config.preview.is_none() || !kms.session.is_active() {
            return false;
        }
        let mut found = false;
        for (node, dev) in &kms.drm_devices {
            if device.is_some_and(|id| id != node.dev_id()) {
                continue;
            }
            match dev.unchanged_displays() {
                Ok(true) => found = true,
                Ok(false) => {
                    tracing::info!(%node, "Display or link changed during preview, refreshing outputs");
                    return false;
                }
                Err(err) => {
                    tracing::warn!(%node, %err, "Cannot verify preview outputs, refreshing");
                    return false;
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnects_and_bad_links_must_cancel_the_preview() {
        let display = |edid, link_status| Display {
            edid: Some(vec![edid]),
            link_status,
            ..Display::default()
        };
        for link in [None, Some(0)] {
            let original = display(1, link);
            assert!(display(1, link).unchanged(Some(&original)));
            assert!(!display(1, link).unchanged(None));
            assert!(!display(2, link).unchanged(Some(&original)));
            assert!(!display(1, Some(1)).unchanged(Some(&original)));
        }
        let bad = display(1, Some(1));
        assert!(!bad.unchanged(Some(&bad)));
    }

    #[test]
    fn display_changes_still_matter_without_an_edid() {
        let display = || Display {
            size: Some((600, 340)),
            non_desktop: Some(0),
            vrr: Some(1),
            ..Display::default()
        };
        let original = display();
        let mut current = display();
        assert!(current.unchanged(Some(&original)));
        current.vrr = Some(0);
        assert!(!current.unchanged(Some(&original)));
        current.vrr = original.vrr;
        current.non_desktop = Some(1);
        assert!(!current.unchanged(Some(&original)));
        current.non_desktop = original.non_desktop;
        current.size = None;
        assert!(!current.unchanged(Some(&original)));
    }
}
