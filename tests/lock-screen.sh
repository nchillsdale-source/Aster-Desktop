#!/usr/bin/bash
# Exercise the service script with stand-ins for all session tools. No
# session, D-Bus, PAM configuration or privilege is required or accessed.
set -euo pipefail
export PATH=/usr/bin:/bin LC_ALL=C
unset CDPATH
cd -P -- "$(dirname -- "$0")/.."
work=$(mktemp -d /tmp/aster-lock-test.XXXXXXXX)
trap 'rm -rf --one-file-system -- "$work"' EXIT
app=$work/app
session=$work/runtime/aster.session.abcZ1234
trace=$work/trace
mkdir -p "$app"/{assets,dist} "$work/tools" "$session" "$work/home"
touch "$app/assets/lock-screen.png"
sed -e "s|/usr/libexec/aster-desktop|$app|g" \
    -e "s|/usr/bin/swaylock|$work/tools/swaylock|g" \
    -e "s|/usr/bin/busctl|$work/tools/busctl|g" \
    -e "s|/usr/bin/systemd-notify|$work/tools/systemd-notify|g" \
    -e "s|/run/user/\\\$UID|$work/runtime|g" \
    -e "s|0:755|$UID:755|g" scripts/session-lock > "$work/lock"
# Fail if changing the service sends a test to a real external tool.
if grep -E '/(usr/libexec|run/user|usr/bin/(swaylock|busctl|systemd-notify))' "$work/lock"; then exit 1; fi
cat > "$work/tools/swaylock" <<'STUB'
#!/usr/bin/bash
set -euo pipefail
printf '%s %s %s\n' "${0##*/}" "$ASTER_LOCK_LANG" "$*" >> "$TRACE"
[[ $1 == -C && $2 == /dev/null && $3 == --ready-fd && $4 == 3 ]]
[[ ! -v NOTIFY_SOCKET && ! -v WAYLAND_SOCKET && ! -v WAYLAND_DEBUG ]]
# Inspect only the stub's own inherited mask. No signal is sent to a process.
blocked=$(awk '/^SigBlk:/ {print $2}' "/proc/$$/status")
[[ $blocked =~ ^[0-9a-f]+$ ]] && (( (16#$blocked & (1 << ($(kill -l USR1) - 1))) != 0 )) || exit 3
if [[ $0 == */aster-swaylock && ${SCENARIO:-} == broken ]]; then exit 127; fi
if [[ $0 == */aster-swaylock && ${SCENARIO:-} == closing ]]; then
    # The reply pipe closes before a failed helper's process has exited.
    exec 3>&-
    sleep 0.015
    touch "$TRACE.closed"
    exit 127
fi
if [[ $0 == */swaylock && ${SCENARIO:-} == closing ]]; then
    [[ -e $TRACE.closed ]] || exit 4
fi
if [[ ${SCENARIO:-} == silent ]]; then echo 'only stdout'; exit 2; fi
if [[ ${SCENARIO:-} == malformed ]]; then echo 'unexpected' >&3; exit 2; fi
printf '\n' >&3
exec 3>&-
# The fake lock lives through the readiness check and fake login hint.
for ((i=0; i<100; ++i)); do
    if [[ -e $TRACE.ready ]]; then
        if [[ ${SCENARIO:-} == interrupted ]]; then exit 2; fi
        exit 0
    fi
    sleep 0.01
done
exit 1
STUB
cat > "$work/tools/busctl" <<'STUB'
#!/usr/bin/bash
printf 'busctl %s\n' "$*" >> "$TRACE"
STUB
cat > "$work/tools/systemd-notify" <<'STUB'
#!/usr/bin/bash
[[ $NOTIFY_SOCKET == /fixture/notify ]] || exit 3
printf 'notify %s\n' "$*" >> "$TRACE"
touch "$TRACE.ready"
STUB
chmod 0755 "$work/tools/"*
run_fixture() {
    rm -f "$trace.ready"
    : > "$trace"
    env -i PATH="$PATH" HOME="$work/home" LC_ALL=C XDG_CURRENT_DESKTOP="${3:-Aster}" \
        XDG_SESSION_TYPE=wayland TRACE="$trace" ASTER_LOCK_DIR="$1" SCENARIO="${2:-}" NOTIFY_SOCKET=/fixture/notify \
        WAYLAND_SOCKET=3 WAYLAND_DEBUG=client bash "$work/lock"
}
ready() {
    [[ $(grep -c '^notify --ready ' "$trace") == 1 ]]
    grep -Fq 'SetLockedHint b true' "$trace"
    grep -Fq 'SetLockedHint b false' "$trace"
}
run_fixture "$session"
ready
grep -Eq '^swaylock en .*--show-keyboard-layout' "$trace"
grep -Fq -- "--image $app/assets/lock-screen.png" "$trace"

# Use the packaged mode even when Aster's 0077 login umask is inherited.
install -m0755 -- "$work/tools/swaylock" "$app/dist/aster-swaylock"
printf 'example' > "$session/lock-screen.png"
touch "$session/lock-spanish" "$session/lock-hide-layout"
run_fixture "$session"
ready
grep -Eq '^aster-swaylock es ' "$trace"
grep -Fq -- '--hide-keyboard-layout' "$trace"
grep -Fq -- "--image $session/lock-screen.png" "$trace"
if grep -Fq -- '--show-keyboard-layout' "$trace"; then exit 1; fi

# Both ordinary files and the validated runtime name are required. A
# failed helper may only retry the system tool after the child has exited.
for scenario in broken closing; do
    run_fixture "$session" "$scenario"
    ready
    grep -Eq '^swaylock es ' "$trace"
    if grep -E '^swaylock .*--image' "$trace"; then exit 1; fi
done
run_fixture "$session invalid"
ready
grep -Eq '^aster-swaylock en .*--show-keyboard-layout' "$trace"
grep -Fq -- "--image $app/assets/lock-screen.png" "$trace"
ln -sf "$app/assets/lock-screen.png" "$session/lock-screen.png"
run_fixture "$session"
ready
grep -Fq -- "--image $app/assets/lock-screen.png" "$trace"
rm "$session/lock-screen.png"
truncate -s 33554433 "$session/lock-screen.png"
run_fixture "$session"
ready
grep -Fq -- "--image $app/assets/lock-screen.png" "$trace"
rm "$session/lock-screen.png" "$app/assets/lock-screen.png"
run_fixture "$session"
ready
if grep -Fq -- '--image' "$trace"; then exit 1; fi
for scenario in silent malformed; do
    if run_fixture "$session" "$scenario" 2>/dev/null; then exit 1; fi
    [[ ! -e $trace.ready ]]
    if grep -E '^(notify|busctl) ' "$trace"; then exit 1; fi
done
if run_fixture "$session" interrupted; then exit 1; fi
grep -Fq 'SetLockedHint b true' "$trace"
if grep -Fq 'SetLockedHint b false' "$trace"; then exit 1; fi
if run_fixture "$session" idle KDE; then exit 1; fi
[[ ! -s $trace ]]
echo 'Aster lock command, readiness and fallback fixtures passed.'
