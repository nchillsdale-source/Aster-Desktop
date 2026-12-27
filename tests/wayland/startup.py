"""Boot the packaged Aster supervisor on a disposable KWin seat.

The X11 probe is a real second process launched through Super+A. It must get
the display chosen by the inner compositor without any help from this test.
No host socket, user profile, remote server or input device is mounted.
"""
from itertools import count
import json
import os
from pathlib import Path
import re
import select
import subprocess
import sys
import time

from gi.repository import Gio, GLib

ROOT = Path("/case/test app")
OUT = Path("/case/results")
RUNTIME = Path("/case/fixture/runtime")
PULSE = RUNTIME / "shift"
OUTER = RUNTIME / "wayland-aster"
PROFILE = Path("/case/fixture/config/aster-desktop/nested")
SETTINGS = PROFILE / "aster-desktop"
REPORT = RUNTIME / "mapped-client"
BRIDGE = RUNTIME / "aster-desktop/nested.sock"


def x11_client():
    GLib.set_prgname("AsterPlacementProbe")
    import gi
    gi.require_version("GdkX11", "3.0")
    gi.require_version("Gtk", "3.0")
    from gi.repository import GdkX11, Gtk

    def settle(ms):
        loop = GLib.MainLoop()
        GLib.timeout_add(ms, loop.quit)
        loop.run()

    # Use a real WM_CLASS, but vary the title and the requested launch size.
    # A second window can only match the first by using the saved placement.
    rectangles = []
    for index, (width, height) in enumerate(((512, 320), (310, 226))):
        window = Gtk.Window(title=f"Aster X11 probe {index}")
        window.set_default_size(width, height)
        window.show_all()
        settle(480)
        native = window.get_window()
        assert isinstance(native, GdkX11.X11Window) and native.get_xid()
        display = window.get_display()
        assert display.get_name() == os.environ["DISPLAY"]
        rectangles.append((*window.get_position(), *window.get_size()))
        window.destroy()
        display.flush()
        settle(220)

    assert rectangles[0][2] > 450 and rectangles[0] == rectangles[1], rectangles
    report = REPORT.with_suffix(".tmp")
    report.write_text(os.environ["DISPLAY"])
    report.rename(REPORT)


def live(name):
    # The new /proc contains this fixture and its children only. Ignore
    # transient helpers used to read the startup flags before GTK starts.
    for exe in Path("/proc").glob("[0-9]*/exe"):
        try:
            if exe.readlink().name != name:
                continue
            fields = (exe.parent / "environ").read_bytes().split(b"\0")
            env = dict(os.fsdecode(s).split("=", 1) for s in fields if b"=" in s)
            if (name != "aster-desktop" or env.get("ASTER_NESTED") == "1"
                    or env.get("ASTER_SAFE_MODE") == "1"):
                return int(exe.parent.name), env
        except (FileNotFoundError, ProcessLookupError):
            continue


def wait_for(launcher, probe, description):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        value = probe()
        if value:
            return value
        assert launcher.poll() is None, f"Aster exited while waiting for {description}"
        time.sleep(0.05)
    raise AssertionError(f"Timed out waiting for {description}")


def step(key, pause=0.13):
    PULSE.write_bytes(key.encode())
    time.sleep(pause)


def snapshot(root=SETTINGS):
    return {path: path.read_bytes() for path in root.rglob("*")
            if path.is_file() and path.name != "safe-start.json"}


def owner(bus, name):
    return bus.call_sync(
        "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
        "NameHasOwner", GLib.Variant("(s)", (f"io.asterdesktop.{name}",)), None,
        Gio.DBusCallFlags.NO_AUTO_START, 1500, None).unpack()[0]


def approved_lumen(app, bus, child):
    """Only the packaged /proc/self/exe can really open the file browser."""
    def click(x, y):
        # Fixed positions on the disposable 1600 × 1000 virtual seat.
        (RUNTIME / "aster-window-point").write_text(f"{x} {y}")
        for key in ":bu":
            step(key)

    step("Z", 0.4)  # Local MCP
    click(1162, 216)  # Enable local MCP
    wait_for(app, BRIDGE.is_socket, "the local MCP adapter")
    with subprocess.Popen([ROOT / "aster-mcp", "--nested"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as client:
        ids = count(1)

        def send(message):
            print(json.dumps({"jsonrpc": "2.0", **message}), file=client.stdin, flush=True)

        def result(request):
            assert select.select([client.stdout], [], [], 4)[0], "No MCP response"
            reply = json.loads(client.stdout.readline())
            assert reply["id"] == request and not reply["result"].get("isError")
            return reply["result"]

        send({"id": 0, "method": "initialize", "params": {"protocolVersion": "2025-11-25",
              "capabilities": {}, "clientInfo": {"name": "startup-check", "version": "1"}}})
        assert "instructions" in result(0)
        send({"method": "notifications/initialized"})

        def requests_enabled():
            request = next(ids)
            send({"id": request, "method": "tools/call",
                  "params": {"name": "aster_status", "arguments": {}}})
            return json.loads(result(request)["content"][0]["text"])["request_controls"]

        # GTK may finish animating the switch after the MCP client has
        # connected. Wait for the policy change, without toggling twice.
        assert not requests_enabled()
        click(1162, 369)  # Allow requests, still subject to per-action consent
        wait_for(app, requests_enabled, "permission to request desktop actions")
        request = next(ids)
        send({"id": request, "method": "tools/call",
              "params": {"name": "aster_open", "arguments": {"view": "lumen"}}})
        assert not select.select([client.stdout], [], [], 0.5)[0], "Unexpected automatic approval"
        assert not owner(bus, "Lumen")
        click(540, 709)  # Approve once on the native review panel
        assert result(request)["content"][0]["text"] == "Lumen started."
        wait_for(app, lambda: owner(bus, "Lumen"), "Lumen on the inner bus")
        # Bus ownership can precede the first interactive frame by hundreds
        # of milliseconds. Check the visible location in the inner clipboard
        # before sending a single close shortcut, as in lumen-release.
        clipboard = dict(os.environ, WAYLAND_DISPLAY=child["WAYLAND_DISPLAY"],
                         XDG_RUNTIME_DIR=child["XDG_RUNTIME_DIR"])

        def location():
            step("!", 0.07)  # Ctrl+L
            step("Y", 0.07)  # Ctrl+A, Ctrl+C
            text = subprocess.run(["wl-paste", "--no-newline"], env=clipboard,
                                  capture_output=True, timeout=2).stdout
            return text.removeprefix(b"file://") == b"/case/fixture/home"

        wait_for(app, location, "Lumen showing the expected Home folder")
        step("e")  # Leave the location bar
        step("$")  # Ctrl+W
        wait_for(app, lambda: not owner(bus, "Lumen"), "Lumen to exit")
    print("Passed local MCP approval and native Lumen launch", flush=True)


def stop_wrapper(label, option, service):
    """Only terminate ./run, as a launcher would. Never signal its group."""
    before = snapshot(PROFILE.parent)
    with (OUT / f"startup-{label}.log").open("w") as log:
        app = subprocess.Popen([ROOT / "run", "--safe", option],
                               stdout=log, stderr=subprocess.STDOUT)
        try:
            pid, child = wait_for(app, lambda: live("aster-desktop"), service)
            runtime = Path(child["XDG_CONFIG_HOME"]).parent
            assert runtime.parent == RUNTIME and re.fullmatch(r"aster\.\w{8}", runtime.name)
            assert Path(child["XDG_CONFIG_HOME"]) == runtime / "safe"
            assert child.get("ASTER_SAFE_MODE") == "1"
            assert os.getpgid(pid) != os.getpgid(app.pid)
            address = child["DBUS_SESSION_BUS_ADDRESS"]
            assert address != os.environ["DBUS_SESSION_BUS_ADDRESS"]
            flags = Gio.DBusConnectionFlags
            bus = Gio.DBusConnection.new_for_address_sync(
                address, flags.AUTHENTICATION_CLIENT | flags.MESSAGE_BUS_CONNECTION, None, None)
            wait_for(app, lambda: owner(bus, service), f"{service} on the private bus")
            assert bool(live("aster-comp")) == (option == "--nested")
            app.terminate()
            assert app.wait(timeout=4) == 143
            # D-Bus observes peer closure asynchronously.
            deadline = time.monotonic() + 1
            while not bus.is_closed() and time.monotonic() < deadline:
                time.sleep(0.025)
            assert bus.is_closed() and not runtime.exists()
            assert not live("aster-desktop") and not live("aster-comp") and not live("Xwayland")
            assert snapshot(PROFILE.parent) == before
            assert OUTER.is_socket() and not BRIDGE.exists()
            print(f"Passed {label}", flush=True)
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=4)


def boot(label, *args, safe=False, x11=False):
    # Provide decoy parent values. No child may fall back to any of them.
    env = dict(os.environ, DISPLAY=":8192", XAUTHORITY="/tmp/outer-Xauthority",
               WAYLAND_SOCKET="812", GTK_THEME="Breeze-Dark", G_DEBUG="fatal-criticals")
    if label in ("early-exit", "no-notification"):
        # Test the two server failure paths without interrupting a GPU or
        # relying on a particular failing driver. Smithay resolves the
        # server from PATH. This directory exists only inside Bubblewrap.
        probe = RUNTIME / label
        probe.mkdir()
        server = probe / "Xwayland"
        server.write_text("""#!/usr/bin/python3
import os, socket, pathlib
root = pathlib.Path(__file__).parent
(root / 'started').touch()
if root.name == 'early-exit':
    raise SystemExit(1)
connection = socket.socket(fileno=int(os.environ['WAYLAND_SOCKET']))
connection.settimeout(10)
while connection.recv(4096):
    pass
(root / 'disconnected').touch()
""")
        server.chmod(0o700)
        env["PATH"] = f"{probe}:{env['PATH']}"
    before = snapshot()
    with (OUT / f"startup-{label}.log").open("w") as log:
        app = subprocess.Popen([ROOT / "run", "--nested", *args], env=env,
                               stdout=log, stderr=subprocess.STDOUT)
        try:
            _, child = wait_for(app, lambda: live("aster-desktop"), "the inner desktop")
            pid, compositor = live("aster-comp")
            assert str(pid) == child["ASTER_COMPOSITOR_PID"]
            assert compositor["WAYLAND_DISPLAY"] == str(OUTER)
            runtime = Path(child["XDG_RUNTIME_DIR"])
            assert runtime.parent == RUNTIME and re.fullmatch(r"aster\.\w{8}", runtime.name)
            assert child["ASTER_SESSION_DIR"] == str(runtime)
            socket = child["WAYLAND_DISPLAY"]
            assert re.fullmatch(r"wayland-\d+", socket) and (runtime / socket).is_socket()
            assert not {"WAYLAND_SOCKET", "XAUTHORITY"}.intersection(child)
            assert child.get("ASTER_SAFE_MODE") == ("1" if safe else None)
            assert Path(child["XDG_CONFIG_HOME"]) == (runtime / "safe" if safe else PROFILE)
            state_dir = Path(compositor["ASTER_WINDOW_STATE_DIR"])
            assert state_dir == Path(child["XDG_CONFIG_HOME"]) / "aster-desktop"
            assert "ASTER_WINDOW_STATE_DIR" not in child
            display = child.get("DISPLAY")
            assert (runtime / "ready").read_text().splitlines() == [socket, display or "none"]
            if safe:
                assert child.get("ASTER_WALLPAPER_RENDERER") == "cairo"
            if x11:
                assert display and display != env["DISPLAY"] and re.fullmatch(r":\d+", display)
                assert live("Xwayland")
            else:
                assert display is None and not live("Xwayland")
            if label in ("early-exit", "no-notification"):
                assert (probe / "started").exists()
                if label == "no-notification":
                    wait_for(app, (probe / "disconnected").exists, "hung X server cleanup")

            # Wait for ownership on the private bus without activating a
            # second instance, then allow the first full frame to present.
            address = child["DBUS_SESSION_BUS_ADDRESS"]
            assert address == child["ASTER_PRIVATE_BUS"] != os.environ["DBUS_SESSION_BUS_ADDRESS"]
            flags = Gio.DBusConnectionFlags
            bus = Gio.DBusConnection.new_for_address_sync(
                address, flags.AUTHENTICATION_CLIENT | flags.MESSAGE_BUS_CONNECTION, None, None)
            wait_for(app, lambda: owner(bus, "Shell"), "Aster's application bus name")
            time.sleep(0.8)
            assert not BRIDGE.exists()
            welcome = SETTINGS / "welcome.json"
            if label == "native":
                # Exercise the real first-launch input path. If the desktop
                # opens behind another layer, Escape will miss Quick Setup.
                assert not welcome.exists(), "setup was dismissed before input"
                step("e")
                wait_for(app, welcome.is_file, "Quick Setup to remember Skip")
                assert json.loads(welcome.read_text()) is True
                print("Passed first launch and Quick Setup skip", flush=True)
                approved_lumen(app, bus, child)
            elif label == "xwayland-unavailable":
                # With the same profile another Escape must leave the first
                # marker untouched. Reopening setup would write a new file.
                previous = welcome.stat().st_mtime_ns
                step("e", 0.4)
                assert welcome.stat().st_mtime_ns == previous, "Quick Setup reopened"
                print("Passed restart with existing setup", flush=True)
            if x11:
                REPORT.unlink(missing_ok=True)
                step("a", 0.4)
                step("q")
                step("r")
                wait_for(app, REPORT.is_file, "the X11 window launched from Super+A")
                assert REPORT.read_text() == display
                history = (state_dir / "window-positions.json").read_text()
                assert "Aster X11 probe" not in history and "instance" not in history
                assert any("asterplacementprobe" in entry["app"].lower()
                           for entry in json.loads(history)), history
                print("Passed XWayland position and size recall", flush=True)
            if safe:
                # A normal editing operation must reach the temporary
                # profile and disappear with it, even when X11 is opted in.
                for key in "nbuq":
                    step(key)
                saved = runtime / "safe/aster-desktop/desktop.json"
                wait_for(app, lambda: saved.exists() and b"zxqw" in saved.read_bytes(),
                         "a temporary safe mode note")
            bus.close_sync(None)
            for key in "07bu":
                step(key)
            assert app.wait(timeout=7) == 0, f"{label} did not exit normally"
            assert not runtime.exists() and OUTER.is_socket() and not BRIDGE.exists()
            assert not live("aster-desktop") and not live("aster-comp") and not live("Xwayland")
            if safe:
                assert snapshot() == before, "Safe mode changed the normal profile"
            print(f"Passed {label}", flush=True)
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=3)


def main():
    if (os.environ.get("HOME") != "/case/fixture/home"
            or os.environ.get("ASTER_TEST_COMPOSITOR") != "cosmic"
            or os.environ.get("ASTER_TEST_PULSE") != str(PULSE)
            or not OUTER.is_socket() or not PULSE.is_fifo()):
        raise SystemExit("Use scripts/test-wayland --nested startup")
    if sys.argv[1:] == ["--x11-client"]:
        return x11_client()
    assert os.environ["XDG_RUNTIME_DIR"] == str(RUNTIME)
    assert os.environ["WAYLAND_DISPLAY"] == OUTER.name
    apps = Path("/case/fixture/data/applications")
    apps.mkdir(exist_ok=True)
    (apps / "aster-x11.desktop").write_text(
        "[Desktop Entry]\nType=Application\nName=Zxqw X11 probe\n"
        "Exec=/usr/bin/env GDK_BACKEND=x11 /usr/bin/python3 -B /case/bin/startup.py --x11-client\n")
    SETTINGS.mkdir(parents=True)
    # The virtual parent stays available. An invalid explicit socket must
    # never fall back to that real socket or the first match in the runtime.
    failed = subprocess.run([ROOT / "run", "--nested"], timeout=5,
                            env=dict(os.environ, WAYLAND_DISPLAY="wayland-missing"))
    assert failed.returncode != 0 and not any(RUNTIME.glob("aster.????????"))
    assert OUTER.is_socket() and not live("aster-desktop") and not live("aster-comp")
    print("Passed refusal of missing outer Wayland socket", flush=True)
    stop_wrapper("stop-windowed-lumen", "--files", "Lumen")
    stop_wrapper("stop-nested", "--nested", "Shell")
    boot("native")
    (SETTINGS / "xwayland.json").write_text("true\n")
    # Bubblewrap's fresh /tmp starts without the systemd-tmpfiles X11
    # directory. Exercise the Wayland fallback first, then provide the
    # equivalent directory on the private tmpfs for the real X server.
    boot("xwayland-unavailable")
    Path("/tmp/.X11-unix").mkdir(mode=0o700)
    boot("early-exit")
    boot("no-notification")
    boot("xwayland", x11=True)
    boot("explicit-safe", "--safe", safe=True)
    flag = SETTINGS / "safe-start.json"
    flag.write_text("true\n")
    boot("one-shot-safe", safe=True)
    assert json.loads(flag.read_text()) is False
    boot("restored", x11=True)


if __name__ == "__main__":
    main()
