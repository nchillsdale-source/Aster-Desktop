# Aster compositor sources

This directory contains Aster’s changes to the Fedora build of System76’s cosmic-comp. The [build helper](../scripts/build-compositor) verifies the packages in [inputs.sha256](inputs.sha256), applies [aster-comp.patch](aster-comp.patch) and copies the modules below into a temporary upstream tree. Make changes here so they survive a clean build.

| Aster source | Destination under upstream `src/shell/` | Purpose |
| --- | --- | --- |
| [aster.rs](src/aster.rs) | `aster.rs` | Handle session startup, capture the nested driver name once and answer authenticated local requests. |
| [protocol.rs](src/protocol.rs) | `aster/protocol.rs` | Define placement, effect preferences and the read-only renderer response shared with the shell. |
| [geometry.rs](src/geometry.rs) and [placement.rs](src/placement.rs) | `aster/` | Match floating windows and apply placement rules within size constraints. |
| [recall.rs](src/recall.rs) and [reopen.rs](src/reopen.rs) | `aster/` | Store recent window dimensions, positions and modes per app and apply them on reopen. |
| [mouse.rs](src/mouse.rs), [pointer.rs](src/pointer.rs) and [smoothing.rs](src/smoothing.rs) | `aster/` | Apply the mouse profile to relative devices on the direct backend and optionally smooth cursor movement. |
| [motion.rs](src/motion.rs) | `aster/motion.rs` | Share effect defaults, limits, timing and CPU spring calculations with the shell. |
| [wobble.rs](src/wobble.rs) | `element/wobble.rs` | Deform the existing window textures and track which regions need redrawing. |
| [transition.rs](src/transition.rs) | `layout/transition.rs` | Compute minimize, maximize and restore geometry and opacity. |

Run `scripts/build-compositor` from the source root. Use `scripts/build-compositor --offline` with a complete, verified `build/compositor-inputs/` cache. The result is `dist/aster-comp`. An older source bundle rebuilds the corresponding older compositor.

In a full checkout, build the matching shell with `scripts/build`. The [build and rendering guide](../docs/compositor.md) covers prerequisites, the GPU test and the difference between native Wayland windows and the software preview. The preview shares [effect preferences](../src/effects.rs) but draws its internal tools with [Cairo](../src/shell/frame/animation.rs).

Keep the [upstream license](licenses/LICENSE), [dependency notices](licenses/LICENSE.dependencies) and [vendor inventory](licenses/cargo-vendor.txt) with the matching source and build inputs when distributing a binary.
