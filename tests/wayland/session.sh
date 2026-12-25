#!/usr/bin/env bash
# Launched by scripts/test-wayland inside the disposable Bubblewrap namespace.
set -euo pipefail
[[ $XDG_RUNTIME_DIR == /case/fixture/runtime && -x /case/bin/tests ]] || exit 2
log="$ASTER_TEST_OUTPUT/kwin-$ASTER_TEST_COMPOSITOR.log"
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    # The winit backend's initial size is smaller than a typical desktop.
    # This rule applies only to the isolated nested compositor's outer window.
    cat > "$XDG_CONFIG_HOME/kwinrulesrc" <<'RULE'
[General]
count=1
rules=1

[1]
Description=Maximize nested compositor
wmclassmatch=0
fullscreen=true
fullscreenrule=3
RULE
fi
# KWin 6.8 needs a render node even for virtual outputs. Prefer its software
# allocator. If the kernel has no udmabuf, a dummy node still permits GTK
# frame callbacks and application-side captures, but no output scanout.
export __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json
export MESA_LOADER_DRIVER_OVERRIDE=swrast GBM_BACKEND=dri
if [[ ! -c /dev/udmabuf ]]; then
    echo 'No udmabuf device. Testing application rendering only.' >&2
    export KWIN_RENDER_NODES=/dev/null
fi
KWIN_DISABLE_UDMABUF_IMPORT=1 KWIN_FORCE_SW_CURSOR=1 QT_FORCE_STDERR_LOGGING=1 \
    env -u LIBGL_ALWAYS_SOFTWARE kwin_wayland --virtual \
    --width 1600 --height 1000 --socket wayland-aster --no-lockscreen \
    --no-global-shortcuts --no-kactivities >"$log" 2>&1 &
compositor=$!
trap 'kill "$compositor" 2>/dev/null || true' EXIT
for _ in {1..160}; do
    [[ -S "$XDG_RUNTIME_DIR/wayland-aster" ]] && break
    kill -0 "$compositor" 2>/dev/null || break
    sleep 0.05
done
if [[ ! -S "$XDG_RUNTIME_DIR/wayland-aster" ]]; then
    cat "$log" >&2
    echo 'Virtual KWin did not start.' >&2
    exit 1
fi
export WAYLAND_DISPLAY=wayland-aster
dbus-update-activation-environment WAYLAND_DISPLAY

attach_private_seat() {
    # Keep one test input device attached from before COSMIC starts until after
    # it exits. Reconnecting for every click churns the virtual seat and can
    # cause winit to drop its pointer while dispatching a pending event.
    mkfifo -m 600 "$ASTER_TEST_PULSE"
    exec 4<>"$ASTER_TEST_PULSE"
    /case/bin/pulse <&4 &
    seat=$!
    trap 'kill "$seat" "$compositor" 2>/dev/null || true' EXIT
}
# The packaged app gets the same virtual seat but executes the real launcher.
if [[ ${1:-} == release ]]; then
    attach_private_seat
    timeout -k 3 50 bash /case/bin/release.sh
    exit
fi
if [[ ${1:-} == repaint || ${1:-} == repaint-motion ]]; then
    attach_private_seat
    timeout -k 3 70 python3 -B /case/bin/repaint.py "$1"
    exit
fi
# GTK owns process-global state. Invoke each ignored test in a fresh process
# while sharing the private compositor and the screenshot output directory.
mapfile -t names < <(/case/bin/tests --list --ignored --format terse "$@" | sed -n 's/: test$//p')
if (( ${#names[@]} == 0 )); then
    echo 'No ignored Wayland tests matched that filter.' >&2
    exit 1
fi
prefix=()
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    export COSMIC_BACKEND=winit LD_LIBRARY_PATH=/case/lib
    prefix=(dbus-run-session -- /case/bin/cosmic-comp --no-xwayland)
fi
for name in "${names[@]}"; do
    if [[ ( "$name" == tray::* || "$name" == tasks::* || "$name" == shell::*pointer_at_edge || "$name" == shell::*assistant_resize ) && ! -p "$ASTER_TEST_PULSE" ]]; then
        attach_private_seat
    fi
    printf '\n%s  %s\n' "$ASTER_TEST_COMPOSITOR" "$name"
    # The namespace has its own loopback interface. Only this one test can
    # reach the deterministic model fixture. Other tests cover offline mode.
    if [[ $name == shell::tests::agent_center::workflow ]]; then
        python3 /case/bin/model.py &
        model=$!
        for _ in {1..100}; do
            [[ -f /case/fixture/model/ready ]] && break
            kill -0 "$model"
            sleep 0.02
        done
        [[ -f /case/fixture/model/ready ]]
    fi
    timeout --kill-after=3s 90s "${prefix[@]}" /case/bin/tests \
        --exact "$name" --ignored --test-threads=1 --nocapture
    if [[ -n ${model:-} ]]; then
        kill "$model"
        wait "$model" || true
        unset model
    fi
done
