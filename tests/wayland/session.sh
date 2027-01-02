#!/usr/bin/env bash
# Launched by scripts/test-wayland inside the disposable Bubblewrap namespace.
set -euo pipefail
[[ $XDG_RUNTIME_DIR == /case/fixture/runtime && -x /case/bin/tests ]] || exit 2
log="$ASTER_TEST_OUTPUT/kwin-$ASTER_TEST_COMPOSITOR.log"
if [[ ${1:-} == performance || ${1:-} == performance-motion || ${1:-} == gpu_composite_and_fallback ]]; then
    export ASTER_TEST_REPORT="$1-$ASTER_TEST_COMPOSITOR${ASTER_TEST_GPU:+-gpu}${ASTER_TEST_GL_PROBE:+-probe}"
    ASTER_TEST_REPORT+="${ASTER_TEST_WALLPAPER:+-$ASTER_TEST_WALLPAPER}${ASTER_TEST_SIZE:+-$ASTER_TEST_SIZE}"
    log="$ASTER_TEST_OUTPUT/$ASTER_TEST_REPORT-compositor.log"
fi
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
width=1600
height=1000
if [[ ${ASTER_TEST_GPU:-} == 1 ]]; then
    width=3440
    height=1440
else
    export __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json
    export MESA_LOADER_DRIVER_OVERRIDE=swrast GBM_BACKEND=dri
    if [[ ! -c /dev/udmabuf ]]; then
        echo 'No udmabuf device. Testing application rendering only.' >&2
        export KWIN_RENDER_NODES=/dev/null
    fi
fi
if [[ -n ${ASTER_TEST_SIZE:-} ]]; then
    width=${ASTER_TEST_SIZE%x*}
    height=${ASTER_TEST_SIZE#*x}
fi
KWIN_DISABLE_UDMABUF_IMPORT=1 KWIN_FORCE_SW_CURSOR=1 QT_FORCE_STDERR_LOGGING=1 \
    env -u LIBGL_ALWAYS_SOFTWARE kwin_wayland --virtual \
    --width "$width" --height "$height" --socket wayland-aster --no-lockscreen \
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
# GTK can complete every assertion after EGL loses a frame. Check the
# compositor's own log for invalid surface queries and failed submissions.
# This also catches a skipped draw after a hidden window uploaded a texture.
check_nested_frames() {
    [[ $ASTER_TEST_COMPOSITOR == cosmic ]] || return 0
    [[ -r $1 ]] || { echo "Missing compositor log $1" >&2; return 1; }
    if grep -E 'BAD_SURFACE|Failed to render frame|Failed to submit buffer for display' "$1" >&2; then
        echo "Nested compositor lost its drawing surface or failed to present a frame." >&2
        return 1
    fi
}

# Existing-session fixtures exercise a clean, already onboarded desktop.
# First launch and recovery have their own tests. Only write in this seat.
case ${1:-} in
    release|windows|notifications|repaint|repaint-motion|lumen-release|performance|performance-motion)
        [[ $XDG_CONFIG_HOME == /case/fixture/config ]] || exit 2
        profile=$XDG_CONFIG_HOME/aster-desktop
        if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then profile+=/nested/aster-desktop; fi
        mkdir -p "$profile"
        printf 'true\n' > "$profile/welcome.json"
        ;;
esac
# The packaged app gets the same virtual seat but executes the real launcher.
if [[ ${1:-} == release ]]; then
    attach_private_seat
    timeout -k 3 50 bash /case/bin/release.sh
    exit
fi
if [[ ${1:-} == startup ]]; then
    attach_private_seat
    timeout -k 3 70 python3 -B /case/bin/startup.py
    exit
fi
if [[ ${1:-} == performance || ${1:-} == performance-motion ]]; then
    attach_private_seat
    timeout -k 3 55 python3 -B /case/bin/performance.py "$1"
    check_nested_frames "$ASTER_TEST_OUTPUT/$ASTER_TEST_REPORT.log"
    exit
fi
if [[ ${1:-} == lumen-release ]]; then
    attach_private_seat
    # First run Lumen without any desktop process. For COSMIC, also test
    # the ordinary nested launcher and its compositor-owned key bindings.
    if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
        COSMIC_BACKEND=winit LD_LIBRARY_PATH=/case/lib timeout -k 3 45 \
            dbus-run-session -- /case/bin/aster-comp --no-xwayland python3 -B /case/bin/lumen.py
        # COSMIC can exit cleanly even when its kiosk client failed.
        [[ -f /tmp/lumen-standalone-passed ]]
        timeout -k 3 40 python3 -B /case/bin/lumen.py --desktop
    else
        timeout -k 3 45 python3 -B /case/bin/lumen.py
    fi
    exit
fi
if [[ ${1:-} == repaint || ${1:-} == repaint-motion ]]; then
    attach_private_seat
    timeout -k 3 70 python3 -B /case/bin/repaint.py "$1"
    exit
fi
if [[ ${1:-} == windows || ${1:-} == notifications ]]; then
    attach_private_seat
    timeout -k 3 70 python3 -B "/case/bin/$1.py"
    if [[ $1 == windows ]]; then
        check_nested_frames "$ASTER_TEST_OUTPUT/cosmic-windows.log"
    else
        check_nested_frames "$ASTER_TEST_OUTPUT/cosmic-inbox.log"
    fi
    exit
fi
# GTK owns process-global state. Invoke each ignored test in a fresh process
# while sharing the private compositor and the screenshot output directory.
mapfile -t names < <(/case/bin/tests --list --ignored --format terse "$@" | sed -n '/^clients::tests::installed_clients_probe:/d; s/: test$//p')
if (( ${#names[@]} == 0 )); then
    echo 'No ignored Wayland tests matched that filter.' >&2
    exit 1
fi
prefix=()
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    export COSMIC_BACKEND=winit LD_LIBRARY_PATH=/case/lib
    prefix=(dbus-run-session -- /case/bin/aster-comp --no-xwayland)
fi
for name in "${names[@]}"; do
    # Attach the virtual keyboard even when running a single matching
    # case. A missing FIFO would turn a write into an ordinary file.
    case "$name" in
        tray::*|tasks::*|lumen::*|shell::*shortcut_drag|shell::*pointer_at_edge|shell::*dock_wave|shell::*overlay_input_after_rebind|\
        shell::*terminal_anchor|shell::*window_frames|shell::*desktop_menu_stack|\
        shell::*tool_window_effects|shell::*project_window_overview|shell::*canvas_live_window_moves|shell::*carousel_desktop_input|shell::*assistant_resize|shell::*resized_assistant_snap|shell::*tool_no_op_activation|\
        shell::*display_controls_keyboard|shell::*device_controls_keyboard)
            if [[ ! -p "$ASTER_TEST_PULSE" ]]; then
                attach_private_seat
            fi
            ;;
    esac
    printf '\n%s  %s\n' "$ASTER_TEST_COMPOSITOR" "$name"
    # The namespace has its own loopback interface. Only opt-in tests can
    # reach the deterministic model fixture. Other tests cover offline mode.
    if [[ $name == shell::tests::agent_center::workflow || $name == shell::tests::agent_center::project_search::workflow || $name == shell::tests::model_monitor::workflow || $name == shell::tests::reports::workflow || $name == shell::tests::developer_tools::workflow ]]; then
        # Every run has its own model journal, even in a multi-case batch.
        if [[ -d /case/fixture/model ]]; then mv /case/fixture/model "/case/fixture/model-$name-previous"; fi
        python3 /case/bin/model.py &
        model=$!
        for _ in {1..100}; do
            [[ -f /case/fixture/model/ready ]] && break
            kill -0 "$model"
            sleep 0.02
        done
        [[ -f /case/fixture/model/ready ]]
    fi
    client_env=()
    if [[ $name == shell::tests::handoffs::client_review ]]; then
        # The outer namespace has no network or personal profiles. The
        # extra process launched by Aster still goes through its normal
        # isolation, discovery and cancellation code with a dummy key.
        client_env=(env "PATH=/case/bin:$PATH" ANTHROPIC_API_KEY=fixture-only CODEX_API_KEY=must-stay-out)
    fi
    # Exercise the real, credential-checked compositor endpoint for this
    # group only. Both the test and its compositor live in this namespace.
    # Keep other fixtures free to supply their own synthetic peer.
    compositor_env=()
    if [[ $ASTER_TEST_COMPOSITOR == cosmic && ( $name == shell::tests::settings::desktop_effect_preferences* ||
          $name == shell::tests::reopen::* || $name == tasks::tests::projects::* ||
          $name == shell::tests::overview::project_window_overview || $name == shell::tests::canvas::canvas_live_window_moves || $name == shell::tests::carousel_panel::carousel_desktop_input || $name == shell::tests::overview::project_windows_compact || $name == shell::tests::overview::window_overview_clients ) ]]; then
        directory=$(mktemp -d "$XDG_RUNTIME_DIR/compositor.XXXXXXXX")
        if [[ $name == shell::tests::reopen::disconnected_display ]]; then
            # Simulate a window saved on a monitor that has been unplugged.
            printf '%s\n' '[{"app":"tests","output":"Missing-1","rect":[4850,3800,5150,6200],"maximized":false,"snapped":null}]' \
                >"$directory/window-positions.json"
        fi
        compositor_env=(env "ASTER_SESSION_DIR=$directory" "ASTER_WINDOW_STATE_DIR=$directory"
                        ASTER_SHELL_EXE=/case/bin/tests ASTER_NESTED=1)
    fi
    if [[ ${ASTER_TEST_LOCAL_COMPOSITOR:-} == 1 ]]; then
        case "$name" in
            shell::tests::displays::display_controls_layout|shell::tests::displays::display_controls_timeout)
                # Only the private test executable can attach picture data
                # to an output configuration on this nested compositor.
                compositor_env=(env ASTER_SHELL_EXE=/case/bin/tests ASTER_TEST_PICTURE_PROTOCOL=1)
                ;;
            displays::tests::display_controls_confirmation)
                client_env=(env ASTER_TEST_COLOR_MANAGER=1)
                ;;
        esac
    fi
    command_line=(timeout --kill-after=3s 90s "${compositor_env[@]}" "${prefix[@]}" "${client_env[@]}"
        /case/bin/tests --exact "$name" --ignored --test-threads=1 --nocapture)
    if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
        # A bus-activated helper (for example GVfs discovery) can inherit
        # stdout and outlive the test. A pipe to tee would then wait for
        # that helper even after timeout and the compositor have exited.
        # Use a fresh inode per case so late writes cannot pollute the next
        # result. Keep failure output and the actual command exit status.
        frame_log=$(mktemp "$XDG_RUNTIME_DIR/aster-test-frame.XXXXXXXX")
        status=0
        "${command_line[@]}" >"$frame_log" 2>&1 || status=$?
        cat "$frame_log"
        (( status == 0 )) || exit "$status"
        check_nested_frames "$frame_log"
        rm -f -- "$frame_log"
    else
        "${command_line[@]}"
    fi
    if [[ -n ${model:-} ]]; then
        kill "$model"
        wait "$model" || true
        unset model
    fi
done
