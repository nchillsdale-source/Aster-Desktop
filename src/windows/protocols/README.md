# COSMIC Wayland wire protocols

The three XML files in this directory come unchanged from the
[cosmic-protocols 0.2.0 source archive](https://crates.io/crates/cosmic-protocols/0.2.0),
[upstream revision 882e24ff](https://github.com/pop-os/cosmic-protocols/tree/882e24ff7a9c188d666b78a2e0abeba6520ea100/unstable).
Each XML file includes its original copyright and permission notice.

| File | What Aster uses it for |
| --- | --- |
| [Toplevel information](cosmic-0.2.0/cosmic-toplevel-info-unstable-v1.xml) | Read window titles, application IDs and activation state. |
| [Toplevel management](cosmic-0.2.0/cosmic-toplevel-management-unstable-v1.xml) | Request activation, minimization and closing of nested client windows. |
| [Workspace types](cosmic-0.2.0/cosmic-workspace-unstable-v1.xml) | Resolve legacy workspace references when generating the bindings. |

Aster runs `wayland-scanner` at compile time to generate the client interfaces.
The obsolete COSMIC workspace protocol is included because older requests in
the two toplevel specifications refer to its types. At runtime Aster uses the
standard `ext_workspace_manager_v1` supplied by `wayland-protocols`.
