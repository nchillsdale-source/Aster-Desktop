# COSMIC Wayland wire protocols

The three XML files in this directory come unchanged from
[cosmic-protocols 0.2.0](https://docs.rs/crate/cosmic-protocols/0.2.0/source/),
[upstream revision 882e24ff](https://github.com/pop-os/cosmic-protocols/tree/882e24ff7a9c188d666b78a2e0abeba6520ea100/unstable).
Each XML file includes its original copyright and permission notice.

To verify the files, download the [published crate](https://static.crates.io/crates/cosmic-protocols/cosmic-protocols-0.2.0.crate)
and check its SHA-256 digest against `fa7c156d3b5815830a795eb35d6bac833a72cede4861e9eda935d4ffa37415ff`.
Compare the files under `unstable/` in that archive with the copies below.

| File | What Aster uses it for |
| --- | --- |
| [Toplevel information](cosmic-0.2.0/cosmic-toplevel-info-unstable-v1.xml) | Read window titles, application IDs and activation state. |
| [Toplevel management](cosmic-0.2.0/cosmic-toplevel-management-unstable-v1.xml) | Request activation, minimization and closing of nested client windows. |
| [Workspace types](cosmic-0.2.0/cosmic-workspace-unstable-v1.xml) | Resolve legacy workspace references when generating the bindings. |

Aster runs `wayland-scanner` at compile time to generate the client interfaces.
The obsolete COSMIC workspace protocol is included because older requests in
the two toplevel specifications refer to its types. At runtime Aster uses the
standard `ext_workspace_manager_v1` supplied by `wayland-protocols`.

Aster keeps its own [project windows protocol](../../../compositor/src/aster-project-windows-v1.xml) with the compositor source. Version 2 adds the `switcher` request and `dismiss_switcher` event for the authenticated shell. A serial ties dismissal to one active Alt+Tab turn without sending key data. See [Alt+Tab and the panel](../../../docs/compositor.md#alttab-and-the-panel).
