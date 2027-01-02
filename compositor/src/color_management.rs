// SPDX-License-Identifier: GPL-3.0-only
//! The version 1 Wayland color-management protocol. Client-supplied surfaces
//! use bounded parametric descriptions. Monitor ICC profiles belong to
//! Settings and are independently applied to the final display pass.
use crate::{
    backend::render::{input_color::Source, output_transform::SRGB_TO_2020},
    state::State,
    utils::prelude::{OutputExt, SeatExt},
};
use glam::Mat3;
use parking_lot::Mutex;
use smithay::{
    desktop::utils::surface_primary_scanout_output,
    output::{Output, WeakOutput},
    reexports::{
        wayland_protocols::wp::color_management::v1::server::*,
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum, Weak,
            protocol::wl_surface::WlSurface,
        },
    },
    utils::Rectangle,
    wayland::compositor::{Cacheable, Damage, SurfaceAttributes, SurfaceData, with_states},
};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use wp_color_management_output_v1::{self as output, WpColorManagementOutputV1 as Monitor};
use wp_color_management_surface_feedback_v1::{
    self as feedback, WpColorManagementSurfaceFeedbackV1 as Feedback,
};
use wp_color_management_surface_v1::{self as surface, WpColorManagementSurfaceV1 as Surface};
use wp_color_manager_v1::{
    self as manager, Feature, Primaries, RenderIntent, TransferFunction as Tf,
    WpColorManagerV1 as Manager,
};
use wp_image_description_creator_icc_v1::WpImageDescriptionCreatorIccV1 as IccCreator;
use wp_image_description_info_v1::WpImageDescriptionInfoV1 as Info;
use wp_image_description_v1::{self as image, WpImageDescriptionV1 as Image};

#[path = "color_params.rs"]
mod params;

pub(crate) fn install(dh: &DisplayHandle) {
    dh.create_global::<State, Manager, _>(1, ());
}

// Immutable records. Multiple objects for one target must compare equal by
// identity until the target's transfer function or luminances change.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum Target {
    #[default]
    Srgb,
    Pq {
        white: u32,
        peak: u32,
    },
}

impl Target {
    fn identity(self) -> u32 {
        match self {
            Self::Srgb => 1,
            Self::Pq { white, peak } => 2 + peak * 501 + white,
        }
    }

    fn describe(self, obj: &Info) {
        match self {
            Self::Srgb => {
                obj.primaries(
                    640000, 330000, 300000, 600000, 150000, 60000, 312700, 329000,
                );
                obj.primaries_named(Primaries::Srgb);
                obj.tf_named(Tf::Srgb);
                obj.luminances(2000, 80, 80);
            }
            Self::Pq { white, peak } => {
                obj.primaries(
                    708000, 292000, 170000, 797000, 131000, 46000, 312700, 329000,
                );
                obj.primaries_named(Primaries::Bt2020);
                obj.tf_named(Tf::St2084Pq);
                obj.luminances(0, 10000, white);
                obj.target_primaries(
                    708000, 292000, 170000, 797000, 131000, 46000, 312700, 329000,
                );
                obj.target_luminance(0, peak);
                obj.target_max_cll(peak);
            }
        }
        obj.done();
    }
}

#[derive(Default)]
struct Observers {
    target: Target,
    monitors: Vec<Weak<Monitor>>,
}

fn observers(output: &Output) -> &Mutex<Observers> {
    output.user_data().get_or_insert_threadsafe(Mutex::default)
}

pub(crate) fn publish(output: &Output) {
    let picture = output.config().picture;
    let target = if picture.hdr {
        Target::Pq {
            white: picture.paper_white,
            peak: picture.peak,
        }
    } else {
        Target::Srgb
    };
    let mut o = observers(output).lock();
    if target == o.target {
        return;
    }
    o.target = target;
    let mut clients = Vec::new();
    for monitor in o.monitors.iter().filter_map(|m| m.upgrade().ok()) {
        monitor.image_description_changed();
        if let Some(client) = monitor.client()
            && !clients.iter().any(|c: &Client| c.id() == client.id())
        {
            clients.push(client);
        }
    }
    for client in clients {
        for resource in output.client_outputs(&client).filter(|o| o.version() >= 2) {
            resource.done();
        }
    }
}

#[derive(Default)]
struct Preferences {
    preferred: Target,
    clients: Vec<Weak<Feedback>>,
}

/// Called where Smithay already computes the primary scanout for fractional
/// scale. Moving a window between monitors also updates its preferred color.
pub(crate) fn primary_changed(data: &SurfaceData, output: &Output) {
    let Some(prefs) = data.data_map.get::<Mutex<Preferences>>() else {
        return;
    };
    let mut prefs = prefs.lock();
    let target = observers(output).lock().target;
    if target != prefs.preferred {
        prefs.preferred = target;
        for client in prefs.clients.iter().filter_map(|f| f.upgrade().ok()) {
            client.preferred_changed(target.identity());
        }
    }
}

#[derive(Default)]
struct Attached(AtomicBool);
#[derive(Debug, Default, Clone, Copy)]
struct Tagged(Option<Source>);

impl Cacheable for Tagged {
    fn commit(&mut self, _: &DisplayHandle) -> Self {
        *self
    }
    fn merge_into(self, into: &mut Self, _: &DisplayHandle) {
        *into = self;
    }
}

pub(crate) fn source(data: &SurfaceData) -> Option<Source> {
    data.data_map.get::<Attached>()?;
    // Explicit standard sRGB is already in the compositor's scene space.
    // Keep direct scanout possible for these clients, just as for untagged
    // surfaces. An extended or differently referenced source still converts.
    data.cached_state.get::<Tagged>().current().0.filter(|s| {
        s.extended || s.power != 0. || s.maximum != s.reference || s.to_srgb != Mat3::IDENTITY
    })
}

#[derive(Clone, Copy)]
enum Description {
    Client(Source),
    Display(Target),
    Failed,
}

impl Description {
    fn read(&self) -> Result<Option<Source>, ()> {
        Ok(match *self {
            Self::Client(s) => Some(s),
            Self::Display(Target::Srgb) => None,
            Self::Display(Target::Pq { white, .. }) => Some(Source {
                power: -1.,
                maximum: 10000.,
                reference: white as f32,
                extended: true,
                to_srgb: SRGB_TO_2020.inverse(),
            }),
            Self::Failed => return Err(()),
        })
    }
}

fn client_description(init: &mut DataInit<'_, State>, id: New<Image>, source: Option<Source>) {
    static NEXT: AtomicU32 = AtomicU32::new(1 << 24);
    if let Some(source) = source
        && let Ok(identity) =
            NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
    {
        init.init(id, Description::Client(source)).ready(identity);
    } else {
        init.init(id, Description::Failed)
            .failed(image::Cause::Unsupported, "Unsupported color volume".into());
    }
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
        let obj = init.init(res, ());
        obj.supported_intent(RenderIntent::Perceptual);
        for feature in [
            Feature::Parametric,
            Feature::SetPrimaries,
            Feature::SetTfPower,
            Feature::SetLuminances,
            Feature::SetMasteringDisplayPrimaries,
            Feature::WindowsScrgb,
        ] {
            obj.supported_feature(feature);
        }
        for &value in params::PRIMARIES {
            obj.supported_primaries_named(value);
        }
        for &value in params::FUNCTIONS {
            obj.supported_tf_named(value);
        }
        obj.done();
    }
}

impl Dispatch<Manager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        obj: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            manager::Request::GetOutput { id, output } => {
                let output = Output::from_resource(&output);
                let monitor = init.init(id, output.as_ref().map(Output::downgrade));
                if let Some(output) = output {
                    observers(&output).lock().monitors.push(monitor.downgrade());
                }
            }
            manager::Request::GetSurface { id, surface } => {
                init.init(id, surface.downgrade());
                with_states(&surface, |data| {
                    let flag = data.data_map.get_or_insert_threadsafe(Attached::default);
                    if flag.0.swap(true, Ordering::Relaxed) {
                        obj.post_error(
                            manager::Error::SurfaceExists,
                            "The surface already has a color manager",
                        );
                    }
                });
            }
            manager::Request::GetSurfaceFeedback { id, surface } => {
                let fb = init.init(id, surface.downgrade());
                let output = with_states(&surface, |data| {
                    surface_primary_scanout_output(&surface, data)
                })
                .unwrap_or_else(|| {
                    let shell = state.common.shell.read();
                    shell
                        .visible_output_for_surface(&surface)
                        .cloned()
                        .unwrap_or_else(|| shell.seats.last_active().active_output())
                });
                with_states(&surface, |data| {
                    let mut prefs = data
                        .data_map
                        .get_or_insert_threadsafe(Mutex::<Preferences>::default)
                        .lock();
                    prefs.preferred = observers(&output).lock().target;
                    prefs.clients.push(fb.downgrade());
                });
            }
            manager::Request::CreateParametricCreator { obj } => {
                init.init(obj, Mutex::new(params::Parameters::default()));
            }
            manager::Request::CreateWindowsScrgb { image_description } => {
                client_description(
                    init,
                    image_description,
                    Some(Source {
                        to_srgb: Mat3::IDENTITY,
                        power: 1.,
                        maximum: 80.,
                        reference: 203.,
                        extended: true,
                    }),
                );
            }
            manager::Request::CreateIccCreator { obj: id } => {
                init.init(id, ());
                obj.post_error(
                    manager::Error::UnsupportedFeature,
                    "Client ICC descriptions are not advertised",
                );
            }
            _ => {}
        }
    }
}

impl Dispatch<Monitor, Option<WeakOutput>> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Monitor,
        request: output::Request,
        data: &Option<WeakOutput>,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let output::Request::GetImageDescription { image_description } = request {
            if let Some(output) = data
                .as_ref()
                .and_then(WeakOutput::upgrade)
                .filter(super::output_configuration::head_is_enabled)
            {
                let target = observers(&output).lock().target;
                init.init(image_description, Description::Display(target))
                    .ready(target.identity());
            } else {
                init.init(image_description, Description::Failed)
                    .failed(image::Cause::NoOutput, "Output removed".into());
            }
        }
    }

    fn destroyed(
        _: &mut Self,
        _: wayland_backend::server::ClientId,
        obj: &Monitor,
        data: &Option<WeakOutput>,
    ) {
        if let Some(output) = data.as_ref().and_then(WeakOutput::upgrade) {
            observers(&output)
                .lock()
                .monitors
                .retain(|m| m.id() != obj.id());
        }
    }
}

impl Dispatch<Surface, Weak<WlSurface>> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        obj: &Surface,
        request: surface::Request,
        resource: &Weak<WlSurface>,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let Ok(s) = resource.upgrade() else {
            if !matches!(request, surface::Request::Destroy) {
                obj.post_error(surface::Error::Inert, "The surface no longer exists");
            }
            return;
        };
        let destroy = matches!(request, surface::Request::Destroy);
        let source = match request {
            surface::Request::SetImageDescription {
                image_description,
                render_intent,
            } => {
                if render_intent != WEnum::Value(RenderIntent::Perceptual) {
                    obj.post_error(surface::Error::RenderIntent, "Unsupported rendering intent");
                    return;
                }
                let Some(source) = image_description
                    .data::<Description>()
                    .and_then(|d| d.read().ok())
                else {
                    obj.post_error(
                        surface::Error::ImageDescription,
                        "Image description is not ready",
                    );
                    return;
                };
                source
            }
            surface::Request::UnsetImageDescription | surface::Request::Destroy => None,
            _ => return,
        };
        with_states(&s, |data| {
            if destroy {
                data.data_map
                    .get_or_insert_threadsafe(Attached::default)
                    .0
                    .store(false, Ordering::Relaxed);
            }
            let mut state = data.cached_state.get::<Tagged>();
            if state.pending().0 != source {
                state.pending().0 = source;
                // A metadata-only commit can change every pixel.
                data.cached_state
                    .get::<SurfaceAttributes>()
                    .pending()
                    .damage
                    .push(Damage::Buffer(Rectangle::from_size(
                        (i32::MAX, i32::MAX).into(),
                    )));
            }
        });
    }
}

impl Dispatch<Feedback, Weak<WlSurface>> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        obj: &Feedback,
        request: feedback::Request,
        resource: &Weak<WlSurface>,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let id = match request {
            feedback::Request::GetPreferred { image_description }
            | feedback::Request::GetPreferredParametric { image_description } => image_description,
            _ => return,
        };
        if let Ok(s) = resource.upgrade() {
            let target = with_states(&s, |data| {
                data.data_map
                    .get_or_insert_threadsafe(Mutex::<Preferences>::default)
                    .lock()
                    .preferred
            });
            init.init(id, Description::Display(target))
                .ready(target.identity());
        } else {
            init.init(id, Description::Failed);
            obj.post_error(feedback::Error::Inert, "The surface no longer exists");
        }
    }

    fn destroyed(
        _: &mut Self,
        _: wayland_backend::server::ClientId,
        obj: &Feedback,
        resource: &Weak<WlSurface>,
    ) {
        if let Ok(s) = resource.upgrade() {
            with_states(&s, |data| {
                if let Some(prefs) = data.data_map.get::<Mutex<Preferences>>() {
                    prefs.lock().clients.retain(|m| m.id() != obj.id());
                }
            });
        }
    }
}

impl Dispatch<Image, Description> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        obj: &Image,
        request: image::Request,
        data: &Description,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let image::Request::GetInformation { information } = request {
            let info = init.init(information, ());
            match data {
                Description::Display(target) => {
                    // done destroys the one-shot information resource. The
                    // Wayland backend finishes installing a new ID only
                    // after the creating request has returned.
                    let target = *target;
                    state.common.event_loop_handle.insert_idle(move |_| {
                        if info.is_alive() {
                            target.describe(&info);
                        }
                    });
                }
                Description::Failed => {
                    obj.post_error(image::Error::NotReady, "The description failed")
                }
                Description::Client(_) => obj.post_error(
                    image::Error::NoInformation,
                    "Client-authored descriptions cannot be queried",
                ),
            }
        }
    }
}

impl Dispatch<Info, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Info,
        _: <Info as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<IccCreator, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &IccCreator,
        _: <IccCreator as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
