//! Generate clients only. The two upstream XML files are unmodified, with
//! their copyright notices intact. Share Aster's picture XML with the
//! compositor so both sides always build from the same protocol.
use wayland_client::{self, protocol::*};

mod wlr_interfaces {
    wayland_scanner::generate_interfaces!(
        "src/displays/protocols/wlr-output-management-unstable-v1.xml"
    );
}

mod cosmic_interfaces {
    use super::wlr_interfaces::*;
    wayland_scanner::generate_interfaces!(
        "src/displays/protocols/cosmic-output-management-unstable-v1.xml"
    );
}

mod aster_interfaces {
    use super::wlr_interfaces::*;
    wayland_scanner::generate_interfaces!("compositor/src/aster-output-management-v1.xml");
}

use self::{aster_interfaces::*, cosmic_interfaces::*, wlr_interfaces::*};
wayland_scanner::generate_client_code!(
    "src/displays/protocols/wlr-output-management-unstable-v1.xml"
);
wayland_scanner::generate_client_code!(
    "src/displays/protocols/cosmic-output-management-unstable-v1.xml"
);
wayland_scanner::generate_client_code!("compositor/src/aster-output-management-v1.xml");
