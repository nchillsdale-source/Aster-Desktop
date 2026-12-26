# Aster Desktop 1.0 Alpha 2 on Fedora 45

**For a preview inside Plasma**, follow the [source build guide](development.md) and use `./run` for one window or `./run --nested` for a desktop with its own compositor. Both leave the login screen unchanged.

**For a separate Wayland login**, the optional `aster-desktop` RPM installs the shell, Lumen and [Aster’s compositor](compositor.md) together. This alpha targets **Fedora 45 on x86-64**. Try it in a disposable VM with a virtual graphics card, a Wayland-capable display manager and a working alternative desktop. Keep a snapshot for recovery.

## Release files

The [GitHub releases](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2) page groups the Alpha 2 files. The desktop ZIP contains the Aster source, executable scripts, offline gallery, documentation and artwork. The shell and compositor have separate source supplements for offline builds.

| File | Contents |
| --- | --- |
| `Aster-Desktop-1.0-Alpha-2.zip` | Reviewed source tree. Extract it and open `Preview.html` or start with the [source build](development.md). |
| `Aster-Desktop-1.0.0-alpha.2-shell-sources.tar.gz` | Original locked Rust crate archives, vendored source, licenses and an offline shell build procedure. Extract beside the desktop tree and follow its `README.md`. |
| `Aster-Compositor-Source-1.0-Alpha-2.zip` | Aster’s patch, compositor modules, Fedora source and development RPMs, build recipe and notices. For a combined offline build, copy its `build/compositor-inputs/` into the matching checkout and run `scripts/build-compositor --offline`. |
| `THIRD-PARTY-NOTICES.txt` and `Aster-Compositor-NOTICES.txt` | Shell and compositor attribution and license texts, also available in the source supplements. |
| `Aster-Desktop-1.0-Alpha-2.fc45.x86_64.rpm` | Unsigned Fedora 45 session build for testing. Includes the shell, file browser and compositor. |
| `Aster-Desktop-1.0-Alpha-2.mp4` and `Aster-Desktop-1.0-Alpha-2.vtt` | Full desktop tour and matching text track. See [chapters and screenshots](preview.md). |
| `SHA256SUMS` | Digests for the attached files. In a folder containing all the attachments, run `sha256sum --check SHA256SUMS`. |

Digests help detect damaged downloads. Verify the origin separately. This Alpha ships without a signing key. If your machine requires signed RPMs, keep that policy and follow the [local signing guide](updates.md#sign-a-local-build) on a build you trust.

## Build and inspect the package

Start with a trusted source tree. Install the [shell prerequisites](development.md) and [compositor prerequisites](compositor.md#build-for-fedora-45). The packaging step also needs Fedora’s RPM build tools and file comparison utilities.

```sh
sudo dnf install rpm-build redhat-rpm-config binutils tar cpio diffutils findutils
```

Run these commands from the project root **as your regular user**. Use a fresh output directory for each build. If you already have the complete verified input cache, you can use `scripts/build-compositor --offline` in place of the compositor command.

```sh
scripts/doctor --dev
scripts/build
scripts/build-compositor
scripts/package-session build/session-rpms
```

The release download uses the short name `Aster-Desktop-1.0-Alpha-2.fc45.x86_64.rpm` so the [GitHub asset name](https://docs.github.com/en/rest/releases/assets#upload-a-release-asset) stays consistent with its checksum. The filename produced by a local build is `aster-desktop-1.0.0~alpha.2-1.fc45.x86_64.rpm`. The shell reports `1.0.0-alpha.2`. RPM’s [version ordering](https://rpm.org/docs/latest/man/rpm-version.7) uses `~` to place this prerelease before `1.0.0`.

Review the files and required dependencies. The final [RPM query](https://rpm.org/docs/latest/man/rpm.8) should print nothing.

```sh
package=build/session-rpms/aster-desktop-1.0.0~alpha.2-1.fc45.x86_64.rpm
rpm -qpl "$package"
rpm -qpR "$package"
rpm -qp --scripts --triggers --filetriggers "$package"
```

**This local build is unsigned.** The digest check detects corruption. It cannot establish the identity of the builder. For a first trial, prefer a package you built yourself from reviewed source. For a signed release from another maintainer, follow [verification, installation and rollback](updates.md) and confirm the signer’s fingerprint separately. Settings rejects unsigned packages.

### What packaging checks

[`scripts/package-session`](../scripts/package-session) stages `dist/aster-desktop` and `dist/aster-comp` without starting either program. An optional second argument selects an alternate shell binary. To inspect only the unpacked files, run `scripts/stage-session build/login-tree` with a new or empty directory.

The helper checks the executable architecture, shell version and session markers, then runs [rpmbuild](https://rpm.org/docs/latest/man/rpmbuild.1) in a temporary directory. It verifies the RPM identity, release, digests, owners and modes. It rejects scriptlets, package and file triggers, and declarations that would obsolete another package. It compares the extracted files with the staging tree before publishing the RPM and refuses to replace an existing build.

## Review the installation

Building the package installs nothing. The [package specification](../packaging/aster-desktop.spec) supplies the session’s dependencies, including GTK Layer Shell, systemd, D-Bus, swayidle and swaylock. The login runs `aster-comp`. A full COSMIC desktop is unnecessary. Screen sharing and screenshots can use the optional COSMIC portal backend. Review the recommended packages for graphics drivers, authentication prompts, portals, multimedia and removable storage.

Optional tools include `curl` for local Ollama requests and `kf6-kio-core` for the `ktrash6` restore helper. Run `/usr/libexec/aster-desktop/scripts/doctor --session` after installation to check which features are available.

| Location under `/usr` | Purpose |
| --- | --- |
| `bin/aster-comp` | Aster’s Wayland compositor |
| `share/wayland-sessions/aster.desktop` | Normal login choice |
| `share/wayland-sessions/aster-safe.desktop` | Temporary recovery login |
| `libexec/aster-desktop/` | Shell, Lumen, local MCP launcher, session helpers, package verifier and artwork |
| `lib/systemd/user/aster-*` | Session target, idle watcher, lock service and optional authentication agent |
| `share/applications/` and `share/icons/hicolor/` | Shell and Lumen entries, icons and Aster’s default folder handler |
| `share/xdg-desktop-portal/aster-portals.conf` | [Portal selection](https://flatpak.github.io/xdg-desktop-portal/docs/portals.conf.html) for Aster |
| `share/licenses/aster-desktop/` | Desktop and compositor licenses and dependency notices |

### Session file guide

In [`packaging/session`](../packaging/session/), [`aster.desktop`](../packaging/session/aster.desktop) and [`aster-safe.desktop`](../packaging/session/aster-safe.desktop) register the two logins. [`aster-session.target`](../packaging/session/aster-session.target) ties the [idle watcher](../packaging/session/aster-idle.service), [lock helper](../packaging/session/aster-lock.service) and [authorization agent](../packaging/session/aster-authentication.service) to the session’s lifetime.

The [Aster](../packaging/session/io.asterdesktop.Shell.desktop) and [Lumen](../packaging/session/io.asterdesktop.Lumen.desktop) application entries identify each program. The [folder association](../packaging/session/aster-mimeapps.list) selects Lumen in Aster and the [portal file](../packaging/session/aster-portals.conf) selects backends for desktop requests.

### Try the package in a test machine

These steps also apply when adding Aster alongside Fedora KDE Plasma. Leave your existing display manager and Plasma packages installed. Aster adds its own Wayland session files. The same Unix account shares your files, Recycle Bin, app defaults and some device settings across desktops. Use a separate account for stronger separation. A VM remains the safest first test.

Copy the reviewed RPM and `SHA256SUMS` to an empty directory. Compare the RPM digest with the one on the release page. From that directory, use [DNF](https://dnf5.readthedocs.io/en/latest/commands/install.8.html) to review the proposed transaction before accepting it. If your machine requires signed packages, use the [signing workflow](updates.md#sign-a-local-build) and keep that policy enabled.

```sh
sha256sum --check --ignore-missing SHA256SUMS
rpm -qp --scripts --triggers --filetriggers ./Aster-Desktop-1.0-Alpha-2.fc45.x86_64.rpm
dnf5 --repo=fedora --repo=updates --assumeno install --no-allow-downgrade \
  ./Aster-Desktop-1.0-Alpha-2.fc45.x86_64.rpm
```

Expect an **OK** line for the RPM and no scriptlets. The DNF preview should stop without installing. Check every proposed package. If you trust this unsigned build and the transaction only adds the expected packages, run the installation separately and review it again before confirming.

```sh
sudo dnf5 --repo=fedora --repo=updates --setopt=defaultyes=False install --no-allow-downgrade \
  ./Aster-Desktop-1.0-Alpha-2.fc45.x86_64.rpm
```

For your own build, substitute the local filename `./aster-desktop-1.0.0~alpha.2-1.fc45.x86_64.rpm`. Stop if verification fails or DNF proposes removing or replacing any part of your existing desktop. Do not disable a system signature requirement.

Installation adds two login choices. The display manager selects the session. The package does not change the default desktop, start the compositor or install an AI model.

### Optional devices and older applications

Choose the components your system needs. Avoid starting two password or pairing agents for the same device.

| Feature | Fedora packages |
| --- | --- |
| Wi-Fi and wireless credentials | `NetworkManager-wifi` and [`network-manager-applet`](https://packages.fedoraproject.org/pkgs/network-manager-applet/network-manager-applet/) |
| Bluetooth pairing | `bluez` and [`blueman`](https://github.com/blueman-project/blueman/blob/main/blueman/plugins/applet/AuthAgent.py) |
| Older X11 applications | `xorg-x11-server-Xwayland` and optionally `xrdb` |

The Aster login starts [desktop autostart entries through systemd](https://www.freedesktop.org/software/systemd/man/latest/systemd-xdg-autostart-generator.html). [Desktop filters](https://specifications.freedesktop.org/autostart/latest/) and personal overrides still apply. If a credentials dialog is missing, check that the relevant service and graphical agent are running. Enter credentials only in an expected system prompt. See [device controls](devices.md).

## Check the installed system

Run this as your regular user before leaving the working desktop.

```sh
/usr/libexec/aster-desktop/scripts/doctor --session
```

The checkout’s `scripts/doctor --session` checks the same installed paths. Missing login files are expected before installation. **NEED** marks a required item. **NOTE** highlights optional features or checks still to perform. Exit codes are `0` for required files and a DRM card present, `1` for unmet requirements and `2` for an invalid command.

The diagnostic reads file metadata, including ownership and writable parent directories, and inspects direct compositor dependencies if `readelf` is available. It never opens a display or DRM device, contacts a service or tests a password. Seat access, greeter configuration, PAM authentication and GPU acceleration need a live test.

## First login and recovery

Save your work, close any nested preview and sign out completely. Locking or switching users leaves Plasma running. At the login screen, use the session selector to choose **Aster**, then sign in. To get back, press **Ctrl+Alt+Delete → Sign Out** and choose **Plasma** before signing in again. Some greeters remember the last selection. The supervisor requires an active local Wayland seat, a per-user bus and [one graphical session per account](https://systemd.io/DESKTOP_ENVIRONMENTS/). It refuses to start inside Plasma.

1. Open **Aster Settings → Desktop → Desktop Effects** to check **Window Renderer** for the compositor. Use **Devices → Graphics → Check Graphics Support** to inspect the separate wallpaper renderer. A virtual GPU can give different results from a physical one.
2. Test **Super+L** and password unlock in a disposable session before relying on the lock. **Ctrl+Alt+Delete** opens the session menu. Aster waits for [swaylock’s readiness signal](https://github.com/swaywm/swaylock/blob/master/swaylock.1.scd) before requesting suspend.
3. In **System → Lock & Sleep**, try **1 minute**, then restore your preferred delay. **Never** disables the idle timer while retaining the logind lock and sleep hooks. Aster checks the watcher’s timer and [sleep delay inhibitor](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html). If the check fails after a change, Aster attempts to restore the previous timer. Lock manually or sign out if the warning persists.
4. For trusted X11 applications, install the optional XWayland package, enable **Apps & Tools → App Compatibility → Enable XWayland**, then sign out and back in. XWayland starts disabled. If startup fails, Aster can continue with native Wayland apps.

### Recover a session

- **A setting prevents startup.** Choose **Aster (Safe Mode)** at the greeter. It uses a temporary profile, a still background and native Wayland apps. To request a single recovery session in advance, use **Aster Settings → System → Updates & Recovery → Use Safe Mode Once**. Changes to that temporary profile are discarded at sign-out. Ordinary edits to your files still persist.
- **The shell crashes.** The supervisor preserves the compositor and applications through up to two shell retries. The final attempt uses Cairo and a still wallpaper. If the compositor fails or both retries fail, choose your previous desktop at the greeter.
- **A package update fails.** Use your [previous signed package](updates.md#return-to-the-previous-release) or restore the VM snapshot. Package rollback cannot restore project files or preferences.

To remove Aster, sign out and use the alternative desktop. Review the [DNF removal transaction](https://dnf5.readthedocs.io/en/latest/commands/remove.8.html) before confirming. Personal profiles stay in place.

```sh
sudo dnf5 remove --no-autoremove aster-desktop
```
