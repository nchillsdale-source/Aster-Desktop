#!/usr/bin/env bash
# Some Fedora test runners already have no_new_privs set. Launching a
# private dbus-daemon there repeatedly triggers SELinux nnp_transition
# denials. Check before creating any sessions, including nested sessions.
# The fixture still requires a fresh bus. Never reuse the desktop bus.
set -eu
if [[ -r /etc/fedora-release && -r /sys/fs/selinux/enforce && $(</sys/fs/selinux/enforce) == 1 ]]; then
    while read -r field value; do
        if [[ $field == NoNewPrivs: && $value == 1 ]]; then
            echo 'Run these private D-Bus tests inside a disposable VM. This Fedora runner has NoNewPrivs and enforcing SELinux.' >&2
            exit 77
        fi
    done < /proc/self/status
fi
