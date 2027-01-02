# Aster compositor

Aster Desktop has a separate Wayland compositor, `aster-comp`. The shell and compositor are independent processes. The plain `./run` preview uses your current Wayland desktop. The private `./run --nested` desktop and the optional **Aster** login use the Aster compositor. Neither requires a full COSMIC desktop installation.

Aster builds on [System76's cosmic-comp](https://github.com/pop-os/cosmic-comp) and Smithay. This tree tracks [upstream revision 0681eaf](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/backend/winit.rs) using the [Fedora 45 cosmic-comp package](https://packages.fedoraproject.org/pkgs/cosmic-comp/cosmic-comp/fedora-45-updates.html) as its source. The downstream version **1.12.0-aster.6** identifies the compositor separately from the desktop.

[Aster 1.0 Alpha 5](verification.md#alpha-5) adds [per-display color and HDR10 output](#display-output-and-recovery) and [project window assignments](#window-placement-and-recovery). Use the shell and compositor from the same RPM or checkout. The first five alphas share the upstream revision and compositor version string. Each carries a different Aster patch. Check the release checksum before comparing builds.

Beta 1 RC 1 releases a closed window and its last frame even when a desktop service keeps the old window handle. A request that arrives after a window closes has no effect. Both explicit removal and cleanup during a desktop refresh use the same rule. Closing an overlay also clears its pending request for focus. When a graphics device disappears, Aster retires its renderer and clears cached images before the graphics context goes away. When unplugging the last display retires the last renderer, the compositor asks [glibc to release unused heap pages](https://man7.org/linux/man-pages/man3/malloc_trim.3.html). This leaves the allocator settings for normal rendering and other applications unchanged.

## How window effects are rendered

In a nested session or an Aster login, tools such as Settings and Agent Center are separate Wayland windows (`xdg_toplevel`). The compositor stacks, focuses and minimizes them alongside Lumen and other apps. The desktop stays below them. The panel, temporary menus and drop-down terminal use shell layers. See [window controls](windows.md#working-with-windows) and [Desktop Effects](windows.md#desktop-effects).

- **Aster compositor.** The CPU calculates spring motion, position, scale and opacity. With accelerated OpenGL ES, the GPU composites existing window textures. A drag can bend the window, decorations and shadow together by drawing narrow bands. The grab point and drop location follow the pointer. Aster reuses the client’s existing textures and the glass effect’s blurred background. A maximize transition changes the rendered geometry while the app receives its final size, avoiding a resize request on every frame.
- **Single-window Plasma preview.** GTK draws a temporary in-memory image of the moving tool. Cairo transforms it in software and discards it when the effect ends. A click during a transition can finish the animation before a second click activates a control. This keeps invisible buttons from receiving the first press. Plasma controls the outer window and other applications.

The **Minimize** style controls the trip to the panel. Restoring a minimized window uses the **Maximize** style with the saved window bounds. The same choice applies when entering and leaving maximized mode. **Spring** expands past the target and rebounds before settling. Its scale can overshoot while the center of a returning window stops at the saved position. **Reduce Motion** disables both directions without overwriting the profile.

The graphics driver, render device and session permissions determine whether the compositor uses a GPU. A software OpenGL renderer can also display effects. **Aster Settings → Devices → Graphics** reports the [wallpaper rendering path](wallpapers.md#check-rendering-and-performance). **Check Graphics Support** probes the shell’s graphics context. **Use Hardware Acceleration When Available** changes wallpaper playback only. Neither control identifies or selects the compositor’s renderer.

**Aster Settings → Desktop → Desktop Effects → Window Renderer** reports the compositor separately. In a nested session the backend copies the OpenGL ES driver string during initialization, before submitting a frame. When the page opens, the authenticated window service returns that name without changing the EGL draw surface. The single-window preview reports Cairo. The login backend reads the primary DRM device without binding a render thread’s context. If there is no primary, software rendering is reported only when every active device is software-backed. No active devices or a mixed selection with no primary gives **Unavailable**.

A hidden application can upload a new texture even when the visible desktop stays the same. If this leaves the nested window unbound, Aster skips the [buffer age query](https://registry.khronos.org/EGL/extensions/EXT/EGL_EXT_buffer_age.txt). If damage tracking skips drawing, Aster restores the window’s drawing surface before presenting the frame. This preserves the host’s pacing and avoids a failed swap. See [EGL 1.5, sections 3.10.3–3.10.4](https://registry.khronos.org/EGL/specs/eglspec.1.5.pdf).

### Glass and window decorations

[Theme Studio](appearance.md) sends a small `Appearance` message over the existing authenticated shell channel. It contains a corner radius from 0 to 20, an optional blur strength from 0 to 14 and an optional shadow strength from 0 to 80. Omitted values keep the compositor's defaults. Gaming Mode sends a blur strength of zero. While the screen is locked, the compositor defers the latest valid appearance request until unlock.

An Aster surface requests blur for its translucent region. The renderer clips that request to the visible surface, accounts for shadow insets and display scale, and fades the blur with the window. When a window wobbles, all its bands share one blurred background per surface and output for that frame. The blur follows the curved edges as the window settles. On software-rendered multi-monitor systems, Aster coordinates animated draws across outputs so the next display can safely reuse the surface. A shell or Lumen app ID selects the matching frame style for a client-drawn Wayland window. The compositor checks the sender of control requests separately. Window content stays inside the renderer.

Workspace changes and Alt+Tab use [separate shell animations](windows.md#desktop-effects). A project switch blends or moves only wallpaper frames. Alt+Tab activates the selected client immediately. The shell then displays the Classic indicator or a [full-screen 3D carousel](carousel.md).

### Alt+Tab and the panel

The `DesktopAcceleration` reply requires the active KMS renderer and its outputs to report hardware rendering. The shell checks the device behind its own EGL context against that renderer before enabling the 3D scene. Software, missing or conflicting device information, a failed GL setup and preview sessions all use Classic. A monitor change dismisses the scene.

Aster draws the carousel on a shell layer for the display where the switch began. It leaves keyboard focus with the selected application. On that output the compositor places the same client’s `aster-panel` and its popups ahead of `aster-carousel` for both drawing and pointer input. This leaves the desktop work area unchanged. The panel returns to its usual hide behavior when the scene closes.

Version 2 of the [project window protocol](../compositor/src/aster-project-windows-v1.xml) lets the authenticated shell arm a short-lived dismissal with a serial number. The compositor returns only that number. It consumes Escape during an eligible turn and lets ordinary typing reach the selected client. Locking takes precedence. This protocol carries neither key data nor window images.

When **Live window previews** is enabled and Aster has capture permission, a separate [window capture path](../src/portals/previews/cards.rs) supplies the visible cards. It pairs each window with its exact Wayland toplevel identifier through `ext_foreign_toplevel_image_capture_source_manager_v1` and `ext_image_copy_capture_manager_v1`. A missing window never falls back to a whole display. The shell checks the window and its identity again before updating a texture.

Two reads can run at once. Each accepts up to 10,485,760 source pixels. Idle capture buffers share a separate budget of the same size. Workers fit previews inside 1024 × 600 pixels and prioritize the front window. Closing the scene discards the images. Locking, revoking permission or starting an Aster capture tool cancels active previews.

### Checking the accelerated path

Run `scripts/test-wayland --gpu --nested desktop_effect_preferences` for the Settings readout. Run it again without `--gpu` to verify the software path. The test checks the reported driver category, keyboard focus, preference changes and the absence of EGL draw-surface errors. It never changes the host session’s renderer.

After building both components, install the [graphical test prerequisites](../tests/README.md#graphical-checks) and Konsole. From the checkout root, run `scripts/test-wayland --gpu --nested windows` to give the isolated test session access to a GPU render device. The default is `/dev/dri/renderD128`. To use another render node, set `ASTER_TEST_RENDER_NODE` to its path for the command.

Check the renderer name in `results/wayland/cosmic-windows.log` before repeating the test, which replaces the log. To inspect the drag in order, open `cosmic-windows-active.png`, `cosmic-windows-drag.png`, `cosmic-windows-held.png` and `cosmic-windows-dropped.png` from the same run. Running the same command without `--gpu` exercises software rendering. `scripts/doctor --nested` checks prerequisites only.

The current [Konsole test](../tests/wayland/windows.py) ran on a private virtual display with an NVIDIA GeForce RTX 4090 and OpenGL ES 3.2. It checked drag deformation, 92% opacity during the drag, return to normal opacity on release, maximize and restore, and keyboard input after restoring a minimized window from the taskbar. This result applies to that nested configuration. See [remaining hardware checks](verification.md#what-still-needs-hardware-testing).

The nested tests also check the compositor log for invalid surface queries and failed frame submissions. To exercise updates from hidden apps, run `scripts/test-wayland --nested window_overview_clients` and `scripts/test-wayland --nested project_app_windows`. To check the interaction with animated wallpaper on a render device, run `scripts/test-wayland --gpu --nested performance-motion`.

## Build for Fedora 45

This build targets x86-64. Use an ordinary account with about 4 GiB of free disk space on an executable filesystem. It needs unprivileged user namespaces for Bubblewrap, the Fedora 45 RPM signing keys already trusted by RPM and a working Fedora toolchain. The tested compiler was Fedora Rust 1.100.1.

On an existing development machine, skip any packages you already have. Review the proposed DNF transaction before confirming it.

```sh
sudo dnf install rust cargo gcc binutils pkgconf-pkg-config bubblewrap patch \
    rpm cpio tar gzip coreutils util-linux-core dnf5 curl \
    libseat libinput libdisplay-info libdrm libxkbcommon pixman systemd-libs \
    libwayland-client libwayland-server libglvnd-egl libglvnd-gles mesa-libgbm
```

Build the compositor from the root of the source tree. This step does not install an RPM, start a display server or change your session.

```sh
scripts/build-compositor
dist/aster-comp --version
```

Expected output

```text
aster-comp 1.12.0-aster.6 (cosmic-comp 0681eaf68324d2afd8cac175d1e10a22b7d34cdf)
```

On a machine with limited memory, run `ASTER_COMP_JOBS=2 scripts/build-compositor`. The default is the available CPU count up to six parallel jobs. The helper discards its compiler output directory after every build, leaving the verified input cache and the release binary.

To run Aster inside Plasma, also follow the [shell build instructions](development.md) and provide GTK Layer Shell. Start the nested session from an existing Wayland terminal.

```sh
scripts/doctor --nested
./run --nested
```

The outer window is called **Aster Desktop**. Closing it ends the nested session and its apps. A physical login takes a separate [packaging and installation step](packaging.md).

## Offline and repeat builds

The cache is a flat directory named `build/compositor-inputs/`. The Alpha 8 source build uses 11 signed Fedora packages from [inputs.sha256](../compositor/inputs.sha256) and 17 Rust archives from [crates.sha256](../compositor/crates.sha256). A fresh cache takes about 93 MiB. The builder ignores other files.

1. On a connected Fedora 45 system, run `scripts/build-compositor --fetch-only` in the source tree.
2. Keep the entire `compositor/` directory, `scripts/build-compositor` and `build/compositor-inputs/` together. Preserve the script's executable bit. The [Alpha 5 supplement](packaging.md#release-files) `Aster-Compositor-Source-1.0-Alpha-5.zip` includes the Fedora packages. For the Alpha 8 source, run the fetch step once to add the Rust archives and verify both lists before moving the cache offline. A normal checkout and GitHub's generated repository archives omit the cache.
3. Run `scripts/build-compositor --offline` on a compatible machine with the build prerequisites installed. This rebuilds only the compositor. The Aster shell has its own Cargo dependencies.
4. Check `dist/aster-comp --version` and record `sha256sum dist/aster-comp` with the toolchain versions when comparing releases.

The [build helper](../scripts/build-compositor) uses [DNF5 download](https://dnf5.readthedocs.io/en/stable/commands/download.8.html) only for absent RPMs. It uses curl over HTTPS to retrieve missing Rust archives from the crates.io registry. If a Fedora mirror no longer supplies an exact version, restore the matching cache from the separate compositor source bundle. The [Fedora updates archive](https://packages.fedoraproject.org/pkgs/fedora-repos/fedora-repos-archive/) can also help recover a previous development RPM. If a hash or signature fails, recover the package from a trusted source and confirm the Fedora keyring is current. Keep both checks enabled.

### What the build verifies

- The [manifest](../compositor/inputs.sha256) pins the SHA-256 of the Fedora source RPM `cosmic-comp-1.12.0-2.fc45.src.rpm` and ten x86-64 development packages. [RPM signature and digest verification](https://rpm.org/docs/6.0.x/man/rpmkeys.8) runs on private copies before extraction. RPM scriptlets never run.
- The source RPM contains the upstream sources, lockfile, [vendored Rust dependencies](https://doc.rust-lang.org/cargo/commands/cargo-vendor.html) and Cargo configuration. The helper applies [Aster's patch](../compositor/aster-comp.patch) and the [dependency updates](../compositor/dependencies.patch) with zero fuzz. It verifies private copies of the registry archives against their SHA-256 values before extraction. Frozen Cargo selects the versions in the patched lockfile. The builder copies in the Aster modules below.
- [Bubblewrap](https://github.com/containers/bubblewrap) gives the compiler a private working tree, a temporary home, read-only system tools and development libraries, and no external network. [Cargo's frozen mode](https://doc.rust-lang.org/cargo/commands/cargo-build.html) prevents dependency updates. The build sets [SOURCE_DATE_EPOCH](https://reproducible-builds.org/docs/source-date-epoch/) to the upstream commit time so [embedded files](https://docs.rs/rust-embed-utils/latest/src/rust_embed_utils/lib.rs.html) use a stable timestamp on each extraction. Compiler, linker and system library versions still matter.
- A staged executable must report the expected version and revision before an atomic rename replaces an earlier build.

The default `tests/compositor-build.sh` runs offline failure checks in a disposable tree. After fetching the cache, `tests/compositor-build.sh --full` also builds and checks an isolated copy of the compositor.

## What Aster changes

For a composited KMS frame, Aster records the client DMA-BUF handles as it builds the scene, before window clipping. The [frame reader](../compositor/src/frame_reads.rs) keeps them alive until the GPU finishes sampling them. The output thread watches an exported GPU fence through its event loop. Direct scanout continues to use Smithay’s plane ownership. See the [Wayland explicit synchronization protocol](https://raw.githubusercontent.com/wayland-mirror/wayland-protocols/main/staging/linux-drm-syncobj/linux-drm-syncobj-v1.xml) for the client release contract.

| Source | Responsibility |
| --- | --- |
| [Downstream patch](../compositor/aster-comp.patch) | Builds a separate executable, identifies the nested window to the host, places windows as they open, honors drag snapping, restores keyboard focus when a layer closes and keeps the desktop usable if settings monitoring fails. |
| [Session and socket](../compositor/src/aster.rs) | Reports the assigned Wayland and optional X11 display to the supervisor. Handles local window requests on the compositor event loop. |
| [Protocol types](../compositor/src/protocol.rs) | Shares bounded data structures for placement rules, window inventory and restore. Window titles and document paths stay out of saved layouts. |
| [Frame measurements](../compositor/src/performance.rs) | Compares draw time with each display's refresh interval during a [performance check](system-diagnostics.md). Records how many sampled frames used variable refresh. Contended samples are skipped so rendering can continue. |
| [Geometry](../compositor/src/geometry.rs) | Computes fractional tiles and enforces the client's width and height limits independently when placing and resizing windows. |
| [Window placement](../compositor/src/placement.rs) | Applies rules to ordinary floating windows. Matches an app, output and window order and scales saved rectangles to the usable display area. |
| [Window history](../compositor/src/reopen.rs) and [session storage](../compositor/src/recall.rs) | Retain bounded placements per app, reserve one per live window and atomically replace the private state file on a background worker. |
| [Mouse settings](../compositor/src/mouse.rs), [input devices](../compositor/src/pointer.rs) and [smoothing](../compositor/src/smoothing.rs) | Check profile bounds, identify relative mice at device attach and update libinput on the KMS event loop. Filter only cursor movement, leaving raw relative events intact. |
| [Motion model](../compositor/src/motion.rs) | Gives the shell and application renderer the same settings, timing curves and bounded spring. |
| [Drag rendering](../compositor/src/wobble.rs) | Bends a moving window and its decorations using the existing client buffers. Tracks damage through release and settling. |
| [Window transitions](../compositor/src/transition.rs) | Interpolates position, scale and opacity without sending a client new sizes on every animation frame. |

Aster keeps the upstream rendering, device and Wayland backends. The nested desktop is a Wayland client of the host. The display-manager login selects the direct KMS backend. The [compositor source guide](../compositor/README.md) maps the local modules to the upstream build tree.

For older X11 apps, install Fedora's optional [xorg-x11-server-Xwayland](https://packages.fedoraproject.org/pkgs/xorg-x11-server-Xwayland/xorg-x11-server-Xwayland/) package. Enable **Aster Settings → Apps & Tools → App Compatibility → Enable XWayland** and restart the nested desktop or sign out and back in. Only use it with trusted apps, as X11 clients share a server. Aster safe mode uses a temporary profile with XWayland disabled.

KDE's [XWayland Video Bridge](https://invent.kde.org/system/xwaylandvideobridge) provides a capture source for X11 screen sharing. In an Aster login the [autostart condition](../packaging/session/50-aster-xwayland.conf) checks the local display published by the supervisor, including socket ownership and a bounded connection check. It uses `xdpyinfo` when installed and otherwise checks the local listener with Aster’s nonblocking helper. A missing display skips this optional service. Other desktops keep their existing startup behavior. The bridge's transparent, noninteractive capture window remains mapped in X11 so recording clients can read it. Aster excludes that window from the workspace to prevent a black tile or a recursive mirror.

## Display output and recovery

For an existing mirrored setup, the [mirror configuration](../compositor/src/mirroring.rs) matches displays before the desktop creates workspaces. The order in which the graphics devices appear does not decide which display receives updates. The compositor and its rendering workers use the same source for drawing, power changes and locking. If a source disconnects, Aster can use the surviving monitor on its own while loading the settings for that group of displays. [Settings keeps mirrored layouts read-only](displays.md).

When enabling several outputs together, Aster reserves a separate display controller for each new connector. It skips controllers in use by other displays or reserved for non-desktop devices such as headsets. If the driver cannot activate a requested output, Aster rejects the layout before publishing the new mirror assignments and attempts to restore the prior configuration.

[Displays](displays.md) applies a monitor's mode and picture together. The [capability probe](../compositor/src/kms_picture.rs) checks the current connector and renderer. HDR10 depends on PQ and type 1 metadata in the display information, BT.2020 RGB, atomic connector properties, a 10-bit output format and a renderable floating-point scene. Where the connector reports a bit-depth limit, the active limit must allow at least 10 bits per channel. The compositor tests the requested metadata before staging the [connector signal](../compositor/src/atomic_picture.rs) with the converted frame. Safe mode and nested sessions omit these picture controls.

The [Wayland color manager](../compositor/src/color_management.rs) accepts supported parametric image descriptions. Tagged HDR content uses an extended intermediate on HDR outputs and a highlight roll-off on SDR outputs. Aster applies the monitor profile, software dimming and optional dithering when rendering the final frame. Imported RGB monitor profiles use a matrix and sampled tone curves. The file stays in the Settings process. This path does not implement arbitrary ICC lookup tables or accept ICC files from Wayland surfaces.

[Fullscreen tearing](../compositor/src/tearing.rs) requires a committed asynchronous hint, an eligible fullscreen surface and explicit permission for that display. Forced Adaptive Sync takes priority. A driver that rejects the asynchronous flip can fall back to a synchronized flip. The X11 scaling choice is common to all displays because they share one Xwayland server.

The [preview helper](../src/displays/guard.rs) owns the 15-second decision and handles cancellation, parent disconnect and hotplug. With the matching [Aster output extension](../compositor/src/output_protocol.rs), the compositor defers saving the trial. Only the owner can keep it against the current display serial. If the helper disappears, the compositor reloads the previous settings. A display change during a preview also invalidates the trial. A protocol test alone never publishes or saves a layout.

Some drivers report a change when HDR switches on or off. During a preview, Aster [checks the connected displays](../compositor/src/connector_change.rs) before reloading the saved layout. A repeated notification for the same healthy displays leaves the confirmation timer running. A different monitor, changed modes or routing, a bad link or an unreadable connector still triggers the usual recovery path.

## Window placement and recovery

The [project window protocol](../compositor/src/aster-project-windows-v1.xml) lets Aster’s shell assign an open window to a workspace or share it across projects. [Assignments](../compositor/src/project_windows.rs) live for the session. Dialogs follow their parent, and linked or tabbed windows move together. The compositor tracks which windows it hid so that switching projects or restarting the shell leaves manually minimized windows alone. Disconnecting an output moves its windows to an available screen and preserves assignments.

[Window management](windows.md) sends small, bounded requests over a private Unix datagram socket. The compositor checks the sending user and running desktop executable. A one-time window selection includes a surface number so closing one instance cannot move another. Saved layouts use portable app and output identifiers instead. This interface has no arbitrary command or network endpoint.

[Mouse preferences](devices.md#mouse) use the same authenticated endpoint. Only the direct KMS backend accepts them. Speed, acceleration, handedness and natural scrolling use libinput. The compositor applies wheel scaling and optional per-device cursor smoothing. At 0% smoothing it skips the filter entirely. Idle devices generate no timer events. The settings file is `mouse.json` in the active Aster profile.

The nested backend starts each new or resized surface with a full repaint. It reuses buffer age only after a successful submission at matching dimensions. A display-manager login checks for a live listener before starting, leaving stale socket recovery to the Wayland library. At logout the supervisor checks for other graphical logins before releasing the graphical target and clearing the display activation environment.

After logout, a background helper can keep the previous desktop listed in `loginctl`. The [session check](../scripts/session-environment) allows a previous Wayland or X11 login only when logind reports both `State=closing` and `Active=no`. Switching to another virtual terminal still leaves a live desktop protected. Aster leaves the previous session’s processes and sockets alone.

If a new login exits immediately, check `journalctl -b -t aster-session` from an available desktop. Use `-b -1` for the preceding boot if the journal was retained. Compare the refusal with `loginctl list-sessions` and `loginctl show-session ID -p Type -p State -p Active`, replacing `ID` with the session number. Save your work and sign out of any other live graphical session normally.

If the log says `Aster cannot watch compositor settings`, Aster still reads the saved configuration at startup. Changes that rely on the file watcher may take effect only after a restart. Linux limits [inotify instances per user](https://man7.org/linux/man-pages/man2/inotify_init.2.html), so several development tools and test desktops can share the same limit. Close unused sessions, save your work and restart Aster to try live updates again.

## Source and notices

The compositor remains GPL-3.0-only. The [upstream license](../compositor/licenses/LICENSE), [dependency notices](../compositor/licenses/LICENSE.dependencies) and [vendored package list](../compositor/licenses/cargo-vendor.txt) travel with the source. When distributing the binary, provide its matching source, patches, modules, vendor files and build instructions together. The reference to upstream and the hash manifest alone cannot rebuild a withdrawn package.
