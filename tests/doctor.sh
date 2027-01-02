#!/usr/bin/env bash
# No compositor, display server, real equipment, package manager or user
# profile needed. Every filesystem lookup below stays in a disposable tree.
set -euo pipefail
cd -- "${BASH_SOURCE[0]%/*}/.."
source scripts/doctor
host=$(mktemp -d)
trap '/usr/bin/rm -rf -- "$host"' EXIT
base="$host/source tree"
bin=$host/usr/bin
lib=$host/usr/lib64
libdirs=("$lib")
mkdir -p "$base"/{dist,assets,scripts} "$host"/{run,etc,dev/dri,proc/sys/user} "$bin" "$lib"
TRIPWIRE=$host/executed
stub() {
    local path
    for path in "$@"; do
        # Bake in the marker path so even a deliberately empty environment
        # cannot hide accidental execution of a test command.
        printf '#!/usr/bin/bash\n: > %q\n' "$TRIPWIRE" > "$path"
        /usr/bin/chmod +x "$path"
    done
}
stub "$base"/{run,dev,scripts/build,dist/aster-desktop} "$bin"/{cc,cargo,rustc,pkg-config}
touch "$base"/{Cargo.toml,Cargo.lock} "$host/run/session" \
    "$lib"/{libgtk-3.so.0,libgdk-3.so.0,libvte-2.91.so.0,libwayland-client.so.0} \
    "$lib"/{libgobject-2.0.so.0,libglib-2.0.so.0,libgio-2.0.so.0,libatk-1.0.so.0} \
    "$lib"/{libpango-1.0.so.0,libcairo.so.2,libgdk_pixbuf-2.0.so.0}
PATH=$bin
XDG_RUNTIME_DIR=$host/run
WAYLAND_DISPLAY=session
unset ASTER_WALLPAPER_RENDERER LIBGL_ALWAYS_SOFTWARE GDK_GL
export CODEX_API_KEY=do-not-echo ANTHROPIC_API_KEY=do-not-echo GEMINI_API_KEY=do-not-echo

# Stub only active metadata readers and the socket type. Exercise the real
# declarative tests including PATH lookups, sysfs, --cosmic and build paths.
gtk_pc=yes
bwrap_help=''
selected='731: 00000000000be050 11 FUNC GLOBAL DEFAULT 20 vte_terminal_get_text_selected'
range='751: 00000000000b6b60 20 FUNC GLOBAL DEFAULT 20 vte_terminal_get_text_range_format'
vte_symbols=$selected$'\n'$range
vte_version=''
socket_ready() { [[ $1 == "$host/run/session" && -f $1 ]]; }
metadata() {
    local owner=0
    case "$1 $2" in
        'pkg-config --exists') [[ $gtk_pc == yes ]] ;;
        'bwrap --help') [[ -n $bwrap_help ]] && printf '%s\n' "$bwrap_help" ;;
        'readelf -Wd') printf '%s\n' '0x01 (NEEDED) Shared library: [libgbm.so.1]' ;;
        'readelf --dyn-syms')
            [[ $3 == -W && $4 == "$lib/libvte-2.91.so.0" && -n $vte_symbols ]] &&
                printf '%s\n' "$vte_symbols" ;;
        'rpm -qf')
            [[ $5 == "$lib/libvte-2.91.so.0" && -n $vte_version ]] &&
                printf '%s\n' "$vte_version" ;;
        'stat -c')
            [[ $5 != "${untrusted:-}" ]] || owner=1000
            /usr/bin/stat -c "$owner %a" -- "${@:5}" 2>/dev/null ;;
        'readlink -e') /usr/bin/readlink -e -- "$4" 2>/dev/null ;;
        readlink*) /usr/bin/readlink "$2" 2>/dev/null ;;
        *) return 1 ;;
    esac
}
fail() { printf 'FAIL %s\n%s\n' "$1" "$report" >&2; exit 1; }
contains() { [[ $report == *"$1"* ]] || fail "missing $1"; }
excludes() { [[ $report != *"$1"* ]] || fail "unexpected $1"; }
cases=0
expect() {
    local expected=$1 status=0
    shift
    report=$(doctor "$@" 2>&1) || status=$?
    [[ $status == "$expected" ]] || fail "expected $expected, got $status"
    [[ ! -e $TRIPWIRE ]] || fail 'ran an application or build tool'
    excludes do-not-echo
    excludes "$host"
    cases=$((cases + 1))
}

expect 0 --help
contains 'Exit 0'
expect 2 do-not-echo
expect 2 --dev --cosmic
expect 0
contains 'No DRM render nodes'
contains 'Bubblewrap unavailable'
contains 'Lumen PDF, video and audio helpers missing'
excludes NEED
contains 'OK    GTK 3 VTE 0.72+'
# An older GTK 3 VTE can have the correct SONAME but still prevent the
# desktop from starting. A similarly named getter or import is not enough.
vte_symbols=$selected expect 1
contains 'Missing vte_terminal_get_text_range_format'
vte_symbols=$range$'\n'${selected}_full expect 1 --dev
contains 'Missing vte_terminal_get_text_selected'
vte_symbols=$selected$'\n'${range/DEFAULT 20/DEFAULT UND} expect 1
contains 'Missing vte_terminal_get_text_range_format'
vte_symbols=${vte_symbols}@@VTE_0.72 expect 0
contains 'OK    GTK 3 VTE 0.72+'
# No development package or mandatory binutils on a runtime-only host.
vte_symbols='' vte_version=0.70.6 expect 1
contains 'Install GTK 3 VTE 0.72+ (vte291 on Fedora). Found 0.70.6'
vte_symbols='' vte_version=0.72.0 expect 0
contains 'OK    GTK 3 VTE 0.72+'
vte_symbols='' vte_version=0.100.0 expect 0
contains 'OK    GTK 3 VTE 0.72+'
vte_symbols='' vte_version=do-not-echo expect 0
contains 'Could not verify GTK 3 VTE 0.72+'
WAYLAND_DISPLAY=do-not-echo expect 1
contains 'Start from a Wayland session'
WAYLAND_DISPLAY=$host/run/session expect 0
expect 1 --cosmic
contains 'aster-comp'
contains 'libgtk-layer-shell.so.0'
contains 'dbus-run-session'
stub "$base/scripts/session-environment" "$base/scripts/nested-session" "$base/scripts/compositor-settings" "$bin"/{aster-comp,dbus-run-session,dbus-daemon,dbus-update-activation-environment}
/usr/bin/touch "$base/assets/shortcuts.ron" "$lib/libgtk-layer-shell.so.0"
expect 1 --cosmic
contains 'Aster compositor direct libraries missing libgbm.so.1'
/usr/bin/touch "$lib/libgbm.so.1"
expect 1 --cosmic
contains 'Aster shortcuts missing gapplication'
stub "$bin/gapplication"
expect 0 --cosmic
contains 'Private D-Bus'
vte_symbols=$selected expect 1 --nested
contains 'Missing vte_terminal_get_text_range_format'
/usr/bin/mkdir -p "$base"/build/cosmic/usr/{bin,lib64}
/usr/bin/mv "$bin/aster-comp" "$base/dist"
/usr/bin/mv "$lib/libgtk-layer-shell.so.0" "$base/build/cosmic/usr/lib64"
expect 0 --nested
contains 'GTK Layer Shell'

# The login option must inspect the installed tree even when a full,
# usable nested setup is available. No active seat or real bus is needed.
expect 2 --session --dev
expect 1 --session
contains '/usr/bin/aster-comp'
contains 'libgtk-layer-shell.so.0'
contains '/usr/share/wayland-sessions/aster.desktop'
contains 'previous desktop'
excludes 'Wayland socket'
app=$host/usr/libexec/aster-desktop
units=$host/usr/lib/systemd/user
/usr/bin/mkdir -p "$app"/{dist,scripts,assets} "$units" "$units/../system" \
    "$lib/security" "$host/etc/pam.d" "$host/usr/share/wayland-sessions"
stub "$app/dist/aster-desktop" "$app"/scripts/{start-aster,compositor-settings,session-environment,session-idle,session-lock,update-session} \
    "$bin"/{aster-comp,swayidle,swaylock,loginctl,systemctl,systemd-notify,busctl,gapplication} \
    "$bin"/{bash,env,stat,grep,sed,dirname,mkdir,cat,sleep,timeout}
for item in "$lib"/*.so.* "$lib"/{libgtk-layer-shell.so.0.10,libEGL.so.1,libgbm.so.1} \
    "$host/usr/share/wayland-sessions/"{aster,aster-safe}.desktop "$app/assets/shortcuts.ron" \
    "$units"/{aster-session.target,aster-idle.service,aster-lock.service,graphical-session.target,dbus.socket} \
    "$units/../system/systemd-logind.service" "$lib/security/pam_systemd.so" "$host/etc/pam.d/swaylock"; do
    printf 'fixture\n' > "$item"
done
/usr/bin/ln -s libgtk-layer-shell.so.0.10 "$lib/libgtk-layer-shell.so.0"
expect 1 --session
contains 'No DRM card'
# /dev/null stands in only for a character device. Nothing opens it.
/usr/bin/ln -s /dev/null "$host/dev/dri/card0"
WAYLAND_DISPLAY='' XDG_RUNTIME_DIR='' expect 0 --session
contains 'DRM card present'
contains 'Aster compositor direct libraries'
contains 'Authentication prompts and desktop portals missing'
contains 'Optional Wi-Fi password helper'
contains '/usr/bin/nm-applet'
contains 'Optional Bluetooth pairing helper'
contains '/usr/bin/blueman-applet'
contains 'io.asterdesktop.Lumen.svg'
contains 'solid background'
contains 'Fingerprint prompts unavailable'
excludes NEED
contains 'Aster beta public key file missing or unsafe'
contains 'Local package checks missing or unsafe'
contains 'Optional Lumen browser connector missing or unsafe'
stub "$app/scripts/lumen-browser-host" "$bin"/{rpm,rpmkeys,od,tr,dd}
printf 'fixture\n' > "$app/assets/aster-prerelease.asc"
expect 0 --session
contains 'OK    Aster beta public key file'
contains 'OK    Local package checks'
contains 'OK    Optional Lumen browser connector'
untrusted=$app/assets/aster-prerelease.asc expect 0 --session
contains 'Aster beta public key file missing or unsafe'
excludes NEED
stub "$app/dist/aster-swaylock"
expect 0 --session
excludes 'Fingerprint prompts unavailable'
untrusted=$app/dist/aster-swaylock expect 0 --session
contains 'Fingerprint prompts unavailable'
vte_symbols=$selected expect 1 --session
contains 'Missing vte_terminal_get_text_range_format'
untrusted=$lib/libvte-2.91.so.0 expect 1 --session
contains 'GTK 3, VTE and Wayland runtime missing or unsafe'
excludes 'OK    GTK 3 VTE 0.72+'
untrusted=$bin/aster-comp expect 1 --session
contains '/usr/bin/aster-comp'
excludes 'Aster compositor direct libraries'
/usr/bin/chmod -x "$bin/timeout"
expect 1 --session
contains '/usr/bin/timeout'
/usr/bin/chmod +x "$bin/timeout"
/usr/bin/chmod g+w "$app/scripts"
expect 1 --session
contains 'Installed Aster login executables missing or unsafe'
/usr/bin/chmod g-w "$app/scripts"
/usr/bin/ln -sf "$base/run" "$lib/libgtk-layer-shell.so.0"
expect 1 --session
contains 'libgtk-layer-shell.so.0'
/usr/bin/ln -sf libgtk-layer-shell.so.0.10 "$lib/libgtk-layer-shell.so.0"
/usr/bin/ln -sf "$base/run" "$app/scripts/start-aster"
expect 1 --session
contains '/usr/libexec/aster-desktop/scripts/start-aster'
/usr/bin/rm "$app/scripts/start-aster"
stub "$app/scripts/start-aster"
: > "$host/etc/pam.d/swaylock"
expect 1 --session
contains '/etc/pam.d/swaylock'
printf 'fixture\n' > "$host/etc/pam.d/swaylock"
icons=$host/usr/share/icons/hicolor/scalable/apps
/usr/bin/mkdir -p "$icons"
for item in "$icons"/io.asterdesktop.{Shell,Lumen}.svg; do printf 'icon\n' > "$item"; done
expect 0 --session
contains 'OK    Shell and Lumen icons'

WAYLAND_DISPLAY='' expect 0 --dev
excludes 'Wayland socket'
gtk_pc=no
expect 1 --dev
contains 'GTK 3.24+ development'
stub "$bin/rpm"
/usr/bin/touch "$host/etc/fedora-release" "$lib/libcairo-gobject.so.2"
expect 0 --dev
contains 'Fedora GTK runtime fallback'
/usr/bin/rm "$bin/cargo"
expect 0
/usr/bin/rm "$base/dist/aster-desktop"
expect 1
contains 'will build the desktop first'
contains 'missing cargo'
stub "$base/dist/aster-desktop"

node=renderD128
sys=$host/sys/class/drm/$node/device
/usr/bin/mkdir -p "$sys" "$host/sys/module/nvidia_drm/parameters"
printf '0x10de\n' > "$sys/vendor"
printf 'N\n' > "$host/sys/module/nvidia_drm/parameters/modeset"
/usr/bin/ln -s ../nvidia "$sys/driver"
/usr/bin/touch "$host/dev/dri/$node"
expect 0
contains 'NVIDIA · nvidia · no read/write access'
contains 'NVIDIA DRM modesetting disabled'
contains 'NVIDIA EGL Wayland bridge missing'
contains 'Check Graphics Support'
/usr/bin/ln -sf /dev/null "$host/dev/dri/$node"
printf '0x8086\n' > "$sys/vendor"
/usr/bin/ln -sf ../xe "$sys/driver"
/usr/bin/touch "$lib/libEGL_mesa.so.0"
ASTER_WALLPAPER_RENDERER=cairo expect 0
contains 'Intel · xe · read/write access'
contains 'Mesa EGL library'
contains 'forced to Cairo'
printf '0x1002\n' > "$sys/vendor"
/usr/bin/ln -sf ../amdgpu "$sys/driver"
bwrap_help=' --unshare-all --unshare-user --disable-userns --size --cap-drop --ro-bind-data --remount-ro --seccomp --share-net '
expect 0
contains 'AMD · amdgpu'
contains 'Bubblewrap lacks --ro-bind-fd'
bwrap_help+=' --ro-bind-fd '
expect 0
contains 'runtime policy untested'
printf '0\n' > "$host/proc/sys/user/max_user_namespaces"
expect 0
contains 'User namespaces disabled'
/usr/bin/rm "$lib/libvte-2.91.so.0" "$lib/libwayland-client.so.0"
expect 1
contains 'libvte-2.91.so.0 libwayland-client.so.0'
contains 'Install GTK 3 VTE 0.72+ (vte291 on Fedora)'
printf 'PASS  %d isolated preflight cases\n' "$cases"
