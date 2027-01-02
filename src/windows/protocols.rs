//! Generate only the client code at compile time. Each XML file needs a
//! distinct interface namespace. Both COSMIC extensions reference the
//! standard workspace and foreign-toplevel handles by their wire names.
use wayland_client::{self, protocol::*};
use wayland_protocols::ext::{foreign_toplevel_list::v1::client::*, workspace::v1::client::*};

mod workspace_interfaces {
    use wayland_client::protocol::__interfaces::*;
    wayland_scanner::generate_interfaces!(
        "src/windows/protocols/cosmic-0.2.0/cosmic-workspace-unstable-v1.xml"
    );
}

mod info_interfaces {
    use super::workspace_interfaces::*;
    use wayland_client::protocol::__interfaces::*;
    use wayland_protocols::ext::{
        foreign_toplevel_list::v1::client::__interfaces::*, workspace::v1::client::__interfaces::*,
    };
    wayland_scanner::generate_interfaces!(
        "src/windows/protocols/cosmic-0.2.0/cosmic-toplevel-info-unstable-v1.xml"
    );
}

mod management_interfaces {
    use super::{info_interfaces::*, workspace_interfaces::*};
    use wayland_client::protocol::__interfaces::*;
    use wayland_protocols::ext::workspace::v1::client::__interfaces::*;
    wayland_scanner::generate_interfaces!(
        "src/windows/protocols/cosmic-0.2.0/cosmic-toplevel-management-unstable-v1.xml"
    );
}

use self::{info_interfaces::*, management_interfaces::*, workspace_interfaces::*};
wayland_scanner::generate_client_code!(
    "src/windows/protocols/cosmic-0.2.0/cosmic-workspace-unstable-v1.xml"
);
wayland_scanner::generate_client_code!(
    "src/windows/protocols/cosmic-0.2.0/cosmic-toplevel-info-unstable-v1.xml"
);
wayland_scanner::generate_client_code!(
    "src/windows/protocols/cosmic-0.2.0/cosmic-toplevel-management-unstable-v1.xml"
);

mod project_interfaces {
    use wayland_protocols::ext::foreign_toplevel_list::v1::client::__interfaces::*;
    wayland_scanner::generate_interfaces!("compositor/src/aster-project-windows-v1.xml");
}
use project_interfaces::*;
wayland_scanner::generate_client_code!("compositor/src/aster-project-windows-v1.xml");
