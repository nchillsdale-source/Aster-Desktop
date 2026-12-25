#!/usr/bin/env bash
# Verify the actual shell scripts and optimized binary from another working
# directory, including a basename with spaces and an isolated dummy app.
set -euo pipefail
[[ $HOME == /case/fixture/home && $WAYLAND_DISPLAY == wayland-aster ]] || exit 2
launch='/case/test app/run'
out="$ASTER_TEST_OUTPUT/release-$ASTER_TEST_COMPOSITOR"
mkdir -p "$XDG_DATA_HOME/applications"
cat > "$XDG_DATA_HOME/applications/aster-fixture.desktop" <<'APP'
[Desktop Entry]
Type=Application
Name=Zxqw fixture
Exec=/usr/bin/touch /tmp/launcher-passed
Icon=utilities-terminal
APP
args=(--fullscreen)
profile="$XDG_CONFIG_HOME/aster-desktop"
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    args=(--cosmic)
    profile="$profile/nested/aster-desktop"
fi

# Use the KDE GTK theme, in addition to the Adwaita checks in the Rust tests.
cd /tmp
GTK_THEME=Breeze-Dark G_DEBUG=fatal-criticals "$launch" "${args[@]}" >"$out.log" 2>&1 &
top=$!
trap 'kill "$top" 2>/dev/null || true' EXIT
for _ in {1..100}; do
    app=$(pgrep -x aster-desktop || true)
    if [[ -n $app ]]; then break; fi
    sleep 0.05
done
[[ -n $app ]] || { cat "$out.log"; exit 1; }
sleep 3
test -d "/proc/$app"
printf 'Idle after startup\n' > "$out-memory.txt"
grep -E '^(Rss|Pss|Private_Dirty):' "/proc/$app/smaps_rollup" >> "$out-memory.txt"
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    compositor=$(pgrep -x cosmic-comp)
    printf 'Separate COSMIC compositor at startup\n' >> "$out-memory.txt"
    grep -E '^(Rss|Pss|Private_Dirty):' "/proc/$compositor/smaps_rollup" >> "$out-memory.txt"
fi
ticks() { awk '{print $14 + $15}' "/proc/$app/stat"; }
before=$(ticks)
sleep 3.2
printf 'Idle shell CPU ticks over 3.2 s: %d at %d Hz\n' "$(( $(ticks) - before ))" "$(getconf CLK_TCK)" >> "$out-memory.txt"

step() { printf %s "$1" >"$ASTER_TEST_PULSE"; sleep 0.12; }
await_file() {
    for _ in {1..60}; do
        if [[ -f $1 ]]; then return; fi
        kill -0 "$app"
        sleep 0.05
    done
    echo "Expected $1 after $2" >&2
    tail -30 "$out.log" >&2
    exit 1
}
# KWin's optional screenshot client runs only inside this private test
# namespace. The normal client renders its own screenshots in the Rust suite.
capture_output() {
    if command -v spectacle >/dev/null; then
        timeout -k 1 5 spectacle -b -f -n -o "$out-$1.png" >"$out-capture.log" 2>&1 || true
    fi
}

# Focus the background, drag the clock and verify the resulting JSON.
step h
step b
step m
step u
await_file "$profile/desktop.json" 'dragging the clock'
jq -e '.widgets[0].spot.free | .x > 0.15 and .y > 0.25' "$profile/desktop.json" >/dev/null
echo 'Clock drag passed'
step n
step b
step u
step q
sleep 0.65
jq -e '.widgets[2].text == "zxqw"' "$profile/desktop.json" >/dev/null
echo 'Note editing passed'
# The clipboard label must survive the native layer stack over Calendar.
step c
step b
step u
step i
sleep 0.55
capture_output tooltip
step e
step 0
# Right-click the bottom-left Start button, switch to grid layout.
step v
step s
step g
step b
step u
await_file "$profile/launcher.json" 'choosing grid layout'
jq -e '.grid' "$profile/launcher.json" >/dev/null
echo 'Right-click Start settings passed'
step e
for action in a p; do
    rm -f /tmp/launcher-passed
    step "$action"
    sleep 0.2
    step q
    step r
    await_file /tmp/launcher-passed 'typing in Quick Launch'
    echo "Real input launcher ($action) passed"
done
step t
sleep 0.35
pgrep -P "$app" -x sh >/dev/null
# The real font picker, both appearance sliders and the Done control below
# the drawer must all be reachable through the nested overlay's input shape.
step o
step b
step u
sleep 0.25
step f
step b
step u
step d
step r
step j
step b
step u
step l
step b
step u
step 0
sleep 0.25
capture_output terminal-settings
step k
step b
step u
sleep 0.28
capture_output terminal-opacity
appearance="$profile/terminal-appearance.json"
await_file "$appearance" 'applying the terminal appearance controls'
cat "$appearance"
jq -e '.font_family != "Monospace" and .font_size > 11 and .opacity < 90 and .opacity > 30' "$appearance" >/dev/null
echo 'Terminal appearance controls passed'
step t
pgrep -P "$app" -x sh >/dev/null
step t
step x
sleep 0.45
if pgrep -P "$app" -x sh >/dev/null; then echo 'Terminal did not exit' >&2; exit 1; fi
echo 'Terminal shortcut, hide, resume and EOF passed'
if [[ $ASTER_TEST_COMPOSITOR == kwin ]]; then
    "$launch" --launcher
    [[ $(pgrep -x aster-desktop) == "$app" ]]
    step e
    echo 'Second invocation reused the running window'
fi
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    for socket in "$XDG_RUNTIME_DIR"/aster.*/wayland-*; do
        [[ -S $socket ]] && break
    done
    [[ -S $socket ]]
    # Validate both commands while a separate Wayland process holds keyboard
    # focus. The shell must not rely on GTK receiving these shortcut events.
    other_client() {
        rm -f /tmp/other-active
        XDG_RUNTIME_DIR="${socket%/*}" WAYLAND_DISPLAY="${socket##*/}" \
            python3 -B /case/bin/other.py >>"$out.log" 2>&1 &
        other=$!
        await_file /tmp/other-active 'mapping an independent client'
        sleep 0.2
    }
    other_client
    rm -f /tmp/launcher-passed
    step a
    sleep 0.35
    capture_output search
    step q
    step r
    await_file /tmp/launcher-passed 'Super+A from an independent client'
    kill "$other"
    sleep 0.3
    other_client
    step t
    sleep 0.35
    pty=$(pgrep -P "$app" -x sh)
    step t
    sleep 0.18
    step t
    sleep 0.35
    [[ $(pgrep -P "$app" -x sh) == "$pty" ]]
    step x
    sleep 0.55
    if kill -0 "$pty" 2>/dev/null; then echo 'Shortcut failed to restore VTE focus' >&2; exit 1; fi
    kill "$other"
    echo 'COSMIC shortcuts from a focused independent Wayland client passed'
fi
kill -0 "$app"
printf 'After feature tests\n' >> "$out-memory.txt"
grep -E '^(Rss|Pss|Private_Dirty):' "/proc/$app/smaps_rollup" >> "$out-memory.txt"
cat "$out-memory.txt"

# Exercise the graceful path too. Closing a nested desktop must take down
# its own compositor and runtime while leaving the parent KWin instance alive.
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    step 7
    step b
    step u
else
    step 8
fi
for _ in {1..70}; do
    kill -0 "$top" 2>/dev/null || break
    sleep 0.05
done
if kill -0 "$top" 2>/dev/null; then echo 'Shell did not close normally' >&2; exit 1; fi
wait "$top"
trap - EXIT
[[ -S "$XDG_RUNTIME_DIR/wayland-aster" ]]
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    [[ ! -e ${socket%/*} ]]
    if kill -0 "$compositor" 2>/dev/null; then echo 'Nested compositor survived quit' >&2; exit 1; fi
fi
echo 'Normal shutdown passed'
