#!/usr/bin/env bash
# Exercise the real preview supervisor with a temporary home and two mock
# children. No display, running D-Bus, compositor or systemd is needed.
set -euo pipefail
unset CDPATH
cd -P -- "${BASH_SOURCE[0]%/*}/../.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work"/{bin,home,aster.abcdefgh}
cp scripts/{nested-session,session-environment} "$work/bin"
cd "$work"
# Leave owned socket nodes for the supervisor's display checks. Neither
# socket has a listener and the children never attempt to connect.
python3 -IB - <<'PY'
import socket
for path in ("outer", "aster.abcdefgh/wayland-7"):
    with socket.socket(socket.AF_UNIX) as display:
        display.bind(path)
PY
printf '#!/usr/bin/bash\nexit 1\n' > bin/timeout
printf '#!/usr/bin/bash\nexit 0\n' > bin/compositor-settings
cat > bin/dbus-update-activation-environment <<'BUS'
#!/usr/bin/bash
[[ $WAYLAND_DISPLAY == wayland-7 && ! -v CODEX_API_KEY ]]
BUS
cat > bin/compositor <<'COMPOSITOR'
#!/usr/bin/bash
set -eu
[[ ! -v CODEX_API_KEY && ! -v ANTHROPIC_API_KEY && ! -v GEMINI_API_KEY ]]
if [[ $CASE == stalled ]]; then
    trap '' TERM
else
    trap 'touch compositor.stopped; exit' TERM
fi
printf 'wayland-7\nnone\n' > "$ASTER_SESSION_DIR/partial"
mv "$ASTER_SESSION_DIR/partial" "$ASTER_SESSION_DIR/ready"
if [[ $CASE == stalled ]]; then exec /usr/bin/sleep 12; fi
while [[ $CASE != compositor || ! -e shell.ready ]]; do sleep .02; done
exit 12
COMPOSITOR
cat > bin/shell <<'SHELL'
#!/usr/bin/bash
set -eu
[[ $CODEX_API_KEY == a && $ANTHROPIC_API_KEY == b && $GEMINI_API_KEY == c ]]
[[ $ASTER_PRIVATE_BUS == private && $WAYLAND_DISPLAY == wayland-7 ]]
trap 'touch shell.stopped; exit' TERM
touch shell.ready
if [[ $CASE == compositor ]]; then
    while :; do sleep .02; done
fi
exit 11
SHELL
chmod 0755 bin/*
check_exit() {
    local result=0
    rm -f shell.ready compositor.stopped shell.stopped aster.abcdefgh/ready
    printf 'a\0b\0c\0' | /usr/bin/timeout --kill-after=1 7 env -i \
        CASE="$1" PATH="$work/bin:/usr/bin:/bin" HOME="$work/home" COSMIC_BACKEND=winit \
        WAYLAND_DISPLAY="$work/outer" DBUS_SESSION_BUS_ADDRESS=private \
        XDG_CONFIG_HOME="$work/aster.abcdefgh/config" XDG_RUNTIME_DIR="$work/aster.abcdefgh" \
        XDG_DATA_DIRS=/usr/share bin/nested-session "$work/bin/compositor" "$work/bin/shell" \
        "$work/home" /usr wayland || result=$?
    [[ $result == "$2" && -e shell.ready ]]
}
check_exit shell 11
[[ -e compositor.stopped && ! -e shell.stopped ]]
check_exit compositor 12
[[ -e shell.stopped && ! -e compositor.stopped ]]
check_exit stalled 11
# Ownership is checked even when asked to clean up a PID twice. Block the
# actual kill builtin while testing an unrelated process (this shell).
# shellcheck source=scripts/session-environment
source bin/session-environment
kill() { [[ $1 == -0 ]] || touch wrong-child; return 1; }
aster_stop_child "$$"
[[ ! -e wrong-child ]]
echo 'PASS  nested supervisor preserves child exit status and bounds cleanup'
