# Aster compositor sources

This directory contains Aster’s changes to the Fedora build of System76’s cosmic-comp. The [build helper](../scripts/build-compositor) verifies the signed packages in [inputs.sha256](inputs.sha256) and registry archives in [crates.sha256](crates.sha256), applies [aster-comp.patch](aster-comp.patch) and [dependencies.patch](dependencies.patch), and copies the modules below into a temporary upstream tree. Make changes here so they survive a clean build.

| Aster source | Destination under upstream `src/shell/` | Purpose |
| --- | --- | --- |
| [aster.rs](src/aster.rs) | `aster.rs` | Handle session startup, capture the nested driver name once and answer authenticated local requests. |
| [protocol.rs](src/protocol.rs) | `aster/protocol.rs` | Define placement, motion, the validated Theme Studio appearance request, renderer information and the frame measurements shared with the shell. |
| [frame_reads.rs](src/frame_reads.rs) | `aster/frame_reads.rs` | Hold Wayland DMA-BUF references through asynchronous GPU sampling, including clipped windows, screen filters and cursor-free captures. |
| [performance.rs](src/performance.rs) | `aster/performance.rs` | Derive per-display frame intervals and limit retries when the driver rejects Automatic VRR. Count slow draws and adaptive frames during an opt-in check. |
| [geometry.rs](src/geometry.rs) and [placement.rs](src/placement.rs) | `aster/` | Match floating windows and apply placement rules within size constraints. |
| [recall.rs](src/recall.rs) and [reopen.rs](src/reopen.rs) | `aster/` | Store recent window dimensions, positions and modes per app and apply them on reopen. |
| [tools.rs](src/tools.rs) | `aster/tools.rs` | Manage window groups, tabs, pinning and Desktop Undo history. |
| [project_windows.rs](src/project_windows.rs) and [the project window protocol](src/aster-project-windows-v1.xml) | `aster/project_windows.rs` and `resources/protocols/` | Match live windows to shell requests, switch projects, keep related windows reachable after [display removal](../tests/README.md#disconnect-a-display-with-project-windows) and recover when the shell disconnects. |
| [mouse.rs](src/mouse.rs), [pointer.rs](src/pointer.rs) and [smoothing.rs](src/smoothing.rs) | `aster/` | Apply the mouse profile to relative devices on the direct backend and optionally smooth cursor movement. |
| [motion.rs](src/motion.rs) | `aster/motion.rs` | Share effect defaults, limits, timing and CPU spring calculations with the shell. |
| [wobble.rs](src/wobble.rs) | `element/wobble.rs` | Deform the existing window textures and track which regions need redrawing. |
| [glass_test.rs](src/glass_test.rs) | `element/glass_test.rs` | Check the blur shader and drag opacity on an offscreen EGL device. |
| [transition.rs](src/transition.rs) | `layout/transition.rs` | Compute minimize, maximize and restore geometry and opacity. |

### Display and color modules

The shell, its preview helper and the compositor share [picture.rs](src/picture.rs), [icc.rs](src/icc.rs) and the [Aster output protocol](src/aster-output-management-v1.xml). The build copies the Rust files to `cosmic-comp-config/src/output/` and the protocol to `resources/protocols/`. Build the shell and compositor together after changing the protocol.

| Source | Destination in the compositor build | Purpose |
| --- | --- | --- |
| [output_protocol.rs](src/output_protocol.rs) | `src/wayland/protocols/output_configuration/picture.rs` | Publish capabilities and tie trials to a trusted shell connection and a WLR configuration. |
| [kms_picture.rs](src/kms_picture.rs) | `src/backend/kms/picture.rs` | Check the connector, EDID, link and renderer, then prepare HDR10 metadata. |
| [connector_change.rs](src/connector_change.rs) | `src/backend/kms/connector_change.rs` | Check whether a driver notification during a preview represents a change to the connected displays. |
| [mirroring.rs](src/mirroring.rs) | `src/config/mirroring.rs` | Match each mirror to an enabled source before changing workspaces. Recover a surviving display after its source is unplugged. |
| [atomic_picture.rs](src/atomic_picture.rs) | `vendor/smithay/src/backend/drm/surface/atomic/aster.rs` | Test connector properties, pair them with the converted frame and request eligible asynchronous flips. |
| [color_management.rs](src/color_management.rs), [color_params.rs](src/color_params.rs) and [tearing.rs](src/tearing.rs) | `src/wayland/protocols/` | Track client image descriptions, output changes and committed presentation hints. |
| [input_color.rs](src/input_color.rs) and [input_color.frag](src/input_color.frag) | `src/backend/render/` | Convert each tagged surface for the output drawing it. |
| [output_transform.rs](src/output_transform.rs) and [picture.frag](src/picture.frag) | `src/backend/render/` | Apply the selected monitor transform, luminance and dithering to the composited scene. |
| [picture_test.rs](src/picture_test.rs) | `src/backend/render/` | Exercise the GPU programs with synthetic input, including an extended scene and 10-bit output. |

The patch routes Smithay to the copy in the same verified Fedora source archive. This lets the build extend the atomic DRM surface without fetching a different dependency. The default picture leaves direct scanout available. See [Display output and recovery](../docs/compositor.md#display-output-and-recovery) for the capability checks and rollback contract.

On a live mode change or rollback, KMS sends the new refresh rate and the connector's reported minimum to the render thread. When a fullscreen app controls the refresh rate, the compositor delays cursor-only updates only within the reported range. If the driver refuses an Automatic enable, that output waits for fullscreen to end or a new configuration before trying again. Explicit requests and fixed-rate restores remain available.

When a Wayland surface is destroyed, the compositor removes its pending activation. This also covers a layer such as Canvas, which never maps as a regular window. On KMS teardown the renderer releases cached imports before losing its EGL context. Device enumeration also runs when the last display adapter disappears so that an adapter returning with the same device number gets a fresh renderer.

The patch also handles pointer visibility in [Screen Capture](../docs/portals.md). On KMS outputs with a software cursor already mixed into the primary plane, a pointer-free capture needs a separate render of the scene. Keep the rendering buffers until the GPU signals completion. For fullscreen windows, use the same centered geometry as the workspace and include the pointer only when the target has pointer focus.

Run `scripts/build-compositor` from the source root. Use `scripts/build-compositor --offline` with a complete, verified `build/compositor-inputs/` cache. The result is `dist/aster-comp`. An older source bundle rebuilds the corresponding older compositor.

From a prepared compositor source tree with access to an EGL device, run `cargo test --frozen --lib glass_drag_offscreen -- --ignored --nocapture`. The test uses software rendering by default. Set `ASTER_TEST_GPU=1` to select a hardware renderer. It draws synthetic stripes into a texture and checks the blur through each rebound without capturing the desktop.

Run `cargo test --frozen --lib calibrated_output_pixels -- --ignored --nocapture` in the same environment to check display color. A successful offscreen test verifies pixel conversion. It cannot verify a monitor's response to a physical HDR signal.

In a full checkout, build the matching shell with `scripts/build`. The [build and rendering guide](../docs/compositor.md) covers prerequisites, the GPU test and the difference between native Wayland windows and the software preview. The preview shares [effect preferences](../src/effects.rs) but draws its internal tools with [Cairo](../src/shell/frame/animation.rs).

Keep the [upstream license](licenses/LICENSE), [dependency notices](licenses/LICENSE.dependencies) and [vendor inventory](licenses/cargo-vendor.txt) with the matching source and build inputs when distributing a binary.
