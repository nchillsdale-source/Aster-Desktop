# Local binary package assembled by scripts/package-session. Source0 is the
# exact tree produced by scripts/stage-session, never a checkout or profile.
Name:           aster-desktop
Version:        %{aster_version}
Release:        5%{?dist}
Summary:        Aster Wayland desktop session and Lumen file browser
License:        GPL-3.0-only AND MIT
Source0:        aster-session.tar
ExclusiveArch:  x86_64

# Keep automatic ELF and interpreter dependency generation. The launcher
# scripts, optional library loading and compositor use these other packages
# without references visible to the ELF dependency generator.
Requires:       bash, coreutils, grep, sed
Requires:       systemd, systemd-pam, dbus, dbus-common, dbus-tools, glib2 >= 2.66
Requires:       swayidle, swaylock, polkit, libseat
Requires:       rpm >= 6.1
Suggests:       xorg-x11-server-Xwayland, xrdb
Requires:       gtk3 >= 3.24
Requires:       gtk-layer-shell, libwayland-client
# VTE’s GTK 3 SONAME predates the terminal diagnostics text-range API.
Requires:       vte291 >= 0.72
Requires:       libepoxy, librsvg2, libglvnd-egl, hicolor-icon-theme
Recommends:     adwaita-icon-theme, google-noto-sans-mono-fonts, xfce-polkit
Recommends:     xdg-desktop-portal, xdg-desktop-portal-gtk, xdg-desktop-portal-cosmic
Recommends:     mesa-dri-drivers, mesa-libEGL, libglvnd-gles
Recommends:     pipewire, pipewire-pulseaudio, wireplumber, gvfs, bubblewrap
Suggests:       poppler-utils, ffmpeg-free, pulseaudio-utils, pipewire-utils
# On-device text recognition works with installed language data only.
Suggests:       tesseract-libs, tesseract-langpack-eng, tesseract-langpack-spa
# Lumen uses the standard library in a Bubblewrap reader for ZIP and TAR.
Recommends:     python3
# Only requested connections need these optional network bridges.
Suggests:       kio-fuse, kio-extras, gvfs-fuse, gvfs-smb
# Hardware-dependent helpers have their own desktop autostart, so let users
# opt in on machines that need them. Do not start duplicate agents in Plasma.
Suggests:       NetworkManager-wifi, network-manager-applet, bluez, blueman

# Do not strip an already-built executable again or rewrite the staged
# shebangs. The package helper compares every extracted file to its input.
%global debug_package %{nil}
%global _build_id_links none
%global source_date_epoch_from_changelog 0
%global __brp_strip %{nil}
%global __brp_strip_comment_note %{nil}
%global __brp_strip_lto %{nil}
%global __brp_mangle_shebangs %{nil}

%description
Aster is a widget-based Wayland desktop with the aster-comp compositor.
This local package adds an Aster login choice, session-specific user
units, Lumen and an optional local assistant interface.

%prep
%setup -q -c

%install
mkdir -p "%{buildroot}"
cp -a usr "%{buildroot}/"

# The display manager starts Aster. The session supervisor owns the
# static user target. No scriptlets enable units or change login defaults.
%files
%defattr(-,root,root,-)
%{_libexecdir}/%{name}
%{_bindir}/aster-comp
%{_prefix}/lib/systemd/user/aster-session.target
%{_prefix}/lib/systemd/user/aster-*.service
%dir %{_prefix}/lib/systemd/user/app-org.kde.xwaylandvideobridge@autostart.service.d
%{_prefix}/lib/systemd/user/app-org.kde.xwaylandvideobridge@autostart.service.d/50-aster-xwayland.conf
%{_datadir}/wayland-sessions/aster.desktop
%{_datadir}/wayland-sessions/aster-safe.desktop
%{_datadir}/applications/io.asterdesktop.Lumen.desktop
%{_datadir}/applications/io.asterdesktop.Shell.desktop
%{_datadir}/applications/aster-mimeapps.list
%{_datadir}/xdg-desktop-portal/aster-portals.conf
%{_datadir}/icons/hicolor/scalable/apps/io.asterdesktop.Shell.svg
%{_datadir}/icons/hicolor/scalable/apps/io.asterdesktop.Lumen.svg
%dir %{_datadir}/licenses/%{name}
%license %{_datadir}/licenses/%{name}/LICENSE.txt
%license %{_datadir}/licenses/%{name}/aster-comp
%license %{_datadir}/licenses/%{name}/aster-swaylock
