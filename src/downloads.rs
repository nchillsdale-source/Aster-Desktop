//! Browser-owned transfers use a separate, explicitly authorized transport.
mod host;
mod link;
mod protocol;
mod registration;
mod row;
mod setup;
mod view;

pub(crate) use host::host;
pub(crate) use setup::{browser_index, focus_step};
pub(crate) const IFACE: &str = "io.asterdesktop.Lumen.Downloads";
pub(crate) const PATH: &str = "/io/asterdesktop/Lumen/Downloads";
const PREFIX: &str = "io.asterdesktop.Lumen.Downloads.h";

pub(crate) fn enabled() -> bool {
    registration::enabled()
}
pub(crate) use view::panel;
pub(crate) fn settings() -> gtk::Widget {
    setup::setup(true)
}
