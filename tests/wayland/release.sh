#!/usr/bin/env bash
# Verify the actual shell scripts and optimized binary from another working
# directory, including a basename with spaces and an isolated dummy app.
set -euo pipefail
[[ $HOME == /case/fixture/home && $WAYLAND_DISPLAY == wayland-aster &&
   $XDG_RUNTIME_DIR == /case/fixture/runtime ]] || exit 2
display_socket="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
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
client_env=()
profile="$XDG_CONFIG_HOME/aster-desktop"
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    args=(--nested)
    profile="$profile/nested/aster-desktop"
else
    # Reproduce a stdio host that strips XDG_RUNTIME_DIR. Our private
    # namespace has a fresh /run so this never touches the user's login.
    export XDG_RUNTIME_DIR="/run/user/$UID" WAYLAND_DISPLAY="$display_socket"
    (umask 077 && mkdir -p -- "$XDG_RUNTIME_DIR")
    client_env=(env -u XDG_RUNTIME_DIR)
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
    compositor=$(pgrep -x aster-comp)
    printf 'Separate Aster compositor at startup\n' >> "$out-memory.txt"
    grep -E '^(Rss|Pss|Private_Dirty):' "/proc/$compositor/smaps_rollup" >> "$out-memory.txt"
fi
ticks() { awk '{print $14 + $15}' "/proc/$app/stat"; }
before=$(ticks)
sleep 3.2
printf 'Idle shell CPU ticks over 3.2 s: %d at %d Hz\n' "$(( $(ticks) - before ))" "$(getconf CLK_TCK)" >> "$out-memory.txt"

step() { printf %s "$1" >"$ASTER_TEST_PULSE"; sleep 0.12; }
# On the private 1600×1000 seat the editor now reopens at its remembered
# position, outside the new-window cascade. Both 840×630 tools therefore
# start centered horizontally. The preview and compositor use different
# vertical offsets. Keep all clicks relative to the tool's frame.
tool_point() {
    local left=380 top=156
    if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then top=117; fi
    printf '%s %s\n' "$((left+$1))" "$((top+$2))" > "/case/fixture/runtime/aster-window-point"
    step :
}
await_file() {
    for _ in {1..60}; do
        if [[ -f $1 ]]; then return; fi
        kill -0 "$app"
        sleep 0.05
    done
    echo "Expected $1 after $2" >&2
    capture_output failure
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
# The Recycle bin label must survive the native layer stack over Calendar.
step c
step b
step u
step i
sleep 0.55
capture_output tooltip
step e
step 0
# Open the standalone preferences from Start and choose Grid in its
# centered window. The JSON assertion checks the actual live control.
step v
step s
capture_output start-settings
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    # The native tool follows the compositor's placement policy.
    printf '%s\n' '990 216' > "/case/fixture/runtime/aster-window-point"
    step :
else
    step g
fi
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
# the button must all be reachable through the nested overlay's input shape.
step o
step b
step u
sleep 0.25
capture_output terminal-popup
step f
step b
step u
# The searchable font picker opens on the search entry. The first Down
# focuses the selected row. The second selects an installed font.
step d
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
    # Validate commands while a separate Wayland process holds keyboard
    # focus. The shell must not rely on GTK receiving these shortcut events.
    other_client() {
        rm -f /tmp/other-active /tmp/other-input
        XDG_RUNTIME_DIR="${socket%/*}" WAYLAND_DISPLAY="${socket##*/}" \
            python3 -B /case/bin/other.py "$@" >>"$out.log" 2>&1 &
        other=$!
        await_file /tmp/other-active 'mapping an independent client'
        sleep 0.2
    }
    other_client --verify-typing
    rm -f /tmp/launcher-passed
    step a
    sleep 0.35
    capture_output search
    step q
    step r
    await_file /tmp/launcher-passed 'Super+A from an independent client'
    # The fixture launches "touch", which never maps a window. With an app
    # underneath, the next text and Ctrl+Space must go back to that app.
    # The empty-desktop case earlier in this test expects the opposite.
    sleep 0.25
    step q
    step p
    await_file /tmp/other-input 'restoring typing to the independent client'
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
    sleep 0.3
    other_client
    step G
    sleep 0.35
    step q
    step Y
    [[ $(XDG_RUNTIME_DIR="${socket%/*}" WAYLAND_DISPLAY="${socket##*/}" timeout 2 wl-paste --no-newline) == zxqw ]]
    step e
    kill "$other"
    echo 'Agent Center shortcut from a focused independent Wayland client passed'
    sleep 0.3
    other_client
fi

# Use the public launcher on the outer desktop. Even the nested bridge
# must require explicit activation and bind only its own private socket.
bridge='/case/test app/aster-mcp'
route=()
endpoint="$XDG_RUNTIME_DIR/aster-desktop/desktop.sock"
expected=window
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    route=(--nested)
    expected=nested
    endpoint="$XDG_RUNTIME_DIR/aster-desktop/nested.sock"
fi
[[ ! -e $endpoint ]]
step Z
sleep 0.35
capture_output local-mcp
tool_point 760 365 # Copy JSON
step b
step u
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    copied=$(XDG_RUNTIME_DIR="${socket%/*}" WAYLAND_DISPLAY="${socket##*/}" timeout 2 wl-paste --no-newline)
    jq -e --arg dir "$XDG_RUNTIME_DIR" '.mcpServers.aster |
        .args == ["--nested"] and .env == {"XDG_RUNTIME_DIR":$dir}' <<<"$copied" >/dev/null
else
    copied=$(timeout 2 wl-paste --no-newline)
    jq -e '.mcpServers.aster | .args == [] and .env == null' <<<"$copied" >/dev/null
fi
jq -e --arg exe "$bridge" '.mcpServers.aster.command == $exe' <<<"$copied" >/dev/null
echo 'Local MCP client command and runtime directory passed'
tool_point 782 99 # Enable Local MCP
step b
step u
for _ in {1..35}; do
    [[ -S $endpoint ]] && break
    sleep 0.05
done
if [[ ! -S $endpoint ]]; then
    echo 'Local MCP switch did not create the expected socket' >&2
    capture_output local-mcp-click
    exit 1
fi
if [[ $(stat -c %a "$endpoint") != 600 ]]; then
    echo 'Local MCP socket must have owner-only permissions (0600)' >&2
    exit 1
fi
read_status() {
    timeout 5 "$@" "$bridge" "${route[@]}" <<'JSON'
{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"release-test","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"aster_status","arguments":{}}}
JSON
}
status=$(read_status "${client_env[@]}")
if ! jq -es --arg mode "$expected" '.[1].result.content[0].text | fromjson |
    .mode == $mode and .workspace_names == false and .request_controls == false' <<<"$status" >/dev/null; then
    echo "Expected read-only MCP status from the $expected desktop" >&2
    exit 1
fi
# An explicitly invalid directory must not fall back to the active desktop.
invalid=$(read_status env XDG_RUNTIME_DIR=/tmp)
if ! jq -es '.[1].result.isError == true' <<<"$invalid" >/dev/null; then
    echo 'An invalid runtime directory must not reach a desktop' >&2
    exit 1
fi
step b
step u
# The virtual seat queues the click. GTK may still be drawing the switch,
# so wait for the same bounded interval used on activation. Never click a
# second time to retry, as that could re-enable a just-disabled bridge.
for _ in {1..35}; do
    [[ ! -e $endpoint ]] && break
    kill -0 "$app"
    sleep 0.05
done
if [[ -e $endpoint ]]; then
    echo 'Local MCP socket still exists after disabling access' >&2
    capture_output local-mcp-disable
    exit 1
fi
# Exercise the same real client route that just worked. Check its reply
# as well as the socket, so a fallback to a different desktop fails here.
revoked=$(read_status "${client_env[@]}")
if ! jq -es '.[1].result.isError == true' <<<"$revoked" >/dev/null; then
    echo 'The MCP client must lose access when the bridge is disabled' >&2
    exit 1
fi
step e
step 0
echo 'MCP keyboard shortcut, private route, read-only status and revocation passed'

# Exercise actual stacking and hit testing. In COSMIC another client is
# still mapped below the controls layer. A dialog behind the form cannot
# receive this click sequence, even if it reports itself as mapped.
mkdir "$HOME/Aster project"
step W
sleep 0.25
for target in open browse first; do
    case "$target" in
        open)   tool_point 642 26 ;;   # Open Folder
        browse) tool_point 773 114 ;;  # Browse
        first)  tool_point 336 169 ;;  # first folder in the private home
    esac
    step b
    step u
    sleep 0.25
done
capture_output project-folders
tool_point 642 26 # Choose Folder
step b
step u
capture_output project-selection
step Y
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    chosen=$(XDG_RUNTIME_DIR="${socket%/*}" WAYLAND_DISPLAY="${socket##*/}" timeout 2 wl-paste --no-newline)
    kill "$other"
else
    chosen=$(timeout 2 wl-paste --no-newline)
fi
[[ $chosen == "$HOME/Aster project" ]] || { echo "Unexpected folder: $chosen" >&2; exit 1; }
step e
step 0
echo 'Project browser, pointer selection and return to form passed'

# The nested desktop has a different session bus. A second invocation on
# the outer bus can only address an existing window in ordinary KWin mode.
if [[ $ASTER_TEST_COMPOSITOR == kwin ]]; then
    project='/tmp/Project with spaces'
    registry="$profile/workspaces.json"
    other_project='/tmp/Another project'
    mkdir "$project" "$other_project"
    "$launch" --project "$project"
    [[ $(pgrep -x aster-desktop) == "$app" ]]
    await_file "$registry" 'opening a project'
    opened_id() {
        jq -er --arg path "$1" '
            .active as $id | .entries[] |
            select(.id == $id and .id > 0 and .root == $path and .archived == false) | .id
        ' "$registry"
    }
    project_id=$(opened_id "$project")
    # Three choices distinguish backward movement from forward movement.
    "$launch" --project "$other_project"
    other_id=$(opened_id "$other_project")
    "$launch" --project "$project"
    [[ $(opened_id "$project") == "$project_id" ]]
    if pgrep -P "$app" -x sh >/dev/null; then echo 'Project opened a shell eagerly' >&2; exit 1; fi
    echo 'Project launch reused the running window and selected the requested folder'

    # Observe the saved selection after real key events, allowing the private
    # compositor and the application time to finish processing each switch.
    await_active() {
        for _ in {1..60}; do
            if jq -e --argjson id "$1" '.active == $id' "$registry" >/dev/null; then return; fi
            kill -0 "$app"
            sleep 0.05
        done
        echo "Expected workspace $1 after $2" >&2
        cat "$registry" >&2
        exit 1
    }
    step t
    sleep 0.35
    pty=$(pgrep -P "$app" -x sh)
    [[ $(readlink "/proc/$pty/cwd") == "$project" ]]
    step P
    await_active 0 'Ctrl+Alt+Left'
    step P
    await_active "$other_id" 'Ctrl+Alt+Left wrapping from Home'
    step N
    await_active 0 'Ctrl+Alt+Right wrapping to Home'
    step N
    await_active "$project_id" 'Ctrl+Alt+Right'
    step t
    [[ $(pgrep -P "$app" -x sh) == "$pty" ]]
    step x
    sleep 0.45
    if kill -0 "$pty" 2>/dev/null; then echo 'Project shell failed to exit' >&2; exit 1; fi
    echo 'Project cycling and terminal working directory, resume and EOF passed'

    # The offline draft accepts text without a model. Read it back through
    # the session clipboard without submitting a task or contacting a model.
    step G
    sleep 0.35
    capture_output agents
    step q
    step H
    step Y
    [[ $(timeout 2 wl-paste --no-newline) == zxqwhome ]]
    step e
    echo 'Agent Center shortcut and draft input passed'

    step W
    sleep 0.2
    capture_output workspaces
    step H
    step r
    await_active 0 'Ctrl+Alt+W, home and Return'
    echo 'Workspace chooser shortcut, filter and activation passed'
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
[[ -S "$display_socket" ]]
if [[ $ASTER_TEST_COMPOSITOR == cosmic ]]; then
    [[ ! -e ${socket%/*} ]]
    if kill -0 "$compositor" 2>/dev/null; then echo 'Nested compositor survived quit' >&2; exit 1; fi
fi
echo 'Normal shutdown passed'
