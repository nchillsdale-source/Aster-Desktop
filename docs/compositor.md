# Aster compositor

Aster Desktop 1.0 Alpha has a separate Wayland compositor, `aster-comp`. The shell and compositor are independent processes. The plain `./run` preview uses your current Wayland desktop. The private `./run --nested` desktop and the optional **Aster** login use the Aster compositor. Neither requires a full COSMIC desktop installation.

Aster builds on [System76's cosmic-comp](https://github.com/pop-os/cosmic-comp) and Smithay. This release tracks [upstream revision 0681eaf](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/backend/winit.rs) using the [Fedora 45 cosmic-comp package](https://packages.fedoraproject.org/pkgs/cosmic-comp/cosmic-comp/fedora-45-updates.html) as its source. The downstream version **1.12.0-aster.1** identifies the compositor separately from the desktop.

## Build for Fedora 45

This build targets x86-64. Use an ordinary account with about 4 GiB of free disk space on an executable filesystem. It needs unprivileged user namespaces for Bubblewrap, the Fedora 45 RPM signing keys already trusted by RPM and a working Fedora toolchain. The tested compiler was Fedora Rust 1.100.1.

On an existing development machine, skip any packages you already have. Review the proposed DNF transaction before confirming it.

```sh
sudo dnf install rust cargo gcc binutils pkgconf-pkg-config bubblewrap patch \
    rpm cpio tar gzip coreutils util-linux-core dnf5 \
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
aster-comp 1.12.0-aster.1 (cosmic-comp 0681eaf68324d2afd8cac175d1e10a22b7d34cdf)
```

On a machine with limited memory, run `ASTER_COMP_JOBS=2 scripts/build-compositor`. The default is the available CPU count up to six parallel jobs. The helper discards its compiler output directory after every build, leaving the verified input cache and the release binary.

To run Aster inside Plasma, also follow the [shell build instructions](development.md) and provide GTK Layer Shell. Start the nested session from an existing Wayland terminal.

```sh
scripts/doctor --nested
./run --nested
```

The outer window is called **Aster Desktop**. Closing it ends the nested session and its apps. A physical login takes a separate [packaging and installation step](packaging.md).

## Offline and repeat builds

The cache is a flat directory named `build/compositor-inputs/`. It contains exactly the inputs listed in [inputs.sha256](../compositor/inputs.sha256) for a fresh download. Extra files are ignored. The cache totals about 89 MiB.

1. On a connected Fedora 45 system, run `scripts/build-compositor --fetch-only` in the source tree.
2. Keep the entire `compositor/` directory, `scripts/build-compositor` and `build/compositor-inputs/` together. Preserve the script's executable bit. The separate `Aster-Compositor-Source-1.0-Alpha.zip` bundle includes the cache. A normal checkout and GitHub's generated repository archives omit it.
3. Run `scripts/build-compositor --offline` on a compatible machine with the build prerequisites installed. This rebuilds only the compositor. The Aster shell has its own Cargo dependencies.
4. Check `dist/aster-comp --version` and record `sha256sum dist/aster-comp` with the toolchain versions when comparing releases.

The [build helper](../scripts/build-compositor) uses [DNF5 download](https://dnf5.readthedocs.io/en/stable/commands/download.8.html) only for absent RPMs. If a Fedora mirror no longer supplies an exact version, restore the matching cache from the separate compositor source bundle. The [Fedora updates archive](https://packages.fedoraproject.org/pkgs/fedora-repos/fedora-repos-archive/) can also help recover a previous development RPM. If a hash or signature fails, recover the package from a trusted source and confirm the Fedora keyring is current. Keep both checks enabled.

### What the build verifies

- The [manifest](../compositor/inputs.sha256) pins the SHA-256 of the Fedora source RPM `cosmic-comp-1.12.0-2.fc45.src.rpm` and ten x86-64 development packages. [RPM signature and digest verification](https://rpm.org/docs/6.0.x/man/rpmkeys.8) runs on private copies before extraction. RPM scriptlets never run.
- The source RPM contains the upstream sources, lockfile, [vendored Rust dependencies](https://doc.rust-lang.org/cargo/commands/cargo-vendor.html) and Cargo configuration. The helper applies [Aster's patch](../compositor/aster-comp.patch) with zero fuzz and adds the four modules below.
- [Bubblewrap](https://github.com/containers/bubblewrap) gives the compiler a private working tree, a temporary home, read-only system tools and development libraries, and no external network. [Cargo's frozen mode](https://doc.rust-lang.org/cargo/commands/cargo-build.html) prevents dependency updates. The build sets [SOURCE_DATE_EPOCH](https://reproducible-builds.org/docs/source-date-epoch/) to the upstream commit time so [embedded files](https://docs.rs/rust-embed-utils/latest/src/rust_embed_utils/lib.rs.html) use a stable timestamp on each extraction. Compiler, linker and system library versions still matter.
- A staged executable must report the expected version and revision before an atomic rename replaces an earlier build.

The default `tests/compositor-build.sh` runs offline failure checks in a disposable tree. After fetching the cache, `tests/compositor-build.sh --full` also builds and checks an isolated copy of the compositor.

## What Aster changes

| Source | Responsibility |
| --- | --- |
| [Downstream patch](../compositor/aster-comp.patch) | Builds a separate executable, identifies the nested window to the host, integrates placement at map time, honors the snap preference during a drag and refreshes keyboard focus immediately after a focused layer closes. |
| [Session and socket](../compositor/src/aster.rs) | Reports the assigned Wayland and optional X11 display to the supervisor. Handles local window requests on the compositor event loop. |
| [Protocol types](../compositor/src/protocol.rs) | Shares bounded data structures for placement rules, window inventory and restore. Window titles and document paths stay out of saved layouts. |
| [Geometry](../compositor/src/geometry.rs) | Computes fractional tiles and enforces the client's width and height limits independently when placing and resizing windows. |
| [Window placement](../compositor/src/placement.rs) | Applies rules to ordinary floating windows. Matches an app, output and window order and scales saved rectangles to the usable display area. |

Aster keeps the upstream rendering, device and Wayland backends. The nested desktop is a Wayland client of the host. The display-manager login uses the direct KMS backend. GPU availability depends on the driver, device permissions and display path. The **Graphics** page can check the shell's active renderer.

For older X11 apps, install Fedora's optional [xorg-x11-server-Xwayland](https://packages.fedoraproject.org/pkgs/xorg-x11-server-Xwayland/xorg-x11-server-Xwayland/) package. Enable **Aster Settings → Apps & tools → App compatibility → Enable XWayland** and restart the nested desktop or sign out and back in. Only use it with trusted apps, as X11 clients share a server. Aster safe mode uses a temporary profile with XWayland disabled.

## Window placement and recovery

[Window management](windows.md) sends small, bounded requests over a private Unix datagram socket. The compositor checks the sending user and running desktop executable. A one-time window selection includes a surface number so closing one instance cannot move another. Saved layouts use portable app and output identifiers instead. This interface has no arbitrary command or network endpoint.

The nested backend starts each new or resized surface with a full repaint. It reuses buffer age only after a successful submission at matching dimensions. A display-manager login checks for a live listener before starting, leaving stale socket recovery to the Wayland library. At logout the supervisor checks for other graphical logins before releasing the graphical target and clearing the display activation environment.

## Source and notices

The compositor remains GPL-3.0-only. The [upstream license](../compositor/licenses/LICENSE), [dependency notices](../compositor/licenses/LICENSE.dependencies) and [vendored package list](../compositor/licenses/cargo-vendor.txt) travel with the source. When distributing the binary, provide its matching source, patches, modules, vendor files and build instructions together. The reference to upstream and the hash manifest alone cannot rebuild a withdrawn package.
