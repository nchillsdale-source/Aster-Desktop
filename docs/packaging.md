# Aster Desktop 1.0 Beta 1 RC 1 on Fedora 45

[Release notes](releases.md#beta-1-rc-1) · [Upgrade from an alpha](updates.md#upgrading-an-unsigned-alpha) · [Verify the candidate](updates.md#verify-the-beta-1-candidate) · [Recovery](#recover-a-session)

**For a preview inside Plasma**, follow the [source build guide](development.md) and use `./run` for one window or `./run --nested` for a desktop with its own compositor. Both leave the login screen unchanged.

**For a separate Wayland login**, the optional `aster-desktop` RPM installs the shell, Lumen, [Aster’s compositor](compositor.md) and the [lock helper](lock-screen.md#what-runs-during-lock) together. This prerelease targets **Fedora 45 on x86-64**. Try it in a disposable VM with a virtual graphics card, a Wayland-capable display manager and a working alternative desktop. Keep a snapshot for recovery.

## Release files

Open the [Beta 1 RC 1 release](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-beta.1.rc.1) and expand **Assets**. Keep the original names in a fresh private folder. Use `Aster-Desktop-1.0-Beta-1-RC1.zip` wherever these steps call for the desktop ZIP. GitHub’s automatic **Source code** archives are outside the signed list.

Start with `aster.asc`, `SHA256SUMS` and `SHA256SUMS.asc`. Confirm the [primary fingerprint](updates.md#verify-the-beta-1-candidate) independently. Choose the additional files for your task.

- **Explore without installing.** Get the desktop ZIP for the full gallery. Add either standalone HTML tour or the carousel video if you want to open them separately. Use `preview_only=yes` for the [signed list check](updates.md#verify-the-beta-1-candidate).
- **Install a new login.** Get the RPM and desktop ZIP. The ZIP includes the verification helper.
- **Upgrade.** Get the RPM. Include the desktop ZIP if `/usr/libexec/aster-desktop/scripts/update-session` is missing or you cannot verify its origin.
- **Rebuild offline.** Get the desktop ZIP and all three source supplements. Install the Fedora build prerequisites before going offline.

| File | Contents |
| --- | --- |
| `Aster-Desktop-1.0-Beta-1-RC1.zip` | Reviewed source tree. Extract it and open `Preview.html` or start with the [source build](development.md). |
| `Aster-Desktop-1.0.0-beta.1.rc.1-shell-sources.tar.gz` | Original locked Rust crate archives, vendored source, licenses and an offline shell build procedure. Extract beside the desktop tree and follow its `README.md`. |
| `Aster-Compositor-Source-1.0-Beta-1-RC1.zip` | Aster’s patch, compositor modules, Fedora source and development RPMs, build recipe and notices. For a combined offline build, copy its `build/compositor-inputs/` into the matching checkout and run `scripts/build-compositor --offline`. |
| `Aster-Locker-Source-1.0-Beta-1-RC1.tar.gz` | [Lock helper](../locker/README.md) source, patch, tests, licenses, verified header RPMs and build script. |
| `THIRD-PARTY-NOTICES.txt` and `Aster-Compositor-NOTICES.txt` | Shell and compositor attribution and license texts, also available in the source supplements. |
| `Aster-Desktop-1.0-Beta-1-RC1.fc45.x86_64.rpm` | Signed Fedora 45 session candidate. Includes the shell, file browser, compositor and lock helper. |
| `aster.asc` | Aster’s prerelease public certificate. |
| `Release-Notes.md` | Candidate changes, verification instructions and first-login checklist. |
| `SHA256SUMS` and `SHA256SUMS.asc` | Checksums and their OpenPGP signature. |
| `Aster-preview.html` and `Lumen.html` | Standalone screenshot tours for the desktop and file manager. |
| `Aster-Live-Carousel.mp4` and `Aster-Live-Carousel.vtt` | Six-second silent window-switching demonstration and timed text descriptions. |

**About the desktop ZIP.** It preserves the tested source and documentation from before publication. Some bundled pages still call this a local build or refer to the earlier, unsigned [Alpha 5](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.5). For this candidate use the Beta 1 RC 1 filenames above and the [signature checks](updates.md#verify-the-beta-1-candidate) before installing or using build inputs.

## Build and inspect the package

Use the same checkout for the shell, compositor and locker. This candidate uses `aster-comp 1.12.0-aster.6` and the bundled lock helper `1.8.6 Aster.2`. Refresh the [offline compositor cache](compositor.md#offline-and-repeat-builds) before disconnecting. The [locker sources](../locker/README.md) include the Aster authentication policy patch. Rebuild all three components together.

Start with a trusted source tree. Install the [shell prerequisites](development.md), [compositor prerequisites](compositor.md#build-for-fedora-45) and [lock helper prerequisites](../locker/README.md). The packaging step also needs Fedora’s RPM build tools and file comparison utilities.

```sh
sudo dnf install rpm-build redhat-rpm-config binutils tar cpio diffutils findutils wayland-devel libxkbcommon-devel patch curl
```

Run these commands from the project root **as your regular user**. Use a fresh output directory for each build. If you already have the complete verified input cache, you can use `scripts/build-compositor --offline` in place of the compositor command.

```sh
scripts/doctor --dev
scripts/build
scripts/build-compositor
scripts/build-locker
scripts/package-session build/session-rpms
```

To build the [lock helper](../locker/README.md) offline, extract `Aster-Locker-Source-1.0-Beta-1-RC1.tar.gz` into an empty directory. Copy its `build/locker-inputs/` directory into the matching checkout under `build/`. Use `scripts/build-locker --offline` in place of the normal locker build. To prepare your own supplement, run `scripts/build-locker --fetch-only` and `scripts/build-locker --archive`.

The signed candidate uses the portable filename `Aster-Desktop-1.0-Beta-1-RC1.fc45.x86_64.rpm`. A local build produces `aster-desktop-1.0.0~beta.1~rc.1-5.fc45.x86_64.rpm`. The shell reports `1.0.0-beta.1.rc.1`. The two tildes in the [RPM version](https://rpm.org/docs/latest/man/rpm-version.7) order this build after the alphas and before Beta 1.

Review the files and required dependencies. The final [RPM query](https://rpm.org/docs/latest/man/rpm.8) should print nothing.

```sh
package=build/session-rpms/aster-desktop-1.0.0~beta.1~rc.1-5.fc45.x86_64.rpm
rpm -qpl "$package"
rpm -qpR "$package"
rpm -qp --scripts --triggers --filetriggers "$package"
```

**An RPM you build yourself starts unsigned.** The digest check detects corruption. It cannot establish the identity of the builder. Settings rejects unsigned packages. To test your own build, follow the [local signing procedure](updates.md#sign-a-local-build). For the signed prerelease, follow [verification, installation and rollback](updates.md) and confirm the signer’s fingerprint separately.

### What packaging checks

[`scripts/package-session`](../scripts/package-session) stages `dist/aster-desktop`, `dist/aster-comp` and `dist/aster-swaylock` without starting them. An optional second argument selects an alternate shell binary. To inspect only the unpacked files, run `scripts/stage-session build/login-tree` with a new or empty directory.

The helper checks the executable architecture, shell version and session markers, then runs [rpmbuild](https://rpm.org/docs/latest/man/rpmbuild.1) in a temporary directory. It verifies the RPM identity, release, digests, owners and modes. It rejects scriptlets, package and file triggers, and declarations that would obsolete another package. It compares the extracted files with the staging tree before publishing the RPM and refuses to replace an existing build.

## Review the installation

Building the package installs nothing. The [package specification](../packaging/aster-desktop.spec) supplies the session’s dependencies, including GTK Layer Shell, systemd, D-Bus, swayidle and swaylock. The login runs `aster-comp`. A full COSMIC desktop is unnecessary. Screen sharing and screenshots can use the optional COSMIC portal backend. Review the recommended packages for graphics drivers, authentication prompts, portals, multimedia and removable storage.

[Lumen File Tools](lumen.md#file-tools) uses `python3` and `bubblewrap` for archive reading. Network folders use `kio-fuse` with `kio-extras` or a GVfs mount exposed through `gvfs-fuse`. Install the backend for the desired protocol, such as `gvfs-smb` for SMB on GVfs.

The [video recorder](studio-recording.md) needs `/usr/bin/ffmpeg` with VP8 encoding support. For sound, use an FFmpeg build with Opus, `pipewire-utils` for `pw-record` and `wireplumber` for `wpctl`. Hardware encoders require a compatible driver and FFmpeg build. [Trimming and GIF export](studio-clips.md) also use `ffprobe` and `bubblewrap`.

[Offline text recognition](studio-images.md#defaults-and-availability) uses `bubblewrap`, `python3`, `tesseract-libs` and the installed language packs `tesseract-langpack-eng` or `tesseract-langpack-spa`. The [App Mixer](devices.md#app-mixer) needs `pactl` from `pulseaudio-utils` and a compatible sound server.

Optional tools include `curl` for local Ollama requests and `kf6-kio-core` for the `ktrash6` restore helper. Run `/usr/libexec/aster-desktop/scripts/doctor --session` after installation to check which features are available.

| Location under `/usr` | Purpose |
| --- | --- |
| `bin/aster-comp` | Aster’s Wayland compositor |
| `share/wayland-sessions/aster.desktop` | Normal login choice |
| `share/wayland-sessions/aster-safe.desktop` | Temporary recovery login |
| `libexec/aster-desktop/` | Shell, Lumen, local MCP launcher, session helpers, package verifier and artwork |
| `libexec/aster-desktop/assets/aster-prerelease.asc` | Public certificate for optional beta verification in Settings. The system trust store stays unchanged. |
| `libexec/aster-desktop/dist/aster-swaylock` | [Aster lock screen](lock-screen.md) with fingerprint prompts and Fedora swaylock fallback |
| `lib/systemd/user/aster-*` | Session target, idle watcher, lock service and optional authentication agent |
| `share/applications/` and `share/icons/hicolor/` | Shell and Lumen entries, icons and Aster’s default folder handler |
| `share/xdg-desktop-portal/aster-portals.conf` | [Portal selection](https://flatpak.github.io/xdg-desktop-portal/docs/portals.conf.html) for Aster |
| `share/licenses/aster-desktop/` | Desktop, compositor and lock helper licenses and dependency notices |

### Session file guide

In [`packaging/session`](../packaging/session/), [`aster.desktop`](../packaging/session/aster.desktop) and [`aster-safe.desktop`](../packaging/session/aster-safe.desktop) register the two logins. [`aster-session.target`](../packaging/session/aster-session.target) ties the [idle watcher](../packaging/session/aster-idle.service), [lock helper](../packaging/session/aster-lock.service) and [authorization agent](../packaging/session/aster-authentication.service) to the session’s lifetime.

The [Aster](../packaging/session/io.asterdesktop.Shell.desktop) and [Lumen](../packaging/session/io.asterdesktop.Lumen.desktop) application entries identify each program. The [folder association](../packaging/session/aster-mimeapps.list) selects Lumen in Aster and the [portal file](../packaging/session/aster-portals.conf) selects backends for desktop requests.

### Try the package in a test machine

These steps also apply when adding Aster alongside Fedora KDE Plasma. Leave your existing display manager and Plasma packages installed. Aster adds its own Wayland session files. The same Unix account shares your files, Recycle Bin, app defaults and some device settings across desktops. Use a separate account for stronger separation. A VM remains the safest first test.

**If Aster is already installed**, [back up your preferences](backups.md), save your work and sign out of Aster. Run the following steps from another desktop. A newer build of the same package appears as an upgrade. Retain the previous RPM for recovery.

**For your own build**, the [signing procedure](updates.md#sign-a-local-build) creates the native-named RPM and `aster.asc`. Keep them separate from the candidate. Set `tool` to the absolute path of the reviewed checkout’s `scripts/update-session`, `key` and `package` to the absolute paths of those two output files, and `fingerprint` to your own trusted primary fingerprint without spaces. Run `"$tool" verify "$fingerprint" "$key" "$package"`, review the result and continue with step 2. Never disable a system signature requirement.

**For the signed candidate**, follow all three steps.

1. Check the full primary fingerprint against your independent record. [Verify the candidate file list](updates.md#verify-the-beta-1-candidate), then [verify the RPM in the same terminal](updates.md#verify-from-a-terminal). Review the package name, architecture and version. Keep the terminal open for the next step.
2. [Preview and apply](updates.md#preview-and-apply) with `action=install` for a first installation or `action=upgrade` for a newer release. The helper checks dependencies and consults only the specified public key. If dependencies are missing, use Fedora’s repositories to install those dependencies separately and repeat the preview.
3. Check the version and run the [session diagnostics](#check-the-installed-system) before signing out of your other desktop. Expect `aster-desktop-1.0.0~beta.1~rc.1-5.fc45.x86_64`.

Installation adds two login choices. The display manager selects the session. The package does not change the default desktop, start the compositor or install an AI model.

### Optional devices and older applications

Choose the components your system needs. Avoid starting two password or pairing agents for the same device.

| Feature | Fedora packages |
| --- | --- |
| Wi-Fi and wireless credentials | `NetworkManager-wifi` and [`network-manager-applet`](https://packages.fedoraproject.org/pkgs/network-manager-applet/network-manager-applet/) |
| Bluetooth pairing | `bluez` and [`blueman`](https://github.com/blueman-project/blueman/blob/main/blueman/plugins/applet/AuthAgent.py) |
| Older X11 applications | `xorg-x11-server-Xwayland` and optionally `xrdb` |
| Screen sharing for X11 clients | Optional `xwaylandvideobridge` with XWayland, PipeWire and a ScreenCast portal |

The Aster login uses [Startup Manager](startup.md) for personal apps. It requests automatic locking, authentication and only three optional [systemd-generated desktop helpers](https://www.freedesktop.org/software/systemd/man/latest/systemd-xdg-autostart-generator.html) for NetworkManager, Blueman and XWayland video sharing. It leaves the general XDG autostart target to other desktops. [Desktop filters](https://specifications.freedesktop.org/autostart/latest/) and personal overrides still apply. If a credentials dialog is missing, check that the relevant service and graphical agent are running. Enter credentials only in an expected system prompt. See [device controls](devices.md).

## Check the installed system

Run this as your regular user before leaving the working desktop.

```sh
/usr/libexec/aster-desktop/scripts/doctor --session
```

The checkout’s `scripts/doctor --session` checks the same installed paths. Missing login files are expected before installation. **NEED** marks a required item. **NOTE** highlights optional features or checks still to perform. Exit codes are `0` for required files and a DRM card present, `1` for unmet requirements and `2` for an invalid command.

The diagnostic reads file metadata, including ownership and writable parent directories, and inspects direct compositor dependencies if `readelf` is available. It never opens a display or DRM device, contacts a service or tests a password. Seat access, greeter configuration, PAM authentication and GPU acceleration need a live test.

## First login and recovery

Save your work, close any nested preview and sign out completely. Locking or switching users leaves Plasma running. At the login screen, use the session selector to choose **Aster**, then sign in. To get back, press **Ctrl+Alt+Delete → Sign Out** and choose **Plasma** before signing in again. Some greeters remember the last selection. The supervisor requires an active local Wayland seat, a per-user bus and [one graphical session per account](https://systemd.io/DESKTOP_ENVIRONMENTS/). It refuses to start inside Plasma.

1. Open **Aster Settings → Desktop → Effects** to check **Window Renderer** for the compositor. Use **Devices → Graphics → Check Graphics Support** to inspect the separate wallpaper renderer. A virtual GPU can give different results from a physical one.
2. Test **Super+L** and password unlock in a disposable session before relying on the lock. **Ctrl+Alt+Delete** opens the session menu. Aster waits for [swaylock’s readiness signal](https://github.com/swaywm/swaylock/blob/master/swaylock.1.scd) before requesting suspend.
3. In **System → Lock & Sleep**, try **1 minute**, then restore your preferred delay. **Never** disables the idle timer while retaining the logind lock and sleep hooks. Aster checks the watcher’s timer and [sleep delay inhibitor](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html). If the check fails after a change, Aster attempts to restore the previous timer. Lock manually or sign out if the warning persists.
4. For trusted X11 applications, install the optional XWayland package, enable **Apps & Tools → Compatibility → Enable XWayland**, then sign out and back in. XWayland starts disabled. If startup fails, Aster can continue with native Wayland apps.
5. If you upgraded, review [Startup Manager](startup.md#scope-and-storage). Aster now launches your selected apps and its session helpers separately from shared desktop autostart entries.
6. In **Devices → Displays**, check the selected mode on each screen before trying [fractional scaling](displays.md#change-the-layout), [color profiles](displays.md#color-and-brightness) or [HDR10](displays.md#calibrate-hdr). A virtual monitor may lack these controls.

### Recover a session

- **A setting prevents startup.** Choose **Aster (Safe Mode)** at the greeter. It uses a temporary profile, a still background and native Wayland apps. To request a single recovery session in advance, use **Aster Settings → System → Updates → Use Safe Mode Once**. Changes to that temporary profile are discarded at sign-out. Ordinary edits to your files still persist.
- **The shell crashes.** The supervisor preserves the compositor and applications through up to two shell retries. The final attempt uses Cairo and a still wallpaper. If the compositor fails or both retries fail, choose your previous desktop at the greeter.
- **A package update fails.** Use your [previous signed package](updates.md#return-to-the-previous-release), follow the [unsigned alpha recovery steps](updates.md#returning-to-an-unsigned-alpha) for unsigned test builds or restore the VM snapshot. Package rollback cannot restore project files or preferences.

To remove Aster, sign out and use the alternative desktop. Review the [DNF removal transaction](https://dnf5.readthedocs.io/en/latest/commands/remove.8.html) before confirming. Personal profiles stay in place.

```sh
sudo dnf5 remove --no-autoremove aster-desktop
```
