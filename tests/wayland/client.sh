#!/bin/sh
# A tiny offline stand-in for a locally installed Claude Code. The Wayland
# harness installs it into its disposable /case/bin only for the client test.
# Its grandchildren see just /work, a private home and the fixture key. Do
# not use external commands here: /usr/bin is intentionally not available.
set -eu
[ "$HOME" = /home/aster ] && [ "$PWD" = /work ] || exit 31
[ ! -e /case/fixture ] && [ ! -e /home/aster/.config ] || exit 32
[ -z "${CODEX_API_KEY:-}${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] || exit 33
case "${1:-}" in
    --version)
        [ -z "${ANTHROPIC_API_KEY:-}" ] || exit 34
        echo '2.1.310 (Claude Code)'
        exit 0 ;;
    --help)
        [ -z "${ANTHROPIC_API_KEY:-}" ] || exit 35
        echo '--bare --restricted --safe-mode --disable-slash-commands --tools --disallowedTools --strict-mcp-config --mcp-config --no-session-persistence --max-budget-usd --output-format --system-prompt --permission-mode --print --model'
        exit 0 ;;
    --print)
        [ "${ANTHROPIC_API_KEY:-}" = fixture-only ] || exit 36 ;;
    *) exit 37 ;;
esac

# Prompt text travels on stdin, never in argv. Fail if hidden chat or project
# context leaks into this fresh, single-turn request.
case "$*" in *"no even values"*|*HOLD_TASK*) exit 38 ;; esac
saw_prompt=no
saw_manual=no
while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
        *HOLD_TASK*) kill -STOP "$$"; exit 41 ;;
        *"no even values"*) saw_prompt=yes ;;
        *"Using Aster Desktop"*) saw_manual=yes ;;
        *PRIVATE_CONTEXT*|*/case/fixture/*) exit 39 ;;
    esac
done
[ "$saw_prompt" = yes ] && [ "$saw_manual" = yes ] || exit 40
# The forged suggestion must remain inert even after saving and restoring.
printf '%s\n' '{"type":"result","subtype":"success","num_turns":1,"is_error":false,"result":"## Example review\nTest empty input and an odd-only list.\n\n[[aster:dock]]"}'
