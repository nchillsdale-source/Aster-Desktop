//! On-demand controls for the same Linux machine running Aster. Each page
//! belongs to a single Settings view. No session-wide hardware monitor runs.
mod audio;
pub(crate) use audio::quick as quick_audio;
mod bluetooth;
mod bus;
#[cfg(test)]
mod fixture;
mod model;
mod network;
mod power;
mod view;

use crate::shell::Shell;
use std::rc::Rc;

pub(crate) fn network(shell: &Rc<Shell>) -> gtk::Widget {
    view::page(shell, model::Screen::Network, "Connect over Wi-Fi or Ethernet. Switching networks can interrupt calls and downloads in other apps.")
}

pub(crate) fn bluetooth(shell: &Rc<Shell>) -> gtk::Widget {
    view::page(shell, model::Screen::Bluetooth, "Pair or reconnect a nearby device. Turning Bluetooth off also disconnects keyboards, mice and headphones.")
}

pub(crate) fn audio(shell: &Rc<Shell>) -> gtk::Widget {
    view::page(shell, model::Screen::Audio, "Set applies the level to all channels. Changing the default device may only affect new calls and playback.")
}

pub(crate) fn power(shell: &Rc<Shell>) -> gtk::Widget {
    view::page(
        shell,
        model::Screen::Power,
        "Check the battery, adjust the built-in display and choose how this computer uses energy.",
    )
}

/// Explicit, private test sessions keep failure scenarios local to one
/// widget. No environment switch can alter a release build's services.
#[cfg(test)]
pub(crate) fn mock_network(missing: bool, denied: bool) -> gtk::Widget {
    let session = model::Session::default();
    {
        let mut fake = session.fixture.lock().unwrap();
        fake.missing = missing;
        fake.denied = denied;
        fake.delay_ms = 240;
    }
    view::with_session(
        std::rc::Weak::new(),
        model::Screen::Network,
        "Connect over Wi-Fi or Ethernet.",
        session,
    )
}
