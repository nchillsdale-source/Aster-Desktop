#!/usr/bin/env bash
# The only processes used in these tests are short-lived copies of sleep.
# Exercise the real pidfd code without a running bus, display or logind.
set -euo pipefail
unset CDPATH
cd -P -- "${BASH_SOURCE[0]%/*}/../.."
work=$(mktemp -d)
pid=
finish_child() {
    if [[ -n $pid ]]; then
        kill -TERM "$pid" 2>/dev/null || :
        wait "$pid" 2>/dev/null || :
        pid=
    fi
}
trap 'finish_child; rm -rf -- "$work"' EXIT
export XDG_RUNTIME_DIR=$work XDG_SESSION_ID=12 WAYLAND_DISPLAY=wayland-7
export ASTER_SESSION_DIR="$work/aster.session.ABc12345"
mkdir -m700 "$ASTER_SESSION_DIR"
cp /usr/bin/sleep "$work/portal"
ln -s /usr/bin/python3 "$work/python"
python3 -IS - "$work" <<'PY'
from pathlib import Path
import socket, sys
work = Path(sys.argv[1])
with socket.socket(socket.AF_UNIX) as display:
    display.bind(str(work / "wayland-7"))
source = Path("scripts/session-environment").read_text()
source = source.replace('"/usr/libexec/xdg-desktop-portal-cosmic"', repr(str(work / "portal")))
source = source.replace("/usr/bin/python3", '"$work/python"')
(work / "supervisor").write_text(source)
PY
# shellcheck source=scripts/session-environment
source "$work/supervisor"
token=123456789abcdef0123456789abcdef0
timeout() {
    if [[ $1 == 2s && $2 == loginctl ]]; then
        case "$3:$4" in
            show-user:"$UID") echo "$sessions" ;;
            show-session:13) printf '%s\n' "Type=$peer" Active=no "State=${peer_state:-online}" ;;
            *) return 1 ;;
        esac
    elif [[ $2 == dbus-update-activation-environment ]]; then
        calls+=(bus)
        case ${change:-} in
            peer) sessions="12 13" ;;
            marker) manager=ASTER_LOCK_DIR=newer ;;
            failure) return 1 ;;
        esac
    elif [[ $3 == systemctl && $4 == --user && $5 == show-environment ]]; then
        printf '%s\n' "$manager"
        [[ ${read_error:-no} == no ]]
    elif [[ $3 == systemctl && $4 == --user && $5 == unset-environment ]]; then
        case "${*:6}" in
            'ASTER_IDLE_CONFIG_HOME ASTER_LOCK_DIR') calls+=(private) ;;
            'ASTER_IDLE_CONFIG_HOME ASTER_LOCK_DIR WAYLAND_DISPLAY '*QT_QPA_PLATFORMTHEME=) calls+=(shared) ;;
            *) calls+=(unexpected) ;;
        esac
    elif [[ $3 == systemctl && $4 == --user && $5 == show &&
            $6 == org.freedesktop.impl.portal.desktop.cosmic.service ]]; then
        [[ $active_state != fail ]] || return 1
        printf '%s\n' "MainPID=$pid" "InvocationID=$invocation" \
            "Type=$type" "Restart=$restart" "ActiveState=$active_state"
    elif [[ $3 == "$work/python" ]]; then
        command timeout "$@"
    else
        return 1
    fi
}
# The supervisor's first check allowed cleanup. Model a second login
# during the target stop, and again while the activation bus replies.
expect_activation() {
    local -a calls=()
    aster_clear_activation "${2:-shared}"
    [[ ${calls[*]} == "$1" ]] || { echo "Expected '$1', saw '${calls[*]}'" >&2; exit 1; }
}
sessions=12 peer=wayland manager="ASTER_LOCK_DIR=$ASTER_SESSION_DIR"
qt_import=(QT_QPA_PLATFORMTHEME=kde)
qt_clear=(QT_QPA_PLATFORMTHEME=)
expect_activation "bus shared"
sessions="12 13" peer_state=closing expect_activation "bus shared"
sessions="12 13" peer=tty expect_activation "bus shared"
change=failure expect_activation "bus shared"
sessions="12 13" expect_activation private
sessions="12 13" peer=x11 expect_activation private
sessions='' expect_activation private
manager='' expect_activation ''
manager="$manager"$'\n'"$manager" expect_activation ''
manager=ASTER_LOCK_DIR=newer expect_activation ''
read_error=yes expect_activation ''
change=peer expect_activation "bus private"
sessions=12 change=marker expect_activation bus
manager=ASTER_LOCK_DIR=newer expect_activation '' private
echo "PASS  recheck shared activation ownership during sign-out"

start_child() {
    local exe=$1
    shift
    env -i ASTER_LOCK_DIR="$ASTER_SESSION_DIR" INVOCATION_ID="$token" \
        XDG_RUNTIME_DIR="$work" WAYLAND_DISPLAY=wayland-7 XDG_SESSION_TYPE=wayland \
        XDG_SESSION_DESKTOP=Aster XDG_CURRENT_DESKTOP=Aster "$@" "$exe" 15 &
    pid=$!
    for _ in {1..100}; do
        if [[ $(readlink "/proc/$pid/exe") == "$exe" ]]; then return 0; fi
        sleep .01
    done
    return 1
}
expect_skip() {
    aster_retire_portal
    kill -0 "$pid"
}
sessions="12 13" peer=unspecified active_state=active invocation=$token type=dbus restart=no
for value in XDG_CURRENT_DESKTOP=KDE XDG_SESSION_DESKTOP=plasma XDG_SESSION_TYPE=x11 \
    WAYLAND_DISPLAY=wayland-8 ASTER_LOCK_DIR=old-session XDG_RUNTIME_DIR=other-runtime \
    INVOCATION_ID=previous "EXTRA=$(printf '%066000d' 1)"; do
    start_child "$work/portal" "$value"
    expect_skip
    finish_child
done
start_child /usr/bin/sleep
expect_skip
finish_child
start_child "$work/portal"
peer=wayland expect_skip
peer=x11 expect_skip
peer=unknown expect_skip
sessions=13 expect_skip
active_state=fail expect_skip
active_state=inactive expect_skip
active_state=$'active\nType=dbus' expect_skip
type=simple expect_skip
restart=always expect_skip
invocation=123456789abcdef0123456789abcdef1 expect_skip
XDG_RUNTIME_DIR= expect_skip
rm "$work/python"
expect_skip
# Simulate a Python runtime without support for pidfds.
cat > "$work/python" <<'PY'
#!/usr/bin/bash
exec /usr/bin/python3 -IS -c 'import os,sys; del os.pidfd_open; exec(sys.stdin.read())' "$3"
PY
chmod +x "$work/python"
expect_skip
ln -sf /usr/bin/python3 "$work/python"
aster_retire_portal
result=0
wait "$pid" || result=$?
pid=
[[ $result == 143 ]]
echo "PASS  isolated portal lifecycle, ownership and unsupported platforms"
