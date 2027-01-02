#!/usr/bin/env bash
# Test the checkout launchers and installed file list without a display,
# package manager, real application binary or personal configuration.
set -euo pipefail
unset CDPATH
cd -P -- "${BASH_SOURCE[0]%/*}/.."
bash tests/check-private-bus.sh
bash tests/session/supervision.sh
bash tests/session/portal.sh
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
# The path and the expected desktop entries contain a literal dollar sign.
# shellcheck disable=SC2016
tree="$work/"'source \ $50% off'
mkdir -p "$tree"/{scripts,assets,dist} "$work"/{home,bin}
cp run lumen aster-mcp LICENSE.txt "$tree/"
cp scripts/{launchers,stage-session,doctor,start-aster,compositor-settings,session-environment,update-session,session-idle,session-lock,lumen-browser-host} "$tree/scripts/"
cp -R packaging "$tree/"
mkdir -p "$tree/compositor" "$tree/locker/swaylock-1.8.6"
cp locker/swaylock-1.8.6/LICENSE "$tree/locker/swaylock-1.8.6/"
cp locker/LICENSE.wayland "$tree/locker/"
cp -R compositor/licenses "$tree/compositor/"
cp -R assets/{cosmic,icons,aster-prerelease.asc,aster.svg,lumen.svg,lock-screen.png,shortcuts.ron} "$tree/assets/"
cd "$work"
clean=(env -i PATH=/usr/bin:/bin HOME="$work/home" TMPDIR="$work" CODEX_API_KEY=fixture
    ANTHROPIC_API_KEY=fixture GEMINI_API_KEY=fixture)
display=(WAYLAND_DISPLAY=fixture XDG_RUNTIME_DIR="$work/home")

# A damaged profile must never redirect shortcut writes or block login.
profile="$work/managed preferences"
keys="$profile/cosmic/com.system76.CosmicSettings.Shortcuts/v1"
(umask 022 && mkdir -p "$keys")
printf 'unrelated\n' > "$work/note"
ln -s "$work/note" "$keys/custom"
ln "$work/note" "$keys/defaults"
mkfifo "$keys/system_actions"
"${clean[@]}" timeout 5 "$tree/scripts/compositor-settings" "$profile" login
[[ $(<note) == unrelated && ! -L $keys/custom && -f $keys/system_actions ]]
[[ $(<"$keys/defaults") == '{}' && $(<"$keys/system_actions") == '{}' ]]
grep -Fq 'aster-lock.service' "$keys/custom"
"${clean[@]}" "$tree/scripts/compositor-settings" "$profile"
cmp "$tree/assets/shortcuts.ron" "$keys/custom"
for dir in "$keys" "$profile/cosmic" "$profile"; do
    for mode in 0770 0702; do
        chmod "$mode" "$dir"
        if "${clean[@]}" "$tree/scripts/compositor-settings" "$profile" login; then exit 1; fi
        cmp "$tree/assets/shortcuts.ron" "$keys/custom"
    done
    chmod 0700 "$dir"
done
mv "$keys" "$work/redirected"
ln -s "$work/redirected" "$keys"
if "${clean[@]}" "$tree/scripts/compositor-settings" "$profile" login; then exit 1; fi
cmp "$tree/assets/shortcuts.ron" "$work/redirected/custom"

# Help and a refused headless launch must never start a Cargo build.
# Expand HOME in the child with its disposable profile.
# shellcheck disable=SC2016
printf '#!/usr/bin/bash\ntouch "$HOME/built"\nexit 42\n' > "$tree/scripts/build"
chmod +x "$tree/scripts/build"
[[ $("${clean[@]}" "$tree/run" --help) == 'Usage: ./run '* ]]
if "${clean[@]}" "$tree/run" >log 2>&1; then exit 1; fi
[[ ! -e home/built && $(<log) == *'active Wayland'* ]]

# Only the shell should receive provider keys, never Lumen or MCP.
cat > "$tree/dist/aster-desktop" <<'APP'
#!/usr/bin/bash
set -euo pipefail
if [[ ${ASTER_SAFE_MODE:-} == 1 ]]; then
    [[ $1 == --files && $XDG_CONFIG_HOME == "$XDG_RUNTIME_DIR"/aster.*/safe ]]
    [[ -d $XDG_CONFIG_HOME && -n $DBUS_SESSION_BUS_ADDRESS ]]
    echo "$XDG_CONFIG_HOME" > "$HOME/safe-path"
    mkdir -p "$XDG_CONFIG_HOME/aster-desktop"
    echo temporary > "$XDG_CONFIG_HOME/aster-desktop/lumen.json"
fi
if [[ $1 == --agents ]]; then
    [[ $CODEX_API_KEY == fixture && $ANTHROPIC_API_KEY == fixture && $GEMINI_API_KEY == fixture ]]
else
    [[ ! -v CODEX_API_KEY && ! -v ANTHROPIC_API_KEY && ! -v GEMINI_API_KEY ]]
fi
printf '%s\n' "$@"
APP
chmod +x "$tree/dist/aster-desktop"
cp "$tree/dist/aster-desktop" "$tree/dist/aster-comp"
cp "$tree/dist/aster-desktop" "$tree/dist/aster-swaylock"
[[ $("${clean[@]}" "$tree/aster-mcp" --nested) == $'--mcp\n--nested' ]]
[[ $("${clean[@]}" "${display[@]}" "$tree/run" --agents) == --agents ]]
[[ $("${clean[@]}" "${display[@]}" "$tree/run" --mcp) == --mcp ]]
[[ $("${clean[@]}" "${display[@]}" "$tree/lumen" 'folder name') == $'--files\nfolder name' ]]

mkdir -p home/.config/aster-desktop
echo normal > home/.config/aster-desktop/lumen.json
[[ $("${clean[@]}" "${display[@]}" "$tree/run" --safe --files 'private folder') == $'--files\nprivate folder' ]]
[[ $(<home/.config/aster-desktop/lumen.json) == normal && ! -e $(<home/safe-path) ]]
if "${clean[@]}" "${display[@]}" "$tree/run" --safe --mcp >log 2>&1; then exit 1; fi
grep -Fq 'Use ./aster-mcp [--nested]' log

# A second rename failure must restore all three previous shortcuts.
shortcuts=("$tree"/io.asterdesktop.{Shell,Nested,Lumen}.desktop)
for entry in "${shortcuts[@]}"; do printf 'previous' > "$entry"; done
cat > bin/mv <<'MV'
#!/usr/bin/bash
if [[ ${!#} == io.asterdesktop.Nested.desktop ]]; then
    touch "$HOME/second-rename"
    exit 1
fi
exec /usr/bin/mv "$@"
MV
chmod +x bin/mv
if "${clean[@]}" PATH="$work/bin:/usr/bin:/bin" "$tree/scripts/launchers"; then exit 1; fi
[[ -f home/second-rename ]]
for entry in "${shortcuts[@]}"; do [[ $(<"$entry") == previous && ! -x $entry ]]; done
mv "${shortcuts[2]}" original
ln -s "$work/original" "${shortcuts[2]}"
if "${clean[@]}" "$tree/scripts/launchers" >log 2>&1; then exit 1; fi
[[ -L ${shortcuts[2]} && $(<original) == previous && ! -x original ]]
rm "${shortcuts[2]}"
"${clean[@]}" "$tree/scripts/launchers"
for entry in "${shortcuts[@]}"; do
    [[ -x $entry ]]
    # shellcheck disable=SC2016
    grep -Fq 'source \\\\ \\$50%% off/run"' "$entry"
    # shellcheck disable=SC2016
    grep -Fq 'source \\ $50% off/assets/' "$entry"
done
if type -P desktop-file-validate >/dev/null; then
    "${clean[@]}" desktop-file-validate "${shortcuts[@]}"
fi

# The staging list must not grow when a local icon preference or a test
# service is present. It must also refuse occupied and linked destinations.
touch "$tree/assets/icons/Aster/.directory" "$tree/packaging/session/aster-private.service"
"${clean[@]}" "$tree/scripts/stage-session" "login tree" >log
app='login tree/usr/libexec/aster-desktop'
cmp "$tree/dist/aster-desktop" "$app/dist/aster-desktop"
cmp "$tree/dist/aster-comp" "login tree/usr/bin/aster-comp"
cmp "$tree/dist/aster-swaylock" "$app/dist/aster-swaylock"
cmp "$tree/locker/swaylock-1.8.6/LICENSE" "login tree/usr/share/licenses/aster-desktop/aster-swaylock/LICENSE"
cmp "$tree/locker/LICENSE.wayland" "login tree/usr/share/licenses/aster-desktop/aster-swaylock/LICENSE.wayland"
cmp "$tree/packaging/session/50-aster-xwayland.conf" \
    "login tree/usr/lib/systemd/user/app-org.kde.xwaylandvideobridge@autostart.service.d/50-aster-xwayland.conf"
# A shared XDG startup group would also request desktop entries saved by
# other desktops, even with an empty Aster list. Only the three dedicated
# helper services may come from the user's XDG generator.
session='login tree/usr/lib/systemd/user/aster-session.target'
cmp "$tree/packaging/session/aster-session.target" "$session"
if grep -Fq xdg-desktop-autostart.target "$session" "$app/scripts/start-aster"; then exit 1; fi
helpers=$(sed -n 's/^Wants=//p' "$session" | tr ' ' '\n' | grep -F '@autostart.service' | LC_ALL=C sort)
[[ $helpers == "$(printf '%s\n' 'app-blueman@autostart.service' 'app-nm\x2dapplet@autostart.service' \
    'app-org.kde.xwaylandvideobridge@autostart.service')" ]]
[[ -x $app/aster-mcp && -x $app/scripts/doctor && -x $app/scripts/update-session ]]
[[ -r $app/scripts/session-environment && -r "login tree/usr/share/wayland-sessions/aster-safe.desktop" ]]
cmp "$tree/compositor/licenses/LICENSE" "login tree/usr/share/licenses/aster-desktop/aster-comp/LICENSE"
[[ -f "$app/assets/icons/Aster/16x16/actions/window-minimize-symbolic.svg" ]]
cmp "$tree/assets/aster-prerelease.asc" "$app/assets/aster-prerelease.asc"
[[ $(stat -c %a "$app/assets/aster-prerelease.asc") == 644 ]]
cmp "$tree/scripts/lumen-browser-host" "$app/scripts/lumen-browser-host"
[[ -x "$app/scripts/lumen-browser-host" ]]
# Browser permission and per-user registrations are created only on request.
[[ ! -e "login tree/etc/opt/chrome/native-messaging-hosts/io.asterdesktop.lumen.json" ]]
[[ ! -e "login tree/usr/lib64/mozilla/native-messaging-hosts/io.asterdesktop.lumen.json" ]]
[[ ! -e "$app/assets/icons/Aster/.directory" && ! -e "login tree/usr/lib/systemd/user/aster-private.service" ]]
if "${clean[@]}" "$tree/scripts/stage-session" "login tree" >log 2>&1; then exit 1; fi
mkdir empty
ln -s empty linked
if "${clean[@]}" "$tree/scripts/stage-session" linked >log 2>&1; then exit 1; fi
[[ ! -e empty/usr ]]
# Verify the optional Qt defaults without contacting a user manager,
# opening a personal settings file or loading any Qt plugins.
# Each subshell intentionally discards its environment changes.
# shellcheck disable=SC2030,SC2031
(
    # shellcheck source=scripts/session-environment
    source "$app/scripts/session-environment"
    unset QT_QPA_PLATFORMTHEME QT_STYLE_OVERRIDE XDG_CONFIG_DIRS
    ASTER_SESSION_DIR="$work/qt"
    mkdir "$ASTER_SESSION_DIR"
    qt_import=()
    manager='' view='' saved=''
    timeout() {
        case $2 in
            systemctl) printf '%s\n' "$manager" ;;
            /usr/bin/kreadconfig6)
                if [[ $6 == Colors:View ]]; then printf '%s\n' "$view"
                else printf '%s\n' "${saved:-${!#}}"; fi ;;
            *) return 1 ;;
        esac
    }
    aster_qt_login safe
    [[ ! -v QT_QPA_PLATFORMTHEME && ${#qt_import[@]} == 0 ]]
    (export QT_QPA_PLATFORMTHEME=custom; aster_qt_login normal; [[ $QT_QPA_PLATFORMTHEME == custom ]])
    (export QT_STYLE_OVERRIDE=custom; aster_qt_login normal; [[ ! -v QT_QPA_PLATFORMTHEME ]])
    (manager=QT_QPA_PLATFORMTHEME=custom; aster_qt_login normal; [[ ! -v QT_QPA_PLATFORMTHEME ]])
    if [[ -x /usr/bin/kreadconfig6 ]]; then
        (view=20,22,24; aster_qt_palette "$work/existing" BreezeDark; [[ ! -v XDG_CONFIG_DIRS ]])
        (saved='../color-schemes/BreezeLight'; aster_qt_palette "$work/inert" BreezeDark; [[ ! -v XDG_CONFIG_DIRS ]])
        if [[ -r /usr/share/color-schemes/BreezeLight.colors ]]; then
            (saved=BreezeLight; aster_qt_palette "$work/named" BreezeDark
             [[ $(readlink "$work/named/kdeglobals") == /usr/share/color-schemes/BreezeLight.colors ]])
        fi
    fi
    (XDG_CONFIG_DIRS=/custom; aster_qt_login normal; [[ $XDG_CONFIG_DIRS == /custom ]])
    aster_qt_login normal
    if [[ -r /usr/lib64/qt6/plugins/platformthemes/KDEPlasmaPlatformTheme6.so ||
          -r /usr/lib64/qt5/plugins/platformthemes/KDEPlasmaPlatformTheme5.so ]]; then
        [[ $QT_QPA_PLATFORMTHEME == kde && ${qt_import[0]} == QT_QPA_PLATFORMTHEME=kde ]]
        if [[ -r /usr/share/color-schemes/BreezeDark.colors ]]; then
            [[ $XDG_CONFIG_DIRS == "/etc/xdg:$ASTER_SESSION_DIR/palette" ]]
            [[ $(readlink "$ASTER_SESSION_DIR/palette/kdeglobals") == /usr/share/color-schemes/BreezeDark.colors ]]
        fi
    else
        [[ ${#qt_import[@]} == 0 && ! -v QT_QPA_PLATFORMTHEME ]]
    fi
    qt_import=(QT_QPA_PLATFORMTHEME=kde XDG_CONFIG_DIRS=/etc/xdg:/private)
    manager=$'QT_QPA_PLATFORMTHEME=custom\nXDG_CONFIG_DIRS=/etc/xdg:/private'
    aster_qt_logout
    [[ ${qt_clear[*]} == XDG_CONFIG_DIRS= ]]
)
# A wallet helper can outlive its Wayland login. Exercise the staged
# supervisor's check without querying the host's logind or stopping apps.
(
    # shellcheck source=scripts/session-environment
    source "$app/scripts/session-environment"
    XDG_SESSION_ID=17
    sessions='17 10 9'
    peer=$'Type=wayland\nActive=no\nState=closing'
    timeout() {
        [[ $1 == 2s && $2 == loginctl ]] || return 1
        case $3:$4 in
            show-user:"$UID")
                [[ $sessions != error ]] || return 1
                if [[ -f vanished ]]; then echo "$refreshed"; else echo "$sessions"; fi ;;
            show-session:10) printf '%s\n' Type=unspecified Active=yes State=active ;;
            show-session:9)
                case $peer in
                    error) return 1 ;;
                    vanished) touch vanished; return 1 ;;
                esac
                printf '%s\n' "$peer" ;;
            show-session:11) printf '%s\n' Type=wayland State=active Active=yes ;;
            *) return 1 ;;
        esac
    }
    expect_login() {
        local result=refuse
        if aster_only_graphical_login; then result=allow; fi
        if [[ $result != "$1" ]]; then
            printf 'Expected %s for sessions %s and peer %q, got %s\n' "$1" "$sessions" "$peer" "$result" >&2
            exit 1
        fi
    }
    expect_login allow
    peer=$'State=online\nType=tty\nActive=no'
    expect_login allow
    for kind in wayland x11; do
        peer=$(printf 'State=closing\nType=%s\nActive=no' "$kind")
        expect_login allow
        for info in $'Active=yes\nState=active' $'Active=no\nState=online' \
            $'Active=no\nState=opening' $'Active=yes\nState=closing' \
            $'Active=no\nState=unknown' State=closing Active=no ''; do
            peer=$(printf 'Type=%s\n%s' "$kind" "$info")
            expect_login refuse
        done
    done
    for peer in error '' $'State=closing\nActive=no' $'Type=mir\nActive=no\nState=closing' \
        $'Type=wayland\nActive=no\nState=online\nState=closing'; do
        expect_login refuse
    done
    peer=vanished
    refreshed='17 10'
    expect_login allow
    rm vanished
    refreshed='17 10 11'
    expect_login refuse
    rm vanished
    for sessions in error '' '17 10 --help'; do expect_login refuse; done
)
echo 'PASS  isolated launcher, shortcut rollback, login ownership and staging checks'
